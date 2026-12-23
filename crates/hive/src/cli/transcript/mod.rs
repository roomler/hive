//! `hive transcript`: the end of the conversation of a session, and `--follow` for what comes.
//!
//! ```text
//! (Older lines are not shown: --limit shows more, at most 1000 items.)
//! 2030-01-07T08:00:07Z  person
//! | Count the invoices of the sample shop.
//! 2030-01-07T08:00:28Z  agent, call 1 of a tool
//! | Bash {"command":"ls invoices"}
//! 2030-01-07T08:00:35Z  tool, the result of call 1
//! | invoice-001.txt
//! | invoice-002.txt
//! ```
//!
//! **What an agent wrote never looks like a line of Hive's.** The words of Hive stand at the first
//! column and hold nothing of the conversation (`hive_tui::transcript::words`). Every line of the
//! conversation stands behind the mark of `hive answer`, within the columns of the terminal, and a
//! control character, an escape of a terminal, a mark of direction or a hidden character in it
//! stands as its escape ([`show`]), but for a tab, which stands as blanks up to the next of every four
//! columns. Into a pipe the same is written, since what reads a pipe may show
//! it on a terminal.
//!
//! **Nothing is left out in silence.** The lines before the first one shown, the records of the
//! harness's own, a line that the harness is still writing, the rest of a long result, an image, a
//! line that the daemon does not know: each is said at its place. Where a session has no conversation
//! to read, the daemon's sentence says why and what to do, and the command ends with 4, so that no
//! script takes it for an empty one. With `--follow` it waits, and goes on once there is one.
//!
//! With `--json` the standard output holds the items as the contract writes them (`TranscriptItem`),
//! one on each line, whole as the daemon gave them, and nothing else. What there is to say beside
//! them goes to the standard error. An item that changed since comes again under its id, and takes the
//! place of the one before; the text says so in a line of its own.
//!
//! The session is named by its id, or by what a person sees of it on another surface ([`named`]). The
//! daemon refuses the command from a process of a session, and its sentence is printed as it says it.

pub mod follow;
mod named;
mod show;
pub mod wire;

#[cfg(test)]
mod tests;

use std::io::Write;
use std::time::Duration;

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::error::ErrorCode;
use hive_api::contract::live::RETRY_MS;
use hive_api::contract::query::TranscriptQuery;
use hive_api::contract::resource::Resource;
use hive_api::contract::transcripts::{TranscriptItem, TranscriptPage, TranscriptResetReason};
use hive_api::contract::views::{One, SessionState, SessionView};
use hive_core::id::SessionId;
use hive_tui::transcript::pages::{self, Piece, Whose};
use hive_tui::transcript::{stream, words};

use super::answer::terminal::{Own, Terminal};
use super::client::{Api, Client};
use super::code::Code;
use super::look::{self, Fault, Look};
use super::out::text::printable;
use super::out::{Gone, Out, shown};
use super::words::{Call, Command, Kind, Run, Value, Word};
use follow::{Follower, Given, Shows, Stands, is_busy};

/// The most items that `--limit` takes.
pub const ITEMS_MOST: u32 = 1000;

/// How often the newest page is asked for again where the transcript changed while its older pages
/// were read.
const AGAIN_MOST: usize = 3;

/// How often pages are asked for again where the daemon is busy, each [`RETRY_MS`] after the refusal.
pub const BUSY_MOST: u32 = 5;

