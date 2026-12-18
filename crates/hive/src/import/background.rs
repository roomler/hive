//! The reading of the list of background sessions of Claude Code: the daemon runs
//! `claude agents --json` and reads its output (`hive_claude::background`).
//!
//! The daemon runs it before the watch of processes writes the end `lost` for a session of Claude
//! Code on its node, and on no tick: a session that the supervisor holds is not lost. It runs the
//! binary of the harness with its words as an array and through no shell, with no input, and reads
//! at most [`OUTPUT_MOST`] bytes of what it prints. It reads the list in the profile of the
//! session: the one that the session names, and the default profile of the harness where the
//! session names none, so that the variable of a profile in the daemon's own environment never
//! picks the list of another (decision D22 of block B13). It asks for `--json` and never for
//! `--all`, the one list on which [`Listing::holds`] answers. Where the run does not end within the
//! bound that the daemon sets on its timer, the daemon ends it and takes the session as not held.
//! On Windows the list is read only where the harness is a program of its own, `claude.exe`, and
//! not a script that needs a shell to run.
//!
//! [`list`] is the whole of it. A thread of its own reads what the program prints, to its end or
//! to the bound of its length, so that the daemon's runtime never waits on a pipe; the daemon
//! waits for that thread within the bound of time, on a [`Deadline`] of its sources. Once the
//! output has ended, or the bound of time or of length has passed, the program is ended and reaped:
//! a program that closed its output has printed its list, and whether it ended by itself before
//! that does not change the list. Its exit code is not read: what it printed is a list or is not.

use std::io::{self, Read as _};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_claude::background::{self, Listing};
use tokio::sync::oneshot;

use crate::daemon::sources::Deadline;

/// The words after the binary of the harness.
pub const WORDS: [&str; 2] = ["agents", "--json"];

/// The most bytes of the output that the daemon reads.
pub const OUTPUT_MOST: usize = 1024 * 1024;

/// The variable of the profile of Claude Code, which the list is read in where a session names
/// one, and which is removed from the environment of the list where it names none.
pub const PROFILE: &str = "CLAUDE_CONFIG_DIR";

/// The command that lists the background sessions, given the binary of the harness: no shell, no
/// input, and its output piped to the daemon.
pub fn command(binary: &Path) -> Command {
    let mut command = Command::new(binary);
    command
        .args(WORDS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// Whether the daemon runs this binary of the harness for the list: on Windows a program of its
/// own alone, whose name ends in `.exe`, and never a script such as `claude.cmd` that needs a
/// shell; on the other systems any.
pub fn runnable(binary: &Path) -> bool {
    !cfg!(windows)
        || binary
            .extension()
            .is_some_and(|ending| ending.eq_ignore_ascii_case("exe"))
}

/// Why the daemon has no list.
#[derive(Debug)]
pub enum Unlisted {
    /// The binary is a script that needs a shell ([`runnable`]).
    NotAProgram,
    /// The program did not start.
    NotStarted(io::Error),
    /// Its output could not be read.
    Unread(io::Error),
    /// It did not end its output within the bound of time, and was ended.
    TooLate,
    /// It printed more than [`OUTPUT_MOST`] bytes, and was ended.
    TooLong,
    /// What it printed is no list.
    NotAList,
}

/// Puts a command in the profile of a session: the profile `profile` where the session names one,
/// and the default profile of the harness where it names none, with [`PROFILE`] removed from the
/// environment that the command would inherit from the daemon.
pub fn in_profile(command: &mut Command, profile: Option<&Path>) {
    match profile {
        Some(profile) => command.env(PROFILE, profile),
        None => command.env_remove(PROFILE),
    };
}

/// The list of the supervisor of the harness at `binary`, in the profile of the session
/// ([`in_profile`]), within `bound`.
pub async fn list(
    binary: &Path,
    profile: Option<&Path>,
    bound: Duration,
) -> Result<Listing, Unlisted> {
    if !runnable(binary) {
        return Err(Unlisted::NotAProgram);
    }
    let mut command = command(binary);
    in_profile(&mut command, profile);
    let output = run(command, OUTPUT_MOST, bound).await?;
    background::read(&output).map_err(|_| Unlisted::NotAList)
}

/// Runs a command whose output is piped, and gives what it printed, at most `most` bytes, within
/// `bound`. The program is ended and reaped once its output ends, and where a bound passes.
pub async fn run(mut command: Command, most: usize, bound: Duration) -> Result<Vec<u8>, Unlisted> {
    let mut child = command.spawn().map_err(Unlisted::NotStarted)?;
    let output = child.stdout.take();
    let child = Arc::new(Mutex::new(child));
    let (sender, read) = oneshot::channel();
    let held = Arc::clone(&child);
    std::thread::spawn(move || {
        let mut printed = Vec::new();
        let result = match output {
            Some(output) => output
                .take(u64::try_from(most).unwrap_or(u64::MAX).saturating_add(1))
                .read_to_end(&mut printed)
                .map(|_| printed),
            None => Ok(printed),
        };
        end(&held);
        let _ = sender.send(result);
    });
    tokio::select! {
        result = read => match result {
            Ok(Ok(printed)) if printed.len() > most => Err(Unlisted::TooLong),
            Ok(Ok(printed)) => Ok(printed),
            Ok(Err(error)) => Err(Unlisted::Unread(error)),
            Err(_) => Err(Unlisted::Unread(io::Error::other("the reader of the output ended"))),
        },
        () = Deadline::after(bound) => {
            end(&child);
            Err(Unlisted::TooLate)
        }
    }
}

/// Ends a program and reaps it. A program that has ended already is reaped alone.
fn end(child: &Mutex<Child>) {
    let mut child = child.lock().unwrap_or_else(PoisonError::into_inner);
    if let Ok(None) = child.try_wait() {
        let _ = child.kill();
        let _ = child.wait();
    }
}
