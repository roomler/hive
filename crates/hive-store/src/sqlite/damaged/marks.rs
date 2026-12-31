//! The mark of what is left of a damaged row (`DamagedRows::lost`): the same at every read and after every
//! opening, and another one once the row loses more, for another row and in another store.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::log::LossMark;
use hive_testkit::runner::home::Home;
use rusqlite::types::Null;
use rusqlite::{ToSql, params};

use super::older::older_is_back;
use super::tests::{Harm, Hurt, index_loses, limit, opened, read_on, texts};
use super::*;
use crate::contract::{Reader as _, Scope, Store as _, Writer as _};
use crate::sqlite::SqliteStore;

/// The change that is damaged.
const AT: u64 = 40;

/// The damages of a text, each of which leaves other bytes.
const HARMS: [Harm; 9] = [
    Harm::Cut,
    Harm::NoJson,
    Harm::Empty,
    Harm::NoId,
    Harm::NoUtf8,
    Harm::Zeros,
    Harm::OtherId,
    Harm::Letter,
    Harm::OtherColumn,
];

/// A store of 64 events in which `harm` met the row [`AT`].
fn hurt(harm: Harm) -> Hurt {
    let mut texts = texts();
    texts.truncate(64);
    let mut hurt = Hurt::new("damaged-marks", BTreeMap::from([(AT, harm)]));
    hurt.append(texts).expect("the texts are taken");
    hurt
}

/// The marks of the lost rows of `store` by their changes, once a read of the whole log met them.
fn marks(store: &SqliteStore) -> BTreeMap<u64, LossMark> {
    let reader = store.log_ahead();
    let events = read_on(|at| reader.read(&Scope::All, at, limit(10)));
    assert_eq!(events.expect("it reads").len(), 64);
    let lost = store.damaged_rows().lost();
    lost.into_iter()
        .map(|(row, mark)| (row.change.get(), mark))
        .collect()
}

fn mark(store: &SqliteStore) -> LossMark {
    let marks = marks(store);
    assert_eq!(marks.keys().copied().collect::<Vec<_>>(), [AT]);
    marks[&AT].clone()
}

/// A row that was accepted is known again after each start, whichever read meets it first and whichever build
/// opened the store. So a yes to it holds until it loses more.
#[test]
fn a_row_keeps_its_mark_on_every_way_to_read_and_after_every_opening() {
    let mut all = BTreeSet::new();
    for harm in HARMS {
        let hurt = hurt(harm);
        let first = mark(&hurt.store);
        assert!(
            all.insert(first.clone()),
            "{harm:?}: another damage has its mark"
        );
        // A read by its session meets it first.
        let hurt = hurt.again();
        let rows = hurt.store.damaged_rows();
        assert_eq!(rows.lost(), [], "{harm:?}: nothing was read yet");
        let session = rows_session(&hurt);
        let reader = hurt.store.reader();
        let events = read_on(|at| reader.read(&session, at, limit(7)));
        assert!(!events.expect("it reads").is_empty());
        let met: Vec<_> = rows.lost().into_iter().map(|(_, mark)| mark).collect();
        assert_eq!(
            met,
            std::slice::from_ref(&first),
            "{harm:?}: a read of the session"
        );
        // Another build writes the mark of each row anew that says whether it reads.
        (hurt.store.connection)
            .execute("UPDATE store SET kinds = NULL", [])
            .expect("the mark of the build is gone");
        let hurt = hurt.again();
        assert_eq!(mark(&hurt.store), first, "{harm:?}: after another build");
    }
}

/// The session of the row [`AT`] as its column says it.
fn rows_session(hurt: &Hurt) -> Scope {
    let session: Vec<u8> = (hurt.store.connection)
        .query_row(
            "SELECT session FROM events WHERE change = ?1",
            [40],
            |row| row.get(0),
        )
        .expect("the row names its session");
    let session = Uuid::from_slice(&session).expect("an id");
    Scope::Session(session.to_string().parse().expect("a session"))
}

#[test]
fn a_row_that_loses_more_has_another_mark() {
    for (then, sql) in [
        (
            "one byte of its text",
            "UPDATE events SET text = text || ' ' WHERE change = 40",
        ),
        ("its text", "UPDATE events SET text = '' WHERE change = 40"),
        ("its run", "UPDATE events SET run = NULL WHERE change = 40"),
        (
            "a digit of its time",
            "UPDATE events SET at = at + 1 WHERE change = 40",
        ),
    ] {
        let hurt = hurt(Harm::Cut);
        let first = mark(&hurt.store);
        (hurt.store.connection)
            .execute_batch(&format!("PRAGMA ignore_check_constraints = ON; {sql}"))
            .expect("the row loses more");
        // The mark that a row was met with stays until the store is opened again, so a list that a person reads does not
        // change under them for that.
        assert_eq!(mark(&hurt.store), first, "{then}, while the store is open");
        let hurt = hurt.again();
        assert_ne!(mark(&hurt.store), first, "{then}");
    }
}

