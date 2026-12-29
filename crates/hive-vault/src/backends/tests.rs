use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use age::secrecy::ExposeSecret as _;
use age::x25519;
use hive_core::handle::Handle;

use super::contract::{self, Broken};
use super::file::{BOUND, ENTRY_LINE, FileStore, KEY_LINE, key_id};
use super::memory::MemoryStore;
use super::*;
use crate::folder::scratch::Scratch;
use crate::folder::{Files, PlainFiles, SeededKeys};
use crate::handles::{KeyId, Mark, VaultId};

fn vault() -> VaultId {
    VaultId::of_bytes([29; VaultId::BYTES])
}

fn entry(text: &str) -> EntryName {
    EntryName::new(
        &vault(),
        &Handle::try_from(text.to_owned()).unwrap(),
        &Mark::of_bytes([7; Mark::BYTES]),
    )
}

/// An invented value, which no store holds before a test puts it.
fn invented(len: usize) -> Secret {
    Secret::new((0..len).map(|at| b'a' + (at % 26) as u8).collect())
}

fn file_store(scratch: &Scratch, files: Arc<dyn Files>) -> FileStore {
    FileStore::new(scratch.folder(), files)
}

/// The id of the key that `key.json` of the folder of `scratch` records.
fn recorded(scratch: &Scratch) -> KeyId {
    let text: serde_json::Value =
        serde_json::from_slice(&std::fs::read(scratch.folder().key_record()).unwrap()).unwrap();
    KeyId::from_text(text["key"].as_str().unwrap()).unwrap()
}

/// The entry of the store of the system that keeps the key that the vault of `scratch` records.
fn recorded_entry(scratch: &Scratch) -> EntryName {
    EntryName::file_key(&vault(), recorded(scratch))
}

/// The file of age in a file of a value, after the line that names its key and says that the text
/// names its entry, as `tail -n +2 <file>` gives it, and the id that the line names.
fn age_part(file: &[u8]) -> (KeyId, &[u8]) {
    let rest = file
        .strip_prefix(KEY_LINE.as_bytes())
        .expect("the file names its key");
    let end = rest.iter().position(|b| *b == b'\n').unwrap();
    let id = std::str::from_utf8(&rest[..end])
        .unwrap()
        .strip_suffix(BOUND)
        .expect("the file says that its text names its entry");
    (KeyId::from_text(id).unwrap(), &rest[end + 1..])
}

/// The value in the text of a file of `entry`, after the line that names the entry, as
/// `tail -n +2` gives it.
fn value_part<'t>(text: &'t [u8], entry: &EntryName) -> &'t [u8] {
    text.strip_prefix(format!("{ENTRY_LINE}{}\n", entry.account()).as_bytes())
        .expect("the text names the entry of its file")
}

/// Writes `text` as the one file of `entry`, under the name of a file made before the binding,
/// encrypted to the key in the key file of `scratch`, after the first line `line`.
fn written_as(scratch: &Scratch, entry: &EntryName, line: &str, text: &[u8]) {
    let key = identity_in_text(&std::fs::read(scratch.folder().file_key()).unwrap());
    let mut file = line.as_bytes().to_vec();
    file.extend(age::encrypt(&key.to_public(), text).unwrap());
    let files = scratch.folder().files();
    let path = entry.file_before(&files).expect("the file of a value");
    PlainFiles.folder(path.parent().unwrap()).unwrap();
    PlainFiles.write(&path, &file).unwrap();
    PlainFiles.remove(&entry.file(&files)).unwrap();
}

/// The identity in the text of an identity file of age.
fn identity_in_text(text: &[u8]) -> x25519::Identity {
    std::str::from_utf8(text)
        .unwrap()
        .lines()
        .find(|line| line.starts_with("AGE-SECRET-KEY-1"))
        .unwrap()
        .parse()
        .unwrap()
}

/// The plain files, which refuse to read the file `refused`, as the files of a home refuse a file
/// that another user may read.
#[derive(Default)]
struct RefusingFiles {
    refused: Mutex<Option<PathBuf>>,
}

impl RefusingFiles {
    /// Refuses the file at `path` from now on, or none.
    fn refuse(&self, path: Option<PathBuf>) {
        *self.refused.lock().unwrap() = path;
    }
}

impl Files for RefusingFiles {
    fn folder(&self, path: &Path) -> io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if self.refused.lock().unwrap().as_deref() == Some(path) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "another user may read this file",
            ));
        }
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        PlainFiles.list(folder)
    }
}

#[test]
fn a_secret_shows_no_value_in_debug() {
    let value = invented(30);
    assert_eq!(format!("{value:?}"), "Secret(..)");
    assert_eq!(format!("{:?}", Ok::<_, ()>(&value)), "Ok(Secret(..))");
    assert_eq!(value.len(), 30);
    assert!(!value.is_empty());
    assert!(Secret::new(Vec::new()).is_empty());
}

#[test]
fn the_store_in_memory_keeps_the_contract() {
    assert_eq!(contract::check(&MemoryStore::new(MOST), &vault()), Ok(()));
}

/// A store that keeps a value larger than it says it keeps.
struct KeepsTooMuch(MemoryStore);

impl Backend for KeepsTooMuch {
    fn kind(&self) -> BackendKind {
        self.0.kind()
    }

    fn most(&self) -> usize {
        self.0.most() - 1
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        self.0.put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.0.get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.0.remove(entry)
    }
}

#[test]
fn the_contract_finds_a_store_that_breaks_it_and_leaves_no_entry() {
    let store = KeepsTooMuch(MemoryStore::new(100));
    let broken = contract::check(&store, &vault()).unwrap_err();
    assert_eq!(
        broken,
        Broken {
            step: "refuse a value one byte larger than it keeps, with its limit",
            answer: "it did it".to_owned(),
        }
    );
    for entry in contract::entries(&vault()) {
        assert_eq!(store.get(&entry).unwrap_err(), BackendError::Missing);
    }
}

#[test]
fn the_encrypted_file_keeps_the_contract() {
    let scratch = Scratch::new("file-contract");
    let store = file_store(&scratch, Arc::new(PlainFiles));
    assert_eq!(store.kind(), BackendKind::File);
    assert_eq!(contract::check(&store, &vault()), Ok(()));
}

#[test]
fn the_encrypted_file_reads_with_the_age_library_and_its_key_file() {
    let scratch = Scratch::new("file-age");
    let folder = scratch.folder();
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let value = invented(64);
    let entry = entry("vault:client/reports-db");
    store.put(&entry, &value).unwrap();

    let path = folder
        .files()
        .join("client")
        .join("reports-db.0707070707070707.bound.age");
    assert_eq!(entry.file(&folder.files()), path);
    let file = std::fs::read(&path).unwrap();
    // The first line names the key that the vault records, and the file of age follows it.
    let (named, encrypted) = age_part(&file);
    assert_eq!(named, recorded(&scratch));
    assert!(encrypted.starts_with(b"age-encryption.org/v1\n"));
    let plain = value.expose(<[u8]>::to_vec);
    assert!(
        !encrypted
            .windows(plain.len())
            .any(|part| part == plain.as_slice()),
        "the file does not hold the value in the clear"
    );

    // As `tail -n +2 <file> | age -d -i key.txt | tail -n +2` reads it: the identity file of age,
    // its decryptor, and the value after the line that names the entry.
    let key = std::fs::read(folder.file_key()).unwrap();
    assert_eq!(
        key_id(&identity_in_text(&key)),
        named,
        "the id is the key's"
    );
    assert!(
        key.split(|b| *b == b'\n')
            .any(|line| line.starts_with(b"# public key: age1"))
    );
    let identities = age::IdentityFile::from_buffer(key.as_slice())
        .unwrap()
        .into_identities()
        .unwrap();
    let mut read = Vec::new();
    age::Decryptor::new(encrypted)
        .unwrap()
        .decrypt(identities.iter().map(|identity| identity.as_ref()))
        .unwrap()
        .read_to_end(&mut read)
        .unwrap();
    assert_eq!(value_part(&read, &entry), plain);
}

