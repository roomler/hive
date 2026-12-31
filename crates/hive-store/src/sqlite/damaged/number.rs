//! An event that the store counts and the log does not give. `changes` may name it, or the note of the change that it left, or
//! an index alone: whatever does says which one it is, and a person can let it go.

use core::ops::Range;
use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

use hive_testkit::runner::home::Home;
use rusqlite::Connection;

use super::signs::{PAGE, file_of, whole};
use super::tests::{Harm, Hurt, again, by_a_word, id_at, opened, stops_at_once, texts};
use super::*;
use crate::contract::{Appended, Writer as _};
use crate::sqlite::SqliteStore;
use crate::sqlite::indexes::{self, Disagrees, Index};
use crate::sqlite::seek::steps;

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
    let named = NAMES.into_iter().find(|(of, _)| *of == index);
    page_named(home, named.expect("it is one of four").1)
}

/// The same of any index or table whose rows stand in the order of a key.
fn page_named(home: &Home, name: &str) -> Range<usize> {
    let connection = Connection::open(file_of(home)).expect("the file opens");
    let root = "SELECT rootpage FROM sqlite_schema WHERE name = ?1";
    let root = connection.query_row(root, [name], |row| row.get::<_, i64>(0));
    let root = usize::try_from(root.expect("it is there")).expect("a page");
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
    has_page(home, before, page_of(home, index));
}

/// A page of the file is again as it was in an older file of the store.
fn has_page(home: &Home, before: &[u8], page: Range<usize>) {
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
                // The newer row says that its event left the change 50, and the index alone names the change 40.
                let is_lost = held == 64;
                let of = if is_lost { vec![40] } else { vec![] };
                assert_eq!((named, missing), (of, 0), "{what}");
                assert_eq!(disagree.is_empty(), is_lost, "{what}: {disagree:?}");
                store.close().expect("the store closes");
            }
        }
    }
}

/// The head of a row of `moved`: how long it is, and the types of the id, the change, the run and the session.
const HEAD: Range<usize> = 0..5;

/// The type of the change alone.
const CHANGE_OF_THE_HEAD: Range<usize> = 2..3;

/// Two events came again. The note of the first states a byte more than it has: SQLite reads it with the rest of the table, and
/// refuses it where it is asked for by its key. The note of the second is gone, so its newer row alone says which change that
/// left, and the look has to come as far as that row. The index alone names the change 40, which is the lost one.
#[test]
fn a_note_that_is_refused_by_its_key_does_not_end_the_look() {
    let (home, texts) = of_events();
    let mut store = opened(&home).expect("the store opens");
    for change in [50, 30] {
        let made = store.append(again(&texts[change - 1]).to_vec());
        made.expect("it is taken");
    }
    store.close().expect("the store closes");
    let gone = "DELETE FROM moved WHERE change = 30; UPDATE store SET held = 64;";
    let sql = format!("{} {gone}", goes(&[40]));
    changes_but(&home, &sql, &[Index::Kinds]);
    changes_the_row_of_moved(&home, |page, row| page[row - 1] += 1);
    let connection = Connection::open(file_of(&home)).expect("the file opens");
    let read = |sql: &str| connection.query_row(sql, [], |row| row.get::<_, i64>(0));
    let whole = read("SELECT sum(change) FROM moved");
    assert_eq!(whole.expect("the table reads"), 50);
    let by_key = "SELECT count(*) FROM moved WHERE id = (SELECT id FROM events WHERE first = 50 AND change > 64)";
    let refused = read(by_key).expect_err("the key does not");
    assert!(seek::refused(&refused), "{refused}");
    connection.close().expect("it closes");
    for _ in 0..2 {
        let (store, named, missing, disagree) = start(&home);
        assert_eq!((named, missing), (vec![40], 0));
        assert!(disagree.is_empty(), "{disagree:?}");
        store.close().expect("the store closes");
    }
}

