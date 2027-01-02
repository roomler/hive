//! The encrypted file: one file in the format of age for each handle, under the folder `files` of
//! the vault, encrypted to one X25519 identity of the vault. Where the node has a store of the
//! system, that store keeps the identity, as it keeps a value, in the entry
//! [`EntryName::file_key`] named by the id of the key, which no handle names
//! ([`FileStore::keeping_its_key_in`]). Where the opening says that no store of the system answers
//! ([`BackendError::Unavailable`]), or that the person says that the node has none
//! ([`BackendError::NoStore`]), the identity is the file `key.txt` of the folder. A store that
//! refused at the opening is still the store of the node: its refusal is the answer of every read
//! of the key, and no key file is made in its place.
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
//! # One key, recorded once
//!
//! The key has an id ([`KeyId`]): the first 16 bytes of SHA-256 of a fixed text and the public
//! key, random as the key is, which says nothing of the secret key and which a key read from a
//! place is checked against. The vault records the id of its key once, in `key.json`, and a value
//! is encrypted only under the key that it records (decision T171). The first line of the file of
//! a value names the id of its key, `hive-key <id>`, and the file of age follows it.
//!
//! The key is made outside the lock of the folder, as every write of a store is since decision
//! T88, by a writer that finds no key recorded and none made before the ids: in the store of the
//! system in a fresh entry named by its id, which no other writer names, and as a key file only
//! where none is ([`Files::create`]). The writer then takes the lock and records the id where no
//! id is recorded yet, also only where no record is, so the first to record wins. A writer that
//! finds another id recorded lost: it removes the key that it made, where no file is encrypted
//! under it, and encrypts under the key recorded. So two writers that each find no key never
//! write over the key of the other, and both values are kept under the one key. A writer that does
//! not take the lock, as another command holds it, records nothing and is refused, and removes a
//! key that it made in the store, which no other writer names; a key file that it made stays, as
//! another writer may have read it to record it, and the next writer records it. A key is made
//! only where no key is recorded and the folder `files` holds no file: a key that is lost is said,
//! with the place to put it back, and no key is made under which a value would never be read
//! again.
//!
//! A writer that ends between making its key in the store and recording it, as a process that is
//! killed does, leaves the entry `file-key.<key id>`, which no record names and under which no
//! file is encrypted. The next writer makes and records a key of its own and keeps its value, and
//! nothing removes that entry, as no writer can tell a writer that ended from one that records
//! its key next. Once no command of the vault runs, a person removes an entry `file-key.<key id>`
//! whose id `key.json` does not record with the tool of the store: a writer that still runs may be
//! about to record it. A key file that such a writer leaves is recorded by the next
//! writer, and is the key of the vault.
//!
//! A file whose first line names another id than the one recorded, as a file of another vault or
//! of a key that lost, is refused with words that say so, and never tried under the key of the
//! vault. A file without the line was made before the ids, and is read with every key that has no
//! id in its place, as before: the entry `hive/<vault id>/file-key` of the store of the system and
//! the key file, so that no file made under either is lost.
//!
//! # Each file for one entry
//!
//! The text that age encrypts is the line `hive-entry <account>`, with the account of the entry
//! that the file is made for ([`EntryName::account`]: the handle and its mark, or the name of a
//! key and its id), and the value after it, and the first line of the file ends in `bound` to say
//! so. A read holds the line against the entry that it asks for, and refuses a file that names
//! another before it gives a byte. So a file that is moved or copied onto the name of another
//! entry, as the value of one handle under the name of another whose scope is wider, or the value
//! before a rotation under the name of the new one, is never read as the value of that name. Only
//! a holder of the public key makes a file that names an entry, and the public key is kept with
//! the key, readable by the owner alone, and in no file of a value. The vault itself is told by
//! the key, which is its own, so the line does not name it.
//!
//! The first line of the file is not encrypted, so the text decides and not that line: a file
//! whose text names an entry is held against it whatever its first line says, and one whose first
//! line says `bound` and whose text names no entry is refused.
//!
//! The name of the file of a value says it too, by its ending `.bound.age` ([`EntryName::file`]).
//! A file made before the binding, with the id of its key alone or with no line at all, says
//! nothing of its entry. It keeps its name without `bound` ([`EntryName::file_before`]), under
//! which it is read as before, and no file has to move: every value that is stored goes under a
//! mark of its own, so a handle has a bound file from its next rotation. Under the name of a bound
//! file such a file is refused, as its text names no entry, and beside a bound file it is not
//! read. A file whose text names its entry and whose name does not say so is read under that name
//! and held to its entry like any other. So the value of a bound entry never comes from a file
//! made before the binding, unless the bound file is taken away and the other put under the name
//! without `bound`: a program that changes the files of the user in that way can change
//! `handles.json` as well, which names the entry and the scope of each handle, and this binding
//! does not stand against it.
//!
//! The key of the matcher has a file of one name, bound or not: the vault holds it to the id that
//! `known.json` records. A build before the binding finds no bound file of a value, and says that
//! the value is missing. It refuses the bound file of a key by its first line. So it never gives
//! the line of the entry as a part of a value.
//!
//! # A store made before the ids
//!
//! A vault whose key was made before the ids, in the key file or in the entry without an id of the
//! store of the system, records its id at the first value that it keeps after the change, under
//! the lock, as a key just made is recorded, and keeps the key where it is. Until then, and after,
//! every file made before reads. A vault whose `key.txt` was made before its node had a store of
//! the system goes on encrypting to it, and no key is made in the store beside it.
//!
//! A value is written whole beside its file and moved onto it, so a reader sees the old value or
//! the new one. A value is read by decrypting its file, and nothing is kept: the key is read from
//! where it is kept at each call, and its text is wiped when the call ends.
//!
//! The value is wiped wherever this crate holds it, but not everywhere the age library does: age
//! 0.11.5 encrypts through a buffer of the plain chunk that it does not wipe
//! (`StreamWriter::chunk`), and decrypts through a buffer of its own as well, so each `put` and
//! each read leave a copy of the value in memory that is freed and not cleared, until the allocator
//! gives it out again.

