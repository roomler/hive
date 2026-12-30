//! The cockpit: what it does with each thing that comes, and when it wakes.
//!
//! [`Cockpit`] holds no socket, no terminal and no clock. The binary hands it what came (a key, a
//! new size, the answers of a load, the news of the stream, which holds the end of a connection)
//! with the time, and does the [`Effect`]s it gives back. [`drive`] is that loop: it waits on one
//! channel ([`inputs`]) until the next timer of the cockpit is due, and on nothing else. So the
//! cockpit wakes for a key, a news or a load, and once a minute when nothing changes, or every few
//! seconds while an answer is on its way. A test drives it by hand on a simulated clock.
//!
//! The rules:
//!
//! - **One load at a time.** The news of the stream marks what its frames changed ([`Stale::mark`],
//!   folded in [`crate::live::News`]). A load
//!   starts at once where none ran for [`RELOAD_GAP_MS`], else when that gap has passed, and takes
//!   everything that was marked meanwhile. So a burst of events, as forty cards that all work at
//!   once, gives a frame every [`RELOAD_GAP_MS`] at most, and a quiet stream gives none.
//! - **A frame only on a change.** A load, a key or the minute makes a new page; the screen is
//!   drawn where the page or the view changed, and then writes only the cells that changed.
//! - **The minute.** The page stands for the time of the answers and the time since they came, the
//!   daemon's time, and is made again at each whole minute of it ([`crate::page`]), so the head never
//!   stands a minute behind the figures. A new day in the zone of the
//!   installation makes the lists stale, so today's cost and the runs that ended today load again.
//!   The binary waits on the monotonic clock for as long as the wall clock says is left, so a tick
//!   is taken late by what the wall clock ran ahead of the monotonic one during that wait. Where
//!   that is more than [`SLEEP_MS`], the node slept and the stream lived through it: the lists
//!   load again, as after a break, and the time of the page is anchored anew. The tick is set
//!   again at each tick and each load, so the check starts again at each of them, and at each wake
//!   of the binary, which reckons its next wait from the wall clock again. The binary waits a
//!   minute at most ([`WAIT_MOST_MS`]) and then asks the cockpit again what is due. The cockpit
//!   keeps the latest time that it was given, and a time earlier than that by more than that
//!   longest wait, on any call, an input or a wake alike, is a wall clock set back: it fires every
//!   timer at once, a far one too, once and never again before its time, forgets a time of the last
//!   load that lies ahead, and loads the lists again, so that the head stands for a minute at most.
//!   Where no clock is set back, a timer far away by design fires at its time.
//! - **The stream.** It connects after the first load, after the cursor of that load, and again
//!   [`RETRY_MS`] after it ended, from its [`Position`]. Every connection has a number
//!   ([`Connection`]), and its frames and its end come with it: the cockpit takes only what is of
//!   the connection that it follows now, so nothing of a connection that it gave up for a new one
//!   moves it. The frames of a connection are taken from its first frame, `retry`, on. A `reset`
//!   makes everything stale. A burst of frames comes as one news, and `: alive` as none
//!   ([`inputs`]). The first frame of a connection that follows a break loads the lists again, so
//!   that the time of the page is anchored anew: the waits of the cockpit stop while the node
//!   sleeps, and a sleep breaks the stream.
//! - **An answer on its way.** How far an answer came on its way to its session changes with no event, so
//!   while the inbox holds one that may still change, the cockpit asks the inbox alone again: every two
//!   seconds for the first half minute after the answer, then every ten. One timer serves every item, set
//!   anew at each read of the inbox. Such a load brings no time for the page to go on from, and no new page
//!   where the inbox is as it was. Where one gets no answer the rows stand, and the lists are asked after
//!   [`RETRY_MS`]: they say whether the daemon is away or the inbox alone does not answer.
//! - **Trouble.** Where the daemon gives no answer, the page stays, the head says why ([`why`]),
//!   and the load is tried again after [`RETRY_MS`]: a daemon that restarts for an update does not
//!   close the cockpit. Where the stream cannot connect, or a connection ends without one frame,
//!   the head says so until a connection gives its first frame: a stream that gives nothing is
//!   said, in the cockpit's own words with the time since the lists of the page were answered
//!   ([`SILENT`]), and renewed each minute: a tree or the uses that load later do not make the
//!   page new. So a page that cannot be made new never looks live.
//! - **What became of a call.** A call of an extension has a place of its own on the screen, under
//!   the words that name it: that it waits ([`WAITING`]), that it is on its way ([`GOING`]), then
//!   what the daemon said to it, whole. It stands until the next key of the person, whatever is
//!   loaded meanwhile, and the trouble of a load has the head. Of more than one, that which the
//!   person has to see to stands first, the frame says how many more there are, and a key takes
//!   away the one that stood alone, so that no answer takes the words of another from the screen.
//!   While a question is open they wait behind it, so that no answer covers what the person is
//!   about to answer. A call that the daemon may have read
//!   and that got no answer is unknown, and never said to have failed or not to be sent
//!   ([`UNKNOWN`]). A person who quits while a call has no answer is told so: the cockpit leaves
//!   once the daemon took it, and a second quit leaves at once ([`leaving`]). A quit shows words that
//!   the person has to see to and has not seen, and stays with them. What a second one leaves unseen
//!   is said on the terminal, as every call with no answer is ([`Cockpit::unseen`]).
//! - **A question is read before it is answered.** A panel of an extension takes no key that was read
//!   sooner than [`SETTLE_MS`] after the end of the frame that first showed its question, or that
//!   followed the last key that it passed over, but the two that leave it. A key carries the time at
//!   which it was read from the terminal, so a frame that takes long makes no early key a late one.
//!   A window too small for the page shows no question, so the wait begins once it is large enough,
//!   and it begins again with every new size. A panel that moves its lines takes its keys before all
//!   of them were on a frame, and holds back its answers itself ([`crate::extend::Panel::moves`]). The
//!   wait begins again at the end of the frame with which it has shown them all, so that no key that
//!   was typed ahead of the last line answers it. A key that is passed over does nothing by itself, but
//!   the panel hears of it ([`crate::extend::Panel::passed`]), as it may correct a choice, and
//!   it hears of a paste that it does not take as text in the same way. A key that has no name
//!   ([`Key::Other`]) is a key to a panel as any other is, and does nothing on the page.
//! - **A field of a conversation says itself what becomes of its calls**, so they have no place of their own on
//!   the screen. Of one that was closed meanwhile an end that the person has to see to is said as of every
//!   call. Words that were typed and not sent stay with the conversation until the cockpit is left, and a
//!   person who quits while there are such is told so once ([`unsent`]).
//! - **The narrowing.** A new choice makes everything stale, connects the stream again after the
//!   load of the new choice, and is remembered by the binary for the next start. A load that was
//!   under way for the choice before is passed over.

pub mod inputs;

use std::io;
use std::sync::mpsc::RecvTimeoutError;

use hive_api::contract::command::Accepted;
use hive_api::contract::cursor::Cursor;
use hive_api::contract::live::RETRY_MS;
use hive_api::contract::query::ProjectSet;
use hive_core::clock::{Clock, Timers};
use hive_core::time::Timestamp;

use crate::draw::{Drawn, Screen, Shown};
use crate::extend::{Ask, Extension, Said};
use crate::live::{Broken, News, Position};
use crate::load::{Asked, Inbox, Loaded, Stale};
use crate::page::Page;
use crate::page::words::since;
use crate::page::zone::{Zone, next_tick};
use crate::transcript::hand::{Handed, Number, Talk};
use crate::transcript::pages::Whose;
use crate::view::keys::{self, Command, Key};
use crate::view::{Overlay, Step, View};

/// The least time between the starts of two loads that the stream asked for: the frame budget of
/// live updates, at most four frames a second.
pub const RELOAD_GAP_MS: u64 = 250;

/// The budget of the start: the first frame is drawn within this many milliseconds of the start
/// of the cockpit, its first load from a daemon on the same node among them. CI holds five times
/// it on each change, and the nightly lane holds it and fails on a regression of a fifth. Both
/// hold it by the timeout of a channel, and never by reading the clock.
pub const START_BUDGET_MS: u64 = 200;

/// The budget of one frame of forty cards on a screen of 200 columns and 50 rows: the page made
/// from the answers, and drawn. It is held as [`START_BUDGET_MS`] is.
pub const FRAME_BUDGET_MS: u64 = 10;

/// How far the wall clock may run ahead of the monotonic one since the last tick of the minute or
/// the last load, a few seconds: where it ran ahead by strictly more, the cockpit takes it for a
/// sleep of the node and loads again, as after a break of the stream. With the daemon on the same
/// node over loopback, a sleep stops both sides and the connection lives on. The web shell holds
/// the same figure, `SLEEP_MS` of its clock (B17), so that both cockpits tell a sleep alike.
pub const SLEEP_MS: u64 = 5_000;

/// How long no key may come after a panel of an extension was drawn before it takes one: a key before
/// that is passed over, and the wait starts again with a new frame after it. Esc and Ctrl+C leave at once. It is longer
/// than the letters of a paste stand apart, and those of a person who types, and about as long as a
/// person takes to read a question. So neither a paste that a terminal gives as keys nor a word typed
/// into the wrong window, whose letter opened the question, answers it with what comes after that
/// letter, however long it is. And it is longer than a keyboard takes until it repeats a key that is
/// held down, up to 660 ms on some desktops, so that such a key does not answer what it opened.
pub const SETTLE_MS: u64 = 750;

/// The longest that [`drive`] waits for a timer before it asks the cockpit again what is due, a
/// minute. So the cockpit is given a time at least once a minute, and a time earlier than the
/// latest that it was given by more than this is a wall clock set back, whether it comes with an
/// input or with a wake: the cockpit takes what was due at once and loads the lists again, and a
/// clock set back leaves the head standing for a minute at most.
pub const WAIT_MOST_MS: u64 = 60_000;

/// What comes to the cockpit.
pub enum Input {
    /// A key, pressed or repeated, and when it was read from the terminal.
    Key(Key, Timestamp),
    /// A pasted text, which is no key.
    Paste(String),
    /// The terminal has this many columns and rows now.
    Resize {
        /// The columns.
        width: u16,
        /// The rows.
        height: u16,
    },
    /// What the load whose answers come next read of the inbox. A load that did not ask it hands
    /// nothing here, and the inbox read before stands.
    Inbox(Box<Inbox>),
    /// The answers of a load, merged into those before, or why there are none.
    Loaded(Box<Result<Loaded, Asked>>),
    /// What came on a connection of the stream since its last news, folded, and how it ended
    /// where it did.
    Stream(Connection, News),
    /// What came for the conversation that was opened with this number.
    Conversation(Number, Handed),
    /// A call that an extension asked for goes to the daemon now. Until then none of it was sent.
    Going {
        /// What the call does, as the extension named it ([`Ask::what`]).
        what: String,
    },
    /// The answer to the read of this number, or why there is none.
    Read(Reading, Result<Vec<u8>, Asked>),
    /// The daemon took a command that an extension asked for. It comes right before [`Input::Answered`].
    Recorded {
        /// What the call does, as the extension named it ([`Ask::what`]).
        what: String,
        /// The event that records it.
        accepted: Accepted,
    },
    /// The API answered a call that an extension asked for.
    Answered {
        /// What the call does, as the extension named it ([`Ask::what`]).
        what: String,
        /// That the daemon took it, or how it ended instead.
        answer: Result<(), Undone>,
    },
}

/// How a call of an extension ended that the daemon is not known to have taken, each with why, in
/// words that end without a stop.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Undone {
    /// Nothing of it went to the daemon.
    NotSent(String),
    /// The daemon refused it with this status, and did nothing of it.
    Refused(u16, String),
    /// The daemon did nothing of it, since something changed under it.
    Conflict(String),
    /// The daemon may have read it, and so may have taken it.
    NotKnown(String),
}

/// The number of a connection of the stream, which the cockpit gives as it asks for it, one more
/// for each. Its frames and its end come with it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Connection(pub u64);

/// The number of a read of a panel, of an extension or of a field, one more for each.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Reading(pub u64);

/// Why a connection of the stream ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ended {
    /// The daemon closed it, as at its stop.
    Closed,
    /// Nothing came on it for [`crate::live::SILENT_MOST_MS`].
    Silent,
    /// The connection was not made, or the daemon refused it.
    Refused(Asked),
    /// What came is not the stream of the contract.
    Broken(Broken),
}

/// What the cockpit asks of the binary.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Effect {
    /// Draw a frame.
    Draw,
    /// Load what is stale, narrowed so, and hand the answers back as [`Input::Loaded`].
    Load {
        /// What is stale.
        stale: Stale,
        /// The chosen projects, none for all.
        narrowing: ProjectSet,
    },
    /// Connect the stream, ending the connection before, and hand its frames and its end back
    /// with its number.
    Stream {
        /// The number of the connection.
        connection: Connection,
        /// The chosen projects, none for all.
        narrowing: ProjectSet,
        /// The cursor to name as `after` where no frame was taken: that of the oldest answer
        /// that the page holds.
        after: Cursor,
        /// The cursor of the last frame taken, sent as `Last-Event-ID`.
        last: Option<Cursor>,
    },
    /// Remember this choice of projects for the next start.
    Remember(ProjectSet),
    /// Read a conversation, and hand what comes back as [`Input::Conversation`].
    Talk(Talk),
    /// Make a call of the API that an extension asked for, and hand back [`Input::Going`] as it goes
    /// and [`Input::Answered`]. It waits behind no load.
    Ask(Ask),
    /// Ask this route with `GET` for the open panel, an extension or the field of a conversation, and hand back
    /// [`Input::Read`] with the number. It waits behind no load.
    Read(Reading, String),
    /// Leave, restoring the terminal.
    Quit,
}

/// A timer of the cockpit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Timer {
    /// The next whole minute.
    Minute,
    /// The next load that the stream asked for.
    Reload,
    /// The next connection of the stream.
    Reconnect,
    /// The next try of a load that got no answer.
    Retry,
    /// The next load of the lists after one whose read of the inbox failed.
    Inbox,
    /// The next read of the inbox alone, while an answer is on its way.
    Answers,
}

impl Timer {
    /// Every timer of the cockpit.
    const ALL: [Self; 6] = [
        Self::Minute,
        Self::Reload,
        Self::Reconnect,
        Self::Retry,
        Self::Inbox,
        Self::Answers,
    ];
}

/// Where the stream stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Link {
    /// It connects after the next load: at the start, and after a new choice of projects.
    Wanted,
    /// A connection was asked for: its frames are taken from its first frame, `retry`, on.
    Opening,
    /// A connection gives its frames.
    Open,
    /// The connection ended, and the next one comes at [`Timer::Reconnect`].
    Waiting,
}

/// What became of the last call of an extension, or why a key did nothing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Outcome {
    /// What the call does, or nothing for a key that did nothing.
    pub what: String,
    /// What is said of it.
    pub said: String,
    /// Whether the person has to see to it: it was refused, or it is not known.
    pub bad: bool,
    /// How many calls more have words behind it, each of which a key brings up: what became of them,
    /// or that they have no answer yet.
    pub more: usize,
}

impl Outcome {
    /// Words with none behind them.
    fn of(what: &str, said: &str, bad: bool) -> Self {
        Self {
            what: what.to_owned(),
            said: said.to_owned(),
            bad,
            more: 0,
        }
    }

    /// Whether the call has no answer yet.
    fn pends(&self) -> bool {
        self.said == WAITING || self.said == GOING
    }
}

/// Who reads a route after a call, beside the panels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Reader {
    /// The extension at this place.
    Extension(usize),
    /// The field of this conversation.
    Field(Whose),
    /// A field that is gone. The one that its conversation has now asked for nothing.
    Nobody,
}

/// How far the keys rested since a panel of an extension asked its question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Rest {
    /// No such panel is open.
    NotAsked,
    /// The question, or the panel after a key that it passed over, is on no frame yet.
    Undrawn,
    /// The frame that shows it was drawn by this time.
    Since(Timestamp),
}

/// What is wrong, by where it came from. The head says the first of them.
#[derive(Default)]
struct Troubles {
    /// The last load got no answer.
    load: Option<String>,
    /// The stream cannot connect, or gives nothing.
    stream: Option<StreamTrouble>,
}

/// What is wrong with the stream.
enum StreamTrouble {
    /// Why a connection was refused or given up.
    Said(String),
    /// A connection ended without one frame.
    Nothing,
}

/// The first words of the head where a connection of the stream ended without one frame.
pub const SILENT: &str = "the stream gives nothing";

impl Troubles {
    /// The words of the first trouble, for a page whose lists were answered at the first time of
    /// `lists` and that stands for the second: a stream that gives nothing counts from the time of
    /// the lists, which a tree or the uses that load later do not move.
    fn first(&self, lists: Option<(Timestamp, Timestamp)>) -> Option<String> {
        self.load.clone().or_else(|| {
            self.stream.as_ref().map(|trouble| match trouble {
                StreamTrouble::Said(why) => why.clone(),
                StreamTrouble::Nothing => match lists {
                    Some((at, page)) => {
                        format!("{SILENT}: the page was loaded {} ago", since(at, page))
                    }
                    None => SILENT.to_owned(),
                },
            })
        })
    }
}

/// The state of the cockpit.
pub struct Cockpit {
    narrowing: ProjectSet,
    view: View,
    zone: Zone,
    loaded: Option<Loaded>,
    /// What was read of the inbox, of the last load that asked it.
    inbox: Inbox,
    /// What the load under way read of the inbox, until its answers come.
    read: Option<Inbox>,
    /// When the last answers came, by the clock: the figures that run to now count from it.
    came: Option<Timestamp>,
    page: Option<Page>,
    stale: Stale,
    /// What the load under way asks, given back to `stale` where it gets no answer.
    asking: Stale,
    loading: bool,
    /// Whether the load under way was asked for the choice of projects before the last.
    outdated: bool,
    /// Whether a load waits for [`Timer::Retry`].
    retrying: bool,
    last_load: Option<Timestamp>,
    /// The latest time that the cockpit was given since it last found the wall clock set back.
    latest: Option<Timestamp>,
    position: Position,
    /// The connection that the stream follows, or follows next.
    connection: Connection,
    link: Link,
    /// Whether the next connection of the stream comes after a break: its first frame loads the
    /// lists again, so that the time of the page is anchored anew. The first connection, and the
    /// first after a new choice, come after a load and after no break.
    broke: bool,
    timers: Timers<Timer>,
    troubles: Troubles,
    trouble: Option<String>,
    /// What the frame says of a key or of a call: `note`, else the first of `outcomes` that the
    /// person has to see to, else the last of them.
    outcome: Option<Outcome>,
    /// What a key has to say of itself: why it did nothing, or that a call has no answer yet.
    note: Option<Outcome>,
    /// What became of the calls, each until a key takes it away, in the order in which it came.
    outcomes: Vec<Outcome>,
    /// When the first of the frames was drawn on which the words of `outcome` stand, until they
    /// change or a frame does not hold them.
    stood: Option<Timestamp>,
    /// How far the keys rested since the panel of an extension that is open asked its question.
    rest: Rest,
    /// The calls that got no answer yet, by their names, the first asked for first.
    unanswered: Vec<String>,
    /// Whether the last key was one that quits while a call had no answer.
    leaving: bool,
    /// Whether the last frame had no room for the page, and so for nothing that a key acts on.
    unseen: bool,
    /// The number of the conversation that was opened last.
    talks: Number,
    /// The number of the last read.
    readings: Reading,
    /// The read whose answer the open panel waits for.
    reading: Option<Reading>,
    /// The read under way that is no panel's, and whose it is.
    own: Option<(Reading, Reader)>,
    /// Who made the last such read. The one after it is asked first.
    last: Reader,
    /// What each of them was asked for since something last happened: an end of a call, items, a new page.
    since: Vec<(Reader, String)>,
    /// What one of them named again since then. It is asked for at the next such time.
    later: Vec<(Reader, String)>,
    /// The name of the call for whose end the open panel stays.
    held: Option<String>,
    /// The calls of the fields of conversations that got no answer yet: the name by which each ends, whose
    /// field asked, and the name that it gave. A field that the conversation got since then hears of such a call
    /// of the one before it as well.
    told: Vec<(String, Whose, String)>,
    /// The extensions that a key reaches.
    extensions: &'static [&'static dyn Extension],
}

impl Cockpit {
    /// A cockpit narrowed to these projects, and what it does first: it loads everything.
    pub fn new(narrowing: ProjectSet) -> (Self, Vec<Effect>) {
        let cockpit = Self {
            narrowing: narrowing.clone(),
            view: View::narrowed(narrowing.clone()),
            zone: Zone::utc(),
            loaded: None,
            inbox: Inbox::default(),
            read: None,
            came: None,
            page: None,
            stale: Stale::default(),
            asking: Stale::all(),
            loading: true,
            outdated: false,
            retrying: false,
            last_load: None,
            latest: None,
            position: Position::default(),
            connection: Connection::default(),
            link: Link::Wanted,
            broke: false,
            timers: Timers::new(),
            troubles: Troubles::default(),
            trouble: None,
            outcome: None,
            note: None,
            outcomes: Vec::new(),
            stood: None,
            rest: Rest::NotAsked,
            unanswered: Vec::new(),
            leaving: false,
            unseen: false,
            talks: Number::default(),
            readings: Reading::default(),
            reading: None,
            since: Vec::new(),
            later: Vec::new(),
            own: None,
            last: Reader::Nobody,
            held: None,
            told: Vec::new(),
            extensions: crate::EXTENSIONS,
        };
        let first = Effect::Load {
            stale: Stale::all(),
            narrowing,
        };
        (cockpit, vec![first])
    }

