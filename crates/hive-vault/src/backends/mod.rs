//! Backends: where a value is kept. The store of the system on each system, and a file encrypted
//! with age for a node that has none (`docs/concepts/vault.md`).
//!
//! | System | The store of the system | Where it has none |
//! |---|---|---|
//! | Windows | the credential store of the user: a generic credential, kept on this computer, at most 2,560 bytes | a user without a loaded profile |
//! | macOS | the login keychain, or a keychain file that `vault.toml` names | a process with no keychain, as a LaunchDaemon |
//! | Linux | the default collection of the secret service on the session bus | a server with no desktop, and no session bus |
//!
//! The encrypted file is the backend where the system has no store, and wherever the person asks
//! for it, as for a value larger than the credential store of Windows takes. Its files are in the
//! format of age, to the identity of the vault, which is kept as an identity file of age: where the
//! node has a store of the system, in its entry `hive/<vault id>/file-key.<key id>`, and where it
//! has none, in the file `key.txt` of the folder of the vault ([`file`](mod@file)); `key.json`
//! records the id. The first line of a file names the id of its key, and the file of age follows
//! it, whose text is a line that names the entry that the file is made for, and the value. So the
//! person reads a file with `tail -n +2 <file> | age -d -i <identity file> | tail -n +2`, the tool
//! of the backend, and keeps a copy of the identity file as the backup of every value of the
//! encrypted file, since a lost key loses them. The name of such a file ends in `.bound.age`. A
//! file made before its text named an entry has a name without `bound` and a first line that does
//! not end in it, and `tail -n +2 <file> | age -d -i <identity file>` reads it; a file made before
//! the ids has no such line, and `age -d -i <identity file> <file>` reads it. The comment in a
//! `key.txt` that a build before the binding made gives one of these shorter commands, which on a
//! bound file prints the line of the entry before the value.
//!
//! The text of the entry of the store that keeps the identity is read with the tool of the
//! store and saved as that file: on macOS
//! `security find-generic-password -s hive/<vault id> -a file-key.<key id> -w`, on Linux
//! `secret-tool lookup hive-vault <vault id> handle file-key.<key id>`, and on Windows a program
//! that calls `CredReadW` for the target `hive/<vault id>/file-key.<key id>`, since the
//! credential manager of Windows does not show the text of a generic credential.
//!
//! A backend is asked for one entry at a time, by an [`EntryName`] that the vault made. It lists
//! nothing and searches for nothing beyond that one name, so it never reads an entry of another
//! program.
//!
//! A store of the system may ask the person for a yes: the keychain of macOS for a binary that
//! changed since the entry was made, which every update of an unsigned build is, and the secret
//! service of Linux for a collection that is locked. A vault opened for a person at a terminal lets
//! the store ask ([`Interaction::Allowed`]). A vault opened in the daemon never does
//! ([`Interaction::Refused`]): the store answers [`BackendError::Asks`] at once, and the person
//! gives the yes with `hive secrets check`.
//!
//! The calls of a backend block. In the daemon they run on a thread of their own, never on a
//! worker of its runtime.

pub mod contract;
pub mod file;
pub mod system;

#[cfg(test)]
mod memory;

use core::fmt;

/// Which store keeps a value: the core's `Backend`, which `secret.stored` carries, named apart from
/// the trait [`Backend`] of a store.
pub use hive_core::handle::Backend as BackendKind;
use zeroize::Zeroize as _;

use crate::folder::Keys;
use crate::handles::{EntryName, KeyId, VaultId};
use crate::matcher::MatchKey;

/// The largest value that any backend keeps, in bytes: no credential is larger.
pub const MOST: usize = 64 * 1024;

/// The length of the key of the fingerprints of the matcher, in bytes.
pub const MATCHER_KEY: usize = 32;

/// A value, held for the moment it is needed.
///
/// It shows nothing of itself: its `Debug` is `Secret(..)`, and it has no `Display`, no
/// serialisation, no clone and no comparison. There are two ways to its bytes. [`Secret::expose`]
/// lends them. `Secret::into_bytes`, which this crate alone can call, gives them up with the memory
/// that holds them, to whoever wipes it from then on. Its memory is wiped when it drops, all of what
/// the vector holds, with `zeroize`, which the compiler does not leave out.
pub struct Secret(Vec<u8>);