/// The command. Its look is opened by the command itself, as that of `hive answer`: a line of the
/// table that the dispatcher opens a look for runs without a word of its own.
pub const COMMAND: Command = Command {
    name: "transcript",
    phase: 2,
    block: "B69",
    kind: Kind::Local,
    about: "The conversation of a session, and with --follow as it goes on.",
    words: &[
        Word {
            name: "<session>",
            value: Value::Text("session"),
            many: false,
            required: true,
            about: "The session, by its id, the last 8 characters or more of it, or the name of its run.",
        },
        Word {
            name: "--follow",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints each line as the harness writes it, until it is stopped.",
        },
        Word {
            name: "--agent",
            value: Value::Id("agent"),
            many: false,
            required: false,
            about: "Shows the conversation of this in-session worker of the session, by its id.",
        },
        Word {
            name: "--limit",
            value: Value::Count {
                least: 1,
                most: ITEMS_MOST,
            },
            many: false,
            required: false,
            about: "Shows this many items at the end, 50 where it is not given.",
        },
        Word {
            name: "--json",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints each item whole, as one line of JSON.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(run),
};

/// What is said where the daemon serves no conversations.
const NOT_SERVED: &str = "The daemon does not serve the conversations of sessions: it is of an earlier build than this command.";

/// Whose conversation, and how much of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wanted {
    /// Whose it is.
    pub whose: Whose,
    /// The items at its end.
    pub limit: u32,
}

fn run(call: &mut Call<'_, '_>) -> Code {
    match Client::find(call.home) {
        Ok(client) => act(call, &client, &Own, &crate::daemon::sources::pause),
        Err(error) => call.fault(&look::found(call.home, &error)),
    }
}

/// Runs the command against `api`, for the person at `terminal`, with `pause` between two
/// connections of the stream.
fn act(
    call: &mut Call<'_, '_>,
    api: &dyn Api,
    terminal: &dyn Terminal,
    pause: &dyn Fn(Duration),
) -> Code {
    let parsed = call.parsed;
    let look = match Look::open(api, None) {
        Ok(look) => look,
        Err(fault) => return call.fault(&fault),
    };
    let command = call.command();
    if let Some(newer) = look.newer() {
        let _ = writeln!(call.errors, "{command}: {newer}");
    }
    if !look.serves(Resource::Transcripts) {
        let _ = writeln!(call.errors, "{command}: {NOT_SERVED}");
        return Code::Version;
    }
    let session = match named::session(&look, parsed.one("<session>").unwrap_or_default()) {
        Ok(session) => session,
        Err(named::Not::Named(said, code)) => {
            let _ = writeln!(call.errors, "{command}: {said}");
            return code;
        }
        Err(named::Not::Asked(fault)) => return call.fault(&fault),
    };
    let wanted = Wanted {
        whose: Whose {
            session,
            // The engine held both words to what they take.
            agent: parsed.one("--agent").and_then(|agent| agent.parse().ok()),
        },
        limit: parsed
            .one("--limit")
            .and_then(|limit| limit.parse().ok())
            .unwrap_or(TranscriptQuery::DEFAULT),
    };
    let mut left = BUSY_MOST;
    let errors = &mut *call.errors;
    let mut again = |_: &Fault| {
        if left == BUSY_MOST {
            let most = u64::from(BUSY_MOST) * RETRY_MS / 1000;
            let _ = writeln!(
                errors,
                "{command}: The daemon is busy and is asked again, for {most} seconds at most."
            );
        }
        let more = left > 0;
        if more {
            left -= 1;
            pause(Duration::from_millis(RETRY_MS));
        }
        more
    };
    let end = match end_of(&look, &wanted, &mut again) {
        Ok(end) => end,
        Err(fault) => return call.fault(&fault),
    };
    let follows = parsed.flag("--follow");
    let mut printer = Printer::new(parsed.json(), terminal);
    if let Err(gone) = printer.end(&end, call.out, call.errors) {
        return ended(&gone, call.errors);
    }
    if !follows {
        return match shown(call.out.flush()) {
            Code::Done if end.unread.is_some() => Code::NotThere,
            // Less than was asked for was printed, and more stands there.
            Code::Done if end.stopped.is_some() => Code::Failed,
            code => code,
        };
    }
    if wanted.whose.agent.is_none()
        && let Some(state) = state_of(&look, session)
    {
        let _ = writeln!(call.errors, "{command}: {state}");
    }
    follow::follow(
        call.home,
        &wanted,
        Follower::after(&end),
        &mut Writes {
            printer,
            out: call.out,
            errors: call.errors,
        },
        pause,
    )
}

/// The end of a conversation, with as many items as are `wanted`. Where the transcript changed between
/// two of its pages, it is read again from its end. Where the daemon refuses a page as busy, `again`
/// waits and says whether to ask for that page once more.
///
/// # Errors
///
/// The fault of a page.
pub fn end_of(
    look: &Look<'_>,
    wanted: &Wanted,
    again: &mut dyn FnMut(&Fault) -> bool,
) -> Result<Piece, Fault> {
    let mut tries = 1;
    loop {
        match read(look, wanted, None, again) {
            Err(Fault::Refused { problem, .. })
                if problem.error == ErrorCode::CursorUnknown && tries < AGAIN_MOST =>
            {
                tries += 1;
            }
            end => return end,
        }
    }
}

/// The items that are `wanted` before the cursor `place`, or at the end, read once, with `again` as in
/// [`end_of`].
fn read(
    look: &Look<'_>,
    wanted: &Wanted,
    place: Option<TranscriptCursor>,
    again: &mut dyn FnMut(&Fault) -> bool,
) -> Result<Piece, Fault> {
    let path = stream::path(wanted.whose.session);
    pages::read(wanted.limit, place, |limit, before| {
        let params = pages::params(wanted.whose, limit, before);
        loop {
            match look.get::<TranscriptPage>("transcripts.get", &path, &params) {
                Ok(page) => return Ok(page.typed),
                Err(fault) if is_busy(&fault) && again(&fault) => {}
                Err(fault) => return Err(fault),
            }
        }
    })
}

/// What the event log knows of the session as the command begins to follow, so that a person who
/// sees nothing come knows whether a turn runs: a sentence for the standard error, or `None` where
/// there is nothing to say. It is no part of the conversation.
fn state_of(look: &Look<'_>, session: SessionId) -> Option<String> {
    let view = look
        .get::<One<SessionView>>("sessions.get", &format!("/v1/sessions/{session}"), &[])
        .ok()?
        .typed
        .item;
    let since = show::second(view.since);
    match view.state {
        SessionState::Running => Some(format!("The session is in a turn since {since}.")),
        SessionState::Waiting => Some(format!(
            "The session waits for an answer of the person since {since}."
        )),
        SessionState::Compacting => {
            Some(format!("The session shortens its context since {since}."))
        }
        SessionState::Ended => Some(format!(
            "The session ended at {since}: more comes only where it is taken up again."
        )),
        _ => None,
    }
}

/// Ends the command where its output failed: with 0 where its reader went.
fn ended(gone: &Gone, errors: &mut dyn Write) -> Code {
    if let Gone::Broken(error) = gone {
        let _ = writeln!(
            errors,
            "hive transcript: The output could not be written: {}.",
            printable(&error.to_string())
        );
    }
    gone.code()
}

/// The conversation that is followed, as the lines of the command.
struct Writes<'a, 'o, 't> {
    printer: Printer<'t>,
    out: &'a mut Out<'o>,
    errors: &'a mut dyn Write,
}

