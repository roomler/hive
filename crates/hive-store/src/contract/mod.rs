//! The store's interface: what every store of events and bodies does, written once, with an
//! implementation in memory and the suite that every implementation passes.
//!
//! A store keeps the history: events as the texts that came, one event per id, and bodies by the
//! hash of their content. Events are the source of truth, and everything derived from them is a
//! [`Projection`] that can be dropped and rebuilt. The storage code sits behind this interface, so
//! that an embedded database can be exchanged for a server database (`docs/later.md`, storage
//! behind an interface): nothing outside this crate names how a store keeps what it keeps.
//!
//! The interface is synchronous. A store has one writer, a [`Writer`] that the daemon gives to one
//! thread of its own, and any number of [`Reader`]s. The asynchronous face, a channel in front of
//! the writer's thread, belongs to the daemon, so that no async runtime reaches this crate.
//!
//! What a text states of its envelope, the version, the source, the time and the ids of the tree,
//! is read by `hive-core` alone (`hive_core::event::Stated`), for an event that this build reads
//! and one it keeps unread, and a store reads nothing of the data of a kind but the name of a run.
//!
//! - [`position`]: where an event stands in one store, and what a reader is told when a position
//!   is no longer one the store knows.
//! - [`events`]: appending, reading, the counts, and the record of a difference.
//! - [`held`]: the rule that picks the one event an id holds, which does not depend on the order
//!   in which the events came, and the parts in which two events of an id differ.
//! - [`blobs`]: bodies, behind a gate that only the sanitizer's pass opens.
//! - [`projection`]: what a projection does, and how one is rebuilt or caught up.
//! - [`memory`]: a store in memory, built without the feature `suite`: the daemon's store until
//!   block B08 brings the database, and the store of the tests of every crate that needs one.
//! - `suite`: the tests every store passes, and the check of the order of arrival that every
//!   projection passes, under the feature `suite`.

pub mod blobs;
pub mod events;
pub mod held;
pub mod memory;
pub mod position;
pub mod projection;
#[cfg(any(test, feature = "suite"))]
pub mod suite;

pub use blobs::{BlobError, Blobs, Checked, NoSanitizer, NotPassed, Passed, Sanitizer};
pub use events::{
    Appended, Claim, Counts, Difference, Earlier, Entry, KindOrFamily, Page, Part, ReadError,
    Reader, Refusal, Scope, Store, StoreError, Stored, Writer,
};
pub use held::{Candidate, differs, held_first};
pub use memory::{MemoryReader, MemoryStore};
pub use position::{NotPosition, Position, Stale, StoreId};
pub use projection::{Projection, Reads, catch_up, rebuild};
