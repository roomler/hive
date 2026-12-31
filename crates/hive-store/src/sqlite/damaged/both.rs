//! Several indexes that differ from the log at once, as a last write leaves them of which a part did not reach the disk. The
//! word of the person makes all of them anew in one transaction, or none.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};

use hive_testkit::runner::home::Home;
use rusqlite::Connection;

use super::tests::{Harm, Hurt, limit, opened, read, stops_at_once, texts};
use super::*;
use crate::contract::{Appended, Reader as _, Scope, Writer as _};
use crate::sqlite::indexes::{Accepted, Index};
use crate::sqlite::{FILE, SqliteStore};

/// The change of the row that is damaged.
const AT: u64 = 40;

/// The pairs of indexes, each with its name in the schema and with the change whose entry it loses. SQLite holds the
/// number of the entries of the first two against the rows of the table, and of the others none.
const PAIRS: [[(Index, &str, u8); 2]; 3] = [
    [KINDS, (Index::Ids, "sqlite_autoindex_events_1", 20)],
    [KINDS, (Index::Runs, "events_of_run", 41)],
    [
        (Index::Runs, "events_of_run", 41),
        (Index::Sessions, "events_of_session", 42),
    ],
];
const KINDS: (Index, &str, u8) = (Index::Kinds, "events_of_kind", 10);

/// A closed store of 64 events, of which one row is damaged where `harm` says how.
fn of_events(harm: Option<Harm>) -> Home {
    let mut texts = texts();
    texts.truncate(64);
    let mut hurt = Hurt::new("damaged-both", BTreeMap::new());
    hurt.append(texts).expect("the texts are taken");
    let Hurt { store, home, .. } = hurt;
    if let Some(harm) = harm {
        harm.done(&store.connection, AT);
    }
    store.close().expect("the store closes");
    home
}

/// The index of this name loses the entry of a change, as SQLite takes one out of a page: its place is a free block then.
fn loses(home: &Home, name: &str, change: u8) {
    let file = home.folder().join(FILE);
    let connection = Connection::open(&file).expect("the file opens");
    let root =
        "SELECT rootpage, (SELECT * FROM pragma_page_size) FROM sqlite_schema WHERE name = ?1";
    let root = connection.query_row(root, [name], |row| {
        Ok((row.get::<_, u32>(0)?, row.get::<_, u32>(1)?))
    });
    let (root, size) = root.expect("the index is there");
    let [root, size] = [root, size].map(|of| usize::try_from(of).expect("a place in the file"));
    connection.close().expect("it closes");
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let page = &mut bytes[(root - 1) * size..root * size];
    assert_eq!(page[0], 10, "{name} is one page");
    let two = |at: usize| usize::from(page[at]) << 8 | usize::from(page[at + 1]);
    assert_eq!(two(1), 0, "the page has no free block yet");
    let cells = two(3);
    let length = |cell: usize| 1 + usize::from(page[cell]);
    // The change stands at the end of an entry.
    let mut entries = (0..cells).map(|at| (at, two(8 + 2 * at)));
    let entry = entries.find(|(_, cell)| page[cell + length(*cell) - 1] == change);
    let (at, cell) = entry.expect("the index names the change");
    let length = length(cell);
    page.copy_within(10 + 2 * at..8 + 2 * cells, 8 + 2 * at);
    for (at, of) in [(3, cells - 1), (1, cell), (cell, 0), (cell + 2, length)] {
        let of = u16::try_from(of).expect("a place in the page");
        page[at..at + 2].copy_from_slice(&of.to_be_bytes());
    }
    std::fs::write(&file, &bytes).expect("the file is written");
}

/// A start: the store opens, and the whole log is read.
fn start(home: &Home) -> (SqliteStore, DamagedRows) {
    let store = opened(home).unwrap_or_else(|error| panic!("the store opens: {error}"));
    let ahead = store.log_ahead();
    let log = read(|at| ahead.read(&Scope::All, at, limit(10)).expect("it reads"));
    assert_eq!(log.len(), 64);
    let rows = store.damaged_rows();
    (store, rows)
}

/// What a person who read all that waits lets go.
fn yes(rows: &DamagedRows) -> Accepted {
    Accepted {
        events: rows.lost().into_iter().map(|(row, _)| row.change).collect(),
        indexes: rows.disagree().into_iter().collect(),
    }
}

/// How many entries each index has for its change.
fn entries<const N: usize>(store: &SqliteStore, of: [(Index, &str, u8); N]) -> [i64; N] {
    of.map(|(index, name, change)| {
        let entries = index.entries();
        let sql = format!("SELECT count(*) FROM ({entries}) WHERE change = {change}");
        let entries = store.connection.query_row(&sql, [], |row| row.get(0));
        entries.unwrap_or_else(|error| panic!("{name}: {error}"))
    })
}

