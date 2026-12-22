//! The contract of a backend, run against the encrypted file on every system, as it is run
//! against the store of each system in the module of that system: it keeps, replaces, reads and
//! removes one entry by its name, says that a missing entry is missing, removes a missing entry
//! without an error, keeps a value of its greatest size, and refuses one larger with its limit. On
//! every system, a place of another system that a vault names is a refusal.

use std::sync::Arc;

use hive_vault::backends::file::FileStore;
use hive_vault::backends::system::{self, SystemPlace};
use hive_vault::backends::{BackendError, BackendKind, Backends, Interaction, contract};
use hive_vault::folder::Folder;

use super::{Scratch, TestFiles, fresh_vault};

#[test]
fn the_encrypted_file_keeps_the_contract_on_every_system() {
    let scratch = Scratch::new("file");
    let store = FileStore::new(
        Folder::at(scratch.path().join("vault")),
        Arc::new(TestFiles),
    );
    contract::check(&store, &fresh_vault()).unwrap();
}

#[test]
fn a_place_of_another_system_is_a_refusal_and_never_the_file() {
    let scratch = Scratch::new("other-place");
    let keychain = SystemPlace::Keychain(scratch.path().join("test.keychain"));
    let bus = SystemPlace::Bus(format!(
        "unix:path={}",
        scratch.path().join("bus").display()
    ));
    let others = if cfg!(target_os = "macos") {
        vec![bus]
    } else if cfg!(target_os = "linux") {
        vec![keychain]
    } else {
        vec![keychain, bus]
    };
    for place in others {
        let system = system::open(&place, Interaction::Refused);
        let named = match &place {
            SystemPlace::Own => String::new(),
            SystemPlace::Keychain(path) => path.display().to_string(),
            SystemPlace::Bus(address) => address.clone(),
        };
        assert!(
            matches!(
                system,
                Err(BackendError::Failed(ref why))
                    if why.contains("this node runs") && why.contains(&named)
            ),
            "{place:?}: {:?}",
            system.as_ref().err()
        );
        let backends = Backends {
            system,
            file: Box::new(FileStore::new(
                Folder::at(scratch.path().join("vault")),
                Arc::new(TestFiles),
            )),
        };
        assert_eq!(backends.default_kind(), BackendKind::System);
        assert!(backends.of(backends.default_kind()).is_err());
    }
}
