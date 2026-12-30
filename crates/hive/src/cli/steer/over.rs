//! `hive steer over [<session>]`: the person says that a session is over of which Hive knows no process
//! (`daemon/hub/over.rs`).
//!
//! Such a session counts as one that runs until Hive presumes its end, and meanwhile steer is not turned on, and every
//! launch is refused, since the request may come from it. One whose last sign of life lies before the start of the machine
//! holds up steer alone. Without a session among its words the command lists those
//! of which the word is taken, and says nothing to the daemon. With one it goes in this order, and each step that fails
//! ends the command before the next, with nothing said:
//!
//! 1. A terminal has to show the question and give the answer. No word of the command stands for the yes, so a script
//!    and a pipe say nothing.
//! 2. The daemon of the home lists the sessions of which it takes the word. The words name one of them, as for every
//!    command ([`named::session`]).
//! 3. The person is asked, on the standard error, with the project and the folder of the session, since when it is
//!    silent, what comes of the word, and what comes of a wrong one: nothing is stopped by it, so a session that still runs
//!    works beside the next one in the same folder. The folder and the project may be words of the session, so what a
//!    terminal would obey in them is shown and not sent.
//! 4. The daemon is asked once more. A question may wait for hours, and a session that gave a sign of life meanwhile is
//!    not the one of the question any more.
//! 5. The word goes to the daemon. It asks the system who sent it and refuses that of a session, whatever this command
//!    says. That refusal, and no question here, is what keeps a session out.
//!
//! The command line reads no clock: the time is that of the daemon's answer.

use std::fmt::Write as _;
use std::io::{self, IsTerminal as _};

use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::views::{ProjectPage, ProjectView};
use hive_core::id::SessionId;
use hive_tui::page::zone::Zone;

use super::session::{confirmed, other_of, unanswered};
use crate::cli::client::{Answered, Api, Client, WAIT};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look, named};
use crate::cli::out::figure;
use crate::cli::out::text::printable;
use crate::cli::words::Call;
use crate::daemon::hub::over::{Ends, Over, Silent, Silents};
use crate::daemon::paths::OVER;

/// The name of the path in what is said of an answer.
const ROUTE: &str = "daemon.over";

/// What the command says where there is no such session.
pub const NONE: &str = "There is no session that you can say it of: of each one that counts as running Hive knows a process, or Hive launched it, or its last hooks wait for a folder that gives no answer.\n";

/// What it says behind the list.
pub const LISTED: &str = "Hive knows no process of these. As long as one of them counts as running, steer is not turned on, and a launch is refused for each that gave a sign of life since this machine started. Where you know that one is over, say so in a terminal with hive steer over <session>.\n";

/// What it says of the list, and in the question, while the daemon still learns which sessions run ([`Silents::learns`]).
pub const LEARNS: &str = "Hive started a short time ago and still learns which sessions run: as a rule it knows within two minutes, and may know a process of such a session then.";

/// What it says where no terminal is there to ask on.
pub const NO_TERMINAL: &str = "Nothing was said of the session: that takes your yes, and no terminal is here to ask on. Run it in a terminal of your own. No word of the command stands for the yes.";

/// What it says where the person did not answer yes.
pub const NOT_SAID: &str = "Nothing was said of the session: no line said yes.";

/// What it says where the daemon does not know the path.
pub const OLDER_BUILD: &str = "The daemon that runs is of an older build of Hive, to which nobody can say that a session is over. hive daemon restart starts this one.";

/// What it says where the word was sent and nobody knows whether the daemon took it.
pub const MAY_STAND: &str = "Nobody knows whether the daemon took the word. Where it did, hive steer over lists the session no more.";

/// The daemon of the home, as this command asks it.
pub trait Says: Api {
    /// `POST /daemon/over` with `body`.
    fn say(&self, body: &[u8]) -> io::Result<Answered>;
}

impl Says for Client {
    fn say(&self, body: &[u8]) -> io::Result<Answered> {
        self.ask("POST", OVER, body, WAIT)
    }
}

/// Runs the command with the words of `call`, against the daemon of its home.
pub fn run(call: &mut Call<'_, '_>) -> Code {
    let is_terminal = io::stdin().is_terminal() && io::stderr().is_terminal();
    match look::started(call.home) {
        Ok(client) => over(call, &client, is_terminal),
        Err(fault) => call.fault(&fault),
    }
}

/// Runs it against `daemon`. `is_terminal` says whether a terminal shows the question and gives the answer.
pub fn over(call: &mut Call<'_, '_>, daemon: &dyn Says, is_terminal: bool) -> Code {
    let word = call.parsed.one("<session>").map(str::to_owned);
    if word.is_some() && !is_terminal {
        return said(call, NO_TERMINAL, Code::Failed);
    }
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, &newer, Code::Done);
    }
    let (raw, silents) = match silents(&look) {
        Ok(silents) => silents,
        Err(fault) => return not_listed(call, &fault),
    };
    let names = Names::of(&look);
    let Some(word) = word else {
        return call.show(&raw, |_| listed(&silents, &names));
    };
    let session = match named::session(&look, &word) {
        Ok(session) => session,
        Err(not) => return not.said(call),
    };
    let Some(one) = silents.sessions.iter().find(|one| one.session == session) else {
        return said(call, &not_silent(session), Code::Failed);
    };
    if !confirmed(call, &question(one, &silents, &names)) {
        return said(call, NOT_SAID, Code::Failed);
    }
    match self::silents(&look) {
        Ok((_, now)) if now.sessions.contains(one) => {}
        Ok(_) => return said(call, &gave_a_sign(session), Code::Failed),
        Err(fault) => return not_listed(call, &fault),
    }
    let body = serde_json::to_vec(&Over { session }).unwrap_or_default();
    let answered = match daemon.say(&body) {
        Ok(answered) => answered,
        Err(error) => {
            let code = call.fault(&unanswered(&error));
            return said(call, MAY_STAND, code);
        }
    };
    if answered.status == 200
        && let Ok(ends) = serde_json::from_slice::<Ends>(&answered.body)
    {
        let raw = serde_json::to_value(ends).unwrap_or_default();
        return call.show(&raw, |_| is_over(ends));
    }
    let is_kept_out = serde_json::from_slice::<Problem>(&answered.body)
        .is_ok_and(|problem| !matches!(problem.error, ErrorCode::Internal | ErrorCode::Other));
    let code = call.fault(&other_of(ROUTE, &answered, look.is_newer()));
    if is_kept_out {
        return code;
    }
    said(call, MAY_STAND, code)
}