/// The same events in the same places, damaged in the same way: a yes to the row of one store is none to that
/// of the other.
#[test]
fn a_row_of_another_store_has_another_mark() {
    let one = hurt(Harm::Cut);
    let home = Home::new("damaged-marks-other").expect("a home of the kit");
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(8));
    let made = made.expect("a seeded source never fails");
    let mut other = SqliteStore::open_for_a_test(home.folder(), made)
        .expect("the store opens")
        .store;
    let mut texts = texts();
    texts.truncate(64);
    other.append(texts).expect("the texts are taken");
    Harm::Cut.done(&other.connection, AT);
    assert_ne!(one.store.id, other.id);
    assert_ne!(mark(&one.store), mark(&other));
}

/// Two rows that hold the same bytes are told by their places, and a row of whose event nothing is lost has no
/// mark.
#[test]
fn each_lost_row_has_a_mark_of_its_own_and_one_that_reads_has_none() {
    let harms = [(12, Harm::Empty), (AT, Harm::Empty), (50, Harm::NoCheck)];
    let mut hurt = Hurt::new("damaged-marks-two", BTreeMap::from(harms));
    let mut texts = texts();
    texts.truncate(64);
    hurt.append(texts).expect("the texts are taken");
    let marks = marks(&hurt.store);
    assert_eq!(marks.keys().copied().collect::<Vec<_>>(), [12, AT]);
    assert_ne!(marks[&12], marks[&AT]);
    assert_eq!(hurt.store.damaged_rows().count(), 3);
    assert_eq!(DamagedRows::default().lost(), []);
}

/// An index lost the entries of three events, of which one is lost in the table as well. That one alone has a mark, by its
/// row and not by the index: it is the same with the entries, without them and once the index is made anew. It counts as
/// lost and not as missed as well.
#[test]
fn an_event_that_a_damaged_index_hides_is_not_lost_and_has_no_mark() {
    let hurt = hurt(Harm::Cut);
    let first = mark(&hurt.store);
    assert_eq!(hurt.store.damaged_rows().missed(), 0);
    index_loses(&hurt.store.connection, &[12, 40, 50]);
    let hurt = hurt.again();
    assert_eq!(mark(&hurt.store), first);
    let rows = hurt.store.damaged_rows();
    assert_eq!(rows.missed(), 2);
    assert_eq!((rows.unknown(), rows.lost().len()), (3, 1));
    (hurt.store.connection)
        .execute_batch("REINDEX events_of_kind")
        .expect("the index is made anew");
    let hurt = hurt.again();
    assert_eq!(mark(&hurt.store), first);
    let rows = hurt.store.damaged_rows();
    assert_eq!((rows.missed(), rows.unknown()), (0, 1));
}

/// A table of the events that holds any row, with its indexes.
fn table() -> Connection {
    let connection = Connection::open_in_memory().expect("a database in memory");
    connection
        .execute_batch(
            "CREATE TABLE events (change INTEGER PRIMARY KEY, id UNIQUE, at, node, source, run, agent, session, turn, kind, version, unread, text);
             CREATE INDEX events_of_kind ON events (kind);
             CREATE INDEX events_of_run ON events (run) WHERE run IS NOT NULL;
             CREATE INDEX events_of_session ON events (session) WHERE session IS NOT NULL;
             CREATE TABLE moved (id, change);",
        )
        .expect("a table of rows");
    connection
}

/// The mark of the row of the change 5 in the store of the id (1, 2), whose columns are `columns`, by `why` it does not
/// read.
fn made_of(columns: [&dyn ToSql; 12], why: NotRead) -> String {
    let connection = table();
    connection
        .execute(
            "INSERT INTO events (change, id, at, kind, version, source, node, run, agent, session, turn, unread, text) VALUES (5, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            columns,
        )
        .expect("a row");
    let rows = DamagedRows::of(StoreId::from_uuid(Uuid::from_u64_pair(1, 2)));
    let change = NonZeroU64::new(5).expect("it is not 0");
    made(&connection, &rows, change, why).expect("something stands for it");
    rows.lost().remove(0).1.as_str().to_owned()
}

