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
//! entry until then as well. An undo that another command overtook removes that entry, which no
//! record can name again ([`VaultError::Overtaken`]). An entry that a store does not remove is
//! said, never kept silently ([`VaultError::Stays`], [`VaultError::Left`]).
//!
//! The prints of the matcher follow the values (decision T134), and are never narrower than the
//! values that a record names or a session may hold:
//!
//! - a rotation takes the prints of a guarded new value outside the lock, as an add does, and
//!   joins them to those of the value before, under the lock and before the record is switched;
//! - [`Vault::done`] then leaves the handle the prints of the new value alone, and a removal that
//!   is done takes the prints of its handle out;
//! - [`Vault::undo`] of a rotation takes the prints of the new value out again, after the record
//!   is switched back. Where they are no longer there to take, as a check took the prints anew in
//!   the meantime, the record comes back unseen, and the matcher stays closed until the next
//!   check.
//!
//! The prints are widened before the book is written and narrowed after it. A narrowing that does
//! not finish leaves prints that hide more than they need, never less. The next check narrows
//! those of a handle that the book still names; those of a removed handle whose removal was never
//! done stay until a check takes every print anew, under a new key.
//!
//! A caller that cannot tell that no session which started before a rotation or a removal still
//! stands finishes the change with [`Vault::finish`] in place of [`Vault::done`]: the entry that
//! the book no longer names goes, and every print stays, since such a session may hold the old
//! value (decision T148). `hive secrets` finishes so.

use std::fmt;

use hive_core::event::secret::{Delivery, Guard};
use hive_core::handle::{Handle, Scope};

use super::{ANOTHER_KEY, Added, Taken, Vault, VaultError, carried, taken_back};
use crate::backends::{Backend, MOST, Secret};
use crate::deliver::SHORTEST;
use crate::handles::{EntryName, Mark, Record};
use crate::matcher::{Known, Print};

/// A change of the book that the daemon has yet to record, with the records before and after it.
/// It holds no value. It has no copy, so that one change is finished or taken back, and never
/// both: an undo after a finish would name an entry that left its store.
#[derive(PartialEq, Eq, Debug)]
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
        /// The prints of the new value, which the rotation joined to those of the value before,
        /// or `None` where the new value is too short to be guarded.
        printed: Option<Printed>,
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

/// The prints of a new value that a rotation took, and the id of the key they were taken under
/// ([`crate::matcher::MatchKey::id`]). They hold no byte of the value. Its `Debug` gives only how
/// many prints it holds, so that no error or log that shows a [`Change`] shows a tag, an anchor,
/// a length or the id of the key.
#[derive(PartialEq, Eq)]
pub struct Printed {
    key: [u8; 16],
    prints: Vec<Print>,
}

impl fmt::Debug for Printed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Printed({} prints)", self.prints.len())
    }
}

