//! `hive transcript --follow`: each line of the conversation as the harness writes it, through a
//! daemon that restarts and into a pipe that may close.
//!
//! The connection is the one of `hive events --follow` (`cli/tui/stream.rs`), which takes an answer only
//! where it proves the nonce. [`Follower`] decides what each frame and each end of a connection
//! does, with no socket and no clock, and [`follow`] does it, for whatever shows the conversation
//! ([`Shows`]): the lines of the command, or the view of `hive tui`. Which end passes and is waited out, and
//! with which code any other ends the command, the follower of the events decides for both.
//!
//! - **From the page to the stream.** The first connection starts after the end that the command
//!   printed, and every later one after the last frame taken, so no line is missed and none comes
//!   twice.
//! - **An item that comes again** under its id takes the place of the one before. What is printed
//!   cannot be taken back, so it is printed again and says so, and one that holds what it held is
//!   not. Items are given again in a frame whose cursor leads no further. One of them that was not
//!   printed stands right after the item before it in the frame, where that one was, and is printed
//!   with a word on that. Else it is among the lines before those that were printed, and those are not
//!   shown.
//! - **A transcript that changed.** A `transcript_reset` says that what stands printed no longer
//!   does: the command says why, prints the end of the conversation as it stands now, and connects
//!   again after that end.
//! - **No conversation to read.** The daemon's sentence is printed once, and the stream stays open.
//!   Where lines were printed before, they stand, and the stream goes on after them once the
//!   transcript reads again, which is said. Else the end of the conversation is printed once there is one. A stream that was opened with no cursor, since
//!   there was nothing to read, and that then gives lines, began at the end of a file that came in
//!   between: its end is printed as well.
//! - **A daemon that stops or restarts** is waited out as `hive events --follow` waits it out: said
//!   once as gone and once as back, on the standard error. A cursor names a place in the harness's own
//!   file, so what the harness wrote while no daemon ran is printed then.
//! - **A pipe that closes** ends the command with 0 at its next write, and **Ctrl-C** ends the
//!   process as the system ends it.
//! - **A reader that falls behind** holds one read of the connection back, and the daemon keeps
//!   nothing for it.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, SyncSender};
use std::time::Duration;

use hive_api::contract::cursor::TranscriptCursor;
use hive_api::contract::error::ErrorCode;
use hive_api::contract::transcripts::{
    TranscriptFrame, TranscriptItem, TranscriptResetReason, VIEWERS_MOST,
};
use hive_tui::cockpit::Connection;
use hive_tui::cockpit::inputs::Gone as Dropped;
use hive_tui::transcript::pages::Piece;
use hive_tui::transcript::stream;

use super::super::client::Client;
use super::super::code::Code;
use super::super::events::follow::{self as events, Ended, RETRY_MS};
use super::super::look::{self, Fault, Look};
use super::super::tui::stream::{Sink, Stream};
use super::{Wanted, end_of};

/// What is said once where a stream that was open ended.
pub const GONE: &str = "The daemon went: the conversation goes on once it is back.";

/// What is said once where the stream goes on.
pub const BACK: &str =
    "The daemon answers again: the conversation goes on after the last line shown.";

/// Whatever shows a conversation that is followed. Each gives the code that the following ends with
/// where nobody takes what is shown any more.
pub trait Shows {
    /// Shows the end of the conversation in the place of what was shown.
    ///
    /// # Errors
    ///
    /// Where nobody takes it, as in each method.
    fn end(&mut self, end: &Piece) -> Result<(), Code>;

    /// Shows lines that the harness wrote, up to `place`.
    fn lines(&mut self, given: Given, place: Option<&TranscriptCursor>) -> Result<(), Code>;

    /// Says why the conversation cannot be read now, as the daemon says it. What is shown stands.
    fn unread(&mut self, says: &str) -> Result<(), Code>;

    /// Says that it can be read again, and that what is shown still stands.
    fn readable(&mut self) -> Result<(), Code>;

    /// Says that what is shown no longer stands. Its end comes next.
    fn changed(&mut self, reason: TranscriptResetReason) -> Result<(), Code>;

    /// Says of the daemon what is no part of the conversation: that it went ([`GONE`]), that it is
    /// back ([`BACK`]), or what is wrong.
    fn say(&mut self, said: &str) -> Result<(), Code>;

