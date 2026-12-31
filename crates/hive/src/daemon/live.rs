//! The live stream on a connection: the places of the streams, the wake when the log grows, the
//! comment after a silence, and the cut-off of a client that takes nothing.
//!
//! Which frame comes next is the server's (`hive_api::server::stream`). This module drives it:
//!
//! - **Places.** The daemon serves at most [`STREAMS_MOST`] streams at once ([`Places`]). A request
//!   of a stream that finds no place is answered `503 busy`. A stream holds its place as long as
//!   its body lives, and gives it back when the body is dropped, however the stream ended.
//! - **The end of a client.** hyper reads the connection while it writes the body of a stream, and
//!   ends the connection at the close or the reset of its client, which drops the body at once
//!   (the note of B05 on #14). So a place comes back when its client goes, not at the next comment.
//!   One place notices every end of a stream: the connection, which hyper ends for a close, a reset
//!   or a write past its deadline, and the daemon ends at its stop.
//! - **Back-pressure.** The body asks the stream for its next frame only when hyper asks the body
//!   for its next bytes, which it does once the bytes before it were written. So the stream reads
//!   the log at the pace of its client and keeps no queue.
//! - **The cut-off.** A write that has waited
//!   [`CUT_OFF_MS`](hive_api::contract::live::CUT_OFF_MS) for its client to take bytes ends the
//!   connection: the deadline of a write in `listen.rs` (`Paced`), which holds for every answer.
//!   The cursor of the client still holds.
//! - **The comment.** After [`ALIVE_AFTER_MS`] since the last frame that this stream was sent, a
//!   `: alive` follows, measured on a `Deadline` of `sources.rs`, which only moves forward.
//! - **The wake.** The hub moves [`Growth`] to the newest position after each kept batch, and a
//!   stream that has nothing to send waits for it to move or for its comment, whichever comes
//!   first. Reads of the store run on the blocking threads of the runtime.
//! - **The reader.** Each stream reads the log on a reader of its own ([`OwnReader`]), which the
//!   daemon opens where the stream takes its place, so that a slow client holds no other reader
//!   back: the reader of the hub, which the requests and the projections read on, and the readers
//!   of the other streams. The writer of the store opens it, and the stream waits for it outside
//!   the lock of the hub (`Hub::open_reader`). A reader that does not open is answered `500`,
//!   and its place is given back at once. The views by which a stream narrows are the hub's, lent
//!   under its lock for each judgement alone (`Stream::next_lent`): the stream reads the log with
//!   no lock held, and takes the lock of the hub only for what the views say of the events that it
//!   read.
//! - **The stop.** At the stop of the daemon each stream ends its body after the frame under way
//!   ([`Ending`]), so its client reads a clean end and connects again after `retry`. The stop
//!   holds the end apart from the hub, and sends it without the lock of the hub, which a long call
//!   may hold (`listen.rs`, The stop).
//!
//! The body is `axum::body::Body::from_stream` over [`Body`], which implements
//! `futures_core::Stream`: hyper polls it for its next bytes, and it asks [`Live::next_frame`] for
//! them then and only then.
//!
//! # Beside the lock
//!
//! A served resource may answer with work that reads files (`served.rs`, Work beside the lock). The
//! hub hands it over with the [`Room`] in which such work runs, and the socket runs it once the lock
//! of the hub is free ([`Room::run`]). At most [`ASIDE_MOST`] calls of such work run at once, so that a
//! large file never fills the threads that may block, on which the hooks run. A call that waits is a
//! future of its request alone: a client that goes takes it out of the queue, and nothing of it runs.
//! A call that runs goes on to its end, whatever becomes of its client, and then makes way for the
//! next, also where it panicked.
//!
//! A file on a disk that went away may hold a call for minutes or for good, and nothing ends a thread
//! that waits so. So the requests behind it are told, and they leave their connections to the hooks:
//!
//! - at most [`WORKS_MOST`] requests have work that runs or waits, and one more is answered
//!   `503 busy` at once;
//! - a request whose work did not begin within [`WORK_WAITS`] is answered `503 busy`, and its work
//!   never runs. The wait is measured on a `Deadline`, as the comment is;
//! - a call that has not come back [`COMES_BACK`] after it began is said once in the diagnostics, by
//!   the id of its route and never by a path, also where its client went.
//!
//! A read of bodies (`served.rs`) takes its place among those requests before its first step, and
//! holds it until its answer is made. One step of one read is with the writer at a time
//! ([`Room::turn`]), so a hook waits for one step and not for one of each read, however many pages
//! ask at once.
//!
//! Where the work gives a stream, [`Relay`] drives it by the rules above, with these differences:
//!
//! - its places are its own, [`VIEWERS_MOST`] beside those of the events, and the place is taken
//!   before the first frame is asked for;
//! - each frame is a call of the resource, which waits and runs as the work does, on a task of its
//!   own. The comment comes after a silence also while such a call waits or runs, and the call goes
//!   on. It runs once its time comes though the connection still writes the comment, so a slow client
//!   holds no other call back. It has no bound of its own: a stream has one call at most, its places
//!   bound the streams, and its client is told by the comment that the daemon is there;
//! - it waits on the watch of the resource and not on the growth of the log;
//! - at the stop it ends at once, also while a call for a frame runs. The stop waits for no such call:
//!   its thread runs on, and what it gives is dropped.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
#[cfg(test)]
use std::sync::PoisonError;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::Response;
use hive_api::contract::door::headers;
use hive_api::contract::live::{ALIVE_AFTER_MS, CONTENT_TYPE, Frame, STREAMS_MOST};
use hive_api::contract::transcripts::VIEWERS_MOST;
use hive_api::server::stream::{Next, Stream};
use hive_store::contract::{MemoryStore, Position, Reader, Store, StoreError};
use hive_store::sqlite::SqliteStore;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::task::JoinHandle;

use super::diagnostics::Diagnostics;
use super::hub::{Hub, lend};
use super::served::{self, Aside, Beside, Frames};
use super::sources::Deadline;

/// The most calls of work beside the lock of the hub that run at once in a daemon: the work of an
/// answer and each call for a frame alike (the module doc, Beside the lock).
pub const ASIDE_MOST: usize = 2;

/// The most requests whose work beside the lock runs or waits at once (the module doc, Beside the
/// lock): a page that asks for many leaves most of the connections of the daemon to the hooks.
pub const WORKS_MOST: usize = 32;

/// How long the work of a request waits for its time, after which the request is `503 busy`.
pub const WORK_WAITS: Duration = Duration::from_secs(10);

/// How long a call of work beside the lock runs before the diagnostics say that it has not come back.
pub const COMES_BACK: Duration = Duration::from_secs(30);

/// The places of the streams of a daemon.
#[derive(Clone, Debug)]
pub struct Places {
    places: Arc<Semaphore>,
}