/// Every file that is moved, copied or swapped onto the name of another entry is refused, in words
/// that name the entry asked for and hold nothing of the other: the file of another handle, the one
/// of the same handle under another mark, as before a rotation, and the key of the matcher. The
/// file of an entry reads again once it is back in its place.
#[test]
fn a_file_in_the_place_of_another_entry_is_refused_and_never_read_as_its_value() {
    let scratch = Scratch::new("file-moved");
    let files = scratch.folder().files();
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let handle = Handle::try_from("vault:client/one".to_owned()).unwrap();
    let entries = [
        entry("vault:client/one"),
        EntryName::new(&vault(), &handle, &Mark::of_bytes([8; Mark::BYTES])),
        entry("vault:client/two"),
        EntryName::matcher(&vault(), KeyId::of_bytes([6; KeyId::BYTES])),
    ];
    for (at, entry) in entries.iter().enumerate() {
        store.put(entry, &invented(40 + at)).unwrap();
    }
    let kept: Vec<Vec<u8>> = entries
        .iter()
        .map(|entry| std::fs::read(entry.file(&files)).unwrap())
        .collect();
    for (to, asked) in entries.iter().enumerate() {
        for (from, other) in entries.iter().enumerate().filter(|(from, _)| *from != to) {
            // As it was written, and with the word taken off its first line.
            let line = format!("{KEY_LINE}{}\n", recorded(&scratch));
            let mut bare = line.into_bytes();
            bare.extend_from_slice(age_part(&kept[from]).1);
            for file in [&kept[from], &bare] {
                std::fs::write(asked.file(&files), file).unwrap();
                match store.get(asked) {
                    Err(BackendError::Failed(why)) => assert!(
                        why.contains(&asked.text())
                            && why.contains("was not made for it")
                            && why.contains("from its backup, or rotate")
                            && !why.contains(other.account()),
                        "the refusal of the file of entry {from} names the entry {to} alone"
                    ),
                    Err(error) => panic!("a moved file is refused in other words: {error}"),
                    Ok(_) => panic!("the file of entry {from} is read as the value of entry {to}"),
                }
            }
        }
        std::fs::write(asked.file(&files), &kept[to]).unwrap();
        assert_eq!(bytes(&store.get(asked).unwrap()), bytes(&invented(40 + to)));
    }
}

/// A file made before the binding, whose first line names its key alone and whose text is the value
/// as it is, reads as before, also where the value holds a line of its own; the next value kept
/// under its entry is bound. A first line that says that the text names its entry, over a text that
/// names none, is refused, and so is one that ends in another word.
#[test]
fn a_file_made_before_the_binding_reads_as_it_is_and_the_next_write_binds_it() {
    let scratch = Scratch::new("file-unbound");
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let entry = entry("vault:client/old");
    store.put(&entry, &invented(20)).unwrap();
    let id = recorded(&scratch);
    let old = b"an invented first line\nand a second";
    written_as(&scratch, &entry, &format!("{KEY_LINE}{id}\n"), old);
    assert_eq!(bytes(&store.get(&entry).unwrap()), old);

    for (line, words) in [
        (format!("{KEY_LINE}{id}{BOUND}\n"), "was not made for it"),
        (format!("{KEY_LINE}{id} other\n"), "names no key that reads"),
    ] {
        written_as(&scratch, &entry, &line, old);
        assert!(
            matches!(
                store.get(&entry),
                Err(BackendError::Failed(why))
                    if why.contains(words)
                        && why.contains(&entry.text())
                        && !why.contains("invented")
            ),
            "a file whose first line is {line:?} is refused"
        );
    }

    store.put(&entry, &invented(21)).unwrap();
    let file = std::fs::read(entry.file(&scratch.folder().files())).unwrap();
    assert_eq!(age_part(&file).0, id);
    assert_eq!(bytes(&store.get(&entry).unwrap()), bytes(&invented(21)));
}

/// A file made before the binding says nothing of its entry, so it is read under the name of such a
/// file alone. In the place of a bound file it is refused, and beside one it is not read, also
/// where the bound file is refused, so an old file of one handle never gives the value of a bound
/// one. Where the bound file is taken away, a file under the older name is read as it always was.
/// The next value of the entry and the removal of the entry take the older file away.
#[test]
fn a_file_made_before_the_binding_is_never_read_for_an_entry_that_has_a_bound_one() {
    let scratch = Scratch::new("file-old-for-bound");
    let files = scratch.folder().files();
    let refusing = Arc::new(RefusingFiles::default());
    let store = file_store(&scratch, refusing.clone());
    let (narrow, wide) = (entry("vault:client/narrow"), entry("vault:client/wide"));
    let (bound, older) = (wide.file(&files), wide.file_before(&files).unwrap());
    let old = b"an invented value of the first";
    store.put(&wide, &invented(40)).unwrap();
    for line in [format!("{KEY_LINE}{}\n", recorded(&scratch)), String::new()] {
        written_as(&scratch, &narrow, &line, old);
        assert_eq!(bytes(&store.get(&narrow).unwrap()), old);
        let from = narrow.file_before(&files).unwrap();
        let kept = std::fs::read(&bound).unwrap();

        // A file whose text names its entry reads under the older name as well, for its entry alone.
        std::fs::rename(&bound, &older).unwrap();
        assert_eq!(bytes(&store.get(&wide).unwrap()), bytes(&invented(40)));
        let of_another = entry("vault:client/other");
        std::fs::copy(&older, of_another.file_before(&files).unwrap()).unwrap();
        assert!(
            matches!(store.get(&of_another), Err(BackendError::Failed(why)) if why.contains("was not made for it"))
        );
        std::fs::remove_file(&older).unwrap();

        std::fs::copy(&from, &bound).unwrap();
        match store.get(&wide) {
            Err(BackendError::Failed(why)) => assert!(
                why.contains(&wide.text())
                    && why.contains("was not made for it")
                    && !why.contains("invented")
                    && !why.contains(narrow.account()),
                "the refusal names the entry asked for alone"
            ),
            Err(_) => panic!("an older file is refused in other words"),
            Ok(_) => panic!("an older file is read in the place of a bound one"),
        }

        std::fs::write(&bound, &kept).unwrap();
        std::fs::copy(&from, &older).unwrap();
        assert_eq!(bytes(&store.get(&wide).unwrap()), bytes(&invented(40)));

        refusing.refuse(Some(bound.clone()));
        assert!(
            matches!(store.get(&wide), Err(BackendError::Failed(why)) if why.contains("another user may read")),
            "a bound file that is refused is not passed over for the older one"
        );
        refusing.refuse(None);

        std::fs::remove_file(&bound).unwrap();
        assert_eq!(bytes(&store.get(&wide).unwrap()), old);

        store.put(&wide, &invented(41)).unwrap();
        assert!(!older.exists(), "a value that is kept leaves no older file");
        std::fs::copy(&from, &older).unwrap();
        store.remove(&wide).unwrap();
        assert!(!bound.exists() && !older.exists());
        assert_eq!(store.get(&wide).err(), Some(BackendError::Missing));
        store.put(&wide, &invented(40)).unwrap();
    }
}

/// A value that begins as the line of an entry does is kept and read whole.
#[test]
fn a_value_that_begins_as_the_line_of_an_entry_is_read_whole() {
    let scratch = Scratch::new("file-line-value");
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let (one, two) = (entry("vault:client/one"), entry("vault:client/two"));
    for named in [&one, &two] {
        let value = format!("{ENTRY_LINE}{}\ninvented", named.account()).into_bytes();
        store.put(&one, &Secret::new(value.clone())).unwrap();
        assert_eq!(bytes(&store.get(&one).unwrap()), value);
    }
}

