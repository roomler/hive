//! The older text of an event that came again, where the row of before is back in the table and the newer one is lost: a last
//! write of which a part did not reach the disk, page for page, and that row alone. And whole stores with events that came
//! again, of which none has such a row.

use std::path::Path;

use hive_testkit::runner::home::Home;
use rusqlite::Connection;
use uuid::Uuid;

use super::signs::{PAGE, bytes, file_of, opening, whole};
use super::tests::{
    Hurt, by_a_word, id_at, index_loses, opened, rolled, row_goes, stops_at_once, texts, ways,
};
use super::*;
use crate::contract::{Appended, Stored, Writer as _};
use crate::sqlite::indexes::Index;
use crate::sqlite::{NotRolled, OpenError, SqliteStore, backup};

/// The change at which the event stood before it came again.
const BEFORE: u64 = 60;

/// The change that it took then, as the last one of the store.
const SINCE: u64 = 65;

/// Texts of the event of a text that each take the place of the one before.
fn newer(text: &str) -> Vec<String> {
    let mut hurt = Hurt::new("damaged-newer", BTreeMap::new());
    hurt.append(vec![text.to_owned()])
        .expect("the text is taken");
    let mut taken = Vec::new();
    for with in ["g", "e", "c", "a", "Z", "A"] {
        let text = text.replacen(r#""data":{"#, &format!(r#""data":{{"{with}":1,"#), 1);
        let made = hurt.append(vec![text.clone()]).expect("it is judged");
        if matches!(made[..], [Appended::Replaced { .. }]) {
            taken.push(text);
        }
    }
    assert!(taken.len() > 1, "{taken:?}");
    taken
}

/// The changes at which the table holds the row of an id.
fn changes_of(file: &Path, id: Uuid) -> Vec<i64> {
    let connection = Connection::open(file).expect("the file opens");
    let sql = "SELECT change FROM events NOT INDEXED WHERE id = ?1 ORDER BY change";
    let mut rows = connection.prepare(sql).expect("it is SQL");
    let rows = rows.query_map([id.as_bytes()], |row| row.get::<_, i64>(0));
    rows.and_then(Iterator::collect).expect("they read")
}

/// What the store says of the rows that do not read.
fn said(store: &SqliteStore) -> Vec<(u64, NotRead, Uuid)> {
    let rows = store.damaged_rows().rows().into_iter();
    rows.map(|row| (row.change.get(), row.why, row.stated.id))
        .collect()
}

/// That each read gives an unread event at the older change, with the id of the event, and its text nowhere. A read by an index
/// passes the row where the index still names the newer change alone (`is_named` is false).
fn is_unread_everywhere(store: &SqliteStore, of: &Stated, text: &str, is_named: bool, what: &str) {
    let unread = format!("{{\"{FIELD}\":");
    for (way, events) in ways(store, of) {
        let there: Vec<&Stored> = (events.iter())
            .filter(|event| event.position.change().get() == BEFORE)
            .collect();
        let by_an_index = ["a run", "a session", "a kind", "some kinds"].contains(&way);
        if there.is_empty() && by_an_index && !is_named {
            continue;
        }
        let [event] = there[..] else {
            panic!("{what}: {way}: {there:?}");
        };
        let text_of_it = event.text.get();
        assert!(
            text_of_it.starts_with(&unread),
            "{what}: {way}: {text_of_it}"
        );
        assert_eq!(event.stated.id, of.id, "{what}: {way}");
        let is_it = |event: &Stored| event.text.get() == text;
        assert!(!events.iter().any(is_it), "{what}: {way}");
    }
}

/// A store of 64 events of which one came again as its last write, and its file from before that, each closed.
fn came_again(word: &str, is_clean: bool) -> (Home, [Vec<u8>; 2], Vec<String>, String) {
    let mut texts = texts();
    texts.truncate(64);
    let newer = newer(&texts[59]).swap_remove(0);
    let home = Home::new(word).expect("a home of the kit");
    let mut store = opened(&home).expect("the store opens");
    store.append(texts.clone()).expect("the texts are taken");
    store.close().expect("the store closes");
    let before = bytes(&home, is_clean);
    let mut store = opened(&home).expect("the store opens");
    let made = store.append(vec![newer.clone()]).expect("it is taken");
    let [Appended::Replaced { position, .. }] = made[..] else {
        panic!("{made:?}");
    };
    assert_eq!(position.change().get(), SINCE);
    store.close().expect("the store closes");
    let after = bytes(&home, is_clean);
    (home, [before, after], texts, newer)
}

/// The last write of a store took an event that came again, and any of its pages may stand on the disk as it was before. In
/// each of these cases, after a clean stop and after another one, where the store opens and the row of before stands in the
/// table without the newer one, and `moved` says that its event left it:
///
/// - no read gives its text, from the first one on: each gives an unread event with its id there;
/// - it counts as a row that does not read, at this start and at the next one, and no start makes an index anew;
/// - neither text of the event takes its place, and the store takes the next event.
#[test]
fn an_older_text_whose_newer_one_is_lost_is_given_as_unread() {
    let next = texts().swap_remove(64);
    let (mut told, mut twice, mut silent, mut others) = (0, 0, 0, 0);
    for is_clean in [true, false] {
        let (home, [before, after], texts, newer) = came_again("damaged-older", is_clean);
        assert_eq!(before.len(), after.len(), "no page is new");
        let id = id_at(&texts, BEFORE);
        let written: Vec<usize> = (1..after.len() / PAGE)
            .filter(|page| {
                let page = page * PAGE..(page + 1) * PAGE;
                before[page.clone()] != after[page]
            })
            .collect();
        assert!((7..=12).contains(&written.len()), "{written:?}");
        // Each seventh set: over the two stops some thousand, in which each page is old in about half.
        for set in (0..1_u32 << written.len()).step_by(7) {
            let what = format!("clean {is_clean}, the set {set:b} of {written:?}");
            let mut bytes = after.clone();
            for (at, page) in written.iter().enumerate() {
                if set & (1 << at) != 0 {
                    let page = page * PAGE..(page + 1) * PAGE;
                    bytes[page.clone()].copy_from_slice(&before[page]);
                }
            }
            std::fs::write(file_of(&home), &bytes).expect("the file is written");
            let store = match opening(&home) {
                Ok(found) => found.store,
                Err(error) => {
                    let is_damage = matches!(error, OpenError::Damaged { .. });
                    assert!(is_damage, "{what}: {error}");
                    continue;
                }
            };
            store.close().expect("the store closes");
            let is_back = changes_of(&file_of(&home), id) == [BEFORE.cast_signed()];
            let mut store = opened(&home).expect("the store opens");
            let left = store.connection.query_row(
                "SELECT count(*) FROM moved WHERE id = ?1 AND change = ?2",
                params![id.as_bytes(), BEFORE.cast_signed()],
                |row| row.get::<_, i64>(0),
            );
            let is_known = left.expect("it reads") == 1;
            if !is_back || !is_known {
                let is_silent = is_back && {
                    whole(&store);
                    store.damaged_rows().count() == 0
                };
                silent += u32::from(is_silent);
                others += u32::from(!is_silent);
                store.close().expect("the store closes");
                continue;
            }
            told += 1;
            let of = event_of(Some(id), Ok(texts[59].clone()), true)
                .expect("it reads")
                .1;
            is_unread_everywhere(&store, &of, &texts[59], false, &what);
            let log = whole(&store);
            is_unread_everywhere(&store, &of, &texts[59], false, &what);
            let is_it = |said: &(u64, NotRead, Uuid)| *said == (BEFORE, NotRead::Torn, id);
            assert!(said(&store).iter().any(is_it), "{what}: {:?}", said(&store));
            // The change of the newer text may be named still, and counts then as well.
            let is_of_it = |said: &(u64, NotRead, Uuid)| {
                is_it(said) || (said.0, said.1) == (SINCE, NotRead::Lost)
            };
            assert!(
                said(&store).iter().all(is_of_it),
                "{what}: {:?}",
                said(&store)
            );
            twice += u32::from(said(&store).len() == 2);
            let indexes = store.damaged_rows().indexes();
            let made = store.makes_indexes_anew(|| {});
            assert_eq!(made.is_ok(), indexes.is_empty(), "{what}: {made:?}");
            for text in [&texts[59], &newer] {
                let made = store.append(vec![text.clone()]);
                let is_kept = matches!(made.as_deref(), Ok([Appended::Kept { .. }]) | Err(_));
                assert!(is_kept, "{what}: {made:?}");
            }
            let taken = store.append(vec![next.clone()]);
            assert!(
                matches!(taken.as_deref(), Ok([Appended::New(_)])),
                "{what}: {taken:?}"
            );
            store.close().expect("the store closes");
            let store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
            is_unread_everywhere(&store, &of, &texts[59], false, &what);
            assert_eq!(whole(&store).len(), log.len() + 1, "{what}");
            is_unread_everywhere(&store, &of, &texts[59], false, &what);
            assert!(said(&store).iter().any(is_it), "{what}: the next start");
            store.close().expect("the store closes");
        }
    }
    println!("{told} told, {twice} by both changes, {silent} silent, {others} others");
    assert!(told > 10 && silent > 0 && others > 20);
}

/// The row of before is back in the table, the newer one is not there, and everything else of the file agrees with the
/// table. So nothing but `moved` says it.
fn older_is_back(word: &str) -> (Home, Vec<String>, String) {
    let (home, [before, after], texts, newer) = came_again(word, true);
    let apart = home.folder().join("before.db");
    std::fs::write(&apart, before).expect("the file is written");
    std::fs::write(file_of(&home), after).expect("the file is written");
    let connection = Connection::open(file_of(&home)).expect("the file opens");
    let apart = apart.to_str().expect("a path of the kit is text");
    (connection.execute("ATTACH ?1 AS before", [apart])).expect("the file is there");
    let back = connection.execute_batch(&format!(
        "PRAGMA foreign_keys = OFF;
         DELETE FROM events WHERE change = {SINCE};
         INSERT INTO events SELECT * FROM before.events WHERE change = {BEFORE};
         UPDATE store SET unread = (SELECT count(*) FROM events WHERE unread = 1);
         DETACH before;"
    ));
    back.expect("the row is back");
    connection.close().expect("it closes");
    (home, texts, newer)
}

/// Such a row is the only sign of the loss. The check of the file and a copy name it, and so does each start. It holds every
/// index until a person says that its event may go, and the text of it is given by no read after that either. A roll-up does
/// not take it for a step.
#[test]
fn an_older_text_counts_with_nothing_but_the_change_that_its_event_left() {
    let (home, texts, newer) = older_is_back("damaged-older-alone");
    let id = id_at(&texts, BEFORE);
    let of = event_of(Some(id), Ok(texts[59].clone()), true)
        .expect("it reads")
        .1;
    let file = file_of(&home);
    let found = backup::check(&file, backup::Depth::Full).expect("the file is checked");
    let named: Vec<u64> = (found.damaged.iter()).map(|row| row.change.get()).collect();
    assert_eq!(named, [BEFORE], "{found:?}");
    assert_eq!(found.problems.len(), 1, "{found:?}");
    let copied = backup::backup(&file, &home.folder().join("a-copy.db"));
    assert_eq!(copied.expect("it is copied").unread, 1);
    let connection = Connection::open(&file).expect("the file opens");
    index_loses(&connection, &[10]);
    connection.close().expect("it closes");
    for start in 0..2 {
        let mut store = opened(&home).expect("the store opens");
        if start == 1 {
            // Before any read of this start met the row.
            let made = store.append(vec![newer.clone()]).expect("it is judged");
            assert!(matches!(made[..], [Appended::Kept { .. }]), "{made:?}");
        }
        is_unread_everywhere(&store, &of, &texts[59], true, "with its own entries");
        assert_eq!(whole(&store).len(), 64);
        assert_eq!(said(&store), [(BEFORE, NotRead::Torn, id)], "{start}");
        let count = store.damaged_rows();
        // The event that the index lacks counts beside the row.
        assert_eq!((count.unknown(), count.indexes()), (2, vec![Index::Kinds]));
        let why = store.makes_indexes_anew(|| {}).expect_err("a row counts");
        assert!(
            why.to_string().contains("the row of the change 60"),
            "{why}"
        );
        for text in [&texts[59], &newer] {
            let made = store.append(vec![text.clone()]).expect("it is judged");
            assert!(matches!(made[..], [Appended::Kept { .. }]), "{made:?}");
        }
        store.close().expect("the store closes");
    }
    let mut store = opened(&home).expect("the store opens");
    let (_, roll, _) = rolled();
    let mut roll = roll();
    roll.steps = vec![id];
    let refused = store.roll_up(roll).expect_err("the row does not read");
    assert!(
        matches!(refused, NotRolled::Damaged(of) if of == id),
        "{refused:?}"
    );
    whole(&store);
    by_a_word(&mut store).expect("a person said so");
    assert_eq!(store.damaged_rows().indexes(), []);
    is_unread_everywhere(&store, &of, &texts[59], true, "after the word");
    store.close().expect("the store closes");
    let store = opened(&home).expect("the store opens");
    is_unread_everywhere(&store, &of, &texts[59], true, "at the start after the word");
    assert_eq!(whole(&store).len(), 64);
    assert_eq!(said(&store), [(BEFORE, NotRead::Torn, id)]);
    assert_eq!(store.damaged_rows().indexes(), []);
}

/// Where the table holds the newer row as well, nothing is lost, and it is no such row.
#[test]
fn an_older_row_beside_the_newer_one_is_no_lost_text() {
    let connection = Connection::open_in_memory().expect("a database");
    let of = |events: &str, moved: &str| {
        let made = connection.execute_batch(&format!(
            "DROP TABLE IF EXISTS events; DROP TABLE IF EXISTS moved;
             CREATE TABLE events (change INTEGER PRIMARY KEY, id BLOB);
             CREATE TABLE moved (id BLOB, change INTEGER, PRIMARY KEY (id, change)) WITHOUT ROWID;
             INSERT INTO events VALUES {events}; INSERT INTO moved VALUES {moved};"
        ));
        made.expect("they are written");
        let found = older(&connection).expect("they read").into_iter();
        found.map(NonZeroU64::get).collect::<Vec<u64>>()
    };
    let [a, b] = ["zeroblob(16)", "CAST('0123456789abcdef' AS BLOB)"];
    let left = format!("({a}, 1), ({a}, 3), ({b}, 2)");
    for (rows, found) in [
        (format!("(5, {a}), (4, {b})"), vec![]),
        (format!("(1, {a}), (2, {b})"), vec![1, 2]),
        (format!("(3, {a}), (4, {b})"), vec![3]),
        (format!("(1, {a}), (3, {a}), (4, {b})"), vec![1, 3]),
        (format!("(1, {a}), (5, {a}), (2, {b})"), vec![2]),
        (format!("(3, {a}), (5, {a}), (2, {b}), (6, {b})"), vec![]),
        // The row of another event at the change says nothing of the one that left it.
        (format!("(1, {b}), (3, {b}), (2, {a})"), vec![]),
    ] {
        assert_eq!(of(&rows, &left), found, "{rows}");
    }
}

/// A whole store has no such row: with events that came again once and twice, before and after a roll-up over the changes that
/// they left, after a stop that was not clean, in a file that was written anew, and after a person let a lost event go that
/// came again since.
#[test]
fn a_whole_store_of_events_that_came_again_has_no_such_row() {
    let (texts, roll, _) = rolled();
    let roll = roll();
    let place = |id: &Uuid| {
        let place = texts.iter().position(|text| text.contains(&id.to_string()));
        place.expect("the log holds the step")
    };
    let mut hurt = Hurt::new("damaged-older-whole", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let Hurt { store, home, .. } = hurt;
    let is_whole = |mut store: SqliteStore, left: i64, what: &str| -> SqliteStore {
        for is_clean in [true, false] {
            store.close().expect("the store closes");
            if !is_clean {
                stops_at_once(&file_of(&home));
            }
            store = opened(&home).unwrap_or_else(|error| panic!("{what}: {error}"));
            let count = "SELECT count(*) FROM moved";
            let count = (store.connection).query_row(count, [], |row| row.get::<_, i64>(0));
            assert_eq!(count.expect("it reads"), left, "{what}");
            let found = older(&store.connection).expect("they read");
            assert_eq!(found, BTreeSet::new(), "{what}, clean {is_clean}");
            whole(&store);
            assert_eq!(store.damaged_rows().count(), 0, "{what}, clean {is_clean}");
        }
        store
    };
    // The spans of the roll-up begin at the first step, and one before it is of none.
    let lost = roll.steps.iter().map(place).min().expect("a step") as u64;
    assert!(lost > 6, "an event of its own");
    let places = [place(&roll.steps[0]), place(&roll.steps[1]), 5, 1_500];
    let newer = places.map(|at| newer(&texts[at]));
    let mut store = is_whole(store, 0, "no event came again");
    for (time, left) in [(0, 4), (1, 8)] {
        for texts in &newer {
            let made = store.append(vec![texts[time].clone()]);
            let made = made.expect("the text is taken");
            assert!(matches!(made[..], [Appended::Replaced { .. }]), "{made:?}");
        }
        store = is_whole(store, left, "each of four events came again");
    }
    store.roll_up(roll).expect("the turn is rolled up");
    store = is_whole(store, 8, "after the roll-up");
    let vacuum = store.connection.execute_batch("VACUUM");
    vacuum.expect("the file is written anew");
    store = is_whole(store, 8, "after the vacuum");
    store.close().expect("the store closes");

    let text = &texts[usize::try_from(lost - 1).expect("a small change")];
    // A person lets a lost event go, and then it comes again, as a new one and with a newer text.
    row_goes(&file_of(&home), lost);
    let mut store = opened(&home).expect("the store opens");
    whole(&store);
    assert_eq!(said(&store).len(), 1);
    let count = store.damaged_rows();
    let accepted = crate::sqlite::indexes::Accepted {
        events: count
            .after(0)
            .into_iter()
            .filter_map(NonZeroU64::new)
            .collect(),
        indexes: BTreeSet::new(),
    };
    let made = store.makes_index_anew(Index::Kinds, &accepted, || {});
    made.expect("a person said so");
    whole(&store);
    store
        .makes_indexes_anew(|| {})
        .expect("nothing holds it back");
    store = is_whole(store, 9, "after a lost event was let go");
    let made = store.append(vec![text.clone()]).expect("it is taken");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
    store = is_whole(store, 9, "the event that was let go came");
    let made = store.append(vec![self::newer(text).swap_remove(0)]);
    let made = made.expect("it is taken");
    assert!(matches!(made[..], [Appended::Replaced { .. }]), "{made:?}");
    let store = is_whole(store, 10, "and came again");
    store.close().expect("the store closes");
}
