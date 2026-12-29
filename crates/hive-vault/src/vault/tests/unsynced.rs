//! A write of the book that fails: before the new book is on its place, or after it, as where the
//! folder of the book is not synced. What stands in the book decides what becomes of the change,
//! and the entry of the value that the book names is there after each command and each undo.

use super::*;
use crate::vault::Change;

/// How a write of a file fails.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Fails {
    /// Nothing is written, as on a full disk.
    Before,
    /// The file is on its place.
    After,
    /// The file is on its place, and does not read from then on.
    AfterAndUnread,
    /// Half of the file is on its place.
    Half,
    /// The file before is gone, and none is in its place.
    Gone,
}

/// The plain files, whose write number `at` of the file `name`, from 0, fails as `fails` says.
pub(super) struct FailsAt {
    name: &'static str,
    at: usize,
    fails: Fails,
    writes: AtomicUsize,
    unread: AtomicBool,
}

impl FailsAt {
    pub(super) fn new(name: &'static str, at: usize, fails: Fails) -> Arc<Self> {
        Arc::new(Self {
            name,
            at,
            fails,
            writes: AtomicUsize::new(0),
            unread: AtomicBool::new(false),
        })
    }
}

impl Files for FailsAt {
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if !path.ends_with(self.name) || self.writes.fetch_add(1, Ordering::SeqCst) != self.at {
            return PlainFiles.write(path, bytes);
        }
        match self.fails {
            Fails::Before => {}
            Fails::After | Fails::AfterAndUnread => PlainFiles.write(path, bytes)?,
            Fails::Half => PlainFiles.write(path, &bytes[..bytes.len() / 2])?,
            Fails::Gone => PlainFiles.remove(path)?,
        }
        self.unread
            .store(self.fails == Fails::AfterAndUnread, Ordering::SeqCst);
        Err(std::io::Error::other(WHY))
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        if path.ends_with(self.name) && self.unread.load(Ordering::SeqCst) {
            return Err(std::io::Error::other("the disk of the test does not read"));
        }
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> std::io::Result<Vec<PathBuf>> {
        PlainFiles.list(folder)
    }
}

/// Why a write of [`FailsAt`] fails.
const WHY: &str = "the write of the test failed";

/// The file of the book.
pub(super) const BOOK: &str = "handles.json";

/// A change of the book.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Add,
    Rotate,
    Remove,
    Rescope,
}

impl Step {
    const ALL: [Self; 4] = [Self::Add, Self::Rotate, Self::Remove, Self::Rescope];

    /// The vault of a test, which holds the handle [`one`] with the first value of the canary
    /// where this is no add, and a second opening of it over `files`.
    fn over(self, files: Arc<FailsAt>) -> (Kit, Vault) {
        let kit = kit("unsynced");
        if self != Self::Add {
            let _ = kit.add("acme/one", Delivery::Environment, everything(), 0);
        }
        let store = Box::new(Shared(Arc::clone(&kit.kept)));
        let root = kit.scratch.folder().root().to_path_buf();
        let vault = opened(&root, store, files, 6);
        (kit, vault)
    }

    /// Makes the change at `vault`: the second value of the canary for an add and a rotation.
    fn run(self, vault: &Vault, kit: &Kit) -> Result<Change, VaultError> {
        let value = Secret::new(kit.canary.values()[1].clone());
        match self {
            Self::Add => vault.add(adding(&one()), value).map(Change::from),
            Self::Rotate => vault.rotate(&one(), value),
            Self::Remove => vault.remove(&one()),
            Self::Rescope => vault.rescope(&one(), only_role("reviewer")),
        }
    }

    /// The number of the canary value that the handle has, before the change or once it is made.
    fn value(self, made: bool) -> Option<usize> {
        match (self, made) {
            (Self::Add, false) | (Self::Remove, true) => None,
            (Self::Add | Self::Rotate, true) => Some(1),
            (Self::Rotate | Self::Remove, false) | (Self::Rescope, _) => Some(0),
        }
    }
}

/// The handle of every change here.
fn one() -> Handle {
    handle("acme/one")
}

/// The entry that the book of `kit` names, and its value in the store: every record names an entry
/// that is there.
fn in_use(kit: &Kit) -> BTreeMap<String, Vec<u8>> {
    let there = entries(&kit.kept);
    let records = kit.vault.records().unwrap();
    records
        .iter()
        .map(|record| {
            let name = EntryName::new(kit.vault.id(), &record.handle, &record.mark).text();
            let value = there.get(&name).cloned();
            (name, value.expect("the book names a value that is gone"))
        })
        .collect()
}

/// Holds that the handle has the canary value `n`, or is not there, and that the store keeps no value
/// beside it.
fn holds(kit: &Kit, n: Option<usize>, what: &str) {
    let used = in_use(kit);
    let expected: Vec<Vec<u8>> = n
        .into_iter()
        .map(|n| kit.canary.values()[n].clone())
        .collect();
    assert_eq!(
        used.values().cloned().collect::<Vec<_>>(),
        expected,
        "{what}"
    );
    assert_eq!(
        entries(&kit.kept),
        used,
        "{what}: a value that no record names"
    );
    assert_eq!(kit.vault.matcher().map(drop), Ok(()), "{what}");
}

/// The new book is on its place and its write says that it failed: the change is done.
#[test]
fn a_change_whose_book_is_on_its_place_is_done() {
    for step in Step::ALL {
        let (kit, vault) = step.over(FailsAt::new(BOOK, 0, Fails::After));
        let change = step.run(&vault, &kit).unwrap();
        vault.finish(change).unwrap();
        holds(&kit, step.value(true), &format!("{step:?}"));
    }
}

