//! A start over an index of the events that is damaged: what it read by it before the read of the whole log it reads
//! once more, and an index is made anew only where the file is whole with it.

use hive_core::event::Kind as _;
use hive_core::event::session::Launched;
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source, session};
use hive_core::id::{AgentId, ExternalId};
use hive_core::name::HarnessName;
use hive_store::contract::Appended;

use super::*;
use crate::daemon::launched::part::{KEPT, SESSIONS};
use crate::daemon::once::FILE;

/// The harness's id of a session that this home launched.
const OF_THE_HARNESS: &str = "5b2d7e90-61c4-4f3a-b8e2-0c9a1d4f7e36";

/// The bytes of a page of the store.
const PAGE: usize = 4_096;

/// The store of a home, opened while no daemon runs.
fn store_of(home: &TestHome) -> SqliteStore {
    SqliteStore::open(
        home.folder(),
        draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(9)).expect("a draw"),
        &Roots::of_this_process(),
        crate::cli::db::pause(),
    )
    .expect("the store of the home opens")
    .store
}

/// A home whose log holds one launch by Hive, with where its session stands.
fn launched(word: &str) -> (TestHome, (RunId, AgentId, SessionId)) {
    let home = TestHome::new(word).expect("a home of the test");
    stop(started(&home)).expect("the daemon stops");
    let at = Timestamp::from_unix_millis(1_893_455_000_000).expect("a time");
    let harness = HarnessName::try_from("claude-code".to_owned()).expect("a name");
    let id = ExternalId::from_reported(OF_THE_HARNESS).expect("an id");
    let stands = (
        RunId::new(at, [5; RANDOM_BYTES]),
        AgentId::new(at, [6; RANDOM_BYTES]),
        SessionId::derived(&harness, None, &id),
    );
    let launch = Event::new(EventFields {
        id: EventId::new(at, [1; RANDOM_BYTES]),
        at,
        node: NodeId::new(at, [2; RANDOM_BYTES]),
        source: Source::Hive,
        run: Some(stands.0),
        agent: Some(stands.1),
        session: Some(stands.2),
        turn: None,
        actor: None,
        data: Data::SessionLaunched(Launched {
            rotation: None,
            carry: None,
            continues: None,
        }),
    });
    let text = serde_json::to_string(&launch.expect("a launch")).expect("JSON");
    let mut store = store_of(&home);
    let made = store.append(vec![text]).expect("the launch is taken");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    store.close().expect("the store closes");
    (home, stands)
}

/// Each entry that holds `entry` is lost from the indexes of the store. A page of the lowest ones begins with 10.
pub(super) fn loses(home: &TestHome, entry: &[u8]) {
    let file = home.folder().join(hive_store::sqlite::FILE);
    let mut bytes = fs::read(&file).expect("the file reads");
    let pages = bytes.chunks_mut(PAGE).filter(|page| page[0] == 10);
    let lost = pages.map(|page| {
        takes_out(page, |cell| {
            cell.windows(entry.len()).any(|part| part == entry)
        })
    });
    assert!(lost.sum::<usize>() > 0, "an index holds the entry");
    fs::write(&file, &bytes).expect("the file is written");
}

