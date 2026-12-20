//! The encrypted file: one file in the format of age for each handle, under the folder `files` of
//! the vault, encrypted to one X25519 identity of the vault. Where the node has a store of the
//! system, that store keeps the identity, as it keeps a value, in the entry
//! [`EntryName::file_key`], which no handle names ([`FileStore::keeping_its_key_in`]). Where the
//! opening says that no store of the system answers ([`BackendError::Unavailable`]), the identity
//! is the file `key.txt` of the folder. A store that refused at the opening is still the store of
//! the node: its refusal is the answer of every read of the key, and no key file is made in its
//! place.
//!
//! The identity is made at the first value that this backend keeps, with the age library
//! (`age::x25519::Identity::generate`), and written as age writes an identity file, the line
//! `# public key: age1...` and the secret key. In the store of the system it is kept and read as a
//! value is: a store that refuses, or would ask the person, is the answer, and no key is made in
//! its place. An entry of the store that holds no key of age is refused in words that name the
//! entry and hold none of its text. The key file is readable by its owner alone. A key file that
//! another user may read is refused, and so is one that another user may change: [`Files::read`]
//! refuses it, and the store says so and makes no key in its place. The person backs the key up,
//! the key file or the entry of the store, as [`crate::backends`] says: a vault whose key is lost
//! has lost the values of its encrypted files.
//!
//! A value is written whole beside its file and moved onto it, so a reader sees the old value or
//! the new one. A value is read by decrypting its file, and nothing is kept: the key is read from
//! where it is kept at each call, and its text is wiped when the call ends.
//!
//! The key is made by the one writer of the vault at the first value that the file keeps, outside
//! the lock of its folder, as every write of a store is since decision T88. In the key file it
//! fails closed where two writers meet: a key file is written only where none is
//! ([`Files::create`]), so a key never replaces a key, and a second writer that finds one made
//! reads it. In the store of the system a `put` replaces what the entry holds, so there nothing
//! holds that a key never replaces a key where two writers meet, as nothing does for the key of
//! the matcher ([`Backends::matcher_key`](crate::backends::Backends::matcher_key)): two writers
//! that each find no key may each make one, and a value written under the key that the other
//! replaced is not read again. A key is made only where the folder `files` holds no file: a value
//! kept under a key that is lost is said, with the place to put the key back, and no key is made
//! under which it would never be read again.
//!
//! A key never replaces a key, also between the two places: a vault whose `key.txt` was made
//! before its node had a store of the system goes on encrypting to it, and no key is made in the
//! store beside it. A file is read with every identity of the vault that is found, the one of the
//! store and the one of `key.txt`, so no file made under either is lost.
//!
//! The value is wiped wherever this crate holds it, but not everywhere the age library does: age
//! 0.11.5 encrypts through a buffer of the plain chunk that it does not wipe
//! (`StreamWriter::chunk`), and decrypts through a buffer of its own as well, so each `put` and
//! each read leave a copy of the value in memory that is freed and not cleared, until the allocator
//! gives it out again.

use std::fs;
use std::io::{self, Read as _};
use std::path::Path;
use std::str::FromStr as _;
use std::sync::Arc;

use age::secrecy::ExposeSecret as _;
use age::x25519;
use zeroize::Zeroizing;

use crate::backends::{Backend, BackendError, BackendKind, Secret};
use crate::folder::{Files, Folder};
use crate::handles::{EntryName, VaultId};

/// The start of the line of the secret key in an identity file of age.
const SECRET_KEY: &str = "AGE-SECRET-KEY-1";

/// The encrypted file of a vault.
pub struct FileStore {
    folder: Folder,
    files: Arc<dyn Files>,
    /// Where the identity is kept.
    keeper: Keeper,
}

/// Where the identity of the encrypted file is kept.
enum Keeper {
    /// The file `key.txt` of the folder, since no store of the system answers on the node.
    KeyFile,
    /// The store of the system, in the entry [`EntryName::file_key`] of the vault.
    Store(Arc<dyn Backend>, EntryName),
    /// The store of the system, which refused at the opening: its refusal is the answer of every
    /// read of the key.
    Refused(BackendError),
}

impl FileStore {
    /// The encrypted file in `folder`, whose identity is its key file. Opening reads nothing: the
    /// key is read, or made, at the first value.
    pub fn new(folder: Folder, files: Arc<dyn Files>) -> Self {
        Self {
            folder,
            files,
            keeper: Keeper::KeyFile,
        }
    }

