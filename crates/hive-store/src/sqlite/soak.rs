//! The measurements of the store on SQLite, as tests: the size of the file of `ep-7`, which every
//! change holds to its bound, and a simulated week, whose targets are kept for the soak of every
//! night.
//!
//! No code of Hive reads the real clock, so no test here times itself. The size of a file is a
//! count of pages, which no clock moves, and `the_file_of_ep_7_stays_under_its_bound` holds it on
//! every change. The targets of the week are fixed pieces of work, ignored on a change and kept
//! for the soak of every night, which runs them, `cargo test -p hive-store --release -- --ignored
//! sqlite::soak`, and times each from outside, against the budgets of the ingest rate and of the
//! queries. The section "Measured" of `docs/concepts/storage.md` gives the figures of the store
//! that they hold.
//!
//! The week is seven days of `ep-7`, the twelve hours of content production, each day with every
//! id made anew ([`day`]), as seven days of the same work would give them:
//!
//! - `a_simulated_week_is_taken` appends it through the writer thread, in batches of three, as
//!   hooks send them, with eight jobs in flight, so that the thread commits them in groups;
//! - `the_reads_of_a_simulated_week` reads every event in pages, and the events of each run and
//!   of each session;
//! - `the_rebuild_of_a_simulated_week` rebuilds every projection over it, through one state of
//!   the store and through pages.

use core::fmt::Write as _;
use core::num::NonZeroUsize;
use std::collections::BTreeSet;
use std::sync::mpsc::channel;
use std::time::Duration;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{RunId, SessionId};
use hive_core::time::Timestamp;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::SqliteStore;
use super::local::Roots;
use crate::contract::{MemoryStore, Reader, Scope, Store, StoreError, StoreId, Writer};
use crate::log::follow::Followers;
use crate::log::writer::Log;
use crate::projections::tree::Tree;

/// The file of `ep-7` after the checkpoint of `close`, as measured, in bytes.
const EP_7_FILE: u64 = 8_482_816;

/// The most that the file of `ep-7` may grow past what was measured, as a share of it: a fifth.
const EP_7_GROWTH: u64 = 5;

/// How many batches the week has in flight in the writer thread at once.
const IN_FLIGHT: NonZeroUsize = NonZeroUsize::new(8).expect("8 is not zero");

/// How long a target waits for an answer of the writer thread, by the timeout of a channel: far
/// past what it takes.
const WAIT: Duration = Duration::from_secs(60);

/// How many events a read of the week asks for.
const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("512 is not zero");

/// A new store in a new home of the kit. The home goes once the store is closed.
pub(super) fn opened(word: &str) -> (Home, SqliteStore) {
    let home = Home::new(word).expect("a home of the kit");
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(6)).expect("a seeded source never fails");
    let opened = SqliteStore::open(
        home.folder(),
        made,
        &Roots::default(),
        crate::sqlite::moving::Pause::none(),
    )
    .unwrap_or_else(|error| panic!("a new store opens: {error}"));
    (home, opened.store)
}

/// The texts of `ep-7`.
pub(super) fn ep_7() -> Vec<String> {
    Sample::Ep7.read().expect("the kit holds ep-7").texts
}

/// The texts of `ep-7` as the day `day` of a simulated week gives them, day 0 being `ep-7` itself.
/// Every id that a text names, of an event, a run, an agent, a session, a turn, a node or a
/// project, is made anew for the day: its first 80 bits stay, with its version, its variant and
/// its time, and its last 48 come from the id and the day. One id is made anew alike in every text
/// of the day, so a day holds runs, sessions and names of its own.
pub(super) fn day(texts: &[String], day: u8) -> Vec<String> {
    if day == 0 {
        return texts.to_vec();
    }
    texts.iter().map(|text| anew(text, day)).collect()
}

/// A text with every id in it made anew for the day.
fn anew(text: &str, day: u8) -> String {
    let bytes = text.as_bytes();
    let mut made = String::with_capacity(text.len());
    let (mut copied, mut at) = (0, 0);
    while at + 36 <= bytes.len() {
        if !is_id(&bytes[at..at + 36]) {
            at += 1;
            continue;
        }
        made.push_str(&text[copied..at + 24]);
        let digest = Sha256::new()
            .chain_update([day])
            .chain_update(&bytes[at..at + 36])
            .finalize();
        for byte in &digest[..6] {
            let _ = write!(made, "{byte:02x}");
        }
        at += 36;
        copied = at;
    }
    made.push_str(&text[copied..]);
    made
}

