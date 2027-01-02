//! The actions of `hive steer` on one session: stop and pause.
//!
//! Each goes in this order, and each step that fails ends the command before the next:
//!
//! 1. The daemon of the home is found, and one that starts is waited for (`crate::cli::look::started`). Its
//!    installation is read, as a look opens (`crate::cli::look::Look::open`): no daemon ends the command with 3, a daemon of another major
//!    version with 5, before anything is asked of the person.
//!    A daemon of a later revision is said on the standard error, and an answer of it that does not
//!    read ends with 5.
//! 2. The word names one session, as it does for every command (`crate::cli::look::named`), and also one that
//!    Hive launched and that has not started yet ([`session_of`]): a word that names none ends the command with 4,
//!    and one that fits several lists them and ends with 2.
//! 3. A stop asks once more, unless `--yes` gives the answer: the question goes to the standard
//!    error, and one line of the standard input answers it. `y` or `yes`, in any case, stops; any
//!    other line, and an input that ends or fails before the end of a line, leaves the session as
//!    it is (code 1).
//! 4. The command goes to the daemon, a `POST` with no body under an id of its own
//!    (`crate::cli::client::Client::command`). Where the daemon took it, `202`, the command says
//!    what it asked and the event that records it, or prints the answer with `--json`, and ends
//!    with 0. That answer comes once the event is kept, and the daemon acts on the session after
//!    it, so the command never says that the session stopped or paused, but where the person sees
//!    it. Where a stop fails and the harness runs on, or the daemon cannot tell, an item of the inbox says so
//!    (`daemon/inbox/unstopped.rs`), and so it does where an interrupt did not reach the session, or may not have
//!    (`daemon/inbox/uninterrupted.rs`). Any other failure is said in the daemon's log alone
//!    (`daemon/launched/part.rs`). A refusal ends with the code of its error ([`Code::of`]): `404 not_found` with 4,
//!    `422 command_refused`, as while the setting steer of the installation is off, with 1. A `404` for a session that
//!    the daemon names among those that it launched ([`all::launched`]) is one that is just being started: the
//!    command says so, and ends with 1.
//!
//! The command line reads no clock: what it says comes from the daemon's answer.

use std::fmt::Write as _;
use std::io::{self, Read};

use hive_api::contract::command::Accepted;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_core::id::SessionId;

