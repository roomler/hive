//! The store over a stand-in of the calls, which keeps its credentials in memory and counts the
//! calls. No test here touches the credential store of the machine: the tests of the store of the
//! system run on a runner that GitHub hosts (`tests/stores/windows.rs`).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use hive_core::handle::Handle;

use super::*;
use crate::backends::contract;
use crate::handles::{Mark, VaultId};

/// What the stand-in holds and was asked.
#[derive(Default)]
struct Held {
    credentials: HashMap<String, Vec<u8>>,
    targets: Vec<String>,
    /// The code with which every call fails, where one is set.
    failing: Option<u32>,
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

    fn asked(&self, target: &str) -> std::sync::MutexGuard<'_, Held> {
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
        held.credentials.remove(target).map(|_| ()).ok_or(NOT_FOUND)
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
    assert_eq!(stand_in.targets(), ["hive/", &whole, &whole, &whole]);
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
