//! Two writers that each find no key of the matcher and make one at once (decision T171), as two
//! openings of one folder in two threads over one store: each makes its key in an entry of its
//! own, stops once it made it, and the test lets them record in each order. The key that
//! `known.json` records first is the key of the vault: the writer that lost removes the key that
//! it made, and an add or a rotation takes its prints again under the key recorded, while a check
//! says that the vault is busy. No value is unseen after, and one key is left.

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use super::*;

/// How long the test waits for a writer to say that it made its key, a channel timeout.
const WAIT: Duration = Duration::from_secs(60);

/// A store over `kept` that stops once it kept a key of the matcher, until the test lets it go.
struct AtMade {
    kept: Arc<Kept>,
    said: Mutex<Option<Sender<()>>>,
    go: Mutex<Receiver<()>>,
}

impl Backend for AtMade {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        let put = Shared(Arc::clone(&self.kept)).put(entry, value);
        let said = match is_matcher_key(&entry.text()) {
            true => self.said.lock().unwrap().take(),
            false => None,
        };
        if let Some(said) = said {
            said.send(()).unwrap();
            self.go
                .lock()
                .unwrap()
                .recv_timeout(WAIT)
                .expect("the test lets the writer go within its wait");
        }
        put
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        Shared(Arc::clone(&self.kept)).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        Shared(Arc::clone(&self.kept)).remove(entry)
    }
}

/// A writer in a thread of the test.
struct Writer {
    said: Receiver<()>,
    go: Sender<()>,
    done: JoinHandle<Result<(), VaultError>>,
}

impl Writer {
    /// Waits until it says that it made its key of the matcher.
    fn made(&self) {
        assert_eq!(
            self.said.recv_timeout(WAIT),
            Ok(()),
            "the writer did not say within {WAIT:?} that it made its key"
        );
    }

    /// Lets it go on, and waits until it ends.
    fn ends(self) -> Result<(), VaultError> {
        self.go.send(()).unwrap();
        self.done.join().expect("the writer did not panic")
    }
}

/// Starts `write` in a thread, over a vault in the folder `root` over the store of `kept` with
/// the keys of `seed`, which stops once it made the key of the matcher.
fn writer(
    root: &Path,
    kept: &Arc<Kept>,
    seed: u64,
    write: impl FnOnce(&Vault) -> Result<(), VaultError> + Send + 'static,
) -> Writer {
    let (says, said) = mpsc::channel();
    let (go, goes) = mpsc::channel();
    let store = AtMade {
        kept: Arc::clone(kept),
        said: Mutex::new(Some(says)),
        go: Mutex::new(goes),
    };
    let root = root.to_path_buf();
    let done = std::thread::spawn(move || {
        let vault = opened(&root, Box::new(store), Arc::new(PlainFiles), seed);
        write(&vault)
    });
    Writer { said, go, done }
}

/// The id of the key of the matcher that `known.json` of the folder `root` records, or none.
fn recorded(root: &Path) -> Option<KeyId> {
    std::fs::read(Folder::at(root.to_path_buf()).known())
        .ok()
        .and_then(|bytes| Known::from_text(&bytes))
        .and_then(|known| known.key())
        .map(KeyId::of_bytes)
}

/// The vault in the folder `root` over the store of `kept`, as a later command opens it.
fn reopened(root: &Path, kept: &Arc<Kept>) -> Vault {
    opened(
        root,
        Box::new(Shared(Arc::clone(kept))),
        Arc::new(PlainFiles),
        8,
    )
}

/// Both writers made their keys and none recorded one: two entries of keys, and no `known.json`.
fn both_made(root: &Path, kept: &Kept, writers: [&Writer; 2]) {
    for writer in writers {
        writer.made();
    }
    assert_eq!(
        matcher_keys(kept).len(),
        2,
        "each writer made a key of its own"
    );
    assert_eq!(recorded(root), None, "and none recorded one yet");
}

/// After the writers: `known.json` records `id`, the store holds its key and no other, and the
/// matcher finds each of `values` as the value of its handle.
fn one_key_finds_all(root: &Path, kept: &Arc<Kept>, id: KeyId, values: &[(&Handle, &[u8])]) {
    let vault = reopened(root, kept);
    assert_eq!(
        recorded(root),
        Some(id),
        "the first key recorded stays recorded"
    );
    assert_eq!(
        matcher_keys(kept),
        [EntryName::matcher(vault.id(), id).text()],
        "the writer that lost removed the key that it made"
    );
    for (handle, value) in values {
        assert!(vault.record(handle).unwrap().unwrap().seen);
        assert_eq!(found(&vault, &text_of(value)), [(*handle).clone()]);
    }
}

