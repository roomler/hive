//! An event that the store counts and the log does not give, of which neither the table nor `changes` says anything any more:
//! the indexes that still name it say which one it is, and a person can let it go.

use core::ops::Range;

use hive_testkit::runner::home::Home;
use rusqlite::Connection;

use super::signs::{PAGE, file_of, whole};
use super::tests::{Hurt, again, by_a_word, id_at, opened, stops_at_once, texts};
use super::*;
use crate::contract::{Appended, Writer as _};
use crate::sqlite::SqliteStore;
use crate::sqlite::indexes::{Disagrees, Index};

/// Each index with its name in the schema.
const NAMES: [(Index, &str); 4] = [
    (Index::Ids, "sqlite_autoindex_events_1"),
    (Index::Kinds, "events_of_kind"),
    (Index::Runs, "events_of_run"),
    (Index::Sessions, "events_of_session"),
];

/// A closed store of 64 events, and one more that it does not hold.
fn of_events() -> (Home, Vec<String>) {
    let mut texts = texts();
    texts.truncate(65);
    let mut hurt = Hurt::new("damaged-number-named", BTreeMap::new());
    hurt.append(texts[..64].to_vec())
        .expect("the texts are taken");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    (home, texts)
}

/// Where the page of an index stands in the closed file. Each is one page.
fn page_of(home: &Home, index: Index) -> Range<usize> {
    let connection = Connection::open(file_of(home)).expect("the file opens");
    let (_, name) = (NAMES.into_iter().find(|(of, _)| *of == index)).expect("it is one of four");
    let root = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
    let root = connection.query_row(root, [name], |row| row.get::<_, i64>(0));
    let root = usize::try_from(root.expect("the index is there")).expect("a page");
    connection.close().expect("it closes");
    let page = (root - 1) * PAGE..root * PAGE;
    let bytes = std::fs::read(file_of(home)).expect("the file reads");
    assert_eq!(bytes[page.start], 10, "{name} is one page");
    page
}

/// Runs statements on the closed file, and then gives some indexes the page back that they had before.
fn changes_but(home: &Home, sql: &str, kept: &[Index]) {
    let before = std::fs::read(file_of(home)).expect("the file reads");
    let connection = Connection::open(file_of(home)).expect("the file opens");
    let made = connection.execute_batch(&format!("PRAGMA foreign_keys = OFF; {sql}"));
    made.expect("the file changes");
    connection.close().expect("it closes");
    let mut after = std::fs::read(file_of(home)).expect("the file reads");
    for page in kept.iter().map(|index| page_of(home, *index)) {
        after[page.clone()].copy_from_slice(&before[page]);
    }
    std::fs::write(file_of(home), &after).expect("the file is written");
}

/// The page of an index is again as it was in an older file of the store.
fn comes_back(home: &Home, before: &[u8], index: Index) {
    let page = page_of(home, index);
    let mut after = std::fs::read(file_of(home)).expect("the file reads");
    after[page.clone()].copy_from_slice(&before[page]);
    std::fs::write(file_of(home), &after).expect("the file is written");
}

/// The table and `changes` lose what they held at some changes. The store counts it still.
fn goes(changes: &[u64]) -> String {
    let changes: Vec<String> = changes.iter().map(u64::to_string).collect();
    let of = changes.join(", ");
    format!(
        "DELETE FROM events WHERE change IN ({of}); DELETE FROM changes WHERE change IN ({of});"
    )
}

/// A start, with the changes of the lost events that count, those that nothing names, and the indexes that differ.
fn start(home: &Home) -> (SqliteStore, Vec<u64>, u64, Vec<Disagrees>) {
    let store = opened(home).unwrap_or_else(|error| panic!("the store opens: {error}"));
    whole(&store);
    let rows = store.damaged_rows();
    let named = rows.rows().into_iter();
    let named = named.filter(|row| row.why == NotRead::Lost);
    let named = named.map(|row| row.change.get()).collect();
    (store, named, rows.missing(), rows.disagree())
}

