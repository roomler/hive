//! A store in memory. It passes the suite that every store passes, and keeps nothing when it is
//! dropped. It is built without the feature `suite`: the daemon writes to it until block B08
//! brings the database, and the tests of every crate that needs a store write to it.

use core::fmt::Write as _;
use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use hive_core::body::BodyRef;
use hive_core::event::{Data, ReadEvent, Stated};
use hive_core::id::{ProjectId, RunId};
use hive_core::name::RunName;
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::blobs::{BlobError, Blobs, Passed};
use super::events::{
    Appended, Claim, Counts, Difference, Earlier, Entry, Page, ReadError, Reader, Refusal, Scope,
    Store, StoreError, Stored, Writer,
};
use super::held::{Candidate, differs, held_first};
use super::position::{Position, Stale, StoreId};

/// A store in memory: the daemon's store until block B08 brings the database, and the store of the
/// tests of every crate that needs one. Its readers share its state, so a reader sees every append
/// that returned.
#[derive(Debug)]
pub struct MemoryStore {
    id: StoreId,
    state: Arc<Mutex<State>>,
}

/// A reader of a [`MemoryStore`].
#[derive(Clone, Debug)]
pub struct MemoryReader {
    id: StoreId,
    state: Arc<Mutex<State>>,
}

/// An event an id holds, the first change at which its id held one, and what each change of the
/// id stated of its envelope, by the number of the change, for the notice that an id left a scope
/// and for the earlier places of the id.
#[derive(Clone, Debug)]
struct Held {
    stored: Stored,
    first: u64,
    history: Vec<(u64, Stated)>,
}

#[derive(Clone, Debug, Default)]
struct State {
    /// The event each id holds.
    held: BTreeMap<Uuid, Held>,
    /// The id at each change whose position an event still holds.
    at: BTreeMap<u64, Uuid>,
    differences: BTreeMap<Uuid, Difference>,
    names: BTreeMap<(ProjectId, RunName), RunId>,
    blobs: BTreeMap<String, Vec<u8>>,
    counts: Counts,
    /// The number of the last change.
    last: u64,
    /// The check of each change, that of the change `n` at `n - 1`, kept also where the event
    /// of the change was replaced since.
    checks: Vec<u32>,
}

impl MemoryStore {
    /// An empty store with this id.
    pub fn new(id: StoreId) -> Self {
        Self {
            id,
            state: Arc::default(),
        }
    }

    /// A copy of the store as a restore leaves it: the same id, and the same events and changes
    /// as the store holds now, which the copy and the store then take apart. It is the fixture of
    /// the suite for a copy (`store_suite!`).
    pub fn copy(&self) -> Self {
        let state = lock(&self.state).map_or_else(|_| State::default(), |state| state.clone());
        Self {
            id: self.id,
            state: Arc::new(Mutex::new(state)),
        }
    }
}

/// The check of a change: the first four bytes of the SHA-256 of what came before it (the check of
/// the change before, or the id of the store for the first) and the text of its event.
fn check_of(before: &[u8], text: &str) -> u32 {
    let digest = Sha256::new()
        .chain_update(before)
        .chain_update(text.as_bytes())
        .finalize();
    u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]])
}

/// The state, or the error of a store that a panic left in the middle of a change.
fn lock(state: &Mutex<State>) -> Result<MutexGuard<'_, State>, StoreError> {
    state
        .lock()
        .map_err(|_| StoreError::new("a panic left the store in memory in the middle of a change"))
}

/// The project and the name of a run that an event starts, with the run.
fn run_named(event: &ReadEvent) -> Option<(ProjectId, RunName, RunId)> {
    match event {
        ReadEvent::Read(event) => match (&event.data, event.run) {
            (Data::RunStarted(started), Some(run)) => {
                Some((started.project, started.name.clone(), run))
            }
            _ => None,
        },
        ReadEvent::Unread(_) => None,
    }
}

impl State {
    /// The check of a change, where the store made it.
    fn check(&self, change: u64) -> Option<u32> {
        let at = usize::try_from(change.checked_sub(1)?).ok()?;
        self.checks.get(at).copied()
    }

