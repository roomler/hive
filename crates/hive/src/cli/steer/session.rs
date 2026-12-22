//! The actions of `hive steer` on one session: stop and pause.
//!
//! Each goes in this order, and each step that fails ends the command before the next:
//!
//! 1. The id of the session reads, or the words are wrong (code 2).
//! 2. The daemon of the home is found and its installation read, as a look opens
//!    (`crate::cli::look::Look::open`): no daemon ends the command with 3, a daemon of another major
//!    version with 5, before anything is asked of the person.
//!    A daemon of a later revision is said on the standard error, and an answer of it that does not
//!    read ends with 5.
//! 3. A stop asks once more, unless `--yes` gives the answer: the question goes to the standard
//!    error, and one line of the standard input answers it. `y` or `yes`, in any case, stops; any
//!    other line, and an input that ends or fails before the end of a line, leaves the session as
//!    it is (code 1).
//! 4. The command goes to the daemon, a `POST` with no body under an id of its own
//!    (`crate::cli::client::Client::command`). Where the daemon took it, `202`, the command says
//!    what it asked and the event that records it, or prints the answer with `--json`, and ends
//!    with 0. That answer comes once the event is kept, and the daemon acts on the session after
//!    it, so the command never says that the session stopped or paused, but where the person sees
//!    it: a failure is said in the daemon's log alone (`daemon/launched/part.rs`). A refusal ends with the code of its error ([`Code::of`]): `404 not_found` with 4,
//!    `422 command_refused`, as while the setting steer of the installation is off, with 1.
//!
//! The command line reads no clock: what it says comes from the daemon's answer.

use std::io::{self, Read};

use hive_api::contract::command::Accepted;
use hive_api::contract::error::Problem;
use hive_core::id::SessionId;

use crate::cli::client::{
    Answered, Api, Client, Commanded, NoPort, NotTheDaemon, NothingListens, Silent, WAIT,
};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look};
use crate::cli::out::text::printable;
use crate::cli::words::Call;

/// An action on one session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// `sessions.stop`.
    Stop,
    /// `sessions.interrupt`.
    Pause,
}

impl Action {
    /// The id of its route.
    pub fn route(self) -> &'static str {
        match self {
            Self::Stop => "sessions.stop",
            Self::Pause => "sessions.interrupt",
        }
    }

    /// The path of its command for `session`.
    pub fn target(self, session: SessionId) -> String {
        let last = match self {
            Self::Stop => "stop",
            Self::Pause => "interrupt",
        };
        format!("/v1/sessions/{session}/{last}")
    }

    /// Whether it cannot be undone, so that the command asks once more.
    pub fn asks(self) -> bool {
        matches!(self, Self::Stop)
    }

    /// What the command says where the daemon took it: what is recorded, and where the person sees
    /// what came of it. The end of a stopped session is recorded with the stop itself, so the
    /// sessions would show it whatever became of its processes: only the log says that a stop
    /// failed.
    pub fn done(self, session: SessionId, accepted: &Accepted) -> String {
        match self {
            Self::Stop => format!(
                "The stop of the session {session} is recorded as the event {}, and the daemon now ends its processes. Where that fails, the daemon's log says so.\n",
                accepted.event
            ),
            Self::Pause => format!(
                "The pause of the session {session} is recorded as the event {}, and the daemon now interrupts its turn. hive sessions shows its state, and where the interrupt was not sent, the daemon's log says so.\n",
                accepted.event
            ),
        }
    }
}

/// The question that a stop asks once more, on the standard error.
pub fn question(session: SessionId) -> String {
    format!("Stop the session {session}? A stop cannot be undone. Type yes to stop it: ")
}

/// What the command says where the person did not answer yes.
pub const KEPT: &str = "The session was not stopped: no line said yes. --yes stops without asking.";

/// The most bytes of the answer to the question that are read.
const ANSWER_MOST: usize = 256;

/// The daemon of the home, as `hive steer` asks it.
pub trait Daemon: Api {
    /// The command `body` to `target`, under an id of its own (`Client::command`).
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded>;
}

impl Daemon for Client {
    fn command(&self, target: &str, body: &[u8]) -> io::Result<Commanded> {
        Client::command(self, target, body, WAIT)
    }
}

