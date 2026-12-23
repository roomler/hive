//! Projections: what is derived from the events, dropped and rebuilt at will.

use core::num::NonZeroUsize;
use std::collections::BTreeSet;

use super::events::{Entry, ReadError, Reader, Scope, StoreError, Stored};
use super::position::Position;

/// A view derived from the events of a store, such as the runs, the sessions or the cost per day.
///
/// A projection is a fold over the events a store holds. Its state depends only on that set of
/// events, never on the order in which they came or on the positions they stand at: so rebuilding
/// it from the beginning gives what keeping it up gave, and two stores that hold the same events
/// give the same projection. The suite's `check_order_of_arrival` holds a projection to this.
///
/// An event can come again: an event of an id the projection was given replaces it, as the read
/// says ([`Stored::again`]). [`catch_up`] gives such an event to [`Projection::replace`], and
/// where that says `false`, it rebuilds the projection from the beginning. So a plain fold, such
/// as a sum, is right without keeping anything by the id of an event, and a projection that can
/// take an event in place of the earlier one saves the rebuild.
///
/// A projection is given the events of the kinds it reads that this build cannot read, kept as
/// they came. One that sums the cost that the events of a kind carry counts such an event of that
/// kind as one of unknown cost: apart from the sum, and never as a cost of nothing. So the
/// projection of cost counts a model request whose text this build cannot read as a request of
/// unknown cost, with no tokens and no model. A projection that sums another amount says in its
/// own doc what it makes of such an event.
///
/// In phase 1 a projection holds its state in memory and is rebuilt when the daemon starts. It
/// reads no clock and does no I/O.
pub trait Projection {
    /// Its name, unique among the projections of the daemon, such as `runs`.
    fn name(&self) -> &'static str;

    /// The version of what it computes. A change in what it computes raises the version, and a
    /// state kept under another version is dropped and rebuilt.
    fn version(&self) -> u32;

    /// The kinds of event it reads.
    fn reads(&self) -> Reads;

    /// Takes in one event of a kind it reads, read or unread, that it was not given before.
    fn apply(&mut self, event: &Stored);

    /// Takes in an event that comes again in place of the earlier event of its id, and says
    /// whether it did. It is given every event that comes again, of a kind it reads or not, since
    /// the event it replaces may have been of a kind it reads and the new one of another. It may
    /// be given an event whose id it never took, and then takes it as it would apply it, or
    /// leaves it where the kind is not one it reads.
    ///
    /// It says `false` unless the projection writes it: a projection that cannot take an event in
    /// place leaves it to [`catch_up`], which then rebuilds it from the beginning.
    fn replace(&mut self, event: &Stored) -> bool {
        let _ = event;
        false
    }

    /// Drops its state, as before the first event.
    fn reset(&mut self);
}

/// The kinds of event a projection reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reads {
    /// Every kind, those this build cannot read included.
    All,
    /// These kinds, by their stored names. An event that this build cannot read is of a kind
    /// where its text states the name of that kind.
    Kinds(&'static [&'static str]),
}

impl Reads {
    /// Whether a projection that reads these kinds takes the event.
    pub fn takes(&self, event: &Stored) -> bool {
        match self {
            Self::All => true,
            Self::Kinds(kinds) => event
                .stated
                .kind
                .as_ref()
                .is_some_and(|kind| kinds.contains(&kind.as_str())),
        }
    }
}

/// How many events one read of [`rebuild`] and [`catch_up`] asks for.
const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("512 is not zero");

/// How many passes [`rebuild`] makes over a store that changes under it before it gives up.
pub const MOST_PASSES: usize = 64;

/// Drops a projection's state and applies every event of the store, and gives the position it
/// reached, `None` where the store holds nothing.
///
/// It reads the store a page at a time. Where an event that it already applied in this pass comes
/// again in a later page, because the store changed between two pages, it gives the event to
/// [`Projection::replace`], and where that says `false` it starts the pass again, as it does where
/// a read says that the position of the pass is stale. The ids it applied are kept for the pass
/// alone, and the projection keeps none. A store that changes under every one of
/// [`MOST_PASSES`] passes gives an error, and the projection is left reset.
pub fn rebuild(
    projection: &mut dyn Projection,
    reader: &dyn Reader,
) -> Result<Option<Position>, StoreError> {
    rebuild_in(projection, reader, PAGE)
}

