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

/// The id of a key of a vault, the key of the encrypted files or the key of the matcher: 16 bytes,
/// in lower-case hexadecimal, that the key gives and nothing else does. The id names the entry that
/// keeps its key, so two writers that each make a key at once make two entries and never write
/// over the key of the other, and the vault records it once, so that every writer takes the key
/// that was recorded first (decision T171).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct KeyId([u8; KeyId::BYTES]);

impl KeyId {
    /// The number of bytes of an id.
    pub const BYTES: usize = 16;

    /// The id of these 16 bytes.
    pub fn of_bytes(bytes: [u8; Self::BYTES]) -> Self {
        Self(bytes)
    }

    /// Its 16 bytes.
    pub fn bytes(&self) -> [u8; Self::BYTES] {
        self.0
    }

    /// The id of a text of 32 lower-case hexadecimal digits, or none for any other text.
    pub fn from_text(text: &str) -> Option<Self> {
        let digits = text.as_bytes();
        if digits.len() != 2 * Self::BYTES {
            return None;
        }
        let digit = |byte: u8| match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        };
        let mut bytes = [0; Self::BYTES];
        for (byte, pair) in bytes.iter_mut().zip(digits.as_chunks::<2>().0) {
            *byte = (digit(pair[0])? << 4) | digit(pair[1])?;
        }
        Some(Self(bytes))
    }
}

impl core::fmt::Display for KeyId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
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
/// entries. The keys of each vault are in entries that no handle names, each named by the id of
/// its key ([`KeyId`]): the key of the matcher, `hive/<vault id>/matcher.<key id>`
/// ([`EntryName::matcher`]), and the identity of the encrypted files,
/// `hive/<vault id>/file-key.<key id>` ([`EntryName::file_key`]). A build before the ids kept each
/// in one entry without an id, `hive/<vault id>/matcher` and `hive/<vault id>/file-key`, which the
/// vault still reads ([`EntryName::matcher_without_id`], [`EntryName::file_key_without_id`]).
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
    /// The account: `<handle>.<mark>`, or the name of a key and its id where it has one.
    account: String,
}

/// What an entry keeps.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Of {
    /// The value of a handle.
    Handle {
        /// The handle.
        handle: Handle,
        /// The mark of the entry.
        mark: Mark,
    },
    /// The key of the fingerprints of the matcher, by its id, or none in the entry that a build
    /// before the ids made.
    Matcher(Option<KeyId>),
    /// The identity of the encrypted files, where a store of the system keeps it, by its id, or
    /// none in the entry that a build before the ids made.
    FileKey(Option<KeyId>),
}

impl EntryName {
    /// The prefix of every name of an entry of every vault.
    pub const PREFIX: &'static str = "hive/";

    /// The account of the entry of the key of the matcher, before the dot and the id of the key.
    /// Every handle begins `vault:`, so no handle is this account.
    pub const MATCHER: &'static str = "matcher";

    /// The account of the entry of the identity of the encrypted files, before the dot and the id
    /// of the key. Every handle begins `vault:`, so no handle is this account.
    pub const FILE_KEY: &'static str = "file-key";

    /// The name of the entry of `handle` under `mark` in the vault `vault`.
    pub fn new(vault: &VaultId, handle: &Handle, mark: &Mark) -> Self {
        Self {
            vault: vault.clone(),
            account: format!("{}.{}", handle.as_str(), mark.as_str()),
            of: Of::Handle {
                handle: handle.clone(),
                mark: mark.clone(),
            },
        }
    }

    /// The name of the entry that keeps the key of the fingerprints of the matcher of the vault
    /// `vault` whose id is `id`, which no handle names: `hive/<vault id>/matcher.<key id>`, and
    /// the file `matcher.<key id>.key.age` of the encrypted file, which no value is in: the file
    /// of a value ends in a mark of 16 hexadecimal digits and `.bound.age`, or `.age` alone.
    pub fn matcher(vault: &VaultId, id: KeyId) -> Self {
        Self {
            vault: vault.clone(),
            account: format!("{}.{id}", Self::MATCHER),
            of: Of::Matcher(Some(id)),
        }
    }

    /// The entry in which a build before the ids kept the key of the matcher of the vault
    /// `vault`: `hive/<vault id>/matcher`, and the file `matcher.key.age` of the encrypted file.
    pub fn matcher_without_id(vault: &VaultId) -> Self {
        Self {
            vault: vault.clone(),
            account: Self::MATCHER.to_owned(),
            of: Of::Matcher(None),
        }
    }