/// Nothing counts at this start and at the next one, and the store holds so many events.
fn is_whole(home: &Home, held: u64, what: &str) {
    for start in 0..2 {
        let store = opened(home).unwrap_or_else(|error| panic!("{what}: {error}"));
        assert_eq!(whole(&store).len() as u64, held, "{what}, {start}");
        let rows = store.damaged_rows();
        assert_eq!((rows.count(), rows.indexes()), (0, vec![]), "{what}");
        assert_eq!(rows.disagree(), [], "{what}, {start}");
        let says = "SELECT held FROM store";
        let says = (store.connection).query_row(says, [], |row| row.get::<_, i64>(0));
        assert_eq!(
            says.expect("it reads"),
            i64::try_from(held).expect("few"),
            "{what}"
        );
        store.close().expect("the store closes");
    }
}

/// One, two, three or all four indexes still name an event that the store counts and that nothing else says anything of. It
/// counts as one lost event with its change, as many as are missing, and a start makes no index anew. One word of a person ends
/// it. The same event is a new one after that, and the next loss that nothing but `changes` names is told as before.
#[test]
fn an_event_that_is_missing_is_the_one_that_an_index_names() {
    for kept in 1..1_u32 << NAMES.len() {
        let of = NAMES.into_iter().enumerate();
        let kept: Vec<Index> = (of.filter(|(at, _)| kept & (1 << at) != 0))
            .map(|(_, (index, _))| index)
            .collect();
        for is_clean in [true, false] {
            let what = format!("{kept:?}, clean {is_clean}");
            let (home, texts) = of_events();
            changes_but(&home, &goes(&[40]), &kept);
            if !is_clean {
                stops_at_once(&file_of(&home));
            }
            for _ in 0..2 {
                let (mut store, named, missing, disagree) = start(&home);
                assert_eq!((named, missing), (vec![40], 0), "{what}");
                assert!(
                    (disagree.iter())
                        .all(|of| !is_clean && matches!(of, Disagrees::Stopped { .. })),
                    "{what}: {disagree:?}"
                );
                let rows = store.damaged_rows();
                assert_eq!(rows.unknown(), 1, "{what}: one event is missing");
                if kept.contains(&Index::Ids) {
                    assert_eq!(rows.rows()[0].stated.id, id_at(&texts, 40), "{what}");
                }
                let why = store.makes_indexes_anew(|| {}).expect_err("it is named");
                assert!(why.to_string().contains("lost an event"), "{what}: {why}");
                store.close().expect("the store closes");
            }
            let (mut store, ..) = start(&home);
            by_a_word(&mut store).unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!(store.damaged_rows().count(), 0, "{what}");
            store.close().expect("the store closes");
            is_whole(&home, 63, &what);
            let mut store = opened(&home).expect("the store opens");
            let made = store.append(vec![texts[39].clone()]).expect("it is taken");
            assert!(matches!(made[..], [Appended::New(_)]), "{what}: {made:?}");
            store.close().expect("the store closes");
            is_whole(&home, 64, &what);

            changes_but(
                &home,
                "DELETE FROM events WHERE change = 50; UPDATE store SET held = held - 1;",
                &[],
            );
            let (store, named, missing, _) = start(&home);
            assert_eq!((named, missing), (vec![50], 0), "{what}: the next loss");
            store.close().expect("the store closes");
        }
    }
}

/// No more changes that indexes alone name are lost events than are missing: first those that `changes` names, then those that
/// the most indexes name, then the newest. Whatever else an index names is a difference of it, and the same word covers it.
#[test]
fn no_more_events_are_named_than_are_missing() {
    let more = |index: Index| move |of: &Disagrees| matches!(of, Disagrees::More { index: at, .. } if *at == index);
    // What goes with its entry in `changes`, what is gone from all but the index of the kinds, how many the store holds, what is
    // named and what is missing beside it.
    for (lost, of_kinds, held, named, missing) in [
        (&[40, 50][..], &[][..], 62, &[][..], 0),
        (&[40, 50], &[], 63, &[50], 0),
        (&[40, 50], &[], 64, &[40, 50], 0),
        (&[40, 50], &[50], 63, &[40], 0),
        (&[40, 50], &[40], 63, &[50], 0),
        (&[40, 50, 55], &[55], 63, &[40, 50], 0),
        (&[40], &[], 65, &[40], 1),
    ] {
        let what = format!("{lost:?}, {of_kinds:?} in one index, {held} held");
        let (home, _) = of_events();
        // The other indexes name nothing of what the one of the kinds alone is to name.
        changes_but(&home, &goes(of_kinds), &[Index::Kinds]);
        let rest: Vec<u64> = (lost.iter().copied())
            .filter(|change| !of_kinds.contains(change))
            .collect();
        let set = format!("UPDATE store SET held = {held};");
        changes_but(
            &home,
            &format!("{} {set}", goes(&rest)),
            &[Index::Kinds, Index::Runs],
        );
        for _ in 0..2 {
            let (mut store, now, still, disagree) = start(&home);
            assert_eq!((now, still), (named.to_vec(), missing), "{what}");
            let is_more = named.len() < lost.len();
            assert_eq!(disagree.iter().any(more(Index::Kinds)), is_more, "{what}");
            let why = store.makes_indexes_anew(|| {}).expect_err("it counts");
            let is_lost = why.to_string().contains("lost an event");
            assert_eq!(is_lost, !named.is_empty(), "{what}: {why}");
            store.close().expect("the store closes");
        }
        let (mut store, ..) = start(&home);
        let made = by_a_word(&mut store);
        // Of an event of which the number alone is left there is nothing that a person could let go.
        assert_eq!(made.is_err(), missing > 0, "{what}: {made:?}");
        store.close().expect("the store closes");
        if missing == 0 {
            is_whole(&home, 64 - lost.len() as u64, &what);
        }
    }
}