    /// The encrypted file of the vault `vault`, whose identity is kept where the opening of the
    /// store of the system `opened` says: in that store where it opened, in the key file where no
    /// store of the system answers ([`BackendError::Unavailable`]), and nowhere where the store
    /// refused at the opening, whose refusal is then the answer of every read of the key. The
    /// opener of the vault passes the answer of [`super::system::open`] as it came, with the store
    /// in an [`Arc`] that [`super::Backends::system`] holds too.
    #[must_use]
    pub fn keeping_its_key_in(
        mut self,
        opened: Result<Arc<dyn Backend>, BackendError>,
        vault: &VaultId,
    ) -> Self {
        self.keeper = match opened {
            Ok(store) => Keeper::Store(store, EntryName::file_key(vault)),
            Err(BackendError::Unavailable(_)) => Keeper::KeyFile,
            Err(error) => Keeper::Refused(error),
        };
        self
    }

    /// The identity that the store of the system keeps, where one keeps it and holds it. An entry
    /// that holds no key of age is refused in words that name the entry and hold none of its text,
    /// and it is never read as no key, in whose place a key would be made.
    fn kept(&self) -> Result<Option<x25519::Identity>, BackendError> {
        match &self.keeper {
            Keeper::KeyFile => Ok(None),
            Keeper::Refused(error) => Err(error.clone()),
            Keeper::Store(store, entry) => match store.get(entry) {
                Ok(text) => match text.expose(identity_in) {
                    Some(identity) => Ok(Some(identity)),
                    None => Err(BackendError::Failed(format!(
                        "the entry {} of the store of the system, which keeps the key of the encrypted files, holds no key of age",
                        entry.text()
                    ))),
                },
                Err(BackendError::Missing) => Ok(None),
                Err(error) => Err(error),
            },
        }
    }

    /// The key is missing where this store keeps it while the folder `files` holds values made
    /// under it: the words name that place, and how the person puts the key back.
    fn lost(&self) -> BackendError {
        match &self.keeper {
            Keeper::KeyFile => BackendError::Failed(
                "the key file of the encrypted files is missing, and the files hold values made under it: put the key file back from its backup".to_owned(),
            ),
            Keeper::Store(_, entry) => BackendError::Failed(format!(
                "the key of the encrypted files is missing from the entry {} of the store of the system, and the files hold values made under it: put the key back into that entry from its backup",
                entry.text()
            )),
            Keeper::Refused(error) => error.clone(),
        }
    }

    /// Every identity of the vault that is found: the one of the store of the system, and the one
    /// of the key file. A store or a key file that is refused is an error.
    fn identities(&self) -> Result<Vec<x25519::Identity>, BackendError> {
        let mut found: Vec<x25519::Identity> = self.kept()?.into_iter().collect();
        match self.files.read(&self.folder.file_key()) {
            Ok(bytes) => found.push(read_identity(&Zeroizing::new(bytes))?),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(refused_key(&error)),
        }
        if found.is_empty() {
            // A file of a value is read only where it is, so the files hold a value.
            return Err(self.lost());
        }
        Ok(found)
    }

    /// The identity to which a file is encrypted: the one of the store of the system, else the one
    /// of the key file. Where neither is, a new identity is made, but only where the folder `files`
    /// holds no file, and the key is said to be missing where it holds one. A key that is refused
    /// or holds no identity is an error, and no key is made in its place.
    fn identity(&self) -> Result<x25519::Identity, BackendError> {
        if let Some(kept) = self.kept()? {
            return Ok(kept);
        }
        let path = self.folder.file_key();
        match self.files.read(&path) {
            Ok(bytes) => read_identity(&Zeroizing::new(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if holds_a_file(&self.folder.files())
                    .map_err(|error| failed("the folder of the files was not read", &error))?
                {
                    // A writer makes the key before it writes a file, so a key that another made
                    // since the first read is there now.
                    if let Some(kept) = self.kept()? {
                        return Ok(kept);
                    }
                    return match self.files.read(&path) {
                        Ok(bytes) => read_identity(&Zeroizing::new(bytes)),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(self.lost()),
                        Err(error) => Err(refused_key(&error)),
                    };
                }
                self.made(&path)
            }
            Err(error) => Err(refused_key(&error)),
        }
    }

    /// Makes an identity and keeps it: in the store of the system where one keeps it, read back
    /// from there, and in the key file where none does and where no key file is. Where another
    /// writer wrote a key file first, its identity is read, and the one made here is dropped.
    fn made(&self, path: &Path) -> Result<x25519::Identity, BackendError> {
        let identity = x25519::Identity::generate();
        let secret = identity.to_string();
        if let Keeper::Store(store, entry) = &self.keeper {
            let text = Zeroizing::new(format!(
                "# The key of the encrypted files of a vault of Hive.\n# public key: {}\n{}\n",
                identity.to_public(),
                secret.expose_secret()
            ));
            store.put(entry, &Secret::new(text.as_bytes().to_vec()))?;
            return self.kept()?.ok_or_else(|| {
                BackendError::Failed(
                    "the store of the system did not keep the key of the encrypted files"
                        .to_owned(),
                )
            });
        }
        let text = Zeroizing::new(format!(
            "# The key of the encrypted files of a vault of Hive. Read a value with: age -d -i key.txt <file>\n# public key: {}\n{}\n",
            identity.to_public(),
            secret.expose_secret()
        ));
        self.files
            .folder(self.folder.root())
            .map_err(|error| failed("the folder of the vault was not made", &error))?;
        match self.files.create(path, text.as_bytes()) {
            Ok(()) => Ok(identity),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                match self.files.read(path) {
                    Ok(bytes) => read_identity(&Zeroizing::new(bytes)),
                    Err(error) => Err(refused_key(&error)),
                }
            }
            Err(error) => Err(failed("the key file was not written", &error)),
        }
    }
}

