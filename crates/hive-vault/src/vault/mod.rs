//! The vault of a node: its folder, its book, its backends, its scope rules and its deliveries,
//! behind one type.
//!
//! # Who opens it
//!
//! - **The command line** (`hive secrets`), for a person at a terminal, with a store of the system
//!   that may ask the person. It is the one writer of the book: it writes a value into its store,
//!   under an entry of its own and outside the lock of the folder, as the store may ask the person
//!   first; then, under the lock, the record; and only then sends the command to the daemon, which
//!   records it as an event. Each change of the book is a [`Change`] that the command finishes once
//!   the daemon took it, or takes back where the daemon refused it.
//! - **The daemon**, whose stores never ask: it reads the book, delivers at the start of a session,
//!   makes and ends grants, and admits each use of the helper with its event. It reads the book
//!   again at each call, so it watches no file.
//! - **The helper** (`hive secrets helper`), in the process that a harness started: it reads one
//!   value, once the daemon admitted its use.
//!
//! # The path of a value
//!
//! A value enters by the prompt or the standard input of `hive secrets add`, as a [`Secret`], goes
//! into its store through [`Vault::add`], and is wiped. It leaves a store as a [`Secret`] for one
//! of three things, and for a use that the scope of its handle allows ([`crate::scope::allows`]):
//!
//! - the environment of a launched session, [`Vault::environment`], whose values go into the
//!   environment of the process of the session alone ([`crate::deliver::Environment::apply`]);
//! - the helper, [`Vault::helper`], once the daemon admitted the use with its event
//!   ([`Vault::admit`]), whose value the helper writes into the pipe of the harness;
//! - a connection that Hive opens itself, [`Vault::hold`].
//!
//! Each of the three gives the value through [`Delivered::after`] alone, once its events are
//! written, but the helper, whose event the daemon wrote before the helper reads. No other
//! function gives a value, no error and no event holds one, nothing of a value is written to a
//! file of the folder, and the vault writes no log.
//!
//! # The matcher
//!
//! An add takes the prints of a guarded value ([`Known::prints_of`]) before the value is wiped,
//! under the key of the matcher, which it reads outside the lock as it reads the store, and makes
//! where the vault holds no prints yet, in a fresh entry named by the id of the key. Under the lock
//! it writes them into `known.json`, beside the id of their key, and the record says that the
//! value is seen. The id that `known.json` records is the key of the vault, and it takes a new
//! key only over the record that its writer read: an add that finds there another key that a
//! writer made and recorded first, with prints or with none, removes the key that it made, and
//! takes the prints again under the key recorded (decision T171). [`Vault::matcher`] makes the
//! matcher of the prints, and fails closed: it makes none where the key is missing, where the
//! prints were taken under another key, or where a guarded value of the node has no prints, and
//! the sanitizer then holds back every text, as it does whenever the matcher cannot run, until
//! [`Vault::check`] has made the prints again. The daemon is to make its matcher again from the
//! files after each command of `secrets` that it takes, before it delivers, and to treat any error
//! of [`Vault::matcher`] as closed; in this build the daemon delivers no value and makes no
//! matcher, and that part comes with the delivery at the start of a session that it launches.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::secret::{Delivery, Denied, DenyReason, Guard, Used};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source};
use hive_core::handle::{Handle, Scope};
use hive_core::id::NodeId;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::backends::file::FileStore;
use crate::backends::{
    Backend, BackendError, BackendKind, Backends, MATCHER_KEY, MOST, MatcherKey, Secret,
};
use crate::deliver::{
    Ask, Delivered, Environment, Grant, GrantId, GrantToken, SHORTEST, VariableName, same_tag,
};
use crate::folder::{Files, Folder, Keys, LockError, VaultLock};
use crate::handles::{Book, BookError, EntryName, KeyId, Mark, Record, VaultId};
use crate::matcher::{Known, MatchKey, Matcher, Print};
use crate::scope::{UseOf, allows};

mod change;
#[cfg(test)]
mod tests;

pub use change::Change;

/// What a vault is opened with.
pub struct Opening {
    /// Its folder, `<home>/vault`.
    pub folder: PathBuf,
    /// The node it is on.
    pub node: NodeId,
    /// The store of the system, opened to ask the person or never to, or why none answers. The
    /// encrypted file the vault opens itself, in its folder.
    pub system: Result<Box<dyn Backend>, BackendError>,
    /// The files of its folder.
    pub files: Arc<dyn Files>,
    /// The clock of its events.
    pub clock: Arc<dyn Clock>,
    /// The randomness of the ids of its events.
    pub entropy: Arc<dyn Entropy>,
    /// The randomness of its id and of its tokens.
    pub keys: Arc<dyn Keys>,
}

/// A handle that a person adds.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Add {
    /// The handle, which the vault does not hold yet.
    pub handle: Handle,
    /// The backend, or `None` for the store of the system where one answers.
    pub backend: Option<BackendKind>,
    /// The delivery, or `None`: `environment` for a guarded value, `brokered` for one too short.
    pub delivery: Option<Delivery>,
    /// Who may use it.
    pub scope: Scope,
}

/// What an addition did, for the command to the daemon and for what the command line says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Added {
    /// The record as the book now holds it.
    pub record: Record,
}