    /// Says where it has words of its own for a conversation that the daemon does not know, and
    /// whether it has: else the daemon's are said.
    ///
    /// # Errors
    ///
    /// Where nobody takes it.
    fn unknown(&mut self) -> Result<bool, Code> {
        Ok(false)
    }

    /// Takes the stream that was opened, so that it can be ended from elsewhere. Gives `false` where
    /// nobody follows it any more.
    fn holds(&mut self, _: &Arc<Stream>) -> bool {
        true
    }

    /// Whether nobody follows it any more, which is asked before each connection: while no daemon
    /// runs there is no stream to end.
    fn over(&self) -> bool {
        false
    }
}

/// What happened, for the follower.
pub enum Step {
    /// A frame came.
    Frame(TranscriptFrame),
    /// The end of the conversation was printed anew.
    Printed(Piece),
    /// The daemon could not be asked, for its stream or for the end of the conversation.
    NotOpened(Fault),
    /// The connection ended.
    Ended(Ended),
}

/// Where an item stands among those that were shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stands {
    /// After them all.
    Last,
    /// In the place of the one of its id.
    Again,
    /// Where it stands already, as it is.
    Same,
    /// Right after the item before it in its frame.
    Among,
    /// Among the lines before them, which are not shown.
    Before,
}

/// An item of a frame.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    /// The item.
    pub item: TranscriptItem,
    /// Where it stands.
    pub stands: Stands,
}

/// What a frame gives.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Given {
    /// Its items.
    pub lines: Vec<Line>,
    /// The records of the harness's own that came with them.
    pub passed: u32,
    /// Whether they are given again: the frame leads no further than the one before.
    pub again: bool,
}

/// What the follower does next.
#[derive(PartialEq, Eq, Debug)]
pub enum Do {
    /// Shows what a frame gives.
    Print(Given),
    /// Says why the conversation cannot be read now.
    Unread(String),
    /// Says that it can be read again.
    Readable,
    /// Says that what is shown no longer stands, and why.
    Changed(TranscriptResetReason),
    /// Says a sentence about the daemon.
    Say(String),
    /// Leaves the connection, shows the end of the conversation as it stands now, and connects again.
    Load,
    /// Waits [`RETRY_MS`] and asks again.
    Again,
    /// Ends the command.
    End(Code),
}

/// The state of a follower.
pub struct Follower {
    /// The cursor after the last line taken.
    place: Option<TranscriptCursor>,
    /// The items that were printed since the end was printed last, by their ids, each with the
    /// digest of what it held.
    held: BTreeMap<String, u64>,
    /// Why there is no conversation to read, as the daemon said it last.
    unread: Option<String>,
    /// Whether an end of the conversation was printed that still stands. Where none was, as there was
    /// nothing to read, the stream has given no end either once it has caught up.
    page: bool,
    /// Whether what stands printed no longer does, and its end is to be printed anew.
    owes: bool,
    /// Whether that end is owed because the stream gave a conversation of which no page was printed.
    found: bool,
    /// Why the page gave nothing though the stream did. That is said once, and waited out.
    stuck: Option<String>,
    /// What was said of a daemon that is busy, until it answers.
    busy: Option<String>,
    /// What an end of a connection does: the follower of the events, which takes no frame here.
    link: events::Follower,
}

impl Follower {
    /// A follower that goes on after `end`, which was printed.
    pub fn after(end: &Piece) -> Self {
        let mut follower = Self {
            place: None,
            held: BTreeMap::new(),
            unread: None,
            page: false,
            owes: false,
            found: false,
            stuck: None,
            busy: None,
            link: events::Follower::new(None, false),
        };
        follower.printed(end);
        follower
    }

    /// A follower that shows the end first, and waits a daemon out that does not run.
    pub fn owing() -> Self {
        let mut follower = Self::after(&Piece::default());
        follower.owes = true;
        follower.link.on(events::Step::Opened);
        follower
    }

    /// The cursor that the next connection starts after.
    pub fn place(&self) -> Option<&TranscriptCursor> {
        self.place.as_ref()
    }

    /// Whether the end of the conversation is to be printed before the next connection.
    pub fn owes(&self) -> bool {
        self.owes
    }

