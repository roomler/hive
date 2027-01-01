//! `hive proposals list`, `show`, `accept` and `reject`, against the daemon of the home.
//!
//! ```text
//! $ hive proposals accept 019af463-8f9b-7003-8203-040506070809
//! Proposal 019af463-8f9b-7003-8203-040506070809
//! | AGENTS.md
//! of the project
//! | clients/shop
//! ...
//! THE CHANGE
//! | -- Read `src/list.rs` before you sort the items.
//! | +- Read `src/items.rs` before you sort the items.
//! ...
//! Type 4827 to confirm all of this, or press Enter to leave it:
//! ```
//!
//! `list` and `show` print on the standard output and send nothing: `GET /v1/proposals` and
//! `GET /v1/proposals/{proposal}`. With `--json` they print the answer as the daemon gave it.
//!
//! `accept` and `reject` show the whole proposal on the standard error, ask once more, and send
//! `POST /v1/proposals/{proposal}/decide`. They ask as `hive project moves --confirm` does: nothing is sent
//! without a terminal, and the question asks for four digits that are drawn for it. What is sent names the
//! reference of the diff that was shown, so a proposal cannot be exchanged between the look and the yes.
//!
//! `--shown <diff>` is the way of a script, which is not asked: it names the reference of the diff that it was
//! written for, as `hive proposals show --json` gives it, and another one sends nothing.
//!
//! Neither the digits nor the reference keeps a session out: the daemon does, which takes the word of the
//! person alone and refuses one from the processes of a session with `422 command_refused`. A change that cannot
//! be made is refused by the same code, so the command reads the proposal once more to tell the two apart, and
//! goes by no sentence (`hive_api::contract::proposals`).
//!
//! The daemon runs git for an acceptance, so a decision waits longer for its answer than the other commands do
//! ([`DECIDES_WITHIN`]).

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use hive_api::contract::error::ErrorCode;
use hive_api::contract::proposals::{
    DecideRequest, Decides, ProposalPage, ProposalView, ProposalWhole,
};
use hive_api::contract::views::{One, ProjectPage};
use hive_core::clock::Entropy;
use hive_core::finding::ProposalId;
use hive_tui::actions::rules::Line;
use serde_json::Value;

use super::page::{self, Projects, says};
use crate::cli::answer::show::{Fit, Rows};
use crate::cli::answer::terminal::{Own, Terminal};
use crate::cli::client::{Api, Client, Commanded, Unsure};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look};
use crate::cli::steer::rules::ask::{Asking, LEAST, Not};
use crate::cli::steer::rules::{digits_of, laid_out};
use crate::cli::words::Call;
use crate::daemon::sources::SystemEntropy;

#[cfg(test)]
mod tests;

/// The path of the routes.
const PROPOSALS: &str = "/v1/proposals";

/// What the command says of a daemon that does not serve the routes.
const NOT_YET: &str = "This daemon shows no proposals: it is older than this command.";

/// What the command says where nothing waits.
const NONE: &str =
    "No proposal waits for you. hive jobs run proposals has the files looked through now.";

const NOT_THERE: &str = "No proposal has this id: hive proposals list shows those that wait.";

/// What the command says after the refusal of a decision that came from a session, as the daemon takes it.
const REFUSED: &str = "Only you decide on a proposal, so a command that a session of an agent runs, or that Hive cannot tell from one, is refused: run it in a terminal of your own.";

/// What the command says where it does not know what became of a decision. A proposal whose commit stands and whose
/// decision was not recorded still waits, and its page does not say so. The answer to a decision does.
const MAY_STAND: &str = "It may be decided all the same. Send the same decision once more: the answer says how it stands.";

/// How long a decision waits for its answer. It waits up to ten seconds for its turn at the daemon, and each of
/// the runs of git that an acceptance takes has ten seconds of its own there.
const DECIDES_WITHIN: Duration = Duration::from_secs(60);