/// One place, held by the body of one stream.
#[derive(Debug)]
pub struct Place(#[allow(dead_code, reason = "held for its drop")] OwnedSemaphorePermit);

impl Places {
    /// The places of the streams of events of a daemon: [`STREAMS_MOST`].
    pub fn new() -> Self {
        Self::of(STREAMS_MOST)
    }

    /// As many places as `most`.
    fn of(most: usize) -> Self {
        Self {
            places: Arc::new(Semaphore::new(most)),
        }
    }

    /// A place, or `None` where every place is held.
    pub fn take(&self) -> Option<Place> {
        Arc::clone(&self.places).try_acquire_owned().ok().map(Place)
    }
}

impl Default for Places {
    fn default() -> Self {
        Self::new()
    }
}

/// The newest position of the log, which the hub moves after each kept batch, and the end of every
/// stream at the stop of the daemon.
#[derive(Debug)]
pub struct Growth {
    newest: watch::Sender<Option<Position>>,
    ending: Arc<watch::Sender<bool>>,
    /// Where each open stream is, which a test that grows the log by hand waits on.
    #[cfg(test)]
    waits: Arc<Waits>,
}

/// The end of every stream of a daemon, which its stop takes from the hub at the start of the
/// serving and sends without the lock of the hub, so that a call on the hub under way, however
/// long, does not hold back the grace of the stop (`listen.rs`, The stop).
#[derive(Clone, Debug)]
pub struct Ending(Arc<watch::Sender<bool>>);

impl Ending {
    /// The daemon stops: each stream ends after the frame under way.
    pub fn end(&self) {
        self.0.send_replace(true);
    }

    /// Whether the daemon stops: the streams were told to end.
    pub fn ended(&self) -> bool {
        *self.0.borrow()
    }
}

/// What one stream watches: the newest position of the log, and the end of the streams.
#[derive(Clone, Debug)]
pub struct Watch {
    newest: watch::Receiver<Option<Position>>,
    ending: watch::Receiver<bool>,
    #[cfg(test)]
    waits: Arc<Waits>,
}

impl Growth {
    /// The growth of a log whose newest position is `newest`.
    pub fn new(newest: Option<Position>) -> Self {
        Self {
            newest: watch::Sender::new(newest),
            ending: Arc::new(watch::Sender::new(false)),
            #[cfg(test)]
            waits: Arc::default(),
        }
    }

    /// The log grew to `newest`.
    pub fn grew(&self, newest: Position) {
        self.newest.send_if_modified(|was| {
            let moved = *was != Some(newest);
            *was = Some(newest);
            moved
        });
    }

    /// The end of every stream, which the stop of the daemon holds apart from the hub ([`Ending`]).
    pub fn ending(&self) -> Ending {
        Ending(Arc::clone(&self.ending))
    }

    /// A watch of the newest position and of the end, for one stream.
    pub fn watch(&self) -> Watch {
        Watch {
            newest: self.newest.subscribe(),
            ending: self.ending.subscribe(),
            #[cfg(test)]
            waits: Arc::clone(&self.waits),
        }
    }

    /// Where each open stream is, and the newest position of the log, for a test that grows the
    /// log by hand ([`Waits`]).
    #[cfg(test)]
    pub(crate) fn waits(&self) -> (Arc<Waits>, Option<Position>) {
        (Arc::clone(&self.waits), *self.newest.borrow())
    }
}

impl Watch {
    /// Waits until the log grows past the newest position that this watch saw last, and gives
    /// `true`, or until the daemon stops, and gives `false`: a part of the daemon that follows the
    /// log waits so (`export.rs`).
    pub async fn grown(&mut self) -> bool {
        if *self.ending.borrow_and_update() {
            return false;
        }
        tokio::select! {
            grew = self.newest.changed() => grew.is_ok(),
            _ = self.ending.changed() => false,
        }
    }
}

/// Where each open stream is: at the newest position of the log at which it waits for the log to
/// grow, or busy while it reads the log or its connection writes what it read. A test that grows
/// the log of a daemon by hand waits on it, so that a release returns once every open stream has
/// what was released or has ended, as the kit's `Grows::release_to` says (`tests::Grown`). Only
/// a test build has it.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct Waits {
    streams: Mutex<Streams>,
    /// Woken at each change of `streams`.
    changed: std::sync::Condvar,
}

/// The open streams of [`Waits`].
#[cfg(test)]
#[derive(Debug, Default)]
struct Streams {
    /// The number of the next stream that opens.
    next: u64,
    /// Where each open stream is, by its number.
    at: std::collections::BTreeMap<u64, At>,
}

/// Where one open stream is.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// It reads the log, or its connection writes what it read.
    Busy,
    /// It waits for the log to grow past this newest position.
    Waits(Option<Position>),
}

/// The entry of one stream in [`Waits`], which it leaves when it goes.
#[cfg(test)]
#[derive(Debug)]
struct Entered {
    waits: Arc<Waits>,
    number: u64,
}

#[cfg(test)]
impl Waits {
    /// A stream opens, busy.
    fn enter(self: &Arc<Self>) -> Entered {
        let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        let number = streams.next;
        streams.next += 1;
        streams.at.insert(number, At::Busy);
        Entered {
            waits: Arc::clone(self),
            number,
        }
    }
}

#[cfg(test)]
impl Entered {
    /// The stream is at `at` now.
    fn at(&self, at: At) {
        let mut streams = self
            .waits
            .streams
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        streams.at.insert(self.number, at);
        self.waits.changed.notify_all();
    }
}

#[cfg(test)]
impl Drop for Entered {
    fn drop(&mut self) {
        let mut streams = self
            .waits
            .streams
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        streams.at.remove(&self.number);
        self.waits.changed.notify_all();
    }
}

/// What a stream reads: the log, through the store's reader, and the views by which it narrows, as
/// the daemon holds them. The daemon implements it over its hub.
pub trait Feed: Send + Sync + 'static {
    /// The next thing `stream` does, with the newest position of the log now (`Stream::next`).
    fn next(&self, stream: &mut Stream, newest: Option<&Position>) -> Result<Next, StoreError>;
}

/// A store that opens a reader for one live stream, on a connection of its own where the store has
/// connections (the module doc, The reader).
pub trait OwnReader: Store {
    /// A reader of its own, opened now, so that an error of the store comes here and not at the
    /// first read of the stream.
    fn own_reader(&self) -> Result<Self::Reader, StoreError>;
}

/// The store in memory has no connections: each of its readers reads the one state.
impl OwnReader for MemoryStore {
    fn own_reader(&self) -> Result<Self::Reader, StoreError> {
        Ok(self.reader())
    }
}

/// The store on SQLite opens a connection that only reads for each stream.
impl OwnReader for SqliteStore {
    fn own_reader(&self) -> Result<Self::Reader, StoreError> {
        self.open_reader()
    }
}

/// The hub of the daemon feeds one stream: it reads the log on the stream's own reader with no lock
/// held, and takes the one lock of the hub, as a request does, only for each judgement of the views
/// (the module doc, The reader).
pub struct Feeding<S: Store, R = <S as Store>::Reader> {
    hub: Arc<Mutex<Hub<S>>>,
    reader: R,
}

impl<S: Store, R> Feeding<S, R> {
    /// The feed of a stream of `hub`, which reads the log on `reader`.
    pub fn new(hub: Arc<Mutex<Hub<S>>>, reader: R) -> Self {
        Self { hub, reader }
    }
}

impl<S, R> Feed for Feeding<S, R>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
    R: Reader + Send + Sync + 'static,
{
    fn next(&self, stream: &mut Stream, newest: Option<&Position>) -> Result<Next, StoreError> {
        let hub = &self.hub;
        stream.next_lent(&self.reader, &|judge| lend(hub, judge), newest)
    }
}

/// One stream on its connection.
pub struct Live<F> {
    /// The stream, which a read takes onto a blocking thread and gives back.
    stream: Option<Stream>,
    feed: Arc<F>,
    watch: Watch,
    /// The silence after which a comment follows.
    alive: Duration,
    _place: Place,
    /// Its entry where a test waits on the open streams ([`Waits`]).
    #[cfg(test)]
    entered: Entered,
}

impl<F: Feed> Live<F> {
    /// The stream `stream` in the place `place`, fed by `feed`, woken by `watch`.
    pub fn new(stream: Stream, feed: Arc<F>, watch: Watch, place: Place) -> Self {
        Self {
            #[cfg(test)]
            entered: watch.waits.enter(),
            stream: Some(stream),
            feed,
            watch,
            alive: Duration::from_millis(ALIVE_AFTER_MS),
            _place: place,
        }
    }

    /// The bytes of the next frame: an item or a frame of the order as soon as the log has it, or
    /// `: alive` after a silence of [`ALIVE_AFTER_MS`] since this call, or `None` where the stream
    /// ends: at the stop of the daemon, and where the log cannot be read, after which its client
    /// connects again with its cursor.
    pub async fn next_frame(&mut self) -> Option<String> {
        let mut alive = Deadline::after(self.alive);
        loop {
            if *self.watch.ending.borrow_and_update() {
                return None;
            }
            let newest = *self.watch.newest.borrow_and_update();
            #[cfg(test)]
            self.entered.at(At::Busy);
            let mut stream = self.stream.take()?;
            let feed = Arc::clone(&self.feed);
            let (stream, next) = tokio::task::spawn_blocking(move || {
                let next = feed.next(&mut stream, newest.as_ref());
                (stream, next)
            })
            .await
            .ok()?;
            self.stream = Some(stream);
            match next {
                Ok(Next::Frame(frame)) => return Some(frame.text()),
                Ok(Next::Wait) => {
                    #[cfg(test)]
                    self.entered.at(At::Waits(newest));
                }
                Err(_) => return None,
            }
            tokio::select! {
                grew = self.watch.newest.changed() => grew.ok()?,
                ended = self.watch.ending.changed() => ended.ok()?,
                () = &mut alive => return Some(Frame::Alive.text()),
            }
        }
    }
}