/// Whether `folder`, or a folder in it, holds a file. A folder that is missing holds none.
fn holds_a_file(folder: &Path) -> io::Result<bool> {
    let entries = match fs::read_dir(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || holds_a_file(&entry.path())? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The identity in the text of a key file.
fn read_identity(bytes: &[u8]) -> Result<x25519::Identity, BackendError> {
    identity_in(bytes)
        .ok_or_else(|| BackendError::Failed("the key file holds no identity of age".to_owned()))
}

/// The identity in the text of an identity file of age, or none where the text holds none. It says
/// nothing of the text, so the caller says where the text was.
fn identity_in(bytes: &[u8]) -> Option<x25519::Identity> {
    let text = core::str::from_utf8(bytes).ok()?;
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(SECRET_KEY))?;
    x25519::Identity::from_str(line).ok()
}

/// A key file that was not read, in words that hold none of its bytes.
fn refused_key(error: &io::Error) -> BackendError {
    if error.kind() == io::ErrorKind::PermissionDenied {
        BackendError::Failed(format!(
            "the key file of the encrypted files is refused, since another user may read or change it: {error}"
        ))
    } else {
        failed("the key file of the encrypted files was not read", error)
    }
}

/// The encrypted file never keeps its own identity, which would be encrypted to itself.
fn never_its_own_key(entry: &EntryName) -> Result<(), BackendError> {
    if entry.account() == EntryName::FILE_KEY {
        return Err(BackendError::Failed(
            "the encrypted file never keeps its own key".to_owned(),
        ));
    }
    Ok(())
}

fn failed(what: &str, error: &io::Error) -> BackendError {
    BackendError::Failed(format!("{what}: {error}"))
}

impl Backend for FileStore {
    fn kind(&self) -> BackendKind {
        BackendKind::File
    }

    fn most(&self) -> usize {
        crate::backends::MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        never_its_own_key(entry)?;
        if value.len() > self.most() {
            return Err(BackendError::TooLarge { most: self.most() });
        }
        let recipient = self.identity()?.to_public();
        let encrypted = value
            .expose(|bytes| age::encrypt(&recipient, bytes))
            .map_err(|error| {
                BackendError::Failed(format!("the value was not encrypted: {error}"))
            })?;
        let path = entry.file(&self.folder.files());
        if let Some(parent) = path.parent() {
            self.files
                .folder(parent)
                .map_err(|error| failed("the folder of the file was not made", &error))?;
        }
        self.files
            .write(&path, &encrypted)
            .map_err(|error| failed("the file of the value was not written", &error))
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        never_its_own_key(entry)?;
        let encrypted = match self.files.read(&entry.file(&self.folder.files())) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(BackendError::Missing);
            }
            Err(error) => return Err(failed("the file of the value was not read", &error)),
        };
        let identities = self.identities()?;
        let wrong = |_| {
            BackendError::Failed(
                "the file of the value does not decrypt with the key of the vault".to_owned(),
            )
        };
        let decryptor = age::Decryptor::new_buffered(encrypted.as_slice()).map_err(wrong)?;
        let mut reader = decryptor
            .decrypt(
                identities
                    .iter()
                    .map(|identity| identity as &dyn age::Identity),
            )
            .map_err(wrong)?;
        // The value is shorter than its file, so the vector is never grown, and no copy of a part
        // of it is left behind; a read that fails wipes what it read.
        let mut value = Zeroizing::new(Vec::with_capacity(encrypted.len()));
        reader.read_to_end(&mut value).map_err(|_| {
            BackendError::Failed(
                "the file of the value does not decrypt with the key of the vault".to_owned(),
            )
        })?;
        Ok(Secret::new(core::mem::take(&mut *value)))
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        never_its_own_key(entry)?;
        self.files
            .remove(&entry.file(&self.folder.files()))
            .map_err(|error| failed("the file of the value was not removed", &error))
    }
}
