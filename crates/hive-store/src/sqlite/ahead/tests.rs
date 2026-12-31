//! The reader ahead against a plain reader of the same store: the same pages on every way, and
//! what becomes of the thread where the store fails, a thread panics or the caller goes away.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Condvar;
use std::time::Duration;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::time::Timestamp;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use serde_json::{Value, json};

use super::*;
use crate::contract::{Appended, Store as _, Writer as _};
use crate::sqlite::SqliteStore;
use crate::sqlite::damaged::DamagedRows;
use crate::sqlite::indexes::Index;
use crate::sqlite::rollup::RollUp;

/// The texts of a log: more than two stretches of the pages that the daemon reads.
const TEXTS: usize = 5_000;

/// A store that holds a log, in a home that is removed after it.
struct Log {
    store: SqliteStore,
    _home: Home,
}

/// The first texts of the sample `ep-7`, events that this build does not read among them. The
/// steps of an early turn are rolled up, so that positions inside its span have a derived check.
/// Every tenth text after them came before from another source and was replaced, so that an event
/// comes again.
fn log(word: &str) -> Log {
    let home = Home::new(word).expect("a home of the kit");
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
    let mut store = SqliteStore::open_for_a_test(home.folder(), made)
        .unwrap_or_else(|error| panic!("a new store opens: {error}"))
        .store;
    let mut texts = Sample::Ep7.read().expect("the sample reads").texts;
    texts.truncate(TEXTS);
    let later = texts.split_off(60);
    let mut turns = BTreeMap::<String, Vec<&String>>::new();
    for text in &texts {
        if let Value::String(turn) = &field(text, "turn") {
            turns.entry(turn.clone()).or_default().push(text);
        }
    }
    let (turn, of_turn) = (turns.into_iter())
        .max_by_key(|(_, texts)| texts.len())
        .expect("the sample states a turn");
    let steps = of_turn.len() - 2;
    let roll = RollUp {
        turn: serde_json::from_value(json!(turn)).expect("the id of a turn"),
        summary: with(
            of_turn[steps - 1],
            "id",
            json!("00000000-0000-7000-8000-0000000000a2"),
        ),
        steps: (of_turn[..steps].iter())
            .map(|text| serde_json::from_value(field(text, "id")).expect("an id"))
            .collect(),
    };
    store.append(texts.clone()).expect("the texts are taken");
    store.roll_up(roll).expect("the turn is rolled up");
    for texts in later.chunks(500) {
        let earlier = texts.iter().step_by(10);
        let earlier = earlier.map(|text| with(text, "source", json!("transcript_import")));
        store.append(earlier.collect()).expect("they are taken");
        store.append(texts.to_vec()).expect("they are taken");
    }
    Log { store, _home: home }
}

fn field(text: &str, name: &str) -> Value {
    serde_json::from_str::<Value>(text).expect("a text is JSON")[name].clone()
}

fn with(text: &str, name: &str, field: Value) -> String {
    let mut value: Value = serde_json::from_str(text).expect("a text is JSON");
    value[name] = field;
    value.to_string()
}

/// What a page says: its events, each with its position, whether it came again and its text, then
/// where it ends and whether more follow.
type Told = (Vec<(Position, bool, String)>, Option<Position>, bool);

fn told(page: &Page) -> Told {
    let events = page.entries.iter().map(|entry| {
        let event = entry.event().expect("a read of every event gives events");
        (event.position, event.again, event.text.get().to_owned())
    });
    (events.collect(), page.until, page.more)
}

/// The pages of a whole read, up to its end or the error that ended it.
fn pages(reader: &dyn Reader, limit: NonZeroUsize) -> (Vec<Told>, Option<String>) {
    let mut pages = Vec::new();
    let mut at = None;
    loop {
        match reader.read(&Scope::All, at.as_ref(), limit) {
            Ok(page) => {
                pages.push(told(&page));
                at = page.until;
                if !page.more {
                    return (pages, None);
                }
            }
            Err(error) => return (pages, Some(error.to_string())),
        }
    }
}

fn limit(of: usize) -> NonZeroUsize {
    NonZeroUsize::new(of).expect("a limit")
}