    /// Whether `end` says no more than what was said already: the page still gives nothing, for the
    /// same reason, though the stream does.
    pub fn says_nothing_new(&self, end: &Piece) -> bool {
        self.stuck.is_some() && self.stuck == end.unread
    }

    /// Takes the end that was printed as what it holds.
    fn printed(&mut self, end: &Piece) {
        let found = std::mem::take(&mut self.found);
        self.stuck = end.unread.clone().filter(|_| found);
        self.place.clone_from(&end.newer);
        self.unread.clone_from(&end.unread);
        self.page = end.unread.is_none();
        self.held = end.items.iter().map(held).collect();
        self.owes = false;
    }

    /// Where each of the items of a frame stands. They are given `again` where the frame leads no
    /// further.
    fn given(&mut self, items: Vec<TranscriptItem>, passed: u32, again: bool) -> Given {
        // Whether the item before it in the frame was shown.
        let mut after = false;
        let mut lines = Vec::with_capacity(items.len());
        for item in items {
            let (id, digest) = held(&item);
            let stands = match self.held.get(&id) {
                Some(before) if *before == digest => Stands::Same,
                Some(_) => Stands::Again,
                None if !again => Stands::Last,
                None if after => Stands::Among,
                None => Stands::Before,
            };
            after = stands != Stands::Before;
            if after {
                self.held.insert(id, digest);
            }
            lines.push(Line { item, stands });
        }
        Given {
            lines,
            passed,
            again,
        }
    }

    /// What it does on `step`.
    pub fn on(&mut self, step: Step) -> Vec<Do> {
        match step {
            Step::Frame(frame) => self.frame(frame),
            Step::Printed(end) => {
                self.printed(&end);
                let mut done = self.linked(events::Step::Opened);
                if self.stuck.is_some() {
                    // The stream would lead to the same page at once.
                    done.push(Do::Again);
                }
                done
            }
            Step::NotOpened(fault) if is_busy(&fault) => {
                let says = fault.sentence();
                self.busy(says, events::Step::NotOpened(fault))
            }
            Step::Ended(Ended::Refused(503)) => {
                self.busy(busy(), events::Step::Ended(Ended::Refused(503)))
            }
            Step::NotOpened(fault) => self.lost(events::Step::NotOpened(fault)),
            Step::Ended(ended) => self.lost(events::Step::Ended(ended)),
        }
    }

    /// What it does where the daemon runs and is busy: it says so once and not that the daemon went,
    /// and asks again.
    fn busy(&mut self, says: String, step: events::Step) -> Vec<Do> {
        let mut done = self.linked(step);
        done.retain(|done| !matches!(done, Do::Say(_)));
        if self.busy.as_ref() != Some(&says) {
            done.insert(0, Do::Say(says.clone()));
            self.busy = Some(says);
        }
        done
    }

    /// What it does where the daemon does not answer. One that was busy before has gone since.
    fn lost(&mut self, step: events::Step) -> Vec<Do> {
        let mut done = self.linked(step);
        if self.busy.take().is_some() && done == [Do::Again] {
            done.insert(0, Do::Say(GONE.to_owned()));
        }
        done
    }

    /// What an open or an end of a connection does, in the words of a conversation.
    fn linked(&mut self, step: events::Step) -> Vec<Do> {
        if matches!(step, events::Step::Opened) {
            self.busy = None;
        }
        self.link
            .on(step)
            .into_iter()
            .filter_map(|done| match done {
                events::Do::Say(said) if said == events::GONE => Some(Do::Say(GONE.to_owned())),
                events::Do::Say(said) if said == events::BACK => Some(Do::Say(BACK.to_owned())),
                events::Do::Say(said) => Some(Do::Say(said)),
                events::Do::Again(_) => Some(Do::Again),
                events::Do::End(code) => Some(Do::End(code)),
                events::Do::Print(_) => None,
            })
            .collect()
    }

