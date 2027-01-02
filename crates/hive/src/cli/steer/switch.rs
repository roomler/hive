//! `hive steer on` and `hive steer off`: the person turns the setting steer of the installation.
//!
//! The daemon keeps the setting in its log. A turn on holds from its next start and a turn off at once
//! (`daemon/steered.rs`), so `hive steer on` starts the daemon again. Only the person turns it: the daemon
//! asks the system whose the command is, and refuses one of a session. That refusal, and no question
//! here, is what keeps a session out.
//!
//! `hive steer on`, in this order, each step that fails being the last:
//!
//! 1. The daemon says how steer stands. Where it is on already, the command says so.
//! 2. It asks the daemon whether the turn would be taken now (`GET /daemon/steer/on`), which turns nothing. Where it would
//!    not, as while a session counts as running of which Hive knows no process, the person reads the daemon's words, what is
//!    in the way and what helps, before they are asked for anything. A daemon of an older build does not say it, and is
//!    asked for the turn itself.
//! 3. It says what steer does and what it does not, and how long the last start of the daemon took.
//! 4. It asks for four digits that are drawn for the question, on a terminal (`rules/ask.rs`). A script
//!    has none and is refused: no word of the command stands for the person's yes.
//! 5. Where Hive was not shown on this system to tell a session's processes from the person's, it says
//!    that and asks once more, for other digits.
//! 6. It turns steer on, starts the daemon again and says what that one holds.
//!
//! `hive steer off` is the brake. The turn is the first thing that it sends, and it asks nobody anything before it, the
//! daemon neither: a question takes up to [`WAIT`] where the daemon is slow, and steer is on for as long. What the
//! person has to know comes after it. A session that Hive launched has no terminal of its own, so with steer off nothing
//! reaches it, and a call of it that asks waits. The command names those that have no end, and says how they are reached
//! again or ended by hand. Where the daemon does not know which of them run, or does not say it, the command says that
//! ([`Said::unknown`], [`RUNS_UNSAID`]), also where the log does not hold the turn yet. `--json` prints the same of
//! them and of what may still arrive. Beside sessions that may run it says what was handed over before and goes in all the
//! same ([`GOES_IN`]). The word `--yes` let the turn go beside them before. It is taken still, for the
//! scripts that give it, and changes nothing.
//!
//! Where the daemon does not take a turn, as while it starts, or does not say that it did, the command says
//! beside the daemon's words how steer stands then, on or off, what may still arrive, and what to do. Where nobody says
//! it, the person reads that it is not known.

use std::io;
use std::path::Path;
use std::process::ExitCode;

use hive_api::contract::error::Problem;
use hive_core::clock::Entropy;
use serde::Deserialize;

use super::rules::ask::{Asking, LEAST, Not};
use super::rules::digits_of;
use super::session::{refused, unanswered};
use crate::cli::answer::terminal::{Own, Terminal};
use crate::cli::client::{Answered, Client, WAIT};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault};
use crate::cli::words::Call;
use crate::daemon::command;
use crate::daemon::paths::{STEER, STEER_OFF, STEER_ON};
use crate::daemon::sources::SystemEntropy;

/// What steer does and does not, as the person reads it before the yes.
const SAYS: [&str; 8] = [
    "Steer is off. This turns it on for this home of Hive on this machine.",
    "With steer on, your yes or no to a permission goes from Hive into the session that asked, where Hive launched that session. A yes lets that one call run, as its question showed it. A question that asks for more than yes or no is not answered this way.",
    "An answer that you gave before goes in as well, at the start that turns steer on, where its call still waits.",
    "Hive then also launches sessions, and prompts, pauses and stops those that it launched, when you say so. A standing rule that you confirmed may answer for you.",
    "A session that you started yourself stays as it is: its questions are answered in its own terminal.",
    "Besides such a rule only you answer. Hive refuses an answer that it can lay to a session. It is a guard and no wall: a process that hides where it came from is taken as yours.",
    "hive steer off turns it off again. No update turns it on, and a copy of this home starts with steer off.",
    "The daemon is started again for it. Your sessions go on meanwhile.",
];

