//! A reader that counts what it gives, for the tests that hold what an event that comes again
//! costs.

use core::cell::Cell;
use core::num::NonZeroUsize;

use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;
use uuid::Uuid;

use crate::contract::{
    Counts, Difference, Earlier, Entry, Page, Position, ReadError, Reader, Scope, StoreError,
    StoreId, Stored,
};

/// What a reader gave.
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Read {
    /// How many reads began at the start of the whole log.
    pub(crate) passes: usize,
    pub(crate) pages: usize,
    /// The events, of a read of the whole log and of one of a run or a session alike.
    pub(crate) events: usize,
    /// Those of a read of the whole log that came again.
    pub(crate) again: usize,
    /// The reads by the id of an event.
    pub(crate) by_id: usize,
}

/// A reader that counts what it gives.
pub(crate) struct Counted<'a, R: Reader> {
    reader: &'a R,
    read: Cell<Read>,
}

impl<'a, R: Reader> Counted<'a, R> {
    pub(crate) fn new(reader: &'a R) -> Self {
        Self {
            reader,
            read: Cell::default(),
        }
    }

    fn note(&self, note: impl FnOnce(&mut Read)) {
        let mut read = self.read.take();
        note(&mut read);
        self.read.set(read);
    }

    /// What it gave since the last call.
    pub(crate) fn took(&self) -> Read {
        self.read.take()
    }
}

impl<R: Reader + Sync> Reader for Counted<'_, R> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let page = self.reader.read(scope, after, limit)?;
        self.note(|read| {
            read.passes += usize::from(*scope == Scope::All && after.is_none());
            read.pages += 1;
            read.events += page.entries.len();
            if *scope == Scope::All {
                let came = page.entries.iter().filter_map(Entry::event);
                read.again += came.filter(|event| event.again).count();
            }
        });
        Ok(page)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.note(|read| read.by_id += 1);
        self.reader.get(id)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        self.note(|read| read.by_id += 1);
        self.reader.earlier(id, before)
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.note(|read| read.by_id += 1);
        self.reader.difference(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}
