//! The check `vault`: whether the vault of the home gives the values by which Hive masks what it stores
//! (`crate::sanitizer`).
//!
//! While it does not, the daemon stores no body and checks the names in events by the patterns and against
//! the values that it knew last. That is a `warn` with the reason, which goes once the vault answers again.
//! The check asks the vault as the daemon does, so no store of the system asks the person anything, and it
//! changes nothing. A home without a vault has no values to mask, which is a `pass`: the patterns hold there
//! as well.
//!
//! `vault` skips where `home` failed.

use std::path::Path;
use std::sync::Arc;

use super::{Given, needs};
use crate::daemon::sources::SystemClock;
use crate::doctor::report::{Check, Id};
use crate::sanitizer::{Closed, HomeSanitizer};
use crate::vault::folder;

/// The check `vault`.
pub fn vault(given: &Given<'_>, done: &[Check]) -> Check {
    needs(done, Id::Vault, Id::Home)
        .unwrap_or_else(|| told(asked(&given.home), stands(&given.home)))
}

/// Why the vault of the home gives no values, where it gives none.
fn asked(home: &Path) -> Option<Closed> {
    let sanitizer = HomeSanitizer::of(home, Arc::new(SystemClock));
    sanitizer.ready();
    sanitizer.closed()
}

/// Whether the home has a vault. A folder that lost the file with the id of its vault has none either, and
/// closes the sanitizer.
fn stands(home: &Path) -> bool {
    folder(home).join("vault.json").exists()
}

fn told(closed: Option<Closed>, stands: bool) -> Check {
    match closed {
        None if stands => Check::pass(Id::Vault, "the vault gives the values that Hive masks"),
        None => Check::pass(
            Id::Vault,
            "the home has no vault, so nothing is masked by one",
        ),
        Some(Closed(why)) => Check::warn(
            Id::Vault,
            format!(
                "the vault gives no values, so Hive stores no body, and a newer value can stand in a name of the log: {why}"
            ),
            "unlock the store of the system that keeps the key, or put the files of the vault back",
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::doctor::report::State;
    use crate::doctor::testing::Fake;
    use crate::sanitizer::tests::{VALUE, guards_the_value, write_the_ids};

    /// All that lies below `inside`: each file with its bytes, and each folder.
    fn lies(inside: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut all = BTreeMap::new();
        for entry in fs::read_dir(inside).expect("a folder lists") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                all.append(&mut lies(&path));
                all.insert(path, None);
            } else {
                let bytes = fs::read(&path).expect("a file");
                all.insert(path, Some(bytes));
            }
        }
        all
    }

    #[test]
    fn a_vault_that_gives_no_values_warns_with_the_reason() {
        let home = Home::new("doctor-vault").expect("a home of the test");
        let machine = Fake::in_folder(home.folder());
        let given = machine.given(home.folder());
        // Each look leaves the home as it was, with the folder of the vault in it.
        let found = || {
            let before = lies(home.folder());
            let found = vault(&given, &[]);
            assert_eq!(lies(home.folder()), before, "the check changes nothing");
            found
        };
        let none = found();
        assert_eq!(none.state, State::Pass);
        assert!(none.says.contains("no vault"), "{none:?}");

        write_the_ids(home.folder());
        guards_the_value(home.folder());
        let id = folder(home.folder()).join("vault.json");
        assert!(
            lies(home.folder()).contains_key(&id),
            "the vault is looked at"
        );
        let open = found();
        assert_eq!(open.state, State::Pass);
        assert!(open.says.contains("gives the values"), "{open:?}");

        fs::remove_file(id).expect("the file with the id goes");
        let shut = found();
        assert_eq!((shut.id, shut.state), (Id::Vault, State::Warn), "{shut:?}");
        assert!(shut.says.contains("vault.json"), "{shut:?}");
        assert!(!shut.says.contains(VALUE), "{shut:?}");
        let failed = Check::fail(Id::Home, "it is not there", "make it");
        assert_eq!(vault(&given, &[failed]).state, State::Skip);
    }
}
