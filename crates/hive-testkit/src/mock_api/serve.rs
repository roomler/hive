//! The mock server: the routes of the contract answered from a golden log, on `127.0.0.1`, with a
//! thread for each connection.
//!
//! It answers only through the contract. The route comes from what passed the door
//! ([`admit`], then [`Passed::reach`](hive_api::contract::door::Passed::reach)), every item of the
//! log from [`EventItem::of`] and every `left` from [`EventItem::left`], every frame from
//! [`Frame::text`], every cursor from [`Cursor::of`], the start of a stream from [`start_after`],
//! what a read admits, now and at each earlier text of an id, from [`Narrowing`], the headers of
//! every answer from [`headers`], the proof of every answer to a request with a nonce from
//! [`proof_header`], under a proof key of its own beside its token ([`Options::proof`]), and every sum of
//! cost from [`cost::table`].
//!
//! Its clock is the log's: the answers made from a checkpoint carry the time of the checkpoint, and
//! one-time codes are made and redeemed at it. The times of the stream are waits on a socket or on
//! a condition, of the lengths that [`Options`] names, and nothing in the mock reads a clock.
//!
//! # What a client can hold
//!
//! Both bounds below are the mock's own: the contract leaves to each server how long it reads one
//! request and how many connections it holds (the module doc of `door.rs`, "The request as a
//! whole"), and no case of the check that both servers run holds either.
//!
//! It holds at most [`CONNECTIONS_MOST`] connections, and closes one more unanswered. A thread of
//! its own, the reaper, wakes every quarter of [`Options::request`] on a condition with that
//! timeout and counts a tick on every connection that is not a stream, from the moment the mock
//! took it and anew from each answer after which it kept it; at the fifth tick it shuts the
//! connection down, both sides, five quarters of [`REQUEST_MOST_MS`] after the mock took the
//! connection or last answered on it at the latest, 37.5 seconds. So a connection that the mock
//! keeps waits that long for its next request at the most, and less where the timeout of its read,
//! [`Options::cut_off`], is shorter. What follows was measured on Linux and on Windows, and
//! not on macOS. A client that sends nothing more reads the shutdown as a close on both. A client
//! that sends a byte after it still reads the close on Linux. On Windows it reads the close where
//! a read of the mock was under way on the connection, and an error, the connection aborted,
//! where none was. What the shutdown does to the thread of the connection differs as well. On
//! Linux it ends a read under way at once, so a thread that reads is held no longer than its
//! client. On Windows no shutdown ends a read under way: that read ends when the client ends the
//! connection in its turn or at its own timeout, [`Options::cut_off`] at the most, and every read
//! after it at once, so the thread is held that much longer there at the most. What a shutdown
//! does to a write under way was measured on neither, and a write ends at its own timeout, which
//! is [`Options::cut_off`] as well. A stream holds its thread while its client takes its frames,
//! and is cut off when a frame waits [`CUT_OFF_MS`] to be taken; at most [`STREAMS_MOST`] are
//! served at once.
//!
//! A thread of each stream reads its connection, and the mock ends the stream, and gives its
//! place back, as soon as that read ends: at the client's close, at its reset, and at the first
//! byte that the client sends. A client sends nothing on a stream, and the mock ends one whose
//! client sends bytes all the same, as a server may. It counts the streams whose client ended them
//! by a close and not by a reset ([`MockApi::closed_streams`]): a close in the usual way leaves a
//! port of the client's machine waiting, and one run of the check makes none. The count is of the
//! least. A reset is never counted, and a close may go uncounted where the server wrote to the
//! stream after it, since the answer to that write is a reset ([`closed_by_its_client`]).
//!
//! # The connections
//!
//! The mock keeps a connection for the next request where the request lets it, as HTTP/1.1 does
//! (RFC 9112, 9.3): a request of HTTP/1.1 that does not say `Connection: close`
//! ([`http::Head::keeps`]). It closes the connection after every other answer, and every such
//! answer says `Connection: close` ([`http::Then`]): the answer to a request that says it, or of
//! HTTP/1.0, an answer given before the end of its request, which is followed by a close in stages,
//! the answer to a head that does not read, and a `503 busy` of the stream. A stream ends its
//! connection. So the check of a server (`check.rs`) asks its thousands of requests over a few
//! connections, and a client that asks once and says `Connection: close` is answered and closed as
//! before, the place that a closed connection keeps for minutes (`TIME_WAIT`) lying on the port of
//! the mock and not on an ephemeral port of its client.
//!
//! Each connection sends without delay (`TCP_NODELAY`): on a kept connection a part of an answer
//! that follows one that the client has not yet acknowledged would wait on that acknowledgement,
//! which a client may hold back for up to 200 ms on Windows.
//!
//! # It waits for nothing without a bound
//!
//! Its drop wakes its accept with a connection of its own, which can fail on a machine with no
//! ephemeral port left: it waits at most five quarters of [`Options::request`] for the accept and
//! the connections to end, and then leaves the accept to end at its next connection.
//! [`MockApi::settle`] waits at most five quarters of [`Options::cut_off`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration as Wait;

use serde::Serialize;
use serde_json::value::RawValue;

use hive_api::contract::account_order::{OrderBody, SkipBody};
use hive_api::contract::budgets::BudgetBody;
use hive_api::contract::command::{self, COMMAND, command_id};
use hive_api::contract::cost::{self, CostBy, CostKey, CostTable};
use hive_api::contract::cursor::{AnyUuid, Cursor};
use hive_api::contract::door::{
    API_FILE, ApiFile, Asked, Door, OpenRequest, Passed, Reached, Token, admit, headers, no_body,
    read_body, refusal,
};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::findings::FindingView;
use hive_api::contract::inbox::{ConfirmRulesRequest, InboxItemView, RuleView};
use hive_api::contract::launch;
use hive_api::contract::live::{
    ALIVE_AFTER_MS, CONTENT_TYPE, CUT_OFF_MS, CaughtUp, EventItem, EventPage, Frame, Narrowing,
    Reset, ResetReason, STREAMS_MOST, start_after,
};
use hive_api::contract::proof::{ProofKey, proof_header};
use hive_api::contract::query::{
    self, AgentsQuery, CostQuery, EventsQuery, FindingsQuery, FromPairs, InboxQuery, LiveQuery,
    MarkedQuery, NoQuery, Paging, PlacementsQuery, ProjectSet, ProjectsQuery, RouterSessionsQuery,
    RunsQuery, SessionsQuery, TasksQuery, TitlesQuery, TranscriptLiveQuery, TranscriptQuery,
};
use hive_api::contract::resource::Resource;
use hive_api::contract::router::{RouterDecision, RouterSessionView, WorkerDecision};
use hive_api::contract::routes::{Method, Route, path_value, route};
use hive_api::contract::tasks::TaskView;
use hive_api::contract::transcripts::VIEWERS_MOST;
use hive_api::contract::views::{
    ActorView, AgentView, ApiVersion, Installation, One, Page, PlacementView, RunTree, SessionView,
    Uses,
};
use hive_api::contract::{MAJOR, REVISION};
use hive_core::actor::Actor;
use hive_core::event::{Data, EventId, ReadEvent, Stated, task};
use hive_core::id::{AgentId, NodeId, ProjectId, RunId, SessionId};
use hive_core::needs::NeedsYouId;
use hive_core::placement::PlacementFields;
use hive_core::spine::Project;
use hive_core::task::{ChecklistItem, ChecklistItemSpec, Task, TaskFields, TaskId, TaskStatus};

use super::golden::{Checkpoint, GoldenLog, LogError};

pub(super) mod account_order;
mod budgets;
pub(crate) mod empty;
pub mod inbox;
mod ticks;
mod transcripts;
use super::http::{self, Body, Framing, JSON, Then, Unread};
use transcripts::{Talk, Viewer, Whose};

/// The most connections that the mock holds at once, its streams among them. It closes one more
/// unanswered, at once. A number of the mock's own: the contract binds no server to it.
pub const CONNECTIONS_MOST: usize = 64;

/// How long the mock takes at most to read one request and answer it, in milliseconds, from the
/// moment it takes the connection, unless a test shortens it ([`Options::request`]). Its reaper
/// shuts a connection that is still read or answered then down at the latest five quarters of it
/// after it took the connection, 37.5 seconds. A stream is held to [`CUT_OFF_MS`] once its head is
/// written. A number of the mock's own: the contract binds no server to it.
pub const REQUEST_MOST_MS: u64 = 30_000;

// The mock holds every stream that it serves within its connections.
const _: () = assert!(
    STREAMS_MOST + VIEWERS_MOST < CONNECTIONS_MOST,
    "the streams fit within the connections"
);

/// How the mock server starts. It prints no secret: its `Debug` shows `token: (..)` and
/// `proof: (..)`.
#[derive(Clone)]
pub struct Options {
    /// The folder of the golden log that it answers from.
    pub log: PathBuf,
    /// The home that it writes [`API_FILE`] into when it starts, and removes it from when it stops.
    pub home: PathBuf,
    /// The 32 bytes of its token, which the caller draws, as with [`draw`].
    pub token: [u8; 32],
    /// The 32 bytes of its proof key, which it writes beside its token into [`API_FILE`] and proves
    /// its answers with: drawn by [`Options::new`] with [`draw`], unless a test sets it.
    pub proof: [u8; 32],
    /// Whether it starts with nothing of the log released, until [`MockApi::release`]. Without it,
    /// the whole log is released from the start.
    pub hold: bool,
    /// The origins of development that its door admits, such as `http://localhost:5173`.
    pub origins: Vec<String>,
    /// The longest silence of a stream, after which a comment follows: [`ALIVE_AFTER_MS`] unless a
    /// test shortens it.
    pub alive: Wait,
    /// How long it waits for a client to take a frame before it cuts the client off, and for a
    /// request to come: [`CUT_OFF_MS`] unless a test shortens it.
    pub cut_off: Wait,
    /// How long a connection may take to send its request and take its answer before it is shut
    /// down, a stream once its head is written apart: [`REQUEST_MOST_MS`] unless a test shortens
    /// it. The reaper shuts it down between this and five quarters of it.
    pub request: Wait,
    /// Whether it sends every answer and every stream in chunks, `Transfer-Encoding: chunked`, and
    /// not with a `Content-Length`: a test of the check sets it, since a server may frame either
    /// way.
    pub chunked: bool,
    /// How it writes what the contract leaves to each server: a test of the check sets it, so that
    /// the check is seen to read every right server.
    pub wire: Wire,
    /// The resources that it does not serve, as a server that is not built that far: it leaves
    /// them out of `serves` of `GET /v1/installation` and answers each of their routes
    /// `501 not_built` after the door, before its query and its body. None, unless a test of the
    /// check names some. Of the resources of a later phase whose routes are built, it serves those
    /// of [`LATER`], the inbox, and never `secrets`: a server built that far.
    pub without: Vec<Resource>,
    /// Whether it takes the command that sets a budget ([`budgets`]). It does not from the start, and
    /// then answers the route of `budgets` `501 not_built`, as those of `secrets`.
    pub budgets: bool,
    /// Whether it takes the two commands on the order of the person's accounts, and says of each account
    /// how the order uses it ([`account_order`]). It does not from the start: it then answers the routes
    /// of `account-order` `501 not_built`, and its list leaves both fields out.
    pub account_order: bool,
    /// How many lines the transcript of each session holds, where the mock serves the
    /// conversations of its sessions ([`transcripts`]). None from the start, and it then answers the
    /// routes of `transcripts` `501 not_built`, as those of `secrets`: no golden log holds a
    /// conversation, so the check that both servers run holds the answers of neither, and the mock
    /// makes its own for a surface that is built against it.
    pub transcripts: Option<u32>,
    /// Whether the inbox holds six items more, each answered and with its answer under way to its
    /// session: one for each value of `went` that keeps an answered item in the list
    /// ([`inbox`]). Not from the start: no golden log says what became of an answer, so the check
    /// that both servers run holds none, and the mock makes its own for a surface that is built
    /// against it.
    pub answers: bool,
}

/// The resources of a later phase that the mock serves, as a server whose switch of phase 2 is on
/// and that is built as far as the inbox and not the vault: the inbox, whose commands it answers
/// from its log ([`inbox`]). The vault (`secrets`) it serves not, and answers its routes
/// `501 not_built`. The conversations (`transcripts`), the budgets and the order of the accounts it serves
/// only where it is started with them ([`Options::transcripts`], [`Options::budgets`],
/// [`Options::account_order`]).
pub const LATER: &[Resource] = &[Resource::Inbox];

/// How the mock writes what the contract leaves to each server. Each way is right, and a client
/// reads all of them alike.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wire {
    /// The end of each line of a frame of the stream: `"\n"`, `"\r\n"` or `"\r"`.
    pub line_end: &'static str,
    /// Whether every `Content-Type` carries the parameter `; charset=utf-8`.
    pub charset: bool,
    /// The most bytes of one chunk, where it sends in chunks ([`Options::chunked`]): one byte, or
    /// as many as it writes at once.
    pub chunk_most: usize,
}

impl Default for Wire {
    /// Lines that end with a line feed, no parameter of a media type, and a chunk for each write.
    fn default() -> Self {
        Self {
            line_end: "\n",
            charset: false,
            chunk_most: usize::MAX,
        }
    }
}

impl Options {
    /// The options of a server on the log `log` with the home `home` and the token of `token`, the
    /// whole log released, no origin of development, and the times of the contract.
    pub fn new(log: PathBuf, home: PathBuf, token: [u8; 32]) -> Self {
        Self {
            log,
            home,
            token,
            proof: draw(),
            hold: false,
            origins: Vec::new(),
            alive: Wait::from_millis(ALIVE_AFTER_MS),
            cut_off: Wait::from_millis(CUT_OFF_MS),
            request: Wait::from_millis(REQUEST_MOST_MS),
            chunked: false,
            wire: Wire::default(),
            without: Vec::new(),
            transcripts: None,
            budgets: false,
            account_order: false,
            answers: false,
        }
    }
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Options")
            .field("log", &self.log)
            .field("home", &self.home)
            .field("token", &format_args!("(..)"))
            .field("proof", &format_args!("(..)"))
            .field("hold", &self.hold)
            .field("origins", &self.origins)
            .field("alive", &self.alive)
            .field("cut_off", &self.cut_off)
            .field("request", &self.request)
            .field("chunked", &self.chunked)
            .field("wire", &self.wire)
            .field("without", &self.without)
            .field("transcripts", &self.transcripts)
            .field("budgets", &self.budgets)
            .field("account_order", &self.account_order)
            .field("answers", &self.answers)
            .finish()
    }
}

/// Thirty-two bytes drawn from the randomness that std seeds its hash maps with: keys that the
/// system draws once per thread, each new one moved on by one, put through SipHash with a count
/// that never repeats. Enough for the token and the codes of a test server, and no more.
pub fn draw() -> [u8; 32] {
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    let mut bytes = [0; 32];
    for chunk in bytes.chunks_mut(8) {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u64(DRAWN.fetch_add(1, Ordering::Relaxed));
        chunk.copy_from_slice(&hasher.finish().to_le_bytes());
    }
    bytes
}

/// Why the mock server did not start: the next step is in its words.
#[derive(Debug)]
pub enum StartError {
    /// The golden log does not read.
    Log(LogError),
    /// The socket or the file [`API_FILE`] failed.
    Io(&'static str, io::Error),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Log(error) => write!(f, "the golden log does not read: {error}"),
            Self::Io(what, error) => write!(f, "{what} failed: {error}"),
        }
    }
}

impl std::error::Error for StartError {}

/// The address the mock server binds: the loopback address of IPv4, as the contract says, with a
/// port that the system chooses.
const BIND: (Ipv4Addr, u16) = (Ipv4Addr::LOCALHOST, 0);

/// A running mock server. Dropping it stops the server: it takes no new connection, shuts every
/// stream and connection down, waits within a bound for their threads, and removes [`API_FILE`]
/// from the home. A thread whose read the shutdown does not end, as on Windows (the module doc,
/// What a client can hold), ends after the drop: the thread of a request when its client ends the
/// connection or its read runs out, and the watch of a stream, which reads with no timeout, when
/// its client ends the connection or sends a byte.
pub struct MockApi {
    address: SocketAddr,
    token: Token,
    proof: ProofKey,
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
    reaper: Option<JoinHandle<()>>,
    api_file: PathBuf,
    /// Whether the connection that wakes the accept at the drop fails, as a test sets it.
    #[cfg(test)]
    wake_fails: bool,
}

impl fmt::Debug for MockApi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MockApi")
            .field("address", &self.address)
            .field("api_file", &self.api_file)
            .finish_non_exhaustive()
    }
}

impl MockApi {
    /// Reads the golden log, binds `127.0.0.1` on a port that the system chooses, writes
    /// [`API_FILE`] into the home, and serves.
    pub fn start(options: Options) -> Result<Self, StartError> {
        let log = GoldenLog::read(&options.log).map_err(StartError::Log)?;
        let listener = TcpListener::bind(BIND).map_err(|e| StartError::Io("binding", e))?;
        let address = listener
            .local_addr()
            .map_err(|e| StartError::Io("reading the address", e))?;
        let token = Token::from_bytes(options.token);
        let proof = ProofKey::from_bytes(options.proof);
        let shared = Arc::new(Shared::new(log, &options, address.port(), token.clone()));
        let api_file = options.home.join(API_FILE);
        write_api_file(&api_file, address.port(), &token, &proof)
            .map_err(|e| StartError::Io("writing api.json", e))?;
        let accepting = Arc::clone(&shared);
        let accept = std::thread::Builder::new()
            .name("mock-api-accept".to_owned())
            .spawn(move || accepting.accept(listener))
            .map_err(|e| StartError::Io("starting the thread", e))?;
        let reaping = Arc::clone(&shared);
        let reaper = std::thread::Builder::new()
            .name("mock-api-reaper".to_owned())
            .spawn(move || reaping.reap())
            .map_err(|e| StartError::Io("starting the thread", e));
        let mut api = Self {
            address,
            token,
            proof,
            shared,
            accept: Some(accept),
            reaper: None,
            api_file,
            #[cfg(test)]
            wake_fails: false,
        };
        api.reaper = Some(reaper?);
        Ok(api)
    }

    /// The address it listens on, `127.0.0.1:<port>`.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// The token of [`API_FILE`], for the header `Authorization: Bearer <token>`. It prints as
    /// `Token(..)`.
    pub fn token(&self) -> &Token {
        &self.token
    }

    /// The proof key of [`API_FILE`], with which it proves its answers. It prints as `ProofKey(..)`.
    pub fn proof(&self) -> &ProofKey {
        &self.proof
    }

    /// The file [`API_FILE`] in the home, which lies there while the server runs.
    pub fn api_file(&self) -> &PathBuf {
        &self.api_file
    }

    /// Refuses the next `times` requests of the route `id` with `503 busy`, as a server does that still
    /// starts, or that does not know yet every session that runs. It does nothing of what they ask and
    /// keeps no command of them, so the same command is taken when it is sent again. `false` where no
    /// route has the id.
    pub fn busy_on(&self, id: &str, times: u32) -> bool {
        let Some(route) = route(id) else {
            return false;
        };
        self.shared.lock().busy_on.insert(route.id, times);
        true
    }

    /// Releases the log up to its `n`th event, or up to its end where it is shorter. A release
    /// never takes back what was released: a smaller `n` changes nothing. Every stream wakes and
    /// gives what came.
    pub fn release(&self, n: u32) {
        let mut state = self.shared.lock();
        state.released = state.released.max(n.min(self.shared.log.len()));
        drop(state);
        self.shared.changed.notify_all();
    }

    /// How many events of the log are released.
    pub fn released(&self) -> u32 {
        self.shared.lock().released
    }

    /// Waits until every open stream has given what was released: it has read the log up to
    /// [`MockApi::released`], and written to its client the frames of every release after it
    /// opened. So a test that releases one event at a time and settles after each sees every
    /// stream take each release on its own, and never two in one read. A stream whose client takes
    /// no frame is cut off after [`Options::cut_off`] and counts no more; the wait ends then, and
    /// after five quarters of [`Options::cut_off`] whatever the streams did.
    pub fn settle(&self) {
        let tick = self.shared.cut_off / TICKS;
        let mut state = self.shared.lock();
        for _ in 0..=TICKS {
            state = self
                .shared
                .changed
                .wait_timeout_while(state, tick, |state| {
                    !state.stopping && state.given.values().any(|given| *given < state.released)
                })
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
            if state.stopping || state.given.values().all(|given| *given >= state.released) {
                return;
            }
        }
    }
}

impl Drop for MockApi {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.stopping = true;
        for held in &state.connections {
            let _ = held.stream.shutdown(Shutdown::Both);
        }
        drop(state);
        self.shared.changed.notify_all();
        // The accept wakes on a connection of its own, made to the address that it is bound to,
        // so that a server bound to another address than the contract's still stops and its test
        // fails with a message rather than hanging. That connection can fail, as every connection
        // of a machine does while it has no ephemeral port left: then nothing wakes the accept,
        // and the drop leaves it to end at its next connection and says so, rather than wait for
        // a thread that it could not wake. It waits at most `TICKS + 1` ticks of the reaper for
        // the accept and the connections to end.
        let woken = self.wake();
        if let Err(why) = &woken {
            eprintln!(
                "the mock server on {} leaves its accept running: the connection that wakes it failed ({why}), so the accept ends at its next connection",
                self.address
            );
        }
        let tick = self.shared.request / TICKS;
        let mut state = self.shared.lock();
        for _ in 0..=TICKS {
            let waits = |state: &mut State| {
                (woken.is_ok() && state.accepting) || !state.connections.is_empty()
            };
            state = self
                .shared
                .changed
                .wait_timeout_while(state, tick, waits)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
            if !waits(&mut state) {
                break;
            }
        }
        let accepted = !state.accepting;
        drop(state);
        if let Some(accept) = self.accept.take()
            && accepted
        {
            let _ = accept.join();
        }
        if let Some(reaper) = self.reaper.take() {
            let _ = reaper.join();
        }
        let _ = std::fs::remove_file(&self.api_file);
    }
}

impl MockApi {
    /// Every connection that the server took since it started, a connection beyond
    /// [`CONNECTIONS_MOST`] that it closed unanswered among them, and not the one of its own that
    /// wakes its accept at the drop.
    pub fn accepted(&self) -> u64 {
        self.shared.lock().accepted
    }

    /// The streams whose client ended them by a close of the connection and not by a reset, since
    /// the server started, at the least. A close in the usual way leaves a port of the client's
    /// machine waiting for minutes, and the client of the check ends every stream with a reset, so
    /// one run of the check against the mock makes none. A reset is never counted. A close may go
    /// uncounted where the server wrote to the stream after it: a stream that is closed at its
    /// head, before its first frames are written, may be one. A stream whose end is under way may
    /// not be counted yet: [`MockApi::drain`] waits for it.
    pub fn closed_streams(&self) -> u64 {
        self.shared.lock().closed_streams
    }

    /// Waits until the server serves no stream, at most five quarters of [`Options::cut_off`], and
    /// says whether it serves none.
    pub fn drain(&self) -> bool {
        let tick = self.shared.cut_off / TICKS;
        let mut state = self.shared.lock();
        for _ in 0..=TICKS {
            state = self
                .shared
                .changed
                .wait_timeout_while(state, tick, |state| state.streams + state.viewers > 0)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
            if state.streams + state.viewers == 0 {
                return true;
            }
        }
        false
    }

    /// Sets when the server notices that the client of a stream is gone, for a test of a server
    /// that takes a moment, or for ever.
    #[cfg(test)]
    pub(crate) fn notice(&self, notice: Notice) {
        self.shared.lock().notice = notice;
    }

    /// The streams that the server serves now.
    #[cfg(test)]
    pub(crate) fn streams(&self) -> usize {
        self.shared.lock().streams
    }

    /// Connects to the address that the server is bound to, to wake its accept, and says whether
    /// that connection was made.
    fn wake(&self) -> io::Result<()> {
        #[cfg(test)]
        if self.wake_fails {
            return Err(io::Error::new(
                io::ErrorKind::AddrInUse,
                "the test makes the wake fail",
            ));
        }
        TcpStream::connect(waker(self.address)).map(drop)
    }
}

/// The address that a connection of the server's own goes to, to wake its accept: the address
/// that it is bound to, or the loopback address of its family where that is unspecified, which no
/// connection can go to.
fn waker(bound: SocketAddr) -> SocketAddr {
    let ip = match bound.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, bound.port())
}