/// [`rebuild`], reading pages of the given size.
fn rebuild_in(
    projection: &mut dyn Projection,
    reader: &dyn Reader,
    size: NonZeroUsize,
) -> Result<Option<Position>, StoreError> {
    let _r = crate::probe::rebuilding("one", projection.name());
    'pass: for _ in 0..MOST_PASSES {
        projection.reset();
        let mut taken = BTreeSet::new();
        let mut at: Option<Position> = None;
        loop {
            let page = match reader.read(&Scope::All, at.as_ref(), size) {
                Ok(page) => page,
                // A store that was made again between two pages: start the pass again.
                Err(ReadError::Stale(_)) => continue 'pass,
                Err(ReadError::Store(error)) => return Err(error),
            };
            // A read of every event gives no notice that an id left, so every entry is an event.
            for event in page.entries.iter().filter_map(Entry::event) {
                let id = event.event.id();
                if event.again && taken.contains(&id) {
                    if !projection.replace(event) {
                        continue 'pass;
                    }
                } else if projection.reads().takes(event) {
                    projection.apply(event);
                }
                taken.insert(id);
            }
            at = page.until.or(at);
            if !page.more {
                return Ok(at);
            }
        }
    }
    projection.reset();
    Err(StoreError::new(format!(
        "the store changed under each of {MOST_PASSES} passes of a rebuild of the projection {}",
        projection.name()
    )))
}

/// Applies the events after a position, and gives the position reached, which the caller keeps
/// for the next call. A position the store no longer knows makes it rebuild the projection from
/// the beginning.
///
/// An event that comes again ([`Stored::again`]) goes to [`Projection::replace`], and where that
/// says `false`, the projection is rebuilt from the beginning. Every other event of a kind the
/// projection reads goes to [`Projection::apply`].
pub fn catch_up(
    projection: &mut dyn Projection,
    reader: &dyn Reader,
    after: Option<&Position>,
) -> Result<Option<Position>, StoreError> {
    catch_up_in(projection, reader, after, PAGE)
}

