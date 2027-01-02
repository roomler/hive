//! What the log of a home lost, as the check of the database says it before and after the word of the person
//! (`hive::daemon::placing::lost`): the doctor asks the daemon, since the quick check of the file reads no text. And what it says of a
//! damaged index and of a damaged database, held against the words of `hive db check` and against what the next start then does.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Seek as _, SeekFrom, Write as _};
use std::path::Path;

use hive::cli::client::{Client, Commanded, WAIT};
use hive::cli::db::takes_back;
use hive::doctor::report::{Check, Id, State};
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_store::contract::Writer as _;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_store::sqlite::{FILE, SqliteStore, anew};
use hive_testkit::golden::samples::Sample;
use serde_json::{Value, json};
use uuid::Uuid;

use super::seeded::{Clean, Put};

/// The bytes of a page of the store.
const PAGE: usize = 4_096;

/// The first events of the sample that hold a task, for which something waits where one is lost.
const EVENTS: usize = 64;

/// The database passes its quick check while a row of the log does not read. The doctor warns of it all the same, with the
/// number and the command that takes the word, and passes with half a sentence once the person accepted it.
#[test]
fn a_lost_event_warns_until_the_person_accepted_it() {
    let clean = Clean::new(true, Put::Linked);
    let texts = filled(&clean, EVENTS);
    let file = clean.home().join(FILE);
    let mut bytes = std::fs::read(&file).expect("the file reads");
    loses_a_task(&mut bytes, &texts);
    std::fs::write(&file, &bytes).expect("the file is written");

    clean.done(&clean.program, &["daemon", "start"], None);
    let database = || database(&clean);
    let waits = database();
    assert_eq!(waits.state, State::Warn, "{waits:?}");
    let says = "events. What one event of Hive's log said is lost, and it may have been a stop or a limit of yours (`hive db check` names it).";
    assert!(waits.says.contains(says), "{waits:?}");
    let advice = waits.advice.as_deref().unwrap_or_default();
    assert!(advice.contains("hive db accept"), "{waits:?}");

    accepts(&clean);
    let after = database();
    assert_eq!(after.state, State::Pass, "{after:?}");
    assert!(
        after
            .says
            .ends_with(" events, and 1 lost event, which you accepted"),
        "{after:?}"
    );
}

/// The first `events` of the sample stand in the log of the home, and no daemon runs. Each session of them ends, since one that
/// runs may have sent the word of the person.
fn filled(clean: &Clean, events: usize) -> Vec<String> {
    clean.done(&clean.program, &["daemon", "stop"], None);
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(events);
    let mut last = BTreeMap::new();
    for event in texts.iter().map(|text| read(text)) {
        match event["session"].as_str() {
            Some(session) if event["kind"] == "session.ended" => {
                last.remove(session);
            }
            Some(session) => {
                last.insert(session.to_owned(), event);
            }
            None => {}
        }
    }
    assert!(!last.is_empty(), "a session of the sample runs");
    for (number, mut end) in (1..).zip(last.into_values()) {
        end["id"] = json!(format!("01b8fbe5-0000-7000-8000-{number:012}"));
        end["kind"] = json!("session.ended");
        end["turn"] = json!(null);
        end["data"] = json!({ "cause": { "kind": "closed" }, "harness_id": null });
        texts.push(end.to_string());
    }
    let made = draw(
        &SimulatedClock::new(Timestamp::MIN),
        &SeededEntropy::new(22),
    );
    let made = made.expect("a seeded source never fails");
    let opened = SqliteStore::open(&clean.home(), made, &Roots::default(), Pause::none());
    let mut store = opened.expect("the store opens").store;
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    texts
}

/// The text of an event as JSON.
fn read(text: &str) -> Value {
    serde_json::from_str(text).expect("a text is JSON")
}

