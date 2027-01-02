//! `hive db accept`: the word of the person that they looked at the events that the log lost, after which nothing
//! waits for these any more (`docs/concepts/storage.md`).
//!
//! ```text
//! $ hive db accept
//! The log lost 1 event that may have been a stop or a limit of yours, so Hive asks you before it starts anything on its
//! own.
//!
//! Change 17
//! | budget.set
//! | 2030-01-07T08:00:00.000Z
//! Its text is no JSON.
//! It set the cap of a budget, or took one away: look at your caps, and set the one again that you want to hold.
//!
//! WHAT YOUR YES DOES
//! ...
//! Type 4827 to confirm all of this, or press Enter to leave it:
//! ```
//!
//! What a row may have said stands under the first of the rows of that sort.
//!
//! It goes the way of the standing rules (`cli/steer/rules/mod.rs`): it shows each row on the standard error,
//! screen by screen, asks for four digits that are drawn for the question, reads the list once more, and sends the
//! hash of what was shown, `POST /v1/unknown-events/accept`. It has no word that says yes beforehand: with no
//! terminal it writes the list on the standard output, sends nothing and ends with 1.
//!
//! **What changed is told alone.** Where the list is another one after the question, or the daemon answers `409
//! command_conflict`, the command says which rows are new in it and which stand there no more, and asks about the
//! whole with other digits: the rows that stand as they were read are counted and not shown again.
//!
//! **The database is looked at first.** The daemon says what it met, and it knows nothing of a page that the disk lost since its
//! start. Before the command shows a list in which something waits it asks what the next start does with the database
//! ([`next_start`]). Where that start tries to make a new one, the command says so, with what the person does, and asks for no word. Their
//! word would be written into the damaged database, whose next pages may go over the log. And it would not end the asking: a word
//! covers a row by a hash of what is left of it, which the new database keeps byte by byte, but an event that the indexes alone
//! still name gets a row of its own there, which waits anew, and so does what the daemon did not meet yet. After that
//! start one word covers all that the list names. A word that was given before the damage goes on for the rows that it named.
//! Where the start goes on with the damaged database or refuses it, no new one is made, so the command says that and why, and asks
//! as ever: else nobody could end the asking. Where that is for a reason of the moment, as a full disk, it says first what makes the
//! next start try again, and that Hive may ask for some of it once more then. It asks as well where the database cannot be looked at.
//!
//! **A refusal ends the command.** It says what the daemon says, such as which sessions it knows no process of, and asks
//! for no other digits: what stands in the way takes the person some time to mend, and they run the command again then.
//!
//! **An index of the store** that does not agree with the log stands in the list as well. After a loss of power that is the
//! common case, and mostly nothing is lost with it. So the command says first that every event that the log holds is
//! served, and names no backup for it. The yes lets Hive make the index anew, and the command says before the digits
//! that the daemon takes up nothing for as long as that takes.
//!
//! **What nobody can accept is said.** The list names a thousand rows at the most. Where more are lost, or a
//! damaged index hides some, the command says so. For the second the yes to what the list names is the way out, or a start
//! where it names nothing, and for the first a backup. A start may name one of the first, where the daemon found it while it
//! ran. It does so once and never later, so the command names it behind the backup and says when it helps no more.
//!
//! **What waits in the inbox is said before the digits.** An answer of the person may be among what is lost, and then
//! its item is open again. After the word no standing rule answers an item that was raised before it
//! (`daemon/inbox.rs`), so the command says how many are open and names the first of them.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use hive_api::contract::error::ErrorCode;
use hive_api::contract::inbox::ItemState;
use hive_api::contract::query::Paging;
use hive_api::contract::resource::Resource;
use hive_api::contract::unknown_events::{
    AcceptUnknownRequest, StoreIndex, UnknownEvent, UnknownEvents, UnknownIndex,
};
use hive_api::contract::views::One;
use hive_core::event::KindName;
use hive_core::event::log::LossMark;
use hive_store::contract::StoreError;
use hive_store::sqlite::{FILE, backup};
use hive_tui::actions::rules::Line;
use hive_tui::load::{Listed, ListedPage};
use hive_tui::page::needs;

use super::{Does, NextStart, STEPS_BACK, capital, next_start, takes_back};
use crate::cli::answer::show::{Fit, Rows};
use crate::cli::answer::terminal::{Own, Size};
use crate::cli::client::{Client, Commanded, WAIT};
use crate::cli::code::Code;
use crate::cli::look::{self, Fault, Look};
use crate::cli::out::text::{cut, printable};
use crate::cli::out::{Out, Style};
use crate::cli::steer::rules::ask::{Asking, LEAST, Not};
use crate::cli::steer::rules::{Here, digits_of, laid_out, parts_of};
use crate::cli::steer::session::{Daemon, other_of, unanswered};
use crate::cli::words::{Call, Parsed, Streams};
use crate::daemon::home;
use crate::daemon::sources::SystemEntropy;