impl Secret {
    /// A value of these bytes. The vector is taken as it is, so no copy of them is left behind.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Its length in bytes.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether it has no byte.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Gives its bytes to `use_them`, and nothing of them out but what `use_them` gives back.
    pub fn expose<R>(&self, use_them: impl FnOnce(&[u8]) -> R) -> R {
        use_them(&self.0)
    }

    /// Takes its bytes out, in the memory that held them and with no copy, for whoever wipes them
    /// from then on. What lies in that memory behind their end is wiped here, since whoever takes
    /// them wipes no further than that: a value read from an encrypted file was moved to the front
    /// of its memory, and the end of its first place stands there.
    pub(crate) fn into_bytes(mut self) -> Vec<u8> {
        let mut bytes = core::mem::take(&mut self.0);
        bytes.spare_capacity_mut().zeroize();
        bytes
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// Whether a store may ask the person for a yes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Interaction {
    /// A person is at the terminal: the store may ask.
    Allowed,
    /// Nobody is: a store that would ask answers [`BackendError::Asks`] at once.
    Refused,
}

/// A store that keeps values, one entry for each handle.
pub trait Backend: Send + Sync {
    /// Which store it is.
    fn kind(&self) -> BackendKind;

    /// The largest value it keeps, in bytes.
    fn most(&self) -> usize;

    /// Keeps `value` under `entry`, in place of a value that was there.
    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError>;

    /// The value under `entry`.
    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError>;

    /// Removes the entry. An entry that is missing is no error. `Ok` says that the store holds no
    /// such entry any more: a store that may say so of an entry that it keeps is read again before
    /// the answer, as nothing in the vault names the entry after it. On Windows a write of another
    /// program at the same moment can bring the entry back later all the same, as the module of
    /// that store says.
    fn remove(&self, entry: &EntryName) -> Result<(), BackendError>;
}

/// A store held in two places: the store of the system, which the backends of a vault hold and
/// which keeps the identity of the encrypted file of the same vault
/// ([`file::FileStore::keeping_its_key_in`]).
impl<B: Backend + ?Sized> Backend for std::sync::Arc<B> {
    fn kind(&self) -> BackendKind {
        (**self).kind()
    }

    fn most(&self) -> usize {
        (**self).most()
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        (**self).put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        (**self).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        (**self).remove(entry)
    }
}

/// `error`, once the entry `entry` of `store`, which holds a key that its writer made and does
/// not use, is removed: no other writer names it (decision T171). Where the store does not remove
/// it, the answer names the entry, which the tool of the store then removes, and holds no byte of
/// the key. An entry that the store does not hold, as after a put that wrote nothing, is gone.
pub(crate) fn unmade_key(
    store: &dyn Backend,
    entry: &EntryName,
    error: BackendError,
) -> BackendError {
    match store.remove(entry) {
        Ok(()) | Err(BackendError::Missing) => error,
        Err(removal) => BackendError::Failed(format!(
            "{error}; and the entry {}, which holds a key that this writer made and does not use, was not removed: remove it with the tool of the store ({removal})",
            entry.text()
        )),
    }
}

/// Why a store did not do what it was asked. It never holds a byte of a value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum BackendError {
    /// No entry of that name.
    Missing,
    /// The value is larger than the store keeps.
    TooLarge {
        /// The largest it keeps, in bytes.
        most: usize,
    },
    /// The store would ask the person for a yes, and the vault was opened without a person.
    Asks,
    /// No store of this kind answers on this node, and why. The node may have one that another
    /// session of the person reaches, as a session with a bus does on Linux.
    Unavailable(String),
    /// The node has no store of the system, as the person says in the settings of the home, and
    /// where they say so. What only such a store kept is lost to the node.
    NoStore(String),
    /// The store refused, with the code and the words of the system.
    Failed(String),
}

impl BackendError {
    /// Whether an opening of the store of the system that ended so leaves the encrypted file as
    /// the store of the node: no store answers, or the node has none.
    pub fn leaves_the_file(&self) -> bool {
        matches!(self, Self::Unavailable(_) | Self::NoStore(_))
    }
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("the store holds no such entry"),
            Self::TooLarge { most } => {
                write!(f, "the store keeps at most {most} bytes in one entry")
            }
            Self::Asks => {
                f.write_str("the store asks the person for a yes: run hive secrets check")
            }
            Self::Unavailable(why) | Self::NoStore(why) => write!(f, "no store answers: {why}"),
            Self::Failed(why) => write!(f, "the store refused: {why}"),
        }
    }
}

