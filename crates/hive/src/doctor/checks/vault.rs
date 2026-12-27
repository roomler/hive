//! The check `vault`: whether the vault of the home gives the values by which Hive masks what it stores
//! (`crate::sanitizer`).
//!
//! While it does not, the daemon stores no body and checks the names in events by the patterns and against
//! the values that it knew last. That is a `warn` with the reason, which goes once the vault answers again.
//! The check asks the vault as the daemon does, so no store of the system asks the person anything, and it
//! changes nothing.
//!
//! So it is with the file `sanitizer.toml` of the home where that does not read: nobody knows what it was meant to
//! add, so the sanitizer is closed until it does. The check says so with the line, once the vault is found well. Where
//! entries of the file do not hold, nobody looks for them, which is a `warn` with their lines. And where the file
//! allows texts to which the person did not say yes in the inbox, Hive holds these texts all the same, which is a
//! `warn` with their lines too. The daemon knows each yes, so the check asks it, where the file allows anything.
//!
//! A home without a vault has no values to mask, which is a `pass`: the patterns hold there
//! as well.
//!
//! `vault` skips where `home` failed.

use std::path::Path;
use std::sync::Arc;

use hive_registry::file::Disk;

use super::{Given, needs};
use crate::cli::sanitize::yes;
use crate::daemon::sources::SystemClock;
use crate::doctor::report::{Check, Id};
use crate::sanitizer::{Closed, HomeSanitizer, file_of, left_out};
use crate::vault::folder;

/// The check `vault`.
pub fn vault(given: &Given<'_>, done: &[Check]) -> Check {
    needs(done, Id::Vault, Id::Home)
        .unwrap_or_else(|| told(asked(&given.home), stands(&given.home)))
}

/// Why the sanitizer of the home is closed.
enum Shut {
    /// The vault gives no values.
    Vault(Closed),
    /// The file `sanitizer.toml` does not read.
    File(Closed),
    /// It is open, and entries of the file do not hold.
    Entries(String),
    /// It is open, and entries of the file have no yes, or nobody can say whether they have.
    Yes {
        /// What is so.
        why: String,
        /// Whether the daemon said it.
        is_known: bool,
    },
}

/// Why the sanitizer of the home is closed, where it is.
fn asked(home: &Path) -> Option<Shut> {
    let sanitizer = HomeSanitizer::of(home, Arc::new(SystemClock));
    sanitizer.ready();
    if let Some(closed) = sanitizer.closed() {
        return Some(Shut::Vault(closed));
    }
    let file = file_of(home, &Disk);
    let left_out = left_out(&file);
    let allowed = file.adds.allowed.clone();
    sanitizer.adds(file);
    if let Some(shut) = (sanitizer.closed().map(Shut::File)).or(left_out.map(Shut::Entries)) {
        return Some(shut);
    }
    let yeses = yes::given(home, &allowed);
    let why = yes::said(&allowed, yeses.as_ref())?;
    let is_known = yeses.is_some();
    Some(Shut::Yes { why, is_known })
}

/// Whether the home has a vault. A folder that lost the file with the id of its vault has none either, and
/// closes the sanitizer.
fn stands(home: &Path) -> bool {
    folder(home).join("vault.json").exists()
}

fn told(closed: Option<Shut>, stands: bool) -> Check {
    match closed {
        None if stands => Check::pass(Id::Vault, "the vault gives the values that Hive masks"),
        None => Check::pass(
            Id::Vault,
            "the home has no vault, so nothing is masked by one",
        ),
        Some(Shut::File(Closed(why))) => Check::warn(
            Id::Vault,
            format!("Hive stores no body, and no session that it launches takes a prompt: {why}"),
            "mend the line of the file that `hive check` names",
        ),
        Some(Shut::Entries(why)) => Check::warn(
            Id::Vault,
            why,
            "mend the entries, or take them out of the file",
        ),
        Some(Shut::Yes { why, is_known }) => Check::warn(
            Id::Vault,
            why,
            if is_known {
                "answer the questions about the entries in the inbox. An entry that you said no to is not asked about again: take \
                 it out of the file, and allow the text again where you want it"
            } else {
                "start the daemon and run hive doctor again"
            },
        ),
        Some(Shut::Vault(Closed(why))) => Check::warn(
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

        let adds = home.folder().join("sanitizer.toml");
        for (text, state) in [
            ("[deny]\nread = ['**/a']\n", State::Pass),
            ("[deny]\n\nread = ['**/a', 'no path*']\n", State::Warn),
            ("[deny]\n\nreads = []\n", State::Warn),
        ] {
            fs::write(&adds, text).expect("the file of the sanitizer");
            let file = found();
            assert_eq!((file.id, file.state), (Id::Vault, state), "{file:?}");
            let names_it = file.says.contains("`sanitizer.toml`") && file.says.contains("line 3");
            assert_eq!(names_it, state == State::Warn, "{file:?}");
            assert_eq!(
                file.says.contains("vault"),
                state == State::Pass,
                "{file:?}"
            );
        }

        // An allowed text needs a yes, which the daemon alone knows, and none runs here.
        let allowed = format!(
            "[[allow]]\npattern = \"github-token\"\nprint = \"{}\"\nat = \"2030-01-01T00:00:00.000Z\"\nnote = \"a\"\n",
            "0".repeat(64)
        );
        fs::write(&adds, allowed).expect("the file of the sanitizer");
        let nobody = found();
        assert_eq!(nobody.state, State::Warn, "{nobody:?}");
        assert!(
            nobody.says.contains("at line 1") && nobody.says.contains("nobody can say now"),
            "{nobody:?}"
        );
        fs::write(&adds, "[deny]\n\nreads = []\n").expect("the file of the sanitizer");

        fs::remove_file(id).expect("the file with the id goes");
        let shut = found();
        assert_eq!((shut.id, shut.state), (Id::Vault, State::Warn), "{shut:?}");
        // The vault comes first, though the file does not read either.
        assert!(shut.says.contains("vault.json"), "{shut:?}");
        assert!(!shut.says.contains(VALUE), "{shut:?}");
        let failed = Check::fail(Id::Home, "it is not there", "make it");
        assert_eq!(vault(&given, &[failed]).state, State::Skip);
    }
}