    /// The name of the entry in which a store of the system keeps the identity of the encrypted
    /// files of the vault `vault` whose id is `id`, which no handle names:
    /// `hive/<vault id>/file-key.<key id>`. The encrypted file never keeps it, since it would be
    /// encrypted to itself; its path [`EntryName::file`] is `file.<key id>.key.age`, which no
    /// value is in, since the file of a value ends in a mark of 16 hexadecimal digits and
    /// `.bound.age`, or `.age` alone, and the encrypted file refuses it.
    pub fn file_key(vault: &VaultId, id: KeyId) -> Self {
        Self {
            vault: vault.clone(),
            account: format!("{}.{id}", Self::FILE_KEY),
            of: Of::FileKey(Some(id)),
        }
    }

    /// The entry in which a build before the ids kept the identity of the encrypted files of the
    /// vault `vault` in a store of the system: `hive/<vault id>/file-key`, whose path is
    /// `file.key.age`, which the encrypted file refuses as well.
    pub fn file_key_without_id(vault: &VaultId) -> Self {
        Self {
            vault: vault.clone(),
            account: Self::FILE_KEY.to_owned(),
            of: Of::FileKey(None),
        }
    }

    /// The handle, or none for the entry of the key of the matcher and of the identity of the
    /// encrypted files.
    pub fn handle(&self) -> Option<&Handle> {
        match &self.of {
            Of::Handle { handle, .. } => Some(handle),
            Of::Matcher(_) | Of::FileKey(_) => None,
        }
    }

    /// Whether the entry keeps the identity of the encrypted files, with an id or without.
    pub fn keeps_the_file_key(&self) -> bool {
        matches!(self.of, Of::FileKey(_))
    }

    /// The id of the key that the entry keeps, where it is the entry of a key named by its id.
    pub fn key_id(&self) -> Option<KeyId> {
        match self.of {
            Of::Matcher(id) | Of::FileKey(id) => id,
            Of::Handle { .. } => None,
        }
    }

    /// The id of the vault.
    pub fn vault(&self) -> &VaultId {
        &self.vault
    }

    /// The account of the entry in its service: the handle and the mark, or
    /// [`EntryName::MATCHER`] or [`EntryName::FILE_KEY`] with the dot and the id of the key where
    /// it has one.
    pub fn account(&self) -> &str {
        &self.account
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
    /// the last a file of that name, the mark and the ending `.bound.age`, as
    /// `client/reports-db.<mark>.bound.age`. The ending says that the text of the file names its
    /// entry ([`file`](mod@crate::backends::file)); a file made before that has another name
    /// ([`EntryName::file_before`]).
    /// A name of a handle is safe as the name of a file on the three systems, so the path never
    /// leaves the folder. The key of the matcher is the file `matcher.<key id>.key.age`, or
    /// `matcher.key.age` without an id, whose name before `.age` ends in no mark.
    pub fn file(&self, files: &Path) -> PathBuf {
        let mut file = files.to_path_buf();
        match &self.of {
            Of::Handle { handle, mark } => return Self::file_of(files, handle, mark, "bound.age"),
            Of::Matcher(None) => file.push("matcher.key.age"),
            Of::Matcher(Some(id)) => file.push(format!("matcher.{id}.key.age")),
            Of::FileKey(None) => file.push("file.key.age"),
            Of::FileKey(Some(id)) => file.push(format!("file.{id}.key.age")),
        }
        file
    }

    /// The path of the file of a value that was made before the text of a file named its entry,
    /// as `client/reports-db.<mark>.age`, and none for a key: its file has one name, as a key is
    /// held to the id that the vault records.
    pub fn file_before(&self, files: &Path) -> Option<PathBuf> {
        match &self.of {
            Of::Handle { handle, mark } => Some(Self::file_of(files, handle, mark, "age")),
            Of::Matcher(_) | Of::FileKey(_) => None,
        }
    }

    /// The path of the file of the value of `handle` under `mark` with the ending `ending`.
    fn file_of(files: &Path, handle: &Handle, mark: &Mark, ending: &str) -> PathBuf {
        let mut file = files.to_path_buf();
        let mut names = handle.as_str().trim_start_matches("vault:").split('/');
        let last = names.next_back().unwrap_or_default();
        for name in names {
            file.push(name);
        }
        file.push(format!("{last}.{}.{ending}", mark.as_str()));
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
