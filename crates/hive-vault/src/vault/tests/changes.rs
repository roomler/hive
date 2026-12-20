//! The tests of the changes after an add: a rotation in two steps that holds no lock while its
//! store may ask the person (decision T88), a new scope, a removal, and each finished or taken
//! back. The store is the test's own, in memory, and the values are the kit's canary values.

use super::*;
use crate::matcher::Form;
use crate::vault::Change;

/// A vault in the folder `root` over a store of `kept` that runs `meanwhile` at its first write
/// and removes an entry where `removes` says so, with the keys of `seed`.
fn asking(root: &Path, kept: &Arc<Kept>, meanwhile: Meanwhile, removes: bool, seed: u64) -> Vault {
    let store = Asking::new(kept, meanwhile, removes);
    opened(root, Box::new(store), Arc::new(PlainFiles), seed)
}

/// A vault in the folder `root` over the store of `kept`, with the keys of `seed`.
fn plain(root: &Path, kept: &Arc<Kept>, seed: u64) -> Vault {
    opened(
        root,
        Box::new(Shared(Arc::clone(kept))),
        Arc::new(PlainFiles),
        seed,
    )
}

/// The entry of the record of `handle`, as `vault` holds it now.
fn entry_of(vault: &Vault, handle: &Handle) -> String {
    let record = vault.record(handle).unwrap().unwrap();
    EntryName::new(vault.id(), handle, &record.mark).text()
}

/// The value that the environment of a builder's session gets for `handle`.
fn delivered(vault: &Vault, handle: &Handle) -> Vec<u8> {
    let ask = Ask {
        handle: handle.clone(),
        variable: VariableName::try_from("ROTATED_KEY".to_owned()).unwrap(),
    };
    let (_, environment) = written(vault.environment(&session("builder"), &[ask]).unwrap());
    let mut command = Command::new("a-program-of-the-test");
    environment.unwrap().apply(&mut command);
    let given: Vec<_> = command
        .get_envs()
        .filter_map(|(_, value)| value.map(|value| value.to_str().unwrap().as_bytes().to_vec()))
        .collect();
    assert_eq!(given.len(), 1);
    given.into_iter().next().unwrap()
}

/// A rotation stores the new value under an entry of its own and switches the record to it: a new
/// mark, `seen` on, as the matcher holds the prints of the new value, and the time of the
/// rotation, with the backend, the delivery and the scope kept. The entry before and the prints of
/// the value before stay until the change is done, and then go (decision T134).
#[test]
fn a_rotation_switches_the_record_and_keeps_the_entry_before_until_done() {
    let kit = kit("rotate");
    let handle = kit.add(
        "acme/rotated",
        Delivery::Environment,
        only_role("builder"),
        0,
    );
    let before = kit.vault.record(&handle).unwrap().unwrap();
    let old = entry_of(&kit.vault, &handle);
    let value = Secret::new(kit.canary.values()[1].clone());
    let change = kit.vault.rotate(&handle, value).unwrap();
    let after = kit.vault.record(&handle).unwrap().unwrap();
    assert!(matches!(
        &change,
        Change::Rotated { before: was, after: is, printed: Some(_) }
            if was == &before && is == &after
    ));
    assert_ne!(after.mark, before.mark, "a rotation writes over its entry");
    assert!(after.seen);
    assert!(after.rotated.is_some());
    assert_eq!(
        (&after.backend, &after.delivery, &after.scope, &after.stored),
        (
            &before.backend,
            &before.delivery,
            &before.scope,
            &before.stored
        )
    );
    let new = entry_of(&kit.vault, &handle);
    assert_eq!(
        entries(&kit.kept),
        BTreeMap::from([
            (old.clone(), kit.canary.values()[0].clone()),
            (new.clone(), kit.canary.values()[1].clone()),
        ])
    );
    assert_eq!(delivered(&kit.vault, &handle), kit.canary.values()[1]);
    let both = [
        text_of(&kit.canary.values()[0]),
        text_of(&kit.canary.values()[1]),
    ];
    for text in &both {
        assert_eq!(
            found(&kit.vault, text),
            core::slice::from_ref(&handle),
            "the matcher hides the value before and the new value until the rotation is done"
        );
    }
    kit.vault.done(change).unwrap();
    assert_eq!(
        entries(&kit.kept),
        BTreeMap::from([(new, kit.canary.values()[1].clone())]),
        "the entry before stays once the rotation is done"
    );
    assert!(
        found(&kit.vault, &both[0]).is_empty(),
        "the prints before stay"
    );
    assert_eq!(found(&kit.vault, &both[1]), [handle]);
}