/// The path of the lost events, and that of the word on them.
pub const LIST: &str = "/v1/unknown-events";
const ACCEPT: &str = "/v1/unknown-events/accept";

/// How many of the open items the command names.
const NAMED: usize = 5;

/// How much of the question of an item stands beside its number, in columns.
const QUESTION: usize = 60;

/// What the command says of a daemon that does not serve the routes.
pub const NOT_YET: &str = "This daemon does not take that word yet: start the one of this Hive, with hive daemon restart.";

/// What the command says where it cannot ask.
pub const NO_TERMINAL: &str = "Nothing was accepted: you are asked first, and no terminal is here to ask on. Run it in a terminal of your own.";

/// What the command says behind a start that tries to make a new database.
pub const AFTER_THE_START: &str = "Nothing was accepted: your word would be written into the damaged database, and Hive may ask for some of it again after that start. Run hive db accept then: one word covers every lost event that it lists.";

/// What the command says of a damaged database of which no new one is made, before it asks.
const WAY_BACK: &str = "A backup from before the damage is the way to a whole one. Your word ends the asking, and mends nothing.";

/// The same behind what the person does about a reason of the moment, after which a start makes a new one.
const UNTIL_THEN: &str = "Your word ends the asking until then, and mends nothing. Hive may ask for some of it again once a new one is made.";

/// What the command says before the reason where nobody can say what the next start does with the database.
const NO_LOOK: &str =
    "Hive cannot look at the database first, so it may be damaged beyond what this list names.";

/// From how many bytes on the look at a database takes a time that a person notices.
const LARGE: u64 = 512 * 1024 * 1024;

/// What the command says before it looks at a large database.
const LOOKS: &str =
    "The whole database is looked at first. That can take a minute or two, since it is large.";

/// What the command says where it does not know what became of the word.
pub const MAY_STAND: &str =
    "The word may be recorded all the same: hive db accept shows what still waits for it.";

/// What stands over a list that is another one than the person read.
pub const DIFFERS: &str = "Nothing is accepted yet: the list has changed since you read it.";
pub const MEANWHILE: &str = "The list has changed since you read it: some of it was accepted meanwhile, from another window.";
pub const NEW: &str = "THIS IS NEW, OR LOST MORE";
pub const GONE: &str = "THESE STAND IN IT NO MORE AS YOU READ THEM";

/// What is said where the list has the same rows, of which one holds less than it did.
pub const ONE_LOST_MORE: &str = "It has the same rows, and says the same of each. But one of them lost more of what was left of it.";

/// The same of a list that names an index too.
pub const ONE_DIFFERS_MORE: &str = "It names the same, and says the same of each. But one of these lost more of what was left of it, or an index differs in another way by now.";

/// How long Hive makes one index anew, as it was measured in a build for release on one machine: the read of the log took
/// 39 s, the index 8 s, and the check of the file 10 s where the system held it in its memory and 135 s where it did not.
pub const TAKES: &str = "Over a log of five million events one index took about a minute, and it can take three where the whole file has to come from the disk. A small log takes no time that you notice.";

/// What stands over the reason of a refusal, and below it.
pub const REFUSED: &str = "Nothing is accepted yet. The daemon says:";
pub const AGAIN: &str = "Run hive db accept again once that is mended, in a terminal that no session started. The list stands as you read it.";

/// `hive db accept`, against the daemon of `home`.
pub fn run(home: &Path, streams: &mut Streams<'_>) -> ExitCode {
    let parsed = Parsed {
        path: vec!["db", "accept"],
        values: BTreeMap::new(),
    };
    let mut call = Call {
        home,
        parsed: &parsed,
        look: None,
        out: &mut Out::new(&mut *streams.output, Style::PLAIN),
        errors: &mut *streams.errors,
        input: &mut *streams.input,
    };
    let here = Here {
        terminal: &Own,
        entropy: &SystemEntropy,
        default_home: home::home(None, std::env::home_dir()),
    };
    let code = match look::started(home) {
        Ok(client) => {
            let bytes = std::fs::metadata(home.join(FILE)).map_or(0, |file| file.len());
            let database = Database {
                is_large: bytes >= LARGE,
                next_start: &|| after_this_daemon(home),
            };
            act(&mut call, &client, &here, &database)
        }
        Err(fault) => call.fault(&fault),
    };
    code.into()
}

/// What the start after the daemon that runs in `home` does with its database, where that daemon stops cleanly.
fn after_this_daemon(home: &Path) -> Result<NextStart, StoreError> {
    next_start(home, true)
}