/// Whether 36 bytes are a UUID as an event writes it: lowercase hexadecimal digits in groups of 8,
/// 4, 4, 4 and 12, with a hyphen between two groups.
fn is_id(bytes: &[u8]) -> bool {
    bytes.iter().enumerate().all(|(at, byte)| match at {
        8 | 13 | 18 | 23 => *byte == b'-',
        _ => byte.is_ascii_digit() || (b'a'..=b'f').contains(byte),
    })
}

/// The texts of the week: seven days of `ep-7`.
fn week() -> Vec<String> {
    let texts = ep_7();
    (0..7).flat_map(|n| day(&texts, n)).collect()
}

/// A store that holds the week, appended in batches of 512 straight to the writer, the quickest
/// way: what the targets that read it start from.
fn the_week(word: &str) -> (Home, SqliteStore, Vec<String>) {
    let (home, mut store) = opened(word);
    let texts = week();
    for batch in texts.chunks(PAGE.get()) {
        store.append(batch.to_vec()).expect("the store appends");
    }
    (home, store, texts)
}

/// The projections of a rebuild: every projection of the crate that exists.
fn every() -> Followers {
    let mut followers = Followers::new();
    followers
        .add(Tree::default())
        .expect("one projection is named once");
    followers
}

/// Every event that a reader gives of a scope, read in pages.
fn read(reader: &dyn Reader, scope: &Scope) -> usize {
    let (mut at, mut read) = (None, 0);
    loop {
        let page = reader
            .read(scope, at.as_ref(), PAGE)
            .expect("the store reads");
        read += page.entries.len();
        at = page.until;
        if !page.more {
            return read;
        }
    }
}

/// Appends `ep-7` and closes the store, whose checkpoint leaves every page in the file, and holds
/// the size of the file to at most a fifth above what was measured. The appends take the texts in
/// batches of 64: the pages that a store needs depend on the texts and their order, not on the
/// cut of the batches and not on time, so the bound holds on every machine.
#[test]
fn the_file_of_ep_7_stays_under_its_bound() {
    let texts = ep_7();
    let (_home, mut store) = opened("soak-ep-7");
    for batch in texts.chunks(64) {
        store.append(batch.to_vec()).expect("the store appends");
    }
    let counts = Reader::counts(&store).expect("the store reads");
    assert_eq!(
        counts.held,
        texts.len() as u64,
        "every event of ep-7 is held"
    );
    let file = store.file().to_owned();
    store.close().expect("the store closes");
    let size = std::fs::metadata(&file).expect("the file is there").len();
    let bound = EP_7_FILE + EP_7_FILE / EP_7_GROWTH;
    assert!(
        size <= bound,
        "the file of ep-7 holds {size} bytes, {} an event, past its bound of {bound}: a column, an index or a table grew. Where the growth is meant, measure it again and write the new figure in EP_7_FILE and under Measured on docs/concepts/storage.md",
        size / texts.len() as u64
    );
}

/// The days of the week are events of their own: a day holds as many events as `ep-7`, and the
/// store reads them as it reads `ep-7`, with the same kinds and times.
#[test]
fn a_day_makes_every_id_anew_and_keeps_the_rest() {
    let texts = ep_7();
    let second = day(&texts, 1);
    // Compared whole, so that a failure names the rule and not the 10,789 texts of each side.
    assert!(day(&texts, 0) == texts, "the first day is ep-7 itself");
    assert!(second != day(&texts, 2), "each day makes its ids anew");
    for (text, anew) in texts.iter().zip(&second) {
        assert_eq!(text.len(), anew.len(), "an id made anew is as long");
        let (one, other): (Value, Value) = (
            serde_json::from_str(text).expect("a text of ep-7 is JSON"),
            serde_json::from_str(anew).expect("a text made anew is JSON"),
        );
        assert_ne!(one["id"], other["id"], "the id of every event is made anew");
        assert_eq!(
            (&one["kind"], &one["at"]),
            (&other["kind"], &other["at"]),
            "the kind and the time stay"
        );
    }
    let counts = |days: &[&[String]]| {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(1)).expect("a seeded source never fails");
        let mut store = MemoryStore::new(StoreId::new(made));
        for texts in days {
            store
                .append(texts.to_vec())
                .expect("the store in memory appends");
        }
        store.reader().counts().expect("the store in memory counts")
    };
    let (one, two) = (counts(&[&texts]), counts(&[&texts, &second]));
    assert_eq!(
        (two.held, two.unread, two.kept_out, two.contested),
        (2 * one.held, 2 * one.unread, 0, 0),
        "two days hold the events of two, read alike, and none is kept out or contested"
    );
}

