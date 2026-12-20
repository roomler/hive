//! Handles: the record of each secret that a vault keeps, and the names that a store gives its
//! entries.
//!
//! A handle names a secret (`hive_core::handle::Handle`). The vault keeps a record of each handle
//! it holds: in which store the value is, on which node, how it is delivered, who may use it, and
//! whether the matcher finds it. The record never holds the value, nor anything from which the
//! value could be read: the type has no field for it, and its text is held by a test.
//!
//! The records of a vault are its book, the file `handles.json` of its folder. The book is the
//! truth on its node: the vault reads it without the daemon, and the matching and the delivery on
//! a node need nothing else. Each change of the book is a command of the person, and the daemon
//! records it as an event (`secret.stored`, `secret.rotated`, `secret.scoped`, `secret.removed`),
//! which is the record of the installation.
//!
//! # Names of entries
//!
//! A store of the system is asked for an entry by a name that the vault makes from its own id, a
//! handle and a mark that the vault drew for that entry, and from nothing else ([`EntryName`]). So
//! no code of the vault can name an entry that it did not make: not the credential of a harness,
//! not a key of another program, and not an entry of another home on the same machine. A test of
//! the vault, and the selftest of a node, run in a home of their own, whose vault has an id of its
//! own, and touch no entry of the person.

use std::path::{Path, PathBuf};

use hive_core::clock::NoEntropy;
use hive_core::event::secret::Delivery;
pub use hive_core::event::secret::Guard;
use hive_core::handle::{Backend, Handle, Scope};
use hive_core::id::NodeId;
use hive_core::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::folder::Keys;

/// The id of a vault: 16 random bytes in lower-case hexadecimal, made when the vault is first
/// opened, kept in `vault.json` and never changed.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct VaultId(String);

impl VaultId {
    /// The number of random bytes of an id.
    pub const BYTES: usize = 16;

    /// A new id of 16 random bytes from `keys`.
    pub fn made(keys: &dyn Keys) -> Result<Self, NoEntropy> {
        let mut bytes = [0_u8; Self::BYTES];
        keys.fill(&mut bytes)?;
        Ok(Self::of_bytes(bytes))
    }

    /// The id of these 16 bytes.
    pub fn of_bytes(bytes: [u8; Self::BYTES]) -> Self {
        Self(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for VaultId {
    type Error = NotAnId;

    fn try_from(text: String) -> Result<Self, NotAnId> {
        let fits = text.len() == 32
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if fits { Ok(Self(text)) } else { Err(NotAnId) }
    }
}

impl From<VaultId> for String {
    fn from(id: VaultId) -> Self {
        id.0
    }
}

/// The mark of the entry that keeps the value of a handle: 8 random bytes in lower-case
/// hexadecimal, drawn anew for each value that the vault stores and kept in the record of the
/// handle. So each value goes into an entry that no other add or rotation names, and a command that
/// stores a value outside the lock of the folder never writes over the entry of another.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Mark(String);

impl Mark {
    /// The number of random bytes of a mark.
    pub const BYTES: usize = 8;

    /// A new mark of 8 random bytes from `keys`.
    pub fn made(keys: &dyn Keys) -> Result<Self, NoEntropy> {
        let mut bytes = [0_u8; Self::BYTES];
        keys.fill(&mut bytes)?;
        Ok(Self::of_bytes(bytes))
    }

    /// The mark of these 8 bytes.
    pub fn of_bytes(bytes: [u8; Self::BYTES]) -> Self {
        Self(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }

    /// The mark as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Mark {
    type Error = NotAMark;

    fn try_from(text: String) -> Result<Self, NotAMark> {
        let fits = text.len() == 2 * Self::BYTES
            && text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if fits { Ok(Self(text)) } else { Err(NotAMark) }
    }
}

impl From<Mark> for String {
    fn from(mark: Mark) -> Self {
        mark.0
    }
}

/// A text that is no mark of an entry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAMark;

impl core::fmt::Display for NotAMark {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the mark of an entry is 16 lower-case hexadecimal digits")
    }
}

/// A text that is no id of a vault.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotAnId;

impl core::fmt::Display for NotAnId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the id of a vault is 32 lower-case hexadecimal digits")
    }
}

/// The name of an entry in a store, made from the id of a vault, a handle and the mark of the
/// entry, and from nothing else: `hive/<vault id>/vault:client/reports-db.<mark>`. No name of a
/// handle holds a dot, so the mark is told from the handle, and two adds of one handle name two
/// entries. Two more entries of each vault are named by no handle: the key of the matcher,
/// `hive/<vault id>/matcher` ([`EntryName::matcher`]), and the identity of the encrypted files,
/// `hive/<vault id>/file-key` ([`EntryName::file_key`]).
///
/// Each store reads its parts as it names an entry: on Windows the target of a generic
/// credential is [`EntryName::text`]; on macOS the service is [`EntryName::service`] and the
/// account is [`EntryName::account`]; on Linux the attributes are `hive-vault` with the id and
/// `handle` with the account; the encrypted file is the path [`EntryName::file`] under the folder
/// of the files.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EntryName {
    vault: VaultId,
    of: Of,
}