impl std::error::Error for BackendError {}

/// The key of the fingerprints of the matcher, as [`Backends::matcher_key`] found it or made it. Its
/// `Debug` shows nothing of the key.
#[derive(Debug)]
pub struct MatcherKey {
    /// The key, of [`MATCHER_KEY`] bytes.
    pub key: Secret,
    /// The entry that keeps it.
    pub entry: EntryName,
    /// Whether this call made it, in a fresh entry that no other writer names.
    pub made: bool,
}

/// The backends of a vault on its node: the store of the system where one answers, and the
/// encrypted file.
pub struct Backends {
    /// The store of the system, or why none answers.
    pub system: Result<Box<dyn Backend>, BackendError>,
    /// The encrypted file.
    pub file: Box<dyn Backend>,
}

impl Backends {
    /// The backend of a kind, or why it does not answer.
    pub fn of(&self, kind: BackendKind) -> Result<&dyn Backend, BackendError> {
        match kind {
            BackendKind::File => Ok(self.file.as_ref()),
            BackendKind::System => self.system.as_deref().map_err(Clone::clone),
        }
    }

    /// The key of the fingerprints of the matcher of the vault `vault`, kept as a value is: in an
    /// entry that no handle names, named by the id of the key ([`EntryName::matcher`]), in the
    /// store of the system where one answers and in the encrypted file where none does. It is
    /// never a plain file.
    ///
    /// The key read is the one that `known.json` records as `recorded`: its entry is asked for
    /// first, and then the entry without an id that a build before the ids made
    /// ([`EntryName::matcher_without_id`]), whose key the caller holds against `recorded`. In
    /// each, the store of the system is asked first and the encrypted file next, and the first that
    /// holds the entry gives it. A store that fails, at the opening or at the call, or would ask
    /// the person, is the answer, and no key is made in place of one that was not read: only a
    /// store of the system that the opening found missing ([`BackendError::leaves_the_file`]) is
    /// passed over. Where no store holds the key, a key of [`MATCHER_KEY`] random bytes from
    /// `keys` is made when `make` says so, which the vault says only where it holds no
    /// fingerprints yet, so that a lost key is said and never replaced by one under which no
    /// fingerprint matches; where `make` does not, the answer is [`BackendError::Missing`].
    ///
    /// A key is made outside the lock of the folder (decision T88), in the store of
    /// [`Backends::default_kind`], in a fresh entry named by its id, which no other writer names:
    /// two writers that each make a key at once make two entries, and neither writes over the key
    /// of the other. The vault then records the id in `known.json` under the lock, only where it
    /// still records the key that the writer read and holds no fingerprint under it, so the first
    /// to record wins, and a writer that
    /// lost removes the key that it made ([`Backends::forget_matcher_key`]) and takes the one
    /// recorded (decision T171). A writer that ends between making its key and recording it, as a
    /// process that is killed does, leaves its entry, under which no fingerprint is taken, and
    /// nothing removes it, as no writer can tell a writer that ended from one that records its key
    /// next: once no command of the vault runs, a person removes an entry `matcher.<key id>` whose
    /// id `known.json` does not record with the tool of the store.
    ///
    /// The matcher reads it with `key.expose(|bytes| <[u8; MATCHER_KEY]>::try_from(bytes))`.
    pub fn matcher_key(
        &self,
        vault: &VaultId,
        recorded: Option<KeyId>,
        keys: &dyn Keys,
        make: bool,
    ) -> Result<MatcherKey, BackendError> {
        let system = match &self.system {
            Ok(store) => Some(store.as_ref()),
            Err(error) if error.leaves_the_file() => None,
            Err(error) => return Err(error.clone()),
        };
        let stores: Vec<&dyn Backend> = system.into_iter().chain([self.file.as_ref()]).collect();
        let entries = recorded
            .map(|id| EntryName::matcher(vault, id))
            .into_iter()
            .chain([EntryName::matcher_without_id(vault)]);
        for entry in entries {
            for store in &stores {
                match store.get(&entry) {
                    Ok(key) if key.len() == MATCHER_KEY => {
                        return Ok(MatcherKey {
                            key,
                            entry,
                            made: false,
                        });
                    }
                    Ok(_) => {
                        return Err(BackendError::Failed(format!(
                            "the key of the matcher is not {MATCHER_KEY} bytes long"
                        )));
                    }
                    Err(BackendError::Missing) => {}
                    Err(error) => return Err(error),
                }
            }
        }
        if !make {
            return Err(BackendError::Missing);
        }
        let mut bytes = [0_u8; MATCHER_KEY];
        if keys.fill(&mut bytes).is_err() {
            bytes.zeroize();
            return Err(BackendError::Failed(
                "the system gave no random bytes for the key of the matcher".to_owned(),
            ));
        }
        let id = KeyId::of_bytes(MatchKey::from_bytes(bytes).id());
        let key = Secret::new(bytes.to_vec());
        // The array is copied into the key and into the matcher, so this copy is wiped here.
        bytes.zeroize();
        let entry = EntryName::matcher(vault, id);
        let store = self.of(self.default_kind())?;
        if let Err(error) = store.put(&entry, &key) {
            // A put that failed may have written; no other writer names the entry.
            return Err(unmade_key(store, &entry, error));
        }
        Ok(MatcherKey {
            key,
            entry,
            made: true,
        })
    }