/// Runs `action` with the words of `call`, against the daemon of its home.
pub fn run(call: &mut Call<'_, '_>, action: Action) -> Code {
    let Some(session) = session_of(call) else {
        return Code::Words;
    };
    match Client::find(call.home) {
        Ok(client) => act(call, &client, action, session),
        Err(error) => call.fault(&look::found(call.home, &error)),
    }
}

/// The session of the words, or `None` once the command said that it does not read.
pub fn session_of(call: &mut Call<'_, '_>) -> Option<SessionId> {
    let word = call.parsed.one("<session>").unwrap_or_default();
    match word.parse::<SessionId>() {
        Ok(session) => Some(session),
        Err(_) => {
            let command = call.command();
            let _ = writeln!(
                call.errors,
                "{command}: \"{}\" is no id of a session: hive sessions --json gives them.",
                printable(word)
            );
            None
        }
    }
}

/// Runs `action` on `session` against `daemon`: the look, the question of a stop, the command.
pub fn act(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    action: Action,
    session: SessionId,
) -> Code {
    let newer = match Look::open(daemon, None) {
        Ok(look) => look.newer(),
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = &newer {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {newer}");
    }
    if action.asks() && !call.parsed.flag("--yes") && !confirmed(call, session) {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {KEPT}");
        return Code::Failed;
    }
    let commanded = match daemon.command(&action.target(session), b"") {
        Ok(commanded) => commanded,
        Err(error) => return call.fault(&unanswered(&error)),
    };
    match commanded {
        Commanded::Accepted(accepted) => {
            let raw = serde_json::to_value(&accepted).unwrap_or_default();
            call.show(&raw, |_| action.done(session, &accepted))
        }
        Commanded::Conflict(problem) => call.fault(&refused(409, problem)),
        Commanded::Refused(problem) => call.fault(&refused(422, problem)),
        Commanded::Other(answered) => call.fault(&other(action, &answered, newer.is_some())),
    }
}

/// Asks once more, and reads the answer: `true` for `y` or `yes`.
fn confirmed(call: &mut Call<'_, '_>, session: SessionId) -> bool {
    let _ = write!(call.errors, "{}", question(session));
    let _ = call.errors.flush();
    let line = first_line(call.input);
    let _ = writeln!(call.errors);
    line.is_some_and(|line| {
        let answer = line.trim();
        answer.eq_ignore_ascii_case("y") || answer.eq_ignore_ascii_case("yes")
    })
}

/// The first line of `input` without its end, or `None` where the input ends or fails before the
/// end of a line, or gives more than [`ANSWER_MOST`] bytes without one: a line cut short answers
/// nothing.
fn first_line(input: &mut dyn Read) -> Option<String> {
    let mut line = Vec::new();
    let mut byte = [0_u8; 1];
    while line.len() <= ANSWER_MOST {
        match input.read(&mut byte) {
            Ok(0) => return None,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
            Ok(_) if byte[0] == b'\n' => return Some(String::from_utf8_lossy(&line).into_owned()),
            Ok(_) => line.push(byte[0]),
        }
    }
    None
}

/// The refusal `problem` of the daemon with `status`.
fn refused(status: u16, problem: Problem) -> Fault {
    Fault::Refused { status, problem }
}

/// The fault of an answer that is neither taken, a conflict nor a refusal: its problem where its
/// body reads as one, as `404 not_found` or `501 not_built`, else an answer that does not read,
/// which ends with the code of another version where the daemon is of a later revision (`newer`).
fn other(action: Action, answered: &Answered, newer: bool) -> Fault {
    match serde_json::from_slice::<Problem>(&answered.body) {
        Ok(problem) if answered.status != 202 => refused(answered.status, problem),
        _ => Fault::Unread {
            route: action.route(),
            newer,
        },
    }
}

/// The fault of a command that got no answer, in the words of a look.
fn unanswered(error: &io::Error) -> Fault {
    if let Some(NotTheDaemon { port }) = NotTheDaemon::of(error) {
        return Fault::NotTheDaemon { port };
    }
    if let Some(Silent { port, wait }) = Silent::of(error) {
        return Fault::Silent { port, wait };
    }
    if let Some(NoPort { wait }) = NoPort::of(error) {
        return Fault::NoPort { wait };
    }
    if NothingListens::of(error).is_some() {
        return Fault::NoDaemon {
            home: std::path::PathBuf::new(),
        };
    }
    Fault::Io(io::Error::new(error.kind(), error.to_string()))
}
