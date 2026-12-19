//! The changes of a handle after its add, which the command line makes and the daemon records: a
//! new value once the person rotated it at its source, a new scope, and a removal.
//!
//! Each gives a [`Change`], which the command line sends to the daemon as a command. Once the
//! daemon took the command, [`Vault::done`] finishes the change; where the daemon refused it,
//! [`Vault::undo`] takes it back. So the book never keeps a change that the log does not hold.
//!
//! No change holds the lock of the folder across a call of a store, as a store may ask the person
//! first, and a lock held for as long as the person takes would stall every admit and revoke of
//! the vault (decision T88). So a rotation works in the two steps of an add:
//!
//! 1. the new value goes into an entry under a fresh [`Mark`], outside the lock;
//! 2. the lock is taken, the record is found as it was read before the first step, and it is
//!    switched to the new entry. A record that another command changed in the meantime is left as
//!    it is: the rotation removes its own entry, after the lock is let go, and says
//!    [`VaultError::Raced`].
//!
//! The entry that the record named before stays in its store until [`Vault::done`] removes it,
//! outside the lock, so that [`Vault::undo`] can switch the record back to it. A removal keeps its
//! entry until then as well. An entry that a store does not remove is said, never kept silently
//! ([`VaultError::Stays`]).

use hive_core::event::secret::{Delivery, Guard};
use hive_core::handle::{Handle, Scope};

use super::{Added, Vault, VaultError, carried, taken_back};
use crate::backends::{Backend, MOST, Secret};
use crate::deliver::SHORTEST;
use crate::handles::{EntryName, Mark, Record};

/// A change of the book that the daemon has yet to record, with the records before and after it.
/// It holds no value.
#[derive(Clone, PartialEq, Eq, Debug)]
#[must_use = "a change is finished with Vault::done, or taken back with Vault::undo"]
pub enum Change {
    /// A new handle ([`Vault::add`]).
    Added(Record),
    /// A new value of a handle, in an entry of its own ([`Vault::rotate`]).
    Rotated {
        /// The record as it was, which names the entry of the value before.
        before: Record,
        /// The record as the book now holds it.
        after: Record,
    },
    /// A new scope of a handle ([`Vault::rescope`]).
    Scoped {
        /// The record as it was.
        before: Record,
        /// The record as the book now holds it.
        after: Record,
    },
    /// A handle taken out of the book ([`Vault::remove`]). Its entry stays until [`Vault::done`].
    Removed(Record),
}

impl Change {
    /// The handle that it changes.
    pub fn handle(&self) -> &Handle {
        match self {
            Self::Added(record) | Self::Removed(record) => &record.handle,
            Self::Rotated { after, .. } | Self::Scoped { after, .. } => &after.handle,
        }
    }
}

impl From<Added> for Change {
    fn from(added: Added) -> Self {
        Self::Added(added.record)
    }
}

impl Vault {
    /// Stores a new value of `handle`, once the person rotated it at its source, and switches the
    /// record to it: a fresh [`Mark`], the guard of the new value, `seen` off until the matcher
    /// holds the prints of the new value, and the time of the rotation. The backend, the delivery
    /// and the scope stay. The value is held to the delivery as at an add: one too short to be
    /// guarded is refused with [`VaultError::TooShort`] unless the delivery is `brokered`. The
    /// value is wiped when this returns.
    ///
    /// The value goes into its entry outside the lock, and the record is switched under it, as the
    /// module doc says. Each failure once the store was asked to write removes the new entry again,
    /// a write that the store says failed included, and where the store does not remove it the
    /// rotation says [`VaultError::Left`]. The entry of the
    /// value before stays until [`Vault::done`].
    pub fn rotate(&self, handle: &Handle, value: Secret) -> Result<Change, VaultError> {
        let before = self.mine(handle)?;
        let guard = held_to(&value, before.delivery)?;
        let store = self.backends.of(before.backend)?;
        let mark = Mark::made(self.keys.as_ref())?;
        let entry = EntryName::new(&self.id, handle, &mark);
        if let Err(error) = store.put(&entry, &value) {
            return Err(taken_back(store, &entry, error.into()));
        }
        drop(value);
        let after = Record {
            mark,
            guard,
            seen: false,
            rotated: Some(self.clock.now()),
            ..before.clone()
        };
        match self.switch(handle, Some(&before), Some(after.clone())) {
            Ok(()) => Ok(Change::Rotated { before, after }),
            Err(error) => Err(taken_back(store, &entry, error)),
        }
    }

    /// Gives `handle` a new scope, under the lock. No store is called.
    pub fn rescope(&self, handle: &Handle, scope: Scope) -> Result<Change, VaultError> {
        if !scope.fits() {
            return Err(VaultError::Scope);
        }
        let lock = self.folder.lock()?;
        let mut book = self.book()?;
        let before = self.of_node(book.get(handle), handle)?;
        let after = Record {
            scope,
            ..before.clone()
        };
        book.put(after.clone());
        self.write_book(&book, &lock)?;
        Ok(Change::Scoped { before, after })
    }