use std::fs;
use std::io::{self, Read as _, Write as _};
use std::path::Path;
use std::str::FromStr as _;
use std::sync::Arc;

use age::secrecy::ExposeSecret as _;
use age::x25519;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use crate::backends::{Backend, BackendError, BackendKind, Secret, unmade_key};
use crate::folder::{Files, Folder};
use crate::handles::{EntryName, KeyId, VaultId};

/// The start of the line of the secret key in an identity file of age.
const SECRET_KEY: &str = "AGE-SECRET-KEY-1";

/// The start of the first line of the file of a value, before the id of its key.
pub(crate) const KEY_LINE: &str = "hive-key ";

/// The end of the first line of a file whose text names its entry, after the id of the key.
pub(crate) const BOUND: &str = " bound";

/// The start of the first line of the text that age encrypts, before the account of the entry that
/// the file is made for.
pub(crate) const ENTRY_LINE: &str = "hive-entry ";

/// The fixed text before the public key of an identity, whose hash is the id of the key.
const NAMING: &[u8] = b"hive-vault: the id of a key of the encrypted files\n";

/// The version of `key.json` that this build writes, and the one it reads.
const RECORD: u32 = 1;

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
    Store(Arc<dyn Backend>, VaultId),
    /// The store of the system, which refused at the opening: its refusal is the answer of every
    /// read of the key.
    Refused(BackendError),
}

/// What a writer made of a key that no record named, which it removes where the vault records
/// another key first.
enum Made {
    /// Nothing: the key was there.
    Nothing,
    /// The key file.
    KeyFile,
    /// The entry of the store of the system named by the id of the key.
    Entry(EntryName),
}

/// The text of `key.json`.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyRecord {
    version: u32,
    key: String,
}

