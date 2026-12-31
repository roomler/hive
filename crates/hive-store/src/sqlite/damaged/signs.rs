//! What is left of an event that the log lost, where neither the number of the events nor a row says so: a last write of which
//! a part did not reach the disk, page for page, and each sign alone, up to a person's word that an index may go.

use std::collections::BTreeSet;
use std::path::PathBuf;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_testkit::runner::home::Home;
use rusqlite::Connection;
use uuid::Uuid;

use super::tests::{
    Hurt, again, by_a_word, id_at, index_loses, limit, opened, read, rolled, row_goes,
    stops_at_once, texts, ways,
};
use super::*;
use crate::contract::{Appended, Reader as _, Scope, Stored, Writer as _};
use crate::sqlite::indexes::{Accepted, Disagrees, Index};
use crate::sqlite::{FILE, OpenError, Opened, SqliteStore};

/// The bytes of a page of the stores of these tests.
pub(super) const PAGE: usize = 4_096;

pub(super) fn file_of(home: &Home) -> PathBuf {
    home.folder().join(FILE)
}

/// Opens a store with what the opening found.
pub(super) fn opening(home: &Home) -> Result<Opened, OpenError> {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
    SqliteStore::open_for_a_test(home.folder(), made)
}

/// The whole log, as the start of the daemon takes it, which holds the indexes against it.
pub(super) fn whole(store: &SqliteStore) -> Vec<Stored> {
    let ahead = store.log_ahead();
    read(|at| ahead.read(&Scope::All, at, limit(50)).expect("it reads"))
}

/// Whether the entry of a change stands in one of the indexes, or in `changes`, where no row of the table does.
fn is_traced(store: &SqliteStore, change: i64) -> bool {
    let connection = &store.connection;
    let count = |sql: &str| {
        let count = connection.query_row(sql, [change], |row| row.get::<_, i64>(0));
        count.expect("it reads")
    };
    let entries = |index: Index| {
        count(&format!(
            "SELECT count(*) FROM ({}) WHERE change = ?1",
            index.entries()
        ))
    };
    count("SELECT count(*) FROM events NOT INDEXED WHERE change = ?1") == 0
        && (count("SELECT count(*) FROM changes WHERE change = ?1") > 0
            || Index::ALL.into_iter().any(|index| entries(index) > 0))
}

/// The bytes of the store of a home, closed, as a loss of power leaves them or as a close does.
pub(super) fn bytes(home: &Home, is_clean: bool) -> Vec<u8> {
    if !is_clean {
        stops_at_once(&file_of(home));
    }
    std::fs::read(file_of(home)).expect("the file reads")
}

