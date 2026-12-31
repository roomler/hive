//! A reader that reads the log ahead of its caller, for a start of the daemon.
//!
//! A start takes the whole log into the projections, and most of a page's time goes into its rows and
//! the decoding of their texts. [`LogAhead`] gives the pages that a plain reader gives, and reads
//! them on a thread of its own while the caller applies the ones before. The texts of what it reads
//! are decoded on a few threads at once ([`Threads`]).
//!
//! - **The same pages.** The first read of every event from the beginning starts the thread, with
//!   the limit of that read. The thread reads [`PAGES`] pages at a time, each time in one read of
//!   the store ([`read::stretch`]), and cuts them where a plain reader would. The caller takes them
//!   in their order, each after the end of the one before and with the same limit. Every other call,
//!   one after another position among them, goes to a plain reader and leaves the pages alone.
//! - **What does not read.** An event that this build cannot read is a part of its page, as for a
//!   plain reader, and so is a row that does not read (`damaged`): what stands for it is made on the
//!   thread that reads, once the texts of its stretch are decoded. A read that the store fails, as at a
//!   damaged page of the file, fails the stretch that it is in, and the thread ends there: the next
//!   read is a plain one.
//! - **How much waits.** One stretch waits, held by the thread until the caller has given out the
//!   stretch before it. The thread reads no further meanwhile. A stretch has at most [`PAGES`] pages,
//!   and none after the one with which its texts reach [`BYTES`]. Over a part of the table that lost keys it has
//!   four times as many, whatever their texts hold.
//! - **What is missing.** Whoever takes the log from the beginning to its end, a page after the other, was
//!   given each event that the store holds. The reader counts them, and at the end it holds the number
//!   against the one of the store's row, and notes how many it did not give (`DamagedRows::ended`). An
//!   event that another took the place of meanwhile may be given twice, and hides one that is missing.
//! - **What an index lacks.** The same reader holds what it gives against the indexes of the events, through which
//!   a thread of its own walks meanwhile (`super::indexes`). Where the store took a change since the read began it
//!   says nothing of this, as an event that moved meanwhile was given twice.
//! - **How it ends.** The thread ends with the log, with an error, and when the reader is dropped or
//!   starts anew, which waits for it: it is then in one read of the store at most. The one that walks through the
//!   indexes ends then as well, and it is one read of the store. The first holds no
//!   transaction while it decodes and while it waits, so the journal of the store can be copied and
//!   cut meanwhile. A thread that panics gives an error to the caller, which never waits for a page
//!   that nobody reads.
//! - **Where one processor runs alone**, there is no thread, and every read is a plain one. So it is
//!   where the system gives no thread to read, and one that gives none to decode has the texts decoded
//!   on the thread that reads.

use core::num::{NonZeroU64, NonZeroUsize};
use core::{iter, mem};
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::thread::{self, JoinHandle, ScopedJoinHandle};

use hive_core::event::KindName;
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use uuid::Uuid;

use super::damaged::{Damage, looks_at_what_came_again};
use super::indexes::{self, Beside, Held, Walked};
use super::read::{self, Raw};
use super::{Reads as _, SqliteReader, signed};
use crate::contract::{
    Counts, Difference, Earlier, Entry, KindOrFamily, Page, Position, ReadError, Reader, Scope,
    StoreError, StoreId, Stored,
};

/// The pages of a stretch.
const PAGES: NonZeroUsize = NonZeroUsize::new(4).expect("a stretch holds a page");

/// The bytes of text with which a stretch ends, though it has fewer pages. Four pages of the usual
/// events of the daemon hold less than a fourth of them.
const BYTES: usize = 8 * 1024 * 1024;

/// The most threads that decode the texts of a stretch. More of them gain nothing where the caller
/// applies the pages on one thread.
const DECODERS: NonZeroUsize = NonZeroUsize::new(4).expect("one thread decodes");

/// The fewest texts for which a thread is started: fewer are decoded before it runs.
const PART: usize = 128;

/// How the text of a row is decoded.
type Decode = fn(Raw, StoreId) -> Result<Stored, Damage>;

/// Why a row was not decoded.
#[derive(Debug)]
enum NotDecoded {
    /// It does not read, and the store gives what stands for it.
    Damaged(Damage),
    /// The thread of its part panicked.
    Failed(StoreError),
}

/// What a thread is started with, or why the system gives none.
pub(super) type Starts = fn() -> io::Result<thread::Builder>;

/// What the threads work with. A test changes one of them.
#[derive(Clone, Copy, Debug)]
struct Means {
    bytes: usize,
    decode: Decode,
    starts: Starts,
}