/// The head of the only row of `moved` holds zeros in some places.
fn has_zeros_in_moved(home: &Home, zeros: Range<usize>) {
    changes_the_row_of_moved(home, |page, row| page[row..][zeros].fill(0));
    let connection = Connection::open(file_of(home)).expect("the file opens");
    let none = "SELECT count(*) FROM moved WHERE typeof(change) = 'null'";
    let none = connection.query_row(none, [], |row| row.get::<_, i64>(0));
    assert_eq!(none.expect("it reads"), 1, "the row has no change");
    connection.close().expect("it closes");
}

/// Changes the page of `moved`, which holds one row, and is told where that begins.
fn changes_the_row_of_moved(home: &Home, change: impl FnOnce(&mut [u8], usize)) {
    let page = page_named(home, "moved");
    let mut bytes = std::fs::read(file_of(home)).expect("the file reads");
    let page = &mut bytes[page];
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
    change(page, row);
    std::fs::write(file_of(home), &bytes).expect("the file is written");
}

/// An event came again, and of that write only what `moved` says of the change that it left reached the disk, with the row that
/// went from there. The store counts the event, no row holds it, and an index names the change that it left. That is the lost
/// one, and one word ends it, whether the index says its id or another thing of it.
#[test]
fn an_event_whose_newer_row_is_lost_is_named_by_the_change_that_it_left() {
    for kept in [
        &[Index::Kinds][..],
        &[Index::Ids],
        &[Index::Kinds, Index::Runs, Index::Ids],
    ] {
        let what = format!("{kept:?}");
        let (home, texts) = of_events();
        let id = id_at(&texts, 40).simple();
        let sql = format!(
            "INSERT INTO moved (id, change) VALUES (x'{id}', 40); DELETE FROM events WHERE change = 40;"
        );
        changes_but(&home, &sql, kept);
        for _ in 0..2 {
            let (store, named, missing, disagree) = start(&home);
            assert_eq!((named, missing, disagree), (vec![40], 0, vec![]), "{what}");
            assert_eq!(store.damaged_rows().count(), 1, "{what}");
            store.close().expect("the store closes");
        }
        let (mut store, ..) = start(&home);
        by_a_word(&mut store).unwrap_or_else(|error| panic!("{what}: {error}"));
        store.close().expect("the store closes");
        is_whole(&home, 63, &what);
        let connection = Connection::open(file_of(&home)).expect("the file opens");
        let notes = "SELECT count(*) FROM moved WHERE change = 40";
        let notes = connection.query_row(notes, [], |row| row.get::<_, i64>(0));
        assert_eq!(
            notes.expect("it reads"),
            1,
            "{what}: one note of the change"
        );
        connection.close().expect("it closes");
        let mut store = opened(&home).expect("the store opens");
        let made = store.append(vec![texts[39].clone()]).expect("it is taken");
        assert!(matches!(made[..], [Appended::New(_)]), "{what}: {made:?}");
        store.close().expect("the store closes");
        is_whole(&home, 64, &what);
    }
}

/// After a stop that was not clean, the check of the opening finds an index with fewer entries than the table has rows, and the
/// read of the whole log finds no difference: what the index lacks is the entry of a row that does not read. A person who was
/// shown both lets the index be made anew, and the row alone counts from then on.
#[test]
fn an_index_that_the_opening_alone_finds_is_made_anew_by_a_word() {
    let (home, texts) = of_events();
    let before = std::fs::read(file_of(&home)).expect("the file reads");
    let mut store = opened(&home).expect("the store opens");
    store.append(vec![texts[64].clone()]).expect("it is taken");
    Harm::Cut.done(&store.connection, 65);
    store.close().expect("the store closes");
    comes_back(&home, &before, Index::Kinds);
    stops_at_once(&file_of(&home));
    for _ in 0..2 {
        let (store, _, _, disagree) = start(&home);
        let of: Vec<Index> = disagree.into_iter().map(Disagrees::index).collect();
        assert_eq!(of, [Index::Kinds]);
        store.close().expect("the store closes");
    }
    let (mut store, ..) = start(&home);
    by_a_word(&mut store).expect("a person said so");
    store.close().expect("the store closes");
    for _ in 0..2 {
        let (store, named, missing, disagree) = start(&home);
        assert_eq!((named, missing, disagree), (vec![], 0, vec![]));
        let rows = store.damaged_rows();
        assert_eq!((rows.count(), rows.indexes()), (1, vec![]));
        store.close().expect("the store closes");
    }
}

