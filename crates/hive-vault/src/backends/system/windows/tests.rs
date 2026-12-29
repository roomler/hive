//! The store over a stand-in of the calls, which keeps its credentials in memory and counts the
//! calls. No test here touches the credential store of the machine: the tests of the store of the
//! system run on a runner that GitHub hosts (`tests/stores/windows.rs`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex, TryLockError};

use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::secret::Delivery;
use hive_core::handle::{Handle, Reach, Scope};
use hive_core::id::NodeId;
use hive_core::time::Timestamp;

use super::*;
use crate::backends::contract;
use crate::folder::scratch::Scratch;
use crate::folder::{PlainFiles, SeededKeys};
use crate::handles::{Mark, VaultId};
use crate::vault::{Add, Opening, Vault, VaultError};

/// What the stand-in holds and was asked.
#[derive(Default)]
struct Held {
    credentials: HashMap<String, Vec<u8>>,
    targets: Vec<String>,
    /// The code with which every call fails, where one is set.
    failing: Option<u32>,
    /// The deletes so far.
    deletes: usize,
    /// The deletes that go wrong, by their number, and how.
    wrong: Vec<(usize, Wrong)>,
    /// The writes so far.
    writes: usize,
    /// The writes that go wrong, by their number, and how.
    unkept: Vec<(usize, Unkept)>,
    /// The writes whose look fails, by their number.
    unseen: Vec<usize>,
    /// The credential of the last write, until it is read.
    unread: Option<String>,
    /// What the next pause changes: a credential that goes, or one that comes back.
    at_pause: Vec<(String, Option<Vec<u8>>)>,
    /// The pauses so far.
    pauses: usize,
}

/// The code of a look that fails: `ERROR_NOT_ENOUGH_MEMORY`.
const UNSEEN: u32 = 8;

/// How a write goes wrong, which says that it is done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unkept {
    /// Nothing is written: the credential before stays, or none is there.
    SaysDone,
    /// The credential is written, and what was there before is back at the next pause.
    ComesBack,
    /// What was there before is read until the next pause, and the credential from then on.
    Late,
}

impl Unkept {
    /// Those after which the credential is not kept.
    const LOST: [Self; 2] = [Self::SaysDone, Self::ComesBack];
}

/// How a delete goes wrong.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wrong {
    /// It says that it is done, and the credential stays.
    SaysDone,
    /// It says that there is no such credential, and the credential stays.
    SaysMissing,
    /// It says that it is done, and the credential goes at the next pause.
    Late,
    /// The credential goes, and is back at the next pause.
    ComesBack,
}

impl Wrong {
    const ALL: [Self; 4] = [
        Self::SaysDone,
        Self::SaysMissing,
        Self::Late,
        Self::ComesBack,
    ];
}

/// Whether the lock of the calls is free, or is soon. A test beside this one holds it for the length
/// of a call to its stand-in alone, so the look is made again a bounded number of times.
fn free_within_reach() -> bool {
    (0..1_000_000).any(|_| {
        let free = !matches!(CALLS.try_lock(), Err(TryLockError::WouldBlock));
        if !free {
            std::thread::yield_now();
        }
        free
    })
}

#[derive(Clone, Default)]
struct StandIn(Arc<Mutex<Held>>);

impl StandIn {
    fn failing(code: u32) -> Self {
        let stand_in = Self::default();
        stand_in.0.lock().unwrap().failing = Some(code);
        stand_in
    }

    fn calls(&self) -> usize {
        self.0.lock().unwrap().targets.len()
    }

    fn targets(&self) -> Vec<String> {
        self.0.lock().unwrap().targets.clone()
    }

    /// Notes a call, which the store makes alone: its lock is held.
    fn asked(&self, target: &str) -> std::sync::MutexGuard<'_, Held> {
        assert!(
            CALLS.try_lock().is_err(),
            "a call to the store with no lock round it"
        );
        let mut held = self.0.lock().unwrap();
        held.targets.push(target.to_owned());
        held
    }
}