/// Why the vault did not do what it was asked. It never holds a byte of a value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum VaultError {
    /// A store did not answer as asked.
    Backend(BackendError),
    /// No store of the system answers, and the command needs what is in it: the key of the matcher,
    /// which was not read and may be there, or the value before a rotation. The key is out of reach
    /// and not lost, so none is made and nothing is written ([`Vault::check`]).
    Away {
        /// Why no store answers.
        why: BackendError,
        /// The handles of this node whose values the book names in that store. A value too short to
        /// be guarded is among them, as it is out of reach with the others. Where there is none,
        /// the vault keeps prints that were taken under the key, or the store stopped answering.
        kept: Vec<Handle>,
    },
    /// The book did not read.
    Book(BookError),
    /// Another command changes the vault now.
    Busy,
    /// The vault holds no such handle.
    Unknown(Handle),
    /// The vault holds the handle already.
    Held(Handle),
    /// Another command added the handle while this add stored its value, outside the lock. This
    /// add removed its own entry again and left the record of the other.
    Raced(Handle),
    /// Another command changed the handle after a change and before the change was taken back
    /// ([`Vault::undo`]). The book keeps what that command left, so the change stays as far as
    /// that command kept it. The entry that the change had switched away from, the value before a
    /// rotation or the value of a removed handle, which no record names or can name again, left
    /// its store; where the store did not remove it, the answer is [`VaultError::Left`] around
    /// this one, which names the entry.
    Overtaken(Handle),
    /// The store did not remove an entry that no record names: the entry that an add, a rotation
    /// or a check had made, where it did not finish, which holds the value of the add or the
    /// rotation, or a key of the matcher that no `known.json` records (decision T171); the entry
    /// of a key of the matcher that the one of an add or a rotation replaced; or the
    /// entry that a change had switched away from, where another command overtook its undo
    /// ([`VaultError::Overtaken`]). No record names that entry, so no delivery reads it, but what
    /// it keeps stays there until the person removes the entry with the store's own tool.
    Left {
        /// Why the add, the rotation or the check did not finish, or why the change was not taken
        /// back.
        error: Box<VaultError>,
        /// The name of the entry left, which holds nothing of the value.
        entry: String,
        /// Why the store did not remove it.
        removal: BackendError,
    },
    /// A change finished, or was taken back, and the store did not remove the entry that no record
    /// names any more ([`Vault::done`], [`Vault::undo`]). No delivery reads it, but what it keeps stays there
    /// until the person removes the entry with the store's own tool.
    Stays {
        /// The name of the entry that stays, which holds nothing of what it keeps.
        entry: String,
        /// Why the store did not remove it.
        removal: BackendError,
    },
    /// A write of the book failed, and after it the book does not read, or is neither the new one
    /// nor the one before, so the change that it was for may stand or not. No store was asked to remove anything.
    Unread {
        /// Why the write failed.
        why: String,
        /// The names of the entries of values that the change left, of which the book may name one:
        /// the new value of an add or a rotation and the value before a rotation, or the value of a
        /// removed handle.
        entries: Vec<String>,
    },
    /// An add, a rotation or a check did not finish, and `known.json` does not read after it. The key
    /// of the matcher that the command made may be the one that the file records, so it was not
    /// removed.
    KeyUnread {
        /// Why the command did not finish.
        error: Box<VaultError>,
        /// The name of the entry of the key, which holds no value.
        entry: String,
    },
    /// A check stands that took another key of the matcher, and the store did not remove the entry
    /// of the one before, which nothing names any more ([`Vault::check`]).
    KeyStays {
        /// What the check found of each guarded handle, as it gives it where the entry goes.
        checked: Vec<Checked>,
        /// The name of the entry that stays, which holds no value.
        entry: String,
        /// Why the store did not remove it.
        removal: BackendError,
    },
    /// An add or a rotation was to be taken back, as the store did not remove the entry of a key of
    /// the matcher that its own replaced, and it was not, as another command held the vault or a
    /// file of it did not read or write. So the change stands in the book, and its caller has none
    /// to take back or to finish: the entries named here are what the person removes with the
    /// store's own tool.
    Stands {
        /// Why the change was not taken back.
        error: Box<VaultError>,
        /// The name of the entry of the value before a rotation, which no record names any more and
        /// which stays in its store. An add has none.
        before: Option<String>,
        /// The name of the entry of the key, which holds no value.
        entry: String,
        /// Why the store did not remove that entry.
        removal: BackendError,
    },
    /// The value is empty, larger than [`MOST`], or holds what its delivery cannot carry, as a NUL
    /// for the environment.
    Value(&'static str),
    /// The value is too short to be guarded, and the delivery asked for is not brokered.
    TooShort,
    /// The handle's delivery is not the one of the call, which names the handle's.
    Delivery(Delivery),
    /// One variable is asked for twice.
    Twice(VariableName),
    /// The token names no grant of this vault.
    Grant,
    /// The scope of a new handle names more than a list holds, or one twice.
    Scope,
    /// The event of a use breaks a rule of its kind, as a use outside any run that names nobody.
    Event(EventError),
    /// A file of the folder did not read or write, by the words of the system.
    Io(String),
    /// The system gave no randomness.
    NoEntropy,
    /// A folder of the vault is another user's, another user may change it, or it is no folder of
    /// the vault's own, as where a link stands in its place.
    Folder(&'static str),
    /// The vault makes no matcher, or takes no prints, as the words say: the key of the matcher is
    /// missing, the prints were taken under another key, or a guarded value has none. `hive
    /// secrets check` makes them again.
    Matcher(&'static str),
}

/// The words of [`VaultError::Matcher`] where the key of the matcher is missing.
const MISSING_KEY: &str = "the key of the matcher is missing";

/// The words of [`VaultError::Matcher`] where the prints were taken under another key.
const ANOTHER_KEY: &str = "the fingerprints were taken under another key";

/// The words of [`VaultError::Matcher`] where a guarded value has no prints.
const UNPRINTED: &str = "a guarded value has no fingerprints";

/// The words of [`VaultError::Matcher`] where `known.json` does not read.
const UNREAD: &str = "the fingerprints do not read";

/// A key of the matcher that a command made and that stays in its store.
enum Kept {
    /// The store did not remove its entry, and why.
    Stays(String, BackendError),
    /// Nothing was asked to remove its entry, since `known.json` does not read and may record it.
    Unread(String),
}

impl Kept {
    /// `error`, with the key that stays beside it.
    fn beside(self, error: VaultError) -> VaultError {
        let error = Box::new(error);
        match self {
            Self::Stays(entry, removal) => VaultError::Left {
                error,
                entry,
                removal,
            },
            Self::Unread(entry) => VaultError::KeyUnread { error, entry },
        }
    }
}

/// What [`Vault::check`] found of the value of one guarded handle.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Checked {
    /// The handle.
    pub handle: Handle,
    /// `Ok` where the value read and its prints were taken, or why not.
    pub read: Result<(), VaultError>,
}

impl From<BackendError> for VaultError {
    fn from(error: BackendError) -> Self {
        Self::Backend(error)
    }
}

impl From<BookError> for VaultError {
    fn from(error: BookError) -> Self {
        Self::Book(error)
    }
}

impl From<hive_core::clock::NoEntropy> for VaultError {
    fn from(_: hive_core::clock::NoEntropy) -> Self {
        Self::NoEntropy
    }
}

impl From<LockError> for VaultError {
    fn from(error: LockError) -> Self {
        match error {
            LockError::Busy => Self::Busy,
            LockError::Failed(error) => Self::Io(error.to_string()),
        }
    }
}

impl From<io::Error> for VaultError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

/// The text of `vault.json`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct IdText {
    version: u32,
    vault: VaultId,
}

/// The key of the matcher, and its entry where the call that read it made it.
struct Keyed {
    key: MatchKey,
    made: Option<EntryName>,
}

/// The prints of a value, the id of the key they were taken under, the id of the key that
/// `known.json` recorded when the call read it, and the entry of the key where the call that
/// took them made it, which it removes where `known.json` records another.
pub(crate) struct Taken {
    pub(crate) key: [u8; 16],
    pub(crate) prints: Vec<Print>,
    pub(crate) read: Option<[u8; 16]>,
    pub(crate) made: Option<EntryName>,
}

/// The vault of a node.
pub struct Vault {
    folder: Folder,
    id: VaultId,
    node: NodeId,
    backends: Backends,
    files: Arc<dyn Files>,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    keys: Arc<dyn Keys>,
}

impl Vault {
    /// Opens the vault in its folder, making the folder and the id where they are missing. Opening
    /// reads no value. Where the id is not made or not written, as on a full disk, an opening that
    /// made the folder takes back what it made, the lock and the folder where it is empty, so that
    /// no folder of a vault with no id stays behind. On Unix a folder of the vault, its folder of
    /// grants, or its folder of encrypted files or any folder under it, that another user owns or
    /// that another may change is refused ([`VaultError::Folder`]): such a user could remove a
    /// file, put back an older one, as a grant from before its revoke, or move the encrypted file
    /// of one handle onto the name of another, whose scope would then give the first value where
    /// that file was made before the files named their entry ([`crate::backends::file`]). So is a
    /// link under the folder of encrypted files, which the reads would follow into a folder that is
    /// not checked. Checking the folders of the files once at the opening is enough: only their
    /// owner adds a folder or a link under a folder that holds, and the vault makes each folder for
    /// its user alone.
    pub fn open(opening: Opening) -> Result<Self, VaultError> {
        let folder = Folder::at(opening.folder.clone());
        let made = !folder.root().exists();
        opening.files.folder(folder.root())?;
        held_all(&folder)?;
        let id = match read_id(opening.files.as_ref(), &folder)? {
            Some(id) => id,
            None => {
                let lock = folder.lock()?;
                match read_id(opening.files.as_ref(), &folder)? {
                    Some(id) => id,
                    None => match written_id(&opening, &folder) {
                        Ok(id) => id,
                        Err(error) => {
                            if made {
                                // A folder with no id holds nothing of a vault. The lock goes, and
                                // the folder where it is empty: `remove_dir` takes no folder that
                                // holds what another put there.
                                let _ = std::fs::remove_file(folder.lock_file());
                                let _ = std::fs::remove_dir(folder.root());
                            }
                            drop(lock);
                            return Err(error);
                        }
                    },
                }
            }
        };
        Ok(Self::over(opening, folder, id))
    }