/// The text of a task loses its second half, wherever the file holds it.
fn loses_a_task(bytes: &mut [u8], texts: &[String]) {
    let mut tasks = (texts.iter()).filter(|text| text.contains(r#""kind":"task.created""#));
    let task = tasks.next().expect("the sample makes a task").as_bytes();
    let places: Vec<usize> = (bytes.windows(task.len()).enumerate())
        .filter(|(_, window)| *window == task)
        .map(|(at, _)| at)
        .collect();
    assert!(!places.is_empty(), "the text is in the file");
    for at in places {
        bytes[at + task.len() / 2..at + task.len()].fill(0);
    }
}

/// What the check of the database finds.
fn database(clean: &Clean) -> Check {
    let checks = clean.report().checks;
    let found = checks.into_iter().find(|check| check.id == Id::Database);
    found.expect("each check runs")
}

/// The person accepts what the daemon lists, and what the daemon does after that is done.
fn accepts(clean: &Clean) {
    let client = Client::find(&clean.home()).expect("the daemon of the home");
    let says = |shown: &Value| {
        let yes = json!({ "shown": shown }).to_string();
        client.command("/v1/unknown-events/accept", yes.as_bytes(), WAIT)
    };
    let list = client.ask("GET", "/v1/unknown-events", b"", WAIT);
    let list = read(&String::from_utf8_lossy(&list.expect("an answer").body));
    let took = says(&list["item"]["shown"]);
    assert!(
        matches!(took, Ok(Commanded::Accepted(_))),
        "the person says it: {took:?}"
    );
    // The next command stands behind the making of an index in the queue of the writer.
    let none = says(&json!(format!("sha256:{}", "0".repeat(64))));
    assert!(matches!(none, Ok(Commanded::Conflict(_))), "{none:?}");
}

/// Where a lowest page of `index` stands in the file: one on which no entry of a new event has its place, and one in the middle
/// of those, since SQLite parts the entries of a full page among the pages beside it.
fn page_of(index: &str, bytes: &[u8], texts: &[String]) -> usize {
    let field = match index {
        "kinds" => "kind",
        "ids" => "id",
        "runs" => "run",
        _ => "session",
    };
    let of = |value: &str| match field {
        "kind" => value.as_bytes().to_vec(),
        _ => (value.parse::<Uuid>().expect("an id")).as_bytes().to_vec(),
    };
    let texts = texts.iter().map(|text| read(text));
    let names: BTreeSet<Vec<u8>> = texts
        .filter_map(|text| text[field].as_str().map(of))
        .collect();
    let two = |page: &[u8], at: usize| usize::from(page[at]) << 8 | usize::from(page[at + 1]);
    // Each cell of such a page begins with its length, the length of its header and the type of its name, which stands behind the
    // header.
    let entries = |page: &[u8]| -> Option<Vec<Vec<u8>>> {
        let cells = (page[0] == 10)
            .then(|| two(page, 3))
            .filter(|cells| *cells > 1)?;
        let name = |cell: usize| {
            let cell = page.get(two(page, 8 + 2 * cell)..)?;
            let (header, wide) = (usize::from(*cell.get(1)?), usize::from(*cell.get(2)?));
            let name = cell.get(1 + header..)?.get(..wide.checked_sub(12)? / 2)?;
            names.contains(name).then(|| name.to_vec())
        };
        (0..cells).map(name).collect()
    };
    let is_free = |of: &[Vec<u8>]| match index {
        // No daemon of this test writes one of these, and none that stands before them in the order.
        "kinds" => of.iter().all(|kind| kind == b"tool.finished"),
        // The ids of now are later ones than those of the sample.
        "ids" => of.iter().all(|id| id[0] > 0x10),
        _ => true,
    };
    let pages = bytes.chunks(PAGE).enumerate();
    let pages = pages.filter_map(|(at, page)| Some((entries(page)?, at)));
    let mut free: Vec<_> = pages.filter(|(of, _)| is_free(of)).collect();
    free.sort();
    let page = free.get(free.len() / 2);
    page.unwrap_or_else(|| panic!("a page of the index of the {index}"))
        .1
}

/// An index that lacks an entry is no damage of the database, which the next start takes as it is: it makes the index anew by itself,
/// and after the word of the person where an event is lost beside it. The doctor and `hive db check` name that start or the word, and no
/// backup, and after it the database passes.
#[test]
fn of_an_index_that_lacks_an_entry_the_start_or_the_word_is_named() {
    let clean = Clean::new(true, Put::Linked);
    let texts = filled(&clean, 1_500);
    let file = clean.home().join(FILE);
    let whole = std::fs::read(&file).expect("the file reads");
    let page = page_of("kinds", &whole, &texts) * PAGE;
    // As SQLite takes the last entry of a page out: its place is a free block.
    let lacks_one = |bytes: &mut [u8]| {
        let bytes = &mut bytes[page..][..PAGE];
        let two = |at: usize| usize::from(bytes[at]) << 8 | usize::from(bytes[at + 1]);
        assert_eq!(two(1), 0, "the page has no free block yet");
        let (cells, cell) = (two(3) - 1, two(8 + 2 * (two(3) - 1)));
        let length = 1 + usize::from(bytes[cell]);
        for (at, of) in [(3, cells), (1, cell), (cell, 0), (cell + 2, length)] {
            let of = u16::try_from(of).expect("a place in the page");
            bytes[at..at + 2].copy_from_slice(&of.to_be_bytes());
        }
    };
    let daemon = |word: &str| clean.done(&clean.program, &["daemon", word], None);
    let says = |advice: &str, checks: &[&str]| {
        let found = database(&clean);
        assert_eq!(found.state, State::Fail, "{found:?}");
        let says = "The quick check finds 1 problem in the database: ";
        assert!(found.says.starts_with(says), "{found:?}");
        let first = found.advice.expect("an advice");
        assert!(first.starts_with(advice), "{advice}: {first}");
        assert!(!first.contains("backup"), "{first}");
        let (code, output, errors) = clean.hive(&clean.program, &["db", "check"], None);
        assert_eq!((code, errors.as_str()), (Some(1), ""), "{output}");
        for says in checks {
            assert!(output.contains(says), "{says}: {output}");
        }
        assert!(!output.contains("damaged, so the next start"), "{output}");
    };
    const START: &str = "run hive daemon restart: the start holds each index against the log";
    const NOBODY: &str = "no daemon of this home says what of this waits for your word: once it runs, hive db accept shows that\n";
    let mut bytes = whole.clone();
    lacks_one(&mut bytes);
    std::fs::write(&file, &bytes).expect("the file is written");
    says(START, &[NOBODY]);
    daemon("restart");
    let mended = database(&clean);
    assert_eq!(mended.state, State::Pass, "{mended:?}");
    daemon("stop");

    let mut bytes = whole;
    lacks_one(&mut bytes);
    loses_a_task(&mut bytes, &texts);
    std::fs::write(&file, &bytes).expect("the file is written");
    says(START, &[NOBODY]);
    daemon("restart");
    says(
        "run hive db accept in a terminal of your own, which shows what waits and asks for your word",
        &[
            "1 lost event waits for your word: run hive db accept",
            "a damaged index hides 1 event, and nothing of that is lost",
        ],
    );
    accepts(&clean);
    let mended = database(&clean);
    assert_eq!(mended.state, State::Pass, "{mended:?}");
    assert!(mended.says.contains("1 lost event, which you accepted"));
    // The row stays as it is, so `hive db check` goes on naming it.
    let (code, output, _) = clean.hive(&clean.program, &["db", "check"], None);
    assert_eq!(code, Some(1), "{output}");
    assert!(output.contains("you accepted 1 lost event"), "{output}");
    assert_eq!(anew::kept(&clean.home()).expect("the home lists"), []);
    daemon("stop");
}

/// What a start of the daemon does with a damaged database.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    /// It makes a new one and keeps the old one, and each event has a row in the new one.
    Renews,
    /// It makes none, since nobody knows whether the store gave a change that one index alone names. The daemon before it stopped
    /// cleanly, so it goes on with the database as it is.
    GoesOn,
    /// It makes none, since more events are lost than a person can look through, and goes on with the database, whose log it cannot
    /// read. So it ends.
    Ends,
    /// It makes none for one of these reasons, and refuses the database, of which it cannot say what its last event is.
    Refuses,
}

/// Which of the damages of [`over_each_damage`] a test takes: all of them in one would come near the time that a test has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// Those of the pages of the log.
    Pages,
    /// Those of its rows and of their keys.
    Rows,
    /// Those of an index, alone and beside one of the log.
    Index,
    /// Some of each beside a daemon that runs since before the damage and knows nothing of it.
    Beside,
}