#[test]
fn a_key_file_that_another_user_may_read_is_refused() {
    let scratch = Scratch::new("file-refused");
    let folder = scratch.folder();
    let files = Arc::new(RefusingFiles::default());
    let store = file_store(&scratch, files.clone());
    let entry = entry("vault:refused");
    store.put(&entry, &invented(20)).unwrap();
    let key = std::fs::read(folder.file_key()).unwrap();

    files.refuse(Some(folder.file_key()));
    for answer in [
        store.get(&entry).map(|_| ()),
        store.put(&entry, &invented(21)),
    ] {
        match answer {
            Err(BackendError::Failed(why)) => {
                assert!(why.contains("another user may read"), "{why}");
            }
            other => panic!("the key file is refused, not {other:?}"),
        }
    }
    assert_eq!(
        std::fs::read(folder.file_key()).unwrap(),
        key,
        "no key is made in place of a refused one"
    );

    files.refuse(None);
    assert_eq!(
        store.get(&entry).unwrap().expose(<[u8]>::to_vec),
        invented(20).expose(<[u8]>::to_vec)
    );
}

#[cfg(unix)]
#[test]
fn a_key_file_that_another_user_may_read_is_refused_by_its_mode() {
    use std::os::unix::fs::PermissionsExt as _;
    let scratch = Scratch::new("file-mode");
    let folder = scratch.folder();
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let entry = entry("vault:by-mode");
    store.put(&entry, &invented(20)).unwrap();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&folder.file_key()), 0o600);
    assert_eq!(mode(&entry.file(&folder.files())), 0o600);

    std::fs::set_permissions(folder.file_key(), std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(
        matches!(store.get(&entry), Err(BackendError::Failed(why)) if why.contains("another user may read"))
    );
}

#[test]
fn a_value_larger_than_the_store_keeps_is_refused_with_its_limit() {
    let scratch = Scratch::new("file-large");
    let folder = scratch.folder();
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let entry = entry("vault:large");
    assert_eq!(store.most(), MOST);
    assert_eq!(
        store.put(&entry, &invented(MOST + 1)),
        Err(BackendError::TooLarge { most: MOST })
    );
    assert!(!folder.file_key().exists(), "a refused value makes no key");
    assert!(!entry.file(&folder.files()).exists());
    assert_eq!(
        BackendError::TooLarge { most: MOST }.to_string(),
        "the store keeps at most 65536 bytes in one entry"
    );

    let small = MemoryStore::new(16);
    assert_eq!(
        small.put(&entry, &invented(17)),
        Err(BackendError::TooLarge { most: 16 })
    );
}

#[test]
fn a_file_that_names_another_key_than_the_vault_records_is_refused_with_its_cause() {
    let (one, two) = (Scratch::new("file-one"), Scratch::new("file-two"));
    let entry = entry("vault:moved");
    file_store(&one, Arc::new(PlainFiles))
        .put(&entry, &invented(30))
        .unwrap();
    let other = file_store(&two, Arc::new(PlainFiles));
    other.put(&entry, &invented(31)).unwrap();
    let (from, to) = (
        entry.file(&one.folder().files()),
        entry.file(&two.folder().files()),
    );
    let theirs = std::fs::read(&from).unwrap();
    std::fs::copy(&from, &to).unwrap();
    let (ids, mine) = (
        [recorded(&one).to_string(), recorded(&two).to_string()],
        "the vault records the key",
    );
    match other.get(&entry) {
        Err(BackendError::Failed(why)) => assert!(
            why.contains("names the key")
                && why.contains(mine)
                && ids.iter().all(|id| why.contains(id.as_str()))
                && why.contains(&entry.text())
                && !why.contains("does not decrypt"),
            "the refusal names both keys, and is no decryption that failed"
        ),
        Err(_) => panic!("a file that names another key is refused in other words"),
        Ok(_) => panic!("a file that names another key is read"),
    }

    // A file that names the key recorded and was encrypted under another does not decrypt.
    let (_, age) = age_part(&theirs);
    let mut forged = format!("{KEY_LINE}{}{BOUND}\n", recorded(&two)).into_bytes();
    forged.extend_from_slice(age);
    std::fs::write(&to, &forged).unwrap();
    assert!(matches!(
        other.get(&entry),
        Err(BackendError::Failed(why)) if why.contains("does not decrypt with the key that it names") && why.contains(&entry.text())
    ));

    // A file that names a key while the vault records none says that the record is missing.
    std::fs::remove_file(two.folder().key_record()).unwrap();
    assert!(matches!(
        other.get(&entry),
        Err(BackendError::Failed(why)) if why.contains("records no key") && why.contains("key.json") && why.contains(&entry.text())
    ));
}

#[test]
fn a_value_in_a_file_without_its_key_file_is_said_and_no_key_is_made() {
    let scratch = Scratch::new("file-no-key");
    let folder = scratch.folder();
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let entry = entry("vault:keyless");
    store.put(&entry, &invented(30)).unwrap();
    std::fs::remove_file(folder.file_key()).unwrap();
    assert!(matches!(
        store.get(&entry),
        Err(BackendError::Failed(why)) if why.contains("missing") && why.contains("key file")
    ));
    assert!(!folder.file_key().exists());
}