/// Says `sentence` on the standard error and ends with `code`.
fn said(call: &mut Call<'_, '_>, code: Code, sentence: &str) -> Code {
    let command = call.command();
    let _ = writeln!(call.errors, "{command}: {sentence}");
    code
}

/// The list of the daemon that runs in `home`, or nothing where none answers or it does not serve the list.
pub fn of_home(home: &Path) -> Option<UnknownEvents> {
    let client = Client::find(home).ok()?.waits_no_more();
    let answered = client.ask("GET", LIST, b"", WAIT).ok()?;
    let one = serde_json::from_slice::<One<UnknownEvents>>(&answered.body);
    let one = one.ok().filter(|_| answered.status == 200)?;
    Some(one.item)
}

fn read(look: &Look<'_>) -> Result<UnknownEvents, Fault> {
    let got = look.get::<One<UnknownEvents>>("unknown-events.list", LIST, &[])?;
    Ok(got.typed.item)
}

/// What is known of the items of the inbox, for the person who is asked.
enum Inbox {
    /// Those that are open now.
    Read(Open),
    /// The daemon serves no inbox, as while steer is off.
    Off,
    /// It did not read.
    Failed,
}

/// The items of the inbox that are open.
struct Open {
    /// How many the page of the inbox gives.
    count: usize,
    /// Whether the inbox has more than its page gives.
    more: bool,
    /// The first of them, each by its number and its kind and the start of its question.
    named: Vec<String>,
}

/// The items that are open now.
fn inbox(look: &Look<'_>) -> Inbox {
    if !look.serves(Resource::Inbox) {
        return Inbox::Off;
    }
    let limit = [("limit", Paging::MOST.to_string())];
    let Ok(page) = look.get::<ListedPage>("inbox.list", "/v1/inbox", &limit) else {
        return Inbox::Failed;
    };
    let page = page.typed;
    let open = |item: &&Listed| {
        let state = match item {
            Listed::Item(item) => item.state,
            Listed::Unread(item) => item.state,
        };
        state == ItemState::Open
    };
    let named = |item: &Listed| match item {
        Listed::Item(item) => {
            let question = item.said.as_ref().and_then(|said| said.question.as_ref());
            let question = question.map(|words| {
                let words: Vec<_> = words.text.split_whitespace().collect();
                format!(": {}", cut(&printable(&words.join(" ")), QUESTION))
            });
            let question = question.unwrap_or_default();
            format!("{}  {}{question}", item.number, needs::kind(&item.kind))
        }
        Listed::Unread(item) => format!("{}  {}", item.number, needs::NOT_KNOWN),
    };
    Inbox::Read(Open {
        count: page.items.iter().filter(open).count(),
        more: page.next.is_some(),
        named: (page.items.iter().filter(open).take(NAMED))
            .map(named)
            .collect(),
    })
}

/// Whether `fault` is the answer of a daemon that does not serve the routes.
fn not_yet(fault: &Fault) -> bool {
    matches!(fault, Fault::Refused { problem, .. }
        if matches!(problem.error, ErrorCode::NotBuilt | ErrorCode::NotFound))
}

/// The database of the home.
pub struct Database<'a> {
    /// Whether the look at it takes a time that a person notices.
    is_large: bool,
    /// What the next start of the daemon does with it ([`next_start`]).
    next_start: &'a dyn Fn() -> Result<NextStart, StoreError>,
}