/// Where the work beside the lock of the hub runs (the module doc, Beside the lock).
#[derive(Clone, Debug)]
pub struct Room {
    /// A permit for each call that runs, of [`ASIDE_MOST`], or of one ([`Room::one_at_a_time`]).
    calls: Arc<Semaphore>,
    /// What the diagnostics say of a call that does not come back, by the id of its route.
    not_back: fn(&str) -> String,
    /// The places of the requests whose work runs or waits, of [`WORKS_MOST`].
    works: Places,
    /// The one turn of the reads of bodies, each step of which holds it.
    steps: Places,
    /// The places of the streams, of [`VIEWERS_MOST`].
    viewers: Places,
    ending: Ending,
    /// Where a call that does not come back is said.
    diagnostics: Diagnostics,
    /// The id of the route whose work this handle runs ([`Room::of`]), by which it is said.
    route: &'static str,
}

/// What became of the work of a request ([`Room::run`]).
pub enum Ran {
    /// It gave this.
    Gave(Beside),
    /// It never ran: [`WORKS_MOST`] others run or wait, or its time did not come within
    /// [`WORK_WAITS`].
    Busy,
    /// It panicked.
    Panicked,
}

impl Room {
    /// The room of a daemon whose streams end at `ending` and which says to `diagnostics` what does
    /// not come back.
    pub fn new(ending: Ending, diagnostics: Diagnostics) -> Self {
        Self {
            calls: Arc::new(Semaphore::new(ASIDE_MOST)),
            not_back,
            works: Places::of(WORKS_MOST),
            steps: Places::of(1),
            viewers: Places::of(VIEWERS_MOST),
            ending,
            diagnostics,
            route: "",
        }
    }

    /// A room beside this one for the work before a command (`served.rs`, Work before a command), which
    /// runs one piece at a time.
    pub(crate) fn one_at_a_time(&self) -> Self {
        Self {
            calls: Arc::new(Semaphore::new(1)),
            not_back: work_not_back,
            works: Places::of(WORKS_MOST),
            ..self.clone()
        }
    }

    /// The same room, for the work of the route of the id `route`.
    pub fn of(&self, route: &'static str) -> Self {
        Self {
            route,
            ..self.clone()
        }
    }

    /// What became of `work`. Dropped while the work waits, it takes it out of the queue.
    pub async fn run(&self, work: Aside) -> Ran {
        match self.work_place() {
            Some(place) => self.run_in(place, work).await,
            None => Ran::Busy,
        }
    }

    /// A place for a request that has work before the one that it runs ([`Room::run_in`]), or `None`
    /// where every place is held.
    pub fn work_place(&self) -> Option<Place> {
        self.works.take()
    }

    /// Whether `first` ended before `within` passed, for a request that holds a place of those with work
    /// as it waits (`served.rs`, Work before a command). Not where every place is held.
    pub(crate) async fn behind(
        &self,
        mut first: watch::Receiver<()>,
        within: &mut Deadline,
    ) -> bool {
        let Some(_place) = self.work_place() else {
            return false;
        };
        let ended = async { while first.changed().await.is_ok() {} };
        tokio::select! {
            biased;
            () = ended => true,
            () = within => false,
        }
    }

    /// The turn of one step of a read, which the read gives back between two steps, so that the reads
    /// take turns. `None` where it does not come within [`WORK_WAITS`].
    pub async fn turn(&self) -> Option<Place> {
        tokio::select! {
            biased;
            turn = Arc::clone(&self.steps.places).acquire_owned() => turn.ok().map(Place),
            () = Deadline::after(WORK_WAITS) => None,
        }
    }

    /// How many places of requests with work are free, and how many turns of a step.
    #[cfg(test)]
    pub(crate) fn free(&self) -> (usize, usize) {
        let free = |places: &Places| places.places.available_permits();
        (free(&self.works), free(&self.steps))
    }

    /// What became of `work` of a request that holds `place` already.
    pub async fn run_in(&self, place: Place, work: Aside) -> Ran {
        match self.done_in(place, move || work.work()).await {
            Ok(gave) => Ran::Gave(gave),
            Err(not) => not,
        }
    }

    /// What `work` gives, or why it gave nothing, which is no [`Ran::Gave`].
    pub(crate) async fn done<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Ran> {
        let place = self.work_place().ok_or(Ran::Busy)?;
        self.done_in(place, work).await
    }

    /// The same for a request that holds `_place` already.
    async fn done_in<T: Send + 'static>(
        &self,
        _place: Place,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Ran> {
        let permit = tokio::select! {
            biased;
            permit = Arc::clone(&self.calls).acquire_owned() => permit,
            () = Deadline::after(WORK_WAITS) => return Err(Ran::Busy),
        };
        let permit = permit.map_err(|_| Ran::Panicked)?;
        self.begin(permit, work).await.ok_or(Ran::Panicked)
    }

    /// The stream of `frames` in a place of its own, or `None` where every place is held.
    pub fn view(&self, frames: Box<dyn Frames>) -> Option<Relay> {
        let place = self.place()?;
        Some(Relay {
            changed: frames.watch(),
            ending: self.ending.0.subscribe(),
            state: Asked::Stands(frames),
            room: self.clone(),
            alive: Duration::from_millis(ALIVE_AFTER_MS),
            _place: place,
        })
    }

    /// A place for a stream of a served resource, or `None` where every place is held.
    pub(crate) fn place(&self) -> Option<Place> {
        self.viewers.take()
    }

    /// What `call` gives on a thread that may block, once fewer than [`ASIDE_MOST`] others run, or
    /// `None` where it panicked. Dropped while it waits, it runs nothing.
    fn call<T: Send + 'static>(
        &self,
        call: impl FnOnce() -> T + Send + 'static,
    ) -> impl Future<Output = Option<T>> + Send + 'static {
        let room = self.clone();
        async move {
            let permit = Arc::clone(&room.calls).acquire_owned().await.ok()?;
            room.begin(permit, call).await
        }
    }

    /// Begins `call` on a thread that may block, and gives what it gives, or `None` where it panicked.
    /// A task of its own waits for the call, which says it where it does not come back within
    /// [`COMES_BACK`], also where nobody waits for what this gives any more.
    async fn begin<T: Send + 'static>(
        &self,
        permit: OwnedSemaphorePermit,
        call: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        let (diagnostics, route, not_back) = (self.diagnostics.clone(), self.route, self.not_back);
        let waits = tokio::spawn(async move {
            let mut runs = tokio::task::spawn_blocking(move || {
                // It goes back as the call ends, also where the call panics.
                let _permit = permit;
                call()
            });
            tokio::select! {
                biased;
                gave = &mut runs => return gave.ok(),
                () = Deadline::after(COMES_BACK) => diagnostics.say(not_back(route)),
            }
            runs.await.ok()
        });
        waits.await.ok().flatten()
    }
}

/// What the diagnostics say of a call for the route of the id `route` that has not come back.
fn not_back(route: &str) -> String {
    format!(
        "hive daemon: a read of files for {route} has not come back for {} seconds, as on a disk or a network folder that does not answer: {ASIDE_MOST} such reads run at once, and while none of them comes back the requests behind them are answered busy",
        COMES_BACK.as_secs()
    )
}

/// The same of the work before a command.
fn work_not_back(route: &str) -> String {
    format!(
        "hive daemon: the work before a command of {route} has not come back for {} seconds: until it does, each other command that has work before it is answered busy",
        COMES_BACK.as_secs()
    )
}

/// The stream of a served resource on its connection (the module doc, Beside the lock).
pub struct Relay {
    state: Asked,
    room: Room,
    /// The watch of the resource.
    changed: watch::Receiver<u64>,
    ending: watch::Receiver<bool>,
    /// The silence after which a comment follows.
    alive: Duration,
    _place: Place,
}

