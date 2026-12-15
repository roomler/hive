//! The cockpit: what it does with each thing that comes, and when it wakes.
//!
//! [`Cockpit`] holds no socket, no terminal and no clock. The binary hands it what came (a key, a
//! new size, the answers of a load, the news of the stream, which holds the end of a connection)
//! with the time, and does the [`Effect`]s it gives back. [`drive`] is that loop: it waits on one
//! channel ([`inputs`]) until the next timer of the cockpit is due, and on nothing else. So the
//! cockpit wakes for a key, a news or a load, and once a minute when nothing changes, and a test
//! drives it by hand on a simulated clock.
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
//! - **Trouble.** Where the daemon gives no answer, the page stays, the head says why ([`why`]),
//!   and the load is tried again after [`RETRY_MS`]: a daemon that restarts for an update does not
//!   close the cockpit. Where the stream cannot connect, or a connection ends without one frame,
//!   the head says so until a connection gives its first frame: a stream that gives nothing is
//!   said, in the cockpit's own words with the time since the lists of the page were answered
//!   ([`SILENT`]), and renewed each minute: a tree or the uses that load later do not make the
//!   page new. So a page that cannot be made new never looks live.
//! - **The narrowing.** A new choice makes everything stale, connects the stream again after the
//!   load of the new choice, and is remembered by the binary for the next start. A load that was
//!   under way for the choice before is passed over.

pub mod inputs;

use std::io;
use std::sync::mpsc::RecvTimeoutError;

use hive_api::contract::cursor::Cursor;
use hive_api::contract::live::RETRY_MS;
use hive_api::contract::query::ProjectSet;
use hive_core::clock::{Clock, Timers};
use hive_core::time::Timestamp;

use crate::draw::{Screen, Shown};
use crate::extend::{Ask, Extension};
use crate::live::{Broken, News, Position};
use crate::load::{Asked, Loaded, Stale};
use crate::page::Page;
use crate::page::words::since;
use crate::page::zone::{Zone, next_tick};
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

/// The longest that [`drive`] waits for a timer before it asks the cockpit again what is due, a
/// minute. So the cockpit is given a time at least once a minute, and a time earlier than the
/// latest that it was given by more than this is a wall clock set back, whether it comes with an
/// input or with a wake: the cockpit takes what was due at once and loads the lists again, and a
/// clock set back leaves the head standing for a minute at most.
pub const WAIT_MOST_MS: u64 = 60_000;

/// What comes to the cockpit.
pub enum Input {
    /// A key, pressed or repeated.
    Key(Key),
    /// The terminal has this many columns and rows now.
    Resize {
        /// The columns.
        width: u16,
        /// The rows.
        height: u16,
    },
    /// The answers of a load, merged into those before, or why there are none.
    Loaded(Box<Result<Loaded, Asked>>),
    /// What came on a connection of the stream since its last news, folded, and how it ended
    /// where it did.
    Stream(Connection, News),
    /// The API answered a call that an extension asked for.
    Answered(Result<(), Asked>),
}

/// The number of a connection of the stream, which the cockpit gives as it asks for it, one more
/// for each. Its frames and its end come with it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Connection(pub u64);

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
    /// Make a call of the API that an extension asked for, and hand back [`Input::Answered`].
    Ask(Ask),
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
}

impl Timer {
    /// Every timer of the cockpit.
    const ALL: [Self; 4] = [Self::Minute, Self::Reload, Self::Reconnect, Self::Retry];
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

/// What is wrong, by where it came from. The head says the first of them.
#[derive(Default)]
struct Troubles {
    /// The last load or call got no answer.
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
}

impl Cockpit {
    /// A cockpit narrowed to these projects, and what it does first: it loads everything.
    pub fn new(narrowing: ProjectSet) -> (Self, Vec<Effect>) {
        let cockpit = Self {
            narrowing: narrowing.clone(),
            view: View::narrowed(narrowing.clone()),
            zone: Zone::utc(),
            loaded: None,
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
            Input::Key(key) => self.key(key, now, &mut effects),
            Input::Resize { .. } => draw(&mut effects),
            Input::Loaded(answer) => self.loaded(*answer, now, &mut effects),
            Input::Stream(connection, news) => self.stream(connection, news, now, &mut effects),
            Input::Answered(Ok(())) => {
                self.stale.lists = true;
                self.load(now, &mut effects);
            }
            Input::Answered(Err(asked)) => {
                self.troubles.load = Some(why(&asked));
                self.said(now, &mut effects);
            }
        }
        if back {
            self.load(now, &mut effects);
        }
        effects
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
            extensions,
        }
    }

