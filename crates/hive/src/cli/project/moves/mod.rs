//! `hive project moves`: the projects that have not the place that they had, and the word of the person that
//! it is right (`docs/concepts/router.md`, A project that moved or is gone).
//!
//! ```text
//! $ hive project moves --confirm
//! Project 1
//! | clients/shop
//! IT MOVED. Its work waits until you say that this is right.
//! It stood below:
//! | clients
//! Its work was held there by the pin
//! | reviews
//! which gives the tier max.
//! Now it stands at:
//! | shop
//! below no other project.
//! ...
//! Type 4827 to confirm all of this, or press Enter to leave it:
//! ```
//!
//! `hive project moves` alone shows them on the standard output and sends nothing, `GET /v1/project-moves`.
//! With `--json` it prints the answer as the daemon gave it.
//!
//! `--confirm` shows on the standard error what is confirmed, asks once more, and sends a confirmation for
//! each project, `POST /v1/project-moves`. What it says of a project is what the files say: `moved` where
//! they give it another place, and `gone` where none declares it. One whose files do not agree cannot be
//! confirmed, and is said to be one. Where the project keeps its place and a checkout of it names another project now,
//! the words are of that checkout: a yes lets it go to the other project, and this one stays where it is.
//!
//! It asks as `hive steer rules --confirm` does (`crate::cli::steer::rules`): what is sent is what is shown,
//! by the hash of each entry, which the command makes itself of what it read. Nothing is sent without a
//! terminal, and the question asks for four digits that are drawn for it. The projects are read to their end,
//! screen by screen.
//!
//! `--confirm --shown <hash>` with the project named is the way of a script, which is not asked. The hash is
//! that of the whole entry, so a script confirms what it was written for and nothing else. The list prints
//! the whole command at each project.
//!
//! Neither the digits nor the hash keeps a session out: the daemon does, which takes the word of the person
//! alone and refuses one from the processes of a session with `422 command_refused`.
//!
//! The words of the files stand behind `| `, as in `hive answer` ([`show`](crate::cli::answer::show)), so
//! none of them looks like a line of Hive's.

mod page;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use hive_api::contract::error::ErrorCode;
use hive_api::contract::project_moves::{ConfirmMove, MoveAccepted, MovePage, ProjectMove};
use hive_api::contract::project_moves::{Now, SaidOfMove};
use hive_core::clock::Entropy;
use hive_tui::actions::rules::Line;
use serde_json::Value;

use crate::cli::answer::show::{Fit, Rows};
use crate::cli::answer::terminal::{Own, Size, Terminal};
use crate::cli::client::{Client, Commanded, NoPort, NotTheDaemon, NothingListens, Silent};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look};
use crate::cli::steer::rules::ask::{Asking, LEAST, Not};
use crate::cli::steer::rules::{digits_of, laid_out};
use crate::cli::steer::session::Daemon;
use crate::cli::words::Call;
use crate::daemon::home;
use crate::daemon::sources::SystemEntropy;

/// The path of both routes.
const MOVES: &str = "/v1/project-moves";

/// What the command says of a daemon that does not serve the routes.
pub const NOT_YET: &str = "This daemon takes no word of yours on projects: its setting steer is off, or it is older than this command.";

/// What the command says where no project waits.
pub const NONE: &str = "No project waits: each has the place that it had.";

/// What the command says after the refusal of a confirmation.
pub const REFUSED: &str = "Only you say that a project moved or is gone, so a command that a session of an agent runs, or that Hive cannot tell from one, is always refused: run it in a terminal of your own.";

/// What the command says where a confirmation came too late.
pub const CHANGED: &str = "The files or the pins changed since they were read: run the command again, and read what stands there now.";

/// What the command says where it does not know what became of a confirmation.
pub const MAY_STAND: &str =
    "The confirmation may be kept all the same: hive project moves shows what waits still.";

/// Where the command runs.
pub struct Here<'a> {
    /// The terminal of the person.
    pub terminal: &'a dyn Terminal,
    /// From where the digits of the question are drawn.
    pub entropy: &'a dyn Entropy,
    /// The home that the person has where nothing names another.
    pub default_home: Option<PathBuf>,
}

/// `hive project moves` with the words of `call`, against the daemon of its home.
pub fn run(call: &mut Call<'_, '_>) -> Code {
    let here = Here {
        terminal: &Own,
        entropy: &SystemEntropy,
        default_home: home::home(None, std::env::home_dir()),
    };
    match Client::find(call.home) {
        Ok(client) => act(call, &client, &here),
        Err(error) => call.fault(&look::found(call.home, &error)),
    }
}

/// Says `sentence` on the standard error and ends with `code`.
fn said(call: &mut Call<'_, '_>, code: Code, sentence: &str) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {sentence}");
    code
}

/// `sentence` after the words that nothing was confirmed.
fn nothing(call: &mut Call<'_, '_>, sentence: &str) -> Code {
    said(
        call,
        Code::Failed,
        &format!("Nothing was confirmed: {sentence}"),
    )
}

