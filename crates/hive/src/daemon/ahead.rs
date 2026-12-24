//! The log read ahead of the turn at the projections of the hub.
//!
//! After each job that the writer of the store kept, the projections of the hub take what it wrote,
//! with the turn at them and the hub free (`hub/follow.rs`). A read of the store may wait for the
//! disk: beside a sync of the database file such a read took 14 s in the soak on Windows, and every
//! request that needs the projections waited with it. So whoever waits for a job reads the log here
//! first ([`Ahead::read`]), with neither the turn nor the hub and on a connection of its own, and the
//! catch up then takes the pages that were read ([`Pages`]).
//!
//! - **One cursor.** The pages follow each other from the position that the projections reached, each
//!   after the end of the one before, so the hub takes them as it would have read them, an event
//!   that comes again included. Where the hub stands anywhere else, as after a rebuild or a catch
//!   up of its own, the pages go, and the hub reads the store itself and says where it stands
//!   ([`Ahead::stands`]). The projections of a fresh home stand at no position, from which nothing is
//!   read ahead, so the log of its first job is read with the turn.
//! - **An event that comes again** has the hub ask the store where its id stood before, to find the
//!   folded group that held it (`hive_store::log::follow`, the net). What it asks,
//!   [`Reader::get`] and [`Reader::earlier`], is read with the page of the event and goes with it. A
//!   projection that cannot take such an event in its place, as the tree, is then built again, and
//!   every one that is parted by group with it, each by a read of the log from its start. Those
//!   reads run with the turn: they are not read ahead.
//! - **One read for many.** The jobs of a group of the writer are answered together. The first that
//!   comes reads, and one whose job was kept before a later read began waits for that read and makes
//!   none of its own.
//! - **What was read is enough.** A read says the position up to which the store held everything that
//!   was kept before it, and the hub takes the pages alone where they reach it. Where they do not,
//!   as after they went, or where the read failed, the catch up reads the store with the turn. The
//!   first read ahead that fails after one that passed is said, since each catch up waits for the
//!   disk with the turn from there on.
//! - **What memory it takes.** At most [`MOST`] pages of [`PAGE`] events wait. A read past them is left
//!   to the catch up, so what one job of more than 8,192 events wrote is read with the turn.

use core::fmt;
use core::num::NonZeroUsize;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_store::contract::{
    Counts, Difference, Earlier, Page, Position, ReadError, Reader, Scope, StoreError, StoreId,
    Stored,
};
use uuid::Uuid;

use super::diagnostics::Diagnostics;

/// What the first read ahead that fails says.
const NOT_AHEAD: &str = "hive daemon: the log could not be read ahead of the hub, so the daemon reads it while its requests wait, and tries again after each change";

/// The most pages that wait for the hub.
const MOST: usize = 16;

/// The events of a page.
const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("a page holds an event");

/// The log read ahead of the lock of the hub (the module doc).
pub struct Ahead {
    reader: Box<dyn Reader + Send + Sync>,
    /// To which the first read that fails is said.
    diagnostics: Diagnostics,
    /// Held through a read, so that one reads at a time: the last read that ended well.
    turn: Mutex<LastRead>,
    /// The reads asked for.
    asked: AtomicU64,
    held: Mutex<Held>,
}

/// The last read that ended well.
#[derive(Default)]
struct LastRead {
    /// The reads asked for before it began.
    asked: u64,
    /// The end of the log as it found it.
    through: Option<Position>,
    /// Whether the read after it failed.
    failed: bool,
}

/// The pages that wait for the hub.
#[derive(Default)]
struct Held {
    /// The end of the last page that was read, where the next read starts, or where the hub said
    /// that it stands. `None` until it said so.
    until: Option<Position>,
    /// The pages, each with the position that it was read after.
    pages: VecDeque<(Position, Read)>,
}

/// A page, with what the store says of the events of it that come again.
struct Read {
    page: Page,
    again: Again,
}