/// The daemon as these commands ask it.
trait Daemon: Api {
    /// Sends a command, and waits for its answer no longer than `within`.
    fn command(&self, target: &str, body: &[u8], within: Duration) -> io::Result<Commanded>;
}

impl Daemon for Client {
    fn command(&self, target: &str, body: &[u8], within: Duration) -> io::Result<Commanded> {
        Self::command(self, target, body, within)
    }
}

/// Where the command runs.
struct Here<'a> {
    terminal: &'a dyn Terminal,
    /// From where the digits of the question are drawn.
    entropy: &'a dyn Entropy,
}

/// What the command does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Does {
    List,
    Show,
    Decide(Decides),
}

/// `hive proposals list`.
pub fn list(call: &mut Call<'_, '_>) -> Code {
    run(call, Does::List)
}

/// `hive proposals show`.
pub fn show(call: &mut Call<'_, '_>) -> Code {
    run(call, Does::Show)
}

/// `hive proposals accept`.
pub fn accept(call: &mut Call<'_, '_>) -> Code {
    run(call, Does::Decide(Decides::Accepted))
}

/// `hive proposals reject`.
pub fn reject(call: &mut Call<'_, '_>) -> Code {
    run(call, Does::Decide(Decides::Rejected))
}

fn run(call: &mut Call<'_, '_>, does: Does) -> Code {
    let here = Here {
        terminal: &Own,
        entropy: &SystemEntropy,
    };
    match look::started(call.home) {
        Ok(client) => act(call, &client, &here, does),
        Err(fault) => call.fault(&fault),
    }
}

/// Says `sentence` on the standard error and ends with `code`.
pub(super) fn said(call: &mut Call<'_, '_>, code: Code, sentence: &str) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {sentence}");
    code
}

fn nothing(call: &mut Call<'_, '_>, sentence: &str) -> Code {
    said(
        call,
        Code::Failed,
        &format!("Nothing was decided: {sentence}"),
    )
}

fn act(call: &mut Call<'_, '_>, daemon: &dyn Daemon, here: &Here<'_>, does: Does) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, Code::Done, &newer);
    }
    let size = here.terminal.size();
    let fit = Fit::of(Rows::All, size.map(|size| size.columns));
    if does == Does::List {
        return listed(call, &look, fit);
    }
    let id = call.parsed.one("<proposal>").unwrap_or_default();
    let Ok(id) = id.trim().to_lowercase().parse::<ProposalId>() else {
        return said(
            call,
            Code::Words,
            "A proposal is named by its id, as hive proposals list prints it.",
        );
    };
    let path = format!("{PROPOSALS}/{id}");
    let read = match look.get::<One<ProposalWhole>>("proposals.get", &path, &[]) {
        Ok(read) => read,
        Err(fault) => return unread(call, &fault, true),
    };
    let one = read.typed.item;
    let projects = projects(&look);
    let Does::Decide(verdict) = does else {
        let lines = page::whole(&one, &projects, true);
        return call.show(&read.raw, |_| laid_out(&lines, fit));
    };
    if let Some(decision) = &one.proposal.decision {
        let mut lines = vec![says("This proposal is decided already.")];
        page::decided(decision, &mut lines);
        tell(call, &laid_out(&lines, fit));
        return Code::Failed;
    }
    let text = laid_out(&page::whole(&one, &projects, false), fit);
    let is_free = one.blocked.is_none() && one.accepting.is_some();
    if verdict == Decides::Accepted && !is_free {
        tell(call, &text);
        return nothing(
            call,
            "it cannot be accepted as things stand. What stands above says why.",
        );
    }
    let asked = match call.parsed.one("--shown").map(str::to_owned) {
        Some(shown) => by_script(call, &text, &one, &shown),
        None => asks(call, here, &text, fit),
    };
    if let Err(sentence) = asked {
        return nothing(call, &sentence);
    }
    send(call, daemon, &look, &one.proposal, verdict, fit)
}

