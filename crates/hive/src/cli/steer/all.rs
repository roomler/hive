//! `hive steer stop --all`: stops every session that Hive launched and that may run.
//!
//! 1. The daemon says which these are, and whether steer is on, by the same answer that `hive steer off` reads
//!    ([`Said`]). One that is just being launched is among them, and one that a person took up by hand since is not.
//! 2. With steer off the daemon takes no stop, so the command says that first and once, with what to do, and sends
//!    nothing.
//! 3. The command names each session with its state and its project, and asks once, for all of them. Where the
//!    daemon does not say the two of one, that holds up nothing. `--yes` gives the answer, and nothing is read for
//!    a list then: the stops go out first. Without it a terminal has to show the question and give the answer, so
//!    a pipe stops nothing.
//! 4. It sends the stop of each, the command of `hive steer stop`, and says for each what came of it. One that the
//!    daemon did not take holds up no other.
//! 5. It asks the daemon for the list again and again, as long as it waits for one of these:
//!    - a session whose stop is recorded, until the daemon holds it no more, for [`ENDS_WITHIN`] looks: what runs of
//!      it has ended then. Where the daemon does not know what it holds ([`Said::unknown`]), nothing is said to
//!      have ended;
//!    - a session that the daemon named and does not know as it is told to stop it (`404`), as while a launch
//!      looks at the program and the profile. Its stop is sent again, for [`STARTS_WITHIN`] looks. One that left the
//!      list runs no more by Hive, and that is no failure.
//! 6. A session that came since the first look was not in the question, so it is named and not stopped.
//!
//! The command ends with 0 where each session has ended or left the list and none came since, and else with 1, also
//! where there is none to name and the daemon does not know what it holds. It reads no clock: it counts its pauses of
//! [`PAUSE_MS`].

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::IsTerminal as _;
use std::time::Duration;

use hive_api::contract::views::{ProjectPage, SessionPage, SessionView};
use hive_core::id::SessionId;

use super::session::{Action, Daemon, confirmed, judged};
use super::switch::Said;
use crate::cli::client::Client;
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look, named};
use crate::cli::out::text::printable;
use crate::cli::sessions::state;
use crate::cli::words::Call;
use crate::daemon::paths::STEER;
use crate::daemon::sources::pause;

/// The pause between two looks at the list of the daemon.
pub const PAUSE_MS: u64 = 500;

/// How many pauses a session has to end after its stop was recorded: half a minute.
pub const ENDS_WITHIN: usize = 60;

/// How many pauses a session has until the daemon knows it: a minute.
pub const STARTS_WITHIN: usize = 120;

/// What the command says where there is nothing to stop.
pub const NONE: &str = "Hive holds no session that it launched, and none is being launched. There is nothing to stop.\n";

/// What it says where the person did not answer yes.
pub const KEPT: &str =
    "No session was stopped: no line said yes. --yes stops them all without asking.";

/// What it says where nobody can be asked.
pub const NOT_ASKED: &str =
    "No session was stopped: no terminal is here to ask on. --yes stops them all without asking.";

/// What it says behind the list where steer is off.
pub const STEER_IS_OFF: &str = "No session was stopped: steer is off, so nothing goes through Hive into a session, no stop either. Turn it on with hive steer on, and run this again. Or end them by hand: the harness of each is a process of this node with --session-id among its words.";

/// What it says where the list does not read after the stops went out.
pub const NOT_KNOWN: &str = "So it is not known which of the sessions ended, and whether one was launched meanwhile. Run the command again.";

/// Runs the command with the words of `call`, against the daemon of its home.
pub fn run(call: &mut Call<'_, '_>) -> Code {
    let is_terminal = std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
    match Client::find(call.home) {
        Ok(client) => stop(call, &client, is_terminal, &pause),
        Err(error) => call.fault(&look::found(call.home, &error)),
    }
}

