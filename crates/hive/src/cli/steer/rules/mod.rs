//! `hive steer rules`: the standing rules that the definition files declare, against those that the
//! person confirmed last, and their confirmation as a whole (`docs/concepts/needs-you.md`, Standing
//! rules).
//!
//! ```text
//! $ hive steer rules --confirm
//! Nobody has confirmed any standing rules.
//!
//! THE RULES, in the order in which Hive asks them
//!
//! Rule 1
//! | tests
//! NOT IN FORCE: it is new, and nobody has confirmed it.
//! It SAYS YES for you to a call of a tool of these classes:
//! | execute
//! ...
//! Type 4827 to confirm all of this, or press Enter to leave it:
//! ```
//!
//! `hive steer rules` alone shows them on the standard output and sends nothing, `GET
//! /v1/inbox/rules/declared`. With `--json` it prints the answer as the daemon gave it.
//!
//! `--confirm` shows them on the standard error, asks once more, and sends the confirmation, `POST
//! /v1/inbox/rules/confirm`, in this order:
//!
//! 1. **What is sent is what is shown.** The lines and the command come from one reading of the
//!    answer (`hive_tui::actions::rules`). Where the answer holds anything that this build does not
//!    show, is of another version, or gives another hash than that of what is shown, nothing is sent,
//!    and the command says why.
//! 2. **The person asks for it at a terminal.** With no terminal nothing is sent, and neither on one
//!    that does not say how large it is or that is smaller than [`LEAST`]. The rules stand screen by
//!    screen, and the person goes on from each with an empty line ([`ask`]).
//! 3. **No yes that was ready before.** The question asks for four digits that are drawn for it
//!    ([`digits_of`]). A key, a word that was typed before, and a text that was in the clipboard
//!    before the question stood answer nothing. Who copies the digits from the question itself
//!    answers it, as who types them does.
//!
//! `--confirm --hash <hash> --seen <event>` is the way of a script, which has no terminal, and nothing
//! is asked. It names both things that the person read: the hash of the rules, and the event of the
//! confirmation that stood then, or `none`. `hive steer rules` prints the whole command last. Where one
//! of the two is another by then, nothing is sent: a hash that a script kept would else confirm again
//! what the person took out since. The rules are shown all the same.
//!
//! The words of the files stand behind `| `, as those of an agent do in `hive answer`
//! ([`show`](crate::cli::answer::show)), so none of them looks like a line of Hive's.
//!
//! Where the files or the confirmation changed since the command read them, the daemon answers `409
//! command_conflict`: the command then shows how they stand now, confirms nothing, and ends with 1.
//! The daemon takes a confirmation of the person alone and refuses one from the processes of a
//! session with `422 command_refused`. It gives the same answer where the rules cannot be confirmed any
//! more, so the command reads them again, and says which of the two it is ([`REFUSED`], [`NO_MORE`]).
//! A daemon that does not serve the two routes yet is
//! said to be one, with the code 5.

pub mod ask;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use hive_api::contract::error::ErrorCode;
use hive_api::contract::inbox::ConfirmRulesRequest;
use hive_core::body::BodyRef;
use hive_core::clock::Entropy;
use hive_core::event::EventId;
use hive_core::id::RANDOM_BYTES;
use hive_tui::actions::rules::{Line, Shown, Unsent, answered};
use hive_tui::draw::layout::wrap;
use serde_json::Value;

use super::session::{Daemon, other_of, refused, unanswered};
use crate::cli::answer::show::{Fit, Rows, set_in};
use crate::cli::answer::terminal::{Own, Terminal};
use crate::cli::client::{Client, Commanded};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look};
use crate::cli::words::Call;
use crate::daemon::home;
use crate::daemon::sources::SystemEntropy;
use ask::{Asking, LEAST};

/// The path of the declared rules.
const DECLARED: &str = "/v1/inbox/rules/declared";

/// The path of their confirmation.
const CONFIRM: &str = "/v1/inbox/rules/confirm";