/// Two indexes lost an entry each beside a damaged row, after a stop of either kind. No start makes either anew. Where the
/// process ends in the middle of the making, none of them is made. After the word nothing counts but the row, at that start
/// and at two more.
#[test]
fn one_word_makes_two_indexes_anew_or_none() {
    for (pair, is_clean) in PAIRS
        .into_iter()
        .flat_map(|pair| [(pair, true), (pair, false)])
    {
        let what = format!("{pair:?}, clean {is_clean}");
        let home = of_events(Some(Harm::Cut));
        for (_, name, change) in pair {
            loses(&home, name, change);
        }
        if !is_clean {
            stops_at_once(&home.folder().join(FILE));
        }
        let differ = pair.map(|(index, ..)| index);
        for part in ["a start", "an end in the middle", "the word"] {
            let (mut store, rows) = start(&home);
            assert_eq!(rows.indexes(), differ, "{what}, {part}");
            store.makes_indexes_anew(|| {}).expect_err(&what);
            assert_eq!(entries(&store, pair), [0, 0], "{what}, {part}");
            let yes = yes(&rows);
            match part {
                "a start" => store.close().expect("the store closes"),
                "the word" => {
                    let made = store.makes_accepted_anew(&yes, || {});
                    made.unwrap_or_else(|error| panic!("{what}: {error}"));
                    let left = (rows.indexes(), rows.disagree(), rows.unknown());
                    assert_eq!(left, (vec![], vec![], 1), "{what}");
                    assert_eq!(entries(&store, pair), [1, 1], "{what}");
                    store.close().expect("the store closes");
                }
                _ => {
                    let ends = || panic!("the process ends here");
                    let made =
                        catch_unwind(AssertUnwindSafe(|| store.makes_accepted_anew(&yes, ends)));
                    made.expect_err("it ends in the middle");
                    drop(store);
                }
            }
        }
        for _ in 0..2 {
            let (store, rows) = start(&home);
            let left = (rows.indexes(), rows.disagree(), rows.unknown());
            assert_eq!(left, (vec![], vec![], 1), "{what}");
            store.close().expect("the store closes");
        }
    }
}

/// Two indexes wait for the word of the person, and they gave it for one of them. Nothing is written, the making is not
/// begun, and the error names the other. The word for that one makes both anew.
#[test]
fn a_word_for_one_of_two_indexes_makes_none_and_names_the_other() {
    for pair in PAIRS {
        let home = of_events(None);
        for (_, name, change) in pair {
            loses(&home, name, change);
        }
        stops_at_once(&home.folder().join(FILE));
        let (mut store, rows) = start(&home);
        let waits = rows.disagree();
        assert_eq!(waits.len(), 2, "{pair:?}: {waits:?}");
        for (accepted, other) in [(waits[0], waits[1]), (waits[1], waits[0])] {
            let one = Accepted {
                events: BTreeSet::new(),
                indexes: BTreeSet::from([accepted]),
            };
            let made = store.makes_accepted_anew(&one, || panic!("the making is not begun"));
            let why = made.expect_err("one waits").to_string();
            let named = format!("the store failed: {} does not agree", other.index());
            assert!(why.starts_with(&named), "{pair:?}: {why}");
            assert_eq!(rows.disagree(), waits, "{pair:?}");
            assert_eq!(entries(&store, pair), [0, 0], "{pair:?}");
        }
        let made = store.makes_accepted_anew(&yes(&rows), || {});
        made.unwrap_or_else(|error| panic!("{pair:?}: {error}"));
        assert_eq!(entries(&store, pair), [1, 1], "{pair:?}");
        store.close().expect("the store closes");
        for _ in 0..2 {
            let (store, rows) = start(&home);
            assert_eq!((rows.count(), rows.indexes()), (0, vec![]), "{pair:?}");
            store.close().expect("the store closes");
        }
    }
}

/// An index lacks the entry of a row that does not read, so the read of the log finds no difference in it, and SQLite's
/// check counts the entry. It is made anew with the one that lacks another, and not left to stand in its way for ever.
#[test]
fn an_index_that_lacks_a_damaged_row_alone_does_not_stand_in_the_way_of_another() {
    let of = [
        (Index::Kinds, "events_of_kind", 40),
        (Index::Ids, "sqlite_autoindex_events_1", 20),
    ];
    let home = of_events(Some(Harm::Cut));
    for (_, name, change) in of {
        loses(&home, name, change);
    }
    let (mut store, rows) = start(&home);
    assert_eq!(rows.indexes(), [Index::Ids]);
    let made = store.makes_accepted_anew(&yes(&rows), || {});
    made.expect("the person said so");
    assert_eq!(entries(&store, of), [1, 1]);
    store.close().expect("the store closes");
    let (_, rows) = start(&home);
    assert_eq!((rows.indexes(), rows.unknown()), (vec![], 1));
}

/// The index of the texts with which an event came again, by its name in the schema.
const DIFFERENCES: &str = "sqlite_autoindex_differences_1";