    /// Opens the vault in its folder where it stands, and writes nothing: `None` where the folder
    /// or its id is missing, as before the first add of the person makes the vault, and while that
    /// add has made the folder and not yet written the id. The folders are checked as
    /// [`Vault::open`] checks them, before the id is read.
    pub fn standing(opening: Opening) -> Result<Option<Self>, VaultError> {
        let folder = Folder::at(opening.folder.clone());
        held_all(&folder)?;
        Ok(read_id(opening.files.as_ref(), &folder)?.map(|id| Self::over(opening, folder, id)))
    }

    /// The vault of `id` in `folder`, over the stores and the sources of `opening`.
    fn over(opening: Opening, folder: Folder, id: VaultId) -> Self {
        let file = FileStore::new(folder.clone(), Arc::clone(&opening.files));
        Self {
            folder,
            id,
            node: opening.node,
            backends: Backends {
                system: opening.system,
                file: Box::new(file),
            },
            files: opening.files,
            clock: opening.clock,
            entropy: opening.entropy,
            keys: opening.keys,
        }
    }

    /// Removes the vault whole where its book holds no record and no grant stands, as after the
    /// first add of the person, which made it, was refused and taken back, and answers whether it
    /// did. The key of the matcher that `known.json` records leaves its store, and where that key may
    /// be in a store of the system that does not answer, the vault stays, with the error
    /// ([`Backends::forget_recorded_key`]): after `Ok(true)` every value and recorded key of this
    /// vault is removed, as far as the store holds to its answer ([`Backend::remove`]). All of it goes under
    /// the lock, which is let go only once the folder is gone, so a writer that waits for the lock
    /// finds no vault and fails, and none writes into a vault that is going. A vault that holds a
    /// record or a grant is kept, `Ok(false)`, and so is one whose key or folder does not go,
    /// with the error.
    pub fn unmake(self) -> Result<bool, VaultError> {
        let lock = self.folder.lock()?;
        if !self.book()?.records().is_empty() || !self.files.list(&self.folder.grants())?.is_empty()
        {
            return Ok(false);
        }
        if let Some(key) = self.known()?.key() {
            self.backends
                .forget_recorded_key(&self.id, KeyId::of_bytes(key))?;
        }
        std::fs::remove_dir_all(self.folder.root())?;
        drop(lock);
        Ok(true)
    }

    /// Whether the vault still stands in its folder as the vault that was opened: `vault.json`
    /// holds its id. A read of that one file, with no lock and no write, for a reader that keeps
    /// the vault open over many calls, as the daemon does: a vault that was unmade, or unmade and
    /// made again with another id, no longer stands, and the reader looks for the vault again.
    pub fn stands(&self) -> Result<bool, VaultError> {
        Ok(read_id(self.files.as_ref(), &self.folder)?.as_ref() == Some(&self.id))
    }

    /// The id of the vault.
    pub fn id(&self) -> &VaultId {
        &self.id
    }

    /// The node of the vault.
    pub fn node(&self) -> NodeId {
        self.node
    }

    /// Every record of the book.
    pub fn records(&self) -> Result<Vec<Record>, VaultError> {
        Ok(self.book()?.records().to_vec())
    }

    /// The record of one handle.
    pub fn record(&self, handle: &Handle) -> Result<Option<Record>, VaultError> {
        Ok(self.book()?.get(handle).cloned())
    }

    /// Stores the value of a new handle in its backend, and then its prints and its record. A value
    /// too short to be guarded is stored with the delivery `brokered`, and the record says
    /// [`Guard::TooShort`]; asked for another delivery, it is refused with
    /// [`VaultError::TooShort`]. A value for the environment or the helper is UTF-8 with no NUL. A
    /// guarded value is stored with its prints alone: where the key of the matcher does not read,
    /// or the prints of the vault were taken under another key, the add is refused; where the key
    /// is out of reach, as [`Vault::check`] says it, before the value is written. The value is
    /// wiped when this returns.
    ///
    /// No lock is held while the store is written, as a store may ask the person first, and a lock
    /// held for as long as the person takes would stall every admit and revoke of the vault. So the
    /// value goes into an entry under a fresh [`Mark`] that no other add names, its prints are
    /// taken under the key, read from its store the same way, and only then is the lock taken, the
    /// handle found still free, and the prints and the record written. An add that finds the
    /// handle taken by then lost the race to another: it removes its own entry, after the lock is
    /// let go, and says [`VaultError::Raced`]. An add whose new key of the matcher took the place of
    /// one that the store did not find, and does not remove either, is taken back and says
    /// [`VaultError::Left`], which names the entry, or [`VaultError::Stands`] where it could not
    /// be taken back. Each other failure after the store was asked to
    /// write removes the entry as well, a write that the store says failed included, as it may
    /// have failed after its file was in place, but for a write of the book after which nothing tells
    /// what the book holds, which removes nothing and says [`VaultError::Unread`]; where the store
    /// does not remove the entry the add says [`VaultError::Left`]. Two adds of one handle therefore never leave the record of one
    /// over the value of the other, and no write of a store races a revoke.
    pub fn add(&self, add: Add, value: Secret) -> Result<Added, VaultError> {
        let book = self.book()?;
        if book.get(&add.handle).is_some() {
            return Err(VaultError::Held(add.handle));
        }
        let (guard, delivery) = Self::fits(&add, &value)?;
        let kind = add.backend.unwrap_or_else(|| self.backends.default_kind());
        let store = self.backends.of(kind)?;
        if guard == Guard::Guarded {
            // Said before the value is written: the first value of the encrypted file makes the
            // key of the file, which an add that is taken back does not remove.
            let known = self.known()?;
            if self.out_of_reach(&book, Some(&known)).is_some() {
                self.match_key(&book, Some(&known), false)?;
            }
        }
        let mark = Mark::made(self.keys.as_ref())?;
        let entry = EntryName::new(&self.id, &add.handle, &mark);
        if let Err(error) = store.put(&entry, &value) {
            return Err(taken_back(store, &entry, self.unanswered(&book, error)));
        }
        let printed = match guard {
            Guard::Guarded => self.printed(&book, &add.handle, &value).map(Some),
            Guard::TooShort => Ok(None),
        };
        let mut printed = match printed {
            Ok(printed) => printed,
            Err(error) => return Err(taken_back(store, &entry, error)),
        };
        let record = Record {
            handle: add.handle,
            backend: kind,
            mark,
            node: self.node,
            delivery,
            scope: add.scope,
            guard,
            seen: printed.is_some(),
            stored: self.clock.now(),
            rotated: None,
        };
        let mut written = self.write_added(&record, printed.as_ref());
        if matches!(written, Err(VaultError::Matcher(ANOTHER_KEY)))
            && let Some(lost) = printed.take()
        {
            written = self
                .again(&book, &record.handle, &value, &lost)
                .and_then(|again| {
                    let written = self.write_added(&record, Some(&again));
                    printed = Some(again);
                    written
                });
        }
        drop(value);
        match written {
            Ok(()) => match self.replaced(printed.as_ref()) {
                Ok(()) => Ok(Added { record }),
                Err(kept) => Err(self.back_for(Change::Added(record), kept)),
            },
            Err(VaultError::Unread { why, .. }) => Err(VaultError::Unread {
                why,
                entries: vec![entry.text()],
            }),
            Err(error) => Err(taken_back(
                store,
                &entry,
                self.unmade(printed.as_ref(), error),
            )),
        }
    }