/// Shows the list and asks about it, in the order of the module.
pub fn act(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    here: &Here<'_>,
    database: &Database<'_>,
) -> Code {
    let look = match Look::open(daemon, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    if let Some(newer) = look.newer() {
        said(call, Code::Done, &newer);
    }
    let mut list = match read(&look) {
        Ok(list) => list,
        Err(fault) if not_yet(&fault) => return said(call, Code::Version, NOT_YET),
        Err(fault) => return call.fault(&fault),
    };
    let size = here.terminal.size();
    let fit = Fit::of(Rows::All, size.map(|size| size.columns));
    let mut lines = Vec::new();
    if here.default_home.as_deref() != Some(call.home) {
        lines.push(says(
            "This is the Hive of another home than your default one:",
        ));
        lines.push(Line::Words(call.home.to_string_lossy().into_owned()));
        lines.push(Line::Gap);
    }
    if list.held.get() > 0 {
        if database.is_large {
            said(call, Code::Done, LOOKS);
        }
        match (database.next_start)() {
            Ok(NextStart::Takes(_)) => {}
            Ok(NextStart::Damaged(damaged)) if damaged.does == Does::MakesAnew => {
                lines.push(says(format!("{}.", damaged.says())));
                for part in damaged.parts() {
                    lines.push(Line::Gap);
                    lines.push(says(format!("{}.", capital(&part))));
                }
                tell(call, &lines, fit);
                return said(call, Code::Failed, AFTER_THE_START);
            }
            // Nobody knows whether a later start makes a new one of it, so the asking goes on.
            Ok(NextStart::Damaged(damaged)) => {
                let way = match (damaged.is_for_now(), damaged.parts().first()) {
                    (true, Some(first)) => format!("{}. {UNTIL_THEN}", capital(first)),
                    _ => WAY_BACK.to_owned(),
                };
                lines.push(says(format!("{}. {way}", damaged.says())));
                lines.push(Line::Gap);
                // Beside an event that no list names the steps stand below, each on its own line.
                if list.unlisted.get() <= list.hidden.get() {
                    lines.push(says(format!("{}.", takes_back())));
                    lines.push(Line::Gap);
                }
            }
            Err(error) => {
                let why = capital(&backup::cause(&error));
                lines.push(says(format!("{NO_LOOK} {why}.")));
                lines.push(Line::Gap);
            }
        }
    }
    // The inbox is read where a question follows, and again with each list that is another one.
    let of = |list: &UnknownEvents| match &list.shown {
        Some(_) => left_to_you(&inbox(&look)),
        None => Vec::new(),
    };
    lines.extend(first(&list, of(&list)));
    let mut asked = false;
    let large = |size: &&Size| size.columns >= LEAST.columns && size.rows >= LEAST.rows;
    loop {
        let Some(shown) = list.shown.clone() else {
            tell(call, &lines, fit);
            return match list.held.get() {
                0 => Code::Done,
                _ => said(
                    call,
                    Code::Failed,
                    "Nothing was accepted: the list names no event.",
                ),
            };
        };
        if !(here.terminal.answers() && here.terminal.shows()) {
            tell(call, &lines, fit);
            return said(call, Code::Failed, NO_TERMINAL);
        }
        let Some(screen) = size.as_ref().filter(large) else {
            return said(
                call,
                Code::Failed,
                &format!(
                    "Nothing was accepted: this terminal does not show the whole list, as it does not say how large it is or is smaller than {} columns and {} rows. Run it in a larger one.",
                    LEAST.columns, LEAST.rows
                ),
            );
        };
        let Ok(drawn) = here.entropy.draw() else {
            return said(
                call,
                Code::Failed,
                "Nothing was accepted: the system gives no random digits for the question.",
            );
        };
        let mut asking = Asking {
            errors: &mut *call.errors,
            input: &mut *call.input,
            terminal: here.terminal,
        };
        if asked {
            lines.insert(0, Line::Gap);
        }
        asked = true;
        let parts = parts_of(&lines, fit);
        if let Err(not) = asking.confirms_parts(&parts, "", &digits_of(drawn), screen.columns) {
            return said(call, Code::Failed, cause(not));
        }
        // The list once more, so that the person reads what changed before anything is sent.
        let mut now = match read(&look) {
            Ok(now) => now,
            Err(fault) => {
                call.fault(&fault);
                let code = fault.code();
                return said(
                    call,
                    code,
                    "Nothing was accepted: the list is read once more first, and that failed.",
                );
            }
        };
        if now.shown.as_ref() == Some(&shown) {
            match send(call, daemon, &look, shown, &now) {
                Sent::Ended(code) => return code,
                Sent::Refused(why) => {
                    let lines = [Line::Gap, says(REFUSED), says(why), says(AGAIN)];
                    let _ = write!(call.errors, "{}", laid_out(&lines, fit));
                    return Code::Failed;
                }
                Sent::Changed => match read(&look) {
                    Ok(newer) => now = newer,
                    Err(fault) => return call.fault(&fault),
                },
            }
        }
        lines = changed(&list, &now, of(&now));
        list = now;
    }
}

/// What became of a word that was sent.
enum Sent {
    /// The command ends with this code.
    Ended(Code),
    /// The daemon refused it, and says why.
    Refused(String),
    /// The list is another one.
    Changed,
}

/// Sends the word on the `list` of the hash `shown`, and says what became of it, also where the daemon makes an index
/// anew after it.
fn send(
    call: &mut Call<'_, '_>,
    daemon: &dyn Daemon,
    look: &Look<'_>,
    shown: LossMark,
    list: &UnknownEvents,
) -> Sent {
    let makes = makes_anew(list);
    let route = "unknown-events.accept";
    let body = serde_json::to_vec(&AcceptUnknownRequest { shown }).unwrap_or_default();
    let (fault, more) = match daemon.command(ACCEPT, &body) {
        Ok(Commanded::Accepted(accepted)) => {
            let mut text = format!(
                "That you know of them is recorded, as the event {}. Nothing waits for them any more.\n",
                accepted.event
            );
            if makes {
                let _ = writeln!(
                    text,
                    "Hive makes {} anew now, and takes up nothing until that is done. After that hive db accept says whether something is still held, and the log of the daemon says what came of it.",
                    these(list)
                );
            }
            match read(look) {
                // What the index hides is held until then.
                Ok(now) if now.held.get() == 0 || (makes && now.hidden == now.held) => {}
                Ok(now) => {
                    let _ = writeln!(
                        text,
                        "{} still held: {}.",
                        many(now.held.get()),
                        if now.shown.is_some() {
                            "run hive db accept again to look at them"
                        } else if now.held.get() == 1 {
                            "the list does not name it, and hive db accept says what helps"
                        } else {
                            "the list does not name them, and hive db accept says what helps"
                        }
                    );
                }
                Err(_) => text.push_str("hive db accept shows whether others still wait.\n"),
            }
            let raw = serde_json::to_value(&accepted).unwrap_or_default();
            return Sent::Ended(call.show(&raw, |_| text));
        }
        Ok(Commanded::Conflict(_)) => return Sent::Changed,
        Ok(Commanded::Refused(problem)) => {
            return Sent::Refused(problem.message);
        }
        Ok(Commanded::Other(answered)) => {
            let fault = other_of(route, &answered, look.is_newer());
            match &fault {
                fault if not_yet(fault) => {
                    return Sent::Ended(said(call, Code::Version, NOT_YET));
                }
                Fault::Refused { problem, .. }
                    if !matches!(problem.error, ErrorCode::Internal | ErrorCode::Other) =>
                {
                    (fault, "Nothing was accepted.")
                }
                _ => (fault, MAY_STAND),
            }
        }
        Err(error) => (unanswered(&error), MAY_STAND),
    };
    let code = call.fault(&fault);
    Sent::Ended(said(call, code, more))
}

/// Writes `lines` on the standard output, where nothing is asked about them.
fn tell(call: &mut Call<'_, '_>, lines: &[Line], fit: Fit) {
    let _ = call.out.text(&laid_out(lines, fit));
}

/// Why nothing is accepted, where the question was not answered.
fn cause(not: Not) -> &'static str {
    match not {
        Not::Shown => "Nothing was accepted: the list could not be shown.",
        Not::Dropped => {
            "Nothing was accepted: this terminal does not drop what was typed before the question. Run the command in a console window, or in a terminal of your own."
        }
        Not::ReadOn => "Nothing was accepted: the list was not read to its end.",
        Not::Digits => "Nothing was accepted: the digits of the question were not typed.",
        Not::Size => {
            "Nothing was accepted: the terminal changed its size while the list was read. Run the command again."
        }
    }
}