/// The sessions of which the daemon takes the word, and its answer as it came.
fn silents(look: &Look<'_>) -> Result<(serde_json::Value, Silents), Fault> {
    let raw = look.ask(ROUTE, OVER)?;
    let silents = serde_json::from_value(raw.clone()).map_err(|_| Fault::Unread {
        route: ROUTE,
        newer: look.is_newer(),
    })?;
    Ok((raw, silents))
}

/// Says why the daemon lists no session.
fn not_listed(call: &mut Call<'_, '_>, fault: &Fault) -> Code {
    match fault {
        Fault::Refused { problem, .. } if problem.error == ErrorCode::NotFound => {
            said(call, OLDER_BUILD, Code::Version)
        }
        fault => call.fault(fault),
    }
}

/// Says `words` on the standard error, and gives `code`.
fn said(call: &mut Call<'_, '_>, words: &str, code: Code) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {words}");
    code
}

/// How the words name what the daemon names by an id.
struct Names {
    projects: Vec<ProjectView>,
    zone: Zone,
}

impl Names {
    /// The projects of the daemon, and none where it does not say them: a name that lacks holds up no word.
    fn of(look: &Look<'_>) -> Self {
        let projects = look.get::<ProjectPage>("projects.list", "/v1/projects", &[]);
        Self {
            projects: projects.map(|page| page.typed.items).unwrap_or_default(),
            zone: Zone::or_utc(&look.installation.typed.zone),
        }
    }

    /// The path of the project of `one` in the tree, or its id.
    fn project(&self, one: &Silent) -> String {
        let named = (self.projects.iter()).find(|view| view.project.id == one.project);
        named.map_or_else(
            || one.project.to_string(),
            |view| printable(&view.path).into_owned(),
        )
    }
}

/// The folder of `one`.
fn folder(one: &Silent) -> String {
    (one.folder.as_deref()).map_or_else(
        || "a folder that is not known".to_owned(),
        |folder| printable(folder).into_owned(),
    )
}

/// The list of the sessions of which the word is taken: each with how long it is silent and its project, and its folder whole
/// on a line of its own, by which the person knows it.
fn listed(silents: &Silents, names: &Names) -> String {
    if silents.sessions.is_empty() {
        return NONE.to_owned();
    }
    let mut words = String::new();
    for one in &silents.sessions {
        let _ = writeln!(
            words,
            "{}  silent for {}  {}\n  {}",
            named::shown(one.session),
            figure::since(one.last, silents.now),
            names.project(one),
            folder(one),
        );
    }
    words = words + "\n" + LISTED;
    if silents.learns {
        words = words + LEARNS + "\n";
    }
    words
}

/// The question about `one` of `silents`.
fn question(one: &Silent, silents: &Silents, names: &Names) -> String {
    let id = named::shown(one.session);
    let learns = if silents.learns {
        format!(" {LEARNS}")
    } else {
        String::new()
    };
    format!(
        "The session {id} of the project {}, in {}, gave its last sign of life on {} ({}), {} ago. Hive knows no process of it, so it cannot tell whether the session runs.{learns}\nBy your word no launch waits for this session any more, and what it asked in the inbox goes with it. The word stops nothing. A session that still runs goes on, and works beside the next one in the same folder. Say it only where you know that this one is over.\nIs the session {id} over? Type yes to say so: ",
        names.project(one),
        folder(one),
        names.zone.head(one.last),
        names.zone.name(),
        figure::since(one.last, silents.now),
    )
}

/// What the command says once the daemon took the word.
fn is_over(ends: Ends) -> String {
    format!(
        "The session {} is over by your word, which is recorded as the event {}. No launch is refused for it any more, and what it asked in the inbox is gone. Where it runs all the same, its next event brings it back into hive sessions, and a launch is refused for it again.\n",
        ends.session, ends.event
    )
}

/// What it says of a session of which the word is not taken.
fn not_silent(session: SessionId) -> String {
    format!(
        "Nothing was said of the session {session}: it ended, or Hive launched it, or Hive knows a process of it, or its last hooks wait for a folder that gives no answer. One that Hive launched is ended by hive steer stop, and where it was taken up again by hand since, by its end there. Where that one is open nowhere any more, take it up once more and end it. hive sessions says how it stands, and hive steer over alone lists the sessions of which you can say it."
    )
}

/// What it says of one that did something, or that Hive knows more of, since the question was asked.
fn gave_a_sign(session: SessionId) -> String {
    format!(
        "Nothing was said of the session {session}: Hive heard of it while the question waited. hive steer over alone lists the sessions of which you can say it now."
    )
}
