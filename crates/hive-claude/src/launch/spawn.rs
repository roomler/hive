//! The seam between the control of a session and the processes that run it.
//!
//! The control ([`super::control`]) decides what a process starts with ([`Plan`]) and what is sent
//! to it. A [`Spawn`] starts it, sends to it, ends it and takes it up again. The daemon gives one
//! that holds each session in a process of its own, so that a restart of the daemon never ends one
//! (B32's keeper); a test gives one over the fake harness of the test kit, so that the test holds
//! the same control that the daemon runs.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use hive_core::id::ExternalId;

use super::env::EnvPlan;

/// What a process of a session starts with. Its `Debug` shows no key: the environment holds a key
/// only as a [`super::env::KeyValue`].
#[derive(Clone, Debug)]
pub struct Plan {
    /// The harness's program, by an absolute path.
    pub program: PathBuf,
    /// The words of its flags, as [`super::args::render`] gave them.
    pub args: Vec<String>,
    /// What its environment changes.
    pub env: EnvPlan,
    /// The workspace, which is its working folder.
    pub dir: PathBuf,
    /// The session's own folder under the home of the daemon, which holds what was rendered for
    /// it, its stream and the state of what holds its process.
    pub folder: PathBuf,
    /// The harness's id of the session that the process runs: the id that Hive gave a new session
    /// or a fork, or the id of the session that it resumes.
    pub session: ExternalId,
}

/// A session that the control started: the text of its reach, kept on the node and never in an
/// event.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Held {
    /// The harness's id of the session.
    pub session: String,
    /// The version that the program reported as the session started.
    pub version: String,
    /// What the [`Spawn`] gave for the process of the session, which it alone reads.
    pub process: String,
}

/// Where the lines that a session writes on its standard output go, each with its place in the
/// session's stream, so that a session taken up again goes on from where it was.
pub trait Lines: Send + Sync {
    /// Takes one line, without its line feed, which begins at this byte of the stream.
    fn line(&self, at: u64, line: &[u8]);

    /// The process that wrote the stream has ended: each line from now on is of the past, and the last of
    /// them ends the stream. Nothing that a line asks waits for an answer.
    fn over(&self) {}

    /// No line comes any more, though the stream was not given to its end by its process: it is over
    /// ([`Lines::over`]), or whoever gave it gave up.
    fn left(&self) {}
}

/// The error of a line that a process was given before and takes once, inside an [`io::Error`] of the
/// kind `AlreadyExists`: the line that stands, and by which record it was sent
/// ([`Spawn::send_by`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WrittenBefore {
    /// What was written, in words that name it.
    pub what: String,
    /// The record by which it was sent, where one was given.
    pub by: Option<String>,
}

impl std::fmt::Display for WrittenBefore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} was written on the harness's input before", self.what)
    }
}

impl std::error::Error for WrittenBefore {}

/// The error of a line that may have reached the process though nothing says so, inside an
/// [`io::Error`] of the kind of the error that it holds: the line went out, and no answer came.
#[derive(Debug)]
pub struct Untold(pub io::Error);

impl Untold {
    /// The error `error`, as one after which nothing tells what became of the line.
    pub fn of(error: io::Error) -> io::Error {
        io::Error::new(error.kind(), Self(error))
    }

    /// Whether `error` is one.
    pub fn is(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|inner| inner.is::<Self>())
    }
}

impl std::fmt::Display for Untold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for Untold {}

/// Starts, sends to, ends and takes up again the processes of sessions.
pub trait Spawn: Send + Sync {
    /// Asks the program for its version, as `--version` asks it, with the environment of the
    /// plan. It starts no session. `None` where the program reports none.
    fn version(&self, program: &Path, env: &super::env::EnvPlan) -> io::Result<Option<String>>;

    /// The policy of the harness that the keys of the user hold, which on Windows is the value `Settings` of
    /// `HKCU\SOFTWARE\Policies\ClaudeCode`. The harness takes it for managed settings, and any process of the
    /// user can write it. `None`, as here, where there is none, and on every other system.
    ///
    /// # Errors
    ///
    /// Where nobody can say whether one is there. It is never told as none.
    fn policy(&self) -> io::Result<Option<String>> {
        Ok(None)
    }

    /// Starts the process of a session as the plan says, and gives what reaches it again. What it
    /// writes on its standard output goes to `lines`.
    fn start(&self, plan: &Plan, lines: Arc<dyn Lines>) -> io::Result<String>;

    /// Sends one line, without its line feed, to the standard input of the process.
    fn send(&self, process: &str, line: &str) -> io::Result<()>;

    /// Sends the line as [`Spawn::send`] does, for the record `by`. A spawn whose processes take a
    /// line once keeps by which record each was sent, and refuses a later one with
    /// [`WrittenBefore`], which names it.
    fn send_by(&self, process: &str, line: &str, by: &str) -> io::Result<()> {
        let _ = by;
        self.send(process, line)
    }

    /// Ends the process and every process that it started, and gives back once none runs.
    fn end(&self, process: &str) -> io::Result<()>;

    /// How many bytes of its stream the process has written by now, up to the end of the last line that is
    /// whole: what is written of a line that goes on lies after it. The lines that begin before it are those
    /// of the past to whoever takes the process up again. A spawn that does not know, as here, says 0, and
    /// each line counts as one that comes now.
    fn written(&self, process: &str) -> io::Result<u64> {
        let _ = process;
        Ok(0)
    }

    /// Takes the process up again, and gives its lines from this byte of its stream to `lines`.
    /// It changes nothing of the session. The error is of the kind `NotConnected` where the process
    /// no longer runs, and of another kind where the process was not reached and may still run, as
    /// where it did not answer: the control takes only the first for a session that is gone. Where the spawn
    /// gives the lines of a process that ended all the same, it says so first ([`Lines::over`]), and after the
    /// last of them ([`Lines::left`]).
    fn attach(&self, process: &str, from: u64, lines: Arc<dyn Lines>) -> io::Result<()>;
}