fn says(words: impl Into<String>) -> Line {
    Line::Says(words.into())
}

/// `1 event is`, or `3 events are`.
fn many(events: u64) -> String {
    match events {
        1 => "1 event is".to_owned(),
        events => format!("{events} events are"),
    }
}

/// The list as it is read first: how many wait, each row, what nobody can accept, and what a yes does, also to the inbox
/// (`left`).
fn first(list: &UnknownEvents, left: Vec<Line>) -> Vec<Line> {
    let of = |events: u64| match events {
        1 => "1 event".to_owned(),
        events => format!("{events} events"),
    };
    let hidden = list.hidden.get();
    let unlike = list.indexes.len().try_into().unwrap_or(u64::MAX);
    let lost = list
        .held
        .get()
        .saturating_sub(hidden)
        .saturating_sub(unlike);
    let what = match (lost, hidden) {
        (0, 0) => None,
        (lost, 0) => Some(format!("The log lost {}", of(lost))),
        (0, hidden) => Some(format!("A damaged index hides {}", of(hidden))),
        (lost, hidden) => Some(format!(
            "The log lost {} and a damaged index hides {}",
            of(lost),
            of(hidden)
        )),
    };
    let mut lines = vec![says(match what {
        None if unlike > 0 => format!(
            "Every event that the log holds is served. But {} not agree with the log, and nothing says whether one more is missing. So Hive asks you before it starts anything on its own. Look at it and say yes, and Hive mends it.",
            match unlike {
                1 => "an index of Hive's store does".to_owned(),
                unlike => format!("{unlike} indexes of Hive's store do"),
            }
        ),
        None => "The log lost no event that waits for your word.".to_owned(),
        Some(what) => format!(
            "{what} that may have been a stop or a limit of yours, so Hive asks you before it starts anything on its own."
        ),
    })];
    if list.accepted.get() > 0 {
        lines.push(says(format!(
            "{} lost{}, of which you said before that you know.",
            many(list.accepted.get()),
            if list.held.get() > 0 { " besides" } else { "" }
        )));
    }
    lines.extend(rows_of(&list.rows));
    lines.extend(indexes_of(&list.indexes));
    lines.extend(closing(list, left));
    lines
}

