//! The keychain of macOS, in a keychain file of the test, never the login keychain.

use std::path::PathBuf;
use std::process::Command;

use hive_vault::backends::system::{self, SystemPlace};
use hive_vault::backends::{BackendError, Interaction, Secret, contract};
use hive_vault::handles::VaultId;
use security_framework::os::macos::keychain::CreateOptions;

use super::{Scratch, entry, fresh_vault};

/// The password of the keychain files of the tests, which hold invented values alone.
const PASSWORD: &str = "invented-password-of-a-test-keychain";

/// The variables that make the test a copy of another build, which reads one entry and says what
/// the keychain answered.
const COPY_KEYCHAIN: &str = "HIVE_VAULT_TEST_COPY_KEYCHAIN";
const COPY_VAULT: &str = "HIVE_VAULT_TEST_COPY_VAULT";

/// What the copy prints before the answer.
const COPY_READ: &str = "the copy read: ";

/// A keychain file of the test in `scratch`, made and unlocked.
fn keychain(scratch: &Scratch) -> PathBuf {
    let path = scratch.path().join("test.keychain");
    CreateOptions::new()
        .password(PASSWORD)
        .create(&path)
        .unwrap();
    path
}

#[test]
fn a_keychain_of_the_test_keeps_the_contract() {
    let scratch = Scratch::new("keychain");
    let place = SystemPlace::Keychain(keychain(&scratch));
    let store = system::open(&place, Interaction::Refused).unwrap();
    contract::check(store.as_ref(), &fresh_vault()).unwrap();
}

#[test]
fn a_handle_is_added_used_and_removed_in_a_keychain_of_the_test() {
    let scratch = Scratch::new("handle-keychain");
    let place = SystemPlace::Keychain(keychain(&scratch));
    let store = system::open(&place, Interaction::Refused).unwrap();
    let apart = system::open(&place, Interaction::Refused).unwrap();
    super::handle::added_used_and_removed(&scratch, Ok(store), Some(apart.as_ref()));
}

#[test]
fn an_entry_that_another_build_made_asks_and_is_refused_without_a_prompt() {
    let test = "macos::an_entry_that_another_build_made_asks_and_is_refused_without_a_prompt";
    if let (Ok(path), Ok(vault)) = (std::env::var(COPY_KEYCHAIN), std::env::var(COPY_VAULT)) {
        let store =
            system::open(&SystemPlace::Keychain(path.into()), Interaction::Refused).unwrap();
        let vault = VaultId::try_from(vault).unwrap();
        let answer = match store.get(&entry(&vault, "vault:stores/another-build")) {
            Ok(_) => "a value".to_owned(),
            Err(error) => format!("{error:?}"),
        };
        println!("{COPY_READ}{answer}");
        return;
    }
    let scratch = Scratch::new("another-build");
    let path = keychain(&scratch);
    let store = system::open(&SystemPlace::Keychain(path.clone()), Interaction::Refused).unwrap();
    let vault = fresh_vault();
    let made = entry(&vault, "vault:stores/another-build");
    store
        .put(&made, &Secret::new(b"invented".to_vec()))
        .unwrap();
    assert!(
        store.get(&made).is_ok(),
        "the build that made the entry reads it"
    );

    let copy = scratch.path().join("another-build");
    std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
    // An invented identifier, under the name `.invalid` that no domain may have.
    let signed = Command::new("codesign")
        .args([
            "--force",
            "--sign",
            "-",
            "--identifier",
            "invalid.hive.another-build",
        ])
        .arg(&copy)
        .status()
        .unwrap();
    assert!(signed.success(), "codesign signs the copy as another build");
    let read = Command::new(&copy)
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(COPY_KEYCHAIN, &path)
        .env(COPY_VAULT, vault.as_str())
        .output()
        .unwrap();
    // The copy prints its answer on the line on which the test harness named the test.
    let printed = String::from_utf8_lossy(&read.stdout);
    let answer = printed
        .lines()
        .find_map(|line| line.split_once(COPY_READ).map(|(_, answer)| answer))
        .unwrap_or("nothing");
    assert_eq!(answer, format!("{:?}", BackendError::Asks), "{printed}");
    assert!(store.get(&made).is_ok(), "the entry is kept");
    store.remove(&made).unwrap();
}

#[test]
fn a_keychain_file_that_is_missing_is_a_refusal_and_never_the_file() {
    let scratch = Scratch::new("missing-keychain");
    let place = SystemPlace::Keychain(scratch.path().join("missing.keychain"));
    let answer = system::open(&place, Interaction::Refused);
    assert!(
        matches!(answer, Err(BackendError::Failed(_))),
        "{:?}",
        answer.err()
    );
}