/// A closed store of 64 events, three of which came again with another text, and another program gave two of the
/// differences one key where they are `twice`. SQLite holds the number of the entries of that index against its table.
fn with_differences(twice: bool) -> Home {
    let home = of_events(None);
    let mut store = opened(&home).expect("the store opens");
    for text in texts().iter().take(3) {
        let other = text.replacen(r#""data":{"#, r#""data":{"zz":1,"#, 1);
        store.append(vec![other]).expect("it is judged");
    }
    let ids = "SELECT group_concat(hex(id), ' ') FROM (SELECT id FROM differences ORDER BY rowid)";
    let ids = store
        .connection
        .query_row(ids, [], |row| row.get::<_, String>(0));
    let ids = ids.expect("they read");
    let ids: Vec<Uuid> = ids
        .split(' ')
        .map(|id| id.parse().expect("an id"))
        .collect();
    assert_eq!(ids.len(), 3);
    store.close().expect("the store closes");
    if twice {
        let file = home.folder().join(FILE);
        let mut bytes = std::fs::read(&file).expect("the file reads");
        // The page of the table that holds these three rows and nothing else.
        let holds = |page: &[u8], id: Uuid| page.windows(16).any(|part| part == id.as_bytes());
        let mut pages = bytes.chunks_mut(4_096);
        let is_it = |page: &[u8]| {
            page[..5] == [13, page[1], page[2], 0, 3] && ids.iter().all(|id| holds(page, *id))
        };
        let page = pages.find(|page| is_it(page)).expect("the page is there");
        let at = page.windows(16).position(|part| part == ids[2].as_bytes());
        page[at.expect("it is there")..][..16].copy_from_slice(ids[0].as_bytes());
        std::fs::write(&file, &bytes).expect("the file is written");
    }
    home
}

/// An event that comes again with another text writes the index of these too, so a last write of which a part is lost hurts
/// both. It names no event of the log, so it is made anew with the one of the four, at a start and without a word.
#[test]
fn an_index_of_another_table_is_made_anew_with_the_others() {
    let home = with_differences(false);
    loses(&home, DIFFERENCES, 2);
    loses(&home, KINDS.1, KINDS.2);
    let (mut store, rows) = start(&home);
    assert_eq!(
        (rows.indexes(), rows.disagree()),
        (vec![Index::Kinds], vec![])
    );
    let mut checks = 0;
    store
        .makes_indexes_anew(|| checks += 1)
        .expect("both are made");
    assert_eq!((checks, rows.count()), (1, 0));
    assert_eq!(entries(&store, [KINDS]), [1]);
    let whole = "PRAGMA integrity_check";
    let whole = store
        .connection
        .query_row(whole, [], |row| row.get::<_, String>(0));
    assert_eq!(whole.expect("it is held"), "ok");
    store.close().expect("the store closes");
    let (_, rows) = start(&home);
    assert_eq!(rows.count(), 0);
}

/// Where that index cannot be made, as its table holds a key twice, none is, by a start and by a word. The indexes stay as they
/// are, and what one lacks is known to be whole, at each start and behind another event.
#[test]
fn a_making_that_fails_leaves_the_indexes_and_says_so() {
    let home = with_differences(true);
    loses(&home, DIFFERENCES, 2);
    loses(&home, KINDS.1, KINDS.2);
    for start_of in 0..3 {
        let mut store = opened(&home).expect("the store opens");
        let ahead = store.log_ahead();
        let log = read(|at| ahead.read(&Scope::All, at, limit(10)).expect("it reads"));
        assert_eq!(log.len(), 64 + start_of);
        drop(ahead);
        let rows = store.damaged_rows();
        assert!(!rows.left_the_indexes());
        for word in [false, true] {
            let made = match word {
                false => store.makes_indexes_anew(|| {}),
                true => store.makes_accepted_anew(&yes(&rows), || {}),
            };
            let why = made.expect_err("a key stands there twice").to_string();
            assert!(why.contains("holds a key twice"), "{why}");
            assert!(rows.left_the_indexes());
            let lacks = &rows.unknown_apart().lacks[&Index::Kinds];
            assert_eq!(
                (lacks.events, lacks.are_whole, lacks.stays),
                (1, true, true)
            );
        }
        assert_eq!(entries(&store, [KINDS]), [0]);
        let text = texts().swap_remove(64 + start_of);
        store.append(vec![text]).expect("the text is taken");
        store.close().expect("the store closes");
    }
}

/// A making that fails looks for the ids that the index of the ids lost, at each start, so an event that comes again is none
/// that is new.
#[test]
fn an_id_that_its_index_lost_is_known_where_no_index_is_made() {
    let home = with_differences(true);
    loses(&home, DIFFERENCES, 2);
    loses(&home, "sqlite_autoindex_events_1", 41);
    for start_of in 0..2 {
        let mut store = opened(&home).expect("the store opens");
        let ahead = store.log_ahead();
        read(|at| ahead.read(&Scope::All, at, limit(10)).expect("it reads"));
        drop(ahead);
        assert_eq!(store.damaged_rows().indexes(), [Index::Ids]);
        store
            .makes_indexes_anew(|| {})
            .expect_err("a key stands there twice");
        let made = store.append(vec![texts().swap_remove(40)]);
        let made = made.expect("the text is judged");
        assert!(
            !matches!(made[..], [Appended::New(_)]),
            "{start_of}: {made:?}"
        );
        store.close().expect("the store closes");
    }
}