/// A rotation holds no lock while its store may ask the person (decision T88): another command
/// takes the lock of the folder in the meantime.
#[test]
fn a_rotation_holds_no_lock_while_its_store_may_ask_the_person() {
    let scratch = Scratch::new("rotate-asks");
    let kept = Arc::new(Kept::default());
    let folder = scratch.folder();
    let canary = Canary::new(SEED, 2);
    let asked = handle("acme/asks");
    let first = plain(folder.root(), &kept, 5);
    let value = Secret::new(canary.values()[0].clone());
    first.add(adding(&asked), value).unwrap();
    let taken = Arc::new(Mutex::new(None));
    let meanwhile: Meanwhile = {
        let (folder, taken) = (folder.clone(), Arc::clone(&taken));
        Box::new(move || *taken.lock().unwrap() = Some(folder.lock().map(drop).is_ok()))
    };
    let vault = asking(folder.root(), &kept, meanwhile, true, 6);
    let value = Secret::new(canary.values()[1].clone());
    let change = vault.rotate(&asked, value).unwrap();
    assert_eq!(
        *taken.lock().unwrap(),
        Some(true),
        "the lock was held while the store could ask the person: Vault::rotate"
    );
    vault.done(change).unwrap();
    assert_eq!(delivered(&vault, &asked), canary.values()[1]);
}

/// Two rotations of one handle, the second made while the store of the first asks the person: the
/// first finds the record changed under the lock, removes its own entry and says so, and the
/// record and the entries are the second's.
#[test]
fn a_rotation_that_loses_the_race_removes_its_own_entry_and_says_so() {
    let scratch = Scratch::new("rotate-race");
    let kept = Arc::new(Kept::default());
    let root = scratch.folder().root().to_path_buf();
    let canary = Canary::new(SEED, 3);
    let raced = handle("acme/raced");
    plain(&root, &kept, 5)
        .add(adding(&raced), Secret::new(canary.values()[0].clone()))
        .unwrap();
    let meanwhile: Meanwhile = {
        let (root, kept, raced) = (root.clone(), Arc::clone(&kept), raced.clone());
        let second = canary.values()[2].clone();
        Box::new(move || {
            let other = plain(&root, &kept, 7);
            let change = other.rotate(&raced, Secret::new(second)).unwrap();
            other.done(change).unwrap();
        })
    };
    let vault = asking(&root, &kept, meanwhile, true, 6);
    let value = Secret::new(canary.values()[1].clone());
    assert_eq!(
        vault.rotate(&raced, value).err(),
        Some(VaultError::Raced(raced.clone()))
    );
    assert_eq!(
        entries(&kept),
        BTreeMap::from([(entry_of(&vault, &raced), canary.values()[2].clone())]),
        "the store holds the entry of the rotation that lost: Vault::rotate"
    );
    assert_eq!(delivered(&vault, &raced), canary.values()[2]);
}

/// A rotation that finds the lock held after it stored its value removes the new entry again and
/// says that the vault is busy, and the record names the value before; where the store does not
/// remove the new entry, the rotation says which entry is left.
#[test]
fn a_rotation_that_does_not_finish_removes_its_entry_or_says_it_is_left() {
    for removes in [true, false] {
        let scratch = Scratch::new(if removes {
            "rotate-busy"
        } else {
            "rotate-left"
        });
        let kept = Arc::new(Kept::default());
        let folder = scratch.folder();
        let canary = Canary::new(SEED, 2);
        let late = handle("acme/late");
        plain(folder.root(), &kept, 5)
            .add(adding(&late), Secret::new(canary.values()[0].clone()))
            .unwrap();
        let before = entries(&kept);
        let held = Arc::new(Mutex::new(None));
        let meanwhile: Meanwhile = {
            let (folder, held) = (folder.clone(), Arc::clone(&held));
            Box::new(move || *held.lock().unwrap() = Some(folder.lock().unwrap()))
        };
        let vault = asking(folder.root(), &kept, meanwhile, removes, 6);
        let value = Secret::new(canary.values()[1].clone());
        let error = vault.rotate(&late, value).err();
        drop(held);
        assert_eq!(delivered(&vault, &late), canary.values()[0]);
        if removes {
            assert_eq!(error, Some(VaultError::Busy));
            assert_eq!(entries(&kept), before, "the new entry of a rotation stays");
        } else {
            let Some(VaultError::Left { error, entry, .. }) = error else {
                panic!("an entry left is not said: {error:?}");
            };
            assert_eq!(*error, VaultError::Busy);
            assert_eq!(entries(&kept).len(), 2);
            assert!(entries(&kept).contains_key(&entry));
            assert!(!before.contains_key(&entry));
        }
    }
}