/// What the person reads where gate 23 of the setting was not shown on their system.
const NOT_SHOWN: &str = "Hive tells your processes from those of a session by what the system says of them. That was tried on Windows, and not on the system that you run. A session may find a way here that nobody looked for, and could then answer for you.";

/// What the command says where no terminal is there to ask on.
pub const NO_TERMINAL: &str = "Steer was not turned on: that takes your yes, and no terminal is here to ask on. Run it in a terminal of your own. No word of the command stands for the yes.";

/// What the person reads after a turn off that the daemon did not take, while it holds steer on.
const STILL_ON: &str = "Steer is still on. Run hive steer off again once the daemon takes it. Until then nothing goes through Hive into a session once hive daemon stop says that the daemon has stopped. It ends no daemon that hangs, which you then end yourself.";

/// What they read where the daemon does not say how steer stands either, as while it starts.
const NOT_KNOWN: &str = "It is not known whether steer is off, so take it as on. Run hive steer off again once the daemon answers. Until then nothing goes through Hive into a session once hive daemon stop says that the daemon has stopped. It ends no daemon that hangs, which you then end yourself.";

/// What they read after a turn on of which the daemon does not say what came.
const MAY_BE_ON: &str = "It is not known whether steer is on, now or from the next start of the daemon. hive daemon status says how it stands, and hive steer off turns it off.";

/// What they read where the daemon did not answer the turn on, and says that its next start holds it.
const ON_LATER: &str = "Steer is on from the next start of the daemon. hive steer on starts it again now, and hive steer off turns steer off.";

/// What they read where this daemon holds it off, and its log does not say so.
const ON_AGAIN: &str = "Steer is off in the daemon that runs, and on again from its next start. Run hive steer off again to have it off for good.";

/// What they read where the daemon did not say that it took the turn, and says then that it holds steer off for good.
const OFF_NOW: &str = "Steer is off all the same, in the daemon that runs and from its next start.";

/// What they read beside sessions that may run: what went out before the turn is not called back.
pub const GOES_IN: &str = "What was handed over before still goes in: a prompt or an answer that the process which keeps a session has by now, and a stop or an interrupt that you gave.";

/// How a daemon of any build begins where it holds steer off and its log does not say so (`OFF_NOT_WRITTEN` of
/// `daemon/steered.rs`). What follows may be other words in another build, and what may still arrive stands behind them.
const OFF_IN_IT: &str = "Steer is off in this daemon";

/// What they read where no daemon of the home was found.
pub const NO_DAEMON: &str = "Steer was not turned off: no daemon took it, and the next one holds it as it was. Run hive daemon start, and then hive steer off again. Where steer was on, what waits for a session goes in at that start.";

/// The answer about the setting (`daemon/steered.rs`, `said`).
#[derive(Clone, PartialEq, Eq, Debug, Deserialize)]
pub struct Said {
    /// What the daemon that runs holds.
    pub holds: bool,
    /// What its next start holds.
    pub next: bool,
    /// Why that is off, where it is.
    pub why: Option<String>,
    /// How long its start took, in milliseconds.
    pub start_ms: Option<u64>,
    /// The sessions that Hive launched and that may run.
    #[serde(default)]
    pub launched: Vec<String>,
    /// Whether the daemon knows what it holds. Where it does not, as while the part that launches does not run, one
    /// may run that is not among those. `None` of a daemon of an older build, which may not know it either.
    #[serde(default)]
    pub launched_known: Option<bool>,
    /// Whether it does not say it since it did not come to it in time, as where a catch up with the log takes long. What
    /// holds the sessions may run then. `false` of a daemon that does not tell the two apart.
    #[serde(default)]
    pub launched_late: bool,
    /// What may still arrive in a session after a turn off, in the words of the daemon. `None` where nothing may, and
    /// of a daemon of an older build, which does not say it.
    #[serde(default)]
    pub still_out: Option<String>,
}

