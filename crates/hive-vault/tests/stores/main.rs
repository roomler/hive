//! The stores of the three systems, each tested on its own system in a place of the test's own,
//! so that no entry of the person is touched (`docs/testing.md`, the three systems).
//!
//! - Windows: the credential store of the user, under the id of a vault made for the test, and
//!   only on a runner that GitHub hosts: on a machine of a person, and on a runner that a person
//!   hosts, the tests that call the store say that they are left out. The test removes what it
//!   made, also where it fails, and finds no entry of its id after.
//! - macOS: a keychain file that the test makes in its temporary folder, with a password of its
//!   own, never the login keychain.
//! - Linux: a private session bus and a keyring daemon of the test, with their files in its
//!   temporary folder (`dbus-daemon` and `gnome-keyring-daemon`, which CI installs). A test fails,
//!   and never skips, where they are missing. The same store is opened with no bus at all, which
//!   is a server with no desktop.
//!
//! Over each, the contract of a backend (`suite.rs`), and a handle added, used and removed through
//! the vault (`handle.rs`).

use std::hash::{BuildHasher as _, RandomState};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use hive_core::handle::Handle;
use hive_vault::folder::Files;
use hive_vault::handles::{EntryName, Mark, VaultId};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

mod handle;
mod suite;

/// The id of a vault that no other run has: random bytes of the process, which the standard
/// library seeds from the system for its hash maps.
pub fn fresh_vault() -> VaultId {
    let mut bytes = [0_u8; VaultId::BYTES];
    for (at, chunk) in bytes.chunks_mut(8).enumerate() {
        let random = RandomState::new().hash_one(at).to_le_bytes();
        chunk.copy_from_slice(&random[..chunk.len()]);
    }
    VaultId::of_bytes(bytes)
}

/// The entry of `handle` in the vault `vault`, under the one mark of these tests, as the vault names
/// the entry of a record that keeps that mark. Each test has a vault of its own, so the name is
/// still its own, and a test that names one entry twice, or in another process, names the same.
pub fn entry(vault: &VaultId, handle: &str) -> EntryName {
    EntryName::new(
        vault,
        &Handle::try_from(handle.to_owned()).unwrap(),
        &Mark::of_bytes([7; Mark::BYTES]),
    )
}

/// Whether the tests run on a runner that GitHub hosts: `GITHUB_ACTIONS` is `true` and
/// `RUNNER_ENVIRONMENT` is `github-hosted`.
pub fn hosted_by_github(actions: Option<&str>, runner: Option<&str>) -> bool {
    actions == Some("true") && runner == Some("github-hosted")
}

/// Whether this run is on a runner that GitHub hosts.
pub fn on_a_runner_that_github_hosts() -> bool {
    let read = |name| std::env::var(name).ok();
    hosted_by_github(
        read("GITHUB_ACTIONS").as_deref(),
        read("RUNNER_ENVIRONMENT").as_deref(),
    )
}

/// A folder of one test in the temporary folder of the system, removed at the drop.
pub struct Scratch {
    root: PathBuf,
}

impl Scratch {
    pub fn new(test: &str) -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "hive-vault-stores-{}-{made}-{test}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        Self { root }
    }

    pub fn path(&self) -> &Path {
        &self.root
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The plain files of the standard library in the folder of a test, which the encrypted file
/// writes through. They check no owner. On Unix a folder is made for its owner alone, whatever the
/// umask of the run, since a vault is opened in no folder that another user may change.
pub struct TestFiles;

impl Files for TestFiles {
    fn folder(&self, path: &Path) -> io::Result<()> {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(path)
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let beside = path.with_extension("writing");
        std::fs::write(&beside, bytes)?;
        std::fs::rename(&beside, path)
    }

    fn create(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        std::fs::File::create_new(path)?.write_all(bytes)
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        std::fs::read(path)
    }

    fn remove(&self, path: &Path) -> io::Result<()> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            answer => answer,
        }
    }

    fn list(&self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        match std::fs::read_dir(folder) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
            entries => entries?
                .map(|entry| entry.map(|entry| entry.path()))
                .collect(),
        }
    }
}

#[test]
fn only_a_runner_that_github_hosts_runs_the_tests_of_the_credential_store() {
    assert!(hosted_by_github(Some("true"), Some("github-hosted")));
    assert!(!hosted_by_github(Some("true"), Some("self-hosted")));
    assert!(!hosted_by_github(Some("true"), None));
    assert!(!hosted_by_github(None, Some("github-hosted")));
    assert!(!hosted_by_github(Some("false"), Some("github-hosted")));
    assert!(!hosted_by_github(None, None));
}

#[test]
fn each_run_makes_a_vault_of_its_own() {
    assert_ne!(fresh_vault(), fresh_vault());
}