impl Writes<'_, '_, '_> {
    /// The code that the command ends with where its output failed.
    fn wrote(&mut self, written: Result<(), Gone>) -> Result<(), Code> {
        written.map_err(|gone| ended(&gone, self.errors))
    }

    fn note(&mut self, sentence: &str) -> Result<(), Code> {
        let written = self
            .printer
            .note(sentence, self.out, self.errors)
            .and_then(|()| self.out.flush());
        self.wrote(written)
    }
}

impl Shows for Writes<'_, '_, '_> {
    fn end(&mut self, end: &Piece) -> Result<(), Code> {
        let written = self.printer.end(end, self.out, self.errors);
        self.wrote(written)
    }

    fn lines(&mut self, given: Given, _: Option<&TranscriptCursor>) -> Result<(), Code> {
        let written = self.printer.more(&given, self.out, self.errors);
        self.wrote(written)
    }

    fn unread(&mut self, says: &str) -> Result<(), Code> {
        self.note(says)
    }

    fn readable(&mut self) -> Result<(), Code> {
        self.note(READABLE)
    }

    fn changed(&mut self, reason: TranscriptResetReason) -> Result<(), Code> {
        self.note(words::reset(reason))
    }

    fn say(&mut self, said: &str) -> Result<(), Code> {
        let _ = writeln!(self.errors, "hive transcript: {said}");
        Ok(())
    }
}

/// Writes a conversation: its items and what is to be said beside them.
pub struct Printer<'t> {
    json: bool,
    terminal: &'t dyn Terminal,
    calls: words::Calls,
    /// The records of the harness's own that came since the last item.
    passed: u64,
}