/// Every night: the week appended through the writer thread, in batches of three with eight jobs
/// in flight, so that the thread commits what waits in groups. The nightly lane times it against
/// the budget of the ingest rate under `synchronous=FULL`.
#[test]
#[ignore = "every night: seven days of ep-7 through the writer thread, timed by the nightly lane"]
fn a_simulated_week_is_taken() {
    let texts = week();
    let (_home, store) = opened("soak-week");
    let (log, running) = Log::start(store, IN_FLIGHT).expect("the writer thread starts");
    let (answer, answers) = channel::<Result<usize, StoreError>>();
    let mut in_flight = 0;
    for batch in texts.chunks(3) {
        if in_flight == IN_FLIGHT.get() {
            answers
                .recv_timeout(WAIT)
                .expect("the writer thread answers a batch")
                .expect("the store appends");
            in_flight -= 1;
        }
        let (batch, answer) = (batch.to_vec(), answer.clone());
        log.run(
            move |store: &mut SqliteStore| store.append(batch).map(|appended| appended.len()),
            move |appended| {
                let _ = answer.send(appended);
            },
        )
        .expect("the writer thread runs");
        in_flight += 1;
    }
    for _ in 0..in_flight {
        answers
            .recv_timeout(WAIT)
            .expect("the writer thread answers a batch")
            .expect("the store appends");
    }
    let store = running.stop().expect("the writer thread stops");
    let counts = Reader::counts(&store).expect("the store reads");
    assert_eq!(
        counts.held,
        texts.len() as u64,
        "every event of the week is held"
    );
    store.close().expect("the store closes");
}

/// Every night: the week read back, every event in pages of 512, and the events of each run and
/// of each session in pages of 512.
#[test]
#[ignore = "every night: the reads of a simulated week, timed by the nightly lane"]
fn the_reads_of_a_simulated_week() {
    let (_home, store, texts) = the_week("soak-reads");
    let mut runs = BTreeSet::new();
    let mut sessions = BTreeSet::new();
    for text in &texts {
        let value: Value = serde_json::from_str(text).expect("a text of the week is JSON");
        runs.extend(
            value["run"]
                .as_str()
                .and_then(|run| run.parse::<RunId>().ok()),
        );
        sessions.extend(
            value["session"]
                .as_str()
                .and_then(|session| session.parse::<SessionId>().ok()),
        );
    }
    let reader = store.reader();
    assert_eq!(
        read(&reader, &Scope::All),
        texts.len(),
        "every event of the week is read"
    );
    let of_runs: usize = runs
        .iter()
        .map(|run| read(&reader, &Scope::Run(*run)))
        .sum();
    let of_sessions: usize = sessions
        .iter()
        .map(|session| read(&reader, &Scope::Session(*session)))
        .sum();
    assert_eq!(
        (runs.len(), sessions.len()),
        (7, 7 * 35),
        "each day holds its one run and its 35 sessions"
    );
    assert!(
        of_runs > 0 && of_sessions > 0,
        "the runs and the sessions hold events"
    );
    drop(reader);
    store.close().expect("the store closes");
}

/// Every night: every projection rebuilt over the week, through one state of the store and
/// through pages, which give the same projections.
#[test]
#[ignore = "every night: the rebuild of a simulated week, timed by the nightly lane"]
fn the_rebuild_of_a_simulated_week() {
    let (_home, store, _) = the_week("soak-rebuild");
    let mut pinned = every();
    let state = store.pinned().expect("the store reads");
    pinned.rebuild_pinned(&state).expect("the store reads");
    drop(state);
    let mut paged = every();
    paged.rebuild(&store.reader()).expect("the store reads");
    assert!(
        pinned.differs(&paged).is_empty(),
        "a rebuild of the week through one state of the store equals one through pages"
    );
    store.close().expect("the store closes");
}