/// Says why a read gave nothing.
fn unread(call: &mut Call<'_, '_>, fault: &Fault, is_one: bool) -> Code {
    match fault {
        Fault::Refused { problem, .. } if problem.error == ErrorCode::NotBuilt => {
            said(call, Code::Version, NOT_YET)
        }
        Fault::Refused { problem, .. } if is_one && problem.error == ErrorCode::NotFound => {
            said(call, Code::NotThere, NOT_THERE)
        }
        fault => call.fault(fault),
    }
}

/// The paths of the projects. One that is not told is shown by its id.
pub(super) fn projects(look: &Look<'_>) -> Projects {
    let read = look.get::<ProjectPage>("projects.list", "/v1/projects", &[]);
    let items = read.map(|read| read.typed.items).unwrap_or_default();
    let items = items.into_iter();
    items.map(|one| (one.project.id, one.path)).collect()
}

/// `hive proposals list`: every page of those that wait, or of all.
fn listed(call: &mut Call<'_, '_>, look: &Look<'_>, fit: Fit) -> Code {
    let (mut raw, mut items): (Vec<Value>, Vec<ProposalView>) = Default::default();
    let (mut next, mut left_out): (Option<String>, u64) = Default::default();
    loop {
        let mut params = Vec::new();
        if !call.parsed.flag("--all") {
            params.push(("decided", "false".to_owned()));
        }
        params.extend(next.take().map(|next| ("next", next)));
        match look.get::<ProposalPage>("proposals.list", PROPOSALS, &params) {
            Ok(read) => {
                let of_page = read.raw.get("items").and_then(Value::as_array);
                raw.extend(of_page.into_iter().flatten().cloned());
                items.extend(read.typed.items);
                left_out = left_out.saturating_add(read.typed.left_out.get());
                next = read.typed.next.map(|next| next.as_str().to_owned());
            }
            Err(fault) => return unread(call, &fault, false),
        }
        if next.is_none() {
            break;
        }
    }
    let projects = if items.is_empty() {
        Projects::default()
    } else {
        projects(look)
    };
    let mut lines = page::listed(&items, &projects);
    if lines.is_empty() {
        lines.push(says(NONE));
    }
    lines.extend(page::left_out(left_out));
    call.show(&Value::Array(raw), |_| laid_out(&lines, fit))
}

/// Writes `text` on the standard error, and whether it was written.
fn tell(call: &mut Call<'_, '_>, text: &str) -> bool {
    write!(call.errors, "{text}")
        .and_then(|()| call.errors.flush())
        .is_ok()
}

/// Whether a script that names `shown` means the diff that `text` shows.
fn by_script(
    call: &mut Call<'_, '_>,
    text: &str,
    one: &ProposalWhole,
    shown: &str,
) -> Result<(), String> {
    if !tell(call, text) {
        return Err(not_asked(Not::Shown).to_owned());
    }
    let diff = one.proposal.diff.as_str();
    if diff == shown {
        Ok(())
    } else {
        Err(format!("the diff shown above is another one, {diff}."))
    }
}

/// Asks the person for `text`.
fn asks(call: &mut Call<'_, '_>, here: &Here<'_>, text: &str, fit: Fit) -> Result<(), String> {
    if !(here.terminal.answers() && here.terminal.shows()) {
        return Err(
            "it is asked for once more, and no terminal is here to ask on. Run it in a terminal of your own, or name the diff with --shown."
                .to_owned(),
        );
    }
    let screen = (here.terminal.size())
        .filter(|size| size.columns >= LEAST.columns && size.rows >= LEAST.rows)
        .ok_or("this terminal does not say how large it is, or is too small to show the proposal. Run it in a larger one.")?;
    let drawn =
        (here.entropy.draw()).map_err(|_| "the system gives no random digits for the question.")?;
    let says = match call.command() {
        command if command.ends_with("reject") => {
            "You REJECT it: nothing is changed, and the same change is not proposed again."
        }
        _ => "You ACCEPT it: the change is made now, as it stands above.",
    };
    let beside = laid_out(&[Line::Says(says.to_owned())], fit);
    let mut asking = Asking {
        errors: &mut *call.errors,
        input: &mut *call.input,
        terminal: here.terminal,
    };
    (asking.confirms(text, &beside, &digits_of(drawn), screen.columns))
        .map_err(|not| not_asked(not).to_owned())
}

