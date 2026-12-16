//! The key of a profile of the accounts file equals the key that `hive setup claude` writes into
//! its status line (block B11, `hive_registry::kinds::accounts`), on the file system of this node:
//! for the folder written whole, below the person's folder as `~/<name>`, and through a link (a
//! junction on Windows, a link of the system on Unix) on the three systems, and for the folder
//! spelled in another case on Windows and macOS, whose file systems fold case. On Linux a folder
//! spelled in another case is another folder, here none, and neither gives it a key. The registry
//! reads the file from a home of the test on disk, and derives each key with the resolver that
//! the daemon gives it, `hive_store::ingest::places::Disk`, of which it uses the resolved folder
//! alone; setup derives its key with its own files on disk. The folders hold a space and a
//! letter outside ASCII.

use std::path::{Path, PathBuf};

use hive::setup::claude::{OsFiles, profile_key};
use hive_core::id::{NodeId, ProfileKey};
use hive_registry::file::{Disk as FilesOnDisk, Root};
use hive_registry::kinds::{accounts, every};
use hive_registry::registry::load;
use hive_store::ingest::places::{Disk, Resolve as _};
use hive_testkit::runner::home::Home;

/// The node of the tests.
const NODE: &str = "019af463-8f9b-7005-8203-040506070809";

/// The id of the account of the tests.
const ACCOUNT: &str = "019af463-8f9b-7001-8203-040506070809";

/// The node of the tests.
fn node() -> NodeId {
    NODE.parse().unwrap_or_else(|_| panic!("a node"))
}

/// A place of a test: a home of Hive, a person's folder, and in it the folder of a profile.
struct Place {
    _made: Home,
    home: PathBuf,
    person: PathBuf,
    profile: PathBuf,
}

impl Place {
    fn new(word: &str) -> Self {
        let made = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
        let root = made.folder().join("place \u{e9}t\u{e9}");
        let home = root.join("hive home");
        let person = root.join("person");
        let profile = person.join("claude profile");
        for folder in [&home, &profile] {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        }
        Self {
            _made: made,
            home,
            person,
            profile,
        }
    }

    /// The keys that the registry derives from an accounts file whose one profile names the
    /// configuration directory `config_dir`, as the file writes it.
    fn keys(&self, config_dir: &str) -> Vec<ProfileKey> {
        std::fs::write(
            self.home.join("accounts.toml"),
            format!(
                "[[account]]\nid = \"{ACCOUNT}\"\nname = \"personal-max\"\nprovider = \"anthropic\"\nkind = \"subscription\"\n\n  [[account.profile]]\n  harness = \"claude-code\"\n  config_dir = '{config_dir}'\n"
            ),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let snapshot = load(&every(), &[Root::Home(self.home.clone())], &FilesOnDisk);
        assert_eq!(snapshot.problems(), [], "{config_dir}");
        accounts::keys(&snapshot, node(), Some(&self.person), &|folder| {
            Disk.resolve(folder).resolved
        })
        .into_iter()
        .map(|(key, account)| {
            assert_eq!(
                account,
                hive_core::placement::AccountRef::Listed {
                    account: ACCOUNT.parse().unwrap_or_else(|_| panic!("an id")),
                }
            );
            key
        })
        .collect()
    }

    /// The key that setup derives for the folder `folder`.
    fn setup_key(folder: &Path) -> Option<ProfileKey> {
        profile_key(&OsFiles, node(), folder)
    }
}

/// The text of a path.
fn text(path: &Path) -> &str {
    path.to_str()
        .unwrap_or_else(|| panic!("{} is text", path.display()))
}

/// Makes a link to a folder: a link of the system on Unix, and on Windows a junction, which every
/// node makes without a right of its own.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap_or_else(|error| panic!("{error}"));
    #[cfg(windows)]
    {
        // `mklink` reads a `/` as the start of a switch, so each path is written again from its
        // parts, with the separator of the system alone.
        let link: PathBuf = link.components().collect();
        let target: PathBuf = target.components().collect();
        let made = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(made.status.success(), "a junction is made: {made:?}");
    }
}

#[test]
fn the_key_of_a_profile_of_the_file_equals_the_key_of_setup() {
    let place = Place::new("accounts-key");
    let setup = Place::setup_key(&place.profile).expect("setup derives a key for the folder");

    assert_eq!(
        place.keys(text(&place.profile)),
        std::slice::from_ref(&setup),
        "the folder written whole"
    );
    assert_eq!(
        place.keys("~/claude profile"),
        std::slice::from_ref(&setup),
        "the folder below the person's folder"
    );

    let linked = place.person.join("linked profile");
    link_folder(&place.profile, &linked);
    assert_eq!(
        place.keys(text(&linked)),
        std::slice::from_ref(&setup),
        "the folder through a link"
    );
    assert_eq!(
        Place::setup_key(&linked),
        Some(setup.clone()),
        "setup through the link"
    );

    let other_case = place.person.join("CLAUDE PROFILE");
    if cfg!(any(windows, target_os = "macos")) {
        assert_eq!(
            place.keys(text(&other_case)),
            std::slice::from_ref(&setup),
            "the folder in another case, on Windows and macOS"
        );
    } else {
        assert_eq!(
            place.keys(text(&other_case)),
            [],
            "another case is another folder on Linux, here none"
        );
        assert_eq!(Place::setup_key(&other_case), None);
    }

    let gone = place.person.join("gone");
    assert_eq!(place.keys(text(&gone)), [], "a folder that is not there");
    assert_eq!(Place::setup_key(&gone), None);

    let second = place.person.join("second profile");
    std::fs::create_dir_all(&second).unwrap_or_else(|error| panic!("{error}"));
    let other = place.keys(text(&second));
    assert_eq!(other.len(), 1);
    assert_ne!(other[0], setup, "two folders are two profiles");
    assert_eq!(Place::setup_key(&second), Some(other[0].clone()));

    #[cfg(windows)]
    std::fs::remove_dir(&linked).ok();
}
