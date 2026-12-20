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

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Bytes;
use axum::http::StatusCode;
use axum::response::Response;
use hive_api::contract::door::headers;
use hive_api::contract::live::{ALIVE_AFTER_MS, CONTENT_TYPE, Frame, STREAMS_MOST};
use hive_api::server::stream::{Next, Stream};
use hive_store::contract::{MemoryStore, Position, Reader, Store, StoreError};
use hive_store::sqlite::SqliteStore;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};

use super::hub::Hub;
use super::sources::Deadline;

/// The places of the streams of a daemon.
#[derive(Clone, Debug)]
pub struct Places {
    places: Arc<Semaphore>,
}

/// One place, held by the body of one stream.
#[derive(Debug)]
pub struct Place(#[allow(dead_code, reason = "held for its drop")] OwnedSemaphorePermit);

impl Places {
    /// The places of a daemon: [`STREAMS_MOST`].
    pub fn new() -> Self {
        Self {
            places: Arc::new(Semaphore::new(STREAMS_MOST)),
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
        stream.next_lent(
            &self.reader,
            &|judge| {
                hub.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .with_views(|views| judge(views));
            },
            newest,
        )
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

/// The future of the next frame of a stream, which gives the stream back with it.
type Pending<F> = Pin<Box<dyn Future<Output = (Box<Live<F>>, Option<String>)> + Send>>;

/// The body of a stream: the frames of [`Live::next_frame`], each asked for when hyper asks for
/// the next bytes. The place of the stream goes back when the body is dropped.
pub struct Body<F> {
    state: State<F>,
}

enum State<F> {
    Ready(Box<Live<F>>),
    Asked(Pending<F>),
    Ended,
}

impl<F: Feed> Body<F> {
    /// The body of `live`.
    pub fn new(live: Live<F>) -> Self {
        Self {
            state: State::Ready(Box::new(live)),
        }
    }
}

impl<F: Feed> futures_core::Stream for Body<F> {
    type Item = Result<Bytes, Infallible>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let body = self.get_mut();
        loop {
            match std::mem::replace(&mut body.state, State::Ended) {
                State::Ready(mut live) => {
                    body.state = State::Asked(Box::pin(async move {
                        let frame = live.next_frame().await;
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
pub fn response<F: Feed>(live: Live<F>) -> Response {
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
    /// the kit on the mock, so that the bounds of the kit's case hold for it.
    const CUT_OFF: Duration = Duration::from_millis(1000);

    /// The bounds of the kit's case: a read waits for the cut-off and half as much again.
    const CASE: CaseBounds = CaseBounds {
        read_ms: 1500,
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
            let deadline = hive_testkit::runner::process::Deadline::after(bound);
            let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
            while !streams.at.values().all(|at| *at == At::Waits(newest)) && !deadline.passed() {
                streams = self
                    .changed
                    .wait_timeout(streams, deadline.left())
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
            }
        }
    }

    /// A daemon of a test as a server whose log the test grows by hand: each release appends the
    /// next texts of a golden log on the writer of its store, as the ingest appends a batch, and
    /// wakes the streams. A release returns once every open stream waits at the newest position,
    /// or has ended, as the kit's `Grows::release_to` says, or after [`SETTLE`]. A stream waits
    /// there once it gave its connection every frame of the release, and a write of the connection
    /// that waits for its client began to wait before then, so the cut-off ends it within the pause
    /// of the case after its last release, the cut-off and half as much again. A release that
    /// returned at once raced that pause: on a busy machine the stream still read the log when the
    /// pause began, its write began to wait late in it, and the client read again before the
    /// cut-off. It stops when it is dropped, and its home goes after it.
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
