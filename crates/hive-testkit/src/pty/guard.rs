//! The guard of the group of the program on macOS and Linux, which ends the group where
//! `hive-pty` is itself ended (the module doc of `pty`).
//!
//! The program leads a session of its own, so a signal to `hive-pty`, or to its group, does not
//! reach it, and the hang-up of the terminal that the end of `hive-pty` brings reaches only a
//! process that does not keep it off. A process that has ended does nothing, so the end of the
//! group is left to another: before it starts the program, `hive-pty` starts a copy of itself as
//! the guard, in a process group of its own, which a signal to the group of `hive-pty` does not
//! reach. Its input is a pipe that `hive-pty` alone writes: `hive-pty` names the group of the
//! program on it, and says [`DONE`] and waits for the guard as soon as it has ended the group
//! itself, or at its own end, so that the guard holds no id that the system may give to another
//! process. Where the input closes with no [`DONE`], `hive-pty` was ended, and the guard kills
//! the group and waits for it to have no member, as the end of `hive-pty` does. The guard writes
//! nothing and holds no output of `hive-pty` open, so that a reader of those does not wait for it.

use std::io::{self, BufRead as _, Write as _};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};

use crate::runner::process::Deadline;
use crate::runner::process::system::end_group;

use super::END_WAIT;

/// The one argument that starts `hive-pty` as the guard. `hive-pty` gives it to the copy of
/// itself, and no person does.
pub(super) const GUARD: &str = "--guard-of-the-group";

/// The line by which `hive-pty` says that it ends as it should, and that the guard ends with it.
const DONE: &str = "done";

/// The guard, as `hive-pty` holds it.
pub(super) struct Guard {
    /// The process of the guard, which `hive-pty` waits for at its end.
    process: Child,
    /// The input of the guard, which `hive-pty` alone writes.
    input: ChildStdin,
}

impl Guard {
    /// Starts `program`, which is `hive-pty`, as the guard in a process group of its own.
    pub(super) fn start(program: &Path) -> io::Result<Self> {
        let mut process = Command::new(program)
            .arg(GUARD)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        let input = process
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("the guard has no input"))?;
        Ok(Self { process, input })
    }

    /// Names the group of the program, whose id is that of the program, to the guard.
    pub(super) fn watch(&self, group: u32) -> io::Result<()> {
        let mut input = &self.input;
        writeln!(input, "{group}").and_then(|()| input.flush())
    }

    /// Says to the guard that the group has ended, or that `hive-pty` ends as it should, and waits
    /// for the guard to end.
    pub(super) fn release(self) {
        let Self { mut process, input } = self;
        let mut said = &input;
        let _ = writeln!(said, "{DONE}").and_then(|()| said.flush());
        drop(input);
        let _ = process.wait();
    }
}

/// The guard itself: reads its input to the end, and where it ends with no [`DONE`], kills the
/// group named last and waits until the bound of [`END_WAIT`] for it to have no member. Its exit
/// code: 0, or [`super::LATE`] where the group did not end.
pub(super) fn main() -> i32 {
    let mut group = None;
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        if line == DONE {
            return 0;
        }
        if let Ok(id) = line.parse::<u32>() {
            group = Some(id);
        }
    }
    match group.map(|id| end_group(id, Deadline::after(END_WAIT))) {
        None | Some(Ok(())) => 0,
        Some(Err(_)) => super::LATE,
    }
}