#[test]
fn the_backends_take_the_file_where_the_system_has_no_store() {
    let scratch = Scratch::new("backends");
    let none = Backends {
        system: Err(BackendError::Unavailable("no session bus".to_owned())),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    assert_eq!(none.default_kind(), BackendKind::File);
    assert_eq!(
        none.of(BackendKind::File).unwrap().kind(),
        BackendKind::File
    );
    assert_eq!(
        none.of(BackendKind::System).err(),
        Some(BackendError::Unavailable("no session bus".to_owned()))
    );

    let both = Backends {
        system: Ok(Box::new(MemoryStore::new(MOST))),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    assert_eq!(both.default_kind(), BackendKind::System);
    assert_eq!(
        both.of(BackendKind::System).unwrap().kind(),
        BackendKind::System
    );
}

#[test]
fn a_store_that_refused_at_the_opening_is_never_traded_for_the_file() {
    let scratch = Scratch::new("refused");
    let refused = BackendError::Failed("the credential store answered the error 5".to_owned());
    let backends = Backends {
        system: Err(refused.clone()),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    assert_eq!(backends.default_kind(), BackendKind::System);
    assert_eq!(
        backends.of(backends.default_kind()).err(),
        Some(refused.clone())
    );
    let keys = SeededKeys::new(61);
    assert_eq!(
        backends.matcher_key(&vault(), None, &keys, true).err(),
        Some(refused.clone())
    );
    assert_eq!(
        backends.matcher_key(&vault(), None, &keys, false).err(),
        Some(refused)
    );
    assert!(
        !scratch.folder().files().exists(),
        "nothing went to the file"
    );
    assert!(!scratch.folder().file_key().exists());
}

/// The bytes of a value, to compare.
fn bytes(value: &Secret) -> Vec<u8> {
    value.expose(<[u8]>::to_vec)
}

/// The nonce of the payload of a file of age, the 16 bytes after the line of the MAC of its
/// header, and the payload after it.
fn nonce_and_payload(file: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let mac = file
        .windows(5)
        .position(|part| part == b"\n--- ")
        .expect("the header ends with its MAC");
    let end = mac + 1 + file[mac + 1..].iter().position(|b| *b == b'\n').unwrap() + 1;
    (file[end..end + 16].to_vec(), file[end + 16..].to_vec())
}

#[test]
fn a_file_changed_in_any_byte_cut_or_grown_is_refused_and_never_read_as_a_value() {
    let scratch = Scratch::new("file-tamper");
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let entry = entry("vault:tampered");
    store.put(&entry, &invented(100)).unwrap();
    let path = entry.file(&scratch.folder().files());
    let file = std::fs::read(&path).unwrap();
    let mut changed = Vec::new();
    for at in 0..file.len() {
        for bit in [0x01, 0x80] {
            let mut one = file.clone();
            one[at] ^= bit;
            changed.push(one);
        }
    }
    changed.extend((0..file.len()).map(|len| file[..len].to_vec()));
    let mut grown = file.clone();
    grown.push(0);
    changed.push(grown);

    for (case, bytes) in changed.iter().enumerate() {
        std::fs::write(&path, bytes).unwrap();
        assert!(
            matches!(store.get(&entry), Err(BackendError::Failed(_))),
            "case {case} of {} is refused",
            changed.len()
        );
    }
    std::fs::write(&path, &file).unwrap();
    assert_eq!(bytes(&store.get(&entry).unwrap()), bytes(&invented(100)));
}

#[test]
fn each_write_draws_a_new_nonce_and_a_new_payload() {
    let scratch = Scratch::new("file-nonce");
    let files = scratch.folder().files();
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let (one, two) = (entry("vault:nonce/one"), entry("vault:nonce/two"));
    let mut written = Vec::new();
    for entry in [&one, &one, &two] {
        store.put(entry, &invented(100)).unwrap();
        written.push(nonce_and_payload(
            &std::fs::read(entry.file(&files)).unwrap(),
        ));
    }
    for (a, b) in [(0, 1), (0, 2), (1, 2)] {
        assert_ne!(
            written[a].0, written[b].0,
            "writes {a} and {b} share a nonce"
        );
        assert_ne!(
            written[a].1, written[b].1,
            "writes {a} and {b} share a payload"
        );
    }
}

#[test]
fn a_put_without_the_key_file_while_files_hold_values_is_refused_and_makes_no_key() {
    let scratch = Scratch::new("file-lost-key");
    let folder = scratch.folder();
    let store = file_store(&scratch, Arc::new(PlainFiles));
    let kept = entry("vault:deep/kept");
    store.put(&kept, &invented(30)).unwrap();
    let encrypted = std::fs::read(kept.file(&folder.files())).unwrap();
    std::fs::remove_file(folder.file_key()).unwrap();

    for put in [&kept, &entry("vault:other")] {
        match store.put(put, &invented(31)) {
            Err(BackendError::Failed(why)) => {
                assert!(
                    why.contains("backup") && why.contains("key file"),
                    "the refusal names the backup and the key file"
                );
            }
            other => panic!("a put without the key is refused, not {other:?}"),
        }
    }
    assert!(!folder.file_key().exists(), "no key is made");
    assert_eq!(
        std::fs::read(kept.file(&folder.files())).unwrap(),
        encrypted
    );
    assert!(!entry("vault:other").file(&folder.files()).exists());
}

/// The plain files, where another writer makes the key file of the folder of `other` between the
/// read that finds none and the write of a new one.
struct RacingFiles {
    other: FileStore,
}

impl Files for RacingFiles {
    fn folder(&self, path: &Path) -> io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        if path.ends_with("key.txt") && !path.exists() {
            self.other
                .put(&entry("vault:first"), &invented(10))
                .unwrap();
        }
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        PlainFiles.list(folder)
    }
}

#[test]
fn a_key_made_by_a_second_writer_never_replaces_the_first() {
    let scratch = Scratch::new("file-race");
    let folder = scratch.folder();
    let racing = RacingFiles {
        other: file_store(&scratch, Arc::new(PlainFiles)),
    };
    let store = file_store(&scratch, Arc::new(racing));
    let late = entry("vault:late");
    store.put(&late, &invented(20)).unwrap();
    let key = std::fs::read(folder.file_key()).unwrap();

    let plain = file_store(&scratch, Arc::new(PlainFiles));
    assert_eq!(
        bytes(&plain.get(&entry("vault:first")).unwrap()),
        bytes(&invented(10))
    );
    assert_eq!(bytes(&plain.get(&late).unwrap()), bytes(&invented(20)));
    assert_eq!(std::fs::read(folder.file_key()).unwrap(), key);
}

/// The plain files, where another writer of the store records its key and keeps a value between
/// the first read of `key.json`, which finds none, and the rest of the put.
struct StaleRecord {
    other: FileStore,
    first: AtomicBool,
}

impl Files for StaleRecord {
    fn folder(&self, path: &Path) -> io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        if path.ends_with("key.json") && self.first.swap(false, Ordering::SeqCst) {
            assert!(self.other.put(&entry("vault:first"), &invented(10)).is_ok());
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        PlainFiles.list(folder)
    }
}

/// A writer that read no record, and finds no key it may take while the folder holds a file,
/// reads the record again, as another writer records its key before it writes a file: it keeps
/// its value under the key recorded since, and is not told that the key is lost.
#[test]
fn a_writer_whose_first_read_of_the_record_is_stale_takes_the_key_recorded_since() {
    let scratch = Scratch::new("file-stale-record");
    let keeper = Arc::new(MemoryStore::new(MOST));
    let keeping = |files: Arc<dyn Files>| {
        file_store(&scratch, files).keeping_its_key_in(Ok(keeper.clone()), &vault())
    };
    let store = keeping(Arc::new(StaleRecord {
        other: keeping(Arc::new(PlainFiles)),
        first: AtomicBool::new(true),
    }));
    let late = entry("vault:late");
    assert!(
        store.put(&late, &invented(20)).is_ok(),
        "the writer takes the key recorded since its first read"
    );
    let plain = keeping(Arc::new(PlainFiles));
    for (kept, value) in [(entry("vault:first"), invented(10)), (late, invented(20))] {
        assert_eq!(
            plain.get(&kept).map(|value| bytes(&value)).ok(),
            Some(bytes(&value))
        );
    }
    assert_eq!(keeper.names(), [recorded_entry(&scratch).text()]);
}

/// A store of the system that says it kept an entry, holds none, and does not remove it.
struct Stuck;

impl Backend for Stuck {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, _: &EntryName, _: &Secret) -> Result<(), BackendError> {
        Ok(())
    }

    fn get(&self, _: &EntryName) -> Result<Secret, BackendError> {
        Err(BackendError::Missing)
    }

    fn remove(&self, _: &EntryName) -> Result<(), BackendError> {
        Err(BackendError::Failed(
            "the store of the test removes nothing".to_owned(),
        ))
    }
}

/// A key that a writer made and does not use, in an entry that the store does not remove, is
/// said with the name of that entry, which a person then removes with the tool of the store.
#[test]
fn a_key_that_the_store_does_not_remove_is_said_with_its_entry() {
    let scratch = Scratch::new("key-stuck");
    let store = file_store(&scratch, Arc::new(PlainFiles))
        .keeping_its_key_in(Ok(Arc::new(Stuck)), &vault());
    let prefix = format!("hive/{}/file-key.", vault().as_str());
    assert!(matches!(
        store.put(&entry("vault:client/stuck"), &invented(8)),
        Err(BackendError::Failed(why))
            if why.contains("did not keep") && why.contains(&prefix) && why.contains("not removed")
    ));
    assert!(
        !scratch.folder().key_record().exists(),
        "no key is recorded"
    );
}

/// A store of the system that keeps its entries, removes none, and refuses each write after it was
/// asked for one where `refuses` is set.
struct Unremoved {
    kept: MemoryStore,
    refuses: bool,
}

impl Backend for Unremoved {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        self.kept.put(entry, value)?;
        if self.refuses {
            return Err(BackendError::Failed(
                "the store of the test refuses the write".to_owned(),
            ));
        }
        Ok(())
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.kept.get(entry)
    }

    fn remove(&self, _: &EntryName) -> Result<(), BackendError> {
        Err(BackendError::Failed(
            "the store of the test removes nothing".to_owned(),
        ))
    }
}

