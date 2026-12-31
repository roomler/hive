//! A start over an index of the events that is damaged: what it read by it before the read of the whole log it reads
//! once more, and an index is made anew only where the file is whole with it.

use hive_core::event::Kind as _;
use hive_core::event::session::Launched;
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source, session};
use hive_core::id::{AgentId, ExternalId};
use hive_core::name::HarnessName;
use hive_store::contract::Appended;
use hive_store::sqlite::indexes::Accepted;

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
    let mut lost = 0;
    for page in bytes.chunks_mut(PAGE).filter(|page| page[0] == 10) {
        let two = |at: usize| u16::from_be_bytes([page[at], page[at + 1]]);
        let cells: Vec<u16> = (0..two(3))
            .map(|cell| two(8 + 2 * usize::from(cell)))
            .collect();
        let is_left = |cell: &&u16| {
            let at = usize::from(**cell);
            let cell = &page[at..][..1 + usize::from(page[at])];
            !cell.windows(entry.len()).any(|part| part == entry)
        };
        let left: Vec<u16> = cells.iter().filter(is_left).copied().collect();
        lost += cells.len() - left.len();
        let number = u16::try_from(left.len()).expect("a number of cells");
        page[3..5].copy_from_slice(&number.to_be_bytes());
        for (place, cell) in page[8..].chunks_mut(2).zip(left) {
            place.copy_from_slice(&cell.to_be_bytes());
        }
    }
    assert!(lost > 0, "an index holds the entry");
    fs::write(&file, &bytes).expect("the file is written");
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

/// Takes the first cell out of a page of an index, as SQLite takes one out: its place is a free block of the page.
fn loses_a_cell(page: &mut [u8]) {
    let two = |page: &[u8], at: usize| usize::from(u16::from_be_bytes([page[at], page[at + 1]]));
    let write = |page: &mut [u8], at: usize, of: usize| {
        let of = u16::try_from(of).expect("a place in the page");
        page[at..at + 2].copy_from_slice(&of.to_be_bytes());
    };
    assert_eq!(two(page, 1), 0, "the page has no free block yet");
    let (cells, cell) = (two(page, 3), two(page, 8));
    let length = 1 + usize::from(page[cell]);
    page.copy_within(10..8 + 2 * cells, 8);
    write(page, 3, cells - 1);
    write(page, 1, cell);
    write(page, cell, 0);
    write(page, cell + 2, length);
}

/// Takes the row that holds a text out of its page of the table: no search finds it, and each index still names it.
fn loses_a_row(bytes: &mut [u8], text: &str) {
    let begins = &text.as_bytes()[..80];
    let at = bytes.windows(80).position(|part| part == begins);
    let at = at.expect("the text is there");
    let page = &mut bytes[at / PAGE * PAGE..][..PAGE];
    assert_eq!(page[0], 13, "a page of the table");
    let two = |at: usize| usize::from(u16::from_be_bytes([page[at], page[at + 1]]));
    let cells = two(3);
    let of = (0..cells)
        .filter(|cell| two(8 + 2 * cell) < at % PAGE)
        .max_by_key(|cell| two(8 + 2 * cell))
        .expect("the page holds the row");
    page.copy_within(10 + 2 * of..8 + 2 * cells, 8 + 2 * of);
    let left = u16::try_from(cells - 1).expect("a number of cells");
    page[3..5].copy_from_slice(&left.to_be_bytes());
}

/// What counts keeps each index from being made anew until a person's word, so each start finds it again: three starts
/// say the same of a lost event, of a damaged row, of an index of which SQLite refuses a page, of one in which a disk
/// changed a bit of an entry and of one that lacks an entry after a stop that was not clean, and the views are the same.
#[test]
fn what_counts_is_said_the_same_at_each_start() {
    for (case, says) in [
        (
            "a lost event",
            "the log lost an event, and an index may be all that still names it",
        ),
        ("a damaged row", "the row of the change 21 is damaged"),
        (
            "a page of zeros",
            "SQLite refuses a page of the index of the kinds",
        ),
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
            "a page of zeros" => page.fill(0),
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
/// the index. No start makes the index anew by itself, each says the same of it, and each gives every event. Where a
/// person says that it may be made anew, nothing is written over that page, and the index stays.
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
    for start in 0..2 {
        let (started, said) = start_of(&home);
        let counts = counted(&started);
        stop(started).expect("the daemon stops");
        assert_eq!(counts.held, 1_000, "the start {start}: {said}");
        for says in [
            "a part of the store is damaged: the index of the kinds. ",
            "not made anew: the index of the kinds. The store stays as it was, and each event that the log holds is served. ",
            "SQLite refuses a page of the index of the kinds, so nobody can say what stood there. No event is known to be missing",
            "hive daemon: the index of the kinds does not agree with the log: no event is known to be missing with that",
        ] {
            assert!(said.contains(says), "the start {start}, {says}: {said}");
        }
        for says in ["is lost", ": made anew: ", "holds the whole file"] {
            assert!(!said.contains(says), "the start {start}, {says}: {said}");
        }
    }
    let mut store = store_of(&home);
    let ahead = store.log_ahead();
    let read = ahead.read(&Scope::All, None, NonZeroUsize::new(2_000).expect("a page"));
    assert_eq!(read.expect("the log reads").entries.len(), 1_000);
    drop(ahead);
    let count = store.damaged_rows();
    let accepted = Accepted {
        events: std::collections::BTreeSet::new(),
        indexes: count.disagree().into_iter().collect(),
    };
    let made = store.makes_accepted_anew(&accepted, || {});
    let why = made.expect_err("a page of the table is no page of the index");
    let says = "the file of the store would not be whole with it";
    assert!(why.to_string().contains(says), "{why}");
    let read = store
        .log_ahead()
        .read(&Scope::All, None, NonZeroUsize::new(2_000).expect("a page"));
    assert_eq!(read.expect("the log reads").entries.len(), 1_000);
    store.close().expect("the store closes");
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
/// a whole store, from the first start on. The index is made anew at the first start, but where SQLite refuses the
/// page: each start says then that it is as it was, and that no event is known to be missing.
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
            let is_refused = case == "zeros";
            for (says, is_said) in [
                ("not made anew: the index of the ids", is_refused),
                (
                    "the index of the ids does not agree with the log: ",
                    is_refused,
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