/// Takes the cells that `goes` names out of one of the lowest pages of an index or of a table, as SQLite takes one out: their
/// places are free blocks of the page, in order, and two that lie side by side are one. It gives how many went.
fn takes_out(page: &mut [u8], goes: impl Fn(&[u8]) -> bool) -> usize {
    let two = |page: &[u8], at: usize| usize::from(u16::from_be_bytes([page[at], page[at + 1]]));
    let write = |page: &mut [u8], at: usize, of: usize| {
        let of = u16::try_from(of).expect("a place in the page");
        page[at..at + 2].copy_from_slice(&of.to_be_bytes());
    };
    let places: Vec<usize> = (0..two(page, 3))
        .map(|cell| two(page, 8 + 2 * cell))
        .collect();
    // A number of up to seven bits stands in one byte, and any byte but the last of a longer one begins with a 1.
    let number = |at: &mut usize| {
        let mut number = 0;
        loop {
            let byte = usize::from(page[*at]);
            *at += 1;
            number = number << 7 | byte & 0x7f;
            if byte < 0x80 {
                return number;
            }
        }
    };
    let ends = |place: usize| {
        let mut at = place;
        let length = number(&mut at);
        if page[0] == 13 {
            number(&mut at);
        }
        assert!(at + length <= PAGE, "the cell lies in its page");
        (at + length).max(place + 4)
    };
    let cells: Vec<(usize, usize)> = places
        .into_iter()
        .map(|place| (place, ends(place)))
        .collect();
    let (gone, left): (Vec<_>, Vec<_>) = cells
        .into_iter()
        .partition(|(from, to)| goes(&page[*from..*to]));
    for (cell, (place, _)) in left.iter().enumerate() {
        write(page, 8 + 2 * cell, *place);
    }
    write(page, 3, left.len());
    let mut free = gone.clone();
    let mut next = two(page, 1);
    while next > 0 {
        free.push((next, next + two(page, next + 2)));
        next = two(page, next);
    }
    free.sort_unstable();
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    for (from, to) in free {
        match blocks.last_mut().filter(|(_, end)| from < *end + 4) {
            Some((_, end)) => {
                // The few bytes between two of them are counted in the head of the page until they are one.
                page[7] -= u8::try_from(from - *end).expect("fewer than four");
                *end = to;
            }
            None => blocks.push((from, to)),
        }
    }
    let mut before = 1;
    for (from, to) in blocks {
        write(page, before, from);
        write(page, from, 0);
        write(page, from + 2, to - from);
        before = from;
    }
    gone.len()
}

/// A start of the home, with what it said.
fn start_of(home: &TestHome) -> (Started, String) {
    let (diagnostics, queue) = Diagnostics::new();
    let started = started_saying(home, diagnostics);
    (started, queue.taken())
}

/// The record of a session that Hive launched does not read, and the index of the sessions lost the entry of its launch.
/// The hooks of the session stand under the run of the launch all the same, as its launch is looked for once more after
/// the read of the whole log.
#[test]
fn the_launch_of_a_session_is_looked_for_again_after_the_whole_log_was_read() {
    let (home, (run, agent, session)) = launched("reindexed-launch");
    let folder = home.folder().join(SESSIONS).join(OF_THE_HARNESS);
    fs::create_dir_all(&folder).expect("the folder of the session");
    fs::write(folder.join(KEPT), "{").expect("a record that was cut");
    loses(&home, session.as_bytes());
    let (started, said) = start_of(&home);
    assert!(
        said.contains("made anew: the index of the sessions. No event"),
        "{said}"
    );
    let hook = format!(
        r#"{{"hook_event_name":"SessionStart","session_id":"{OF_THE_HARNESS}","cwd":"/work/shop","source":"startup"}}"#
    );
    let (status, _) = asked(&started, "POST", "/hooks/claude-code", hook.as_bytes());
    assert_eq!(status, 200, "the hook is taken");
    stop(started).expect("the daemon stops");
    let store = store_of(&home);
    let page = store
        .reader()
        .read(&Scope::All, None, NonZeroUsize::new(1_000).expect("a page"));
    let events = page.expect("the log reads").entries;
    let begun = events.iter().filter_map(Entry::event).find_map(|stored| {
        let ReadEvent::Read(event) = &stored.event else {
            return None;
        };
        (event.data.name() == session::Started::NAME).then_some((
            event.run,
            event.agent,
            event.session,
        ))
    });
    assert_eq!(begun, Some((Some(run), Some(agent), Some(session))));
    store.close().expect("the store closes");
}

/// The file of the commands is gone, and the index of the kinds lost the entry of the launch that says that there were
/// some. The start asks the log once more after the read of all of it, and takes no command of before for a new one.
#[test]
fn whether_a_command_was_lost_is_asked_again_after_the_whole_log_was_read() {
    let (home, _) = launched("reindexed-commands");
    let file = home.folder().join(FILE);
    assert!(!file.exists(), "no command came to this home");
    loses(&home, Launched::NAME.as_bytes());
    for start in 0..2 {
        let (started, said) = start_of(&home);
        stop(started).expect("the daemon stops");
        assert_eq!(
            said.contains("made anew: the index of the kinds. No event"),
            start == 0,
            "{said}"
        );
        let is_gone = "is gone or empty, though Hive launched sessions here";
        assert_eq!(
            said.matches(is_gone).count(),
            usize::from(start == 0),
            "{said}"
        );
        assert!(file.exists(), "it says up to when it is not whole: {said}");
    }
}

