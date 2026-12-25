//! Whether the home of a daemon that serves is still at its path.
//!
//! macOS and Linux let a person delete the folder of a home under its daemon, or move it away and
//! make another. The daemon goes on with the files that it holds open, which no path names any more.
//! No command finds it, as each reads `api.json` at the path. But the daemon looks for the spool by
//! its path at each pass, so it would take the hooks that the shims keep for the home at the path
//! into a store that is gone with its folder, and nobody would be told.
//!
//! So the daemon looks whether the lock file at the path of its home is still the one whose lock it
//! holds ([`HomeLock::stands`]): as each pass over the spool begins, which one does every ten
//! seconds ([`super::Bounds::spool`]), before each hook of the spool that it hands to the hub, in a
//! pass and ahead of an end alike, before each tick of the importer of transcripts and each tick of
//! the ends, before the export keeps its state, before and after each scan of the definition files,
//! before that scan writes the file of the checkouts, and before the file of the key of the hooks or
//! of the inputs that were dropped is written or removed. It is never woken for the look alone.
//! Where another file is there, or none, it says so once, takes nothing more of the spool, and stops
//! as where a client asks for it (the module doc of `listen.rs`, The stop). Its serving then ends
//! with an error, so that `hive daemon` ends with 1, and an entry of `hive daemon install` starts a
//! daemon again, for the home that is at the path or for a new one.
//!
//! What such a stop leaves at the path is another daemon's:
//!
//! - The `api.json` stays, and no count of the asks that no rule answered is written, nor what else
//!   a tick of the ends writes, as the watch of the harnesses.
//! - The file of the checkouts stays as it is there, or is not made, and the definition files there are not taken
//!   (`defined/kept.rs`).
//! - The key of the hooks stays as it is there: an ask for another key, or to forget it, is refused, and an input
//!   that was dropped is not counted (`hook_key.rs`).
//! - The importer writes no memory (`import.rs`), which says from where another daemon reads its
//!   transcripts on, and the export keeps no state (`export.rs`).
//! - The store is let go without its close, which would remove the files of bodies by their path
//!   (`listen.rs`, `let_the_store_go`). What it holds open are the files of the home that went. SQLite copies
//!   no journal and removes none as it closes a database whose path names another file.
//!
//! Windows removes and renames no folder that holds an open store. The lock file alone may go on
//! every system. No command finds that the daemon runs then, and another daemon would take the lock
//! of a new file, so the daemon ends for that as well.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::sync::Notify;

use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::home::remove_api_file;
use crate::daemon::lock::HomeLock;

/// The home of a daemon that serves, by the lock that the daemon holds (the module doc).
pub(super) struct Standing {
    home: PathBuf,
    lock: HomeLock,
    diagnostics: Diagnostics,
    /// Told once the home is found gone, as where a client asks for the stop.
    asked: Arc<Notify>,
    gone: AtomicBool,
}

impl Standing {
    /// The home of the lock `lock`, whose daemon stops once `asked` is told.
    pub(super) fn new(
        home: PathBuf,
        lock: HomeLock,
        diagnostics: Diagnostics,
        asked: Arc<Notify>,
    ) -> Self {
        Self {
            home,
            lock,
            diagnostics,
            asked,
            gone: AtomicBool::new(false),
        }
    }

    /// Whether the home at the path is still the one of the daemon. The first look that finds
    /// another there, or none, says so and asks for the stop, and it stays so from then on.
    pub(super) fn stands(&self) -> bool {
        if self.gone.load(Ordering::SeqCst) {
            return false;
        }
        if self.lock.stands() {
            return true;
        }
        if !self.gone.swap(true, Ordering::SeqCst) {
            self.diagnostics.say(format!(
                "hive daemon: the home {} is not there any more, or another is at its path: this daemon takes nothing more of its spool, and stops",
                self.home.display()
            ));
            self.asked.notify_one();
        }
        false
    }

    /// Removes the `api.json` of the daemon. That of another home at the path stays.
    pub(super) fn remove_api_file(&self) -> io::Result<()> {
        if self.lock.stands() {
            remove_api_file(&self.home)
        } else {
            Ok(())
        }
    }

    /// Lets go of the lock of the home, the last act of the stop. The error is that of the system,
    /// or that the daemon stopped as its home was gone.
    pub(super) fn leave(&self) -> io::Result<()> {
        self.lock.release()?;
        if self.gone.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "the daemon stopped, as its home {} was deleted or replaced under it",
                    self.home.display()
                ),
            ));
        }
        Ok(())
    }
}