    /// What the cockpit does with what came at `now`, and with a wall clock set back before it.
    pub fn on(&mut self, input: Input, now: Timestamp) -> Vec<Effect> {
        let mut effects = Vec::new();
        let back = self.set_back(now);
        match input {
            Input::Key(key, read) => self.key(key, read, now, &mut effects),
            Input::Paste(text) => match self.view.on_paste(&text) {
                Step::Settle => {
                    self.rest = Rest::Undrawn;
                    draw(&mut effects);
                }
                Step::Redraw => draw(&mut effects),
                Step::Say(said) => {
                    self.note = Some(Outcome::of("", &said, false));
                    self.says(&mut effects);
                }
                _ => {}
            },
            Input::Resize { .. } => {
                if self.rest != Rest::NotAsked {
                    self.rest = Rest::Undrawn;
                }
                draw(&mut effects);
            }
            Input::Inbox(inbox) => self.read = Some(*inbox),
            Input::Loaded(answer) => self.loaded(*answer, now, &mut effects),
            Input::Stream(connection, news) => self.stream(connection, news, now, &mut effects),
            Input::Conversation(number, handed) => {
                // What waited for the cockpit gives its place free, also where the view is closed.
                let came = handed.take();
                if number == self.talks
                    && let Some(view) = self.view.conversation()
                    && view.take(came)
                {
                    draw(&mut effects);
                }
                self.own_reads_anew(&mut effects);
            }
            Input::Going { what } => {
                let waits =
                    |outcome: &&mut Outcome| outcome.what == what && outcome.said == WAITING;
                if let Some(outcome) = self.outcomes.iter_mut().find(waits) {
                    outcome.said = GOING.to_owned();
                    self.says(&mut effects);
                }
            }
            Input::Read(number, answer) => {
                if let Some((_, reader)) = self.own.take_if(|(own, _)| *own == number) {
                    self.own_read(reader, answer, &mut effects);
                } else if self.reading == Some(number) {
                    self.reading = None;
                    if let Some(Overlay::Panel(panel)) = &mut self.view.overlay {
                        if panel.read(answer) {
                            self.rest = Rest::Undrawn;
                        }
                        draw(&mut effects);
                    }
                    // Something may have changed while the answer was under way.
                    self.panel_reads(&mut effects);
                }
                self.own_reads(&mut effects);
            }
            Input::Recorded { what, accepted } => {
                for extension in self.extensions {
                    extension.recorded(&what, &accepted);
                }
                if let Some((_, whose, named)) = self.told.iter().find(|(call, ..)| *call == what) {
                    self.view.recorded(*whose, named, &accepted);
                }
            }
            Input::Answered { what, answer } => {
                self.answered(what, &answer, now, &mut effects);
                self.own_reads_anew(&mut effects);
            }
        }
        if back {
            self.load(now, &mut effects);
        }
        effects
    }

    /// The answer of a call, or why it has none. A person who waits to leave is let go once the
    /// daemon took every call, and stays with one that it did not take.
    fn answered(
        &mut self,
        what: String,
        answer: &Result<(), Undone>,
        now: Timestamp,
        effects: &mut Vec<Effect>,
    ) {
        if let Some(at) = self.unanswered.iter().position(|call| *call == what) {
            self.unanswered.remove(at);
        }
        let mut own = None;
        for extension in self.extensions {
            own = own.or(extension.answered(&what, answer));
        }
        // A field that is in sight says itself how its call ended, and one that was closed cannot.
        let mut is_said = false;
        if let Some(at) = self.told.iter().position(|(call, ..)| *call == what) {
            let (_, whose, named) = self.told.remove(at);
            is_said = self.view.answered(whose, &named, answer) || answer.is_ok();
            draw(effects);
        }
        let pending = |outcome: &Outcome| outcome.what == what && outcome.pends();
        if let Some(at) = self.outcomes.iter().position(pending) {
            self.outcomes.remove(at);
        }
        let mut taken = TAKEN;
        if self.held.as_ref() == Some(&what) {
            self.held = None;
            if answer.is_ok()
                && let Some(Overlay::Panel(panel)) = &self.view.overlay
            {
                taken = panel.taken().unwrap_or(TAKEN);
            }
            let stays = match (answer, &mut self.view.overlay) {
                (Err(Undone::Conflict(why)), Some(Overlay::Panel(panel))) => {
                    panel.conflicts(why);
                    true
                }
                (Err(Undone::Refused(status, why)), Some(Overlay::Panel(panel))) => {
                    panel.refused(*status, why)
                }
                _ => false,
            };
            if stays {
                self.rest = Rest::Undrawn;
                self.panel_reads(effects);
                self.says(effects);
                draw(effects);
                return;
            }
            // What became of the call stands where the panel stood.
            self.view.close_panel();
            self.reading = None;
            self.rest = Rest::NotAsked;
            draw(effects);
        }
        if self.leaving && answer.is_ok() {
            self.note = self.waits_to_leave();
            if self.note.is_none() && !self.has_unseen() {
                effects.push(Effect::Quit);
                return;
            }
            self.says(effects);
            return;
        }
        if core::mem::take(&mut self.leaving) {
            self.note = None;
        }
        let said = own.unwrap_or_else(|| match answer {
            Ok(()) => taken.to_owned(),
            Err(Undone::Refused(_, why) | Undone::Conflict(why)) => format!("Refused. {why}"),
            Err(Undone::NotKnown(why)) => format!("{UNKNOWN} {why}"),
            Err(Undone::NotSent(why)) => format!("Not sent: {why}."),
        });
        if !is_said {
            self.outcomes
                .push(Outcome::of(&what, &said, answer.is_err()));
        }
        self.says(effects);
        if answer.is_ok() {
            self.stale.lists = true;
            self.load(now, effects);
        }
    }

    /// Whether some words of a call that the person has to see to wait for their turn.
    fn has_unseen(&self) -> bool {
        self.outcomes.iter().any(|outcome| outcome.bad)
    }

    /// The words that the person had to see to and that no key took away yet, each behind the name of its
    /// call, in the order in which they came. Of a cockpit that was left they were not seen, and the
    /// terminal says them.
    pub fn unseen(&self) -> Vec<String> {
        let bad = self.outcomes.iter().filter(|outcome| outcome.bad);
        bad.map(|outcome| format!("{}: {}", outcome.what, outcome.said))
            .collect()
    }

    /// What is said to a person who quits while calls have no answer: under the name of the first of
    /// them, with how many more there are, and that words were not sent, where some were not.
    fn waits_to_leave(&mut self) -> Option<Outcome> {
        let holds = self.holds_words();
        let Some(first) = self.unanswered.first() else {
            return holds.map(|place| Outcome::of("", &unsent(&place), true));
        };
        let more = self.unanswered.len() - 1;
        let said = match holds {
            Some(place) => leaving_words(more, &place),
            None => leaving(more),
        };
        Some(Outcome::of(first, &said, true))
    }

    /// The place of the words of a call that stand on the frame, where no note does.
    fn first(&self) -> Option<usize> {
        let bad = self.outcomes.iter().position(|outcome| outcome.bad);
        bad.or_else(|| self.outcomes.len().checked_sub(1))
    }

    /// Says what the frame is to say of a key or of the calls now, and draws where that changed.
    fn says(&mut self, effects: &mut Vec<Effect>) {
        let first = self.first();
        let call = first.and_then(|at| self.outcomes.get(at));
        // The words of a person who waits to leave say themselves how many calls have no answer.
        let behind = |(at, outcome): &(usize, &Outcome)| match &self.note {
            Some(_) => !(self.leaving && outcome.pends()),
            None => Some(*at) != first,
        };
        let more = self.outcomes.iter().enumerate().filter(behind).count();
        let outcome = (self.note.as_ref().or(call)).map(|outcome| Outcome {
            more,
            ..outcome.clone()
        });
        if outcome != self.outcome {
            self.outcome = outcome;
            self.stood = None;
            draw(effects);
        }
    }

    /// The frame that was asked for is on the screen since `now`, and holds `drawn` of it. A question
    /// may be read from the first frame on that shows the whole of it, and from the next such frame
    /// again after one that does not. A panel that moves its lines is read from the frame on that
    /// completes them. What became of a call may be taken away by a key from the first frame on that
    /// shows it.
    pub fn drawn(&mut self, now: Timestamp, drawn: Drawn) {
        self.rest = match self.rest {
            Rest::NotAsked => Rest::NotAsked,
            _ if !drawn.open => Rest::Undrawn,
            Rest::Undrawn => Rest::Since(now),
            Rest::Since(_) if drawn.completes => Rest::Since(now),
            since => since,
        };
        self.unseen = !drawn.page;
        let stands = drawn.page && self.outcome.is_some() && !self.asks();
        self.stood = stands.then(|| self.stood.unwrap_or(now));
    }

    /// The calls that got no answer yet, by their names. Of a cockpit that was left, the daemon may
    /// have taken each of them.
    pub fn unanswered(&self) -> &[String] {
        &self.unanswered
    }

    /// Whether the panel that is open passes over a key that was read at `read`, since its question
    /// was not shown for long enough. The rest begins again with a new frame after such a key. A key
    /// that was read before the frame was drawn, and waited while it was, begins nothing again.
    fn passes(&mut self, read: Timestamp, now: Timestamp, effects: &mut Vec<Effect>) -> bool {
        let waited = match self.rest {
            Rest::NotAsked => return false,
            Rest::Undrawn => false,
            Rest::Since(shown) => match read.since(shown) {
                Some(rest) if rest.as_millis() >= SETTLE_MS => return false,
                Some(_) => false,
                // Read before the frame was drawn, or by a clock that was set back since.
                None => now.since(shown).is_some(),
            },
        };
        if !waited {
            self.rest = Rest::Undrawn;
            draw(effects);
        }
        true
    }

    /// What the cockpit does with the timers that are due at `now`, and with a wall clock set
    /// back before it.
    pub fn due(&mut self, now: Timestamp) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.set_back(now);
        for due in self.timers.take_due(now) {
            match due.key {
                Timer::Minute => {
                    if due.late.as_millis() > SLEEP_MS {
                        // The wall clock ran ahead of the monotonic one, on which the binary
                        // waited for this tick: the answers again anchor the time anew.
                        self.stale.lists = true;
                    }
                    let page = (self.loaded.as_ref().zip(self.came))
                        .map(|(loaded, came)| page_time(loaded.at, came, now));
                    self.timers
                        .set(Timer::Minute, next_tick(page.unwrap_or(now), now));
                    if let (Some(loaded), Some(came)) = (&self.loaded, self.came)
                        && self.zone.day(page_time(loaded.at, came, now)) != loaded.day
                    {
                        self.stale.lists = true;
                    }
                    self.repage(now, &mut effects);
                    self.said(now, &mut effects);
                }
                Timer::Reload => {}
                Timer::Retry => self.retrying = false,
                Timer::Inbox => self.stale.lists = true,
                Timer::Answers => self.stale.inbox = true,
                Timer::Reconnect => self.connect(&mut effects),
            }
        }
        self.load(now, &mut effects);
        effects
    }

    /// Whether the wall clock was set back before `now`, found on every call by one rule: `now`
    /// is earlier than the latest time that the cockpit was given by more than [`WAIT_MOST_MS`],
    /// the longest wait of the binary. Every timer was set by the clock before the step, and the
    /// clock reads its time again only after the length of the step: each fires now, a far one
    /// too, once, and is set again only by what it does, a load does not wait for the gap after one
    /// that started after `now`, and the lists load again, so that the time of the page is anchored
    /// anew. `now` is then the latest time.
    fn set_back(&mut self, now: Timestamp) -> bool {
        let back = self
            .latest
            .and_then(|latest| latest.since(now))
            .is_some_and(|step| step.as_millis() > WAIT_MOST_MS);
        if back {
            for key in Timer::ALL {
                if self.timers.cancel(&key) {
                    self.timers.set(key, now);
                }
            }
            self.last_load = self.last_load.filter(|last| *last <= now);
            self.stale.lists = true;
        }
        if back || self.latest.is_none_or(|latest| latest < now) {
            self.latest = Some(now);
        }
        back
    }

    /// When the next timer is due, or `None` where none is set.
    pub fn next_due(&self) -> Option<Timestamp> {
        self.timers.next().map(|(at, _)| at)
    }

    /// The page, where one was loaded.
    pub fn page(&self) -> Option<&Page> {
        self.page.as_ref()
    }

    /// What a frame shows now.
    pub fn shown<'a>(&'a self, extensions: &'a [&'a dyn Extension]) -> Shown<'a> {
        Shown {
            page: self.page.as_ref(),
            view: &self.view,
            trouble: self.trouble.as_deref(),
            // No answer covers an open question: it stands once the question is closed.
            outcome: (self.outcome.as_ref()).filter(|_| !self.asks()),
            extensions,
        }
    }

    /// Makes the call of an extension, and gives the name by which it ends. A call is known by its name, so
    /// one that has the name of another that got no answer yet gets a number: the end of the one is never
    /// taken for that of the other.
    fn calls(&mut self, ask: Ask, effects: &mut Vec<Effect>) -> String {
        let what = self.sends(ask, effects);
        self.outcomes.push(Outcome::of(&what, WAITING, false));
        what
    }

    /// Makes a call, and says nothing of it.
    fn sends(&mut self, mut ask: Ask, effects: &mut Vec<Effect>) -> String {
        let what = ask.what.clone();
        for n in 2.. {
            if !self.unanswered.contains(&ask.what) {
                break;
            }
            ask.what = format!("{what} ({n})");
        }
        let what = ask.what.clone();
        self.unanswered.push(ask.what.clone());
        draw(effects);
        effects.push(Effect::Ask(ask));
        what
    }

    /// Asks for what the open panel wants to read. The answer to a read before it is dropped then.
    fn panel_reads(&mut self, effects: &mut Vec<Effect>) {
        if let Some(Overlay::Panel(panel)) = &mut self.view.overlay
            && let Some(target) = panel.reads()
        {
            self.readings = Reading(self.readings.0 + 1);
            self.reading = Some(self.readings);
            effects.push(Effect::Read(self.readings, target));
        }
    }

    /// Something happened, so an extension and the field of the open conversation may read what they read before.
    fn own_reads_anew(&mut self, effects: &mut Vec<Effect>) {
        self.since.clear();
        self.own_reads(effects);
    }

    /// Asks for what an extension or the field of the open conversation wants to read: one route at a time, and
    /// none while a panel waits for its answer. One that names a route again waits with it until something happens
    /// ([`Cockpit::own_reads_anew`]), so that no answer leads to the same read at once.
    fn own_reads(&mut self, effects: &mut Vec<Effect>) {
        if self.reading.is_some() || self.own.is_some() {
            return;
        }
        let is_due = |one: &(Reader, String)| !self.since.contains(one);
        let wanted = match self.later.iter().position(is_due) {
            Some(at) => Some(self.later.remove(at)),
            None => self.own_wants(),
        };
        if let Some((reader, target)) = wanted {
            self.readings = Reading(self.readings.0 + 1);
            self.own = Some((self.readings, reader));
            self.last = reader;
            self.since.push((reader, target.clone()));
            effects.push(Effect::Read(self.readings, target));
        }
    }

    /// The first route that one of them wants and that was not asked for since something happened. One that names
    /// another is asked no more until that was read. The one after the last that read is asked first, so that none
    /// that wants a route at each time keeps the others from theirs.
    fn own_wants(&mut self) -> Option<(Reader, String)> {
        let field = (self.view.conversation()).map(|view| Reader::Field(view.whose()));
        let extensions = (0..self.extensions.len()).map(Reader::Extension);
        let mut readers: Vec<Reader> = extensions.chain(field).collect();
        let last = readers.iter().position(|reader| *reader == self.last);
        readers.rotate_left(last.map_or(0, |at| at + 1));
        for reader in readers {
            if self.later.iter().any(|(of, _)| *of == reader) {
                continue;
            }
            let target = match reader {
                Reader::Extension(at) => self.extensions[at].reads(),
                Reader::Field(_) => self.view.field_reads(),
                Reader::Nobody => None,
            };
            let Some(target) = target else { continue };
            let one = (reader, target);
            if !self.since.contains(&one) {
                return Some(one);
            }
            self.later.push(one);
        }
        None
    }

    /// The conversation of `whose` has a new field, so what one before it asked for is no answer to this one.
    fn forgets_field(&mut self, whose: Whose) {
        let gone = Reader::Field(whose);
        if let Some((_, reader)) = self.own.as_mut().filter(|(_, reader)| *reader == gone) {
            *reader = Reader::Nobody;
        }
        self.since.retain(|(reader, _)| *reader != gone);
        self.later.retain(|(reader, _)| *reader != gone);
    }

    /// Hands `reader` the answer to its read. What an extension says of it stands as what became of a call does.
    fn own_read(
        &mut self,
        reader: Reader,
        answer: Result<Vec<u8>, Asked>,
        effects: &mut Vec<Effect>,
    ) {
        match reader {
            Reader::Extension(at) => {
                if let Some(told) = self.extensions[at].read(answer) {
                    let failed = self.extensions[at].has_failed(&told);
                    let Said { what, said } = told;
                    if failed {
                        self.outcomes.retain(|outcome| outcome.what != what);
                    }
                    self.outcomes.push(Outcome::of(&what, &said, failed));
                    self.says(effects);
                }
            }
            Reader::Field(whose) => {
                if self.view.field_read(whose, answer) {
                    draw(effects);
                }
            }
            Reader::Nobody => {}
        }
    }

    /// Whether a panel of an extension is open.
    fn asks(&self) -> bool {
        matches!(self.view.overlay, Some(Overlay::Panel(_)))
    }

    /// A key: the view says what it does. Before the first page only quitting does anything. A key that
    /// has no name does nothing on the page, not even to the words that stand there, and only a panel
    /// hears of it.
    fn key(&mut self, key: Key, read: Timestamp, now: Timestamp, effects: &mut Vec<Effect>) {
        if key.is_for_text() && !self.asks() && !self.view.is_typing() {
            return;
        }
        if self.page.is_none() {
            if keys::command(key, self.view.picking()) == Some(Command::Quit) {
                effects.push(Effect::Quit);
            }
            return;
        }
        if let Some(Overlay::Panel(panel)) = &mut self.view.overlay {
            panel.read_at(read);
        }
        let leaves = matches!(key, Key::Esc | Key::Ctrl('c'));
        // A conversation has a field, and nobody sends or interrupts what they do not see.
        if !leaves && self.unseen && self.talks_now() {
            return;
        }
        if !leaves && self.held.is_some() {
            return;
        }
        if !leaves && self.passes(read, now, effects) {
            // It answers nothing, but it may correct what the key before it chose, and the panel alone
            // knows that.
            if let Some(Overlay::Panel(panel)) = &mut self.view.overlay
                && panel.passed(key)
            {
                self.rest = Rest::Undrawn;
                draw(effects);
            }
            return;
        }
        let leaving = core::mem::take(&mut self.leaving);
        // The words that stood on a frame before the key was read were read, and no others. A key of
        // a clock that was set back since comes after the frame too.
        let stood = self
            .stood
            .is_some_and(|stood| read.since(stood).is_some() || now.since(stood).is_none());
        if stood
            && self.note.take().is_none()
            && let Some(at) = self.first()
        {
            self.outcomes.remove(at);
        }
        let Some(page) = &self.page else { return };
        let projects = self
            .loaded
            .as_ref()
            .map(|loaded| loaded.projects.as_slice())
            .unwrap_or_default();
        let talked = self.talks_now();
        let step = (self.view).on_key_read((key, read), page, projects, self.extensions);
        if talked && !self.talks_now() {
            effects.push(Effect::Talk(Talk::Close));
        }
        let opened = self.asks() && self.rest == Rest::NotAsked;
        if opened {
            self.panel_reads(effects);
        } else if !self.asks() {
            self.reading = None;
            self.held = None;
        }
        self.rest = match (&self.view.overlay, self.rest) {
            (Some(Overlay::Panel(_)), Rest::NotAsked) => Rest::Undrawn,
            (Some(Overlay::Panel(_)), rest) => rest,
            _ => Rest::NotAsked,
        };
        match step {
            Step::Nothing => {}
            Step::Redraw => draw(effects),
            Step::Settle => {
                self.rest = Rest::Undrawn;
                draw(effects);
            }
            Step::Load(stale) => {
                draw(effects);
                merge(&mut self.stale, stale);
                self.load(now, effects);
            }
            Step::Narrow(set) => self.narrow(set, now, effects),
            Step::Converse(whose, name, under) => {
                self.talks = Number(self.talks.0 + 1);
                let zone = self.zone.clone();
                let opens = (whose, name.as_str(), under);
                if let Some(page) = &self.page
                    && (self.view).converse(opens, zone, page, self.extensions)
                {
                    self.forgets_field(whose);
                }
                draw(effects);
                effects.push(Effect::Talk(Talk::Open(self.talks, whose)));
                effects.push(Effect::Talk(Talk::State));
            }
            Step::Older(before) => {
                draw(effects);
                effects.push(Effect::Talk(Talk::Older(before)));
            }
            Step::Ask(ask) => {
                self.calls(ask, effects);
            }
            Step::Send(ask) => self.held = Some(self.calls(ask, effects)),
            Step::Tell(whose, ask) => {
                let named = ask.what.clone();
                let what = self.sends(ask, effects);
                self.told.push((what, whose, named));
            }
            Step::Say(said) => {
                self.note = Some(Outcome::of("", &said, false));
            }
            Step::Quit if !leaving && self.has_what_would_be_lost() => {
                self.leaving = true;
                self.note = self.waits_to_leave();
                // The view closed what was open, so what is said stands where that stood.
                draw(effects);
            }
            Step::Quit => effects.push(Effect::Quit),
        }
        self.says(effects);
    }

    /// Whether a conversation is open, also under a panel.
    fn talks_now(&self) -> bool {
        self.view.converses()
    }

    /// Whether a cockpit that is left now leaves something that the person does not know: a call with no
    /// answer, words of one that they did not see, or words that were not sent.
    fn has_what_would_be_lost(&mut self) -> bool {
        !self.unanswered.is_empty() || self.has_unseen() || self.holds_words().is_some()
    }

    /// Where words stand that the person wrote and that were not sent, in a conversation or with an extension.
    fn holds_words(&mut self) -> Option<String> {
        let field = self.view.holds_words().then_some(IN_A_CONVERSATION);
        let kept = self.extensions.iter().filter_map(|part| part.holds_words());
        let places: Vec<&str> = field.into_iter().chain(kept).collect();
        (!places.is_empty()).then(|| places.join(" and "))
    }

    /// A new choice of projects.
    fn narrow(&mut self, set: ProjectSet, now: Timestamp, effects: &mut Vec<Effect>) {
        draw(effects);
        if set == self.narrowing {
            return;
        }
        self.narrowing = set.clone();
        self.stale = Stale::all();
        self.outdated = self.loading;
        self.link = Link::Wanted;
        self.position = Position::default();
        self.timers.cancel(&Timer::Reconnect);
        effects.push(Effect::Remember(set));
        self.load(now, effects);
    }

    /// The answers of a load, or why there are none.
    fn loaded(&mut self, answer: Result<Loaded, Asked>, now: Timestamp, effects: &mut Vec<Effect>) {
        self.loading = false;
        let asked = core::mem::take(&mut self.asking);
        let read = self.read.take();
        if core::mem::take(&mut self.outdated) {
            self.load(now, effects);
            return;
        }
        let loaded = match answer {
            Ok(loaded) => loaded,
            Err(asked_not) => {
                merge(&mut self.stale, asked);
                self.troubles.load = Some(why(&asked_not));
                self.retrying = true;
                self.timers.set(Timer::Retry, retry_after(now));
                self.said(now, effects);
                return;
            }
        };
        self.troubles.load = None;
        if loaded.installation.zone != self.zone.name() {
            // The head names the zone of the installation where it is no zone of the database.
            self.zone = Zone::or_utc(&loaded.installation.zone);
        }
        // The inbox alone brings no answer that the time of the page goes on from.
        let is_page = !asked.is_inbox_alone();
        let mut is_new = is_page;
        if is_page {
            self.came = Some(now);
            self.timers.set(Timer::Minute, next_tick(loaded.at, now));
            self.loaded = Some(loaded);
        }
        if let Some(inbox) = read {
            // The rest of the page stands without the inbox, so only the lists wait for its retry.
            let is_unread = matches!(inbox, Inbox::Unread(_));
            if is_unread {
                self.timers.set(Timer::Inbox, retry_after(now));
            } else {
                self.timers.cancel(&Timer::Inbox);
            }
            // The lists say which it is, a daemon that is away or an inbox that does not answer.
            if is_page || !is_unread {
                is_new |= self.inbox != inbox;
                self.inbox = inbox;
            }
            // A timer that came due while this load was on its way asked for what it brings.
            self.stale.inbox = false;
            let page = (self.loaded.as_ref().zip(self.came))
                .map_or(now, |(loaded, came)| page_time(loaded.at, came, now));
            match self.inbox.reads_again_in(page).filter(|_| !is_unread) {
                Some(wait) => {
                    self.timers.set(Timer::Answers, after_ms(now, wait));
                }
                None => {
                    self.timers.cancel(&Timer::Answers);
                }
            }
        }
        if is_new {
            self.repage(now, effects);
        }
        self.said(now, effects);
        if is_page && self.talks_now() {
            // The log changed, so what it knows of the session may have.
            effects.push(Effect::Talk(Talk::State));
        }
        if self.link == Link::Wanted {
            self.position = Position::default();
            self.link = Link::Waiting;
            self.broke = false;
            self.connect(effects);
        }
        self.load(now, effects);
    }

    /// The news of a connection of the stream: nothing of a connection that the cockpit does not
    /// follow now, and of the one it follows its frames from `retry` on, then its end.
    fn stream(
        &mut self,
        connection: Connection,
        news: News,
        now: Timestamp,
        effects: &mut Vec<Effect>,
    ) {
        if connection != self.connection {
            return;
        }
        let News {
            opened,
            stale,
            position,
            ended,
        } = news;
        if opened && self.link == Link::Opening {
            self.link = Link::Open;
            if core::mem::take(&mut self.broke) {
                // The waits of the cockpit stop while the node sleeps, and a sleep breaks the
                // stream: the answers again anchor the time of the page anew.
                self.stale.lists = true;
            }
            if self.troubles.stream.take().is_some() {
                self.said(now, effects);
            }
        }
        if self.link == Link::Open {
            self.position.add(position);
            merge(&mut self.stale, stale);
        }
        if let Some(how) = ended {
            self.ended(&how, now, effects);
        }
        self.load(now, effects);
    }

    /// The end of the connection of the stream. One that ends without one frame is said, from its
    /// first such end; one that ends after its frames is connected again, and says nothing. Either
    /// way the next connection follows a break.
    fn ended(&mut self, how: &Ended, now: Timestamp, effects: &mut Vec<Effect>) {
        if matches!(self.link, Link::Wanted | Link::Waiting) {
            // A connection that the cockpit gave up already.
            return;
        }
        let framed = self.link == Link::Open;
        self.link = Link::Waiting;
        self.broke = true;
        self.timers.set(Timer::Reconnect, retry_after(now));
        let trouble = match how {
            Ended::Closed | Ended::Silent if framed => return,
            Ended::Closed | Ended::Silent => StreamTrouble::Nothing,
            Ended::Refused(asked) => StreamTrouble::Said(why(asked)),
            Ended::Broken(broken) => StreamTrouble::Said(broken_why(broken)),
        };
        self.troubles.stream = Some(trouble);
        self.said(now, effects);
    }

    /// Connects the stream, after the cursor of the oldest answer that the page holds and from the
    /// last frame taken.
    fn connect(&mut self, effects: &mut Vec<Effect>) {
        let Some(loaded) = &self.loaded else {
            return;
        };
        if self.link != Link::Waiting {
            return;
        }
        self.link = Link::Opening;
        self.connection = Connection(self.connection.0 + 1);
        effects.push(Effect::Stream {
            connection: self.connection,
            narrowing: self.narrowing.clone(),
            after: loaded.cursor.clone(),
            last: self.position.last().cloned(),
        });
    }

    /// Starts a load of what is stale, where none is under way, none waits for its retry, and the
    /// gap since the last has passed; else sets the timer of the next.
    fn load(&mut self, now: Timestamp, effects: &mut Vec<Effect>) {
        if self.loading || self.retrying || self.stale.is_empty() {
            return;
        }
        if let Some(last) = self.last_load {
            let next = after_ms(last, RELOAD_GAP_MS);
            if now < next {
                self.timers.set(Timer::Reload, next);
                return;
            }
        }
        if let Some(Overlay::Details(_, agent)) = &self.view.overlay
            && (self.stale.lists || self.stale.all)
        {
            self.stale.uses = Some(*agent);
        }
        self.loading = true;
        self.last_load = Some(now);
        self.asking = self.stale.take();
        effects.push(Effect::Load {
            stale: self.asking.clone(),
            narrowing: self.narrowing.clone(),
        });
    }

    /// Makes the page of the last answers at `now`, and draws where it changed. The new page takes
    /// the cuts of names that the page before it kept, so that a frame of the same names costs no
    /// new cuts.
    fn repage(&mut self, now: Timestamp, effects: &mut Vec<Effect>) {
        let (Some(loaded), Some(came)) = (&self.loaded, self.came) else {
            return;
        };
        let now = page_time(loaded.at, came, now);
        let mut page = Page::with_inbox(loaded, &self.inbox, now, &self.zone);
        if self.page.as_ref() == Some(&page) {
            return;
        }
        if let Some(before) = &self.page {
            self.view.keep(before, &page);
            page.cuts = before.cuts.clone();
        }
        if let Some(Overlay::Panel(panel)) = &mut self.view.overlay
            && panel.hears(&page)
        {
            self.rest = Rest::Undrawn;
        }
        if let Some(view) = self.view.conversation() {
            view.hears(&page);
        }
        self.panel_reads(effects);
        self.own_reads_anew(effects);
        self.page = Some(page);
        draw(effects);
    }

    /// Says the first trouble at `now` in the head, and draws where that changed.
    fn said(&mut self, now: Timestamp, effects: &mut Vec<Effect>) {
        let lists = (self.loaded.as_ref().zip(self.came))
            .map(|(loaded, came)| (loaded.lists.at, page_time(loaded.at, came, now)));
        let trouble = self.troubles.first(lists);
        if trouble != self.trouble {
            self.trouble = trouble;
            draw(effects);
        }
    }
}