impl Said {
    /// What the command says where the daemon does not know what it holds, and `None` where it does.
    pub fn unknown(&self) -> Option<&'static str> {
        match self.launched_known {
            Some(true) => None,
            Some(false) if self.launched_late => Some(RUNS_UNSAID),
            Some(false) => Some(RUNS_UNKNOWN),
            None => Some(OLDER_BUILD),
        }
    }
}

/// What the command says where the daemon does not know what it holds.
pub const RUNS_UNKNOWN: &str = "Hive does not know which of its sessions run: the part of the daemon that holds them does not run, and the daemon's log says why, or the folder that keeps them is away. One whose stop was not carried out yet may run and be named nowhere. The harness of each that runs is a process of this node with --session-id among its words, and can be ended by hand.";

/// What it says where the daemon did not say which of them run, or not in time.
pub const RUNS_UNSAID: &str = "The daemon did not say which of its sessions run, so one may run that is named nowhere. hive steer stop --all asks again: it names those that the daemon knows, and says how they are ended.";

/// What it says where the daemon does not say whether it knows.
pub const OLDER_BUILD: &str = "Hive does not know which of its sessions run: the daemon is of an older build and does not say whether it knows. One whose stop was not carried out yet may run and be named nowhere. hive daemon restart starts the daemon of this build.";

/// The daemon of the home, as the command asks it and starts it again.
pub trait Switch {
    /// `method path` of the daemon's own paths, with no body.
    fn ask(&self, method: &str, path: &str) -> io::Result<Answered>;

    /// Starts the daemon again, and whether it answers.
    fn again(&self, call: &mut Call<'_, '_>) -> bool;
}

/// The daemon of a home on this machine.
struct Daemon<'a> {
    client: Client,
    home: &'a Path,
}

impl Switch for Daemon<'_> {
    fn ask(&self, method: &str, path: &str) -> io::Result<Answered> {
        self.client.ask(method, path, b"", WAIT)
    }

    fn again(&self, call: &mut Call<'_, '_>) -> bool {
        // What the restart says is no answer of this command, so it goes to the standard error.
        let mut said = Vec::new();
        let ended = command::run(self.home, &["restart"], &mut said, &mut *call.errors);
        let _ = call.errors.write_all(&said);
        ended == ExitCode::SUCCESS
    }
}

/// Where the command runs.
pub struct Here<'a> {
    /// The terminal of the person.
    pub terminal: &'a dyn Terminal,
    /// From where the digits of the question are drawn.
    pub entropy: &'a dyn Entropy,
    /// Whether Hive was shown on this system to tell a session's processes from the person's.
    pub shown: bool,
}

/// Whether that was shown on the system for which this program was built. It was tried on Windows alone.
pub const SHOWN: bool = cfg!(windows);

/// `hive steer on`.
pub fn on(call: &mut Call<'_, '_>) -> Code {
    run(call, true)
}

/// `hive steer off`.
pub fn off(call: &mut Call<'_, '_>) -> Code {
    run(call, false)
}

/// Turns steer in the home of `call`.
fn run(call: &mut Call<'_, '_>, on: bool) -> Code {
    let here = Here {
        terminal: &Own,
        entropy: &SystemEntropy,
        shown: SHOWN,
    };
    let home = call.home;
    match look::started(home) {
        Ok(client) => turn(call, &Daemon { client, home }, &here, on),
        Err(fault) => {
            let code = call.fault(&fault);
            if on {
                code
            } else {
                said(call, code, untaken(&fault))
            }
        }
    }
}

/// What the person reads after a turn off that found no daemon by `fault`: that none took it where none runs, and else
/// that steer may be on, as where the daemon starts for longer than the command waited, where another program holds
/// the port of the daemon before, and where the `api.json` is not theirs, beside which a daemon may run.
pub fn untaken(fault: &Fault) -> &'static str {
    match fault {
        Fault::NoDaemon { .. } => NO_DAEMON,
        _ => NOT_KNOWN,
    }
}