/// So it is where another command holds the lock as the writer records its key, and for a key of
/// the matcher whose write the store refused after it was made.
#[test]
fn a_key_left_by_a_held_lock_or_a_refused_write_is_said_with_its_entry() {
    let scratch = Scratch::new("key-left");
    let store = file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(
        Ok(Arc::new(Unremoved {
            kept: MemoryStore::new(MOST),
            refuses: false,
        })),
        &vault(),
    );
    PlainFiles.folder(scratch.folder().root()).unwrap();
    let held = scratch.folder().lock().unwrap();
    let answer = store.put(&entry("vault:client/late"), &invented(8));
    drop(held);
    let prefix = format!("hive/{}/file-key.", vault().as_str());
    assert!(
        matches!(&answer, Err(BackendError::Failed(why)) if why.contains(&prefix) && why.contains("not removed")),
        "a key made while another command held the lock: {answer:?}"
    );

    let backends = Backends {
        system: Ok(Box::new(Unremoved {
            kept: MemoryStore::new(MOST),
            refuses: true,
        })),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    let answer = backends
        .matcher_key(&vault(), None, &SeededKeys::new(4), true)
        .map(|_| ());
    let prefix = format!("hive/{}/matcher.", vault().as_str());
    assert!(
        matches!(&answer, Err(BackendError::Failed(why))
            if why.contains("refuses the write") && why.contains(&prefix) && why.contains("not removed")),
        "a key of the matcher whose write was refused: {answer:?}"
    );
}

#[test]
fn writers_without_the_lock_never_lose_a_value_or_the_key() {
    let scratch = Scratch::new("file-threads");
    let store = file_store(&scratch, Arc::new(PlainFiles));
    // Once the key is recorded, no writer of a value takes the lock (`race` holds the first).
    store
        .put(&entry("vault:thread/first"), &invented(19))
        .unwrap();
    let entries: Vec<EntryName> = (0..6)
        .map(|at| entry(&format!("vault:thread/t{at}")))
        .collect();
    std::thread::scope(|threads| {
        for (at, entry) in entries.iter().enumerate() {
            let store = &store;
            threads.spawn(move || {
                for _ in 0..5 {
                    store.put(entry, &invented(20 + at)).unwrap();
                }
            });
        }
    });
    for (at, entry) in entries.iter().enumerate() {
        assert_eq!(bytes(&store.get(entry).unwrap()), bytes(&invented(20 + at)));
    }
}

/// A store of the system that would ask the person for a yes to read, and keeps what it is given,
/// which `kept` says.
struct Asking {
    kept: Arc<AtomicBool>,
}

impl Backend for Asking {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, _: &EntryName, _: &Secret) -> Result<(), BackendError> {
        self.kept.store(true, Ordering::Relaxed);
        Ok(())
    }

    fn get(&self, _: &EntryName) -> Result<Secret, BackendError> {
        Err(BackendError::Asks)
    }

    fn remove(&self, _: &EntryName) -> Result<(), BackendError> {
        Err(BackendError::Asks)
    }
}

