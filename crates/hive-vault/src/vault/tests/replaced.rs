//! A key of the matcher that another took the place of, since the store said once that it is
//! missing: which entries go with it, and above all which stay. The entry of the key that
//! `known.json` records is never removed, whatever another command does meanwhile, as the matcher
//! would be closed and the prints of removed handles lost.

use super::unsynced::{BOOK, Fails, FailsAt};
use super::*;
use crate::vault::{ANOTHER_KEY, Checked};

/// What a store of a test does at a call, by the name of the call and of the entry, before the
/// store answers: an error is then the answer.
type Hook = Box<dyn Fn(Call, &str) -> Option<BackendError> + Send + Sync>;

/// A call of a store.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Call {
    Put,
    Get,
    Remove,
}

/// A store over `kept` that asks `hook` before each call.
struct Hooked {
    kept: Arc<Kept>,
    hook: Hook,
}

impl Hooked {
    /// The answer of the hook, or the store itself.
    fn past(&self, call: Call, entry: &EntryName) -> Result<Shared, BackendError> {
        match (self.hook)(call, &entry.text()) {
            Some(error) => Err(error),
            None => Ok(Shared(Arc::clone(&self.kept))),
        }
    }
}

impl Backend for Hooked {
    fn kind(&self) -> BackendKind {
        BackendKind::System
    }

    fn most(&self) -> usize {
        MOST
    }

    fn put(&self, entry: &EntryName, value: &Secret) -> Result<(), BackendError> {
        self.past(Call::Put, entry)?.put(entry, value)
    }

    fn get(&self, entry: &EntryName) -> Result<Secret, BackendError> {
        self.past(Call::Get, entry)?.get(entry)
    }

    fn remove(&self, entry: &EntryName) -> Result<(), BackendError> {
        self.past(Call::Remove, entry)?.remove(entry)
    }
}

/// A command that takes a key of the matcher.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Command {
    Check,
    Add,
    Rotate,
}

impl Command {
    /// Runs it at `vault`, for the handle [`own`] and the first value of the canary of `kit`.
    fn run(self, vault: &Vault, kit: &Kit) -> Result<(), VaultError> {
        let value = Secret::new(kit.canary.values()[0].clone());
        match self {
            Self::Check => vault.check().map(drop),
            Self::Add => vault.add(adding(&own()), value).map(drop),
            Self::Rotate => vault.rotate(&own(), value).map(drop),
        }
    }
}

/// The handle that [`Command::run`] adds or rotates.
fn own() -> Handle {
    handle("acme/own")
}

/// A vault whose `known.json` records a key of the matcher and holds no print, so that a command
/// that does not find the key makes another; and the entry of the key. For a rotation it holds the
/// handle that is rotated, with a value too short to be guarded.
fn with_a_key(test: &str, command: Command) -> (Kit, String) {
    let kit = kit(test);
    if command == Command::Rotate {
        let short = Add {
            delivery: Some(Delivery::Brokered),
            ..adding(&own())
        };
        let added = kit.vault.add(short, Secret::new(b"short".to_vec()));
        assert_eq!(added.unwrap().record.guard, Guard::TooShort);
    }
    kit.vault.check().unwrap();
    let key = matcher_keys(&kit.kept).remove(0);
    (kit, key)
}

/// A second opening of the vault of `kit`, with the keys of `seed`, whose store asks `hook`.
fn beside(kit: &Kit, seed: u64, hook: Hook) -> Vault {
    let store = Hooked {
        kept: Arc::clone(&kit.kept),
        hook,
    };
    let root = kit.scratch.folder().root().to_path_buf();
    opened(&root, Box::new(store), Arc::new(PlainFiles), seed)
}

/// Moves the key in the entry `key` of `kit` to the entry without an id, where a build before the
/// ids kept it, and gives the name of that entry.
fn moved_before_the_ids(kit: &Kit, key: &str) -> String {
    let before = EntryName::matcher_without_id(kit.vault.id()).text();
    let mut entries = kit.kept.entries.lock().unwrap();
    let moved = entries.remove(key).unwrap();
    entries.insert(before.clone(), moved);
    before
}

