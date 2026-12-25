//! The events of the folded groups that a job brings back, read before the lock of the projections.
//!
//! A session that goes on again after its group folded has the job of its first hook bring the
//! group back ([`Back::bring`](super::Back::bring)): every event of the runs and the sessions of
//! the group is read from the log again. Read under the lock of the projections, that read kept
//! every request waiting for as long as the session was long: 6.3 s for one of 80,000 events. So
//! the job reads the events here first, with no lock held ([`Before::read_for`]), and the projections
//! take under their lock what was read ([`Over`]).
//!
//! - **What was read is what the lock would read.** The reads go to a reader of the log as it was
//!   last committed, on a connection of their own. The projections never stand past what was
//!   committed, and take no event past where they stand. The log has one writer, and the job runs
//!   on its thread, so nothing is committed between the read and the lock.
//! - **What a line read** (`fold/line.rs`) may be older than that, since the writer goes on while a thread
//!   reads for the hooks of a session. What the log took of the group since is no loss where the
//!   projections took it too, as their net brought the group back then. But a step may have folded it
//!   again, with that event among its rows. So the job lets go of each run and each session of which
//!   the log holds more than was read ([`Before::still`]), and reads it anew.
//! - **What may change meanwhile** is what memory holds and which groups are folded: the hub takes
//!   what earlier jobs wrote, brings a group back by its own net, folds another, or takes
//!   projections that it rebuilt. So which events a bring-back needs is asked under the lock again
//!   ([`Before::missing`]). Where it needs more than was read, the lock goes, the rest is read, and the
//!   question is asked anew, at most [`ROUNDS`] times. What is still missing then is read under the
//!   lock, as is every read that this module did not foresee, so that a bring-back always ends, and
//!   ends right.
//! - **What is read under the lock** besides is rows of the groups, by their runs, their sessions and
//!   their parts, and no event.
//! - **What memory it takes.** The events of both reads, that of a run and that of a session, are kept
//!   once, until the projections let go of their lock. Of the texts at most [`MOST`] bytes and a page
//!   are kept, and what a group holds past them is read under the lock. A page whose events are all
//!   kept already takes no more memory, so the bound does not stop its read.

use core::num::NonZeroUsize;
use std::collections::btree_map::Entry as Place;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_store::contract::{
    Counts, Difference, Earlier, Entry, Page, Position, ReadError, Reader, Scope, StoreError,
    StoreId, Stored,
};
use hive_store::log::fold::{FoldedRead, Group, Key, Mark};
use hive_store::log::follow::Followers;
use uuid::Uuid;

use super::super::turn::{Apart, Held};
use super::sessions_of;

/// The events of a page, as the followers ask for them.
const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("a page holds an event");

/// The most bytes of the texts of events that wait for the lock.
const MOST: usize = 256 * 1024 * 1024;

/// How often a job lets go of the lock of the projections to read what it misses. A round after
/// the second needs a fold or a bring-back of the hub between two looks.
const ROUNDS: usize = 8;

/// The events read before the lock (the module doc).
pub(super) struct Before {
    /// The events, by their change: one that a run and a session both give is kept once.
    events: BTreeMap<u64, Arc<Stored>>,
    /// The pages of each run and each session read.
    scopes: BTreeMap<Key, Read>,
    /// The bytes of the texts of the events.
    bytes: usize,
    /// The most bytes of them.
    most: usize,
}

/// The pages of a run or of a session, from its first event.
#[derive(Default)]
struct Read {
    /// Whether the most bytes stopped the read before its end.
    cut: bool,
    /// The pages by the change that each was read after, `None` for the first.
    pages: BTreeMap<Option<u64>, Kept>,
    /// The runs, the agents and the sessions that the events name.
    named: BTreeSet<Key>,
}

/// A page, whose events [`Before`] keeps.
struct Kept {
    entries: Vec<Line>,
    until: Option<Position>,
    more: bool,
}

/// An entry of a page.
enum Line {
    /// The event at a change, and whether it came again ([`Stored::again`]).
    Event(Arc<Stored>, bool),
    /// An id that left the run or the session.
    Left(Uuid, Position),
}

impl Before {
    /// Nothing read yet.
    pub(super) fn new() -> Self {
        Self::at_most(MOST)
    }