#[test]
fn the_key_of_the_matcher_is_kept_as_a_value_in_an_entry_that_no_handle_names() {
    let keys = SeededKeys::new(59);
    let before = EntryName::matcher_without_id(&vault());
    assert_eq!(before.text(), format!("hive/{}/matcher", vault().as_str()));
    assert_eq!(before.handle(), None);

    // Where no store of the system answers: in the encrypted file, never in a plain file.
    let scratch = Scratch::new("matcher-file");
    let folder = scratch.folder();
    let file = Backends {
        system: Err(BackendError::Unavailable("no session bus".to_owned())),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    assert_eq!(
        file.matcher_key(&vault(), None, &keys, false).unwrap_err(),
        BackendError::Missing
    );
    let made = file.matcher_key(&vault(), None, &keys, true).unwrap();
    assert!(made.made, "the key is made");
    let id = made.entry.key_id().expect("its entry is named by its id");
    let made = bytes(&made.key);
    assert_eq!(made.len(), MATCHER_KEY);
    let mut array = [0; MATCHER_KEY];
    array.copy_from_slice(&made);
    assert_eq!(
        id,
        KeyId::of_bytes(crate::matcher::MatchKey::from_bytes(array).id())
    );
    let matcher = EntryName::matcher(&vault(), id);
    assert_eq!(
        matcher.text(),
        format!("hive/{}/matcher.{id}", vault().as_str())
    );
    for make in [true, false] {
        let read = file.matcher_key(&vault(), Some(id), &keys, make).unwrap();
        assert_eq!(
            (bytes(&read.key), read.made, read.entry.clone()),
            (made.clone(), false, matcher.clone())
        );
    }
    let kept = folder.files().join(format!("matcher.{id}.key.age"));
    assert_eq!(matcher.file(&folder.files()), kept);
    let file = std::fs::read(&kept).unwrap();
    let (_, age) = age_part(&file);
    assert!(age.starts_with(b"age-encryption.org/v1\n"));
    let mut plain = vec![
        folder.id_file(),
        folder.book(),
        folder.known(),
        folder.file_key(),
        folder.key_record(),
        kept,
    ];
    plain.push(folder.root().join("matcher.key"));
    for path in plain {
        if let Ok(held) = std::fs::read(&path) {
            assert!(
                !held.windows(made.len()).any(|part| part == made.as_slice()),
                "{path:?}"
            );
        }
    }

    // Where one answers: in it, and never in the file.
    let other = Scratch::new("matcher-system");
    let system = Backends {
        system: Ok(Box::new(MemoryStore::new(MOST))),
        file: Box::new(file_store(&other, Arc::new(PlainFiles))),
    };
    let made = system.matcher_key(&vault(), None, &keys, true).unwrap();
    let held = system
        .of(BackendKind::System)
        .unwrap()
        .get(&made.entry)
        .unwrap();
    assert_eq!(bytes(&held), bytes(&made.key));
    assert!(!made.entry.file(&other.folder().files()).exists());
    assert!(!other.folder().file_key().exists());

    // A second key made where none is read is made in an entry of its own, beside the first, and
    // forgetting it leaves the first.
    let second = system.matcher_key(&vault(), None, &keys, true).unwrap();
    assert!(second.made);
    assert_ne!(second.entry, made.entry, "a key never replaces a key");
    system.forget_matcher_key(&second.entry).unwrap();
    assert_eq!(
        system
            .of(BackendKind::System)
            .unwrap()
            .get(&second.entry)
            .err(),
        Some(BackendError::Missing)
    );
    assert_eq!(
        bytes(
            &system
                .matcher_key(&vault(), made.entry.key_id(), &keys, false)
                .unwrap()
                .key
        ),
        bytes(&made.key)
    );

    // A key kept in the entry without an id, by a build before the ids, is read, also after the
    // id of another key that is missing; a key that is in the entry of its id comes first.
    let legacy = Secret::new(vec![5; MATCHER_KEY]);
    system
        .of(BackendKind::System)
        .unwrap()
        .put(&before, &legacy)
        .unwrap();
    let missing = KeyId::of_bytes([1; KeyId::BYTES]);
    for recorded in [None, Some(missing)] {
        let read = system
            .matcher_key(&vault(), recorded, &keys, false)
            .unwrap();
        assert_eq!(
            (bytes(&read.key), read.made, read.entry.clone()),
            (bytes(&legacy), false, before.clone())
        );
    }
    assert_eq!(
        bytes(
            &system
                .matcher_key(&vault(), made.entry.key_id(), &keys, false)
                .unwrap()
                .key
        ),
        bytes(&made.key)
    );
}

/// The encrypted file is asked as well as the store of the system: a key that was made while no store
/// of the system answered is in the file. The entry without an id goes only where the caller says so.
#[test]
fn a_key_that_another_replaced_leaves_each_store_that_answers() {
    let scratch = Scratch::new("matcher-replaced");
    let backends = Backends {
        system: Ok(Box::new(MemoryStore::new(MOST))),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    let id = KeyId::of_bytes([1; KeyId::BYTES]);
    let entries = [
        EntryName::matcher(&vault(), id),
        EntryName::matcher_without_id(&vault()),
    ];
    let kinds = [BackendKind::System, BackendKind::File];
    for kind in kinds {
        for entry in &entries {
            let store = backends.of(kind).unwrap();
            store.put(entry, &invented(MATCHER_KEY)).unwrap();
        }
    }
    let there = |entry: &EntryName| {
        kinds.map(|kind| match backends.of(kind).unwrap().get(entry) {
            Ok(_) => true,
            Err(BackendError::Missing) => false,
            Err(error) => panic!("{kind:?}: {error}"),
        })
    };
    assert_eq!(entries.each_ref().map(there), [[true, true], [true, true]]);
    let answer = backends.forget_replaced_key(&vault(), id, false);
    assert_eq!(answer, Ok(()));
    assert_eq!(
        entries.each_ref().map(there),
        [[false, false], [true, true]]
    );
    let answer = backends.forget_replaced_key(&vault(), id, true);
    assert_eq!(answer, Ok(()));
    assert_eq!(
        entries.each_ref().map(there),
        [[false, false], [false, false]]
    );
}

#[test]
fn a_key_of_the_matcher_that_is_not_read_is_said_and_none_is_made() {
    let keys = SeededKeys::new(60);
    let scratch = Scratch::new("matcher-asks");
    let kept = Arc::new(AtomicBool::new(false));
    let asking = Backends {
        system: Ok(Box::new(Asking { kept: kept.clone() })),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    assert_eq!(
        asking.matcher_key(&vault(), None, &keys, true).unwrap_err(),
        BackendError::Asks
    );
    assert!(!scratch.folder().files().exists());
    assert!(!kept.load(Ordering::Relaxed), "no key is made in its place");

    // A key in the file that is cut is not taken, and no key is made over it.
    let short = Backends {
        system: Err(BackendError::Unavailable("no session bus".to_owned())),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    let matcher = EntryName::matcher_without_id(&vault());
    short
        .file
        .put(&matcher, &invented(MATCHER_KEY - 1))
        .unwrap();
    assert!(matches!(
        short.matcher_key(&vault(), None, &keys, true),
        Err(BackendError::Failed(why)) if why.contains("32 bytes")
    ));
    assert_eq!(
        bytes(&short.file.get(&matcher).unwrap()),
        bytes(&invented(MATCHER_KEY - 1))
    );
}

/// The identity in the text of a key, as age reads an identity file.
fn identities_of(text: &[u8]) -> Vec<Box<dyn age::Identity>> {
    age::IdentityFile::from_buffer(text)
        .unwrap()
        .into_identities()
        .unwrap()
}

#[test]
fn the_encrypted_file_keeps_its_key_in_the_store_of_the_system_and_writes_no_key_file() {
    let scratch = Scratch::new("key-kept");
    let folder = scratch.folder();
    let keeper = Arc::new(MemoryStore::new(MOST));
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());
    let value = invented(48);
    let kept = entry("vault:client/kept");
    store.put(&kept, &value).unwrap();
    assert_eq!(bytes(&store.get(&kept).unwrap()), bytes(&value));
    assert!(!folder.file_key().exists(), "no plain key file");
    assert!(!recorded_entry(&scratch).file(&folder.files()).exists());

    // The store keeps an identity file of age in the entry named by the id that the vault
    // records, which reads the file as `age -d` reads it after its first line: the line that
    // names the entry, and the value.
    let key = bytes(&keeper.get(&recorded_entry(&scratch)).unwrap());
    assert_eq!(key_id(&identity_in_text(&key)), recorded(&scratch));
    assert_eq!(keeper.names(), [recorded_entry(&scratch).text()]);
    let file = std::fs::read(kept.file(&folder.files())).unwrap();
    let (named, age) = age_part(&file);
    assert_eq!(named, recorded(&scratch));
    let mut read = Vec::new();
    age::Decryptor::new(age)
        .unwrap()
        .decrypt(identities_of(&key).iter().map(AsRef::as_ref))
        .unwrap()
        .read_to_end(&mut read)
        .unwrap();
    assert_eq!(value_part(&read, &kept), bytes(&value));

    // A second value is encrypted to the same key: no key replaces it.
    store
        .put(&entry("vault:client/other"), &invented(5))
        .unwrap();
    assert_eq!(bytes(&keeper.get(&recorded_entry(&scratch)).unwrap()), key);
    assert_eq!(keeper.names(), [recorded_entry(&scratch).text()]);
}

#[test]
fn a_key_file_made_before_the_store_is_kept_and_no_key_is_made_beside_it() {
    let scratch = Scratch::new("key-before");
    let folder = scratch.folder();
    let first = entry("vault:client/first");
    file_store(&scratch, Arc::new(PlainFiles))
        .put(&first, &invented(7))
        .unwrap();
    let key_file = std::fs::read(folder.file_key()).unwrap();

    let keeper = Arc::new(MemoryStore::new(MOST));
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());
    let second = entry("vault:client/second");
    store.put(&second, &invented(9)).unwrap();
    assert_eq!(
        keeper.names(),
        Vec::<String>::new(),
        "no key is made in the store beside the key file"
    );
    assert_eq!(recorded(&scratch), key_id(&identity_in_text(&key_file)));
    assert_eq!(std::fs::read(folder.file_key()).unwrap(), key_file);
    assert_eq!(bytes(&store.get(&first).unwrap()), bytes(&invented(7)));
    assert_eq!(bytes(&store.get(&second).unwrap()), bytes(&invented(9)));
}

/// Writes `value` as a build before the ids wrote the file of `entry`: the file of age alone,
/// encrypted to `identity`.
fn written_before_the_ids(
    scratch: &Scratch,
    entry: &EntryName,
    identity: &x25519::Identity,
    value: &[u8],
) {
    let files = scratch.folder().files();
    let path = entry
        .file_before(&files)
        .unwrap_or_else(|| entry.file(&files));
    PlainFiles.folder(path.parent().unwrap()).unwrap();
    PlainFiles
        .write(&path, &age::encrypt(&identity.to_public(), value).unwrap())
        .unwrap();
}

/// The text of an identity file of age of `identity`.
fn identity_file(identity: &x25519::Identity) -> Secret {
    Secret::new(format!("{}\n", identity.to_string().expose_secret()).into_bytes())
}

/// A vault of the key file made before the ids: its files read as they are, a read records
/// nothing, and the first value that it keeps after the change records the id of its key file,
/// under which the new file is encrypted and which it names. The key file stays as it is.
#[test]
fn a_key_file_made_before_the_ids_reads_and_is_recorded_at_the_first_value() {
    let scratch = Scratch::new("key-file-before-ids");
    let folder = scratch.folder();
    let made = x25519::Identity::generate();
    PlainFiles.folder(folder.root()).unwrap();
    PlainFiles
        .create(
            &folder.file_key(),
            identity_file(&made).expose(<[u8]>::to_vec).as_slice(),
        )
        .unwrap();
    let key_file = std::fs::read(folder.file_key()).unwrap();
    let old = entry("vault:client/old");
    written_before_the_ids(&scratch, &old, &made, b"an invented old value");

    let store = file_store(&scratch, Arc::new(PlainFiles));
    assert_eq!(bytes(&store.get(&old).unwrap()), b"an invented old value");
    assert!(!folder.key_record().exists(), "a read records nothing");

    let new = entry("vault:client/new");
    store.put(&new, &invented(17)).unwrap();
    assert_eq!(
        recorded(&scratch),
        key_id(&made),
        "the key made before is recorded"
    );
    let (named, _) = age_part(&std::fs::read(new.file(&folder.files())).unwrap());
    assert_eq!(named, key_id(&made));
    assert_eq!(bytes(&store.get(&old).unwrap()), b"an invented old value");
    assert_eq!(bytes(&store.get(&new).unwrap()), bytes(&invented(17)));
    assert_eq!(std::fs::read(folder.file_key()).unwrap(), key_file);
}

/// A vault whose store of the system kept the key in the entry without an id, made before the
/// ids, with files made under it and under a key file beside it: every file reads, with every key
/// that has no id; the first value that it keeps after the change records the key of the store,
/// as the key that a new file was encrypted to before, and no entry named by an id is made. A
/// reader of the key file alone reads the files of the key file.
#[test]
fn a_key_of_the_store_made_before_the_ids_reads_and_is_recorded_at_the_first_value() {
    let scratch = Scratch::new("key-store-before-ids");
    let under_the_file = entry("vault:client/under-the-file");
    let in_file = x25519::Identity::generate();
    PlainFiles.folder(scratch.folder().root()).unwrap();
    PlainFiles
        .create(
            &scratch.folder().file_key(),
            identity_file(&in_file).expose(<[u8]>::to_vec).as_slice(),
        )
        .unwrap();
    written_before_the_ids(
        &scratch,
        &under_the_file,
        &in_file,
        b"an invented value of the file",
    );

    let keeper = Arc::new(MemoryStore::new(MOST));
    let in_store = x25519::Identity::generate();
    let before = EntryName::file_key_without_id(&vault());
    keeper.put(&before, &identity_file(&in_store)).unwrap();
    let under_the_store = entry("vault:client/under-the-store");
    written_before_the_ids(
        &scratch,
        &under_the_store,
        &in_store,
        b"an invented value of the store",
    );
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());
    for (entry, value) in [
        (&under_the_file, b"an invented value of the file".as_slice()),
        (
            &under_the_store,
            b"an invented value of the store".as_slice(),
        ),
    ] {
        assert_eq!(bytes(&store.get(entry).unwrap()), value);
    }
    assert!(
        !scratch.folder().key_record().exists(),
        "a read records nothing"
    );

    let new = entry("vault:client/new");
    store.put(&new, &invented(13)).unwrap();
    assert_eq!(recorded(&scratch), key_id(&in_store));
    assert_eq!(keeper.names(), [before.text()], "the key stays where it is");
    let mut read = Vec::new();
    let file = std::fs::read(new.file(&scratch.folder().files())).unwrap();
    age::Decryptor::new(age_part(&file).1)
        .unwrap()
        .decrypt(std::iter::once(&in_store as &dyn age::Identity))
        .unwrap()
        .read_to_end(&mut read)
        .unwrap();
    assert_eq!(value_part(&read, &new), bytes(&invented(13)));
    for (entry, value) in [
        (&under_the_file, b"an invented value of the file".as_slice()),
        (
            &under_the_store,
            b"an invented value of the store".as_slice(),
        ),
    ] {
        assert_eq!(bytes(&store.get(entry).unwrap()), value);
    }
    assert_eq!(
        bytes(
            &file_store(&scratch, Arc::new(PlainFiles))
                .get(&under_the_file)
                .unwrap()
        ),
        b"an invented value of the file"
    );
}

#[test]
fn a_store_that_asks_for_the_key_is_the_answer_and_no_key_is_made() {
    let scratch = Scratch::new("key-asks");
    let kept = Arc::new(AtomicBool::new(false));
    let store = file_store(&scratch, Arc::new(PlainFiles))
        .keeping_its_key_in(Ok(Arc::new(Asking { kept: kept.clone() })), &vault());
    let entry = entry("vault:client/asks");
    assert_eq!(store.put(&entry, &invented(3)), Err(BackendError::Asks));
    assert!(!kept.load(Ordering::Relaxed), "no key is made in the store");
    assert!(!scratch.folder().file_key().exists(), "nor in a key file");
    assert!(!entry.file(&scratch.folder().files()).exists());
}

#[test]
fn the_encrypted_file_never_keeps_its_own_key() {
    let id = KeyId::of_bytes([3; KeyId::BYTES]);
    let scratch = Scratch::new("key-own");
    let store = file_store(&scratch, Arc::new(PlainFiles));
    for (key, name, file) in [
        (
            EntryName::file_key(&vault(), id),
            format!("file-key.{id}"),
            format!("file.{id}.key.age"),
        ),
        (
            EntryName::file_key_without_id(&vault()),
            "file-key".to_owned(),
            "file.key.age".to_owned(),
        ),
    ] {
        assert_eq!(key.text(), format!("hive/{}/{name}", vault().as_str()));
        assert_eq!(key.handle(), None);
        assert_eq!(
            key.file(&scratch.folder().files()),
            scratch.folder().files().join(file)
        );
        for answer in [
            store.put(&key, &invented(3)),
            store.get(&key).map(|_| ()),
            store.remove(&key),
        ] {
            assert!(
                matches!(answer, Err(BackendError::Failed(ref why)) if why.contains("its own key")),
                "{answer:?}"
            );
        }
    }
    assert!(!scratch.folder().file_key().exists());
    assert!(!scratch.folder().key_record().exists());
}

#[test]
fn the_encrypted_file_that_keeps_its_key_in_the_store_keeps_the_contract() {
    let scratch = Scratch::new("key-contract");
    let keeper = Arc::new(MemoryStore::new(MOST));
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());
    assert_eq!(contract::check(&store, &vault()), Ok(()));
    assert!(keeper.get(&recorded_entry(&scratch)).is_ok());
    assert!(!scratch.folder().file_key().exists());
}