/// A new value is held to the delivery of its handle, as at an add, and a refused value leaves
/// the record and the store as they were.
#[test]
fn a_rotated_value_is_held_to_the_delivery_of_its_handle() {
    let kit = kit("rotate-held");
    let handle = kit.add("acme/held", Delivery::Environment, everything(), 0);
    let before = (kit.vault.records().unwrap(), entries(&kit.kept));
    let refused = [
        (b"short".to_vec(), VaultError::TooShort),
        (Vec::new(), VaultError::Value("the value is empty")),
        (
            vec![b'a'; MOST + 1],
            VaultError::Value("the value is larger than any store keeps"),
        ),
    ];
    for (bytes, error) in refused {
        let value = Secret::new(bytes);
        assert_eq!(kit.vault.rotate(&handle, value).err(), Some(error));
    }
    let mut nul = kit.canary.values()[1].clone();
    nul.push(0);
    let carried = kit.vault.rotate(&handle, Secret::new(nul)).err();
    assert!(matches!(carried, Some(VaultError::Value(_))), "{carried:?}");
    assert_eq!((kit.vault.records().unwrap(), entries(&kit.kept)), before);
    let brokered = kit.add("acme/brokered", Delivery::Brokered, everything(), 2);
    let change = kit
        .vault
        .rotate(&brokered, Secret::new(b"short".to_vec()))
        .unwrap();
    let Change::Rotated { after, .. } = change else {
        panic!("a rotation is no rotation: {change:?}");
    };
    assert_eq!(after.guard, Guard::TooShort);
}

/// A rotation, a new scope or a removal of a handle that the vault does not hold, or holds for
/// another node, is refused as unknown and writes nothing; a scope that names one twice is
/// refused.
#[test]
fn a_change_of_a_handle_that_the_vault_does_not_hold_is_refused() {
    let kit = kit("change-unknown");
    let missing = handle("acme/missing");
    let value = Secret::new(kit.canary.values()[0].clone());
    let unknown = Some(VaultError::Unknown(missing.clone()));
    assert_eq!(kit.vault.rotate(&missing, value).err(), unknown);
    assert_eq!(kit.vault.rescope(&missing, everything()).err(), unknown);
    assert_eq!(kit.vault.remove(&missing).err(), unknown);
    let elsewhere = kit.add("acme/elsewhere", Delivery::Environment, everything(), 1);
    let mut book = Book::default();
    let mut record = kit.vault.record(&elsewhere).unwrap().unwrap();
    record.node = node(2);
    book.put(record);
    PlainFiles
        .write(&kit.scratch.folder().book(), &book.to_text(kit.vault.id()))
        .unwrap();
    let unknown = Some(VaultError::Unknown(elsewhere.clone()));
    let value = Secret::new(kit.canary.values()[2].clone());
    assert_eq!(kit.vault.rotate(&elsewhere, value).err(), unknown);
    assert_eq!(kit.vault.rescope(&elsewhere, everything()).err(), unknown);
    assert_eq!(kit.vault.remove(&elsewhere).err(), unknown);
    let twice = Scope {
        roles: Reach::Only {
            only: vec![role("builder"), role("builder")],
        },
        ..everything()
    };
    assert_eq!(
        kit.vault.rescope(&elsewhere, twice).err(),
        Some(VaultError::Scope)
    );
}

/// A new scope holds from the next use on, and a removed handle is delivered no more; the entry of
/// a removed handle stays until the removal is done.
#[test]
fn a_new_scope_and_a_removal_hold_from_the_next_use() {
    let kit = kit("rescope-remove");
    let handle = kit.add("acme/scoped", Delivery::Environment, everything(), 0);
    let entry = entry_of(&kit.vault, &handle);
    let change = kit.vault.rescope(&handle, only_role("reviewer")).unwrap();
    assert!(
        matches!(&change, Change::Scoped { after, .. } if after.scope == only_role("reviewer"))
    );
    kit.vault.done(change).unwrap();
    let ask = Ask {
        handle: handle.clone(),
        variable: VariableName::try_from("SCOPED_KEY".to_owned()).unwrap(),
    };
    let (events, _) = written(
        kit.vault
            .environment(&session("builder"), std::slice::from_ref(&ask))
            .unwrap(),
    );
    assert_eq!(what(&events[0]).1, Err(DenyReason::Role {}));
    let change = kit.vault.remove(&handle).unwrap();
    assert_eq!(kit.vault.record(&handle).unwrap(), None);
    let (events, _) = written(
        kit.vault
            .environment(&session("reviewer"), std::slice::from_ref(&ask))
            .unwrap(),
    );
    assert_eq!(what(&events[0]).1, Err(DenyReason::Unknown {}));
    assert!(
        entries(&kit.kept).contains_key(&entry),
        "a removal removes its entry before it is done"
    );
    let text = text_of(&kit.canary.values()[0]);
    assert_eq!(
        found(&kit.vault, &text),
        core::slice::from_ref(&handle),
        "the prints of a removed handle stay until the removal is done"
    );
    kit.vault.done(change).unwrap();
    assert!(
        entries(&kit.kept).is_empty(),
        "a removal that is done keeps its entry"
    );
    assert!(
        found(&kit.vault, &text).is_empty(),
        "the prints of a removed handle stay once the removal is done"
    );
}

