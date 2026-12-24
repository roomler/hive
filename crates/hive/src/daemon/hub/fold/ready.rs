//! The rows of the folded groups that an answer reads, read before its call takes the hub.
//!
//! The page of the costs reads every line of the folded sessions, and every list, tree and view
//! reads some rows. Read under the lock of the hub, they held it for as long as the disk took: the
//! first page after a night, whose rows the system no longer kept in memory, held the hub for 4 s,
//! and every hook with it. So a call that answers a request which only reads
//! ([`Hub::serve_ready`]), and one that lends the views to a list or a stream of the events
//! ([`lend`]), takes no row from the store itself:
//!
//! - **It looks.** The call answers from what memory holds and from the rows read before it
//!   ([`Ready`]). Where the answer asks for a row that was not read, the call notes what was asked
//!   ([`Ask`]), gives no answer and lets the hub go ([`Wanted`]).
//! - **It reads.** What was asked is read with no lock held, on a connection of its own, so that no
//!   call that holds the hub waits for that connection ([`Wanted::read`]). A read of a whole family,
//!   that of the costs, is read to the end of the family at once: past the last day of a query too,
//!   which costs the asker alone.
//! - **It looks again**, at most [`ROUNDS`] times. The last call reads what is still missing itself,
//!   so that every request is answered, and one whose rows fail to be read is answered with why.
//!
//! **What was read is what the call would read.** The rows that wait for the writer are read in the
//! call. Of the store, two changes move what the two give together: a fold, which adds rows that wait
//! and may write a group again, and the writer, which took rows that waited. Each is counted under
//! the lock of the rows that wait ([`Held`](super::Held)), and what was read before the last of them
//! is not used but read again. Two things that move in the store count nothing. Rows that the writer
//! wrote stand among those that wait until it is counted that it took them. Rows that it removed are
//! those of a group that came back, which memory holds, and whose rows no answer takes.
//!
//! **What memory it takes.** The rows read are kept until the request is answered, or until they are
//! read again, before which they go. They are at most [`MOST`] bytes and the answers to what one
//! look asked for more, and those of all requests together at most [`MOST_OF_ALL`] and as much more
//! for each request. What a request asks for past them its last call reads itself, as one after the
//! other did when each call read its rows.

use core::cell::RefCell;
use core::num::NonZeroUsize;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hive_api::server::read::Views;
use hive_api::server::rows::COSTS;
use hive_core::id::RunId;
use hive_store::contract::{Reader, Store, StoreError};
use hive_store::log::fold::{FoldedAt, FoldedRead, Group, Key, Mark, Narrow, Order, Place, Row};

use super::super::{Hub, with_the_turn};
use super::{Fold, Joined};

/// The most bytes of the answers of rows that wait for a call.
const MOST: usize = 64 * 1024 * 1024;

/// The most bytes of the answers of rows that wait for the calls of all requests together.
pub(super) const MOST_OF_ALL: usize = 256 * 1024 * 1024;

/// How often a request lets go of the hub to read rows. The tree of a run and one view take one
/// round for each row that names the next, and a list one, unless a fold comes between.
pub(super) const ROUNDS: usize = 8;

/// What a read of a family takes: its mark, its order and its filters.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(in super::super) struct Of {
    mark: Mark,
    family: String,
    order: Order,
    narrow: Narrow,
}

/// One read of the store.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(in super::super) enum Ask {
    /// The rows of a family after a place, at most so many.
    Page(Of, Option<Place>, NonZeroUsize),
    /// Any other.
    One(One),
}

/// One read of the store by a key.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(in super::super) enum One {
    /// The row of a key in a family.
    Row(Mark, String, String),
    /// Where a key is folded.
    Found(Key),
    /// The group of a run.
    Group(RunId),
    /// The group of a run under a mark.
    GroupUnder(Mark, RunId),
}