    /// The checks of an add that ask nothing of a vault, in the order of [`Vault::add`]: the scope
    /// fits, and the value is not empty, no larger than any store keeps, long enough to be guarded
    /// for a delivery other than `brokered`, and UTF-8 with no NUL where it is carried. The guard
    /// and the delivery that the add takes, or why it is refused. A command asks them before it
    /// makes a vault for its add, so that an add that they refuse leaves no vault behind.
    pub fn fits(add: &Add, value: &Secret) -> Result<(Guard, Delivery), VaultError> {
        if !add.scope.fits() {
            return Err(VaultError::Scope);
        }
        if value.is_empty() {
            return Err(VaultError::Value("the value is empty"));
        }
        if value.len() > MOST {
            return Err(VaultError::Value(
                "the value is larger than any store keeps",
            ));
        }
        let (guard, delivery) = if value.len() < SHORTEST {
            match add.delivery {
                None | Some(Delivery::Brokered) => (Guard::TooShort, Delivery::Brokered),
                Some(_) => return Err(VaultError::TooShort),
            }
        } else {
            (
                Guard::Guarded,
                add.delivery.unwrap_or(Delivery::Environment),
            )
        };
        if delivery != Delivery::Brokered {
            carried(value)?;
        }
        Ok((guard, delivery))
    }

    /// Writes the prints of an add and its record, under the lock: refused where another command
    /// added the handle since ([`VaultError::Raced`]), and where `known.json` holds prints under
    /// another key than `printed` ([`ANOTHER_KEY`]).
    fn write_added(&self, record: &Record, printed: Option<&Taken>) -> Result<(), VaultError> {
        let lock = self.folder.lock()?;
        let mut book = self.book()?;
        if book.get(&record.handle).is_some() {
            return Err(VaultError::Raced(record.handle.clone()));
        }
        if let Some(printed) = printed {
            let mut known = self.known_under(printed.key, printed.read)?;
            known.put(&record.handle, printed.prints.clone());
            self.write_known(&known, &lock)?;
        }
        let before = book.clone();
        book.put(record.clone());
        self.write_book(&book, &before, &lock)
    }

    /// The matcher of the prints of the folder as they are now ([`crate::matcher`]), for the
    /// sanitizer. It fails closed, and never gives [`Matcher::empty`] in place of a matcher that
    /// it could not make: it says [`VaultError::Matcher`] where a guarded value of this node is
    /// unseen or has no prints, where the key of the matcher is missing, and where the prints were
    /// taken under another key than the store holds. A vault that holds no print and no guarded
    /// value of this node gives the empty matcher, and reads no key. The store of the key is asked
    /// as the vault was opened, and the daemon's never asks.
    pub fn matcher(&self) -> Result<Matcher, VaultError> {
        let book = self.book()?;
        let known = self.known()?;
        let unprinted = book.records().iter().any(|record| {
            record.node == self.node
                && record.guard == Guard::Guarded
                && !(record.seen && known.sees(&record.handle))
        });
        if unprinted {
            return Err(VaultError::Matcher(UNPRINTED));
        }
        if known.prints().is_empty() {
            return Ok(Matcher::empty());
        }
        let key = self.match_key(&book, Some(&known), false)?.key;
        if known.key() != Some(key.id()) {
            return Err(VaultError::Matcher(ANOTHER_KEY));
        }
        Ok(Matcher::of(key, known))
    }