fn ahead(log: &Log, threads: usize, means: Means) -> LogAhead {
    LogAhead::with(log.store.reader(), Threads::Decoding(limit(threads)), means)
}

fn decoding(decode: Decode) -> Means {
    Means { decode, ..MEANS }
}

/// Whether a thread reads for the reader.
fn runs(reader: &LogAhead) -> bool {
    reader
        .run
        .lock()
        .expect("no test panicked under it")
        .is_some()
}

#[test]
fn the_pages_read_ahead_are_those_of_a_plain_reader() {
    let log = log("ahead-pages");
    let plain = log.store.reader();
    for size in [1, 7, 100, 512, 4_096, usize::MAX] {
        let want = pages(&plain, limit(size));
        assert_eq!(want.1, None);
        for (threads, bytes) in [(1, BYTES), (4, BYTES), (4, 1), (4, 100_000)] {
            let reader = ahead(&log, threads, Means { bytes, ..MEANS });
            for pass in 1..=2 {
                assert!(
                    pages(&reader, limit(size)) == want,
                    "the pages of {size} events, decoded on {threads} threads, in stretches of {bytes} bytes, in the pass {pass}, are those of a plain reader"
                );
                assert!(!runs(&reader), "the thread ended with the log");
            }
        }
    }
    let (whole, _) = pages(&plain, limit(512));
    assert!(
        whole.iter().flat_map(|page| &page.0).any(|event| event.1),
        "an event of the log came again"
    );
}

#[test]
fn an_empty_log_is_one_page_with_nothing() {
    let home = Home::new("ahead-empty").expect("a home of the kit");
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(8))
        .expect("a seeded source never fails");
    let store = SqliteStore::open_for_a_test(home.folder(), made)
        .unwrap_or_else(|error| panic!("a new store opens: {error}"))
        .store;
    let log = Log { store, _home: home };
    let reader = ahead(&log, 4, MEANS);
    assert_eq!(
        pages(&reader, limit(512)),
        (vec![(vec![], None, false)], None)
    );
}

#[test]
fn other_reads_leave_the_pages_ahead_as_they_are() {
    let log = log("ahead-other-reads");
    let plain = log.store.reader();
    let reader = ahead(&log, 4, MEANS);
    let mut at: Option<Position> = None;
    let first = plain.read(&Scope::All, None, limit(1)).expect("it reads");
    let first = first.entries[0].event().expect("an event").clone();
    loop {
        let page = |reader: &dyn Reader, scope: &Scope, after: Option<&Position>, size: usize| {
            told(&reader.read(scope, after, limit(size)).expect("it reads"))
        };
        assert_eq!(
            page(&reader, &Scope::All, at.as_ref(), 512),
            page(&plain, &Scope::All, at.as_ref(), 512)
        );
        let next = plain.read(&Scope::All, at.as_ref(), limit(512));
        let next = next.expect("it reads");
        at = next.until;
        if !next.more {
            break;
        }
        assert!(runs(&reader));
        // The same place with another limit, another place, and what is no page of the log.
        for (after, size) in [(at.as_ref(), 3), (Some(&first.position), 512)] {
            assert_eq!(
                page(&reader, &Scope::All, after, size),
                page(&plain, &Scope::All, after, size)
            );
        }
        let run = Scope::Run(first.stated.run.expect("the first event states its run"));
        assert_eq!(page(&reader, &run, None, 9), page(&plain, &run, None, 9));
        assert!(reader.get(first.event.id()).expect("it reads").is_some());
        assert_eq!(
            reader.counts().expect("it reads"),
            plain.counts().expect("it reads")
        );
    }
    assert!(!runs(&reader));
}