/// [`catch_up`], reading pages of the given size.
fn catch_up_in(
    projection: &mut dyn Projection,
    reader: &dyn Reader,
    after: Option<&Position>,
    size: NonZeroUsize,
) -> Result<Option<Position>, StoreError> {
    let Some(after) = after else {
        return rebuild_in(projection, reader, size);
    };
    let mut at = *after;
    loop {
        let page = match reader.read(&Scope::All, Some(&at), size) {
            Ok(page) => page,
            Err(ReadError::Stale(_)) => return rebuild_in(projection, reader, size),
            Err(ReadError::Store(error)) => return Err(error),
        };
        for event in page.entries.iter().filter_map(Entry::event) {
            if event.again {
                if !projection.replace(event) {
                    crate::probe::again(projection.name(), event.text.get());
                    return rebuild_in(projection, reader, size);
                }
            } else if projection.reads().takes(event) {
                projection.apply(event);
            }
        }
        if let Some(until) = page.until {
            at = until;
        }
        if !page.more {
            return Ok(Some(at));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::id::{ProjectId, RunId};
    use hive_core::name::RunName;
    use hive_core::time::Timestamp;
    use uuid::Uuid;

    use super::*;
    use crate::contract::events::{Counts, Difference, Page, Store, Writer};
    use crate::contract::memory::{MemoryReader, MemoryStore};
    use crate::contract::position::{Stale, StoreId};

    /// The texts of the events a projection was given, each with how often.
    #[derive(Default)]
    struct Texts(BTreeMap<String, u32>);

    impl Projection for Texts {
        fn name(&self) -> &'static str {
            "texts"
        }

        fn version(&self) -> u32 {
            1
        }

        fn reads(&self) -> Reads {
            Reads::All
        }

        fn apply(&mut self, event: &Stored) {
            *self.0.entry(event.text.get().to_owned()).or_default() += 1;
        }

        fn reset(&mut self) {
            self.0.clear();
        }
    }

    fn store() -> MemoryStore {
        let clock = SimulatedClock::new(Timestamp::MIN);
        MemoryStore::new(StoreId::new(
            draw(&clock, &SeededEntropy::new(1)).expect("a seeded source never fails"),
        ))
    }

    /// The text of the end of the run `n`, from a source. From `hive` it comes before the same end
    /// from `hook`.
    fn end(n: u8, source: &str) -> String {
        format!(
            r#"{{"id":"019af81b-6c00-7707-8707-0707070707{n:02x}","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"{source}","run":"019af81b-6c00-7707-8707-0707070707{n:02x}","kind":"run.ended","version":1,"data":{{"outcome":"closed"}}}}"#
        )
    }

    /// The texts a projection rebuilt in pages of one holds.
    fn rebuilt_in_ones(reader: &dyn Reader) -> BTreeMap<String, u32> {
        let mut texts = Texts::default();
        rebuild_in(&mut texts, reader, NonZeroUsize::MIN).expect("the store in memory reads");
        texts.0
    }

    /// A rebuild in pages is given an event that comes again, because its id held a position the
    /// pass read past, where the pass never took it, and takes it as new.
    #[test]
    fn a_rebuild_in_pages_takes_an_event_whose_id_it_never_took() {
        let mut store = store();
        let texts = vec![
            end(1, "hook"),
            end(2, "hook"),
            end(3, "hook"),
            end(1, "hive"),
        ];
        store.append(texts).expect("the store in memory appends");
        let reader = store.reader();
        let mut whole = Texts::default();
        rebuild(&mut whole, &reader).expect("the store in memory reads");
        let expected = BTreeMap::from([
            (end(2, "hook"), 1),
            (end(3, "hook"), 1),
            (end(1, "hive"), 1),
        ]);
        assert_eq!(
            whole.0, expected,
            "a rebuild takes each event the store holds once"
        );
        assert_eq!(
            rebuilt_in_ones(&reader),
            expected,
            "a rebuild in pages of one takes an event whose earlier position it never read as new: look at rebuild_in in crates/hive-store/src/contract/projection.rs"
        );
    }

    /// A reader of a store that appends a text to it before its second read, as a writer of the
    /// daemon can between two pages of a rebuild, or that says every position is stale.
    struct Changing {
        reader: MemoryReader,
        store: Mutex<Option<(MemoryStore, String)>>,
        reads: Mutex<u32>,
        stale: bool,
    }

    impl Reader for Changing {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            let mut reads = self.reads.lock().expect("no test panics with the lock");
            *reads += 1;
            if self.stale {
                return Err(ReadError::Stale(Stale::Pruned));
            }
            if *reads == 2
                && let Some((mut store, text)) = self
                    .store
                    .lock()
                    .expect("no test panics with the lock")
                    .take()
            {
                store
                    .append(vec![text])
                    .expect("the store in memory appends");
            }
            self.reader.read(scope, after, limit)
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

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// Where an event that a pass took is replaced between two of its pages, a rebuild of a
    /// projection that cannot take it in place starts the pass again, and ends as a rebuild of the
    /// store as it now stands.
    #[test]
    fn a_rebuild_starts_again_where_the_store_changes_between_two_pages() {
        let mut store = store();
        store
            .append(vec![end(1, "hook"), end(2, "hook")])
            .expect("the store in memory appends");
        let changing = Changing {
            reader: store.reader(),
            store: Mutex::new(Some((store, end(1, "hive")))),
            reads: Mutex::new(0),
            stale: false,
        };
        let texts = rebuilt_in_ones(&changing);
        let expected = BTreeMap::from([(end(2, "hook"), 1), (end(1, "hive"), 1)]);
        assert_eq!(
            texts, expected,
            "a rebuild whose store changed between two pages ends as a rebuild of the store as it stands: look at rebuild_in in crates/hive-store/src/contract/projection.rs"
        );
        let reads = *changing.reads.lock().expect("no test panics with the lock");
        assert!(
            reads > 3,
            "the rebuild started its pass again: it read {reads} pages"
        );
    }

    /// A store that says each position is stale makes a rebuild give up after its passes, and the
    /// projection is left reset.
    #[test]
    fn a_rebuild_of_a_store_that_never_holds_still_gives_an_error() {
        let store = store();
        let changing = Changing {
            reader: store.reader(),
            store: Mutex::new(None),
            reads: Mutex::new(0),
            stale: true,
        };
        let mut texts = Texts(BTreeMap::from([("left".to_owned(), 1)]));
        let error = rebuild(&mut texts, &changing).expect_err("a store that never holds still");
        assert!(error.to_string().contains("64 passes"), "{error}");
        assert!(texts.0.is_empty(), "the projection is left reset");
        assert_eq!(
            *changing.reads.lock().expect("no test panics with the lock"),
            MOST_PASSES as u32
        );
    }
}
