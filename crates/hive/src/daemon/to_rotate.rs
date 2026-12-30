//! The secrets that a person has to rotate, for `GET /v1/installation` (`SanitizerState::rotate`): each handle that an
//! event `secret.passed` or `secret.exposed` names, until an event `secret.rotated` or `secret.removed` of the handle on
//! the same node. The one says that the value went into what had passed, the other that a model read it.
//!
//! The sanitizer still finds the value of a handle that was removed. Nobody can rotate that one, since the vault holds it no
//! more, so what is found of it opens nothing until an event says that the vault holds the handle again. That is one
//! `secret.stored`, and also one `secret.rotated`, `secret.scoped` or `secret.used`, which the daemon writes only of a handle
//! that the vault holds: a removal that the command line took back, since no answer came, and a vault that was put back from
//! a copy leave no other word in the log. The daemon records a removal only where the log holds the handle as stored
//! (`vault/serve.rs`), so no event says that one which came back in this way was removed again, and what is found of it
//! afterwards names it. The person adds it and removes it again (`docs/concepts/sanitizer.md`).
//!
//! It is a projection of the log like the others of the daemon (`hub.rs`), so it stands after a new start, and a request
//! reads what it holds and never the log. It takes these kinds alone, which the store finds without the others.
//!
//! The order is that of the log and not that of the times, so a clock that was set back between the two leaves no secret
//! behind that was rotated since. Hive draws the ids of these kinds itself, so none of their events comes again. Where one did
//! all the same, what waits is read from the log again, which gives what a new start gives.
//!
//! A pattern names no handle, so what one found is nothing to rotate here. The item of the inbox says it.

use std::collections::{BTreeMap, BTreeSet};

use hive_api::contract::views::{ROTATE_MOST, SecretToRotate, SecretsToRotate};
use hive_core::event::secret::{Exposed, Unchecked};
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::handle::{Handle, SecretRef};
use hive_core::id::NodeId;
use hive_store::contract::{Projection, Reads, Stored};

#[cfg(test)]
mod tests;

/// The kinds that [`ToRotate`] reads.
const KINDS: &[&str] = &[
    "secret.passed",
    "secret.exposed",
    "secret.stored",
    "secret.rotated",
    "secret.scoped",
    "secret.used",
    "secret.removed",
];

/// The secrets that wait to be rotated.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ToRotate {
    /// By the name of the handle, and for each node whose vault holds it the first event that holds the value, where one
    /// was named.
    waits: BTreeMap<Handle, BTreeMap<NodeId, Option<EventId>>>,
    /// The handles that were removed from the vault of a node, and of which no event says since that it holds them.
    removed: BTreeSet<(NodeId, Handle)>,
    /// The ids of the events that count for it. One that changed nothing where it stood does not.
    taken: BTreeSet<[u8; 16]>,
}

impl ToRotate {
    /// What the person is told, or `None` where nothing waits. It reads [`ROTATE_MOST`] handles however many wait.
    pub fn told(&self) -> Option<SecretsToRotate> {
        if self.waits.is_empty() {
            return None;
        }
        let first = self.waits.iter().take(ROTATE_MOST);
        Some(SecretsToRotate {
            count: u32::try_from(self.waits.len()).unwrap_or(u32::MAX),
            first: first
                .map(|(handle, nodes)| SecretToRotate {
                    handle: handle.clone(),
                    event: nodes.values().flatten().min().copied(),
                })
                .collect(),
        })
    }

    fn take(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let node = event.node;
        let counts = match &event.data {
            Data::SecretPassed(Unchecked {
                secret: Some(SecretRef::Handle { handle }),
                event: holds,
                ..
            }) => {
                self.begins(handle, node, *holds);
                true
            }
            // What the model read is masked before it is stored, so no event holds it.
            Data::SecretExposed(Exposed {
                secret: SecretRef::Handle { handle },
                ..
            }) => {
                self.begins(handle, node, None);
                true
            }
            Data::SecretStored(kept) => self.holds(&kept.handle, node),
            Data::SecretScoped(scoped) => self.holds(&scoped.handle, node),
            Data::SecretUsed(used) => self.holds(&used.handle, node),
            Data::SecretRotated(rotated) => {
                self.holds(&rotated.handle, node);
                self.ends(&rotated.handle, node);
                true
            }
            Data::SecretRemoved(removed) => {
                self.ends(&removed.handle, node);
                self.removed.insert((node, removed.handle.clone()));
                true
            }
            _ => false,
        };
        if counts {
            self.taken.insert(*stored.event.id().as_bytes());
        }
    }

    /// Takes that the vault of `node` holds `handle`, and says whether it was removed there before.
    fn holds(&mut self, handle: &Handle, node: NodeId) -> bool {
        self.removed.remove(&(node, handle.clone()))
    }

    fn begins(&mut self, handle: &Handle, node: NodeId, holds: Option<EventId>) {
        if self.removed.contains(&(node, handle.clone())) {
            return;
        }
        let nodes = self.waits.entry(handle.clone()).or_default();
        let first = nodes.entry(node).or_default();
        *first = first.or(holds);
    }

    fn ends(&mut self, handle: &Handle, node: NodeId) {
        if let Some(nodes) = self.waits.get_mut(handle) {
            nodes.remove(&node);
            if nodes.is_empty() {
                self.waits.remove(handle);
            }
        }
    }
}

impl Projection for ToRotate {
    fn name(&self) -> &'static str {
        "to-rotate"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, event: &Stored) {
        self.take(event);
    }

    /// The text that comes again stands at a later place of the log than the one before it. Where that one was counted, only
    /// a read from the beginning says what waits without it. Any other text is new here.
    fn replace(&mut self, event: &Stored) -> bool {
        if self.taken.contains(event.event.id().as_bytes()) {
            return false;
        }
        self.take(event);
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}