    /// Reads the value of every guarded handle of this node once, with the asking of the stores as
    /// the vault was opened, takes its prints again, and says of each what it found: the command
    /// that opens a matcher that failed closed, and on macOS after an update, where the person
    /// gives the new build the yes of each entry.
    ///
    /// Where the key of the matcher that `known.json` records is missing, or its entry holds
    /// another key, it makes a new one in a fresh entry, and where the key is new, or the prints
    /// were taken under another key or do not read, it takes every print anew: a handle
    /// whose value does not read is then unseen and keeps no print, and the matcher stays closed
    /// until a later check reads it. Under a key that stays, a handle whose value does not read
    /// keeps the prints that it had.
    ///
    /// Where no store of the system answers, a key that is not in the encrypted file may be in that
    /// store: it is out of reach and not missing while the book names a guarded value of this node
    /// in the store, or while the vault keeps a print, also one of a removed handle. The check then
    /// says [`VaultError::Away`], makes no key and writes nothing. Where the person says that the
    /// node has no store ([`BackendError::NoStore`]), the key is lost once no such value is left,
    /// and the check, alone of all commands, makes another.
    ///
    /// The values are read and the key is made outside the lock, which is then taken to write the
    /// prints and the records; where another command changed the prints in the meantime, or
    /// the guarded records of this node are not those that the check read, as after a rotation,
    /// which switches one to another entry, or an add, whose prints a new key would drop, nothing
    /// is written, and the check says [`VaultError::Busy`]; a key that it made is then removed
    /// again, as no other writer names it (decision T171).
    ///
    /// A key that the store said is missing may be there all the same, where the store answered
    /// wrongly once. So the entry of a key that a new one replaced is removed once `known.json`
    /// records the new one, and where the store does not remove it the check, which stands, says
    /// [`VaultError::KeyStays`] with its name and with what the check found.
    pub fn check(&self) -> Result<Vec<Checked>, VaultError> {
        let book = self.book()?;
        let before = self.known_if_read()?;
        let Keyed { key, made } = match self.match_key(&book, before.as_ref(), false) {
            Err(VaultError::Matcher(MISSING_KEY | ANOTHER_KEY)) => {
                self.match_key(&book, None, true)?
            }
            // The person says that the store is gone, and no value is left in it whose prints the
            // key would still take.
            Err(VaultError::Away {
                why: BackendError::NoStore(_),
                ..
            }) if !self.guards_in_the_store(&book) => self.match_key(&book, None, true)?,
            key => key?,
        };
        let id = key.id();
        let mut checked = Vec::new();
        let mut taken = Vec::new();
        for record in book
            .records()
            .iter()
            .filter(|record| record.node == self.node && record.guard == Guard::Guarded)
        {
            let read = self.read(record).and_then(|value| {
                value
                    .expose(|bytes| Known::prints_of(&key, &record.handle, bytes))
                    .map_err(|_| VaultError::TooShort)
            });
            checked.push(Checked {
                handle: record.handle.clone(),
                read: read.map(|prints| taken.push((record.handle.clone(), prints))),
            });
        }
        drop(key);
        let prepared = self
            .folder
            .lock()
            .map_err(VaultError::from)
            .and_then(|lock| {
                let now = self.known_if_read()?;
                if now != before {
                    return Err(VaultError::Busy);
                }
                // A record that another command switched to a new entry since the book was read, as a
                // rotation from another opening does, or added since, holds a value that the check did
                // not read: its prints would be those of the value before alone, or none under a new
                // key.
                let current = self.book()?;
                if !self.guarded(&book).eq(self.guarded(&current)) {
                    return Err(VaultError::Busy);
                }
                let mut known = match now {
                    Some(known) if known.key() == Some(id) => known,
                    _ => Known::under(id),
                };
                for (handle, prints) in taken {
                    known.put(&handle, prints);
                }
                Ok((lock, known, current))
            });
        let (lock, known, mut current) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                let made = made.map(|entry| Taken {
                    key: id,
                    prints: Vec::new(),
                    read: None,
                    made: Some(entry),
                });
                return Err(self.unmade(made.as_ref(), error));
            }
        };
        self.write_known(&known, &lock)?;
        let written = current.clone();
        for record in current.records().to_vec() {
            if record.node == self.node && record.guard == Guard::Guarded {
                let seen = known.sees(&record.handle);
                current.put(Record { seen, ..record });
            }
        }
        self.write_book(&current, &written, &lock)?;
        drop(lock);
        if let Some(read) = before
            .as_ref()
            .and_then(Known::key)
            .filter(|key| *key != id)
        {
            let replaced = KeyId::of_bytes(read);
            if let Err((entry, removal)) =
                self.backends
                    .forget_replaced_key(&self.id, replaced, made.is_some())
            {
                return Err(VaultError::KeyStays {
                    checked,
                    entry,
                    removal,
                });
            }
        }
        Ok(checked)
    }

    /// The values of the environment of a session that starts: each handle of `asked` whose scope
    /// lets `of` use it, with `secret.used` for each and `secret.denied` for each refused. The
    /// session gets its values only through [`Delivered::after`], once every event is written. A
    /// handle whose delivery is not `environment` fails the whole call, and so does a value that
    /// is too short, not UTF-8 or holds a NUL: no value is given and no event is made.
    pub fn environment(
        &self,
        of: &UseOf,
        asked: &[Ask],
    ) -> Result<Delivered<Environment>, VaultError> {
        for (at, ask) in asked.iter().enumerate() {
            if asked[..at]
                .iter()
                .any(|before| before.variable == ask.variable)
            {
                return Err(VaultError::Twice(ask.variable.clone()));
            }
        }
        let book = self.book()?;
        let mut values = Vec::new();
        let mut refused = Vec::new();
        let mut events = Vec::new();
        for ask in asked {
            match self.decide(&book, &ask.handle, of, Delivery::Environment)? {
                Err(reason) => {
                    events.push(self.denied(of, &ask.handle, reason.clone())?);
                    refused.push((ask.handle.clone(), reason));
                }
                Ok(record) => {
                    events.push(self.used(of, &ask.handle, Delivery::Environment)?);
                    let value = self.read(record)?;
                    if value.len() < SHORTEST {
                        return Err(VaultError::TooShort);
                    }
                    carried(&value)?;
                    values.push((ask.variable.clone(), value));
                }
            }
        }
        Ok(Delivered::new(
            Some(Environment::new(values, refused)),
            events,
        ))
    }

    /// The value of a handle whose delivery is `brokered`, for a connection that Hive opens
    /// itself, with `secret.used`, or nothing with `secret.denied`. The use names who asked, the
    /// person whose settings name the handle.
    pub fn hold(&self, of: &UseOf, handle: &Handle) -> Result<Delivered<Secret>, VaultError> {
        let book = self.book()?;
        match self.decide(&book, handle, of, Delivery::Brokered)? {
            Err(reason) => Ok(Delivered::new(None, vec![self.denied(of, handle, reason)?])),
            Ok(record) => {
                let used = self.used(of, handle, Delivery::Brokered)?;
                let value = self.read(record)?;
                Ok(Delivered::new(Some(value), vec![used]))
            }
        }
    }

    /// A grant to the helper for a session that starts, for the handles of `helper` whose scope
    /// lets `of` use them, with `secret.denied` for each refused. A grant names no handle that was
    /// refused, and none is made where every handle was. It reads no value: each use is admitted
    /// on its own ([`Vault::admit`]). A handle whose delivery is not `helper` fails the call.
    pub fn grant(
        &self,
        of: &UseOf,
        helper: &[Handle],
    ) -> Result<Delivered<(GrantId, GrantToken)>, VaultError> {
        let book = self.book()?;
        let mut handles = Vec::new();
        let mut events = Vec::new();
        for handle in helper {
            match self.decide(&book, handle, of, Delivery::Helper)? {
                Err(reason) => events.push(self.denied(of, handle, reason)?),
                Ok(_) => handles.push(handle.clone()),
            }
        }
        if handles.is_empty() {
            return Ok(Delivered::new(None, events));
        }
        let token = GrantToken::made(self.keys.as_ref())?;
        let id = GrantId::of(&token);
        let grant = Grant {
            id: id.clone(),
            token_tag: token.tag(),
            of: of.clone(),
            handles,
            revoked: false,
        };
        self.files.folder(&self.folder.grants())?;
        held(&self.folder.grants())?;
        self.files.write(&self.grant_file(&id), &grant.to_text())?;
        Ok(Delivered::new(Some((id, token)), events))
    }

    /// Ends a grant: the daemon admits no use under it from then on, and notes each as denied. The
    /// file is kept until the daemon starts again, so that a late use of the session is noted
    /// with its tree. A grant that is gone already is no error. Where the revoked grant cannot be
    /// written, its file is removed before the error is given, so that the grant admits no use.
    /// Where the remove fails as well, the error is the remove's and the grant still admits, until
    /// the daemon starts again and removes every grant ([`Vault::revoke_all`]), which the part of
    /// the vault in the daemon does at its start. Nothing outside the vault calls this yet: the
    /// caller is the end of a session that the daemon launched, which says the error and ends the
    /// session whose grant it could not revoke, and comes with that launch.
    pub fn revoke(&self, grant: &GrantId) -> Result<(), VaultError> {
        let path = self.grant_file(grant);
        let bytes = match self.files.read(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            bytes => bytes?,
        };
        let Some(mut kept) = Grant::from_text(&bytes) else {
            return self.files.remove(&path).map_err(VaultError::from);
        };
        kept.revoked = true;
        match self.files.write(&path, &kept.to_text()) {
            Ok(()) => Ok(()),
            Err(error) => {
                self.files.remove(&path)?;
                Err(error.into())
            }
        }
    }

    /// Ends every grant and removes its file: at the start of the daemon, since no session of an
    /// earlier daemon is launched by this one. A write of a grant that was cut off left a file
    /// beside it, which goes as well. Any other file of the folder stays, whoever put it there.
    /// Where a link stands in the place of the folder, nothing is listed or removed behind it, on
    /// any system, and the call fails ([`VaultError::Folder`]), as a grant behind it may still
    /// admit.
    pub fn revoke_all(&self) -> Result<(), VaultError> {
        let grants = self.folder.grants();
        let stands = match std::fs::symlink_metadata(&grants) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            metadata => metadata?.is_dir(),
        };
        if !stands {
            return Err(VaultError::Folder(
                "a link or a file stands in the place of the folder of the grants",
            ));
        }
        for path in self.files.list(&grants)? {
            if is_of_a_grant(&path) {
                self.files.remove(&path)?;
            }
        }
        Ok(())
    }

    /// The daemon's side of a use through the helper: the grant of `token` is found by its tag, is
    /// not revoked, names `handle`, and the scope of the handle still lets the use of the grant
    /// through. Gives `secret.used` with the delivery `helper`, the tree of the grant and no actor,
    /// or `secret.denied` with its reason: `unknown` for a handle that the vault of this node does
    /// not hold, asked by a live grant, before whether the grant names it, since a session that
    /// asks for a handle that does not exist is a probe worth noting; `grant_revoked` for a
    /// revoked grant, and `grant_unnamed` for one that does not name the handle. A revoked grant
    /// that asks for a handle that the vault does not hold gives no event, as no live grant asked.
    /// Reads no value. The grant is the one
    /// file named by the tag of the token, as its [`GrantId`] is, so no other file of the folder is
    /// read, and a grant that is written or revoked beside it changes nothing. A token of no grant
    /// is [`VaultError::Grant`], with no event, since no use can be named.
    pub fn admit(&self, token: &GrantToken, handle: &Handle) -> Result<Delivered<()>, VaultError> {
        let id = GrantId::of(token);
        let bytes = match self.files.read(&self.grant_file(&id)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(VaultError::Grant);
            }
            bytes => bytes?,
        };
        let grant = Grant::from_text(&bytes)
            .filter(|grant| grant.id == id && same_tag(&grant.token_tag, &token.tag()))
            .ok_or(VaultError::Grant)?;
        let of = &grant.of;
        let book = self.book()?;
        let held = book
            .get(handle)
            .is_some_and(|record| record.node == self.node);
        let refused = if !held && grant.revoked {
            return Ok(Delivered::new(None, Vec::new()));
        } else if !held {
            Some(DenyReason::Unknown {})
        } else if grant.revoked {
            Some(DenyReason::GrantRevoked {})
        } else if grant.handles.contains(handle) {
            None
        } else {
            Some(DenyReason::GrantUnnamed {})
        };
        if let Some(reason) = refused {
            let denied = self.denied(of, handle, reason)?;
            return Ok(Delivered::new(None, vec![denied]));
        }
        match self.decide(&book, handle, of, Delivery::Helper)? {
            Err(reason) => Ok(Delivered::new(None, vec![self.denied(of, handle, reason)?])),
            Ok(_) => Ok(Delivered::new(
                Some(()),
                vec![self.used(of, handle, Delivery::Helper)?],
            )),
        }
    }

    /// The helper's side: the value of `handle`, read from its store, once the daemon admitted the
    /// use. The handle is one of this node whose delivery is `helper`, and its value is long
    /// enough to be guarded.
    pub fn helper(&self, handle: &Handle) -> Result<Secret, VaultError> {
        let book = self.book()?;
        let record = book
            .get(handle)
            .filter(|record| record.node == self.node)
            .ok_or_else(|| VaultError::Unknown(handle.clone()))?;
        if record.delivery != Delivery::Helper {
            return Err(VaultError::Delivery(record.delivery));
        }
        let value = self.read(record)?;
        if value.len() < SHORTEST {
            return Err(VaultError::TooShort);
        }
        Ok(value)
    }

    /// Whether `of` may use `handle` by `delivery`: its record, or the reason of the refusal. A
    /// handle that the vault does not hold is refused as `unknown`, and one whose delivery is
    /// another fails the call.
    fn decide<'a>(
        &self,
        book: &'a Book,
        handle: &Handle,
        of: &UseOf,
        delivery: Delivery,
    ) -> Result<Result<&'a Record, DenyReason>, VaultError> {
        let Some(record) = book.get(handle) else {
            return Ok(Err(DenyReason::Unknown {}));
        };
        if record.delivery != delivery {
            return Err(VaultError::Delivery(record.delivery));
        }
        Ok(allows(handle, &record.node, &record.scope, of).map(|()| record))
    }

    /// The value of a record, from its store.
    fn read(&self, record: &Record) -> Result<Secret, VaultError> {
        let entry = EntryName::new(&self.id, &record.handle, &record.mark);
        Ok(self.backends.of(record.backend)?.get(&entry)?)
    }

    /// `secret.used` of `handle` for `of`.
    fn used(&self, of: &UseOf, handle: &Handle, delivery: Delivery) -> Result<Event, VaultError> {
        self.event(
            of,
            Data::from(Used {
                handle: handle.clone(),
                delivery,
                answered: None,
            }),
        )
    }

    /// `secret.denied` of `handle` for `of`.
    fn denied(&self, of: &UseOf, handle: &Handle, reason: DenyReason) -> Result<Event, VaultError> {
        self.event(
            of,
            Data::from(Denied {
                handle: handle.clone(),
                reason,
            }),
        )
    }

    /// An event of a use on this node: the tree of the use and who asked.
    fn event(&self, of: &UseOf, data: Data) -> Result<Event, VaultError> {
        let id = draw(self.clock.as_ref(), self.entropy.as_ref())?.id(EventId::new);
        Event::new(EventFields {
            id,
            at: self.clock.now(),
            node: self.node,
            source: Source::Hive,
            run: of.tree.run,
            agent: of.tree.agent,
            session: of.tree.session,
            turn: None,
            actor: of.actor.clone(),
            data,
        })
        .map_err(VaultError::Event)
    }

    /// The book as its file holds it now: empty where there is no file.
    fn book(&self) -> Result<Book, VaultError> {
        self.book_of(self.files.read(&self.folder.book()))
    }

    /// The book that the reading `read` of its file gave.
    fn book_of(&self, read: io::Result<Vec<u8>>) -> Result<Book, VaultError> {
        match read {
            Ok(bytes) => Ok(Book::from_text(&bytes, &self.id)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Book::default()),
            Err(error) => Err(error.into()),
        }
    }

    /// Writes the book, under the lock that `_lock` shows is held, in place of `before`, which the
    /// caller read under that lock. A write may fail once the file is
    /// on its place ([`Files::write`]), and an entry that is then removed as one that no record
    /// names may be the one in use. So after a write that failed the book is read once more, and
    /// what stands there decides: the write is done where it is the new book, and is the error where
    /// the one before. Where it does not read, or is neither, as half a file, the answer is
    /// [`VaultError::Unread`], and the caller removes nothing.
    fn write_book(&self, book: &Book, before: &Book, _lock: &VaultLock) -> Result<(), VaultError> {
        let (path, text) = (self.folder.book(), book.to_text(&self.id));
        let Err(error) = self.files.write(&path, &text) else {
            return Ok(());
        };
        let there = self.files.read(&path);
        if there.as_ref().is_ok_and(|there| *there == text) {
            return Ok(());
        }
        match self.book_of(there) {
            Ok(there) if there == *before => Err(error.into()),
            _ => Err(VaultError::Unread {
                why: error.to_string(),
                entries: Vec::new(),
            }),
        }
    }

    /// The prints as `known.json` holds them now: none where there is no file. A file that does not
    /// read is [`VaultError::Matcher`], and never taken for no prints.
    fn known(&self) -> Result<Known, VaultError> {
        match self.files.read(&self.folder.known()) {
            Ok(bytes) => Known::from_text(&bytes).ok_or(VaultError::Matcher(UNREAD)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Known::default()),
            Err(error) => Err(error.into()),
        }
    }

    /// [`Vault::known`], or `None` where the file does not read, for the check that writes it anew.
    fn known_if_read(&self) -> Result<Option<Known>, VaultError> {
        match self.known() {
            Ok(known) => Ok(Some(known)),
            Err(VaultError::Matcher(UNREAD)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// The prints that new prints taken under the key whose id is `key` join: those of the file
    /// where they were taken under the same key, and none where the file holds none and still
    /// records `read`, the key that the writer read before it took its prints. So the file takes
    /// a new key only over the record that the writer read, and the first writer to record a key
    /// wins, also where it recorded no print, as a check of a vault with nothing to print does
    /// (decision T171). Otherwise the answer is [`ANOTHER_KEY`], and the writer takes its prints
    /// again under the key recorded.
    fn known_under(&self, key: [u8; 16], read: Option<[u8; 16]>) -> Result<Known, VaultError> {
        let known = self.known()?;
        if known.key() == Some(key) {
            Ok(known)
        } else if known.prints().is_empty() && known.key() == read {
            Ok(Known::under(key))
        } else {
            Err(VaultError::Matcher(ANOTHER_KEY))
        }
    }

    /// Writes the prints, under the lock that `_lock` shows is held.
    fn write_known(&self, known: &Known, _lock: &VaultLock) -> Result<(), VaultError> {
        Ok(self.files.write(&self.folder.known(), &known.to_text())?)
    }

    /// The prints of `value`, the guarded value of `handle`, the id of the key they were taken
    /// under, and the entry of that key where this call made it. The key is the one that
    /// `known.json` records, read as a value is, outside the lock, and made where neither the
    /// prints of the vault nor `book` hold a print of this node yet.
    fn printed(&self, book: &Book, handle: &Handle, value: &Secret) -> Result<Taken, VaultError> {
        let known = self.known()?;
        let fresh = known.prints().is_empty()
            && !book
                .records()
                .iter()
                .any(|record| record.node == self.node && record.seen);
        let Keyed { key, made } = self.match_key(book, Some(&known), fresh)?;
        let prints = value
            .expose(|bytes| Known::prints_of(&key, handle, bytes))
            .map_err(|_| VaultError::TooShort)?;
        Ok(Taken {
            key: key.id(),
            prints,
            read: known.key(),
            made,
        })
    }

    /// Another writer recorded its key of the matcher in `known.json` before this one, whose
    /// prints `lost` are under another key: where this call made that key, it removes it, as no
    /// other writer names it and no print that the vault keeps is under it, and it takes the
    /// prints of `value` again under the key recorded (decision T171).
    pub(crate) fn again(
        &self,
        book: &Book,
        handle: &Handle,
        value: &Secret,
        lost: &Taken,
    ) -> Result<Taken, VaultError> {
        if let Err(kept) = self.forget(Some(lost)) {
            return Err(kept.beside(VaultError::Matcher(ANOTHER_KEY)));
        }
        self.printed(book, handle, value)
    }

    /// `error`, once the key of the matcher that this call made for `printed` is removed where
    /// `known.json` does not record it: no other writer names it, and no print that the vault
    /// keeps is under it (decision T171). Where the store does not remove it, the answer is
    /// [`VaultError::Left`] with its entry, and where `known.json` does not read, so that it may
    /// record the key, [`VaultError::KeyUnread`].
    pub(crate) fn unmade(&self, printed: Option<&Taken>, error: VaultError) -> VaultError {
        match self.forget(printed) {
            Ok(()) => error,
            Err(kept) => kept.beside(error),
        }
    }

    /// Removes the key of the matcher that the call that took `printed` made, where
    /// `known.json` does not record it. Where the store does not remove it, or the file does not
    /// read, the answer is what stays.
    fn forget(&self, printed: Option<&Taken>) -> Result<(), Kept> {
        let Some(entry) = printed.and_then(|printed| printed.made.as_ref()) else {
            return Ok(());
        };
        let Ok(known) = self.known() else {
            return Err(Kept::Unread(entry.text()));
        };
        if known
            .key()
            .is_some_and(|key| Some(KeyId::of_bytes(key)) == entry.key_id())
        {
            return Ok(());
        }
        self.backends
            .forget_matcher_key(entry)
            .map_err(|removal| Kept::Stays(entry.text(), removal))
    }

    /// Removes the entry of the key of the matcher that `known.json` recorded before the call that
    /// took `printed` made another and recorded it. The store said that it holds no such entry, and
    /// a store that said so wrongly would keep it for good, as nothing names it any more. Where the
    /// store does not remove it, the answer is its entry and why.
    pub(crate) fn replaced(&self, printed: Option<&Taken>) -> Result<(), (String, BackendError)> {
        match printed {
            Some(Taken {
                key,
                read: Some(read),
                made: Some(_),
                ..
            }) if read != key => {
                self.backends
                    .forget_replaced_key(&self.id, KeyId::of_bytes(*read), true)
            }
            _ => Ok(()),
        }
    }

    /// The error of an add or a rotation, `change`, that is taken back since the store did not
    /// remove `kept`, the entry of a key of the matcher that its own replaced
    /// ([`Vault::replaced`]). Where the undo did not switch the book back, the change stands, and
    /// the answer is [`VaultError::Stands`], which names the entry of the value before a rotation
    /// as well: nothing else names it.
    pub(crate) fn back_for(&self, change: Change, kept: (String, BackendError)) -> VaultError {
        let (entry, removal) = kept;
        let before = match &change {
            Change::Rotated { before, .. } => {
                Some(EntryName::new(&self.id, &before.handle, &before.mark).text())
            }
            Change::Added(_) | Change::Scoped { .. } | Change::Removed(_) => None,
        };
        let error = match self.undo(change) {
            Ok(()) => VaultError::Backend(removal.clone()),
            // The book was switched back, or holds what another command left in it, or does not
            // tell whether it was switched back, which the error says.
            Err(
                error @ (VaultError::Overtaken(_)
                | VaultError::Unread { .. }
                | VaultError::Left { .. }
                | VaultError::Stays { .. }),
            ) => error,
            Err(error) => {
                return VaultError::Stands {
                    error: Box::new(error),
                    before,
                    entry,
                    removal,
                };
            }
        };
        VaultError::Left {
            error: Box::new(error),
            entry,
            removal,
        }
    }

    /// The key of the matcher from its store ([`Backends::matcher_key`]): the one that `known`,
    /// the prints as `known.json` holds them, records, and made in a fresh entry where `make`
    /// says so and none is found. A key that is missing is [`VaultError::Matcher`] with
    /// [`MISSING_KEY`], and a key that is not the one recorded, in the entry of its id or in the
    /// entry without an id, is [`VaultError::Matcher`] with [`ANOTHER_KEY`]. Where the key may be in
    /// a store that does not answer ([`Vault::out_of_reach`]), neither is said and none is made:
    /// the answer is [`VaultError::Away`], as it is where the store opened and stops answering at
    /// the read.
    fn match_key(
        &self,
        book: &Book,
        known: Option<&Known>,
        make: bool,
    ) -> Result<Keyed, VaultError> {
        let recorded = known.and_then(Known::key);
        let away = self.out_of_reach(book, known);
        let not_there = |words| away.clone().unwrap_or(VaultError::Matcher(words));
        let MatcherKey { key, entry, made } = match self.backends.matcher_key(
            &self.id,
            recorded.map(KeyId::of_bytes),
            self.keys.as_ref(),
            make && away.is_none(),
        ) {
            Err(BackendError::Missing) => return Err(not_there(MISSING_KEY)),
            key => key.map_err(|error| self.unanswered(book, error))?,
        };
        let mut bytes = key
            .expose(|bytes| <[u8; MATCHER_KEY]>::try_from(bytes))
            .map_err(|_| VaultError::Matcher(MISSING_KEY))?;
        let key = MatchKey::from_bytes(bytes);
        // The array is copied into the key, so this copy is the caller's to wipe.
        bytes.zeroize();
        if !made && recorded.is_some_and(|recorded| recorded != key.id()) {
            return Err(not_there(ANOTHER_KEY));
        }
        Ok(Keyed {
            key,
            made: made.then_some(entry),
        })
    }

    /// The answer of a command that does not find the key of the matcher in the encrypted file,
    /// where a store of the system that does not answer may hold it: while `book` names a guarded
    /// value of this node in that store, and while `known` holds a print, as the key it was taken
    /// under was made before. None where a store answers or refuses, whose own answer then stands.
    ///
    /// A check that made a key in the encrypted file in place of one that the store holds would
    /// drop the prints of every value that it cannot read here, and those of a removed handle,
    /// which stay for a session that may still hold the value ([`Vault::finish`]). Where the person
    /// says that the node has no store, the check is the command that gives those prints up
    /// ([`Vault::check`]), and every other command says so.
    fn out_of_reach(&self, book: &Book, known: Option<&Known>) -> Option<VaultError> {
        let why = match &self.backends.system {
            Err(why) if why.leaves_the_file() => why,
            _ => return None,
        };
        let prints = known.is_some_and(|known| !known.prints().is_empty());
        (prints || self.guards_in_the_store(book)).then(|| self.unanswered(book, why.clone()))
    }

    /// The handles of the guarded values that `book` names on this node, each with the mark of its
    /// entry, in the order of the book.
    fn guarded<'b>(&self, book: &'b Book) -> impl Iterator<Item = (&'b Handle, &'b Mark)> {
        let node = self.node;
        book.records()
            .iter()
            .filter(move |record| record.node == node && record.guard == Guard::Guarded)
            .map(|record| (&record.handle, &record.mark))
    }

    /// Whether `book` names a guarded value of this node in the store of the system, whose prints
    /// only a read of that store takes again.
    fn guards_in_the_store(&self, book: &Book) -> bool {
        book.records().iter().any(|record| {
            record.node == self.node
                && record.backend == BackendKind::System
                && record.guard == Guard::Guarded
        })
    }

    /// `error`, the answer of the store of the system to a command, as the vault gives it: where no
    /// store answers, at the opening or at the call, [`VaultError::Away`] with every handle of this
    /// node whose value `book` names in that store, so that the person sees all that is out of
    /// reach with it, and what to remove where it is gone for good.
    pub(crate) fn unanswered(&self, book: &Book, error: BackendError) -> VaultError {
        if !error.leaves_the_file() {
            return error.into();
        }
        let kept = book
            .records()
            .iter()
            .filter(|record| record.node == self.node && record.backend == BackendKind::System)
            .map(|record| record.handle.clone())
            .collect();
        VaultError::Away { why: error, kept }
    }

    /// The file of a grant.
    fn grant_file(&self, id: &GrantId) -> PathBuf {
        self.folder.grants().join(format!("{}.json", id.as_str()))
    }
}

/// Whether the file at `path` bears the name of the file of a grant, `<id>.json`, or the one that a
/// write of it takes beside it, `<id>.json.<process>-<count>.new`.
fn is_of_a_grant(path: &std::path::Path) -> bool {
    let number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let Some((id, rest)) = path
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.split_once(".json"))
    else {
        return false;
    };
    let written = rest
        .strip_prefix('.')
        .and_then(|rest| rest.strip_suffix(".new"))
        .and_then(|write| write.split_once('-'));
    GrantId::try_from(id.to_owned()).is_ok()
        && (rest.is_empty()
            || written.is_some_and(|(process, count)| number(process) && number(count)))
}