/// The last write of a store wrote some pages, and any of them may stand on the disk as it was before. In each of these
/// cases, after a clean stop and after another one, the store is refused, or
///
/// - it says that something is damaged where the event of that write is not in the log and an index or `changes` still
///   names it, and where SQLite's check found something. No start makes an index anew then, and the next one says it too;
/// - each read gives what the log holds;
/// - it takes the next event, and holds it after another opening, whatever becomes of the lost one that is given again.
#[test]
fn a_part_of_the_last_write_that_is_lost_is_said_or_the_store_is_refused() {
    let mut texts = texts();
    texts.truncate(122);
    let next = texts.pop().expect("a text");
    let last = texts.pop().expect("a text");
    let lost = id_at(std::slice::from_ref(&last), 1);
    let change = 121;
    let (mut refused, mut told, mut whole_ones) = (0, 0, 0);
    for is_clean in [true, false] {
        let home = Home::new("damaged-last-write").expect("a home of the kit");
        let mut store = opened(&home).expect("the store opens");
        store.append(texts.clone()).expect("the texts are taken");
        store.close().expect("the store closes");
        let before = bytes(&home, is_clean);
        let mut store = opened(&home).expect("the store opens");
        store.append(vec![last.clone()]).expect("the text is taken");
        store.close().expect("the store closes");
        let after = bytes(&home, is_clean);
        assert_eq!(before.len(), after.len(), "no page is new");
        // The first page says how often the file was written, which nothing holds against the others.
        let written: Vec<usize> = (1..after.len() / PAGE)
            .filter(|page| {
                let page = page * PAGE..(page + 1) * PAGE;
                before[page.clone()] != after[page]
            })
            .collect();
        assert!((7..=9).contains(&written.len()), "{written:?}");
        for set in 0..1_u32 << written.len() {
            let what = format!("clean {is_clean}, the set {set:b} of {written:?}");
            let mut bytes = after.clone();
            for (at, page) in written.iter().enumerate() {
                if set & (1 << at) != 0 {
                    let page = page * PAGE..(page + 1) * PAGE;
                    bytes[page.clone()].copy_from_slice(&before[page]);
                }
            }
            std::fs::write(file_of(&home), &bytes).expect("the file is written");
            // A start that ends before it read the log, as where its port is taken, takes nothing from the next one.
            if let (false, Ok(ended)) = (is_clean, opening(&home)) {
                ended.store.close().expect("the store closes");
            }
            let found = match opening(&home) {
                Ok(found) => found,
                Err(error) => {
                    assert!(
                        matches!(error, OpenError::Damaged { .. }),
                        "{what}: {error}"
                    );
                    refused += 1;
                    continue;
                }
            };
            let is_wrong = (found.checked).is_some_and(|checked| !checked.problems.is_empty());
            let mut store = found.store;
            let count = store.damaged_rows();
            let log = whole(&store);
            let is_lost = !log.iter().any(|event| event.stated.id == lost);
            let is_told = is_wrong || (is_lost && is_traced(&store, change));
            assert!(count.count() > 0 || !is_told, "{what}: nothing is said");
            assert!(!is_lost || is_told || log.len() == 120, "{what}");
            told += u32::from(is_told);
            whole_ones += u32::from(!is_told);
            let of = &log.last().expect("an event").stated;
            for (way, events) in ways(&store, of) {
                // A read by an index that names the lost event gives what stands for it.
                let ids = |events: &[Stored]| -> Vec<Uuid> {
                    let there = events.iter().filter(|event| {
                        !is_lost || event.position.change().get() != change.unsigned_abs()
                    });
                    there.map(|event| event.stated.id).collect()
                };
                let of_it = |event: &&Stored| match way {
                    "a run" => event.stated.run == of.run,
                    "a session" => event.stated.session == of.session,
                    "a kind" | "some kinds" => event.stated.kind == of.kind,
                    "an id" => event.stated.id == of.id,
                    _ => true,
                };
                let held: Vec<Stored> = log.iter().filter(of_it).cloned().collect();
                assert_eq!(ids(&events), ids(&held), "{what}: {way}");
            }
            let made = store.makes_indexes_anew(|| {});
            assert!(
                made.is_err() || (is_clean && !is_told) || count.indexes().is_empty(),
                "{what}: made anew"
            );
            assert!(
                !is_told || !is_lost || is_traced(&store, change) || is_wrong,
                "{what}"
            );
            // The lost one again, which may be refused, and holds up no other.
            let _ = store.append(vec![last.clone()]);
            let taken = store.append(vec![next.clone()]);
            let taken = taken.unwrap_or_else(|error| panic!("{what}: {error}"));
            assert!(
                matches!(&taken[..], [Appended::New(_)]),
                "{what}: {taken:?}"
            );
            store.close().expect("the store closes");
            let store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
            let log = whole(&store);
            let next = id_at(std::slice::from_ref(&next), 1);
            let held = log.iter().filter(|event| event.stated.id == next).count();
            assert_eq!(held, 1, "{what}: the next event");
            // Given again, it may have come back, and nothing is lost any more.
            let is_back = log.iter().any(|event| event.stated.id == lost);
            if is_told && !is_back {
                assert!(
                    store.damaged_rows().count() > 0,
                    "{what}: the next start says nothing"
                );
            }
            store.close().expect("the store closes");
        }
    }
    println!("{refused} refused, {told} told, {whole_ones} whole");
    assert!(refused > 100 && told > 20 && whole_ones > 2);
}

/// Runs statements on the file of a closed store.
fn changes_file(home: &Home, sql: &str) {
    let connection = Connection::open(file_of(home)).expect("the file opens");
    connection
        .execute_batch(&format!("PRAGMA foreign_keys = OFF; {sql}"))
        .expect("the file changes");
    connection.close().expect("it closes");
}

/// A closed store of some events of the sample.
fn of_events(word: &str, events: usize) -> (Home, Vec<String>) {
    let mut texts = texts();
    texts.truncate(events + 1);
    let mut hurt = Hurt::new(word, BTreeMap::new());
    hurt.append(texts[..events].to_vec())
        .expect("the texts are taken");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    (home, texts)
}

/// How many entries an index has for a change.
fn entries_at(store: &SqliteStore, index: Index, change: i64) -> i64 {
    let sql = format!(
        "SELECT count(*) FROM ({}) WHERE change = ?1",
        index.entries()
    );
    let entries = store.connection.query_row(&sql, [change], |row| row.get(0));
    entries.expect("it reads")
}

/// The changes that count as rows that the table lost.
fn lost(store: &SqliteStore) -> Vec<u64> {
    let rows = store.damaged_rows().rows().into_iter();
    rows.filter(|row| row.why == NotRead::Lost)
        .map(|row| row.change.get())
        .collect()
}