/// A call for the next frame of a stream, on a task of its own, which gives its frames back with it.
/// Dropped while it waits, it runs nothing.
struct Call(JoinHandle<Option<(Box<dyn Frames>, served::Next)>>);

impl Drop for Call {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Where the frames of a [`Relay`] are.
enum Asked {
    /// Nothing is asked of them.
    Stands(Box<dyn Frames>),
    /// They are asked for the next one, which outlives a comment that came first.
    Waits(Call),
    /// They ended.
    Ended,
}

impl Relay {
    /// The bytes of the next frame, or `: alive` after a silence of [`ALIVE_AFTER_MS`] since this
    /// call, or `None` where the stream ends: at its own end, at the stop of the daemon, and where
    /// a call for a frame panicked or the sender of the watch is gone.
    pub async fn next_frame(&mut self) -> Option<String> {
        let mut alive = Deadline::after(self.alive);
        loop {
            if *self.ending.borrow_and_update() {
                return None;
            }
            let mut call = match std::mem::replace(&mut self.state, Asked::Ended) {
                Asked::Stands(mut frames) => {
                    // What comes during the call wakes the wait after it.
                    self.changed.borrow_and_update();
                    Call(tokio::spawn(self.room.call(move || {
                        let next = frames.next();
                        (frames, next)
                    })))
                }
                Asked::Waits(call) => call,
                Asked::Ended => return None,
            };
            let gave = tokio::select! {
                biased;
                _ = self.ending.changed() => return None,
                gave = &mut call.0 => gave.ok().flatten(),
                () = &mut alive => {
                    self.state = Asked::Waits(call);
                    return Some(Frame::Alive.text());
                }
            };
            let (frames, next) = gave?;
            match next {
                served::Next::Frame(frame) => {
                    self.state = Asked::Stands(frames);
                    return Some(frame);
                }
                served::Next::Wait => self.state = Asked::Stands(frames),
                served::Next::End => return None,
            }
            tokio::select! {
                changed = self.changed.changed() => changed.ok()?,
                _ = self.ending.changed() => return None,
                () = &mut alive => return Some(Frame::Alive.text()),
            }
        }
    }
}

/// What gives a [`Body`] its frames: the stream of the events and that of a served resource.
pub trait Gives: Send + 'static {
    /// The bytes of the next frame, or `None` where the stream ends.
    fn give(&mut self) -> impl Future<Output = Option<String>> + Send;
}

impl<F: Feed> Gives for Live<F> {
    async fn give(&mut self) -> Option<String> {
        self.next_frame().await
    }
}

impl Gives for Relay {
    async fn give(&mut self) -> Option<String> {
        self.next_frame().await
    }
}

/// The future of the next frame of a stream, which gives the stream back with it.
type Pending<G> = Pin<Box<dyn Future<Output = (Box<G>, Option<String>)> + Send>>;

/// The body of a stream: its frames ([`Gives::give`]), each asked for when hyper asks for the next
/// bytes. The place of the stream goes back when the body is dropped.
pub struct Body<G> {
    state: State<G>,
}

enum State<G> {
    Ready(Box<G>),
    Asked(Pending<G>),
    Ended,
}

impl<G: Gives> Body<G> {
    /// The body of `live`.
    pub fn new(live: G) -> Self {
        Self {
            state: State::Ready(Box::new(live)),
        }
    }
}

impl<G: Gives> futures_core::Stream for Body<G> {
    type Item = Result<Bytes, Infallible>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let body = self.get_mut();
        loop {
            match std::mem::replace(&mut body.state, State::Ended) {
                State::Ready(mut live) => {
                    body.state = State::Asked(Box::pin(async move {
                        let frame = live.give().await;
                        (live, frame)
                    }));
                }
                State::Asked(mut pending) => {
                    return match pending.as_mut().poll(cx) {
                        Poll::Pending => {
                            body.state = State::Asked(pending);
                            Poll::Pending
                        }
                        Poll::Ready((live, Some(frame))) => {
                            body.state = State::Ready(live);
                            Poll::Ready(Some(Ok(Bytes::from(frame))))
                        }
                        Poll::Ready((_, None)) => Poll::Ready(None),
                    };
                }
                State::Ended => return Poll::Ready(None),
            }
        }
    }
}

/// The answer `200` of a stream, with its frames as its body. The handler of the daemon adds the
/// header of its proof where the request had a nonce (`listen.rs`).
pub fn response(live: impl Gives) -> Response {
    let mut built = Response::builder().status(StatusCode::OK);
    for (name, value) in &headers(200, &[]) {
        built = built.header(*name, value);
    }
    built = built.header("Content-Type", CONTENT_TYPE);
    built
        .body(axum::body::Body::from_stream(Body::new(live)))
        .unwrap_or_else(|_| {
            let mut failed = Response::new(axum::body::Body::empty());
            *failed.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
            failed
        })
}

#[cfg(test)]
mod tests {
    use std::io::{self, Read as _, Write as _};
    use std::net::{Ipv4Addr, SocketAddr, TcpStream};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{TryLockError, mpsc};
    use std::thread;

    use hive_api::contract::query::LiveQuery;
    use hive_api::server::events::cursor_of;
    use hive_api::server::read::{Projected, World};
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::time::Timestamp;
    use hive_store::contract::{Appended, MemoryStore, StoreId, Writer};
    use hive_store::projections::tree::Tree;
    use hive_testkit::mock_api::golden::GoldenLog;
    use hive_testkit::runner::home::Home as TestHome;
    use hive_testkit::runner::live::{BULK, Bounds as CaseBounds, slow_client_cut_off, write_log};
    use hive_testkit::runner::server::{Grows, Server};
    use tokio::sync::{mpsc as async_mpsc, oneshot};

    use super::*;
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::home::read_api_file;
    use crate::daemon::listen::{Bounds, Config, serve_within, start};

    /// The wait of each step of a request of a test, a socket timeout: far past what a step takes.
    const WAIT: Duration = Duration::from_secs(30);

    fn store_id() -> StoreId {
        StoreId::from_uuid(uuid::Uuid::from_bytes([0x5a; 16]))
    }

    /// The text of an event of a kind that no build knows, with the number `n` in its id.
    fn text(n: u8) -> String {
        format!(
            r#"{{"id":"019af463-8f9b-7000-8203-0405060708{n:02x}","at":"2026-12-06T09:00:00.000Z","node":"019af463-8f9b-7000-8203-040506070900","source":"hook","run":null,"agent":null,"session":null,"turn":null,"actor":null,"kind":"later.mark","version":1,"data":{{}}}}"#
        )
    }

    /// A log in memory that feeds a stream over views with no project, and says each time that it
    /// had nothing to give.
    struct Fed {
        store: Mutex<MemoryStore>,
        waited: async_mpsc::UnboundedSender<()>,
    }

    impl Fed {
        fn append(&self, n: u8) -> Position {
            let appended = self
                .store
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .append(vec![text(n)])
                .expect("the store takes the text");
            match appended.as_slice() {
                [Appended::New(position)] => *position,
                other => panic!("the text {n} is new: {other:?}"),
            }
        }
    }

    impl Feed for Fed {
        fn next(&self, stream: &mut Stream, newest: Option<&Position>) -> Result<Next, StoreError> {
            let reader = self
                .store
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .reader();
            let (tree, world) = (Tree::default(), World::default());
            let unfollowed = hive_api::server::read::Unfollowed::default();
            let views = Projected {
                tree: &tree,
                projects: &[],
                world: &world,
                made: &hive_api::server::read::Unmade,
                at: Timestamp::MIN,
                activity: &unfollowed.activity,
                decisions: &unfollowed.decisions,
                cost: &unfollowed.cost,
                time: &unfollowed.time,
                limits: &unfollowed.limits,
                tasks: &unfollowed.tasks,
                here: None,
                rows: None,
            };
            let next = stream.next(&reader, &views, newest);
            if matches!(next, Ok(Next::Wait)) {
                let _ = self.waited.send(());
            }
            next
        }
    }

    fn every_event() -> LiveQuery {
        LiveQuery {
            project: None,
            installation: true,
            run: None,
            agent: None,
            session: None,
            kind: None,
            after: Some(cursor_of(None, store_id())),
        }
    }