impl Calls for StandIn {
    fn write(&self, target: &str, bytes: &[u8]) -> Result<(), u32> {
        let mut held = self.asked(target);
        if let Some(code) = held.failing {
            return Err(code);
        }
        let number = held.writes;
        held.writes += 1;
        held.unread = Some(target.to_owned());
        let unkept = held.unkept.iter().find(|(at, _)| *at == number);
        let (target, before) = (target.to_owned(), held.credentials.get(target).cloned());
        match unkept.map(|(_, unkept)| *unkept) {
            Some(Unkept::SaysDone) => return Ok(()),
            Some(Unkept::Late) => {
                held.at_pause.push((target, Some(bytes.to_vec())));
                return Ok(());
            }
            Some(Unkept::ComesBack) => held.at_pause.push((target.clone(), before)),
            None => {}
        }
        held.credentials.insert(target, bytes.to_vec());
        Ok(())
    }

    fn read(&self, target: &str) -> Result<Secret, u32> {
        let mut held = self.asked(target);
        if let Some(code) = held.failing {
            return Err(code);
        }
        if held.unread.take_if(|unread| unread == target).is_some()
            && held.unseen.contains(&(held.writes - 1))
        {
            return Err(UNSEEN);
        }
        held.credentials
            .get(target)
            .map(|bytes| Secret::new(bytes.clone()))
            .ok_or(NOT_FOUND)
    }

    fn delete(&self, target: &str) -> Result<(), u32> {
        let mut held = self.asked(target);
        if let Some(code) = held.failing {
            return Err(code);
        }
        let number = held.deletes;
        held.deletes += 1;
        let wrong = held
            .wrong
            .iter()
            .find(|(at, _)| *at == number)
            .map(|(_, wrong)| *wrong);
        let there = held.credentials.get(target).cloned().ok_or(NOT_FOUND)?;
        match wrong {
            Some(Wrong::SaysDone) => return Ok(()),
            Some(Wrong::SaysMissing) => return Err(NOT_FOUND),
            Some(Wrong::Late) => {
                held.at_pause.push((target.to_owned(), None));
                return Ok(());
            }
            Some(Wrong::ComesBack) => held.at_pause.push((target.to_owned(), Some(there))),
            None => {}
        }
        held.credentials.remove(target);
        Ok(())
    }

    fn wait(&self, _: Duration) {
        assert!(
            free_within_reach(),
            "a removal waits with the lock of the calls held"
        );
        let mut held = self.0.lock().unwrap();
        held.pauses += 1;
        for (target, back) in std::mem::take(&mut held.at_pause) {
            match back {
                Some(bytes) => held.credentials.insert(target, bytes),
                None => held.credentials.remove(&target),
            };
        }
    }
}

fn vault() -> VaultId {
    VaultId::of_bytes([29; VaultId::BYTES])
}

fn entry() -> EntryName {
    EntryName::new(
        &vault(),
        &Handle::try_from("vault:client/reports-db".to_owned()).unwrap(),
        &Mark::of_bytes([7; Mark::BYTES]),
    )
}

#[test]
fn the_credential_store_keeps_the_contract_over_a_stand_in() {
    let stand_in = StandIn::default();
    let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
    contract::check(&store, &vault()).unwrap();
    assert!(stand_in.0.lock().unwrap().credentials.is_empty());
}

#[test]
fn a_value_over_2560_bytes_is_refused_before_any_call() {
    let stand_in = StandIn::default();
    let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
    let before = stand_in.calls();
    let answer = store.put(&entry(), &Secret::new(vec![7; MOST + 1]));
    assert_eq!(answer, Err(BackendError::TooLarge { most: 2560 }));
    assert_eq!(stand_in.calls(), before);
    store.put(&entry(), &Secret::new(vec![7; MOST])).unwrap();
    // The write, and the read that looks whether it was kept.
    assert_eq!(stand_in.calls(), before + 2);
}