/// The word of the person holds the mark of each row that they accepted, and stays in the log for ever. A build that
/// made the mark in another way would know none of these rows again, and would ask about all of them anew. So its value
/// is held here, as another program made it by the words of [`Left`]. **Where this test is red, the way of making a mark
/// changed, and not this value is to change but the code.** What it depends on is each column but the one that says
/// whether Hive reads the event.
#[test]
fn the_mark_of_a_row_is_made_in_the_same_way_for_ever() {
    let id = |high, low| Uuid::from_u64_pair(high, low).into_bytes();
    let (of_it, node, run, session) = (id(3, 4), id(5, 6), id(7, 8), id(9, 10));
    let (at, version, text) = (1_893_484_800_000_i64, 1_i64, r#"{"id":"#);
    let of = |unread: i64, why| {
        let columns: [&dyn ToSql; 12] = [
            &of_it,
            &at,
            &"budget.set",
            &version,
            &"hive",
            &node,
            &run,
            &Null,
            &session,
            &Null,
            &unread,
            &text,
        ];
        made_of(columns, why)
    };
    let row = "sha256:e1e505c1d7799cc3d8a0afddebd5aa5d682047da6b8cff9b94b98089ec824878";
    for unread in [0, 1] {
        assert_eq!(of(unread, NotRead::NoJson), row, "unread: {unread}");
    }
    assert_eq!(of(1, NotRead::OtherText), row, "whatever is wrong with it");
    // The indexes alone name it.
    let named = "sha256:281f27e17e3b972e5b3e6c836d9e6e26c6bce587ccfe05697b42c9774a4101ea";
    assert_eq!(of(1, NotRead::Lost), named);
}

/// Two rows that hold the same letters one after the other, in other columns, have two marks.
#[test]
fn a_letter_that_moves_from_one_column_to_the_next_changes_the_mark() {
    let of = |kind: &str, source: &dyn ToSql, session: &dyn ToSql, text: &str| {
        let columns: [&dyn ToSql; 12] = [
            &Null, &Null, &kind, &Null, source, &Null, &Null, &Null, session, &Null, &1_i64, &text,
        ];
        made_of(columns, NotRead::NoJson)
    };
    let rows = [
        of("budget.set", &"hive", &Null, "{"),
        of("budget.se", &"thive", &Null, "{"),
        of("budget.sethive", &Null, &Null, "{"),
        of("budget.sethive", &"", &Null, "{"),
        of("budget.set", &"hive", &"{", ""),
        // The type of each column and its bytes in one row are those of the other, so their lengths alone tell the two.
        of("a", &"b", &Null, "c\0\u{3}d"),
        of("a\0\u{3}b", &Null, &"c", "d"),
    ];
    assert_eq!(BTreeSet::from(rows.clone()).len(), rows.len(), "{rows:?}");
}

/// The older text of an event is back, and the newer one is lost. The row holds all that it ever held, and has a mark as every
/// lost row, the same after each opening. So the person can accept it, and their word fits it at each start.
#[test]
fn the_older_text_of_an_event_has_a_mark_too() {
    let (home, _, _) = older_is_back("damaged-marks-older");
    let mut found = Vec::new();
    for _ in 0..2 {
        let store = opened(&home).expect("the store opens");
        found.push(marks(&store));
        store.close().expect("the store closes");
    }
    assert_eq!(found[0].keys().copied().collect::<Vec<_>>(), [60]);
    assert_eq!(found[0], found[1]);
}

/// SQLite keeps the head of a row before its columns, and with it lost the indexes alone name the row. It has a mark
/// all the same, and another one than a row whose text alone is lost. An entry of an index that no row stands behind
/// counts as such a row until the index is made anew, and leaves no mark after that.
#[test]
fn a_row_that_an_index_alone_names_has_a_mark() {
    let connection = table();
    let of = |change: u64| NonZeroU64::new(change).expect("it is not 0");
    let store = StoreId::from_uuid(Uuid::from_u64_pair(1, 2));
    let met = |change: u64, kind: &str, why: NotRead| {
        let rows = DamagedRows::of(store);
        connection
            .execute(
                "INSERT OR REPLACE INTO events (change, id, kind, text) VALUES (?1, ?2, ?3, '{')",
                params![5, Uuid::from_u64_pair(3, 4).as_bytes(), kind],
            )
            .expect("a row");
        made(&connection, &rows, of(change), why).expect("something stands for it");
        rows
    };
    let mark_of = |change: u64, kind: &str, why: NotRead| {
        let mut lost = met(change, kind, why).lost();
        assert_eq!(lost.len(), 1);
        lost.remove(0).1
    };
    let gone = mark_of(5, "budget.set", NotRead::Lost);
    assert_eq!(gone, mark_of(5, "budget.set", NotRead::Lost));
    assert_ne!(gone, mark_of(5, "budget.set", NotRead::NoJson));
    assert_ne!(gone, mark_of(5, "tool.called", NotRead::Lost));
    assert_ne!(
        mark_of(7, "", NotRead::Lost),
        mark_of(8, "", NotRead::Lost),
        "no row at all"
    );
    for (why, stay) in [(NotRead::Lost, 0), (NotRead::NoJson, 1)] {
        let rows = met(5, "budget.set", why);
        let log = Log {
            last: 5,
            held: [Sum::default(); 4],
            unread: BTreeSet::new(),
            lost: Vec::new(),
            counted: 0,
        };
        rows.made_anew(&BTreeSet::from(Index::ALL), &log);
        assert_eq!((rows.rows().len(), rows.lost().len()), (stay, stay));
        // A row that takes that place later and is damaged has the mark of what is left of it.
        made(&connection, &rows, of(5), NotRead::NoJson).expect("something stands for it");
        let own = mark_of(5, "budget.set", NotRead::NoJson);
        assert_eq!(rows.lost().remove(0).1, own);
    }
}