/// Writes [`API_FILE`], readable by its owner only where the system has such modes.
fn write_api_file(
    file: &std::path::Path,
    port: u16,
    token: &Token,
    proof: &ProofKey,
) -> io::Result<()> {
    if let Some(home) = file.parent() {
        std::fs::create_dir_all(home)?;
    }
    let text = serde_json::to_string(&ApiFile {
        api: MAJOR,
        port,
        token: token.clone(),
        proof: proof.clone(),
    })?;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(file)?.write_all(text.as_bytes())
}

/// What the threads of a server share.
struct Shared {
    log: GoldenLog,
    /// What each line of the log states, by its position less one.
    stated: Vec<Stated>,
    /// The positions of the lines that a store takes under each id, ascending, built once from
    /// [`Shared::stated`] and [`Shared::taken`], so that a read finds the texts of an id by a
    /// lookup ([`Shared::read`]). The key is the UUID that a line states: two are equal exactly
    /// where they are written alike.
    positions: BTreeMap<AnyUuid, Vec<u32>>,
    /// Whether a store takes the line at each position, by its position less one
    /// ([`taken`](super::golden::taken)). A line that a store keeps out is no change, and no read
    /// gives it.
    taken: Vec<bool>,
    /// The name of the store in a cursor, which tells this log apart from another.
    store: String,
    door: Mutex<Door>,
    /// The proof key of [`API_FILE`].
    proof: ProofKey,
    state: Mutex<State>,
    /// Signalled at each change of the state that a party may wait for, as a release of the log,
    /// the stop of the server, the end of a connection or of a stream, a refusal as busy, and a
    /// stream that notes what it has given. A signal ends the silence of a stream only where a
    /// release gives that stream a frame
    /// ([`Shared::stream`]).
    changed: Condvar,
    alive: Wait,
    cut_off: Wait,
    request: Wait,
    /// The most bytes of a chunk where it sends in chunks, or `None` where it sends by length.
    chunks: Option<usize>,
    wire: Wire,
    /// The resources that it does not serve ([`Options::without`]).
    without: Vec<Resource>,
    /// Whether it takes the command that sets a budget ([`Options::budgets`]).
    budgets: bool,
    /// Whether it takes the commands on the order of the accounts ([`Options::account_order`]).
    account_order: bool,
    /// Whether it makes items whose answers are under way ([`Options::answers`]).
    answers: bool,
}

/// What changes while a server runs.
struct State {
    released: u32,
    stopping: bool,
    /// Whether the thread of the accept still runs.
    accepting: bool,
    /// The streams of events that it serves.
    streams: usize,
    /// The streams of conversations that it serves.
    viewers: usize,
    /// The transcripts, where it was started with them.
    talk: Option<Talk>,
    /// How far each open stream has given the log, by the number of its connection: the released
    /// position up to which it has read and written its frames.
    given: BTreeMap<u64, u32>,
    connections: Vec<Held>,
    connected: u64,
    /// Every connection that the accept took, those closed unanswered beyond the most among them.
    accepted: u64,
    /// The streams whose client ended them by a close and not by a reset, at the least.
    closed_streams: u64,
    /// What it answered to each command, by the id of the command, with the route, the item, if any,
    /// and the body that it was asked with ([`inbox`], [`budgets`]).
    commands: BTreeMap<AnyUuid, (Vec<u8>, Result<String, Problem>)>,
    /// How many requests of a route it still refuses, by the id of the route ([`MockApi::busy_on`]).
    busy_on: BTreeMap<&'static str, u32>,
    /// When the mock notices that the client of a stream is gone, as a test sets it.
    #[cfg(test)]
    notice: Notice,
    /// The streams that the mock has answered `503 busy`, which [`Notice::AfterBusy`] waits for.
    #[cfg(test)]
    refused_busy: u64,
}

/// When a mock of a test notices that the client of a stream is gone, so that a test of the check
/// sees a server that takes a moment, or for ever.
///
/// It is the read of the connection that the mock holds back: the watch of a stream. A write to a
/// stream whose client reset it fails, and gives the place back at once whatever a test set here.
/// So a test that needs the place held reads each of its streams up to `caught_up` before it
/// ends them, on a mock that sends no comment meanwhile (`start_still` of the tests): the mock
/// then writes nothing to them.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum Notice {
    /// As soon as its read of the connection ends, as the mock does.
    AtOnce,
    /// Not before it has answered this many more streams `503 busy` after its read of the
    /// connection ended: so late that a client meets that many refusals, whatever the times of a
    /// run are. No time stands for "late" here, since a wait of any length may run out on a slow
    /// machine before the client asks. The count starts where the watch takes the lock of the
    /// mock, so a watch that a busy machine lets run late waits for more refusals than this. A
    /// watch that waits so keeps its place until the mock has refused that many or stops, and the
    /// mock refuses none while it has a place free: a test that sets this asks for streams while
    /// every place is taken.
    AfterBusy(u64),
    /// Never: the stream keeps its place until the server writes to it.
    Never,
}

/// A connection that a server holds.
struct Held {
    /// Its number, from 1, in the order the server took it.
    number: u64,
    /// Its socket, which the stop of the server and the reaper shut down. It is the one socket of
    /// the connection: the thread of the connection and the watch of its stream share it through
    /// an `Arc`, and the mock clones no socket. On Windows a socket that `try_clone` makes can be
    /// inherited, where the one that the accept gave cannot: every process that starts while such
    /// a clone is open holds the socket until that process ends. A shutdown still reaches the
    /// client, but a close alone does not: measured on Windows 11, a client read such a close only
    /// when that process ended. The test kit starts processes beside the mock: the fake harness of
    /// B06, its hooks and the processes of the runner. Linux and macOS make a clone that is closed
    /// on exec.
    stream: Arc<TcpStream>,
    /// The ticks of the reaper that it was read or answered for, or `None` once it is a stream.
    ticks: Option<u32>,
}

/// The ticks of the reaper in one [`Options::request`]: it wakes every quarter, and shuts a
/// connection down at the tick after the fourth.
const TICKS: u32 = 4;

/// An answer before it is written.
enum Reply {
    /// A body of JSON with its status.
    Json(u16, String),
    /// A refusal, with the methods for `Allow`.
    Problem(Problem, Vec<Method>),
    /// The live stream, from a start and through a narrowing.
    Stream(Live),
    /// The live stream of a conversation.
    View(Viewer),
}

/// Where a stream starts and what it admits.
struct Live {
    after: Option<Cursor>,
    query: LiveQuery,
}

impl From<Problem> for Reply {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem, Vec::new())
    }
}

/// The answer of a route, or the refusal of one of its steps.
type Answered = Result<Reply, Problem>;

/// A body of `T` with its status.
fn json<T: Serialize>(status: u16, body: &T) -> Answered {
    serde_json::to_string(body)
        .map(|text| Reply::Json(status, text))
        .map_err(|why| Problem::new(ErrorCode::Internal, format!("the answer is no JSON: {why}")))
}

/// The id of a command, as its header names it.
fn commanded(headers: &[(&str, &str)]) -> Result<AnyUuid, Problem> {
    headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(COMMAND))
        .and_then(|(_, value)| command_id(value))
        .ok_or_else(|| {
            Problem::new(
                ErrorCode::BadParameter,
                "A command carries the header Hive-Command: a UUID of version 7 that its client made for it.",
            )
        })
}

/// Whether `path` is one of `route`, with a value for each parameter of it.
fn fits(route: &Route, path: &str) -> bool {
    let (form, path) = (route.path.split('/'), path.split('/'));
    form.clone().count() == path.clone().count()
        && form
            .zip(path)
            .all(|(part, segment)| part == segment || part.starts_with('{') && !segment.is_empty())
}

fn not_found(what: &str) -> Problem {
    Problem::new(ErrorCode::NotFound, format!("No {what} has this id."))
}

/// One thing, from the views of a checkpoint whose cursor and time are given.
fn one<T>(cursor: &Cursor, at: hive_core::time::Timestamp, item: T) -> One<T> {
    One {
        cursor: cursor.clone(),
        at,
        item,
    }
}