/// The table lost an event that three indexes and `changes` still name, whether the store still counts it or its own row is
/// as old as the page of the table. Each start says so, and makes no index anew. Once a person says that this event may go, an
/// index is made anew, and nothing names the event any more, so that the next start makes the others anew by itself. The
/// same event is a new one after that.
#[test]
fn a_lost_event_that_is_named_leaves_the_log_by_a_persons_word_alone() {
    for is_counted in [true, false] {
        let (home, texts) = of_events("damaged-word", 64);
        row_goes(&file_of(&home), 40);
        if !is_counted {
            changes_file(&home, "UPDATE store SET held = held - 1");
        }
        let accepts = |change: u64| Accepted {
            events: BTreeSet::from([NonZeroU64::new(change).expect("a change")]),
            indexes: BTreeSet::new(),
        };
        for _ in 0..2 {
            let mut store = opened(&home).expect("the store opens");
            assert_eq!(whole(&store).len(), 63);
            let count = store.damaged_rows();
            assert_eq!((lost(&store), count.count()), (vec![40], 1), "{is_counted}");
            assert_eq!(count.disagree(), [], "{is_counted}");
            let why = store.makes_indexes_anew(|| {}).expect_err("it is named");
            assert!(why.to_string().contains("lost an event"), "{why}");
            for accepted in [Accepted::default(), accepts(41)] {
                let made = store.makes_index_anew(Index::Kinds, &accepted, || {});
                let why = made.expect_err("nobody said that it may go");
                assert!(why.to_string().contains("lost an event"), "{why}");
            }
            assert_eq!(entries_at(&store, Index::Kinds, 40), 1);
            store.close().expect("the store closes");
        }
        let mut store = opened(&home).expect("the store opens");
        let made = store.makes_index_anew(Index::Kinds, &accepts(40), || {});
        made.expect("the index is made anew");
        let of = |store: &SqliteStore| Index::ALL.map(|index| entries_at(store, index, 40));
        assert_eq!(of(&store), [0, 0, 1, 1], "the others stay");
        store.close().expect("the store closes");
        let mut store = opened(&home).expect("the store opens");
        whole(&store);
        assert_eq!(
            (lost(&store), store.damaged_rows().disagree()),
            (vec![], vec![])
        );
        store
            .makes_indexes_anew(|| {})
            .expect("nothing holds it back");
        assert_eq!(of(&store), [0; 4]);
        for _ in 0..2 {
            assert_eq!(whole(&store).len(), 63, "{is_counted}");
            assert_eq!(store.damaged_rows().count(), 0, "{is_counted}");
            assert_eq!(store.counts().expect("they read").held, 63);
            store.close().expect("the store closes");
            store = opened(&home).expect("the store opens");
        }
        let made = store.append(vec![texts[39].clone()]);
        assert!(matches!(
            &made.expect("it is taken")[..],
            [Appended::New(_)]
        ));
        assert_eq!((whole(&store).len(), store.damaged_rows().count()), (64, 0));
    }
}

/// Only `changes` still names an event that the table lost, and the row of the store is as old as the table: each start says
/// it, though every index is that of the log.
#[test]
fn an_event_that_only_its_change_names_counts_at_each_start() {
    let (home, _) = of_events("damaged-change", 64);
    row_goes(&file_of(&home), 40);
    changes_file(&home, "UPDATE store SET held = held - 1; REINDEX events;");
    for _ in 0..2 {
        let mut store = opened(&home).expect("the store opens");
        assert_eq!(whole(&store).len(), 63);
        assert_eq!((lost(&store), store.damaged_rows().count()), (vec![40], 1));
        assert_eq!(store.damaged_rows().indexes(), []);
        store.makes_indexes_anew(|| {}).expect("none is another");
        assert_eq!(store.damaged_rows().count(), 1);
        store.close().expect("the store closes");
    }
}

/// Nothing names an event that the table lost, and the row of the store still counts it. That counts, so no start makes another
/// index anew, though it is damaged as well.
#[test]
fn an_event_of_which_the_number_alone_is_left_keeps_a_damaged_index() {
    let (home, _) = of_events("damaged-number", 64);
    row_goes(&file_of(&home), 40);
    changes_file(
        &home,
        "DELETE FROM changes WHERE change = 40; REINDEX events;",
    );
    let connection = Connection::open(file_of(&home)).expect("the file opens");
    index_loses(&connection, &[10]);
    connection.close().expect("it closes");
    for _ in 0..2 {
        let mut store = opened(&home).expect("the store opens");
        assert_eq!(whole(&store).len(), 63);
        let count = store.damaged_rows();
        assert_eq!((lost(&store), count.count()), (vec![], 2));
        assert_eq!(
            (count.indexes(), count.disagree()),
            (vec![Index::Kinds], vec![])
        );
        let why = store.makes_indexes_anew(|| {}).expect_err("one is lost");
        assert!(why.to_string().contains("lost an event"), "{why}");
        assert_eq!(count.indexes(), [Index::Kinds]);
        store.close().expect("the store closes");
    }
}