/// The id of the key `identity`: the first 16 bytes of SHA-256 of a fixed text and its public
/// key. It is random as the key is, and says nothing of its secret part.
pub(crate) fn key_id(identity: &x25519::Identity) -> KeyId {
    let digest: [u8; 32] = Sha256::new()
        .chain_update(NAMING)
        .chain_update(identity.to_public().to_string().as_bytes())
        .finalize()
        .into();
    let mut id = [0; KeyId::BYTES];
    id.copy_from_slice(&digest[..KeyId::BYTES]);
    KeyId::of_bytes(id)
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
    /// store of the system answers ([`BackendError::leaves_the_file`]), and nowhere where the store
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
            Ok(store) => Keeper::Store(store, vault.clone()),
            Err(error) if error.leaves_the_file() => Keeper::KeyFile,
            Err(error) => Keeper::Refused(error),
        };
        self
    }

    /// The id of the key that the vault records, or none where no writer recorded one yet. A
    /// record that does not read is refused, and never read as none, in whose place another key
    /// would be recorded.
    fn recorded(&self) -> Result<Option<KeyId>, BackendError> {
        match self.files.read(&self.folder.key_record()) {
            Ok(bytes) => serde_json::from_slice::<KeyRecord>(&bytes)
                .ok()
                .filter(|record| record.version == RECORD)
                .and_then(|record| KeyId::from_text(&record.key))
                .map(Some)
                .ok_or_else(|| {
                    BackendError::Failed(
                        "the record of the key of the encrypted files, key.json, does not read: put it back from its backup".to_owned(),
                    )
                }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(
                "the record of the key of the encrypted files, key.json, was not read",
                &error,
            )),
        }
    }

    /// Records `id` as the key of the vault, under the lock of the folder, where no writer
    /// recorded one yet, and answers the id that the vault records now: `id`, or the one of the
    /// writer that recorded first (decision T171). The record is written only where none is
    /// ([`Files::create`]), so it never replaces another, and the first to record wins.
    fn record(&self, id: KeyId) -> Result<KeyId, BackendError> {
        let _lock = self.folder.lock().map_err(|error| {
            BackendError::Failed(format!(
                "the key of the encrypted files was not recorded: {error}"
            ))
        })?;
        let mut text = serde_json::to_vec_pretty(&KeyRecord {
            version: RECORD,
            key: id.to_string(),
        })
        .expect("a record of a key is always written");
        text.push(b'\n');
        match self.files.create(&self.folder.key_record(), &text) {
            Ok(()) => Ok(id),
            // Another writer recorded first, or a step after the record failed while the record
            // is in place: the record is the answer, so that no key it names goes.
            Err(error) => self
                .recorded()?
                .ok_or_else(|| failed("the key of the encrypted files was not recorded", &error)),
        }
    }

    /// The identity in the key file, or none where there is no key file. A key file that is
    /// refused or holds no identity is an error.
    fn key_file(&self) -> Result<Option<x25519::Identity>, BackendError> {
        match self.files.read(&self.folder.file_key()) {
            Ok(bytes) => read_identity(&Zeroizing::new(bytes)).map(Some),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(refused_key(&error)),
        }
    }

    /// The key whose id is `id`, from where this store keeps keys: the key file, the entry of the
    /// store of the system named by the id, and the entry without an id that a build before the
    /// ids made. None where none of them holds it. A key file, or the entry without an id, that
    /// holds another key is passed over; the entry named by the id that holds another key is
    /// refused, as it is not what its name says.
    fn find(&self, id: KeyId) -> Result<Option<x25519::Identity>, BackendError> {
        let store = match &self.keeper {
            Keeper::Refused(error) => return Err(error.clone()),
            Keeper::KeyFile => None,
            Keeper::Store(store, vault) => Some((store.as_ref(), vault)),
        };
        if let Some(identity) = self.key_file()?
            && key_id(&identity) == id
        {
            return Ok(Some(identity));
        }
        let Some((store, vault)) = store else {
            return Ok(None);
        };
        let named = EntryName::file_key(vault, id);
        if let Some(identity) = kept_in(store, &named)? {
            if key_id(&identity) == id {
                return Ok(Some(identity));
            }
            return Err(BackendError::Failed(format!(
                "the entry {} of the store of the system holds another key of the encrypted files than its name says",
                named.text()
            )));
        }
        match kept_in(store, &EntryName::file_key_without_id(vault))? {
            Some(identity) if key_id(&identity) == id => Ok(Some(identity)),
            _ => Ok(None),
        }
    }

    /// A key that the vault does not record yet: the one of the entry without an id of the store
    /// of the system, which a build before the ids made, else the key file, made before the ids or
    /// by a writer that has not recorded it yet. None where neither holds one.
    fn unrecorded(&self) -> Result<Option<x25519::Identity>, BackendError> {
        match &self.keeper {
            Keeper::Refused(error) => return Err(error.clone()),
            Keeper::Store(store, vault) => {
                if let Some(identity) =
                    kept_in(store.as_ref(), &EntryName::file_key_without_id(vault))?
                {
                    return Ok(Some(identity));
                }
            }
            Keeper::KeyFile => {}
        }
        self.key_file()
    }

    /// Every key under which a file made before the ids may be encrypted: the one of the entry
    /// without an id of the store of the system and the one of the key file. Where neither is, the
    /// key is said to be lost.
    fn before_ids(&self) -> Result<Vec<x25519::Identity>, BackendError> {
        let mut found = Vec::new();
        match &self.keeper {
            Keeper::Refused(error) => return Err(error.clone()),
            Keeper::Store(store, vault) => {
                found.extend(kept_in(
                    store.as_ref(),
                    &EntryName::file_key_without_id(vault),
                )?);
            }
            Keeper::KeyFile => {}
        }
        found.extend(self.key_file()?);
        if found.is_empty() {
            // A file of a value is read only where it is, so the files hold a value.
            return Err(self.lost_unrecorded());
        }
        Ok(found)
    }

    /// The key that the vault records as `id`, or the words that say it is lost and where to put
    /// it back.
    fn recorded_key(&self, id: KeyId) -> Result<(KeyId, x25519::Identity), BackendError> {
        self.find(id)?
            .map(|identity| (id, identity))
            .ok_or_else(|| self.lost(id))
    }

    /// The key that the vault records as `id` is missing where this store keeps keys: the words
    /// name that place, and how the person puts the key back.
    fn lost(&self, id: KeyId) -> BackendError {
        match &self.keeper {
            Keeper::KeyFile => BackendError::Failed(format!(
                "the key {id} of the encrypted files, which the vault records, is missing from the key file: put the key file back from its backup, since the values of the files are encrypted under it"
            )),
            Keeper::Store(_, vault) => BackendError::Failed(format!(
                "the key {id} of the encrypted files, which the vault records, is missing from the entry {} of the store of the system: put the key back into that entry from its backup, since the values of the files are encrypted under it",
                EntryName::file_key(vault, id).text()
            )),
            Keeper::Refused(error) => error.clone(),
        }
    }

    /// No key is recorded or found while the folder `files` holds values made under one: the
    /// words name the place of the key, and how the person puts it back.
    fn lost_unrecorded(&self) -> BackendError {
        match &self.keeper {
            Keeper::KeyFile => BackendError::Failed(
                "the key file of the encrypted files is missing, and the files hold values made under it: put the key file back from its backup".to_owned(),
            ),
            Keeper::Store(_, vault) => BackendError::Failed(format!(
                "the key of the encrypted files is missing: key.json records none, and the entry {} of the store of the system holds none, while the files hold values made under one: put key.json and the key back from their backup",
                EntryName::file_key_without_id(vault).text()
            )),
            Keeper::Refused(error) => error.clone(),
        }
    }

    /// The key under which a new file is encrypted, and its id: the key that the vault records,
    /// and no other (decision T171). Where none is recorded, a key made before the ids is recorded,
    /// else a key is made and recorded, but only where the folder `files` holds no file, and the
    /// key is said to be missing where it holds one. A writer that finds another key recorded
    /// first removes the one it made and takes the one recorded. A key that is refused or holds no
    /// identity is an error, and no key is made in its place.
    fn identity(&self) -> Result<(KeyId, x25519::Identity), BackendError> {
        if let Some(id) = self.recorded()? {
            return self.recorded_key(id);
        }
        let (identity, made) = match self.unrecorded()? {
            Some(identity) => (identity, Made::Nothing),
            None => {
                if holds_a_file(&self.folder.files())
                    .map_err(|error| failed("the folder of the files was not read", &error))?
                {
                    // A writer records its key before it writes a file, so a key that another
                    // recorded since the first read is recorded now.
                    return match self.recorded()? {
                        Some(id) => self.recorded_key(id),
                        None => Err(self.lost_unrecorded()),
                    };
                }
                self.made()?
            }
        };
        let id = key_id(&identity);
        match self.record(id) {
            Ok(recorded) if recorded == id => Ok((id, identity)),
            Ok(recorded) => {
                // Another writer recorded its key first: no file is encrypted under this one.
                self.unmade(made)?;
                self.recorded_key(recorded)
            }
            Err(error) => {
                // Nothing is recorded by this writer. A key that it made in the store is named by
                // no other writer, so it goes; a key file stays, as another may have read it.
                if let (Made::Entry(entry), Keeper::Store(store, _)) = (&made, &self.keeper) {
                    return Err(unmade_key(store.as_ref(), entry, error));
                }
                Err(error)
            }
        }
    }

    /// Makes an identity and keeps it: in the store of the system in a fresh entry named by its
    /// id, read back from there, and in the key file where none does and where no key file is.
    /// Where another writer wrote a key file first, its identity is taken, and the one made here
    /// is dropped.
    fn made(&self) -> Result<(x25519::Identity, Made), BackendError> {
        let identity = x25519::Identity::generate();
        let id = key_id(&identity);
        let secret = identity.to_string();
        self.files
            .folder(self.folder.root())
            .map_err(|error| failed("the folder of the vault was not made", &error))?;
        match &self.keeper {
            Keeper::Refused(error) => Err(error.clone()),
            Keeper::Store(store, vault) => {
                let entry = EntryName::file_key(vault, id);
                let text = Zeroizing::new(format!(
                    "# The key of the encrypted files of a vault of Hive.\n# public key: {}\n{}\n",
                    identity.to_public(),
                    secret.expose_secret()
                ));
                let kept = store
                    .put(&entry, &Secret::new(text.as_bytes().to_vec()))
                    .and_then(|()| kept_in(store.as_ref(), &entry));
                match kept {
                    Ok(Some(kept)) if key_id(&kept) == id => Ok((kept, Made::Entry(entry))),
                    answer => {
                        // A put that failed may have written; no other writer names the entry.
                        let error = answer.err().unwrap_or_else(|| {
                            BackendError::Failed(format!(
                                "the store of the system did not keep the key of the encrypted files in the entry {}",
                                entry.text()
                            ))
                        });
                        Err(unmade_key(store.as_ref(), &entry, error))
                    }
                }
            }
            Keeper::KeyFile => {
                let text = Zeroizing::new(format!(
                    "# The key of the encrypted files of a vault of Hive. Read a value with: tail -n +2 <file> | age -d -i key.txt | tail -n +2\n# public key: {}\n{}\n",
                    identity.to_public(),
                    secret.expose_secret()
                ));
                let path = self.folder.file_key();
                match self.files.create(&path, text.as_bytes()) {
                    Ok(()) => Ok((identity, Made::KeyFile)),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                        match self.key_file()? {
                            Some(identity) => Ok((identity, Made::Nothing)),
                            None => Err(BackendError::Failed(
                                "the key file was there and is gone".to_owned(),
                            )),
                        }
                    }
                    Err(error) => Err(failed("the key file was not written", &error)),
                }
            }
        }
    }

    /// Removes the key that this writer made, once the vault records another: no file is
    /// encrypted under it, as a file is encrypted only under the key recorded. Where it is not
    /// removed, the words name its place.
    fn unmade(&self, made: Made) -> Result<(), BackendError> {
        match (made, &self.keeper) {
            (Made::KeyFile, _) => self
                .files
                .remove(&self.folder.file_key())
                .map_err(|error| {
                    failed(
                        "the key file that lost to the key that the vault records was not removed",
                        &error,
                    )
                }),
            (Made::Entry(entry), Keeper::Store(store, _)) => {
                store.remove(&entry).map_err(|error| {
                    BackendError::Failed(format!(
                        "the key in the entry {} of the store of the system lost to the key that the vault records and was not removed: {error}",
                        entry.text()
                    ))
                })
            }
            (Made::Nothing | Made::Entry(_), _) => Ok(()),
        }
    }

    /// The file of `entry`, and whether its name says that its text names the entry: the bound file
    /// where there is one, else the file made before the binding.
    fn file(&self, entry: &EntryName) -> Result<(Vec<u8>, bool), BackendError> {
        let files = self.folder.files();
        let before = entry.file_before(&files);
        let first = (entry.file(&files), before.is_some());
        for (path, bound) in [Some(first), before.map(|path| (path, false))]
            .into_iter()
            .flatten()
        {
            match self.files.read(&path) {
                Ok(bytes) => return Ok((bytes, bound)),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(failed("the file of the value was not read", &error)),
            }
        }
        Err(BackendError::Missing)
    }

    /// Removes the file of `entry` that was made before the binding, where there is one.
    fn remove_before(&self, entry: &EntryName) -> Result<(), BackendError> {
        match entry.file_before(&self.folder.files()) {
            Some(path) => self.files.remove(&path).map_err(|error| {
                failed(
                    "the file of the value that was made before the binding was not removed",
                    &error,
                )
            }),
            None => Ok(()),
        }
    }

    /// The identities that read the file of `entry`, whose first line names `named`, or names
    /// none, and the words of a file that they do not decrypt. A file that names another id than
    /// the one recorded is refused, and never tried under the key of the vault.
    fn readers(
        &self,
        entry: &EntryName,
        named: Option<KeyId>,
    ) -> Result<(Vec<x25519::Identity>, String), BackendError> {
        let file = file_of(entry);
        let Some(id) = named else {
            return Ok((
                self.before_ids()?,
                format!("{file} does not decrypt with the key of the vault"),
            ));
        };
        match self.recorded()? {
            Some(recorded) if recorded == id => {}
            Some(recorded) => {
                return Err(BackendError::Failed(format!(
                    "{file} names the key {id}, and the vault records the key {recorded}: it was not encrypted under the key of this vault, and it is not read"
                )));
            }
            None => {
                return Err(BackendError::Failed(format!(
                    "{file} names the key {id}, and the vault records no key: put key.json back from its backup"
                )));
            }
        }
        let (_, identity) = self.recorded_key(id)?;
        Ok((
            vec![identity],
            format!("{file} does not decrypt with the key that it names"),
        ))
    }
}