/// An event that `changes` names still is one of the missing ones, so an index alone names one less.
#[test]
fn an_event_that_its_change_names_is_the_first_of_the_missing_ones() {
    for (held, named) in [(63, &[40][..]), (64, &[40, 50])] {
        let (home, _) = of_events();
        changes_but(&home, &goes(&[50]), &[Index::Kinds]);
        let sql = format!("DELETE FROM events WHERE change = 40; UPDATE store SET held = {held};");
        changes_but(&home, &sql, &[Index::Kinds]);
        let (mut store, now, missing, disagree) = start(&home);
        assert_eq!((&now[..], missing), (named, 0), "{held}");
        assert_eq!(
            disagree.is_empty(),
            named.len() == 2,
            "{held}: {disagree:?}"
        );
        by_a_word(&mut store).expect("a person said so");
        store.close().expect("the store closes");
        is_whole(&home, 62, &format!("{held} held"));
    }
}

/// A page of an index names the event that is missing, and a newer change that its event left as it came again. The store has a
/// note of that one, so it is none of the missing ones, and the index is one that differs.
#[test]
fn a_change_that_an_event_left_is_none_of_the_missing_ones() {
    let (home, texts) = of_events();
    let before = std::fs::read(file_of(&home)).expect("the file reads");
    let mut store = opened(&home).expect("the store opens");
    let made = store.append(again(&texts[49]).to_vec());
    let made = made.expect("it is taken");
    let is_replaced = |made: &Appended| matches!(made, Appended::Replaced { .. });
    assert!(made.iter().any(is_replaced), "{made:?}");
    store.close().expect("the store closes");
    changes_but(&home, &goes(&[40]), &[]);
    comes_back(&home, &before, Index::Kinds);
    for _ in 0..2 {
        let (store, named, missing, disagree) = start(&home);
        assert_eq!((named, missing), (vec![40], 0));
        assert!(!disagree.is_empty(), "the page names the change 50 too");
        store.close().expect("the store closes");
    }
    let (mut store, ..) = start(&home);
    by_a_word(&mut store).expect("a person said so");
    store.close().expect("the store closes");
    is_whole(&home, 63, "a page from before");
}

/// The row of the store is the one from before the last change, and the table lost that change and an older one. The number of
/// that row counts the older one alone, so an index that names both names no more than that one as lost.
#[test]
fn a_change_behind_the_last_one_is_none_of_the_missing_ones() {
    let (home, texts) = of_events();
    let sql = format!("{} UPDATE store SET last = 63, held = 63;", goes(&[40, 64]));
    changes_but(&home, &sql, &[Index::Kinds]);
    for _ in 0..2 {
        let (store, named, missing, disagree) = start(&home);
        assert_eq!((named, missing), (vec![40], 0));
        assert!(!disagree.is_empty(), "the index names the change 64 too");
        store.close().expect("the store closes");
    }
    let (mut store, ..) = start(&home);
    by_a_word(&mut store).expect("a person said so");
    store.close().expect("the store closes");
    is_whole(&home, 62, "the row of the store is an older one");
    let mut store = opened(&home).expect("the store opens");
    let made = store.append(vec![texts[63].clone()]).expect("it is taken");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    store.close().expect("the store closes");
    is_whole(&home, 63, "the next change");
}

