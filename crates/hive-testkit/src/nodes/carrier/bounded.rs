//! A program of this computer run within a bound, with its standard output and error read beside
//! it and kept to a size: the carrier's program on the home, and a command that the fake carrier
//! runs.
//!
//! The program runs in a group of its own of the kit's process layer ([`Group`]), so that the end
//! of its bound ends it with everything that it started. Its standard input is closed at its start,
//! after `input` where there is one: no command of a node reads one. Its two outputs are pipes, each
//! read by a thread of its own, so that a program that writes much never waits on a full pipe. A
//! process that it started may hold a pipe open after its end, where the system does not end it
//! with its parent: the reads then get the [`KILLED_WAIT`] after the end, and what they read by
//! then is the output.

use std::io::{self, Read, Write};
use std::process::Command;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use crate::runner::process::{Deadline, Ended, Group, KILLED_WAIT};

/// What a program gave.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Output {
    /// Its exit code, or `None` where its bound passed and it was ended.
    pub code: Option<i32>,
    /// Its standard output, its first `keep` bytes.
    pub output: Vec<u8>,
    /// Its standard error, its first `keep` bytes.
    pub errors: Vec<u8>,
    /// Whether either was cut at `keep`.
    pub cut: bool,
}

/// What a thread read of one output.
#[derive(Default)]
struct Kept {
    bytes: Vec<u8>,
    cut: bool,
}

/// Runs `command` as `name`, writes `input` to it, and gives it `wait` to end before it is ended,
/// keeping `keep` bytes of each output. An error is that the program did not start, or that the
/// system did not end it.
pub(crate) fn run(
    name: &str,
    command: Command,
    input: Option<&[u8]>,
    wait: Duration,
    keep: usize,
) -> io::Result<Output> {
    let (output_from, output_to) = io::pipe()?;
    let (errors_from, errors_to) = io::pipe()?;
    let mut group = Group::new();
    // The command, and with it the ends of the pipes that the program writes to, is dropped once
    // the program started, so that each read ends where the program and what it started end.
    let place = group.start_with(name, command, output_to.into(), errors_to.into())?;
    let (done, finished) = mpsc::channel();
    let output = read(output_from, keep, done.clone());
    let errors = read(errors_from, keep, done);
    if let (Some(input), Some(proc)) = (input, group.at(place))
        && let Some(stdin) = proc.input()
    {
        // A program that ended or does not read its input refuses the write, which is its own
        // answer: its exit code says what it did.
        let _ = stdin.write_all(input);
    }
    let ended = group.end(place, wait)?;
    let reads_by = Deadline::after(KILLED_WAIT);
    for _ in 0..2 {
        if finished.recv_timeout(reads_by.left()).is_err() {
            break;
        }
    }
    let take = |kept: &Arc<Mutex<Kept>>| {
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        (std::mem::take(&mut kept.bytes), kept.cut)
    };
    let (output, output_cut) = take(&output);
    let (errors, errors_cut) = take(&errors);
    Ok(Output {
        code: match ended {
            Ended::Exit(code) => Some(code),
            Ended::Killed => None,
        },
        output,
        errors,
        cut: output_cut || errors_cut,
    })
}

/// Reads `from` to its end on a thread of its own, keeping `keep` bytes, and says on `done` when
/// it has.
fn read(
    mut from: impl Read + Send + 'static,
    keep: usize,
    done: mpsc::Sender<()>,
) -> Arc<Mutex<Kept>> {
    let kept = Arc::new(Mutex::new(Kept::default()));
    let filled = Arc::clone(&kept);
    thread::spawn(move || {
        let mut chunk = [0_u8; 16 * 1024];
        loop {
            match from.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    let mut kept = filled.lock().unwrap_or_else(PoisonError::into_inner);
                    let room = keep.saturating_sub(kept.bytes.len());
                    kept.bytes.extend_from_slice(&chunk[..n.min(room)]);
                    kept.cut |= n > room;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = done.send(());
    });
    kept
}
