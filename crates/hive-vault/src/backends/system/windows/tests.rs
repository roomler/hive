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
use crate::vault::{Add, Opening, Vault};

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
    /// What the next pause changes: a credential that goes, or one that comes back.
    at_pause: Vec<(String, Option<Vec<u8>>)>,
    /// The pauses so far.
    pauses: usize,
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
        held.credentials.insert(target.to_owned(), bytes.to_vec());
        Ok(())
    }

    fn read(&self, target: &str) -> Result<Secret, u32> {
        let held = self.asked(target);
        if let Some(code) = held.failing {
            return Err(code);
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
    assert_eq!(stand_in.calls(), before + 1);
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
    // The write, the read and the delete, and the two reads that look whether it is gone.
    assert_eq!(
        stand_in.targets(),
        ["hive/", &whole, &whole, &whole, &whole, &whole]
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
        assert_eq!((held.deletes, held.pauses), (TRIES, TRIES), "{wrong:?}");
    }
}

/// A vault over the store, where one delete at a time goes wrong in each way: the vault that says
/// it is gone left nothing in the store, neither the value nor the key of its matcher.
#[test]
fn a_vault_that_is_gone_left_no_entry_where_a_delete_goes_wrong() {
    let at = Timestamp::from_unix_millis(1_800_000_000_000).unwrap();
    for wrong in Wrong::ALL {
        for number in 0..2 {
            let scratch = Scratch::new("credential-store-left");
            let stand_in = StandIn::default();
            stand_in.0.lock().unwrap().wrong = vec![(number, wrong)];
            let store = CredentialStore::with_calls(Box::new(stand_in.clone())).unwrap();
            let vault = Vault::open(Opening {
                folder: scratch.folder().root().to_path_buf(),
                node: NodeId::new(at, [1; 10]),
                system: Ok(Box::new(store)),
                files: Arc::new(PlainFiles),
                clock: Arc::new(SimulatedClock::new(at)),
                entropy: Arc::new(SeededEntropy::new(3)),
                keys: Arc::new(SeededKeys::new(5)),
            })
            .unwrap();
            let handle = Handle::try_from("vault:client/reports-db".to_owned()).unwrap();
            let every = Scope {
                projects: Reach::Every {},
                roles: Reach::Every {},
                nodes: Reach::Every {},
            };
            let add = Add {
                handle: handle.clone(),
                backend: None,
                delivery: Some(Delivery::Environment),
                scope: every,
            };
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