/// Whether the daemon makes an index anew once the person said yes to `list`. While events are lost that nobody can accept
/// it makes none.
fn makes_anew(list: &UnknownEvents) -> bool {
    let is_one = !list.indexes.is_empty() || list.hidden.get() > 0;
    is_one && list.unlisted <= list.hidden
}

/// The indexes that Hive makes anew after a yes to `list`, in words. It makes all of them or none.
fn these(list: &UnknownEvents) -> &'static str {
    match list.indexes.as_slice() {
        [] | [_] => "the index",
        _ => "each of these indexes",
    }
}

/// How each of the `indexes` differs from the log, in words that name it.
fn indexes_of<'a>(indexes: impl IntoIterator<Item = &'a UnknownIndex>) -> Vec<Line> {
    let of = |index: &UnknownIndex| [Line::Gap, says(format!("{}.", capital(&index.why)))];
    indexes.into_iter().flat_map(of).collect()
}

/// The name of an index. One of a later daemon is named by the words in which that says how it differs.
fn name_of(index: &UnknownIndex) -> String {
    let events = match index.index {
        StoreIndex::Ids => "ids",
        StoreIndex::Kinds => "kinds",
        StoreIndex::Runs => "runs",
        StoreIndex::Sessions => "sessions",
        StoreIndex::Other => {
            return format!("An index that this hive does not know: {}", index.why);
        }
    };
    format!("The index of the {events}")
}

/// The list `now` for a person who read the list `before`: what is new in it, what stands in it no more, and how
/// many stand in it as they were read, with what a yes does, also to the inbox (`left`).
fn changed(before: &UnknownEvents, now: &UnknownEvents, left: Vec<Line>) -> Vec<Line> {
    let meanwhile = now.accepted.get() > before.accepted.get();
    if meanwhile && now.rows.is_empty() && now.indexes.is_empty() {
        let what = match (before.rows.len(), before.indexes.is_empty()) {
            (1, true) => "The event that you read was",
            (_, true) => "The events that you read were",
            _ => "What you read was",
        };
        let mut lines = vec![says(format!(
            "{what} accepted meanwhile, from another window. There is nothing left to accept."
        ))];
        lines.extend(closing(now, left));
        return lines;
    }
    let mut lines = vec![says(if meanwhile { MEANWHILE } else { DIFFERS })];
    let new: Vec<_> = now
        .rows
        .iter()
        .filter(|row| !before.rows.contains(row))
        .collect();
    let gone: Vec<_> = before
        .rows
        .iter()
        .filter(|row| !now.rows.contains(row))
        .collect();
    let new_indexes: Vec<_> = (now.indexes.iter())
        .filter(|index| !before.indexes.contains(index))
        .collect();
    let gone_indexes: Vec<_> = (before.indexes.iter())
        .filter(|index| !now.indexes.contains(index))
        .collect();
    if !(new.is_empty() && new_indexes.is_empty()) {
        lines.extend([Line::Gap, says(NEW)]);
    }
    lines.extend(rows_of(new.iter().copied()));
    lines.extend(indexes_of(new_indexes.iter().copied()));
    if !(gone.is_empty() && gone_indexes.is_empty()) {
        lines.extend([Line::Gap, says(GONE)]);
    }
    if !gone.is_empty() {
        let changes: Vec<_> = gone
            .iter()
            .map(|row| row.change.get().to_string())
            .collect();
        lines.push(says(format!("Change {}", changes.join(", "))));
    }
    lines.extend(gone_indexes.iter().map(|index| says(name_of(index))));
    let same_indexes = now.indexes.len() - new_indexes.len();
    let same = now.rows.len() - new.len() + same_indexes;
    let others = new.len() + gone.len() + new_indexes.len() + gone_indexes.len();
    lines.push(Line::Gap);
    lines.push(says(match (others, same) {
        // The hash alone says it: a row can lose more of what no line of it shows.
        (0, _) if !now.indexes.is_empty() => ONE_DIFFERS_MORE.to_owned(),
        (0, _) => ONE_LOST_MORE.to_owned(),
        (_, 0) => "No row of those that you read stands in it as it was.".to_owned(),
        (_, 1) if same_indexes > 0 => "1 other stands in it, as you read it above.".to_owned(),
        (_, same) if same_indexes > 0 => {
            format!("{same} others stand in it, as you read them above.")
        }
        (_, 1) => "1 other row stands in it, as you read it above.".to_owned(),
        (_, same) => format!("{same} other rows stand in it, as you read them above."),
    }));
    lines.extend(closing(now, left));
    lines
}