/// What the command says of a daemon that does not serve the routes.
pub const NOT_YET: &str = "This daemon does not serve the confirmation of the standing rules yet, so no rule answers for you.";

/// What the command says after the refusal of a confirmation, where the rules can be confirmed.
pub const REFUSED: &str = "Nothing was confirmed. Only you confirm the standing rules, so a command that a session of an agent runs, or that Hive cannot tell from one, is always refused: run it in a terminal of your own.";

/// What the command says after the refusal of a confirmation, where nobody can confirm the rules by now.
pub const NO_MORE: &str = "Nothing was confirmed: the rules cannot be confirmed any more as they stand now. They stand above, with the reason.";

/// What the command says where a confirmation came too late.
pub const CHANGED: &str = "Nothing was confirmed: the rules, or what was confirmed, changed since they were read. They stand above as they are now. Read them, and run the command again.";

/// What the command says where it does not know what became of the confirmation.
pub const MAY_STAND: &str = "The confirmation may be recorded all the same: hive steer rules shows what was confirmed last.";

/// Where the command runs.
pub struct Here<'a> {
    /// The terminal of the person.
    pub terminal: &'a dyn Terminal,
    /// From where the digits of the question are drawn.
    pub entropy: &'a dyn Entropy,
    /// The home that the person has where nothing names another.
    pub default_home: Option<PathBuf>,
}

/// `hive steer rules` with the words of `call`, against the daemon of its home.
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

/// The word of `--seen` where nobody had confirmed any rules.
const NONE: &str = "none";

/// What a script names of what the person read. The confirmation itself is made of the answer that is shown.
struct Named {
    /// The hash of the rules.
    rules: BodyRef,
    /// The event of the confirmation that stood then, or `None` where nobody had confirmed any rules.
    seen: Option<EventId>,
}

/// What a script confirms, by the words of `call`, or `None` where they name nothing.
fn named_by(call: &Call<'_, '_>) -> Result<Option<Named>, &'static str> {
    let (hash, seen) = match (call.parsed.one("--hash"), call.parsed.one("--seen")) {
        (None, None) => return Ok(None),
        (Some(hash), Some(seen)) => (hash, seen),
        (Some(_), None) => {
            return Err(
                "Nothing was confirmed: --hash names the rules that you read, and --seen has to name the confirmation that stood then. Without it a kept hash would confirm again what you took out since. The last line of hive steer rules holds both.",
            );
        }
        (None, Some(_)) => {
            return Err(
                "Nothing was confirmed: --seen goes with --hash, which names the rules that you read. The last line of hive steer rules holds both.",
            );
        }
    };
    if !call.parsed.flag("--confirm") {
        return Err(
            "--hash and --seen go with --confirm: they name what is confirmed without asking.",
        );
    }
    let rules = BodyRef::try_from(hash.to_owned()).map_err(|_| {
        "--hash takes sha256: and the 64 digits of the hash, as the last line of hive steer rules gives them."
    })?;
    let seen = match seen {
        NONE => None,
        event => Some(event.parse::<EventId>().map_err(|_| {
            "--seen takes the id of an event, or none, as the last line of hive steer rules gives it."
        })?),
    };
    Ok(Some(Named { rules, seen }))
}

/// The word of `--seen` for `command`.
fn seen_by(command: &ConfirmRulesRequest) -> String {
    (command.seen).map_or_else(|| NONE.to_owned(), |event| event.to_string())
}

/// The rules as the daemon gives them now, and the answer as it came.
fn read(look: &Look<'_>) -> Result<(Shown, Value), Fault> {
    let route = "inbox.rules.declared";
    let raw = look.ask(route, DECLARED)?;
    match answered(&raw) {
        Some(read) => Ok((read, raw)),
        None => Err(Fault::Unread {
            route,
            newer: look.is_newer(),
        }),
    }
}

/// Whether `fault` is the answer of a daemon that does not serve the route: as one of today, or of a
/// revision that did not have it.
fn not_yet(fault: &Fault) -> bool {
    matches!(fault, Fault::Refused { problem, .. }
        if matches!(problem.error, ErrorCode::NotBuilt | ErrorCode::NotFound))
}