    /// Removes the key of the matcher that [`Backends::matcher_key`] made in `entry`, once
    /// `known.json` records another key: no fingerprint that the vault keeps is taken under it.
    pub fn forget_matcher_key(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.of(self.default_kind())?.remove(entry)
    }

    /// Removes the key of the matcher of the vault `vault` that `known.json` records as `id`, for a
    /// vault that goes: its entry, and the entry without an id that a build before the ids made.
    /// Where the store of the system does not answer and the encrypted file does not hold the key,
    /// that store may hold it, and the answer is why it does not answer, with nothing removed.
    pub fn forget_recorded_key(&self, vault: &VaultId, id: KeyId) -> Result<(), BackendError> {
        if let Err(error) = &self.system {
            let missing =
                |entry: &EntryName| matches!(self.file.get(entry), Err(BackendError::Missing));
            if missing(&EntryName::matcher(vault, id))
                && missing(&EntryName::matcher_without_id(vault))
            {
                return Err(error.clone());
            }
        }
        self.forget_replaced_key(vault, id, true)
            .map_err(|(_, error)| error)
    }

    /// Removes the key of the matcher that `known.json` recorded as `id` from every store that
    /// answers, once it records another or the vault goes: its entry, and, where `without_id` says
    /// that the key recorded now is not there, the entry without an id. A store of the system that
    /// does not answer is passed over, as it is where the key is read
    /// ([`Backends::matcher_key`]). The answer names the first entry that a store does not remove.
    pub fn forget_replaced_key(
        &self,
        vault: &VaultId,
        id: KeyId,
        without_id: bool,
    ) -> Result<(), (String, BackendError)> {
        let entry = EntryName::matcher(vault, id);
        let system = match &self.system {
            Ok(store) => Some(store.as_ref()),
            Err(error) if error.leaves_the_file() => None,
            Err(error) => return Err((entry.text(), error.clone())),
        };
        let before_ids = without_id.then(|| EntryName::matcher_without_id(vault));
        for entry in core::iter::once(entry).chain(before_ids) {
            for store in system.into_iter().chain([self.file.as_ref()]) {
                match store.remove(&entry) {
                    Ok(()) | Err(BackendError::Missing) => {}
                    Err(error) => return Err((entry.text(), error)),
                }
            }
        }
        Ok(())
    }

    /// The backend of a new handle where the person names none: the store of the system, and the
    /// encrypted file only where the opening said that no store of the system answers
    /// ([`BackendError::leaves_the_file`]). A store that refused at the opening is still the store of
    /// the node, so its refusal is the answer of every call to it, and the vault never takes the
    /// file in its place.
    pub fn default_kind(&self) -> BackendKind {
        match &self.system {
            Err(error) if error.leaves_the_file() => BackendKind::File,
            Ok(_) | Err(_) => BackendKind::System,
        }
    }
}

#[cfg(test)]
mod race;

#[cfg(test)]
mod scan;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod wipe;