/// The rows of a family read from a place on, in their order, one after the other.
#[derive(Debug)]
struct Span {
    of: Of,
    after: Option<Place>,
    rows: Vec<Row>,
    /// Whether no row follows the last.
    ended: bool,
}

impl Span {
    /// The rows that a page after `after` holds, at most `limit`, or `None` where they were not
    /// all read.
    fn page(&self, of: &Of, after: Option<Place>, limit: NonZeroUsize) -> Option<Vec<Row>> {
        if self.of != *of {
            return None;
        }
        // A page that starts before this read may hold rows that it does not.
        let covers = match (self.after, after) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(first), Some(after)) => !of.order.after(first, after),
        };
        if !covers {
            return None;
        }
        let from = after.map_or(0, |after| {
            (self.rows).partition_point(|row| !of.order.after(row.place, after))
        });
        let rows = &self.rows[from..];
        (rows.len() >= limit.get() || self.ended)
            .then(|| rows.iter().take(limit.get()).cloned().collect())
    }
}

/// What one request holds of the bytes that all requests hold together, until it is dropped.
#[derive(Debug)]
struct Share {
    all: Arc<AtomicUsize>,
    own: usize,
}

impl Share {
    /// Counts `bytes` more.
    fn take(&mut self, bytes: usize) {
        self.own += bytes;
        self.all.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Whether all requests together hold the most that they may.
    fn full(&self) -> bool {
        self.all.load(Ordering::Relaxed) >= MOST_OF_ALL
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.all.fetch_sub(self.own, Ordering::Relaxed);
    }
}

/// What was read for a request before its call takes the hub.
#[derive(Debug)]
pub struct Ready {
    /// The changes counted when the first of it was read.
    changes: u64,
    spans: Vec<Span>,
    rows: BTreeMap<One, Option<Row>>,
    found: BTreeMap<One, Vec<FoldedAt>>,
    groups: BTreeMap<One, Option<Group>>,
    /// The bytes of the answers of the rows.
    bytes: usize,
    /// The most bytes of them.
    most: usize,
    /// The same bytes among those of all requests, once something was read.
    share: Option<Share>,
    /// How often the request let go of the hub.
    rounds: usize,
}

impl Default for Ready {
    /// Nothing read yet.
    fn default() -> Self {
        Self::at_most(MOST)
    }
}

/// The bytes that a row takes for its answer.
fn bytes(row: &Row) -> usize {
    row.data.as_ref().map_or(0, String::len) + row.key.len() + size_of::<Row>()
}

impl Ready {
    /// Nothing read yet, and at most `most` bytes of answers from now on.
    pub(super) fn at_most(most: usize) -> Self {
        Self {
            changes: 0,
            spans: Vec::new(),
            rows: BTreeMap::new(),
            found: BTreeMap::new(),
            groups: BTreeMap::new(),
            bytes: 0,
            most,
            share: None,
            rounds: 0,
        }
    }

    /// Whether the call that comes reads what is missing itself.
    fn last(&self) -> bool {
        self.rounds >= ROUNDS || self.full()
    }

    /// Whether the request, or all of them together, hold the most bytes that they may.
    fn full(&self) -> bool {
        self.bytes >= self.most || self.share.as_ref().is_some_and(Share::full)
    }

    /// Counts the bytes of rows that were read.
    fn count(&mut self, rows: &[Row]) {
        let bytes = rows.iter().map(bytes).sum::<usize>();
        self.bytes += bytes;
        if let Some(share) = &mut self.share {
            share.take(bytes);
        }
    }