    /// What it does with a frame.
    fn frame(&mut self, frame: TranscriptFrame) -> Vec<Do> {
        match frame {
            TranscriptFrame::Retry => self.linked(events::Step::Opened),
            TranscriptFrame::Alive => Vec::new(),
            TranscriptFrame::Unread(unread) => {
                if self.unread.as_ref() == Some(&unread.says) {
                    return Vec::new();
                }
                self.unread = Some(unread.says.clone());
                self.stuck = None;
                vec![Do::Unread(unread.says)]
            }
            TranscriptFrame::Reset(reset) => self.load(reset.reason),
            // Lines of a conversation of which no end was printed: the stream began at the end of a
            // file that came after the page said that there is none.
            TranscriptFrame::Appended(_) | TranscriptFrame::CaughtUp(_) if !self.page => {
                self.found = true;
                let mut done = self.load(TranscriptResetReason::Found);
                if self.stuck.is_some() {
                    done.retain(|done| matches!(done, Do::Load));
                }
                done
            }
            TranscriptFrame::CaughtUp(caught_up) => {
                self.place = Some(caught_up.cursor);
                // It comes once more after a time in which the transcript could not be read.
                match self.unread.take() {
                    Some(_) => vec![Do::Readable],
                    None => Vec::new(),
                }
            }
            TranscriptFrame::Appended(appended) => {
                let again = self.place.as_ref() == Some(&appended.cursor);
                self.place = Some(appended.cursor);
                vec![Do::Print(self.given(
                    appended.items,
                    appended.passed,
                    again,
                ))]
            }
        }
    }

    /// Says why what stands printed no longer does, and prints its end anew.
    fn load(&mut self, reason: TranscriptResetReason) -> Vec<Do> {
        self.owes = true;
        self.unread = None;
        vec![Do::Changed(reason), Do::Load]
    }
}

/// The id of an item and a digest of what it holds, so that the follower knows an item that changed and
/// keeps no text.
fn held(item: &TranscriptItem) -> (String, u64) {
    let mut hasher = DefaultHasher::new();
    // An item of the contract is always written.
    serde_json::to_string(item).ok().hash(&mut hasher);
    (item.id.as_str().to_owned(), hasher.finish())
}

/// Whether `fault` is the refusal of a daemon that is busy, which another try later may pass.
pub(super) fn is_busy(fault: &Fault) -> bool {
    matches!(fault, Fault::Refused { status: 503, problem, .. } if problem.error == ErrorCode::Busy)
}

/// Why the daemon may refuse the stream of a conversation with `503`.
fn busy() -> String {
    format!("The daemon is busy: it follows at most {VIEWERS_MOST} conversations at once.")
}

/// What the thread of a connection hands the follower.
enum Came {
    Frames(Vec<TranscriptFrame>),
    Ended(hive_tui::cockpit::Ended),
}

/// The sink of the thread of a connection. It holds one read at a time, so a slow reader of the
/// output slows the connection and fills no memory.
struct Post(SyncSender<Came>);

impl Sink<TranscriptFrame> for Post {
    fn frames(&self, _: Connection, frames: Vec<TranscriptFrame>) -> Result<(), Dropped> {
        self.0.send(Came::Frames(frames)).map_err(|_| Dropped)
    }

    fn ended(&self, _: Connection, how: hive_tui::cockpit::Ended) -> Result<(), Dropped> {
        self.0.send(Came::Ended(how)).map_err(|_| Dropped)
    }
}

/// Where the follower goes after what it did.
enum Next {
    /// On with the connection.
    On,
    /// To the end of the conversation, and then to a new connection, with no wait.
    Load,
    /// To a new connection, after the wait.
    Again,
    /// To the end of the command.
    End(Code),
}

/// Follows the conversation that is `wanted` from the daemon of `home`, as `follower` decides, showing it on
/// `shows`, and waits with `pause` between two tries. It gives the code that the command ends with.
pub fn follow(
    home: &Path,
    wanted: &Wanted,
    mut follower: Follower,
    shows: &mut dyn Shows,
    pause: &dyn Fn(Duration),
) -> Code {
    let mut number = 0_u64;
    loop {
        number += 1;
        if shows.over() {
            return Code::Done;
        }
        match turn(home, wanted, number, &mut follower, shows) {
            Next::End(code) => return code,
            Next::Again => pause(Duration::from_millis(RETRY_MS)),
            Next::On | Next::Load => {}
        }
    }
}