/// Whether the folder at `path` is held by the user alone: on Unix, one that the user owns and
/// that neither the group nor others may change, by [`crate::folder::refused_folder`]. A folder
/// that is missing is no error, as it is made with that mode. On Windows the folder keeps the
/// rights of the user's profile, and nothing is checked.
fn held(path: &std::path::Path) -> Result<(), VaultError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let metadata = match std::fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            metadata => metadata?,
        };
        if !metadata.is_dir() {
            return Err(VaultError::Folder("a folder of the vault is no folder"));
        }
        let user = crate::folder::user();
        if let Some(why) = crate::folder::refused_folder(metadata.mode(), metadata.uid(), user) {
            return Err(VaultError::Folder(why));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// The folders of the vault in `folder` held as [`held`] and [`held_below`] hold them.
fn held_all(folder: &Folder) -> Result<(), VaultError> {
    held(folder.root())?;
    held(&folder.grants())?;
    held_below(&folder.files())
}

/// [`held`] for the folder at `path` and for every folder under it, on Unix; nothing elsewhere. An
/// entry under it that is a link is refused, a link to a file as well as one to a folder: the reads
/// of the vault would follow a link that is not the last part of a path, into a folder that is not
/// checked.
fn held_below(path: &std::path::Path) -> Result<(), VaultError> {
    held(path)?;
    #[cfg(unix)]
    {
        let entries = match std::fs::read_dir(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(VaultError::Folder("a folder of the vault holds a link"));
            }
            if kind.is_dir() {
                held_below(&entry.path())?;
            }
        }
    }
    Ok(())
}