/// The program before ended without closing the store, as at a loss of power, and the index of the kinds lacks an entry.
/// The start says what the check of the file found, goes on, and leaves the index as it is, since an event may be lost with
/// that entry. It says that no event is known to be missing, and that one is lost only where a row of the log does not read.
/// The next start says the same, though this one closed the store.
#[test]
fn a_start_after_a_stop_that_was_not_clean_opens_a_store_whose_index_lacks_an_entry() {
    for needs_it in [false, true] {
        let home = TestHome::new("reindexed-stopped").expect("a home of the test");
        let mut store = store_of(&home);
        let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
        texts.truncate(64);
        store.append(texts.clone()).expect("the texts are taken");
        store.close().expect("the store closes");
        // No close: the store says that its last writer did not stop cleanly.
        drop(store_of(&home));
        let file = home.folder().join(hive_store::sqlite::FILE);
        let mut bytes = fs::read(&file).expect("the file reads");
        if needs_it {
            let text = texts[20].as_bytes();
            let at = bytes.windows(text.len()).position(|part| part == text);
            bytes[at.expect("the text is there")..][..text.len()].fill(0);
        }
        let kind = serde_json::from_str::<serde_json::Value>(&texts[40]).expect("JSON");
        let kind = kind["kind"].as_str().expect("a kind").as_bytes();
        let has = |page: &[u8]| page.windows(kind.len()).any(|part| part == kind);
        let mut pages = bytes.chunks_mut(PAGE);
        let page = pages.find(|page| page[0] == 10 && has(page));
        loses_a_cell(page.expect("a page of the index of the kinds"));
        fs::write(&file, &bytes).expect("the file is written");
        for start in 0..2 {
            let (started, said) = start_of(&home);
            let counts = counted(&started);
            stop(started).expect("the daemon stops");
            assert_eq!(counts.held, 64, "the start {start}: {said}");
            let says = [
                ("wrong # of entries in index events_of_kind", true),
                (": made anew: ", false),
                ("not made anew: the index of the kinds. ", true),
                (
                    "No event is known to be missing, and Hive cannot rule it out",
                    !needs_it,
                ),
                (
                    "no event is known to be missing with that, Hive cannot rule it out",
                    true,
                ),
                ("said is lost", needs_it),
            ];
            for (what, is_said) in says {
                assert_eq!(said.contains(what), is_said, "{start}, {what}: {said}");
            }
        }
    }
}

/// Takes the first cell out of a page of an index.
fn loses_a_cell(page: &mut [u8]) {
    let first = usize::from(u16::from_be_bytes([page[8], page[9]]));
    let first = page[first..][..1 + usize::from(page[first])].to_vec();
    assert_eq!(takes_out(page, |cell| cell.starts_with(&first)), 1);
}

/// Takes the row that holds a text out of its page of the table: no search finds it, and each index still names it.
fn loses_a_row(bytes: &mut [u8], text: &str) {
    let begins = &text.as_bytes()[..80];
    let holds = |bytes: &[u8]| bytes.windows(80).any(|part| part == begins);
    let mut pages = bytes
        .chunks_mut(PAGE)
        .filter(|page| page[0] == 13 && holds(page));
    let page = pages.next().expect("a page of the table holds the row");
    assert_eq!(takes_out(page, holds), 1);
}