/// Asks for a frame, once.
fn draw(effects: &mut Vec<Effect>) {
    if !effects.contains(&Effect::Draw) {
        effects.push(Effect::Draw);
    }
}

/// Adds what `more` marks stale to `stale`.
fn merge(stale: &mut Stale, more: Stale) {
    stale.all |= more.all;
    stale.lists |= more.lists;
    stale.inbox |= more.inbox;
    stale.runs.extend(more.runs);
    if more.uses.is_some() {
        stale.uses = more.uses;
    }
}

/// The time that the page stands for: the time of the answers, and the time since they came.
fn page_time(at: Timestamp, came: Timestamp, now: Timestamp) -> Timestamp {
    let since = now.since(came).map_or(0, |since| since.as_millis());
    after_ms(at, since)
}

/// The time `ms` after `at`, or `at` past the last time.
fn after_ms(at: Timestamp, ms: u64) -> Timestamp {
    hive_core::time::Duration::from_millis(ms)
        .ok()
        .and_then(|wait| at.checked_add(wait))
        .unwrap_or(at)
}

/// What is said of a call of which nothing went to the daemon yet.
pub const WAITING: &str = "It waits to be sent.";

/// What is said of a call that goes to the daemon, until it is answered.
pub const GOING: &str = "It is on its way to the daemon. No answer came yet.";

/// What is said to a person who quits while a call has no answer, and `more` calls have none either.
pub fn leaving(more: usize) -> String {
    let (calls, them) = match more {
        0 => (String::new(), "it"),
        1 => (" to this call and one more".to_owned(), "them"),
        more => (format!(" to this call and {more} more"), "them"),
    };
    format!(
        "No answer came yet{calls}. Hive leaves once the daemon took {them}. The same key once more leaves now, and what became of {them} is then not known."
    )
}

/// Where the words of a field stand.
const IN_A_CONVERSATION: &str = "in a conversation";

/// What is said to a person who quits while words that they typed were not sent, with where these stand.
pub fn unsent(place: &str) -> String {
    format!(
        "What you wrote {place} was not sent, and it is lost when Hive leaves. The same key once more leaves now."
    )
}

/// What is said to a person who quits while words that they typed were not sent, and a call has no answer and
/// `more` calls have none either.
pub fn leaving_words(more: usize, place: &str) -> String {
    let (calls, them) = match more {
        0 => ("this call".to_owned(), "it"),
        1 => ("this call and one more".to_owned(), "them"),
        more => (format!("this call and {more} more"), "them"),
    };
    format!(
        "No answer came yet to {calls}, and what you wrote {place} was not sent. The same key once more leaves now: what became of {them} is then not known, and your words are lost."
    )
}

/// What is said of a call that the daemon took, where its panel has no words of its own ([`Panel::taken`]).
pub const TAKEN: &str = "The daemon took it.";

/// The first words where the daemon may have read a call and did not say that it took it: it may have
/// taken it, so the cockpit never says that it failed or that it was not sent. What came instead of
/// that word, if anything, follows them.
pub const UNKNOWN: &str =
    "Not known, so look at it before you ask again: the daemon may have taken it all the same:";

/// What the head says where the API gave no answer: short, since it stands beside the page.
pub fn why(asked: &Asked) -> String {
    match asked {
        Asked::NoDaemon => "no daemon runs in this home".to_owned(),
        Asked::NotOwn(why) => format!("api.json is not this user's own: {why}"),
        Asked::NotTheDaemon { port } => {
            format!("the server at port {port} is not the daemon of this home")
        }
        Asked::Refused { status, title } => format!("the daemon refused with {status}: {title}"),
        Asked::Broken(why) => format!("the daemon did not answer: {why}"),
    }
}

/// What the head says where the stream is not that of the contract. An answer without proof is said
/// in fixed words, and no word of what its server sent.
fn broken_why(broken: &Broken) -> String {
    match broken {
        Broken::NotProven => "the server of the stream is not the daemon of this home".to_owned(),
        Broken::Status(status) => format!("the daemon refused the stream with {status}"),
        Broken::NotAStream => "the answer of the stream is no stream".to_owned(),
        Broken::Coding(coding) => {
            format!("the stream does not read: a transfer coding that is not chunked, {coding:?}")
        }
        Broken::Chunk(why) => format!("the stream does not read: {why}"),
        Broken::TooLong => "the stream does not read: a frame is too long".to_owned(),
        Broken::Frame(bad) => format!("the stream does not read: {bad}"),
    }
}

/// What the binary does for the cockpit: every [`Effect`] but [`Effect::Draw`] and
/// [`Effect::Quit`], which [`drive`] does itself.
pub trait Doer {
    /// Does it, and hands what comes of it back on the channel of [`drive`].
    fn act(&mut self, effect: Effect);
}

/// Runs the cockpit until it quits, or until every sender of `inputs` is gone: it waits on
/// `inputs` until the next timer is due, or a minute at most ([`wait_for`]), hands the cockpit
/// what came or asks it what is due, draws on `screen` and has `doer` do the rest. `clock` is
/// read for the time and never waited on. A key reaches `extensions`, and the key line names theirs.
pub fn drive(
    cockpit: &mut Cockpit,
    first: Vec<Effect>,
    inputs: &inputs::Inputs,
    clock: &dyn Clock,
    screen: &mut dyn Screen,
    doer: &mut dyn Doer,
    extensions: &'static [&'static dyn Extension],
) -> io::Result<()> {
    cockpit.extensions = extensions;
    let mut effects = first;
    loop {
        for effect in effects.drain(..) {
            match effect {
                Effect::Draw => {
                    let drawn = screen.draw(&cockpit.shown(extensions))?;
                    cockpit.drawn(clock.now(), drawn);
                }
                Effect::Quit => return Ok(()),
                other => doer.act(other),
            }
        }
        let now = clock.now();
        let came = match cockpit.next_due().map(|due| wait_for(due, now)) {
            // Due now, or already past.
            Some(None) => None,
            Some(Some(wait)) => match inputs.recv_timeout(wait) {
                Ok(input) => Some(input),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            },
            None => match inputs.recv() {
                Ok(input) => Some(input),
                Err(_) => return Ok(()),
            },
        };
        effects = match came {
            Some(input) => cockpit.on(input, clock.now()),
            None => cockpit.due(clock.now()),
        };
    }
}

/// How long [`drive`] waits at `now` for a timer due at `due`: not at all where it is due, else
/// until it is due by the wall clock, and [`WAIT_MOST_MS`] at most. After each wait the cockpit is
/// asked again what is due.
pub fn wait_for(due: Timestamp, now: Timestamp) -> Option<std::time::Duration> {
    due.since(now)
        .map(|wait| std::time::Duration::from_millis(wait.as_millis().min(WAIT_MOST_MS)))
}

/// The time of `RETRY_MS` after `now`.
pub fn retry_after(now: Timestamp) -> Timestamp {
    after_ms(now, RETRY_MS)
}

