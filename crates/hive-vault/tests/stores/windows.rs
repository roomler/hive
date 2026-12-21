//! The credential store of Windows, on a runner that GitHub hosts alone (`main.rs`). The test that
//! makes no call, `a_value_over_2560_bytes_is_refused_before_any_call`, runs everywhere, over a
//! stand-in of the calls, among the tests of the module.

use hive_vault::backends::system::{self, SystemPlace};
use hive_vault::backends::{Backend, BackendError, Interaction, Secret, contract};
use hive_vault::handles::VaultId;

use super::{Scratch, entry, fresh_vault, handle, on_a_runner_that_github_hosts};

/// The store of the user, on a runner that GitHub hosts, or none, said on the error stream.
fn store_of_the_runner(test: &str) -> Option<Box<dyn Backend>> {
    if !on_a_runner_that_github_hosts() {
        eprintln!(
            "left out: {test} calls the credential store of the user, which is tested on a runner that GitHub hosts alone"
        );
        return None;
    }
    Some(system::open(&SystemPlace::Own, Interaction::Refused).unwrap())
}

/// Removes every entry that a test of the vault `vault` may have made, at the drop, also where
/// the test fails.
struct Cleared<'s> {
    store: &'s dyn Backend,
    vault: VaultId,
}

impl Drop for Cleared<'_> {
    fn drop(&mut self) {
        for made in contract::entries(&self.vault) {
            let _ = self.store.remove(&made);
        }
        let _ = self.store.remove(&entry(&self.vault, "vault:stores/left"));
    }
}

#[test]
fn the_credential_store_keeps_the_contract() {
    let Some(store) = store_of_the_runner("the_credential_store_keeps_the_contract") else {
        return;
    };
    let vault = fresh_vault();
    let _cleared = Cleared {
        store: store.as_ref(),
        vault: vault.clone(),
    };
    contract::check(store.as_ref(), &vault).unwrap();
}

#[test]
fn a_handle_is_added_used_and_removed_in_the_credential_store() {
    let Some(store) =
        store_of_the_runner("a_handle_is_added_used_and_removed_in_the_credential_store")
    else {
        return;
    };
    let apart = system::open(&SystemPlace::Own, Interaction::Refused).unwrap();
    let scratch = Scratch::new("handle-credential-store");
    handle::added_used_and_removed(&scratch, Ok(store), Some(apart.as_ref()));
}

#[test]
fn no_entry_of_the_test_is_left_after_it() {
    let Some(store) = store_of_the_runner("no_entry_of_the_test_is_left_after_it") else {
        return;
    };
    let vault = fresh_vault();
    let left = entry(&vault, "vault:stores/left");
    {
        let _cleared = Cleared {
            store: store.as_ref(),
            vault: vault.clone(),
        };
        store
            .put(&left, &Secret::new(b"invented".to_vec()))
            .unwrap();
        assert!(store.get(&left).is_ok());
    }
    assert_eq!(store.get(&left).err(), Some(BackendError::Missing));
    for made in contract::entries(&vault) {
        assert_eq!(store.get(&made).err(), Some(BackendError::Missing));
    }
}