/// What counts keeps each index from being made anew until a person's word, so each start finds it again: three starts
/// say the same of a lost event, of a damaged row, of an index in which a disk changed a bit of an entry and of one that
/// lacks an entry after a stop that was not clean, and the views are the same.
#[test]
fn what_counts_is_said_the_same_at_each_start() {
    for (case, says) in [
        (
            "a lost event",
            "the log lost an event, and an index may be all that still names it",
        ),
        ("a damaged row", "the row of the change 21 is damaged"),
        (
            "a changed bit",
            "the index of the kinds holds an entry that no event of the log has",
        ),
        (
            "a stop that was not clean",
            "after a stop that was not clean",
        ),
    ] {
        let home = TestHome::new("reindexed-thrice").expect("a home of the test");
        let mut store = store_of(&home);
        let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
        texts.truncate(64);
        store.append(texts.clone()).expect("the texts are taken");
        store.close().expect("the store closes");
        if case == "a stop that was not clean" {
            drop(store_of(&home));
        }
        let file = home.folder().join(hive_store::sqlite::FILE);
        let mut bytes = fs::read(&file).expect("the file reads");
        let kind = serde_json::from_str::<serde_json::Value>(&texts[40]).expect("JSON");
        let kind = kind["kind"].as_str().expect("a kind").as_bytes();
        let has = |page: &[u8]| page.windows(kind.len()).any(|part| part == kind);
        if case == "a lost event" {
            loses_a_row(&mut bytes, &texts[20]);
        }
        if case == "a damaged row" {
            let text = texts[20].as_bytes();
            let at = bytes.windows(text.len()).position(|part| part == text);
            bytes[at.expect("the text is there")..][..text.len()].fill(0);
        }
        let mut pages = bytes.chunks_mut(PAGE);
        let page = pages.find(|page| page[0] == 10 && has(page));
        let page = page.expect("a page of the index of the kinds");
        match case {
            "a changed bit" => {
                let at = page.windows(kind.len()).position(|part| part == kind);
                page[at.expect("an entry of the kind")] ^= 1;
            }
            _ => loses_a_cell(page),
        }
        fs::write(&file, &bytes).expect("the file is written");
        let mut first = None;
        for start in 0..3 {
            let (started, said) = start_of(&home);
            let views = views(&started, &texts);
            stop(started).expect("the daemon stops");
            assert!(!said.contains(": made anew: "), "{case}, {start}: {said}");
            let of_it = said.lines().filter(|line| {
                let of = [
                    "is damaged: ",
                    "not made anew: ",
                    "hive db check names them",
                ];
                of.iter().any(|of| line.contains(of))
            });
            let of_it: Vec<String> = of_it.map(str::to_owned).collect();
            assert_eq!(of_it.len(), 3, "{case}, {start}: {said}");
            assert!(of_it[1].contains(says), "{case}, {start}: {said}");
            let now = (of_it, views);
            match &first {
                None => first = Some(now),
                Some(first) => assert_eq!(first, &now, "{case}, the start {start}"),
            }
        }
    }
}