#[test]
fn each_call_names_the_whole_entry_and_the_opening_reads_a_target_that_no_entry_has() {
    let stand_in = StandIn::default();
    let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
    store
        .put(&entry(), &Secret::new(b"invented".to_vec()))
        .unwrap();
    store.get(&entry()).unwrap();
    store.remove(&entry()).unwrap();
    let whole = entry().text();
    // The write and the read that looks whether it was kept, the read, and the delete and the two
    // reads that look whether it is gone.
    assert_eq!(
        stand_in.targets(),
        ["hive/", &whole, &whole, &whole, &whole, &whole, &whole]
    );
}

#[test]
fn a_delete_that_leaves_its_entry_is_made_again() {
    for wrong in Wrong::ALL {
        for times in 1..TRIES {
            let stand_in = StandIn::default();
            let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
            store
                .put(&entry(), &Secret::new(b"invented".to_vec()))
                .unwrap();
            stand_in.0.lock().unwrap().wrong = (0..times).map(|at| (at, wrong)).collect();
            assert_eq!(store.remove(&entry()), Ok(()), "{wrong:?}, {times} times");
            let held = stand_in.0.lock().unwrap();
            assert!(held.credentials.is_empty(), "{wrong:?}, {times} times");
            assert!(held.at_pause.is_empty(), "{wrong:?}, {times} times");
        }
    }
}

#[test]
fn an_entry_that_no_delete_takes_away_is_an_error_after_a_bounded_number_of_tries() {
    for wrong in [Wrong::SaysDone, Wrong::SaysMissing, Wrong::ComesBack] {
        let stand_in = StandIn::default();
        let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
        store
            .put(&entry(), &Secret::new(b"invented".to_vec()))
            .unwrap();
        stand_in.0.lock().unwrap().wrong = (0..TRIES).map(|at| (at, wrong)).collect();
        assert_eq!(
            store.remove(&entry()),
            Err(BackendError::Failed(
                "the credential store kept an entry that it was to delete".to_owned()
            )),
            "{wrong:?}"
        );
        let held = stand_in.0.lock().unwrap();
        // One pause is that of the write.
        assert_eq!((held.deletes, held.pauses), (TRIES, TRIES + 1), "{wrong:?}");
    }
}

/// The value before a write of the tests here, or none.
const BEFORE: [Option<&[u8]>; 2] = [None, Some(b"invented-before")];

/// The stand-in with `before` in the entry of the tests, whose writes from then on go wrong as
/// `unkept` says, and the store over it.
fn after_writes(before: Option<&[u8]>, unkept: Vec<(usize, Unkept)>) -> (StandIn, CredentialStore) {
    let stand_in = StandIn::default();
    let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
    let mut held = stand_in.0.lock().unwrap();
    if let Some(before) = before {
        held.credentials.insert(entry().text(), before.to_vec());
    }
    held.unkept = unkept;
    drop(held);
    (stand_in, store)
}

#[test]
fn a_write_that_is_not_kept_is_made_again() {
    for before in BEFORE {
        for unkept in Unkept::LOST {
            for times in 1..TRIES {
                let what = format!("{unkept:?}, {times} times");
                let (stand_in, store) =
                    after_writes(before, (0..times).map(|at| (at, unkept)).collect());
                let value = Secret::new(b"invented".to_vec());
                assert_eq!(store.put(&entry(), &value), Ok(()), "{what}");
                let held = stand_in.0.lock().unwrap();
                assert_eq!(held.credentials[&entry().text()], b"invented", "{what}");
                assert_eq!((held.writes, held.pauses), (times + 1, times + 1), "{what}");
            }
        }
    }
}

/// The look comes after the pause and not before it, when the store may still answer with what was
/// there before: such a write is not made again.
#[test]
fn a_write_that_is_read_late_is_made_once() {
    for before in BEFORE {
        let (stand_in, store) = after_writes(before, vec![(0, Unkept::Late)]);
        let value = Secret::new(b"invented".to_vec());
        assert_eq!(store.put(&entry(), &value), Ok(()));
        let held = stand_in.0.lock().unwrap();
        assert_eq!(held.credentials[&entry().text()], b"invented");
        assert_eq!((held.writes, held.pauses), (1, 1));
    }
}