    /// A key: the view says what it does. Before the first page only quitting does anything.
    fn key(&mut self, key: Key, now: Timestamp, effects: &mut Vec<Effect>) {
        let Some(page) = &self.page else {
            if keys::command(key, self.view.picking()) == Some(Command::Quit) {
                effects.push(Effect::Quit);
            }
            return;
        };
        let projects = self
            .loaded
            .as_ref()
            .map(|loaded| loaded.projects.as_slice())
            .unwrap_or_default();
        match self.view.on_key(key, page, projects, crate::EXTENSIONS) {
            Step::Nothing => {}
            Step::Redraw => draw(effects),
            Step::Load(stale) => {
                draw(effects);
                merge(&mut self.stale, stale);
                self.load(now, effects);
            }
            Step::Narrow(set) => self.narrow(set, now, effects),
            Step::Ask(ask) => {
                draw(effects);
                effects.push(Effect::Ask(ask));
            }
            Step::Quit => effects.push(Effect::Quit),
        }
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
        self.came = Some(now);
        self.timers.set(Timer::Minute, next_tick(loaded.at, now));
        self.loaded = Some(loaded);
        self.repage(now, effects);
        self.said(now, effects);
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
        let mut page = Page::of(loaded, page_time(loaded.at, came, now), &self.zone);
        if self.page.as_ref() == Some(&page) {
            return;
        }
        if let Some(before) = &self.page {
            self.view.keep(before, &page);
            page.cuts = before.cuts.clone();
        }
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
/// read for the time and never waited on.
pub fn drive(
    cockpit: &mut Cockpit,
    first: Vec<Effect>,
    inputs: &inputs::Inputs,
    clock: &dyn Clock,
    screen: &mut dyn Screen,
    doer: &mut dyn Doer,
    extensions: &[&dyn Extension],
) -> io::Result<()> {
    let mut effects = first;
    loop {
        for effect in effects.drain(..) {
            match effect {
                Effect::Draw => screen.draw(&cockpit.shown(extensions))?,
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
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use hive_api::contract::cost::{CostAmounts, CostBy, CostTable};
    use hive_api::contract::cursor::AnyUuid;
    use hive_api::contract::live::{CaughtUp, EventItem, Frame, Reset, ResetReason};
    use hive_api::contract::query::Day;
    use hive_api::contract::views::{ApiVersion, Installation};
    use hive_core::clock::SimulatedClock;
    use hive_core::id::{NodeId, PersonId, RunId};
    use hive_core::strategy::examples;
    use hive_core::time::Duration;

    use super::*;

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
            installation: Installation {
                api: ApiVersion {
                    major: 1,
                    revision: 0,
                },
                build: "0.1.0".to_owned(),
                node: NodeId::new(start(), [1; 10]),
                person: PersonId::new(start(), [2; 10]),
                zone: "UTC".to_owned(),
                serves: Vec::new(),
                reserved: Vec::new(),
            },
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
            Input::Key(Key::Char('k')),
            "2026-12-06T09:59:10.100Z".parse().expect("a time"),
        );
        assert!(
            loads(&effects).is_empty(),
            "a minute before {latest}: {effects:?}"
        );
        let effects = cockpit.on(
            Input::Key(Key::Char('j')),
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
        let key = |n: u32| Input::Key(Key::Char(if n.is_multiple_of(2) { 'j' } else { 'k' }));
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
            let mut reader =
                crate::live::Reader::new(Nonce::from_bytes([1; 16]), ProofKey::from_bytes([8; 32]));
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
        cockpit.on(Input::Key(Key::Char('j')), at);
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