/// One bit of the number of a page in the index of the kinds leads to a page of the table, which SQLite refuses as one of
/// the index. Nothing is written over that page: the start makes a new file with each event and a whole index, and the one
/// after it finds nothing wrong.
#[test]
fn a_start_writes_no_index_over_a_page_of_the_table() {
    let home = TestHome::new("reindexed-leads").expect("a home of the test");
    let mut store = store_of(&home);
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(1_000);
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    let file = home.folder().join(hive_store::sqlite::FILE);
    let mut bytes = fs::read(&file).expect("the file reads");
    let has = |page: &[u8], what: &[u8]| page.windows(what.len()).any(|part| part == what);
    let begins: Vec<&[u8]> = texts.iter().map(|text| &text.as_bytes()[..80]).collect();
    // A page of the table begins with 13, and one over others in an index with 2.
    let of_the_table = |number: usize| {
        let page = number
            .checked_sub(1)
            .and_then(|at| bytes.chunks(PAGE).nth(at));
        page.is_some_and(|page| page[0] == 13 && begins.iter().any(|text| has(page, text)))
    };
    let kind = serde_json::from_str::<serde_json::Value>(&texts[500]).expect("JSON");
    let kind = kind["kind"].as_str().expect("a kind").as_bytes();
    let over = (bytes.chunks(PAGE))
        .position(|page| page[0] == 2 && has(page, kind))
        .expect("a page over others in the index of the kinds");
    let page = &bytes[over * PAGE..][..PAGE];
    let two = |at: usize| usize::from(u16::from_be_bytes([page[at], page[at + 1]]));
    let numbers = (0..two(3)).map(|cell| two(12 + 2 * cell));
    let leads = numbers
        .flat_map(|at| (0..10).map(move |bit| (at + 3 - bit / 8, bit % 8, at)))
        .find(|(byte, bit, at)| {
            let mut number = [page[*at], page[at + 1], page[at + 2], page[at + 3]];
            number[byte - at] ^= 1 << bit;
            of_the_table(usize::try_from(u32::from_be_bytes(number)).expect("a page"))
        });
    let (byte, bit, _) = leads.expect("a bit leads into the table");
    bytes[over * PAGE + byte] ^= 1 << bit;
    fs::write(&file, &bytes).expect("the file is written");
    let mut first = None;
    for start in 0..2 {
        let (started, said) = start_of(&home);
        let counts = counted(&started);
        let views = views(&started, &texts);
        stop(started).expect("the daemon stops");
        assert_eq!(counts.held, 1_000, "the start {start}: {said}");
        let made = "Hive made a new one of everything that still read. It holds every event that the damaged file names, 1000 in all";
        assert_eq!(said.contains(made), start == 0, "the start {start}: {said}");
        // The store was closed, so none of its last events is missing unseen.
        for says in [
            "is lost",
            "made anew: ",
            "a part of the store is damaged",
            "may be missing",
            "did not stop cleanly",
        ] {
            assert!(!said.contains(says), "the start {start}, {says}: {said}");
        }
        assert!(
            views.iter().all(|(_, status, _)| *status == 200),
            "{views:?}"
        );
        assert_eq!(first.get_or_insert_with(|| views.clone()), &views);
    }
    let kept = hive_store::sqlite::anew::kept(home.folder()).expect("the home reads");
    assert_eq!(kept.len(), 1, "{kept:?}");
    let was = fs::read(&kept[0].file).expect("the old file reads");
    assert!(was == bytes, "the old file is as it was");
}

/// SQLite refuses a page of an index, and no new file can be made, here as a folder has its name. Each start goes on with the old
/// file, serves every event, and says why it made no other and what nobody can say of that page. Once the name is free, the
/// next start makes the new file.
#[test]
fn a_start_that_makes_no_new_file_says_what_nobody_can_say_of_a_refused_page() {
    let home = TestHome::new("reindexed-refused").expect("a home of the test");
    let mut store = store_of(&home);
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(64);
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    let file = home.folder().join(hive_store::sqlite::FILE);
    let mut bytes = fs::read(&file).expect("the file reads");
    let kind = b"tool.finished";
    let page = (bytes.chunks_mut(PAGE))
        .find(|page| page[0] == 10 && page.windows(kind.len()).any(|part| part == kind));
    page.expect("a page of the index of the kinds").fill(0);
    fs::write(&file, &bytes).expect("the file is written");
    let part = home.folder().join(hive_store::sqlite::anew::PART);
    fs::create_dir(&part).expect("a folder");
    for start in 0..2 {
        let (started, said) = start_of(&home);
        let views = views(&started, &texts);
        stop(started).expect("the daemon stops");
        assert!(
            views.iter().all(|(_, status, _)| *status == 200),
            "{views:?}"
        );
        for says in [
            "and Hive made no new one of it: ",
            ". The next start tries again. It goes on with the file as it is",
            "a part of the store is damaged: the index of the kinds. ",
            "not made anew: the index of the kinds. The store stays as it was, and each event that the log holds is served. ",
            "SQLite refuses a page of the index of the kinds, so nobody can say what stood there. No event is known to be missing",
            "the index of the kinds does not agree with the log: no event is known to be missing with that",
        ] {
            assert!(said.contains(says), "the start {start}, {says}: {said}");
        }
        for says in ["said is lost", ": made anew: ", "Hive made a new one"] {
            assert!(!said.contains(says), "the start {start}, {says}: {said}");
        }
    }
    fs::remove_dir(&part).expect("the folder goes");
    let (started, said) = start_of(&home);
    stop(started).expect("the daemon stops");
    assert!(
        said.contains("It holds every event that the damaged file names, 64 in all"),
        "{said}"
    );
}