/// Each of `rows`, and under the first of those that may have said the same what that is.
fn rows_of<'a>(rows: impl IntoIterator<Item = &'a UnknownEvent>) -> Vec<Line> {
    let mut told = BTreeSet::new();
    let mut lines = Vec::new();
    for row in rows {
        lines.push(Line::Gap);
        lines.extend(row_of(row));
        let may = row.kind.as_ref().map_or(NOBODY_KNOWS, may_have_said);
        if told.insert(may) {
            lines.push(says(may));
        }
    }
    lines
}

/// One row: its change, what is still known of its event, and why it does not read.
fn row_of(row: &UnknownEvent) -> Vec<Line> {
    let mut lines = vec![says(format!("Change {}", row.change.get()))];
    lines.extend(row.kind.as_ref().map(|kind| Line::Words(kind.to_string())));
    lines.extend(row.at.map(|at| Line::Words(at.to_string())));
    lines.extend(row.id.map(|id| Line::Words(format!("event {id}"))));
    lines.extend(row.run.map(|run| Line::Words(format!("run {run}"))));
    lines.extend(
        row.session
            .map(|session| Line::Words(format!("session {session}"))),
    );
    lines.push(says(format!("{}.", capital(&row.why))));
    lines
}

/// What is said of a row whose kind nothing says.
pub const NOBODY_KNOWS: &str = "Nobody knows what it was: it may have been a stop, a cap, a rule or an answer of yours, or nothing of that. Look at your caps, your rules and whether steer is on.";

/// What an event of `kind` may have said, and how the person says it again.
fn may_have_said(kind: &KindName) -> &'static str {
    let kind = kind.as_str();
    match kind.split_once('.').map_or(kind, |(family, _)| family) {
        "budget" if kind == "budget.set" => {
            "It set the cap of a budget, or took one away: look at your caps, and set the one again that you want to hold."
        }
        "budget" => {
            "It said how a budget stood, so a cap that was reached may count as one that was not."
        }
        "steer" => {
            "It turned steer on or off: hive status shows how it stands, and hive steer on and hive steer off turn it."
        }
        "needs_you" if kind.starts_with("needs_you.rules_") => {
            "It said which standing rules you confirmed: hive steer rules shows those in force, and --confirm confirms them again."
        }
        "needs_you" | "permission" | "plan" => {
            "It was of a question to you, or your answer to it: hive inbox shows what still waits, and an answer that is lost is given again there."
        }
        "rule" | "route" | "placement" => {
            "It said how a rule or the router decided. The files of your rules are as they were."
        }
        "account" => {
            "It was of an account, such as its limit or its place in the order: hive accounts shows how they stand."
        }
        "secret" => {
            "It was of a secret, such as who may use it: hive secrets shows how each stands, and what you took back is taken back there."
        }
        "model_request" => {
            "It said what a request spent, so the sums of its run and of a budget are lower by that."
        }
        "run" | "session" | "agent" | "turn" => {
            "It said how a run, a session or an agent went, such as that it ended or was stopped: hive sessions and hive runs show how Hive takes it to stand."
        }
        "timer" => {
            "It was of a timer, such as that it was set or cancelled, so one that was cancelled may stand again: hive jobs shows the timers and when each is due."
        }
        "schedule" => {
            "It said that a schedule fired, so its work may begin once more: hive events --kind schedule shows what the log still says of the schedules."
        }
        "template" => {
            "It said that a template was confirmed or ran: hive events --kind template shows what the log still says of the templates, and one whose confirmation is lost is confirmed again."
        }
        "task" => {
            "It was of a task, such as its status or a tick in its checklist: hive tasks shows how each stands."
        }
        "workflow" => {
            "It said that a step of a workflow began or ended: hive events --kind workflow shows what the log still says of the steps."
        }
        "log" => "It said that you know of lost events. These wait for your word again.",
        _ => "What it said is gone. If it was a stop, a cap or a rule of yours, say it again.",
    }
}