/// The table alone lost a row, with its entry in each index. As many changes stand in `changes` as the store holds events, so
/// their number says nothing, and one of them has no row. That is the event that is missing.
#[test]
fn an_event_that_is_missing_is_the_one_that_its_change_alone_names() {
    for is_clean in [true, false] {
        let (home, _) = of_events();
        changes_but(&home, "DELETE FROM events WHERE change = 40;", &[]);
        if !is_clean {
            stops_at_once(&file_of(&home));
        }
        for _ in 0..2 {
            let (store, named, missing, disagree) = start(&home);
            assert_eq!(
                (named, missing, disagree),
                (vec![40], 0, vec![]),
                "clean {is_clean}"
            );
            assert_eq!(store.damaged_rows().count(), 1, "clean {is_clean}");
            store.close().expect("the store closes");
        }
    }
}

/// Events came again, so `changes` names many changes with no row. A start of a store that misses
/// nothing asks for none of them, and none is named. Where an event is missing they are asked for, and the lost one alone is named.
#[test]
fn a_store_that_misses_nothing_is_not_asked_for_its_changes() {
    let (home, texts) = of_events();
    let mut store = opened(&home).expect("the store opens");
    for change in [5, 20, 30, 50] {
        store
            .append(again(&texts[change]).to_vec())
            .expect("it is taken");
    }
    store.close().expect("the store closes");
    let asked = |home: &Home| {
        let store = opened(home).expect("the store opens");
        let mut held = indexes::Held::default();
        let events = whole(&store);
        events.iter().for_each(|event| held.take(event));
        let sums = indexes::sums(&store.connection, held.unread(), &AtomicBool::new(false));
        let sums = sums.expect("they read").expect("nothing stops it");
        let missing = 64 - events.len() as u64;
        steps::taken();
        steps::rows_walked();
        let told = indexes::told(&store.connection, &held, &sums, &BTreeSet::new(), missing);
        let named = told
            .expect("it reads")
            .named
            .into_iter()
            .map(NonZeroU64::get);
        let named: Vec<u64> = named.collect();
        store.close().expect("the store closes");
        (named, steps::taken() > 0, steps::rows_walked())
    };
    assert_eq!(asked(&home), (vec![], false, 0));
    let (store, named, missing, disagree) = start(&home);
    assert_eq!((named, missing, disagree), (vec![], 0, vec![]));
    store.close().expect("the store closes");
    changes_but(&home, "DELETE FROM events WHERE change = 40;", &[]);
    assert_eq!(asked(&home), (vec![40], true, 63));
}