#[test]
fn two_adds_that_each_make_the_key_of_the_matcher_keep_the_key_recorded_first() {
    for first_wins in ["a", "b"] {
        let scratch = Scratch::new(&format!("matcher-race-adds-{first_wins}"));
        let root = scratch.folder().root().to_path_buf();
        let kept = Arc::new(Kept::default());
        let canary = Canary::new(SEED, 2);
        let values = canary.values();
        let (a, b) = (handle("acme/a"), handle("acme/b"));
        // The folder and its id are made first, as two openings of a new folder at once find it
        // busy.
        drop(reopened(&root, &kept));
        let adds = [(&a, &values[0], 6), (&b, &values[1], 7)].map(|(handle, value, seed)| {
            let (handle, value) = (handle.clone(), value.clone());
            writer(&root, &kept, seed, move |vault| {
                vault.add(adding(&handle), Secret::new(value)).map(drop)
            })
        });
        both_made(&root, &kept, [&adds[0], &adds[1]]);
        let [one, two] = adds;
        let (first, second) = if first_wins == "a" {
            (one, two)
        } else {
            (two, one)
        };
        assert_eq!(first.ends(), Ok(()));
        let id = recorded(&root).expect("the first add records its key");
        assert_eq!(
            second.ends(),
            Ok(()),
            "the add that lost takes its prints again under the key recorded first: Vault::add"
        );
        one_key_finds_all(
            &root,
            &kept,
            id,
            &[(&a, values[0].as_slice()), (&b, values[1].as_slice())],
        );
    }
}

#[test]
fn a_rotation_and_an_add_that_each_make_the_key_of_the_matcher_keep_the_key_recorded_first() {
    for rotation_wins in [true, false] {
        let scratch = Scratch::new(&format!("matcher-race-rotate-{rotation_wins}"));
        let root = scratch.folder().root().to_path_buf();
        let kept = Arc::new(Kept::default());
        let canary = Canary::new(SEED, 2);
        let values = canary.values();
        // A value too short to be guarded takes no prints, so the vault holds none yet.
        let (short, added) = (handle("acme/short"), handle("acme/added"));
        let brokered = Add {
            delivery: Some(Delivery::Brokered),
            ..adding(&short)
        };
        reopened(&root, &kept)
            .add(brokered, Secret::new(b"short".to_vec()))
            .unwrap();
        let rotation = {
            let (short, value) = (short.clone(), values[0].clone());
            writer(&root, &kept, 6, move |vault| {
                vault.rotate(&short, Secret::new(value)).map(drop)
            })
        };
        let add = {
            let (added, value) = (added.clone(), values[1].clone());
            writer(&root, &kept, 7, move |vault| {
                vault.add(adding(&added), Secret::new(value)).map(drop)
            })
        };
        both_made(&root, &kept, [&rotation, &add]);
        let (first, second) = if rotation_wins {
            (rotation, add)
        } else {
            (add, rotation)
        };
        assert_eq!(first.ends(), Ok(()));
        let id = recorded(&root).expect("the first writer records its key");
        assert_eq!(
            second.ends(),
            Ok(()),
            "the writer that lost takes its prints again under the key recorded first: Vault::rotate"
        );
        one_key_finds_all(
            &root,
            &kept,
            id,
            &[
                (&short, values[0].as_slice()),
                (&added, values[1].as_slice()),
            ],
        );
    }
}

#[test]
fn two_checks_that_each_make_the_key_of_the_matcher_leave_the_first_and_remove_the_second() {
    let kit = kit("matcher-race-checks");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    kit.take(&kit.key_entry()).unwrap();
    let root = kit.scratch.folder().root().to_path_buf();
    let checks = [6, 7].map(|seed| writer(&root, &kit.kept, seed, |vault| vault.check().map(drop)));
    for check in &checks {
        check.made();
    }
    assert_eq!(
        matcher_keys(&kit.kept).len(),
        2,
        "each check made a key of its own"
    );
    let [one, two] = checks;
    assert_eq!(one.ends(), Ok(()));
    let id = kit.recorded().expect("the first check records its key");
    assert_eq!(
        two.ends(),
        Err(VaultError::Busy),
        "the check that lost says that the vault is busy: Vault::check"
    );
    one_key_finds_all(
        &root,
        &kit.kept,
        id,
        &[(&first, kit.canary.values()[0].as_slice())],
    );
}

/// A check of a vault with nothing to print and a first add each make the key of the matcher at
/// once. `known.json` takes a key only over the record that its writer read (decision T171): where
/// the check records first, with no print, the add takes its prints again under the key of the
/// check and removes its own; where the add records first, the check says that the vault is busy
/// and removes its own. One key stays, and it is the one recorded.
#[test]
fn a_check_with_nothing_to_print_and_a_first_add_keep_one_key_of_the_matcher() {
    for check_first in [true, false] {
        let scratch = Scratch::new(&format!("matcher-race-check-add-{check_first}"));
        let root = scratch.folder().root().to_path_buf();
        let kept = Arc::new(Kept::default());
        drop(reopened(&root, &kept));
        let canary = Canary::new(SEED, 1);
        let values = canary.values();
        let added = handle("acme/added");
        let check = writer(&root, &kept, 6, |vault| vault.check().map(drop));
        let add = {
            let (added, value) = (added.clone(), values[0].clone());
            writer(&root, &kept, 7, move |vault| {
                vault.add(adding(&added), Secret::new(value)).map(drop)
            })
        };
        both_made(&root, &kept, [&check, &add]);
        if check_first {
            assert_eq!(check.ends(), Ok(()));
            assert!(recorded(&root).is_some(), "the check records its key");
            assert_eq!(
                add.ends(),
                Ok(()),
                "the add takes its prints again under the key of the check: Vault::add"
            );
        } else {
            assert_eq!(add.ends(), Ok(()));
            assert_eq!(check.ends(), Err(VaultError::Busy));
        }
        let id = recorded(&root).expect("a key is recorded");
        one_key_finds_all(&root, &kept, id, &[(&added, values[0].as_slice())]);
    }
}