/// The 64-bit FNV-1a hash of a text, which names a log in its cursors.
fn fnv(text: &[u8]) -> u64 {
    text.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Shared {
    fn new(log: GoldenLog, options: &Options, port: u16, token: Token) -> Self {
        let stated: Vec<Stated> = log
            .texts
            .iter()
            .map(|text| {
                RawValue::from_string(text.clone())
                    .ok()
                    .and_then(|raw| Stated::of(&raw).ok())
                    .expect("a golden log that reads states each of its events")
            })
            .collect();
        let taken = super::golden::taken(&log.texts);
        let mut positions: BTreeMap<AnyUuid, Vec<u32>> = BTreeMap::new();
        for ((position, line), _) in (1..=log.len())
            .zip(&stated)
            .zip(&taken)
            .filter(|(_, taken)| **taken)
        {
            positions
                .entry(AnyUuid(line.id))
                .or_default()
                .push(position);
        }
        let joined: String = log.texts.iter().map(|text| format!("{text}\n")).collect();
        let actor = Actor::Person {
            person: log.views.installation.person,
        };
        let released = if options.hold { 0 } else { log.len() };
        Self {
            stated,
            positions,
            taken,
            store: format!("m1-{:016x}", fnv(joined.as_bytes())),
            door: Mutex::new(Door::new(port, token, actor, options.origins.clone())),
            proof: ProofKey::from_bytes(options.proof),
            log,
            state: Mutex::new(State {
                released,
                stopping: false,
                accepting: true,
                streams: 0,
                viewers: 0,
                talk: options.transcripts.map(Talk::of),
                given: BTreeMap::new(),
                connections: Vec::new(),
                connected: 0,
                accepted: 0,
                closed_streams: 0,
                commands: BTreeMap::new(),
                busy_on: BTreeMap::new(),
                #[cfg(test)]
                notice: Notice::AtOnce,
                #[cfg(test)]
                refused_busy: 0,
            }),
            changed: Condvar::new(),
            alive: options.alive,
            cut_off: options.cut_off,
            request: options.request,
            chunks: options.chunked.then_some(options.wire.chunk_most),
            wire: options.wire,
            without: options.without.clone(),
            budgets: options.budgets,
            account_order: options.account_order,
            answers: options.answers,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn door(&self) -> MutexGuard<'_, Door> {
        self.door
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The cursor of a position of the log.
    fn cursor(&self, position: u32) -> Cursor {
        Cursor::of(&self.store, &position.to_string())
            .expect("a store of the mock and a number make a cursor")
    }

    /// The position of a cursor, where it is of this log and released.
    fn position(&self, cursor: &Cursor, released: u32) -> Option<u32> {
        let (store, text) = cursor.parts()?;
        let position: u32 = text.parse().ok()?;
        let ours = store == self.store && position.to_string() == text;
        (ours && position <= released).then_some(position)
    }

    /// Takes connections until the server stops, and says when it ended, also where it panics.
    fn accept(self: Arc<Self>, listener: TcpListener) {
        let _ended = Accepted(Arc::clone(&self));
        for connection in listener.incoming() {
            if self.lock().stopping {
                break;
            }
            let Ok(connection) = connection else {
                continue;
            };
            let mut state = self.lock();
            state.accepted += 1;
            if state.connections.len() >= CONNECTIONS_MOST {
                drop(state);
                let _ = connection.shutdown(Shutdown::Both);
                continue;
            }
            let connection = Arc::new(connection);
            state.connected += 1;
            let number = state.connected;
            state.connections.push(Held {
                number,
                stream: Arc::clone(&connection),
                ticks: Some(0),
            });
            drop(state);
            let serving = Arc::clone(&self);
            let spawned = std::thread::Builder::new()
                .name("mock-api-connection".to_owned())
                .spawn(move || {
                    let _closing = Closing {
                        shared: Arc::clone(&serving),
                        connection: &connection,
                        number,
                    };
                    serving.serve(&connection, number);
                });
            if spawned.is_err() {
                self.lock().connections.retain(|held| held.number != number);
            }
        }
    }

    /// Shuts down every connection that is still read or answered after the fourth tick of
    /// [`TICKS`], until the server stops. It waits on the condition of the server with a timeout,
    /// and reads no clock.
    fn reap(&self) {
        let tick = self.request / TICKS;
        let mut state = self.lock();
        loop {
            state = self
                .changed
                .wait_timeout_while(state, tick, |state| !state.stopping)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
            if state.stopping {
                return;
            }
            for held in &mut state.connections {
                if let Some(ticks) = &mut held.ticks {
                    *ticks += 1;
                    if *ticks > TICKS {
                        let _ = held.stream.shutdown(Shutdown::Both);
                    }
                }
            }
        }
    }

    /// Serves the requests of a connection one after another, as long as the mock keeps it (the
    /// module doc, The connections). The reaper counts the time of each request anew.
    fn serve(self: &Arc<Self>, socket: &Arc<TcpStream>, number: u64) {
        let connection: &TcpStream = socket;
        let _ = connection.set_nodelay(true);
        let _ = connection.set_write_timeout(Some(self.cut_off));
        let _ = connection.set_read_timeout(Some(self.cut_off));
        let mut buffered = BufReader::new(connection);
        while self.serve_one(socket, number, &mut buffered) == Then::Keep {
            for held in &mut self.lock().connections {
                if held.number == number {
                    held.ticks = Some(0);
                }
            }
        }
    }

    /// Reads one request from a connection and answers it: its head, the door on the head, and the
    /// body only of a request that passed (the module doc of `http.rs`). Every answer to a head that
    /// reads carries the proof of its nonce, where it has one. An answer given before the end of the
    /// request is followed by a close in stages ([`Shared::close_in_stages`]). Says whether the
    /// connection is kept for the next request, as the answer said.
    fn serve_one(
        self: &Arc<Self>,
        socket: &Arc<TcpStream>,
        number: u64,
        buffered: &mut BufReader<&TcpStream>,
    ) -> Then {
        let connection: &TcpStream = socket;
        let mut reader = http::Bounded::new(buffered);
        let mut out = connection;
        let head = match http::read_head(&mut reader) {
            Ok(head) => head,
            Err(Unread::Gone) => return Then::Close,
            Err(unread) => {
                let status = if matches!(unread, Unread::HeadTooLong) {
                    431
                } else {
                    400
                };
                let _ = http::write_answer(
                    &mut out,
                    status,
                    headers(status, &[]),
                    None,
                    b"",
                    false,
                    self.chunks,
                );
                Self::close_in_stages(connection, &mut reader);
                return Then::Close;
            }
        };
        let then = if head.keeps { Then::Keep } else { Then::Close };
        let answers_head = head.method == "HEAD";
        let (path, query) = head
            .target
            .split_once('?')
            .unwrap_or((head.target.as_str(), ""));
        let pairs: Vec<(&str, &str)> = head
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let asked = Asked {
            method: &head.method,
            path,
            headers: &pairs,
        };
        let proof = proof_header(&self.proof, &pairs);
        let door = self.door();
        let admitted = admit(&door, &asked);
        drop(door);
        let passed = match admitted {
            Ok(passed) => passed,
            Err(code) => {
                // A body that the door refused before it is never read, so the connection ends.
                let early = head.framing != Framing::None;
                let then = if early { Then::Close } else { then };
                let refused = Reply::Problem(refusal(code), Method::ALL.to_vec());
                let written = self.write_reply(&mut out, refused, answers_head, proof, then);
                if early {
                    Self::close_in_stages(connection, &mut reader);
                }
                return if written.is_ok() { then } else { Then::Close };
            }
        };
        let body = match http::read_body(&mut reader, head.framing) {
            Ok(body) => body,
            Err(Unread::Framing(why)) => {
                let problem = Problem::new(ErrorCode::BadBody, format!("{why}."));
                let refused = Reply::from(problem);
                let _ = self.write_reply(&mut out, refused, answers_head, proof, Then::Close);
                Self::close_in_stages(connection, &mut reader);
                return Then::Close;
            }
            Err(_) => return Then::Close,
        };
        match self.answer(passed, query, &pairs, &body) {
            Reply::Stream(live) => {
                self.stream(socket, number, live, proof);
                Then::Close
            }
            Reply::View(viewer) => {
                self.view(socket, number, &viewer, proof);
                Then::Close
            }
            reply => {
                // The rest of a body past BODY_MOST is never read, so the connection ends.
                let early = matches!(body, Body::TooLong);
                let then = if early { Then::Close } else { then };
                let written = self.write_reply(&mut out, reply, answers_head, proof, then);
                if early {
                    Self::close_in_stages(connection, &mut reader);
                }
                if written.is_ok() { then } else { Then::Close }
            }
        }
    }

    /// Closes a connection in stages after an answer that the mock gave before the end of its
    /// request (RFC 9112, 9.6): it stops writing, so that the client reads the answer and its end,
    /// then reads on and drops what comes until the client closes, [`http::DRAIN_MOST`] bytes came,
    /// or a read waits past the timeout of the socket, [`Options::cut_off`]. The reaper bounds the
    /// whole of it as it bounds every connection that is not a stream. The guard of the thread
    /// closes the connection then.
    fn close_in_stages<R: io::BufRead>(connection: &TcpStream, reader: &mut http::Bounded<'_, R>) {
        let _ = connection.shutdown(Shutdown::Write);
        reader.drain(http::DRAIN_MOST);
    }

    /// The answer to a request that passed the door: the steps of its route.
    fn answer(
        &self,
        passed: Passed<'_>,
        query: &str,
        headers: &[(&str, &str)],
        body: &Body,
    ) -> Reply {
        let ask = |route: &'static Route, params| Ask {
            route,
            params,
            query,
            headers,
            body,
        };
        let (method, path) = (passed.method(), passed.path());
        let answered = match passed.reach() {
            Reached::Refused { problem, allow } => {
                // The commands of a session are refused at the door for the setting, which names no route.
                let mut steers = launch::COMMANDS.iter().filter_map(|id| route(id));
                let is_asked = |route: &Route| route.method.name() == method && fits(route, path);
                let asked = steers.find(|route| is_asked(route));
                return match asked.map_or(Ok(()), |route| self.not_busy_on(route)) {
                    Ok(()) => Reply::Problem(problem, allow),
                    Err(busy) => Reply::from(busy),
                };
            }
            Reached::Credential {
                route,
                params,
                actor,
            } => self.route(&ask(route, params), Some(actor)),
            Reached::Code { route, params } => self.route(&ask(route, params), None),
        };
        answered.unwrap_or_else(Reply::from)
    }

    /// The steps of a route after the door, in the order of the contract: the values of the path,
    /// the query, the body, and the route itself.
    fn route(&self, ask: &Ask<'_>, actor: Option<Actor>) -> Answered {
        self.not_busy_on(ask.route)?;
        let released = self.lock().released;
        let checkpoint = self.log.checkpoint(released);
        let cursor = self.cursor(checkpoint.after);
        let now = checkpoint.at;
        let views = &checkpoint.views;
        if !self.serves(ask.route.resource) {
            return Err(Problem::new(
                ErrorCode::NotBuilt,
                format!(
                    "This server does not serve the resource {} yet: GET /v1/installation names those that it serves.",
                    ask.route.resource.name()
                ),
            ));
        }
        match ask.route.id {
            "installation.get" => {
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let facts = &self.log.views.installation;
                json(
                    200,
                    &Installation {
                        api: ApiVersion {
                            major: MAJOR,
                            revision: REVISION,
                        },
                        build: env!("CARGO_PKG_VERSION").to_owned(),
                        node: facts.node,
                        person: facts.person,
                        zone: facts.zone.clone(),
                        serves: Resource::ALL
                            .into_iter()
                            .filter(|resource| self.serves(*resource))
                            .collect(),
                        reserved: Resource::ALL
                            .into_iter()
                            .filter(|resource| resource.reserved())
                            .collect(),
                        sanitizer: None,
                        waits: None,
                        unknown_events: None,
                    },
                )
            }
            "actor.get" => {
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let actor = actor.ok_or_else(|| refusal(ErrorCode::TokenMissing))?;
                json(200, &ActorView { actor })
            }
            "projects.list" => {
                let query: ProjectsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items = views
                    .projects
                    .iter()
                    .filter(|view| within(set.as_ref(), view.project.id))
                    .cloned()
                    .collect();
                json(200, &self.whole(checkpoint, set, items))
            }
            "runs.list" => {
                let query: RunsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<_> = views
                    .runs
                    .iter()
                    .filter(|view| {
                        within(set.as_ref(), view.run.project)
                            && query
                                .ended
                                .is_none_or(|ended| view.run.end.is_some() == ended)
                            && query.ended_since.is_none_or(|since| {
                                view.run.end.as_ref().is_some_and(|end| end.at >= since)
                            })
                            && query
                                .name
                                .as_ref()
                                .is_none_or(|name| *name == view.run.name)
                    })
                    .cloned()
                    .collect();
                let page = self.sifted(
                    checkpoint,
                    set,
                    items,
                    query.empty,
                    &query.paging,
                    |view| view.run.id,
                    |view| Place::newest_first(view.run.started_at, view.run.id),
                )?;
                json(200, &page)
            }
            "runs.get" => {
                let run: RunId = path_value(&ask.params, "run").map_err(|why| why.problem())?;
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let view = views.runs.iter().find(|view| view.run.id == run);
                json(
                    200,
                    &one(&cursor, now, view.ok_or_else(|| not_found("run"))?.clone()),
                )
            }
            "runs.tree" => {
                let run: RunId = path_value(&ask.params, "run").map_err(|why| why.problem())?;
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let view = views.runs.iter().find(|view| view.run.id == run);
                let view = view.ok_or_else(|| not_found("run"))?.clone();
                json(200, &one(&cursor, now, tree(view, views)))
            }
            "agents.list" => {
                let query: AgentsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<_> = views
                    .agents
                    .iter()
                    .filter(|view| {
                        within(set.as_ref(), view.project)
                            && query.run.is_none_or(|run| run == view.agent.run)
                            && query
                                .name
                                .as_ref()
                                .is_none_or(|name| *name == view.agent.name)
                    })
                    .cloned()
                    .collect();
                let page = self.sifted(
                    checkpoint,
                    set,
                    items,
                    query.empty,
                    &query.paging,
                    |view| view.agent.run,
                    |view| Place::oldest_first(view.started_at, view.agent.id),
                )?;
                json(200, &page)
            }
            "agents.get" | "agents.uses" => {
                let agent: AgentId =
                    path_value(&ask.params, "agent").map_err(|why| why.problem())?;
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let view = views.agents.iter().find(|view| view.agent.id == agent);
                let view = view.ok_or_else(|| not_found("agent"))?.clone();
                if ask.route.id == "agents.get" {
                    return json(200, &one(&cursor, now, view));
                }
                let uses = views
                    .uses
                    .iter()
                    .find(|uses| uses.agent == agent)
                    .map(|uses| uses.uses.clone())
                    .unwrap_or(Uses { tools: Vec::new() });
                json(200, &one(&cursor, now, uses))
            }
            "sessions.list" => {
                let query: SessionsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<_> = views
                    .sessions
                    .iter()
                    .filter(|view| {
                        within(set.as_ref(), view.project)
                            && query.run.is_none_or(|run| run == view.run)
                            && query.agent.is_none_or(|agent| agent == view.session.agent)
                            && query.node.is_none_or(|node| node == node_of(view))
                            && query
                                .state
                                .as_ref()
                                .is_none_or(|states| states.contains(&view.state))
                            && query
                                .needs_you
                                .is_none_or(|needs| needs == view.needs_you())
                    })
                    .cloned()
                    .collect();
                let page = self.sifted(
                    checkpoint,
                    set,
                    items,
                    query.empty,
                    &query.paging,
                    |view| view.run,
                    |view| Place::newest_first(view.session.started_at, view.session.id),
                )?;
                json(200, &page)
            }
            "sessions.get" => {
                let session: SessionId =
                    path_value(&ask.params, "session").map_err(|why| why.problem())?;
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let view = views
                    .sessions
                    .iter()
                    .find(|view| view.session.id == session);
                json(
                    200,
                    &one(
                        &cursor,
                        now,
                        view.ok_or_else(|| not_found("session"))?.clone(),
                    ),
                )
            }
            "placements.list" => {
                let query: PlacementsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<_> = views
                    .placements
                    .iter()
                    .filter(|view| {
                        within(set.as_ref(), view.project)
                            && query.run.is_none_or(|run| run == view.run)
                            && query.session.is_none_or(|session| session == view.session)
                    })
                    .cloned()
                    .collect();
                let page = self.page(checkpoint, set, items, &query.paging, |view| {
                    Place::newest_first(view.at, view.event)
                })?;
                json(200, &page)
            }
            "accounts.list" => {
                let query: MarkedQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let mut items = views.accounts.clone();
                if self.account_order {
                    account_order::say(&mut items, views);
                }
                if let Some(set) = &set {
                    let today = CostQuery {
                        by: vec![CostBy::Account],
                        from: Some(checkpoint.today.clone()),
                        to: Some(checkpoint.today.clone()),
                        ..CostQuery::default()
                    };
                    let projects: Vec<ProjectId> = set.iter().copied().collect();
                    let (rows, _) = cost::table(&views.cost_lines, &today, Some(&projects))
                        .map_err(|why| Problem::new(ErrorCode::Internal, why.to_string()))?;
                    for item in &mut items {
                        let row = rows.iter().find(|row| {
                            row.key
                                == [CostKey::Account {
                                    account: Some(item.reference.clone()),
                                }]
                        });
                        item.narrowed_today =
                            Some(row.map(|row| row.amounts.cost).unwrap_or_default());
                    }
                }
                json(200, &self.whole(checkpoint, set, items))
            }
            "nodes.list" => {
                let query: MarkedQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let mut items = views.nodes.clone();
                if let Some(set) = &set {
                    for item in &mut items {
                        let live = views.sessions.iter().filter(|view| {
                            view.session.end.is_none()
                                && node_of(view) == item.node
                                && set.contains(&view.project)
                        });
                        item.narrowed_sessions = Some(u32::try_from(live.count()).unwrap_or(0));
                    }
                }
                json(200, &self.whole(checkpoint, set, items))
            }
            "cost.get" => {
                let query: CostQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let projects: Option<Vec<ProjectId>> =
                    set.as_ref().map(|set| set.iter().copied().collect());
                let (rows, total) = cost::table(&views.cost_lines, &query, projects.as_deref())
                    .map_err(|why| Problem::new(ErrorCode::Internal, why.to_string()))?;
                json(
                    200,
                    &CostTable {
                        cursor,
                        at: now,
                        narrowed: projects,
                        zone: self.log.views.installation.zone.clone(),
                        by: query.by,
                        rows,
                        total,
                    },
                )
            }
            "router.sessions" => {
                let query: RouterSessionsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<_> = views
                    .sessions
                    .iter()
                    .filter(|view| {
                        within(set.as_ref(), view.project)
                            && query.run.is_none_or(|run| run == view.run)
                    })
                    .map(|view| router_session(view, views))
                    .collect();
                let page = self.page(checkpoint, set, items, &query.paging, |view| {
                    Place::newest_first(view.started_at, view.session)
                })?;
                json(200, &page)
            }
            "findings.list" => {
                let query: FindingsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<FindingView> =
                    findings(&self.log.texts, &self.taken, checkpoint.after, views)
                        .into_iter()
                        .filter(|view| {
                            within(set.as_ref(), view.project)
                                && query.run.is_none_or(|run| run == view.run)
                        })
                        .collect();
                let page = self.page(checkpoint, set, items, &query.paging, |view| {
                    Place::newest_first(view.at, view.event)
                })?;
                json(200, &page)
            }
            "tasks.list" => {
                let query: TasksQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<TaskView> =
                    tasks(&self.log.texts, &self.taken, checkpoint.after, views)
                        .into_iter()
                        .filter(|(project, view)| {
                            within(set.as_ref(), *project)
                                && query.run.is_none_or(|run| run == view.task.run)
                                && query
                                    .agent
                                    .is_none_or(|agent| Some(agent) == view.task.owner)
                                && query
                                    .session
                                    .is_none_or(|session| Some(session) == view.session)
                        })
                        .map(|(_, view)| view)
                        .collect();
                let page = self.page(checkpoint, set, items, &query.paging, |view| {
                    Place::oldest_first(Some(view.created_at), view.task.id)
                })?;
                json(200, &page)
            }
            "inbox.list" => {
                let query: InboxQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let items: Vec<InboxItemView> = inbox::listed(self.inbox(checkpoint))
                    .into_iter()
                    .filter(|view| {
                        view.project
                            .map_or(set.is_none(), |project| within(set.as_ref(), project))
                            && query.run.is_none_or(|run| view.run == Some(run))
                    })
                    .collect();
                let page = self.page(checkpoint, set, items, &query.paging, |view| {
                    Place::oldest_first(Some(inbox::order_key(view)), view.item)
                })?;
                json(200, &page)
            }
            "inbox.rules" => {
                let query: ProjectsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                json(200, &self.whole::<RuleView>(checkpoint, set, Vec::new()))
            }
            "inbox.rules.declared" => {
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                json(200, &one(&cursor, now, inbox::declared(&views.projects)))
            }
            "inbox.get" | "inbox.words" => {
                let id: NeedsYouId =
                    path_value(&ask.params, "item").map_err(|why| why.problem())?;
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let view = self
                    .inbox(checkpoint)
                    .into_iter()
                    .find(|view| view.item == id)
                    .ok_or_else(|| not_found("item"))?;
                if ask.route.id == "inbox.words" {
                    return json(200, &one(&cursor, now, inbox::whole(&view)));
                }
                json(200, &one(&cursor, now, view))
            }
            "inbox.answer" | "inbox.defer" | "inbox.rules.confirm" => {
                let id: Option<NeedsYouId> = match ask.route.id {
                    "inbox.rules.confirm" => None,
                    _ => Some(path_value(&ask.params, "item").map_err(|why| why.problem())?),
                };
                ask.query::<NoQuery>()?;
                let bytes = ask.body.bytes();
                let command = match ask.route.id {
                    "inbox.answer" => Ok(inbox::Command::Answer(read_body(&bytes)?)),
                    "inbox.defer" => Ok(inbox::Command::Defer(read_body(&bytes)?)),
                    _ => Err(read_body::<ConfirmRulesRequest>(&bytes)?),
                };
                let commanded = commanded(ask.headers)?;
                let refusal = match &command {
                    Ok(command) => {
                        let items = self.inbox(checkpoint);
                        let item = items
                            .iter()
                            .find(|view| Some(view.item) == id)
                            .ok_or_else(|| not_found("item"))?;
                        inbox::refused(item, command, actor.as_ref(), now)
                    }
                    Err(request) => {
                        let declared = inbox::declared(&views.projects);
                        inbox::not_confirmed(request, &declared, actor.as_ref())
                    }
                };
                let asked = [
                    ask.route.id.as_bytes(),
                    b"\n",
                    id.map(|id| id.to_string()).unwrap_or_default().as_bytes(),
                    b"\n",
                    &bytes,
                ]
                .concat();
                self.command(commanded, asked, &cursor, refusal, |accepted| accepted)
            }
            "budgets.set" => {
                ask.query::<NoQuery>()?;
                let bytes = ask.body.bytes();
                let body: BudgetBody = read_body(&bytes)?;
                let commanded = commanded(ask.headers)?;
                if !budgets::stands(&body.place, views) {
                    return Err(not_found("place of a budget"));
                }
                let refusal = budgets::refused(actor.as_ref());
                let asked = [ask.route.id.as_bytes(), b"\n", &bytes].concat();
                self.command(commanded, asked, &cursor, refusal, budgets::accepted)
            }
            "account-order.set" => {
                ask.query::<NoQuery>()?;
                let bytes = ask.body.bytes();
                let body: OrderBody = read_body(&bytes)?;
                let commanded = commanded(ask.headers)?;
                let listed = account_order::listed(views);
                let refusal = account_order::not_ordered(&body, actor.as_ref(), &listed);
                let asked = [ask.route.id.as_bytes(), b"\n", &bytes].concat();
                self.command(commanded, asked, &cursor, refusal, |accepted| accepted)
            }
            "account-order.skip" => {
                ask.query::<NoQuery>()?;
                let bytes = ask.body.bytes();
                let body: SkipBody = read_body(&bytes)?;
                let commanded = commanded(ask.headers)?;
                if !account_order::listed(views).contains(&body.account) {
                    return Err(not_found("account of the list"));
                }
                let refusal = account_order::not_skipped(&body, actor.as_ref(), now);
                let asked = [ask.route.id.as_bytes(), b"\n", &bytes].concat();
                self.command(commanded, asked, &cursor, refusal, |accepted| accepted)
            }
            "events.list" => {
                let query: EventsQuery = ask.query()?;
                ask.no_body()?;
                let set = expand(query.project.as_ref(), views)?;
                let after = match &query.after {
                    None => 0,
                    Some(after) => self
                        .position(after, released)
                        .ok_or_else(|| self.unknown(released))?,
                };
                let narrowing = Narrowing::of_list(&query);
                let limit = usize::try_from(query.limit).unwrap_or(usize::MAX);
                let (items, read) = self.read(after, released, &narrowing, limit)?;
                json(
                    200,
                    &EventPage {
                        cursor: self.cursor(released),
                        at: now,
                        narrowed: set.map(|set| set.into_iter().collect()),
                        items,
                        next: (read < released).then(|| self.cursor(read)),
                    },
                )
            }
            "events.get" => {
                let id: AnyUuid = path_value(&ask.params, "event").map_err(|why| why.problem())?;
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let position = self.held(id, released).ok_or_else(|| not_found("event"))?;
                let item = self.item(position, false)?.0;
                json(
                    200,
                    &One {
                        cursor: self.cursor(released),
                        at: now,
                        item,
                    },
                )
            }
            "events.live" => {
                let query: LiveQuery = ask.query()?;
                ask.no_body()?;
                expand(query.project.as_ref(), views)?;
                let after =
                    start_after(ask.headers, query.after.as_ref()).map_err(|why| why.problem())?;
                Ok(Reply::Stream(Live { after, query }))
            }
            "transcripts.get" | "transcripts.live" => {
                let session: SessionId =
                    path_value(&ask.params, "session").map_err(|why| why.problem())?;
                if ask.route.id == "transcripts.live" {
                    let query: TranscriptLiveQuery = ask.query()?;
                    ask.no_body()?;
                    let after = transcripts::after(ask.headers, &query)?;
                    let whose = Whose::named(views, session, query.agent)?;
                    return Ok(Reply::View(Viewer { whose, after }));
                }
                let query: TranscriptQuery = ask.query()?;
                ask.no_body()?;
                let whose = Whose::named(views, session, query.agent)?;
                let talk = self.talk_for_a_page()?;
                let page = json(200, &whose.page(&query, &talk, now)?)?;
                Ok(match page {
                    Reply::Json(status, text) => Reply::Json(status, transcripts::later(&text)),
                    other => other,
                })
            }
            "titles.list" => {
                let query: TitlesQuery = ask.query()?;
                ask.no_body()?;
                json(200, &transcripts::titles(views, &query, &self.talk(), now))
            }
            "codes.make" => {
                ask.query::<NoQuery>()?;
                ask.no_body()?;
                let actor = actor.ok_or_else(|| refusal(ErrorCode::TokenMissing))?;
                let code = self.door().codes.make(actor, draw(), now);
                json(201, &code)
            }
            "open.redeem" => {
                ask.query::<NoQuery>()?;
                let request: OpenRequest = read_body(&ask.body.bytes())?;
                let credential = self.door().open(&request, draw(), now).map_err(refusal)?;
                json(200, &credential)
            }
            other => Err(Problem::new(
                ErrorCode::Internal,
                format!("The mock server serves no route {other}: add it to serve.rs."),
            )),
        }
    }

    /// The refusal of one request of `route` that [`MockApi::busy_on`] asked for.
    fn not_busy_on(&self, route: &Route) -> Result<(), Problem> {
        let mut state = self.lock();
        match state.busy_on.get_mut(route.id) {
            Some(left) if *left > 0 => *left -= 1,
            _ => return Ok(()),
        }
        Err(Problem::new(
            ErrorCode::Busy,
            "The server is not ready for this yet, and did nothing of it. Ask again in a moment.",
        ))
    }

    /// Answers the command `commanded`, asked by the bytes of `asked`: its `refusal`, or `202` with what
    /// `whole` makes of the answer to every command. The same id again is answered alike, and with
    /// other bytes it is `409 command_conflict`.
    fn command<T: Serialize>(
        &self,
        commanded: AnyUuid,
        asked: Vec<u8>,
        cursor: &Cursor,
        refusal: Option<Problem>,
        whole: impl FnOnce(command::Accepted) -> T,
    ) -> Answered {
        let kept = self.lock().commands.get(&commanded).cloned();
        let decided = match kept {
            Some((before, decided)) if before == asked => decided,
            Some(_) => Err(Problem::new(
                ErrorCode::CommandConflict,
                "The id of this command names another command: make a new id for a new command.",
            )),
            None => {
                let decided = match refusal {
                    Some(problem) => Err(problem),
                    None => {
                        let event: EventId = commanded.0.to_string().parse().map_err(|_| {
                            Problem::new(ErrorCode::Internal, "the event of a command")
                        })?;
                        let accepted = command::Accepted {
                            command: commanded,
                            event,
                            cursor: cursor.clone(),
                        };
                        serde_json::to_string(&whole(accepted)).map_err(|_| {
                            Problem::new(ErrorCode::Internal, "the answer of a command")
                        })
                    }
                };
                self.lock()
                    .commands
                    .insert(commanded, (asked, decided.clone()));
                decided
            }
        };
        decided.map(|text| Reply::Json(202, text))
    }

    /// Whether it serves `resource`: every resource of phase 1, those of [`LATER`], and the
    /// conversations with the titles, the budgets and the order of the accounts where it was started with
    /// them, less those of [`Options::without`].
    fn serves(&self, resource: Resource) -> bool {
        let of_a_file = matches!(resource, Resource::Transcripts | Resource::Titles);
        let transcripts = of_a_file && self.lock().talk.is_some();
        let commands = (resource == Resource::Budgets && self.budgets)
            || (resource == Resource::AccountOrder && self.account_order);
        (resource.phase() == Some(1) || LATER.contains(&resource) || transcripts || commands)
            && !self.without.contains(&resource)
    }

    /// Every needs-you item of the log at `checkpoint` ([`inbox::items`]), with those that the mock
    /// makes where it was started with them ([`Options::answers`]).
    fn inbox(&self, checkpoint: &Checkpoint) -> Vec<InboxItemView> {
        let mut items = inbox::items(
            &self.log.texts,
            &self.taken,
            checkpoint.after,
            &checkpoint.views,
            checkpoint.at,
        );
        if self.answers {
            // No log raises more items than it holds events.
            let last = u32::try_from(self.log.texts.len()).unwrap_or(u32::MAX);
            items.extend(inbox::under_way(&items, last));
        }
        items
    }

    /// The refusal of a cursor that is not of this log, or of a position not released.
    fn unknown(&self, released: u32) -> Problem {
        Problem {
            cursor: Some(self.cursor(released)),
            ..Problem::new(
                ErrorCode::CursorUnknown,
                "The cursor is of another store or of a position that this store does not have: start again from the cursor of this answer.",
            )
        }
    }

    /// The item of the event at a position, with what its text states.
    fn item(&self, position: u32, again: bool) -> Result<(EventItem, &Stated), Problem> {
        let text = RawValue::from_string(self.log.texts[position as usize - 1].clone())
            .map_err(|why| Problem::new(ErrorCode::Internal, why.to_string()))?;
        let (item, _) = EventItem::of(self.cursor(position), text, again)
            .map_err(|why| Problem::new(ErrorCode::Internal, why.to_string()))?;
        Ok((item, &self.stated[position as usize - 1]))
    }

    /// Whether `narrowing` admits the text at `position`, by what it states and by the tree and the
    /// projects of the runs as they stand at that position ([`GoldenLog::standing`]), and by
    /// nothing that was released after it. Every text that an id held is judged so, the earlier
    /// ones for a `left`.
    fn admits(&self, narrowing: &Narrowing, position: u32) -> bool {
        let standing = &self.log.standing(position).views;
        let project_of = |run: RunId| {
            standing
                .runs
                .iter()
                .find(|view| view.run.id == run)
                .map(|view| view.run.project)
        };
        narrowing.admits(
            &self.stated[position as usize - 1],
            &tree_of(standing),
            project_of,
        )
    }

    /// The position of the text that an id holds where the first `released` lines are released:
    /// its last line up to there that a store takes, or `None` where no line up to there states
    /// the id.
    fn held(&self, id: AnyUuid, released: u32) -> Option<u32> {
        let texts = self.positions.get(&id)?;
        texts[..texts.partition_point(|at| *at <= released)]
            .last()
            .copied()
    }

    /// The items after `after` up to `upto`, each id once, at its last change up to `upto`, at
    /// most `limit` of them; and the position that the read reaches. Where the page is full and a
    /// later line up to `upto` gives an item of `narrowing`, the read reaches its last item, as the
    /// read of a store that holds more ends there; otherwise it reaches `upto`, since a store holds
    /// no more of that narrowing. `events.list` gives a `next` where the read reaches less than
    /// `upto`. A change is a line that a store takes ([`Shared::taken`]), and a line that it keeps
    /// out gives nothing. An id whose text there `narrowing` admits is its event, with the flag
    /// `again` where it held a place at or before `after`. An id whose text there it does not
    /// admit, and one of whose texts at or before `after` it admitted, is a `left`
    /// ([`EventItem::left`], the module doc of `live.rs`). The log holds every text that an id held
    /// at its position, so each is judged as it stood. A read from the beginning, `after` 0, and a
    /// read that is not narrowed give no `left`.
    ///
    /// The texts of an id come from [`Shared::positions`]: a read looks the id of each position up
    /// once, and compares no id with that of another position.
    fn read(
        &self,
        after: u32,
        upto: u32,
        narrowing: &Narrowing,
        limit: usize,
    ) -> Result<(Vec<EventItem>, u32), Problem> {
        let mut items = Vec::new();
        let mut read = after;
        for position in after + 1..=upto {
            if !self.taken[position as usize - 1] {
                continue;
            }
            let id = AnyUuid(self.stated[position as usize - 1].id);
            let texts = &self.positions[&id];
            // The next text of the id takes the place of this one where it is read as well.
            let next = texts.partition_point(|at| *at <= position);
            if texts.get(next).is_some_and(|later| *later <= upto) {
                continue;
            }
            let held = &texts[..texts.partition_point(|at| *at <= after)];
            let admitted = self.admits(narrowing, position);
            if !admitted && !held.iter().any(|earlier| self.admits(narrowing, *earlier)) {
                continue;
            }
            // An item after a full page is the more that a store holds: the page gives a `next`.
            if items.len() >= limit {
                return Ok((items, read));
            }
            items.push(if admitted {
                self.item(position, !held.is_empty())?.0
            } else {
                EventItem::left(self.cursor(position), id)
            });
            read = position;
        }
        // No line after the last item up to `upto` gives an item of the narrowing, and a line that
        // a store keeps out gives none, so a store holds no more there: the read reaches `upto`,
        // and the page gives no `next` to an empty one.
        Ok((items, upto))
    }

    /// A whole list, with no page after it.
    fn whole<T>(
        &self,
        checkpoint: &Checkpoint,
        set: Option<BTreeSet<ProjectId>>,
        items: Vec<T>,
    ) -> Page<T> {
        Page {
            cursor: self.cursor(checkpoint.after),
            at: checkpoint.at,
            narrowed: set.map(|set| set.into_iter().collect()),
            items,
            next: None,
        }
    }

    /// One page of a list: the items after the place that the token names, at most the limit of
    /// the paging, with the token of the place of the last one where more follow. A token names a
    /// place in the order of the list, `p.<key>.<id>`, and never a row: the next page starts at the
    /// first item after that place, whether a row is still there or not (the walk promise of
    /// `cursor.rs`).
    fn page<T>(
        &self,
        checkpoint: &Checkpoint,
        set: Option<BTreeSet<ProjectId>>,
        items: Vec<T>,
        paging: &Paging,
        place: impl Fn(&T) -> Place,
    ) -> Result<Page<T>, Problem> {
        let items: Vec<T> = match &paging.next {
            None => items,
            Some(token) => {
                let newest_first = items.first().is_none_or(|item| place(item).newest_first);
                let named = Place::read(token.as_str(), newest_first).ok_or_else(|| {
                    query::BadParameter::new(
                        "next",
                        "the token names no place of a list: hand back the next of a page as it came, or start from the first page",
                    )
                    .problem()
                })?;
                items
                    .into_iter()
                    .filter(|item| place(item).after(&named))
                    .collect()
            }
        };
        let limit = usize::try_from(paging.limit).unwrap_or(usize::MAX);
        let mut items = items;
        let more = items.len() > limit;
        items.truncate(limit);
        let next = match items.last() {
            Some(last) if more => Some(
                place(last)
                    .token()
                    .parse()
                    .map_err(|_| Problem::new(ErrorCode::Internal, "a page token"))?,
            ),
            _ => None,
        };
        Ok(Page {
            next,
            ..self.whole(checkpoint, set, items)
        })
    }

    /// Serves the live stream on a connection: its head, one `retry`, the backlog or a `reset`, one
    /// `caught_up`, and then each event as the log is released, with a comment after each silence
    /// of [`Options::alive`]: the time since the last frame that it wrote, whatever else the mock
    /// serves meanwhile and whatever is released that gives this stream no frame.
    fn stream(
        self: &Arc<Self>,
        socket: &Arc<TcpStream>,
        number: u64,
        live: Live,
        proof: Option<(&'static str, String)>,
    ) {
        let mut out: &TcpStream = socket;
        let mut state = self.lock();
        if state.streams >= STREAMS_MOST {
            #[cfg(test)]
            {
                state.refused_busy += 1;
            }
            drop(state);
            // A watch that a test holds back until a stream was refused goes on now.
            #[cfg(test)]
            self.changed.notify_all();
            let busy = Problem::new(
                ErrorCode::Busy,
                format!("The server serves {STREAMS_MOST} streams already: connect again later."),
            );
            let _ = self.write_reply(&mut out, Reply::from(busy), false, proof, Then::Close);
            return;
        }
        state.streams += 1;
        for held in &mut state.connections {
            if held.number == number {
                held.ticks = None;
            }
        }
        let released = state.released;
        state.given.insert(number, released);
        drop(state);
        let _guard = StreamGuard::of_events(self.as_ref(), number);
        let closed = Arc::new(Mutex::new(false));
        self.watch(socket, number, Arc::clone(&closed));
        let mut head = headers(200, &[]);
        head.extend(proof);
        head.push(("Content-Type", self.media(CONTENT_TYPE)));
        if self.chunks.is_some() {
            head.push(("Transfer-Encoding", "chunked".to_owned()));
        }
        if http::write_head(&mut out, 200, &head).is_err() {
            return;
        }
        let mut frames = vec![Frame::Retry];
        let narrowing = Narrowing::of_live(&live.query);
        let narrowed = live.query.project.as_ref().map(|set| {
            set.expand(&tree_of(&self.log.standing(released).views))
                .unwrap_or_default()
                .into_iter()
                .collect()
        });
        let mut sent = released;
        match live
            .after
            .as_ref()
            .map(|after| self.position(after, released))
        {
            None => {}
            Some(None) => frames.push(Frame::Reset(Reset {
                reason: ResetReason::CursorUnknown,
                cursor: self.cursor(released),
            })),
            Some(Some(after)) => match self.read(after, released, &narrowing, usize::MAX) {
                Ok((items, _)) => frames.extend(items.into_iter().map(Frame::Event)),
                Err(_) => return,
            },
        }
        frames.push(Frame::CaughtUp(CaughtUp {
            cursor: self.cursor(released),
            narrowed,
        }));
        if self.write_frames(&mut out, &frames).is_err() {
            return;
        }
        // A silence is the time since the last frame that the stream wrote. It is one wait on the
        // condition with the timeout of `alive`, held across every wake-up: the end of another
        // connection, the note of another stream, and a release that gives this stream nothing.
        // The wait reads such a release itself and notes it, so that settle sees it, and waits
        // on. No clock is read.
        loop {
            // What a release gave the stream, read within the wait, and how far it reaches.
            let mut came: Option<(Result<Vec<EventItem>, Problem>, u32)> = None;
            let state = self.lock();
            let (state, _) = self
                .changed
                .wait_timeout_while(state, self.alive, |state| {
                    if state.stopping || *lock_flag(&closed) {
                        return false;
                    }
                    let upto = state.released;
                    if upto == sent {
                        return true;
                    }
                    match self.read(sent, upto, &narrowing, usize::MAX) {
                        Ok((items, _)) if items.is_empty() => {
                            sent = upto;
                            state.given.insert(number, sent);
                            self.changed.notify_all();
                            true
                        }
                        read => {
                            came = Some((read.map(|(items, _)| items), upto));
                            false
                        }
                    }
                })
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if state.stopping || *lock_flag(&closed) {
                return;
            }
            drop(state);
            let Some((read, upto)) = came else {
                // The silence passed with no frame: a comment follows it.
                if self.write_frames(&mut out, &[Frame::Alive]).is_err() {
                    return;
                }
                continue;
            };
            let Ok(items) = read else {
                return;
            };
            let frames: Vec<Frame> = items.into_iter().map(Frame::Event).collect();
            sent = upto;
            if self.write_frames(&mut out, &frames).is_err() {
                return;
            }
            self.given(number, sent);
        }
    }

    /// Notes that the stream of the connection `number` has given the log up to `sent`, and wakes
    /// whoever waits for the streams to settle ([`MockApi::settle`]).
    fn given(&self, number: u64, sent: u32) {
        self.lock().given.insert(number, sent);
        self.changed.notify_all();
    }

    /// Watches the connection of the stream `number` for its end, on a thread that reads one byte
    /// of it: the read ends at the client's close, at its reset and at a byte that it sends. The
    /// stream then ends. A read that shows a close of the client in the usual way
    /// ([`closed_by_its_client`]) while the stream still runs and the server does not stop is
    /// counted. The thread reads no more than that byte.
    ///
    /// The thread holds a share of the one socket of the connection, which the thread of the
    /// connection and the list of the server share as well ([`Held`]), and reads it through
    /// `&TcpStream`. Its read waits with no timeout: the watch takes the timeout of reads off that
    /// socket, which the thread of the connection reads no more once it serves a stream.
    ///
    /// Where the server ends the stream itself and shuts the connection down, the read ends at
    /// once on Linux. On Windows no shutdown ends a read under way, and the thread ends when the
    /// client ends the connection in its turn, as a client does that read the close.
    fn watch(self: &Arc<Self>, socket: &Arc<TcpStream>, number: u64, closed: Arc<Mutex<bool>>) {
        let watched = Arc::clone(socket);
        let _ = watched.set_read_timeout(None);
        let shared = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("mock-api-watch".to_owned())
            .spawn(move || {
                let mut byte = [0; 1];
                let read = (&*watched).read(&mut byte);
                // Judged at once: a write of the server to a client that closed is answered with
                // a reset, after which a close looks like one.
                let closed_by_client = closed_by_its_client(&read, &watched);
                #[cfg(test)]
                {
                    let mut state = shared.lock();
                    match state.notice {
                        Notice::AtOnce => {}
                        Notice::AfterBusy(more) => {
                            let until = state.refused_busy.saturating_add(more);
                            while state.refused_busy < until && !state.stopping {
                                state = shared
                                    .changed
                                    .wait(state)
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                            }
                        }
                        Notice::Never => return,
                    }
                }
                let mut state = shared.lock();
                let runs = state.given.contains_key(&number) && !state.stopping;
                if runs && closed_by_client {
                    state.closed_streams += 1;
                }
                *lock_flag(&closed) = true;
                drop(state);
                shared.changed.notify_all();
            });
    }
}

/// Closes a connection when its thread ends, and takes it off the list, also where the thread
/// panics: else its client would wait for a close that never comes, and the drop of the server for
/// a list that never empties.
struct Closing<'a> {
    shared: Arc<Shared>,
    connection: &'a TcpStream,
    number: u64,
}

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        let _ = self.connection.shutdown(Shutdown::Both);
        let number = self.number;
        self.shared
            .lock()
            .connections
            .retain(|held| held.number != number);
        self.shared.changed.notify_all();
    }
}