#[test]
fn a_write_that_is_never_kept_is_an_error_that_shows_no_value() {
    for before in BEFORE {
        for unkept in Unkept::LOST {
            let (stand_in, store) =
                after_writes(before, (0..TRIES).map(|at| (at, unkept)).collect());
            let answer = store.put(&entry(), &Secret::new(b"invented".to_vec()));
            assert_eq!(
                answer,
                Err(BackendError::Failed(
                    "the credential store did not keep an entry that it was to write".to_owned()
                )),
                "{unkept:?}"
            );
            assert!(!format!("{answer:?}").contains("invented"), "{unkept:?}");
            let held = stand_in.0.lock().unwrap();
            assert_eq!((held.writes, held.pauses), (TRIES, TRIES), "{unkept:?}");
        }
    }
}

/// A vault over the store with one handle, a rotation of it whose new value the store never keeps,
/// and an add of another: each is taken back, no entry is left, and the value before stays in use.
#[test]
fn a_rotation_and_an_add_whose_value_is_not_kept_are_taken_back() {
    for unkept in Unkept::LOST {
        taken_back(&format!("{unkept:?}"), "did not keep", TRIES, |held| {
            held.unkept = (held.writes..held.writes + TRIES)
                .map(|at| (at, unkept))
                .collect();
        });
    }
}

/// The same where the look at the value fails, at the first write or after two that were not kept:
/// what nobody read counts as not written, and it is not written again.
#[test]
fn a_rotation_and_an_add_whose_value_is_not_seen_are_taken_back() {
    for lost in [0, 2] {
        let why = answered(UNSEEN).to_string();
        taken_back(&format!("{lost} lost"), &why, lost + 1, |held| {
            held.unkept = (held.writes..held.writes + lost)
                .map(|at| (at, Unkept::SaysDone))
                .collect();
            held.unseen = vec![held.writes + lost];
        });
    }
}

/// A rotation and an add at a vault with one handle, each over the stand-in as `wrong` makes it:
/// the answer says `why` after `writes` writes, no entry is left, and the value before is in use.
fn taken_back(what: &str, why: &str, writes: usize, wrong: impl Fn(&mut Held)) {
    let scratch = Scratch::new("credential-store-unkept");
    let stand_in = StandIn::default();
    let vault = over(&scratch, &stand_in);
    let value = |text: &str| Secret::new(text.as_bytes().to_vec());
    let one = adding("vault:client/reports-db");
    let handle = one.handle.clone();
    let _ = vault.add(one, value("invented-value-0123456789")).unwrap();
    let before = stand_in.0.lock().unwrap().credentials.clone();
    assert_eq!(before.len(), 2, "the value and the key of the matcher");
    let record = vault.record(&handle).unwrap();
    for rotated in [true, false] {
        let what = format!("{what}, rotated {rotated}");
        let first = {
            let mut held = stand_in.0.lock().unwrap();
            wrong(&mut held);
            held.writes
        };
        let answer = if rotated {
            let new = value("invented-other-0123456789");
            vault.rotate(&handle, new).map(drop)
        } else {
            let add = adding("vault:client/mail");
            vault.add(add, value("invented-mail-0123456789")).map(drop)
        };
        assert!(
            matches!(&answer, Err(VaultError::Backend(error)) if error.to_string().contains(why)),
            "{what}: {answer:?}"
        );
        assert_eq!(stand_in.0.lock().unwrap().writes, first + writes, "{what}");
        assert_eq!(stand_in.0.lock().unwrap().credentials, before, "{what}");
        assert_eq!(vault.records().unwrap().len(), 1, "{what}");
        assert_eq!(vault.record(&handle).unwrap(), record, "{what}");
    }
}

/// The vault in the folder of `scratch` over `stand_in`.
fn over(scratch: &Scratch, stand_in: &StandIn) -> Vault {
    let at = Timestamp::from_unix_millis(1_800_000_000_000).unwrap();
    let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
    Vault::open(Opening {
        folder: scratch.folder().root().to_path_buf(),
        node: NodeId::new(at, [1; 10]),
        system: Ok(Box::new(store)),
        files: Arc::new(PlainFiles),
        clock: Arc::new(SimulatedClock::new(at)),
        entropy: Arc::new(SeededEntropy::new(3)),
        keys: Arc::new(SeededKeys::new(5)),
    })
    .unwrap()
}