/// Why the daemon did not say how steer stands. The person read it already.
struct Unsaid {
    /// The code of the command.
    code: Code,
    /// Whether the daemon is of an older build, which has no such setting and so holds it nowhere.
    is_older: bool,
    /// Whether it said that it holds steer off, and that its log does not say so ([`OFF_IN_IT`]).
    is_off_now: bool,
    /// The words of the daemon, where it gave any.
    words: String,
}

/// Ends a turn that the daemon did not take with the code of `unsaid`, after the daemon's own words. The
/// person reads how steer stands then.
fn not_taken(call: &mut Call<'_, '_>, daemon: &dyn Switch, on: bool, unsaid: &Unsaid) -> Code {
    let code = unsaid.code;
    if unsaid.is_older {
        return code;
    }
    if on {
        return match looked(daemon) {
            None => said(call, code, MAY_BE_ON),
            Some(stands) if stands.holds || stands.next => said(call, code, ON_LATER),
            Some(_) => code,
        };
    }
    let stands = looked(daemon);
    match &stands {
        Some(stands) if !stands.holds => {
            leaves(call, stands);
            // Its first words may have said it already.
            let out = stands.still_out.as_deref();
            if let Some(out) = out.filter(|out| !unsaid.words.contains(out)) {
                said(call, code, out);
            }
        }
        None if unsaid.is_off_now => {
            said(call, code, RUNS_UNSAID);
            said(call, code, GOES_IN);
        }
        _ => {}
    }
    match stands {
        // Its own words said how steer stands, and what to do.
        None if unsaid.is_off_now => code,
        None => said(call, code, NOT_KNOWN),
        Some(stands) if stands.holds => said(call, code, STILL_ON),
        Some(stands) if stands.next => said(call, code, ON_AGAIN),
        Some(_) => said(call, code, OFF_NOW),
    }
}

/// How steer stands, where the daemon says it. Nothing is said where it does not.
fn looked(daemon: &dyn Switch) -> Option<Said> {
    let answered = daemon.ask("GET", STEER).ok()?;
    let body = (answered.status == 200).then_some(answered.body)?;
    serde_json::from_slice(&body).ok()
}

/// Says `sentence` on the standard error and ends with `code`.
fn said(call: &mut Call<'_, '_>, code: Code, sentence: &str) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {sentence}");
    code
}

/// Asks the daemon `method path`, and says why where it does not say how steer stands.
fn asked(
    call: &mut Call<'_, '_>,
    daemon: &dyn Switch,
    method: &str,
    path: &str,
) -> Result<Said, Unsaid> {
    let unsaid = |code| Unsaid {
        code,
        is_older: false,
        is_off_now: false,
        words: String::new(),
    };
    let answered = match daemon.ask(method, path) {
        Ok(answered) => answered,
        Err(error) => return Err(unsaid(call.fault(&unanswered(&error)))),
    };
    if answered.status == 200
        && let Ok(stands) = serde_json::from_slice(&answered.body)
    {
        return Ok(stands);
    }
    Err(match serde_json::from_slice::<Problem>(&answered.body) {
        Ok(problem) if answered.status == 404 => Unsaid {
            code: said(
                call,
                Code::Version,
                "The daemon that runs is of an older build of Hive, which has no setting steer. hive daemon restart starts this one.",
            ),
            is_older: true,
            is_off_now: false,
            words: problem.message,
        },
        Ok(problem) => {
            let words = problem.message.clone();
            Unsaid {
                is_off_now: words.starts_with(OFF_IN_IT),
                words,
                ..unsaid(call.fault(&refused(answered.status, problem)))
            }
        }
        Err(_) => unsaid(said(
            call,
            Code::Version,
            "The daemon answered what this build does not read. hive daemon restart starts the daemon of this build.",
        )),
    })
}