/// Each change that the daemon refused is taken back: the book holds the record as it was, and
/// the store holds the entries it held before the change.
#[test]
fn a_change_that_the_daemon_refused_is_taken_back() {
    let kit = kit("undo");
    let kept = kit.add("acme/kept", Delivery::Environment, everything(), 0);
    let start = (kit.vault.records().unwrap(), entries(&kit.kept));
    let value = Secret::new(kit.canary.values()[1].clone());
    let added = kit.vault.add(adding(&handle("acme/new")), value).unwrap();
    let value = Secret::new(kit.canary.values()[2].clone());
    let changes = [
        Change::from(added),
        kit.vault.rotate(&kept, value).unwrap(),
        kit.vault.rescope(&kept, only_role("reviewer")).unwrap(),
        kit.vault.remove(&kept).unwrap(),
    ];
    for change in changes.into_iter().rev() {
        let shown = format!("{change:?}");
        kit.vault
            .undo(change)
            .unwrap_or_else(|error| panic!("{shown}: {error:?}"));
    }
    assert_eq!((kit.vault.records().unwrap(), entries(&kit.kept)), start);
    assert_eq!(delivered(&kit.vault, &kept), kit.canary.values()[0]);
    let values = kit.canary.values();
    assert_eq!(
        found(&kit.vault, &text_of(&values[0])),
        core::slice::from_ref(&kept),
        "an undo of a rotation leaves the prints of the value before"
    );
    for value in &values[1..3] {
        assert!(
            found(&kit.vault, &text_of(value)).is_empty(),
            "an undo leaves the prints of a value it took back"
        );
    }
}

/// A rotation taken back after a check took the prints anew under a new key, which then hold the
/// new value alone, brings its record back unseen: the matcher stays closed until the next check
/// takes the prints of the value before again (decision T134).
#[test]
fn an_undo_of_a_rotation_whose_prints_were_taken_anew_closes_the_matcher_until_check() {
    let kit = kit("undo-rekeyed");
    let handle = kit.add("acme/rekeyed", Delivery::Environment, everything(), 0);
    let values = kit.canary.values();
    let value = Secret::new(values[1].clone());
    let rotated = kit.vault.rotate(&handle, value).unwrap();
    kit.take(&kit.key_entry()).unwrap();
    kit.vault.check().unwrap();
    assert!(found(&kit.vault, &text_of(&values[0])).is_empty());
    kit.vault.undo(rotated).unwrap();
    let record = kit.vault.record(&handle).unwrap().unwrap();
    assert!(!record.seen, "the value before comes back unseen");
    assert_eq!(
        kit.vault.matcher().err(),
        Some(VaultError::Matcher("a guarded value has no fingerprints")),
        "a matcher is made without the prints of the value before: Vault::undo"
    );
    kit.vault.check().unwrap();
    assert_eq!(
        found(&kit.vault, &text_of(&values[0])),
        core::slice::from_ref(&handle)
    );
    assert!(found(&kit.vault, &text_of(&values[1])).is_empty());
}

/// A change that another command changed again before it was taken back is left to the other,
/// and says so as an undo that was overtaken. The entry that a rotation or a removal switched
/// away from, which no record names any more, leaves its store; the entry that an add or a
/// rotation stored stays for the record of the other command. No entry stays that no record and
/// no answer names.
#[test]
fn an_undo_after_another_change_leaves_the_other_change() {
    let kit = kit("undo-raced");
    let handle = kit.add("acme/twice", Delivery::Environment, everything(), 0);
    let before = entry_of(&kit.vault, &handle);
    let value = Secret::new(kit.canary.values()[1].clone());
    let rotated = kit.vault.rotate(&handle, value).unwrap();
    let scoped = kit.vault.rescope(&handle, only_role("reviewer")).unwrap();
    let records = kit.vault.records().unwrap();
    let mut left = entries(&kit.kept);
    assert!(
        left.remove(&before).is_some(),
        "the entry before is kept until the undo"
    );
    assert_eq!(
        kit.vault.undo(rotated).err(),
        Some(VaultError::Overtaken(handle.clone()))
    );
    assert_eq!(
        (kit.vault.records().unwrap(), entries(&kit.kept)),
        (records, left),
        "the record of the other command stays, and the entry before left its store"
    );
    assert_eq!(
        entries(&kit.kept)[&entry_of(&kit.vault, &handle)],
        kit.canary.values()[1],
        "the record names the new value"
    );
    kit.vault.done(scoped).unwrap();
    // A removal that another command overtook by adding the handle again.
    let gone = entry_of(&kit.vault, &handle);
    let removed = kit.vault.remove(&handle).unwrap();
    kit.add("acme/twice", Delivery::Environment, everything(), 2);
    assert_eq!(
        kit.vault.undo(removed).err(),
        Some(VaultError::Overtaken(handle.clone()))
    );
    assert!(
        !entries(&kit.kept).contains_key(&gone),
        "the entry of the removed value left its store"
    );
    assert_eq!(delivered(&kit.vault, &handle), kit.canary.values()[2]);
    // A new scope and an add that another command overtook leave every entry.
    let scoped = kit.vault.rescope(&handle, only_role("reviewer")).unwrap();
    let removed = kit.vault.remove(&handle).unwrap();
    let kept = entries(&kit.kept);
    assert_eq!(
        kit.vault.undo(scoped).err(),
        Some(VaultError::Overtaken(handle.clone()))
    );
    kit.vault.undo(removed).unwrap();
    assert_eq!(entries(&kit.kept), kept);
    let new = Handle::try_from("vault:acme/new".to_owned()).unwrap();
    let value = Secret::new(kit.canary.values()[0].clone());
    let added = Change::from(kit.vault.add(adding(&new), value).unwrap());
    let stored = entry_of(&kit.vault, &new);
    let value = Secret::new(kit.canary.values()[1].clone());
    let rotated = kit.vault.rotate(&new, value).unwrap();
    assert_eq!(
        kit.vault.undo(added).err(),
        Some(VaultError::Overtaken(new.clone()))
    );
    assert!(
        entries(&kit.kept).contains_key(&stored),
        "the entry of the add stays, as the undo of the rotation names it again"
    );
    kit.vault.undo(rotated).unwrap();
    assert_eq!(delivered(&kit.vault, &new), kit.canary.values()[0]);
    assert_eq!(entries(&kit.kept).len(), kept.len() + 1);
}