    /// Nothing read yet, and at most `most` bytes of texts from now on.
    pub(super) fn at_most(most: usize) -> Self {
        Self {
            events: BTreeMap::new(),
            scopes: BTreeMap::new(),
            bytes: 0,
            most,
        }
    }

    /// Reads with `reader` what a bring-back of `keys` takes from the log, and gives the
    /// projections under their lock once nothing is missing, or after [`ROUNDS`] reads.
    ///
    /// # Errors
    ///
    /// Where a read of the store fails. The projections stand as they stood.
    pub(super) fn read_for<'a>(
        &mut self,
        projections: &'a Apart,
        reader: &dyn Reader,
        (rows, mark): (&dyn FoldedRead, &Mark),
        keys: &[Key],
    ) -> Result<Held<'a>, StoreError> {
        let mut rounds = 0;
        loop {
            let held = projections.lock();
            let missing = self.missing(&held, (rows, mark), keys)?;
            if missing.is_empty() || rounds == ROUNDS {
                return Ok(held);
            }
            drop(held);
            for scope in missing {
                self.read(reader, scope)?;
            }
            rounds += 1;
        }
    }

    /// The runs and the sessions whose events a bring-back of `keys` into `projections` takes and
    /// that were not read: those of each group that a key finds folded and that memory does not
    /// hold, those of its parts, which come back with it (`with_parts`), and those of each group
    /// that its events name, since some of those come back with it as well (`Followers::back`). A
    /// group that the bring-back passes over, as one of rows that an earlier build left, is read in
    /// vain.
    fn missing(
        &self,
        projections: &Followers,
        (rows, mark): (&dyn FoldedRead, &Mark),
        keys: &[Key],
    ) -> Result<BTreeSet<Key>, StoreError> {
        let mut missing = BTreeSet::new();
        if projections.at().is_none() {
            // They stand reset until the next fold of the log, which takes every group.
            return Ok(missing);
        }
        let (mut asked, mut groups) = (BTreeSet::new(), BTreeSet::new());
        let mut next = keys.to_vec();
        while let Some(key) = next.pop() {
            if projections.holds(&key) || !asked.insert(key.clone()) {
                continue;
            }
            for found in rows.found(&key)? {
                let place = (found.mark, found.group);
                if groups.contains(&place) {
                    continue;
                }
                let Some(group) = rows.group_under(&found.mark, found.group)? else {
                    continue;
                };
                groups.insert(place);
                for run in &group.runs {
                    sessions_of(rows, mark, *run, &mut |session| {
                        next.push(Key::Session(session));
                    })?;
                }
                for scope in scopes_of(&group) {
                    match self.scopes.get(&scope) {
                        Some(read) => next.extend(read.named.iter().cloned()),
                        None => {
                            missing.insert(scope);
                        }
                    }
                }
            }
        }
        Ok(missing)
    }

    /// Reads the events of a run or of a session from its first to its last, or until the texts
    /// reach the most bytes.
    pub(super) fn read(&mut self, reader: &dyn Reader, scope: Key) -> Result<(), StoreError> {
        let Some(of) = scope_of(&scope) else {
            return Ok(());
        };
        let mut read = Read::default();
        let mut after: Option<Position> = None;
        loop {
            let page = (reader.read(&of, after.as_ref(), PAGE)).map_err(not_read)?;
            let waits = |event: &Stored| {
                let change = event.position.change().get();
                self.events.contains_key(&change)
            };
            if self.bytes >= self.most && !page.entries.iter().filter_map(Entry::event).all(waits) {
                read.cut = true;
                break;
            }
            let (until, more) = (page.until, page.more);
            let entries = (page.entries.into_iter())
                .map(|entry| match entry {
                    Entry::Event(event) => {
                        let stated = &event.stated;
                        read.named.extend(stated.run.map(Key::Run));
                        read.named.extend(stated.agent.map(Key::Agent));
                        read.named.extend(stated.session.map(Key::Session));
                        let again = event.again;
                        Line::Event(self.keep(*event), again)
                    }
                    Entry::Left { id, position } => Line::Left(id, position),
                })
                .collect();
            let kept = Kept {
                entries,
                until,
                more,
            };
            (read.pages).insert(after.map(|at| at.change().get()), kept);
            // A store that gives no place past the last is left to the reader of the lock.
            if !more || until.map(|at| at.change()) <= after.map(|at| at.change()) {
                break;
            }
            after = until;
        }
        self.scopes.insert(scope, read);
        Ok(())
    }

    /// What was read while the writer went on, as the log on `reader` still gives it: a run or a session of
    /// which anything was written since its read is let go, to be read again, and so is one whose read the
    /// most bytes stopped, since what it did not read says nothing of what came.
    ///
    /// # Errors
    ///
    /// Where a read of the store fails.
    pub(super) fn still(mut self, reader: &dyn Reader) -> Result<Self, StoreError> {
        for scope in self.scopes.keys().cloned().collect::<Vec<_>>() {
            let of = scope_of(&scope).zip(self.scopes.get(&scope));
            let is_whole = match of {
                Some((of, read)) if !read.cut => {
                    let after = (read.pages.values().next_back()).and_then(|last| last.until);
                    let since = reader.read(&of, after.as_ref(), NonZeroUsize::MIN);
                    since.map_err(not_read)?.entries.is_empty()
                }
                _ => false,
            };
            if !is_whole {
                self.scopes.remove(&scope);
            }
        }
        Ok(self)
    }

    /// Whether a run or a session was read.
    #[cfg(test)]
    pub(super) fn has(&self, scope: &Key) -> bool {
        self.scopes.contains_key(scope)
    }

    /// Keeps an event, or gives the one that stands at its change already.
    fn keep(&mut self, event: Stored) -> Arc<Stored> {
        match self.events.entry(event.position.change().get()) {
            Place::Occupied(kept) => Arc::clone(kept.get()),
            Place::Vacant(free) => {
                self.bytes += event.text.get().len();
                Arc::clone(free.insert(Arc::new(event)))
            }
        }
    }

    /// The page of a run or of a session after a position, where it was read and holds no more than
    /// `limit` entries.
    fn page(&self, scope: &Scope, after: Option<&Position>, limit: NonZeroUsize) -> Option<Page> {
        let scope = match scope {
            Scope::Run(run) => Key::Run(*run),
            Scope::Session(session) => Key::Session(*session),
            Scope::All => return None,
        };
        let pages = &self.scopes.get(&scope)?.pages;
        let kept = pages.get(&after.map(|at| at.change().get()))?;
        if kept.entries.len() > limit.get() {
            return None;
        }
        let entries = (kept.entries.iter())
            .map(|line| match line {
                Line::Event(event, again) => {
                    let mut event = Box::new(Stored::clone(event));
                    event.again = *again;
                    Entry::Event(event)
                }
                Line::Left(id, position) => Entry::Left {
                    id: *id,
                    position: *position,
                },
            })
            .collect();
        Some(Page {
            entries,
            until: kept.until,
            more: kept.more,
        })
    }

    /// A reader that gives what was read, and asks `reader` for everything else.
    pub(super) fn over<'a>(&'a self, reader: &'a (dyn Reader + Sync)) -> Over<'a> {
        Over {
            before: self,
            reader,
        }
    }
}

/// The events of a run or of a session, as the log is asked for them.
fn scope_of(key: &Key) -> Option<Scope> {
    match key {
        Key::Run(run) => Some(Scope::Run(*run)),
        Key::Session(session) => Some(Scope::Session(*session)),
        Key::Agent(_) | Key::Harness(..) | Key::Event(_) => None,
    }
}

/// Why events were not read.
fn not_read(error: ReadError) -> StoreError {
    match error {
        ReadError::Store(error) => error,
        ReadError::Stale(stale) => StoreError::new(format!(
            "a read of the events of a folded group was stale: {stale}"
        )),
    }
}

/// The runs and the sessions of a group, whose events are the events of the group.
fn scopes_of(group: &Group) -> impl Iterator<Item = Key> {
    let runs = group.runs.iter().map(|run| Key::Run(*run));
    runs.chain((group.sessions.iter()).map(|session| Key::Session(*session)))
}

/// The log as a bring-back reads it under the lock of the projections (the module doc).
pub(super) struct Over<'a> {
    before: &'a Before,
    reader: &'a (dyn Reader + Sync),
}

impl Reader for Over<'_> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        match self.before.page(scope, after, limit) {
            Some(page) => Ok(page),
            None => self.reader.read(scope, after, limit),
        }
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