/// Runs it against `daemon`. `is_terminal` says whether a terminal shows the question and gives the answer, and
/// `pause` waits between two looks.
pub fn stop(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    is_terminal: bool,
    pause: &dyn Fn(Duration),
) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        say(call, &newer);
    }
    let first = stands(&look).and_then(|said| Ok((launched(&look, &said)?, said)));
    let (sessions, first) = match first {
        Ok(first) => first,
        Err(fault) => return call.fault(&fault),
    };
    if sessions.is_empty() {
        if let Some(unknown) = first.unknown() {
            say(call, unknown);
            return Code::Failed;
        }
        return call.show(&serde_json::Value::Null, |_| NONE.to_owned());
    }
    if !first.holds {
        lists(call, &look, &first, &sessions);
        say(call, STEER_IS_OFF);
        return Code::Failed;
    }
    if !call.parsed.flag("--yes") {
        lists(call, &look, &first, &sessions);
        if !is_terminal {
            say(call, NOT_ASKED);
            return Code::Failed;
        }
        if !confirmed(call, &question(sessions.len())) {
            say(call, KEPT);
            return Code::Failed;
        }
    }
    let mut stops = Stops {
        daemon,
        is_newer: look.is_newer(),
        code: Code::Done,
        ending: Vec::new(),
        looks: BTreeMap::new(),
        starting: Vec::new(),
    };
    for &session in &sessions {
        stops.send(call, session);
    }
    let mut looks = 0;
    let now = loop {
        let now = match stands(&look).and_then(|said| Ok((launched(&look, &said)?, said))) {
            Ok((now, said)) => match said.unknown() {
                None => now,
                // One that is not named may run all the same, so nothing is said to have ended.
                Some(unknown) => {
                    say(call, unknown);
                    say(call, NOT_KNOWN);
                    return Code::Failed;
                }
            },
            Err(fault) => {
                call.fault(&fault);
                say(call, NOT_KNOWN);
                return Code::Failed;
            }
        };
        stops.left(call, &now);
        if stops.is_over(looks) {
            break now;
        }
        pause(Duration::from_millis(PAUSE_MS));
        looks += 1;
        stops.waited();
        for session in std::mem::take(&mut stops.starting) {
            stops.send(call, session);
        }
    };
    let code = stops.give_up(call);
    let new: Vec<SessionId> = (now.into_iter())
        .filter(|one| !sessions.contains(one))
        .collect();
    if new.is_empty() {
        return code;
    }
    let words = format!(
        "Hive launched more sessions meanwhile, which were not stopped: {}. Run the command again.",
        listed(&new)
    );
    say(call, &words);
    Code::Failed
}

/// The stops of a run of the command.
struct Stops<'a> {
    daemon: &'a dyn Daemon,
    /// Whether the daemon is of a later revision.
    is_newer: bool,
    /// What the command ends with, as far as it is known.
    code: Code,
    /// The sessions whose stop is recorded, and that the daemon held at the last look.
    ending: Vec<SessionId>,
    /// How often the daemon was asked since the stop of each of these was recorded.
    looks: BTreeMap<SessionId, usize>,
    /// Those that the daemon named, and did not know as it was told to stop them.
    starting: Vec<SessionId>,
}

impl Stops<'_> {
    /// Sends the stop of `session`, and says it where the daemon took it or refused it.
    fn send(&mut self, call: &mut Call<'_, '_>, session: SessionId) {
        let commanded = self.daemon.command(&Action::Stop.target(session), b"");
        match judged(Action::Stop.route(), commanded, self.is_newer) {
            Ok(accepted) => {
                self.ending.push(session);
                self.looks.insert(session, 0);
                let words = format!(
                    "The stop of the session {session} is recorded as the event {}.\n",
                    accepted.event
                );
                self.shows(call, words);
            }
            Err(not) if not.is_not_found() => self.starting.push(session),
            Err(not) => {
                call.fault(&not.fault);
                say(call, &not_stopped(session));
                self.code = Code::Failed;
            }
        }
    }

    /// Counts a pause after which the daemon is asked again.
    fn waited(&mut self) {
        self.looks.values_mut().for_each(|looks| *looks += 1);
    }

    /// Says each session that waits and that is not among `now`, the list of the daemon, and waits for it no more.
    fn left(&mut self, call: &mut Call<'_, '_>, now: &[SessionId]) {
        let gone = |waits: &mut Vec<SessionId>| -> Vec<SessionId> {
            let (stay, gone) = (waits.iter()).partition(|one| now.contains(one));
            *waits = stay;
            gone
        };
        for session in gone(&mut self.ending) {
            self.shows(call, format!("The session {session} has ended.\n"));
        }
        for session in gone(&mut self.starting) {
            self.shows(call, not_run(session));
        }
    }

    /// Whether nothing is waited for any more after so many pauses: each session has its own half minute, from its
    /// stop on.
    fn is_over(&self, looks: usize) -> bool {
        let is_late = |session| (self.looks.get(session)).is_none_or(|looks| *looks >= ENDS_WITHIN);
        self.ending.iter().all(is_late) && (self.starting.is_empty() || looks >= STARTS_WITHIN)
    }

    /// Says what still waits, and gives the code of the command.
    fn give_up(self, call: &mut Call<'_, '_>) -> Code {
        if !self.ending.is_empty() {
            say(call, &still_ending(&self.ending));
        }
        for session in &self.starting {
            say(call, &not_known(*session));
        }
        if self.ending.is_empty() && self.starting.is_empty() {
            self.code
        } else {
            Code::Failed
        }
    }

    /// Prints `words`. What went out of the command stands whatever became of its output, which changes the code alone.
    fn shows(&mut self, call: &mut Call<'_, '_>, words: String) {
        let shown = call.show(&serde_json::Value::Null, |_| words);
        if shown != Code::Done {
            self.code = shown;
        }
    }
}