/// An undo that another command overtook, whose store does not remove the entry that the change
/// switched away from, names that entry: no value stays in a store that nothing names.
#[test]
fn an_overtaken_undo_whose_store_keeps_the_entry_before_names_it() {
    let scratch = Scratch::new("overtaken-stays");
    let kept = Arc::new(Kept::default());
    let root = scratch.folder().root().to_path_buf();
    let canary = Canary::new(SEED, 2);
    let stays = handle("acme/overtaken");
    let vault = asking(&root, &kept, Box::new(|| ()), false, 6);
    vault
        .add(adding(&stays), Secret::new(canary.values()[0].clone()))
        .unwrap();
    let old = entry_of(&vault, &stays);
    let rotated = vault
        .rotate(&stays, Secret::new(canary.values()[1].clone()))
        .unwrap();
    let _scoped = vault.rescope(&stays, only_role("reviewer")).unwrap();
    let Some(VaultError::Left {
        error,
        entry,
        removal,
    }) = vault.undo(rotated).err()
    else {
        panic!("an entry before that stays is not named");
    };
    assert_eq!(*error, VaultError::Overtaken(stays));
    assert_eq!(entry, old);
    assert_eq!(
        removal,
        BackendError::Failed("the store refused".to_owned())
    );
}

/// Where a store does not remove the entry that a finished or a taken back change no longer
/// names, the change stands and the entry is said.
#[test]
fn an_entry_that_the_store_does_not_remove_is_said() {
    let scratch = Scratch::new("stays");
    let kept = Arc::new(Kept::default());
    let root = scratch.folder().root().to_path_buf();
    let canary = Canary::new(SEED, 2);
    let stays = handle("acme/stays");
    let vault = asking(&root, &kept, Box::new(|| ()), false, 5);
    vault
        .add(adding(&stays), Secret::new(canary.values()[0].clone()))
        .unwrap();
    let old = entry_of(&vault, &stays);
    let value = Secret::new(canary.values()[1].clone());
    let rotated = vault.rotate(&stays, value).unwrap();
    let Some(VaultError::Stays { entry, removal }) = vault.done(rotated).err() else {
        panic!("an entry that stays is not said");
    };
    assert_eq!(entry, old);
    assert_eq!(
        removal,
        BackendError::Failed("the store refused".to_owned())
    );
    let new = entry_of(&vault, &stays);
    let removed = vault.remove(&stays).unwrap();
    let undone = vault.undo(removed);
    assert_eq!(undone, Ok(()), "putting a record back calls no store");
    let added = Change::Added(vault.record(&stays).unwrap().unwrap());
    let Some(VaultError::Stays { entry, .. }) = vault.undo(added).err() else {
        panic!("an entry that stays is not said");
    };
    assert_eq!(entry, new);
    assert_eq!(vault.record(&stays).unwrap(), None);
}

/// The slot of what a test runs meanwhile, which it arms after it opened its vault.
type Slot = Arc<Mutex<Option<Meanwhile>>>;

/// Files that run what is armed in their slot once, at the first read of the file named `at`.
struct Reading {
    at: &'static str,
    slot: Slot,
}

impl Files for Reading {
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.write(path, bytes)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        PlainFiles.create(path, bytes)
    }

    fn read(&self, path: &Path) -> std::io::Result<Vec<u8>> {
        if path.file_name().is_some_and(|name| name == self.at) {
            let meanwhile = self.slot.lock().unwrap().take();
            if let Some(meanwhile) = meanwhile {
                meanwhile();
            }
        }
        PlainFiles.read(path)
    }

    fn remove(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.remove(path)
    }

    fn list(&self, folder: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
        PlainFiles.list(folder)
    }
}

