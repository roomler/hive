//! `hive setup` and its undo, in folders of the test. This part holds the binary put in place
//! while a hook runs the one that is installed ([`binary`]).

mod binary;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Held while a test of this process writes a program or starts one. On Linux a child that
/// another thread starts in the instant that a program is open for writing keeps that file open
/// until it runs its own program, and a start of the written program then fails with "Text file
/// busy" (`ExecutableFileBusy`). So no program is written while another starts, and the other way
/// round.
static STARTS: Mutex<()> = Mutex::new(());

/// The hold of [`STARTS`], for one write or one start.
pub fn starts() -> MutexGuard<'static, ()> {
    STARTS.lock().unwrap_or_else(PoisonError::into_inner)
}