/// `lines` laid out for `fit`: Hive's own words broken between two of them, the words of the files
/// behind their mark.
pub fn laid_out(lines: &[Line], fit: Fit) -> String {
    let mut text = String::new();
    for line in lines {
        match line {
            Line::Gap => text.push('\n'),
            Line::Says(words) => own(&mut text, words, fit),
            Line::Words(words) => {
                set_in(&mut text, words, fit);
            }
        }
    }
    text
}

/// Adds Hive's own `words`, broken between two of them.
fn own(text: &mut String, words: &str, fit: Fit) {
    for row in wrap(words, u16::try_from(fit.width).unwrap_or(u16::MAX)) {
        let _ = writeln!(text, "{row}");
    }
}

/// The lines that name `home` where it is not the person's default one.
fn of_home(home: &Path, here: &Here<'_>, fit: Fit) -> String {
    let mut text = String::new();
    if here.default_home.as_deref() != Some(home) {
        own(
            &mut text,
            "This is the Hive of another home than your default one:",
            fit,
        );
        set_in(&mut text, &home.to_string_lossy(), fit);
    }
    text
}

/// Shows the rules, and confirms them where the words of `call` say so, in the order of the module.
pub fn act(call: &mut Call<'_, '_>, daemon: &dyn Daemon, here: &Here<'_>) -> Code {
    let named = match named_by(call) {
        Ok(named) => named,
        Err(sentence) => return said(call, Code::Words, sentence),
    };
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, Code::Done, &newer);
    }
    let (shown, raw) = match read(&look) {
        Ok(read) => read,
        Err(fault) if not_yet(&fault) => return said(call, Code::Version, NOT_YET),
        Err(fault) => return call.fault(&fault),
    };
    let size = here.terminal.size();
    let fit = Fit::of(Rows::All, size.map(|size| size.columns));
    let text = laid_out(&shown.lines, fit) + &of_home(call.home, here, fit);
    if !call.parsed.flag("--confirm") {
        return call.show(&raw, |_| text + &closing(&shown, fit));
    }
    let command = match (&shown.command, named) {
        (Ok(command), None) => command,
        (Ok(command), Some(named)) => {
            if !tell(call, &text) {
                return said(call, Code::Failed, ask::Not::Shown.sentence());
            }
            if command.rules != named.rules {
                return said(
                    call,
                    Code::Failed,
                    &format!(
                        "Nothing was confirmed: the rules shown above have another hash, {}.",
                        command.rules.as_str()
                    ),
                );
            }
            if command.seen != named.seen {
                return said(
                    call,
                    Code::Failed,
                    &format!(
                        "Nothing was confirmed: what was confirmed last is another one than you name, {}. Read the rules above against that one.",
                        seen_by(command)
                    ),
                );
            }
            return send(call, daemon, &look, command, fit);
        }
        (Err(unsent), _) => {
            tell(call, &text);
            return said(
                call,
                Code::Failed,
                &format!("Nothing was confirmed. {}", unsent.sentence()),
            );
        }
    };
    if !(here.terminal.answers() && here.terminal.shows()) {
        return said(
            call,
            Code::Failed,
            "Nothing was confirmed: it is asked for once more, and no terminal is here to ask on. Run it in a terminal of your own, or run the whole command that hive steer rules prints last.",
        );
    }
    let Some(screen) = size.filter(|size| size.columns >= LEAST.columns && size.rows >= LEAST.rows)
    else {
        return said(
            call,
            Code::Failed,
            &format!(
                "Nothing was confirmed: this terminal does not show the whole of the rules, as it does not say how large it is or is smaller than {} columns and {} rows. Run it in a larger one.",
                LEAST.columns, LEAST.rows
            ),
        );
    };
    let Ok(drawn) = here.entropy.draw() else {
        return said(
            call,
            Code::Failed,
            "Nothing was confirmed: the system gives no random digits for the question.",
        );
    };
    let mut beside = String::new();
    if let Some(falls) = &shown.falls {
        own(&mut beside, falls, fit);
    }
    let mut asking = Asking {
        errors: &mut *call.errors,
        input: &mut *call.input,
        terminal: here.terminal,
    };
    if let Err(not) = asking.confirms(&text, &beside, &digits_of(drawn), screen.columns) {
        return said(call, Code::Failed, not.sentence());
    }
    send(call, daemon, &look, command, fit)
}