/// Of the last write nothing reached the disk but its entry in the index of the kinds. After a stop that was not clean the store is
/// refused: the next event of that kind would get the same change, and the index would be that of the log again. After a clean
/// stop each start says that the index has more entries than the log, also once another event came, and leaves it as it is
/// until a person says that it may go. A person who was shown another difference said nothing of this one.
/// So it is where the index lacks more entries of the kind than it has too many, where another event took the change, and where
/// that one left it.
#[test]
fn an_entry_behind_the_last_change_is_a_sign_or_the_store_is_refused() {
    for lacks in [0, 3] {
        let (home, texts) = of_events("damaged-behind", 64);
        let kind = |text: &str| {
            serde_json::from_str::<serde_json::Value>(text).expect("JSON")["kind"].clone()
        };
        if lacks > 0 {
            let same = (1..64).filter(|change| kind(&texts[change - 1]) == kind(&texts[63]));
            let same: Vec<usize> = same.take(lacks).collect();
            assert_eq!(same.len(), lacks, "events of the kind of the lost one");
            let connection = Connection::open(file_of(&home)).expect("the file opens");
            index_loses(&connection, &same);
            connection.close().expect("it closes");
        }
        let more = 1 - i64::try_from(lacks).expect("a few");
        row_goes(&file_of(&home), 64);
        changes_file(
            &home,
            "DELETE FROM changes WHERE change = 64;
         UPDATE store SET held = held - 1, last = last - 1;
         REINDEX events_of_run; REINDEX events_of_session;",
        );
        let clean = std::fs::read(file_of(&home)).expect("the file reads");
        stops_at_once(&file_of(&home));
        let Err(OpenError::Damaged { problems, .. }) = opened(&home) else {
            panic!("the store opens, or is refused for another reason");
        };
        assert_eq!(
            problems,
            [
                "the last write did not reach the disk whole: the index of the kinds holds the change 64, and the row of the store names 63 as the last one"
            ]
        );
        std::fs::write(file_of(&home), &clean).expect("the file is written");
        let mut signs = BTreeSet::new();
        for start in 0..4 {
            let mut store = opened(&home).expect("the store opens");
            assert_eq!(whole(&store).len(), 63 + usize::from(start > 0));
            let count = store.damaged_rows();
            let disagree = count.disagree();
            assert!(
                matches!(
                    &disagree[..],
                    [Disagrees::More {
                        index: Index::Kinds,
                        entries,
                        ..
                    }] if *entries == more
                ),
                "{lacks}, {start}: {disagree:?}"
            );
            assert!(lost(&store).is_empty(), "{lacks}, {start}");
            assert!(count.count() > 0, "{lacks}, {start}");
            let why = store.makes_indexes_anew(|| {}).expect_err("it is a sign");
            let says = match lacks {
                0 => "more entries than the log",
                _ => "holds an entry that no event of the log has",
            };
            assert!(why.to_string().contains(says), "{lacks}, {start}: {why}");
            signs.extend(disagree);
            // Another kind than that of the lost event, whose change the first of these takes.
            let other = texts[..63]
                .iter()
                .find(|text| kind(text) != kind(&texts[63]));
            let other = other.expect("another kind");
            let id = id_at(std::slice::from_ref(other), 1).to_string();
            let other = other.replacen(&id, &format!("00000000{}", &id[8..]), 1);
            // It comes again after the second start, so that it leaves the change that it took.
            match start {
                0 => {
                    let made = store.append(vec![other]).expect("it is taken");
                    let [Appended::New(position)] = &made[..] else {
                        panic!("{made:?}");
                    };
                    assert_eq!(position.change().get(), 64);
                }
                1 => {
                    let made = store.append(again(&other).to_vec()).expect("it is taken");
                    let is_replaced = |made: &Appended| matches!(made, Appended::Replaced { .. });
                    assert!(made.iter().any(is_replaced), "{made:?}");
                    let left = "SELECT count(*) FROM moved WHERE change = 64";
                    let left = (store.connection).query_row(left, [], |row| row.get::<_, i64>(0));
                    assert_eq!(left.expect("it reads"), 1);
                }
                _ => {}
            }
            store.close().expect("the store closes");
        }
        assert_eq!(signs.len(), 1, "it is the same one at each start");
        let mut store = opened(&home).expect("the store opens");
        let one = *signs.first().expect("one");
        let Disagrees::More {
            index,
            entries,
            sum,
        } = one
        else {
            panic!("{one:?}");
        };
        let accepts = |of: Disagrees| Accepted {
            events: BTreeSet::new(),
            indexes: BTreeSet::from([of]),
        };
        let another = Disagrees::More {
            index,
            entries,
            sum: sum ^ 1,
        };
        let made = store.makes_index_anew(index, &accepts(another), || {});
        made.expect_err("it is another one");
        let made = store.makes_index_anew(index, &accepts(one), || {});
        made.expect("a person said so");
        whole(&store);
        assert_eq!(store.damaged_rows().count(), 0);
    }
}