    /// The position of a change, where the store made it.
    fn position(&self, store: StoreId, change: u64) -> Option<Position> {
        Some(Position::new(
            store,
            NonZeroU64::new(change)?,
            self.check(change)?,
        ))
    }

    /// Claims a name, as [`Writer::claim`] says.
    fn claim(&mut self, project: ProjectId, name: RunName, run: RunId) -> Claim {
        match *self.names.entry((project, name)).or_insert(run) {
            holder if holder == run => Claim::Held,
            held_by => Claim::Taken { held_by },
        }
    }

    /// Appends one text, as [`Writer::append`] says.
    fn append(&mut self, store: StoreId, text: &str) -> Appended {
        let Ok(raw) = serde_json::from_str::<Box<RawValue>>(text) else {
            self.counts.refused += 1;
            return Appended::Refused(Refusal::NotJson);
        };
        let (event, stated) = match ReadEvent::from_text_stated(raw.clone()) {
            Ok(read) => read,
            Err(error) => {
                self.counts.refused += 1;
                return Appended::Refused(Refusal::NotAnEvent(error));
            }
        };
        if let Some((project, name, run)) = run_named(&event)
            && self.claim(project, name, run) != Claim::Held
        {
            self.counts.contested += 1;
        }
        let id = event.id();
        let new = Candidate {
            event: &event,
            stated: &stated,
            text: &raw,
        };
        let (first, differs, mut history) = match self.held.get(&id) {
            None => (None, false, Vec::new()),
            Some(held) => {
                let old = Candidate::of(&held.stored);
                let parts = differs(new, old);
                if let Some(parts) = &parts {
                    let record = self.differences.entry(id).or_insert_with(|| Difference {
                        id,
                        count: 0,
                        parts: Default::default(),
                        first: raw.clone(),
                    });
                    record.count += 1;
                    record.parts.extend(parts);
                    self.counts.differing = self.differences.len() as u64;
                }
                if held_first(new, old).is_ge() {
                    self.counts.kept_out += 1;
                    return Appended::Kept {
                        differs: parts.is_some(),
                    };
                }
                (Some(held.first), parts.is_some(), held.history.clone())
            }
        };
        self.last += 1;
        let change = NonZeroU64::new(self.last).expect("the change after another is not zero");
        let check = match self.checks.last() {
            Some(before) => check_of(&before.to_be_bytes(), raw.get()),
            None => check_of(store.as_uuid().as_bytes(), raw.get()),
        };
        self.checks.push(check);
        let position = Position::new(store, change, check);
        history.push((self.last, stated.clone()));
        let stored = Stored {
            position,
            event,
            stated,
            text: raw,
            again: false,
        };
        let old = self.held.insert(
            id,
            Held {
                stored,
                first: first.unwrap_or(self.last),
                history,
            },
        );
        if let Some(old) = old {
            self.at.remove(&old.stored.position.change().get());
        }
        self.at.insert(self.last, id);
        match first {
            None => Appended::New(position),
            Some(_) => {
                self.counts.replaced += 1;
                Appended::Replaced { position, differs }
            }
        }
    }
}

impl Writer for MemoryStore {
    fn store(&self) -> StoreId {
        self.id
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        let mut state = lock(&self.state)?;
        Ok(batch
            .iter()
            .map(|text| state.append(self.id, text))
            .collect())
    }

    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        Ok(lock(&self.state)?.claim(project, name.clone(), run))
    }
}

impl Blobs for MemoryStore {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        let digest = Sha256::digest(body.body());
        let mut reference = String::from("sha256:");
        for byte in digest.iter() {
            let _ = write!(reference, "{byte:02x}");
        }
        let made = BodyRef::try_from(reference.clone())
            .map_err(|error| BlobError::Store(StoreError::new(error)))?;
        let mut state = lock(&self.state).map_err(BlobError::Store)?;
        state
            .blobs
            .entry(reference)
            .or_insert_with(|| body.into_body());
        Ok(made)
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        let state = lock(&self.state).map_err(BlobError::Store)?;
        state
            .blobs
            .get(body.as_str())
            .cloned()
            .ok_or(BlobError::Unknown)
    }
}

