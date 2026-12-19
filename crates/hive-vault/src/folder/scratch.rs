//! A folder of a vault for one test, in the temporary folder of the system, removed at the drop.
//! A key that a test makes is made here alone.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::{Files as _, Folder, PlainFiles};

/// The folder of a vault of one test.
pub(crate) struct Scratch {
    root: PathBuf,
}

impl Scratch {
    /// A new, empty folder for the test `test`, made with [`PlainFiles`].
    pub(crate) fn new(test: &str) -> Self {
        static MADE: AtomicU32 = AtomicU32::new(0);
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("hive-vault-{}-{made}-{test}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        PlainFiles.folder(&root).unwrap();
        Self { root }
    }

    /// The folder of the vault.
    pub(crate) fn folder(&self) -> Folder {
        Folder::at(self.root.join("vault"))
    }

    /// The folder itself.
    pub(crate) fn path(&self) -> &Path {
        &self.root
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