/// The identity that `store` keeps in `entry`, or none where it holds no such entry. An entry that
/// holds no key of age is refused in words that name the entry and hold none of its text, and it
/// is never read as no key, in whose place a key would be made.
fn kept_in(
    store: &dyn Backend,
    entry: &EntryName,
) -> Result<Option<x25519::Identity>, BackendError> {
    match store.get(entry) {
        Ok(text) => text.expose(identity_in).map(Some).ok_or_else(|| {
            BackendError::Failed(format!(
                "the entry {} of the store of the system, which keeps the key of the encrypted files, holds no key of age",
                entry.text()
            ))
        }),
        Err(BackendError::Missing) => Ok(None),
        Err(error) => Err(error),
    }
}

/// What the first line of a file says, and the file of age after it.
struct Named<'f> {
    /// The id of its key; none for a file made before the ids, which begins with the file of age
    /// itself.
    key: Option<KeyId>,
    /// Whether the line says that the text names its entry.
    bound: bool,
    /// The file of age.
    encrypted: &'f [u8],
}

/// The file of `entry` in the words of a refusal, which name the place of a file that a person has
/// to look at.
fn file_of(entry: &EntryName) -> String {
    format!("the file of the entry {}", entry.text())
}

/// The first line of `file`, the one of `entry`, read. A first line that names no id that reads is
/// refused.
fn named_key<'f>(entry: &EntryName, file: &'f [u8]) -> Result<Named<'f>, BackendError> {
    let Some(rest) = file.strip_prefix(KEY_LINE.as_bytes()) else {
        return Ok(Named {
            key: None,
            bound: false,
            encrypted: file,
        });
    };
    let line = rest
        .iter()
        .position(|byte| *byte == b'\n')
        .and_then(|end| Some((core::str::from_utf8(&rest[..end]).ok()?, &rest[end + 1..])));
    line.and_then(|(line, encrypted)| {
        let id = line.strip_suffix(BOUND);
        Some(Named {
            key: Some(KeyId::from_text(id.unwrap_or(line))?),
            bound: id.is_some(),
            encrypted,
        })
    })
    .ok_or_else(|| {
        BackendError::Failed(format!(
            "the first line of {} names no key that reads",
            file_of(entry)
        ))
    })
}