/// How steer stands, as the daemon says.
///
/// # Errors
///
/// The fault of a look, where the daemon does not say it.
pub fn stands(look: &Look<'_>) -> Result<Said, Fault> {
    let route = "daemon.steer";
    serde_json::from_value(look.ask(route, STEER)?).map_err(|_| Fault::Unread {
        route,
        newer: look.is_newer(),
    })
}

/// The sessions that Hive launched and that may run, by `said`, the answer of the daemon.
///
/// # Errors
///
/// Where an id of them does not read.
pub fn launched(look: &Look<'_>, said: &Said) -> Result<Vec<SessionId>, Fault> {
    let ids = said.launched.iter().map(|one| one.parse());
    ids.collect::<Result<_, _>>().map_err(|_| Fault::Unread {
        route: "daemon.steer",
        newer: look.is_newer(),
    })
}

/// The question about so many sessions, behind their list.
pub fn question(count: usize) -> String {
    let which = match count {
        1 => "this session".to_owned(),
        count => format!("these {count} sessions"),
    };
    format!("Stop {which}? A stop cannot be undone. Type yes to stop: ")
}

/// What the command says of a session whose stop the daemon did not take, or did not say that it took.
pub fn not_stopped(session: SessionId) -> String {
    format!("So nothing says that the session {session} stops.")
}

/// What it says of one that the daemon did not know, and names no more: it ended, or a person took it up by hand.
pub fn not_run(session: SessionId) -> String {
    format!("The session {session} is not run by Hive any more.\n")
}

/// What it says of one that the daemon went on naming, and did not come to know.
pub fn not_known(session: SessionId) -> String {
    format!(
        "The session {session} was not stopped: Hive launched it and did not come to hold it within a minute, so no stop reaches it. The daemon's log says why. Run the command again."
    )
}

/// What it says of those whose stop is recorded, and that the daemon still holds.
pub fn still_ending(sessions: &[SessionId]) -> String {
    format!(
        "These did not end within half a minute after their stop, and may still run: {}. Hive goes on ending them, and the daemon's log says what holds it up. Run the command again to see whether they ended.",
        listed(sessions)
    )
}

/// The ids of `sessions`, one behind the other.
fn listed(sessions: &[SessionId]) -> String {
    let ids: Vec<String> = sessions.iter().map(ToString::to_string).collect();
    ids.join(", ")
}

/// Says `words` on the standard error.
fn say(call: &mut Call<'_, '_>, words: &str) {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {words}");
}

/// Shows `sessions`, and says behind them where the daemon does not know whether these are all, by `said`.
fn lists(call: &mut Call<'_, '_>, look: &Look<'_>, said: &Said, sessions: &[SessionId]) {
    let _ = write!(call.errors, "{}", lines(look, sessions));
    if let Some(unknown) = said.unknown() {
        say(call, unknown);
    }
}

/// A line for each of `sessions`: its id, as `hive sessions` shows it, its state and its project. What the daemon does not say of
/// one is said to be unknown, since a list that lacks a name is to hold up no stop.
fn lines(look: &Look<'_>, sessions: &[SessionId]) -> String {
    let projects = look.get::<ProjectPage>("projects.list", "/v1/projects", &[]);
    let projects = projects.map_or_else(|_| Vec::new(), |page| page.typed.items);
    let views = views(look, sessions);
    let mut words = String::from("Hive launched these sessions, and they may run:\n");
    for session in sessions {
        let view = views.iter().find(|view| view.session.id == *session);
        let project = view.and_then(|view| {
            let mut projects = projects.iter();
            projects.find(|one| one.project.id == view.project)
        });
        let _ = writeln!(
            words,
            "  {}  {}  {}",
            // The end of an id names no session that the views do not hold yet for `hive why` or `hive transcript`, so
            // such a one has its whole id.
            view.map_or_else(|| session.to_string(), |_| named::shown(*session)),
            view.map_or("starting, or in a state that is not known", state),
            project.map_or("in a project that is not known".into(), |one| printable(
                &one.path
            )),
        );
    }
    words
}

/// What the daemon says of `sessions`, as far as it does.
fn views(look: &Look<'_>, sessions: &[SessionId]) -> Vec<SessionView> {
    let mut known = Vec::new();
    let mut next: Option<String> = None;
    while known.len() < sessions.len() {
        let mut params = vec![("limit", "200".to_owned())];
        params.extend(next.take().map(|next| ("next", next)));
        let Ok(page) = look.get::<SessionPage>("sessions.list", "/v1/sessions", &params) else {
            break;
        };
        let of_it = page.typed.items.into_iter();
        known.extend(of_it.filter(|view| sessions.contains(&view.session.id)));
        match page.typed.next {
            Some(token) => next = Some(token.as_str().to_owned()),
            None => break,
        }
    }
    known
}