/// One connection of [`follow`]: the end of the conversation first where it is owed, then the stream
/// until the follower goes elsewhere.
fn turn(
    home: &Path,
    wanted: &Wanted,
    number: u64,
    follower: &mut Follower,
    shows: &mut dyn Shows,
) -> Next {
    // The first connection follows the look that gave the end. Every other finds the daemon again,
    // which may have restarted at another port and speak another version of the API.
    let owes = follower.owes();
    if number > 1 || owes {
        let found = looked(home, |look| {
            if owes {
                // The follower itself waits a busy daemon out, for as long as it takes.
                end_of(look, wanted, &mut |_| false).map(Some)
            } else {
                Ok(None)
            }
        });
        let step = match found {
            Err(fault) => Some(Step::NotOpened(fault)),
            Ok(None) => None,
            Ok(Some(end)) => {
                if !follower.says_nothing_new(&end)
                    && let Err(code) = shows.end(&end)
                {
                    return Next::End(code);
                }
                Some(Step::Printed(end))
            }
        };
        if let Some(step) = step {
            match act(follower, step, shows) {
                Next::On => {}
                next => return next,
            }
        }
    }
    let target = stream::target(wanted.whose.session, wanted.whose.agent, follower.place());
    let opened = Stream::open::<TranscriptFrame>(home, &target, follower.place());
    let (stream, reader) = match opened {
        Ok(opened) => opened,
        Err(asked) => {
            // The look before it found the daemon, and the next one says what is wrong with it.
            let ended = Ended::of(hive_tui::cockpit::Ended::Refused(asked));
            return act(follower, Step::Ended(ended), shows);
        }
    };
    let (sender, came) = mpsc::sync_channel(1);
    let _reads = stream.follow(reader, Connection(number), Post(sender));
    let stream = Arc::new(stream);
    if !shows.holds(&stream) {
        stream.shut();
        return Next::End(Code::Done);
    }
    let next = loop {
        let steps = match came.recv() {
            Ok(Came::Frames(frames)) => frames.into_iter().map(Step::Frame).collect(),
            Ok(Came::Ended(how)) => vec![why(home, wanted, Ended::of(how))],
            Err(_) => vec![Step::Ended(Ended::Closed)],
        };
        let went = steps
            .into_iter()
            .map(|step| act(follower, step, shows))
            .find(|next| !matches!(next, Next::On));
        if let Some(next) = went {
            break next;
        }
    };
    stream.shut();
    next
}

/// Asks the daemon of `home`, which is found anew each time.
pub(super) fn looked<T>(
    home: &Path,
    ask: impl FnOnce(&Look<'_>) -> Result<T, Fault>,
) -> Result<T, Fault> {
    let client = Client::find(home).map_err(|error| look::found(home, &error))?;
    ask(&Look::open(&client, None)?)
}

/// The end of a connection. A stream that is refused gives its status alone, so a page is asked for
/// once: where that is refused too, the sentence of the daemon says why and what to do.
pub(super) fn why(home: &Path, wanted: &Wanted, ended: Ended) -> Step {
    if !matches!(ended, Ended::Refused(status) if status != 503) {
        return Step::Ended(ended);
    }
    let one = Wanted {
        limit: 1,
        ..*wanted
    };
    match looked(home, |look| end_of(look, &one, &mut |_| false)) {
        Err(fault @ Fault::Refused { .. }) => Step::NotOpened(fault),
        _ => Step::Ended(ended),
    }
}

/// Does what the follower decides on `step`, until it goes elsewhere.
fn act(follower: &mut Follower, step: Step, shows: &mut dyn Shows) -> Next {
    if matches!(&step, Step::NotOpened(Fault::Refused { status: 404, .. }))
        && shows.unknown() != Ok(false)
    {
        return Next::End(Code::NotThere);
    }
    for done in follower.on(step) {
        let shown = match done {
            Do::Print(given) => shows.lines(given, follower.place()),
            Do::Unread(says) => shows.unread(&says),
            Do::Readable => shows.readable(),
            Do::Changed(reason) => shows.changed(reason),
            Do::Say(said) => shows.say(&said),
            Do::Load => return Next::Load,
            Do::Again => return Next::Again,
            Do::End(code) => return Next::End(code),
        };
        if let Err(code) = shown {
            return Next::End(code);
        }
    }
    Next::On
}