/// What a store says of events that come again.
#[derive(Default)]
struct Again {
    /// What it holds of each ([`Reader::get`]).
    held: BTreeMap<Uuid, Option<Stored>>,
    /// Where each stood before a change ([`Reader::earlier`]).
    earlier: BTreeMap<(Uuid, u64), Vec<Earlier>>,
}

impl Read {
    /// The page of the whole log after `after`, from `reader`.
    fn of(reader: &dyn Reader, after: &Position) -> Result<Self, ReadError> {
        let page = reader.read(&Scope::All, Some(after), PAGE)?;
        let mut again = Again::default();
        for event in page.entries.iter().filter_map(|entry| entry.event()) {
            if event.again {
                let (id, before) = (event.event.id(), event.position.change().get());
                let earlier = reader.earlier(id, before).map_err(ReadError::Store)?;
                again.earlier.insert((id, before), earlier);
                if let Entry::Vacant(held) = again.held.entry(id) {
                    held.insert(reader.get(id).map_err(ReadError::Store)?);
                }
            }
        }
        Ok(Self { page, again })
    }
}

/// A lock whose holder panicked guards what stands whole.
fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl fmt::Debug for Ahead {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ahead").finish_non_exhaustive()
    }
}

impl Ahead {
    /// The log read through `reader`, once the hub said where it stands. The first read that
    /// fails is said to `diagnostics`.
    pub fn over(reader: Box<dyn Reader + Send + Sync>, diagnostics: Diagnostics) -> Self {
        Self {
            reader,
            diagnostics,
            turn: Mutex::default(),
            asked: AtomicU64::new(0),
            held: Mutex::default(),
        }
    }

    /// Reads what the log holds past the pages that wait, and gives a position up to which the log
    /// holds every event that was kept before this call, or `None` where it was not read. It blocks
    /// on the disk.
    pub fn read(&self) -> Option<Position> {
        let ticket = self.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let mut served = lock(&self.turn);
        if served.asked >= ticket {
            return served.through;
        }
        let begun = self.asked.load(Ordering::SeqCst);
        loop {
            let after = {
                let held = lock(&self.held);
                match held.until {
                    Some(until) if held.pages.len() < MOST => until,
                    _ => return None,
                }
            };
            let read = match Read::of(self.reader.as_ref(), &after) {
                Ok(read) => read,
                Err(why) => {
                    if !core::mem::replace(&mut served.failed, true) {
                        self.diagnostics.say(format!("{NOT_AHEAD}: {why}"));
                    }
                    return None;
                }
            };
            let more = read.page.more;
            let mut held = lock(&self.held);
            if held.until != Some(after) {
                // The hub went elsewhere meanwhile.
                return None;
            }
            if let Some(until) = read.page.until.filter(|until| *until != after) {
                held.until = Some(until);
                held.pages.push_back((after, read));
            }
            if !more {
                *served = LastRead {
                    asked: begun,
                    through: held.until,
                    failed: false,
                };
                return held.until;
            }
        }
    }

    /// The hub says that its projections reached `at`: where the pages do not go on from there, they
    /// go, and the next read starts there.
    pub fn stands(&self, at: Option<&Position>) {
        let mut held = lock(&self.held);
        let next = held.pages.front().map(|(after, _)| *after).or(held.until);
        if next.as_ref() != at {
            *held = Held {
                until: at.copied(),
                pages: VecDeque::new(),
            };
        }
    }

    /// The page of the log after `after`, where it was read, which says that there is more up to
    /// `through`: an empty one at `through` or past it, and `None` where the pages do not hold it.
    fn page(&self, after: &Position, through: &Position) -> Option<Read> {
        let mut held = lock(&self.held);
        match held.pages.front() {
            Some((from, _)) if from == after => {
                let (_, mut read) = held.pages.pop_front()?;
                let until = read.page.until.unwrap_or(*after);
                read.page.more = !held.pages.is_empty() || until.change() < through.change();
                Some(read)
            }
            None if held.until.as_ref() == Some(after) && after.change() >= through.change() => {
                Some(Read {
                    page: Page {
                        entries: Vec::new(),
                        until: Some(*after),
                        more: false,
                    },
                    again: Again::default(),
                })
            }
            _ => None,
        }
    }
}

