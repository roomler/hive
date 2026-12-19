//! The tests of the changes after an add: a rotation in two steps that holds no lock while its
//! store may ask the person (decision T88), a new scope, a removal, and each finished or taken
//! back. The store is the test's own, in memory, and the values are the kit's canary values.

use super::*;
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
/// mark, `seen` off and the time of the rotation, with the backend, the delivery and the scope
/// kept. The entry before stays until the change is done, and is then removed.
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
    assert_eq!(
        change,
        Change::Rotated {
            before: before.clone(),
            after: after.clone()
        }
    );
    assert_ne!(after.mark, before.mark, "a rotation writes over its entry");
    assert!(!after.seen);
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
    kit.vault.done(change).unwrap();
    assert_eq!(
        entries(&kit.kept),
        BTreeMap::from([(new, kit.canary.values()[1].clone())]),
        "the entry before stays once the rotation is done"
    );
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
    kit.vault.done(change).unwrap();
    assert!(
        entries(&kit.kept).is_empty(),
        "a removal that is done keeps its entry"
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
}

/// A change that another command changed again before it was taken back is left to the other:
/// the undo says that it raced and removes no entry that the other's record may name.
#[test]
fn an_undo_after_another_change_leaves_the_other_change() {
    let kit = kit("undo-raced");
    let handle = kit.add("acme/twice", Delivery::Environment, everything(), 0);
    let value = Secret::new(kit.canary.values()[1].clone());
    let rotated = kit.vault.rotate(&handle, value).unwrap();
    let scoped = kit.vault.rescope(&handle, only_role("reviewer")).unwrap();
    let after = (kit.vault.records().unwrap(), entries(&kit.kept));
    assert_eq!(
        kit.vault.undo(rotated).err(),
        Some(VaultError::Raced(handle.clone()))
    );
    assert_eq!((kit.vault.records().unwrap(), entries(&kit.kept)), after);
    kit.vault.done(scoped).unwrap();
    let removed = kit.vault.remove(&handle).unwrap();
    kit.add("acme/twice", Delivery::Environment, everything(), 2);
    assert_eq!(
        kit.vault.undo(removed).err(),
        Some(VaultError::Raced(handle))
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