/// Notes that the thread of the accept ended, however it ended, and wakes the drop that waits for
/// it.
struct Accepted(Arc<Shared>);

impl Drop for Accepted {
    fn drop(&mut self) {
        self.0.lock().accepting = false;
        self.0.changed.notify_all();
    }
}

fn lock_flag(flag: &Mutex<bool>) -> MutexGuard<'_, bool> {
    flag.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether the read of a watch shows a close of the client in the usual way: an end with no byte,
/// on a connection that still has its peer.
///
/// An end with no byte is not enough on every system. Linux gives the error of a reset once, to
/// the first read or write that meets it. Where a write of the stream met the reset first, the
/// read of the watch ends there with no byte and no error, as it does at a close. What tells the
/// two apart on Linux does not depend on which of them came first: after a reset the connection
/// has no peer, and after a close in the usual way it has one, until the server writes to it and
/// the client's side answers with a reset.
///
/// On Windows a read after a reset is an error whatever met the reset before it, so an end with
/// no byte is a close there, and the peer says nothing more: Windows names it after a reset as
/// well. macOS was not measured before this was written. As its sources read, the first read
/// after a reset is the error there too.
///
/// So a close of a stream that the server still wrote to may be taken for a reset, and a reset is
/// never taken for a close.
fn closed_by_its_client(read: &io::Result<usize>, connection: &TcpStream) -> bool {
    matches!(read, Ok(0)) && connection.peer_addr().is_ok()
}

/// Counts a stream down when it ends, however it ends, and takes it off what the streams have
/// given: the stream of the connection of its number.
struct StreamGuard<'a> {
    shared: &'a Shared,
    number: u64,
    /// Whether it is the stream of a conversation, which is counted apart.
    conversation: bool,
}

impl<'a> StreamGuard<'a> {
    fn of_events(shared: &'a Shared, number: u64) -> Self {
        Self {
            shared,
            number,
            conversation: false,
        }
    }

    fn of_conversation(shared: &'a Shared, number: u64) -> Self {
        Self {
            shared,
            number,
            conversation: true,
        }
    }
}

impl Drop for StreamGuard<'_> {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        if self.conversation {
            state.viewers -= 1;
        } else {
            state.streams -= 1;
        }
        state.given.remove(&self.number);
        drop(state);
        self.shared.changed.notify_all();
    }
}

/// What the steps of a route read of a request.
struct Ask<'a> {
    route: &'static Route,
    params: Vec<(&'static str, &'a str)>,
    query: &'a str,
    headers: &'a [(&'a str, &'a str)],
    body: &'a Body,
}

impl Ask<'_> {
    /// The query, read by the reader of the route in the table and then as `Q`.
    fn query<Q: FromPairs>(&self) -> Result<Q, Problem> {
        let pairs = query::split(self.query).map_err(|why| why.problem())?;
        let pairs: Vec<(&str, &str)> = pairs
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        (self.route.query.read)(&pairs).map_err(|why| why.problem())?;
        Q::from_pairs(&pairs).map_err(|why| why.problem())
    }

    /// The body of a route that takes none.
    fn no_body(&self) -> Result<(), Problem> {
        no_body(&self.body.bytes())
    }
}

/// The place of an item in the order of its list: the key of the order in unix milliseconds and
/// the id that breaks a tie, with the way the list runs.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Place {
    key: i64,
    id: String,
    newest_first: bool,
}

impl Place {
    /// The place in a list that runs newest first, by `at` and then by id, both descending.
    fn newest_first(at: hive_core::time::Timestamp, id: impl fmt::Display) -> Self {
        Self {
            key: at.unix_millis(),
            id: id.to_string(),
            newest_first: true,
        }
    }

    /// The place in a list that runs oldest first, by `at` with no time last and then by id, both
    /// ascending.
    fn oldest_first(at: Option<hive_core::time::Timestamp>, id: impl fmt::Display) -> Self {
        Self {
            key: at.map_or(i64::MAX, hive_core::time::Timestamp::unix_millis),
            id: id.to_string(),
            newest_first: false,
        }
    }

    /// The text of a page token: `p.<key>.<id>`.
    fn token(&self) -> String {
        format!("p.{}.{}", self.key, self.id)
    }

    /// The place that a page token names in a list that runs as this place does, or `None` for a
    /// text that no page of the mock made.
    fn read(text: &str, newest_first: bool) -> Option<Self> {
        let (key_text, id) = text.strip_prefix("p.")?.split_once('.')?;
        let key: i64 = key_text.parse().ok()?;
        let written = key.to_string() == key_text && !id.is_empty() && !id.contains('.');
        written.then(|| Self {
            key,
            id: id.to_owned(),
            newest_first,
        })
    }

    /// Whether this place comes after `named` in the order of the list.
    fn after(&self, named: &Self) -> bool {
        let (mine, theirs) = ((self.key, &self.id), (named.key, &named.id));
        if self.newest_first {
            mine < theirs
        } else {
            mine > theirs
        }
    }
}

/// A session as the router sees it, as far as a golden log says it: the session, its agent's role
/// and its counts from the views, and the decisions from the placements of the views. The session's
/// own decision is the first placement of the session whose agent is the agent of the session, and
/// each worker hosted in the session has the first placement of the session that names it as its
/// agent: the earliest by `at`, and of those at the same `at` the one with the least event id, as
/// the contract says. A golden log holds the views that its builder intends and no request of a
/// session one by one, so the mock prices nothing again and judges no model: `prediction` and
/// `drift` are `null`, as the contract says of a server that does not hold the requests. A refusal
/// is no fact of a log, and the mock holds no policy, so no session reads as refused.
fn router_session(view: &SessionView, views: &super::golden::Views) -> RouterSessionView {
    let agent = views
        .agents
        .iter()
        .find(|agent| agent.agent.id == view.session.agent);
    let mut first: BTreeMap<AgentId, &PlacementView> = BTreeMap::new();
    for placement in views
        .placements
        .iter()
        .filter(|placement| placement.session == view.session.id)
    {
        let held = first.entry(placement.agent).or_insert(placement);
        if (placement.at, placement.event) < (held.at, held.event) {
            *held = placement;
        }
    }
    let own = first.remove(&view.session.agent);
    let workers = first
        .into_values()
        .map(|placement| {
            WorkerDecision::new(placement.agent, placement.event, placement.decided.clone())
        })
        .collect();
    RouterSessionView::new(
        view.session.id,
        view.session.agent,
        view.run,
        view.project,
        agent.and_then(|agent| agent.agent.role.clone()),
        view.session.started_at,
        own.map_or(RouterDecision::Undecided, |placement| {
            RouterDecision::Decided {
                event: placement.event,
                decided: Box::new(placement.decided.clone()),
            }
        }),
        view.requests,
        view.cost,
        None,
        None,
    )
    .with_workers(workers)
}

/// The findings of the detectors that the first `after` texts of a log hold, as the route of the
/// findings gives them: newest first, by `at` and then by the id of the event, both descending.
/// Of the texts of an id, the one that a store holds stands ([`taken`](super::golden::taken)),
/// and an id whose standing text this build does not read is no finding. A finding is an event
/// `analysis.finding_recorded` whose actor is a rule, its detector, in a run of `views`, the views
/// that the texts are read with: a finding of the diagnosis, whose actor is no rule, gives no item,
/// and neither does a finding in no run.
///
/// The mock knows no detector: the sentence of each finding is the name of its detector, and no
/// detector is shown, as no rating of a home and no default of a build shows one. The words of
/// each detector come with the analyser (block B20), and the mock gives its rows then.
pub(crate) fn findings(
    texts: &[String],
    taken: &[bool],
    after: u32,
    views: &super::golden::Views,
) -> Vec<FindingView> {
    let mut items: Vec<FindingView> = standing(texts, taken, after)
        .into_iter()
        .filter_map(|event| {
            let Data::AnalysisFindingRecorded(finding) = &event.data else {
                return None;
            };
            let Some(Actor::Rule { rule, .. }) = &event.actor else {
                return None;
            };
            let run = event.run?;
            let project = views
                .runs
                .iter()
                .find(|view| view.run.id == run)?
                .run
                .project;
            Some(FindingView {
                event: event.id,
                at: event.at,
                run,
                project,
                detector: rule.clone(),
                about: finding.about,
                agent: finding.agent,
                session: None,
                subject: finding.subject.clone(),
                numbers: finding.numbers.clone(),
                rests_on: finding.rests_on,
                statement: rule.as_str().to_owned(),
                shown: false,
            })
        })
        .collect();
    items.sort_by_key(|item| std::cmp::Reverse((item.at, item.event.to_string())));
    items
}

/// The events that the first `after` texts of a log hold and that this build reads, in the order
/// of their ids: of the texts of an id, the one that a store holds stands
/// ([`taken`](super::golden::taken)), and an id whose standing text this build does not read is
/// left out.
fn standing(texts: &[String], taken: &[bool], after: u32) -> Vec<hive_core::event::Event> {
    let after = usize::try_from(after).unwrap_or(usize::MAX);
    let mut standing = BTreeMap::new();
    for (text, _) in texts
        .iter()
        .zip(taken)
        .take(after)
        .filter(|(_, taken)| **taken)
    {
        let Some(stated) = RawValue::from_string(text.clone())
            .ok()
            .and_then(|raw| Stated::of(&raw).ok())
        else {
            continue;
        };
        let read = match text.parse::<ReadEvent>() {
            Ok(ReadEvent::Read(event)) => Some(event),
            Ok(ReadEvent::Unread(_)) | Err(_) => None,
        };
        standing.insert(stated.id, read);
    }
    standing
        .into_values()
        .flatten()
        .map(|event| *event)
        .collect()
}

/// What the mock keeps of one task while it reads a log: its earliest creation, its latest change
/// and its latest change that names a checklist, each with the time and the id of its event, and its
/// ticks.
#[derive(Default)]
struct Kept {
    made: Option<(TaskOrder, Option<RunId>, Option<SessionId>, task::Created)>,
    moved: Option<(TaskOrder, TaskStatus, Option<AgentId>)>,
    checklist: Option<(TaskOrder, Vec<ChecklistItemSpec>)>,
    ticks: ticks::Ticks,
}

/// An event of a task, by its time and then its id, which order the events of a task.
type TaskOrder = (hive_core::time::Timestamp, hive_core::event::EventId);

/// The tasks that the first `after` texts of a log hold, as the route of the tasks gives them,
/// each with the project of its run: in the order of their creation, by `created_at` and then by
/// the id of the task, both ascending. Of the texts of an id, the one that a store holds stands
/// ([`taken`](super::golden::taken)), as for the findings. It is the kit's own reading of the
/// route: the golden views hold no list of tasks, so a test of a server holds what the route gives
/// over a golden log to it.
///
/// A task is made by its earliest `task.created`, by the time and then the id of the event, and
/// stands as its latest `task.updated` left it, whatever the order of the two: its status and its
/// owner are those of that change, or `todo` and the owner of the creation where none came. Its
/// checklist is that of its latest change that names one, or else that of the creation, each item
/// with the check that its ticks give it ([`ticks::Ticks::check`]). Its session is that of its creation, for a task mirrored from a harness's own list, and
/// `null` for a task that Hive keeps. Its times are those of its creation and of its last event. A
/// task with no creation, or whose creation is in no run of `views`, gives no item, and nor does
/// one whose events make no task that the record holds.
pub fn tasks(
    texts: &[String],
    taken: &[bool],
    after: u32,
    views: &super::golden::Views,
) -> Vec<(ProjectId, TaskView)> {
    let mut kept: BTreeMap<TaskId, Kept> = BTreeMap::new();
    for event in standing(texts, taken, after) {
        let order = (event.at, event.id);
        match &event.data {
            Data::TaskCreated(created) => {
                let task = kept.entry(created.id).or_default();
                if task.made.as_ref().is_none_or(|(at, ..)| order < *at) {
                    task.made = Some((order, event.run, event.session, created.clone()));
                }
            }
            Data::TaskItemChecked(checked) => {
                kept.entry(checked.task).or_default().ticks.take(&event);
            }
            Data::TaskUpdated(updated) => {
                let task = kept.entry(updated.task).or_default();
                task.ticks.take(&event);
                if task.moved.as_ref().is_none_or(|(at, ..)| order > *at) {
                    task.moved = Some((order, updated.status, updated.owner));
                }
                if let Some(checklist) = &updated.checklist
                    && task.checklist.as_ref().is_none_or(|(at, _)| order > *at)
                {
                    task.checklist = Some((order, checklist.clone()));
                }
            }
            _ => {}
        }
    }
    let mut items: Vec<(ProjectId, TaskView)> = kept
        .into_iter()
        .filter_map(|(id, task)| {
            let (made_at, run, session, created) = task.made?;
            let run = run?;
            let project = views
                .runs
                .iter()
                .find(|view| view.run.id == run)?
                .run
                .project;
            let (status, owner) = task
                .moved
                .as_ref()
                .map_or((TaskStatus::Todo, created.owner), |(_, status, owner)| {
                    (*status, *owner)
                });
            let changed_at = task
                .moved
                .as_ref()
                .map_or(made_at.0, |(at, ..)| at.0.max(made_at.0));
            let checklist = task
                .checklist
                .map_or(created.checklist, |(_, checklist)| checklist);
            let session = session.filter(|_| created.harness_id.is_some());
            let record = Task::new(TaskFields {
                id,
                run,
                title: created.title,
                description: created.description,
                owner,
                status,
                checklist: checklist
                    .into_iter()
                    .map(|spec| {
                        let check = task.ticks.check(&spec);
                        ChecklistItem::new(spec, check)
                    })
                    .collect(),
                ticket: created.ticket,
                harness_id: created.harness_id,
            })
            .ok()?;
            Some((
                project,
                TaskView {
                    task: record,
                    session,
                    created_at: made_at.0,
                    changed_at,
                },
            ))
        })
        .collect();
    items.sort_by_key(|(_, view)| (view.created_at, view.task.id.to_string()));
    items
}

/// The projects of the views as records, for the expansion of a set.
fn tree_of(views: &super::golden::Views) -> Vec<Project> {
    views
        .projects
        .iter()
        .map(|view| view.project.clone())
        .collect()
}

/// The set of a request expanded by the tree, or the refusal of an id that names no project.
fn expand(
    set: Option<&ProjectSet>,
    views: &super::golden::Views,
) -> Result<Option<BTreeSet<ProjectId>>, Problem> {
    set.map(|set| {
        set.expand(&tree_of(views))
            .map_err(|unknown| ProjectSet::unknown(unknown).problem())
    })
    .transpose()
}

/// Whether a project is in the set, or the request named none.
fn within(set: Option<&BTreeSet<ProjectId>>, project: ProjectId) -> bool {
    set.is_none_or(|set| set.contains(&project))
}

/// The node of a session, by its placement.
fn node_of(view: &SessionView) -> NodeId {
    match &*view.session.placement {
        PlacementFields::Observed { node, .. } | PlacementFields::Chosen { node, .. } => *node,
    }
}

/// A run with its agents, each parent before its children and siblings in the order of the list,
/// and their sessions, by agent in that order and then by generation.
fn tree(run: hive_api::contract::views::RunView, views: &super::golden::Views) -> RunTree {
    let of_run: Vec<&AgentView> = views
        .agents
        .iter()
        .filter(|view| view.agent.run == run.run.id)
        .collect();
    let mut agents = Vec::new();
    let mut stack: Vec<&AgentView> = of_run
        .iter()
        .rev()
        .filter(|view| view.agent.parent.is_none())
        .copied()
        .collect();
    while let Some(agent) = stack.pop() {
        agents.push(agent.clone());
        stack.extend(
            of_run
                .iter()
                .rev()
                .filter(|view| view.agent.parent == Some(agent.agent.id))
                .copied(),
        );
    }
    let mut sessions = Vec::new();
    for agent in &agents {
        let mut its: Vec<SessionView> = views
            .sessions
            .iter()
            .filter(|view| view.session.agent == agent.agent.id)
            .cloned()
            .collect();
        its.sort_by_key(|view| view.session.generation);
        sessions.extend(its);
    }
    RunTree {
        run,
        agents,
        sessions,
    }
}