/// The page of an index is again as it was before an event came again, and names the change that it left. SQLite refuses the
/// newer row by its head. So nobody knows whether a row holds that event, and the index is said to differ. It is the same where a
/// person let an event go, SQLite refuses the page of what the roll-ups removed, and the store counts an event that is missing.
#[test]
fn what_was_let_go_is_not_known_behind_what_sqlite_refuses() {
    let (home, texts) = of_events();
    let before = std::fs::read(file_of(&home)).expect("the file reads");
    let mut store = opened(&home).expect("the store opens");
    let made = store.append(again(&texts[9]).to_vec());
    made.expect("it is taken");
    let made = store.append(texts[64..].to_vec());
    made.expect("the text is taken");
    store.close().expect("the store closes");
    comes_back(&home, &before, Index::Kinds);
    let mut bytes = std::fs::read(file_of(&home)).expect("the file reads");
    // The change 65, and the head of its row: its length, the change as nothing, since it is the key, and an id of 16 bytes.
    let mut parts = bytes.windows(4);
    let row = parts.position(|part| part[0] == 65 && part[2..] == [0, 44]);
    let head = row.expect("the head of the newer row") + 1;
    bytes[head..head + 2].copy_from_slice(&[0xFF, 0x7F]);
    std::fs::write(file_of(&home), &bytes).expect("the file is written");
    let (store, named, missing, disagree) = start(&home);
    assert_eq!((named, missing), (vec![65], 0), "the row that is refused");
    let differ: Vec<Index> = disagree.into_iter().map(Disagrees::index).collect();
    assert_eq!(differ, [Index::Kinds], "a row that is refused");
    store.close().expect("the store closes");

    let (home, texts) = of_events();
    let id = id_at(&texts, 40).simple();
    let note = format!("INSERT INTO moved (id, change) VALUES (x'{id}', 40);");
    changes_but(&home, &format!("{note} {}", goes(&[40])), &[Index::Kinds]);
    let page = page_named(&home, "removed");
    let mut bytes = std::fs::read(file_of(&home)).expect("the file reads");
    bytes[page][..8].fill(0);
    std::fs::write(file_of(&home), &bytes).expect("the file is written");
    let (store, named, missing, disagree) = start(&home);
    assert_eq!((named, missing), (vec![], 1), "the number of the store");
    let differ: Vec<Index> = disagree.into_iter().map(Disagrees::index).collect();
    assert_eq!(differ, [Index::Kinds], "a page that is refused");
    store.close().expect("the store closes");
}

/// Four events came again and a person let one go. Two indexes name that change and the one of a lost event, and `changes` names
/// each of the six. One walk over the rows answers for all of them.
#[test]
fn the_rows_are_passed_once_for_all_changes_that_have_none() {
    let (home, texts) = of_events();
    let mut store = opened(&home).expect("the store opens");
    for change in [5, 20, 30, 50] {
        let made = store.append(again(&texts[change]).to_vec());
        made.expect("it is taken");
    }
    store.close().expect("the store closes");
    let id = id_at(&texts, 10).simple();
    let sql = format!(
        "INSERT INTO moved (id, change) VALUES (x'{id}', 10); DELETE FROM events WHERE change IN (10, 40);
         UPDATE store SET held = 63;"
    );
    changes_but(&home, &sql, &[Index::Kinds, Index::Ids]);
    let store = opened(&home).expect("the store opens");
    let mut held = indexes::Held::default();
    let events = whole(&store);
    events.iter().for_each(|event| held.take(event));
    let sums = indexes::sums(&store.connection, held.unread(), &AtomicBool::new(false));
    let sums = sums.expect("they read").expect("nothing stops it");
    steps::rows_walked();
    let told = indexes::told(&store.connection, &held, &sums, &BTreeSet::new(), 1);
    let named = told.expect("it reads").named;
    let named: Vec<u64> = named.into_iter().map(NonZeroU64::get).collect();
    assert_eq!((named, events.len()), (vec![40], 62));
    assert_eq!(steps::rows_walked(), 62, "each row once");
    store.close().expect("the store closes");
}

/// A person let an event go, and a disk took the change from the note of that. An index that names a change without a row asks
/// for those notes too, and no start ends by it.
#[test]
fn a_note_of_what_was_let_go_without_a_change_ends_no_start() {
    let (home, texts) = of_events();
    let id = id_at(&texts, 40).simple();
    let sql = format!(
        "INSERT INTO moved (id, change) VALUES (x'{id}', 40); {} UPDATE store SET held = 63;",
        goes(&[40])
    );
    changes_but(&home, &sql, &[Index::Kinds]);
    has_zeros_in_moved(&home, CHANGE_OF_THE_HEAD);
    for _ in 0..2 {
        let (store, named, missing, disagree) = start(&home);
        assert_eq!((named, missing), (vec![], 0));
        assert!(!disagree.is_empty(), "the index names the change 40");
        store.close().expect("the store closes");
    }
}