/// The log holds an event twice, so no index of the ids can be made, and that index lost another id as well. Each start tries it,
/// says why it stays, and knows the lost id: the event that comes again is none that is new.
#[test]
fn a_start_that_makes_no_index_knows_each_id() {
    let home = TestHome::new("reindexed-ids").expect("a home of the test");
    let mut store = store_of(&home);
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(64);
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    let id = |at: usize| -> uuid::Uuid {
        let text: serde_json::Value = serde_json::from_str(&texts[at]).expect("JSON");
        serde_json::from_value(text["id"].clone()).expect("an id")
    };
    loses(&home, id(9).as_bytes());
    let mut store = store_of(&home);
    let made = store.append(vec![texts[9].clone()]).expect("it is taken");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    store.close().expect("the store closes");
    loses(&home, id(20).as_bytes());
    for start in 0..2 {
        let mut store = store_of(&home);
        let ahead = store.log_ahead();
        let read = ahead.read(&Scope::All, None, NonZeroUsize::new(100).expect("a page"));
        assert_eq!(read.expect("the log reads").entries.len(), 65);
        drop(ahead);
        let mut said = Vec::new();
        assert!(makes_indexes_anew(
            &mut store,
            |_| {},
            |line| said.push(line)
        ));
        let last = said.last().expect("a line");
        assert!(last.contains("1 of the events twice"), "{start}: {said:?}");
        let made = store.append(vec![texts[20].clone()]).expect("it is judged");
        assert!(!matches!(made[..], [Appended::New(_)]), "{start}: {made:?}");
        store.close().expect("the store closes");
    }
}

/// The index of the kinds lost an entry, after a clean stop. It is made anew, and a command that waits is told each step.
#[test]
fn each_step_of_an_index_that_is_made_anew_is_told() {
    let home = TestHome::new("reindexed-steps").expect("a home of the test");
    let mut store = store_of(&home);
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(64);
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    let kind = serde_json::from_str::<serde_json::Value>(&texts[40]).expect("JSON");
    loses(&home, kind["kind"].as_str().expect("a kind").as_bytes());
    let mut store = store_of(&home);
    let ahead = store.log_ahead();
    let read = ahead.read(&Scope::All, None, NonZeroUsize::new(100).expect("a page"));
    assert_eq!(read.expect("the log reads").entries.len(), 64);
    drop(ahead);
    let (steps, mut said) = (std::cell::RefCell::new(Vec::new()), Vec::new());
    let step = |step| steps.borrow_mut().push(step);
    assert!(makes_indexes_anew(&mut store, step, |line| said.push(line)));
    assert_eq!(*steps.borrow(), [Step::MakesAnew, Step::HoldsWhole]);
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(
        said[2].contains(": made anew: the index of the kinds. "),
        "{said:?}"
    );
    store.close().expect("the store closes");
}

/// What a client reads of a log with these texts: each list, the events of each run, session and kind, and events by
/// their ids.
fn views(started: &Started, texts: &[String]) -> Vec<(String, u16, String)> {
    let texts = texts
        .iter()
        .map(|text| serde_json::from_str::<serde_json::Value>(text).expect("JSON"));
    let texts: Vec<_> = texts.collect();
    let of = |name: &str| -> std::collections::BTreeSet<String> {
        let of = texts.iter().filter_map(|text| text[name].as_str());
        of.map(str::to_owned).collect()
    };
    let mut targets: Vec<String> = ["events", "sessions", "runs", "agents"]
        .map(|list| format!("/v1/{list}?limit=1000"))
        .to_vec();
    targets.push("/v1/cost?by=session".to_owned());
    for name in ["run", "session", "kind"] {
        targets.extend(
            of(name)
                .into_iter()
                .map(|of| format!("/v1/events?{name}={of}&limit=1000")),
        );
    }
    targets.extend(
        of("session")
            .into_iter()
            .map(|of| format!("/v1/sessions/{of}")),
    );
    targets.extend(of("run").into_iter().map(|of| format!("/v1/runs/{of}")));
    targets.extend(
        of("id")
            .into_iter()
            .step_by(9)
            .map(|of| format!("/v1/events/{of}")),
    );
    let views = targets.into_iter().map(|target| {
        let (status, body) = asked(started, "GET", &target, b"");
        (target, status, String::from_utf8(body).expect("a text"))
    });
    views.collect()
}