/// Turns steer `on` or off, in the order of the module.
pub fn turn(call: &mut Call<'_, '_>, daemon: &dyn Switch, here: &Here<'_>, on: bool) -> Code {
    // Off goes out first, and what it leaves behind is said after it.
    let (method, path) = if on {
        ("GET", STEER)
    } else {
        ("POST", STEER_OFF)
    };
    let mut stands = match asked(call, daemon, method, path) {
        Ok(stands) => stands,
        Err(unsaid) if on => return unsaid.code,
        Err(unsaid) => return not_taken(call, daemon, on, &unsaid),
    };
    if on && stands.holds && stands.next {
        return shows(call, on, "Steer is on already.\n");
    }
    if on && !stands.next {
        let asks = would_be_taken(call, daemon).and_then(|()| consents(call, here, &stands));
        if let Err(code) = asks {
            return code;
        }
        stands = match asked(call, daemon, "POST", STEER_ON) {
            Ok(stands) => stands,
            Err(unsaid) => return not_taken(call, daemon, on, &unsaid),
        };
    }
    let word = if on { "on" } else { "off" };
    // A daemon that holds it already needs no start.
    if stands.holds != on {
        if !daemon.again(call) {
            let still = if on { "off" } else { "on" };
            return said(
                call,
                Code::Failed,
                &format!(
                    "Steer is turned {word} from the next start of the daemon, and that start did not come: a daemon that still runs holds it {still}. hive daemon restart tries again."
                ),
            );
        }
        match asked(call, daemon, "GET", STEER) {
            Ok(now) if now.holds == on => {}
            Ok(_) => {
                return said(
                    call,
                    Code::Failed,
                    &format!(
                        "The daemon was started again and does not hold steer {word}. Its log says why."
                    ),
                );
            }
            Err(unsaid) => {
                let unknown = if on { MAY_BE_ON } else { NOT_KNOWN };
                return said(call, unsaid.code, unknown);
            }
        }
    }
    if on {
        return shows(call, on, "Steer is on.\n");
    }
    leaves(call, &stands);
    let raw = serde_json::json!({
        "on": on,
        "launched": stands.launched,
        "launched_known": stands.unknown().is_none(),
        "still_out": stands.still_out,
    });
    call.show(&raw, |_| off_now(&stands))
}

/// That steer is off, and what may still arrive in a session though it is.
fn off_now(stands: &Said) -> String {
    match &stands.still_out {
        Some(out) => format!("Steer is off. {out}\n"),
        None => "Steer is off.\n".to_owned(),
    }
}

/// Says what steer off leaves behind: the launched sessions that may run, that the daemon does not know what it holds,
/// where that is so, and for both what still goes in. That holds up no turn to off, which is to go through whatever else
/// fails.
fn leaves(call: &mut Call<'_, '_>, stands: &Said) {
    names_left(call, stands);
    let unknown = stands.unknown();
    if let Some(unknown) = unknown {
        said(call, Code::Done, unknown);
    }
    if unknown.is_some() || !stands.launched.is_empty() {
        said(call, Code::Done, GOES_IN);
    }
}

/// Prints how steer stands now.
fn shows(call: &mut Call<'_, '_>, on: bool, text: &str) -> Code {
    call.show(&serde_json::json!({ "on": on }), |_| text.to_owned())
}

/// What the command says beside the daemon's words where the turn on would not be taken.
pub const NOT_ASKED: &str = "Steer was not turned on, and you were asked nothing yet.";

/// Whether the daemon would take a turn on now, and the code of the command where it says that it would not. A daemon that
/// does not know the question, as one of an older build, or that does not answer it, is asked for the turn after the yes.
fn would_be_taken(call: &mut Call<'_, '_>, daemon: &dyn Switch) -> Result<(), Code> {
    let Ok(answered) = daemon.ask("GET", STEER_ON) else {
        return Ok(());
    };
    match serde_json::from_slice::<Problem>(&answered.body) {
        Ok(problem) if !matches!(answered.status, 200 | 404 | 405) => {
            let code = call.fault(&refused(answered.status, problem));
            Err(said(call, code, NOT_ASKED))
        }
        _ => Ok(()),
    }
}