/// What a damaged index hides and what nobody can accept, where there is some, and what a yes does, where the list names a
/// row or an index, also to the inbox (`left`).
fn closing(list: &UnknownEvents, left: Vec<Line>) -> Vec<Line> {
    let mut lines = Vec::new();
    let hidden = list.hidden.get();
    let asks = !(list.rows.is_empty() && list.indexes.is_empty());
    if hidden > 0 {
        lines.extend([
            Line::Gap,
            says(format!(
                "{} only hidden by a damaged index. Nothing of that is lost, so there is nothing to accept.",
                many(hidden)
            )),
        ]);
        let beyond = list.unlisted.get() > hidden;
        lines.push(says(if beyond {
            "No start makes that index anew while events are lost that nobody can accept, so the backup brings these back too, as below."
        } else if asks {
            "No start makes that index anew while what you read above waits for your word. After your yes Hive makes it anew."
        } else {
            "Run hive daemon restart, which makes the index anew. Until then Hive goes on asking. Where that start cannot make it anew, it says why, and nothing waits for the index any more. No backup is needed for it."
        }));
    }
    let gone = list.unlisted.get().saturating_sub(hidden);
    if gone > 0 {
        lines.extend([
            Line::Gap,
            says(match gone {
                1 => "1 event is lost that the list does not name, since it ends after 1,000 or the log no longer says where the event stood. Nobody can accept it, so Hive goes on asking until a backup from before the damage is back.".to_owned(),
                _ => format!(
                    "{} lost that the list does not name, since it ends after 1,000 or the log no longer says where they stood. Nobody can accept these, so Hive goes on asking until a backup from before the damage is back.",
                    many(gone)
                ),
            }),
            Line::Gap,
            says("THE WAY BACK TO A BACKUP"),
            says("It is the copy that hive db backup made before the damage:"),
        ]);
        let steps = STEPS_BACK.iter().zip(1..);
        lines.extend(steps.map(|(step, n)| says(format!("{n}. {}", capital(step)))));
        lines.extend([
            says("What came after the backup is not in it. Keep what you moved out until you have seen that nothing of it is missing."),
            says("An answer that you gave after the backup is not in it either: the item is open again, and a standing rule may answer it 15 minutes after the start or sooner. Look at hive inbox at once."),
            Line::Gap,
            says(format!(
                "One start may help without a backup: where the daemon has not started since Hive first said this, run hive daemon restart once. It looks at each row once more, and the list may name {0} after that. Where it still does not, no further start does, and the backup is the only way.",
                if gone == 1 { "the event" } else { "some of them" }
            )),
        ]);
    }
    if asks {
        lines.extend([Line::Gap, says("WHAT YOUR YES DOES")]);
        if !list.rows.is_empty() {
            lines.push(says("It says that you know of these events. It brings none of them back, and their rows stay in the log as they are."));
        }
        if makes_anew(list) {
            let index = these(list);
            lines.extend([
                says(format!(
                    "It lets Hive make {index} anew from the log, at once. Where it was the last to name a lost event, that trace of it goes."
                )),
                says(format!(
                    "The daemon takes up nothing until that is done. Your sessions go on, and what they tell Hive waits for it. {TAKES}"
                )),
            ]);
        }
        if !list.indexes.is_empty() {
            lines.push(says("Where Hive cannot make it anew, as on a disk that is full, it goes on without it, says so at each start and tries again."));
        }
        lines.extend([
            says("Hive asks about them no more, and starts workers and sessions as your files say."),
            says("It turns nothing on: where steer went off, it stays off until you turn it on with hive steer on."),
            says(if list.indexes.is_empty() {
                "Hive asks again where another event is lost, or where one of these rows loses more."
            } else {
                "Hive asks again where another event is lost, where a row loses more, or where an index differs from the log in another way."
            }),
        ]);
        lines.extend(left);
    }
    lines
}

/// Which items of the inbox a yes leaves to the person alone: those that are open, or where the inbox does not give them,
/// that there may be some.
fn left_to_you(inbox: &Inbox) -> Vec<Line> {
    const NOT_GIVEN: &str = "It leaves the open items of the inbox to you alone, since your answer to one may be among what is lost. No standing rule answers these any more.";
    let open = match inbox {
        Inbox::Read(open) => open,
        Inbox::Off => {
            return vec![says(format!(
                "{NOT_GIVEN} The daemon gives no inbox now, as while steer is off: hive inbox shows these items once it is on."
            ))];
        }
        Inbox::Failed => {
            return vec![says(format!(
                "{NOT_GIVEN} The inbox could not be read now: hive inbox shows them."
            ))];
        }
    };
    let (are, them) = match (open.count, open.more) {
        (0, false) => return Vec::new(),
        (1, false) => ("1 item of the inbox is open".to_owned(), "it"),
        (count, false) => (format!("{count} items of the inbox are open"), "them"),
        (count, true) => (
            format!("{count} items of the inbox and more are open"),
            "them",
        ),
    };
    let mut lines = vec![says(format!(
        "{are}, and a yes leaves {them} to you alone, since your answer may be among what is lost. No standing rule answers {them} any more: hive inbox shows {them}, and hive answer answers."
    ))];
    lines.extend(open.named.iter().cloned().map(Line::Words));
    let others = open.count - open.named.len();
    if others > 0 || open.more {
        lines.push(says(match (others, open.more) {
            (0, true) => "And more.".to_owned(),
            (others, true) => format!("And {others} others, and more."),
            (1, false) => "And 1 other.".to_owned(),
            (others, false) => format!("And {others} others."),
        }));
    }
    lines
}

#[cfg(test)]
mod tests;