/// The first line of the text of a file that is made for `entry`.
fn entry_line(entry: &EntryName) -> String {
    format!("{ENTRY_LINE}{}\n", entry.account())
}

/// The file of age for `entry`, encrypted to `recipient`: the line that names the entry, and
/// `value` after it. The two are written into the encryption one after the other, so no copy of the
/// value is made beside its line.
fn sealed(
    recipient: &x25519::Recipient,
    entry: &EntryName,
    value: &Secret,
) -> Result<Vec<u8>, age::EncryptError> {
    let mut encrypted = Vec::new();
    let mut writer = age::Encryptor::with_recipients(core::iter::once(recipient as _))?
        .wrap_output(&mut encrypted)?;
    writer.write_all(entry_line(entry).as_bytes())?;
    value.expose(|bytes| writer.write_all(bytes))?;
    writer.finish()?;
    Ok(encrypted)
}

/// Takes the line that names `entry` off `text`, the decrypted text of the file that was read for
/// it, so that the value is left. A text that names another entry is refused, and so is one that
/// names none where the first line of the file or its name says that it does (`bound`); a text of
/// a file made before the binding is the value as it is. The words name the entry asked for alone:
/// what the text holds in place of its name could be a part of a value.
fn made_for(entry: &EntryName, bound: bool, text: &mut Vec<u8>) -> Result<(), BackendError> {
    let line = entry_line(entry);
    if text.starts_with(line.as_bytes()) {
        // The bytes move within the one buffer, which is wiped whole when the value drops. What they
        // leave behind their end is wiped where the value is given away (`Secret::into_bytes`).
        text.drain(..line.len());
        return Ok(());
    }
    if bound || text.starts_with(ENTRY_LINE.as_bytes()) {
        return Err(BackendError::Failed(format!(
            "the file in the place of the entry {} was not made for it, as a file moved or copied there from another entry is not, and it is not read: put the file of the entry back from its backup, or rotate the handle",
            entry.text()
        )));
    }
    Ok(())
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
    if entry.keeps_the_file_key() {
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
        let (id, identity) = self.identity()?;
        let encrypted = sealed(&identity.to_public(), entry, value).map_err(|error| {
            BackendError::Failed(format!("the value was not encrypted: {error}"))
        })?;
        let mut file = format!("{KEY_LINE}{id}{BOUND}\n").into_bytes();
        file.extend_from_slice(&encrypted);
        let path = entry.file(&self.folder.files());
        if let Some(parent) = path.parent() {
            self.files
                .folder(parent)
                .map_err(|error| failed("the folder of the file was not made", &error))?;
        }
        self.files
            .write(&path, &file)
            .map_err(|error| failed("the file of the value was not written", &error))?;
        self.remove_before(entry)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        never_its_own_key(entry)?;
        let (file, named_bound) = self.file(entry)?;
        let Named {
            key,
            bound,
            encrypted,
        } = named_key(entry, &file)?;
        let (identities, wrong) = self.readers(entry, key)?;
        let refused = |_| BackendError::Failed(wrong.clone());
        let decryptor = age::Decryptor::new_buffered(encrypted).map_err(refused)?;
        let mut reader = decryptor
            .decrypt(
                identities
                    .iter()
                    .map(|identity| identity as &dyn age::Identity),
            )
            .map_err(refused)?;
        // The value is shorter than its file, so the vector is never grown, and no copy of a part
        // of it is left behind; a read that fails wipes what it read.
        let mut value = Zeroizing::new(Vec::with_capacity(encrypted.len()));
        reader
            .read_to_end(&mut value)
            .map_err(|_| BackendError::Failed(wrong.clone()))?;
        made_for(entry, bound || named_bound, &mut value)?;
        Ok(Secret::new(core::mem::take(&mut *value)))
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        never_its_own_key(entry)?;
        self.files
            .remove(&entry.file(&self.folder.files()))
            .map_err(|error| failed("the file of the value was not removed", &error))
            .and(self.remove_before(entry))
    }
}