/// An index lacks the entry of one event and holds one behind the last change, so it has as many as the log has events. After a
/// clean stop the one that is of no event is a sign still, at each start.
#[test]
fn an_entry_of_no_event_is_a_sign_where_the_index_lacks_another() {
    let (home, _) = of_events("damaged-as-many-behind", 64);
    let connection = Connection::open(file_of(&home)).expect("the file opens");
    index_loses(&connection, &[10]);
    connection.close().expect("it closes");
    row_goes(&file_of(&home), 64);
    changes_file(
        &home,
        "DELETE FROM changes WHERE change = 64;
         UPDATE store SET held = held - 1, last = last - 1;
         REINDEX events_of_run; REINDEX events_of_session;",
    );
    for _ in 0..2 {
        let mut store = opened(&home).expect("the store opens");
        assert_eq!(whole(&store).len(), 63);
        let count = store.damaged_rows();
        let disagree = count.disagree();
        assert!(
            matches!(
                disagree[..],
                [Disagrees::More {
                    index: Index::Kinds,
                    entries: 0,
                    ..
                }]
            ),
            "{disagree:?}"
        );
        assert!(count.count() > 0);
        let why = store.makes_indexes_anew(|| {}).expect_err("it is a sign");
        assert!(
            why.to_string().contains("that no event of the log has"),
            "{why}"
        );
        store.close().expect("the store closes");
    }
}

/// The lowest pages of an index of a closed store, each with how many entries it has and where it begins in the file.
fn leaves_of(home: &Home, index: &str) -> Vec<(usize, usize)> {
    let connection = Connection::open(file_of(home)).expect("the file opens");
    let sql = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
    let root = connection.query_row(sql, [index], |row| row.get::<_, i64>(0));
    let root = usize::try_from(root.expect("it is there")).expect("a page");
    connection.close().expect("it closes");
    let bytes = std::fs::read(file_of(home)).expect("the file reads");
    let two = |at: usize| usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]));
    let over = (root - 1) * PAGE;
    assert_eq!(bytes[over], 2, "a page over others");
    let leaves = (0..two(over + 3)).map(|cell| {
        let cell = over + two(over + 12 + 2 * cell);
        (two(cell) << 16 | two(cell + 2)) * PAGE - PAGE
    });
    leaves.map(|leaf| (two(leaf + 3), leaf)).collect()
}

/// A disk writes one page of a closed store a second time, in the place of another one.
fn page_twice(home: &Home, page: usize, over: usize) {
    let mut bytes = std::fs::read(file_of(home)).expect("the file reads");
    assert_ne!(bytes[page..][..PAGE], bytes[over..][..PAGE]);
    bytes.copy_within(page..page + PAGE, over);
    std::fs::write(file_of(home), &bytes).expect("the file is written");
}

/// A page of the index of the kinds is there twice, in the place of one with fewer entries. Each entry is one of an event that
/// the log holds, and there are more of them than events. The entries that the other page held are gone, and nobody can say
/// what they were: it is a sign at each start.
#[test]
fn an_index_that_names_events_twice_is_a_sign_where_it_has_more_entries() {
    let (home, _) = of_events("damaged-twice", 1_000);
    let leaves = leaves_of(&home, "events_of_kind");
    let (few, many) = (leaves.iter().min(), leaves.iter().max());
    let (few, many) = (*few.expect("a leaf"), *many.expect("a leaf"));
    assert!(many.0 > few.0, "{leaves:?}");
    page_twice(&home, many.1, few.1);
    let more = i64::try_from(many.0 - few.0).expect("a small number");
    for _ in 0..2 {
        let mut store = opened(&home).expect("the store opens");
        assert_eq!(whole(&store).len(), 1_000);
        let count = store.damaged_rows();
        let disagree = count.disagree();
        assert!(
            matches!(
                disagree[..],
                [Disagrees::More { index: Index::Kinds, entries, .. }] if entries == more
            ),
            "{more}: {disagree:?}"
        );
        assert!(lost(&store).is_empty());
        let why = store.makes_indexes_anew(|| {}).expect_err("it is a sign");
        assert!(
            why.to_string().contains("more entries than the log"),
            "{why}"
        );
        store.close().expect("the store closes");
    }
}