/// The words of the command that name what is confirmed.
struct Named<'a> {
    project: Option<&'a str>,
    shown: Option<&'a str>,
}

/// What `call` names, or why its words do not go together.
fn named<'a>(call: &'a Call<'_, '_>) -> Result<Named<'a>, &'static str> {
    let named = Named {
        project: call.parsed.one("<project>"),
        shown: call.parsed.one("--shown"),
    };
    if named.shown.is_some() && !call.parsed.flag("--confirm") {
        return Err("--shown goes with --confirm: it names what is confirmed without asking.");
    }
    if named.shown.is_some() && named.project.is_none() {
        return Err(
            "--shown names what one project was shown as: name the project as well, as hive project moves prints the command.",
        );
    }
    Ok(named)
}

/// Whether `fault` is the answer of a daemon that does not serve the routes.
fn not_yet(fault: &Fault) -> bool {
    matches!(fault, Fault::Refused { problem, .. }
        if matches!(problem.error, ErrorCode::NotBuilt | ErrorCode::NotFound))
}

/// What the person says of a project by confirming what its files say, or `None` where there is nothing to
/// confirm.
fn word(now: &Now) -> Option<SaidOfMove> {
    match now {
        Now::Moved { .. } => Some(SaidOfMove::Moved),
        Now::Gone => Some(SaidOfMove::Gone),
        Now::Open | Now::Other => None,
    }
}

/// The confirmation of `entry` as it was read, or `None` where there is nothing to confirm or where the
/// daemon's hash is not that of what this build read, as where a later revision says more.
fn confirmation(entry: &ProjectMove) -> Option<ConfirmMove> {
    let said = word(&entry.now).filter(|_| entry.reference() == entry.shown)?;
    Some(ConfirmMove {
        project: entry.project,
        shown: entry.shown.clone(),
        said,
    })
}

/// Shows the projects that wait, and confirms them where the words of `call` say so, in the order of the
/// module.
pub fn act(call: &mut Call<'_, '_>, daemon: &dyn Daemon, here: &Here<'_>) -> Code {
    let (wanted, script) = match named(call) {
        Ok(named) => (
            named.project.map(str::to_owned),
            named.shown.map(str::to_owned),
        ),
        Err(sentence) => return said(call, Code::Words, sentence),
    };
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, Code::Done, &newer);
    }
    let read = match look.get::<MovePage>("project-moves.list", MOVES, &[]) {
        Ok(read) => read,
        Err(fault) if not_yet(&fault) => return said(call, Code::Version, NOT_YET),
        Err(fault) => return call.fault(&fault),
    };
    let mut items = read.typed.items;
    if let Some(wanted) = &wanted {
        items.retain(|entry| {
            entry.kept.path == *wanted || entry.project.to_string() == wanted.to_lowercase()
        });
        if items.is_empty() {
            return said(
                call,
                Code::NotThere,
                "No project that waits had this path or has this id: hive project moves shows those that wait.",
            );
        }
    }
    let size = here.terminal.size();
    let fit = Fit::of(Rows::All, size.map(|size| size.columns));
    if !call.parsed.flag("--confirm") {
        let mut lines = page::of(&items, true);
        if items.is_empty() {
            lines.push(Line::Says(NONE.to_owned()));
        }
        lines.extend(of_home(call, here));
        return call.show(&read.raw, |_| laid_out(&lines, fit));
    }
    if items.is_empty() {
        return said(call, Code::Done, NONE);
    }
    let mut lines = page::of(&items, false);
    lines.extend(of_home(call, here));
    let text = laid_out(&lines, fit);
    let commands: Vec<ConfirmMove> = items.iter().filter_map(confirmation).collect();
    let asked = match script {
        Some(shown) => by_script(call, &text, &commands, &shown),
        None if commands.is_empty() => {
            tell(call, &text);
            nothing(call, page::NOTHING_TO_CONFIRM)
        }
        None => {
            let left = items.len() - commands.len();
            match asks(call, here, size, &text, left, fit) {
                Ok(()) => Code::Done,
                Err(sentence) => nothing(call, sentence),
            }
        }
    };
    if asked != Code::Done {
        return asked;
    }
    send(call, daemon, &look, &items, &commands)
}

/// The lines that name the home where it is not the person's default one.
fn of_home(call: &Call<'_, '_>, here: &Here<'_>) -> Vec<Line> {
    if here.default_home.as_deref() == Some(call.home) {
        return Vec::new();
    }
    vec![
        Line::Says("This is the Hive of another home than your default one:".to_owned()),
        page::words(&call.home.to_string_lossy()),
    ]
}

/// Writes `text` on the standard error, and whether it was written.
fn tell(call: &mut Call<'_, '_>, text: &str) -> bool {
    write!(call.errors, "{text}")
        .and_then(|()| call.errors.flush())
        .is_ok()
}