/// The files of a test whose next write of the book fails, once armed, as a full disk would.
struct BookFails {
    armed: AtomicBool,
}

impl Files for BookFails {
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if path.ends_with("handles.json") && self.armed.swap(false, Ordering::SeqCst) {
            return Err(std::io::Error::other("the disk of the test is full"));
        }
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
        PlainFiles.list(folder)
    }
}

/// An add whose book is not written after `known.json` took the key that it made removes its
/// value, and keeps that key, which `known.json` records: the matcher stays open, and a later add
/// takes its prints under it (decision T171).
#[test]
fn an_add_whose_book_is_not_written_keeps_the_key_that_known_records() {
    let files = Arc::new(BookFails {
        armed: AtomicBool::new(false),
    });
    let kit = kit_with("matcher-book-fails", Arc::clone(&files) as Arc<dyn Files>);
    let values = kit.canary.values();
    files.armed.store(true, Ordering::SeqCst);
    let first = handle("acme/first");
    assert!(
        kit.vault
            .add(adding(&first), Secret::new(values[0].clone()))
            .is_err(),
        "the add whose book is not written fails"
    );
    let id = kit
        .recorded()
        .expect("known.json records the key that the add made");
    assert_eq!(
        matcher_keys(&kit.kept),
        [EntryName::matcher(kit.vault.id(), id).text()],
        "the key that known.json records stays"
    );
    let second = kit.add("acme/second", Delivery::Environment, everything(), 1);
    assert_eq!(found(&kit.vault, &text_of(&values[1])), [second]);
}

/// Where the key of the matcher that `known.json` records is lost before any print is taken under
/// it, as after a check of a vault with nothing to print, an add or a rotation that reads that
/// record takes a new key over it, as the record that it read is the one it replaces.
#[test]
fn a_key_of_the_matcher_lost_before_any_print_is_made_again_by_an_add_or_a_rotation() {
    for rotation in [false, true] {
        let kit = kit(&format!("matcher-lost-unprinted-{rotation}"));
        let short = handle("acme/short");
        let brokered = Add {
            delivery: Some(Delivery::Brokered),
            ..adding(&short)
        };
        assert!(
            kit.vault
                .add(brokered, Secret::new(b"short".to_vec()))
                .is_ok()
        );
        assert!(kit.vault.check().is_ok());
        let lost = kit
            .recorded()
            .expect("the check records a key with no print");
        assert!(kit.take(&kit.key_entry()).is_some());
        let values = kit.canary.values();
        let guarded = if rotation {
            assert!(
                kit.vault
                    .rotate(&short, Secret::new(values[0].clone()))
                    .is_ok(),
                "the rotation takes a new key: Vault::rotate"
            );
            short
        } else {
            let added = handle("acme/added");
            assert!(
                kit.vault
                    .add(adding(&added), Secret::new(values[0].clone()))
                    .is_ok(),
                "the add takes a new key: Vault::add"
            );
            added
        };
        let id = kit.recorded().expect("a key is recorded");
        assert_ne!(id, lost);
        assert_eq!(
            matcher_keys(&kit.kept),
            [EntryName::matcher(kit.vault.id(), id).text()]
        );
        assert_eq!(found(&kit.vault, &text_of(&values[0])), [guarded]);
    }
}

/// A key of the matcher kept in the entry without an id, by a build before the ids, under which
/// `known.json` records the prints: the matcher reads it, an add and a check take prints under it,
/// and no key is made beside it.
#[test]
fn a_key_of_the_matcher_made_before_the_ids_is_read_where_it_is() {
    let kit = kit("matcher-before-ids");
    let first = kit.add("acme/first", Delivery::Environment, everything(), 0);
    let id = kit.recorded().unwrap();
    let key = kit.take(&kit.key_entry()).unwrap();
    let before = EntryName::matcher_without_id(kit.vault.id()).text();
    kit.kept.entries.lock().unwrap().insert(before.clone(), key);
    let values = kit.canary.values();
    assert_eq!(
        found(&kit.vault, &text_of(&values[0])),
        core::slice::from_ref(&first)
    );
    let second = kit.add("acme/second", Delivery::Environment, everything(), 1);
    kit.vault.check().unwrap();
    assert_eq!(kit.recorded(), Some(id));
    assert_eq!(
        matcher_keys(&kit.kept),
        [before],
        "the key stays where it is"
    );
    let text = [text_of(&values[0]), text_of(&values[1])].concat();
    assert_eq!(found(&kit.vault, &text), [first, second]);
}