#[test]
fn a_row_that_does_not_read_is_a_part_of_its_page_as_for_a_plain_reader() {
    let log = log("ahead-damaged");
    let whole = pages(&log.store.reader(), limit(usize::MAX)).0;
    // Two in one page, one in another stretch, and the first and the last of the log.
    let last = (whole[0].1.expect("the log has an end").change()).get();
    let damaged = [1, 1_500, 1_501, 4_400, last];
    let number = |change: u64| i64::try_from(change).expect("a small change");
    for change in damaged {
        (log.store.connection)
            .execute(
                "UPDATE events SET text = '[]' WHERE change = ?1",
                [number(change)],
            )
            .expect("the row changes");
    }
    let plain = log.store.reader();
    for size in [7, 100, 512, usize::MAX] {
        let want = pages(&plain, limit(size));
        assert_eq!(want.1, None);
        for threads in [1, 4] {
            let reader = ahead(&log, threads, MEANS);
            assert!(pages(&reader, limit(size)) == want, "{size}, {threads}");
        }
    }
    // It is the log as it was, but for the texts of those rows.
    let now = pages(&plain, limit(usize::MAX)).0;
    assert_eq!((now[0].1, now[0].0.len()), (whole[0].1, whole[0].0.len()));
    let mut others = Vec::new();
    for (now, whole) in now[0].0.iter().zip(&whole[0].0) {
        assert_eq!((now.0, now.1), (whole.0, whole.1));
        if now.2 != whole.2 {
            others.push(now.0.change().get());
        }
    }
    assert_eq!(others, damaged);
    assert_eq!(log.store.damaged_rows().count(), 5);
}

#[test]
fn a_read_that_the_store_fails_is_an_error_after_the_stretches_before_it() {
    let log = log("ahead-fails");
    let (want, _) = pages(&log.store.reader(), limit(512));
    (log.store.connection)
        .execute_batch(
            "PRAGMA foreign_keys = OFF; UPDATE events SET change = 1000000 WHERE change = (SELECT max(change) FROM events)",
        )
        .expect("the row goes past the last change");
    for threads in [1, 4] {
        let reader = ahead(&log, threads, MEANS);
        let (got, error) = pages(&reader, limit(512));
        let said = "holds the change 1000000, past the last change of the store";
        assert!(error.is_some_and(|error| error.contains(said)), "{threads}");
        assert!(!got.is_empty() && got[..] == want[..got.len()], "{threads}");
        assert!(!runs(&reader), "the thread ended with the error");
    }
}

/// The change at whose row [`panics`] panics.
const PANICS_AT: u64 = 1_500;

fn panics(raw: Raw, store: StoreId) -> Result<Stored, Damage> {
    let stored = raw.decoded(store)?;
    assert!(
        stored.position.change().get() != PANICS_AT,
        "a test has this thread panic"
    );
    Ok(stored)
}

#[test]
fn a_thread_that_panics_is_an_error_of_the_read_and_no_wait() {
    let log = log("ahead-panic");
    let plain = log.store.reader();
    let (want, _) = pages(&plain, limit(512));
    for (threads, said) in [(1, "ended before the log did"), (4, "panicked")] {
        let reader = ahead(&log, threads, decoding(panics));
        let (got, error) = pages(&reader, limit(512));
        assert!(error.is_some_and(|error| error.contains(said)), "{threads}");
        assert!(got.len() < 3 && got[..] == want[..got.len()], "{threads}");
        assert!(!runs(&reader));
        // The next read is a plain one.
        let at = got.last().and_then(|page| page.1);
        let page = match &at {
            Some(at) => reader.read(&Scope::All, Some(at), limit(512)),
            None => plain.read(&Scope::All, None, limit(512)),
        };
        assert!(
            told(&page.expect("it reads")) == want[got.len()],
            "{threads}"
        );
    }
}

/// How many texts a decoder of a test took, how many it may take, and whether it took more.
struct Taken {
    counts: Mutex<(usize, usize, bool)>,
    changed: Condvar,
}

impl Taken {
    const fn new(may: usize) -> Self {
        Self {
            counts: Mutex::new((0, may, false)),
            changed: Condvar::new(),
        }
    }

    fn one(&self) {
        let mut counts = self.counts.lock().expect("no test panicked under it");
        counts.0 += 1;
        counts.2 |= counts.0 > counts.1;
        self.changed.notify_all();
    }

    /// Lets the decoder take `may` in all.
    fn may(&self, may: usize) {
        self.counts.lock().expect("no test panicked under it").1 = may;
    }

    /// Waits until the decoder took `count`, and says whether it took more than it might.
    fn reached(&self, count: usize) -> bool {
        let counts = self.counts.lock().expect("no test panicked under it");
        let counts = (self.changed)
            .wait_while(counts, |counts| counts.0 < count)
            .expect("no test panicked under it");
        counts.2
    }
}

