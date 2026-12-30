//! The reading again on several threads against the reading on one: what it writes, event by event, and
//! what becomes of it where a text panics, a row does not read or the system gives no thread.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Condvar, Mutex};
use std::thread::ThreadId;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use rusqlite::Connection;
use serde_json::{Value, json};

use super::super::{Reread, SqliteStore, count, read_held, reread_by};
use super::*;
use crate::contract::Writer as _;

/// The rows of a part in these tests.
const PART: usize = 16;

/// The mark of the build that reads the log again here.
const MARK: [u8; 32] = [7; 32];

fn means(threads: usize) -> Means {
    Means {
        threads,
        part: PART,
        ..Means::here()
    }
}

/// A store over many parts, as a build of other kinds left it: every other event that this build
/// reads is marked wrongly, as is each that it does not, and no name is held. Events that this build cannot read stand in it, and starts of runs, of which each
/// is followed by one of another run under the same name.
fn log(word: &str) -> (SqliteStore, Home) {
    let home = Home::new(word).expect("a home of the kit");
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
    let mut store = SqliteStore::open_for_a_test(home.folder(), made)
        .unwrap_or_else(|error| panic!("a new store opens: {error}"))
        .store;
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(20 * PART);
    let start = (texts.iter())
        .find(|text| text.contains(r#""kind":"run.started""#))
        .expect("the sample starts a run")
        .clone();
    for (at, n) in (0..20).map(|n| (n * (PART + 1), n)) {
        let mut value: Value = serde_json::from_str(&start).expect("a text is JSON");
        value["id"] = json!(format!("00000000-0000-7000-8000-0000000001{n:02x}"));
        value["run"] = json!(format!("00000000-0000-7000-8000-0000000002{n:02x}"));
        value["data"]["name"] = json!(format!("run-{}", n / 2));
        texts.insert(at, value.to_string());
    }
    store.append(texts).expect("the texts are taken");
    (store.connection)
        .execute_batch(
            "UPDATE events SET unread = CASE unread WHEN 1 THEN 0 ELSE change % 2 END; DELETE FROM names;
             CREATE TEMP TABLE wrote (n INTEGER PRIMARY KEY, what TEXT NOT NULL);
             CREATE TEMP TRIGGER marks AFTER UPDATE ON main.events
             BEGIN INSERT INTO wrote (what) VALUES ('mark ' || new.change || ' ' || new.unread); END;
             CREATE TEMP TRIGGER claims BEFORE INSERT ON main.names
             BEGIN INSERT INTO wrote (what) VALUES ('claim ' || new.name || ' ' || hex(new.run)); END;
             CREATE TEMP TRIGGER counts AFTER UPDATE ON main.store
             BEGIN INSERT INTO wrote (what) VALUES ('store ' || new.unread || ' ' || new.contested); END;",
        )
        .expect("the store is as another build left it, and tells what is written");
    (store, home)
}

/// Each write of a reading again, in the order in which it was made, and what the reading gives. The
/// store is as before after it.
fn wrote(
    connection: &Connection,
    means: Means,
    read: impl Fn(String) -> Option<ReadEvent> + Sync,
) -> (Vec<String>, Reread) {
    connection.execute_batch("BEGIN").expect("a transaction");
    let file = std::path::Path::new(connection.path().expect("the store has a file"));
    let reread = reread_by(connection, file, &MARK, read, means).expect("the log is read again");
    let wrote = (connection.prepare("SELECT what FROM wrote ORDER BY n"))
        .expect("a statement")
        .query_map([], |row| row.get(0))
        .expect("the writes read")
        .collect::<rusqlite::Result<_>>()
        .expect("the writes read");
    connection.execute_batch("ROLLBACK").expect("the end of it");
    (wrote, reread)
}

/// What a reading again has to write, worked out from the rows one after the other.
fn wanted(connection: &Connection) -> (Vec<String>, Reread) {
    let (mut wrote, mut reread) = (Vec::new(), Reread::default());
    let (mut names, mut unread) = (BTreeSet::new(), 0);
    let mut rows = (connection.prepare("SELECT change, text, unread FROM events ORDER BY change"))
        .expect("a statement");
    let rows = rows
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("the events read");
    for row in rows {
        let (change, text, before): (i64, String, bool) = row.expect("the events read");
        let event = read_held(text);
        unread += u64::from(event.is_none());
        if event.is_none() != before {
            wrote.push(format!("mark {change} {}", u8::from(event.is_none())));
            reread.read += u64::from(before);
            reread.unread += u64::from(!before);
        }
        if let Some((_, name, run)) = event.as_ref().and_then(append::start_of) {
            let run = run.as_bytes().iter().map(|byte| format!("{byte:02X}"));
            wrote.push(format!(
                "claim {} {}",
                name.as_str(),
                run.collect::<String>()
            ));
            match names.insert(name.clone()) {
                true => reread.claimed += 1,
                false => reread.contested += 1,
            }
        }
    }
    wrote.push(format!(
        "store {} {}",
        count(unread),
        count(reread.contested)
    ));
    (wrote, reread)
}

/// A reading that holds the first text until a text of the second part was read, so that a later part is
/// done before an earlier one.
fn first_after_second(
    connection: &Connection,
) -> impl Fn(String) -> Option<ReadEvent> + Sync + use<> {
    let text = |before: usize| -> String {
        connection
            .query_row(
                "SELECT text FROM events ORDER BY change LIMIT 1 OFFSET ?1",
                [count(before as u64)],
                |row| row.get(0),
            )
            .expect("the text reads")
    };
    let (first, second) = (text(0), text(2 * PART - 1));
    let (is_read, tells) = (Mutex::new(false), Condvar::new());
    move |text| {
        if text == first {
            let guard = is_read.lock().expect("no panic held the lock");
            drop(tells.wait_while(guard, |is_read| !*is_read));
        } else if text == second {
            *is_read.lock().expect("no panic held the lock") = true;
            tells.notify_all();
        }
        read_held(text)
    }
}

#[test]
fn several_threads_write_what_one_writes_in_the_same_order() {
    let (store, _home) = log("store-reread-order");
    let connection = &store.connection;
    let wanted = wanted(connection);
    let Reread {
        read,
        claimed,
        contested,
        unread,
    } = wanted.1;
    assert!(
        read > 0 && claimed > 9 && contested > 9 && unread > 0,
        "{:?}",
        wanted.1
    );
    assert!(wanted.0.len() > 10 * PART);
    for threads in 0..=4 {
        assert_eq!(
            wrote(connection, means(threads), read_held),
            wanted,
            "{threads}"
        );
    }
    for threads in 2..=4 {
        let read = first_after_second(connection);
        assert_eq!(wrote(connection, means(threads), read), wanted, "{threads}");
    }
}

#[test]
fn a_thread_that_the_system_does_not_give_leaves_its_part_to_the_others() {
    thread_local! {
        static LEFT: Cell<usize> = const { Cell::new(0) };
    }
    let starts: Starts = || {
        LEFT.set((LEFT.get().checked_sub(1)).ok_or_else(|| io::Error::other("no thread is left"))?);
        Ok(thread::Builder::new())
    };
    let (store, _home) = log("store-reread-threads");
    let wanted = wanted(&store.connection);
    for left in 0..=3 {
        LEFT.set(left);
        let means = Means { starts, ..means(4) };
        assert_eq!(wrote(&store.connection, means, read_held), wanted, "{left}");
        assert_eq!(LEFT.get(), 0);
    }
}

/// So many rows, without a text that says anything.
fn rows(from: usize, to: usize) -> Vec<Held> {
    (from..to)
        .map(|change| Held {
            change: count(change as u64),
            unread: false,
            id: None,
            first: None,
            text: Ok("text".to_owned()),
        })
        .collect()
}

/// Each thread decodes as many parts as each other one, and the thread that calls none.
#[test]
fn the_parts_go_to_the_threads_in_turn() {
    for threads in 1..=4 {
        let texts = Mutex::new(HashMap::<ThreadId, usize>::new());
        let read = |_| {
            let mut texts = texts.lock().expect("no panic held the lock");
            *texts.entry(thread::current().id()).or_default() += 1;
            None
        };
        let mut parts = (0..3 * threads).map(|part| rows(part * PART, (part + 1) * PART));
        let next = || Ok::<_, ()>(parts.next().unwrap_or_default());
        assert_eq!(in_order(means(threads), next, &read, |_| Ok(())), Ok(()));
        let texts = texts.into_inner().expect("no panic held the lock");
        assert!(!texts.contains_key(&thread::current().id()));
        let each: Vec<usize> = texts.into_values().collect();
        assert_eq!(each, vec![3 * PART; threads]);
    }
}

#[test]
fn a_log_of_one_part_starts_no_thread() {
    let starts: Starts = || panic!("a thread is started");
    let means = Means { starts, ..means(4) };
    let mut parts = vec![rows(0, PART - 1)].into_iter();
    let mut taken = 0;
    let next = || Ok::<_, ()>(parts.next().unwrap_or_default());
    let take = |_| {
        taken += 1;
        Ok(())
    };
    assert_eq!(in_order(means, next, &|_| None, take), Ok(()));
    assert_eq!(taken, PART - 1);
}

/// Each part is read once room for it is there, and no sooner: two for each thread, or as many as the bytes
/// let, and one beside them that waits to be given. So it goes up to the last one.
#[test]
fn the_parts_that_wait_have_a_bound() {
    for (threads, bytes, most) in [(1, BYTES, 3), (4, BYTES, 9), (4, 1, 2), (4, 5 * PART, 3)] {
        let means = Means {
            bytes,
            ..means(threads)
        };
        let (read, taken, mut widths) = (Cell::new(0), Cell::new(0), Vec::new());
        let next = || {
            let part = rows(read.get(), (read.get() + PART).min(40 * PART));
            read.set(read.get() + part.len());
            if !part.is_empty() {
                widths.push((read.get() - taken.get()) / PART);
            }
            Ok::<_, ()>(part)
        };
        let take = |again: Again| {
            assert_eq!(again.change, count(taken.get() as u64));
            taken.set(taken.get() + 1);
            Ok(())
        };
        assert_eq!(in_order(means, next, &|_| None, take), Ok(()));
        assert_eq!((read.get(), taken.get()), (40 * PART, 40 * PART));
        let wanted: Vec<usize> = (1..=40).map(|part| most.min(part)).collect();
        assert_eq!(widths, wanted, "{threads} threads, {bytes} bytes");
    }
}

#[test]
fn an_error_ends_it_and_a_panic_goes_on_in_the_thread_that_calls() {
    for threads in 0..=4 {
        let mut parts = 0;
        let next = || {
            parts += 1;
            match parts {
                5 => Err("a row does not read"),
                _ => Ok(rows(0, PART)),
            }
        };
        let ended = in_order(means(threads), next, &|_| None, |_| Ok(()));
        assert_eq!(ended, Err("a row does not read"));

        let next = || Ok(rows(0, PART));
        let ended = in_order(means(threads), next, &|_| None, |_| {
            Err("a mark is not written")
        });
        assert_eq!(ended, Err("a mark is not written"));

        let ended = catch_unwind(AssertUnwindSafe(|| {
            let read = |_| -> Option<ReadEvent> { panic!("this text panics") };
            in_order(
                means(threads),
                || Ok::<_, ()>(rows(0, PART)),
                &read,
                |_| Ok(()),
            )
        }));
        let why = ended.expect_err("it panics");
        assert_eq!(why.downcast_ref(), Some(&"this text panics"), "{threads}");
    }
}