const MEANS: Means = Means {
    bytes: BYTES,
    decode: Raw::decoded,
    starts: || Ok(thread::Builder::new().name(NAME.to_owned())),
};

/// The name of the threads.
const NAME: &str = "hive-log-ahead";

/// The pages of a stretch in their order. The last one may be the error of its read.
type Stretch = VecDeque<Result<Page, ReadError>>;

/// The threads that a reader ahead has beside the one of its caller.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Threads {
    /// None: every read is a plain one.
    None,
    /// One that reads, which decodes with as many others as make this number.
    Decoding(NonZeroUsize),
}

impl Threads {
    /// The threads for this machine.
    pub(super) fn here() -> Self {
        Self::on(thread::available_parallelism().map_or(1, NonZeroUsize::get))
    }

    /// How many decode.
    pub(super) fn decoding(self) -> usize {
        match self {
            Self::None => 0,
            Self::Decoding(threads) => threads.get(),
        }
    }

    /// The threads for a machine with so many processors: the caller keeps one.
    fn on(processors: usize) -> Self {
        NonZeroUsize::new(processors.saturating_sub(1))
            .map_or(Self::None, |others| Self::Decoding(others.min(DECODERS)))
    }
}

/// A reader that reads the log ahead of its caller (the module doc).
#[derive(Debug)]
pub struct LogAhead {
    reader: SqliteReader,
    threads: Threads,
    means: Means,
    run: Mutex<Option<Run>>,
    given: Mutex<Option<Given>>,
}

/// How many events a read from the beginning gave so far, and where its next page starts.
#[derive(Debug)]
struct Given {
    /// The last change of the store before the first page.
    began: u64,
    events: u64,
    at: Option<Position>,
    /// What they come to for each index.
    held: Held,
    /// The walk over the indexes, where a thread is there for it and more than one page.
    beside: Option<Beside>,
}

/// A thread that reads the log, and what the caller took of it.
#[derive(Debug)]
struct Run {
    /// Where the next page starts.
    at: Option<Position>,
    /// The limit of its pages.
    limit: NonZeroUsize,
    /// What the caller has not taken yet of the stretch in hand.
    hand: Stretch,
    /// The stretches of the thread. `None` once the run ends.
    stretches: Option<Receiver<Stretch>>,
    thread: Option<JoinHandle<()>>,
}

impl LogAhead {
    /// A reader ahead beside `reader`, whose store and connections it reads.
    pub(super) fn new(reader: SqliteReader) -> Self {
        Self::with(reader, Threads::here(), MEANS)
    }

    fn with(reader: SqliteReader, threads: Threads, means: Means) -> Self {
        Self {
            reader,
            threads,
            means,
            run: Mutex::new(None),
            given: Mutex::new(None),
        }
    }