static WAITING: Taken = Taken::new(2 * 4 * 64);

fn counted(raw: Raw, store: StoreId) -> Result<Stored, Damage> {
    WAITING.one();
    raw.decoded(store)
}

#[test]
fn one_stretch_of_four_pages_waits_and_the_thread_reads_no_further() {
    let log = log("ahead-waits");
    waits(ahead(&log, 4, decoding(counted)), PAGES.get(), &WAITING);
}

static WAITING_BY_BYTES: Taken = Taken::new(2 * 64);

fn counted_by_bytes(raw: Raw, store: StoreId) -> Result<Stored, Damage> {
    WAITING_BY_BYTES.one();
    raw.decoded(store)
}

#[test]
fn one_page_waits_where_its_texts_reach_the_bytes_of_a_stretch() {
    let log = log("ahead-waits-bytes");
    let means = Means {
        bytes: 1,
        ..decoding(counted_by_bytes)
    };
    waits(ahead(&log, 4, means), 1, &WAITING_BY_BYTES);
}

/// Takes ten stretches of `pages` pages from a reader whose decoder counts in `taken`, and holds that
/// the thread never has more than the one in hand and the one that waits.
fn waits(reader: LogAhead, pages: usize, taken: &Taken) {
    let stretch = pages * 64;
    let mut at = None;
    for given in 1..=10 {
        // The stretch in hand and the one that waits, and the next only once the caller has given
        // out the one in hand.
        taken.may((given + 1) * stretch);
        for _ in 0..pages {
            let page = reader.read(&Scope::All, at.as_ref(), limit(64));
            at = page.expect("it reads").until;
            assert!(!taken.reached((given + 1) * stretch), "{given}");
        }
    }
    drop(reader);
    assert!(!taken.reached(11 * stretch));
    let counts = taken.counts.lock().expect("no test panicked under it");
    assert_eq!(counts.0, 11 * stretch, "the thread ended and read no more");
}

#[test]
fn a_stretch_ends_with_the_page_with_which_its_texts_reach_the_bytes() {
    let log = log("ahead-bytes");
    let reader = log.store.reader();
    let (plain, _) = pages(&reader, limit(64));
    let of = |page: &Told| -> usize { page.0.iter().map(|event| event.2.len()).sum() };
    let (first, second) = (of(&plain[0]), of(&plain[1]));
    let four: usize = plain[..4].iter().map(of).sum();
    for (bytes, held) in [
        (0, 1),
        (first, 1),
        (first + 1, 2),
        (first + second, 2),
        (first + second + 1, 3),
        (four + 1, 4),
    ] {
        let read =
            |connection: &_| read::stretch(connection, reader.of(), None, limit(64), PAGES, bytes);
        let stretch = reader.reading(read).expect("it reads").expect("no place");
        assert_eq!(stretch.rows.len(), held * 64, "{bytes}");
        assert!(stretch.more, "the log goes on after it");
    }
}

fn no_thread() -> io::Result<thread::Builder> {
    Err(io::Error::other("a test gives no thread"))
}

/// Gives the thread that reads, and none that decodes with it.
fn one_thread() -> io::Result<thread::Builder> {
    if thread::current().name() == Some(NAME) {
        return no_thread();
    }
    (MEANS.starts)()
}

#[test]
fn a_log_is_read_whole_where_the_system_gives_no_thread() {
    let log = log("ahead-no-thread");
    let want = pages(&log.store.reader(), limit(512));
    for (starts, reads_ahead) in [(no_thread as Starts, false), (one_thread, true)] {
        let reader = ahead(&log, 4, Means { starts, ..MEANS });
        let page = reader.read(&Scope::All, None, limit(512));
        assert!(page.expect("it reads").more);
        assert_eq!(runs(&reader), reads_ahead);
        assert!(pages(&reader, limit(512)) == want, "{reads_ahead}");
    }
}

static GATE: Taken = Taken::new(usize::MAX);

