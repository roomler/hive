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

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::secret::{Delivery, Denied, DenyReason, Guard, Used};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source};
use hive_core::handle::{Handle, Scope};
use hive_core::id::NodeId;
use serde::{Deserialize, Serialize};

use crate::backends::file::FileStore;
use crate::backends::{Backend, BackendError, BackendKind, Backends, MOST, Secret};
use crate::deliver::{
    Ask, Delivered, Environment, Grant, GrantId, GrantToken, SHORTEST, VariableName, same_tag,
};
use crate::folder::{Files, Folder, Keys, LockError, VaultLock};
use crate::handles::{Book, BookError, EntryName, Mark, Record, VaultId};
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
    /// An add did not finish, and the store did not remove the entry that it had stored the value
    /// in. No record names that entry, so no delivery reads it, but the value stays there until the
    /// person removes the entry with the store's own tool.
    Left {
        /// Why the add did not finish.
        error: Box<VaultError>,
        /// The name of the entry left, which holds nothing of the value.
        entry: String,
        /// Why the store did not remove it.
        removal: BackendError,
    },
    /// A change finished, or was taken back, and the store did not remove the entry that no
    /// record names any more ([`Vault::done`], [`Vault::undo`]). No delivery reads it, but the
    /// value stays there until the person removes the entry with the store's own tool.
    Stays {
        /// The name of the entry that stays, which holds nothing of the value.
        entry: String,
        /// Why the store did not remove it.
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
    /// A folder of the vault is another user's, or another user may change it.
    Folder(&'static str),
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
    /// reads no value. On Unix a folder of the vault, its folder of grants, or its folder of
    /// encrypted files or any folder under it, that another user owns or that another may change
    /// is refused ([`VaultError::Folder`]): such a user could remove a file, put back an older one,
    /// as a grant from before its revoke, or move the encrypted file of one handle onto the name of
    /// another, whose scope would then give the first value. Checking the folders of the files once
    /// at the opening is enough: only their owner adds a folder under a folder that holds, and the
    /// vault makes each for its user alone.
    pub fn open(opening: Opening) -> Result<Self, VaultError> {
        let folder = Folder::at(opening.folder);
        opening.files.folder(folder.root())?;
        held(folder.root())?;
        held(&folder.grants())?;
        held_below(&folder.files())?;
        let id = match read_id(opening.files.as_ref(), &folder)? {
            Some(id) => id,
            None => {
                let _lock = folder.lock()?;
                match read_id(opening.files.as_ref(), &folder)? {
                    Some(id) => id,
                    None => {
                        let id = VaultId::made(opening.keys.as_ref())?;
                        let text = IdText {
                            version: 1,
                            vault: id.clone(),
                        };
                        let mut bytes =
                            serde_json::to_vec_pretty(&text).expect("an id is always written");
                        bytes.push(b'\n');
                        opening.files.write(&folder.id_file(), &bytes)?;
                        id
                    }
                }
            }
        };
        let file = FileStore::new(folder.clone(), Arc::clone(&opening.files));
        Ok(Self {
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
        })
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

    /// Stores the value of a new handle in its backend, and then its record. A value too short to
    /// be guarded is stored with the delivery `brokered`, and the record says [`Guard::TooShort`];
    /// asked for another delivery, it is refused with [`VaultError::TooShort`]. A value for the
    /// environment or the helper is UTF-8 with no NUL. The value is wiped when this returns.
    ///
    /// No lock is held while the store is written, as a store may ask the person first, and a lock
    /// held for as long as the person takes would stall every admit and revoke of the vault. So the
    /// value goes into an entry under a fresh [`Mark`] that no other add names, and only then is
    /// the lock taken, the handle found still free and the record written. An add that finds the
    /// handle taken by then lost the race to another: it removes its own entry, after the lock is
    /// let go, and says [`VaultError::Raced`]. Each other failure after the store was asked to
    /// write removes the entry as well, a write that the store says failed included, as it may
    /// have failed after its file was in place; where the store does not remove the entry the add
    /// says [`VaultError::Left`]. Two adds of one handle therefore never leave the record of one over
    /// the value of the other, and no write of a store races a revoke.
    pub fn add(&self, add: Add, value: Secret) -> Result<Added, VaultError> {
        if self.book()?.get(&add.handle).is_some() {
            return Err(VaultError::Held(add.handle));
        }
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
            carried(&value)?;
        }
        let kind = add.backend.unwrap_or_else(|| self.backends.default_kind());
        let store = self.backends.of(kind)?;
        let mark = Mark::made(self.keys.as_ref())?;
        let entry = EntryName::new(&self.id, &add.handle, &mark);
        if let Err(error) = store.put(&entry, &value) {
            return Err(taken_back(store, &entry, error.into()));
        }
        drop(value);
        let record = Record {
            handle: add.handle,
            backend: kind,
            mark,
            node: self.node,
            delivery,
            scope: add.scope,
            guard,
            seen: false,
            stored: self.clock.now(),
            rotated: None,
        };
        let written = self
            .folder
            .lock()
            .map_err(VaultError::from)
            .and_then(|lock| {
                let mut book = self.book()?;
                if book.get(&record.handle).is_some() {
                    return Err(VaultError::Raced(record.handle.clone()));
                }
                book.put(record.clone());
                self.write_book(&book, &lock)
            });
        match written {
            Ok(()) => Ok(Added { record }),
            Err(error) => Err(taken_back(store, &entry, error)),
        }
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
    /// the daemon starts again and removes every grant ([`Vault::revoke_all`]): the daemon then
    /// says the error, and the launcher ends the session whose grant it could not revoke.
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
    /// earlier daemon is launched by this one.
    pub fn revoke_all(&self) -> Result<(), VaultError> {
        for path in self.files.list(&self.folder.grants())? {
            self.files.remove(&path)?;
        }
        Ok(())
    }

    /// The daemon's side of a use through the helper: the grant of `token` is found by its tag, is
    /// not revoked, names `handle`, and the scope of the handle still lets the use of the grant
    /// through. Gives `secret.used` with the delivery `helper`, the tree of the grant and no actor,
    /// or `secret.denied` with its reason: `unknown` for a revoked grant or one that does not name
    /// the handle, since the session holds no such handle. Reads no value. The grant is the one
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
        if grant.revoked || !grant.handles.contains(handle) {
            let denied = self.denied(of, handle, DenyReason::Unknown {})?;
            return Ok(Delivered::new(None, vec![denied]));
        }
        let book = self.book()?;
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
        match self.files.read(&self.folder.book()) {
            Ok(bytes) => Ok(Book::from_text(&bytes, &self.id)?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Book::default()),
            Err(error) => Err(error.into()),
        }
    }

    /// Writes the book, under the lock that `_lock` shows is held.
    fn write_book(&self, book: &Book, _lock: &VaultLock) -> Result<(), VaultError> {
        Ok(self
            .files
            .write(&self.folder.book(), &book.to_text(&self.id))?)
    }

    /// The file of a grant.
    fn grant_file(&self, id: &GrantId) -> PathBuf {
        self.folder.grants().join(format!("{}.json", id.as_str()))
    }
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

/// [`held`] for the folder at `path` and for every folder under it, on Unix; nothing elsewhere. A
/// link is not followed: only its folder, which is checked, could have made it.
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
            if entry.file_type()?.is_dir() {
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