/// The book of an undo is on its place and its write says that it failed: the change is taken back.
#[test]
fn an_undo_whose_book_is_on_its_place_is_done() {
    for step in Step::ALL {
        let (kit, vault) = step.over(FailsAt::new(BOOK, 1, Fails::After));
        let change = step.run(&vault, &kit).unwrap();
        assert_eq!(vault.undo(change), Ok(()), "{step:?}");
        holds(&kit, step.value(false), &format!("{step:?}"));
    }
}

/// The write fails with nothing written: the change is not made, and leaves no entry.
#[test]
fn a_change_whose_book_is_not_written_is_not_made() {
    for step in Step::ALL {
        let (kit, vault) = step.over(FailsAt::new(BOOK, 0, Fails::Before));
        let answer = step.run(&vault, &kit).map(drop);
        assert!(
            matches!(answer, Err(VaultError::Io(_))),
            "{step:?}: {answer:?}"
        );
        holds(&kit, step.value(false), &format!("{step:?}"));
    }
}

/// The write fails and leaves half a book, or none where one was: nothing tells whether the change
/// stands, so no entry is removed.
#[test]
fn a_change_whose_book_is_broken_or_lost_removes_nothing() {
    for step in Step::ALL {
        for undone in [false, true] {
            for fails in [Fails::Half, Fails::Gone] {
                let what = format!("{step:?}, undone {undone}, {fails:?}");
                let (kit, vault) = step.over(FailsAt::new(BOOK, usize::from(undone), fails));
                let answer = match step.run(&vault, &kit) {
                    Ok(change) if undone => vault.undo(change),
                    answer => answer.map(drop),
                };
                // The book before held no record, and no file is a book with none: it stands.
                let none = matches!((step, undone), (Step::Add, false) | (Step::Remove, true));
                if none && fails == Fails::Gone {
                    assert!(
                        matches!(answer, Err(VaultError::Io(_))),
                        "{what}: {answer:?}"
                    );
                    let there = super::entries(&kit.kept).len();
                    assert_eq!(there, usize::from(step == Step::Remove), "{what}");
                    continue;
                }
                let Err(VaultError::Unread { mut entries, .. }) = answer else {
                    panic!("{what}: {answer:?}");
                };
                entries.sort();
                let there: Vec<String> = super::entries(&kit.kept).into_keys().collect();
                let values = if step == Step::Rotate { 2 } else { 1 };
                assert_eq!(there.len(), values, "{what}");
                if step != Step::Rescope {
                    assert_eq!(entries, there, "{what}");
                }
            }
        }
    }
}

/// The write of `known.json` is on its place and says that it failed, and the file does not read
/// after it: the key of the matcher that the add made is the one that the file records. It stays,
/// and the answer names it.
#[test]
fn a_key_that_an_unread_file_may_record_stays() {
    let files = FailsAt::new("known.json", 0, Fails::AfterAndUnread);
    let (kit, vault) = Step::Add.over(files);
    let answer = Step::Add.run(&vault, &kit).map(drop);
    let Err(VaultError::KeyUnread { error, entry }) = answer else {
        panic!("{answer:?}");
    };
    assert!(matches!(*error, VaultError::Io(_)), "{error:?}");
    let known = std::fs::read(kit.scratch.folder().known()).unwrap();
    let id = KeyId::of_bytes(Known::from_text(&known).unwrap().key().unwrap());
    assert_eq!(entry, EntryName::matcher(kit.vault.id(), id).text());
    assert_eq!(matcher_keys(&kit.kept), [entry]);
    assert_eq!(entries(&kit.kept), BTreeMap::new(), "the value goes");
    let _ = kit.add("acme/two", Delivery::Environment, everything(), 2);
    assert_eq!(kit.vault.matcher().map(drop), Ok(()));
}

/// The write fails, and the book does not read after it, at a change and at its undo: no entry is
/// removed, and the answer names each that the book may name.
#[test]
fn a_change_whose_book_does_not_read_removes_nothing_and_names_each_entry() {
    for step in Step::ALL {
        for undone in [false, true] {
            let what = format!("{step:?}, undone {undone}");
            let files = FailsAt::new(BOOK, usize::from(undone), Fails::AfterAndUnread);
            let (kit, vault) = step.over(files);
            let answer = match step.run(&vault, &kit) {
                Ok(change) if undone => vault.undo(change),
                answer => answer.map(drop),
            };
            let Err(VaultError::Unread { why, mut entries }) = answer else {
                panic!("{what}: {answer:?}");
            };
            assert!(why.contains(WHY), "{what}: {why}");
            entries.sort();
            let there: Vec<String> = super::entries(&kit.kept).into_keys().collect();
            let values = match step {
                Step::Add | Step::Remove => 1,
                Step::Rotate => 2,
                Step::Rescope => 0,
            };
            assert_eq!(entries.len(), values, "{what}");
            if step != Step::Rescope {
                assert_eq!(entries, there, "{what}");
            }
            // The book of the test was written, so it is as after the change or its undo.
            let used: Vec<Vec<u8>> = in_use(&kit).into_values().collect();
            let expected = step.value(!undone).map(|n| kit.canary.values()[n].clone());
            assert_eq!(used, Vec::from_iter(expected), "{what}");
        }
    }
}
