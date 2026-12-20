use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use age::secrecy::ExposeSecret as _;
use age::x25519;
use hive_core::handle::Handle;

use super::contract::{self, Broken};
use super::file::FileStore;
use super::memory::MemoryStore;
use super::*;
use crate::folder::scratch::Scratch;
use crate::folder::{Files, PlainFiles, SeededKeys};
use crate::handles::{Mark, VaultId};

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

/// The plain files, which refuse to read the key file while `refuse` is set, as the files of a
/// home refuse a key file that another user may read.
#[derive(Default)]
struct RefusingFiles {
    refuse: AtomicBool,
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
        if self.refuse.load(Ordering::Relaxed) && path.ends_with("key.txt") {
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
        .join("reports-db.0707070707070707.age");
    assert_eq!(entry.file(&folder.files()), path);
    let encrypted = std::fs::read(&path).unwrap();
    assert!(encrypted.starts_with(b"age-encryption.org/v1\n"));
    let plain = value.expose(<[u8]>::to_vec);
    assert!(
        !encrypted
            .windows(plain.len())
            .any(|part| part == plain.as_slice()),
        "the file does not hold the value in the clear"
    );

    // As `age -d -i key.txt <file>` reads it: the identity file of age, and its decryptor.
    let key = std::fs::read(folder.file_key()).unwrap();
    assert!(
        key.split(|b| *b == b'\n')
            .any(|line| line.starts_with(b"# public key: age1"))
    );
    let identities = age::IdentityFile::from_buffer(key.as_slice())
        .unwrap()
        .into_identities()
        .unwrap();
    let mut read = Vec::new();
    age::Decryptor::new(encrypted.as_slice())
        .unwrap()
        .decrypt(identities.iter().map(|identity| identity.as_ref()))
        .unwrap()
        .read_to_end(&mut read)
        .unwrap();
    assert_eq!(read, plain);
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

    files.refuse.store(true, Ordering::Relaxed);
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

    files.refuse.store(false, Ordering::Relaxed);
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
fn a_file_that_another_vault_encrypted_does_not_decrypt() {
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
    std::fs::copy(from, to).unwrap();
    assert!(
        matches!(other.get(&entry), Err(BackendError::Failed(why)) if why.contains("does not decrypt"))
    );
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
        backends.matcher_key(&vault(), &keys, true).err(),
        Some(refused.clone())
    );
    assert_eq!(
        backends.matcher_key(&vault(), &keys, false).err(),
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

#[test]
fn writers_without_the_lock_never_lose_a_value_or_the_key() {
    let scratch = Scratch::new("file-threads");
    let store = file_store(&scratch, Arc::new(PlainFiles));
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
    let matcher = EntryName::matcher(&vault());
    assert_eq!(matcher.text(), format!("hive/{}/matcher", vault().as_str()));
    assert_eq!(matcher.handle(), None);

    // Where no store of the system answers: in the encrypted file, never in a plain file.
    let scratch = Scratch::new("matcher-file");
    let folder = scratch.folder();
    let file = Backends {
        system: Err(BackendError::Unavailable("no session bus".to_owned())),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    assert_eq!(
        file.matcher_key(&vault(), &keys, false).unwrap_err(),
        BackendError::Missing
    );
    let made = bytes(&file.matcher_key(&vault(), &keys, true).unwrap());
    assert_eq!(made.len(), MATCHER_KEY);
    assert_eq!(
        bytes(&file.matcher_key(&vault(), &keys, true).unwrap()),
        made
    );
    assert_eq!(
        bytes(&file.matcher_key(&vault(), &keys, false).unwrap()),
        made
    );
    let kept = folder.files().join("matcher.key.age");
    assert_eq!(matcher.file(&folder.files()), kept);
    assert!(
        std::fs::read(&kept)
            .unwrap()
            .starts_with(b"age-encryption.org/v1\n")
    );
    let mut plain = vec![
        folder.id_file(),
        folder.book(),
        folder.known(),
        folder.file_key(),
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
    let made = bytes(&system.matcher_key(&vault(), &keys, true).unwrap());
    let held = system
        .of(BackendKind::System)
        .unwrap()
        .get(&matcher)
        .unwrap();
    assert_eq!(bytes(&held), made);
    assert!(!matcher.file(&other.folder().files()).exists());
    assert!(!other.folder().file_key().exists());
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
        asking.matcher_key(&vault(), &keys, true).unwrap_err(),
        BackendError::Asks
    );
    assert!(!scratch.folder().files().exists());
    assert!(!kept.load(Ordering::Relaxed), "no key is made in its place");

    // A key in the file that is cut is not taken, and no key is made over it.
    let short = Backends {
        system: Err(BackendError::Unavailable("no session bus".to_owned())),
        file: Box::new(file_store(&scratch, Arc::new(PlainFiles))),
    };
    let matcher = EntryName::matcher(&vault());
    short
        .file
        .put(&matcher, &invented(MATCHER_KEY - 1))
        .unwrap();
    assert!(matches!(
        short.matcher_key(&vault(), &keys, true),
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
    assert!(!EntryName::file_key(&vault()).file(&folder.files()).exists());

    // The store keeps an identity file of age, which reads the file as `age -d` reads it.
    let key = bytes(&keeper.get(&EntryName::file_key(&vault())).unwrap());
    let mut read = Vec::new();
    age::Decryptor::new(
        std::fs::read(kept.file(&folder.files()))
            .unwrap()
            .as_slice(),
    )
    .unwrap()
    .decrypt(identities_of(&key).iter().map(AsRef::as_ref))
    .unwrap()
    .read_to_end(&mut read)
    .unwrap();
    assert_eq!(read, bytes(&value));

    // A second value is encrypted to the same key: no key replaces it.
    store
        .put(&entry("vault:client/other"), &invented(5))
        .unwrap();
    assert_eq!(
        bytes(&keeper.get(&EntryName::file_key(&vault())).unwrap()),
        key
    );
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
        keeper.get(&EntryName::file_key(&vault())).err(),
        Some(BackendError::Missing),
        "no key is made in the store beside the key file"
    );
    assert_eq!(std::fs::read(folder.file_key()).unwrap(), key_file);
    assert_eq!(bytes(&store.get(&first).unwrap()), bytes(&invented(7)));
    assert_eq!(bytes(&store.get(&second).unwrap()), bytes(&invented(9)));
}

#[test]
fn a_file_is_read_with_every_identity_of_the_vault() {
    let scratch = Scratch::new("key-both");
    let under_the_file = entry("vault:client/under-the-file");
    file_store(&scratch, Arc::new(PlainFiles))
        .put(&under_the_file, &invented(11))
        .unwrap();

    let keeper = Arc::new(MemoryStore::new(MOST));
    let made = x25519::Identity::generate();
    let text = format!("{}\n", made.to_string().expose_secret());
    keeper
        .put(
            &EntryName::file_key(&vault()),
            &Secret::new(text.into_bytes()),
        )
        .unwrap();
    let store = file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper), &vault());
    let under_the_store = entry("vault:client/under-the-store");
    store.put(&under_the_store, &invented(13)).unwrap();
    assert_eq!(
        bytes(&store.get(&under_the_file).unwrap()),
        bytes(&invented(11))
    );
    assert_eq!(
        bytes(&store.get(&under_the_store).unwrap()),
        bytes(&invented(13))
    );

    // A new file is encrypted to the identity of the store, which the store of the system keeps.
    let mut read = Vec::new();
    age::Decryptor::new(
        std::fs::read(under_the_store.file(&scratch.folder().files()))
            .unwrap()
            .as_slice(),
    )
    .unwrap()
    .decrypt(std::iter::once(&made as &dyn age::Identity))
    .unwrap()
    .read_to_end(&mut read)
    .unwrap();
    assert_eq!(read, bytes(&invented(13)));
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
    let key = EntryName::file_key(&vault());
    assert_eq!(key.text(), format!("hive/{}/file-key", vault().as_str()));
    assert_eq!(key.handle(), None);
    let scratch = Scratch::new("key-own");
    assert_eq!(
        key.file(&scratch.folder().files()),
        scratch.folder().files().join("file.key.age")
    );
    let store = file_store(&scratch, Arc::new(PlainFiles));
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
    assert!(!scratch.folder().file_key().exists());
}

#[test]
fn the_encrypted_file_that_keeps_its_key_in_the_store_keeps_the_contract() {
    let scratch = Scratch::new("key-contract");
    let keeper = Arc::new(MemoryStore::new(MOST));
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());
    assert_eq!(contract::check(&store, &vault()), Ok(()));
    assert!(keeper.get(&EntryName::file_key(&vault())).is_ok());
    assert!(!scratch.folder().file_key().exists());
}

#[test]
fn the_key_is_a_key_file_only_where_no_store_of_the_system_answers() {
    let scratch = Scratch::new("key-unavailable");
    let store = file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(
        Err(BackendError::Unavailable("no session bus".to_owned())),
        &vault(),
    );
    let entry = entry("vault:client/unavailable");
    store.put(&entry, &invented(21)).unwrap();
    assert!(scratch.folder().file_key().exists());
    assert_eq!(bytes(&store.get(&entry).unwrap()), bytes(&invented(21)));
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
        Err(BackendError::Failed(why)) if why.contains("did not keep")
    ));
    assert!(!entry.file(&scratch.folder().files()).exists());
    assert!(!scratch.folder().file_key().exists());
}