/// An add of `handle` for the environment, everywhere.
fn adding(handle: &str) -> Add {
    Add {
        handle: Handle::try_from(handle.to_owned()).unwrap(),
        backend: None,
        delivery: Some(Delivery::Environment),
        scope: Scope {
            projects: Reach::Every {},
            roles: Reach::Every {},
            nodes: Reach::Every {},
        },
    }
}

/// A vault over the store, where one delete at a time goes wrong in each way: the vault that says
/// it is gone left nothing in the store, neither the value nor the key of its matcher.
#[test]
fn a_vault_that_is_gone_left_no_entry_where_a_delete_goes_wrong() {
    for wrong in Wrong::ALL {
        for number in 0..2 {
            let scratch = Scratch::new("credential-store-left");
            let stand_in = StandIn::default();
            stand_in.0.lock().unwrap().wrong = vec![(number, wrong)];
            let vault = over(&scratch, &stand_in);
            let add = adding("vault:client/reports-db");
            let handle = add.handle.clone();
            vault
                .add(add, Secret::new(b"invented-value-0123456789".to_vec()))
                .unwrap();
            assert_eq!(stand_in.0.lock().unwrap().credentials.len(), 2);
            let change = vault.remove(&handle).unwrap();
            vault.done(change).unwrap();
            assert_eq!(vault.unmake(), Ok(true));
            let held = stand_in.0.lock().unwrap();
            assert!(held.credentials.is_empty(), "{wrong:?} at delete {number}");
            assert!(held.deletes > number, "the delete {number} was made");
        }
    }
}

#[test]
fn a_user_whose_profile_is_not_loaded_has_no_store() {
    let answer = CredentialStore::with_calls(Box::new(StandIn::failing(NO_SUCH_LOGON_SESSION)));
    assert!(
        matches!(answer, Err(BackendError::Unavailable(ref why)) if why.contains("profile")),
        "{answer:?}"
    );
}

#[test]
fn a_store_that_refuses_the_opening_fails_and_is_never_said_missing() {
    // `ERROR_ACCESS_DENIED`: a store that answers and refuses, which the vault never trades for
    // the encrypted file.
    let answer = CredentialStore::with_calls(Box::new(StandIn::failing(5)));
    assert!(
        matches!(answer, Err(BackendError::Failed(ref why)) if why.contains("error 5")),
        "{answer:?}"
    );
}

#[test]
fn a_call_that_fails_is_said_by_its_code_and_fails_closed() {
    let stand_in = StandIn::default();
    let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
    store
        .put(&entry(), &Secret::new(b"invented-value".to_vec()))
        .unwrap();
    stand_in.0.lock().unwrap().failing = Some(87);
    let put = store.put(&entry(), &Secret::new(b"invented-other".to_vec()));
    let get = store.get(&entry());
    let remove = store.remove(&entry());
    for answer in [put.err(), get.err(), remove.err()] {
        let error = answer.expect("a call that fails is an error");
        assert_eq!(
            error,
            BackendError::Failed("the credential store answered the error 87".to_owned())
        );
        assert!(!format!("{error} {error:?}").contains("invented"));
    }
    stand_in.0.lock().unwrap().failing = Some(NO_SUCH_LOGON_SESSION);
    assert!(matches!(
        store.get(&entry()),
        Err(BackendError::Unavailable(_))
    ));
}

#[test]
fn the_store_shows_nothing_of_itself() {
    let store = CredentialStore::with_calls(Box::new(StandIn::default())).unwrap();
    assert_eq!(format!("{store:?}"), "CredentialStore");
    assert!(matches!(
        CredentialStore::open(
            &SystemPlace::Bus("unix:path=/x".to_owned()),
            Interaction::Refused
        ),
        Err(BackendError::Failed(_))
    ));
}
