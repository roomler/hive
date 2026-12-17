//! A carrier: a program that already reaches the person's nodes and runs one command on one of
//! them. Hive uses it through its command line and nothing else (decision D12), and it is reached
//! through [`Carrier`] alone, so that Hive's own routes and node agents (block B58) are a second
//! carrier and not a second runner.
//!
//! - [`roomler`]: Roomler's command line, `roomler devices --json` and `roomler exec`.
//! - [`fake`]: the fake carrier of the kit, a program that answers in the words, the JSON and the
//!   exit codes of Roomler's command line, its failures included, and runs the command on this
//!   computer through the shell that it names.
//!
//! **What a failure is.** A command that ran on the node and ended with a code other than 0 is no
//! failure of the carrier: it is the answer, [`Ran`], and it is never sent again. A failure of the
//! carrier is that the command did not run, and its [`Failure`] says why. Only a failure that
//! passes ([`Failure::passes`]) is tried again, at most [`TRIES`] times in all, a pause of
//! [`PAUSES`] apart, each try with the limit of the step ([`send`]). A failure that passes is one
//! after which the command did not leave this computer or did not reach the node: the service of
//! the carrier was not running, the node was offline, or it ran as many commands as the carrier
//! lets it. Every other failure may come after the command ran, as an answer that does not read,
//! a node that did not answer within its time, or a carrier that did not answer at all, and is
//! never tried again.

pub(crate) mod bounded;
pub mod fake;
pub mod roomler;

use std::time::Duration;

use super::shell::Shell;

/// The most tries of one command, the first among them.
pub const TRIES: u32 = 3;

/// The pauses before the second and the third try.
pub const PAUSES: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(20)];

/// The margin between the limit that the runner gives the carrier for a command and the runner's
/// own wait for the carrier's program: the carrier's transport, both ways.
pub const MARGIN: Duration = Duration::from_secs(30);

/// One node as the carrier lists it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Device {
    /// The carrier's id of it.
    pub id: String,
    /// The name the carrier knows it by.
    pub name: String,
    /// Its other names: the display name, the names of its overlay address, and the address itself.
    /// The runner uses none of them, and the publishing step looks for all of them.
    pub aliases: Vec<String>,
    /// Its system, as the carrier says it: `windows`, `macos`, `linux`, or another.
    pub os: String,
    /// Whether the carrier sees it now.
    pub online: bool,
    /// The carrier's tags of it.
    pub tags: Vec<String>,
    /// Whether it is the node that the carrier's program runs on.
    pub this: bool,
}

/// A node to run a command on: its name at the carrier, and the shell that the command is for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Target<'a> {
    /// The name.
    pub name: &'a str,
    /// The shell.
    pub shell: Shell,
}

/// What a command that ran on the node gave.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ran {
    /// Its exit code.
    pub code: i32,
    /// Its standard output and error.
    pub output: String,
    /// See [`Ran::output`].
    pub errors: String,
    /// Whether the carrier cut its output at its own bound.
    pub truncated: bool,
    /// What it took on the node, as the carrier says.
    pub took_ms: u64,
}

/// Why a command did not run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Failure {
    /// The carrier's program could not be started, or is a script.
    NoProgram(String),
    /// The carrier's program could not reach its own service on this computer.
    NoService(String),
    /// The node is not there, or not online.
    Offline,
    /// The node runs as many commands as the carrier lets it, now.
    Busy,
    /// A gate of the carrier refused: running commands is not switched on for the node, or this
    /// computer may not send them. Never tried again: switching it on is the person's.
    Refused(String),
    /// The command passed the limit that the runner gave it on the node.
    TimedOut,
    /// The carrier's program did not answer within the limit and the margin, and was ended.
    NoAnswer,
    /// The carrier answered in a form that the runner does not read.
    Unread(String),
}

impl Failure {
    /// Whether trying again may help: [`Failure::NoService`], [`Failure::Offline`] and
    /// [`Failure::Busy`].
    pub fn passes(&self) -> bool {
        matches!(
            self,
            Failure::NoService(_) | Failure::Offline | Failure::Busy
        )
    }
}

/// A carrier.
pub trait Carrier: Send + Sync {
    /// Every node that the carrier lists to this computer.
    fn devices(&self) -> Result<Vec<Device>, Failure>;

    /// Runs `command`, one line for the shell of `target`, on that node, with `limit` as the
    /// carrier's limit for it on the node, and waits at most `limit` and [`MARGIN`] for the answer.
    fn run(&self, target: &Target<'_>, command: &str, limit: Duration) -> Result<Ran, Failure>;

    /// The carrier's longest limit for one command.
    fn limit(&self) -> Duration;
}

/// What one command gave after its tries.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Sent {
    /// The answer of the last try.
    pub answer: Result<Ran, Failure>,
    /// The tries, the first among them.
    pub tries: u32,
}

/// Sends `command` to `target` on `carrier` with `limit`: once, and again after a failure that
/// passes, at most [`TRIES`] times in all, with `pause` given each of [`PAUSES`] before the next.
/// A command that ran is the answer, whatever its exit code, and is never sent again.
pub fn send(
    carrier: &dyn Carrier,
    target: &Target<'_>,
    command: &str,
    limit: Duration,
    pause: &dyn Fn(Duration),
) -> Sent {
    let mut tries = 0;
    loop {
        tries += 1;
        let answer = carrier.run(target, command, limit);
        let again = match &answer {
            Err(failure) if failure.passes() => usize::try_from(tries - 1)
                .ok()
                .and_then(|before| PAUSES.get(before))
                .filter(|_| tries < TRIES),
            _ => None,
        };
        match again {
            Some(wait) => pause(*wait),
            None => return Sent { answer, tries },
        }
    }
}

/// The pause of the runner between two tries of a command: a wait on nothing that comes, which
/// lasts at least `wait`. A test gives [`send`] a pause of its own, which waits for nothing.
pub fn pause_between_tries(wait: Duration) {
    crate::runner::process::pause(wait);
}