/// What a switch of a record does to the prints of its handle, under the same lock.
enum Printing<'a> {
    /// It leaves them.
    Keep,
    /// It joins the prints of a new value to those the handle has, before the book is written,
    /// where `known.json` records their key, or records the key that the writer read, the second
    /// field, and holds no print.
    Join(&'a Printed, Option<[u8; 16]>),
    /// It takes the prints of a new value out of those of the handle after the book is written,
    /// or, where they are not there to take, every print of the handle, and the record that the
    /// book is given is then unseen.
    Unjoin(Option<&'a Printed>),
    /// It takes every print of the handle out, after the book is written.
    Take,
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
    /// record to it: a fresh [`Mark`], the guard of the new value, `seen` where the matcher holds
    /// the prints of the new value, and the time of the rotation. The backend, the delivery and
    /// the scope stay. The value is held to the delivery as at an add: one too short to be guarded
    /// is refused with [`VaultError::TooShort`] unless the delivery is `brokered`. The value is
    /// wiped when this returns.
    ///
    /// The value goes into its entry and its prints are taken outside the lock, and the record is
    /// switched under it, as the module doc says. The prints of the value before stay beside those
    /// of the new value until [`Vault::done`]. A rotation whose key of the matcher does not read,
    /// or is not the key of the prints, is refused as an add is. Each failure once the store was
    /// asked to write removes the new entry again, a write that the store says failed included, but
    /// for a write of the book after which nothing tells what it holds ([`VaultError::Unread`]), and
    /// where the store does not remove it the rotation says [`VaultError::Left`]. A rotation
    /// whose new key of the matcher replaced one that the store does not remove is taken back as an
    /// add is, and says [`VaultError::Stands`] where it could not be. Where the
    /// value is in a store of the system that does not answer, the rotation says
    /// [`VaultError::Away`], which names the handle among those that are out of reach. The entry of
    /// the value before stays until [`Vault::done`].
    pub fn rotate(&self, handle: &Handle, value: Secret) -> Result<Change, VaultError> {
        let book = self.book()?;
        let before = self.of_node(book.get(handle), handle)?;
        let guard = held_to(&value, before.delivery)?;
        let store = self
            .backends
            .of(before.backend)
            .map_err(|error| self.unanswered(&book, error))?;
        let mark = Mark::made(self.keys.as_ref())?;
        let entry = EntryName::new(&self.id, handle, &mark);
        if let Err(error) = store.put(&entry, &value) {
            return Err(taken_back(store, &entry, self.unanswered(&book, error)));
        }
        let taken = match guard {
            Guard::Guarded => self.printed(&book, handle, &value).map(Some),
            Guard::TooShort => Ok(None),
        };
        let mut taken = match taken {
            Ok(taken) => taken,
            Err(error) => return Err(taken_back(store, &entry, error)),
        };
        let after = Record {
            mark,
            guard,
            seen: taken.is_some(),
            rotated: Some(self.clock.now()),
            ..before.clone()
        };
        let mut switched = self.rotated(handle, &before, &after, taken.as_ref());
        if matches!(switched, Err(VaultError::Matcher(ANOTHER_KEY)))
            && let Some(lost) = taken.take()
        {
            // Another writer recorded its key of the matcher first (decision T171).
            switched = self.again(&book, handle, &value, &lost).and_then(|again| {
                let switched = self.rotated(handle, &before, &after, Some(&again));
                taken = Some(again);
                switched
            });
        }
        drop(value);
        match switched {
            Ok(()) => {
                let replaced = self.replaced(taken.as_ref());
                let change = Change::Rotated {
                    before,
                    after,
                    printed: taken.map(|taken| Printed {
                        key: taken.key,
                        prints: taken.prints,
                    }),
                };
                match replaced {
                    Ok(()) => Ok(change),
                    Err(kept) => Err(self.back_for(change, kept)),
                }
            }
            Err(VaultError::Unread { why, .. }) => Err(VaultError::Unread {
                why,
                entries: vec![entry.text(), self.entry_of(&before)],
            }),
            Err(error) => Err(taken_back(
                store,
                &entry,
                self.unmade(taken.as_ref(), error),
            )),
        }
    }

    /// Switches the record of a rotation from `before` to `after` and joins the prints `taken`
    /// of its new value, under the lock, as [`Vault::rotate`] says.
    fn rotated(
        &self,
        handle: &Handle,
        before: &Record,
        after: &Record,
        taken: Option<&Taken>,
    ) -> Result<(), VaultError> {
        let printed = taken.map(|taken| Printed {
            key: taken.key,
            prints: taken.prints.clone(),
        });
        let read = taken.and_then(|taken| taken.read);
        let printing = printed
            .as_ref()
            .map_or(Printing::Keep, |printed| Printing::Join(printed, read));
        self.switch(handle, Some(before), Some(after.clone()), printing)
    }

    /// Gives `handle` a new scope, under the lock. No store is called.
    pub fn rescope(&self, handle: &Handle, scope: Scope) -> Result<Change, VaultError> {
        if !scope.fits() {
            return Err(VaultError::Scope);
        }
        let lock = self.folder.lock()?;
        let mut book = self.book()?;
        let written = book.clone();
        let before = self.of_node(book.get(handle), handle)?;
        let after = Record {
            scope,
            ..before.clone()
        };
        book.put(after.clone());
        self.write_book(&book, &written, &lock)?;
        Ok(Change::Scoped { before, after })
    }

    /// Takes `handle` out of the book, under the lock. Its entry stays in its store until
    /// [`Vault::done`], so that [`Vault::undo`] can put the record back, and its prints stay in the
    /// matcher until then as well. No delivery reads the entry from then on, as no record names it.
    pub fn remove(&self, handle: &Handle) -> Result<Change, VaultError> {
        let lock = self.folder.lock()?;
        let mut book = self.book()?;
        let record = self.of_node(book.get(handle), handle)?;
        let before = book.clone();
        book.take(handle);
        self.write_book(&book, &before, &lock)
            .map_err(|error| self.naming(error, &[&record]))?;
        Ok(Change::Removed(record))
    }

    /// Finishes a change once the daemon took its command: leaves the handle of a rotation the
    /// prints of its new value alone, takes the prints of a removed handle out, and removes the
    /// entry that the book no longer names, the value before a rotation or the value of a removed
    /// handle, outside the lock. Where the store does not remove it, the change stands, and the
    /// answer is [`VaultError::Stays`].
    pub fn done(&self, change: Change) -> Result<(), VaultError> {
        match change {
            Change::Added(_) | Change::Scoped { .. } => Ok(()),
            Change::Rotated {
                before,
                after,
                printed,
            } => {
                self.narrow(&after.handle, Some(&after), printed.as_ref());
                self.unstore(&before)
            }
            Change::Removed(before) => {
                self.narrow(&before.handle, None, None);
                self.unstore(&before)
            }
        }
    }

    /// Finishes a change once the daemon took its command as [`Vault::done`] does, removing the
    /// entry that the book no longer names, but leaves every print: the matcher still finds the
    /// value before a rotation and the value of a removed handle. It is the finish of a caller
    /// that cannot tell that no session that started before the change still stands, as such a
    /// session may hold the old value in its environment and the matcher must still find it in
    /// what the session prints (decision T148): `hive secrets`, which finishes a change as soon as
    /// the daemon took it. The prints that stay hide more than they need, never less, until a
    /// check takes the prints anew. Where the store does not remove the entry, the change stands,
    /// and the answer is [`VaultError::Stays`].
    pub fn finish(&self, change: Change) -> Result<(), VaultError> {
        match change {
            Change::Added(_) | Change::Scoped { .. } => Ok(()),
            Change::Rotated { before, .. } | Change::Removed(before) => self.unstore(&before),
        }
    }

    /// Takes a change back where the daemon refused its command: the book holds the record as it
    /// was before the change, under the lock, and the entry that only the change named is removed
    /// after the lock is let go. The prints that only the change took go with it, as the module
    /// doc says.
    ///
    /// A record that another command changed since is left as that command left it, and the
    /// answer is [`VaultError::Overtaken`]. The entry that the change stored, the value of an add
    /// or the new value of a rotation, then stays, as the record of the other command may name
    /// it, or the undo of that command name it again. The entry that a rotation or a removal
    /// switched away from leaves its store: the change took the one record that named it out of
    /// the book under the lock, so no record names it, and none can again, as only the undo of
    /// this change would put that record back. Where the store does not remove it, the answer is
    /// [`VaultError::Left`], which names it, so that no value stays in a store unnamed. Where the
    /// write of the book failed and nothing tells what the book holds after it, nothing is removed,
    /// and the answer is [`VaultError::Unread`], which names each entry that the book may name.
    pub fn undo(&self, change: Change) -> Result<(), VaultError> {
        match change {
            Change::Added(record) => {
                overtaken(self.switch(&record.handle, Some(&record), None, Printing::Take))
                    .map_err(|error| self.naming(error, &[&record]))?;
                self.unstore(&record)
            }
            Change::Rotated {
                before,
                after,
                printed,
            } => {
                let unjoin = Printing::Unjoin(printed.as_ref());
                match self.switch(&after.handle, Some(&after), Some(before.clone()), unjoin) {
                    Ok(()) => self.unstore(&after),
                    Err(VaultError::Raced(handle)) => Err(self.left_behind(handle, &before)),
                    Err(error) => Err(self.naming(error, &[&after, &before])),
                }
            }
            Change::Scoped { before, after } => {
                overtaken(self.switch(&after.handle, Some(&after), Some(before), Printing::Keep))
            }
            Change::Removed(record) => {
                let handle = record.handle.clone();
                match self.switch(&handle, None, Some(record.clone()), Printing::Keep) {
                    Err(VaultError::Raced(handle)) => Err(self.left_behind(handle, &record)),
                    switched => switched.map_err(|error| self.naming(error, &[&record])),
                }
            }
        }
    }

    /// The answer of an undo of `handle` that another command overtook, once the entry of `left`,
    /// the record that the change switched away from, is removed from its store: no record names
    /// it, and none can again ([`Vault::undo`]). Where the store does not remove it, the answer
    /// names it.
    fn left_behind(&self, handle: Handle, left: &Record) -> VaultError {
        let entry = EntryName::new(&self.id, &left.handle, &left.mark);
        match self
            .backends
            .of(left.backend)
            .and_then(|store: &dyn Backend| store.remove(&entry))
        {
            Ok(()) => VaultError::Overtaken(handle),
            Err(removal) => VaultError::Left {
                error: Box::new(VaultError::Overtaken(handle)),
                entry: entry.text(),
                removal,
            },
        }
    }

    /// The name of the entry of `record`.
    fn entry_of(&self, record: &Record) -> String {
        EntryName::new(&self.id, &record.handle, &record.mark).text()
    }

    /// `error`, and where it is [`VaultError::Unread`], with the entries of `records`, of which the
    /// book may name one.
    fn naming(&self, error: VaultError, records: &[&Record]) -> VaultError {
        match error {
            VaultError::Unread { why, .. } => VaultError::Unread {
                why,
                entries: records.iter().map(|record| self.entry_of(record)).collect(),
            },
            error => error,
        }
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
    /// `from` is `None`, puts `to` in its place, or takes the handle out where `to` is `None`, and
    /// changes the prints of the handle as `printing` says. Where the book holds anything else,
    /// another command changed the handle since it was read, and nothing is written.
    ///
    /// Prints that are joined are written before the book, and prints that are taken out after
    /// it, so that the prints are never narrower than the book: a write of the book that fails
    /// leaves joined prints that hide more than they need, and a write of the prints that fails
    /// after the book leaves the prints as wide as they were.
    fn switch(
        &self,
        handle: &Handle,
        from: Option<&Record>,
        mut to: Option<Record>,
        printing: Printing<'_>,
    ) -> Result<(), VaultError> {
        let lock = self.folder.lock()?;
        let mut book = self.book()?;
        if book.get(handle) != from {
            return Err(VaultError::Raced(handle.clone()));
        }
        let narrowed = match printing {
            Printing::Keep => None,
            Printing::Join(printed, read) => {
                let mut known = self.known_under(printed.key, read)?;
                let mut prints = prints_of(&known, handle);
                prints.extend(printed.prints.iter().cloned());
                known.put(handle, prints);
                self.write_known(&known, &lock)?;
                None
            }
            Printing::Unjoin(printed) => {
                let known = self.known_if_read()?;
                known.and_then(|known| unjoined(known, handle, printed, &mut to))
            }
            Printing::Take => self
                .known_if_read()?
                .filter(|known| known.sees(handle))
                .map(|mut known| {
                    known.take(handle);
                    known
                }),
        };
        let before = book.clone();
        match to {
            Some(record) => book.put(record),
            None => drop(book.take(handle)),
        }
        self.write_book(&book, &before, &lock)?;
        if let Some(known) = narrowed {
            // A write that fails leaves the prints as wide as they were, as the doc says.
            let _wider = self.write_known(&known, &lock);
        }
        Ok(())
    }

    /// Under the lock, where the book still holds `now` for `handle`: leaves the handle the prints
    /// of `printed` alone, or none where `printed` is `None`. Where another command changed the
    /// handle since, where a check took the prints anew since, under another key or of a value
    /// that the person changed behind the vault, or where the prints do not read, the prints stay
    /// as they are. A narrowing that does not finish leaves prints that hide more than they need,
    /// as the module doc says, so nothing of it is said.
    fn narrow(&self, handle: &Handle, now: Option<&Record>, printed: Option<&Printed>) {
        let Ok(lock) = self.folder.lock() else {
            return;
        };
        let Ok(book) = self.book() else {
            return;
        };
        if book.get(handle) != now {
            return;
        }
        let Ok(Some(mut known)) = self.known_if_read() else {
            return;
        };
        match printed {
            Some(printed) if joined(&known, &prints_of(&known, handle), printed) => {
                known.put(handle, printed.prints.clone());
            }
            Some(_) => return,
            None if known.sees(handle) => known.take(handle),
            None => return,
        }
        let _wider = self.write_known(&known, &lock);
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

/// The answer of a switch of an undo, where another command changed the record since:
/// [`VaultError::Raced`] given as [`VaultError::Overtaken`].
fn overtaken(switched: Result<(), VaultError>) -> Result<(), VaultError> {
    switched.map_err(|error| match error {
        VaultError::Raced(handle) => VaultError::Overtaken(handle),
        error => error,
    })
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

/// Whether `had`, the prints of a handle in `known`, still holds every print of `printed` under
/// the key they were taken under: not where a check took the prints anew since.
fn joined(known: &Known, had: &[Print], printed: &Printed) -> bool {
    known.key() == Some(printed.key) && printed.prints.iter().all(|print| had.contains(print))
}

/// The prints that `known` holds of `handle`.
fn prints_of(known: &Known, handle: &Handle) -> Vec<Print> {
    known
        .prints()
        .iter()
        .filter(|print| &print.handle == handle)
        .cloned()
        .collect()
}

/// `known` with the prints of `printed` taken out of those of `handle`, for a rotation taken back
/// whose record goes back into the book as `to`, or `None` where nothing changes. Where `printed`
/// is `None`, the prints of the value before were never taken out, and nothing changes. Where the
/// prints of `printed` are no longer there, as a check took the prints anew since, every print of
/// the handle goes, and `to` is made unseen; so is it where no print of the value before is left.
fn unjoined(
    mut known: Known,
    handle: &Handle,
    printed: Option<&Printed>,
    to: &mut Option<Record>,
) -> Option<Known> {
    let printed = printed?;
    let had = prints_of(&known, handle);
    let rest = if joined(&known, &had, printed) {
        // Each print of the new value is taken out once, from the end where the join put it: a
        // print that the value before shares with it, as two values that differ only in bits a
        // form leaves off do, stays for the value before, in its place.
        let mut rest = had;
        for print in &printed.prints {
            if let Some(at) = rest.iter().rposition(|kept| kept == print) {
                rest.remove(at);
            }
        }
        rest
    } else {
        Vec::new()
    };
    if rest.is_empty()
        && let Some(record) = to.as_mut()
    {
        record.seen = false;
    }
    known.put(handle, rest);
    Some(known)
}