impl Store for MemoryStore {
    type Reader = MemoryReader;

    fn reader(&self) -> MemoryReader {
        MemoryReader {
            id: self.id,
            state: Arc::clone(&self.state),
        }
    }
}

impl Reader for MemoryReader {
    fn store(&self) -> StoreId {
        self.id
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        let state = lock(&self.state)?;
        let start = match after {
            None => 0,
            Some(after) if after.store() != self.id => {
                return Err(ReadError::Stale(Stale::OtherStore));
            }
            Some(after) if after.change().get() > state.last => {
                return Err(ReadError::Stale(Stale::Ahead));
            }
            Some(after) if state.check(after.change().get()) != Some(after.check()) => {
                return Err(ReadError::Stale(Stale::Diverged));
            }
            Some(after) => after.change().get(),
        };
        let mut found = state.at.range(start + 1..).filter_map(|(_, id)| {
            let held = &state.held[id];
            if scope.holds(&held.stored.stated) {
                Some(Entry::Event(Box::new(Stored {
                    again: held.first <= start,
                    ..held.stored.clone()
                })))
            } else if held
                .history
                .iter()
                .any(|(change, stated)| *change <= start && scope.holds(stated))
            {
                Some(Entry::Left {
                    id: *id,
                    position: held.stored.position,
                })
            } else {
                None
            }
        });
        let entries: Vec<Entry> = found.by_ref().take(limit.get()).collect();
        let more = found.next().is_some();
        let until = match (more, entries.last()) {
            (true, Some(last)) => Some(last.position()),
            _ => state.position(self.id, state.last),
        };
        Ok(Page {
            entries,
            until,
            more,
        })
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        let state = lock(&self.state)?;
        let Some(held) = state.held.get(&id) else {
            return Ok(Vec::new());
        };
        let last = held.stored.position.change().get();
        Ok(held
            .history
            .iter()
            .filter(|(change, _)| *change < before && *change != last)
            .filter_map(|(change, stated)| {
                Some(Earlier {
                    change: NonZeroU64::new(*change)?,
                    run: stated.run,
                    session: stated.session,
                })
            })
            .collect())
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        let state = lock(&self.state)?;
        Ok(state.held.get(&id).map(|held| held.stored.clone()))
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        let state = lock(&self.state)?;
        let unread = state
            .held
            .values()
            .filter(|held| matches!(held.stored.event, ReadEvent::Unread(_)))
            .count();
        Ok(Counts {
            held: state.held.len() as u64,
            unread: unread as u64,
            ..state.counts
        })
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        let state = lock(&self.state)?;
        Ok(state.differences.get(&id).cloned())
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        let state = lock(&self.state)?;
        Ok(state.names.get(&(project, name.clone())).copied())
    }
}

#[cfg(test)]
mod tests {
    use super::MemoryStore;
    use crate::contract::position::StoreId;
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::time::Timestamp;

    /// A new, empty store in memory, with an id of its own.
    fn make() -> MemoryStore {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEED: AtomicU64 = AtomicU64::new(0);
        let clock = SimulatedClock::new(Timestamp::MIN);
        let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
        MemoryStore::new(StoreId::new(
            draw(&clock, &entropy).expect("a seeded source never fails"),
        ))
    }

    crate::store_suite!(make, MemoryStore::copy);

    /// The store in memory gives the earlier places of an id, which the suite holds wherever a
    /// store gives them (`Reader::earlier`): an id that it never held has none.
    #[test]
    fn the_store_in_memory_gives_the_earlier_places_of_an_id() {
        use crate::contract::events::{Reader as _, Store as _};
        let earlier = make().reader().earlier(uuid::Uuid::nil(), u64::MAX);
        assert!(
            matches!(earlier.as_deref(), Ok([])),
            "the store in memory gives the earlier places of an id, and none of an id that it never held: {earlier:?}. Look at its Reader::earlier in crates/hive-store/src/contract/memory.rs"
        );
    }
}