/// Whether a script that names `shown` confirms the one project of `commands`, which `text` shows.
fn by_script(call: &mut Call<'_, '_>, text: &str, commands: &[ConfirmMove], shown: &str) -> Code {
    if !tell(call, text) {
        return nothing(call, not_asked(Not::Shown));
    }
    match commands {
        [command] if command.shown.as_str() == shown => Code::Done,
        [command] => nothing(
            call,
            &format!(
                "the project shown above has another hash, {}.",
                command.shown.as_str()
            ),
        ),
        [] => nothing(call, page::NOTHING_TO_CONFIRM),
        _ => nothing(
            call,
            "more than one project had this path: name the one that you mean by its id.",
        ),
    }
}

/// Asks the person for `text`, which holds `left` projects that are not confirmed with it.
fn asks(
    call: &mut Call<'_, '_>,
    here: &Here<'_>,
    size: Option<Size>,
    text: &str,
    left: usize,
    fit: Fit,
) -> Result<(), &'static str> {
    if !(here.terminal.answers() && here.terminal.shows()) {
        return Err(
            "it is asked for once more, and no terminal is here to ask on. Run it in a terminal of your own, or run the whole command that hive project moves prints at the project.",
        );
    }
    let screen = size
        .filter(|size| size.columns >= LEAST.columns && size.rows >= LEAST.rows)
        .ok_or("this terminal does not say how large it is, or is too small to show the projects. Run it in a larger one.")?;
    let drawn =
        (here.entropy.draw()).map_err(|_| "the system gives no random digits for the question.")?;
    let beside = laid_out(&page::beside(left), fit);
    let mut asking = Asking {
        errors: &mut *call.errors,
        input: &mut *call.input,
        terminal: here.terminal,
    };
    (asking.confirms(text, &beside, &digits_of(drawn), screen.columns)).map_err(not_asked)
}

/// Why the question was not answered, after the words that nothing was confirmed.
fn not_asked(not: Not) -> &'static str {
    match not {
        Not::Shown => "the projects could not be shown.",
        Not::Dropped => {
            "this terminal does not drop what was typed before the question. Run the command in a console window, or in a terminal of your own."
        }
        Not::ReadOn => "the projects were not read to their end.",
        Not::Digits => "the digits of the question were not typed.",
        Not::Size => {
            "the terminal changed its size while the projects were read. Run the command again."
        }
    }
}

/// The fault of a command that got no answer.
fn unanswered(error: &std::io::Error) -> Fault {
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
            home: PathBuf::new(),
        };
    }
    Fault::Io(std::io::Error::new(error.kind(), error.to_string()))
}

/// Sends `commands` one after the other until one is not taken, and says what became of them, by the `items` that were
/// shown.
fn send(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    look: &Look<'_>,
    items: &[ProjectMove],
    commands: &[ConfirmMove],
) -> Code {
    let mut taken: Vec<Value> = Vec::new();
    let mut lines = Vec::new();
    let mut failed = None;
    for command in commands {
        let Ok(body) = serde_json::to_vec(command) else {
            failed = Some((None, "The command does not write."));
            break;
        };
        match answer_to(daemon.command(MOVES, &body), look) {
            Ok(accepted) => {
                let shown = items.iter().find(|entry| entry.project == command.project);
                lines.extend(page::confirmed(&accepted, shown));
                taken.push(serde_json::to_value(&accepted).unwrap_or_default());
            }
            Err((fault, more)) => {
                failed = Some((Some(fault), more));
                break;
            }
        }
    }
    let shown = if taken.is_empty() {
        Code::Done
    } else {
        let fit = Fit::of(Rows::All, None);
        call.show(&Value::Array(taken.clone()), |_| laid_out(&lines, fit))
    };
    let Some((fault, more)) = failed else {
        return shown;
    };
    let code = fault.map_or(Code::Failed, |fault| call.fault(&fault));
    let left = commands.len() - taken.len();
    said(
        call,
        code,
        &format!(
            "{} of {} projects were confirmed. {more}",
            commands.len() - left,
            commands.len()
        ),
    )
}

/// What the daemon answered to one confirmation, or its fault and what to do.
fn answer_to(
    commanded: std::io::Result<Commanded>,
    look: &Look<'_>,
) -> Result<MoveAccepted, (Fault, &'static str)> {
    let route = "project-moves.confirm";
    let refused = |status, problem| Fault::Refused { status, problem };
    let newer = look.is_newer();
    match commanded.map_err(|error| (unanswered(&error), MAY_STAND))? {
        Commanded::Conflict(problem) => Err((refused(409, problem), CHANGED)),
        Commanded::Refused(problem) => Err((refused(422, problem), REFUSED)),
        // The answer names no event, so the client does not read it as that of a command of the log.
        Commanded::Other(answered) if answered.status == 202 => {
            serde_json::from_slice(&answered.body)
                .map_err(|_| (Fault::Unread { route, newer }, MAY_STAND))
        }
        Commanded::Other(answered) => match serde_json::from_slice(&answered.body) {
            Ok(problem) => Err((refused(answered.status, problem), MAY_STAND)),
            Err(_) => Err((Fault::Unread { route, newer }, MAY_STAND)),
        },
        Commanded::Accepted(_) => Err((Fault::Unread { route, newer }, MAY_STAND)),
    }
}