/// The index of the ids is damaged in each of three ways: a page of it holds zeros, holds what another one holds, or lost
/// an entry. The store opens, the daemon starts, takes a hook and starts again, and each view is that of the same log in
/// a whole store, from the first start on. The index is made anew at the first start, and where SQLite refuses the page a new
/// file is made, with that index.
#[test]
fn a_damaged_index_of_the_ids_takes_nothing_from_any_view() {
    let base = TestHome::new("reindexed-ids").expect("a home of the test");
    let mut store = store_of(&base);
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(1_000);
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    let whole = fs::read(base.folder().join(hive_store::sqlite::FILE)).expect("the file reads");
    let ids: Vec<[u8; 16]> = (texts.iter())
        .map(|text| serde_json::from_str::<serde_json::Value>(text).expect("JSON"))
        .map(|text| {
            text["id"]
                .as_str()
                .expect("an id")
                .parse::<uuid::Uuid>()
                .expect("an id")
        })
        .map(uuid::Uuid::into_bytes)
        .collect();
    // The pages of the index that hold no id near those of now: the event of a hook gets its place on none of them.
    let on = |page: &[u8]| {
        ids.iter()
            .filter(|id| page.windows(16).any(|part| part == &id[..]))
            .count()
    };
    let is_of_others = |page: &[u8]| {
        let cells = usize::from(u16::from_be_bytes([page[3], page[4]]));
        let mut near = ids.iter().filter(|id| id[0] < 0x10);
        page[0] == 10
            && cells > 10
            && on(page) == cells
            && !near.any(|id| page.windows(16).any(|part| part == id))
    };
    let mut leaves: Vec<(usize, usize)> = (whole.chunks(PAGE).enumerate())
        .filter(|(_, page)| is_of_others(page))
        .map(|(at, page)| (on(page), at * PAGE))
        .collect();
    leaves.sort_unstable();
    let ((_, fewer), (_, more)) = (leaves[0], leaves[leaves.len() - 1]);
    assert_ne!(fewer, more, "the index has more such pages than one");
    let hook = br#"{"hook_event_name":"SessionStart","session_id":"s1","cwd":"/work/shop","source":"startup"}"#;
    let mut held: Vec<Vec<(String, u16, String)>> = Vec::new();
    for case in ["whole", "zeros", "a page twice", "a lost entry"] {
        let is_refused = case == "zeros";
        let mut bytes = whole.clone();
        match case {
            "zeros" => bytes[more..more + PAGE].fill(0),
            "a page twice" => bytes.copy_within(fewer..fewer + PAGE, more),
            "a lost entry" => loses_a_cell(&mut bytes[more..more + PAGE]),
            _ => {}
        }
        assert_eq!(bytes == whole, case == "whole", "{case}");
        let home = TestHome::new("reindexed-ids-hurt").expect("a home of the test");
        fs::write(home.folder().join(hive_store::sqlite::FILE), &bytes)
            .expect("the file is written");
        for start in 0..2 {
            let what = format!("{case}, the start {start}");
            let (started, said) = start_of(&home);
            let views = views(&started, &texts);
            match held.get(start) {
                None => {
                    assert!(
                        views.iter().all(|(_, status, _)| *status == 200),
                        "{views:?}"
                    );
                    held.push(views);
                }
                Some(held) => {
                    for (held, now) in held.iter().zip(&views) {
                        assert_eq!(held, now, "{what}");
                    }
                }
            }
            if start == 0 {
                assert_eq!(
                    asked(&started, "POST", "/hooks/claude-code", hook).0,
                    200,
                    "{what}"
                );
            }
            stop(started).expect("the daemon stops");
            for (says, is_said) in [
                ("not made anew: ", false),
                ("does not agree with the log: ", false),
                (
                    "It holds every event that the damaged file names, 1000 in all",
                    start == 0 && is_refused,
                ),
                (
                    ": made anew: the index of the ids. No event of the log is lost with it",
                    start == 0 && !is_refused && case != "whole",
                ),
                ("said is lost", false),
            ] {
                assert_eq!(said.contains(says), is_said, "{what}, {says}: {said}");
            }
        }
    }
}