/// Where a page of the log is damaged, the doctor and `hive db check` say what the start then does.
#[test]
fn the_doctor_and_the_check_say_what_a_start_does_over_a_damaged_page_of_the_log() {
    over_each_damage(Part::Pages);
}

/// Where a row of the log or its key is damaged the two say what the start then does.
#[test]
fn the_doctor_and_the_check_say_what_a_start_does_over_a_damaged_row_of_the_log() {
    over_each_damage(Part::Rows);
}

/// Where a page of an index is damaged the two say what the start then does.
#[test]
fn the_doctor_and_the_check_say_what_a_start_does_over_a_damaged_index() {
    over_each_damage(Part::Index);
}

/// The two say it beside a daemon that knows nothing of the damage, and the restart that they name does it.
#[test]
fn the_doctor_and_the_check_say_what_a_restart_does_beside_a_daemon() {
    over_each_damage(Part::Beside);
}

/// The doctor, `hive db check` and a start of the daemon over one damage after the other: both say of each that the next start tries to
/// make a new database, and the start does. After it the daemon gives every event that the log held, takes new ones, and gives these too
/// over another start. The doctor names the old file with the number of the lost events until it is gone, and nothing is damaged any
/// more. Where the new one would not be as good, the start makes none and goes on with the damaged one, and from then on both say that,
/// with the reason of the start.
fn over_each_damage(part: Part) {
    fn two(bytes: &[u8], at: usize) -> usize {
        usize::from(bytes[at]) << 8 | usize::from(bytes[at + 1])
    }
    fn four(bytes: &[u8], at: usize) -> usize {
        two(bytes, at) << 16 | two(bytes, at + 2)
    }
    fn puts(bytes: &mut [u8], at: usize, value: usize) {
        let value = u32::try_from(value).expect("a number of the file");
        bytes[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    fn gone(bytes: &mut [u8], pages: &[usize]) {
        for page in pages {
            bytes[page * PAGE..][..PAGE].fill(0);
        }
    }
    /// Raises the number that stands at `at`, of one byte or more, by one bit of its last byte that is not set.
    fn raises(bytes: &mut [u8], at: usize) {
        let last = (at..).find(|at| bytes[*at] < 0x80).expect("its end");
        let bit = (0..7)
            .map(|bit| 1 << bit)
            .find(|bit| bytes[last] & bit == 0);
        bytes[last] |= bit.expect("a bit that is not set");
    }

    let clean = Clean::new(true, Put::Linked);
    let texts = filled(&clean, 6_000);
    let home = clean.home();
    let file = home.join(FILE);
    let whole = std::fs::read(&file).expect("the file reads");
    let page = |at: usize| &whole[at * PAGE..][..PAGE];
    let holds =
        |at: usize| page(at)[0] == 13 && page(at).windows(8).any(|part| part == br#""kind":""#);
    let pages = || 1..whole.len() / PAGE;
    let leaves: Vec<usize> = pages().filter(|at| holds(*at)).collect();
    // The first page below each page above the leaves of a tree, and the pages above a page.
    let below = |at: usize| four(page(at), two(page(at), 12)) - 1;
    let of_the_log = |at: &usize| page(*at)[0] == 5 && holds(below(*at));
    let inner: Vec<usize> = pages().filter(of_the_log).collect();
    assert!(leaves.len() > 300 && inner.len() > 1, "{}", leaves.len());
    let (leaf, middle) = (leaves[leaves.len() / 2], inner[inner.len() / 2]);
    let mut roots = pages().filter(|at| page(*at)[0] == 5 && inner.contains(&below(*at)));
    let root = roots.next().expect("the root of the log");
    let [kinds, runs] = ["kinds", "runs"].map(|index| page_of(index, &whole, &texts));
    // The page above those of the index of the runs.
    let mut above_runs = pages().filter(|at| {
        let children =
            || (0..two(page(*at), 3)).map(|cell| four(page(*at), two(page(*at), 12 + 2 * cell)));
        page(*at)[0] == 2 && children().any(|child| child == runs + 1)
    });
    let above_runs = above_runs.next().expect("a page above those of the index");
    // Where the cell of a row begins, by a page and the place of the row.
    let cell = |at: usize, row: usize| at * PAGE + two(page(at), 8 + 2 * row);
    // The key stands behind the length of the row, which has one byte or two.
    let key = |cell: usize| cell + 1 + usize::from(whole[cell] >= 0x80);
    let last = {
        let text = &texts[texts.len() - 1].as_bytes()[..200];
        let holds = |at: &&usize| page(**at).windows(text.len()).any(|part| part == text);
        let at = *leaves.iter().find(holds).expect("the last row");
        let cells = two(page(at), 3);
        assert!(
            page(at).windows(text.len()).position(|part| part == text)
                >= Some(cell(at, cells - 1) - at * PAGE),
            "it is the last of its page"
        );
        cell(at, cells - 1)
    };

    type Harm<'h> = &'h dyn Fn(&mut Vec<u8>);
    let harms: [(Part, &str, Does, Harm<'_>); 18] = [
        (Part::Pages, "a page of the log", Does::Renews, &|bytes| {
            gone(bytes, &[leaf]);
        }),
        (
            Part::Pages,
            "a page above many of the log",
            Does::Refuses,
            &|bytes| {
                gone(bytes, &[middle]);
            },
        ),
        (
            Part::Pages,
            "more pages of the log than a check names",
            Does::Ends,
            &|bytes| {
                gone(bytes, &leaves[100..300]);
            },
        ),
        (
            Part::Pages,
            "the last half of the file",
            Does::Refuses,
            &|bytes| {
                let half = bytes.len() / PAGE / 2 * PAGE;
                bytes[half..].fill(0);
            },
        ),
        (
            Part::Pages,
            "a page that the free list names too",
            Does::Renews,
            &|bytes| {
                let (pages, first, free) = (bytes.len() / PAGE, four(bytes, 32), four(bytes, 36));
                bytes.extend([0; PAGE]);
                for (at, value) in [(0, first), (4, 1), (8, leaf + 1)] {
                    puts(bytes, pages * PAGE + at, value);
                }
                for (at, value) in [(28, pages + 1), (32, pages + 1), (36, free + 2)] {
                    puts(bytes, at, value);
                }
            },
        ),
        (
            Part::Pages,
            "a number of loose bytes of a page of the log",
            Does::Renews,
            &|bytes| {
                bytes[leaf * PAGE + 7] ^= 1;
            },
        ),
        (
            Part::Rows,
            "the head of the last row",
            Does::Renews,
            &|bytes| {
                bytes[last..last + 200].fill(0);
            },
        ),
        (Part::Rows, "the head of a row", Does::Renews, &|bytes| {
            bytes[cell(leaf, 1)..][..200].fill(0);
        }),
        (Part::Rows, "the key of a row", Does::Renews, &|bytes| {
            bytes[key(cell(leaf, 1))] ^= 1;
        }),
        // SQLite finds nothing in this one: the change is later than the last one that the store names, and one page alone names it.
        (
            Part::Rows,
            "the key of the last row, one bit higher",
            Does::Refuses,
            &|bytes| {
                raises(bytes, key(last));
            },
        ),
        // Either of the two was told from the other damage by no line, and new events went where no search finds them.
        (
            Part::Rows,
            "a bound above the log beside the key of a row",
            Does::Renews,
            &|bytes| {
                let bounds = two(page(root), 3);
                raises(
                    bytes,
                    root * PAGE + two(page(root), 12 + 2 * (bounds / 2)) + 4,
                );
                bytes[key(cell(leaf, 1))] ^= 1;
            },
        ),
        (
            Part::Index,
            "a page of the index of the kinds",
            Does::Renews,
            &|bytes| {
                gone(bytes, &[kinds]);
            },
        ),
        // The next event of each run has its place below this page, so no daemon took one.
        (
            Part::Index,
            "a page above many of the index of the runs",
            Does::Renews,
            &|bytes| {
                gone(bytes, &[above_runs]);
            },
        ),
        (
            Part::Index,
            "a page of an index and one of the log beside a lost task",
            Does::Renews,
            &|bytes| {
                loses_a_task(bytes, &texts);
                gone(bytes, &[leaf, kinds]);
            },
        ),
        // The page above the newest events is the one from before the last of them, and nothing names that one any more.
        (
            Part::Index,
            "a page of an index beside an older page above the log",
            Does::Renews,
            &|bytes| {
                let newest = inner[inner.len() - 1];
                let cells = two(page(newest), 3);
                let child = four(page(newest), two(page(newest), 12 + 2 * (cells - 1)));
                puts(bytes, newest * PAGE + 8, child);
                let fewer = u16::try_from(cells - 1).expect("the cells of a page");
                bytes[newest * PAGE + 3..][..2].copy_from_slice(&fewer.to_be_bytes());
                gone(bytes, &[kinds]);
            },
        ),
        (
            Part::Index,
            "an index that alone names a later change",
            Does::GoesOn,
            &|bytes| names_a_later_change(bytes, &texts, leaf),
        ),
        (Part::Beside, "a page of the log", Does::Renews, &|bytes| {
            gone(bytes, &[leaf])
        }),
        (
            Part::Beside,
            "the page above many of the index of the runs",
            Does::Renews,
            &|bytes| {
                gone(bytes, &[above_runs]);
            },
        ),
    ];
    let store = |bytes: &[u8]| {
        for beside in ["hive.db-wal", "hive.db-shm"] {
            let _ = std::fs::remove_file(home.join(beside));
        }
        std::fs::write(&file, bytes).expect("the file is written");
    };
    let restart = || clean.hive(&clean.program, &["daemon", "restart"], None);
    let stop = || clean.done(&clean.program, &["daemon", "stop"], None);
    for (of, harm, does, hurts) in harms {
        if of != part {
            continue;
        }
        if part == Part::Beside {
            store(&whole);
            clean.done(&clean.program, &["daemon", "start"], None);
            let was = std::fs::read(&file).expect("the file reads");
            let mut now = was.clone();
            hurts(&mut now);
            writes_over(&file, &was, &now);
        } else {
            let mut bytes = whole.clone();
            hurts(&mut bytes);
            store(&bytes);
        }
        // How many events are lost is counted before anything is written, so these are told without a try.
        if let Some(does) = match does {
            Does::Ends => Some(GOES_ON),
            Does::Refuses => Some(REFUSES),
            Does::Renews | Does::GoesOn => None,
        } {
            let why = says_why_none_is_made(&clean, does, harm);
            let reasons = [
                "more than a person can look through",
                "nothing proves the change",
            ];
            assert!(reasons.iter().any(|reason| why.contains(reason)), "{why}");
            let (code, output, errors) = restart();
            let what = format!("{harm}: {why}: {output}{errors}");
            assert_ne!(code, Some(0), "{what}");
            assert!(said(&home).contains(&why), "{what}\n{}", said(&home));
            assert_eq!(anew::kept(&home).expect("the home lists"), [], "{what}");
            assert_eq!(says_why_none_is_made(&clean, does, harm), why);
            continue;
        }
        let none = (does == Does::GoesOn).then(|| says_why_none_is_made(&clean, GOES_ON, harm));
        if none.is_none() {
            says_it_is_made_anew(&clean, harm);
        }
        let (code, output, errors) = restart();
        let kept = anew::kept(&home).expect("the home lists");
        let what = format!("{harm}: {output}{errors}{kept:?}");
        if let Some(none) = none {
            assert_eq!((code, &kept[..]), (Some(0), &[][..]), "{what}");
            let why = says_why_none_is_made(&clean, GOES_ON, harm);
            assert_eq!(why, none, "{what}");
            assert!(said(&home).contains(&why), "{why}: {}", said(&home));
            stop();
            // No later start tries it again, and both say the same of it beside a daemon and without one.
            assert_eq!(says_why_none_is_made(&clean, GOES_ON, harm), why);
            clean.done(&clean.program, &["daemon", "start"], None);
            assert_eq!(anew::kept(&home).expect("the home lists"), [], "{what}");
            stop();
            continue;
        }
        assert_eq!((code, kept.len()), (Some(0), 1), "{what}");
        let found = database(&clean);
        let lost = match kept[0].lost {
            0 => "no event is known to be lost".to_owned(),
            1 => "1 event is known to be lost".to_owned(),
            many => format!("{many} events are known to be lost"),
        };
        let line = format!("{lost}, and the old one lies at {}", kept[0].file.display());
        assert!(found.says.contains(&line), "{what}: {found:?}");
        assert_eq!(found.state, State::Warn, "{what}: {found:?}");
        let advice = found.advice.as_deref().unwrap_or_default();
        assert!(advice.contains("you may delete it"), "{what}: {found:?}");
        let (_, output, _) = clean.hive(&clean.program, &["db", "check"], None);
        assert!(
            !output.contains("damaged, so the next start"),
            "{what}: {output}"
        );
        let held = events(&clean);
        assert!(held >= texts.len(), "{what}: {held} of {}", texts.len());
        stop();

        // The log takes what comes next, and gives it with all that was there.
        let more = appends(&clean, 200);
        clean.done(&clean.program, &["daemon", "start"], None);
        assert_eq!(events(&clean), held + more, "{what}");
        stop();
        assert_eq!(anew::kept(&home).expect("the home lists"), kept, "{what}");
        for file in kept[0].journal().iter().chain([&kept[0].file]) {
            std::fs::remove_file(file).expect("the person deletes it");
        }
        assert!(!database(&clean).says.contains("the old one lies at"));
    }
}

/// An index alone names a later change, and the daemon before did not stop cleanly. No start makes a new database then, and it refuses
/// this one, which stays as it was. Both say that before that start and after it, with the reason of the start.
#[test]
fn after_a_crash_both_say_that_the_start_refuses_what_it_makes_no_new_one_of() {
    const HARM: &str = "an index that alone names a later change";
    let clean = Clean::new(true, Put::Linked);
    let texts = filled(&clean, 1_500);
    let home = clean.home();
    let [file, journal, index] = ["", "-wal", "-shm"].map(|end| home.join(format!("{FILE}{end}")));
    clean.done(&clean.program, &["daemon", "start"], None);
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let written = std::fs::read(&journal).unwrap_or_default();
    clean.done(&clean.program, &["daemon", "stop"], None);
    let of_the_log = |page: &[u8]| page[0] == 13 && page.windows(8).any(|at| at == br#""kind":""#);
    let pages = bytes.chunks(PAGE).enumerate();
    let leaves: Vec<usize> = (pages.filter(|(_, page)| of_the_log(page)))
        .map(|(at, _)| at)
        .collect();
    names_a_later_change(&mut bytes, &texts, leaves[leaves.len() / 2]);
    let _ = std::fs::remove_file(index);
    std::fs::write(&file, &bytes).expect("the file is written");
    std::fs::write(&journal, written).expect("the journal is written");

    let before = says_why_none_is_made(&clean, REFUSES, HARM);
    let (code, output, errors) = clean.hive(&clean.program, &["daemon", "start"], None);
    let what = format!("{output}{errors}");
    assert_ne!(code, Some(0), "{what}");
    assert_eq!(anew::kept(&home).expect("the home lists"), [], "{what}");
    assert!(std::fs::read(&file).expect("the file reads") == bytes);
    let why = says_why_none_is_made(&clean, REFUSES, HARM);
    assert_eq!(why, before);
    assert!(said(&home).contains(&why), "{why}: {what}{}", said(&home));
}

/// Something lies in the way of the new database after a crash, which only the making meets and nothing keeps. Both say after each
/// refused start too that the next one tries, and what to do where it makes none, with the backup last. The refusal names the reason
/// and `hive db check`. Once the way is free, one restart gives every event.
#[test]
fn after_a_crash_both_name_one_more_start_before_a_backup() {
    let clean = Clean::new(true, Put::Linked);
    let texts = filled(&clean, 1_500);
    let more = crashes(&clean);
    let home = clean.home();
    let in_the_way = home.join(anew::PART);
    std::fs::create_dir(&in_the_way).expect("a folder");
    says_it_is_made_anew(&clean, "in the way");
    for word in ["start", "restart"] {
        let (code, output, errors) = clean.hive(&clean.program, &["daemon", word], None);
        let what = format!("{word}: {output}{errors}");
        assert_ne!(code, Some(0), "{what}");
        assert!(errors.contains("is not removed"), "{what}");
        assert!(errors.contains("`hive db check` says what to do"), "{what}");
        assert!(!errors.contains("backup"), "{what}");
        says_it_is_made_anew(&clean, &what);
    }
    std::fs::remove_dir(&in_the_way).expect("it goes");
    clean.done(&clean.program, &["daemon", "restart"], None);
    assert_eq!(anew::kept(&home).expect("the home lists").len(), 1);
    assert!(events(&clean) >= texts.len() + more);
    clean.done(&clean.program, &["daemon", "stop"], None);
}

/// A start stopped between the second name of the old database and the move of the new one: the two names are one file, and its journal
/// lies beside the second. Nobody is told that they may delete these, and the next start gives the events of the journal too.
#[test]
fn a_database_that_no_new_one_replaced_yet_is_not_given_up() {
    let clean = Clean::new(true, Put::Linked);
    let texts = filled(&clean, 1_500);
    let more = crashes(&clean);
    let home = clean.home();
    let second = format!("{}2026-05-04T03-02-01Z-lost-0", anew::KEPT);
    std::fs::hard_link(home.join(FILE), home.join(&second)).expect("a second name");
    let journal = home.join(format!("{second}-wal"));
    std::fs::rename(home.join(format!("{FILE}-wal")), &journal).expect("the journal moves");

    let found = database(&clean);
    let says = format!("as well, with its journal at {}", journal.display());
    assert!(found.says.contains(&says), "{found:?}");
    let advice = found.advice.as_deref().unwrap_or_default();
    assert!(
        advice.contains("Delete none of them before it") && !advice.contains("you may delete"),
        "{found:?}"
    );
    clean.done(&clean.program, &["daemon", "restart"], None);
    assert!(events(&clean) >= texts.len() + more);
    let found = database(&clean);
    let advice = found.advice.as_deref().unwrap_or_default();
    assert!(advice.contains("you may delete both"), "{found:?}");
    clean.done(&clean.program, &["daemon", "stop"], None);
}

/// 200 more events come into the log of the home and stand in the journal alone, as where the power went, and SQLite finds a number of
/// loose bytes on a page of the log that is not right, which hurts nothing. It gives how many came.
fn crashes(clean: &Clean) -> usize {
    const MORE: usize = 200;
    let home = clean.home();
    let [file, journal, index] = ["", "-wal", "-shm"].map(|end| home.join(format!("{FILE}{end}")));
    let mut store = opened(clean, 24);
    store.append(new_ones(MORE)).expect("the texts are taken");
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let written = std::fs::read(&journal).expect("the journal reads");
    store.close().expect("the store closes");
    assert!(!written.is_empty(), "the events stand in the journal");
    let of_the_log = |page: &[u8]| page[0] == 13 && page.windows(8).any(|at| at == br#""kind":""#);
    let pages = bytes.chunks(PAGE).enumerate();
    let leaves: Vec<usize> = (pages.filter(|(_, page)| of_the_log(page)))
        .map(|(at, _)| at)
        .collect();
    bytes[leaves[leaves.len() / 2] * PAGE + 7] ^= 1;
    let _ = std::fs::remove_file(index);
    std::fs::write(&file, &bytes).expect("the file is written");
    std::fs::write(&journal, &written).expect("the journal is written");
    MORE
}

/// What the daemons of the home said in its log.
fn said(home: &Path) -> String {
    std::fs::read_to_string(home.join("logs").join("daemon.log")).expect("the log reads")
}

/// The index of the ids names for the 200th of the `texts` a change behind the last one, which no table does, and SQLite finds a
/// number of loose bytes on the page `leaf` of the log that is not right, which hurts nothing.
fn names_a_later_change(bytes: &mut [u8], texts: &[String], leaf: usize) {
    const OF: u16 = 200;
    let id = read(&texts[usize::from(OF) - 1])["id"].take();
    let id: Uuid = serde_json::from_value(id).expect("an id");
    let entry = [&id.as_bytes()[..], &OF.to_be_bytes()].concat();
    let later = u16::try_from(texts.len() + 9).expect("two bytes of a change");
    let place = bytes.chunks(PAGE).enumerate().find_map(|(at, page)| {
        let holds = |part: &[u8]| part == entry;
        let found = (page[0] == 10).then(|| page.windows(entry.len()).position(holds));
        Some(at * PAGE + found.flatten()? + id.as_bytes().len())
    });
    let place = place.expect("the index names the event");
    bytes[place..place + 2].copy_from_slice(&later.to_be_bytes());
    bytes[leaf * PAGE + 7] ^= 1;
}

/// Two damaged databases that a start replaced before lie in the home, so the next start makes no third, and goes on with the damaged
/// one. The doctor and `hive db check` say so before it, with the reason of the start, and that the next start tries again. Once the two
/// are out of the home, the start makes a new one.
#[test]
fn beside_two_replaced_databases_both_say_that_the_start_makes_no_third() {
    let clean = Clean::new(true, Put::Linked);
    let texts = filled(&clean, 1_500);
    let home = clean.home();
    let file = home.join(FILE);
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let page = page_of("kinds", &bytes, &texts);
    bytes[page * PAGE..][..PAGE].fill(0);
    std::fs::write(&file, &bytes).expect("the file is written");
    let there = [7, 8].map(|day| {
        let name = format!("{}2026-05-0{day}T03-02-01Z-lost-2", anew::KEPT);
        home.join(name)
    });
    for kept in &there {
        std::fs::write(kept, "an old one").expect("a file");
    }
    let why = says_why_none_is_made(&clean, GOES_ON_FOR_NOW, "beside two");
    assert!(why.contains(anew::KEPT), "{why}");
    let found = database(&clean);
    for kept in &there {
        let at = format!("the old one lies at {}", kept.display());
        assert!(found.says.contains(&at), "{found:?}");
    }
    assert!(std::fs::read(&file).expect("the file reads") == bytes);
    let (code, output, errors) = clean.hive(&clean.program, &["daemon", "start"], None);
    assert_eq!(code, Some(0), "{output}{errors}");
    assert!(said(&home).contains(&why), "{why}: {output}{errors}");
    assert_eq!(anew::kept(&home).expect("the home lists").len(), 2);
    clean.done(&clean.program, &["daemon", "stop"], None);

    for kept in &there {
        std::fs::remove_file(kept).expect("the person moves it away");
    }
    says_it_is_made_anew(&clean, "the two are gone");
    clean.done(&clean.program, &["daemon", "start"], None);
    assert_eq!(anew::kept(&home).expect("the home lists").len(), 1);
    clean.done(&clean.program, &["daemon", "stop"], None);
}

/// What both say of a start that makes no new database, behind its reason, and the beginning of the advice.
const GOES_ON: [&str; 2] = [
    ". A start after a clean stop goes on with it as it is, and ends where it needs a page that does not read. ",
    "a backup from before the damage back, which is the way to a whole database. ",
];
/// The same for a reason of the moment.
const GOES_ON_FOR_NOW: [&str; 2] = [
    ". The next start of the daemon tries again. Where the reason still stands then, a start after a clean stop goes on with this database as it is, and ends where it needs a page that does not read. ",
    "what the reason names, and then run hive daemon restart. Take a backup from before the damage back only where that does not help, since a backup costs each event that came after it",
];
const REFUSES: [&str; 2] = [
    ". The next start of the daemon refuses it and leaves it as it is. ",
    "what the reason names before hive daemon start. ",
];

/// The doctor and `hive db check` say of the database as it stands that no new one is made of it, for the same reason, what the next
/// start `does` with it, and that a backup is the way back. It gives the reason.
fn says_why_none_is_made(clean: &Clean, does: [&str; 2], what: &str) -> String {
    const NONE: &str = "SQLite finds this database damaged, and no new one is made of it: ";
    let found = database(clean);
    let (code, output, errors) = clean.hive(&clean.program, &["db", "check"], None);
    let what = format!("{what}: {found:?}\n{output}{errors}");
    assert_eq!((found.state, code), (State::Fail, Some(1)), "{what}");
    let [does, advises] = does;
    let why = |says: &str| {
        let (_, says) = says.split_once(NONE)?;
        Some(says.split_once(does)?.0.to_owned())
    };
    let first = why(&found.says).unwrap_or_else(|| panic!("{what}"));
    assert_eq!(why(&output).as_ref(), Some(&first), "{what}");
    let advice = found.advice.unwrap_or_default();
    assert!(
        advice.contains(advises) && output.contains(advises),
        "{what}"
    );
    first
}

/// The doctor and `hive db check` say of the database as it stands that the next start tries to make a new one, and name that start
/// before a backup.
fn says_it_is_made_anew(clean: &Clean, what: &str) {
    let found = database(clean);
    let (code, output, errors) = clean.hive(&clean.program, &["db", "check"], None);
    let what = format!("{what}: {found:?}\n{output}{errors}");
    assert_eq!((found.state, code), (State::Fail, Some(1)), "{what}");
    let advice = found.advice.expect("an advice");
    const SAYS: &str = "SQLite finds this database damaged, so the next start of the daemon tries to make a new one of what still reads, and keeps this one beside it. ";
    const ADVICE: &str = "un hive daemon restart, since a daemon that runs goes on writing into the damaged database until then. ";
    const NONE: &str = "That start may make none, and says why. Where the reason is one of the moment, as a full disk or a program that holds the file, do what it names and run hive daemon restart once more. Else a backup from before the damage is the way back";
    let back = takes_back();
    assert!(advice.ends_with(&format!(". {NONE}. {back}")), "{what}");
    assert!(output.contains(&format!(".\n{NONE}.\n{back}\n")), "{what}");
    assert!(found.says.starts_with(SAYS), "{what}");
    assert!(advice.starts_with(&format!("r{ADVICE}")), "{what}");
    assert!(output.contains(&format!("{SAYS}R{ADVICE}")), "{what}");
    assert!(output.contains("\nwrong: "), "{what}");
}

/// How many events the daemon gives of the log, read from its beginning to its end.
fn events(clean: &Clean) -> usize {
    let client = Client::find(&clean.home()).expect("the daemon of the home");
    let (mut events, mut target) = (0, "/v1/events?limit=1000".to_owned());
    loop {
        let page = client.ask("GET", &target, b"", WAIT).expect("an answer");
        let page = read(&String::from_utf8_lossy(&page.body));
        events += page["items"].as_array().expect("events").len();
        match page["next"].as_str() {
            Some(next) => target = format!("/v1/events?limit=1000&after={next}"),
            None => return events,
        }
    }
}

/// So many new events of the last session come into the log of the home, over which no daemon runs: how many they are.
fn appends(clean: &Clean, many: usize) -> usize {
    let mut store = opened(clean, 23);
    store.append(new_ones(many)).expect("the texts are taken");
    store.close().expect("the store closes");
    many
}

/// The texts of so many events that no home of these tests holds yet.
fn new_ones(many: usize) -> Vec<String> {
    let sample = Sample::Ep7.read().expect("the sample reads").texts;
    let texts = (1..=many).zip(sample).map(|(number, text)| {
        let mut event = read(&text);
        event["id"] = json!(format!("01b8fbe6-0000-7000-8000-{number:012}"));
        event.to_string()
    });
    texts.collect()
}

/// The store of the home, over which no daemon runs, opened with what the `seed` draws.
fn opened(clean: &Clean, seed: u64) -> SqliteStore {
    let made = draw(
        &SimulatedClock::new(Timestamp::MIN),
        &SeededEntropy::new(seed),
    );
    let made = made.expect("a seeded source never fails");
    let opened = SqliteStore::open(&clean.home(), made, &Roots::default(), Pause::none());
    opened.expect("the store opens").store
}

/// Writes each page of `now` that is another one than it `was` into its place of the `file`, which a daemon has open.
fn writes_over(file: &Path, was: &[u8], now: &[u8]) {
    let mut open = std::fs::OpenOptions::new();
    let mut open = open.write(true).open(file).expect("the file opens");
    for (at, (was, now)) in was.chunks(PAGE).zip(now.chunks(PAGE)).enumerate() {
        if was != now {
            let at = u64::try_from(at * PAGE).expect("a place in the file");
            open.seek(SeekFrom::Start(at)).expect("the place is there");
            open.write_all(now).expect("the page is written");
        }
    }
}