/// A reader of the hub that takes what was read ahead for a read of the whole log and for what the
/// store says of the events of it that come again, and asks the store for everything else.
pub struct Pages<'a> {
    /// The reader of the hub.
    reader: &'a (dyn Reader + Sync),
    /// What was read ahead.
    ahead: &'a Ahead,
    /// The end of the log that the read of the caller gave ([`Ahead::read`]).
    through: Position,
    /// What was read of the events that come again, of the page that it gave last.
    again: Mutex<Again>,
}

impl<'a> Pages<'a> {
    /// The reader of the hub, `reader`, over what `ahead` read up to `through`.
    pub fn new(reader: &'a (dyn Reader + Sync), ahead: &'a Ahead, through: Position) -> Self {
        Self {
            reader,
            ahead,
            through,
            again: Mutex::default(),
        }
    }
}

impl Reader for Pages<'_> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        if matches!(scope, Scope::All)
            && let Some(after) = after
            && let Some(read) = self.ahead.page(after, &self.through)
        {
            *lock(&self.again) = read.again;
            return Ok(read.page);
        }
        self.reader.read(scope, after, limit)
    }

    fn ids_of(
        &self,
        scope: &Scope,
        until: u64,
        page: NonZeroUsize,
    ) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
        self.reader.ids_of(scope, until, page)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        let read = lock(&self.again).earlier.get(&(id, before)).cloned();
        read.map_or_else(|| self.reader.earlier(id, before), Ok)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        let read = lock(&self.again).held.get(&id).cloned();
        read.map_or_else(|| self.reader.get(id), Ok)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize};

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;
    use hive_store::contract::{MemoryReader, MemoryStore, Store as _, Writer as _};
    use hive_store::log::fold::MemoryFolds;
    use hive_store::log::follow::Followers;
    use hive_store::projections::time::Time;
    use hive_testkit::mock_api::golden::GoldenLog;

    use super::*;

    /// What a test does once a read of the log took its page, before the read ends.
    type During = Box<dyn Fn() + Send + Sync>;

    /// A reader of a test that counts its reads of the log, and fails each, and each question for an
    /// event, once it is told to.
    struct Counted {
        reader: MemoryReader,
        reads: Arc<AtomicUsize>,
        fails: Arc<AtomicBool>,
        /// The most events of a page.
        most: NonZeroUsize,
        during: Option<During>,
    }

    impl Counted {
        /// Over `store`, with its reads counted by `reads`.
        fn of(store: &MemoryStore, reads: &Arc<AtomicUsize>) -> Self {
            Self {
                reader: store.reader(),
                reads: Arc::clone(reads),
                fails: Arc::default(),
                most: PAGE,
                during: None,
            }
        }

        /// The error of a reader that fails.
        fn asked(&self, what: &str) -> Result<(), StoreError> {
            match self.fails.load(Ordering::SeqCst) {
                true => Err(StoreError::new(format!("the test fails {what}"))),
                false => Ok(()),
            }
        }
    }

    impl Reader for Counted {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.asked(&format!(
                "the read of the log after {:?}",
                after.map(Position::change)
            ))
            .map_err(ReadError::Store)?;
            let page = self.reader.read(scope, after, limit.min(self.most));
            if let Some(during) = &self.during {
                during();
            }
            page
        }

        fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
            self.asked("the earlier places of an event")?;
            self.reader.earlier(id, before)
        }

        fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
            self.asked("the read of one event")?;
            self.reader.get(id)
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// A store that holds the first events of a golden log, the texts that follow, and what is read
    /// ahead of it from the end of those events, with the count of its reads.
    fn begun() -> (MemoryStore, Vec<String>, Ahead, Position, Arc<AtomicUsize>) {
        let log = GoldenLog::read(&hive_testkit::golden::logs().join("findings"))
            .unwrap_or_else(|why| panic!("{why}"));
        let mut texts = log.texts;
        let rest = texts.split_off(2);
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let id = draw(&SimulatedClock::new(at), &SeededEntropy::new(3)).expect("entropy draws");
        let mut store = MemoryStore::new(StoreId::new(id));
        store.append(texts).expect("the store takes the texts");
        let reads = Arc::new(AtomicUsize::new(0));
        let ahead = over(Counted::of(&store, &reads));
        let at = end(&store);
        ahead.stands(Some(&at));
        (store, rest, ahead, at, reads)
    }

    /// What is read ahead through `reader`, whose lines go nowhere.
    fn over(reader: Counted) -> Ahead {
        Ahead::over(Box::new(reader), Diagnostics::new().0)
    }

    /// The end of the log of `store`.
    fn end(store: &MemoryStore) -> Position {
        let whole = NonZeroUsize::new(10_000).expect("a page");
        let page = store.reader().read(&Scope::All, None, whole);
        page.expect("the log is read")
            .until
            .expect("the log holds events")
    }

    /// The changes that a hub at `at` takes, whose own reader is `reader`, and where it stands then.
    fn taken(
        reader: &(dyn Reader + Sync),
        (ahead, through): (&Ahead, Position),
        mut at: Position,
    ) -> (Vec<u64>, Position) {
        let pages = Pages::new(reader, ahead, through);
        let mut changes = Vec::new();
        loop {
            let page = (pages.read(&Scope::All, Some(&at), PAGE)).expect("the log is read");
            let events = page.entries.iter().filter_map(|entry| entry.event());
            changes.extend(events.map(|event| event.position.change().get()));
            at = page.until.expect("a page says where it ends");
            if !page.more {
                ahead.stands(Some(&at));
                return (changes, at);
            }
        }
    }

    /// A reader of the hub that must not be asked.
    fn refuses(store: &MemoryStore) -> Counted {
        let refuses = Counted::of(store, &Arc::default());
        refuses.fails.store(true, Ordering::SeqCst);
        refuses
    }

    /// `texts` from the source `source`.
    fn from_source(texts: &[String], source: &str) -> Vec<String> {
        let of = |text: &String| {
            let at = text.find("\"source\":\"").expect("a source") + 10;
            let end = at + text[at..].find('"').expect("the end of the source");
            format!("{}{source}{}", &text[..at], &text[end..])
        };
        texts.iter().map(of).collect()
    }

    /// An event that comes again has the net of the fold ask where its id stood before. What it asks
    /// was read with the page: the hub's own reader refuses every question here, and the
    /// projections follow the log.
    #[test]
    fn what_the_net_asks_of_an_event_that_comes_again_was_read_with_its_page() {
        let (mut store, _, _, _, reads) = begun();
        let log = GoldenLog::read(&hive_testkit::golden::logs().join("cache"))
            .unwrap_or_else(|why| panic!("{why}"));
        let first = from_source(&log.texts, "transcript_import");
        store.append(first).expect("the store takes the transcript");
        let mut followers = Followers::new();
        // It takes an event that comes again in its place, so that only the net asks the reader.
        (followers.add_parted(Time::default())).expect("the time is added once");
        let folds = MemoryFolds::default();
        (followers.catch_up_folded(&store.reader(), &folds)).expect("the first events");
        let at = end(&store);
        let ahead = over(Counted::of(&store, &reads));
        ahead.stands(Some(&at));
        let again = from_source(&log.texts, "telemetry");
        store.append(again).expect("the store takes the telemetry");
        let through = ahead.read().expect("the log is read ahead");
        let refuses = refuses(&store);
        let pages = Pages::new(&refuses, &ahead, through);
        let caught = followers.catch_up_folded(&pages, &folds);
        assert!(
            caught.is_ok(),
            "the hub asked its own reader: {:?}",
            caught.err()
        );
        assert_eq!(followers.at(), Some(&through));
        assert_eq!(refuses.reads.load(Ordering::SeqCst), 0);

        // What was read is what the store says of each.
        ahead.stands(Some(&at));
        ahead.read().expect("the log is read ahead again");
        let read = pages.read(&Scope::All, Some(&at), PAGE).expect("the page");
        let events: Vec<&Stored> = read
            .entries
            .iter()
            .filter_map(|entry| entry.event())
            .collect();
        assert!(events.iter().any(|event| event.again));
        for event in events.into_iter().filter(|event| event.again) {
            let (id, before) = (event.event.id(), event.position.change().get());
            assert_eq!(
                pages.earlier(id, before).expect("it was read"),
                store.reader().earlier(id, before).expect("the store says"),
            );
            let held = |held: Option<Stored>| held.map(|held| held.position);
            assert_eq!(
                held(pages.get(id).expect("it was read")),
                held(store.reader().get(id).expect("the store says")),
            );
        }
    }

    /// A caller whose job was kept while another read was under way, and so may not be in what that
    /// read took, waits for a read of its own: it misses its own event otherwise.
    #[test]
    fn a_caller_that_comes_while_a_read_is_under_way_reads_after_it() {
        let (mut store, mut rest, _, at, reads) = begun();
        let last = rest.split_off(1);
        store.append(rest).expect("the store takes the text");
        let (began, beginning) = std::sync::mpsc::channel();
        let (go, going) = std::sync::mpsc::channel::<()>();
        let going = Mutex::new(going);
        let ahead = over(Counted {
            during: Some(Box::new(move || {
                let _ = began.send(());
                // Once the test let go of its end, no read waits any more.
                let _ = lock(&going).recv();
            })),
            ..Counted::of(&store, &reads)
        });
        ahead.stands(Some(&at));
        std::thread::scope(|scope| {
            let first = scope.spawn(|| ahead.read());
            beginning.recv().expect("the first read took its page");
            assert!(ahead.held.try_lock().is_ok(), "the hub waits for no read");
            store.append(last).expect("the store takes the texts");
            let second = scope.spawn(|| ahead.read());
            while ahead.asked.load(Ordering::SeqCst) < 2 {
                std::thread::yield_now();
            }
            drop(go);
            let first = first.join().expect("the first caller does not panic");
            assert!(first.is_some_and(|first| first != end(&store)));
            let second = second.join().expect("the second caller does not panic");
            assert_eq!(second, Some(end(&store)), "it reads its own event");
        });
        assert_eq!(reads.load(Ordering::SeqCst), 2);
    }

    /// A read goes on until the end of the log, however many pages that takes.
    #[test]
    fn a_read_takes_every_page_up_to_the_end_of_the_log() {
        let (mut store, rest, _, at, reads) = begun();
        let events = rest.len().min(MOST);
        assert!(events > 2, "more pages than two");
        store
            .append(rest.into_iter().take(events).collect())
            .expect("the store takes the texts");
        let ahead = over(Counted {
            most: NonZeroUsize::MIN,
            ..Counted::of(&store, &reads)
        });
        ahead.stands(Some(&at));
        let through = ahead.read();
        assert_eq!(through, Some(end(&store)), "the end of the log");
        assert_eq!(reads.load(Ordering::SeqCst), events, "an event a page");
        let through = through.expect("the end");
        let (changes, reached) = taken(&refuses(&store), (&ahead, through), at);
        assert_eq!((changes.len(), reached), (events, through));
    }

    /// The first read ahead that fails is said, and no other until one passed.
    #[test]
    fn a_read_ahead_that_fails_is_said_once() {
        let (store, _, _, at, reads) = begun();
        let (diagnostics, said) = Diagnostics::new();
        let reader = Counted::of(&store, &reads);
        let fails = Arc::clone(&reader.fails);
        let ahead = Ahead::over(Box::new(reader), diagnostics);
        ahead.stands(Some(&at));
        for _ in 0..2 {
            fails.store(true, Ordering::SeqCst);
            assert_eq!(ahead.read(), None);
            assert_eq!(ahead.read(), None);
            fails.store(false, Ordering::SeqCst);
            assert_eq!(ahead.read(), Some(at));
        }
        let said = said.taken();
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(
            lines.len(),
            2,
            "each failure after a read that passed: {lines:?}"
        );
        assert!(
            lines.iter().all(|line| line.starts_with(NOT_AHEAD)),
            "{lines:?}"
        );
    }

    #[test]
    fn a_hub_takes_what_was_read_ahead_and_reads_nothing_itself() {
        let (mut store, mut rest, ahead, at, _) = begun();
        let last = rest.split_off(1);
        let refuses = refuses(&store);
        store.append(rest).expect("the store takes the text");
        assert!(ahead.read().is_some(), "the first read");
        store.append(last).expect("the store takes the texts");
        let through = ahead.read().expect("the second read, after the first page");
        assert_eq!(through, end(&store));
        let (changes, reached) = taken(&refuses, (&ahead, through), at);
        assert_eq!(reached, through, "the hub reached the end of the log");
        let all = at.change().get() + 1..=through.change().get();
        assert_eq!(
            changes,
            all.collect::<Vec<_>>(),
            "each event once, in its order"
        );
        let (again, _) = taken(&refuses, (&ahead, through), reached);
        assert!(
            again.is_empty(),
            "a second hook of the same group finds nothing new"
        );
    }

    /// A hub that read the store itself, and so stands past the start of the pages or before what a
    /// caller read, misses no event: the pages go, and it reads the store again.
    #[test]
    fn a_hub_that_stands_elsewhere_reads_the_store_and_misses_nothing() {
        let (mut store, mut rest, ahead, ..) = begun();
        let last = rest.split_off(1);
        store.append(rest).expect("the store takes the text");
        let between = end(&store);
        store.append(last).expect("the store takes the texts");
        let through = ahead.read().expect("the read ahead");
        // The hub had read the log itself, up to a position before the end of the read ahead: the page
        // that waits begins before it, so it is not the page after that position.
        assert!(
            ahead.page(&between, &through).is_none(),
            "a page that begins elsewhere is given for the one after the position of the hub"
        );
        ahead.stands(Some(&between));
        assert!(
            lock(&ahead.held).pages.is_empty(),
            "the pages that begin elsewhere go"
        );
        let (changes, reached) = taken(&store.reader(), (&ahead, through), between);
        assert_eq!(reached, through);
        let all = between.change().get() + 1..=through.change().get();
        assert_eq!(changes, all.collect::<Vec<_>>());
    }

    /// Of the callers that wait while one reads, the next reads once for them all.
    #[test]
    fn callers_that_wait_together_share_one_read() {
        let (mut store, rest, ahead, _, reads) = begun();
        store.append(rest).expect("the store takes the texts");
        let turn = lock(&ahead.turn);
        std::thread::scope(|scope| {
            let callers: Vec<_> = (0..8).map(|_| scope.spawn(|| ahead.read())).collect();
            while ahead.asked.load(Ordering::SeqCst) < 8 {
                std::thread::yield_now();
            }
            drop(turn);
            for caller in callers {
                let through = caller.join().expect("the caller does not panic");
                assert_eq!(through, Some(end(&store)));
            }
        });
        assert_eq!(reads.load(Ordering::SeqCst), 1, "eight callers, one read");
    }

    #[test]
    fn a_read_that_fails_or_finds_no_room_is_left_to_the_hub() {
        let (mut store, rest, ahead, at, _) = begun();
        let failing = over(refuses(&store));
        assert_eq!(failing.read(), None, "the hub has not said where it stands");
        failing.stands(Some(&at));
        assert_eq!(failing.read(), None, "the read failed");
        for text in rest {
            store.append(vec![text]).expect("the store takes the text");
            if ahead.read().is_none() {
                break;
            }
        }
        assert_eq!(lock(&ahead.held).pages.len(), MOST, "the pages that wait");
        assert_eq!(ahead.read(), None, "no page past the most waits");
    }
}