    /// Reads what `ask` asks for from `store`.
    fn read(&mut self, store: &dyn FoldedRead, ask: Ask) -> Result<(), StoreError> {
        match ask {
            Ask::Page(of, after, limit) => {
                let mut span = Span {
                    of,
                    after,
                    rows: Vec::new(),
                    ended: false,
                };
                let whole = span.of.family == COSTS;
                let mut from = after;
                loop {
                    let of = &span.of;
                    let page =
                        store.page(&of.mark, &of.family, of.order, from, &of.narrow, limit)?;
                    span.ended = page.len() < limit.get();
                    from = page.last().map(|row| row.place).or(from);
                    self.count(&page);
                    span.rows.extend(page);
                    if span.ended || !whole || self.full() {
                        break;
                    }
                }
                self.spans.push(span);
            }
            Ask::One(one) => match &one {
                One::Row(mark, family, key) => {
                    let row = store.row(mark, family, key)?;
                    self.count(row.as_slice());
                    self.rows.insert(one, row);
                }
                One::Found(key) => {
                    let found = store.found(key)?;
                    self.found.insert(one, found);
                }
                One::Group(run) => {
                    let group = store.group(*run)?;
                    self.groups.insert(one, group);
                }
                One::GroupUnder(mark, run) => {
                    let group = store.group_under(mark, *run)?;
                    self.groups.insert(one, group);
                }
            },
        }
        Ok(())
    }
}

/// What a call asked for that was not read before it.
pub struct Wanted {
    pub(super) ready: Ready,
    asks: Vec<Ask>,
    joined: Arc<Joined>,
    store: Arc<dyn FoldedRead + Send + Sync>,
}

impl Wanted {
    /// Reads what the call asked for, with no lock of the hub held, and gives it with what was read
    /// before where that still stands. A read that fails is left to the last call, which says why.
    pub fn read(self) -> Ready {
        let Self {
            mut ready,
            asks,
            joined,
            store,
        } = self;
        let changes = joined.changes();
        let rounds = ready.rounds + 1;
        if ready.changes != changes {
            // What was read before goes here, so that a request never holds it beside what it reads.
            ready = Ready {
                changes,
                ..Ready::at_most(ready.most)
            };
        }
        ready.rounds = rounds;
        ready.share.get_or_insert_with(|| Share {
            all: Arc::clone(&joined.read),
            own: 0,
        });
        for ask in asks {
            if ready.read(store.as_ref(), ask).is_err() {
                ready.rounds = ROUNDS;
            }
        }
        ready
    }
}

/// The rows that the hub reads, for one call: those that wait for the writer, and in place of the
/// store what was read before the call.
pub(in super::super) struct RowsOfCall<'a> {
    joined: &'a Joined,
    ready: &'a Ready,
    asks: RefCell<Vec<Ask>>,
}

impl RowsOfCall<'_> {
    /// What was asked for that was not read.
    pub(in super::super) fn missed(self) -> Vec<Ask> {
        self.asks.into_inner()
    }
}

/// The store as one read of a call sees it.
struct Read<'a> {
    looking: &'a RowsOfCall<'a>,
    /// Whether nothing changed since the rows were read.
    stands: bool,
}

impl Read<'_> {
    /// What was read before the call where it stands, or what `itself` reads in the last call. In
    /// any other the ask is noted, and the read fails, as does the answer, which is thrown away.
    fn given<T>(
        &self,
        ask: Ask,
        read: impl FnOnce(&Ready) -> Option<T>,
        itself: impl FnOnce(&dyn FoldedRead) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let ready = self.looking.ready;
        if let Some(read) = self.stands.then(|| read(ready)).flatten() {
            return Ok(read);
        }
        if ready.last() {
            return itself(self.looking.joined.store.as_ref());
        }
        let mut asks = self.looking.asks.borrow_mut();
        if !asks.contains(&ask) {
            asks.push(ask);
        }
        Err(StoreError::new(
            "the rows are read before the call that answers",
        ))
    }
}