use super::all;
use crate::cli::client::{
    Answered, Api, Client, Commanded, NoPort, NotTheDaemon, NothingListens, Silent, WAIT,
};
use crate::cli::code::Code;
use crate::cli::look::named::{self, LEAST, Not};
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
    /// sessions show it until the daemon found that the harness runs on. Then it takes the end back
    /// and raises an item (`daemon/inbox/unstopped.rs`).
    pub fn done(self, session: SessionId, accepted: &Accepted) -> String {
        match self {
            Self::Stop => format!(
                "The stop of the session {session} is recorded as the event {}, and the daemon now ends its processes. Where its harness runs on, or Hive cannot tell, hive inbox says so after about a minute, with what to do. Any other failure is in the daemon's log.\n",
                accepted.event
            ),
            Self::Pause => format!(
                "The pause of the session {session} is recorded as the event {}, and the daemon now interrupts its turn. hive sessions shows its state, and where the interrupt did not reach the session, or may not have, hive inbox says so, with what to do.\n",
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
    match look::started(call.home) {
        Ok(client) => act(call, &client, action),
        Err(fault) => call.fault(&fault),
    }
}

/// Runs `action` against `daemon` on the session of the words: the look, the session, the question of
/// a stop, the command.
pub fn act(call: &mut Call<'_, '_>, daemon: &dyn Daemon, action: Action) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    let newer = look.newer();
    if let Some(newer) = &newer {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {newer}");
    }
    let word = call.parsed.one("<session>").unwrap_or_default();
    let is_yes = action.asks() && call.parsed.flag("--yes");
    let session = match session_of(call, &look, word, is_yes.then_some(guessed)) {
        Ok(session) => session,
        Err(not) => return not.said(call),
    };
    if action.asks() && !is_yes && !confirmed(call, &question(session)) {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {KEPT}");
        return Code::Failed;
    }
    let commanded = daemon.command(&action.target(session), b"");
    let took = judged(action.route(), commanded, newer.is_some());
    if let Some(code) = said_starting(call, &look, session, &took) {
        return code;
    }
    // A second stop or pause does nothing more, so nothing is said of one that may stand.
    told(call, took, None, |accepted| action.done(session, accepted))
}

/// The session that `word` names, as it does for every command ([`named::session`]), and beside those that the
/// lists hold one that Hive launched and that has not started yet: no list holds it, and the daemon names it among
/// those that it launched.
///
/// Where the daemon does not say which these are, or not that it knows all, another one may fit and nobody can tell.
/// The command says so ([`NOT_ALL`]). Where no question shows the session to the person first, and what is sent cannot
/// be undone, `refusal` makes the words with which the word is refused then.
///
/// An id begins with the time at which it was made, so two sessions that were launched together begin alike. A word
/// that fits one of a list and another of these takes neither.
pub(super) fn session_of(
    call: &mut Call<'_, '_>,
    look: &Look<'_>,
    word: &str,
    refusal: Option<fn(&str) -> String>,
) -> Result<SessionId, Not> {
    let listed = named::session(look, word);
    let one = match &listed {
        Ok(one) => Some(*one),
        Err(Not::Named(_, Code::NotThere)) => None,
        Err(_) => return listed,
    };
    if !is_part_of_id(word) {
        return listed;
    }
    let said = all::stands(look);
    let knows_all = matches!(&said, Ok(said) if said.unknown().is_none());
    let launched = said.and_then(|said| all::launched(look, &said));
    let may_be_another = !knows_all || launched.is_err();
    let launched = launched.unwrap_or_default();
    let part = word.to_ascii_lowercase();
    let mut fits: Vec<SessionId> = (launched.into_iter())
        .filter(|session| {
            let id = session.to_string();
            id.starts_with(&part) || id.ends_with(&part)
        })
        .chain(one)
        .collect();
    fits.sort_unstable();
    fits.dedup();
    if may_be_another
        && fits.len() == 1
        && let Some(refusal) = refusal
    {
        return Err(Not::Named(refusal(word), Code::Words));
    }
    if may_be_another && fits.len() < 2 {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {NOT_ALL}");
    }
    match fits.as_slice() {
        [] => listed,
        [one] => Ok(*one),
        fits => Err(Not::Named(several(word, fits), Code::Words)),
    }
}

/// Whether `word` may be the start or the end of an id and is no whole one, as a name of a session is not.
fn is_part_of_id(word: &str) -> bool {
    let is_of_id = |letter: u8| letter.is_ascii_hexdigit() || letter == b'-';
    (LEAST..ID_LEN).contains(&word.len()) && word.bytes().all(is_of_id)
}

/// How many characters a whole id has.
const ID_LEN: usize = 36;

/// What is said of a word that is a part of an id, where one that has not started may have the same part and nobody
/// can tell.
pub const NOT_ALL: &str = "The daemon does not say all the sessions that it launched, so one that has not started yet may fit the word.";

/// What is said of such a word where `--yes` leaves out the question that would show the session.
pub fn guessed(word: &str) -> String {
    format!(
        "{NOT_ALL} So \"{}\" is not taken with --yes. Name the session by its whole id.",
        printable(word)
    )
}

/// What is said of such a word where it would name the session of a prompt.
pub fn guessed_for_a_prompt(word: &str) -> String {
    format!(
        "{NOT_ALL} So \"{}\" is not taken for a prompt, which cannot be taken back. Name the session by its whole id.",
        printable(word)
    )
}

/// What is said where `word` fits each of `fits`, of which one at least has not started yet.
fn several(word: &str, fits: &[SessionId]) -> String {
    let mut said = format!(
        "\"{}\" fits {} sessions, and none is taken. Name one by its id:",
        printable(word),
        fits.len()
    );
    for one in fits {
        let _ = write!(said, "\n  {one}");
    }
    said
}

/// Says that `session` is just being started, where that is why the daemon did not take the command, and gives the
/// code that the command ends with.
pub(super) fn said_starting(
    call: &mut Call<'_, '_>,
    look: &Look<'_>,
    session: SessionId,
    took: &Result<Accepted, NotTaken>,
) -> Option<Code> {
    if !(took.as_ref().is_err_and(NotTaken::is_not_found) && is_starting(look, session)) {
        return None;
    }
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {}", starting(session));
    Some(Code::Failed)
}

/// Whether the daemon names `session` among those that it launched and that may run, though it knew none of that id as
/// it was sent a command: so it is while a launch looks at the program and the profile.
fn is_starting(look: &Look<'_>, session: SessionId) -> bool {
    let named = all::stands(look).and_then(|said| all::launched(look, &said));
    named.is_ok_and(|named| named.contains(&session))
}

/// What the command says of such a session.
pub fn starting(session: SessionId) -> String {
    format!(
        "The session {session} is just being started, and Hive does not hold it yet, so nothing was sent into it. Type this again in a few seconds."
    )
}

/// A command that the daemon did not take, or did not say that it took.
pub(super) struct NotTaken {
    /// Why, for the person.
    pub fault: Fault,
    /// Whether the daemon may have taken it all the same.
    pub may_stand: bool,
}

impl NotTaken {
    /// Whether the daemon knows no session of the id that the command named.
    pub fn is_not_found(&self) -> bool {
        matches!(&self.fault, Fault::Refused { problem, .. } if problem.error == ErrorCode::NotFound)
    }
}

/// What became of a command to `route`, by the answer to it. `newer` says whether the daemon is of a later revision.
pub(super) fn judged(
    route: &'static str,
    commanded: io::Result<Commanded>,
    newer: bool,
) -> Result<Accepted, NotTaken> {
    let (fault, may_stand) = match commanded {
        Ok(Commanded::Accepted(accepted)) => return Ok(accepted),
        Ok(Commanded::Conflict(problem)) => (refused(409, problem), false),
        Ok(Commanded::Refused(problem)) => (refused(422, problem), false),
        Ok(Commanded::Other(answered)) => {
            let fault = other_of(route, &answered, newer);
            // A problem of the request or of what the daemon serves is said before anything is kept.
            let is_kept_out = matches!(&fault, Fault::Refused { problem, .. }
                if !matches!(problem.error, ErrorCode::Internal | ErrorCode::Other));
            (fault, !is_kept_out)
        }
        Err(error) => (unanswered(&error), true),
    };
    Err(NotTaken { fault, may_stand })
}

/// Says what became of a command to `route`: where the daemon took it, what `done` makes of its answer, or
/// that answer with `--json`, and else the fault. `newer` says whether the daemon is of a later revision.
///
/// Where no answer came, or one that does not say what became of the command, the daemon may have taken it.
/// `may_stand` is said then beside the fault, for a command that does its work twice where it is sent twice.
pub(in crate::cli) fn sent(
    call: &mut Call<'_, '_>,
    route: &'static str,
    commanded: io::Result<Commanded>,
    newer: bool,
    may_stand: Option<&str>,
    done: impl FnOnce(&Accepted) -> String,
) -> Code {
    told(call, judged(route, commanded, newer), may_stand, done)
}

/// Says `took`, what became of a command, as [`sent`] does.
pub(super) fn told(
    call: &mut Call<'_, '_>,
    took: Result<Accepted, NotTaken>,
    may_stand: Option<&str>,
    done: impl FnOnce(&Accepted) -> String,
) -> Code {
    let not = match took {
        Ok(accepted) => {
            let raw = serde_json::to_value(&accepted).unwrap_or_default();
            return call.show(&raw, |_| done(&accepted));
        }
        Err(not) => not,
    };
    let code = call.fault(&not.fault);
    if let Some(may_stand) = may_stand.filter(|_| not.may_stand) {
        let command = call.command();
        let _ = writeln!(call.errors, "{command}: {may_stand}");
    }
    code
}

/// Asks `question` on the standard error, and reads the answer: `true` for `y` or `yes`.
pub(in crate::cli) fn confirmed(call: &mut Call<'_, '_>, question: &str) -> bool {
    let _ = write!(call.errors, "{question}");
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
pub(in crate::cli) fn refused(status: u16, problem: Problem) -> Fault {
    Fault::Refused { status, problem }
}

/// The fault of an answer that is neither taken, a conflict nor a refusal: its problem where its
/// body reads as one, as `404 not_found` or `501 not_built`, else an answer that does not read,
/// which ends with the code of another version where the daemon is of a later revision (`newer`).
pub(in crate::cli) fn other_of(route: &'static str, answered: &Answered, newer: bool) -> Fault {
    match serde_json::from_slice::<Problem>(&answered.body) {
        Ok(problem) if answered.status != 202 => refused(answered.status, problem),
        _ => Fault::Unread { route, newer },
    }
}

/// The fault of a command that got no answer, in the words of a look.
pub(in crate::cli) fn unanswered(error: &io::Error) -> Fault {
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