/// The person's yes to steer, and the code of the command where it does not come.
fn consents(call: &mut Call<'_, '_>, here: &Here<'_>, stands: &Said) -> Result<(), Code> {
    if !(here.terminal.answers() && here.terminal.shows()) {
        return Err(said(call, Code::Failed, NO_TERMINAL));
    }
    let fits = |size: &crate::cli::answer::terminal::Size| {
        size.columns >= LEAST.columns && size.rows >= LEAST.rows
    };
    let Some(screen) = here.terminal.size().filter(fits) else {
        return Err(said(
            call,
            Code::Failed,
            &format!(
                "Steer was not turned on: this terminal does not say how large it is, or is smaller than {} columns and {} rows. Run it in a larger one.",
                LEAST.columns, LEAST.rows
            ),
        ));
    };
    let mut says: Vec<String> = SAYS.iter().map(|line| (*line).to_owned()).collect();
    if let Some(why) = before(stands) {
        says.insert(1, why.to_owned());
    }
    if let (Some(took), Some(last)) = (stands.start_ms, says.last_mut()) {
        last.push_str(&format!(
            " The last start took {}.{} seconds.",
            took / 1_000,
            took % 1_000 / 100
        ));
    }
    let mut texts = vec![says];
    if !here.shown {
        texts.push(vec![NOT_SHOWN.to_owned()]);
    }
    for text in texts {
        let Ok(drawn) = here.entropy.draw() else {
            return Err(said(
                call,
                Code::Failed,
                "Steer was not turned on: the system gives no random digits for the question.",
            ));
        };
        let mut asking = Asking {
            errors: &mut *call.errors,
            input: &mut *call.input,
            terminal: here.terminal,
        };
        let text = laid_out(&text, screen.columns);
        if let Err(not) = asking.confirms_parts(&text, "", &digits_of(drawn), screen.columns) {
            return Err(said(call, Code::Failed, sentence(not)));
        }
    }
    Ok(())
}

/// The lines of `text` broken for `columns`, with an empty line after each: each is one part of the screens.
fn laid_out(text: &[String], columns: usize) -> Vec<String> {
    let room = u16::try_from(columns.saturating_sub(1)).unwrap_or(u16::MAX);
    (text.iter())
        .map(|line| hive_tui::draw::layout::wrap(line, room).join("\n") + "\n\n")
        .collect()
}

/// Why steer reads as off where the person turned it on before.
fn before(stands: &Said) -> Option<&'static str> {
    match stands.why.as_deref()? {
        "elsewhere" => Some(
            "It was on before, for a home at another place or on another machine: this home was copied or moved.",
        ),
        "unread" => Some(
            "The last turn of it was made by a later build of Hive, which this one does not read.",
        ),
        _ => None,
    }
}

/// Why the person's yes did not come.
fn sentence(not: Not) -> &'static str {
    match not {
        Not::Shown => "Steer was not turned on: what it does could not be shown.",
        Not::Dropped => {
            "Steer was not turned on: this terminal does not drop what was typed before the question. Run the command in a console window, or in a terminal of your own."
        }
        Not::ReadOn => "Steer was not turned on: what it does was not read to its end.",
        Not::Digits => "Steer was not turned on: the digits of the question were not typed.",
        Not::Size => {
            "Steer was not turned on: the terminal changed its size meanwhile. Run the command again."
        }
    }
}

/// Names the launched sessions that may run, which steer off leaves behind.
fn names_left(call: &mut Call<'_, '_>, stands: &Said) {
    if stands.launched.is_empty() {
        return;
    }
    let sessions = stands.launched.join(", ");
    let left = format!(
        "Hive launched sessions that may still run: {sessions}. One that was stopped a moment ago may still be ending. They have no terminal, so with steer off no answer, prompt or stop reaches them, and a call of theirs that asks waits. Turn steer on again to reach them, as with hive steer stop --all. Or end them by hand: the harness of each is a process of this node with --session-id among its words."
    );
    said(call, Code::Done, &left);
}