/// What an entry keeps.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Of {
    /// The value of a handle, and the account `<handle>.<mark>`.
    Handle {
        /// The handle.
        handle: Handle,
        /// The mark of the entry.
        mark: Mark,
        /// The account, `<handle>.<mark>`.
        account: String,
    },
    /// The key of the fingerprints of the matcher.
    Matcher,
    /// The identity of the encrypted files, where a store of the system keeps it.
    FileKey,
}

impl EntryName {
    /// The prefix of every name of an entry of every vault.
    pub const PREFIX: &'static str = "hive/";

    /// The account of the entry of the key of the matcher. Every handle begins `vault:`, so no
    /// handle is this account.
    pub const MATCHER: &'static str = "matcher";

    /// The account of the entry of the identity of the encrypted files. Every handle begins
    /// `vault:`, so no handle is this account.
    pub const FILE_KEY: &'static str = "file-key";

    /// The name of the entry of `handle` under `mark` in the vault `vault`.
    pub fn new(vault: &VaultId, handle: &Handle, mark: &Mark) -> Self {
        Self {
            vault: vault.clone(),
            of: Of::Handle {
                handle: handle.clone(),
                mark: mark.clone(),
                account: format!("{}.{}", handle.as_str(), mark.as_str()),
            },
        }
    }

    /// The name of the entry that keeps the key of the fingerprints of the matcher of the vault
    /// `vault`, which no handle names: `hive/<vault id>/matcher`, and the file
    /// `matcher.key.age` of the encrypted file, which no value is in: the file of a value ends in
    /// a mark of 16 hexadecimal digits and `.age`.
    pub fn matcher(vault: &VaultId) -> Self {
        Self {
            vault: vault.clone(),
            of: Of::Matcher,
        }
    }

    /// The name of the entry in which a store of the system keeps the identity of the encrypted
    /// files of the vault `vault`, which no handle names: `hive/<vault id>/file-key`. The
    /// encrypted file never keeps it, since it would be encrypted to itself; its path
    /// [`EntryName::file`] is `file.key.age`, which no value is in, since the file of a value ends
    /// in a mark of 16 hexadecimal digits and `.age`, and the encrypted file refuses it.
    pub fn file_key(vault: &VaultId) -> Self {
        Self {
            vault: vault.clone(),
            of: Of::FileKey,
        }
    }

    /// The handle, or none for the entry of the key of the matcher and of the identity of the
    /// encrypted files.
    pub fn handle(&self) -> Option<&Handle> {
        match &self.of {
            Of::Handle { handle, .. } => Some(handle),
            Of::Matcher | Of::FileKey => None,
        }
    }

    /// The id of the vault.
    pub fn vault(&self) -> &VaultId {
        &self.vault
    }

    /// The account of the entry in its service: the handle and the mark, [`EntryName::MATCHER`] or
    /// [`EntryName::FILE_KEY`].
    pub fn account(&self) -> &str {
        match &self.of {
            Of::Handle { account, .. } => account,
            Of::Matcher => Self::MATCHER,
            Of::FileKey => Self::FILE_KEY,
        }
    }

    /// The whole name: `hive/<vault id>/<account>`.
    pub fn text(&self) -> String {
        format!("{}{}/{}", Self::PREFIX, self.vault.as_str(), self.account())
    }

    /// The service of the entry in a keychain: `hive/<vault id>`.
    pub fn service(&self) -> String {
        format!("{}{}", Self::PREFIX, self.vault.as_str())
    }

    /// The path of the encrypted file under the folder `files`: each name of the handle a folder,
    /// the last a file of that name, the mark and the ending `.age`, as
    /// `client/reports-db.<mark>.age`.
    /// A name of a handle is safe as the name of a file on the three systems, so the path never
    /// leaves the folder. The key of the matcher is the file `matcher.key.age`, whose middle name
    /// is no mark.
    pub fn file(&self, files: &Path) -> PathBuf {
        let mut file = files.to_path_buf();
        match &self.of {
            Of::Handle { handle, mark, .. } => {
                let mut names = handle.as_str().trim_start_matches("vault:").split('/');
                let last = names.next_back().unwrap_or_default();
                for name in names {
                    file.push(name);
                }
                file.push(format!("{last}.{}.age", mark.as_str()));
            }
            Of::Matcher => file.push("matcher.key.age"),
            Of::FileKey => file.push("file.key.age"),
        }
        file
    }
}