    /// A reader of the store of a hub that counts its reads, and those made while the lock of the
    /// hub was held.
    struct Watching {
        reader: hive_store::contract::MemoryReader,
        hub: Arc<Mutex<Hub<MemoryStore>>>,
        reads: Arc<AtomicUsize>,
        held: Arc<AtomicUsize>,
    }

    impl Reader for Watching {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &hive_store::contract::Scope,
            after: Option<&Position>,
            limit: std::num::NonZeroUsize,
        ) -> Result<hive_store::contract::Page, hive_store::contract::ReadError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            if matches!(self.hub.try_lock(), Err(TryLockError::WouldBlock)) {
                self.held.fetch_add(1, Ordering::SeqCst);
            }
            self.reader.read(scope, after, limit)
        }

        fn get(&self, id: uuid::Uuid) -> Result<Option<hive_store::contract::Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<hive_store::contract::Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(
            &self,
            id: uuid::Uuid,
        ) -> Result<Option<hive_store::contract::Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: hive_core::id::ProjectId,
            name: &hive_core::name::RunName,
        ) -> Result<Option<hive_core::id::RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// The feed of a stream reads the log on the stream's own reader with no lock of the hub held,
    /// and takes the lock only for the views (the module doc, The reader): a slow read of one
    /// stream holds no request and no other stream behind the lock of the hub.
    #[test]
    fn a_stream_reads_its_log_without_the_lock_of_the_hub() {
        let hubbed = crate::daemon::hub::testing::hub_with(7, |parts, _| Hub::new(parts));
        let hub = Arc::new(Mutex::new(hubbed.hub));
        let (reader, newest) = {
            let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
            hub.grow((1..=3).map(text).collect())
                .unwrap_or_else(|_| panic!("the log of the hub grows"));
            let reader = hub
                .stream_reader()
                .unwrap_or_else(|_| panic!("a reader of its own"));
            (reader, hub.reached())
        };
        let store = reader.store();
        let (reads, held) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let feed = Feeding::new(
            Arc::clone(&hub),
            Watching {
                reader,
                hub: Arc::clone(&hub),
                reads: Arc::clone(&reads),
                held: Arc::clone(&held),
            },
        );
        let query = LiveQuery {
            after: Some(cursor_of(None, store)),
            ..every_event()
        };
        let mut stream = Stream::open(&[], &query, store, newest.as_ref()).expect("a stream");
        let mut items = 0;
        while let Next::Frame(frame) = feed
            .next(&mut stream, newest.as_ref())
            .expect("the log reads")
        {
            if matches!(frame, Frame::Event(_)) {
                items += 1;
            }
        }
        assert_eq!(items, 3, "the stream gives the log");
        assert!(
            reads.load(Ordering::SeqCst) > 0,
            "the stream read its own reader"
        );
        assert_eq!(
            held.load(Ordering::SeqCst),
            0,
            "no read of the log under the lock of the hub"
        );
    }

    /// The frames of the stream come in their order, a comment follows a silence of the stream on
    /// the clock of the runtime, which the test lets run on by itself, a stream that waits wakes as
    /// soon as the log grows, it ends at the stop, and its place comes back when it goes.
    #[test]
    fn a_stream_wakes_when_the_log_grows_and_comments_after_a_silence() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .expect("a runtime");
        runtime.block_on(async {
            let (waited, mut waits) = async_mpsc::unbounded_channel();
            let fed = Arc::new(Fed {
                store: Mutex::new(MemoryStore::new(store_id())),
                waited,
            });
            let first = fed.append(1);
            let growth = Growth::new(Some(first));
            let places = Places::new();
            let stream =
                Stream::open(&[], &every_event(), store_id(), Some(&first)).expect("a stream");
            let mut live = Live::new(
                stream,
                Arc::clone(&fed),
                growth.watch(),
                places.take().expect("a place"),
            );
            assert_eq!(live.next_frame().await, Some(Frame::Retry.text()));
            let backlog = live.next_frame().await.expect("the backlog");
            assert!(backlog.contains("040506070801"), "{backlog}");
            let caught_up = live.next_frame().await.expect("the caught_up");
            assert!(caught_up.contains("event: caught_up"), "{caught_up}");
            assert_eq!(
                live.next_frame().await,
                Some(Frame::Alive.text()),
                "a silence of the stream gives the comment"
            );
            while waits.try_recv().is_ok() {}
            let asked = tokio::spawn(async move {
                let frame = live.next_frame().await;
                (live, frame)
            });
            waits.recv().await.expect("the stream waits");
            fed.append(2);
            growth.grew(fed.append(3));
            let (mut live, frame) = asked.await.expect("the frame");
            let frame = frame.expect("an item");
            assert!(
                frame.contains("040506070802"),
                "the stream that waited wakes with the next item of the log: {frame}"
            );
            let frame = live.next_frame().await.expect("an item");
            assert!(frame.contains("040506070803"), "{frame}");
            growth.ending().end();
            assert_eq!(
                live.next_frame().await,
                None,
                "the stream ends at the stop of the daemon"
            );
            let others: Vec<Place> = (0..STREAMS_MOST).filter_map(|_| places.take()).collect();
            assert_eq!(
                others.len(),
                STREAMS_MOST - 1,
                "the place of a stream is held while it lives"
            );
            drop(others);
            drop(live);
            assert!(
                places.take().is_some(),
                "the place comes back when the stream goes"
            );
        });
    }

    /// Runs `test` on a runtime of one thread whose clock stands still until nothing runs, or until
    /// the test moves it: also while a call runs on a thread that may block, as the runtime leaves its
    /// clock then. A test in which nothing runs any more fails at once, since the clock runs on to the
    /// end of its hour.
    fn paused(test: impl Future<Output = ()>) {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .expect("a runtime");
        runtime.block_on(async {
            tokio::select! {
                () = test => {}
                () = Deadline::after(Duration::from_secs(3600)) => panic!("nothing runs any more"),
            }
        });
    }

    /// The silence after which a stream comments.
    const SILENCE: Duration = Duration::from_millis(ALIVE_AFTER_MS);

    /// The frames of a resource of a test, which does what `does` says at each call.
    struct Told {
        does: Box<dyn FnMut() -> served::Next + Send>,
        changed: watch::Receiver<u64>,
    }

    impl Frames for Told {
        fn next(&mut self) -> served::Next {
            (self.does)()
        }

        fn watch(&self) -> watch::Receiver<u64> {
            self.changed.clone()
        }
    }

    /// The room of a test, the growth whose end is the end of its streams, and the stream in it whose
    /// frames `does` gives, with the sender of its watch.
    fn relayed(
        does: impl FnMut() -> served::Next + Send + 'static,
    ) -> (Room, Growth, Relay, watch::Sender<u64>) {
        let growth = Growth::new(None);
        let room = Room::new(growth.ending(), Diagnostics::new().0);
        let (change, changed) = watch::channel(0);
        let frames = Told {
            does: Box::new(does),
            changed,
        };
        let relay = room.view(Box::new(frames)).expect("a place");
        (room, growth, relay, change)
    }

    fn frame(text: &str) -> served::Next {
        served::Next::Frame(text.to_owned())
    }

    /// Whether two calls run in `room` at once: each says that it began, and waits for the other.
    async fn two_run_at_once(room: &Room) -> bool {
        let (one, other) = (mpsc::channel(), mpsc::channel());
        let meets = |says: mpsc::Sender<()>, hears: mpsc::Receiver<()>| {
            room.call(move || {
                let _ = says.send(());
                hears.recv_timeout(WAIT).is_ok()
            })
        };
        let met = tokio::join!(meets(one.0, other.1), meets(other.0, one.1));
        met == (Some(true), Some(true))
    }

    /// Runs what the runtime has to run and what waits for a thread that may block: a call that
    /// could begin has begun after it.
    async fn settled() {
        for _ in 0..3 {
            tokio::task::yield_now().await;
            let _ = tokio::task::spawn_blocking(|| ()).await;
        }
    }

    /// The stream of a resource gives its frames in their order, a comment after a silence and not
    /// before it, wakes when its watch moves, also where it moved during the call that had nothing to
    /// give, and ends at its own end, where a call panics, where the sender of its watch is gone and
    /// at the stop.
    #[test]
    fn a_stream_of_a_resource_wakes_comments_and_ends() {
        paused(async {
            let (asked, mut asks) = async_mpsc::unbounded_channel();
            let (gives, given) = mpsc::channel::<served::Next>();
            let (_, growth, mut relay, change) = relayed(move || {
                let _ = asked.send(());
                given.try_recv().unwrap_or(served::Next::Wait)
            });
            gives.send(frame("one")).expect("the stream stands");
            gives.send(frame("two")).expect("the stream stands");
            for text in ["one", "two"] {
                assert_eq!(relay.next_frame().await.as_deref(), Some(text));
            }
            {
                let mut early = Deadline::after(SILENCE - Duration::from_millis(1));
                let mut quiet = std::pin::pin!(relay.next_frame());
                tokio::select! {
                    biased;
                    frame = &mut quiet => panic!("the stream gives {frame:?} before the silence ended"),
                    () = &mut early => {}
                }
                assert_eq!(
                    quiet.await,
                    Some(Frame::Alive.text()),
                    "a silence of the stream gives the comment"
                );
            }
            while asks.try_recv().is_ok() {}
            let waits = tokio::spawn(async move {
                let frame = relay.next_frame().await;
                (relay, frame)
            });
            asks.recv()
                .await
                .expect("the stream asks for its next frame");
            settled().await;
            gives.send(frame("three")).expect("the stream stands");
            change.send_replace(1);
            let (mut relay, woken) = waits.await.expect("the frame");
            assert_eq!(
                woken.as_deref(),
                Some("three"),
                "the watch wakes the stream"
            );
            growth.ending().end();
            assert_eq!(relay.next_frame().await, None, "the stop ends the stream");
            assert_eq!(relay.next_frame().await, None, "an ended stream stays so");

            // The watch moves during the call that has nothing to give.
            let moves = Arc::new(Mutex::new(None::<watch::Sender<u64>>));
            let (moving, mut calls) = (Arc::clone(&moves), 0);
            let (_, _growth, mut relay, change) = relayed(move || {
                calls += 1;
                if calls > 1 {
                    return frame("late");
                }
                let change = moving.lock().unwrap_or_else(PoisonError::into_inner);
                change.as_ref().expect("the watch").send_replace(1);
                served::Next::Wait
            });
            *moves.lock().unwrap_or_else(PoisonError::into_inner) = Some(change);
            assert_eq!(
                relay.next_frame().await.as_deref(),
                Some("late"),
                "what came during the call is not left to the next change"
            );

            let (room, _growth, mut relay, _change) = relayed(|| served::Next::End);
            assert_eq!(relay.next_frame().await, None, "its own end");
            assert_eq!(relay.next_frame().await, None, "an ended stream stays so");
            assert!(two_run_at_once(&room).await);
            let (room, _growth, mut relay, _change) = relayed(|| panic!("a call of the test"));
            assert_eq!(relay.next_frame().await, None, "a call that panics");
            assert!(
                two_run_at_once(&room).await,
                "its place among the calls comes back"
            );
            let (_, _growth, mut relay, change) = relayed(|| served::Next::Wait);
            drop(change);
            assert_eq!(
                relay.next_frame().await,
                None,
                "the sender of the watch is gone"
            );
        });
    }

    /// The stop ends a stream that waits for its watch, the usual state of one at a stop, before its
    /// comment is due.
    #[test]
    fn the_stop_ends_a_stream_that_waits_for_its_watch() {
        paused(async {
            let (asked, mut asks) = async_mpsc::unbounded_channel();
            let (_, growth, mut relay, _change) = relayed(move || {
                let _ = asked.send(());
                served::Next::Wait
            });
            let waits = tokio::spawn(async move { relay.next_frame().await });
            asks.recv().await.expect("the stream asks for a frame");
            settled().await;
            assert!(!waits.is_finished(), "it waits for its watch");
            growth.ending().end();
            settled().await;
            assert!(waits.is_finished(), "the stop leaves it to its comment");
            assert_eq!(waits.await.expect("the end"), None);
        });
    }

    /// The silence is that of the client: a watch that moves with nothing to give does not begin it
    /// anew.
    #[test]
    fn a_watch_that_moves_with_nothing_to_give_holds_no_comment_back() {
        paused(async {
            let (asked, mut asks) = async_mpsc::unbounded_channel();
            let (_, _growth, mut relay, change) = relayed(move || {
                let _ = asked.send(());
                served::Next::Wait
            });
            let waits = tokio::spawn(async move { relay.next_frame().await });
            asks.recv().await.expect("the stream asks for a frame");
            settled().await;
            for moved in 1..=3 {
                tokio::time::advance(SILENCE / 4).await;
                change.send_replace(moved);
                asks.recv().await.expect("the stream asks again");
                settled().await;
            }
            assert!(!waits.is_finished(), "a comment before the silence ended");
            tokio::time::advance(SILENCE / 4 + Duration::from_millis(1)).await;
            settled().await;
            assert!(waits.is_finished(), "a silence after the last frame");
            assert_eq!(waits.await.expect("it"), Some(Frame::Alive.text()));
        });
    }

    /// A call for a frame that runs long holds neither the comment back, after which it is asked for
    /// no second time, nor the end at the stop.
    #[test]
    fn a_call_for_a_frame_that_runs_long_holds_no_comment_and_no_stop() {
        paused(async {
            let (began, mut begins) = async_mpsc::unbounded_channel();
            let (release, released) = mpsc::channel::<()>();
            let (_, growth, mut relay, _change) = relayed(move || {
                let _ = began.send(());
                let _ = released.recv_timeout(WAIT);
                frame("slow")
            });
            for _ in 0..2 {
                let waits = tokio::spawn(async move {
                    let frame = relay.next_frame().await;
                    (relay, frame)
                });
                settled().await;
                tokio::time::advance(SILENCE).await;
                let (back, comment) = waits.await.expect("the comment");
                assert_eq!(comment, Some(Frame::Alive.text()), "while the call runs");
                relay = back;
            }
            begins.recv().await.expect("the call runs");
            assert!(begins.try_recv().is_err(), "one call, and no second one");
            release.send(()).expect("the call waits");
            assert_eq!(relay.next_frame().await.as_deref(), Some("slow"));
            let waits = tokio::spawn(async move { relay.next_frame().await });
            begins.recv().await.expect("the next call runs");
            growth.ending().end();
            assert_eq!(
                waits.await.expect("the end"),
                None,
                "the stop ends the stream while the call for its frame runs"
            );
            drop(release);
        });
    }

    /// Two calls run at once in a room and a third waits for its time. One that is dropped while it
    /// waits runs nothing, one that panics gives `None`, and each makes way for the next.
    #[test]
    fn two_calls_run_at_once_and_the_others_wait() {
        paused(async {
            let room = Room::new(Growth::new(None).ending(), Diagnostics::new().0);
            let (began, mut begins) = async_mpsc::unbounded_channel();
            let held = |name: &'static str| {
                let (release, released) = mpsc::channel::<()>();
                let began = began.clone();
                let call = tokio::spawn(room.call(move || {
                    let _ = began.send(name);
                    let _ = released.recv_timeout(WAIT);
                    name
                }));
                (call, release)
            };
            let (one, two) = (held("one"), held("two"));
            // Each runs on a thread of its own, so either may begin before the other.
            let mut first = [begins.recv().await, begins.recv().await];
            first.sort_unstable();
            assert_eq!(first, [Some("one"), Some("two")]);
            let (dropped, three) = (held("dropped"), held("three"));
            settled().await;
            assert!(begins.try_recv().is_err(), "a third call waits");
            dropped.0.abort();
            drop(one.1);
            assert_eq!(one.0.await.expect("the first"), Some("one"));
            assert_eq!(
                begins.recv().await,
                Some("three"),
                "the next runs once one ended, and the dropped one never"
            );
            drop((two.1, three.1));
            assert_eq!(two.0.await.expect("the second"), Some("two"));
            assert_eq!(three.0.await.expect("the third"), Some("three"));
            for _ in 0..ASIDE_MOST {
                assert_eq!(room.call(|| panic!("a call of the test")).await, None::<()>);
            }
            assert!(
                two_run_at_once(&room).await,
                "a call that panicked made way"
            );
        });
    }

    /// The work of a request that waits, in `room`: what became of it, once it did, and what lets it
    /// end where it runs. It counts in `ran` as it begins.
    fn waiting(
        room: &Room,
        ran: &Arc<watch::Sender<usize>>,
    ) -> (JoinHandle<Ran>, mpsc::Sender<()>) {
        let (release, released) = mpsc::channel::<()>();
        let (room, ran) = (room.clone(), Arc::clone(ran));
        let work = Aside::new(move || {
            ran.send_modify(|ran| *ran += 1);
            let _ = released.recv_timeout(WAIT);
            Beside::Whole(hive_api::server::json(200, &"read"))
        });
        (tokio::spawn(async move { room.run(work).await }), release)
    }

    /// A request past those whose work may run or wait is busy at once, and one whose work did not
    /// begin within its wait is busy then. Neither work ever runs. Work that began is not cut off,
    /// and once it ended the next request runs.
    #[test]
    fn work_past_the_bound_and_work_that_waits_too_long_are_busy() {
        paused(async {
            let room = Room::new(Growth::new(None).ending(), Diagnostics::new().0);
            let ran = Arc::new(watch::Sender::new(0));
            let mut run: Vec<_> = (0..ASIDE_MOST).map(|_| waiting(&room, &ran)).collect();
            // Each says so on a thread of its own, which may be late.
            let mut counted = ran.subscribe();
            let began = counted.wait_for(|ran| *ran == ASIDE_MOST).await.is_ok();
            assert!(began, "as much work as may run begins");
            let wait: Vec<_> = (ASIDE_MOST..WORKS_MOST)
                .map(|_| waiting(&room, &ran))
                .collect();
            settled().await;
            let (one_more, _release) = waiting(&room, &ran);
            settled().await;
            assert!(one_more.is_finished(), "one past the bound is told at once");
            let became = one_more.await.expect("the request");
            assert!(matches!(became, Ran::Busy), "one past the bound");
            tokio::time::advance(WORK_WAITS - Duration::from_millis(1)).await;
            settled().await;
            assert!(
                wait.iter().all(|(waits, _)| !waits.is_finished()),
                "a request is busy before its wait ended"
            );
            tokio::time::advance(Duration::from_millis(2)).await;
            for (waits, _release) in wait {
                let became = waits.await.expect("the request");
                assert!(matches!(became, Ran::Busy), "a wait that ended");
            }
            assert!(
                run.iter().all(|(runs, _)| !runs.is_finished()),
                "work that began is not cut off"
            );
            let (first, release) = run.remove(0);
            drop(release);
            assert!(matches!(first.await.expect("the first"), Ran::Gave(_)));
            let (next, release) = waiting(&room, &ran);
            drop(release);
            assert!(matches!(next.await.expect("the next"), Ran::Gave(_)));
            assert_eq!(
                *ran.borrow(),
                ASIDE_MOST + 1,
                "work whose request was busy never runs"
            );
        });
    }

    /// A call that does not come back is said once, by the id of its route, and not before its time:
    /// the work of a request, also where its client went, and the call for a frame. One that comes
    /// back is not said.
    #[test]
    fn a_call_that_does_not_come_back_is_said_once() {
        paused(async {
            let (diagnostics, queue) = Diagnostics::new();
            let room = Room::new(Growth::new(None).ending(), diagnostics);
            let ran = Arc::new(watch::Sender::new(0));
            let (stays, stays_held) = waiting(&room.of("a.page"), &ran);
            let (goes, goes_held) = waiting(&room.of("a.part"), &ran);
            settled().await;
            goes.abort();
            tokio::time::advance(COMES_BACK - Duration::from_millis(1)).await;
            settled().await;
            assert_eq!(queue.taken(), "", "before its time");
            tokio::time::advance(Duration::from_millis(2)).await;
            settled().await;
            let said = queue.taken();
            assert_eq!(said.lines().count(), 2, "{said}");
            for names in [
                "for a.page has not come back for 30 seconds",
                "for a.part has",
            ] {
                assert!(said.contains(names), "{names:?}: {said}");
            }
            tokio::time::advance(COMES_BACK * 3).await;
            settled().await;
            assert_eq!(queue.taken(), "", "it is said once");
            drop((stays_held, goes_held));
            assert!(matches!(stays.await.expect("the page"), Ran::Gave(_)));
            assert!(two_run_at_once(&room).await, "both made way");

            let (release, released) = mpsc::channel::<()>();
            let (_change, changed) = watch::channel(0);
            let mut calls = 0;
            let frames = Told {
                does: Box::new(move || {
                    calls += 1;
                    if calls > 1 {
                        let _ = released.recv_timeout(WAIT);
                    }
                    frame("one")
                }),
                changed,
            };
            let mut relay = room.of("a.live").view(Box::new(frames)).expect("a place");
            assert_eq!(relay.next_frame().await.as_deref(), Some("one"));
            tokio::time::advance(COMES_BACK * 2).await;
            settled().await;
            assert_eq!(queue.taken(), "", "a call that came back");
            let waits = tokio::spawn(async move { relay.next_frame().await });
            settled().await;
            tokio::time::advance(COMES_BACK + Duration::from_millis(1)).await;
            settled().await;
            let said = queue.taken();
            assert_eq!(said.lines().count(), 1, "{said}");
            assert!(said.contains("for a.live has not come back"), "{said}");
            drop(release);
            assert_eq!(waits.await.expect("a frame"), Some(Frame::Alive.text()));
        });
    }

    /// A stream whose call waited past a comment holds no other call back while its connection asks
    /// for nothing, as one whose client takes no bytes: its call runs when its time comes.
    #[test]
    fn the_call_of_a_stream_that_nobody_asks_holds_no_other_back() {
        paused(async {
            let (room, _growth, mut relay, _change) = relayed(|| frame("one"));
            let hold = || {
                let (release, released) = mpsc::channel::<()>();
                let call = room.call(move || {
                    let _ = released.recv_timeout(WAIT);
                });
                (tokio::spawn(call), release)
            };
            let held = [hold(), hold()];
            settled().await;
            let waits = tokio::spawn(async move {
                let frame = relay.next_frame().await;
                (relay, frame)
            });
            settled().await;
            tokio::time::advance(SILENCE).await;
            let (mut relay, comment) = waits.await.expect("the comment");
            assert_eq!(comment, Some(Frame::Alive.text()));
            // Nobody asks the stream for more from here on.
            for (call, release) in held {
                drop(release);
                call.await.expect("the call ends");
            }
            assert!(
                two_run_at_once(&room).await,
                "the call of the stream ran and made way"
            );
            assert_eq!(relay.next_frame().await.as_deref(), Some("one"));
        });
    }

    /// The body of a stream asks for one frame each time that hyper asks it for bytes, and never for
    /// one ahead: a client that takes nothing has the resource read nothing.
    #[test]
    fn a_body_asks_a_resource_for_no_frame_ahead_of_its_client() {
        paused(async {
            let asked = Arc::new(AtomicUsize::new(0));
            let counts = Arc::clone(&asked);
            let (_, _growth, relay, _change) = relayed(move || {
                counts.fetch_add(1, Ordering::SeqCst);
                frame("more")
            });
            let mut body = Body::new(relay);
            for taken in 1..=3 {
                let gave = std::future::poll_fn(|cx| {
                    futures_core::Stream::poll_next(Pin::new(&mut body), cx)
                });
                assert!(matches!(gave.await, Some(Ok(bytes)) if bytes == "more"));
                settled().await;
                assert_eq!(asked.load(Ordering::SeqCst), taken, "the frames asked for");
            }
        });
    }

    /// A daemon of a test that serves on a thread until the sender sends, and the channel on which
    /// the thread says how its serving ended.
    fn serving(
        home: &TestHome,
    ) -> (
        u16,
        String,
        oneshot::Sender<()>,
        mpsc::Receiver<io::Result<()>>,
    ) {
        let (port, token, stop, end, _) = serving_within(home, Bounds::DAEMON);
        (port, token, stop, end)
    }

    /// A daemon of a test that serves within `bounds` as [`serving`] serves, and its hub.
    #[allow(
        clippy::type_complexity,
        reason = "the parts of a daemon of a test, each named where it is taken apart"
    )]
    fn serving_within(
        home: &TestHome,
        bounds: Bounds,
    ) -> (
        u16,
        String,
        oneshot::Sender<()>,
        mpsc::Receiver<io::Result<()>>,
        Arc<Mutex<Hub<SqliteStore>>>,
    ) {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let started = start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let port = started.port;
        let hub = Arc::clone(&started.hub);
        let token = read_api_file(home.folder())
            .expect("the api.json of the test reads")
            .token
            .as_str()
            .to_owned();
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve_within(
                started,
                async move {
                    let _ = stops.await;
                },
                bounds,
            );
            let _ = ended.send(served);
        });
        (port, token, stop, end, hub)
    }

    /// A request of the live stream, and the status of its answer, the connection left open after
    /// its head.
    fn open(port: u16, token: &str) -> (u16, TcpStream) {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream
            .write_all(
                format!(
                    "GET /v1/events/live HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let mut head = Vec::new();
        let mut byte = [0_u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match stream.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                other => panic!(
                    "the head of the stream did not come within {WAIT:?}: {other:?}, {}",
                    String::from_utf8_lossy(&head)
                ),
            }
        }
        let head = String::from_utf8_lossy(&head).into_owned();
        let status = head
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .unwrap_or_else(|| panic!("no status: {head}"));
        (status, stream)
    }

    /// The most requests that the test makes before a place comes back: far past the few that it
    /// takes for the daemon to read the reset of a connection.
    const ASKS_MOST: usize = 10_000;

    #[test]
    fn a_stream_past_the_places_is_answered_busy_and_a_place_comes_back_at_a_reset() {
        let home = TestHome::new("places").expect("a home of the test");
        let (port, token, stop, end) = serving(&home);
        let mut streams: Vec<TcpStream> = (0..STREAMS_MOST)
            .map(|n| {
                let (status, stream) = open(port, &token);
                assert_eq!(status, 200, "the stream {n} is served");
                stream
            })
            .collect();
        let (status, busy) = open(port, &token);
        assert_eq!(status, 503, "the stream past the places is busy");
        drop(busy);
        // The client of one stream goes with a reset: the frames that it did not read are in its
        // buffer when it closes.
        drop(streams.pop());
        let mut asks = 0;
        let back = loop {
            asks += 1;
            let (status, stream) = open(port, &token);
            if status == 200 {
                break stream;
            }
            assert_eq!(status, 503, "a stream is served or busy");
            assert!(
                asks < ASKS_MOST,
                "no place came back after {ASKS_MOST} requests, though a client went"
            );
        };
        streams.push(back);
        drop(streams);
        let _ = stop.send(());
        end.recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }

    /// The cut-off of the daemon in the test of a client that takes nothing: that of the test of
    /// the kit on the mock.
    const CUT_OFF: Duration = Duration::from_millis(1000);

    /// The bounds of the kit's case, which no read of a daemon that answers reaches: those of a test
    /// that hangs. The case does not pause for them, since [`Grown`] says when the cut-off came.
    const CASE: CaseBounds = CaseBounds {
        read_ms: WAIT.as_millis() as u64,
        case_ms: 120_000,
    };

    /// The bound of the wait of a release of [`Grown`] for its streams: far past the cut-off of a
    /// stream whose client takes nothing.
    const SETTLE: Duration = WAIT;

    impl Waits {
        /// Waits until every open stream waits at `newest`, or has ended, within `bound` by the
        /// real clock, which the kit's deadline reads: the waits of a stream are a condition that
        /// it signals.
        fn settle(&self, newest: Option<Position>, bound: Duration) {
            self.until(|at| *at == At::Waits(newest), bound);
        }

        /// Waits until every open stream has ended, within `bound` as [`Waits::settle`] does, and
        /// says whether they have.
        fn ended(&self, bound: Duration) -> bool {
            self.until(|_| false, bound)
        }

        /// Waits until every open stream stands as `stands` asks, or has ended, within `bound`, and
        /// says whether it is so.
        fn until(&self, stands: impl Fn(&At) -> bool, bound: Duration) -> bool {
            let deadline = hive_testkit::runner::process::Deadline::after(bound);
            let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
            while !streams.at.values().all(&stands) && !deadline.passed() {
                streams = self
                    .changed
                    .wait_timeout(streams, deadline.left())
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
            streams.at.values().all(stands)
        }
    }

    /// A daemon of a test as a server whose log the test grows by hand: each release appends the
    /// next texts of a golden log on the writer of its store, as the ingest appends a batch, and
    /// wakes the streams. A release returns once every open stream waits at the newest position,
    /// or has ended, as the kit's `Grows::release_to` says, or after [`SETTLE`]. It says
    /// when the cut-off ended every stream ([`Grows::cut_off`]), so that the case reads again then,
    /// however late the cut-off comes on a busy machine. It stops when it is dropped, and its home
    /// goes after it.
    struct Grown {
        address: SocketAddr,
        token: String,
        hub: Arc<Mutex<Hub<SqliteStore>>>,
        texts: Vec<String>,
        released: Mutex<u32>,
        stop: Option<oneshot::Sender<()>>,
        end: Mutex<mpsc::Receiver<io::Result<()>>>,
        home: TestHome,
    }

    impl Grown {
        /// A daemon that serves within `bounds` in a home of its own, with the texts of `log` to
        /// release.
        fn start(log: &GoldenLog, bounds: Bounds) -> Self {
            let home = TestHome::new("grown").expect("a home of the test");
            let (port, token, stop, end, hub) = serving_within(&home, bounds);
            Self {
                address: SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
                token,
                hub,
                texts: log.texts.clone(),
                released: Mutex::new(0),
                stop: Some(stop),
                end: Mutex::new(end),
                home,
            }
        }
    }

    impl Drop for Grown {
        fn drop(&mut self) {
            if let Some(stop) = self.stop.take() {
                let _ = stop.send(());
            }
            let _ = self
                .end
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(WAIT);
        }
    }

    impl Server for Grown {
        fn address(&self) -> SocketAddr {
            self.address
        }

        fn token(&self) -> String {
            self.token.clone()
        }

        fn home(&self) -> &Path {
            self.home.folder()
        }
    }

    impl Grows for Grown {
        fn released(&self) -> u32 {
            *self.released.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn release_to(&self, count: u32) {
            let mut released = self.released.lock().unwrap_or_else(PoisonError::into_inner);
            let to = count.min(u32::try_from(self.texts.len()).unwrap_or(u32::MAX));
            if to <= *released {
                return;
            }
            let texts = self.texts[*released as usize..to as usize].to_vec();
            let (waits, newest) = {
                let mut hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
                hub.grow(texts).unwrap_or_else(|why| {
                    panic!("the daemon of the test takes the texts: {why:?}")
                });
                hub.stream_waits()
            };
            *released = to;
            // Outside the lock of the hub, by which the streams judge what they read.
            waits.settle(newest, SETTLE);
        }

        fn cut_off(&self) -> bool {
            let (waits, _) = {
                let hub = self.hub.lock().unwrap_or_else(PoisonError::into_inner);
                hub.stream_waits()
            };
            waits.ended(SETTLE)
        }
    }

    /// The case of the kit over the daemon: a client that takes no frame while the log grows past
    /// what the buffers between the two hold is cut off once a write of the daemon waited its
    /// cut-off (`Bounds::write`, `Paced` in `listen.rs`), and a stream from the last cursor that
    /// it took gives what a list after that cursor gives.
    #[test]
    fn a_client_that_takes_nothing_is_cut_off_and_its_cursor_holds() {
        let logs = TestHome::new("cut-off-log").expect("a home for the log");
        let log = write_log(&logs.folder().join("log"), BULK)
            .unwrap_or_else(|why| panic!("the log of the live phase is written: {why}"));
        let daemon = Grown::start(
            &log,
            Bounds {
                write: CUT_OFF,
                ..Bounds::DAEMON
            },
        );
        let failures = slow_client_cut_off(&daemon, CASE);
        assert!(
            failures.is_empty(),
            "the case slow_client_cut_off of the kit fails on the daemon:\n{}",
            failures.join("\n")
        );
        assert!(
            daemon.released() as usize > log.texts.len() - BULK as usize,
            "the case released events of the bulk"
        );
    }
}