/// A closed store of 64 events, of which the one of the change 50 came again, with the change of its newer row.
fn of_one_that_came_again() -> (Home, u64) {
    let (home, texts) = of_events();
    let mut store = opened(&home).expect("the store opens");
    store
        .append(again(&texts[49]).to_vec())
        .expect("it is taken");
    let events = whole(&store);
    let newer = events.last().expect("it holds events").position.change();
    store.close().expect("the store closes");
    (home, newer.get())
}

/// An event came again, and of that write the note of the change that it left did not reach the disk, and neither may have the
/// entry of the row in the index of what came again. Its newer row did and says that change, so nothing is lost and nothing
/// counts. Where another event is lost, that one alone is named.
#[test]
fn an_event_that_came_again_is_not_lost_with_the_note_of_it() {
    for (is_clean, has_its_entry) in [(true, true), (false, true), (true, false)] {
        let what = format!("clean {is_clean}, in the index {has_its_entry}");
        let (home, _) = of_events();
        let before = std::fs::read(file_of(&home)).expect("the file reads");
        drop(home);
        let (home, _) = of_one_that_came_again();
        changes_but(&home, "DELETE FROM moved;", &[]);
        if !has_its_entry {
            has_page(&home, &before, page_named(&home, "events_again"));
        }
        if !is_clean {
            stops_at_once(&file_of(&home));
        }
        is_whole(&home, 64, &what);
        changes_but(&home, "DELETE FROM events WHERE change = 40;", &[]);
        names_the_change_40(&home, &what);
    }
}

/// The table lost a row, and a disk changed the number in another one, so that this says that its event left that change first.
/// It explains nothing where the store has a note of the change that its event left. Where there is none, as of an event that
/// never came again, no check holds the number: then the event that is missing counts still, by the number of the store. A row
/// that does not read says no change.
#[test]
fn a_row_whose_first_change_is_another_explains_no_lost_event() {
    let gone = "DELETE FROM events WHERE change = 40;";
    for held in [64, 63] {
        let gone = format!("{gone} UPDATE store SET held = {held};");

        let (home, _) = of_events();
        let sql = format!("{gone} UPDATE events SET first = 40 WHERE change = 60;");
        changes_but(&home, &sql, &[]);
        for _ in 0..2 {
            let (store, named, missing, _) = start(&home);
            assert_eq!(
                (named, missing),
                (vec![], held - 63),
                "no note, {held} held"
            );
            store.close().expect("the store closes");
        }

        let (home, newer) = of_one_that_came_again();
        let sql = format!("{gone} UPDATE events SET first = 40 WHERE change = {newer};");
        changes_but(&home, &sql, &[]);
        names_the_change_40(&home, &format!("one with a note, {held} held"));

        // The store has a note of the event, but from a later write than the row that is there. The row says what that left.
        let (home, _) = of_one_that_came_again();
        let sql = format!("{gone} UPDATE moved SET change = 66;");
        changes_but(&home, &sql, &[]);
        names_the_change_40(&home, &format!("a later note, {held} held"));
    }

    // The note is lost, and the row that would say it does not read.
    let (home, newer) = of_one_that_came_again();
    changes_but(&home, "DELETE FROM moved;", &[]);
    let connection = Connection::open(file_of(&home)).expect("the file opens");
    Harm::Cut.done(&connection, newer);
    connection.close().expect("it closes");
    let (store, named, missing, _) = start(&home);
    assert_eq!((named, missing), (vec![50], 0), "a row that does not read");
    store.close().expect("the store closes");
}

/// The event of the change 40 counts as a lost one, and no other.
fn names_the_change_40(home: &Home, what: &str) {
    for _ in 0..2 {
        let (store, named, missing, _) = start(home);
        assert_eq!((named, missing), (vec![40], 0), "{what}");
        store.close().expect("the store closes");
    }
}
