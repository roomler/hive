//! The encrypted file: one file in the format of age for each handle, under the folder `files` of
//! the vault, encrypted to the X25519 identity in `key.txt` of the folder.
//!
//! The identity is made at the first value that this backend keeps, with the age library
//! (`age::x25519::Identity::generate`), and written as age writes an identity file, the line
//! `# public key: age1...` and the secret key, readable by its owner alone. A key file that another
//! user may read is refused, and so is one that another user may change: [`Files::read`] refuses
//! it, and the store says so and makes no key in its place. The person backs the key file up: a
//! vault whose key file is lost has lost the values of its encrypted files.
//!
//! A value is written whole beside its file and moved onto it, so a reader sees the old value or
//! the new one. A value is read by decrypting its file, and nothing is kept: the key is read from
//! its file at each call, and its text is wiped when the call ends.
//!
//! The key is made by the one writer of the vault at the first value that the file keeps, outside
//! the lock of its folder, as every write of a store is since decision T88, and it fails closed
//! where two writers meet: a key file is written only where none is ([`Files::create`]), so a key
//! never replaces a key, and a second writer that finds one made reads it. A key is made only
//! where the folder `files` holds no file: a value kept under a key file that is lost is said, and
//! no key is made under which it would never be read again.
//!
//! The value is wiped wherever this crate holds it, but not everywhere the age library does: age
//! 0.11.5 encrypts through a buffer of the plain chunk that it does not wipe
//! (`StreamWriter::chunk`), and decrypts through a buffer of its own as well, so each `put` and
//! each read leave a copy of the value in memory that is freed and not cleared, until the allocator
//! gives it out again.

use std::fs;
use std::io::{self, Read as _};
use std::iter;
use std::path::Path;
use std::str::FromStr as _;
use std::sync::Arc;

use age::secrecy::ExposeSecret as _;
use age::x25519;
use zeroize::Zeroizing;

use crate::backends::{Backend, BackendError, BackendKind, Secret};
use crate::folder::{Files, Folder};
use crate::handles::EntryName;

/// The start of the line of the secret key in an identity file of age.
const SECRET_KEY: &str = "AGE-SECRET-KEY-1";

/// The encrypted file of a vault.
pub struct FileStore {
    folder: Folder,
    files: Arc<dyn Files>,
}

impl FileStore {
    /// The encrypted file in `folder`. Opening reads nothing: the key is read, or made, at the
    /// first value.
    pub fn new(folder: Folder, files: Arc<dyn Files>) -> Self {
        Self { folder, files }
    }

    /// The identity of the key file. Where the file is missing, a new identity is made and written
    /// when `make` says so, and the store says the key is missing where it does not. A key file that
    /// is refused or holds no identity is an error, and no key is made in its place.
    fn identity(&self, make: bool) -> Result<x25519::Identity, BackendError> {
        let path = self.folder.file_key();
        match self.files.read(&path) {
            Ok(bytes) => read_identity(&Zeroizing::new(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound && make => {
                if holds_a_file(&self.folder.files())
                    .map_err(|error| failed("the folder of the files was not read", &error))?
                {
                    // A writer makes the key before it writes a file, so a key that another made
                    // since the first read is there now.
                    return match self.files.read(&path) {
                        Ok(bytes) => read_identity(&Zeroizing::new(bytes)),
                        Err(error) if error.kind() == io::ErrorKind::NotFound => Err(BackendError::Failed(
                            "the key file of the encrypted files is missing, and the files hold values made under it: put the key file back from its backup".to_owned(),
                        )),
                        Err(error) => Err(refused_key(&error)),
                    };
                }
                self.made(&path)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(BackendError::Failed(
                "the key file of the encrypted files is missing".to_owned(),
            )),
            Err(error) => Err(refused_key(&error)),
        }
    }

    /// Makes an identity and writes its key file where none is. Where another writer wrote one
    /// first, its identity is read, and the one made here is dropped.
    fn made(&self, path: &Path) -> Result<x25519::Identity, BackendError> {
        let identity = x25519::Identity::generate();
        let secret = identity.to_string();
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
    let none = || BackendError::Failed("the key file holds no identity of age".to_owned());
    let text = core::str::from_utf8(bytes).map_err(|_| none())?;
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with(SECRET_KEY))
        .ok_or_else(none)?;
    x25519::Identity::from_str(line).map_err(|_| none())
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
        if value.len() > self.most() {
            return Err(BackendError::TooLarge { most: self.most() });
        }
        let recipient = self.identity(true)?.to_public();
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
        let encrypted = match self.files.read(&entry.file(&self.folder.files())) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(BackendError::Missing);
            }
            Err(error) => return Err(failed("the file of the value was not read", &error)),
        };
        let identity = self.identity(false)?;
        let wrong = |_| {
            BackendError::Failed(
                "the file of the value does not decrypt with the key of the vault".to_owned(),
            )
        };
        let decryptor = age::Decryptor::new_buffered(encrypted.as_slice()).map_err(wrong)?;
        let mut reader = decryptor
            .decrypt(iter::once(&identity as &dyn age::Identity))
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
        self.files
            .remove(&entry.file(&self.folder.files()))
            .map_err(|error| failed("the file of the value was not removed", &error))
    }
}