/// The entry of the key that `known.json` of `kit` records.
fn recorded(kit: &Kit) -> String {
    let known = std::fs::read(kit.scratch.folder().known()).unwrap();
    let id = Known::from_text(&known).unwrap().key().unwrap();
    EntryName::matcher(kit.vault.id(), KeyId::of_bytes(id)).text()
}

/// A command is told wrongly that the key is missing and makes another; before it records it,
/// another command stores a value under the first, which is thereby the key in use. The first
/// command then removes the key that it made, and not the one in use.
#[test]
fn a_key_that_another_command_uses_before_the_new_one_is_recorded_stays() {
    for command in [Command::Check, Command::Add, Command::Rotate] {
        let (kit, key) = with_a_key("replaced-in-use", command);
        let other = beside(&kit, 7, Box::new(|_, _| None));
        let used = kit.canary.values()[1].clone();
        let (misread, stored) = (AtomicBool::new(false), AtomicBool::new(false));
        let first = key.clone();
        let vault = beside(
            &kit,
            6,
            Box::new(move |call, entry| {
                if call == Call::Get && entry == first && !misread.swap(true, Ordering::SeqCst) {
                    return Some(BackendError::Missing);
                }
                if call == Call::Put
                    && is_matcher_key(entry)
                    && !stored.swap(true, Ordering::SeqCst)
                {
                    let add = adding(&handle("acme/other"));
                    let _ = other.add(add, Secret::new(used.clone())).unwrap();
                }
                None
            }),
        );
        let answer = command.run(&vault, &kit);
        let expected = match command {
            Command::Check => Err(VaultError::Busy),
            Command::Add | Command::Rotate => Ok(()),
        };
        assert_eq!(answer, expected, "{command:?}");
        assert_eq!(recorded(&kit), key, "{command:?}: the other was first");
        assert_eq!(
            matcher_keys(&kit.kept),
            [key],
            "{command:?}: the key in use stays, and the one that was made goes"
        );
        let matcher = kit.vault.matcher().map(drop);
        assert_eq!(matcher, Ok(()), "{command:?}: Vault::matcher");
    }
}

/// The key that a command made and another was faster than stays in a store that does not remove it:
/// the command does not go on under the key of the other in silence, and its answer names the entry.
#[test]
fn a_key_that_was_made_too_late_and_stays_is_named() {
    for command in [Command::Add, Command::Rotate] {
        let (kit, key) = with_a_key("replaced-too-late", command);
        let other = beside(&kit, 7, Box::new(|_, _| None));
        let used = kit.canary.values()[1].clone();
        let (misread, stored) = (AtomicBool::new(false), AtomicBool::new(false));
        let first = key.clone();
        let vault = beside(
            &kit,
            6,
            Box::new(move |call, entry| match call {
                Call::Get if entry == first && !misread.swap(true, Ordering::SeqCst) => {
                    Some(BackendError::Missing)
                }
                Call::Put if is_matcher_key(entry) && !stored.swap(true, Ordering::SeqCst) => {
                    let add = adding(&handle("acme/other"));
                    let _ = other.add(add, Secret::new(used.clone())).unwrap();
                    None
                }
                Call::Remove if is_matcher_key(entry) => {
                    Some(BackendError::Failed("removes no key".to_owned()))
                }
                _ => None,
            }),
        );
        let answer = command.run(&vault, &kit);
        let Err(VaultError::Left { error, entry, .. }) = answer else {
            panic!("{command:?}: {answer:?}");
        };
        assert_eq!(*error, VaultError::Matcher(ANOTHER_KEY), "{command:?}");
        assert_eq!(recorded(&kit), key, "{command:?}");
        let mut stays = [key, entry];
        stays.sort();
        assert_eq!(matcher_keys(&kit.kept), stays, "{command:?}");
    }
}