#[test]
fn the_key_is_a_key_file_only_where_no_store_of_the_system_answers_or_the_node_has_none() {
    for (name, why) in [
        (
            "key-unavailable",
            BackendError::Unavailable("no session bus".to_owned()),
        ),
        (
            "key-no-store",
            BackendError::NoStore("the settings name none".to_owned()),
        ),
    ] {
        let scratch = Scratch::new(name);
        let store = file_store(&scratch, Arc::new(PlainFiles))
            .keeping_its_key_in(Err(why.clone()), &vault());
        let entry = entry("vault:client/unavailable");
        assert_eq!(store.put(&entry, &invented(21)), Ok(()), "{why:?}");
        assert!(scratch.folder().file_key().exists(), "{why:?}");
        assert_eq!(bytes(&store.get(&entry).unwrap()), bytes(&invented(21)));
    }
}

#[test]
fn a_store_that_refused_at_the_opening_is_the_answer_for_the_key_and_no_key_file_is_made() {
    let scratch = Scratch::new("key-refused");
    let refused = BackendError::Failed("the credential store answered the error 5".to_owned());
    let store = file_store(&scratch, Arc::new(PlainFiles))
        .keeping_its_key_in(Err(refused.clone()), &vault());
    let entry = entry("vault:client/refused");
    assert_eq!(store.put(&entry, &invented(3)), Err(refused.clone()));
    assert!(!scratch.folder().file_key().exists(), "no key file");
    assert!(!entry.file(&scratch.folder().files()).exists());

    // A key file made before is not read in place of the store that refused.
    file_store(&scratch, Arc::new(PlainFiles))
        .put(&entry, &invented(4))
        .unwrap();
    assert_eq!(store.get(&entry).err(), Some(refused));
}

/// A store of the system that says it kept an entry and holds none.
struct Forgetting;

impl Backend for Forgetting {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, _: &EntryName, _: &Secret) -> Result<(), BackendError> {
        Ok(())
    }

    fn get(&self, _: &EntryName) -> Result<Secret, BackendError> {
        Err(BackendError::Missing)
    }

    fn remove(&self, _: &EntryName) -> Result<(), BackendError> {
        Ok(())
    }
}