/// The four digits that the question asks for, from the bytes `drawn` for it.
pub fn digits_of(drawn: [u8; RANDOM_BYTES]) -> String {
    let number = drawn[..4]
        .iter()
        .fold(0_u32, |number, byte| (number << 8) | u32::from(*byte));
    format!("{:04}", number % 10_000)
}

/// Writes `text` on the standard error, and whether it was written.
fn tell(call: &mut Call<'_, '_>, text: &str) -> bool {
    write!(call.errors, "{text}")
        .and_then(|()| call.errors.flush())
        .is_ok()
}

/// What stands under the rules where nothing is confirmed yet: how they are, or why they cannot be.
fn closing(shown: &Shown, fit: Fit) -> String {
    let mut text = "\n".to_owned();
    match &shown.command {
        Ok(command) => {
            own(
                &mut text,
                "To confirm all of this as it stands: hive steer rules --confirm",
                fit,
            );
            own(
                &mut text,
                "For a script, which is not asked, the command that names what you read here:",
                fit,
            );
            // In one line whatever the width, so that it is copied whole.
            let _ = writeln!(
                text,
                "hive steer rules --confirm --hash {} --seen {}",
                command.rules.as_str(),
                seen_by(command)
            );
        }
        Err(unsent) => own(&mut text, &unsent.sentence(), fit),
    }
    text
}

/// Sends `command`, and says what became of it.
fn send(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    look: &Look<'_>,
    command: &ConfirmRulesRequest,
    fit: Fit,
) -> Code {
    let Ok(body) = serde_json::to_vec(command) else {
        return said(
            call,
            Code::Failed,
            "Nothing was confirmed: the command does not write.",
        );
    };
    let route = "inbox.rules.confirm";
    let (fault, more) = match daemon.command(CONFIRM, &body) {
        Ok(Commanded::Accepted(accepted)) => {
            let raw = serde_json::to_value(&accepted).unwrap_or_default();
            return call.show(&raw, |_| {
                format!(
                    "The standing rules are confirmed, recorded as the event {}. hive steer rules shows which are in force.\n",
                    accepted.event
                )
            });
        }
        Ok(Commanded::Conflict(problem)) => {
            let fault = refused(409, problem);
            // How they stand now is shown, and nothing is sent for it.
            match read(look) {
                Ok((now, _)) if tell(call, &laid_out(&now.lines, fit)) => (fault, CHANGED),
                _ => (
                    fault,
                    "Nothing was confirmed: the rules, or what was confirmed, changed since they were read. hive steer rules shows them.",
                ),
            }
        }
        Ok(Commanded::Refused(problem)) => {
            let fault = refused(422, problem);
            match read(look) {
                Ok((now, _)) if now.command != Err(Unsent::Refused) => (fault, REFUSED),
                Ok((now, _)) if tell(call, &laid_out(&now.lines, fit)) => (fault, NO_MORE),
                // Which of the two it is cannot be told, and the daemon's own words say it.
                _ => (fault, "Nothing was confirmed."),
            }
        }
        Ok(Commanded::Other(answered)) => {
            let fault = other_of(route, &answered, look.is_newer());
            match &fault {
                fault if not_yet(fault) => return said(call, Code::Version, NOT_YET),
                // A problem of the request is said before anything is kept.
                Fault::Refused { problem, .. }
                    if !matches!(problem.error, ErrorCode::Internal | ErrorCode::Other) =>
                {
                    (fault, "Nothing was confirmed.")
                }
                _ => (fault, MAY_STAND),
            }
        }
        Err(error) => (unanswered(&error), MAY_STAND),
    };
    let code = call.fault(&fault);
    said(call, code, more)
}