    /// The page after `after` where the thread reads it, or `None` where a plain read gives it. A
    /// read from the beginning starts the thread, in place of one that runs.
    fn next(
        &self,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Option<Result<Page, ReadError>> {
        // A panic under the lock left a run whole or none: it changes in the last step of a call.
        let mut run = self.run.lock().unwrap_or_else(PoisonError::into_inner);
        if after.is_none() {
            *run = None;
            *run = self.begin(limit);
        }
        let going = run.as_mut()?;
        if going.at.as_ref() != after || going.limit != limit {
            return None;
        }
        let page = going.page();
        match &page {
            Ok(Page {
                until: Some(until),
                more: true,
                ..
            }) => going.at = Some(*until),
            _ => *run = None,
        }
        Some(page)
    }

    /// Adds a page to the events that a read from the beginning gave, where it is the next one of it, and
    /// at its end holds them against the store (the module doc). A change that came after the page has
    /// this read say nothing.
    fn counts_what_is_given(
        &self,
        (began, after): (Option<u64>, Option<&Position>),
        page: &Page,
    ) -> Result<(), StoreError> {
        let mut given = self.given.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(began) = began {
            *given = Some(Given {
                began,
                events: 0,
                at: None,
                held: Held::default(),
                beside: (page.more && self.threads != Threads::None)
                    .then(|| Beside::begin(self.reader.another(), self.means.starts))
                    .flatten(),
            });
        }
        let Some(so_far) = given.as_mut().filter(|given| given.at.as_ref() == after) else {
            return Ok(());
        };
        for event in page.entries.iter().filter_map(Entry::event) {
            so_far.events += 1;
            so_far.held.take(event);
        }
        so_far.at = page.until;
        if page.more {
            return Ok(());
        }
        let Some(Given {
            began,
            events,
            held: log,
            beside,
            ..
        }) = given.take()
        else {
            return Ok(());
        };
        let last = page.until.map_or(0, |until| until.change().get());
        let damaged = self.reader.of().damaged;
        let Some(held) = (self.reader).reading(|connection| read::holds(connection, last))? else {
            return Ok(());
        };
        damaged.ended(events, held);
        // So that no read waits for it later. What fails here the read that needs it does again, and fails there.
        let _ = (self.reader).reading(|connection| {
            looks_at_what_came_again(connection, damaged, (0, signed(last)?))
        });
        if began != last {
            return Ok(());
        }
        self.compares(last, &log, beside.and_then(Beside::ended))
    }

    /// Holds the `log` up to the change `last` against the indexes, as a thread `walked` through them, or as this one
    /// does. Where the store took a change before that walk, it says nothing.
    fn compares(&self, last: u64, log: &Held, walked: Option<Walked>) -> Result<(), StoreError> {
        let is_enough = |walked: &Walked| log.are(&walked.sums) || log.unread().is_empty();
        let walked = match walked.filter(is_enough) {
            Some(walked) => Some(walked),
            // No thread walked through them, or a difference is there: that of a row that does not read is none,
            // so its entries are left out.
            None => self.reader.reading(|connection| {
                indexes::walked(connection, log.unread(), &AtomicBool::new(false))
            })?,
        };
        let Some(walked) = walked.filter(|walked| walked.last == last) else {
            return Ok(());
        };
        let of = self.reader.of();
        self.reader.reading(|connection| {
            if read::last(connection)?.0 != last {
                return Ok(());
            }
            // What differs may be the index or the row of an event.
            if !log.are(&walked.sums) {
                return indexes::apart::compared(connection, of, last, log);
            }
            // An event may be lost though the store holds as many as it says.
            let told = indexes::told(
                connection,
                log,
                &walked.sums,
                &of.damaged.stopped(log.differ(&walked.sums)),
                of.damaged.missing(),
            )
            .map_err(StoreError::new)?;
            (of.damaged).compared(connection, last, log, &walked.sums, told)
        })
    }

    /// A thread that reads from the beginning, or `None` where the machine runs none.
    fn begin(&self, limit: NonZeroUsize) -> Option<Run> {
        let Threads::Decoding(threads) = self.threads else {
            return None;
        };
        let (reader, means) = (self.reader.another(), self.means);
        // Nothing waits in the channel: the thread holds what it read until the caller asks for it.
        let (to, stretches) = sync_channel(0);
        let thread = (means.starts)()
            .and_then(|thread| thread.spawn(move || reads(&reader, limit, threads, means, &to)))
            .ok()?;
        Some(Run {
            at: None,
            limit,
            hand: Stretch::new(),
            stretches: Some(stretches),
            thread: Some(thread),
        })
    }
}

impl Run {
    /// The next page, for which it waits where the thread still reads it.
    fn page(&mut self) -> Result<Page, ReadError> {
        while self.hand.is_empty() {
            self.hand = (self.stretches.as_ref())
                .and_then(|stretches| stretches.recv().ok())
                .ok_or_else(|| {
                    ReadError::Store(StoreError::new(
                        "the thread that reads the log ahead ended before the log did",
                    ))
                })?;
        }
        self.hand.pop_front().unwrap_or_else(|| {
            Err(ReadError::Store(StoreError::new(
                "a stretch of the log holds no page",
            )))
        })
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        // The thread gives a stretch to nobody from here on, and ends.
        self.stretches = None;
        if let Some(thread) = self.thread.take() {
            // What a panic of the thread said is on its own output, and its caller got an error.
            let _ = thread.join();
        }
    }
}

/// Reads the log from the beginning, a stretch at a time, until it ends, a read fails or nobody
/// takes a stretch.
fn reads(
    reader: &SqliteReader,
    limit: NonZeroUsize,
    threads: NonZeroUsize,
    means: Means,
    to: &SyncSender<Stretch>,
) {
    let mut at = None;
    loop {
        let stretch = stretch(reader, at.as_ref(), limit, threads, means);
        let next = match stretch.back() {
            Some(Ok(page)) if page.more => page.until,
            _ => None,
        };
        if to.send(stretch).is_err() || next.is_none() {
            return;
        }
        at = next;
    }
}

/// The next pages after a position, at least one: their rows from one read of the store, and their
/// texts decoded once that read is over.
fn stretch(
    reader: &SqliteReader,
    after: Option<&Position>,
    limit: NonZeroUsize,
    threads: NonZeroUsize,
    means: Means,
) -> Stretch {
    let store = reader.id();
    let read = reader.reading(|connection| {
        read::stretch(connection, reader.of(), after, limit, PAGES, means.bytes)
    });
    let (rows, end, more) = match read {
        Ok(Ok(read::Stretch { rows, end, more })) => (rows, end, more),
        Ok(Err(stale)) => return Stretch::from([Err(ReadError::Stale(stale))]),
        Err(error) => return Stretch::from([Err(ReadError::Store(error))]),
    };
    let unchecked: Vec<NonZeroU64> = rows.iter().filter_map(Raw::unchecked).collect();
    let last = rows.len().saturating_sub(1) / limit;
    let mut decoded = decoded(rows, store, threads, means).into_iter();
    let mut pages = Stretch::new();
    for page in 0..=last {
        let entries: Result<Vec<Entry>, StoreError> = decoded
            .by_ref()
            .take(limit.get())
            .map(|stored| {
                let stored = match stored {
                    Ok(stored) => {
                        if unchecked.contains(&stored.position.change()) {
                            reader.of().damaged.unchecked(&stored);
                        }
                        stored
                    }
                    Err(NotDecoded::Failed(error)) => return Err(error),
                    Err(NotDecoded::Damaged(damage)) => {
                        let of = reader.of();
                        let stored = reader.reading(|connection| {
                            damage.stored(connection, of.store, of.damaged)
                        })?;
                        Box::new(stored)
                    }
                };
                Ok(Entry::Event(stored))
            })
            .collect();
        let entries = match entries {
            Ok(entries) => entries,
            Err(error) => {
                pages.push_back(Err(ReadError::Store(error)));
                break;
            }
        };
        let more = more || page < last;
        let until = match entries.last() {
            Some(entry) if more => Some(entry.position()),
            _ => end,
        };
        pages.push_back(Ok(Page {
            entries,
            until,
            more,
        }));
    }
    pages
}

/// The events of rows in their order, their texts decoded on `threads` threads at the most, of which
/// the one that calls is one. It decodes a part for which the system gives no thread as well. A panic
/// of a thread is an error in the place of its part.
fn decoded(
    rows: Vec<Raw>,
    store: StoreId,
    threads: NonZeroUsize,
    means: Means,
) -> Vec<Result<Box<Stored>, NotDecoded>> {
    let size = rows.len().div_ceil(threads.get()).max(PART);
    // A part is taken out of its place by the thread that decodes it.
    let of = move |part: &Mutex<Vec<Raw>>| -> Vec<Result<Box<Stored>, NotDecoded>> {
        let part = mem::take(&mut *part.lock().unwrap_or_else(PoisonError::into_inner));
        let decoded = part.into_iter().map(|raw| (means.decode)(raw, store));
        // Each thread boxes its own, so that the parts are put together by their pointers.
        decoded
            .map(|stored| stored.map(Box::new).map_err(NotDecoded::Damaged))
            .collect()
    };
    let mut rows = rows.into_iter();
    let parts: Vec<Mutex<Vec<Raw>>> = iter::from_fn(|| {
        let part: Vec<Raw> = rows.by_ref().take(size).collect();
        (!part.is_empty()).then(|| Mutex::new(part))
    })
    .collect();
    let Some((first, others)) = parts.split_first() else {
        return Vec::new();
    };
    thread::scope(|scope| {
        let start = |part| {
            let thread = (means.starts)();
            thread.and_then(|thread| thread.spawn_scoped(scope, move || of(part)))
        };
        let threads: Vec<_> = others.iter().map(start).collect();
        let mut events = of(first);
        for (part, thread) in others.iter().zip(threads) {
            match thread.map(ScopedJoinHandle::join) {
                Ok(Ok(part)) => events.extend(part),
                Ok(Err(_)) => events.push(Err(NotDecoded::Failed(StoreError::new(
                    "a thread that decodes the log ahead panicked",
                )))),
                Err(_) => events.extend(of(part)),
            }
        }
        events
    })
}

impl Reader for LogAhead {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        if !matches!(scope, Scope::All) {
            return self.reader.read(scope, after, limit);
        }
        let began = match after {
            None => Some((self.reader).reading(|connection| Ok(read::last(connection)?.0))?),
            Some(_) => None,
        };
        let page = match self.next(after, limit) {
            Some(page) => page,
            None => self.reader.read(scope, after, limit),
        }?;
        self.counts_what_is_given((began, after), &page)?;
        Ok(page)
    }

    fn of_kind(
        &self,
        kind: &KindName,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.reader.of_kind(kind, after, limit)
    }

    fn of_kinds(
        &self,
        kinds: &[KindOrFamily],
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.reader.of_kinds(kinds, after, limit)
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
        self.reader.earlier(id, before)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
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
mod tests;