impl Shared {
    /// Writes an answer that is not a stream, with the header of its proof where the request had a
    /// nonce: with its body, or with its head alone where it answers `HEAD`, which the door refuses;
    /// in chunks where the server was started so; and with `Connection: close` where `then` ends
    /// the connection.
    fn write_reply(
        &self,
        out: &mut impl Write,
        reply: Reply,
        head: bool,
        proof: Option<(&'static str, String)>,
        then: Then,
    ) -> io::Result<()> {
        let (status, allow, body) = match reply {
            Reply::Json(status, body) => (status, Vec::new(), body),
            Reply::Problem(problem, allow) => {
                let body = serde_json::to_string(&problem).unwrap_or_default();
                (problem.error.status(), allow, body)
            }
            Reply::Stream(_) | Reply::View(_) => return Ok(()),
        };
        let mut set = headers(status, &allow);
        set.extend(proof);
        http::write_answer_then(
            out,
            status,
            set,
            Some(self.media(JSON)),
            body.as_bytes(),
            head,
            self.chunks,
            then,
        )
    }

    /// The `Content-Type` of a body of the media type `media`, with `; charset=utf-8` where the
    /// server was started so.
    fn media(&self, media: &str) -> String {
        if self.wire.charset {
            format!("{media}; charset=utf-8")
        } else {
            media.to_owned()
        }
    }

    /// Writes frames of the stream, each as [`Frame::text`] makes it with its lines ended as the
    /// server was started, in chunks where it was started so.
    fn write_frames(&self, out: &mut impl Write, frames: &[Frame]) -> io::Result<()> {
        self.write_text(out, frames.iter().map(Frame::text).collect())
    }

    /// Writes the text of frames, of events or of a conversation.
    fn write_text(&self, out: &mut impl Write, mut text: String) -> io::Result<()> {
        if self.wire.line_end != "\n" {
            text = text.replace('\n', self.wire.line_end);
        }
        if let Some(most) = self.chunks {
            http::write_chunks(out, text.as_bytes(), most)?;
        } else {
            out.write_all(text.as_bytes())?;
        }
        out.flush()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use core::num::NonZeroUsize;
    use std::ops::Deref;

    use serde::de::DeserializeOwned;

    use hive_api::contract::inbox::{DeclaredRules, InboxPage, ItemState, Went};
    use hive_api::contract::routes::{ROUTES, Takes};
    use hive_api::contract::views::{RunPage, RunView};
    use hive_core::clock::Draw;
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;
    use hive_store::contract::{
        Appended, Entry, MemoryStore, Position, Reader, Scope, Store, StoreId, Writer,
    };

    use super::super::golden::{GoldenViews, Views};
    use super::super::{client, seed};
    use super::*;

    /// A home of its own for one server, in the folder of temporary files.
    fn home() -> PathBuf {
        let bytes = draw();
        let name: String = bytes[..8].iter().map(|b| format!("{b:02x}")).collect();
        std::env::temp_dir().join(format!("hive-mock-api-{name}"))
    }

    /// A server of a test on the seed log, with a home of its own that goes when it stops.
    pub(crate) struct Running {
        api: Option<MockApi>,
        home: PathBuf,
    }

    impl Deref for Running {
        type Target = MockApi;

        fn deref(&self) -> &MockApi {
            self.api.as_ref().expect("a server that runs")
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            drop(self.api.take());
            let _ = std::fs::remove_dir_all(&self.home);
        }
    }

    /// Starts a server on the seed log, the whole log released unless `hold`, with the origin of
    /// development of the check and a silence of the stream shortened so that a test sees its
    /// comment.
    pub(crate) fn start(hold: bool) -> Running {
        start_with(|options| options.hold = hold)
    }

    /// Starts a server as [`start`] does, with the options changed by `change`.
    pub(crate) fn start_with(change: impl FnOnce(&mut Options)) -> Running {
        let home = home();
        let mut options = Options {
            alive: Wait::from_millis(20),
            origins: vec![super::super::check::DEV_ORIGIN.to_owned()],
            ..Options::new(seed::folder(), home.clone(), draw())
        };
        change(&mut options);
        let api = MockApi::start(options)
            .unwrap_or_else(|why| panic!("the mock server starts on the seed log: {why}"));
        Running {
            api: Some(api),
            home,
        }
    }

    /// Whether the server closed a connection, as a read of it says: an end or a reset, and not
    /// the timeout of the read, which says that the connection is still held.
    pub(crate) fn closed(read: io::Result<usize>) -> bool {
        match read {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => !client::ran_out(&error),
        }
    }

    /// How long a test waits on a read before it takes the connection to be held: far past the
    /// shortened limits of the tests, and bounded, so that a test fails and never hangs.
    const HELD: Wait = Wait::from_secs(20);

    #[test]
    fn a_request_that_is_not_sent_in_time_is_shut_down_and_the_server_answers_on() {
        let api = start_with(|options| options.request = Wait::from_millis(200));
        // The body of a request that passes the door, which the mock reads and waits for.
        let open = format!(
            "POST /v1/open HTTP/1.1\r\nHost: {}\r\nContent-Length: 10\r\n\r\nab",
            api.address()
        );
        for sent in [
            &b""[..],
            b"GET /v1/actor HTTP/1.1\r\nHost: 1",
            open.as_bytes(),
        ] {
            let mut connection =
                TcpStream::connect(api.address()).expect("a connection to the mock");
            connection
                .set_read_timeout(Some(HELD))
                .expect("a timeout of the read");
            connection.write_all(sent).expect("the client writes");
            let mut byte = [0; 1];
            let read = connection.read(&mut byte);
            assert!(
                closed(read),
                "a client that sent {:?} and then nothing is still held after {HELD:?}, where the reaper shuts it down after five quarters of Options::request: reap() in mock_api/serve.rs",
                String::from_utf8_lossy(sent)
            );
        }
        let answer = get(&api, "/v1/installation");
        assert_eq!(
            answer.status, 200,
            "the server answers no more after it shut slow connections down"
        );
    }

    #[test]
    fn a_connection_beyond_the_most_is_closed_unanswered() {
        let api = start(false);
        let mut held = Vec::new();
        for _ in 1..CONNECTIONS_MOST {
            held.push(TcpStream::connect(api.address()).expect("a connection to the mock"));
        }
        // The last connection within the most opens a stream, whose head says that the server
        // took it and every one before it, and which it holds.
        let request = |target: &str| {
            format!(
                "GET {target} HTTP/1.1
Host: {}
Authorization: Bearer {}

",
                api.address(),
                api.token().as_str()
            )
        };
        let mut stream = TcpStream::connect(api.address()).expect("a connection to the mock");
        stream
            .set_read_timeout(Some(HELD))
            .expect("a timeout of the read");
        stream
            .write_all(request("/v1/events/live").as_bytes())
            .expect("the client writes");
        let mut head = [0; 12];
        stream
            .read_exact(&mut head)
            .expect("the last connection within CONNECTIONS_MOST is answered");
        assert_eq!(&head, b"HTTP/1.1 200");
        let mut beyond = TcpStream::connect(api.address()).expect("a connection to the mock");
        beyond
            .set_read_timeout(Some(HELD))
            .expect("a timeout of the read");
        let _ = beyond.write_all(request("/v1/installation").as_bytes());
        let mut byte = [0; 1];
        let read = beyond.read(&mut byte);
        assert!(
            closed(read),
            "a connection beyond CONNECTIONS_MOST is answered or held, where accept() in mock_api/serve.rs closes it unanswered"
        );
        drop(held);
    }

    #[test]
    fn the_drop_wakes_an_accept_on_the_address_that_it_is_bound_to() {
        let mut bound = vec![
            SocketAddr::from((Ipv4Addr::LOCALHOST, 0)),
            SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0)),
        ];
        if TcpListener::bind((Ipv6Addr::LOCALHOST, 0)).is_ok() {
            bound.push(SocketAddr::from((Ipv6Addr::LOCALHOST, 0)));
        }
        for address in bound {
            let listener = TcpListener::bind(address).expect("a listener of the test");
            let at = listener.local_addr().expect("the address of the listener");
            let (woken, wake) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = listener.accept();
                let _ = woken.send(());
            });
            let _ = TcpStream::connect(waker(at));
            assert!(
                wake.recv_timeout(HELD).is_ok(),
                "an accept on {at} does not wake on a connection to {}: Drop of MockApi connects to waker(address) in mock_api/serve.rs, the bound address or the loopback of its family",
                waker(at)
            );
        }
    }

    #[test]
    fn the_drop_gives_up_an_accept_that_it_could_not_wake() {
        // The bound of the drop, five quarters of the wait of a request, lies past HELD: a drop
        // that waited for the accept would fail this test.
        let mut running = start_with(|options| options.request = HELD * 2);
        let mut api = running.api.take().expect("a server that runs");
        let address = api.address();
        api.wake_fails = true;
        let (dropped, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(api);
            let _ = dropped.send(());
        });
        let ended = done.recv_timeout(HELD).is_ok();
        // The accept that the drop left ends at this connection.
        let _ = TcpStream::connect(address);
        assert!(
            ended,
            "the drop of a server whose accept no connection wakes, as on a machine with no ephemeral port left, still waits after {HELD:?}: Drop of MockApi in mock_api/serve.rs joins the accept only where the connection that wakes it was made, and otherwise says so and leaves it"
        );
    }

    #[test]
    fn a_stream_ends_at_the_first_byte_that_its_client_sends() {
        let api = start(false);
        let mut connection = TcpStream::connect(api.address()).expect("a connection to the mock");
        connection
            .set_read_timeout(Some(HELD))
            .expect("a timeout of the read");
        let request = format!(
            "GET /v1/events/live HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n\r\n",
            api.address(),
            api.token().as_str()
        );
        connection
            .write_all(request.as_bytes())
            .expect("the client writes");
        let mut reader = BufReader::new(&connection);
        let (status, _) = client::read_head(&mut reader).expect("the head of the stream");
        assert_eq!(status, 200);
        (&connection)
            .write_all(b"more and more")
            .expect("the client writes on its stream");
        let mut rest = Vec::new();
        let read = io::Read::take(&mut reader, 4096).read_to_end(&mut rest);
        assert!(
            read.is_ok() || closed(read.map(|_| 0)),
            "a stream whose client sent bytes is still held after {HELD:?}: watch() in mock_api/serve.rs ends the stream at the first byte, as a server may"
        );
        assert!(
            rest.len() < 4096,
            "a stream whose client sent bytes goes on without end"
        );
    }

    /// Starts a server whose streams send no comment while a test runs, so that only the read of
    /// the connection can tell the server that the client of a stream is gone, once the stream has
    /// given its `caught_up`. Before that the server still writes to the stream, and a write that
    /// meets a reset tells it as well. With `hold` it starts with nothing of the log released, as
    /// [`start`] does.
    ///
    /// The one time that is left in a test of such a server is its silence, eight times [`HELD`],
    /// 160 seconds. A silence runs from the last frame that a stream wrote, whatever the mock
    /// serves meanwhile, so a test that takes longer than that between the `caught_up` of a stream
    /// and its end meets a comment after all. It is longer than the longest that a test of such a
    /// server waits for the check to end, `WRONG_ENDS` of the tests of `check.rs`.
    pub(crate) fn start_still(hold: bool) -> Running {
        start_with(|options| {
            options.hold = hold;
            options.alive = HELD * 8;
        })
    }

    /// Opens the stream with the client of the check and reads it up to `caught_up`, so that
    /// nothing is left unread when its client ends it: a close with bytes unread is a reset. The
    /// watch of the client holds it for four times [`HELD`], so that within `HELD` only its client
    /// ends it.
    fn caught_up(api: &MockApi) -> client::Opened {
        let mut opened = client::open(
            &api.address().to_string(),
            "/v1/events/live",
            &passing(api),
            HELD * 4,
        )
        .expect("the stream opens");
        assert_eq!(opened.status, 200, "the stream is served");
        frames_until(&mut opened.reader, |frame| {
            matches!(frame, Frame::CaughtUp(_))
        });
        opened
    }

    #[test]
    fn the_mock_counts_a_stream_that_its_client_closes_and_not_one_that_it_resets() {
        let api = start_still(false);
        let (status, mut reader) = open(&api, "/v1/events/live");
        assert_eq!(status, 200, "the stream is served");
        frames_until(&mut reader, |frame| matches!(frame, Frame::CaughtUp(_)));
        // A close in the usual way.
        drop(reader);
        // A reset: the client of the check drops its connection.
        drop(caught_up(&api));
        assert!(
            api.drain(),
            "the mock still serves {} streams whose clients are gone: watch() in mock_api/serve.rs ends a stream at its client's close and at its reset",
            api.streams()
        );
        assert_eq!(
            api.closed_streams(),
            1,
            "of a stream closed by its client and one reset, the mock counts {} as closed, where it counts the close alone: watch() in mock_api/serve.rs counts a stream whose read shows a close of its client (closed_by_its_client) while the stream runs",
            api.closed_streams()
        );
    }

    #[test]
    fn a_reset_is_no_close_of_the_client_whichever_of_a_write_and_a_read_met_it_first() {
        /// The two ends of a connection of the machine: the server's and the client's.
        fn pair() -> (TcpStream, TcpStream) {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port to listen");
            let address = listener.local_addr().expect("the address of the port");
            let client = TcpStream::connect(address).expect("a connection to the port");
            let (server, _) = listener.accept().expect("the connection");
            server
                .set_read_timeout(Some(HELD))
                .expect("a timeout of a read");
            (server, client)
        }
        /// Ends the connection with a reset, as the client of the check ends a stream.
        fn reset(client: TcpStream) {
            socket2::SockRef::from(&client)
                .set_linger(Some(Wait::ZERO))
                .expect("the linger of a socket");
            drop(client);
        }

        // A write meets the reset first: it fails once the reset has arrived. On Linux it takes
        // the error with it, and the read after it ends with no byte and no error.
        let (mut server, client) = pair();
        reset(client);
        let tick = Wait::from_millis(1);
        let mut waited = Wait::ZERO;
        while server.write(b"x").is_ok() && waited < HELD {
            client::pause(tick);
            waited += tick;
        }
        assert!(
            waited < HELD,
            "a write to a connection that its client reset still succeeds after {HELD:?}"
        );
        let read = server.read(&mut [0; 1]);
        assert!(
            !closed_by_its_client(&read, &server),
            "a read that ends in {read:?} after a write met the reset of the client counts as a close in the usual way: closed_by_its_client() in mock_api/serve.rs asks for the peer of the connection as well, since a system may give the error of a reset once"
        );

        // The read meets the reset first.
        let (mut server, client) = pair();
        reset(client);
        let read = server.read(&mut [0; 1]);
        assert!(
            !closed_by_its_client(&read, &server),
            "a read that ends in {read:?} at the reset of the client counts as a close in the usual way: closed_by_its_client() in mock_api/serve.rs"
        );

        // A close in the usual way, with nothing unread.
        let (mut server, client) = pair();
        drop(client);
        let read = server.read(&mut [0; 1]);
        assert!(
            closed_by_its_client(&read, &server),
            "a read that ends in {read:?} at a close of the client in the usual way does not count as one: closed_by_its_client() in mock_api/serve.rs"
        );
    }

    #[test]
    fn the_mock_gives_the_place_of_a_stream_back_after_a_reset() {
        let api = start_still(false);
        let mut held: Vec<client::Opened> = (0..STREAMS_MOST).map(|_| caught_up(&api)).collect();
        let address = api.address().to_string();
        let busy = client::open(&address, "/v1/events/live", &passing(&api), HELD)
            .expect("one stream past the most is answered");
        assert_eq!(busy.status, 503, "one stream past STREAMS_MOST is 503 busy");
        drop(busy);
        drop(held.pop());
        // The reset reaches the mock a moment later: it serves fewer than the most within HELD.
        let tick = Wait::from_millis(10);
        let mut waited = Wait::ZERO;
        while api.streams() >= STREAMS_MOST && waited < HELD {
            client::pause(tick);
            waited += tick;
        }
        assert!(
            api.streams() < STREAMS_MOST,
            "the mock still serves {STREAMS_MOST} streams {HELD:?} after the client of one reset it, where it gives the place of a stream back at once at its client's reset: watch() in mock_api/serve.rs ends the stream when its read ends in an error"
        );
        let again = caught_up(&api);
        drop((again, held));
    }

    #[test]
    fn a_start_replaces_a_stale_api_file() {
        let home = home();
        std::fs::create_dir_all(&home).expect("a home of the test");
        let file = home.join(API_FILE);
        std::fs::write(&file, r#"{"api":1,"port":1,"token":"stale"}"#)
            .expect("a stale api.json of a killed server");
        let api = MockApi::start(Options::new(seed::folder(), home.clone(), draw()))
            .expect("a server starts over a stale api.json");
        let text = std::fs::read_to_string(&file).expect("api.json lies in the home");
        let port = api.address().port();
        drop(api);
        let _ = std::fs::remove_dir_all(&home);
        let read: ApiFile = serde_json::from_str(&text).unwrap_or_else(|why| {
            panic!("the api.json of a start over a stale one does not read: {why}: {text}")
        });
        assert_eq!(
            read.port, port,
            "a start leaves the stale api.json of a killed server: write_api_file in mock_api/serve.rs writes it anew"
        );
    }

    #[test]
    fn an_answer_to_head_has_its_head_and_no_body_in_either_framing() {
        for chunked in [false, true] {
            let api = start_with(|options| options.chunked = chunked);
            let mut connection =
                TcpStream::connect(api.address()).expect("a connection to the mock");
            connection
                .set_read_timeout(Some(HELD))
                .expect("a timeout of the read");
            // The answer is read up to the close, which a request that says so is given.
            let request = format!(
                "HEAD /v1/installation HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
                api.address(),
                api.token().as_str()
            );
            connection
                .write_all(request.as_bytes())
                .expect("the client writes");
            let mut text = Vec::new();
            connection
                .read_to_end(&mut text)
                .expect("the answer to HEAD is read to its close");
            let text = String::from_utf8_lossy(&text);
            let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
            assert!(
                head.starts_with("HTTP/1.1 405") && head.contains("\r\nAllow: GET, POST"),
                "HEAD is not 405 with Allow: GET, POST (chunked: {chunked}): {head}"
            );
            assert_eq!(
                body, "",
                "the answer to HEAD has a body (chunked: {chunked}): write_reply in mock_api/serve.rs writes the head alone"
            );
        }
    }

    /// One answer read from a connection of the mock by its framing: its status, whether its head
    /// says `Connection: close`, and its body.
    fn answer_on(answers: &mut impl io::BufRead) -> (u16, bool, Vec<u8>) {
        let (status, headers) = client::read_head(answers).expect("the head of an answer");
        let closes = headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("connection") && value.eq_ignore_ascii_case("close")
        });
        let mut body = Vec::new();
        client::body_of(answers, &headers)
            .and_then(|mut framed| framed.read_to_end(&mut body))
            .expect("the body of an answer");
        (status, closes, body)
    }

    #[test]
    fn the_mock_keeps_a_connection_for_the_next_request_until_an_answer_says_that_it_closes() {
        let api = start(false);
        let address = api.address();
        let token = api.token().as_str().to_owned();
        let asked = |target: &str, more: &str| {
            format!(
                "GET {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\n{more}\r\n"
            )
        };
        // The door refuses it for want of a credential, before its body.
        let refused =
            |more: &str| format!("POST /v1/codes HTTP/1.1\r\nHost: {address}\r\n{more}\r\n");
        // What a client sends on one connection, one request after another, with the status of each
        // answer and whether the mock keeps the connection after it: the last of each case ends it.
        type Sent = Vec<(String, u16, bool)>;
        let cases: [(&str, Sent); 4] = [
            (
                "requests that pass, and one that the door refuses with no body",
                vec![
                    (asked("/v1/installation", ""), 200, true),
                    (asked("/v1/actor", "Connection: keep-alive\r\n"), 200, true),
                    (refused(""), 401, true),
                    (
                        asked("/v1/installation", "Connection: close\r\n"),
                        200,
                        false,
                    ),
                ],
            ),
            (
                "a refusal at the door before a body",
                vec![(refused("Content-Length: 2\r\n") + "ab", 401, false)],
            ),
            (
                "a request of HTTP/1.0",
                vec![(
                    asked("/v1/installation", "").replacen("HTTP/1.1", "HTTP/1.0", 1),
                    200,
                    false,
                )],
            ),
            (
                "a head that does not read",
                vec![("GET nothing HTTP/1.1\r\n\r\n".to_owned(), 400, false)],
            ),
        ];
        for (case, requests) in cases {
            let before = api.accepted();
            let connection = TcpStream::connect(address).expect("a connection to the mock");
            connection
                .set_read_timeout(Some(HELD))
                .expect("a timeout of the read");
            let mut answers = BufReader::new(&connection);
            for (request, status, kept) in &requests {
                (&connection)
                    .write_all(request.as_bytes())
                    .expect("the client writes");
                let (given, closes, _) = answer_on(&mut answers);
                assert_eq!(
                    (given, closes),
                    (*status, !kept),
                    "{case}: the mock answers {:?} with {given}, its answer saying Connection: close {closes}, where it answers {status} and says Connection: close where it closes the connection after the answer, and only there: serve_one in mock_api/serve.rs (the module doc, The connections)",
                    request.lines().next().unwrap_or_default()
                );
            }
            let read = answers.read(&mut [0; 1]);
            let shown = format!("{:?}", read.as_ref().map_err(io::Error::kind));
            assert!(
                closed(read),
                "{case}: the mock does not close the connection after an answer that says Connection: close, and the read of its client gave {shown}"
            );
            assert_eq!(
                api.accepted() - before,
                1,
                "{case}: the mock took more than one connection for the requests of one, where it keeps a connection for the next request while its answers do not say Connection: close"
            );
        }
    }

    /// The headers of a request that passes the door.
    fn passing(api: &MockApi) -> Vec<(&'static str, String)> {
        vec![
            ("Host", api.address().to_string()),
            ("Authorization", format!("Bearer {}", api.token().as_str())),
        ]
    }

    pub(super) fn get(api: &MockApi, target: &str) -> client::Answer {
        client::ask(
            &api.address().to_string(),
            "GET",
            target,
            &passing(api),
            b"",
        )
        .unwrap_or_else(|why| panic!("GET {target} is answered: {why}"))
    }

    pub(super) fn body<T: DeserializeOwned>(answer: &client::Answer) -> T {
        serde_json::from_slice(&answer.body).unwrap_or_else(|why| {
            panic!(
                "the answer {} reads: {why}: {}",
                answer.status,
                String::from_utf8_lossy(&answer.body)
            )
        })
    }

    /// The position that a cursor of the mock names.
    fn position(cursor: &Cursor) -> u32 {
        cursor
            .parts()
            .and_then(|(_, position)| position.parse().ok())
            .expect("a cursor of the mock names a position")
    }

    #[test]
    fn the_server_listens_on_the_loopback_address_only() {
        let api = start(false);
        let ip = api.address().ip();
        assert!(
            ip == std::net::IpAddr::V4(Ipv4Addr::LOCALHOST),
            "the mock server listens on {ip}, where the door of the contract has it bind 127.0.0.1 and no other address: see BIND in mock_api/serve.rs"
        );
    }

    #[test]
    fn api_json_lies_in_the_home_while_the_server_runs() {
        let mut running = start(false);
        let api = running.api.take().expect("a server that runs");
        let file = api.api_file().clone();
        let text = std::fs::read_to_string(&file).expect("api.json is written at the start");
        let read: ApiFile = serde_json::from_str(&text).expect("api.json reads");
        assert_eq!(
            (read.api, read.port),
            (MAJOR, api.address().port()),
            "api.json names another major or port than the server's: write_api_file in mock_api/serve.rs writes them"
        );
        assert!(
            read.token == *api.token(),
            "api.json holds another token than the server's: write_api_file in mock_api/serve.rs writes the token of the door"
        );
        drop(api);
        assert!(
            !file.exists(),
            "{} is left after the server stopped: Drop of MockApi removes it",
            file.display()
        );
    }

    /// The checkpoint that the views name for `released` events, found here and not by the reader
    /// of the format, so that a server that answers from another one fails.
    fn expected(views: &GoldenViews, released: u32) -> &Checkpoint {
        views
            .checkpoints
            .iter()
            .filter(|checkpoint| checkpoint.after <= released)
            .max_by_key(|checkpoint| checkpoint.after)
            .expect("a checkpoint at 0")
    }

    #[test]
    fn nothing_is_released_until_release_and_each_answer_comes_from_its_checkpoint() {
        let api = start(true);
        let views = seed::views();
        let len = u32::try_from(seed::events().len()).expect("a short log");
        for released in 0..=len {
            api.release(released);
            assert_eq!(api.released(), released);
            let page: RunPage = body(&get(&api, "/v1/runs"));
            let want = expected(&views, released);
            assert!(
                position(&page.cursor) == want.after
                    && page.at == want.at
                    && page.items == want.views.runs,
                "after release({released}) runs.list answers from the views after {} events at {}, where the greatest checkpoint at or below {released} is after {} at {}: the mock answers from GoldenLog::checkpoint(released) in mock_api/serve.rs",
                position(&page.cursor),
                page.at,
                want.after,
                want.at
            );
            let events: EventPage = body(&get(&api, "/v1/events?limit=1000"));
            assert_eq!(position(&events.cursor), released);
            assert!(
                events
                    .items
                    .iter()
                    .all(|item| position(item.cursor()) <= released),
                "events.list gives an event past release({released}): the mock reads the log up to what was released and no further, in Shared::read of mock_api/serve.rs"
            );
        }
        api.release(0);
        assert_eq!(
            api.released(),
            len,
            "release(0) took back what was released: MockApi::release keeps the greater of the two"
        );
    }

    #[test]
    fn the_door_refuses_before_any_route() {
        let api = start(false);
        let address = api.address().to_string();
        let token = format!("Bearer {}", api.token().as_str());
        let refused = |headers: Vec<(&str, String)>, code: ErrorCode| {
            let answer =
                client::ask(&address, "GET", "/v1/runs", &headers, b"").expect("an answer");
            let problem: Option<Problem> = serde_json::from_slice(&answer.body).ok();
            assert!(
                answer.status == code.status()
                    && problem
                        .as_ref()
                        .is_some_and(|problem| problem.error == code),
                "GET /v1/runs with {:?} is {} {}, where the door refuses it with {code}: the mock takes every route from admit(...)?.reach() in mock_api/serve.rs",
                headers.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
                answer.status,
                problem.map_or_else(
                    || "with no problem".to_owned(),
                    |problem| problem.error.to_string()
                )
            );
            let challenge = answer.header("WWW-Authenticate");
            assert_eq!(
                challenge.is_empty(),
                code.status() != 401,
                "a refusal {code} has WWW-Authenticate {challenge:?}, where a 401 and only a 401 has one: the mock answers a refusal with door::headers"
            );
        };
        refused(vec![("Host", address.clone())], ErrorCode::TokenMissing);
        refused(
            vec![
                ("Host", format!("evil.example:{}", api.address().port())),
                ("Authorization", token),
            ],
            ErrorCode::HostRefused,
        );
    }

    /// How many times each case of the close in stages runs: often enough that a reset, which
    /// loses the answer, would show.
    const STAGED_RUNS: usize = 25;

    #[test]
    fn an_answer_given_before_the_end_of_a_request_arrives_while_its_client_still_sends() {
        let api = start(false);
        let address = api.address().to_string();
        // The body that the client sends after the head, in pieces, without reading: past
        // BODY_MOST and within what the mock reads on after its answer.
        let sent = 40_000;
        let open = |more: &str| format!("POST /v1/open HTTP/1.1\r\nHost: {address}\r\n{more}\r\n");
        let cases = [
            (
                "a refusal at the door before a body",
                format!(
                    "POST /v1/codes HTTP/1.1\r\nHost: {address}\r\nContent-Length: {sent}\r\n\r\n"
                ),
                ErrorCode::TokenMissing,
            ),
            (
                "a body declared past BODY_MOST by its length",
                open(&format!("Content-Length: {sent}\r\n")),
                ErrorCode::BodyTooLarge,
            ),
            (
                "a chunked body past BODY_MOST",
                format!("{}{sent:x}\r\n", open("Transfer-Encoding: chunked\r\n")),
                ErrorCode::BodyTooLarge,
            ),
        ];
        let piece = [b'a'; 4096];
        for (case, head, code) in cases {
            for run in 1..=STAGED_RUNS {
                let mut connection =
                    TcpStream::connect(api.address()).expect("a connection to the mock");
                connection
                    .set_read_timeout(Some(HELD))
                    .expect("a timeout of the read");
                connection
                    .set_write_timeout(Some(HELD))
                    .expect("a timeout of the write");
                connection
                    .write_all(head.as_bytes())
                    .expect("the client writes the head");
                let mut written = 0;
                let mut write_error = None;
                while written < sent {
                    let size = piece.len().min(sent - written);
                    if let Err(error) = connection.write_all(&piece[..size]) {
                        write_error = Some(error.kind());
                        break;
                    }
                    written += size;
                }
                let mut answer = Vec::new();
                let read = connection.read_to_end(&mut answer);
                let _ = socket2::SockRef::from(&connection).set_linger(Some(Wait::ZERO));
                let status = format!("HTTP/1.1 {} ", code.status());
                assert!(
                    read.is_ok() && answer.starts_with(status.as_bytes()),
                    "{case}, run {run} of {STAGED_RUNS}: the client that is still sending reads {:?} with {:?} after {written} bytes of its body (its write ended {write_error:?}), where it reads the answer {} {code}: the mock closes in stages after an answer given before the end of a request (close_in_stages in mock_api/serve.rs; RFC 9112, 9.6)",
                    String::from_utf8_lossy(&answer[..answer.len().min(60)]),
                    read.map_err(|error| error.kind()),
                    code.status()
                );
            }
        }
    }

    /// Reads the frames of a stream up to and with the first that `until` takes.
    fn frames_until(reader: &mut impl io::BufRead, until: impl Fn(&Frame) -> bool) -> Vec<Frame> {
        let mut frames = Vec::new();
        loop {
            let text = client::next_frame(reader)
                .expect("the stream reads")
                .expect("the stream goes on");
            let frame = Frame::read(&text)
                .unwrap_or_else(|why| panic!("{text:?} is a frame: {why}"))
                .expect("a frame of this build");
            let done = until(&frame);
            frames.push(frame);
            if done {
                return frames;
            }
        }
    }

    pub(super) fn open(api: &MockApi, target: &str) -> (u16, BufReader<TcpStream>) {
        let stream = client::send(
            &api.address().to_string(),
            "GET",
            target,
            &passing(api),
            b"",
        )
        .expect("the stream is asked");
        let mut reader = BufReader::new(stream);
        let (status, _) = client::read_head(&mut reader).expect("the head of the stream");
        (status, reader)
    }

    #[test]
    fn the_stream_gives_the_backlog_then_caught_up_then_each_release() {
        let api = start(true);
        let first: RunPage = body(&get(&api, "/v1/runs"));
        api.release(5);
        let target = format!("/v1/events/live?after={}", first.cursor.as_str());
        let (status, mut reader) = open(&api, &target);
        assert_eq!(status, 200);
        let frames = frames_until(&mut reader, |frame| matches!(frame, Frame::CaughtUp(_)));
        assert_eq!(frames.first(), Some(&Frame::Retry));
        let positions: Vec<u32> = frames
            .iter()
            .filter_map(|frame| match frame {
                Frame::Event(item) => Some(position(item.cursor())),
                _ => None,
            })
            .collect();
        assert_eq!(
            positions,
            [1, 2, 3, 4, 5],
            "the backlog after position 0, with 5 released, is not positions 1 to 5 once each: the mock starts the stream at live::start_after and reads up to what was released, in Shared::stream of mock_api/serve.rs"
        );
        api.release(8);
        let frames = frames_until(
            &mut reader,
            |frame| matches!(frame, Frame::Event(item) if position(item.cursor()) == 8),
        );
        let positions: Vec<u32> = frames
            .iter()
            .filter_map(|frame| match frame {
                Frame::Event(item) => Some(position(item.cursor())),
                _ => None,
            })
            .collect();
        assert_eq!(
            positions,
            [6, 7, 8],
            "what came after the backlog, on release(8), is not positions 6 to 8 once each: the mock wakes each stream on a release and reads from what it sent last, in Shared::stream of mock_api/serve.rs"
        );
        frames_until(&mut reader, |frame| *frame == Frame::Alive);
    }

    /// The mock refuses the requests of a route as often as it is asked to and those of no other, for every
    /// route of the contract: also one that takes no credential, one of a resource that it does not serve, and
    /// one that the door refuses for the setting steer.
    #[test]
    fn every_route_is_busy_as_often_as_asked_and_no_other_with_it() {
        let api = start(false);
        let address = api.address().to_string();
        let ask = |asked: &Route| {
            let mut headers = passing(&api);
            if asked.takes == Takes::Code {
                headers.pop();
            }
            let (method, path) = (asked.method.name(), asked.example_path());
            let answer = client::ask(&address, method, &path, &headers, b"")
                .unwrap_or_else(|why| panic!("{method} {path} is answered: {why}"));
            let is_busy = answer.status == 503;
            if is_busy {
                assert_eq!(body::<Problem>(&answer).error, ErrorCode::Busy, "{path}");
            }
            is_busy
        };
        for (n, asked) in ROUTES.iter().enumerate() {
            assert!(api.busy_on(asked.id, 1), "{}", asked.id);
            let other = &ROUTES[(n + 1) % ROUTES.len()];
            assert!(!ask(other), "{} for {}", other.id, asked.id);
            assert!(ask(asked), "{}", asked.id);
            assert!(!ask(asked), "{} once more", asked.id);
        }
        let named = api.busy_on("no.such.route", 1);
        assert!(!named, "no route of the contract has this id");
    }

    /// The mock keeps no command that it refused as busy, and takes the same command after it. One that it
    /// took before is refused as well while it is busy, and then answered as before.
    #[test]
    fn a_command_that_met_a_busy_server_is_taken_when_it_is_sent_again() {
        let api = start(false);
        let declared: One<DeclaredRules> = body(&get(&api, "/v1/inbox/rules/declared"));
        let rules = declared.item.confirmation().expect("what may be confirmed");
        let rules = serde_json::to_vec(&rules).expect("the body of the confirmation");
        let confirm = || {
            let mut headers = passing(&api);
            headers.push((COMMAND, "019af463-8f9b-7c00-8abc-000000000023".to_owned()));
            let address = api.address().to_string();
            let path = "/v1/inbox/rules/confirm";
            let answer = client::ask(&address, "POST", path, &headers, &rules);
            answer.expect("the confirmation is answered")
        };
        api.busy_on("inbox.rules.confirm", 2);
        assert_eq!([confirm().status, confirm().status], [503, 503]);
        let taken = confirm();
        assert_eq!(taken.status, 202, "the same command, sent again");
        api.busy_on("inbox.rules.confirm", 1);
        assert_eq!(confirm().status, 503, "of a command that was taken, too");
        let again = confirm();
        assert_eq!((again.status, again.body), (202, taken.body), "as before");
    }

    /// A mock that is started with answers under way gives its six in the list, and takes another answer
    /// to each from a client that names the one in force, and from no other. A mock that is not gives none.
    #[test]
    fn a_mock_with_answers_under_way_lists_them_and_takes_another_to_each() {
        let answered = |api: &MockApi| {
            let page: InboxPage = body(&get(api, "/v1/inbox?limit=1000"));
            let mut items = page.items;
            items.retain(|item| item.state == ItemState::Answered);
            items
        };
        assert_eq!(answered(&start(false)), [], "no log says how far one came");
        let api = start_with(|options| options.answers = true);
        let made = answered(&api);
        let went_of = |item: &InboxItemView| item.answer.as_ref()?.went.clone();
        let went: Vec<_> = made.iter().filter_map(went_of).collect();
        assert_eq!(
            went,
            [
                Went::OnItsWay,
                Went::NotReached,
                Went::NeedsWords,
                Went::AnotherCall,
                Went::RuleOver,
                Went::Unknown
            ]
        );
        let mut sent = 0;
        let mut denies = |item: &InboxItemView, seen: Option<EventId>| {
            sent += 1;
            let mut headers = passing(&api);
            headers.push((COMMAND, format!("019af463-8f9b-7c20-8abc-{sent:012}")));
            let answer = client::ask(
                &api.address().to_string(),
                "POST",
                &format!("/v1/inbox/{}/answer", item.item),
                &headers,
                serde_json::json!({ "choice": 1, "seen": seen })
                    .to_string()
                    .as_bytes(),
            )
            .expect("the answer is answered");
            let refused = serde_json::from_slice::<Problem>(&answer.body);
            (answer.status, refused.ok().map(|problem| problem.error))
        };
        let conflict = (409, Some(ErrorCode::CommandConflict));
        for (item, other) in made.iter().zip(made.iter().cycle().skip(1)) {
            let event_of = |item: &InboxItemView| item.answer.as_ref().map(|answer| answer.event);
            let what = went_of(item);
            assert_eq!(denies(item, event_of(other)), conflict, "{what:?}, stale");
            assert_eq!(denies(item, None), conflict, "{what:?}, none seen");
            assert_eq!(denies(item, event_of(item)), (202, None), "{what:?}");
        }
    }

    /// The numbers of the six stay as they are while the log raises more items. A golden log has no checkpoint
    /// between two raises, so no release shows it, and the mock is asked for its inbox at each state of the log.
    #[test]
    fn a_later_raise_moves_no_number_of_an_answer_under_way() {
        let api = start_with(|options| options.answers = true);
        let end = api.shared.log.checkpoint(api.released());
        let at = |after| {
            let items = api.shared.inbox(&Checkpoint {
                after,
                ..end.clone()
            });
            let under_way = |item: &InboxItemView| {
                let went = item.answer.as_ref().and_then(|answer| answer.went.as_ref());
                went.is_some()
            };
            let (made, raised): (Vec<_>, Vec<_>) = items.into_iter().partition(under_way);
            let numbers: Vec<_> = made.iter().map(|item| (item.item, item.number)).collect();
            (numbers, raised.len())
        };
        let last = at(end.after);
        let mut fewer = 0;
        for after in 0..end.after {
            let (numbers, raised) = at(after);
            if !numbers.is_empty() {
                assert_eq!(numbers, last.0, "after {after} events");
                fewer += u32::from(raised < last.1);
            }
        }
        assert!(
            fewer > 0,
            "the seed log raises an item after its first permission"
        );
    }

    #[test]
    fn one_stream_more_than_the_most_is_busy() {
        let api = start(false);
        let mut open_streams = Vec::new();
        for _ in 0..STREAMS_MOST {
            let (status, mut reader) = open(&api, "/v1/events/live");
            assert_eq!(status, 200);
            frames_until(&mut reader, |frame| matches!(frame, Frame::CaughtUp(_)));
            open_streams.push(reader);
        }
        let busy = get(&api, "/v1/events/live");
        let problem: Problem = body(&busy);
        assert_eq!((busy.status, problem.error), (503, ErrorCode::Busy));
    }

    /// The silence of the streams of a test of the comment: short, so that the test is quick, and
    /// long beside one try of the test, so that a mock that starts a silence anew at each signal
    /// of its condition sends no comment while the test goes on. That holds while each try is
    /// shorter than the silence: a runner that holds one try past it lets such a mock comment and
    /// pass, and no right mock fails.
    const SILENCE: Wait = Wait::from_millis(500);

    /// The pause of one try of a test of the stream: a tenth of [`SILENCE`].
    const TRY: Wait = Wait::from_millis(50);

    /// The tries of a test of the comment. Their pauses sum to 50 seconds at the least, a hundred
    /// times [`SILENCE`].
    const TRIES: u32 = 1000;

    /// Reads the next frame of a stream on a thread of its own, so that the test goes on
    /// meanwhile, and tells it over the channel that this returns: the frame, or what came in its
    /// place. The read waits with no timeout of its own, so that the tries of the test are its one
    /// bound: the drop of the server at the end of the test ends it.
    fn next_on_a_thread(
        mut reader: BufReader<TcpStream>,
    ) -> std::sync::mpsc::Receiver<Result<Frame, String>> {
        reader
            .get_ref()
            .set_read_timeout(None)
            .expect("a read with no timeout");
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let next = match client::next_frame(&mut reader) {
                Ok(Some(text)) => match Frame::read(&text) {
                    Ok(Some(frame)) => Ok(frame),
                    other => Err(format!("{text:?}, which reads as {other:?}")),
                },
                Ok(None) => Err("the end of the stream".to_owned()),
                Err(error) => Err(format!("an error of the read: {error}")),
            };
            let _ = tell.send(next);
        });
        told
    }

    /// Waits a try at a time for what `told` tells, doing `each` before every try, and gives what
    /// came, or `None` where [`TRIES`] tries passed first. The pauses of the tries sum to
    /// 50 seconds at the least, a hundred times [`SILENCE`].
    fn within_tries<T>(
        told: &std::sync::mpsc::Receiver<T>,
        mut each: impl FnMut(u32),
    ) -> (Option<T>, u32) {
        for tried in 1..=TRIES {
            each(tried);
            match told.recv_timeout(TRY) {
                Ok(came) => return (Some(came), tried),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return (None, tried),
            }
        }
        (None, TRIES)
    }

    #[test]
    fn a_stream_gets_its_comment_while_the_mock_answers_other_requests() {
        let api = start_with(|options| options.alive = SILENCE);
        let (status, mut reader) = open(&api, "/v1/events/live");
        assert_eq!(status, 200, "the stream is served");
        frames_until(&mut reader, |frame| matches!(frame, Frame::CaughtUp(_)));
        let next = next_on_a_thread(reader);
        // Each request signals the condition of the mock when its connection ends, a try apart,
        // a tenth of the silence.
        let (came, asked) = within_tries(&next, |_| {
            let answer = get(&api, "/v1/installation");
            assert_eq!(answer.status, 200, "the mock answers /v1/installation");
        });
        assert!(
            came == Some(Ok(Frame::Alive)),
            "the stream of a mock that answered {asked} other requests meanwhile, each followed by a pause of {TRY:?}, gave {came:?} after its caught_up (None for no frame), where a comment follows every silence of Options::alive ({SILENCE:?}) whatever else the mock serves: Shared::stream in mock_api/serve.rs measures a silence from the last frame that it wrote, in one wait across every wake-up of its condition"
        );
    }

    /// Writes into `folder` the seed log with `more` copies of one of its events after it, and
    /// gives a run of the seed log that neither the copied event nor any text of its id states: a
    /// stream narrowed to that run is given nothing of the copies, not even a `left`. Each copy is
    /// the text that its id holds already, which a store keeps out as the format says
    /// (`golden.rs`), and a checkpoint at the end of the copies, a copy of the last one, reflects
    /// the whole log.
    fn padded(folder: &std::path::Path, more: u32) -> RunId {
        let events = seed::events();
        let stated: Vec<Stated> = events
            .iter()
            .map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a line of the seed log");
                Stated::of(&raw).expect("a line of the seed log states its event")
            })
            .collect();
        let (copied, run) = stated
            .iter()
            .enumerate()
            .find_map(|(at, event)| {
                let once = stated.iter().filter(|other| other.id == event.id).count() == 1;
                event.run.filter(|_| once).map(|run| (at, run))
            })
            .expect("an event of a run in the seed log whose id no other line states");
        let mut views = seed::views();
        let mut last = views.checkpoints.last().expect("a last checkpoint").clone();
        let other = last
            .views
            .runs
            .iter()
            .map(|view| view.run.id)
            .find(|id| *id != run)
            .expect("a second run in the seed log");
        last.after += more;
        views.checkpoints.push(last);
        let mut text = seed::events_text();
        for _ in 0..more {
            text.push_str(&events[copied]);
            text.push('\n');
        }
        let views = serde_json::to_string(&views).expect("the views write as JSON");
        std::fs::create_dir_all(folder).expect("the folder of the padded log");
        std::fs::write(folder.join(super::super::golden::EVENTS), text)
            .expect("the events of the padded log");
        std::fs::write(folder.join(super::super::golden::VIEWS), views)
            .expect("the views of the padded log");
        other
    }

    /// Starts a server on the seed log padded with `more` copies of one event, the seed log
    /// released and the copies held, with the options changed by `change`, and gives it with a run
    /// that no copy states.
    fn start_padded(more: u32, change: impl FnOnce(&mut Options)) -> (Running, RunId, u32) {
        let mut run = None;
        let api = start_with(|options| {
            options.hold = true;
            options.log = options.home.join("padded");
            run = Some(padded(&options.log, more));
            change(options);
        });
        let len = u32::try_from(seed::events().len()).expect("a short seed log");
        api.release(len);
        (api, run.expect("the padded log names a run"), len)
    }

    #[test]
    fn a_stream_gets_its_comment_while_the_releases_give_it_nothing() {
        let (api, run, len) = start_padded(TRIES, |options| options.alive = SILENCE);
        let (status, mut reader) = open(&api, &format!("/v1/events/live?run={run}"));
        assert_eq!(status, 200, "the stream narrowed to a run is served");
        frames_until(&mut reader, |frame| matches!(frame, Frame::CaughtUp(_)));
        let next = next_on_a_thread(reader);
        // Each try releases one more copy, which the narrowing admits nothing of, a tenth of the
        // silence after the one before.
        let (came, released) = within_tries(&next, |tried| api.release(len + tried));
        assert!(
            came == Some(Ok(Frame::Alive)),
            "the stream narrowed to run={run}, while {released} releases that it admits nothing of came {TRY:?} apart, gave {came:?} after its caught_up (None for no frame), where a comment follows every silence of Options::alive ({SILENCE:?}) and a release that gives the stream nothing ends no silence: Shared::stream in mock_api/serve.rs reads a release within its wait and waits on where the release gave it nothing"
        );
    }

    #[test]
    fn settle_returns_once_a_stream_noted_a_release_that_gave_it_nothing() {
        // No comment and no look of settle of its own comes within the tries of this test: the
        // silence is four times HELD, and settle looks at the state again at each quarter of a cut
        // off of sixteen times HELD. The test holds the note. It holds the signal of the note only
        // where settle waits before the stream notes the release: where the stream notes it first,
        // settle returns at its first look, and the order of the two threads decides which.
        let (api, run, len) = start_padded(1, |options| {
            options.alive = HELD * 4;
            options.cut_off = HELD * 16;
        });
        let (status, mut reader) = open(&api, &format!("/v1/events/live?run={run}"));
        assert_eq!(status, 200, "the stream narrowed to a run is served");
        frames_until(&mut reader, |frame| matches!(frame, Frame::CaughtUp(_)));
        api.release(len + 1);
        let (settled, done) = std::sync::mpsc::channel();
        let (came, given) = std::thread::scope(|scope| {
            scope.spawn(|| {
                api.settle();
                let _ = settled.send(());
            });
            // A wake of the stream and a read of one position are all that settle waits for: the
            // pauses of the tries sum to 50 seconds at the least, more than HELD and less than the
            // silence and the bound of settle.
            let (came, _) = within_tries(&done, |_| {});
            let given: Vec<u32> = api.shared.lock().given.values().copied().collect();
            // The end of the stream ends the wait of settle, where the test failed.
            drop(reader);
            (came, given)
        });
        assert!(
            came.is_some() && given == [len + 1],
            "settle did not return within the tries of the test, or returned before the stream noted the release of a copy that its narrowing admits nothing of: the stream has given {given:?} of {} released. Shared::stream in mock_api/serve.rs notes what it has given within its wait, also where a release gave it nothing, and settle waits for that note",
            len + 1
        );
    }

    #[test]
    fn the_router_sees_each_session_of_the_log_with_its_first_decision_and_no_prediction() {
        let api = start(false);
        let sessions: Page<SessionView> = body(&get(&api, "/v1/sessions"));
        let placements: Page<hive_api::contract::views::PlacementView> =
            body(&get(&api, "/v1/placements"));
        let page: Page<RouterSessionView> = body(&get(&api, "/v1/router/sessions"));
        assert_eq!(
            page.items
                .iter()
                .map(|view| view.session)
                .collect::<Vec<_>>(),
            sessions
                .items
                .iter()
                .map(|view| view.session.id)
                .collect::<Vec<_>>(),
            "the list of the router holds every session, in the order of sessions.list"
        );
        assert!(
            !placements.items.is_empty(),
            "the seed log holds a decision of the router"
        );
        for (view, session) in page.items.iter().zip(&sessions.items) {
            let decided = placements
                .items
                .iter()
                .find(|placement| placement.session == view.session);
            let want = decided.map_or(RouterDecision::Undecided, |placement| {
                RouterDecision::Decided {
                    event: placement.event,
                    decided: Box::new(placement.decided.clone()),
                }
            });
            assert_eq!(
                view.decision, want,
                "a session reads as decided where placements.list holds a decision for it, and as undecided where it holds none"
            );
            assert_eq!(
                (view.requests, view.measured),
                (session.requests, session.cost),
                "the requests and the measured cost are those of the session"
            );
            assert_eq!(
                (view.prediction, view.drift),
                (None, None),
                "a golden log holds no request one by one, so the mock predicts nothing and judges no model"
            );
        }
        let run = sessions.items[0].run;
        let of_run: Page<RouterSessionView> =
            body(&get(&api, &format!("/v1/router/sessions?run={run}")));
        assert!(
            !of_run.items.is_empty()
                && of_run.items.len() < page.items.len()
                && of_run.items.iter().all(|view| view.run == run),
            "the list narrows to the sessions of one run"
        );
    }

    /// The views of the last checkpoint of the seed log, with the session that the router decided
    /// for decided three times: at the time of the seed's decision with the least event id, and
    /// twice a minute before it, the one with the greater event id first in the list. Gives the
    /// views, the session and its first decision: of the two a minute before, the one with the
    /// less id, which neither the least id alone, nor the latest, nor the earliest by `at` alone
    /// in the order of the list names.
    pub(crate) fn decided_thrice() -> (Views, SessionId, RouterDecision) {
        let mut views = seed::views()
            .checkpoints
            .pop()
            .expect("the seed log has a checkpoint")
            .views;
        let decided = views
            .placements
            .first()
            .cloned()
            .expect("the seed log holds a decision of the router");
        let id = |last: &str| -> hive_core::event::EventId {
            format!("01a24a9e-f0a0-700e-8009-0000000000{last}")
                .parse()
                .expect("an id of the test reads as an event id")
        };
        let earlier =
            hive_core::time::Timestamp::from_unix_millis(decided.at.unix_millis() - 60_000)
                .expect("a time of the test");
        let made = |event, at| hive_api::contract::views::PlacementView {
            event,
            at,
            ..decided.clone()
        };
        views
            .placements
            .retain(|placement| placement.session != decided.session);
        views.placements.extend([
            made(id("a0"), decided.at),
            made(id("c0"), earlier),
            made(id("b0"), earlier),
        ]);
        let first = RouterDecision::Decided {
            event: id("b0"),
            decided: Box::new(decided.decided.clone()),
        };
        (views, decided.session, first)
    }

    /// The views of [`decided_thrice`], with two workers hosted in the session decided three times:
    /// the one of the greater id decided once, and the other twice, both of its decisions before
    /// the first of the session's own, so that a server that takes the first placement of the
    /// session whatever its agent gives the decision of a worker as the session's. Gives the views,
    /// the session, its own first decision, and the decisions of the workers as the list gives
    /// them: the first of each, in the order of the ids of the agents.
    pub(crate) fn with_workers() -> (Views, SessionId, RouterDecision, Vec<WorkerDecision>) {
        let (mut views, session, first) = decided_thrice();
        let own = views
            .placements
            .iter()
            .find(|placement| placement.session == session)
            .cloned()
            .expect("the session decided three times has a decision");
        let mut workers: Vec<AgentId> = ["a1f0c2e17b6d04e58", "b2e9d3f28c7e15f69"]
            .into_iter()
            .map(|harness_id| {
                let harness_id = hive_core::id::ExternalId::try_from(harness_id.to_owned())
                    .expect("a text of the test is an id of the harness");
                AgentId::worker(session, &harness_id)
            })
            .collect();
        workers.sort();
        let id = |last: &str| -> hive_core::event::EventId {
            format!("01a24a9e-f0a0-700e-8009-0000000000{last}")
                .parse()
                .expect("an id of the test reads as an event id")
        };
        let before = |minutes: i64| {
            hive_core::time::Timestamp::from_unix_millis(own.at.unix_millis() - minutes * 60_000)
                .expect("a time of the test")
        };
        let made = |event, at, agent| PlacementView {
            event,
            at,
            agent,
            ..own.clone()
        };
        views.placements.extend([
            made(id("d0"), before(3), workers[1]),
            made(id("e0"), before(2), workers[0]),
            made(id("f0"), before(3), workers[0]),
        ]);
        let decided = own.decided.clone();
        let given = vec![
            WorkerDecision::new(workers[0], id("f0"), decided.clone()),
            WorkerDecision::new(workers[1], id("d0"), decided),
        ];
        (views, session, first, given)
    }

    #[test]
    fn a_decision_of_a_worker_hosted_in_a_session_is_given_under_workers_and_not_as_the_sessions() {
        let (views, session, first, workers) = with_workers();
        let view = views
            .sessions
            .iter()
            .find(|view| view.session.id == session)
            .expect("the session with workers is a session of the views");
        let item = router_session(view, &views);
        assert_eq!(
            item.decision, first,
            "the decision of a session is the first placement whose agent is the agent of the session, and never one of a worker hosted in it (RouterSessionView::decision in contract/router.rs, router_session() in mock_api/serve.rs)"
        );
        assert_eq!(
            item.workers, workers,
            "each worker hosted in the session has its first decision under workers, in the order of the ids of the agents (RouterSessionView::workers)"
        );
        let others: Vec<RouterSessionView> = views
            .sessions
            .iter()
            .filter(|other| other.session.id != session)
            .map(|other| router_session(other, &views))
            .collect();
        assert!(
            others.iter().all(|item| item.workers.is_empty()),
            "a session with no worker decided has none: {others:?}"
        );
    }

    #[test]
    fn the_first_decision_of_a_session_is_the_earliest_and_of_those_at_one_time_the_least_id() {
        let (views, session, first) = decided_thrice();
        let view = views
            .sessions
            .iter()
            .find(|view| view.session.id == session)
            .expect("the session decided three times is a session of the views");
        assert_eq!(
            router_session(view, &views).decision,
            first,
            "of the decisions of a session, the router's list names the first: the earliest by at, and of those at the same at the one with the least event id (RouterDecision::Decided in contract/router.rs, router_session() in mock_api/serve.rs)"
        );
    }

    #[test]
    fn a_resource_that_the_mock_is_started_without_is_not_served() {
        let api = start_with(|options| options.without = vec![Resource::Router]);
        let installation: Installation = body(&get(&api, "/v1/installation"));
        assert!(
            !installation.serves.contains(&Resource::Router)
                && installation.serves.contains(&Resource::Placements),
            "the installation names every resource but the one that the mock was started without: {:?}",
            installation.serves
        );
        for target in ["/v1/router/sessions", "/v1/router/sessions?nothing=1"] {
            let answer = get(&api, target);
            let problem: Problem = body(&answer);
            assert_eq!(
                (answer.status, problem.error),
                (501, ErrorCode::NotBuilt),
                "GET {target} of a resource that the mock does not serve is 501 not_built, before its query is read"
            );
        }
        assert_eq!(
            get(&api, "/v1/placements").status,
            200,
            "a resource that it serves is answered"
        );
    }

    /// The id of a finding of the test, by its last digits.
    fn finding_id(last: u8) -> hive_core::event::EventId {
        format!("01a24b00-0000-700e-8f00-0000000000{last:02x}")
            .parse()
            .expect("an id of the test reads as an event id")
    }

    /// Writes into `folder` the seed log with findings after it: three findings of detectors in
    /// two runs of two projects, of which two at one time and in the order of the log the one with
    /// the greater id first; a finding of the first version of the kind; a finding of the
    /// diagnosis; and a finding of a detector in no run. A checkpoint at the end, a copy of the last
    /// one of the seed, reflects the whole log. Gives the run and the agent of the first finding,
    /// and the run of the second.
    fn with_findings(folder: &std::path::Path) -> (RunId, AgentId, RunId) {
        let mut views = seed::views();
        let mut last = views.checkpoints.last().expect("a last checkpoint").clone();
        let first = last
            .views
            .runs
            .last()
            .expect("a run of the seed")
            .run
            .clone();
        let other = last
            .views
            .runs
            .iter()
            .find(|view| view.run.project != first.project)
            .expect("a run of another project in the seed")
            .run
            .id;
        let agent = last
            .views
            .agents
            .iter()
            .find(|view| view.agent.run == first.id)
            .expect("an agent of the first run")
            .agent
            .id;
        let node = views.installation.node;
        let rule = |name: &str| format!(r#"{{"kind":"rule","rule":"{name}","project":null}}"#);
        let body = |digit: char| format!("sha256:{}", digit.to_string().repeat(64));
        let event = |id: u8,
                     at: &str,
                     run: Option<RunId>,
                     by: Option<AgentId>,
                     actor: &str,
                     version: u8,
                     data: String| {
            let run = run.map_or("null".to_owned(), |run| format!("\"{run}\""));
            let by = by.map_or("null".to_owned(), |agent| format!("\"{agent}\""));
            format!(
                r#"{{"id":"{}","at":"2026-12-06T{at}.000Z","node":"{node}","source":"hive","run":{run},"agent":{by},"session":null,"turn":null,"actor":{actor},"kind":"analysis.finding_recorded","version":{version},"data":{data}}}"#,
                finding_id(id)
            )
        };
        let data = |id: u8,
                    about: &str,
                    agent: Option<AgentId>,
                    numbers: &str,
                    rests_on: u32,
                    subject: &str| {
            let agent = agent.map_or("null".to_owned(), |agent| format!("\"{agent}\""));
            let events = (0..rests_on.min(32))
                .map(|at| format!(r#""01a24c00-0000-7ff0-8f00-00000000{id:02x}{at:02x}""#))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                r#"{{"id":"01a24b00-0000-7ff0-8f00-0000000000{id:02x}","about":"{about}","class":null,"step":null,"role":null,"agent":{agent},"runs":[],"numbers":[{numbers}],"events":[{events}],"rests_on":{rests_on},"subject":{subject},"statement":null,"evidence":null}}"#
            )
        };
        let lines = [
            event(
                1,
                "09:59:30",
                Some(first.id),
                None,
                &rule("opening-block"),
                2,
                data(
                    1,
                    "cost",
                    Some(agent),
                    r#"{"name":"opening","value":{"kind":"tokens","tokens":81303}},{"name":"resent_share","value":{"kind":"share","share":986000}}"#,
                    40,
                    r#""model-standard-1""#,
                ),
            ),
            event(
                3,
                "09:59:00",
                Some(other),
                None,
                &rule("rotations"),
                2,
                data(
                    3,
                    "time",
                    None,
                    r#"{"name":"rotations","value":{"kind":"count","count":5}}"#,
                    5,
                    "null",
                ),
            ),
            event(
                2,
                "09:59:00",
                Some(first.id),
                None,
                &rule("tree-idle"),
                2,
                data(
                    2,
                    "time",
                    None,
                    r#"{"name":"idle","value":{"kind":"duration","duration":5460000}}"#,
                    2,
                    "null",
                ),
            ),
            event(
                4,
                "09:58:00",
                Some(first.id),
                None,
                &rule("coordinator-share"),
                1,
                format!(
                    r#"{{"id":"01a24b00-0000-7ff0-8f00-000000000004","about":"cost","class":null,"step":null,"role":null,"agent":null,"runs":[],"statement":"{}","evidence":"{}"}}"#,
                    body('a'),
                    body('b')
                ),
            ),
            event(
                5,
                "09:59:45",
                Some(first.id),
                Some(agent),
                "null",
                2,
                data(
                    5,
                    "reliability",
                    None,
                    r#"{"name":"failed","value":{"kind":"count","count":1}}"#,
                    1,
                    "null",
                ),
            ),
            event(
                6,
                "09:59:50",
                None,
                None,
                &rule("rotations"),
                2,
                data(
                    6,
                    "time",
                    None,
                    r#"{"name":"rotations","value":{"kind":"count","count":3}}"#,
                    3,
                    "null",
                ),
            ),
        ];
        let mut text = seed::events_text();
        for line in &lines {
            assert!(
                matches!(line.parse::<ReadEvent>(), Ok(ReadEvent::Read(_))),
                "a finding of the test is an event of this build: {line}"
            );
            text.push_str(line);
            text.push('\n');
        }
        last.after += u32::try_from(lines.len()).expect("a few lines");
        views.checkpoints.push(last);
        let views = serde_json::to_string(&views).expect("the views write as JSON");
        std::fs::create_dir_all(folder).expect("the folder of the log with findings");
        std::fs::write(folder.join(super::super::golden::EVENTS), text)
            .expect("the events of the log with findings");
        std::fs::write(folder.join(super::super::golden::VIEWS), views)
            .expect("the views of the log with findings");
        (first.id, agent, other)
    }

    #[test]
    fn the_findings_are_those_of_the_detectors_newest_first_narrowed_and_paged() {
        let mut made = None;
        let api = start_with(|options| {
            options.log = options.home.join("findings");
            made = Some(with_findings(&options.log));
        });
        let (run, agent, other) = made.expect("the log with findings is written");
        let ids = |target: &str| -> Vec<hive_core::event::EventId> {
            let page: Page<FindingView> = body(&get(&api, target));
            page.items.iter().map(|view| view.event).collect()
        };
        assert_eq!(
            ids("/v1/findings"),
            [1, 3, 2, 4].map(finding_id),
            "the findings of the detectors in a run, newest first by at and then by the id of the event: no finding of the diagnosis and none in no run (findings() in mock_api/serve.rs)"
        );
        assert_eq!(
            ids(&format!("/v1/findings?run={run}")),
            [1, 2, 4].map(finding_id),
            "the findings narrowed to one run"
        );
        let project = |run: RunId| {
            let page: Page<hive_api::contract::views::RunView> = body(&get(&api, "/v1/runs"));
            page.items
                .iter()
                .find(|view| view.run.id == run)
                .expect("a run of the seed")
                .run
                .project
        };
        assert_eq!(
            ids(&format!("/v1/findings?project={}", project(other))),
            [finding_id(3)],
            "the findings narrowed to the project of the other run"
        );
        let mut walked = Vec::new();
        let mut target = "/v1/findings?limit=1".to_owned();
        for _ in 0..5 {
            let page: Page<FindingView> = body(&get(&api, &target));
            walked.extend(page.items.iter().map(|view| view.event));
            match page.next {
                Some(next) => target = format!("/v1/findings?limit=1&next={}", next.as_str()),
                None => break,
            }
        }
        assert_eq!(
            walked,
            [1, 3, 2, 4].map(finding_id),
            "a walk of one item a page"
        );
        let page: Page<FindingView> = body(&get(&api, &format!("/v1/findings?run={run}")));
        let first = page.items.first().expect("a finding of the run");
        let opening: Vec<hive_core::finding::Number> = serde_json::from_str(
            r#"[{"name":"opening","value":{"kind":"tokens","tokens":81303}},{"name":"resent_share","value":{"kind":"share","share":986000}}]"#,
        )
        .expect("the numbers of the test read");
        assert_eq!(
            (
                first.run,
                first.project,
                first.detector.as_str(),
                first.agent,
                first.session
            ),
            (run, project(run), "opening-block", Some(agent), None),
            "the run and its project, the detector as the rule of the actor, the agent of the record and no session"
        );
        assert_eq!(
            (
                first.numbers.clone(),
                first.rests_on.get(),
                first.subject.as_ref().map(|subject| subject.as_str())
            ),
            (opening, 40, Some("model-standard-1")),
            "the numbers, the count of the events and the subject of the record"
        );
        assert_eq!(
            (first.statement.as_str(), first.shown),
            ("opening-block", false),
            "the mock knows no detector: the sentence is the name of the detector, and none is shown"
        );
        let old = page.items.last().expect("the finding of the first version");
        assert_eq!(
            (old.event, old.numbers.len(), old.rests_on.get()),
            (finding_id(4), 0, 0),
            "a finding of the first version of the kind holds no number, and its record counted no event"
        );
    }

    /// What [`with_tasks`] wrote: the session of the mirrored list, its run and its agent, the
    /// worker that dropped a task, the run of the task of Hive, and the ids of the tasks in the
    /// order of their creation, the task of Hive first.
    struct WithTasks {
        session: SessionId,
        run: RunId,
        agent: AgentId,
        worker: AgentId,
        other: RunId,
        ids: [TaskId; 4],
    }

    /// Writes into `folder` the seed log with tasks after it: in a session of the seed, a list of
    /// the harness of three tasks, `1`, `2` and `3`, the first made a second time later; the
    /// first moved to done, the second moved to done by a change that comes first in the log
    /// and to doing by an earlier one after it, and the third dropped by a worker of the run; a
    /// task of Hive in a run of another project, made in a session of that run before them all and
    /// never moved; and a change of a task that was never made. A checkpoint at the end, a copy of
    /// the last one of the seed, reflects the whole log.
    fn with_tasks(folder: &std::path::Path) -> WithTasks {
        let mut views = seed::views();
        let mut last = views.checkpoints.last().expect("a last checkpoint").clone();
        let second = |session: &SessionView| {
            last.views
                .agents
                .iter()
                .find(|view| {
                    view.agent.run == session.run && view.agent.id != session.session.agent
                })
                .map(|view| view.agent.id)
        };
        let (session, worker) = last
            .views
            .sessions
            .iter()
            .find_map(|session| Some((session.clone(), second(session)?)))
            .expect("a session of the seed whose run has a second agent");
        let (run, agent) = (session.run, session.session.agent);
        let in_other = last
            .views
            .sessions
            .iter()
            .find(|view| view.project != session.project)
            .expect("a session of a run of another project in the seed");
        let (other, by_other, hive_session) =
            (in_other.run, in_other.session.agent, in_other.session.id);
        let session = session.session.id;
        let mirrored = |harness: &str| {
            TaskId::derived(
                session,
                &hive_core::id::ExternalId::from_reported(harness)
                    .expect("a harness's id of the test"),
            )
        };
        let hive: TaskId = "01a24d00-0000-7019-8f00-000000000001"
            .parse()
            .expect("an id of the test reads as a task id");
        let never: TaskId = "01a24d00-0000-7019-8f00-000000000002"
            .parse()
            .expect("an id of the test reads as a task id");
        let node = views.installation.node;
        let event = |id: u8,
                     at: &str,
                     run: RunId,
                     by: AgentId,
                     session: Option<SessionId>,
                     kind: &str,
                     version: u8,
                     data: String| {
            let session = session.map_or("null".to_owned(), |session| format!("\"{session}\""));
            format!(
                r#"{{"id":"01a24e00-0000-700e-8f00-0000000000{id:02x}","at":"2026-12-06T{at}.000Z","node":"{node}","source":"hook","run":"{run}","agent":"{by}","session":{session},"turn":null,"actor":{{"kind":"agent","agent":"{by}"}},"kind":"{kind}","version":{version},"data":{data}}}"#
            )
        };
        let made = |id: u8, at: &str, harness: &str| {
            event(
                id,
                at,
                run,
                agent,
                Some(session),
                "task.created",
                2,
                format!(
                    r#"{{"id":"{}","title":null,"description":null,"owner":"{agent}","checklist":[],"ticket":null,"harness_id":"{harness}"}}"#,
                    mirrored(harness)
                ),
            )
        };
        let moved = |id: u8, at: &str, task: TaskId, status: &str, by: AgentId| {
            event(
                id,
                at,
                run,
                by,
                Some(session),
                "task.updated",
                1,
                format!(
                    r#"{{"task":"{task}","status":"{status}","owner":"{by}","checklist":null}}"#
                ),
            )
        };
        let lines = [
            made(1, "09:59:10", "1"),
            made(2, "09:59:20", "2"),
            made(3, "09:59:30", "3"),
            moved(4, "09:59:40", mirrored("1"), "done", agent),
            moved(5, "09:59:45", mirrored("2"), "done", agent),
            moved(6, "09:59:35", mirrored("2"), "doing", agent),
            moved(7, "09:59:50", mirrored("3"), "dropped", worker),
            made(8, "09:59:55", "1"),
            event(
                9,
                "09:59:00",
                other,
                by_other,
                Some(hive_session),
                "task.created",
                1,
                format!(
                    r#"{{"id":"{hive}","title":"sha256:{}","description":null,"owner":null,"checklist":[],"ticket":null}}"#,
                    "c".repeat(64)
                ),
            ),
            moved(10, "09:59:58", never, "done", agent),
        ];
        let mut text = seed::events_text();
        for line in &lines {
            assert!(
                matches!(line.parse::<ReadEvent>(), Ok(ReadEvent::Read(_))),
                "a task of the test is an event of this build: {line}"
            );
            text.push_str(line);
            text.push('\n');
        }
        last.after += u32::try_from(lines.len()).expect("a few lines");
        views.checkpoints.push(last);
        let views = serde_json::to_string(&views).expect("the views write as JSON");
        std::fs::create_dir_all(folder).expect("the folder of the log with tasks");
        std::fs::write(folder.join(super::super::golden::EVENTS), text)
            .expect("the events of the log with tasks");
        std::fs::write(folder.join(super::super::golden::VIEWS), views)
            .expect("the views of the log with tasks");
        WithTasks {
            session,
            run,
            agent,
            worker,
            other,
            ids: [hive, mirrored("1"), mirrored("2"), mirrored("3")],
        }
    }

    #[test]
    fn the_tasks_are_those_of_the_log_in_the_order_of_their_creation_narrowed_and_paged() {
        let mut made = None;
        let api = start_with(|options| {
            options.log = options.home.join("tasks");
            made = Some(with_tasks(&options.log));
        });
        let made = made.expect("the log with tasks is written");
        let [hive, first, second, third] = made.ids;
        let page = |target: &str| -> Vec<TaskView> {
            let page: Page<TaskView> = body(&get(&api, target));
            page.items
        };
        let ids = |target: &str| -> Vec<TaskId> {
            page(target).iter().map(|view| view.task.id).collect()
        };
        assert_eq!(
            ids("/v1/tasks"),
            made.ids,
            "every task that the log made, in the order of its creation, and none that it only changed (tasks() in mock_api/serve.rs)"
        );
        assert_eq!(
            ids(&format!("/v1/tasks?run={}", made.run)),
            [first, second, third],
            "the tasks narrowed to one run"
        );
        assert_eq!(
            ids(&format!("/v1/tasks?session={}", made.session)),
            [first, second, third],
            "the tasks of the list of one session"
        );
        assert_eq!(
            ids(&format!("/v1/tasks?agent={}", made.agent)),
            [first, second],
            "the tasks that one agent owns, which the worker's change took from it"
        );
        assert_eq!(
            ids(&format!("/v1/tasks?agent={}", made.worker)),
            [third],
            "the task that the worker owns"
        );
        let project = |run: RunId| {
            let page: Page<hive_api::contract::views::RunView> = body(&get(&api, "/v1/runs"));
            page.items
                .iter()
                .find(|view| view.run.id == run)
                .expect("a run of the seed")
                .run
                .project
        };
        assert_eq!(
            ids(&format!("/v1/tasks?project={}", project(made.other))),
            [hive],
            "the tasks narrowed to the project of the other run"
        );
        let mut walked = Vec::new();
        let mut target = "/v1/tasks?limit=1".to_owned();
        for _ in 0..6 {
            let page: Page<TaskView> = body(&get(&api, &target));
            assert!(page.items.len() <= 1, "a page of one item at the most");
            walked.extend(page.items.iter().map(|view| view.task.id));
            match page.next {
                Some(next) => target = format!("/v1/tasks?limit=1&next={}", next.as_str()),
                None => break,
            }
        }
        assert_eq!(walked, made.ids, "a walk of one item a page");
        let listed = page("/v1/tasks");
        let at = |text: &str| -> Timestamp {
            format!("2026-12-06T{text}.000Z")
                .parse()
                .expect("a time of the test")
        };
        let held: Vec<_> = listed
            .iter()
            .map(|view| {
                (
                    view.task.status,
                    view.task.owner,
                    view.task
                        .harness_id
                        .as_ref()
                        .map(|id| id.as_str().to_owned()),
                    view.task.title.is_some(),
                    view.session,
                    view.created_at,
                    view.changed_at,
                )
            })
            .collect();
        let mirror = |status, owner, harness: &str, made: &str, changed: &str| {
            (
                status,
                Some(owner),
                Some(harness.to_owned()),
                false,
                Some(made_session(&listed)),
                at(made),
                at(changed),
            )
        };
        assert_eq!(
            held,
            [
                (
                    TaskStatus::Todo,
                    None,
                    None,
                    true,
                    None,
                    at("09:59:00"),
                    at("09:59:00")
                ),
                mirror(TaskStatus::Done, made.agent, "1", "09:59:10", "09:59:40"),
                mirror(TaskStatus::Done, made.agent, "2", "09:59:20", "09:59:45"),
                mirror(
                    TaskStatus::Dropped,
                    made.worker,
                    "3",
                    "09:59:30",
                    "09:59:50"
                ),
            ],
            "each task with the status and the owner of its latest change, or todo and the owner of its creation, the harness's id and the session of a mirror, a title only for the task of Hive, and the times of its earliest creation and its last event"
        );
        assert_eq!(made_session(&listed), made.session);
    }

    /// The session of the mirrored tasks of a list, which every one of them names.
    fn made_session(listed: &[TaskView]) -> SessionId {
        listed
            .iter()
            .find_map(|view| view.session)
            .expect("a mirrored task names its session")
    }

    #[test]
    fn the_options_print_no_token() {
        let bytes = draw();
        let options = Options::new(seed::folder(), home(), bytes);
        let printed = format!("{options:?}");
        let token = Token::from_bytes(bytes);
        assert!(
            !printed.contains(token.as_str()) && !printed.contains(&format!("{bytes:?}")),
            "the Debug of Options prints its token: it prints token: (..) in mock_api/serve.rs"
        );
        let key = ProofKey::from_bytes(options.proof).text();
        assert!(
            !printed.contains(&key) && !printed.contains(&format!("{:?}", options.proof)),
            "the Debug of Options prints its proof key: it prints proof: (..) in mock_api/serve.rs"
        );
        let api = start(false);
        let printed = format!("{:?}", *api);
        assert!(
            !printed.contains(api.token().as_str()) && !printed.contains(&api.proof().text()),
            "the Debug of MockApi prints its token or its proof key: it prints the address and the file api.json only, in mock_api/serve.rs"
        );
    }

    #[test]
    fn the_mock_reads_no_clock_and_never_sleeps() {
        let banned = [
            ["SystemTime", "::now"].concat(),
            ["Instant", "::now"].concat(),
            ["thread", "::sleep"].concat(),
        ];
        let dir = super::super::logs()
            .parent()
            .expect("the folder of the mock")
            .to_owned();
        let mut read = 0;
        for entry in std::fs::read_dir(&dir).expect("the folder of the mock") {
            let path = entry.expect("an entry").path();
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let source = std::fs::read_to_string(&path).expect("a file of the mock");
            read += 1;
            for name in &banned {
                assert!(
                    !source.contains(name.as_str()),
                    "{} calls {name}: the mock's clock is the time of its checkpoint, and the times of the stream are waits on a socket or a condition of the lengths in Options",
                    path.display()
                );
            }
        }
        assert!(read >= 5, "{read} files under {}", dir.display());
    }

    #[test]
    fn a_run_view_reads_back_as_it_was_served() {
        let api = start(false);
        let views = seed::views();
        let last = views.checkpoints.last().expect("a last checkpoint");
        for run in &last.views.runs {
            let answer = get(&api, &format!("/v1/runs/{}", run.run.id));
            let one: One<RunView> = body(&answer);
            assert_eq!(&one.item, run);
        }
    }

    /// What a follower keeps of a page of events: the position of each id's item.
    fn kept(page: &EventPage, query: &str) -> BTreeMap<String, u32> {
        page.items
            .iter()
            .map(|item| {
                assert!(
                    !matches!(item, EventItem::Left { .. }),
                    "the list narrowed by {query} from the beginning gives a left: a read from the beginning gives none, in Shared::read of mock_api/serve.rs"
                );
                (id_of(item), position(item.cursor()))
            })
            .collect()
    }

    /// The id that a client keeps an item by.
    fn id_of(item: &EventItem) -> String {
        item.id()
            .map(|id| id.0.to_string())
            .unwrap_or_else(|| panic!("the item {item:?} names no id"))
    }

    /// Takes the frames of a stream on a thread of their own, so that the server never waits on
    /// its client, up to the close of the stream: the items, each with its position.
    fn take_frames(
        mut reader: BufReader<TcpStream>,
        query: String,
    ) -> std::thread::JoinHandle<Vec<EventItem>> {
        std::thread::spawn(move || {
            let mut items = Vec::new();
            while let Ok(Some(text)) = client::next_frame(&mut reader) {
                match Frame::read(&text) {
                    Ok(Some(Frame::Event(item))) => items.push(item),
                    Ok(Some(_)) => {}
                    other => panic!(
                        "the stream narrowed by {query} gives {text:?}, which reads as {other:?}"
                    ),
                }
            }
            items
        })
    }

    #[test]
    fn a_narrowed_read_admits_each_event_alike_whatever_was_released_when_it_is_read() {
        let views = seed::views();
        let last = views
            .checkpoints
            .last()
            .unwrap_or_else(|| panic!("the seed log has a checkpoint"));
        let len = u32::try_from(seed::events().len()).expect("a short seed log");
        let mut queries = Vec::new();
        for project in &last.views.projects {
            for installation in [true, false] {
                queries.push(format!(
                    "project={}&installation={installation}",
                    project.project.id
                ));
            }
        }
        for run in &last.views.runs {
            queries.push(format!("run={}", run.run.id));
        }
        for agent in &last.views.agents {
            queries.push(format!("agent={}", agent.agent.id));
        }
        for session in &last.views.sessions {
            queries.push(format!("session={}", session.session.id));
        }
        for kind in ["run", "session", "agent.started", "account", "later.mark"] {
            queries.push(format!("kind={kind}"));
        }
        let mut lefts = 0;
        for query in queries {
            let api = start(true);
            let (status, mut reader) = open(&api, &format!("/v1/events/live?{query}"));
            assert_eq!(status, 200, "the narrowed stream {query} opens");
            frames_until(&mut reader, |frame| matches!(frame, Frame::CaughtUp(_)));
            let taking = take_frames(reader, query.clone());
            let mut lists = Vec::new();
            for released in 1..=len {
                api.release(released);
                api.settle();
                let narrowed: EventPage =
                    body(&get(&api, &format!("/v1/events?limit=1000&{query}")));
                lists.push((released, kept(&narrowed, &query)));
            }
            drop(api);
            let items = taking.join().unwrap_or_else(|_| {
                panic!("the frames of the stream narrowed by {query} are taken")
            });
            let at: Vec<u32> = items.iter().map(|item| position(item.cursor())).collect();
            assert!(
                at.windows(2).all(|pair| pair[0] < pair[1]),
                "the stream narrowed by {query} gives the positions {at:?}, not each once in order"
            );
            lefts += items
                .iter()
                .filter(|item| matches!(item, EventItem::Left { .. }))
                .count();
            for (released, narrowed) in lists {
                let mut follower: BTreeMap<String, u32> = BTreeMap::new();
                for item in items
                    .iter()
                    .filter(|item| position(item.cursor()) <= released)
                {
                    match item {
                        EventItem::Left { .. } => follower.remove(&id_of(item)),
                        _ => follower.insert(id_of(item), position(item.cursor())),
                    };
                }
                assert_eq!(
                    follower, narrowed,
                    "with {released} events released, the list narrowed by {query} is not what the stream that was open while they were released leaves to a follower that takes each item in place of its id and drops the id of each left: a narrowed read admits each event by the tree and the projects of the runs as they stand at that event (GoldenLog::standing), whatever was released when it is read, and gives a left where an id that it admitted leaves (Shared::read)"
                );
            }
        }
        assert!(
            lefts > 0,
            "no stream of the seed log gives a left: the ids of leaving() in seed.rs leave the reads narrowed by run, agent, session and kind"
        );
    }

    /// The read by comparison: [`Shared::read`] without [`Shared::positions`] and
    /// [`Shared::taken`], with the id of each position compared with that of every other one, as
    /// text, among the lines that a store takes by `taken`, as the format says. It is quadratic in
    /// the length of the log, and it is kept for the tests alone, as the measure that
    /// [`Shared::read`] is held to.
    fn read_by_comparison(
        shared: &Shared,
        taken: &[bool],
        after: u32,
        upto: u32,
        narrowing: &Narrowing,
        limit: usize,
    ) -> Result<(Vec<EventItem>, u32), Problem> {
        let id = |position: u32| shared.stated[position as usize - 1].id.to_string();
        let taken = |position: u32| taken[position as usize - 1];
        let mut items = Vec::new();
        let mut read = after;
        for position in after + 1..=upto {
            if !taken(position) {
                continue;
            }
            let last =
                (position + 1..=upto).all(|later| !taken(later) || id(later) != id(position));
            if !last {
                continue;
            }
            let held: Vec<u32> = (1..=after)
                .filter(|earlier| taken(*earlier) && id(*earlier) == id(position))
                .collect();
            let item = if shared.admits(narrowing, position) {
                shared.item(position, !held.is_empty())?.0
            } else if held
                .iter()
                .any(|earlier| shared.admits(narrowing, *earlier))
            {
                let id = shared.stated[position as usize - 1].id;
                EventItem::left(shared.cursor(position), AnyUuid(id))
            } else {
                continue;
            };
            if items.len() >= limit {
                return Ok((items, read));
            }
            items.push(item);
            read = position;
        }
        Ok((items, upto))
    }

    /// What a server on `log` shares, made without a socket: what a read is made from.
    fn shared_on(log: GoldenLog) -> Shared {
        let options = Options::new(PathBuf::new(), PathBuf::new(), [0; 32]);
        Shared::new(log, &options, 0, Token::from_bytes([0; 32]))
    }

    /// The narrowings that a read of a log with the views `views` is held at: none, each project
    /// with the installation and without it, each run, agent and session, and kinds and families.
    fn narrowings(views: &Views) -> Vec<Narrowing> {
        let none = Narrowing::default;
        let mut narrowings = vec![none()];
        for view in &views.projects {
            for installation in [true, false] {
                narrowings.push(Narrowing {
                    projects: Some(ProjectSet(BTreeSet::from([view.project.id]))),
                    installation,
                    ..none()
                });
            }
        }
        for view in &views.runs {
            narrowings.push(Narrowing {
                run: Some(view.run.id),
                ..none()
            });
        }
        for view in &views.agents {
            narrowings.push(Narrowing {
                agent: Some(view.agent.id),
                ..none()
            });
        }
        for view in &views.sessions {
            narrowings.push(Narrowing {
                session: Some(view.session.id),
                ..none()
            });
        }
        for kind in [
            "run",
            "session",
            "agent.started",
            "account",
            "later",
            "later.mark",
        ] {
            narrowings.push(Narrowing {
                kind: Some(BTreeSet::from([kind.parse().expect("a kind or a family")])),
                ..none()
            });
        }
        narrowings
    }

    /// What the reads of a log gave beside their answers: the events of an id that held a place at
    /// or before the start of their read, and the `left`s.
    #[derive(Default)]
    struct Gave {
        again: usize,
        lefts: usize,
    }

    /// Holds every read of the log of `shared` to the read by comparison: after each position, the
    /// beginning among them, up to each position from there, through each narrowing of its last
    /// views, at most one item, two items and any number. Gives what the reads gave.
    fn reads_as_by_comparison(shared: &Shared, name: &str) -> Gave {
        let last = shared.log.checkpoint(shared.log.len());
        let taken = super::super::golden::taken(&shared.log.texts);
        let mut gave = Gave::default();
        for narrowing in narrowings(&last.views) {
            for after in 0..=shared.log.len() {
                for upto in after..=shared.log.len() {
                    for limit in [1, 2, usize::MAX] {
                        let read = shared.read(after, upto, &narrowing, limit);
                        assert_eq!(
                            read,
                            read_by_comparison(shared, &taken, after, upto, &narrowing, limit),
                            "the read of {name} after {after} up to {upto}, narrowed by {narrowing:?}, of {most}, answers otherwise than the read by comparison: Shared::read in mock_api/serve.rs gives each id once, at its last text up to upto that a store takes, with again where a text of it that a store takes lies at or before after, gives nothing of a line that a store keeps out, and finds those texts in Shared::positions",
                            most = if limit == usize::MAX {
                                "any number of items".to_owned()
                            } else {
                                format!("at most {limit} items")
                            }
                        );
                        for item in read.iter().flat_map(|(items, _)| items) {
                            match item {
                                EventItem::Left { .. } => gave.lefts += 1,
                                _ if item.again() => gave.again += 1,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        gave
    }

    #[test]
    fn a_read_of_the_seed_log_answers_as_the_read_by_comparison() {
        let log = GoldenLog::read(&seed::folder()).expect("the seed log reads");
        let gave = reads_as_by_comparison(&shared_on(log), "the seed log");
        assert!(
            gave.lefts > 0 && gave.again > 0,
            "the reads of the seed log gave {} lefts and {} events again, where the ids of leaving() in seed.rs leave narrowed reads and come back to them",
            gave.lefts,
            gave.again
        );
    }

    /// The seed log with copies of texts of a run that its middle checkpoint does not know and an
    /// id of which it holds at several positions, put in before that checkpoint: the first text of
    /// each id of the run that the seed log holds at several positions, and of the first id of the
    /// run, after its start, that it holds once. A store takes each copy as the first text of its
    /// id, an event of the run before its start, which a checkpoint that does not know the run
    /// judges, and keeps out the text that it copies, as the same text again. Gives the log and the
    /// run.
    fn with_events_before_their_run() -> (GoldenLog, RunId) {
        let texts = seed::events();
        let stated: Vec<Stated> = texts
            .iter()
            .map(|text| {
                let raw = RawValue::from_string(text.clone()).expect("a line of the seed log");
                Stated::of(&raw).expect("a line of the seed log states its event")
            })
            .collect();
        let mut views = seed::views();
        let middle = views
            .checkpoints
            .iter()
            .position(|checkpoint| checkpoint.after == seed::MIDDLE)
            .expect("the middle checkpoint of the seed log");
        let runs = |at: usize| -> BTreeSet<RunId> {
            let runs = &views.checkpoints[at].views.runs;
            runs.iter().map(|view| view.run.id).collect()
        };
        let known = runs(middle);
        let times = |id| stated.iter().filter(|line| line.id == id).count();
        let run = runs(views.checkpoints.len() - 1)
            .into_iter()
            .filter(|run| !known.contains(run))
            .find(|run| {
                stated
                    .iter()
                    .any(|line| line.run == Some(*run) && times(line.id) > 1)
            })
            .expect("a run of the seed log that starts after its middle checkpoint, an id of which it holds at several positions");
        let mut copies = Vec::new();
        let mut once = false;
        for (at, line) in stated.iter().enumerate() {
            let first = stated[..at].iter().all(|earlier| earlier.id != line.id);
            let start = line
                .kind
                .as_ref()
                .is_some_and(|kind| kind.as_str() == "run.started");
            if !first || line.run != Some(run) || start {
                continue;
            }
            if times(line.id) > 1 {
                copies.push(texts[at].clone());
            } else if !once {
                once = true;
                copies.push(texts[at].clone());
            }
        }
        let at = seed::MIDDLE as usize;
        let lines: Vec<&String> = texts[..at]
            .iter()
            .chain(&copies)
            .chain(&texts[at..])
            .collect();
        let more = u32::try_from(copies.len()).expect("a few copies");
        for checkpoint in &mut views.checkpoints[middle..] {
            checkpoint.after += more;
        }
        let events: String = lines.iter().map(|text| format!("{text}\n")).collect();
        let views = serde_json::to_string(&views).expect("the views write as JSON");
        let log = GoldenLog::of_texts(&events, &views)
            .expect("the seed log with its copies reads as a golden log");
        (log, run)
    }

    #[test]
    fn a_read_answers_as_the_read_by_comparison_where_an_event_precedes_its_run() {
        let (log, run) = with_events_before_their_run();
        let shared = shared_on(log);
        let project = shared
            .log
            .checkpoint(shared.log.len())
            .views
            .runs
            .iter()
            .find(|view| view.run.id == run)
            .map(|view| view.run.project)
            .expect("the run that starts after the middle checkpoint, in the last views");
        let alone = Narrowing {
            projects: Some(ProjectSet(BTreeSet::from([project]))),
            installation: false,
            ..Narrowing::default()
        };
        // An event of the run before its start counts under the installation, which this
        // narrowing leaves out, and a later text of its id under the project of the run.
        let parts = shared.positions.values().any(|positions| {
            positions.len() > 2
                && positions.iter().any(|before| {
                    shared.stated[*before as usize - 1].run == Some(run)
                        && !shared.admits(&alone, *before)
                        && positions
                            .iter()
                            .any(|later| later > before && shared.admits(&alone, *later))
                })
        });
        assert!(
            parts,
            "the seed log with copies before its middle checkpoint holds no id at three positions or more with an event of {run} that a read narrowed to its project leaves out before the run starts and takes in after: with_events_before_their_run in mock_api/serve.rs puts the copies before the checkpoint that does not know the run"
        );
        let gave = reads_as_by_comparison(&shared, "the seed log with events before their run");
        assert!(
            gave.lefts > 0 && gave.again > 0,
            "the reads of the seed log with events before their run gave {} lefts and {} events again",
            gave.lefts,
            gave.again
        );
    }

    /// The logs that the mock serves in its tests: the seed log, every log of the kit, and the seed
    /// log with events before their run, each with its name.
    fn every_log() -> Vec<(String, GoldenLog)> {
        let mut folders: Vec<PathBuf> = std::fs::read_dir(crate::golden::logs())
            .expect("the folder of the logs of the kit reads")
            .map(|entry| entry.expect("an entry of the folder of the logs").path())
            .filter(|path| path.is_dir())
            .collect();
        folders.sort();
        let read = |folder: &std::path::Path| {
            GoldenLog::read(folder).unwrap_or_else(|why| panic!("the log reads: {why}"))
        };
        let mut logs = vec![("the seed log".to_owned(), read(&seed::folder()))];
        for folder in &folders {
            let name = folder.file_name().map(|name| name.to_string_lossy());
            let name = format!("the log {}", name.unwrap_or_default());
            logs.push((name, read(folder)));
        }
        logs.push((
            "the seed log with events before their run".to_owned(),
            with_events_before_their_run().0,
        ));
        logs
    }

    /// The most lines of a log that the mock is held to the store at every line of, and through
    /// the reads of each session. A longer log is held at its checkpoints, through the reads of
    /// every event and of each run: the longer logs, `export-214` and `ep-7`, are samples of the
    /// cockpit whose ids, where one comes twice, differ in their source alone. Of the ways in which
    /// the lines of an id come, only `export-214` holds a text of a kind that a build reads in the
    /// place of an earlier one. A read chooses among the texts of an id whatever their kind, as it
    /// does in the seed log, whose texts in the place of earlier ones are of kinds that no build
    /// reads. The shorter logs hold every other way in which the lines of an id come and leave a
    /// read: a later text in the place of an earlier one, in its run and session or in others, a
    /// text that a store keeps out, and both under one id.
    const EVERY_CUT_MOST: u32 = 200;

    /// What a reader of a store gets, as an item of the mock on the same log: each position of the
    /// store named by the line of the log that took it, so that an item of the mock and one of the
    /// store are equal exactly where they say the same at the same line.
    fn as_item(shared: &Shared, line_of: &BTreeMap<u64, u32>, entry: Entry) -> EventItem {
        let line = |position: Position| {
            let change = position.change().get();
            line_of
                .get(&change)
                .copied()
                .unwrap_or_else(|| panic!("the change {change} of the store took a line"))
        };
        match entry {
            Entry::Event(stored) => {
                let stored = *stored;
                let cursor = shared.cursor(line(stored.position));
                EventItem::of(cursor, stored.text, stored.again)
                    .expect("a text that a store holds is an event")
                    .0
            }
            Entry::Left { id, position } => {
                EventItem::left(shared.cursor(line(position)), AnyUuid(id))
            }
        }
    }

    /// Holds every read of `log` by the mock to the read of the store in memory of the store's
    /// contract, which takes the lines of the log in their order, one by one. A cut is each line
    /// where the log has at most [`EVERY_CUT_MOST`], and each checkpoint otherwise. With the log
    /// released up to each cut: the read from the beginning, the read after the cut before, which
    /// is what a stream gives at a release, and with the whole log released, the read after every
    /// cut, which is the backlog of a stream from there; each of every event, of each run, and of
    /// each session where every line is a cut, at most one item, two items and any number; and the
    /// event that each id holds, at each cut where every line is one and at the end otherwise.
    /// Where every line is a cut, the read of every event of at most one item and of two starts
    /// after every line up to the cut as well, as a client that pages through the list does. Where
    /// the store holds more, a read ends at the line where the read of the store ends; and every
    /// read, of every event, of a run or of a session, gives a `next` exactly where the store holds
    /// more. Gives how many events came again and how many `left`s came.
    fn reads_as_the_store(name: &str, log: GoldenLog) -> Gave {
        let len = log.len();
        let cuts: Vec<u32> = if len <= EVERY_CUT_MOST {
            (0..=len).collect()
        } else {
            log.views
                .checkpoints
                .iter()
                .map(|checkpoint| checkpoint.after)
                .collect()
        };
        let shared = shared_on(log);
        let none = Narrowing::default;
        let mut scopes = vec![(Scope::All, none())];
        let runs: BTreeSet<RunId> = shared.stated.iter().filter_map(|line| line.run).collect();
        for run in runs {
            scopes.push((
                Scope::Run(run),
                Narrowing {
                    run: Some(run),
                    ..none()
                },
            ));
        }
        let sessions: BTreeSet<SessionId> = if len <= EVERY_CUT_MOST {
            shared
                .stated
                .iter()
                .filter_map(|line| line.session)
                .collect()
        } else {
            BTreeSet::new()
        };
        for session in sessions {
            scopes.push((
                Scope::Session(session),
                Narrowing {
                    session: Some(session),
                    ..none()
                },
            ));
        }
        let mut store =
            MemoryStore::new(StoreId::new(Draw::given(Timestamp::MIN, [1; RANDOM_BYTES])));
        let reader = store.reader();
        // The line that took each change of the store, and the newest position of the store
        // after each count of lines.
        let mut line_of: BTreeMap<u64, u32> = BTreeMap::new();
        let mut newest: Vec<Option<Position>> = vec![None];
        let mut gave = Gave::default();
        for upto in 0..=len {
            if upto > 0 {
                let text = shared.log.texts[upto as usize - 1].clone();
                let appended = store.append(vec![text]).expect("the store appends");
                let position = match appended.as_slice() {
                    [Appended::New(position) | Appended::Replaced { position, .. }] => {
                        line_of.insert(position.change().get(), upto);
                        Some(*position)
                    }
                    [Appended::Kept { .. }] => newest[upto as usize - 1],
                    other => panic!("line {upto} of {name} is refused by the store: {other:?}"),
                };
                newest.push(position);
            }
            let Some(at) = cuts.iter().position(|cut| *cut == upto) else {
                continue;
            };
            let mut afters = vec![0, cuts[at.saturating_sub(1)]];
            if upto == len {
                afters.extend(&cuts);
            }
            afters.sort_unstable();
            afters.dedup();
            let every: Vec<u32> = (0..=upto).collect();
            for (scope, narrowing) in &scopes {
                for limit in [1, 2, usize::MAX] {
                    let starts =
                        if len <= EVERY_CUT_MOST && limit < usize::MAX && *scope == Scope::All {
                            &every
                        } else {
                            &afters
                        };
                    for &after in starts {
                        let (items, read) = shared
                            .read(after, upto, narrowing, limit)
                            .expect("the mock reads");
                        let most = NonZeroUsize::new(limit).expect("a limit from 1");
                        let of = if limit == usize::MAX {
                            "any number of items".to_owned()
                        } else {
                            format!("at most {limit} items")
                        };
                        let page = reader
                            .read(scope, newest[after as usize].as_ref(), most)
                            .expect("the store reads");
                        let until = page.until;
                        let more = page.more;
                        let held: Vec<EventItem> = page
                            .entries
                            .into_iter()
                            .map(|entry| as_item(&shared, &line_of, entry))
                            .collect();
                        assert_eq!(
                            items, held,
                            "the read of {name} after line {after} with {upto} lines released, of {scope:?}, of {of}, is not the read of the store in memory that took those lines: a line that a store keeps out gives nothing, and each id comes once, at the last line that a store took, again where a line of it that a store took lies at or before the cursor (Shared::read in mock_api/serve.rs, and the format in golden.rs)"
                        );
                        if more {
                            let until =
                                until.expect("a store that holds more names where it read up to");
                            assert_eq!(
                                Some(read),
                                line_of.get(&until.change().get()).copied(),
                                "the read of {name} after line {after} with {upto} lines released, of {scope:?}, of {of}, ends at another line than the read of the store, which holds more"
                            );
                        }
                        assert_eq!(
                            read < upto,
                            more,
                            "the read of {name} after line {after} with {upto} lines released, of {scope:?}, of {of}, ends at line {read}, and the store holds {} after it: a read gives a next exactly where the store holds more, and one whose page fills where no later line up to the release gives an item of its narrowing, an event that it admits or a left, reaches the release (Shared::read in mock_api/serve.rs)",
                            if more { "more" } else { "no more" }
                        );
                        for item in &items {
                            match item {
                                EventItem::Left { .. } => gave.lefts += 1,
                                _ if item.again() => gave.again += 1,
                                _ => {}
                            }
                        }
                    }
                }
            }
            if len > EVERY_CUT_MOST && upto < len {
                continue;
            }
            let ids: BTreeSet<AnyUuid> = shared.stated[..upto as usize]
                .iter()
                .map(|line| AnyUuid(line.id))
                .collect();
            for id in ids {
                let mock = shared
                    .held(id, upto)
                    .map(|position| shared.item(position, false).expect("the mock reads").0);
                let store = reader
                    .get(id.0)
                    .expect("the store reads")
                    .map(|stored| as_item(&shared, &line_of, Entry::Event(Box::new(stored))));
                assert_eq!(
                    mock, store,
                    "the event that {} holds in {name} with {upto} lines released is not the event that the store in memory holds: GET /v1/events/{{event}} gives the last line of the id up to there that a store takes (Shared::held in mock_api/serve.rs)",
                    id.0
                );
            }
        }
        gave
    }

    #[test]
    fn every_read_of_every_log_is_the_read_of_the_store_in_memory() {
        let mut gave = Gave::default();
        for (name, log) in every_log() {
            let one = reads_as_the_store(&name, log);
            gave.again += one.again;
            gave.lefts += one.lefts;
        }
        assert!(
            gave.again > 0 && gave.lefts > 0,
            "the reads of every log gave {} events again and {} lefts, where the ids of leaving() in seed.rs come again and leave the reads of a run and of a session",
            gave.again,
            gave.lefts
        );
    }

    /// The place of an item of a list in its order, and its id, read from its JSON.
    fn placed(item: &serde_json::Value, key: &str, id: &str) -> (String, String) {
        let text = |pointer: &str| {
            item.pointer(pointer)
                .map(ToString::to_string)
                .unwrap_or_default()
        };
        (text(key), text(id))
    }

    #[test]
    fn a_walk_over_a_list_that_changes_gives_each_row_that_kept_its_place_exactly_once() {
        let views = seed::views();
        let middle = views
            .checkpoints
            .iter()
            .find(|checkpoint| {
                checkpoint.after > 0
                    && checkpoint.after < views.checkpoints[views.checkpoints.len() - 1].after
            })
            .unwrap_or_else(|| {
                panic!("the seed log has a checkpoint between its first and its last")
            })
            .after;
        let len = u32::try_from(seed::events().len()).expect("a short seed log");
        let lists = [
            ("/v1/runs", "/run/started_at", "/run/id"),
            ("/v1/agents", "/started_at", "/agent/id"),
            ("/v1/sessions", "/session/started_at", "/session/id"),
            ("/v1/placements", "/at", "/event"),
        ];
        let mut changed = 0;
        for (path, key, id) in lists {
            let whole = |api: &MockApi| -> Vec<(String, String)> {
                let page: serde_json::Value = body(&get(api, &format!("{path}?limit=1000")));
                page["items"]
                    .as_array()
                    .map(|items| items.iter().map(|item| placed(item, key, id)).collect())
                    .unwrap_or_default()
            };
            for turn in 1..=4 {
                let api = start(true);
                api.release(middle);
                let before = whole(&api);
                let mut walked = Vec::new();
                let mut next: Option<String> = None;
                for page_number in 1..=12 {
                    if page_number == turn {
                        api.release(len);
                    }
                    let target = match &next {
                        None => format!("{path}?limit=1"),
                        Some(token) => format!("{path}?limit=1&next={token}"),
                    };
                    let page: serde_json::Value = body(&get(&api, &target));
                    let cursor = page["cursor"].as_str().unwrap_or_default().to_owned();
                    assert!(
                        !cursor.is_empty(),
                        "the page {target} says no cursor that it was read at"
                    );
                    if let Some(items) = page["items"].as_array() {
                        walked.extend(items.iter().map(|item| placed(item, key, id)));
                    }
                    match page["next"].as_str() {
                        Some(token) => next = Some(token.to_owned()),
                        None => break,
                    }
                }
                let after = whole(&api);
                if before != after {
                    changed += 1;
                }
                for row in before.iter().filter(|row| after.contains(row)) {
                    let times = walked.iter().filter(|walked| *walked == row).count();
                    assert_eq!(
                        times, 1,
                        "the row {row:?} of {path} kept its place while the list changed before page {turn}, and the walk gives it {times} times: a page token names a place in the order (Place in mock_api/serve.rs), and a row that kept its place comes exactly once"
                    );
                }
                for row in &walked {
                    let times = walked.iter().filter(|walked| *walked == row).count();
                    assert!(
                        times <= 2,
                        "the walk of {path} gives the row {row:?} {times} times"
                    );
                }
            }
        }
        assert!(
            changed > 0,
            "no list of the seed log changes between the checkpoint after {middle} events and the last: the walk shows nothing"
        );
    }
}