/// An index names another kind for an event, whose own entry it lacks. The entry may be that of a lost event that stood at
/// the change before, so each start counts it and leaves it to a person's word, whatever the stop before was.
#[test]
fn an_entry_that_the_row_of_its_change_does_not_say_waits_for_a_persons_word() {
    for is_clean in [true, false] {
        let (home, _) = of_events("damaged-renamed", 64);
        changes_file(
            &home,
            "DROP INDEX events_of_kind;
             CREATE INDEX events_of_kind ON events (CASE change WHEN 10 THEN 'run.stopped' ELSE kind END);
             PRAGMA writable_schema = ON;
             UPDATE sqlite_schema SET sql = 'CREATE INDEX events_of_kind ON events (kind)' WHERE name = 'events_of_kind';
             PRAGMA writable_schema = OFF;",
        );
        if !is_clean {
            stops_at_once(&file_of(&home));
        }
        let mut found = BTreeSet::new();
        for _ in 0..2 {
            let mut store = opened(&home).expect("the store opens");
            assert_eq!(whole(&store).len(), 64);
            let count = store.damaged_rows();
            let disagree = count.disagree();
            assert!(
                matches!(
                    disagree[..],
                    [Disagrees::More {
                        index: Index::Kinds,
                        entries: 0,
                        ..
                    }]
                ),
                "{disagree:?}"
            );
            let why = store.makes_indexes_anew(|| {}).expect_err("it is a sign");
            let says = "holds an entry that no event of the log has";
            assert!(why.to_string().contains(says), "{why}");
            assert_eq!((lost(&store).len(), count.count()), (0, 1));
            found.extend(disagree);
            store.close().expect("the store closes");
        }
        assert_eq!(found.len(), 1, "it is the same one at each start");
        let mut store = opened(&home).expect("the store opens");
        whole(&store);
        let accepted = Accepted {
            events: BTreeSet::new(),
            indexes: found,
        };
        let made = store.makes_index_anew(Index::Kinds, &accepted, || {});
        made.expect("a person said so");
        assert_eq!(store.damaged_rows().count(), 0);
        store.close().expect("the store closes");
        let store = opened(&home).expect("the store opens");
        whole(&store);
        assert_eq!(store.damaged_rows().count(), 0, "it stays so");
    }
}

/// A page of an index is there twice, in the place of another one with as many entries. SQLite's check finds nothing, and each
/// entry is one that a row of the table says.
fn as_many_entries(home: &Home) -> Index {
    let of = [
        (Index::Runs, "events_of_run"),
        (Index::Sessions, "events_of_session"),
        (Index::Ids, "sqlite_autoindex_events_1"),
        (Index::Kinds, "events_of_kind"),
    ];
    for (index, name) in of {
        let leaves = leaves_of(home, name);
        for (at, (entries, over)) in leaves.iter().enumerate() {
            let same = leaves[..at].iter().find(|(of, _)| of == entries);
            if let Some((_, page)) = same {
                page_twice(home, *page, *over);
                return index;
            }
        }
    }
    panic!("no index has two pages with as many entries");
}

/// An index lacks entries and has as many others twice. After a clean stop the start makes it anew, as it says nothing that the
/// table does not say. After another stop the last write may be lost with what it lacks: each start counts it, and leaves it to
/// a person's word.
#[test]
fn an_index_that_differs_after_a_stop_that_was_not_clean_waits_for_a_persons_word() {
    for is_clean in [true, false] {
        let (home, _) = of_events("damaged-as-many", 1_000);
        let hurt = as_many_entries(&home);
        if !is_clean {
            stops_at_once(&file_of(&home));
        }
        let mut stopped = BTreeSet::new();
        for _ in 0..2 {
            let mut store = opened(&home).expect("the store opens");
            assert_eq!(whole(&store).len(), 1_000);
            let count = store.damaged_rows();
            let made = store.makes_indexes_anew(|| {});
            if is_clean {
                made.expect("nothing speaks against it");
                assert_eq!(count.count(), 0);
            } else {
                let why = made.expect_err("the last write may be lost").to_string();
                assert!(why.contains("after a stop that was not clean"), "{why}");
                assert!(why.contains("cannot rule it out"), "{why}");
                let disagree = count.disagree();
                assert!(
                    matches!(
                        disagree[..],
                        [Disagrees::Stopped { index, entries: 0, .. }] if index == hurt
                    ),
                    "{disagree:?}"
                );
                assert!(count.count() > 0);
                stopped.extend(disagree);
            }
            store.close().expect("the store closes");
        }
        if is_clean {
            continue;
        }
        let mut store = opened(&home).expect("the store opens");
        whole(&store);
        assert_eq!(stopped.len(), 1, "it is the same one at each start");
        let accepted = Accepted {
            events: BTreeSet::new(),
            indexes: stopped,
        };
        let made = store.makes_index_anew(hurt, &accepted, || {});
        made.expect("a person said so");
        assert_eq!(store.damaged_rows().count(), 0);
        store.close().expect("the store closes");
        let store = opened(&home).expect("the store opens");
        whole(&store);
        assert_eq!(store.damaged_rows().count(), 0, "it stays so");
    }
}

/// The program stopped without a close, and an index differs from the log in a way that SQLite's check does not see. Starts that
/// end before they read the whole log, as where the port is taken, leave the mark of that stop as it is: the one that reads the
/// log counts the index, and leaves it to a person's word. So it is after a read of a part of the log.
#[test]
fn a_start_that_ends_before_it_read_the_log_leaves_the_index_to_a_persons_word() {
    for starts in 1..=3 {
        let (home, _) = of_events("damaged-ended-early", 1_000);
        as_many_entries(&home);
        stops_at_once(&file_of(&home));
        for start in 0..starts {
            let found = opening(&home).expect("the store opens");
            assert!(found.checked.is_some(), "the start {start} checks the file");
            if start == 1 {
                let ahead = found.store.log_ahead();
                let page = ahead.read(&Scope::All, None, limit(10));
                assert!(page.expect("it reads").more, "the log goes on");
            }
            assert_eq!(found.store.damaged_rows().count(), 0, "nobody knows it yet");
            found.store.close().expect("the store closes");
        }
        let found = opening(&home).expect("the store opens");
        assert!(found.checked.is_some(), "after {starts} starts");
        let mut store = found.store;
        whole(&store);
        let why = store.makes_indexes_anew(|| {});
        let why = why.expect_err("the last write may be lost").to_string();
        assert!(why.contains("after a stop that was not clean"), "{why}");
        assert!(store.damaged_rows().count() > 0);
        store.close().expect("the store closes");
    }
}