impl<'t> Printer<'t> {
    /// A printer for the person at `terminal`, or of JSON.
    pub fn new(json: bool, terminal: &'t dyn Terminal) -> Self {
        Self {
            json,
            terminal,
            calls: words::Calls::default(),
            passed: 0,
        }
    }

    /// Writes the end of a conversation, or why there is none.
    ///
    /// # Errors
    ///
    /// Where the output is not written.
    pub fn end(
        &mut self,
        end: &Piece,
        out: &mut Out<'_>,
        errors: &mut dyn Write,
    ) -> Result<(), Gone> {
        // The numbers of the calls count from here, and what came before has its own end.
        self.calls = words::Calls::default();
        self.passed = 0;
        if let Some(says) = &end.unread {
            return self.note(says, out, errors);
        }
        if let Some(says) = &end.held_back {
            self.note(says, out, errors)?;
        }
        if let Some(says) = &end.stopped {
            self.note(&stopped(says), out, errors)?;
        } else if end.older.is_some() {
            self.note(&older(), out, errors)?;
        }
        if let Some(passed) = words::passed(end.passed) {
            self.note(&passed, out, errors)?;
        }
        if end.items.is_empty() {
            self.note(EMPTY, out, errors)?;
        }
        for item in &end.items {
            self.item(item, Stands::Last, out)?;
        }
        out.flush()?;
        if let Some(unfinished) = words::unfinished(end.unfinished) {
            self.note(&unfinished, out, errors)?;
        }
        Ok(())
    }

    /// Writes what a frame gives, and before it how many records of the harness's own came since the
    /// last item. The records that come alone wait for the next one.
    ///
    /// # Errors
    ///
    /// Where the output is not written.
    pub fn more(
        &mut self,
        given: &Given,
        out: &mut Out<'_>,
        errors: &mut dyn Write,
    ) -> Result<(), Gone> {
        self.passed += u64::from(given.passed);
        // That older lines are not shown was said, and one of them that changed is still one.
        let lines = given.lines.iter();
        let mut lines = lines
            .filter(|line| !matches!(line.stands, Stands::Same | Stands::Before))
            .peekable();
        if lines.peek().is_none() {
            return Ok(());
        }
        if let Some(passed) = words::passed(std::mem::take(&mut self.passed)) {
            self.note(&passed, out, errors)?;
        }
        for line in lines {
            self.item(&line.item, line.stands, out)?;
        }
        out.flush()
    }

    /// Writes a sentence of Hive's: at its place in the text, or beside the items of JSON on the
    /// standard error. A sentence that the daemon gave is made printable, and is one line.
    ///
    /// # Errors
    ///
    /// Where the output is not written.
    pub fn note(
        &self,
        sentence: &str,
        out: &mut Out<'_>,
        errors: &mut dyn Write,
    ) -> Result<(), Gone> {
        let sentence = printable(sentence);
        if self.json {
            let _ = writeln!(errors, "hive transcript: {sentence}");
            return Ok(());
        }
        out.text(&format!("({sentence})\n"))
    }

    /// Writes an item, and where it stands where that is not after the others. In JSON the id of one
    /// that comes again says so.
    fn item(
        &mut self,
        item: &TranscriptItem,
        stands: Stands,
        out: &mut Out<'_>,
    ) -> Result<(), Gone> {
        if self.json {
            let item = serde_json::to_value(item)
                .map_err(|error| Gone::Broken(std::io::Error::other(error)))?;
            return out.json(&item);
        }
        // The width is asked for each item, since a person makes a window wider while they follow.
        let columns = self.terminal.size().map(|size| size.columns);
        out.text(&show::item(item, stands, &mut self.calls, columns))
    }
}

/// What is said once where a conversation reads again, and what stands printed still holds.
const READABLE: &str = "The conversation can be read again and goes on after the last line shown.";

/// What is said of a conversation that holds nothing to show.
const EMPTY: &str = "No line of the conversation stands here yet.";

/// That lines before the first one could not be read, and why, as the daemon says it.
fn stopped(says: &str) -> String {
    format!("Older lines stand before these and could not be read: {says}")
}

/// That lines before the first one are not shown, and how to see more of them.
fn older() -> String {
    format!("Older lines are not shown: --limit shows more, at most {ITEMS_MOST} items.")
}