/// Counts, and waits at the first text of the second stretch until the test lets it go on. Before the
/// last one it leaves the processor to the test many times, so that a drop that does not wait for it
/// is over first.
fn gated(raw: Raw, store: StoreId) -> Result<Stored, Damage> {
    if GATE.counts.lock().expect("no test panicked under it").0 == 8 * 64 - 1 {
        for _ in 0..100_000 {
            thread::yield_now();
        }
    }
    GATE.one();
    let counts = GATE.counts.lock().expect("no test panicked under it");
    let open = |counts: &mut (usize, usize, bool)| counts.0 > 4 * 64 && counts.1 == usize::MAX;
    drop((GATE.changed.wait_while(counts, open)).expect("no test panicked under it"));
    raw.decoded(store)
}

/// Lets the decoder at the gate go on as it is dropped, also where the test fails before.
struct Opens;

impl Drop for Opens {
    fn drop(&mut self) {
        GATE.may(usize::MAX - 1);
        GATE.changed.notify_all();
    }
}

#[test]
fn the_journal_is_cut_while_the_thread_decodes_and_once_the_caller_went_away() {
    let log = log("ahead-journal");
    // A pass that the store itself runs would keep the journal from the test as well.
    log.store.checkpoints.settled(Duration::from_secs(60));
    let cut = || -> i64 {
        let cut = "PRAGMA wal_checkpoint(TRUNCATE)";
        (log.store.connection.query_row(cut, [], |row| row.get(0))).expect("the journal is asked")
    };
    let reader = ahead(&log, 1, decoding(gated));
    let opens = Opens;
    let page = reader.read(&Scope::All, None, limit(64));
    assert!(page.expect("it reads").more);
    // The thread stands in the decoding of its second stretch, and the walk over the indexes, which is one read of
    // the store, is over.
    GATE.reached(4 * 64 + 1);
    let is_over = || {
        let given = reader.given.lock().expect("no test panicked under it");
        let beside = given.as_ref().and_then(|given| given.beside.as_ref());
        beside.expect("a thread walks").is_over()
    };
    while !is_over() {
        thread::yield_now();
    }
    assert_eq!(cut(), 0, "no transaction is open while the thread decodes");
    drop(opens);
    drop(reader);
    let counts = GATE.counts.lock().expect("no test panicked under it");
    let decoded = counts.0;
    drop(counts);
    assert_eq!(decoded, 8 * 64, "the drop waits for what the thread is in");
    assert_eq!(cut(), 0, "nor once the caller went away in the middle");
}

#[test]
fn a_machine_of_one_processor_runs_no_thread() {
    assert_eq!(Threads::on(0), Threads::None);
    assert_eq!(Threads::on(1), Threads::None);
    assert_eq!(Threads::on(2), Threads::Decoding(limit(1)));
    assert_eq!(Threads::on(4), Threads::Decoding(limit(3)));
    assert_eq!(Threads::on(64), Threads::Decoding(limit(4)));
    let log = log("ahead-alone");
    let reader = LogAhead::with(log.store.reader(), Threads::None, MEANS);
    let page = reader.read(&Scope::All, None, limit(64));
    assert!(page.expect("it reads").more && !runs(&reader));
}

/// The index of the kinds loses the entry of a change.
fn index_loses(store: &SqliteStore, change: u64) {
    (store.connection)
        .execute_batch(&format!(
            "DROP INDEX events_of_kind;
             CREATE INDEX events_of_kind ON events (kind) WHERE change <> {change};
             PRAGMA writable_schema = ON;
             UPDATE sqlite_schema SET sql = 'CREATE INDEX events_of_kind ON events (kind)' WHERE name = 'events_of_kind';
             PRAGMA writable_schema = OFF;"
        ))
        .expect("the index loses the entry");
}