/// A disk lost the last writes of some pages of an index, so it names events at changes that they left: they came again since, or
/// a roll-up removed them, or both. An index alone never says that an event is lost, so none counts as one. The index waits for a
/// person's word at each start, as nobody can say of what its entries are.
#[test]
fn a_page_of_an_index_from_before_names_no_lost_event() {
    for (comes_again, is_rolled) in [(true, false), (false, true), (true, true)] {
        for (index, name) in [
            (Index::Kinds, "events_of_kind"),
            (Index::Runs, "events_of_run"),
            (Index::Ids, "sqlite_autoindex_events_1"),
        ] {
            let what = format!("came again {comes_again}, rolled up {is_rolled}, {name}");
            let (texts, roll, _) = rolled();
            let roll = roll();
            let steps: BTreeSet<Uuid> = roll.steps.iter().copied().collect();
            let home = Home::new("damaged-page-before").expect("a home of the kit");
            let mut store = opened(&home).expect("the store opens");
            store.append(texts.clone()).expect("the texts are taken");
            store.close().expect("the store closes");
            let leaves = leaves_of(&home, name);
            let before = std::fs::read(file_of(&home)).expect("the file reads");
            let mut store = opened(&home).expect("the store opens");
            if comes_again {
                let is_one = |(at, _): &(usize, &String)| match is_rolled {
                    true => steps.contains(&id_at(&texts, *at as u64 + 1)),
                    false => at % 90 == 0,
                };
                for (_, text) in texts.iter().enumerate().filter(is_one) {
                    let made = store.append(again(text).to_vec()).expect("it is taken");
                    let is_replaced = |made: &Appended| matches!(made, Appended::Replaced { .. });
                    assert!(made.iter().any(is_replaced), "{what}: {made:?}");
                }
            }
            if is_rolled {
                let rolled = store.roll_up(roll).expect("the turn is rolled up");
                assert!(rolled.removed > 2, "{what}");
            }
            let held = store.counts().expect("they read").held;
            store.close().expect("the store closes");
            let still: BTreeSet<usize> = leaves_of(&home, name).iter().map(|(_, at)| *at).collect();
            let mut bytes = std::fs::read(file_of(&home)).expect("the file reads");
            let mut old = 0;
            for (_, page) in leaves.iter().filter(|(_, page)| still.contains(page)) {
                let page = *page..page + PAGE;
                if bytes[page.clone()] != before[page.clone()] {
                    bytes[page.clone()].copy_from_slice(&before[page]);
                    old += 1;
                }
            }
            assert!(old > 0, "{what}");
            std::fs::write(file_of(&home), &bytes).expect("the file is written");
            for start in 0..2 {
                let mut store = opened(&home).expect("the store opens");
                assert_eq!(whole(&store).len() as u64, held, "{what}, {start}");
                let count = store.damaged_rows();
                let disagree = count.disagree();
                assert!(
                    matches!(disagree[..], [Disagrees::More { index: of, .. }] if of == index),
                    "{what}, {start}: {disagree:?}"
                );
                assert!(lost(&store).is_empty(), "{what}, {start}");
                let why = store.makes_indexes_anew(|| {}).expect_err("nobody said so");
                let why = why.to_string();
                assert!(why.contains("cannot rule it out"), "{what}, {start}: {why}");
                store.close().expect("the store closes");
            }
            let mut store = opened(&home).expect("the store opens");
            whole(&store);
            by_a_word(&mut store).expect("a person said so");
            whole(&store);
            assert_eq!(store.damaged_rows().count(), 0, "{what}");
        }
    }
}