/// A check whose recorded key is gone takes the one in the entry without an id, and records it: that
/// entry holds the key in use from then on, and stays.
#[test]
fn an_entry_without_an_id_whose_key_a_check_takes_stays() {
    let (kit, key) = with_a_key("replaced-by-the-entry-without-an-id", Command::Check);
    let before = moved_before_the_ids(&kit, &key);
    let other = Secret::new(vec![9; MATCHER_KEY]);
    let mut entries = kit.kept.entries.lock().unwrap();
    entries.insert(before.clone(), other);
    drop(entries);
    kit.vault.check().unwrap();
    assert_ne!(recorded(&kit), key, "the check took the other key");
    assert_eq!(matcher_keys(&kit.kept), [before]);
    let _ = kit.add("acme/one", Delivery::Environment, everything(), 1);
    assert_eq!(kit.vault.matcher().map(drop), Ok(()));
}

/// In a home of a build before the ids, the entry without an id holds the key that is replaced: an
/// add and a rotation remove it.
#[test]
fn an_entry_without_an_id_whose_key_is_replaced_goes() {
    for command in [Command::Add, Command::Rotate] {
        let (kit, key) = with_a_key("replaced-without-an-id", command);
        let before = moved_before_the_ids(&kit, &key);
        let misread = AtomicBool::new(false);
        let vault = beside(
            &kit,
            6,
            Box::new(move |call, entry| {
                let wrong =
                    call == Call::Get && entry == before && !misread.swap(true, Ordering::SeqCst);
                wrong.then_some(BackendError::Missing)
            }),
        );
        assert_eq!(command.run(&vault, &kit), Ok(()), "{command:?}");
        assert_ne!(recorded(&kit), key, "{command:?}: another key is recorded");
        assert_eq!(matcher_keys(&kit.kept), [recorded(&kit)], "{command:?}");
        assert_eq!(kit.vault.matcher().map(drop), Ok(()), "{command:?}");
    }
}

/// A check whose new key replaced one that the store does not remove stands: it names the entry of
/// the key, and gives what it found of each handle, those that did not read among them.
#[test]
fn a_check_that_leaves_the_key_before_still_says_what_each_handle_read() {
    let kit = kit("replaced-check-stays");
    let one = kit.add("acme/one", Delivery::Environment, everything(), 0);
    let two = kit.add("acme/two", Delivery::Environment, everything(), 1);
    let key = matcher_keys(&kit.kept).remove(0);
    let record = kit.vault.record(&two).unwrap().unwrap();
    let unread = EntryName::new(kit.vault.id(), &two, &record.mark).text();
    let first = key.clone();
    let vault = beside(
        &kit,
        6,
        Box::new(move |call, entry| match call {
            Call::Get if entry == first || entry == unread => Some(BackendError::Missing),
            Call::Remove if entry == first => Some(stays()),
            Call::Put | Call::Get | Call::Remove => None,
        }),
    );
    let missing = Err(VaultError::Backend(BackendError::Missing));
    let expected = VaultError::KeyStays {
        checked: vec![
            Checked {
                handle: one,
                read: Ok(()),
            },
            Checked {
                handle: two,
                read: missing,
            },
        ],
        entry: key.clone(),
        removal: stays(),
    };
    assert_eq!(vault.check(), Err(expected));
    assert_ne!(recorded(&kit), key, "the check stands");
}

/// The answer to `command` where the store says wrongly that the key is missing and does not remove
/// its entry, so that the add or the rotation is to be taken back, over `files`. `meanwhile` runs
/// as the store refuses to remove the entry, and with `keeps` the store removes no value either.
/// With it the vault and the entry of the key.
fn to_be_taken_back(
    command: Command,
    files: Arc<dyn Files>,
    keeps: bool,
    meanwhile: impl FnOnce(&Kit) -> Box<dyn Fn() + Send + Sync>,
) -> (Kit, String, Result<(), VaultError>) {
    let (kit, key) = with_a_key("replaced-taken-back", command);
    let (meanwhile, first) = (meanwhile(&kit), key.clone());
    let hook: Hook = Box::new(move |call, entry| match call {
        Call::Remove if entry == first => {
            meanwhile();
            Some(stays())
        }
        Call::Get if entry == first => Some(BackendError::Missing),
        Call::Remove if keeps => Some(stays()),
        Call::Put | Call::Get | Call::Remove => None,
    });
    let store = Hooked {
        kept: Arc::clone(&kit.kept),
        hook,
    };
    let root = kit.scratch.folder().root().to_path_buf();
    let answer = command.run(&opened(&root, Box::new(store), files, 6), &kit);
    (kit, key, answer)
}