/// The page of an index is the one from before the last append. It lacks the entry of that and names two events that are gone, of
/// which the store counts one, so it has as many entries as if it named that one alone. The other is still a difference.
#[test]
fn an_entry_that_is_left_is_a_difference_though_the_number_agrees() {
    let (home, texts) = of_events();
    let before = std::fs::read(file_of(&home)).expect("the file reads");
    let mut store = opened(&home).expect("the store opens");
    store.append(vec![texts[64].clone()]).expect("it is taken");
    store.close().expect("the store closes");
    let sql = format!("{} UPDATE store SET held = 64;", goes(&[40, 50]));
    changes_but(&home, &sql, &[]);
    comes_back(&home, &before, Index::Kinds);
    for _ in 0..2 {
        let (store, named, missing, disagree) = start(&home);
        assert_eq!((named, missing), (vec![50], 0));
        assert!(!disagree.is_empty(), "the page names the change 40 too");
        store.close().expect("the store closes");
    }
    let (mut store, ..) = start(&home);
    by_a_word(&mut store).expect("a person said so");
    store.close().expect("the store closes");
    is_whole(&home, 63, "a page from before the last append");
}

/// A disk took the head of a row of `moved`, or that of its change alone, so SQLite gives no change of it. An index names a
/// change with no row, for which each row of `moved` is asked. Each start goes on and says what counts.
#[test]
fn a_row_of_moved_without_a_change_ends_no_start() {
    for zeros in [HEAD, CHANGE_OF_THE_HEAD] {
        for held in [64, 63] {
            let what = format!("zeros {zeros:?}, {held} held");
            let (home, texts) = of_events();
            let mut store = opened(&home).expect("the store opens");
            let made = store.append(again(&texts[49]).to_vec());
            made.expect("it is taken");
            store.close().expect("the store closes");
            let sql = format!("{} UPDATE store SET held = {held};", goes(&[40]));
            changes_but(&home, &sql, &[Index::Kinds]);
            has_zeros_in_moved(&home, zeros.clone());
            for _ in 0..2 {
                let (store, named, missing, disagree) = start(&home);
                // Nothing says any more that an event left the change 50, and `changes` names it.
                let of = if held == 64 { vec![50] } else { vec![] };
                assert_eq!((named, missing), (of, 0), "{what}");
                assert!(
                    !disagree.is_empty(),
                    "{what}: the index names the change 40"
                );
                store.close().expect("the store closes");
            }
        }
    }
}

/// The head of a row of `moved`: how long it is, and the types of the id, the change, the run and the session.
const HEAD: Range<usize> = 0..5;

/// The type of the change alone.
const CHANGE_OF_THE_HEAD: Range<usize> = 2..3;

/// The head of the only row of `moved` holds zeros in some places.
fn has_zeros_in_moved(home: &Home, zeros: Range<usize>) {
    let connection = Connection::open(file_of(home)).expect("the file opens");
    let root = "SELECT rootpage FROM sqlite_schema WHERE name = 'moved'";
    let root = connection.query_row(root, [], |row| row.get::<_, i64>(0));
    let root = usize::try_from(root.expect("the table is there")).expect("a page");
    connection.close().expect("it closes");
    let mut bytes = std::fs::read(file_of(home)).expect("the file reads");
    let page = &mut bytes[(root - 1) * PAGE..root * PAGE];
    assert_eq!(
        (page[0], page[3], page[4]),
        (10, 0, 1),
        "one page of one row"
    );
    // The row begins with its length, which is one byte.
    let row = (usize::from(page[8]) << 8 | usize::from(page[9])) + 1;
    assert_eq!(
        (page[row], page[row + 1]),
        (5, 44),
        "an id of 16 bytes comes first"
    );
    page[row..][zeros].fill(0);
    std::fs::write(file_of(home), &bytes).expect("the file is written");
    let connection = Connection::open(file_of(home)).expect("the file opens");
    let none = "SELECT count(*) FROM moved WHERE typeof(change) = 'null'";
    let none = connection.query_row(none, [], |row| row.get::<_, i64>(0));
    assert_eq!(none.expect("it reads"), 1, "the row has no change");
    connection.close().expect("it closes");
}