/// SQLite refuses a page of an index. After a clean stop the store opens, says so at each start, and no word has it made anew,
/// while every read gives each event and an append is taken. After another stop it is refused.
#[test]
fn an_index_with_a_page_that_sqlite_refuses_stays_as_it_is() {
    let (home, texts) = of_events("damaged-zeros", 1_000);
    let root = {
        let connection = Connection::open(file_of(&home)).expect("the file opens");
        let sql = "SELECT rootpage FROM sqlite_schema WHERE name = 'events_of_kind'";
        let root = connection.query_row(sql, [], |row| row.get::<_, i64>(0));
        usize::try_from(root.expect("it is there")).expect("a page")
    };
    let mut bytes = std::fs::read(file_of(&home)).expect("the file reads");
    let at = (root - 1) * PAGE;
    assert_eq!(bytes[at], 2, "a page over others");
    let cell = at + usize::from(u16::from_be_bytes([bytes[at + 12], bytes[at + 13]]));
    let leaf = u32::from_be_bytes([
        bytes[cell],
        bytes[cell + 1],
        bytes[cell + 2],
        bytes[cell + 3],
    ]);
    let leaf = (usize::try_from(leaf).expect("a page") - 1) * PAGE;
    bytes[leaf..leaf + PAGE].fill(0);
    std::fs::write(file_of(&home), &bytes).expect("the file is written");
    let unread = Disagrees::Unread {
        index: Index::Kinds,
    };
    for start in 0..2 {
        let mut store = opened(&home).expect("the store opens");
        let log = whole(&store);
        assert_eq!(log.len(), 1_000 + start);
        let count = store.damaged_rows();
        assert_eq!(
            (count.disagree(), count.indexes()),
            (vec![unread], vec![Index::Kinds])
        );
        assert!(count.count() > 0);
        store
            .makes_indexes_anew(|| {})
            .expect_err("a page is refused");
        let accepted = Accepted {
            events: BTreeSet::new(),
            indexes: BTreeSet::from([unread]),
        };
        let made = store.makes_index_anew(Index::Kinds, &accepted, || {});
        let why = made.expect_err("a page is refused").to_string();
        assert!(why.contains("SQLite refuses a page"), "{why}");
        let of = log.iter().map(|event| &event.stated);
        let mut of = of.filter(|of| of.run.is_some() && of.session.is_some());
        let of = of.next().expect("an event of a run");
        for (way, events) in ways(&store, of) {
            assert!(events.iter().any(|event| event.stated.id == of.id), "{way}");
        }
        if start == 0 {
            let made = store.append(vec![texts[1_000].clone()]);
            assert!(matches!(
                &made.expect("it is taken")[..],
                [Appended::New(_)]
            ));
        }
        store.close().expect("the store closes");
    }
    stops_at_once(&file_of(&home));
    assert!(matches!(opened(&home), Err(OpenError::Damaged { .. })));
}

/// The last write of a whole store was none, an event that came again, or a roll-up. It opens after a clean stop and after
/// another one with nothing counted, and an index of it that lost entries is made anew after a clean stop: what came again and
/// what a roll-up removed is no sign of a lost event. Where the row of the store is as old as the write before, it is refused
/// after either stop.
#[test]
fn a_whole_last_write_is_no_sign_whatever_it_was() {
    let (texts, roll, _) = rolled();
    for write in ["none", "again", "a roll-up"] {
        for is_clean in [true, false] {
            let what = format!("{write}, clean {is_clean}");
            let home = Home::new("damaged-whole-write").expect("a home of the kit");
            let mut store = opened(&home).expect("the store opens");
            if write != "none" {
                store.append(texts.clone()).expect("the texts are taken");
                for with in ["", "zz"] {
                    let text =
                        texts[39].replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1);
                    store.append(vec![text]).expect("the text is taken");
                }
            }
            if write == "a roll-up" {
                assert!(
                    store
                        .roll_up(roll())
                        .expect("the turn is rolled up")
                        .removed
                        > 0
                );
            }
            store.close().expect("the store closes");
            if !is_clean {
                stops_at_once(&file_of(&home));
            }
            let store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
            let held = whole(&store).len();
            assert_eq!(store.damaged_rows().count(), 0, "{what}");
            store.close().expect("the store closes");
            if write == "none" {
                continue;
            }
            let connection = Connection::open(file_of(&home)).expect("the file opens");
            index_loses(&connection, &[10, 20, 2_001]);
            connection.close().expect("it closes");
            let mut store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(whole(&store).len(), held, "{what}");
            assert_eq!(store.damaged_rows().indexes(), [Index::Kinds], "{what}");
            assert_eq!(store.damaged_rows().disagree(), [], "{what}");
            let made = store.makes_indexes_anew(|| {});
            made.unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(store.damaged_rows().count(), 0, "{what}");
            store.close().expect("the store closes");
            changes_file(&home, "UPDATE store SET last = last - 1");
            if !is_clean {
                stops_at_once(&file_of(&home));
            }
            let whole = std::fs::read(file_of(&home)).expect("the file reads");
            for (table, lost) in [("changes", "events"), ("events", "changes")] {
                std::fs::write(file_of(&home), &whole).expect("the file is written");
                let last = format!("SELECT max(change) FROM {lost}");
                changes_file(
                    &home,
                    &format!("DELETE FROM {lost} WHERE change = ({last})"),
                );
                let Err(error) = opened(&home) else {
                    panic!("{what}, {table}: the store opens");
                };
                let says = format!(
                    "the last write did not reach the disk whole: the table {table} holds the change"
                );
                assert!(error.to_string().contains(&says), "{what}: {error}");
            }
        }
    }
}