/// Files whose write of the file named `at` fails while `armed` holds, as a full disk would.
struct Full {
    at: &'static str,
    armed: Arc<std::sync::atomic::AtomicBool>,
}

impl Files for Full {
    fn folder(&self, path: &Path) -> std::io::Result<()> {
        PlainFiles.folder(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if self.armed.load(Ordering::SeqCst) && path.file_name().is_some_and(|name| name == self.at)
        {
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

/// A store that runs what is armed in its slot once, when the key of the matcher is read, as a
/// store that asks the person before it gives the key.
struct KeyAsking {
    kept: Arc<Kept>,
    slot: Slot,
}

impl Backend for KeyAsking {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        Shared(Arc::clone(&self.kept)).put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        if entry.handle().is_none() {
            let meanwhile = self.slot.lock().unwrap().take();
            if let Some(meanwhile) = meanwhile {
                meanwhile();
            }
        }
        Shared(Arc::clone(&self.kept)).get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        Shared(Arc::clone(&self.kept)).remove(entry)
    }
}

/// A check reads the book and then the prints. A rotation from another opening that lands between
/// the two reads switches a record that the check read to a value that the check never read: the
/// check says that the vault is busy and writes nothing, and the matcher keeps finding the new
/// value (decision T139).
#[test]
fn a_check_that_a_rotation_overtakes_says_busy_and_the_matcher_finds_the_new_value() {
    let scratch = Scratch::new("check-overtaken");
    let kept = Arc::new(Kept::default());
    let root = scratch.folder().root().to_path_buf();
    let canary = Canary::new(SEED, 2);
    let overtaken = handle("acme/overtaken");
    let first = plain(&root, &kept, 5);
    first
        .add(adding(&overtaken), Secret::new(canary.values()[0].clone()))
        .unwrap();
    let slot: Slot = Arc::new(Mutex::new(None));
    let files = Reading {
        at: "known.json",
        slot: Arc::clone(&slot),
    };
    let checking = opened(
        &root,
        Box::new(Shared(Arc::clone(&kept))),
        Arc::new(files),
        7,
    );
    let pending: Arc<Mutex<Option<Change>>> = Arc::new(Mutex::new(None));
    {
        let (root, kept, overtaken, pending) = (
            root.clone(),
            Arc::clone(&kept),
            overtaken.clone(),
            Arc::clone(&pending),
        );
        let new = canary.values()[1].clone();
        *slot.lock().unwrap() = Some(Box::new(move || {
            let other = plain(&root, &kept, 6);
            let rotated = other.rotate(&overtaken, Secret::new(new)).unwrap();
            *pending.lock().unwrap() = Some(rotated);
        }));
    }
    assert_eq!(
        checking.check().err(),
        Some(VaultError::Busy),
        "a check writes the prints of a value that a rotation replaced: Vault::check"
    );
    let rotated = pending.lock().unwrap().take().expect("the rotation ran");
    assert!(first.record(&overtaken).unwrap().unwrap().seen);
    assert_eq!(
        found(&first, &text_of(&canary.values()[1])),
        core::slice::from_ref(&overtaken)
    );
    first.done(rotated).unwrap();
    checking.check().unwrap();
    assert_eq!(
        found(&first, &text_of(&canary.values()[1])),
        core::slice::from_ref(&overtaken)
    );
    assert!(found(&first, &text_of(&canary.values()[0])).is_empty());
}

/// A rotation to a value that shares prints with the value before, as `abcdefghijkl` and
/// `1bcdefghijkl` share those of base64 at the offset of one byte, taken back: each print of the
/// new value is taken out once, so every print of the value before stays, and the matcher finds
/// each of its forms.
#[test]
fn an_undo_keeps_each_print_that_the_value_before_shares_with_the_new_value() {
    let kit = kit("undo-shared");
    let shared = handle("acme/shared");
    let old = b"abcdefghijkl".to_vec();
    kit.vault
        .add(adding(&shared), Secret::new(old.clone()))
        .unwrap();
    let before = kit.vault.known().unwrap().prints().to_vec();
    assert_eq!(before.len(), Form::ALL.len());
    let new = Secret::new(b"1bcdefghijkl".to_vec());
    let rotated = kit.vault.rotate(&shared, new).unwrap();
    let joined = kit.vault.known().unwrap().prints().to_vec();
    assert!(
        before
            .iter()
            .any(|print| joined.iter().filter(|other| *other == print).count() > 1),
        "the two values share a print"
    );
    kit.vault.undo(rotated).unwrap();
    assert!(kit.vault.record(&shared).unwrap().unwrap().seen);
    assert_eq!(
        kit.vault.known().unwrap().prints(),
        before.as_slice(),
        "an undo takes a print that the value before shares: Vault::undo"
    );
    for form in Form::ALL {
        assert_eq!(
            found(&kit.vault, &text_of(&form.encode(&old))),
            core::slice::from_ref(&shared),
            "{form:?}"
        );
    }
}

/// A rotation reads the key of the matcher outside the lock, as a store may ask the person for it
/// (decision T88): another command takes the lock while the key is read.
#[test]
fn a_rotation_reads_the_key_of_the_matcher_outside_the_lock() {
    let scratch = Scratch::new("rotate-key-read");
    let kept = Arc::new(Kept::default());
    let folder = scratch.folder();
    let canary = Canary::new(SEED, 2);
    let asked = handle("acme/key");
    plain(folder.root(), &kept, 5)
        .add(adding(&asked), Secret::new(canary.values()[0].clone()))
        .unwrap();
    let slot: Slot = Arc::new(Mutex::new(None));
    let store = KeyAsking {
        kept: Arc::clone(&kept),
        slot: Arc::clone(&slot),
    };
    let vault = opened(folder.root(), Box::new(store), Arc::new(PlainFiles), 6);
    let taken = Arc::new(Mutex::new(None));
    {
        let (folder, taken) = (folder.clone(), Arc::clone(&taken));
        *slot.lock().unwrap() = Some(Box::new(move || {
            *taken.lock().unwrap() = Some(folder.lock().map(drop).is_ok());
        }));
    }
    let rotated = vault
        .rotate(&asked, Secret::new(canary.values()[1].clone()))
        .unwrap();
    assert_eq!(
        *taken.lock().unwrap(),
        Some(true),
        "the lock is held while the store of the key may ask the person: Vault::rotate"
    );
    vault.done(rotated).unwrap();
}

/// A rotation whose prints cannot be taken is refused as an add is, and removes its entry: where
/// the key of the matcher is missing, where the prints were taken under another key, and where
/// `known.json` does not read. The record and the entries stay as they were.
#[test]
fn a_rotation_whose_prints_cannot_be_taken_is_refused_and_removes_its_entry() {
    let kit = kit("rotate-unprinted");
    let refused = kit.add("acme/refused", Delivery::Environment, everything(), 0);
    let values = kit.canary.values();
    let record = kit.vault.record(&refused).unwrap();
    let known = kit.scratch.folder().known();
    for words in [
        "the key of the matcher is missing",
        "the fingerprints were taken under another key",
        "the fingerprints do not read",
    ] {
        match words {
            "the key of the matcher is missing" => drop(kit.take(&kit.key_entry()).unwrap()),
            "the fingerprints were taken under another key" => {
                let other = Secret::new(vec![7; MATCHER_KEY]);
                let mut entries = kit.kept.entries.lock().unwrap();
                entries.insert(kit.key_entry(), other);
            }
            _ => PlainFiles.write(&known, b"not json").unwrap(),
        }
        let before = entries(&kit.kept);
        let value = Secret::new(values[1].clone());
        assert_eq!(
            kit.vault.rotate(&refused, value).err(),
            Some(VaultError::Matcher(words)),
            "a rotation is done without the prints of its value: Vault::rotate"
        );
        assert_eq!(kit.vault.record(&refused).unwrap(), record);
        assert_eq!(entries(&kit.kept), before);
        kit.vault.check().unwrap();
    }
}

/// A `done` after a check took the prints anew under a new key leaves them: the matcher finds the
/// value that the book delivers.
#[test]
fn a_done_after_a_check_under_a_new_key_leaves_the_prints_of_the_check() {
    let kit = kit("done-rekeyed");
    let values = kit.canary.values();
    let rekeyed = kit.add("acme/rekeyed", Delivery::Environment, everything(), 0);
    let rotated = kit
        .vault
        .rotate(&rekeyed, Secret::new(values[1].clone()))
        .unwrap();
    kit.take(&kit.key_entry()).unwrap();
    kit.vault.check().unwrap();
    kit.vault.done(rotated).unwrap();
    assert_eq!(
        found(&kit.vault, &text_of(&values[1])),
        core::slice::from_ref(&rekeyed),
        "a done narrows prints taken under another key: Vault::done"
    );
}

/// A `done` of a rotation that a later rotation of the handle followed leaves the prints: the
/// matcher finds the value of the later rotation.
#[test]
fn a_stale_done_after_a_later_rotation_leaves_the_prints() {
    let kit = kit("done-twice");
    let values = kit.canary.values();
    let twice = kit.add("acme/twice", Delivery::Environment, everything(), 0);
    let first = kit
        .vault
        .rotate(&twice, Secret::new(values[1].clone()))
        .unwrap();
    let second = kit
        .vault
        .rotate(&twice, Secret::new(values[2].clone()))
        .unwrap();
    kit.vault.done(first).unwrap();
    assert_eq!(
        found(&kit.vault, &text_of(&values[2])),
        core::slice::from_ref(&twice),
        "a done narrows the prints of a handle that a later rotation changed: Vault::done"
    );
    kit.vault.done(second).unwrap();
}

/// A `done` after a check read a value that the person changed behind the vault, under the same
/// key, leaves the prints of the check: it puts back no prints of its rotation over them.
#[test]
fn a_done_after_a_check_of_a_value_changed_behind_the_vault_leaves_the_prints_of_the_check() {
    let kit = kit("done-behind");
    let values = kit.canary.values();
    let behind = kit.add("acme/behind", Delivery::Environment, everything(), 0);
    let rotated = kit
        .vault
        .rotate(&behind, Secret::new(values[1].clone()))
        .unwrap();
    kit.kept.put(&kit.vault, &behind, &values[2]);
    kit.vault.check().unwrap();
    kit.vault.done(rotated).unwrap();
    assert_eq!(
        found(&kit.vault, &text_of(&values[2])),
        core::slice::from_ref(&behind),
        "a done puts back prints that a check replaced: Vault::done"
    );
}

/// A write of the prints that fails in a rotation, and a write of the book that fails in an undo,
/// each leave the matcher finding the value that the book delivers: the prints are widened before
/// the book is written and narrowed after it.
#[test]
fn a_write_that_fails_in_a_rotation_or_an_undo_leaves_the_value_of_the_book_found() {
    for (at, undo) in [("known.json", false), ("handles.json", true)] {
        let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let files = Full {
            at,
            armed: Arc::clone(&armed),
        };
        let kit = kit_with(&format!("write-order-{undo}"), Arc::new(files));
        let values = kit.canary.values();
        let faulted = kit.add("acme/faulted", Delivery::Environment, everything(), 0);
        let (changed, given) = if undo {
            let rotated = kit
                .vault
                .rotate(&faulted, Secret::new(values[1].clone()))
                .unwrap();
            armed.store(true, Ordering::SeqCst);
            (kit.vault.undo(rotated), &values[1])
        } else {
            armed.store(true, Ordering::SeqCst);
            let value = Secret::new(values[1].clone());
            (kit.vault.rotate(&faulted, value).map(drop), &values[0])
        };
        armed.store(false, Ordering::SeqCst);
        assert!(changed.is_err(), "{at}");
        assert!(kit.vault.record(&faulted).unwrap().unwrap().seen, "{at}");
        assert_eq!(&delivered(&kit.vault, &faulted), given, "{at}");
        assert_eq!(
            found(&kit.vault, &text_of(given)),
            core::slice::from_ref(&faulted),
            "the matcher misses the value of the book after a failed write of {at}"
        );
    }
}

/// The `Debug` of a rotation says how many prints it took, and shows none of them.
#[test]
fn the_debug_of_a_rotation_shows_no_print() {
    let kit = kit("rotate-debug");
    let shown = kit.add("acme/shown", Delivery::Environment, everything(), 0);
    let value = Secret::new(kit.canary.values()[1].clone());
    let rotated = kit.vault.rotate(&shown, value).unwrap();
    let debug = format!("{rotated:?}");
    assert!(debug.contains("Printed(13 prints)"), "{debug}");
    assert!(!debug.contains("Print {"), "{debug}");
    kit.vault.done(rotated).unwrap();
}

/// A session that started before a rotation, or before a removal, holds the old value in its
/// environment, and outlives the change: [`Vault::finish`] removes the entry that the book no
/// longer names and leaves every print, so the matcher still finds the old value in what that
/// session prints (decision T148), and finds the new one too.
#[test]
fn a_session_that_outlives_a_change_finished_by_the_command_line_is_still_matched() {
    let kit = kit("finish");
    let rotated = kit.add(
        "acme/finish-rotated",
        Delivery::Environment,
        everything(),
        0,
    );
    let removed = kit.add(
        "acme/finish-removed",
        Delivery::Environment,
        everything(),
        1,
    );
    let held = delivered(&kit.vault, &rotated);
    assert_eq!(
        held,
        kit.canary.values()[0],
        "the session holds the old value"
    );
    let value = Secret::new(kit.canary.values()[2].clone());
    let change = kit.vault.rotate(&rotated, value).unwrap();
    let new = entry_of(&kit.vault, &rotated);
    kit.vault.finish(change).unwrap();
    let removal = kit.vault.remove(&removed).unwrap();
    kit.vault.finish(removal).unwrap();
    assert_eq!(
        entries(&kit.kept),
        BTreeMap::from([(new, kit.canary.values()[2].clone())]),
        "the entries that no record names go once the changes are finished"
    );
    assert_eq!(
        found(&kit.vault, &text_of(&held)),
        core::slice::from_ref(&rotated),
        "what the session prints of its old value is still found"
    );
    assert_eq!(
        found(&kit.vault, &text_of(&kit.canary.values()[2])),
        core::slice::from_ref(&rotated)
    );
    assert_eq!(
        found(&kit.vault, &text_of(&kit.canary.values()[1])),
        [removed],
        "a removed value is still found"
    );
    let added = Change::Added(kit.vault.record(&rotated).unwrap().unwrap());
    kit.vault.finish(added).unwrap();
    assert_eq!(
        entries(&kit.kept).len(),
        1,
        "an add that is finished keeps its entry"
    );
}