/// The error of an add or a change that did not finish once its store was asked to write
/// `entry`: `error` where the store removed the entry again, and [`VaultError::Left`] with its
/// name where it did not.
pub(crate) fn taken_back(store: &dyn Backend, entry: &EntryName, error: VaultError) -> VaultError {
    match store.remove(entry) {
        Ok(()) => error,
        Err(removal) => VaultError::Left {
            error: Box::new(error),
            entry: entry.text(),
            removal,
        },
    }
}

/// Whether the environment and the helper can carry `value`: UTF-8 with no NUL.
fn carried(value: &Secret) -> Result<(), VaultError> {
    value.expose(|bytes| match core::str::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => Ok(()),
        _ => Err(VaultError::Value(
            "the value is not UTF-8 or holds a NUL, which the environment cannot carry",
        )),
    })
}

/// Makes the id of a new vault and writes it in `vault.json` of `folder`.
fn written_id(opening: &Opening, folder: &Folder) -> Result<VaultId, VaultError> {
    let id = VaultId::made(opening.keys.as_ref())?;
    let text = IdText {
        version: 1,
        vault: id.clone(),
    };
    let mut bytes = serde_json::to_vec_pretty(&text).expect("an id is always written");
    bytes.push(b'\n');
    opening.files.write(&folder.id_file(), &bytes)?;
    Ok(id)
}

/// The id of the vault from `vault.json`, or `None` where there is no file.
fn read_id(files: &dyn Files, folder: &Folder) -> Result<Option<VaultId>, VaultError> {
    match files.read(&folder.id_file()) {
        Ok(bytes) => {
            let text: IdText =
                serde_json::from_slice(&bytes).map_err(|_| VaultError::Book(BookError::NotRead))?;
            if text.version != 1 {
                return Err(VaultError::Book(BookError::Newer));
            }
            Ok(Some(text.vault))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}