/// The record of one handle. It never holds the value, nor anything from which the value could be
/// read: no field is of a type that can hold one.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    /// The handle.
    pub handle: Handle,
    /// The store that keeps the value.
    pub backend: Backend,
    /// The mark of the entry that keeps the value in its store.
    pub mark: Mark,
    /// The node where the value is, the only node that delivers it and matches it.
    pub node: NodeId,
    /// How the value is delivered.
    pub delivery: Delivery,
    /// Who may use it.
    pub scope: Scope,
    /// Whether the matcher finds it.
    pub guard: Guard,
    /// Whether the matcher holds its fingerprints. A handle whose fingerprints were lost, or whose
    /// key was made anew, is unseen until `hive secrets check` reads its value once.
    pub seen: bool,
    /// When the value was stored.
    pub stored: Timestamp,
    /// When the handle was last marked as rotated, or `None`.
    pub rotated: Option<Timestamp>,
}

/// The records of a vault, the file `handles.json`, in the order of their handles.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    records: Vec<Record>,
}

/// The text of a book: its version, the id of its vault and its records.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BookText {
    version: u32,
    vault: VaultId,
    records: Vec<Record>,
}

/// The head of the text of a book, which any version keeps: read first, so that a book of a newer
/// build is told from a text that is no book.
#[derive(Deserialize)]
struct BookHead {
    version: u32,
    vault: String,
}

impl Book {
    /// The version of the file that this build writes, and the newest that it reads.
    pub const VERSION: u32 = 1;

    /// The records, in the order of their handles.
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// The record of a handle.
    pub fn get(&self, handle: &Handle) -> Option<&Record> {
        self.records.iter().find(|record| &record.handle == handle)
    }

    /// Puts a record in, in place of the record of the same handle.
    pub fn put(&mut self, record: Record) {
        self.records.retain(|kept| kept.handle != record.handle);
        self.records.push(record);
        self.records.sort_by(|a, b| a.handle.cmp(&b.handle));
    }

    /// Takes the record of a handle out.
    pub fn take(&mut self, handle: &Handle) -> Option<Record> {
        let at = self.records.iter().position(|r| &r.handle == handle)?;
        Some(self.records.remove(at))
    }

    /// The text of the book, for the vault `vault`: JSON, with the version and the id of the vault
    /// before the records.
    pub fn to_text(&self, vault: &VaultId) -> Vec<u8> {
        let text = BookText {
            version: Self::VERSION,
            vault: vault.clone(),
            records: self.records.clone(),
        };
        // A record is made of strings, numbers and lists, and has no map with keys other than
        // text, so serde_json writes it without fail.
        let mut bytes = serde_json::to_vec_pretty(&text).expect("a book is always written");
        bytes.push(b'\n');
        bytes
    }

    /// The book of a text: refused where the text is of a newer version, of another vault, or
    /// names one handle twice, or where a record is not whole or its scope breaks its rules. It
    /// reads and never writes, so a book that it refuses is kept as it is.
    pub fn from_text(bytes: &[u8], vault: &VaultId) -> Result<Self, BookError> {
        let head: BookHead = serde_json::from_slice(bytes).map_err(|_| BookError::NotRead)?;
        if head.version > Self::VERSION {
            return Err(BookError::Newer);
        }
        if head.version < Self::VERSION {
            return Err(BookError::NotRead);
        }
        if head.vault != vault.as_str() {
            return Err(BookError::OtherVault);
        }
        let text: BookText = serde_json::from_slice(bytes).map_err(|_| BookError::NotRead)?;
        if !text.records.iter().all(|record| record.scope.fits()) {
            return Err(BookError::NotRead);
        }
        let mut records = text.records;
        records.sort_by(|a, b| a.handle.cmp(&b.handle));
        if records.windows(2).any(|two| two[0].handle == two[1].handle) {
            return Err(BookError::Twice);
        }
        Ok(Self { records })
    }
}

/// Why a book was not read. It never holds a byte of the file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BookError {
    /// The text is no book of this version, or a record in it is not whole.
    NotRead,
    /// A newer build wrote it. It is kept as it is.
    Newer,
    /// It is the book of another vault.
    OtherVault,
    /// It names one handle twice.
    Twice,
}

impl core::fmt::Display for BookError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotRead => "the record of the handles is not one this build reads",
            Self::Newer => "a newer build wrote the record of the handles; it is kept as it is",
            Self::OtherVault => "the record of the handles is of another vault",
            Self::Twice => "the record of the handles names one handle twice",
        })
    }
}

impl std::error::Error for BookError {}

#[cfg(test)]
mod tests;