    /// Takes `handle` out of the book, under the lock. Its entry stays in its store until
    /// [`Vault::done`], so that [`Vault::undo`] can put the record back. No delivery reads the
    /// entry from then on, as no record names it.
    pub fn remove(&self, handle: &Handle) -> Result<Change, VaultError> {
        let lock = self.folder.lock()?;
        let mut book = self.book()?;
        let record = self.of_node(book.get(handle), handle)?;
        book.take(handle);
        self.write_book(&book, &lock)?;
        Ok(Change::Removed(record))
    }

    /// Finishes a change once the daemon took its command: removes the entry that the book no
    /// longer names, the value before a rotation or the value of a removed handle, outside the
    /// lock. Where the store does not remove it, the change stands, and the answer is
    /// [`VaultError::Stays`].
    pub fn done(&self, change: Change) -> Result<(), VaultError> {
        match change {
            Change::Added(_) | Change::Scoped { .. } => Ok(()),
            Change::Rotated { before, .. } | Change::Removed(before) => self.unstore(&before),
        }
    }

    /// Takes a change back where the daemon refused its command: the book holds the record as it
    /// was before the change, under the lock, and the entry that only the change named is removed
    /// after the lock is let go. A record that another command changed since is left as it is,
    /// and the answer is [`VaultError::Raced`]; the entry of the change then stays as well, as the
    /// record of the other command may name it.
    pub fn undo(&self, change: Change) -> Result<(), VaultError> {
        match change {
            Change::Added(record) => {
                self.switch(&record.handle, Some(&record), None)?;
                self.unstore(&record)
            }
            Change::Rotated { before, after } => {
                self.switch(&after.handle, Some(&after), Some(before))?;
                self.unstore(&after)
            }
            Change::Scoped { before, after } => {
                self.switch(&after.handle, Some(&after), Some(before))
            }
            Change::Removed(record) => {
                let handle = record.handle.clone();
                self.switch(&handle, None, Some(record))
            }
        }
    }

    /// The record of `handle` on this node, as the book holds it now.
    fn mine(&self, handle: &Handle) -> Result<Record, VaultError> {
        let book = self.book()?;
        self.of_node(book.get(handle), handle)
    }

    /// `record` where it is one of this node, or [`VaultError::Unknown`]: the vault of a node
    /// changes no record of another.
    fn of_node(&self, record: Option<&Record>, handle: &Handle) -> Result<Record, VaultError> {
        record
            .filter(|record| record.node == self.node)
            .cloned()
            .ok_or_else(|| VaultError::Unknown(handle.clone()))
    }

    /// Under the lock: where the book holds `from` for `handle`, the record `from` or none where
    /// `from` is `None`, puts `to` in its place, or takes the handle out where `to` is `None`.
    /// Where the book holds anything else, another command changed the handle since it was read,
    /// and nothing is written.
    fn switch(
        &self,
        handle: &Handle,
        from: Option<&Record>,
        to: Option<Record>,
    ) -> Result<(), VaultError> {
        let lock = self.folder.lock()?;
        let mut book = self.book()?;
        if book.get(handle) != from {
            return Err(VaultError::Raced(handle.clone()));
        }
        match to {
            Some(record) => book.put(record),
            None => drop(book.take(handle)),
        }
        self.write_book(&book, &lock)
    }

    /// Removes the entry that `record` names from its store, or says that it stays.
    fn unstore(&self, record: &Record) -> Result<(), VaultError> {
        let entry = EntryName::new(&self.id, &record.handle, &record.mark);
        self.backends
            .of(record.backend)
            .and_then(|store: &dyn Backend| store.remove(&entry))
            .map_err(|removal| VaultError::Stays {
                entry: entry.text(),
                removal,
            })
    }
}

/// The guard of `value` for a handle delivered by `delivery`, as [`Vault::add`] holds a value:
/// not empty, at most [`MOST`] bytes, too short only where the delivery is `brokered`, and UTF-8
/// with no NUL where the environment or the helper carries it.
fn held_to(value: &Secret, delivery: Delivery) -> Result<Guard, VaultError> {
    if value.is_empty() {
        return Err(VaultError::Value("the value is empty"));
    }
    if value.len() > MOST {
        return Err(VaultError::Value(
            "the value is larger than any store keeps",
        ));
    }
    let guard = if value.len() < SHORTEST {
        if delivery != Delivery::Brokered {
            return Err(VaultError::TooShort);
        }
        Guard::TooShort
    } else {
        Guard::Guarded
    };
    if delivery != Delivery::Brokered {
        carried(value)?;
    }
    Ok(guard)
}