/// Why the question was not answered, after the words that nothing was decided.
fn not_asked(not: Not) -> &'static str {
    match not {
        Not::Shown => "the proposal could not be shown.",
        Not::Dropped => {
            "this terminal does not drop what was typed before the question. Run the command in a console window, or in a terminal of your own."
        }
        Not::ReadOn => "the proposal was not read to its end.",
        Not::Digits => "the digits of the question were not typed.",
        Not::Size => {
            "the terminal changed its size while the proposal was read. Run the command again."
        }
    }
}

/// Sends the decision and says what became of it.
fn send(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    look: &Look<'_>,
    one: &ProposalView,
    verdict: Decides,
    fit: Fit,
) -> Code {
    let request = DecideRequest {
        verdict,
        diff: one.diff.clone(),
    };
    let Ok(body) = serde_json::to_vec(&request) else {
        return nothing(call, "the command does not write.");
    };
    let path = format!("{PROPOSALS}/{}", one.proposal);
    let refused = |status, problem| Fault::Refused { status, problem };
    let (fault, more) = match daemon.command(&format!("{path}/decide"), &body, DECIDES_WITHIN) {
        Ok(Commanded::Accepted(_)) => return done(call, look, &path, verdict, fit),
        Ok(Commanded::Conflict(problem)) => (refused(409, problem), ""),
        // The sentence of the daemon says why, be it the change or the sender.
        Ok(Commanded::Refused(problem)) => {
            let of_a_session = is_a_sessions(look, &path);
            (
                refused(422, problem),
                if of_a_session { REFUSED } else { "" },
            )
        }
        Ok(Commanded::Other(answered)) => match serde_json::from_slice(&answered.body) {
            Ok(problem) => (refused(answered.status, problem), MAY_STAND),
            Err(_) => (
                Fault::Unread {
                    route: "proposals.decide",
                    newer: look.is_newer(),
                },
                MAY_STAND,
            ),
        },
        Err(error) if Unsure::of(&error).is_some() => {
            return said(call, Code::Failed, &format!("{error} {MAY_STAND}"));
        }
        Err(error) => (look::found(&PathBuf::from(call.home), &error), MAY_STAND),
    };
    let code = call.fault(&fault);
    if more.is_empty() {
        code
    } else {
        said(call, code, more)
    }
}

/// Whether the daemon takes this command for one of a session, after it refused its decision: it gives it no
/// proposal then.
fn is_a_sessions(look: &Look<'_>, path: &str) -> bool {
    let read = look.get::<One<ProposalWhole>>("proposals.get", path, &[]);
    matches!(read, Err(Fault::Refused { problem, .. }) if problem.error == ErrorCode::OriginRefused)
}

/// Reads the proposal once more, for the commit that stands now, and shows it.
fn done(call: &mut Call<'_, '_>, look: &Look<'_>, path: &str, verdict: Decides, fit: Fit) -> Code {
    let read = look.get::<One<ProposalWhole>>("proposals.get", path, &[]);
    let (raw, decision) = match read {
        Ok(read) => (read.raw, read.typed.item.proposal.decision),
        // It is decided, whatever became of this read.
        Err(_) => (Value::Null, None),
    };
    let mut lines = Vec::new();
    match decision {
        Some(decision) => page::decided(&decision, &mut lines),
        None => lines.push(says(match verdict {
            Decides::Accepted => "You accepted it.",
            Decides::Rejected => "You rejected it.",
        })),
    }
    call.show(&raw, |_| laid_out(&lines, fit))
}