/// Why a store of a test does not remove an entry.
fn stays() -> BackendError {
    BackendError::Failed("the entry stays".to_owned())
}

/// The entry of the value that the book of `kit` names for the handle [`own`], or none.
fn in_the_book(kit: &Kit) -> Option<String> {
    let record = kit.vault.record(&own()).unwrap()?;
    Some(EntryName::new(kit.vault.id(), &own(), &record.mark).text())
}

/// A command that is told wrongly that the key is missing, and then does not record its own, as
/// another command holds the vault or the disk is full, leaves the one recorded, which is the key
/// in use.
#[test]
fn a_command_that_records_no_key_leaves_the_one_recorded() {
    for command in [Command::Check, Command::Add, Command::Rotate] {
        for full in [false, true] {
            let (kit, key) = with_a_key("replaced-not-recorded", command);
            let held = Arc::new(Mutex::new(None));
            let (holds, folder, first) = (Arc::clone(&held), kit.scratch.folder(), key.clone());
            let hook: Hook = Box::new(move |call, entry| {
                if call == Call::Put && is_matcher_key(entry) && !full {
                    *holds.lock().unwrap() = folder.lock().ok();
                }
                (call == Call::Get && entry == first).then_some(BackendError::Missing)
            });
            let store = Hooked {
                kept: Arc::clone(&kit.kept),
                hook,
            };
            let root = kit.scratch.folder().root().to_path_buf();
            let files: Arc<dyn Files> = if full {
                FailsAt::new("known.json", 0, Fails::Before)
            } else {
                Arc::new(PlainFiles)
            };
            let vault = opened(&root, Box::new(store), files, 6);
            let answer = command.run(&vault, &kit);
            drop(held.lock().unwrap().take());
            let what = format!("{command:?}, full {full}: {answer:?}");
            assert!(
                match &answer {
                    Err(VaultError::Io(_)) => full,
                    Err(VaultError::Busy) => !full,
                    _ => false,
                },
                "{what}"
            );
            assert_eq!(recorded(&kit), key, "{what}");
            assert!(matcher_keys(&kit.kept).contains(&key), "{what}");
        }
    }
}

/// The book is on its place and its write says that it failed: a check, an add and a rotation are
/// done, and the key before goes as after any other.
#[test]
fn a_key_that_is_replaced_goes_though_the_write_of_the_book_failed() {
    for command in [Command::Check, Command::Add, Command::Rotate] {
        let (kit, key) = with_a_key("replaced-unsynced", command);
        let first = key.clone();
        let store = Hooked {
            kept: Arc::clone(&kit.kept),
            hook: Box::new(move |call, entry| {
                (call == Call::Get && entry == first).then_some(BackendError::Missing)
            }),
        };
        let root = kit.scratch.folder().root().to_path_buf();
        let files = FailsAt::new(BOOK, 0, Fails::After);
        let vault = opened(&root, Box::new(store), files, 6);
        assert_eq!(command.run(&vault, &kit), Ok(()), "{command:?}");
        assert_ne!(recorded(&kit), key, "{command:?}");
        assert_eq!(matcher_keys(&kit.kept), [recorded(&kit)], "{command:?}");
    }
}