impl FoldedRead for Read<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        let of = Of {
            mark: *mark,
            family: family.to_owned(),
            order,
            narrow: narrow.clone(),
        };
        self.given(
            Ask::Page(of.clone(), after, limit),
            |ready| (ready.spans.iter()).find_map(|span| span.page(&of, after, limit)),
            |store| store.page(mark, family, order, after, narrow, limit),
        )
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        let one = One::Row(*mark, family.to_owned(), key.to_owned());
        self.given(
            Ask::One(one.clone()),
            |ready| ready.rows.get(&one).cloned(),
            |store| store.row(mark, family, key),
        )
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        let one = One::Found(key.clone());
        self.given(
            Ask::One(one.clone()),
            |ready| ready.found.get(&one).cloned(),
            |store| store.found(key),
        )
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        let one = One::Group(run);
        self.given(
            Ask::One(one.clone()),
            |ready| ready.groups.get(&one).cloned(),
            |store| store.group(run),
        )
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        let one = One::GroupUnder(*mark, run);
        self.given(
            Ask::One(one.clone()),
            |ready| ready.groups.get(&one).cloned(),
            |store| store.group_under(mark, run),
        )
    }

    /// Every folded group, which no answer reads: the start does, before the hub serves.
    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.looking.joined.store.folded()
    }
}

impl RowsOfCall<'_> {
    /// Runs `read` over the rows that wait, under their lock, and the store as it was read.
    fn over<T>(&self, read: impl FnOnce(&super::Held, &Read<'_>) -> T) -> T {
        let held = self.joined.held();
        let store = Read {
            looking: self,
            stands: held.changes == self.ready.changes,
        };
        read(&held, &store)
    }
}

impl FoldedRead for RowsOfCall<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.over(|held, store| held.page(store, (mark, family), order, after, narrow, limit))
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.over(|held, store| held.row(store, mark, family, key))
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        let may = || self.joined.may_hold(key);
        self.over(|held, store| held.found(store, key, may))
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.over(|held, store| held.group(store, run))
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.over(|held, store| held.group_under(store, mark, run))
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.over(|held, store| held.folded(store))
    }
}

/// How one call on the hub reads the rows: what was read before it, and, once it answered, what it
/// asked for that was not.
pub(in super::super) struct Call {
    pub(super) ready: Ready,
    wanted: Option<Wanted>,
}

impl Call {
    /// A call with `ready` read before it.
    pub(in super::super) fn with(ready: Ready) -> Self {
        Self {
            ready,
            wanted: None,
        }
    }

    /// The rows as the call reads them, where the hub folds and reads rows before its calls.
    pub(in super::super) fn looking<'a, S>(&'a self, fold: &'a Fold<S>) -> Option<RowsOfCall<'a>> {
        fold.before.as_ref()?;
        Some(RowsOfCall {
            joined: &fold.joined,
            ready: &self.ready,
            asks: RefCell::default(),
        })
    }

    /// Whether the answer that the call made is thrown away, since it asked for `asks`, which were
    /// not read.
    pub(in super::super) fn wants<S>(&mut self, fold: Option<&Fold<S>>, asks: Vec<Ask>) -> bool {
        let store = fold.and_then(|fold| Some((fold, fold.before.as_ref()?)));
        let Some((fold, store)) = store.filter(|_| !asks.is_empty()) else {
            return false;
        };
        self.wanted = Some(Wanted {
            ready: core::mem::take(&mut self.ready),
            asks,
            joined: Arc::clone(&fold.joined),
            store: Arc::clone(store),
        });
        true
    }

    /// What is to be read before the next call, where the answer was thrown away.
    pub(in super::super) fn wanted(self) -> Option<Wanted> {
        self.wanted
    }
}

/// Lends the views of `hub` for one judgement (`hive_api::server::read::Lend`), whose rows are read
/// with the hub free: `judge` looks again after each read, and its last look stands.
pub fn lend<S>(hub: &Mutex<Hub<S>>, judge: &mut dyn FnMut(&dyn Views))
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync,
{
    let mut ready = Ready::default();
    loop {
        let look = |hub: &mut Hub<S>| hub.with_views_ready(ready, |views| judge(views));
        match with_the_turn(hub, |_| true, look) {
            Ok(()) => return,
            Err(wanted) => ready = wanted.read(),
        }
    }
}