#[test]
fn a_key_that_the_store_did_not_keep_is_said_and_no_value_is_written_under_it() {
    let scratch = Scratch::new("key-forgotten");
    let store = file_store(&scratch, Arc::new(PlainFiles))
        .keeping_its_key_in(Ok(Arc::new(Forgetting)), &vault());
    let entry = entry("vault:client/forgotten");
    assert!(matches!(
        store.put(&entry, &invented(8)),
        Err(BackendError::Failed(why))
            if why.contains("did not keep")
                && why.contains(&format!("hive/{}/file-key.", vault().as_str()))
    ));
    assert!(!entry.file(&scratch.folder().files()).exists());
    assert!(!scratch.folder().file_key().exists());
    assert!(
        !scratch.folder().key_record().exists(),
        "no key is recorded"
    );
}

#[test]
fn a_key_lost_from_the_store_while_files_hold_values_is_said_and_none_is_made() {
    let scratch = Scratch::new("key-lost");
    let keeper = Arc::new(MemoryStore::new(MOST));
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());
    let first = entry("vault:client/first");
    store.put(&first, &invented(6)).unwrap();
    let place = recorded_entry(&scratch);
    keeper.remove(&place).unwrap();

    // The words name the entry of the store, where the key is put back, and never a key file.
    let second = entry("vault:client/second");
    let place = place.text();
    for answer in [
        store.put(&second, &invented(7)),
        store.get(&first).map(|_| ()),
    ] {
        match answer {
            Err(BackendError::Failed(why)) => assert!(
                why.contains("missing")
                    && why.contains(&place)
                    && why.contains("store of the system")
                    && why.contains("backup")
                    && !why.contains("key file"),
                "the loss of the key names its place, the store of the system and the backup"
            ),
            other => panic!("a lost key is said, not {other:?}"),
        }
    }
    assert_eq!(
        keeper.names(),
        Vec::<String>::new(),
        "no key is made in the store"
    );
    assert!(!scratch.folder().file_key().exists(), "nor in a key file");
    assert!(!second.file(&scratch.folder().files()).exists());

    // Where the record is lost too, no key is made while the files hold values.
    std::fs::remove_file(scratch.folder().key_record()).unwrap();
    match store.put(&second, &invented(7)) {
        Err(BackendError::Failed(why)) => assert!(
            why.contains("missing") && why.contains("key.json") && why.contains("backup"),
            "the loss of the key and its record is said"
        ),
        _ => panic!("the loss of the key and its record is said in other words"),
    }
    assert_eq!(keeper.names(), Vec::<String>::new());
    assert!(!scratch.folder().key_record().exists());
}

#[test]
fn a_key_in_the_store_that_holds_no_key_of_age_is_refused_in_words_that_name_the_entry() {
    let short = b"AGE-SECRET-KEY-1SHORT".to_vec();
    // The entry without an id of a build before the ids, and the entry named by the id that the
    // vault records.
    let recorded_id = KeyId::of_bytes([4; KeyId::BYTES]);
    for (test, key, record) in [
        ("key-short", EntryName::file_key_without_id(&vault()), false),
        (
            "key-short-named",
            EntryName::file_key(&vault(), recorded_id),
            true,
        ),
    ] {
        let scratch = Scratch::new(test);
        let folder = scratch.folder();
        let keeper = Arc::new(MemoryStore::new(MOST));
        keeper.put(&key, &Secret::new(short.clone())).unwrap();
        if record {
            PlainFiles.folder(folder.root()).unwrap();
            let text = format!("{{\"version\": 1, \"key\": \"{recorded_id}\"}}\n");
            PlainFiles
                .create(&folder.key_record(), text.as_bytes())
                .unwrap();
        }
        let store = file_store(&scratch, Arc::new(PlainFiles))
            .keeping_its_key_in(Ok(keeper.clone()), &vault());

        // A put finds no file under `files`, where a key read as no key would be made in its
        // place.
        let put = entry("vault:client/short-put");
        let answer = store.put(&put, &invented(5));
        // A get finds a file, so it reads the key.
        let held = entry("vault:client/short-held");
        let other = x25519::Identity::generate();
        if record {
            let encrypted = age::encrypt(&other.to_public(), b"invented").unwrap();
            let mut file = format!("{KEY_LINE}{recorded_id}\n").into_bytes();
            file.extend_from_slice(&encrypted);
            PlainFiles
                .folder(held.file(&folder.files()).parent().unwrap())
                .unwrap();
            PlainFiles
                .write(&held.file(&folder.files()), &file)
                .unwrap();
        } else {
            written_before_the_ids(&scratch, &held, &other, b"invented");
        }
        for answer in [answer, store.get(&held).map(|_| ())] {
            match answer {
                Err(BackendError::Failed(why)) => assert!(
                    why.contains(&key.text())
                        && why.contains("store of the system")
                        && why.contains("holds no key of age")
                        && !why.contains("key file")
                        && !why.contains("AGE-SECRET-KEY")
                        && !why.contains("SHORT"),
                    "the refusal names the entry and the store, and holds no part of the key"
                ),
                other => panic!("a key that holds no key of age is refused, not {other:?}"),
            }
        }
        assert_eq!(
            bytes(&keeper.get(&key).unwrap()),
            short,
            "the entry is kept"
        );
        assert_eq!(keeper.names(), [key.text()], "no key is made beside it");
        assert!(!folder.file_key().exists(), "no key file is made");
        assert!(!put.file(&folder.files()).exists(), "no value is written");
    }
}

#[test]
fn the_store_of_the_system_held_in_two_places_is_one_store() {
    // The store is read through its own calls, since an `Arc` of it is itself a `Backend`.
    let memory = Arc::new(MemoryStore::new(MOST));
    let shared: Arc<dyn Backend> = memory.clone();
    let held: Box<dyn Backend> = Box::new(shared);
    assert_eq!(held.kind(), BackendKind::System);
    assert_eq!(held.most(), MOST);
    let entry = entry("vault:client/shared");
    held.put(&entry, &invented(9)).unwrap();
    assert_eq!(
        bytes(&MemoryStore::get(&memory, &entry).unwrap()),
        bytes(&invented(9))
    );
    MemoryStore::put(&memory, &entry, &invented(10)).unwrap();
    assert_eq!(bytes(&held.get(&entry).unwrap()), bytes(&invented(10)));
    held.remove(&entry).unwrap();
    assert_eq!(
        MemoryStore::get(&memory, &entry).err(),
        Some(BackendError::Missing)
    );
}

#[test]
fn the_opener_shares_the_store_of_the_system_with_the_encrypted_file() {
    // As the opener of a vault does: the answer of `system::open`, held in two places.
    let scratch = Scratch::new("key-opener");
    let opened: Result<Box<dyn Backend>, BackendError> = Ok(Box::new(MemoryStore::new(MOST)));
    let system: Result<Arc<dyn Backend>, BackendError> = opened.map(Arc::from);
    let backends = Backends {
        system: system
            .clone()
            .map(|store| Box::new(store) as Box<dyn Backend>),
        file: Box::new(
            file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(system, &vault()),
        ),
    };
    let kept = entry("vault:client/opened");
    backends
        .of(BackendKind::File)
        .unwrap()
        .put(&kept, &invented(12))
        .unwrap();
    let key = backends
        .of(BackendKind::System)
        .unwrap()
        .get(&recorded_entry(&scratch));
    assert!(
        key.is_ok(),
        "the key is in the store that the backends hold"
    );
    assert!(!scratch.folder().file_key().exists());
    assert_eq!(
        bytes(&backends.of(BackendKind::File).unwrap().get(&kept).unwrap()),
        bytes(&invented(12))
    );
}