#[test]
fn a_key_lost_from_the_store_while_files_hold_values_is_said_and_none_is_made() {
    let scratch = Scratch::new("key-lost");
    let keeper = Arc::new(MemoryStore::new(MOST));
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());
    let first = entry("vault:client/first");
    store.put(&first, &invented(6)).unwrap();
    keeper.remove(&EntryName::file_key(&vault())).unwrap();

    // The words name the entry of the store, where the key is put back, and never a key file.
    let second = entry("vault:client/second");
    let place = EntryName::file_key(&vault()).text();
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
        keeper.get(&EntryName::file_key(&vault())).err(),
        Some(BackendError::Missing),
        "no key is made in the store"
    );
    assert!(!scratch.folder().file_key().exists(), "nor in a key file");
    assert!(!second.file(&scratch.folder().files()).exists());
}

#[test]
fn a_key_in_the_store_that_holds_no_key_of_age_is_refused_in_words_that_name_the_entry() {
    let scratch = Scratch::new("key-short");
    let folder = scratch.folder();
    let short = b"AGE-SECRET-KEY-1SHORT".to_vec();
    let keeper = Arc::new(MemoryStore::new(MOST));
    let key = EntryName::file_key(&vault());
    keeper.put(&key, &Secret::new(short.clone())).unwrap();
    let store =
        file_store(&scratch, Arc::new(PlainFiles)).keeping_its_key_in(Ok(keeper.clone()), &vault());

    // A put finds no file under `files`, where a key read as no key would be made in its place.
    let put = entry("vault:client/short-put");
    let answer = store.put(&put, &invented(5));
    // A get finds a file, so it reads the key.
    let held = entry("vault:client/short-held");
    let encrypted = age::encrypt(&x25519::Identity::generate().to_public(), b"invented").unwrap();
    PlainFiles
        .folder(held.file(&folder.files()).parent().unwrap())
        .unwrap();
    PlainFiles
        .write(&held.file(&folder.files()), &encrypted)
        .unwrap();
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
    assert!(!folder.file_key().exists(), "no key file is made");
    assert!(!put.file(&folder.files()).exists(), "no value is written");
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
        .get(&EntryName::file_key(&vault()));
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