/// The index of the kinds lost the entry of an event. The read of the whole log says so also where no thread walks through
/// the indexes beside it: on a machine of one processor, where the system gives no thread, and where one page holds all.
#[test]
fn an_index_is_held_against_the_log_where_no_thread_walks_through_it() {
    let log = log("ahead-no-walk");
    let (last, _) = read::last(&log.store.connection).expect("it reads");
    index_loses(&log.store, last);
    let no_thread = Means {
        starts: no_thread,
        ..MEANS
    };
    let four = Threads::Decoding(limit(4));
    for (threads, means, size) in [
        (Threads::None, MEANS, 64),
        (four, no_thread, 64),
        (four, MEANS, usize::MAX),
    ] {
        // Each notes what it finds in a place of its own.
        let reader = SqliteReader {
            id: log.store.id,
            file: log.store.file.clone(),
            connection: Mutex::new(None),
            idle: std::sync::Weak::new(),
            damaged: DamagedRows::default(),
        };
        let count = reader.damaged.clone();
        let reader = LogAhead::with(reader, threads, means);
        pages(&reader, limit(size));
        assert_eq!(count.indexes(), [Index::Kinds], "{threads:?}, {size}");
        assert_eq!(count.unknown(), 1, "{threads:?}, {size}");
    }
}

/// The store takes an event after the log was read and before the indexes are walked through. What the walk finds is not
/// of the log that was read, and no index of a whole store is taken for a damaged one. Of its own state it says what
/// an index lacks, and there it looks at the rows themselves, so an event that the caller was not given is none.
#[test]
fn a_walk_over_the_indexes_of_a_later_state_says_nothing() {
    let mut log = log("ahead-walked");
    let reader = LogAhead::with(log.store.reader(), Threads::None, MEANS);
    let page = reader.read(&Scope::All, None, limit(usize::MAX));
    let page = page.expect("it reads");
    let last = page.until.expect("the log holds events").change().get();
    let mut held = Held::default();
    for event in page.entries.iter().filter_map(Entry::event) {
        held.take(event);
    }
    let walked = |store: &SqliteStore| {
        let none = BTreeSet::new();
        let walked = indexes::walked(&store.connection, &none, &AtomicBool::new(false));
        walked.expect("they read").expect("nothing stops it")
    };
    let count = log.store.damaged_rows();
    let compares = |last: u64, walked: Option<Walked>| {
        let compared = reader.compares(last, &held, walked);
        compared.expect("they read");
        count.indexes().len()
    };
    let before = walked(&log.store);
    assert_eq!((compares(last, Some(before)), compares(last, None)), (0, 0));
    let id = json!("00000000-0000-7000-8000-0000000000a3");
    let new = with(
        page.entries[0].event().expect("an event").text.get(),
        "id",
        id,
    );
    log.store.append(vec![new]).expect("it is taken");
    let after = walked(&log.store);
    assert_eq!(after.last, last + 1);
    assert_eq!((compares(last, Some(after)), compares(last, None)), (0, 0));
    assert_eq!(compares(last + 1, Some(after)), 0);
    index_loses(&log.store, 5);
    assert_eq!(compares(last, None), 0);
    assert_eq!(compares(last + 1, None), 1);
}

/// An event that moves while the whole log is read is given twice, at its place before and at the one after. The
/// index of the kinds holds it once, and lacks nothing.
#[test]
fn an_event_that_moves_while_the_log_is_read_is_none_that_the_index_lacks() {
    let mut log = log("ahead-moved");
    let reader = LogAhead::with(log.store.reader(), Threads::None, MEANS);
    let first = reader.read(&Scope::All, None, limit(64));
    let first = first.expect("it reads");
    let moves = first.entries[0].event().expect("an event");
    // Of two texts of it that say more than it does, one comes first by the rule of the held event.
    let made = ["", "zz"].map(|more| {
        let mut data = field(moves.text.get(), "data");
        data[format!("{more}a")] = json!(1);
        let made = log.store.append(vec![with(moves.text.get(), "data", data)]);
        let made = made.expect("the text is taken");
        matches!(made[..], [Appended::Replaced { .. }])
    });
    assert!(made.contains(&true), "the event moves");
    let (mut after, mut again) = (first.until, false);
    loop {
        let page = reader.read(&Scope::All, after.as_ref(), limit(64));
        let page = page.expect("it reads");
        let mut events = page.entries.iter().filter_map(Entry::event);
        again |= events.any(|event| event.stated.id == moves.stated.id);
        after = page.until;
        if !page.more {
            break;
        }
    }
    assert!(again, "it was given twice");
    assert_eq!(log.store.damaged_rows().unknown(), 0);
    assert!(log.store.damaged_rows().stands(Index::Kinds));
}