#[cfg(test)]
mod talks;

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use hive_api::contract::cost::{CostAmounts, CostBy, CostTable};
    use hive_api::contract::cursor::AnyUuid;
    use hive_api::contract::live::{CaughtUp, EventItem, Frame, Reset, ResetReason};
    use hive_api::contract::query::Day;
    use hive_core::clock::SimulatedClock;
    use hive_core::id::{NodeId, PersonId, RunId};
    use hive_core::strategy::examples;
    use hive_core::time::Duration;

    use super::*;
    use crate::draw::{LOWEST, NARROWEST, TextScreen};
    use crate::extend::{Panel, PanelStep, Reply, Sight};
    use crate::view::Selected;
    use crate::view::keys::Binding;

    /// The time of the first answers: a whole minute of the day of the seed log.
    fn start() -> Timestamp {
        "2026-12-06T10:00:00.000Z".parse().expect("a time")
    }

    fn at(ms: u64) -> Timestamp {
        after_ms(start(), ms)
    }

    fn cursor(n: u32) -> Cursor {
        Cursor::of("store", &n.to_string()).expect("a cursor of the grammar")
    }

    /// Answers with nothing in them, of the cursor `n`, made at `at`, in UTC.
    fn loaded(n: u32, at: Timestamp) -> Loaded {
        Loaded {
            cursor: cursor(n),
            at,
            lists: crate::load::Stamp {
                cursor: cursor(n),
                at,
            },
            // Read as an answer is, so a name that the contract gains needs no line here.
            installation: serde_json::from_value(serde_json::json!({
                "api": {"major": 1, "revision": 0},
                "build": "0.1.0",
                "node": NodeId::new(start(), [1; 10]),
                "person": PersonId::new(start(), [2; 10]),
                "zone": "UTC",
                "serves": [],
                "reserved": [],
            }))
            .expect("an installation"),
            day: Day::try_from("2026-12-06".to_owned()).expect("a day"),
            nodes: Vec::new(),
            projects: Vec::new(),
            narrowed: None,
            needs_you: Vec::new(),
            live: Vec::new(),
            ended_today: Vec::new(),
            trees: BTreeMap::new(),
            accounts: Vec::new(),
            today: CostTable {
                cursor: cursor(n),
                at,
                narrowed: None,
                zone: "UTC".to_owned(),
                by: vec![CostBy::Tier],
                rows: Vec::new(),
                total: CostAmounts::default(),
            },
            uses: None,
            more: crate::load::More::default(),
        }
    }

    /// An event of a run that the stream gives at the cursor `n`: an example of `hive-core` with
    /// a run.
    fn event(n: u32) -> (Frame, RunId) {
        let example = examples()
            .into_iter()
            .find(|event| event.run.is_some())
            .expect("an example of an event of a run");
        let run = example.run.expect("a run");
        let text = serde_json::value::to_raw_value(&example).expect("an event is written");
        let (item, _) = EventItem::of(cursor(n), text, false).expect("an item");
        (Frame::Event(item), run)
    }

    fn left(n: u32) -> Frame {
        Frame::Event(EventItem::left(
            cursor(n),
            format!("00000000-0000-4000-8000-{n:012x}")
                .parse::<AnyUuid>()
                .expect("a uuid"),
        ))
    }

    fn caught_up(n: u32) -> Frame {
        Frame::CaughtUp(CaughtUp {
            cursor: cursor(n),
            narrowed: None,
        })
    }

    /// The news of one frame of the stream, on the connection numbered `n`.
    fn news_on(n: u64, frame: Frame) -> Input {
        let mut news = News::default();
        news.take(frame);
        Input::Stream(Connection(n), news)
    }

    /// The news of the end of the connection numbered `n`.
    fn end_on(n: u64, how: Ended) -> Input {
        Input::Stream(
            Connection(n),
            News {
                ended: Some(how),
                ..News::default()
            },
        )
    }

    /// The numbers of the connections that `effects` ask for.
    fn connections(effects: &[Effect]) -> Vec<u64> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Stream { connection, .. } => Some(connection.0),
                _ => None,
            })
            .collect()
    }

    /// What a load of the lists asks.
    fn lists() -> Stale {
        Stale {
            lists: true,
            ..Stale::default()
        }
    }

    fn loads(effects: &[Effect]) -> Vec<Stale> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Load { stale, .. } => Some(stale.clone()),
                _ => None,
            })
            .collect()
    }

    fn streams(effects: &[Effect]) -> Vec<(Cursor, Option<Cursor>)> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Stream { after, last, .. } => Some((after.clone(), last.clone())),
                _ => None,
            })
            .collect()
    }

    /// A cockpit after its first load at the start, with its stream open: what it did then.
    fn opened() -> (Cockpit, Vec<Effect>) {
        let (mut cockpit, first) = Cockpit::new(ProjectSet::default());
        assert_eq!(
            loads(&first),
            vec![Stale::all()],
            "the first load is of everything"
        );
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), start());
        assert!(
            effects.contains(&Effect::Draw),
            "the first page is drawn: {effects:?}"
        );
        assert_eq!(
            streams(&effects),
            vec![(cursor(1), None)],
            "the stream starts after the cursor of the first load"
        );
        let more = cockpit.on(news_on(1, Frame::Retry), start());
        assert!(more.is_empty(), "a retry moves nothing: {more:?}");
        (cockpit, effects)
    }

    /// An extension whose `z` opens a question, which Enter answers and which any other key closes.
    /// Its `w` says a sentence.
    struct Asks;

    /// The call of [`Asks`].
    fn pause() -> Ask {
        Ask {
            what: "pause of reviewer, 01b8eec3".to_owned(),
            method: "POST",
            target: "/v1/sessions/s/interrupt".to_owned(),
            body: Vec::new(),
        }
    }

    impl Extension for Asks {
        fn bindings(&self) -> &'static [Binding] {
            &[]
        }

        fn on_key(&self, key: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
            match key {
                Key::Char('z') => Some(Reply::Open(Box::new(Question(String::new())))),
                Key::Char('w') => Some(Reply::Say("Choose a row first.".to_owned())),
                Key::Char('y') => Some(Reply::Open(Box::new(OfTheInbox(false)))),
                Key::Char('u') => Some(Reply::Open(Box::new(Long::default()))),
                Key::Char('t') => Some(Reply::Open(Box::new(Choice(Vec::new())))),
                Key::Char('r') => Some(Reply::Open(Box::new(Reads {
                    wants: true,
                    said: String::new(),
                }))),
                _ => None,
            }
        }
    }

    /// The question of [`Asks`], with what was pasted into it.
    struct Question(String);

    impl Panel for Question {
        fn title(&self) -> String {
            format!("pause? {}", self.0)
        }

        fn lines(&self, _: u16) -> Vec<String> {
            Vec::new()
        }

        fn on_key(&mut self, key: Key) -> PanelStep {
            match key {
                Key::Enter => PanelStep::Ask(pause()),
                Key::Char('w') => PanelStep::Settle,
                _ => PanelStep::Close,
            }
        }

        fn on_paste(&mut self, text: &str) -> bool {
            self.0.push_str(text);
            true
        }
    }

    /// A question about whether the inbox was read, which is another one once that changes.
    struct OfTheInbox(bool);

    impl Panel for OfTheInbox {
        fn title(&self) -> String {
            "the inbox?".to_owned()
        }

        fn lines(&self, _: u16) -> Vec<String> {
            Vec::new()
        }

        fn hears(&mut self, page: &Page) -> bool {
            core::mem::replace(&mut self.0, page.inbox_unread) != page.inbox_unread
        }

        fn on_key(&mut self, _: Key) -> PanelStep {
            PanelStep::Ask(pause())
        }
    }

    /// A question of sixty lines, which it moves by `j`: it takes Enter once every line was in sight.
    #[derive(Default)]
    struct Long {
        above: usize,
        seen: core::cell::Cell<usize>,
    }

    impl Long {
        const LINES: usize = 60;
    }

    impl Panel for Long {
        fn title(&self) -> String {
            "a long question?".to_owned()
        }

        fn lines(&self, _: u16) -> Vec<String> {
            (self.above..Self::LINES)
                .map(|line| format!("line {line}."))
                .collect()
        }

        fn moves(&self) -> bool {
            true
        }

        fn drawn(&self, sight: Sight) -> bool {
            let before = self.seen.get();
            if self.above <= before {
                self.seen.set(before.max(self.above + sight.shown));
            }
            before < Self::LINES && self.seen.get() == Self::LINES
        }

        fn on_key(&mut self, key: Key) -> PanelStep {
            match key {
                Key::Char('j') => self.above = (self.above + 1).min(Self::LINES - 1),
                Key::Enter if self.seen.get() == Self::LINES => return PanelStep::Ask(pause()),
                _ => {}
            }
            PanelStep::Stay
        }
    }

    /// A question that a digit answers and Enter confirms, with the keys that it heard were passed over.
    /// One of them but `j` takes the digit back.
    struct Choice(Vec<Key>);

    impl Panel for Choice {
        fn title(&self) -> String {
            format!("{:?}", self.0)
        }

        fn lines(&self, _: u16) -> Vec<String> {
            Vec::new()
        }

        fn on_key(&mut self, key: Key) -> PanelStep {
            match key {
                Key::Char('1') => {
                    self.0.clear();
                    PanelStep::Settle
                }
                Key::Enter if self.0.iter().all(|key| *key == Key::Char('j')) => {
                    PanelStep::Ask(pause())
                }
                _ => PanelStep::Stay,
            }
        }

        fn passed(&mut self, key: Key) -> bool {
            self.0.push(key);
            key != Key::Char('j')
        }
    }

    /// A question of what stands at a route, which Enter sends. It says what it was handed.
    struct Reads {
        wants: bool,
        said: String,
    }

    impl Panel for Reads {
        fn title(&self) -> String {
            self.said.clone()
        }

        fn lines(&self, _: u16) -> Vec<String> {
            Vec::new()
        }

        fn hears(&mut self, _: &Page) -> bool {
            self.wants = true;
            false
        }

        fn reads(&mut self) -> Option<String> {
            core::mem::take(&mut self.wants).then(|| "/v1/one".to_owned())
        }

        fn read(&mut self, answer: Result<Vec<u8>, Asked>) -> bool {
            let said = match answer {
                Ok(body) => String::from_utf8(body).expect("text"),
                Err(why) => format!("{why:?}"),
            };
            self.wants |= said == "again";
            core::mem::replace(&mut self.said, said) != self.said
        }

        fn conflicts(&mut self, why: &str) {
            self.wants = true;
            self.said = format!("conflict: {why}");
        }

        fn refused(&mut self, status: u16, why: &str) -> bool {
            self.wants = why == "Look again.";
            if self.wants {
                self.said = format!("refused {status}: {why}");
            }
            self.wants
        }

        fn taken(&self) -> Option<&'static str> {
            (self.said == "one").then_some("It is paused.")
        }

        fn on_key(&mut self, key: Key) -> PanelStep {
            match key {
                Key::Enter => PanelStep::Send(pause()),
                _ => PanelStep::Stay,
            }
        }
    }

    /// The title of the panel that is open.
    fn open(cockpit: &Cockpit) -> Option<String> {
        match &cockpit.view.overlay {
            Some(Overlay::Panel(panel)) => Some(panel.title()),
            _ => None,
        }
    }

    /// The numbers of the reads among `effects`.
    fn readings(effects: &[Effect]) -> Vec<Reading> {
        (effects.iter())
            .filter_map(|effect| match effect {
                Effect::Read(number, target) => {
                    assert_eq!(target, "/v1/one");
                    Some(*number)
                }
                _ => None,
            })
            .collect()
    }

    thread_local! {
        /// The calls whose end the extension of the test heard, and whether it keeps words.
        static HEARD: core::cell::RefCell<Vec<(String, bool)>> = core::cell::RefCell::default();
        static WORDS: core::cell::Cell<Option<&'static str>> = const { core::cell::Cell::new(None) };
    }

    /// An extension that hears how each call ended, has words for one that is not known, and keeps words.
    struct Hears;

    impl Extension for Hears {
        fn bindings(&self) -> &'static [Binding] {
            &[]
        }

        fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
            None
        }

        fn answered(&self, what: &str, answer: &Result<(), Undone>) -> Option<String> {
            HEARD.with_borrow_mut(|heard| heard.push((what.to_owned(), answer.is_ok())));
            matches!(answer, Err(Undone::NotKnown(_))).then(|| "Look first.".to_owned())
        }

        fn holds_words(&self) -> Option<&'static str> {
            WORDS.get()
        }
    }

    #[test]
    fn an_extension_hears_how_a_call_ended_also_with_its_panel_closed() {
        for closes in [false, true] {
            HEARD.take();
            let mut cockpit = asking();
            cockpit.extensions = &[&Asks, &Hears];
            typed(&mut cockpit, Key::Char('r'), at(0));
            cockpit.drawn(at(0), WHOLE);
            let sent = typed(&mut cockpit, Key::Enter, at(2_000));
            assert!(sent.iter().any(|effect| matches!(effect, Effect::Ask(_))));
            if closes {
                typed(&mut cockpit, Key::Esc, at(3_000));
                assert_eq!(open(&cockpit), None);
            }
            let what = pause().what;
            let answer = Err(Undone::NotKnown("nothing came".to_owned()));
            cockpit.on(
                Input::Answered {
                    what: what.clone(),
                    answer,
                },
                at(4_000),
            );
            assert_eq!(HEARD.take(), [(what, false)]);
            let said = cockpit
                .outcome
                .as_ref()
                .map(|outcome| outcome.said.as_str());
            assert_eq!(said, Some("Look first."), "{closes}");
        }
    }

    /// The event of an answer of the daemon to a command.
    pub(super) fn recorded(n: u32) -> Accepted {
        serde_json::from_value(serde_json::json!({
            "command": "019af463-8f9b-7004-8203-040506070809",
            "event": format!("019af463-8f9b-7004-8203-{n:012}"),
            "cursor": cursor(n),
        }))
        .expect("an answer")
    }

    thread_local! {
        /// The routes that [`Looks`] wants to read, each once, and what it heard and was handed.
        static WANTS: core::cell::RefCell<Vec<&'static str>> = const { core::cell::RefCell::new(Vec::new()) };
        static HANDED: core::cell::RefCell<Vec<String>> = const { core::cell::RefCell::new(Vec::new()) };
    }

    /// An extension that reads after its calls, and says what it read under a name of its own.
    struct Looks;

    impl Extension for Looks {
        fn bindings(&self) -> &'static [Binding] {
            &[]
        }

        fn on_key(&self, _: Key, _: Option<&Selected>, _: &Page) -> Option<Reply> {
            None
        }

        fn recorded(&self, what: &str, accepted: &Accepted) {
            let Accepted { event, cursor, .. } = accepted;
            HANDED.with_borrow_mut(|all| {
                all.push(format!("{what} is {event} at {}", cursor.as_str()))
            });
        }

        fn answered(&self, what: &str, _: &Result<(), Undone>) -> Option<String> {
            HANDED.with_borrow_mut(|all| all.push(format!("{what} ended")));
            None
        }

        fn reads(&self) -> Option<String> {
            WANTS.with_borrow_mut(|all| (!all.is_empty()).then(|| all.remove(0).to_owned()))
        }

        fn read(&self, answer: Result<Vec<u8>, Asked>) -> Option<Said> {
            let said =
                answer.map_or_else(|asked| why(&asked), |body| String::from_utf8(body).unwrap());
            HANDED.with_borrow_mut(|all| all.push(said.clone()));
            (said != "nothing").then(|| Said {
                what: "a look".to_owned(),
                said,
            })
        }

        fn has_failed(&self, said: &Said) -> bool {
            said.said.starts_with("It failed")
        }
    }

    /// The reads among `effects`, each with its number and its route.
    fn routes(effects: &[Effect]) -> Vec<(Reading, &str)> {
        (effects.iter())
            .filter_map(|effect| match effect {
                Effect::Read(number, target) => Some((*number, target.as_str())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn an_extension_hears_which_event_records_a_call_before_it_hears_how_the_call_ended() {
        HANDED.take();
        let mut cockpit = asking();
        cockpit.extensions = &[&Asks, &Looks];
        let what = pause().what;
        let accepted = recorded(7);
        let said = format!(
            "{what} is {} at {}",
            accepted.event,
            accepted.cursor.as_str()
        );
        let effects = cockpit.on(
            Input::Recorded {
                what: what.clone(),
                accepted,
            },
            at(0),
        );
        assert!(effects.is_empty(), "nothing is drawn or loaded by it");
        answers(&mut cockpit, &what, Ok(()), at(1));
        assert_eq!(HANDED.take(), [said, format!("{what} ended")]);
    }

    #[test]
    fn a_route_that_is_named_again_by_its_own_answer_waits_until_something_happens() {
        WANTS.set(vec!["/v1/a", "/v1/a", "/v1/b"]);
        let mut cockpit = asking();
        cockpit.extensions = &[&Asks, &Looks];
        let answer = |cockpit: &mut Cockpit, number| {
            let effects = cockpit.on(Input::Read(number, Ok(b"nothing".to_vec())), at(1));
            let routes = routes(&effects);
            routes
                .first()
                .map(|(number, of)| (*number, (*of).to_owned()))
        };
        let effects = answers(&mut cockpit, "a call", Ok(()), at(1));
        let first = routes(&effects)[0].0;
        assert_eq!(answer(&mut cockpit, first), None, "it would go round");
        let effects = answers(&mut cockpit, "another", Ok(()), at(1));
        let [(again, "/v1/a")] = routes(&effects)[..] else {
            panic!("it is asked for now: {effects:?}")
        };
        let next = answer(&mut cockpit, again).map(|(_, target)| target);
        assert_eq!(next.as_deref(), Some("/v1/b"), "another route goes at once");
    }

    #[test]
    fn an_extension_reads_after_a_call_one_route_at_a_time_and_what_it_says_stands_under_its_name()
    {
        HANDED.take();
        WANTS.set(vec!["/v1/a", "/v1/b", "/v1/c"]);
        let mut cockpit = asking();
        cockpit.extensions = &[&Asks, &Looks];
        let what = pause().what;
        let effects = answers(&mut cockpit, &what, Ok(()), at(1));
        let [(first, "/v1/a")] = routes(&effects)[..] else {
            panic!("{effects:?}")
        };
        // Another end, a change of the page and an answer to another number ask for nothing more meanwhile.
        assert!(routes(&answers(&mut cockpit, "another", Ok(()), at(2))).is_empty());
        let other = Input::Read(Reading(first.0 + 1), Ok(b"no".to_vec()));
        assert!(routes(&cockpit.on(other, at(3))).is_empty());
        HANDED.take();

        let effects = cockpit.on(Input::Read(first, Ok(b"nothing".to_vec())), at(4));
        let [(second, "/v1/b")] = routes(&effects)[..] else {
            panic!("{effects:?}")
        };
        assert_eq!(outcome(&cockpit), Some(("another", TAKEN, false)));
        let effects = cockpit.on(Input::Read(second, Ok(b"It is so.".to_vec())), at(5));
        assert_eq!(outcome(&cockpit), Some(("a look", "It is so.", false)));
        let [(third, "/v1/c")] = routes(&effects)[..] else {
            panic!("{effects:?}")
        };
        // Why there is no answer is handed on as well, and an answer comes once.
        cockpit.on(Input::Read(third, Err(Asked::NoDaemon)), at(6));
        cockpit.on(Input::Read(third, Ok(b"again".to_vec())), at(7));
        assert_eq!(
            HANDED.take(),
            ["nothing", "It is so.", why(&Asked::NoDaemon).as_str()]
        );
    }

    #[test]
    fn what_failed_after_all_takes_the_place_of_what_was_said_of_that_call_before() {
        WANTS.set(vec!["/v1/a", "/v1/b"]);
        let mut cockpit = asking();
        cockpit.extensions = &[&Asks, &Looks];
        let effects = answers(&mut cockpit, "another", Ok(()), at(1));
        let first = routes(&effects)[0].0;
        let effects = cockpit.on(Input::Read(first, Ok(b"It goes on.".to_vec())), at(2));
        let second = routes(&effects)[0].0;
        let behind = |cockpit: &Cockpit| cockpit.outcome.as_ref().map(|outcome| outcome.more);
        assert_eq!(outcome(&cockpit), Some(("a look", "It goes on.", false)));
        assert_eq!(behind(&cockpit), Some(1), "the other call");
        cockpit.on(Input::Read(second, Ok(b"It failed.".to_vec())), at(3));
        assert_eq!(outcome(&cockpit), Some(("a look", "It failed.", true)));
        assert_eq!(behind(&cockpit), Some(1), "the other call alone");
    }

    #[test]
    fn an_extension_reads_behind_a_panel_and_none_takes_the_answer_of_the_other() {
        HANDED.take();
        let mut cockpit = asking();
        cockpit.extensions = &[&Asks, &Looks];
        let panel = readings(&typed(&mut cockpit, Key::Char('r'), at(0)))[0];
        WANTS.set(vec!["/v1/a"]);
        let effects = answers(&mut cockpit, "another", Ok(()), at(1));
        assert!(
            routes(&effects).is_empty(),
            "the panel waits for its answer"
        );
        HANDED.take();
        let effects = cockpit.on(Input::Read(panel, Ok(b"one".to_vec())), at(2));
        let [(own, "/v1/a")] = routes(&effects)[..] else {
            panic!("{effects:?}")
        };
        assert_eq!(open(&cockpit).as_deref(), Some("one"));
        assert!(HANDED.take().is_empty());
        cockpit.on(Input::Read(own, Ok(b"two".to_vec())), at(3));
        assert_eq!(HANDED.take(), ["two"]);
        assert_eq!(open(&cockpit).as_deref(), Some("one"));
        // The panel closes before its answer: the answer that nobody takes frees the way.
        typed(&mut cockpit, Key::Esc, at(1_000));
        WANTS.set(vec!["/v1/b"]);
        let effects = cockpit.on(Input::Read(panel, Ok(b"late".to_vec())), at(1_001));
        assert_eq!(routes(&effects).len(), 1);
    }

    #[test]
    fn an_extension_may_read_after_the_page_changed() {
        let mut cockpit = asking();
        cockpit.extensions = &[&Looks];
        WANTS.set(vec!["/v1/a"]);
        let more = loaded(9, at(1));
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(more))), at(1));
        assert_eq!(routes(&effects).len(), 1, "{effects:?}");
    }

    #[test]
    fn a_person_who_quits_is_told_once_of_the_words_that_an_extension_keeps() {
        let mut cockpit = asking();
        cockpit.extensions = &[&Hears];
        WORDS.set(Some("for a test"));
        assert!(!typed(&mut cockpit, Key::Char('q'), at(0)).contains(&Effect::Quit));
        let said = cockpit
            .outcome
            .as_ref()
            .map(|outcome| outcome.said.as_str());
        assert_eq!(said, Some(super::unsent("for a test").as_str()));
        assert!(typed(&mut cockpit, Key::Char('q'), at(1_000)).contains(&Effect::Quit));
        WORDS.set(None);
        let mut cockpit = asking();
        cockpit.extensions = &[&Hears];
        assert!(typed(&mut cockpit, Key::Char('q'), at(0)).contains(&Effect::Quit));
    }

    #[test]
    fn a_panel_is_handed_the_answer_to_its_last_read_and_no_other() {
        let mut cockpit = asking();
        let first = readings(&typed(&mut cockpit, Key::Char('r'), at(0)));
        assert_eq!(first.len(), 1, "it is asked as the panel opens");
        let answer = |said: &str| Ok(said.as_bytes().to_vec());
        cockpit.on(Input::Read(first[0], answer("one")), at(100));
        assert_eq!(open(&cockpit).as_deref(), Some("one"));
        // A key that does nothing asks for nothing, and an answer comes once.
        assert!(readings(&typed(&mut cockpit, Key::Char('j'), at(2_000))).is_empty());
        cockpit.on(Input::Read(first[0], answer("again")), at(2_100));
        assert_eq!(open(&cockpit).as_deref(), Some("one"));

        // Of two reads the later one counts, in whatever order they are answered.
        let mut effects = Vec::new();
        for _ in 0..2 {
            let Some(Overlay::Panel(panel)) = &mut cockpit.view.overlay else {
                panic!("the panel is open")
            };
            let page = cockpit.page.as_ref().expect("a page");
            panel.hears(page);
            cockpit.panel_reads(&mut effects);
        }
        let two = readings(&effects);
        assert_eq!(two.len(), 2);
        cockpit.on(Input::Read(two[0], answer("early")), at(3_000));
        assert_eq!(open(&cockpit).as_deref(), Some("one"));
        let no = Asked::Refused {
            status: 501,
            title: "No".to_owned(),
        };
        cockpit.on(Input::Read(two[1], Err(no)), at(3_100));
        assert!(open(&cockpit).expect("open").contains("501"));

        // What comes for a panel that is gone reaches none that opened since.
        typed(&mut cockpit, Key::Esc, at(4_000));
        let gone = readings(&typed(&mut cockpit, Key::Char('r'), at(5_000)));
        typed(&mut cockpit, Key::Esc, at(5_100));
        cockpit.on(Input::Read(gone[0], answer("late")), at(5_200));
        assert_eq!(open(&cockpit), None);
        typed(&mut cockpit, Key::Char('r'), at(6_000));
        cockpit.on(Input::Read(gone[0], answer("late")), at(6_100));
        assert_eq!(open(&cockpit).as_deref(), Some(""));
    }

    #[test]
    fn a_panel_that_wants_to_read_again_as_its_answer_comes_is_asked_at_once() {
        let mut cockpit = asking();
        let first = readings(&typed(&mut cockpit, Key::Char('r'), at(0)));
        let came = Input::Read(first[0], Ok(b"again".to_vec()));
        let second = readings(&cockpit.on(came, at(100)));
        assert_eq!(second.len(), 1);
        assert_ne!(second, first);
        let came = Input::Read(second[0], Ok(b"one".to_vec()));
        assert!(readings(&cockpit.on(came, at(200))).is_empty());
        assert_eq!(open(&cockpit).as_deref(), Some("one"));
    }

    #[test]
    fn the_keys_rest_after_an_answer_that_changed_what_a_panel_asks() {
        for (said, sends) in [("one", true), ("two", false)] {
            let mut cockpit = asking();
            let number = readings(&typed(&mut cockpit, Key::Char('r'), at(0)));
            cockpit.on(Input::Read(number[0], Ok(b"one".to_vec())), at(1));
            cockpit.drawn(at(2), WHOLE);
            let mut effects = Vec::new();
            if let Some(Overlay::Panel(panel)) = &mut cockpit.view.overlay {
                panel.hears(cockpit.page.as_ref().expect("a page"));
            }
            cockpit.panel_reads(&mut effects);
            let now = 1 + SETTLE_MS;
            let again = readings(&effects)[0];
            cockpit.on(Input::Read(again, Ok(said.as_bytes().to_vec())), at(now));
            cockpit.drawn(at(now), WHOLE);
            let read = at(now + 1);
            let effects = cockpit.on(Input::Key(Key::Enter, read), read);
            assert_eq!(asks(&effects), sends, "{said}");
        }
    }

    /// A panel that has words for the end of its call gives them. One that has none, and one that the person left
    /// before the answer came, gets those of the cockpit.
    #[test]
    fn what_a_panel_says_of_a_call_that_the_daemon_took_stands_in_place_of_the_words_of_every_call()
    {
        for (read, leaves, said) in [
            ("one", false, "It is paused."),
            ("two", false, TAKEN),
            ("one", true, TAKEN),
        ] {
            let mut cockpit = asking();
            let number = readings(&typed(&mut cockpit, Key::Char('r'), at(0)));
            cockpit.on(Input::Read(number[0], Ok(read.as_bytes().to_vec())), at(1));
            cockpit.drawn(at(2), WHOLE);
            assert!(asks(&typed(&mut cockpit, Key::Enter, at(2_000))));
            if leaves {
                typed(&mut cockpit, Key::Esc, at(3_000));
            }
            let what = pause().what;
            answers(&mut cockpit, &what, Ok(()), at(4_000));
            assert_eq!(open(&cockpit), None);
            assert_eq!(outcome(&cockpit), Some((what.as_str(), said, false)));
        }
    }

    #[test]
    fn a_panel_stays_until_its_call_ends_and_hears_of_a_conflict() {
        let sending = || {
            let mut cockpit = asking();
            typed(&mut cockpit, Key::Char('r'), at(0));
            let effects = typed(&mut cockpit, Key::Enter, at(1_000));
            assert!(asks(&effects));
            assert_eq!(open(&cockpit).as_deref(), Some(""), "it stays");
            // It takes no key meanwhile, so it sends once.
            assert!(!asks(&typed(&mut cockpit, Key::Enter, at(3_000))));
            cockpit
        };
        let what = pause().what;
        let mut cockpit = sending();
        let conflict = || Err(Undone::Conflict("It changed.".to_owned()));
        let effects = answers(&mut cockpit, &what, conflict(), at(4_000));
        assert_eq!(readings(&effects).len(), 1, "it reads its route anew");
        assert!(!asks(&effects), "nothing is sent by itself");
        assert_eq!(open(&cockpit).as_deref(), Some("conflict: It changed."));
        assert!(cockpit.unanswered().is_empty() && cockpit.unseen().is_empty());
        cockpit.drawn(at(4_000), WHOLE);
        let soon = at(4_000 + SETTLE_MS - 1);
        assert!(!asks(&cockpit.on(Input::Key(Key::Enter, soon), soon)));

        for answer in [
            Ok(()),
            Err(Undone::Refused(422, "No.".to_owned())),
            Err(Undone::NotKnown("it broke".to_owned())),
        ] {
            let mut cockpit = sending();
            answers(&mut cockpit, &what, answer, at(4_000));
            assert_eq!(open(&cockpit), None);
            assert_eq!(outcome(&cockpit).map(|(of, ..)| of), Some(what.as_str()));
        }

        // A refusal that the panel says itself leaves it open, and it reads its route anew.
        let mut cockpit = sending();
        let refused = Err(Undone::Refused(422, "Look again.".to_owned()));
        let effects = answers(&mut cockpit, &what, refused, at(4_000));
        assert_eq!(readings(&effects).len(), 1);
        assert_eq!(open(&cockpit).as_deref(), Some("refused 422: Look again."));
        assert!(cockpit.unanswered().is_empty() && cockpit.unseen().is_empty());

        // Of a panel that the person closed meanwhile, the conflict is said as of every call.
        let mut cockpit = sending();
        typed(&mut cockpit, Key::Esc, at(3_500));
        typed(&mut cockpit, Key::Char('r'), at(3_600));
        answers(&mut cockpit, &what, conflict(), at(4_000));
        assert_eq!(
            open(&cockpit).as_deref(),
            Some(""),
            "another panel hears nothing"
        );
        assert_eq!(cockpit.unseen(), [format!("{what}: Refused. It changed.")]);
    }

    #[test]
    fn the_end_of_a_call_is_not_taken_for_that_of_another_one_of_its_name() {
        let mut cockpit = asking();
        let mut sent = Vec::new();
        for from in [0, 5_000, 10_000] {
            typed(&mut cockpit, Key::Char('r'), at(from));
            let effects = typed(&mut cockpit, Key::Enter, at(from + 1_000));
            sent.extend(effects.into_iter().filter_map(|effect| match effect {
                Effect::Ask(ask) => Some(ask.what),
                _ => None,
            }));
            if from < 10_000 {
                typed(&mut cockpit, Key::Esc, at(from + 2_000));
            }
        }
        let what = pause().what;
        assert_eq!(
            sent,
            [what.clone(), format!("{what} (2)"), format!("{what} (3)")]
        );
        let conflict = Err(Undone::Conflict("It changed.".to_owned()));
        let effects = answers(&mut cockpit, &sent[0], conflict, at(12_000));
        assert!(readings(&effects).is_empty());
        assert_eq!(
            open(&cockpit).as_deref(),
            Some(""),
            "the third is under way"
        );
        assert_eq!(cockpit.unanswered(), &sent[1..]);
        answers(&mut cockpit, &sent[2], Ok(()), at(13_000));
        assert_eq!(open(&cockpit), None);
        assert_eq!(cockpit.unanswered(), &sent[1..2]);
    }

    #[test]
    fn a_panel_hears_once_of_each_key_that_is_passed_over_and_the_key_does_nothing_else() {
        let heard = |cockpit: &Cockpit| match &cockpit.view.overlay {
            Some(Overlay::Panel(panel)) => panel.title(),
            _ => "closed".to_owned(),
        };
        for (between, sends) in [
            (None, true),
            (Some(Key::Char('j')), true),
            (Some(Key::Char('2')), false),
            (Some(Key::Other), false),
        ] {
            let mut cockpit = asking();
            typed(&mut cockpit, Key::Char('t'), at(0));
            typed(&mut cockpit, Key::Char('1'), at(SETTLE_MS));
            assert_eq!(
                heard(&cockpit),
                "[]",
                "a key that it took is not passed over"
            );
            let mut last = SETTLE_MS;
            if let Some(key) = between {
                last += SETTLE_MS - 1;
                let effects = typed(&mut cockpit, key, at(last));
                assert_eq!(effects, [Effect::Draw]);
                assert_eq!(heard(&cockpit), format!("{:?}", [key]));
            }
            // The rest begins anew, and Enter confirms what still stands after it.
            let effects = typed(&mut cockpit, Key::Enter, at(last + SETTLE_MS));
            assert_eq!(asks(&effects), sends, "{between:?}");
        }

        // One that waited while the frame of the question was drawn is heard as well. Where it changes
        // the question, the rest begins with the frame that shows the new one, else it goes on.
        for (key, sends) in [(Key::Char('j'), true), (Key::Char('2'), false)] {
            let mut cockpit = asking();
            typed(&mut cockpit, Key::Char('t'), at(0));
            cockpit.on(Input::Key(Key::Char('1'), at(1_000)), at(1_000));
            cockpit.drawn(at(5_000), WHOLE);
            let effects = cockpit.on(Input::Key(key, at(4_000)), at(5_001));
            assert_eq!(heard(&cockpit), format!("{:?}", [key]));
            assert_eq!(effects.contains(&Effect::Draw), !sends);
            if !sends {
                assert!(matches!(cockpit.rest, Rest::Undrawn));
                cockpit.drawn(at(6_000), WHOLE);
            }
            let effects = cockpit.on(Input::Key(Key::Enter, at(5_000 + SETTLE_MS)), at(9_000));
            assert_eq!(asks(&effects), sends, "{key:?}");
        }

        // The two that leave a question are never passed over, and a question that holds no choice
        // stands as it was.
        let mut cockpit = asking();
        typed(&mut cockpit, Key::Char('t'), at(0));
        typed(&mut cockpit, Key::Esc, at(1));
        assert_eq!(heard(&cockpit), "closed");
        typed(&mut cockpit, Key::Char('z'), at(1_000));
        typed(&mut cockpit, Key::Char('2'), at(1_001));
        assert!(asks(&typed(
            &mut cockpit,
            Key::Enter,
            at(1_001 + SETTLE_MS)
        )));
    }

    #[test]
    fn a_paste_that_a_question_does_not_take_as_text_takes_its_choice_back() {
        for text in ["2", "yes\r\n", ""] {
            // Each Enter has a cockpit of its own, since the panel would take the choice back at an Enter
            // that came too soon as well.
            for (after, enter) in [1, SETTLE_MS, 9_000]
                .into_iter()
                .flat_map(|after| [(after, 1), (after, 1 + SETTLE_MS)])
            {
                let mut cockpit = asking();
                typed(&mut cockpit, Key::Char('t'), at(0));
                typed(&mut cockpit, Key::Char('1'), at(SETTLE_MS));
                let pasted = SETTLE_MS + after;
                let effects = cockpit.on(Input::Paste(text.to_owned()), at(pasted));
                assert_eq!(effects, [Effect::Draw]);
                // The keys rest anew from the frame after it, and Enter then confirms nothing.
                assert!(matches!(cockpit.rest, Rest::Undrawn));
                cockpit.drawn(at(pasted), WHOLE);
                let effects = typed(&mut cockpit, Key::Enter, at(pasted + enter));
                assert!(!asks(&effects), "{text:?} {after} {enter}");
            }
        }
    }

    #[test]
    fn a_key_with_no_name_does_nothing_on_the_page_and_leaves_a_question() {
        let mut cockpit = asking();
        typed(&mut cockpit, Key::Char('w'), at(0));
        assert!(cockpit.shown(&[]).outcome.is_some());
        assert_eq!(typed(&mut cockpit, Key::Other, at(1_000)), []);
        assert!(
            cockpit.shown(&[]).outcome.is_some(),
            "the words stand until a key that does something"
        );
        typed(&mut cockpit, Key::Char('z'), at(2_000));
        assert!(cockpit.asks());
        let effects = typed(&mut cockpit, Key::Other, at(2_000 + SETTLE_MS));
        assert!(!asks(&effects) && !cockpit.asks());
        assert!(!asks(&typed(&mut cockpit, Key::Enter, at(9_000))));
    }

    #[test]
    fn a_long_question_takes_no_answer_that_was_typed_ahead_of_its_last_line() {
        let last = format!("line {}.", Long::LINES - 1);
        // Enter is read with the keys before it, or so long after the frame of the last line.
        for (rests, answers) in [
            (None, false),
            (Some(0), false),
            (Some(SETTLE_MS - 1), false),
            (Some(SETTLE_MS), true),
        ] {
            let mut cockpit = asking();
            let mut screen = TextScreen::new(80, 30);
            // Gives whether the last line is in sight, and whether something was asked.
            let mut hand = |key: Key, read: u64, now: u64| {
                let effects = cockpit.on(Input::Key(key, at(read)), at(now));
                if effects.contains(&Effect::Draw) {
                    let drawn = screen.draw(&cockpit.shown(&[])).expect("a frame");
                    cockpit.drawn(at(now), drawn);
                }
                (screen.last().contains(&last), asks(&effects))
            };
            hand(Key::Char('u'), 0, 0);
            // Every key was read at once, and each has its frame.
            let mut came = None;
            for n in 1..=50 {
                let now = 1_000 + n * 10;
                if hand(Key::Char('j'), 1_000, now).0 && came.is_none() {
                    came = Some(now);
                }
            }
            let came = came.expect("the last line came into sight");
            assert!(came > 1_010, "the first key showed it");
            let read = rests.map_or(1_000, |rest| came + rest);
            let (_, asked) = hand(Key::Enter, read, read.max(1_600));
            assert_eq!(asked, answers, "read at {read}, the last line at {came}");
        }
    }

    #[test]
    fn a_key_that_was_read_before_the_frame_of_a_changed_question_does_not_answer_it() {
        let mut cockpit = asking();
        typed(&mut cockpit, Key::Char('y'), at(0));
        let unread = Inbox::Unread(Asked::NoDaemon);
        cockpit.on(Input::Inbox(Box::new(unread)), at(5_000));
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(2, at(5_000))))), at(5_000));
        // The frame takes a second, and the key was read under it, long after the page came.
        frame(&mut cockpit, &effects, at(6_000), WHOLE);
        let effects = cockpit.on(Input::Key(Key::Enter, at(5_900)), at(6_001));
        assert!(!asks(&effects), "read before the frame of the new question");
        frame(&mut cockpit, &effects, at(6_001), WHOLE);
        // A key that is held repeats, and never rests.
        for ms in (6_010..9_000).step_by(33) {
            let effects = typed(&mut cockpit, Key::Enter, at(ms));
            assert!(!asks(&effects), "a held key at {ms}");
        }
        assert!(asks(&typed(
            &mut cockpit,
            Key::Enter,
            at(9_000 + SETTLE_MS)
        )));
    }

    #[test]
    fn a_question_that_the_page_changed_under_the_person_takes_a_key_only_after_a_rest() {
        let mut cockpit = asking();
        typed(&mut cockpit, Key::Char('y'), at(0));
        let comes = |cockpit: &mut Cockpit, n: u32, ms: u64| {
            let unread = Inbox::Unread(Asked::NoDaemon);
            cockpit.on(Input::Inbox(Box::new(unread)), at(ms));
            let answers = Input::Loaded(Box::new(Ok(loaded(n, at(ms)))));
            let effects = cockpit.on(answers, at(ms));
            assert!(effects.contains(&Effect::Draw), "the page changed");
            frame(cockpit, &effects, at(ms), WHOLE);
        };
        comes(&mut cockpit, 2, 1_000);
        assert!(!asks(&typed(&mut cockpit, Key::Enter, at(1_100))));
        // A page that changed beside the question leaves the rest as it was.
        comes(&mut cockpit, 3, 61_000);
        assert!(asks(&typed(&mut cockpit, Key::Enter, at(61_100))));
    }

    /// A key that is read at `at` and taken at once, and the frame that it asks for, drawn at once.
    fn typed(cockpit: &mut Cockpit, key: Key, at: Timestamp) -> Vec<Effect> {
        let effects = cockpit.on(Input::Key(key, at), at);
        frame(cockpit, &effects, at, WHOLE);
        effects
    }

    /// A frame that holds the page and all of what is open over it.
    const WHOLE: Drawn = Drawn {
        page: true,
        open: true,
        completes: false,
    };

    /// A frame of a window that is too small for the page.
    const SMALL: Drawn = Drawn {
        page: false,
        open: false,
        completes: false,
    };

    /// The frame that `effects` ask for, drawn at `at` as `drawn` says.
    fn frame(cockpit: &mut Cockpit, effects: &[Effect], at: Timestamp, drawn: Drawn) {
        if effects.contains(&Effect::Draw) {
            cockpit.drawn(at, drawn);
        }
    }

    /// The answer of a call that is named so, taken at `at`, and the frame that it asks for.
    fn answers(
        cockpit: &mut Cockpit,
        what: &str,
        answer: Result<(), Undone>,
        at: Timestamp,
    ) -> Vec<Effect> {
        let what = what.to_owned();
        let effects = cockpit.on(Input::Answered { what, answer }, at);
        frame(cockpit, &effects, at, WHOLE);
        effects
    }

    /// Why a call was not sent.
    fn unsent() -> Undone {
        Undone::NotSent("no daemon runs in this home".to_owned())
    }

    /// Two calls, `stop of a` and `stop of b`, of which neither is answered yet.
    fn two_calls() -> Cockpit {
        let mut cockpit = asking();
        for what in ["stop of a", "stop of b"] {
            cockpit.unanswered.push(what.to_owned());
            cockpit.outcomes.push(Outcome::of(what, GOING, false));
        }
        cockpit.says(&mut Vec::new());
        cockpit
    }

    #[test]
    fn the_words_of_a_call_that_is_not_known_deny_no_answer_that_came() {
        let mut cockpit = two_calls();
        let failed = Undone::NotKnown("the daemon answered 503: No".to_owned());
        answers(&mut cockpit, "stop of a", Err(failed), at(1_000));
        let said = "Not known, so look at it before you ask again: the daemon may have taken it all \
                    the same: the daemon answered 503: No";
        assert_eq!(outcome(&cockpit), Some(("stop of a", said, true)));
    }

    #[test]
    fn an_answer_takes_the_words_of_another_call_from_the_screen_only_after_a_key() {
        let broken = || Err(Undone::NotKnown("the connection broke".to_owned()));
        let unknown = format!("{UNKNOWN} the connection broke");
        for bad_first in [true, false] {
            let mut cockpit = two_calls();
            let (a, b) = if bad_first {
                (broken(), Ok(()))
            } else {
                (Ok(()), broken())
            };
            let (bad, good) = if bad_first {
                ("stop of a", "stop of b")
            } else {
                ("stop of b", "stop of a")
            };
            answers(&mut cockpit, "stop of a", a, at(1_000));
            answers(&mut cockpit, "stop of b", b, at(1_020));
            // What the person has to see to stands first, and the frame counts the other.
            assert_eq!(outcome(&cockpit), Some((bad, unknown.as_str(), true)));
            assert_eq!(
                cockpit.shown(&[]).outcome.map(|outcome| outcome.more),
                Some(1)
            );
            typed(&mut cockpit, Key::Char('v'), at(2_000));
            assert_eq!(outcome(&cockpit), Some((good, TAKEN, false)));
            assert_eq!(
                cockpit.shown(&[]).outcome.map(|outcome| outcome.more),
                Some(0)
            );
            // A key that was read before these words stood there takes them not away.
            cockpit.on(Input::Key(Key::Char('v'), at(1_990)), at(2_010));
            assert_eq!(outcome(&cockpit), Some((good, TAKEN, false)));
            typed(&mut cockpit, Key::Char('v'), at(3_000));
            assert_eq!(outcome(&cockpit), None);
        }
        // Why a key did nothing stands before both, and takes neither away.
        let mut cockpit = two_calls();
        answers(&mut cockpit, "stop of a", broken(), at(1_000));
        typed(&mut cockpit, Key::Char('v'), at(1_500));
        answers(&mut cockpit, "stop of b", broken(), at(2_000));
        cockpit.note = Some(Outcome::of("", "Choose a row first.", false));
        cockpit.says(&mut Vec::new());
        cockpit.drawn(at(2_100), WHOLE);
        assert_eq!(
            cockpit.shown(&[]).outcome.map(|outcome| outcome.more),
            Some(1)
        );
        typed(&mut cockpit, Key::Char('v'), at(3_000));
        assert_eq!(
            outcome(&cockpit),
            Some(("stop of b", unknown.as_str(), true))
        );
    }

    #[test]
    fn the_calls_that_have_no_answer_yet_are_counted_and_a_quit_says_how_many_they_are() {
        let more = |cockpit: &Cockpit| cockpit.shown(&[]).outcome.map(|outcome| outcome.more);
        let mut cockpit = two_calls();
        assert_eq!(outcome(&cockpit), Some(("stop of b", GOING, false)));
        assert_eq!(more(&cockpit), Some(1), "the call before is open as well");
        // Why a key did nothing stands before both.
        cockpit.note = Some(Outcome::of("", "Choose a row first.", false));
        cockpit.says(&mut Vec::new());
        assert_eq!(more(&cockpit), Some(2));
        let mut cockpit = two_calls();
        typed(&mut cockpit, Key::Char('q'), at(1_000));
        let said = leaving(1);
        assert_eq!(outcome(&cockpit), Some(("stop of a", said.as_str(), true)));
        assert!(said.contains("to this call and one more."), "{said}");
        assert_eq!(more(&cockpit), Some(0), "the words count them");
        assert!(leaving(2).contains("to this call and 2 more."));
    }

    #[test]
    fn an_answer_that_comes_while_a_question_is_open_waits_behind_it() {
        let mut cockpit = asking();
        cockpit.unanswered.push("stop of a".to_owned());
        typed(&mut cockpit, Key::Char('z'), at(0));
        answers(&mut cockpit, "stop of a", Err(unsent()), at(900));
        assert_eq!(outcome(&cockpit), None, "nothing covers the question");
        // The key that answers the question takes no words away that were not on the screen.
        assert!(asks(&typed(&mut cockpit, Key::Enter, at(1_000))));
        let said = "Not sent: no daemon runs in this home.";
        assert_eq!(outcome(&cockpit), Some(("stop of a", said, true)));
    }

    #[test]
    fn a_quit_names_the_call_that_has_no_answer_and_leaves_no_words_unseen() {
        let mut cockpit = two_calls();
        typed(&mut cockpit, Key::Char('q'), at(1_000));
        assert_eq!(
            outcome(&cockpit),
            Some(("stop of a", leaving(1).as_str(), true))
        );
        assert_eq!(
            answers(&mut cockpit, "stop of a", Ok(()), at(1_100)),
            [Effect::Draw]
        );
        assert_eq!(
            outcome(&cockpit),
            Some(("stop of b", leaving(0).as_str(), true)),
            "and not of the one that was taken"
        );
        assert!(answers(&mut cockpit, "stop of b", Ok(()), at(1_200)).contains(&Effect::Quit));

        // The answer to the later call leaves the earlier one without one.
        let mut cockpit = two_calls();
        answers(&mut cockpit, "stop of b", Ok(()), at(1_000));
        assert_eq!(cockpit.unanswered(), ["stop of a"]);

        // Two calls that failed: the first quit takes away the one that stood, and shows the other.
        let mut cockpit = two_calls();
        for what in ["stop of a", "stop of b"] {
            answers(&mut cockpit, what, Err(unsent()), at(1_000));
        }
        assert_eq!(
            typed(&mut cockpit, Key::Char('q'), at(2_000)),
            [Effect::Draw]
        );
        assert_eq!(outcome(&cockpit).map(|(what, ..)| what), Some("stop of b"));
        assert!(typed(&mut cockpit, Key::Char('q'), at(3_000)).contains(&Effect::Quit));

        // Of three, the second quit leaves with the last one unseen, and the binary is told of it.
        let mut cockpit = two_calls();
        cockpit.unanswered.push("stop of c".to_owned());
        let refused = || Err(Undone::Refused(422, "No.".to_owned()));
        for what in ["stop of a", "stop of b", "stop of c"] {
            answers(&mut cockpit, what, refused(), at(1_000));
        }
        assert_eq!(cockpit.unseen().len(), 3);
        typed(&mut cockpit, Key::Char('q'), at(2_000));
        assert!(typed(&mut cockpit, Key::Char('q'), at(3_000)).contains(&Effect::Quit));
        assert_eq!(cockpit.unseen(), ["stop of c: Refused. No."]);
        // In a window too small for the page no frame showed any.
        let mut cockpit = two_calls();
        cockpit.on(
            Input::Answered {
                what: "stop of a".to_owned(),
                answer: refused(),
            },
            at(1_000),
        );
        for ms in [2_000, 3_000] {
            cockpit.drawn(at(ms), SMALL);
            cockpit.on(Input::Key(Key::Char('q'), at(ms)), at(ms));
        }
        assert_eq!(cockpit.unseen(), ["stop of a: Refused. No."]);
        assert_eq!(cockpit.unanswered(), ["stop of b"]);

        // A quit from a question says so in the place of the question.
        let mut cockpit = two_calls();
        typed(&mut cockpit, Key::Char('z'), at(1_000));
        assert_eq!(
            typed(&mut cockpit, Key::Ctrl('c'), at(1_100)),
            [Effect::Draw]
        );
        assert_eq!(
            outcome(&cockpit),
            Some(("stop of a", leaving(1).as_str(), true))
        );
        assert!(typed(&mut cockpit, Key::Ctrl('c'), at(1_200)).contains(&Effect::Quit));

        // So do words that waited behind the question.
        let mut cockpit = asking();
        cockpit.unanswered.push("stop of a".to_owned());
        typed(&mut cockpit, Key::Char('z'), at(0));
        answers(&mut cockpit, "stop of a", Err(unsent()), at(900));
        assert_eq!(
            typed(&mut cockpit, Key::Ctrl('c'), at(1_000)),
            [Effect::Draw]
        );
        assert_eq!(outcome(&cockpit).map(|(what, ..)| what), Some("stop of a"));
        assert!(typed(&mut cockpit, Key::Ctrl('c'), at(2_000)).contains(&Effect::Quit));
    }

    #[test]
    fn a_window_too_small_for_the_page_shows_no_question_and_takes_no_answer_to_it() {
        let size = |width, height| Input::Resize { width, height };
        let mut cockpit = asking();
        cockpit.on(Input::Key(Key::Char('z'), at(0)), at(0));
        cockpit.drawn(at(0), SMALL);
        let effects = cockpit.on(Input::Key(Key::Enter, at(9_000)), at(9_000));
        assert!(!asks(&effects), "the question is on no frame");
        cockpit.drawn(at(9_000), SMALL);
        // It is read from the first frame that holds it, and again from that of each new size.
        for from in [10_000, 20_000] {
            cockpit.on(size(80, 20), at(from));
            cockpit.drawn(at(from), WHOLE);
            let effects = cockpit.on(Input::Key(Key::Enter, at(from + 400)), at(from + 400));
            assert!(!asks(&effects), "{from}");
            cockpit.drawn(at(from + 400), WHOLE);
        }
        assert!(asks(&typed(&mut cockpit, Key::Enter, at(30_000))));

        // Nor does a key there take away words that no frame showed.
        let mut cockpit = two_calls();
        let failed = Input::Answered {
            what: "stop of a".to_owned(),
            answer: Err(unsent()),
        };
        cockpit.on(failed, at(1_000));
        cockpit.drawn(at(1_000), SMALL);
        cockpit.on(Input::Key(Key::Char('v'), at(2_000)), at(2_000));
        assert_eq!(outcome(&cockpit).map(|(what, ..)| what), Some("stop of a"));
        // Nor one that was read before the frame that shows them was drawn, and waited meanwhile.
        cockpit.drawn(at(5_000), WHOLE);
        cockpit.on(Input::Key(Key::Char('v'), at(4_999)), at(5_001));
        assert_eq!(outcome(&cockpit).map(|(what, ..)| what), Some("stop of a"));
        cockpit.on(Input::Key(Key::Char('v'), at(5_002)), at(5_002));
        assert_ne!(outcome(&cockpit).map(|(what, ..)| what), Some("stop of a"));
    }

    #[test]
    fn a_question_of_which_a_line_was_left_out_begins_its_rest_with_the_frame_that_shows_it_all() {
        let part = Drawn {
            open: false,
            ..WHOLE
        };
        let mut cockpit = asking();
        typed(&mut cockpit, Key::Char('z'), at(0));
        // It stood whole for a while, and then a line found no room.
        cockpit.drawn(at(300), part);
        let read = |cockpit: &mut Cockpit, ms| cockpit.on(Input::Key(Key::Enter, at(ms)), at(ms));
        assert!(!asks(&read(&mut cockpit, 2_000)));
        cockpit.drawn(at(2_000), part);
        cockpit.drawn(at(3_000), WHOLE);
        assert!(!asks(&read(&mut cockpit, 3_000 + SETTLE_MS - 1)));
        cockpit.drawn(at(4_000), WHOLE);
        // A frame that shows it whole again begins nothing anew.
        cockpit.drawn(at(4_100), WHOLE);
        assert!(asks(&read(&mut cockpit, 4_000 + SETTLE_MS)));
    }

    #[test]
    fn a_call_that_goes_out_changes_the_words_of_no_other_call_of_its_name() {
        let mut cockpit = asking();
        let going = || Input::Going {
            what: "stop of a".to_owned(),
        };
        for (said, bad) in [("Refused. No", true), (WAITING, false)] {
            cockpit.outcomes.push(Outcome::of("stop of a", said, bad));
        }
        cockpit.on(going(), at(0));
        let said: Vec<&str> = (cockpit.outcomes.iter())
            .map(|outcome| outcome.said.as_str())
            .collect();
        assert_eq!(said, ["Refused. No", GOING]);
    }

    /// Whether some of the effects is a call of the API.
    fn asks(effects: &[Effect]) -> bool {
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Ask(_)))
    }

    /// [`opened`], with [`Asks`] as its one extension.
    fn asking() -> Cockpit {
        let (mut cockpit, _) = opened();
        cockpit.extensions = &[&Asks];
        cockpit
    }

    /// What the frame says of the last call: its name, its words, and whether it is bad.
    fn outcome(cockpit: &Cockpit) -> Option<(&str, &str, bool)> {
        cockpit
            .shown(&[])
            .outcome
            .map(|outcome| (outcome.what.as_str(), outcome.said.as_str(), outcome.bad))
    }

    #[test]
    fn neither_a_paste_that_comes_as_keys_nor_a_typed_word_answers_what_its_letter_opened() {
        // A word typed with 200 ms between its letters, its Enter right after the `z`.
        let mut cockpit = asking();
        for (after, key) in [Key::Char('z'), Key::Enter, Key::Enter]
            .into_iter()
            .enumerate()
        {
            let effects = typed(&mut cockpit, key, after_ms(start(), 200 * after as u64));
            assert!(
                !effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::Ask(_))),
                "the word asks nothing: {effects:?}"
            );
        }

        let mut cockpit = asking();
        let at = start();
        // Each letter a millisecond after the one before, as a console of Windows gives a paste.
        for (after, key) in [Key::Char('z'), Key::Enter, Key::Char('n'), Key::Enter]
            .into_iter()
            .enumerate()
        {
            let effects = typed(&mut cockpit, key, after_ms(at, after as u64));
            assert!(
                !effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::Ask(_))),
                "the paste asks nothing: {effects:?}"
            );
        }
        assert!(matches!(cockpit.view.overlay, Some(Overlay::Panel(_))));
        // The last letter came at 3, and a key short of the wait after it starts the wait again.
        let again = 3 + SETTLE_MS - 1;
        typed(&mut cockpit, Key::Enter, after_ms(at, again));
        typed(&mut cockpit, Key::Enter, after_ms(at, again + 1));
        assert!(matches!(cockpit.view.overlay, Some(Overlay::Panel(_))));
        // The person read the question, and answers it.
        let answered = after_ms(at, again + 1 + SETTLE_MS);
        let effects = typed(&mut cockpit, Key::Enter, answered);
        assert!(effects.contains(&Effect::Ask(pause())), "{effects:?}");
        assert!(cockpit.view.overlay.is_none());

        // A panel that asks another question waits for the keys to rest again.
        let asked = after_ms(at, 20_000);
        typed(&mut cockpit, Key::Char('z'), asked);
        let asked = after_ms(asked, 1_000);
        typed(&mut cockpit, Key::Char('w'), asked);
        let effects = typed(&mut cockpit, Key::Enter, after_ms(asked, 1));
        assert_eq!(effects, [Effect::Draw], "the rest of a paste");
        let effects = typed(&mut cockpit, Key::Enter, after_ms(asked, 1 + SETTLE_MS));
        // The first one has no answer yet, so this one has a name of its own.
        let mut second = pause();
        second.what.push_str(" (2)");
        assert!(effects.contains(&Effect::Ask(second)), "{effects:?}");

        // Esc and Ctrl+C leave at once.
        let mut cockpit = asking();
        let later = after_ms(at, 30_000);
        typed(&mut cockpit, Key::Char('z'), later);
        typed(&mut cockpit, Key::Esc, later);
        assert!(cockpit.view.overlay.is_none());
        typed(&mut cockpit, Key::Char('z'), later);
        assert_eq!(typed(&mut cockpit, Key::Ctrl('c'), later), [Effect::Quit]);
    }

    /// A screen of this size that takes this long for a frame, by the clock of the cockpit.
    struct Slow {
        clock: SimulatedClock,
        takes: u64,
        size: (u16, u16),
    }

    impl Screen for Slow {
        fn size(&mut self) -> io::Result<(u16, u16)> {
            Ok(self.size)
        }

        fn draw(&mut self, shown: &Shown<'_>) -> io::Result<Drawn> {
            self.clock
                .advance(Duration::from_millis(self.takes).expect("a span"));
            TextScreen::new(self.size.0, self.size.1).draw(shown)
        }
    }

    /// What [`drive`] asked to be done.
    #[derive(Default)]
    struct Done(Vec<Effect>);

    impl Doer for Done {
        fn act(&mut self, effect: Effect) {
            self.0.push(effect);
        }
    }

    /// Whether the keys that were read at these times ask something, on a screen of this size that takes
    /// so long for a frame. They wait while the frame of the question is drawn.
    fn asks_on(size: (u16, u16), takes: u64, keys: &[(Key, u64)]) -> bool {
        let mut cockpit = asking();
        let clock = SimulatedClock::new(start());
        let (post, inputs) = inputs::channel();
        for (key, read) in keys {
            post.send(Input::Key(*key, at(*read))).expect("taken");
        }
        drop(post);
        let mut screen = Slow {
            clock: clock.clone(),
            takes,
            size,
        };
        let mut done = Done::default();
        drive(
            &mut cockpit,
            Vec::new(),
            &inputs,
            &clock,
            &mut screen,
            &mut done,
            &[&Asks],
        )
        .expect("the cockpit runs");
        asks(&done.0)
    }

    #[test]
    fn only_a_screen_that_holds_the_page_shows_a_question() {
        let keys = [(Key::Char('z'), 0), (Key::Enter, 9_000)];
        assert!(asks_on((NARROWEST, LOWEST), 1, &keys));
        assert!(!asks_on((NARROWEST - 1, LOWEST), 1, &keys));
        assert!(!asks_on((NARROWEST, LOWEST - 1), 1, &keys));
    }

    #[test]
    fn a_frame_that_takes_long_makes_no_early_key_a_late_one() {
        let ends = |takes, keys: &[(Key, u64)]| asks_on((80, 24), takes, keys);
        let (z, enter) = (Key::Char('z'), Key::Enter);
        for takes in [0, 1, 600, 5_000] {
            assert!(!ends(takes, &[(z, 0), (enter, 1)]), "{takes} ms a frame");
            // Read while the frame was drawn, or right after it.
            assert!(!ends(takes, &[(z, 0), (enter, takes)]), "{takes} ms");
            assert!(
                !ends(takes, &[(z, 0), (enter, takes + SETTLE_MS - 1)]),
                "{takes} ms"
            );
            assert!(
                ends(takes, &[(z, 0), (enter, takes + SETTLE_MS)]),
                "{takes} ms a frame: the question was read"
            );
        }
    }

    #[test]
    fn a_clock_that_is_set_back_does_not_end_the_wait_of_a_question() {
        for back in [1, 400, 3_600_000] {
            let mut cockpit = asking();
            let shown = at(3_700_000);
            typed(&mut cockpit, Key::Char('z'), shown);
            let earlier = at(3_700_000 - back);
            let effects = typed(&mut cockpit, Key::Enter, earlier);
            assert!(!asks(&effects), "{back} ms back");
            // The wait counts from the frame after that key, by the clock as it stands now.
            let effects = typed(&mut cockpit, Key::Enter, after_ms(earlier, SETTLE_MS - 1));
            assert!(!asks(&effects), "{back} ms back");
            let read = after_ms(earlier, 2 * SETTLE_MS - 1);
            assert!(asks(&typed(&mut cockpit, Key::Enter, read)), "{back} ms");
        }
    }

    #[test]
    fn a_question_that_is_on_no_frame_yet_takes_no_key() {
        let mut cockpit = asking();
        cockpit.on(Input::Key(Key::Char('z'), at(0)), at(0));
        let effects = cockpit.on(Input::Key(Key::Enter, at(9_000)), at(9_000));
        assert_eq!(effects, [Effect::Draw]);
    }

    #[test]
    fn a_call_is_said_to_wait_until_it_goes_and_then_to_be_on_its_way() {
        let what = "pause of reviewer, 01b8eec3";
        let going = || Input::Going {
            what: what.to_owned(),
        };
        let mut cockpit = asking();
        typed(&mut cockpit, Key::Char('z'), at(0));
        typed(&mut cockpit, Key::Enter, at(1_000));
        assert_eq!(outcome(&cockpit), Some((what, WAITING, false)));
        assert_eq!(cockpit.on(going(), at(1_010)), [Effect::Draw]);
        assert_eq!(outcome(&cockpit), Some((what, GOING, false)));
        cockpit.drawn(at(1_010), WHOLE);
        // A key took the words away: that the call goes brings none back, and its answer does.
        typed(&mut cockpit, Key::Char('v'), at(1_020));
        assert_eq!(cockpit.on(going(), at(1_030)), []);
        assert_eq!(outcome(&cockpit), None);
    }

    #[test]
    fn a_person_who_quits_before_a_call_is_answered_is_told_and_leaves_once_it_was_taken() {
        let what = "pause of reviewer, 01b8eec3";
        let answered = |answer| Input::Answered {
            what: what.to_owned(),
            answer,
        };
        let quits = || {
            let mut cockpit = asking();
            typed(&mut cockpit, Key::Char('z'), at(0));
            typed(&mut cockpit, Key::Enter, at(1_000));
            let effects = typed(&mut cockpit, Key::Char('q'), at(1_100));
            assert_eq!(effects, [Effect::Draw], "it does not leave in silence");
            assert_eq!(outcome(&cockpit), Some((what, leaving(0).as_str(), true)));
            cockpit
        };
        // The daemon took it: the cockpit leaves.
        let mut cockpit = quits();
        assert_eq!(cockpit.on(answered(Ok(())), at(1_200)), [Effect::Quit]);
        assert!(cockpit.unanswered().is_empty());
        // The daemon did not: the person stays, and reads why.
        let mut cockpit = quits();
        let refused = Undone::Refused(422, "No.".to_owned());
        let effects = cockpit.on(answered(Err(refused)), at(1_200));
        assert_eq!(effects, [Effect::Draw]);
        cockpit.drawn(at(1_200), WHOLE);
        assert_eq!(outcome(&cockpit), Some((what, "Refused. No.", true)));
        let effects = typed(&mut cockpit, Key::Char('q'), at(1_300));
        assert!(effects.contains(&Effect::Quit), "nothing waits any more");
        // The second quit leaves at once, and the binary is told which call had no answer.
        for key in [Key::Char('q'), Key::Ctrl('c')] {
            let mut cockpit = quits();
            let effects = typed(&mut cockpit, key, at(1_200));
            assert!(effects.contains(&Effect::Quit));
            assert_eq!(cockpit.unanswered(), [what]);
        }
        // Another key stays, and the next quit tells it again.
        let mut cockpit = quits();
        typed(&mut cockpit, Key::Char('v'), at(1_200));
        let effects = typed(&mut cockpit, Key::Char('q'), at(1_300));
        assert_eq!(effects, [Effect::Draw]);
        assert_eq!(outcome(&cockpit), Some((what, leaving(0).as_str(), true)));
    }

    #[test]
    fn a_paste_is_no_key_and_reaches_an_open_panel_as_text() {
        let mut cockpit = asking();
        // On the page a paste does nothing: its `q` does not quit and its `z` opens nothing.
        let effects = cockpit.on(Input::Paste("qz\r".to_owned()), start());
        assert_eq!(effects, []);
        assert!(cockpit.view.overlay.is_none());
        typed(&mut cockpit, Key::Char('z'), start());
        let effects = cockpit.on(Input::Paste("y\r".to_owned()), after_ms(start(), 5_000));
        assert_eq!(effects, [Effect::Draw]);
        let Some(Overlay::Panel(panel)) = &cockpit.view.overlay else {
            panic!("a paste closes no question");
        };
        assert_eq!(panel.title(), "pause? y\r");
    }

    #[test]
    fn what_became_of_a_call_stands_until_the_next_key_whatever_loads_meanwhile() {
        let title = "The setting steer of the installation is off.";
        let refused = || Undone::Refused(422, title.to_owned());
        let not_known = || Undone::NotKnown("the connection broke".to_owned());
        let broken = || Asked::Broken("the connection broke".to_owned());
        let unknown = format!("{UNKNOWN} the connection broke");
        let what = "pause of reviewer, 01b8eec3";
        for (answer, said, bad) in [
            (Ok(()), TAKEN.to_owned(), false),
            (Err(refused()), format!("Refused. {title}"), true),
            (Err(not_known()), unknown, true),
            (
                Err(unsent()),
                "Not sent: no daemon runs in this home.".to_owned(),
                true,
            ),
        ] {
            let mut cockpit = asking();
            let at = start();
            typed(&mut cockpit, Key::Char('z'), at);
            typed(&mut cockpit, Key::Enter, after_ms(at, 1_000));
            assert_eq!(outcome(&cockpit), Some((what, WAITING, false)));
            let trouble = cockpit.shown(&[]).trouble.map(str::to_owned);
            cockpit.on(
                Input::Answered {
                    what: what.to_owned(),
                    answer,
                },
                after_ms(at, 1_040),
            );
            assert_eq!(outcome(&cockpit), Some((what, said.as_str(), bad)));
            assert_eq!(
                cockpit.shown(&[]).trouble.map(str::to_owned),
                trouble,
                "the head is of the loads"
            );
            // A load, a load that fails, and a minute: it stands.
            let answers = Box::new(Ok(loaded(2, after_ms(at, 1_080))));
            cockpit.on(Input::Loaded(answers), after_ms(at, 1_080));
            cockpit.on(Input::Loaded(Box::new(Err(broken()))), after_ms(at, 2_000));
            cockpit.due(after_ms(at, 70_000));
            cockpit.drawn(after_ms(at, 70_000), WHOLE);
            assert_eq!(outcome(&cockpit), Some((what, said.as_str(), bad)));
            // The next key takes it away, whatever else it does.
            let effects = typed(&mut cockpit, Key::Char('v'), after_ms(at, 80_000));
            assert_eq!(outcome(&cockpit), None);
            assert!(effects.contains(&Effect::Draw), "{effects:?}");
        }
    }

    #[test]
    fn a_key_that_does_nothing_says_why_until_the_next_key() {
        let mut cockpit = asking();
        let effects = typed(&mut cockpit, Key::Char('w'), start());
        assert_eq!(effects, [Effect::Draw]);
        assert_eq!(outcome(&cockpit), Some(("", "Choose a row first.", false)));
        typed(&mut cockpit, Key::Char('v'), start());
        assert_eq!(outcome(&cockpit), None);
    }

    #[test]
    fn an_event_marks_the_lists_and_its_run_and_a_left_marks_the_lists_alone() {
        let (Frame::Event(item), run) = event(2) else {
            unreachable!("an event frame")
        };
        let mut stale = Stale::default();
        stale.mark(&item);
        assert!(stale.lists && !stale.all);
        assert_eq!(stale.runs, BTreeSet::from([run]));
        let Frame::Event(gone) = left(3) else {
            unreachable!("an event frame")
        };
        let mut stale = Stale::default();
        stale.mark(&gone);
        assert!(stale.lists && stale.runs.is_empty());
    }

    #[test]
    fn a_burst_for_forty_cards_loads_at_most_once_per_gap() {
        let (mut cockpit, _) = opened();
        let clock = SimulatedClock::new(start());
        let (frame, run) = event(2);
        // Forty cards each give an event every 37 ms for three seconds, and each load takes 90 ms.
        let burst_ms = 3_000;
        let mut starts: Vec<Timestamp> = Vec::new();
        let mut asked = Stale::default();
        let mut answer_at: Option<Timestamp> = None;
        let mut next_event = 0;
        let mut now_ms = 0;
        while now_ms <= burst_ms + 2 * RELOAD_GAP_MS {
            clock.set(at(now_ms));
            let now = clock.now();
            let mut effects = Vec::new();
            if now_ms == next_event && now_ms <= burst_ms {
                effects.extend(cockpit.on(news_on(1, frame.clone()), now));
                next_event += 37;
            }
            if answer_at == Some(now) {
                answer_at = None;
                effects.extend(cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), now));
            }
            if cockpit.next_due().is_some_and(|due| due <= now) {
                effects.extend(cockpit.due(now));
            }
            for stale in loads(&effects) {
                assert!(
                    answer_at.is_none(),
                    "one load at a time: {starts:?} and {now}"
                );
                starts.push(now);
                merge(&mut asked, stale);
                answer_at = Some(after_ms(now, 90));
            }
            now_ms += 1;
        }
        let gap = Duration::from_millis(RELOAD_GAP_MS).expect("a gap");
        for pair in starts.windows(2) {
            assert!(
                pair[1].since(pair[0]).is_some_and(|since| since >= gap),
                "two loads start less than {RELOAD_GAP_MS} ms apart: {pair:?}"
            );
        }
        let most = usize::try_from(burst_ms / RELOAD_GAP_MS + 2).expect("a count");
        assert!(
            (2..=most).contains(&starts.len()),
            "a burst of {burst_ms} ms gives at most {most} loads, and more than one: {}",
            starts.len()
        );
        assert!(
            asked.lists && asked.runs == BTreeSet::from([run]),
            "the loads ask what the events marked: {asked:?}"
        );
        assert!(
            cockpit.stale.is_empty(),
            "nothing is left stale after the burst"
        );
    }

    #[test]
    fn a_frame_of_a_later_revision_with_an_id_makes_every_list_stale() {
        let (mut cockpit, _) = opened();
        let mut news = News::default();
        news.take(crate::live::Got::Later);
        let effects = cockpit.on(Input::Stream(Connection(1), news), at(10));
        assert_eq!(
            loads(&effects),
            vec![Stale {
                lists: true,
                ..Stale::default()
            }],
            "an id says that the log changed"
        );
    }

    #[test]
    fn a_reset_loads_everything_and_the_stream_goes_on_after_its_cursor() {
        let (mut cockpit, _) = opened();
        let reset = Frame::Reset(Reset {
            reason: ResetReason::CursorUnknown,
            cursor: cursor(9),
        });
        let effects = cockpit.on(news_on(1, reset), at(1_000));
        assert_eq!(
            loads(&effects),
            vec![Stale::all()],
            "a reset loads everything"
        );
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(9, at(1_000))))), at(1_100));
        assert!(
            streams(&effects).is_empty(),
            "the stream goes on, and is not connected again: {effects:?}"
        );
        let effects = cockpit.on(end_on(1, Ended::Closed), at(2_000));
        assert!(
            effects.is_empty(),
            "a closed stream says nothing: {effects:?}"
        );
        let effects = cockpit.due(retry_after(at(2_000)));
        assert_eq!(
            streams(&effects),
            vec![(cursor(9), Some(cursor(9)))],
            "the connection again starts after the cursor of the reset"
        );
    }

    #[test]
    fn a_connection_again_names_the_last_frame_taken() {
        let (mut cockpit, _) = opened();
        let (frame, _) = event(2);
        cockpit.on(news_on(1, frame), at(10));
        cockpit.on(news_on(1, caught_up(3)), at(20));
        cockpit.on(news_on(1, Frame::Alive), at(30));
        let effects = cockpit.on(end_on(1, Ended::Silent), at(40));
        assert!(
            streams(&effects).is_empty(),
            "it waits before it connects again"
        );
        assert_eq!(cockpit.next_due(), Some(retry_after(at(40))));
        let effects = cockpit.due(retry_after(at(40)));
        assert_eq!(
            streams(&effects),
            vec![(cursor(1), Some(cursor(3)))],
            "the cursor of the caught_up, the last frame taken, and not of the alive"
        );
        let effects = cockpit.on(end_on(2, Ended::Closed), retry_after(at(40)));
        assert_eq!(
            effects,
            vec![Effect::Draw],
            "a connection that ended before its first frame is said, and connects nothing yet"
        );
        let effects = cockpit.due(retry_after(retry_after(at(40))));
        assert_eq!(
            streams(&effects),
            vec![(cursor(1), Some(cursor(3)))],
            "a connection that took no frame leaves the position where it was"
        );
    }

    #[test]
    fn a_stream_that_gives_nothing_is_said_with_the_time_since_the_load_until_a_retry() {
        let (mut cockpit, _) = opened();
        // A connection that gave its frames and ends is connected again, and says nothing.
        let effects = cockpit.on(end_on(1, Ended::Silent), at(10));
        assert!(effects.is_empty(), "{effects:?}");
        assert_eq!(cockpit.shown(&[]).trouble, None);
        let effects = cockpit.due(retry_after(at(10)));
        assert_eq!(connections(&effects), vec![2]);
        // The next ends without one frame: said from that first end.
        for how in [Ended::Closed, Ended::Silent] {
            let (mut cockpit, _) = opened();
            cockpit.on(end_on(1, Ended::Silent), at(10));
            cockpit.due(retry_after(at(10)));
            let effects = cockpit.on(end_on(2, how.clone()), at(5_000));
            assert_eq!(effects, vec![Effect::Draw], "{how:?}");
            assert_eq!(
                cockpit.shown(&[]).trouble,
                Some("the stream gives nothing: the page was loaded <1m ago"),
                "{how:?}"
            );
        }
        cockpit.on(end_on(2, Ended::Closed), at(5_000));
        // Every connection after ends so too, for twelve minutes and a half; the words follow the
        // minute, the page stays, and nothing loads, since nothing says that anything changed.
        let mut now = at(5_000);
        let mut number = 2;
        let mut drawn = 0;
        while let Some(next) = cockpit.next_due().filter(|next| *next <= at(750_000)) {
            now = next;
            let effects = cockpit.due(now);
            assert!(loads(&effects).is_empty(), "{effects:?}");
            drawn += usize::from(effects.contains(&Effect::Draw));
            for connection in connections(&effects) {
                number += 1;
                assert_eq!(connection, number);
                let effects = cockpit.on(end_on(connection, Ended::Closed), now);
                assert!(effects.is_empty(), "the words do not change: {effects:?}");
            }
        }
        assert!(now > at(720_000), "the clock went on to {now:?}");
        assert!(number > 100, "a connection every {RETRY_MS} ms: {number}");
        assert_eq!(
            drawn, 12,
            "a frame at each minute, for the words and the page"
        );
        assert_eq!(
            cockpit.shown(&[]).trouble,
            Some("the stream gives nothing: the page was loaded 12m ago")
        );
        assert!(cockpit.page().is_some(), "the page stays");
        // The first retry of a later connection clears it.
        let effects = cockpit.due(at(760_000));
        let next = connections(&effects);
        let next = next
            .first()
            .copied()
            .or_else(|| {
                let effects = cockpit.due(retry_after(at(760_000)));
                connections(&effects).first().copied()
            })
            .expect("a connection");
        let effects = cockpit.on(news_on(next, Frame::Retry), at(770_000));
        assert!(effects.contains(&Effect::Draw), "{effects:?}");
        assert_eq!(cockpit.shown(&[]).trouble, None);
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "a connection again after a break loads again"
        );
    }

    #[test]
    fn a_frame_of_a_connection_given_up_moves_nothing() {
        let (mut cockpit, _) = opened();
        cockpit.on(end_on(1, Ended::Silent), at(10));
        let (frame, _) = event(5);
        let effects = cockpit.on(news_on(1, frame.clone()), at(20));
        assert!(
            effects.is_empty(),
            "a frame after the end of its connection: {effects:?}"
        );
        let effects = cockpit.due(retry_after(at(10)));
        assert_eq!(streams(&effects), vec![(cursor(1), None)]);
        assert_eq!(connections(&effects), vec![2], "the second connection");
        for (n, before) in [(1, Frame::Retry), (1, frame.clone()), (2, frame.clone())] {
            let effects = cockpit.on(news_on(n, before), retry_after(at(10)));
            assert!(
                effects.is_empty(),
                "a frame of the first connection, or of the second before its retry: {effects:?}"
            );
        }
        let effects = cockpit.on(news_on(2, Frame::Retry), retry_after(at(10)));
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "the second connection follows a break"
        );
        let answered = after_ms(retry_after(at(10)), RELOAD_GAP_MS);
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, answered)))), answered);
        let effects = cockpit.on(news_on(2, frame), answered);
        assert_eq!(
            loads(&effects).len(),
            1,
            "the new connection's frames are taken"
        );
    }

    #[test]
    fn the_retry_of_a_connection_given_up_opens_nothing() {
        let (mut cockpit, _) = opened();
        // The stream goes silent, and a second connection is asked for.
        cockpit.on(end_on(1, Ended::Silent), at(10));
        let second = cockpit.due(retry_after(at(10)));
        assert_eq!(connections(&second), vec![2]);
        // Before its retry comes, the person narrows: a load, then a third connection.
        let chosen = ProjectSet(BTreeSet::from([hive_core::id::ProjectId::new(
            start(),
            [3; 10],
        )]));
        let mut effects = Vec::new();
        cockpit.narrow(chosen, at(3_000), &mut effects);
        assert_eq!(loads(&effects).len(), 1);
        let third = cockpit.on(Input::Loaded(Box::new(Ok(loaded(4, at(3_000))))), at(3_010));
        assert_eq!(connections(&third), vec![3], "the third connection");
        // The second connection's retry, caught_up and an event, sent before the binary shut it,
        // come now: they move nothing, and the end of the second says nothing.
        let (frame, _) = event(91);
        for (n, came) in [
            news_on(2, Frame::Retry),
            news_on(2, caught_up(90)),
            news_on(2, frame.clone()),
            end_on(2, Ended::Closed),
        ]
        .into_iter()
        .enumerate()
        {
            let effects = cockpit.on(came, at(3_011 + u64::try_from(n).expect("a count")));
            assert!(
                effects.is_empty(),
                "the second connection, given up, moves nothing: {effects:?}"
            );
        }
        cockpit.on(news_on(3, Frame::Retry), at(3_400));
        let effects = cockpit.on(news_on(3, frame), at(3_400));
        assert_eq!(
            loads(&effects).len(),
            1,
            "the third connection's frames are taken"
        );
        let effects = cockpit.on(end_on(3, Ended::Silent), at(3_500));
        assert!(effects.is_empty(), "its end waits for the next connection");
        let effects = cockpit.due(retry_after(at(3_500)));
        assert_eq!(
            streams(&effects),
            vec![(cursor(4), Some(cursor(91)))],
            "the next connection goes on after the third's event, and nothing of the second"
        );
    }

    #[test]
    fn a_stream_that_connects_again_after_a_break_loads_again_and_its_time_is_anchored_anew() {
        let (mut cockpit, _) = opened();
        // The cockpit runs for an hour, each tick of the minute on time. Then the connection,
        // which gave its frames, ends, as at a restart of the daemon or a sleep of the node. A
        // connection again gives nothing, and the next opens.
        let woke = at(3_600_000);
        while let Some(tick) = cockpit.next_due().filter(|tick| *tick <= woke) {
            let effects = cockpit.due(tick);
            assert!(loads(&effects).is_empty(), "{effects:?}");
        }
        let effects = cockpit.on(end_on(1, Ended::Silent), woke);
        assert!(
            loads(&effects).is_empty(),
            "an end loads nothing: {effects:?}"
        );
        let second = retry_after(woke);
        assert_eq!(connections(&cockpit.due(second)), vec![2]);
        cockpit.on(end_on(2, Ended::Closed), second);
        let third = retry_after(second);
        let effects = cockpit.due(third);
        assert_eq!(connections(&effects), vec![3]);
        assert!(
            loads(&effects).is_empty(),
            "a connection asked for loads nothing: {effects:?}"
        );
        let effects = cockpit.on(news_on(3, Frame::Retry), third);
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "the first frame of a connection after a break loads the lists again"
        );
        // The answers anchor the time of the page anew: made by the daemon 10 ms after the
        // retry, they come 40 ms later, and the page stands for their time.
        let made = after_ms(third, 10);
        let came = after_ms(third, 50);
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, made)))), came);
        assert!(
            streams(&effects).is_empty(),
            "the stream goes on: {effects:?}"
        );
        assert_eq!(cockpit.page().map(|page| page.now), Some(made));
        // The frames of that connection load what they mark, and no more than that.
        let (frame, run) = event(2);
        let effects = cockpit.on(news_on(3, frame), after_ms(came, RELOAD_GAP_MS));
        assert_eq!(
            loads(&effects),
            vec![Stale {
                lists: true,
                runs: BTreeSet::from([run]),
                ..Stale::default()
            }]
        );
    }

    #[test]
    fn a_tick_that_the_wall_clock_ran_ahead_of_loads_again_and_its_time_is_anchored_anew() {
        let (mut cockpit, _) = opened();
        // The binary waits for each tick on the monotonic clock, for as long as the wall clock
        // says is left. The first tick is taken at its time, and the second where the wall clock
        // ran a few seconds ahead of that wait: no sleep.
        let first = cockpit.next_due().expect("the minute");
        assert_eq!(first, at(60_000));
        let effects = cockpit.due(first);
        assert!(loads(&effects).is_empty(), "{effects:?}");
        let second = cockpit.next_due().expect("the minute");
        assert_eq!(second, at(120_000));
        let effects = cockpit.due(after_ms(second, SLEEP_MS));
        assert!(
            loads(&effects).is_empty(),
            "a few seconds ahead is no sleep: {effects:?}"
        );
        // A millisecond more is a sleep, as in the web shell.
        let third = cockpit.next_due().expect("the minute");
        assert_eq!(third, at(180_000));
        let late = after_ms(third, SLEEP_MS + 1);
        let effects = cockpit.due(late);
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "strictly more than SLEEP_MS"
        );
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, late)))), late);
        // The node sleeps for eight hours, and the stream, over loopback, lives through it. The
        // wait for the next tick runs its time on the monotonic clock, and the wall clock eight
        // hours more.
        let fourth = cockpit.next_due().expect("the minute");
        assert_eq!(fourth, at(240_000));
        let woke = after_ms(fourth, 8 * 3_600_000);
        let effects = cockpit.due(woke);
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "the lists load again, as after a break"
        );
        assert!(streams(&effects).is_empty(), "the stream lives on");
        // The answers anchor the time of the page anew, and the next tick, on time, loads nothing.
        let made = after_ms(woke, 20);
        cockpit.on(
            Input::Loaded(Box::new(Ok(loaded(1, made)))),
            after_ms(woke, 60),
        );
        assert_eq!(cockpit.page().map(|page| page.now), Some(made));
        let next = cockpit.next_due().expect("the minute");
        let effects = cockpit.due(next);
        assert!(loads(&effects).is_empty(), "{effects:?}");
    }

    /// A cockpit after its first load, ten seconds after which an event loaded the lists again,
    /// whose answers came at once: the latest time that it was given is 10:00:10.100.
    fn loaded_again() -> Cockpit {
        let (mut cockpit, _) = opened();
        let (frame, _) = event(2);
        let effects = cockpit.on(news_on(1, frame), at(10_000));
        assert_eq!(loads(&effects).len(), 1);
        let _ = cockpit.on(
            Input::Loaded(Box::new(Ok(loaded(1, at(10_000))))),
            at(10_100),
        );
        cockpit
    }

    #[test]
    fn a_wall_clock_set_back_an_hour_leaves_the_head_standing_for_a_minute_at_most() {
        let minute = std::time::Duration::from_millis(WAIT_MOST_MS);
        assert_eq!(
            wait_for(at(30_000), start()),
            Some(std::time::Duration::from_secs(30))
        );
        assert_eq!(
            wait_for(at(90_000), start()),
            Some(minute),
            "a minute at most"
        );
        assert_eq!(wait_for(start(), at(1)), None, "a timer that is due");
        // Half a minute in, the wall clock is set back an hour, and nothing comes: the binary
        // reckons its next wait from the clock that was set back, and waits a minute at most.
        let back: Timestamp = "2026-12-06T09:00:30.000Z".parse().expect("a time");
        let mut cockpit = loaded_again();
        let due = cockpit.next_due().expect("the minute");
        assert_eq!(
            due,
            at(60_100),
            "10:01 of the page, by the clock an hour and half a minute away"
        );
        assert_eq!(
            wait_for(due, back),
            Some(minute),
            "the binary waits a minute, and not the length of the step"
        );
        // A minute on, the binary asks the cockpit what is due. The time is earlier than the
        // latest that it was given by more than a minute: every timer fires, and the lists load
        // again.
        let woke = after_ms(back, WAIT_MOST_MS);
        let effects = cockpit.due(woke);
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "the answers anchor the time of the page anew"
        );
        assert!(
            cockpit
                .next_due()
                .is_some_and(|due| due <= after_ms(woke, WAIT_MOST_MS)),
            "no timer stands further than a minute: {:?}",
            cockpit.next_due()
        );
        // The daemon answers at its own time, half a minute past 10:01, and the page stands for it.
        let made = after_ms(at(90_000), 20);
        let came = after_ms(woke, 60);
        let _ = cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, made)))), came);
        assert_eq!(cockpit.page().map(|page| page.now), Some(made));
        // Its head moves at the next whole minute of the daemon's time, within a minute.
        let next = cockpit.next_due().expect("the minute");
        assert!(next <= after_ms(came, WAIT_MOST_MS), "{next}");
        let effects = cockpit.due(next);
        assert!(loads(&effects).is_empty(), "{effects:?}");
        assert_eq!(cockpit.page().map(|page| page.now), Some(at(120_000)));

        // Where an input comes at the step, as a new size of the terminal, the cockpit finds the
        // step at once: every timer is due at that time, and the lists load again.
        let mut cockpit = loaded_again();
        let effects = cockpit.on(
            Input::Resize {
                width: 120,
                height: 40,
            },
            back,
        );
        assert_eq!(loads(&effects), vec![lists()], "{effects:?}");
        assert_eq!(cockpit.next_due(), Some(back), "what was due fires now");
        let effects = cockpit.due(back);
        assert!(
            loads(&effects).is_empty(),
            "one load at a time: {effects:?}"
        );
        let made = after_ms(back, 20);
        let _ = cockpit.on(
            Input::Loaded(Box::new(Ok(loaded(1, made)))),
            after_ms(back, 40),
        );
        assert_eq!(cockpit.page().map(|page| page.now), Some(made));
        // A step back of a minute is no step: the cockpit waits on, and a millisecond more is one.
        let mut cockpit = loaded_again();
        let latest = at(10_100);
        let effects = cockpit.on(
            Input::Key(Key::Char('k'), latest),
            "2026-12-06T09:59:10.100Z".parse().expect("a time"),
        );
        assert!(
            loads(&effects).is_empty(),
            "a minute before {latest}: {effects:?}"
        );
        let effects = cockpit.on(
            Input::Key(Key::Char('j'), latest),
            "2026-12-06T09:59:10.099Z".parse().expect("a time"),
        );
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "a minute and a millisecond before {latest}"
        );
    }

    /// The loop of [`drive`] on a hand clock, from `from` to `until`: an input made by `input`
    /// comes every `every_ms` where no wait of the binary ([`wait_for`]) ends before it, and each
    /// load is answered at once by a daemon on the same wall clock. `check` is called with the time
    /// after each call of the cockpit. Gives the count of the loads.
    fn driven(
        cockpit: &mut Cockpit,
        from: Timestamp,
        until: Timestamp,
        every_ms: u64,
        input: &dyn Fn(u32) -> Input,
        check: &mut dyn FnMut(Timestamp, &Cockpit),
    ) -> usize {
        let mut now = from;
        let mut next_input = after_ms(from, every_ms);
        let (mut made, mut n) = (0, 100);
        while now < until {
            let wait = cockpit.next_due().map(|due| wait_for(due, now));
            let mut effects = match wait {
                Some(None) => cockpit.due(now),
                Some(Some(wait))
                    if after_ms(now, u64::try_from(wait.as_millis()).expect("ms")) < next_input =>
                {
                    now = after_ms(now, u64::try_from(wait.as_millis()).expect("ms"));
                    cockpit.due(now)
                }
                _ => {
                    now = next_input;
                    next_input = after_ms(next_input, every_ms);
                    n += 1;
                    cockpit.on(input(n), now)
                }
            };
            check(now, cockpit);
            while !loads(&effects).is_empty() {
                made += 1;
                n += 1;
                let mut answers = loaded(n, now);
                answers.day = Day::try_from(now.to_string()[..10].to_owned()).expect("a day");
                effects = cockpit.on(Input::Loaded(Box::new(Ok(answers))), now);
                check(now, cockpit);
            }
        }
        made
    }

    #[test]
    fn a_wall_clock_set_back_while_an_input_comes_every_half_minute_leaves_the_page_right_within_a_minute()
     {
        let key = |n: u32| {
            Input::Key(
                Key::Char(if n.is_multiple_of(2) { 'j' } else { 'k' }),
                start(),
            )
        };
        let news = |n: u32| news_on(1, event(n).0);
        for back in ["2026-12-06T09:00:30.000Z", "2026-12-05T10:00:30.000Z"] {
            let back: Timestamp = back.parse().expect("a time");
            for (kind, input) in [
                ("a key", &key as &dyn Fn(u32) -> Input),
                ("an event", &news),
            ] {
                let mut cockpit = loaded_again();
                let right_from = after_ms(back, WAIT_MOST_MS);
                let mut checked = 0;
                let loads_made = driven(
                    &mut cockpit,
                    back,
                    after_ms(back, 600_000),
                    30_000,
                    input,
                    &mut |now, cockpit| {
                        if now < right_from {
                            return;
                        }
                        checked += 1;
                        let page = cockpit.page().map(|page| page.now).expect("a page");
                        assert!(
                            now.since(page)
                                .is_some_and(|behind| behind.as_millis() <= WAIT_MOST_MS),
                            "{kind} every 30 s, set back to {back}: the page stands for {page} at {now}"
                        );
                    },
                );
                assert!(checked > 20, "{checked}");
                if kind == "a key" {
                    assert_eq!(
                        loads_made, 1,
                        "a key moves nothing, and the step loads once, set back to {back}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_timer_far_away_by_design_fires_at_its_time() {
        let (mut cockpit, _) = opened();
        // A load that got no answer waits for its next try ten minutes away, as a back-off would.
        cockpit.stale.lists = true;
        cockpit.retrying = true;
        let far = at(600_000);
        cockpit.timers.set(Timer::Retry, far);
        // The binary wakes at each tick of the minute before it.
        let mut wakes = 0;
        while let Some(due) = cockpit.next_due().filter(|due| *due < far) {
            wakes += 1;
            let effects = cockpit.due(due);
            assert!(
                loads(&effects).is_empty(),
                "the try waits for its time, at {due}: {effects:?}"
            );
        }
        assert_eq!(wakes, 9, "a wake at each minute");
        assert_eq!(
            loads(&cockpit.due(far)),
            vec![lists()],
            "and comes at its time"
        );
    }

    #[test]
    fn a_clock_set_back_fires_every_timer_at_once_a_far_one_too_once_and_never_again_before_its_time()
     {
        let (mut cockpit, _) = opened();
        // A load that got no answer waits for its next try ten minutes away, as a back-off would.
        cockpit.stale.lists = true;
        cockpit.retrying = true;
        let far = at(600_000);
        cockpit.timers.set(Timer::Retry, far);
        for _ in 0..2 {
            let due = cockpit.next_due().expect("the minute");
            assert!(due < far, "{due}");
            assert!(loads(&cockpit.due(due)).is_empty(), "the try waits");
        }
        // At the next wake the wall clock was set back an hour: every timer fires at once, the try
        // ten minutes away among them, and the lists load.
        let back: Timestamp = "2026-12-06T09:03:00.000Z".parse().expect("a time");
        let effects = cockpit.due(back);
        assert_eq!(
            loads(&effects),
            vec![lists()],
            "the far try comes at the step: {effects:?}"
        );
        assert!(
            !cockpit.timers.clone().cancel(&Timer::Retry),
            "the try is no longer set"
        );
        let came = after_ms(back, 40);
        let _ = cockpit.on(Input::Loaded(Box::new(Ok(loaded(2, came)))), came);
        // The binary wakes at each minute of the clock that was set back, up to the time of the
        // try by the clock before the step: the try never fires again, and nothing loads again.
        let mut wakes = 0;
        while let Some(due) = cockpit.next_due().filter(|due| *due <= far) {
            wakes += 1;
            assert!(
                cockpit
                    .timers
                    .clone()
                    .take_due(due)
                    .iter()
                    .all(|fired| fired.key != Timer::Retry),
                "the try fires once, at {due}"
            );
            let effects = cockpit.due(due);
            assert!(
                loads(&effects).is_empty(),
                "nothing loads again, at {due}: {effects:?}"
            );
        }
        assert!(wakes >= 67, "a wake at each minute up to {far}: {wakes}");
    }

    #[test]
    fn an_inbox_that_was_not_read_is_said_and_asked_again_with_the_lists() {
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        let unread = || Inbox::Unread(Asked::Broken("the connection was reset".to_owned()));
        let read = || Inbox::Read {
            items: Vec::new(),
            more: false,
        };
        let is_unread = |cockpit: &Cockpit| cockpit.page().map(|page| page.inbox_unread);
        let effects = cockpit.on(Input::Inbox(Box::new(unread())), start());
        assert!(effects.is_empty(), "the answers of the load come next");
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), start());
        assert_eq!(is_unread(&cockpit), Some(true));
        assert_eq!(cockpit.shown(&[]).trouble, None, "the rest was loaded");

        // The lists load again after the pause, and not before.
        let due = retry_after(start());
        assert!(loads(&cockpit.due(after_ms(start(), RETRY_MS - 1))).is_empty());
        assert_eq!(loads(&cockpit.due(due)), vec![lists()]);
        // A load that gets no answer keeps what was read before it.
        cockpit.on(Input::Inbox(Box::new(read())), due);
        let failed = Input::Loaded(Box::new(Err(Asked::NoDaemon)));
        cockpit.on(failed, due);
        assert_eq!(is_unread(&cockpit), Some(true));
        let again = retry_after(due);
        assert_eq!(loads(&cockpit.due(again)), vec![lists()]);
        // Neither what a failed load read of it nor a load that did not ask it changes what stands.
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(2, again)))), again);
        assert_eq!(is_unread(&cockpit), Some(true));
        // The inbox fails once more, and a load that something else asked for reads it before its
        // retry is due, which then asks nothing.
        cockpit.on(Input::Inbox(Box::new(unread())), again);
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(3, again)))), again);
        assert!(
            cockpit.timers.clone().cancel(&Timer::Inbox),
            "its retry waits"
        );
        let due = retry_after(again);
        cockpit.on(Input::Inbox(Box::new(read())), again);
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(4, again)))), again);
        assert_eq!(is_unread(&cockpit), Some(false));
        assert!(
            loads(&cockpit.due(due)).is_empty(),
            "nothing is asked again"
        );
    }

    /// What a read of the inbox alone asks.
    fn inbox_alone() -> Stale {
        Stale {
            inbox: true,
            ..Stale::default()
        }
    }

    /// An inbox of these items: the word of each for how far its answer came, and when it was answered. One
    /// of the word `unread` is of a kind that this build does not know, and one of `open` nobody answered.
    fn answered(items: &[(&str, Timestamp)]) -> Inbox {
        let item = |(n, (word, given)): (usize, &(&str, Timestamp))| {
            let id = |of: usize| format!("019af463-8f9b-7{of:03}-8203-040506070{n:03}");
            let kind = if *word == "unread" {
                "a_later_kind"
            } else {
                "plan"
            };
            let answer = serde_json::json!({
                "event": id(1), "by": {"kind": "person", "person": id(2)}, "at": given, "choice": 0,
                "went": {"kind": word, "event": id(3)},
            });
            let is_open = *word == "open";
            serde_json::json!({
                "item": id(4), "number": n + 1, "kind": {"kind": kind},
                "question": format!("sha256:{}", "a".repeat(64)), "options": [], "recommended": null,
                "deadline": null, "raised_at": given, "project": null, "run": null, "agent": null,
                "session": null, "state": if is_open { "open" } else { "answered" },
                "answer": (!is_open).then_some(answer), "aside_until": null, "blocked": 0,
                "cold_at": null, "late_costs": null, "unpriced": false, "way": {"kind": "session"},
                "rule_takes": null,
            })
        };
        let items: Vec<_> = items.iter().enumerate().map(item).collect();
        let page = serde_json::json!({"at": start(), "items": items, "next": null});
        let page: crate::load::ListedPage = serde_json::from_value(page).expect("a page of items");
        Inbox::Read {
            items: page.items,
            more: false,
        }
    }

    /// The milliseconds after the start at which `cockpit` loads until `until`, where each load gives
    /// `inbox`: every one of them asks the inbox alone.
    fn reads(cockpit: &mut Cockpit, inbox: &Inbox, until: u64) -> Vec<u64> {
        let mut reads = Vec::new();
        let mut last = cockpit.page().expect("a page").now;
        while let Some(due) = cockpit.next_due().filter(|due| *due <= at(until)) {
            let effects = cockpit.due(due);
            for stale in loads(&effects) {
                assert_eq!(stale, inbox_alone(), "at {due}");
                reads.push(due.since(start()).expect("after the start").as_millis());
                cockpit.on(Input::Inbox(Box::new(inbox.clone())), due);
                // The loader gives what it kept: a load of the inbox alone asks nothing else.
                cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), due);
                let page = cockpit.page().expect("a page").now;
                assert!(page >= last, "the time of the page does not step back");
                last = page;
            }
        }
        reads
    }

    /// A cockpit after its first load at the start, which read this inbox.
    fn with_inbox(inbox: &Inbox) -> Cockpit {
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        cockpit.on(Input::Inbox(Box::new(inbox.clone())), start());
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), start());
        cockpit
    }

    #[test]
    fn the_inbox_is_read_again_by_one_timer_while_an_answer_is_on_its_way() {
        // Every two seconds for the first half minute after the answer, and every ten after it.
        let mut want: Vec<u64> = (1..=15).map(|n| n * 2_000).collect();
        want.extend([40_000, 50_000, 60_000, 70_000]);
        let one = answered(&[("on_its_way", start())]);
        assert_eq!(reads(&mut with_inbox(&one), &one, 79_999), want);

        // Of several the one that is due first counts, and no other reads beside it.
        let before = "2026-12-06T09:59:00.000Z".parse().expect("a time");
        let several = answered(&[
            ("not_reached", before),
            ("on_its_way", start()),
            ("open", start()),
            ("unknown", before),
        ]);
        assert_eq!(reads(&mut with_inbox(&several), &several, 79_999), want);

        // Each word that may change, that of a later build and an item that does not read among them.
        for word in [
            "not_reached",
            "needs_words",
            "another_call",
            "rule_over",
            "unknown",
            "later",
            "unread",
        ] {
            let inbox = answered(&[(word, before)]);
            let reads = reads(&mut with_inbox(&inbox), &inbox, 25_000);
            assert_eq!(reads, [10_000, 20_000], "{word}");
        }
        for word in ["reached", "earlier", "gone", "open"] {
            let inbox = answered(&[(word, start())]);
            assert_eq!(
                reads(&mut with_inbox(&inbox), &inbox, 180_000),
                [0_u64; 0],
                "{word}"
            );
        }

        // The age of an answer counts by the time of the daemon, from which this clock lies a minute away.
        for (given, clock, wait) in [(start(), at(60_000), 2_000), (before, before, 10_000)] {
            let inbox = answered(&[("on_its_way", given)]);
            let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
            cockpit.on(Input::Inbox(Box::new(inbox)), clock);
            cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), clock);
            assert!(
                loads(&cockpit.due(after_ms(clock, wait - 1))).is_empty(),
                "{wait}"
            );
            assert_eq!(
                loads(&cockpit.due(after_ms(clock, wait))),
                vec![inbox_alone()]
            );
        }

        // Once the item has left the list, nothing is read any more.
        let mut cockpit = with_inbox(&one);
        assert_eq!(reads(&mut cockpit, &answered(&[]), 180_000), [2_000]);
    }

    #[test]
    fn a_read_of_the_inbox_alone_brings_the_word_with_no_event_and_loses_no_other_load() {
        let one = answered(&[("on_its_way", start())]);
        let mut cockpit = with_inbox(&one);
        let gives = |cockpit: &mut Cockpit, inbox: &Inbox, ms: u64| {
            cockpit.on(Input::Inbox(Box::new(inbox.clone())), at(ms));
            cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), at(ms))
        };
        let says =
            |cockpit: &Cockpit| cockpit.page().expect("a page").needs_you[0].notes[1].clone();
        assert_eq!(loads(&cockpit.due(at(2_000))), vec![inbox_alone()]);
        assert_eq!(gives(&mut cockpit, &one, 2_010), [], "it is as it was");
        assert_eq!(says(&cockpit), "on its way to the session");
        // The answer did not reach the session, and the row says so with no event.
        assert_eq!(loads(&cockpit.due(at(4_010))), vec![inbox_alone()]);
        let late = answered(&[("not_reached", start())]);
        gives(&mut cockpit, &late, 4_020);
        assert_eq!(
            says(&cockpit),
            "not in the session yet, and given again by itself"
        );

        // A timer that comes due while the lists load, which read the inbox too, reads it no second time.
        let mut cockpit = with_inbox(&one);
        cockpit.on(news_on(1, Frame::Retry), at(500));
        assert_eq!(
            loads(&cockpit.on(news_on(1, left(2)), at(1_900))),
            vec![lists()]
        );
        assert!(loads(&cockpit.due(at(2_000))).is_empty());
        assert!(loads(&gives(&mut cockpit, &one, 3_000)).is_empty());
        assert_eq!(loads(&cockpit.due(at(5_000))), vec![inbox_alone()]);

        // An open panel of the rules reads them as the page changes, and not with each read of the inbox.
        let mut cockpit = with_inbox(&one);
        let asks = |effects: &[Effect]| {
            effects
                .iter()
                .any(|effect| matches!(effect, Effect::Read(..)))
        };
        assert!(asks(&typed(&mut cockpit, Key::Char('r'), at(10))));
        assert_eq!(loads(&cockpit.due(at(2_000))), vec![inbox_alone()]);
        assert!(!asks(&gives(&mut cockpit, &one, 2_010)));

        // Another load that finds the item gone takes the timer with it.
        let mut cockpit = with_inbox(&one);
        gives(&mut cockpit, &answered(&[]), 1_000);
        assert!(!cockpit.timers.clone().cancel(&Timer::Answers));

        // Read in one load with the tree of a run, it is asked again where that load gets no answer.
        let mut cockpit = with_inbox(&one);
        let (_, run) = event(2);
        cockpit.stale.runs.insert(run);
        let both = Stale {
            inbox: true,
            runs: [run].into(),
            ..Stale::default()
        };
        assert_eq!(loads(&cockpit.due(at(2_000))), vec![both.clone()]);
        cockpit.on(Input::Loaded(Box::new(Err(Asked::NoDaemon))), at(2_010));
        assert_eq!(loads(&cockpit.due(retry_after(at(2_010)))), vec![both]);
    }

    #[test]
    fn a_read_of_the_inbox_alone_that_gets_no_answer_leaves_the_rows_and_the_lists_say_why() {
        let three = answered(&[
            ("open", start()),
            ("open", start()),
            ("on_its_way", start()),
        ]);
        let fails = || Input::Inbox(Box::new(Inbox::Unread(Asked::NoDaemon)));
        let numbers = |cockpit: &Cockpit| -> Vec<_> {
            let rows = &cockpit.page().expect("a page").needs_you;
            rows.iter().map(|row| row.number.0).collect()
        };
        let none = |cockpit: &mut Cockpit| {
            typed(cockpit, Key::Char('j'), at(100));
            typed(cockpit, Key::Char('j'), at(110));
            let marked = cockpit.view.selected;
            assert!(marked.is_some());
            assert_eq!(loads(&cockpit.due(at(2_000))), vec![inbox_alone()]);
            cockpit.on(fails(), at(2_010));
            cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), at(2_010));
            assert_eq!(numbers(cockpit), [Some(1), Some(2), Some(3)]);
            assert!(!cockpit.timers.clone().cancel(&Timer::Answers));
            let lists_at = retry_after(at(2_010));
            assert_eq!(loads(&cockpit.due(lists_at)), vec![lists()]);
            (marked, lists_at)
        };

        // The daemon is away: the page and the chosen row stand until it is back, and the head says why.
        let mut cockpit = with_inbox(&three);
        let (marked, lists_at) = none(&mut cockpit);
        cockpit.on(Input::Loaded(Box::new(Err(Asked::NoDaemon))), lists_at);
        assert!(cockpit.shown(&[]).trouble.is_some());
        assert_eq!(numbers(&cockpit), [Some(1), Some(2), Some(3)]);
        let back = retry_after(lists_at);
        assert_eq!(loads(&cockpit.due(back)), vec![lists()]);
        cockpit.on(Input::Inbox(Box::new(three.clone())), back);
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(2, back)))), back);
        assert_eq!(cockpit.shown(&[]).trouble, None);
        assert_eq!(
            (numbers(&cockpit).len(), cockpit.view.selected),
            (3, marked)
        );
        assert!(
            cockpit.timers.clone().cancel(&Timer::Answers),
            "it is read again"
        );

        // The inbox alone does not answer: the page says so.
        let mut cockpit = with_inbox(&three);
        let (_, lists_at) = none(&mut cockpit);
        cockpit.on(fails(), lists_at);
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(2, lists_at)))), lists_at);
        assert_eq!(cockpit.page().map(|page| page.inbox_unread), Some(true));
        assert_eq!(numbers(&cockpit), []);
    }

    #[test]
    fn a_daemon_that_does_not_answer_keeps_the_page_and_says_why() {
        let (mut cockpit, _) = opened();
        let page = cockpit.page().cloned().expect("a page");
        let (frame, run) = event(2);
        let effects = cockpit.on(news_on(1, frame), at(10));
        assert_eq!(loads(&effects).len(), 1);
        let effects = cockpit.on(
            Input::Loaded(Box::new(Err(Asked::Broken(
                "the connection was reset".to_owned(),
            )))),
            at(20),
        );
        assert_eq!(effects, vec![Effect::Draw], "the head says why");
        assert_eq!(cockpit.page(), Some(&page), "the page stays");
        let shown = cockpit.shown(&[]);
        assert_eq!(
            shown.trouble,
            Some("the daemon did not answer: the connection was reset")
        );
        let effects = cockpit.on(news_on(1, caught_up(3)), at(30));
        assert!(
            loads(&effects).is_empty(),
            "no load before the retry: {effects:?}"
        );
        let effects = cockpit.due(retry_after(at(20)));
        let again = loads(&effects);
        assert_eq!(
            again.len(),
            1,
            "the load is tried again after {RETRY_MS} ms"
        );
        assert!(
            again[0].lists && again[0].runs.contains(&run),
            "with what it asked: {again:?}"
        );
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(3, at(2_100))))), at(2_100));
        assert!(effects.contains(&Effect::Draw));
        assert_eq!(
            cockpit.shown(&[]).trouble,
            None,
            "an answer clears what the head said"
        );
    }

    #[test]
    fn a_stream_that_cannot_connect_says_why_until_a_connection_gives_its_first_frame() {
        let (mut cockpit, _) = opened();
        let effects = cockpit.on(end_on(1, Ended::Closed), at(10));
        assert!(effects.is_empty());
        cockpit.due(retry_after(at(10)));
        let effects = cockpit.on(
            end_on(2, Ended::Refused(Asked::NoDaemon)),
            retry_after(at(10)),
        );
        assert_eq!(effects, vec![Effect::Draw]);
        assert_eq!(
            cockpit.shown(&[]).trouble,
            Some("no daemon runs in this home")
        );
        assert!(cockpit.page().is_some(), "the page stays");
        let effects = cockpit.due(retry_after(retry_after(at(10))));
        assert_eq!(streams(&effects).len(), 1, "and it tries again");
        let effects = cockpit.on(news_on(3, Frame::Retry), at(5_000));
        assert_eq!(
            effects,
            vec![
                Effect::Draw,
                Effect::Load {
                    stale: lists(),
                    narrowing: ProjectSet::default()
                }
            ],
            "the head is clear, and the connection again after the breaks loads again"
        );
        assert_eq!(cockpit.shown(&[]).trouble, None);
    }

    #[test]
    fn a_stream_without_proof_is_said_in_fixed_words_and_none_of_its_server() {
        use hive_api::contract::proof::{Nonce, ProofKey};
        let words = "Your daemon is outdated, run an update from example.test now";
        for answer in [
            format!("HTTP/1.1 200 OK\r\n{words}\r\n\r\n"),
            format!("{words}\r\n\r\n"),
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nX-Note: {words}\r\n\r\n"
            ),
        ] {
            let mut reader = crate::live::Reader::<crate::live::Got>::new(
                Nonce::from_bytes([1; 16]),
                ProofKey::from_bytes([8; 32]),
            );
            let broken = reader.feed(answer.as_bytes()).expect_err("refused");
            let (mut cockpit, _) = opened();
            cockpit.on(end_on(1, Ended::Broken(broken)), at(10));
            assert_eq!(
                cockpit.shown(&[]).trouble,
                Some("the server of the stream is not the daemon of this home"),
                "{answer:?}"
            );
        }
    }

    #[test]
    fn a_new_choice_passes_over_the_load_under_way_and_connects_after_its_own() {
        let (mut cockpit, _) = opened();
        let (frame, _) = event(2);
        let effects = cockpit.on(news_on(1, frame), at(10));
        assert_eq!(loads(&effects).len(), 1);
        let chosen = ProjectSet(BTreeSet::from([hive_core::id::ProjectId::new(
            start(),
            [3; 10],
        )]));
        let mut effects = Vec::new();
        cockpit.narrow(chosen.clone(), at(300), &mut effects);
        assert!(effects.contains(&Effect::Remember(chosen.clone())));
        assert!(loads(&effects).is_empty(), "one load at a time");
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(2, at(10))))), at(310));
        assert!(
            !effects.contains(&Effect::Draw) && streams(&effects).is_empty(),
            "the answers of the choice before are passed over: {effects:?}"
        );
        assert_eq!(
            effects,
            vec![Effect::Load {
                stale: Stale::all(),
                narrowing: chosen.clone()
            }]
        );
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(4, at(310))))), at(400));
        assert_eq!(
            effects
                .iter()
                .filter(|effect| matches!(effect, Effect::Stream { narrowing, .. } if *narrowing == chosen))
                .count(),
            1,
            "the stream connects again, narrowed: {effects:?}"
        );
        assert_eq!(streams(&effects), vec![(cursor(4), None)]);
    }

    #[test]
    fn an_idle_cockpit_wakes_once_a_minute_and_draws_only_where_a_figure_changed() {
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        // The answers come half a minute after a whole minute of the clock.
        let clock = SimulatedClock::new(at(30_000));
        let effects = cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), clock.now());
        assert!(effects.contains(&Effect::Draw));
        cockpit.on(news_on(1, Frame::Retry), clock.now());
        let hour = at(30_000 + 3_600_000);
        let (mut wakes, mut draws, mut loads_made) = (0_u32, 0_u32, 0_usize);
        while let Some(due) = cockpit.next_due().filter(|due| *due <= hour) {
            clock.set(due);
            let before = cockpit.page().cloned();
            let effects = cockpit.due(clock.now());
            wakes += 1;
            loads_made += loads(&effects).len();
            let drawn = effects.contains(&Effect::Draw);
            draws += u32::from(drawn);
            assert_eq!(
                drawn,
                cockpit.page() != before.as_ref(),
                "a frame is drawn exactly where a figure changed, at {due}"
            );
            assert!(
                streams(&effects).is_empty(),
                "an open stream stays as it is"
            );
        }
        assert_eq!(wakes, 60, "one wake a minute for an hour");
        assert_eq!(loads_made, 0, "a quiet stream loads nothing");
        assert_eq!(
            draws, 60,
            "every whole minute of the time of the answers moves the time of the head"
        );
    }

    #[test]
    fn the_signs_of_life_of_an_idle_stream_wake_nothing_and_the_minute_wakes_once() {
        use hive_api::contract::live::ALIVE_AFTER_MS;
        let (post, inputs) = inputs::channel();
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        let clock = SimulatedClock::new(start());
        cockpit.on(Input::Loaded(Box::new(Ok(loaded(1, start())))), clock.now());
        post.frames(Connection(1), [Frame::Retry, caught_up(1)])
            .expect("taken");
        let hour = at(3_600_000);
        let mut wakes = 0_u32;
        loop {
            // What waits on the channel wakes the drawing, as `drive` takes it.
            while let Ok(input) = inputs.try_recv() {
                wakes += 1;
                cockpit.on(input, clock.now());
            }
            let Some(due) = cockpit.next_due().filter(|due| *due <= hour) else {
                break;
            };
            // The stream writes `: alive` after every silence of ALIVE_AFTER_MS before the minute.
            let mut alive = after_ms(clock.now(), ALIVE_AFTER_MS);
            while alive < due {
                clock.set(alive);
                post.frames(Connection(1), [Frame::Alive]).expect("taken");
                alive = after_ms(alive, ALIVE_AFTER_MS);
            }
            clock.set(due);
            cockpit.due(due);
            wakes += 1;
        }
        assert_eq!(
            wakes, 61,
            "the news of the connection, then one wake a minute for an hour"
        );
    }

    #[test]
    fn midnight_in_the_zone_loads_today_again() {
        // A minute before midnight in a zone thirteen hours ahead of UTC in December.
        let before_midnight: Timestamp = "2026-12-06T10:59:00.000Z".parse().expect("a time");
        let in_zone = |zone: &str| {
            let mut answers = loaded(1, before_midnight);
            answers.installation.zone = zone.to_owned();
            let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
            cockpit.on(Input::Loaded(Box::new(Ok(answers))), before_midnight);
            cockpit.on(news_on(1, Frame::Retry), before_midnight);
            let minute = cockpit.next_due().expect("the minute");
            assert_eq!(minute, after_ms(before_midnight, 60_000));
            loads(&cockpit.due(minute))
        };
        let again = in_zone("Pacific/Auckland");
        assert_eq!(again.len(), 1, "midnight in the zone loads: {again:?}");
        assert!(again[0].lists, "the lists, and today's cost with them");
        assert_eq!(
            in_zone("UTC"),
            Vec::<Stale>::new(),
            "11:00 in UTC is no midnight"
        );
    }

    #[test]
    fn a_key_a_tick_and_a_live_frame_of_the_same_names_and_widths_cost_no_new_cuts() {
        use crate::draw::{Screen, TextScreen};
        let answers = crate::page::sample::loaded();
        let at = answers.at;
        let (mut cockpit, _) = Cockpit::new(ProjectSet::default());
        cockpit.on(Input::Loaded(Box::new(Ok(answers.clone()))), at);
        let mut narrow = TextScreen::new(80, 40);
        let mut wide = TextScreen::new(200, 40);
        let made = |cockpit: &Cockpit, screen: &mut TextScreen| {
            screen.draw(&cockpit.shown(&[])).expect("a frame is drawn");
            cockpit.page().expect("a page").cuts.made()
        };
        let first = made(&cockpit, &mut narrow);
        assert!(first > 0, "the first frame cuts the columns of its page");
        typed(&mut cockpit, Key::Char('j'), at);
        assert_eq!(
            made(&cockpit, &mut narrow),
            first,
            "a key cuts nothing again"
        );
        // The tick of the minute makes the page again, its figures a minute on.
        let before = cockpit.page().cloned();
        cockpit.due(after_ms(at, 60_000));
        assert_ne!(cockpit.page(), before.as_ref(), "the tick makes a new page");
        assert_eq!(
            made(&cockpit, &mut narrow),
            first,
            "the tick cuts nothing again"
        );
        // New answers of the same names, as a live frame brings them, make a new page.
        let mut later = answers.clone();
        later.at = after_ms(at, 120_000);
        later.lists.at = after_ms(at, 120_000);
        let before = cockpit.page().cloned();
        cockpit.on(Input::Loaded(Box::new(Ok(later))), after_ms(at, 120_000));
        assert_ne!(
            cockpit.page(),
            before.as_ref(),
            "the live frame makes a new page"
        );
        assert_eq!(
            made(&cockpit, &mut narrow),
            first,
            "a live frame of the same names cuts nothing again"
        );
        // Another size gives the columns other widths, which are cut once, and the size before
        // finds its cuts kept.
        let resized = made(&cockpit, &mut wide);
        assert!(resized > first, "another size cuts its columns");
        assert_eq!(made(&cockpit, &mut wide), resized, "and once");
        assert_eq!(
            made(&cockpit, &mut narrow),
            resized,
            "the size before finds its cuts kept"
        );
        // A name that changes cuts its column again, and only its column: `developer-1` stands
        // in the tree alone, and `developer-q` is as wide, so that no width of a column moves.
        let mut renamed = answers;
        renamed.at = after_ms(at, 180_000);
        renamed.lists.at = after_ms(at, 180_000);
        let card = renamed
            .trees
            .values_mut()
            .flat_map(|tree| tree.item.agents.iter_mut())
            .find(|view| view.agent.name.as_str() == "developer-1")
            .expect("developer-1 is a card of the sample");
        let mut view = serde_json::to_value(&*card).expect("a view of an agent");
        view["agent"]["name"] = serde_json::json!("developer-q");
        *card = serde_json::from_value(view).expect("the renamed agent reads");
        cockpit.on(Input::Loaded(Box::new(Ok(renamed))), after_ms(at, 180_000));
        assert_eq!(
            made(&cockpit, &mut narrow),
            resized + 1,
            "a new name cuts the column of the cards again"
        );
    }
}