/// Where the change was taken back, or another command changed the handle meanwhile, the answer is
/// [`VaultError::Left`] and never says that the change stands: the entry of the value before, which
/// it would name as one to remove, may be the one in use.
#[test]
fn no_change_that_was_taken_back_or_overtaken_is_said_to_stand() {
    for command in [Command::Add, Command::Rotate] {
        for (keeps, overtaken) in [(true, false), (false, true), (true, true)] {
            let files = Arc::new(PlainFiles);
            let (_, _, answer) = to_be_taken_back(command, files, keeps, |kit| {
                let other = beside(kit, 9, Box::new(|_, _| None));
                Box::new(move || {
                    if overtaken {
                        let _ = other.remove(&own()).unwrap();
                    }
                })
            });
            assert!(
                matches!(answer, Err(VaultError::Left { .. })),
                "{command:?}, {keeps}, {overtaken}: {answer:?}"
            );
        }
    }
}

/// The book of the undo is on its place and its write says that it failed: the change is taken
/// back, and the answer names the entry of the key alone. Where the book does not read after it,
/// the answer says that the change may stand, and names each value that the book may name.
#[test]
fn a_change_taken_back_with_a_failed_write_is_not_said_to_stand() {
    for command in [Command::Add, Command::Rotate] {
        for fails in [Fails::After, Fails::AfterAndUnread] {
            let mut before = None;
            let files = FailsAt::new(BOOK, 1, fails);
            let (kit, key, answer) = to_be_taken_back(command, files, false, |kit| {
                before = in_the_book(kit);
                Box::new(|| ())
            });
            let what = format!("{command:?}, {fails:?}");
            let Err(VaultError::Left { error, entry, .. }) = answer else {
                panic!("{what}: {answer:?}");
            };
            assert_eq!(entry, key, "{what}");
            assert_eq!(in_the_book(&kit), before, "{what}: the undo was written");
            let there = entries(&kit.kept).into_keys().collect::<Vec<_>>();
            match *error {
                VaultError::Backend(why) if fails == Fails::After => {
                    assert_eq!(why, stays(), "{what}");
                    assert_eq!(there, Vec::from_iter(before), "{what}");
                }
                VaultError::Unread { mut entries, .. } if fails == Fails::AfterAndUnread => {
                    entries.sort();
                    assert_eq!(entries, there, "{what}: nothing was removed");
                    assert!(
                        before.is_none_or(|before| there.contains(&before)),
                        "{what}"
                    );
                }
                other => panic!("{what}: {other:?}"),
            }
        }
    }
}

/// Three faults at once: the store says wrongly that the key is missing, does not remove its entry,
/// and another command holds the vault as the add or the rotation is taken back. The change then
/// stands, and the answer says so and names what stays: the entry of the key and, after a rotation,
/// the entry of the value before.
#[test]
fn a_change_that_could_not_be_taken_back_says_that_it_stands_and_names_what_stays() {
    for command in [Command::Add, Command::Rotate] {
        let held = Arc::new(Mutex::new(None));
        let mut before = None;
        let files = Arc::new(PlainFiles);
        let (kit, key, answer) = to_be_taken_back(command, files, false, |kit| {
            before = in_the_book(kit);
            let (holds, folder) = (Arc::clone(&held), kit.scratch.folder());
            Box::new(move || *holds.lock().unwrap() = folder.lock().ok())
        });
        drop(held.lock().unwrap().take());
        assert_eq!(before.is_some(), command == Command::Rotate);
        assert_eq!(
            answer,
            Err(VaultError::Stands {
                error: Box::new(VaultError::Busy),
                before: before.clone(),
                entry: key.clone(),
                removal: stays(),
            }),
            "{command:?}"
        );
        let record = kit
            .vault
            .record(&own())
            .unwrap()
            .expect("the change stands");
        assert_eq!(record.guard, Guard::Guarded, "{command:?}");
        // What the answer names is all that the store holds beside what the vault names.
        let own = EntryName::new(kit.vault.id(), &own(), &record.mark).text();
        let there: Vec<String> = kit.kept.entries.lock().unwrap().keys().cloned().collect();
        let mut named: Vec<String> = [own, recorded(&kit), key]
            .into_iter()
            .chain(before)
            .collect();
        named.sort();
        assert_eq!(there, named, "{command:?}");
        assert_eq!(kit.vault.matcher().map(drop), Ok(()), "{command:?}");
    }
}
