//! The socket of the daemon: the start, the serving and the clean stop.
//!
//! # The start
//!
//! A start runs in this order:
//!
//! 1. It makes its home, and takes the lock of the home (`lock.rs`). A daemon of the home that runs
//!    already holds it: the start ends at once with an error that names the home, and the process
//!    and the port of the first as its `daemon.json` says them, before it opens a store or binds a
//!    port.
//! 2. It reads the node, the person and the project for unfiled work of the home, which the first
//!    start drew and kept (`ids.rs`), and opens the store of the home (`hive_store::sqlite`). It
//!    says once what the opening did: the migrations that ran, the check after a writer that did
//!    not stop cleanly, and the events read again for a build that reads other kinds. A store that
//!    another program writes ends the start with an error that names its file. It loads the
//!    registry of the definition files over the home (`defined.rs`), and says how many problems
//!    the files have where they have any. The hub is built over the store with what the files
//!    define, its projections follow the log from its beginning, and the store goes to its writer
//!    thread (`keep.rs`).
//! 3. It binds `127.0.0.1` on the port of the start before, or on a drawn port, or on one that the
//!    system picks (`kept.rs`), and says which and why.
//! 4. It draws its token and its proof key, as every start does.
//! 5. It writes `api.json`, and only then: a client that finds the file finds a daemon that
//!    listens. It reads the file back as its clients read it (below).
//! 6. It writes `daemon.json`, which keeps the port for the next start and names the process.
//! 7. It serves, and starts the parts of the daemon (`parts.rs`) in the order of their list.
//! 8. It drains the spool of the home (`spool.rs`) on a thread of its own: each hook is handed to
//!    the hub with its stamp and the token of `api.json`, as the shim posts it, so new hooks are
//!    not held behind old ones. A hook that the hub takes leaves the spool, one that it refuses for
//!    what it holds is moved aside, and any other answer, as the `503` of a keeper that is busy,
//!    ends the pass with the rest in place. The thread drains the spool again every
//!    [`Bounds::spool`] for as long as the daemon serves, so a hook that its shim spooled while the
//!    daemon was busy, or after its time ran out, is taken within that time and not at the next
//!    start. What a pass did is said once.
//!
//! The daemon reads its `api.json` back as its clients read it (the module doc of `home.rs`, The
//! readers). A file system that keeps no owner and no rights of its files, as a drive of Windows
//! that WSL mounts, a volume of FAT or exFAT, or some shares of a network, shows every file as one
//! that others may change, and the clients refuse such a file: a daemon behind it would take no
//! hook, and nothing would say so. So where the read fails so, the daemon removes the file and ends
//! with an error that names the home and why, before it serves. A read that the system did not let
//! happen, as a program that scans files may hold a new file for an instant, is tried again, five
//! reads at most a tenth of a second apart (`sources::pause`).
//!
//! Under `--detached` the daemon lets go of its console on Windows, and what it says goes to the
//! logs of its home (`logs.rs`), an error that ends its start among it.
//!
//! # The serving
//!
//! The daemon serves HTTP/1.1 with `axum` on the runtime of `tokio`. One handler takes every
//! request, since the door of the API finds the route ([`Hub::handle`]).
//!
//! The door comes before the body (the module doc of `door.rs`, The request as a whole). The
//! handler passes the head of a request through the door of the hub first ([`Hub::door`]), and
//! answers a request that the door refuses with its refusal at once, its body unread. Of a request
//! that passed, it reads the body up to the bound of its path (`body_most`): that of a hook
//! ([`HOOK_MOST`]) on the path of a hook or of a status line, that of telemetry
//! ([`TELEMETRY_MOST`]) on a path of telemetry, and one byte past that of the API (`BODY_MOST`) on
//! every other, a route, the stop or a page, so that a long body sent to a route is refused once
//! that byte came. It hands the request to the hub under its one lock, and writes the hub's answer.
//! A longer body, as its declared length says or as it comes, is not read whole: the hub is handed
//! a body one byte over the bound, so that it is refused after the door as too large, and a route
//! of this build reads no body. The door and the hub are asked on a thread of the runtime that may
//! block (`spawn_blocking`), so that a long call of the hub, or a wait for its lock, holds no
//! thread that serves connections. The hub hands the input of a hook, and the events of telemetry,
//! to the writer thread of the store as a job under that lock, and the handler waits for the answer
//! of the job outside it, on the runtime, and hands it back to the hub for the answer (`keep.rs`,
//! Jobs in flight): so the hooks in flight share one commit. That wait and the answer of the hub
//! after it run as a task of their own on the runtime, which the call on the hub spawns as it hands
//! the job over and the request awaits: a client that goes while its job waits, as a shim whose
//! time ran out, or as the job is handed over, ends the request and not the task, so the views
//! catch up with every kept job and the live streams wake to it whether or not anyone reads the
//! answer. The drain of the spool waits for the job of each hook outside the lock alike. Every
//! answer to a request with a nonce carries the proof of it under the proof key of `api.json`
//! (`hive_api::contract::proof`), whatever the hub answered.
//!
//! No read of the whole log holds the lock of the hub. The page of a list of the events is read on
//! the reader apart of the hub with no lock held, on a thread that may block, with the views lent
//! under the lock for each judgement alone ([`Served::List`]), as a stream reads. A live stream
//! takes its place and its watch under the lock and waits for its reader outside it
//! (`Hub::open_reader`).
//!
//! Every [`CLOSE_EVERY`], on the timer of the daemon, the hub closes the runs that the ingest
//! opened whose sessions all ended long enough ago (`Hub::close_runs`). The close is written at the
//! time that its rule names, so the tick bounds only how late it is written.
//!
//! When the registry names its next scan, by the clock of the daemon, a task on the runtime scans
//! the definition files on a thread that may block, and the hub takes what changed
//! (`Hub::defined`, `Hub::declare`). Where the price table changed, the projections are rebuilt
//! on the reader apart of the hub with no lock held, and swapped in under it (`Hub::rebuilt`).
//! The task ends with the serving, before the parts stop.
//!
//! No request waits on the standard error of the daemon, which the program that started it may
//! hold in a pipe that nobody reads. What the daemon says while it serves, the hub's lines and a
//! panic of a thread alike, goes to the writer of diagnostics (`diagnostics.rs`), whose own thread
//! alone writes to the standard error.
//!
//! A client keeps its connection for another request where it passed the door with a credential,
//! or asked for a page, which takes none, since a browser loads the files of the web UI over one
//! connection (`paths.rs`). A refusal of the door for any other reason, and the answer to the route
//! that takes a code, `POST /v1/open`, which passes the door without a credential, say
//! `Connection: close`, and the daemon closes the connection after them, so that a program without
//! the token holds a connection of the daemon beyond its one answer only while it asks for pages.
//!
//! Each connection that the daemon takes sends without delay (`TCP_NODELAY`), which `axum` leaves
//! to a listener of its own. An answer goes out in one write, but without it a frame of the live
//! stream that follows one that its client has not yet acknowledged waits on that
//! acknowledgement, which a client may hold back for up to 200 ms on Windows. A connection on
//! which the system refuses it is served all the same.
//!
//! The daemon serves at most [`CONNECTIONS_MOST`] connections at once. A connection past them
//! makes room by closing the connection that went idle first of those that idle between two
//! requests, judged by the order in which they went idle, so that no clock is read; only where none
//! idles is the new connection closed at once, unread. Idle kept connections so never lock out the
//! command line or the web UI. A connection closed to make room ends as one that its client closed:
//! a request whose first bytes were on their way then is not served, as on any kept connection that
//! its server closes, and the client asks again on a new one.
//!
//! Each connection is read under the deadline of what it waits for, by numbers of the daemon's own
//! ([`Bounds`]): a head within [`Bounds::head`] of the start of the connection, or of the first
//! byte that came after the last answer, and a body within [`Bounds::body`] of the moment its head
//! passed the door, and a kept connection idles within [`Bounds::idle`] of a whole answer, up to
//! the first byte of its next request. No deadline of a read runs while an answer is under way.
//! Each write that waits for its client to take bytes is ended once it waited [`Bounds::write`],
//! which is the cut-off of the live stream (`CUT_OFF_MS`) and bounds the write of every answer
//! alike. A connection whose deadline passed is closed unanswered, which a client takes as a
//! request that was not served. A connection that the daemon closes after an answer is closed in
//! stages (RFC 9112, 9.6), so that an answer given before the end of its request arrives rather
//! than a reset: the daemon stops writing, then reads on and drops what comes until the client
//! closes, [`DRAIN_MOST`] bytes came, or [`Bounds::drain`] passed. Each deadline is a timer of real
//! time from `sources.rs` ([`Deadline`]).
//!
//! # The stop
//!
//! The daemon stops when it is interrupted (Ctrl-C), when the system ends it in one of the usual
//! ways, and, started with `--until-stdin-ends`, when its standard input ends. The usual ways are
//! the signals `TERM` and `HUP` on the systems that have signals, `HUP` being what a closed
//! terminal sends, and on Windows Ctrl-Break and the close of the daemon's console, which reach a
//! daemon that has one, and the end of the session of its user by a logoff or a shutdown, which
//! reaches every daemon through a window of its own (`session.rs`). The window lets the session
//! end once the stop is done, before Windows may end the process; at the close of a console,
//! Windows ends it a few seconds after whatever it does, and tokio holds the system's call until
//! then.
//!
//! A client with the token of `api.json` stops it too, with `POST /daemon/stop` (`paths.rs`), as
//! `hive daemon stop` does: the stop begins once that request is answered.
//!
//! The first act of every stop is the removal of `api.json`, so that a client that looks for the
//! daemon from then on finds none, however the rest of the stop goes. Each live stream then ends
//! after the frame under way (`live.rs`). The daemon takes no new connection, answers the requests
//! under way, and ends with the code 0 once they are answered or once its grace has passed
//! ([`Bounds::grace`]), whichever comes first: a connection that is still under way then is closed
//! unanswered. It stops its parts in the reverse order of their starts, ends the writer thread of
//! the store once the jobs that wait in its queue are kept, and closes the store, so that the next
//! opening needs no check. It lets go of the lock of its home last, so that a command line that
//! waits for the lock to be free knows that the stop is done, and a start that follows opens the
//! store at once. `daemon.json` stays for the next start. A read of the standard input blocks and
//! cannot be cancelled, so a thread of its own watches it, and the stop does not wait for that
//! thread. A daemon that the system ends at once, as a crash, `kill -9` or a loss of power does,
//! leaves the file, and a client that finds its port closed finds no daemon.

use core::fmt;
use std::future::Future;
use std::io::{self, IoSlice, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::extract::connect_info::Connected;
use axum::http::StatusCode;
use axum::http::header::{CONNECTION, CONTENT_LENGTH};
use axum::response::Response;
use axum::serve::{IncomingStream, Listener};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Asked, BODY_MOST, Door, Reached, Token, admit};
use hive_api::contract::error::ErrorCode;
use hive_api::contract::proof::{ProofKey, proof_header};
use hive_api::server::events::Listing;
use hive_api::server::{self, Answer, InstallationFacts};
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, draw};
use hive_registry::file::Disk as FilesOnDisk;
use hive_store::contract::{Reader, Store, StoreError};
use hive_store::ingest::Ingest;
use hive_store::ingest::places::Disk;
use hive_store::log::writer::{Log, Running};
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::{OpenError, Opened, SqliteStore};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{Notify, oneshot};

use super::defined::{Defined, Watching};
use super::diagnostics::Diagnostics;
use super::home::{
    NotOwn, make_own_folder, read_api_file, remove_api_file, rights_line, write_api_file,
};
use super::hub::{Given, HOOK_MOST, Hub, NotWritten, Parts, Request, Served};
use super::ids;
use super::keep::QUEUE_OF_JOBS;
use super::kept::{self, KEPT_FILE, Kept, Took, read_kept, write_kept};
use super::live::{self, Feeding, Live, OwnReader};
use super::lock::{HomeLock, NotTaken};
use super::logs::{Rotating, Rotation, Stamped};
use super::parts::{self, Part, With};
use super::paths::Own;
use super::sources::{Deadline, pause, proof_bytes, token_bytes};
use super::spool::{self, Drained, SPOOL, Spooled, UNREAD};
use super::stamp::STAMP;
use super::telemetry::TELEMETRY_MOST;
use super::ui;

/// How long the daemon waits on a client, and how often it looks at its spool, by numbers of its
/// own (the module doc, The serving and The stop). The contract binds no server to them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bounds {
    /// How long a head may take, from the start of its connection or from the first byte that came
    /// after the last answer.
    pub head: Duration,
    /// How long a body may take, from the moment its head passed the door.
    pub body: Duration,
    /// How long a close in stages reads on at most.
    pub drain: Duration,
    /// How long a stop waits for the connections under way, after it removed `api.json`.
    pub grace: Duration,
    /// How long a kept connection may idle between an answer and the first byte of the next
    /// request (the note of B07 on #14, Kept connections).
    pub idle: Duration,
    /// How long one write may wait for its client to take bytes, for every answer and every frame
    /// of a stream: past it the connection ends, as the cut-off of the live stream asks.
    pub write: Duration,
    /// How long the drain of the spool waits after a pass before it looks at the spool again, so
    /// that a hook spooled while the daemon serves is taken within it (the module doc, The
    /// start).
    pub spool: Duration,
}

impl Bounds {
    /// The bounds of the daemon: a head comes at once from a client of the loopback, and a body of
    /// [`HOOK_MOST`] bytes within a fraction of a second. A hook that its shim spooled while the
    /// daemon was busy waits ten seconds at most before the drain looks for it.
    pub const DAEMON: Self = Self {
        head: Duration::from_secs(10),
        body: Duration::from_secs(30),
        drain: Duration::from_secs(2),
        grace: Duration::from_secs(3),
        idle: Duration::from_secs(120),
        write: Duration::from_millis(hive_api::contract::live::CUT_OFF_MS),
        spool: Duration::from_secs(10),
    };
}

/// The most connections that the daemon serves at once. A connection past them makes room by
/// closing the one that has idled longest between two requests; only where none idles is it closed
/// at once, so idle kept connections never lock out the command line or the web UI (the note of
/// B05 on #14, The limits of a request and of the connections).
pub const CONNECTIONS_MOST: usize = 256;

/// The most bytes that a close in stages reads on and drops. What a client sends beyond them is
/// left unread, and the client may see a reset.
pub const DRAIN_MOST: usize = 64 * 1024;

/// How often the daemon closes the runs whose sessions all ended long enough ago (the module doc,
/// The serving).
pub const CLOSE_EVERY: Duration = Duration::from_secs(60);

/// How the daemon is started.
#[derive(Clone, Debug)]
pub struct Config {
    /// The home.
    pub home: PathBuf,
    /// Whether the daemon stops when its standard input ends.
    pub until_stdin_ends: bool,
    /// Whether the daemon lets go of the console and the standard streams of the process that
    /// started it (`background.rs`), as a start in the background and a start at logon ask.
    pub detached: bool,
    /// The origin of the dev server of the web UI, which the door admits beside the daemon's own,
    /// and to which a page is sent (`--dev`).
    pub dev: Option<String>,
}

/// A daemon that listens: its socket, its hub, and what `api.json` says of it.
pub struct Started {
    /// The listener, bound to the loopback address.
    pub listener: TcpListener,
    /// The hub, behind the one lock of the daemon.
    pub hub: Arc<Mutex<Hub<SqliteStore>>>,
    /// The writer thread of the store, which the stop ends after the parts, before it closes the
    /// store (the module doc, The stop).
    pub running: Running,
    /// The home.
    pub home: PathBuf,
    /// The port that it listens on.
    pub port: u16,
    /// The proof key of `api.json`, with which the daemon proves its answers.
    pub proof: ProofKey,
    /// The lock of the home, which the stop lets go of as its last act.
    pub lock: HomeLock,
    /// Which port the start took, and why.
    pub took: Took,
    /// The writer of diagnostics, to which the parts of the daemon hand what they say.
    pub diagnostics: Diagnostics,
    /// The token of `api.json`, with which the drain hands the hooks of the spool to the hub.
    pub token: Token,
    /// The registry of the definition files, which the serving scans on the clock of the daemon,
    /// or `None` for a start given its world (`start_given`), which no scan changes.
    pub watching: Option<Watching>,
}

/// How many times a start reads its `api.json` back where the system did not let it read the
/// file, as a program that scans files may hold it for an instant, and how long it pauses between
/// two reads (the module doc, The start).
const READS: u32 = 5;
const READ_PAUSE: Duration = Duration::from_millis(100);

/// The whole of `hive daemon`: starts in the home of the config, serves until the stop that the
/// config names (the module doc, The stop), and stops. What it says while it serves goes to the
/// standard error through the writer of diagnostics (the module doc, The serving), or under
/// `--detached` to the logs of the home (`logs.rs`), and so does an error that ends its start.
pub fn run(config: &Config, clock: Arc<dyn Clock>, entropy: Arc<dyn Entropy>) -> io::Result<()> {
    let until_stdin_ends = config.until_stdin_ends;
    let (diagnostics, queue) = Diagnostics::new();
    if config.detached {
        console::let_go();
        queue.write_to(Stamped::new(
            Rotating::open(&config.home, Rotation::DAEMON)?,
            Arc::clone(&clock),
        ))?;
    } else {
        queue.write_to(io::stderr())?;
    }
    diagnostics.say_panics();
    // On Windows the end of the session reaches the daemon through a window of its own, which
    // lets the session end once the guard `whole` is dropped after the stop (`session.rs`).
    #[cfg(windows)]
    let (session_ended, whole) = match super::session::watch() {
        Ok(watch) => (Some(watch.ended), Some(watch.stopped)),
        Err(error) => {
            diagnostics.say(format!(
                "hive daemon: the end of the session of the user is not heard, so a logoff may end the daemon before its stop: {error}"
            ));
            (None, None)
        }
    };
    #[cfg(not(windows))]
    let session_ended: Option<oneshot::Receiver<()>> = None;
    let started = match start(config, Arc::clone(&clock), entropy, diagnostics) {
        Ok(started) => started,
        Err(error) => {
            // The thread of the writer may not write before the process ends, and nobody reads the
            // standard error of a daemon that runs detached: its error goes to the logs at once.
            if config.detached
                && let Ok(logs) = Rotating::open(&config.home, Rotation::DAEMON)
            {
                let _ = writeln!(Stamped::new(logs, clock), "hive daemon: {error}");
            }
            return Err(error);
        }
    };
    let served = serve(started, stopped(until_stdin_ends, session_ended));
    // The stop is done: `api.json` is gone, the store closed and the lock released.
    #[cfg(windows)]
    drop(whole);
    served
}

/// The console of the process on Windows, which a daemon that runs detached lets go of.
mod console {
    /// Lets go of the console that the system gave the process, so that the window of a start at
    /// logon closes at once, and Hive stays one program. A process without one is left as it is.
    #[cfg(windows)]
    #[allow(
        unsafe_code,
        reason = "the call of Windows that lets a process go of its console, which the standard library does not give"
    )]
    pub(super) fn let_go() {
        // SAFETY: the call takes nothing and only detaches the process from its console; it fails
        // without harm where the process has none.
        let _ = unsafe { windows_sys::Win32::System::Console::FreeConsole() };
    }

    /// The systems other than Windows give a daemon started detached no console.
    #[cfg(not(windows))]
    pub(super) fn let_go() {}
}

/// Starts a daemon in a home: binds, makes the hub, which says what it says to `diagnostics`, and
/// writes `api.json`, which it reads back as its clients read it (the module doc, The start).
pub fn start(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
) -> io::Result<Started> {
    start_read_by(config, clock, entropy, diagnostics, read_api_file)
}

/// Starts a daemon as [`start`] does, its hub given `beside` in the place of what the files of the
/// home define (`defined.rs`): a world and a price table, or views that stand in for the
/// projections, as the test of the examples gives them. The start loads no registry, and the
/// serving scans none. The start sets the token and the origin of the dev server itself.
pub fn start_given(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
    beside: Given,
) -> io::Result<Started> {
    start_from(
        config,
        clock,
        entropy,
        diagnostics,
        read_api_file,
        Some(beside),
    )
}

/// Starts a daemon as [`start`] does, with `read` as the reader that reads `api.json` back: a test
/// gives one that finds the file as a file system without rights shows it.
fn start_read_by(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
    read: impl FnMut(&Path) -> io::Result<ApiFile>,
) -> io::Result<Started> {
    start_from(config, clock, entropy, diagnostics, read, None)
}

/// Starts a daemon as [`start_read_by`] does: its hub takes what the files of the home define,
/// loaded at the start, or is given `beside` as [`start_given`] says.
fn start_from(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
    mut read: impl FnMut(&Path) -> io::Result<ApiFile>,
    beside: Option<Given>,
) -> io::Result<Started> {
    make_own_folder(&config.home)?;
    let lock = HomeLock::take(&config.home).map_err(|not| second(&config.home, not))?;
    let made = || draw(clock.as_ref(), entropy.as_ref()).map_err(io::Error::other);
    let home_ids = ids::kept(&config.home, made)?;
    let opened = SqliteStore::open(
        &config.home,
        made()?,
        &Roots::of_this_process(),
        crate::cli::db::pause(),
    )
    .map_err(|error| not_opened(&config.home, error))?;
    for line in opened_lines(&opened) {
        diagnostics.say(line);
    }
    // What the files of the home define, before the hub is made (the module doc, The start).
    let (beside, watching) = match beside {
        Some(beside) => (beside, None),
        None => {
            let watching = Watching::load(
                &config.home,
                home_ids,
                Arc::clone(&clock),
                Arc::new(FilesOnDisk),
                Arc::new(Disk),
            );
            if let Some(line) = watching.said() {
                diagnostics.say(line);
            }
            let defined = watching.defined();
            let given = Given {
                world: defined.world,
                prices: defined.prices,
                declarations: Some(defined.declarations),
                ..Given::default()
            };
            (given, Some(watching))
        }
    };
    // From here on a start that fails closes its store as a stop does.
    let mut closing = Closing {
        store: Some(opened.store),
        running: None,
    };
    // A kept file that does not read keeps no port: the start draws one, and says why.
    let kept = read_kept(&config.home).unwrap_or_else(|error| {
        diagnostics.say(format!(
            "hive daemon: the port of the start before is not known, as {KEPT_FILE} does not read: {error}"
        ));
        None
    });
    let (listener, took) = kept::bind(kept.map(|kept| kept.port), entropy.as_ref())?;
    let port = took.port();
    diagnostics.say(said_of(took, kept.map(|kept| kept.port)));
    let token = Token::from_bytes(token_bytes().map_err(io::Error::other)?);
    let proof = ProofKey::from_bytes(proof_bytes().map_err(io::Error::other)?);
    let (node, person) = (home_ids.node, home_ids.person);
    let installation = InstallationFacts {
        node,
        person,
        zone: "UTC".to_owned(),
    };
    let origins = config.dev.iter().cloned().collect();
    let given = Given {
        token: Some(token.clone()),
        dev: config.dev.clone(),
        ..beside
    };
    let started_at = clock.now();
    let said = diagnostics.clone();
    let store = closing
        .store
        .take()
        .ok_or_else(|| io::Error::other("the store of the start is gone"))?;
    let mut hub = Hub::with(
        Parts {
            store,
            ingest: Ingest::new(home_ids),
            adapters: vec![Arc::new(ClaudeCode::observing())],
            door: Door::new(port, token.clone(), Actor::Person { person }, origins),
            installation,
            clock,
            entropy,
            diagnostics,
        },
        given,
    );
    // A session that starts below a checkout has the registry add the checkout before its run is
    // filed (`defined.rs`, A checkout that a session starts in).
    if let Some(watching) = &watching {
        hub.watch_checkouts(watching.checkouts(std::env::home_dir()));
    }
    // The writer thread of the store takes the store from the hub, which writes through it from
    // here on (`keep.rs`).
    closing.running = Some(hub.hand_over(|store| Log::start(store, QUEUE_OF_JOBS))?);
    write_api_file(
        &config.home,
        &ApiFile {
            api: MAJOR,
            port,
            token: token.clone(),
            proof: proof.clone(),
        },
    )?;
    // A file that the clients refuse names no daemon to them (the module doc, The start). A read
    // that the system did not let happen is tried again. The listener closes as the start ends.
    let mut reads = 1;
    while let Err(why) = read(&config.home) {
        if NotOwn::of(&why).is_some() || reads >= READS {
            let removed = remove_api_file(&config.home);
            return Err(not_taken(&config.home, &why, removed));
        }
        reads += 1;
        pause(READ_PAUSE);
    }
    let kept = Kept {
        port,
        process: std::process::id(),
        started_at,
    };
    if let Err(error) = write_kept(&config.home, &kept) {
        // A daemon whose start failed names no port: its api.json goes with it.
        let _ = remove_api_file(&config.home);
        return Err(error);
    }
    // Said once, at the start (the module doc of `home.rs`, A home that others may write).
    if let Some(line) = rights_line(&config.home) {
        said.say(line);
    }
    let running = closing
        .running
        .take()
        .ok_or_else(|| io::Error::other("the writer of the store did not start"))?;
    Ok(Started {
        listener,
        hub: Arc::new(Mutex::new(hub)),
        running,
        home: config.home.clone(),
        port,
        proof,
        lock,
        took,
        diagnostics: said,
        token,
        watching,
    })
}

/// The store of a start that has not ended yet. A start that fails after its store opened drops it,
/// and the store is closed as a stop closes it: the writer thread first, where it started, and the
/// store then, so that the next opening needs no check (the module doc, The start).
struct Closing {
    store: Option<SqliteStore>,
    running: Option<Running>,
}

impl Drop for Closing {
    fn drop(&mut self) {
        let store = match self.running.take() {
            Some(running) => running.stop().ok(),
            None => self.store.take(),
        };
        if let Some(store) = store {
            let _ = store.close();
        }
    }
}

/// The error of a start whose store did not open: it names the home, and for a store that another
/// program writes, the file. The lock of the home is held, so no daemon of the home writes it.
fn not_opened(home: &Path, error: OpenError) -> io::Error {
    match error {
        OpenError::Busy(file) => io::Error::new(
            io::ErrorKind::ResourceBusy,
            format!(
                "another program writes the store {}, though no other daemon of the home runs. Stop that program, and start the daemon again",
                file.display()
            ),
        ),
        error => io::Error::other(format!(
            "the store of the home {} does not open: {error}",
            home.display()
        )),
    }
}

/// What a start says of the opening of its store, each once: the migrations that ran, the check
/// that ran because the last writer did not stop cleanly, and what it read again for a build before
/// that read other kinds. An opening that did none of them says nothing.
fn opened_lines(opened: &Opened) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(migrated) = &opened.migrated {
        lines.push(format!(
            "hive daemon: the store moved from schema {} to schema {}, and keeps the file before in {}",
            migrated.from,
            migrated.to,
            migrated.copy.display()
        ));
    }
    if let Some(checked) = &opened.checked {
        let found = if checked.problems.is_empty() {
            "nothing is wrong".to_owned()
        } else {
            format!("wrong: {}", checked.problems.join("; "))
        };
        lines.push(format!(
            "hive daemon: the store was checked, as its last writer did not stop cleanly: schema {}, {} events held: {found}",
            checked.schema, checked.counts.held
        ));
    }
    let reread = opened.reread;
    if reread != Default::default() {
        lines.push(format!(
            "hive daemon: the store read its events again for this build: {} read that a build before did not read, {} starts of runs that now hold their name, {} contested, {} that this build does not read",
            reread.read, reread.claimed, reread.contested, reread.unread
        ));
    }
    lines
}

/// The error of a start that finds the lock of its home held: it names the home, and the process
/// and the port of the daemon that holds it, as its `daemon.json` says them.
fn second(home: &Path, not_taken: NotTaken) -> io::Error {
    let NotTaken::Held(_) = &not_taken else {
        return not_taken.into();
    };
    let first = match read_kept(home) {
        Ok(Some(kept)) => format!(
            ": the process {} listens on 127.0.0.1:{} since {}",
            kept.process, kept.port, kept.started_at
        ),
        _ => String::new(),
    };
    io::Error::new(
        io::ErrorKind::AddrInUse,
        HomeHeld(format!(
            "a daemon of the home {} runs already{first}. One daemon serves a home: stop it with hive daemon stop",
            home.display()
        )),
    )
}

/// The error of a start that found the lock of its home held by another daemon, which serves the
/// home.
#[derive(Debug)]
pub struct HomeHeld(String);

impl fmt::Display for HomeHeld {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for HomeHeld {}

impl HomeHeld {
    /// Whether `error` is one.
    pub fn of(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|inner| inner.is::<Self>())
    }
}

/// What a start says of the port that it took.
fn said_of(took: Took, kept: Option<u16>) -> String {
    match (took, kept) {
        (Took::Kept(port), _) => {
            format!("hive daemon: listens on 127.0.0.1:{port}, the port of the start before")
        }
        (Took::Drawn(port) | Took::Picked(port), None) => {
            format!("hive daemon: listens on 127.0.0.1:{port}, as no start before kept a port")
        }
        (Took::Drawn(port) | Took::Picked(port), Some(kept)) => format!(
            "hive daemon: listens on 127.0.0.1:{port}, as the system did not let it bind the port of the start before, {kept}"
        ),
    }
}

/// The error of a start whose `api.json` does not read back as its clients read it (the module
/// doc, The start): which home, why, and a removal of the file that failed.
fn not_taken(home: &Path, why: &io::Error, removed: io::Result<()>) -> io::Error {
    let why = NotOwn::of(why).map_or_else(
        || {
            format!("does not read back: {why}. No client would find the daemon, so it does not serve")
        },
        |not_own| {
            format!(
                "is not this user's own: {not_own}. No client takes such a file, so the daemon does not serve: name a home on a file system that keeps the owner and the rights of its files"
            )
        },
    );
    let removed = removed.map_or_else(
        |error| format!(" The file could not be removed either: {error}."),
        |()| String::new(),
    );
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!(
            "the api.json that it wrote into {} {why}.{removed}",
            home.display()
        ),
    )
}

/// Serves a started daemon within the bounds of the daemon ([`Bounds::DAEMON`]) until `stopped`
/// ends, and then stops it ([`serve_within`]).
pub fn serve(
    started: Started,
    stopped: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    serve_within(started, stopped, Bounds::DAEMON)
}

/// Serves a started daemon within `bounds` until `stopped` ends or a client asks for the stop
/// (`POST /daemon/stop`), and then stops it (the module doc, The stop): `api.json` is removed
/// first and the live streams end, what is under way is answered within the grace, the parts stop
/// in the reverse order of their starts, the writer thread of the store ends once the jobs that
/// wait are kept, the store closes, and the lock of the home goes last. The file is removed again
/// at the end, whether the serving ended well or not, and an error of that removal or of the store
/// is the error of the stop.
pub fn serve_within(
    started: Started,
    stopped: impl Future<Output = ()> + Send + 'static,
    bounds: Bounds,
) -> io::Result<()> {
    let Started {
        listener,
        hub,
        running,
        home,
        port,
        proof,
        lock,
        took: _,
        diagnostics,
        token,
        watching,
    } = started;
    let mut parts = match started_parts(&home, &diagnostics) {
        Ok(parts) => parts,
        Err(error) => {
            let _ = remove_api_file(&home);
            let _ = closed(running);
            return Err(error);
        }
    };
    let asked = Arc::new(Notify::new());
    let first = home.clone();
    let heard = Arc::clone(&asked);
    let ending = Arc::clone(&hub);
    let stopped = async move {
        tokio::select! {
            () = stopped => {}
            () = heard.notified() => {}
        }
        let _ = remove_api_file(&first);
        // Each live stream ends after the frame under way, so that the grace waits on none.
        let _ = on_the_hub(&ending, |hub| hub.end_streams()).await;
    };
    let stopping = Arc::new(AtomicBool::new(false));
    let drain = Drain {
        home: home.clone(),
        hub: Arc::clone(&hub),
        port,
        token,
        diagnostics: diagnostics.clone(),
        stopping: Arc::clone(&stopping),
    };
    // The ticks of the drain: one waits at most, and the stop sends one more to end the thread.
    let (tick, ticks) = mpsc::sync_channel::<()>(1);
    let served = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .and_then(|runtime| {
            // The listener takes connections from here on, and they wait in its queue until the
            // runtime accepts them: the drain starts once the daemon serves.
            let draining = thread::Builder::new()
                .name("spool".to_owned())
                .spawn(move || drain.run(&ticks));
            match &draining {
                Ok(_) => {
                    runtime.spawn(drain_on_the_tick(tick.clone(), bounds.spool));
                }
                Err(error) => diagnostics.say(format!(
                    "hive daemon: the spool was not drained, so the next start takes it: {error}"
                )),
            }
            runtime.spawn(close_on_the_tick(Arc::clone(&hub)));
            if let Some(watching) = watching {
                runtime.spawn(scan_on_the_clock(
                    watching,
                    Arc::clone(&hub),
                    diagnostics.clone(),
                ));
            }
            let served = runtime.block_on(transport(listener, hub, proof, stopped, asked, bounds));
            // A connection still under way after the grace is dropped, not waited for.
            runtime.shutdown_background();
            // The drain ends after the hook that it hands over, and leaves the rest in the spool.
            // A tick that waits already wakes the thread as this one does.
            stopping.store(true, Ordering::SeqCst);
            let _ = tick.try_send(());
            if let Ok(draining) = draining {
                let _ = draining.join();
            }
            served
        });
    for part in parts.iter_mut().rev() {
        part.stop();
    }
    let stored = closed(running);
    if let Err(error) = &stored {
        diagnostics.say(format!(
            "hive daemon: the store did not close cleanly: {error}"
        ));
    }
    let removed = remove_api_file(&home);
    let released = lock.release();
    served.and(stored).and(removed).and(released)
}

/// Ends the writer thread of the store once the jobs that wait are kept, and closes the store, so
/// that the next opening needs no check (the module doc, The stop).
fn closed(running: Running) -> io::Result<()> {
    running
        .stop()
        .and_then(SqliteStore::close)
        .map_err(|error: StoreError| io::Error::other(format!("the store did not close: {error}")))
}

/// The drain of the spool of a home into its hub (the module doc, The start and The serving).
struct Drain {
    home: PathBuf,
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    port: u16,
    token: Token,
    diagnostics: Diagnostics,
    stopping: Arc<AtomicBool>,
}

impl Drain {
    /// Drains the spool at once and at each of `ticks`, until the daemon stops ([`passes`]).
    fn run(self, ticks: &mpsc::Receiver<()>) {
        passes(
            &self.home,
            ticks,
            &self.stopping,
            |hook, body| self.take(hook, body),
            |line| self.diagnostics.say(line),
        );
    }

    /// Hands one hook of the spool to the hub, as the shim posts it: its job on the writer of the
    /// store is waited for outside the lock of the hub, as the job of a posted hook is, so that the
    /// drain holds no request back while the store commits.
    fn take(&self, hook: &Spooled, body: &[u8]) -> io::Result<()> {
        if self.stopping.load(Ordering::SeqCst) {
            return Err(io::Error::other("the daemon stops"));
        }
        let host = format!("127.0.0.1:{}", self.port);
        let bearer = format!("Bearer {}", self.token.as_str());
        let stamp = hook.stamp.text();
        let path = format!("/hooks/{}", hook.harness);
        let hub = || self.hub.lock().unwrap_or_else(PoisonError::into_inner);
        let served = hub().serve(&Request {
            method: "POST",
            path: &path,
            query: "",
            headers: &[("Host", &host), ("Authorization", &bearer), (STAMP, &stamp)],
            body,
        });
        let answer = match served {
            Served::Waits(waiting) => {
                let kept = waiting.kept_now();
                hub().answer_kept(kept)
            }
            Served::Whole(answer) | Served::Stop(answer) => answer,
            // A hook is answered whole or through its job, and never with a file, a stream or a
            // list.
            Served::Asset(_) | Served::Stream(_) | Served::List(_) => {
                server::refuse(ErrorCode::Internal)
            }
        };
        match answer.status {
            200..=299 => Ok(()),
            // A hook refused for what it holds is refused again at every drain.
            400..=499 => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the hub refused it with {}", answer.status),
            )),
            status => Err(io::Error::other(format!("the hub answered {status}"))),
        }
    }
}

/// Drains the spool of `home` through `take` at once, and again at each of `ticks`, until
/// `stopping` is set or the ticks end: a pass takes what the spool holds, and finds nothing in an
/// empty spool. A take that fails for anything but what the hook holds, as the `503` of a keeper
/// that is busy, ends that pass alone, and a later pass takes its file. A pass that took or moved
/// files says so through `say`; one that ended with files in place says why, once, until a pass
/// ends otherwise, so that a keeper that stays busy for a while is said once (the module doc, The
/// start).
fn passes(
    home: &Path,
    ticks: &mpsc::Receiver<()>,
    stopping: &AtomicBool,
    mut take: impl FnMut(&Spooled, &[u8]) -> io::Result<()>,
    mut say: impl FnMut(String),
) {
    let mut left = None;
    while !stopping.load(Ordering::SeqCst) {
        let drained = spool::drain(home, &mut take);
        let line = drained_line(home, &drained);
        let again = drained.is_err() && line == left;
        if let Some(line) = line.clone().filter(|_| !again) {
            say(line);
        }
        left = line.filter(|_| drained.is_err());
        if ticks.recv().is_err() {
            return;
        }
    }
}

/// The tick of the drain of the spool: every `every` ([`Bounds::spool`]), the thread of the drain
/// looks at the spool again (the module doc, The start). A tick that finds the last one not taken
/// yet is dropped, as the thread is still draining. It runs until the runtime of the serving ends,
/// or the thread of the drain ended.
async fn drain_on_the_tick(tick: mpsc::SyncSender<()>, every: Duration) {
    loop {
        Deadline::after(every).await;
        if let Err(mpsc::TrySendError::Disconnected(())) = tick.try_send(()) {
            return;
        }
    }
}

/// The tick of the ends: every [`CLOSE_EVERY`], the hub closes the runs that are due, and the job
/// of the close is waited for outside its lock (the module doc, The serving). It runs until the
/// runtime of the serving ends.
async fn close_on_the_tick(hub: Arc<Mutex<Hub<SqliteStore>>>) {
    loop {
        Deadline::after(CLOSE_EVERY).await;
        let Some(Some(waiting)) = on_the_hub(&hub, Hub::close_runs).await else {
            continue;
        };
        let kept = waiting.kept().await;
        let _ = on_the_hub(&hub, move |hub| hub.closed(kept)).await;
    }
}

/// The scans of the definition files: when the registry names its next scan, by the clock of the
/// daemon, the files are scanned on a thread that may block, and where anything changed the hub
/// takes what they define now, and the daemon says how many files changed (the module doc, The
/// serving). It runs until the runtime of the serving ends; a scan that panicked ends it, and the
/// panic is said as every panic is.
async fn scan_on_the_clock(
    mut watching: Watching,
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    diagnostics: Diagnostics,
) {
    loop {
        Deadline::after(watching.due_in()).await;
        let Ok((back, changed)) = tokio::task::spawn_blocking(move || {
            let changed = watching.scan();
            (watching, changed)
        })
        .await
        else {
            return;
        };
        watching = back;
        if let Some((defined, line)) = changed {
            diagnostics.say(line);
            take_defined(&hub, defined).await;
        }
    }
}

/// The line that says what a drain did, `None` where the spool held nothing.
fn drained_line(home: &Path, drained: &io::Result<Drained>) -> Option<String> {
    let spool = home.join(SPOOL);
    match drained {
        Ok(Drained {
            taken: 0,
            unread: 0,
        }) => None,
        Ok(Drained { taken, unread: 0 }) => Some(format!(
            "hive daemon: took {taken} hooks from the spool {}",
            spool.display()
        )),
        Ok(Drained { taken, unread }) => Some(format!(
            "hive daemon: took {taken} hooks from the spool {}, and moved {unread} files that do not read into {UNREAD}/ beside them",
            spool.display()
        )),
        Err(error) => Some(format!(
            "hive daemon: the spool {} was drained in part, so a later pass takes the rest: {error}",
            spool.display()
        )),
    }
}

/// Starts the parts of the daemon (`parts.rs`) in the order of their list. A part that does not
/// start stops those that started before it, in the reverse order, and its error ends the start.
fn started_parts(home: &Path, diagnostics: &Diagnostics) -> io::Result<Vec<Box<dyn Part>>> {
    let with = With { home, diagnostics };
    let mut started: Vec<Box<dyn Part>> = Vec::new();
    for mut part in parts::parts() {
        if let Err(error) = part.start(&with) {
            for begun in started.iter_mut().rev() {
                begun.stop();
            }
            return Err(io::Error::new(
                error.kind(),
                format!(
                    "the part {} of the daemon did not start: {error}",
                    part.name()
                ),
            ));
        }
        started.push(part);
    }
    Ok(started)
}

/// Ends a daemon that started and does not serve, as the stop of a serving daemon ends: removes
/// `api.json`, ends the writer thread of the store and closes the store, and lets go of the lock of
/// the home last, so that a start that follows in the home opens the store at once.
pub fn stop(started: Started) -> io::Result<()> {
    let Started {
        hub,
        running,
        home,
        lock,
        ..
    } = started;
    let removed = remove_api_file(&home);
    let stored = closed(running);
    drop(hub);
    let released = lock.release();
    removed.and(stored).and(released)
}

/// The serving: every request to the one handler, until `stopped` ends and what is under way is
/// answered, or the grace of `bounds` has passed since.
async fn transport(
    listener: TcpListener,
    hub: Arc<Mutex<Hub<SqliteStore>>>,
    proof: ProofKey,
    stopped: impl Future<Output = ()> + Send + 'static,
    asked: Arc<Notify>,
    bounds: Bounds,
) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let listener = Listening {
        listener: tokio::net::TcpListener::from_std(listener)?,
        bounds,
        connections: Arc::default(),
    };
    let proof = Arc::new(proof);
    let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let hub = Arc::clone(&hub);
        let proof = Arc::clone(&proof);
        let asked = Arc::clone(&asked);
        async move { answer(&hub, &proof, &asked, request).await }
    });
    let (began, beginning) = oneshot::channel::<()>();
    let stopped = async move {
        stopped.await;
        let _ = began.send(());
    };
    let serving = axum::serve(listener, app.into_make_service_with_connect_info::<Pace>())
        .with_graceful_shutdown(stopped)
        .into_future();
    let grace = async move {
        if beginning.await.is_ok() {
            Deadline::after(bounds.grace).await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        served = serving => served,
        () = grace => Ok(()),
    }
}

/// A request as the socket took it, owned, so that the door and the hub take it on a thread of
/// their own (the module doc, The serving).
struct Owned {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
}

impl Owned {
    /// The headers, as the door and the hub read them.
    fn headers(&self) -> Vec<(&str, &str)> {
        self.headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect()
    }
}

/// Runs `call` on the hub under its one lock, on a thread of the runtime that may block, so that a
/// long call of the hub, or a wait for its lock, holds no thread that serves connections (the
/// module doc, The serving). A call that panicked is `None`, and the panic is said as every panic
/// is.
async fn on_the_hub<S, T>(
    hub: &Arc<Mutex<Hub<S>>>,
    call: impl FnOnce(&mut Hub<S>) -> T + Send + 'static,
) -> Option<T>
where
    S: Store + Send + 'static,
    T: Send + 'static,
{
    let hub = Arc::clone(hub);
    tokio::task::spawn_blocking(move || {
        call(&mut hub.lock().unwrap_or_else(PoisonError::into_inner))
    })
    .await
    .ok()
}

/// The most bytes of a body that the daemon reads on the path of `own`, `None` for a route of the
/// API (the module doc, The serving): the bound of a hook on the path of a hook or of a status
/// line, which the hub takes as a hook; that of telemetry on a path of telemetry; and one byte past
/// the bound of the API on the path of a route, of the stop or of a page, so that the hub refuses a
/// longer body without waiting for the rest of it.
fn body_most(own: Option<&Own<'_>>) -> usize {
    match own {
        Some(Own::Hook { .. } | Own::StatusLine { .. }) => HOOK_MOST,
        Some(Own::Telemetry { .. }) => TELEMETRY_MOST,
        Some(Own::Stop | Own::Page { .. }) | None => BODY_MOST + 1,
    }
}

/// Gives the hub what a scan defined (`Hub::defined`, `Hub::declare`) under its lock, and where the
/// price table changed, rebuilds the projections on the reader apart of the hub with no lock held
/// and swaps them in under it, so that no request waits for a read of the whole log.
async fn take_defined<S>(hub: &Arc<Mutex<Hub<S>>>, defined: Defined)
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let rebuild = on_the_hub(hub, move |hub| {
        let rebuild = hub.defined(defined.world, defined.prices);
        hub.declare(defined.declarations);
        rebuild
    })
    .await
    .flatten();
    if let Some(rebuild) = rebuild
        && let Ok(rebuilt) = tokio::task::spawn_blocking(move || rebuild.run()).await
    {
        let _ = on_the_hub(hub, move |hub| hub.rebuilt(rebuilt)).await;
    }
}

/// The answer of a list of the events: its page read on the reader apart of the hub with no lock
/// held, on a thread of the runtime that may block, with the views lent under the lock of the hub
/// for each judgement alone, as a stream reads. A read that panicked is `None`.
async fn listed<S>(hub: &Arc<Mutex<Hub<S>>>, listing: Listing) -> Option<Answer>
where
    S: Store + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let hub = Arc::clone(hub);
    tokio::task::spawn_blocking(move || {
        let lock = || hub.lock().unwrap_or_else(PoisonError::into_inner);
        let reader = lock().reader_apart();
        listing.answer(reader.as_ref(), &|judge| {
            lock().with_views(|views| judge(views));
        })
    })
    .await
    .ok()
}

/// What the call on the hub gives a request: what the hub served, or, for a job of a hook or of
/// telemetry that it handed over to the writer, the task that waits for the job and answers it,
/// spawned with the hand over (the module doc, The serving).
enum Handed {
    /// What the hub served, where it handed no job over.
    Served(Box<Served>),
    /// The task that waits for a job and gives the answer of the hub after it.
    Answering(tokio::task::JoinHandle<Option<Answer>>),
}

/// The answer to one request, with the proof of its nonce: the refusal of the door, or the answer
/// of the hub to the request with its body (the module doc, The serving).
async fn answer<S>(
    hub: &Arc<Mutex<Hub<S>>>,
    proof: &ProofKey,
    stopping: &Notify,
    request: axum::extract::Request,
) -> Response
where
    S: OwnReader + Send + 'static,
    S::Reader: Reader + Send + Sync + 'static,
{
    let pace = request
        .extensions()
        .get::<ConnectInfo<Pace>>()
        .map_or_else(Pace::default, |ConnectInfo(pace)| pace.clone());
    let (head, body) = request.into_parts();
    let owned = Arc::new(Owned {
        method: head.method.as_str().to_owned(),
        path: head.uri.path().to_owned(),
        query: head.uri.query().unwrap_or("").to_owned(),
        headers: head
            .headers
            .iter()
            .filter_map(|(name, value)| {
                Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
            })
            .collect(),
    });
    let proven = proof_header(proof, &owned.headers());
    let own = Own::of(&owned.path);
    // A page passes on to the hub where the door refused it only for the credential that a page
    // does not carry (the module doc of `paths.rs`).
    let page = matches!(own, Some(Own::Page { .. }));
    let most = body_most(own.as_ref());
    let asked = Arc::clone(&owned);
    let admitted = on_the_hub(hub, move |hub| {
        let headers = asked.headers();
        let asked = Asked {
            method: &asked.method,
            path: &asked.path,
            headers: &headers,
        };
        // The route that takes a code passed the door with no credential, and keeps its connection
        // no more than a refusal does (the module doc, The serving).
        admit(hub.door(), &asked).map(|passed| matches!(passed.reach(), Reached::Code { .. }))
    })
    .await;
    let closes = match admitted {
        Some(Ok(closes)) => closes,
        Some(Err(ErrorCode::TokenMissing)) if page => false,
        Some(Err(code)) => {
            pace.begin(Phase::Answer);
            return response(server::refuse(code), proven, true);
        }
        None => {
            pace.begin(Phase::Answer);
            return response(server::refuse(ErrorCode::Internal), proven, true);
        }
    };
    pace.begin(Phase::Body);
    let declared = head
        .headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.parse::<u64>().ok());
    let over = || vec![0; most + 1];
    let body = if declared.is_some_and(|length| length > most as u64) {
        over()
    } else {
        axum::body::to_bytes(body, most)
            .await
            .map_or_else(|_| over(), |read| read.to_vec())
    };
    let answering = pace.begin(Phase::Answer);
    // The job of a hook or of telemetry is waited for outside the lock of the hub, so that the
    // requests in flight share one commit of the store (`keep.rs`, Jobs in flight). The wait and
    // the answer run as a task of their own, spawned under the call on the hub as it hands the job
    // over: a client that goes at any moment, the moment of the hand over included, ends the
    // request and not the task, so the views catch up and the live streams wake after every kept
    // job (the module doc).
    let runtime = tokio::runtime::Handle::current();
    let after = Arc::clone(hub);
    let handed = on_the_hub(hub, move |hub| {
        let headers = owned.headers();
        let served = hub.serve(&Request {
            method: &owned.method,
            path: &owned.path,
            query: &owned.query,
            headers: &headers,
            body: &body,
        });
        match served {
            Served::Waits(waiting) => Handed::Answering(runtime.spawn(async move {
                let kept = waiting.kept().await;
                on_the_hub(&after, move |hub| hub.answer_kept(kept)).await
            })),
            served => Handed::Served(Box::new(served)),
        }
    })
    .await;
    let answered = match handed {
        Some(Handed::Answering(task)) => match task.await {
            Ok(Some(answer)) => response(answer, proven, closes),
            Ok(None) | Err(_) => response(server::refuse(ErrorCode::Internal), proven, true),
        },
        Some(Handed::Served(served)) => match *served {
            Served::Whole(answer) => response(answer, proven, closes),
            Served::Stop(answer) => {
                // The stop begins once the answer is handed on: the grace of the stop lets it be
                // written (the module doc, The stop).
                if (200..300).contains(&answer.status) {
                    stopping.notify_one();
                }
                response(answer, proven, true)
            }
            Served::Asset(asset) => from_binary(asset),
            Served::List(listing) => match listed(hub, listing).await {
                Some(answer) => response(answer, proven, closes),
                None => response(server::refuse(ErrorCode::Internal), proven, true),
            },
            Served::Stream(stream) => {
                // A stream takes a place of its own, or is busy, and then a reader of its own
                // (the module doc of `live.rs`). It is no whole answer, and its connection does
                // not go idle while it runs. The place and the watch are taken under the lock of
                // the hub, and the reader is waited for outside it, as the job of a hook is.
                let taken = match on_the_hub(hub, |hub| {
                    let place = hub.place()?;
                    Some((place, hub.watch(), hub.open_reader()))
                })
                .await
                {
                    Some(Some((place, watch, opening))) => {
                        let reader = match opening {
                            Ok(opening) => opening.opened().await,
                            Err(not) => Err(not),
                        };
                        Some(Some((place, watch, reader)))
                    }
                    Some(None) => Some(None),
                    None => None,
                };
                return match taken {
                    Some(Some((place, watch, Ok(reader)))) => {
                        let feed = Arc::new(Feeding::new(Arc::clone(hub), reader));
                        live::response(Live::new(stream, feed, watch, place), proven)
                    }
                    Some(Some((place, _, Err(not)))) => {
                        // A reader that does not open gives its place back before the answer.
                        drop(place);
                        let code = match not {
                            NotWritten::Busy(_) => ErrorCode::Busy,
                            NotWritten::Store(_) | NotWritten::Lost => ErrorCode::Internal,
                        };
                        response(server::refuse(code), proven, closes)
                    }
                    Some(None) => response(server::refuse(ErrorCode::Busy), proven, closes),
                    None => response(server::refuse(ErrorCode::Internal), proven, true),
                };
            }
            // The call on the hub turns every job that it hands over into the task that waits for
            // it, so none comes back here.
            Served::Waits(_) => response(server::refuse(ErrorCode::Internal), proven, true),
        },
        // A call on the hub that panicked gave nothing.
        None => response(server::refuse(ErrorCode::Internal), proven, true),
    };
    // A whole answer leaves its connection idle, under the bound of an idle connection (the module
    // doc, The serving).
    pace.idle_after(answering);
    answered
}

/// The answer that sends a file of the web UI from the binary, without a copy of its bytes.
fn from_binary(asset: &'static ui::Asset) -> Response {
    let mut built = Response::builder().status(StatusCode::OK);
    for (name, value) in ui::headers_of(asset) {
        built = built.header(name, value);
    }
    built.body(Body::from(asset.bytes)).unwrap_or_else(|_| {
        let mut failed = Response::new(Body::empty());
        *failed.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        failed
    })
}

/// The listener of the daemon: every connection that it takes sends without delay, is paced
/// ([`Paced`]), and is counted against [`CONNECTIONS_MOST`].
struct Listening {
    listener: tokio::net::TcpListener,
    bounds: Bounds,
    connections: Arc<Connections>,
}

impl Listener for Listening {
    type Io = Paced;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Paced, SocketAddr) {
        loop {
            let (stream, address) =
                <tokio::net::TcpListener as Listener>::accept(&mut self.listener).await;
            // It sends without delay, or with it where the system refuses that (the module doc,
            // The serving).
            let _ = stream.set_nodelay(true);
            // A connection for which no room is made is closed at once, unread.
            if let Some(slot) = self.connections.take() {
                return (
                    Paced::new(stream, self.bounds, Arc::clone(&self.connections), slot),
                    address,
                );
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

/// The connections that the daemon serves, at most [`CONNECTIONS_MOST`] (the module doc, The
/// serving).
#[derive(Default)]
struct Connections {
    /// A slot for each connection that is served.
    held: Mutex<Vec<Weak<Slot>>>,
    /// The last order in which a connection went idle.
    order: AtomicU64,
}

impl Connections {
    /// The slot of a new connection. Past [`CONNECTIONS_MOST`] the connection that went idle first
    /// of those that idle is closed to make room, and where none idles there is no room: `None`.
    fn take(&self) -> Option<Arc<Slot>> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let served = |slot: &Weak<Slot>| slot.upgrade().is_some_and(|slot| !slot.is_closed());
        held.retain(served);
        if held.len() >= CONNECTIONS_MOST {
            let idlest = held
                .iter()
                .filter_map(Weak::upgrade)
                .filter_map(|slot| Some((slot.idle_since()?, slot)))
                .min_by_key(|(since, _)| *since)?;
            idlest.1.close();
            held.retain(served);
        }
        let slot = Arc::new(Slot::default());
        held.push(Arc::downgrade(&slot));
        Some(slot)
    }

    /// The order of a connection that goes idle now: later than every order given before.
    fn next(&self) -> u64 {
        self.order.fetch_add(1, Ordering::SeqCst).wrapping_add(1)
    }
}

/// What the listener and the handler know of one connection: its phase, whether it idles, and
/// since when in the order of going idle, and whether it was closed to make room.
#[derive(Default, Debug)]
struct Slot {
    /// The count of the phases begun on it, times four, and the phase ([`Pace`]).
    pace: AtomicU64,
    /// The order in which it went idle, or 0 while it is not idle.
    idle: AtomicU64,
    /// Whether it was closed to make room.
    closed: AtomicBool,
    /// The waker of its last read, which a close and the beginning of the idle phase wake.
    waker: Mutex<Option<Waker>>,
}

impl Slot {
    /// The order in which it went idle, where it idles.
    fn idle_since(&self) -> Option<u64> {
        Some(self.idle.load(Ordering::SeqCst)).filter(|since| *since != 0)
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Closes it: its next read ends the connection.
    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.wake();
    }

    /// Wakes its last read, so that the reader looks at the connection again.
    fn wake(&self) {
        let waker = self
            .waker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    /// Keeps the waker of a read, which [`Slot::wake`] wakes.
    fn wake_on_close(&self, cx: &Context<'_>) {
        let mut waker = self.waker.lock().unwrap_or_else(PoisonError::into_inner);
        if !waker
            .as_ref()
            .is_some_and(|kept| kept.will_wake(cx.waker()))
        {
            *waker = Some(cx.waker().clone());
        }
    }
}

/// What a connection waits for, and so which deadline runs (the module doc, The serving).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// The head of a request, within [`Bounds::head`].
    Head,
    /// The body of a request whose head passed the door, within [`Bounds::body`].
    Body,
    /// The answer, under no deadline but that of each write ([`Bounds::write`]), up to the first
    /// byte of the next request.
    Answer,
    /// A whole answer was given: the connection idles within [`Bounds::idle`] until the first byte
    /// of the next request.
    Idle,
}

/// The phase of one connection, which the handler of its requests begins and its reader follows:
/// the count of the phases begun on it, times four, and the phase. A deadline runs anew from each
/// beginning, of the phase that was among them. It is kept in the slot of the connection.
#[derive(Clone, Default, Debug)]
struct Pace(Arc<Slot>);

/// The value of a [`Pace`] that follows `was` with the beginning of `phase`.
fn next_pace(was: u64, phase: Phase) -> u64 {
    let code = match phase {
        Phase::Head => 0,
        Phase::Body => 1,
        Phase::Answer => 2,
        Phase::Idle => 3,
    };
    ((was >> 2).wrapping_add(1) << 2) | code
}

impl Pace {
    /// Begins `phase`, and gives the value of the pace that it set.
    fn begin(&self, phase: Phase) -> u64 {
        let mut was = self.0.pace.load(Ordering::SeqCst);
        loop {
            let next = next_pace(was, phase);
            match self
                .0
                .pace
                .compare_exchange_weak(was, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return next,
                Err(now) => was = now,
            }
        }
    }

    /// Begins the idle phase where the phase is still the answer that `answering` began, and no
    /// byte of a next request came meanwhile. The read of the connection, which may wait under no
    /// deadline since the answer began, is woken to set the deadline of the idle phase.
    fn idle_after(&self, answering: u64) {
        let idle = self.0.pace.compare_exchange(
            answering,
            next_pace(answering, Phase::Idle),
            Ordering::SeqCst,
            Ordering::SeqCst,
        );
        if idle.is_ok() {
            self.0.wake();
        }
    }

    /// The phase begun last, with the count of phases begun.
    fn now(&self) -> u64 {
        self.0.pace.load(Ordering::SeqCst)
    }
}

/// The phase of a value of [`Pace::now`].
fn phase(now: u64) -> Phase {
    match now & 3 {
        0 => Phase::Head,
        1 => Phase::Body,
        2 => Phase::Answer,
        _ => Phase::Idle,
    }
}

impl Connected<IncomingStream<'_, Listening>> for Pace {
    fn connect_info(stream: IncomingStream<'_, Listening>) -> Self {
        stream.io().pace.clone()
    }
}

/// One connection of the daemon: read under the deadline of its phase, written under the deadline
/// of a write, and closed in stages (the module doc, The serving).
struct Paced {
    stream: tokio::net::TcpStream,
    pace: Pace,
    bounds: Bounds,
    /// The connections of the daemon, among which the slot of this one is held.
    connections: Arc<Connections>,
    /// The value of [`Pace::now`] for which `deadline` was set.
    set_for: u64,
    /// The deadline of a head, of a body or of an idle connection, and none while an answer is
    /// under way.
    deadline: Option<Deadline>,
    /// The deadline of a write that waits for its client to take bytes, from the moment it began to
    /// wait.
    writing: Option<Deadline>,
    /// Whether a deadline passed. The connection is then neither read nor written, and its drop
    /// closes it unanswered.
    passed: bool,
    /// The close in stages, once it began: the bytes that it dropped, and its deadline.
    closing: Option<(usize, Deadline)>,
}

impl Paced {
    /// A connection that the listener took: its first head begins at once.
    fn new(
        stream: tokio::net::TcpStream,
        bounds: Bounds,
        connections: Arc<Connections>,
        slot: Arc<Slot>,
    ) -> Self {
        let pace = Pace(slot);
        Self {
            stream,
            set_for: pace.now(),
            pace,
            bounds,
            connections,
            deadline: Some(Deadline::after(bounds.head)),
            writing: None,
            passed: false,
            closing: None,
        }
    }

    /// Whether the deadline of the phase has passed. A phase that began since the last look sets
    /// its deadline first, and its place among the idle connections. Until the deadline passes, the
    /// waker of `cx` is woken when it does.
    fn overdue(&mut self, cx: &mut Context<'_>) -> bool {
        let now = self.pace.now();
        if now != self.set_for {
            self.set_for = now;
            let idle = phase(now) == Phase::Idle;
            self.deadline = match phase(now) {
                Phase::Head => Some(Deadline::after(self.bounds.head)),
                Phase::Body => Some(Deadline::after(self.bounds.body)),
                Phase::Answer => None,
                Phase::Idle => Some(Deadline::after(self.bounds.idle)),
            };
            let since = if idle { self.connections.next() } else { 0 };
            self.pace.0.idle.store(since, Ordering::SeqCst);
        }
        if let Some(deadline) = &mut self.deadline {
            self.passed |= deadline.passed(cx);
        }
        self.passed
    }

    /// A write that the stream polled, under the deadline of a write ([`Bounds::write`]): one that
    /// waits runs it from the moment it began to wait, and one that moves ends it.
    fn written<T>(
        &mut self,
        cx: &mut Context<'_>,
        polled: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if polled.is_ready() {
            self.writing = None;
            return polled;
        }
        let bound = self.bounds.write;
        if self
            .writing
            .get_or_insert_with(|| Deadline::after(bound))
            .passed(cx)
        {
            self.passed = true;
            return Poll::Ready(Err(overdue()));
        }
        Poll::Pending
    }

    /// Whether the connection is neither read nor written any more: a deadline passed, or it was
    /// closed to make room.
    fn ended(&self) -> bool {
        self.passed || self.pace.0.is_closed()
    }

    /// Closes the connection in stages (RFC 9112, 9.6): it stops writing, then reads on and drops
    /// what comes until the client closes, [`DRAIN_MOST`] bytes came, or [`Bounds::drain`] passed.
    /// Its drop closes the connection then.
    fn close_in_stages(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if self.closing.is_none() {
            match Pin::new(&mut self.stream).poll_shutdown(cx) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Err(_)) => return Poll::Ready(Ok(())),
                Poll::Ready(Ok(())) => {}
            }
            self.closing = Some((0, Deadline::after(self.bounds.drain)));
        }
        let Some((dropped, deadline)) = &mut self.closing else {
            return Poll::Ready(Ok(()));
        };
        let mut scratch = [0_u8; 4096];
        while *dropped < DRAIN_MOST && !deadline.passed(cx) {
            let mut read = ReadBuf::new(&mut scratch);
            match Pin::new(&mut self.stream).poll_read(cx, &mut read) {
                Poll::Pending => return Poll::Pending,
                Poll::Ready(Ok(())) if !read.filled().is_empty() => {
                    *dropped += read.filled().len();
                }
                // The client closed, or the connection failed.
                Poll::Ready(_) => break,
            }
        }
        Poll::Ready(Ok(()))
    }
}

/// The error of a read or a write on a connection whose deadline passed.
fn overdue() -> io::Error {
    io::Error::new(
        io::ErrorKind::TimedOut,
        "the request did not come within the deadline of the daemon",
    )
}

impl AsyncRead for Paced {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let paced = self.get_mut();
        // The waker is kept before the look, so that a close between the two wakes this read.
        paced.pace.0.wake_on_close(cx);
        if paced.pace.0.is_closed() {
            // A connection closed to make room ends as a client that closed ends.
            return Poll::Ready(Ok(()));
        }
        if paced.overdue(cx) {
            return Poll::Ready(Err(overdue()));
        }
        let before = buf.filled().len();
        let read = Pin::new(&mut paced.stream).poll_read(cx, buf);
        if buf.filled().len() > before
            && matches!(phase(paced.pace.now()), Phase::Answer | Phase::Idle)
        {
            // The first byte after an answer begins the head of the next request.
            paced.pace.begin(Phase::Head);
            paced.overdue(cx);
        }
        read
    }
}

impl AsyncWrite for Paced {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let paced = self.get_mut();
        if paced.ended() {
            return Poll::Ready(Err(overdue()));
        }
        let polled = Pin::new(&mut paced.stream).poll_write(cx, buf);
        paced.written(cx, polled)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let paced = self.get_mut();
        if paced.ended() {
            return Poll::Ready(Err(overdue()));
        }
        let polled = Pin::new(&mut paced.stream).poll_write_vectored(cx, bufs);
        paced.written(cx, polled)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let paced = self.get_mut();
        let polled = Pin::new(&mut paced.stream).poll_flush(cx);
        paced.written(cx, polled)
    }

    /// Closes the connection in stages, or at once where a deadline passed or it was closed to make
    /// room.
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let paced = self.get_mut();
        if paced.ended() {
            return Poll::Ready(Ok(()));
        }
        paced.close_in_stages(cx)
    }
}

/// An answer of the hub as a response of the transport, with the header of its proof where the
/// request had a nonce, and `Connection: close` where it `closes` its connection, which the
/// transport then closes after it in stages. One that the transport cannot write is a `500` with no
/// body.
fn response(answer: Answer, proof: Option<(&str, String)>, closes: bool) -> Response {
    let mut built = Response::builder().status(answer.status);
    let close = closes.then(|| (CONNECTION.as_str(), "close".to_owned()));
    for (name, value) in answer.headers.iter().chain(&proof).chain(&close) {
        built = built.header(*name, value);
    }
    built.body(Body::from(answer.body)).unwrap_or_else(|_| {
        let mut failed = Response::new(Body::empty());
        *failed.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        failed
    })
}

/// Ends when the daemon is to stop (the module doc, The stop), and at the end of the session of the
/// user where `session_ended` tells it (`session.rs`). A way that cannot be listened for stops
/// nothing, and the others still do.
async fn stopped(until_stdin_ends: bool, session_ended: Option<oneshot::Receiver<()>>) {
    let input = async move {
        if until_stdin_ends {
            input_ended().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    // A window that went without an end of the session drops its sender, which stops nothing.
    let session = async move {
        let told = match session_ended {
            Some(ended) => ended.await.is_ok(),
            None => false,
        };
        if !told {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        Ok(()) = tokio::signal::ctrl_c() => {}
        () = ended_by_the_system() => {}
        () = input => {}
        () = session => {}
    }
}

/// Ends at the signal `TERM`, the usual end of a process, or `HUP`, which the close of its
/// terminal sends.
#[cfg(unix)]
async fn ended_by_the_system() {
    use tokio::signal::unix::{SignalKind, signal};
    let at = |kind: SignalKind| async move {
        match signal(kind) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    tokio::select! {
        () = at(SignalKind::terminate()) => {}
        () = at(SignalKind::hangup()) => {}
    }
}

/// Ends at Ctrl-Break, at the close of the daemon's console, at the logoff of its user and at the
/// shutdown of the system, as the console tells them. Without a listener of these the system ends
/// the process at once, and `api.json` stays behind. A daemon without a console, or one that loads
/// `user32.dll`, hears no logoff or shutdown here, and hears them through its window
/// (`session.rs`).
#[cfg(windows)]
async fn ended_by_the_system() {
    use tokio::signal::windows::{ctrl_break, ctrl_close, ctrl_logoff, ctrl_shutdown};
    // Each listener is a type of its own, with one method `recv` alike.
    macro_rules! at {
        ($listen:expr) => {
            async {
                match $listen {
                    Ok(mut listener) => {
                        listener.recv().await;
                    }
                    Err(_) => std::future::pending::<()>().await,
                }
            }
        };
    }
    tokio::select! {
        () = at!(ctrl_break()) => {}
        () = at!(ctrl_close()) => {}
        () = at!(ctrl_logoff()) => {}
        () = at!(ctrl_shutdown()) => {}
    }
}

/// Never ends: a system with neither signals nor the console of Windows.
#[cfg(not(any(unix, windows)))]
async fn ended_by_the_system() {
    std::future::pending::<()>().await;
}

/// Ends when the standard input of the daemon ends, which a thread of its own reads to its end
/// (the module doc, The stop). Where no thread starts, it never ends.
async fn input_ended() {
    let (ended, end) = oneshot::channel::<()>();
    let watching = std::thread::Builder::new()
        .name("stdin".to_owned())
        .spawn(move || {
            let mut input = io::stdin().lock();
            let mut taken = [0_u8; 1024];
            loop {
                match input.read(&mut taken) {
                    Ok(0) => break,
                    Ok(_) => {}
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                    Err(_) => break,
                }
            }
            let _ = ended.send(());
        });
    if watching.is_ok() {
        let _ = end.await;
    } else {
        std::future::pending::<()>().await;
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Shutdown, TcpStream};
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use hive_adapter::{Adapter, Control, Cx, Declaration, Input, ObserveError, Observed, Tested};
    use hive_api::contract::door::API_FILE;
    use hive_api::contract::live::STREAMS_MOST;
    use hive_api::contract::proof::{NONCE, Nonce, PROOF};
    use hive_api::server::stream::{Next, Stream};
    use hive_core::body::BodyRef;
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::id::{NodeId, PersonId, ProjectId, RunId};
    use hive_core::name::RunName;
    use hive_core::time::Timestamp;
    use hive_rules::contract::{Answer as RuleAnswer, Point};
    use hive_store::contract::{
        Appended, BlobError, Blobs, Claim, MemoryReader, MemoryStore, Passed, Position, StoreId,
        Writer,
    };
    use hive_store::ingest::Home;
    use hive_testkit::runner::home::Home as TestHome;

    use super::*;
    use crate::cli::client::{Client, read_answer};
    use crate::daemon::diagnostics::QUEUE;
    use crate::daemon::home::testing::let_others_write;
    use crate::daemon::hub::testing::PORT;
    use crate::daemon::live::Feed;
    use crate::daemon::stamp::{SEED_BYTES, Stamp};
    use crate::daemon::telemetry::{NotReceived, Receiver, Signal};

    /// The wait of each step of a request of a test, a socket timeout: far past what a step takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// A daemon started in a home of a test, on a simulated clock and seeded randomness. What it
    /// says is dropped and counted, as no thread writes it.
    fn started(home: &TestHome) -> Started {
        started_saying(home, Diagnostics::new().0)
    }

    /// A daemon started as [`started`] starts one, which says what it says to `diagnostics`.
    fn started_saying(home: &TestHome, diagnostics: Diagnostics) -> Started {
        started_by(home, diagnostics, 7)
    }

    /// A daemon started as [`started_saying`] starts one, with randomness of the seed `seed`.
    fn started_by(home: &TestHome, diagnostics: Diagnostics, seed: u64) -> Started {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(seed)),
            diagnostics,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"))
    }

    /// The status and the body of the answer of the hub of a started daemon to `method target`,
    /// with the host of the daemon and the token of its `api.json`, as a client asks over its
    /// socket.
    fn asked(started: &Started, method: &str, target: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let host = format!("127.0.0.1:{}", started.port);
        let bearer = format!("Bearer {}", started.token.as_str());
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let answer = started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .handle(&Request {
                method,
                path,
                query,
                headers: &[("Host", &host), ("Authorization", &bearer)],
                body,
            });
        (answer.status, answer.body)
    }

    /// What a client reads of a home: the installation, the projects and the log.
    fn read_of(started: &Started) -> Vec<(u16, String)> {
        ["/v1/installation", "/v1/projects", "/v1/events?limit=1000"]
            .into_iter()
            .map(|target| {
                let (status, body) = asked(started, "GET", target, b"");
                (status, String::from_utf8_lossy(&body).into_owned())
            })
            .collect()
    }

    /// A restart keeps the node, the person and the project for unfiled work that the first start
    /// of the home drew (`ids.rs`), and the log under the id of its store: a second start whose
    /// randomness would draw other ids answers what the first answered.
    #[test]
    fn a_restart_keeps_the_ids_of_the_home_and_its_log() {
        let home = TestHome::new("restart").expect("a home of the test");
        let started = started_by(&home, Diagnostics::new().0, 7);
        let hook = br#"{"hook_event_name":"SessionStart","session_id":"kept","cwd":"/work/shop","source":"startup"}"#;
        assert_eq!(
            asked(&started, "POST", "/hooks/claude-code", hook).0,
            200,
            "the hook is taken"
        );
        let first = read_of(&started);
        stop(started).expect("the daemon stops");
        let started = started_by(&home, Diagnostics::new().0, 8);
        let again = read_of(&started);
        stop(started).expect("the daemon stops");
        assert!(
            first.iter().all(|(status, _)| *status == 200),
            "the first start answers: {first:?}"
        );
        assert!(
            first[2].1.contains("\"items\":[{"),
            "the log holds the events of the hook: {}",
            first[2].1
        );
        assert_eq!(
            again, first,
            "a restart answers with the ids of the home and the log of its store"
        );
    }

    /// A store in memory whose readers for a stream do not open, as a store on SQLite whose file
    /// does not open again: the rest it does as the store in memory.
    struct Unreadable(MemoryStore);

    impl Writer for Unreadable {
        fn store(&self) -> StoreId {
            Writer::store(&self.0)
        }

        fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
            self.0.append(batch)
        }

        fn claim(
            &mut self,
            project: ProjectId,
            name: &RunName,
            run: RunId,
        ) -> Result<Claim, StoreError> {
            self.0.claim(project, name, run)
        }
    }

    impl Blobs for Unreadable {
        fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
            self.0.put(body)
        }

        fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
            self.0.get(body)
        }
    }

    impl Store for Unreadable {
        type Reader = MemoryReader;

        fn reader(&self) -> MemoryReader {
            self.0.reader()
        }
    }

    impl OwnReader for Unreadable {
        fn own_reader(&self) -> Result<MemoryReader, StoreError> {
            Err(StoreError::new("the store of the test opens no reader"))
        }
    }

    /// The hub of a test over the store that `store` makes, behind its lock, and the token of its
    /// `api.json`.
    fn hub_over<S: Store>(store: impl FnOnce(StoreId) -> S) -> (Arc<Mutex<Hub<S>>>, Token)
    where
        S::Reader: Send + Sync,
    {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at));
        let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(7));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let home = Home {
            node: made().id(NodeId::new),
            person: made().id(PersonId::new),
            unfiled: made().id(ProjectId::new),
        };
        let token = Token::from_bytes([7; 32]);
        let person = Actor::Person {
            person: home.person,
        };
        let parts = Parts {
            store: store(StoreId::new(made())),
            ingest: Ingest::new(home),
            adapters: Vec::new(),
            door: Door::new(PORT, token.clone(), person, Vec::new()),
            installation: InstallationFacts {
                node: home.node,
                person: home.person,
                zone: "UTC".to_owned(),
            },
            clock,
            entropy,
            diagnostics: Diagnostics::new().0,
        };
        let given = Given {
            token: Some(token.clone()),
            world: hive_api::server::read::World::default(),
            prices: None,
            declarations: None,
            dev: None,
            stand_in: None,
        };
        (Arc::new(Mutex::new(Hub::with(parts, given))), token)
    }

    /// The answer to a request of the live stream of `hub`, as the socket hands it on.
    fn live_of<S>(
        runtime: &tokio::runtime::Runtime,
        hub: &Arc<Mutex<Hub<S>>>,
        token: &Token,
    ) -> Response
    where
        S: OwnReader + Send + 'static,
        S::Reader: Reader + Send + Sync + 'static,
    {
        let request = axum::http::Request::builder()
            .method("GET")
            .uri("/v1/events/live")
            .header("Host", format!("127.0.0.1:{PORT}"))
            .header("Authorization", format!("Bearer {}", token.as_str()))
            .body(Body::empty())
            .expect("a request");
        let proof = ProofKey::from_bytes([3; 32]);
        runtime.block_on(answer(hub, &proof, &Notify::new(), request))
    }

    /// The places of the streams of `hub` that are free now.
    fn free<S: Store>(hub: &Arc<Mutex<Hub<S>>>) -> usize
    where
        S::Reader: Send + Sync,
    {
        let hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
        let taken: Vec<_> = (0..STREAMS_MOST).filter_map(|_| hub.place()).collect();
        taken.len()
    }

    /// A stream reads on a reader of its own, which the daemon opens where the stream takes its
    /// place (`live.rs`, The reader). A reader that does not open is answered `500`, and its place
    /// comes back at once; a stream whose reader opens holds its place while its body lives.
    #[test]
    fn a_stream_whose_reader_does_not_open_is_answered_500_and_gives_its_place_back() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, token) = hub_over(MemoryStore::new);
        let served = live_of(&runtime, &hub, &token);
        assert_eq!(
            served.status(),
            200,
            "a reader that opens serves its stream"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST - 1,
            "the stream holds its place while its body lives"
        );
        drop(served);
        let (hub, token) = hub_over(|id| Unreadable(MemoryStore::new(id)));
        let refused = live_of(&runtime, &hub, &token);
        assert_eq!(
            refused.status(),
            500,
            "a stream whose reader does not open is answered 500"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST,
            "the place of a stream whose reader did not open comes back before its answer is read"
        );
        drop(refused);
    }

    /// A job of the keeper of a test.
    type Gated = Box<dyn FnOnce(&mut MemoryStore) + Send>;

    /// A keeper of a test whose thread runs no job before its gate opens, as the writer of the
    /// store on SQLite runs none while it commits a long group, and says when a job is handed to
    /// it.
    #[derive(Clone)]
    struct Busy {
        jobs: mpsc::SyncSender<Gated>,
        handed: mpsc::SyncSender<()>,
    }

    impl crate::daemon::keep::Keeper for Busy {
        type Writer = MemoryStore;

        fn try_run<R, J, D>(&self, job: J, done: D) -> Result<(), crate::daemon::keep::Busy>
        where
            R: Send + 'static,
            J: FnOnce(&mut MemoryStore) -> Result<R, StoreError> + Send + 'static,
            D: FnOnce(Result<R, StoreError>) + Send + 'static,
        {
            self.jobs
                .try_send(Box::new(move |store| done(job(store))))
                .map_err(|_| crate::daemon::keep::Busy::Full)?;
            let _ = self.handed.try_send(());
            Ok(())
        }

        fn own_view(writer: &MemoryStore, read: &mut dyn FnMut(&dyn Reader)) {
            read(&writer.reader());
        }
    }

    /// A stream opens its reader outside the lock of the hub: it takes its place and its watch
    /// under the lock, hands the opening of its reader to the keeper, and waits for it with the
    /// lock free, so that every other request is served while the writer of the store is busy. A
    /// stream that waited for its reader under the lock held every request of the daemon behind the
    /// writer.
    #[test]
    fn a_stream_waits_for_its_reader_outside_the_lock_of_the_hub() {
        let (hub, token) = hub_over(MemoryStore::new);
        let (jobs, queue) = mpsc::sync_channel::<Gated>(QUEUE_OF_JOBS.get());
        let (handed, handing) = mpsc::sync_channel(1);
        let (gate, gated) = mpsc::channel::<()>();
        let ran = Arc::new(AtomicBool::new(false));
        let running = Arc::clone(&ran);
        let keeper = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hand_over(move |mut store| {
                let thread = thread::spawn(move || {
                    // The writer is busy until the test opens the gate, or for the bound of the
                    // wait where the lock of the hub never came free.
                    let _ = gated.recv_timeout(WAIT);
                    running.store(true, Ordering::SeqCst);
                    while let Ok(job) = queue.recv() {
                        job(&mut store);
                    }
                });
                Ok((Busy { jobs, handed }, thread))
            })
            .expect("the hub hands its store over");
        let asking = {
            let hub = Arc::clone(&hub);
            thread::spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .expect("a runtime");
                live_of(&runtime, &hub, &token).status()
            })
        };
        handing
            .recv_timeout(WAIT)
            .expect("the stream hands the opening of its reader to the keeper");
        drop(hub.lock().unwrap_or_else(PoisonError::into_inner));
        assert!(
            !ran.load(Ordering::SeqCst),
            "the lock of the hub is free while the stream waits for its reader"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST - 1,
            "the stream holds its place while it waits"
        );
        gate.send(()).expect("the keeper waits at its gate");
        assert_eq!(
            asking.join().expect("the request does not panic"),
            200,
            "the stream is served once its reader opens"
        );
        assert_eq!(
            free(&hub),
            STREAMS_MOST,
            "its place comes back with its body"
        );
        drop(hub);
        keeper.join().expect("the keeper ends with its last sender");
    }

    /// The reader apart of a hub of a test, which counts its reads, and those made while the lock
    /// of the hub was held.
    struct Watching {
        reader: Arc<dyn Reader + Send + Sync>,
        hub: std::sync::Weak<Mutex<Hub<MemoryStore>>>,
        reads: Arc<std::sync::atomic::AtomicUsize>,
        held: Arc<std::sync::atomic::AtomicUsize>,
    }

    impl Watching {
        /// Watches the reads apart of `hub` from now on, and gives the count of the reads and of
        /// those made under its lock.
        fn reads_apart_of(
            hub: &Arc<Mutex<Hub<MemoryStore>>>,
        ) -> (
            Arc<std::sync::atomic::AtomicUsize>,
            Arc<std::sync::atomic::AtomicUsize>,
        ) {
            let (reads, held) = (Arc::default(), Arc::default());
            let mut locked = hub.lock().unwrap_or_else(PoisonError::into_inner);
            let watching = Self {
                reader: locked.reader_apart(),
                hub: Arc::downgrade(hub),
                reads: Arc::clone(&reads),
                held: Arc::clone(&held),
            };
            locked.read_apart_on(Arc::new(watching));
            (reads, held)
        }
    }

    impl Reader for Watching {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &hive_store::contract::Scope,
            after: Option<&hive_store::contract::Position>,
            limit: std::num::NonZeroUsize,
        ) -> Result<hive_store::contract::Page, hive_store::contract::ReadError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            if let Some(hub) = self.hub.upgrade()
                && matches!(hub.try_lock(), Err(std::sync::TryLockError::WouldBlock))
            {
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
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// The hub of a test over the store in memory that holds the golden log `cache`.
    fn hub_of_cache() -> (Arc<Mutex<Hub<MemoryStore>>>, Token) {
        let log = hive_testkit::mock_api::golden::GoldenLog::read(
            &hive_testkit::golden::logs().join("cache"),
        )
        .unwrap_or_else(|why| panic!("{why}"));
        let (hub, token) = hub_over(MemoryStore::new);
        hub.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .grow(log.texts)
            .unwrap_or_else(|_| panic!("the store of the hub takes the log"));
        (hub, token)
    }

    /// The status and the body of the answer of `hub` to `GET target` in place, under its lock,
    /// as a test without a socket reads it.
    fn handled(hub: &Arc<Mutex<Hub<MemoryStore>>>, token: &Token, target: &str) -> (u16, Vec<u8>) {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let host = format!("127.0.0.1:{PORT}");
        let bearer = format!("Bearer {}", token.as_str());
        let answer = hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .handle(&Request {
                method: "GET",
                path,
                query,
                headers: &[("Host", &host), ("Authorization", &bearer)],
                body: b"",
            });
        (answer.status, answer.body)
    }

    /// A scan that changes the price table has the projections rebuilt from the log on the reader
    /// apart of the hub with no lock of the hub held, and then swapped in, so that no request waits
    /// for a read of the whole log. A rebuild under the lock held every request of the daemon for
    /// as long as the log is long.
    #[test]
    fn a_new_price_table_rebuilds_the_projections_with_no_lock_of_the_hub_held() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, token) = hub_of_cache();
        let (reads, held) = Watching::reads_apart_of(&hub);
        let before = handled(&hub, &token, "/v1/sessions");
        runtime.block_on(take_defined(
            &hub,
            Defined {
                world: hive_api::server::read::World::default(),
                prices: Some(hive_testkit::runner::bench::prices(Timestamp::MIN)),
                declarations: Arc::new(hive_store::ingest::attribute::NoDeclarations),
            },
        ));
        let after = handled(&hub, &token, "/v1/sessions");
        assert!(
            reads.load(Ordering::SeqCst) > 0,
            "the projections were rebuilt on the reader apart"
        );
        assert_eq!(
            held.load(Ordering::SeqCst),
            0,
            "no read of the rebuild under the lock of the hub"
        );
        assert_eq!((before.0, after.0), (200, 200));
        assert_ne!(
            before.1, after.1,
            "the rebuilt projections price the sessions"
        );
    }

    /// A list of the events reads its page on the reader apart of the hub with no lock of the hub
    /// held, and takes the lock only for what the views say of what it read: its answer is the
    /// answer of the hub in place. A list read under the lock held every request of the daemon
    /// while it passed the log.
    #[test]
    fn a_list_of_the_events_reads_its_page_with_no_lock_of_the_hub_held() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let (hub, token) = hub_of_cache();
        let (reads, held) = Watching::reads_apart_of(&hub);
        let targets = ["/v1/events?kind=later.none", "/v1/events?limit=50"];
        let mut through = Vec::new();
        for target in targets {
            let request = axum::http::Request::builder()
                .method("GET")
                .uri(target)
                .header("Host", format!("127.0.0.1:{PORT}"))
                .header("Authorization", format!("Bearer {}", token.as_str()))
                .body(Body::empty())
                .expect("a request");
            let proof = ProofKey::from_bytes([3; 32]);
            let (status, body) = runtime.block_on(async {
                let served = answer(&hub, &proof, &Notify::new(), request).await;
                let status = served.status().as_u16();
                let body = axum::body::to_bytes(served.into_body(), usize::MAX)
                    .await
                    .expect("the body of the answer");
                (status, body.to_vec())
            });
            through.push((status, body));
        }
        assert!(
            reads.load(Ordering::SeqCst) >= targets.len(),
            "each page was read on the reader apart"
        );
        assert_eq!(
            held.load(Ordering::SeqCst),
            0,
            "no read of a list under the lock of the hub"
        );
        for (target, answered) in targets.into_iter().zip(through) {
            assert_eq!(
                answered,
                handled(&hub, &token, target),
                "{target}: the answer of the hub in place"
            );
        }
    }

    /// A daemon of a test that serves on a thread until the sender is dropped or sends, and the
    /// channel on which the thread says how its serving ended.
    fn serving(started: Started) -> (oneshot::Sender<()>, mpsc::Receiver<io::Result<()>>) {
        serving_within(started, Bounds::DAEMON)
    }

    /// A daemon of a test that serves within `bounds`, as [`serving`] does.
    fn serving_within(
        started: Started,
        bounds: Bounds,
    ) -> (oneshot::Sender<()>, mpsc::Receiver<io::Result<()>>) {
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
        (stop, end)
    }

    /// A bound that no test reaches: an hour.
    const NEVER: Duration = Duration::from_secs(3600);

    /// A bound that a test waits for: a fraction of a second, far below [`WAIT`].
    const SHORT: Duration = Duration::from_millis(200);

    /// Stops a daemon of a test, and waits within [`WAIT`], a channel timeout, until its serving
    /// ended well.
    fn stop_serving(stop: oneshot::Sender<()>, end: &mpsc::Receiver<io::Result<()>>) {
        let _ = stop.send(());
        end.recv_timeout(WAIT)
            .unwrap_or_else(|why| {
                panic!("the serving did not end within {WAIT:?} of the stop: {why}")
            })
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }

    /// A tick of a wait for a condition, a channel timeout.
    const TICK: Duration = Duration::from_millis(20);

    /// A connection that holds the daemon: it sends the first lines of a head with no token, and
    /// never ends the head.
    fn holding(port: u16) -> TcpStream {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream
            .write_all(
                format!("POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n")
                    .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the head is not written: {why}"));
        stream
    }

    /// Waits until the daemon of `home` has taken every connection made before this call: it
    /// answers one more request, which the system queued behind them.
    fn taken(home: &TestHome) {
        let answered = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/installation", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(answered.status, 200, "the request that follows is answered");
    }

    #[test]
    fn api_json_goes_first_at_a_stop() {
        let home = TestHome::new("first").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        // A grace that the test does not reach: the connection holds the stop until it closes.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                grace: NEVER,
                ..Bounds::DAEMON
            },
        );
        let held = holding(port);
        taken(&home);
        let _ = stop.send(());
        let file = home.folder().join(API_FILE);
        let ticks = WAIT.as_millis() / TICK.as_millis();
        let mut gone = false;
        for _ in 0..ticks {
            match served.recv_timeout(TICK) {
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                ended => panic!(
                    "the serving ended while a connection held it, which the stop keeps through its grace: {ended:?}"
                ),
            }
            if !file.exists() {
                gone = true;
                break;
            }
        }
        assert!(
            gone,
            "api.json is still in the home {WAIT:?} after the stop, while a connection holds the daemon: its removal is the first act of every stop (the module doc, The stop)"
        );
        drop(held);
        served
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| {
                panic!("the serving did not end within {WAIT:?} of the close of the last connection: {why}")
            })
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }

    /// A request written as it stands, and its whole answer as it came.
    fn raw_answer(port: u16, request: &str) -> Vec<u8> {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream
            .write_all(request.as_bytes())
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        answer
    }

    /// A request written as it stands, and the status and the body of its answer.
    fn raw(port: u16, request: &str) -> (u16, Vec<u8>) {
        let answer = raw_answer(port, request);
        let answered = read_answer(&answer).unwrap_or_else(|| {
            panic!(
                "the answer does not read: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        (answered.status, answered.body)
    }

    #[test]
    fn every_answer_to_a_well_formed_nonce_carries_its_proof_and_no_other_does() {
        let home = TestHome::new("proof").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let nonce = Nonce::from_bytes([5; 16]);
        let proof = file.proof.prove(&nonce);
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        let ask = |target: &str, more: &str| {
            let answer = raw_answer(
                port,
                &format!(
                    "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{more}Connection: close\r\n\r\n"
                ),
            );
            let text = String::from_utf8_lossy(&answer).into_owned();
            let status = read_answer(&answer)
                .unwrap_or_else(|| panic!("the answer does not read: {text}"))
                .status;
            let proofs: Vec<String> = text
                .split("\r\n\r\n")
                .next()
                .unwrap_or_default()
                .split("\r\n")
                .filter_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case(PROOF)
                        .then(|| value.trim().to_owned())
                })
                .collect();
            (status, proofs)
        };
        let well_formed = format!("{NONCE}: {}\r\n", nonce.text());
        for (case, target, more, status) in [
            (
                "a request that passes",
                "/v1/installation",
                format!("{token}{well_formed}"),
                200,
            ),
            (
                "a request that the door refuses",
                "/v1/installation",
                well_formed.clone(),
                401,
            ),
            (
                "a path of no route",
                "/v1/nothing",
                format!("{token}{well_formed}"),
                404,
            ),
            (
                "the nonce in upper case",
                "/v1/installation",
                format!("{token}{NONCE}: {}\r\n", nonce.text().to_uppercase()),
                200,
            ),
        ] {
            assert_eq!(
                ask(target, &more),
                (status, vec![proof.clone()]),
                "{case} is answered with the proof of its nonce under the key of api.json"
            );
        }
        for (case, more) in [
            ("no nonce", token.clone()),
            (
                "a nonce of 31 digits",
                format!("{token}{NONCE}: {}\r\n", &nonce.text()[..31]),
            ),
            (
                "a nonce that is no number",
                format!("{token}{NONCE}: nonce\r\n"),
            ),
            ("two nonces", format!("{token}{well_formed}{well_formed}")),
        ] {
            assert_eq!(
                ask("/v1/installation", &more),
                (200, Vec::new()),
                "{case}: no proof, and no refusal either"
            );
        }
        stop_serving(stop, &served);
    }

    #[test]
    fn api_json_is_written_after_the_bind_and_removed_at_the_stop() {
        let home = TestHome::new("listen").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        assert_eq!(file.port, started.port, "api.json names the bound port");
        // The port listens before anything serves: the system takes a connection to a bound
        // socket into its queue.
        drop(
            TcpStream::connect((Ipv4Addr::LOCALHOST, file.port))
                .expect("the port of api.json listens once the file is there"),
        );
        let port = started.port;
        let (stop, served) = serving(started);
        let answered = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/installation", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            answered.status,
            200,
            "{}",
            String::from_utf8_lossy(&answered.body)
        );
        stop_serving(stop, &served);
        assert!(
            !home.folder().join(API_FILE).exists(),
            "api.json is removed at the stop"
        );
        assert!(
            TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), WAIT)
                .is_err(),
            "nothing listens at the port after the stop"
        );
    }

    #[test]
    fn a_hook_over_the_bound_is_refused_after_the_door() {
        let home = TestHome::new("bound").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let over = HOOK_MOST + 1;
        let head = |authorization: &str| {
            format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{authorization}Content-Type: application/json\r\nContent-Length: {over}\r\nConnection: close\r\n\r\n"
            )
        };
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        let (status, body) = raw(port, &head(&token));
        assert_eq!(
            status,
            413,
            "a hook over the bound is too large: {}",
            String::from_utf8_lossy(&body)
        );
        let (status, _) = raw(port, &head(""));
        assert_eq!(
            status, 401,
            "the door comes first: a hook over the bound without the token is not admitted"
        );
        stop_serving(stop, &served);
    }

    /// The bodies that reached an adapter or a receiver of a test, in their order.
    type Notes = Arc<Mutex<Vec<Vec<u8>>>>;

    /// A receiver of the telemetry of Claude Code that notes each body that reaches it and reads
    /// none, so that each is answered `400`.
    struct ReadsNone(Notes);

    impl Receiver for ReadsNone {
        fn harness(&self) -> &str {
            "claude-code"
        }

        fn receive(
            &self,
            _: Signal,
            _: &str,
            body: &[u8],
        ) -> Result<Vec<hive_core::event::Event>, NotReceived> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(body.to_vec());
            Err(NotReceived::Body(
                "the receiver of the test reads no body".to_owned(),
            ))
        }
    }

    /// Lets the hub of `started` take telemetry of Claude Code through [`ReadsNone`], and gives
    /// what reaches it.
    fn receiving(started: &Started) -> Notes {
        let notes = Notes::default();
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .receiving(Arc::new(ReadsNone(Arc::clone(&notes))));
        notes
    }

    /// The adapter of Claude Code, which notes the bytes of each input that reaches it.
    struct Noting {
        adapter: ClaudeCode,
        notes: Notes,
    }

    impl Adapter for Noting {
        fn declaration(&self) -> &Declaration {
            self.adapter.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            self.notes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(input.bytes.to_vec());
            self.adapter.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
            self.adapter.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.adapter.control()
        }
    }

    /// The body of a request is read up to the bound of its path and no further: a body in chunks
    /// that passes the bound by a byte and never ends is answered at once, where a route read up to
    /// the bound of a hook waited for megabytes that never came. The deadline of a body is never
    /// reached here, so only the bound answers.
    #[test]
    fn a_body_is_read_up_to_the_bound_of_its_path_and_answered_there() {
        let home = TestHome::new("bound-of-path").expect("a home of the test");
        let started = started(&home);
        receiving(&started);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                body: NEVER,
                ..Bounds::DAEMON
            },
        );
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        for (method, path, credential, bound, refused) in [
            ("POST", "/v1/open", token.as_str(), BODY_MOST + 1, true),
            (
                "POST",
                "/hooks/claude-code",
                token.as_str(),
                HOOK_MOST,
                true,
            ),
            (
                "POST",
                "/statusline/claude-code",
                token.as_str(),
                HOOK_MOST,
                true,
            ),
            (
                "POST",
                "/telemetry/claude-code/v1/logs",
                token.as_str(),
                TELEMETRY_MOST,
                true,
            ),
            // A page takes no body and reads none past the bound of the API.
            ("GET", "/", "", BODY_MOST + 1, false),
        ] {
            let mut stream = connected(port);
            stream.set_write_timeout(Some(WAIT)).expect("a timeout");
            let over = bound + 1;
            stream
                .write_all(
                    format!(
                        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{credential}Content-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n{over:x}\r\n"
                    )
                    .as_bytes(),
                )
                .and_then(|()| stream.write_all(&vec![b' '; over]))
                .and_then(|()| stream.write_all(b"\r\n"))
                .unwrap_or_else(|why| panic!("{method} {path}: the body is not written: {why}"));
            let answer = next_answer(&stream);
            let status = read_answer(&answer).map(|answered| answered.status);
            if refused {
                assert_eq!(
                    status,
                    Some(413),
                    "{method} {path}: a body past the bound of its path is too large: {}",
                    String::from_utf8_lossy(&answer)
                );
            } else {
                assert!(
                    status.is_some_and(|status| status != 413),
                    "{method} {path}: a page is answered as a page: {}",
                    String::from_utf8_lossy(&answer)
                );
            }
        }
        stop_serving(stop, &served);
    }

    /// The bound of the API bounds no hook, status line or telemetry: each reads a body longer than
    /// it whole and is not refused as too large.
    #[test]
    fn a_hook_a_status_line_and_telemetry_take_a_body_past_the_bound_of_the_api() {
        let home = TestHome::new("past-the-api").expect("a home of the test");
        let given = Notes::default();
        let started = started_reading(
            &home,
            Arc::new(Noting {
                adapter: ClaudeCode::observing(),
                notes: Arc::clone(&given),
            }),
        );
        let received = receiving(&started);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let padded = |text: &str| {
            let mut body = text.to_owned();
            body.push_str(&" ".repeat(BODY_MOST + 2 - text.len()));
            body
        };
        let line = r#"{"session_id":"long","model":{"display_name":"a model"}}"#;
        for (path, body, notes) in [
            ("/hooks/claude-code", padded(&session_start("long")), &given),
            ("/statusline/claude-code", padded(line), &given),
            ("/telemetry/claude-code/v1/logs", padded("{}"), &received),
        ] {
            let (status, answer) = raw(
                port,
                &format!(
                    "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    file.token.as_str(),
                    body.len()
                ),
            );
            let said = String::from_utf8_lossy(&answer);
            assert_ne!(status, 413, "{path}: {said}");
            let reached = notes.lock().unwrap_or_else(PoisonError::into_inner).pop();
            assert!(
                reached.as_deref() == Some(body.as_bytes()),
                "{path}: the body of {} bytes reaches its reader whole ({status}: {said})",
                body.len()
            );
        }
        stop_serving(stop, &served);
    }

    /// The adapter of Claude Code, whose observation of each input says that it began and then
    /// waits until the test lets it go: the job of a hook holds the writer of the store meanwhile,
    /// as a slow commit does.
    struct Slow {
        adapter: ClaudeCode,
        began: Mutex<mpsc::Sender<()>>,
        released: Mutex<mpsc::Receiver<()>>,
    }

    impl Adapter for Slow {
        fn declaration(&self) -> &Declaration {
            self.adapter.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            let _ = self
                .began
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(());
            let _ = self
                .released
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .recv_timeout(WAIT);
            self.adapter.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &RuleAnswer, tested: Option<&Tested>) -> Vec<u8> {
            self.adapter.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.adapter.control()
        }
    }

    /// A daemon of a test started as [`started`] starts one, its store on SQLite in the home and
    /// handed to its writer thread, and its `api.json` written, whose hub reads the hooks of
    /// Claude Code through `adapter` alone.
    fn started_reading(home: &TestHome, adapter: Arc<dyn Adapter>) -> Started {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let clock: Arc<dyn Clock> = Arc::new(SimulatedClock::new(at));
        let entropy: Arc<dyn Entropy> = Arc::new(SeededEntropy::new(7));
        let made = || draw(clock.as_ref(), entropy.as_ref()).expect("seeded entropy draws");
        let lock = HomeLock::take(home.folder()).expect("the lock of the home of the test");
        let ids = Home {
            node: made().id(NodeId::new),
            person: made().id(PersonId::new),
            unfiled: made().id(ProjectId::new),
        };
        let store = SqliteStore::open(
            home.folder(),
            made(),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the test opens")
        .store;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port of the system");
        let port = listener.local_addr().expect("the bound address").port();
        let token = Token::from_bytes([7; 32]);
        let proof = ProofKey::from_bytes([3; 32]);
        let person = Actor::Person { person: ids.person };
        let mut hub = Hub::with(
            Parts {
                store,
                ingest: Ingest::new(ids),
                adapters: vec![adapter],
                door: Door::new(port, token.clone(), person, Vec::new()),
                installation: InstallationFacts {
                    node: ids.node,
                    person: ids.person,
                    zone: "UTC".to_owned(),
                },
                clock,
                entropy,
                diagnostics: Diagnostics::new().0,
            },
            Given {
                token: Some(token.clone()),
                ..Given::default()
            },
        );
        let running = hub
            .hand_over(|store| Log::start(store, QUEUE_OF_JOBS))
            .expect("the writer of the store starts");
        write_api_file(
            home.folder(),
            &ApiFile {
                api: MAJOR,
                port,
                token: token.clone(),
                proof: proof.clone(),
            },
        )
        .expect("api.json is written");
        Started {
            listener,
            hub: Arc::new(Mutex::new(hub)),
            running,
            home: home.folder().to_owned(),
            port,
            proof,
            lock,
            took: Took::Picked(port),
            diagnostics: Diagnostics::new().0,
            token,
            watching: None,
        }
    }

    /// A feed of a live stream that sends each newest position of the log that its stream was
    /// woken with, and has nothing to give: what the growth of the log tells a stream.
    struct Told(Mutex<mpsc::Sender<Option<Position>>>);

    impl Feed for Told {
        fn next(&self, _: &mut Stream, newest: Option<&Position>) -> Result<Next, StoreError> {
            let _ = self
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .send(newest.copied());
            Ok(Next::Wait)
        }
    }

    /// Whether `holds` comes to hold within [`WAIT`], looked at every [`TICK`], a channel
    /// timeout.
    fn comes(mut holds: impl FnMut() -> bool) -> bool {
        let (_ticking, ticks) = mpsc::channel::<()>();
        for _ in 0..WAIT.as_millis() / TICK.as_millis() {
            if holds() {
                return true;
            }
            let _ = ticks.recv_timeout(TICK);
        }
        holds()
    }

    /// A hook whose client goes while its job holds the writer of the store is kept all the same,
    /// and once it is, the views catch up with it and the live streams wake to it: neither depends
    /// on a client that is still there to read the answer.
    #[test]
    fn a_hook_whose_client_goes_during_a_slow_commit_still_moves_the_views_and_wakes_the_streams() {
        let home = TestHome::new("client-goes").expect("a home of the test");
        let (began, beginning) = mpsc::channel();
        let (release, released) = mpsc::channel();
        let slow = Slow {
            adapter: ClaudeCode::observing(),
            began: Mutex::new(began),
            released: Mutex::new(released),
        };
        let started = started_reading(&home, Arc::new(slow));
        let (hub, port, token) = (
            Arc::clone(&started.hub),
            started.port,
            started.token.clone(),
        );
        let host = format!("127.0.0.1:{port}");
        let bearer = format!("Bearer {}", token.as_str());
        // A live stream that waits for the log to grow, as one that a client holds open.
        let (stream, place, watch) = {
            let mut hub = hub.lock().unwrap_or_else(PoisonError::into_inner);
            let Served::Stream(stream) = hub.serve(&Request {
                method: "GET",
                path: "/v1/events/live",
                query: "",
                headers: &[("Host", &host), ("Authorization", &bearer)],
                body: b"",
            }) else {
                panic!("the live stream is a stream");
            };
            let place = hub.place().expect("a place for the stream");
            (stream, place, hub.watch())
        };
        let (told, telling) = mpsc::channel();
        let mut live = Live::new(stream, Arc::new(Told(Mutex::new(told))), watch, place);
        let streaming = thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("a runtime of the stream")
                .block_on(async move { while live.next_frame().await.is_some() {} });
        });
        let (stop, served) = serving(started);
        let input = r#"{"hook_event_name":"SessionStart","session_id":"gone","cwd":"/work/shop","source":"startup"}"#;
        let mut client = connected(port);
        client
            .write_all(
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: {host}\r\nAuthorization: {bearer}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{input}",
                    input.len()
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the hook is not written: {why}"));
        beginning
            .recv_timeout(WAIT)
            .expect("the job of the hook runs on the writer of the store");
        // The client goes while its job holds the writer, as a shim whose time ran out does: the
        // daemon reads the end of the connection and drops the request.
        client
            .shutdown(Shutdown::Write)
            .unwrap_or_else(|why| panic!("the client does not go: {why}"));
        let rest = rest_of(&client).unwrap_or_else(|why| {
            panic!("the daemon holds the connection of a client that went: {why}")
        });
        assert!(
            rest.is_empty(),
            "a client that went is given no answer: {}",
            String::from_utf8_lossy(&rest)
        );
        drop(release);
        let reached = || hub.lock().unwrap_or_else(PoisonError::into_inner).reached();
        assert!(
            comes(|| reached().is_some()),
            "the views are still behind the log {WAIT:?} after the job of a hook whose client went was kept: the catch up after a job runs whether or not its client is still there"
        );
        let mut woken = false;
        for _ in 0..WAIT.as_millis() / TICK.as_millis() {
            match telling.recv_timeout(TICK) {
                Ok(Some(newest)) => {
                    assert_eq!(
                        Some(newest),
                        reached(),
                        "the stream wakes to what the views reflect"
                    );
                    woken = true;
                    break;
                }
                Ok(None) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(
            woken,
            "a live stream was not woken to the job of a hook whose client went"
        );
        stop_serving(stop, &served);
        streaming.join().expect("the stream ends at the stop");
    }

    /// A body that comes as the test sends it, in pieces over a channel, and ends when the test
    /// drops the sender.
    struct Pieces(tokio::sync::mpsc::Receiver<Vec<u8>>);

    impl futures_core::Stream for Pieces {
        type Item = Result<Vec<u8>, io::Error>;

        fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
            self.0.poll_recv(cx).map(|piece| piece.map(Ok))
        }
    }

    /// A hook whose request ends while the call on the hub that hands its job over to the writer
    /// still runs, as one does whose client goes at that moment, still has its job answered: the
    /// views catch up with it. The test holds the lock of the hub once the request passed the door,
    /// so that the call waits for it, ends the request there, and lets the call go on: the job is
    /// handed over when nothing that the request awaits is left to wait for it.
    #[test]
    fn a_hook_whose_request_ends_as_its_job_is_handed_over_still_moves_the_views() {
        let home = TestHome::new("handed-over").expect("a home of the test");
        let started = started_reading(&home, Arc::new(ClaudeCode::observing()));
        let hub = Arc::clone(&started.hub);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        let input = session_start("handed-over");
        let (piece, pieces) = tokio::sync::mpsc::channel(1);
        let pace = Pace::default();
        let mut request = axum::extract::Request::builder()
            .method("POST")
            .uri("/hooks/claude-code")
            .header("Host", format!("127.0.0.1:{}", started.port))
            .header(
                "Authorization",
                format!("Bearer {}", started.token.as_str()),
            )
            .header("Content-Type", "application/json")
            .header("Content-Length", input.len())
            .body(Body::from_stream(Pieces(pieces)))
            .expect("a request of the test");
        request.extensions_mut().insert(ConnectInfo(pace.clone()));
        let asking = runtime.spawn({
            let (hub, proof) = (Arc::clone(&hub), started.proof.clone());
            async move { answer(&hub, &proof, &Notify::new(), request).await }
        });
        assert!(
            comes(|| phase(pace.now()) == Phase::Body),
            "the hook passes the door and waits for its body"
        );
        let held = hub.lock().unwrap_or_else(PoisonError::into_inner);
        piece
            .blocking_send(input.into_bytes())
            .expect("the body of the hook is sent");
        drop(piece);
        assert!(
            comes(|| phase(pace.now()) == Phase::Answer),
            "the hook reads its body and calls on the hub, which waits for the lock that the test holds"
        );
        asking.abort();
        let ended = runtime.block_on(asking);
        assert!(
            ended.is_err_and(|ended| ended.is_cancelled()),
            "the request ends while its call on the hub waits"
        );
        drop(held);
        let reached = || hub.lock().unwrap_or_else(PoisonError::into_inner).reached();
        assert!(
            comes(|| reached().is_some()),
            "the views are still behind the log {WAIT:?} after the job of a hook whose request ended as the job was handed over: the task that waits for the job and answers it is spawned with the hand over, not after it (the module doc, The serving)"
        );
        drop(runtime);
        closed(started.running).expect("the store of the test closes");
    }

    /// The input of the start of the session `session` of Claude Code, as its hook gives it.
    fn session_start(session: &str) -> String {
        format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"startup"}}"#
        )
    }

    /// The events of `kind` on a page of the log, as a client reads them.
    fn of_kind(page: &[u8], kind: &str) -> Vec<serde_json::Value> {
        let page: serde_json::Value =
            serde_json::from_slice(page).expect("the page of the log reads");
        page["items"]
            .as_array()
            .expect("the items of a page")
            .iter()
            .filter(|item| item["event"]["kind"] == kind)
            .map(|item| item["event"].clone())
            .collect()
    }

    /// A hook that the ingest refuses in a way that the same input always gives is answered `400`
    /// and not as a fault of the store, so the drain of the spool moves its file to `unread/` and
    /// takes the hooks behind it, which a `500` held behind it at every drain: here other runs of
    /// the project hold both names that its run would take.
    #[test]
    fn a_spooled_hook_that_the_ingest_always_refuses_moves_aside_and_the_hooks_behind_it_are_taken()
    {
        // The run that the session `crowded` opens, and the name that it takes, in a home whose
        // first start draws the ids that the home of the test draws.
        let scratch = TestHome::new("crowded-run").expect("a home of the test");
        let first = started(&scratch);
        let crowded = session_start("crowded");
        let (status, _) = asked(&first, "POST", "/hooks/claude-code", crowded.as_bytes());
        assert_eq!(
            status, 200,
            "the session opens its run where no name is held"
        );
        let (_, page) = asked(&first, "GET", "/v1/events?limit=1000", b"");
        stop(first).expect("the daemon stops");
        let opened = of_kind(&page, "run.started");
        let (Some(run), Some(name)) = (
            opened.first().and_then(|event| event["run"].as_str()),
            opened
                .first()
                .and_then(|event| event["data"]["name"].as_str()),
        ) else {
            panic!("the session opened one run: {opened:?}");
        };
        let own: String = run
            .chars()
            .filter(char::is_ascii_hexdigit)
            .take(8)
            .collect();
        // In the home of the test, another run holds both names that the run would take.
        let home = TestHome::new("crowded").expect("a home of the test");
        stop(started(&home)).expect("the daemon stops");
        let ids = ids::read_ids(home.folder())
            .expect("the ids of the home read")
            .expect("the first start keeps the ids of the home");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let mut store = SqliteStore::open(
            home.folder(),
            draw(&SimulatedClock::new(at), &SeededEntropy::new(9)).expect("a draw"),
            &Roots::of_this_process(),
            crate::cli::db::pause(),
        )
        .expect("the store of the home opens")
        .store;
        let other = RunId::new(at, [0x77; hive_core::id::RANDOM_BYTES]);
        for held in [name.to_owned(), format!("{name}-{own}")] {
            let held: RunName = held.parse().expect("the name of a run");
            assert_eq!(
                store
                    .claim(ids.unfiled, &held, other)
                    .expect("the store claims"),
                Claim::Held
            );
        }
        store.close().expect("the store closes");
        // The spool holds the hook of `crowded` first, and a hook of another session behind it.
        for (n, input) in [(1_u8, crowded.clone()), (2, session_start("roomy"))] {
            let kept = spool::keep(
                home.folder(),
                "claude-code",
                &stamp_of(n),
                input.as_bytes(),
                &spool::BOUND,
            );
            assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        }
        let started = started(&home);
        let (port, token) = (started.port, started.token.clone());
        let (stop, served) = serving(started);
        assert!(
            comes(|| spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty())),
            "the spool still holds hooks {WAIT:?} after the start: a hook that the ingest always refuses holds the hooks behind it where it is answered as a fault of the store"
        );
        let unread = home.folder().join(SPOOL).join("claude-code").join(UNREAD);
        assert_eq!(
            std::fs::read_dir(&unread).map(Iterator::count).ok(),
            Some(1),
            "the file of the refused hook lies in {UNREAD}/"
        );
        let log = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            of_kind(&log.body, "run.started").len(),
            1,
            "the hook behind the refused one opened its run, and the refused one none"
        );
        let (status, body) = raw(
            port,
            &format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{crowded}",
                token.as_str(),
                crowded.len()
            ),
        );
        assert_eq!(
            status,
            400,
            "the hook posted again is refused for what it gives: {}",
            String::from_utf8_lossy(&body)
        );
        stop_serving(stop, &served);
    }

    /// The stamp of the `n`th hook that a test keeps in the spool.
    fn stamp_of(n: u8) -> Stamp {
        Stamp {
            at: Timestamp::from_unix_millis(1_893_456_000_000 + i64::from(n) * 1000)
                .expect("a time"),
            seed: [n; SEED_BYTES],
        }
    }

    /// A take that fails as the `503` of a keeper that is busy ends that pass of the drain and no
    /// more: its file stays, a later tick drains the spool again and takes it, and a keeper that
    /// stays busy for two passes is said once.
    #[test]
    fn a_busy_keeper_ends_one_pass_of_the_drain_and_a_later_tick_takes_its_hook() {
        let home = TestHome::new("ticks").expect("a home of the test");
        let input = session_start("ticked");
        let kept = spool::keep(
            home.folder(),
            "claude-code",
            &stamp_of(1),
            input.as_bytes(),
            &spool::BOUND,
        );
        assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        // The keeper is busy for the first two takes, and takes the third.
        let (taking, takes) = mpsc::channel::<usize>();
        let (saying, said) = mpsc::channel::<String>();
        // No tick waits: a send ends once the thread of the drain waits for it, after its pass.
        let (tick, ticks) = mpsc::sync_channel::<()>(0);
        let stopping = Arc::new(AtomicBool::new(false));
        let draining = {
            let (folder, stopping) = (home.folder().to_path_buf(), Arc::clone(&stopping));
            thread::spawn(move || {
                let mut count = 0;
                passes(
                    &folder,
                    &ticks,
                    &stopping,
                    |_, _| {
                        count += 1;
                        let _ = taking.send(count);
                        if count < 3 {
                            Err(io::Error::other("the hub answered 503"))
                        } else {
                            Ok(())
                        }
                    },
                    |line| {
                        let _ = saying.send(line);
                    },
                );
            })
        };
        // A pass ends before the thread takes the next tick, and a pass that a busy keeper ended
        // leaves the file, so the second pass, which runs while the test looks, cannot take it.
        tick.send(())
            .expect("the drain waits for a tick after its first pass");
        assert_eq!(
            spool::waiting(home.folder()).map(|hooks| hooks.len()).ok(),
            Some(1),
            "the hook stays in the spool after the first pass, whose keeper was busy"
        );
        for pass in 2..=3 {
            tick.send(())
                .unwrap_or_else(|why| panic!("the drain ended at pass {pass}: {why}"));
        }
        stopping.store(true, Ordering::SeqCst);
        drop(tick);
        draining.join().expect("the drain ends at the stop");
        assert_eq!(
            takes.try_iter().collect::<Vec<_>>(),
            [1, 2, 3],
            "each pass took the hook once"
        );
        assert!(
            spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty()),
            "the third pass took the hook"
        );
        let said: Vec<String> = said.try_iter().collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[0].contains("drained in part") && said[0].contains("503"),
            "the first busy pass is said: {said:?}"
        );
        assert!(
            said[1].contains("took 1 hooks"),
            "the pass that took the hook is said: {said:?}"
        );
    }

    /// A hook that its shim keeps in the spool while the daemon serves, as one whose time ran out
    /// or that found the keeper busy, is taken at a tick of the drain within [`Bounds::spool`], and
    /// not at the next start.
    #[test]
    fn a_hook_spooled_while_the_daemon_serves_is_taken_at_a_tick_of_the_drain() {
        let home = TestHome::new("spooled-late").expect("a home of the test");
        let spooled = |n: u8, session: &str| {
            let kept = spool::keep(
                home.folder(),
                "claude-code",
                &stamp_of(n),
                session_start(session).as_bytes(),
                &spool::BOUND,
            );
            assert!(matches!(kept, Ok(spool::Kept::File(_))), "{kept:?}");
        };
        let empty = || spool::waiting(home.folder()).is_ok_and(|hooks| hooks.is_empty());
        // A hook spooled before the start shows when the first pass ran: a pass lists the spool
        // once, before it takes the first file.
        spooled(1, "early");
        let started = started(&home);
        let (stop, served) = serving_within(
            started,
            Bounds {
                spool: TICK,
                ..Bounds::DAEMON
            },
        );
        assert!(comes(empty), "the first pass did not drain the spool");
        spooled(2, "late");
        assert!(
            comes(empty),
            "the hook kept in the spool while the daemon serves is still there {WAIT:?} later"
        );
        let log = Client::find(home.folder())
            .and_then(|client| client.ask("GET", "/v1/events?limit=1000", b"", WAIT))
            .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
        assert_eq!(
            of_kind(&log.body, "run.started").len(),
            2,
            "each hook taken from the spool opened its run"
        );
        stop_serving(stop, &served);
    }

    /// A connection to the daemon of a test, its reads held to [`WAIT`], a socket timeout.
    fn connected(port: u16) -> TcpStream {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream
    }

    /// What the daemon wrote to a connection up to its close, read within [`WAIT`], a socket
    /// timeout. A reset ends it as a close does. An error is a connection that the daemon did not
    /// close within the wait.
    fn rest_of(mut stream: &TcpStream) -> io::Result<Vec<u8>> {
        let mut rest = Vec::new();
        match stream.read_to_end(&mut rest) {
            Ok(_) => Ok(rest),
            Err(why)
                if matches!(
                    why.kind(),
                    io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
                ) =>
            {
                Ok(rest)
            }
            Err(why) => Err(why),
        }
    }

    #[test]
    fn a_head_that_never_ends_holds_the_stop_no_longer_than_the_grace() {
        let home = TestHome::new("grace").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                grace: SHORT,
                ..Bounds::DAEMON
            },
        );
        let held = holding(port);
        taken(&home);
        let _ = stop.send(());
        let ended = served.recv_timeout(WAIT);
        assert!(
            matches!(ended, Ok(Ok(()))),
            "the serving still runs {WAIT:?} after the stop, held by a connection with no token whose head never ends, where the stop ends once its grace of {SHORT:?} has passed (the module doc, The stop): {ended:?}"
        );
        assert!(
            !home.folder().join(API_FILE).exists(),
            "api.json is removed at the stop"
        );
        let rest = rest_of(&held);
        assert!(
            matches!(&rest, Ok(rest) if rest.is_empty()),
            "the connection that held the stop is closed unanswered at the end of the grace: {rest:?}"
        );
    }

    #[test]
    fn a_head_without_a_token_is_refused_before_its_body_comes() {
        let home = TestHome::new("door").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        // Deadlines and a grace that the test does not reach: only the door ends a request here.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                body: NEVER,
                grace: NEVER,
                ..Bounds::DAEMON
            },
        );
        let head = |framing: &str| {
            format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n{framing}\r\n"
            )
        };
        let cases = [
            (
                "a length of the bound of a hook, sent one byte short",
                head(&format!("Content-Length: {HOOK_MOST}\r\n")),
                vec![b' '; HOOK_MOST - 1],
            ),
            (
                "a chunk size that is none",
                head("Transfer-Encoding: chunked\r\n"),
                b"zz\r\n".to_vec(),
            ),
        ];
        for (case, head, body) in cases {
            let mut stream = connected(port);
            stream
                .write_all(head.as_bytes())
                .unwrap_or_else(|why| panic!("{case}: the head is not written: {why}"));
            let answer = rest_of(&stream).unwrap_or_else(|why| {
                panic!(
                    "{case}: no answer within {WAIT:?} to a head without a token whose body is still to come: the daemon judges the door on the head, and reads no body of a request that the door refuses (the module doc, The serving): {why}"
                )
            });
            let answered = read_answer(&answer).unwrap_or_else(|| {
                panic!(
                    "{case}: the answer does not read: {}",
                    String::from_utf8_lossy(&answer)
                )
            });
            assert_eq!(
                answered.status,
                401,
                "{case}: the door refuses a request without a token: {}",
                String::from_utf8_lossy(&answered.body)
            );
            // The body comes after the answer, into a connection that the daemon closes in
            // stages: it drops what it reads of it, and the write may meet the close.
            let _ = stream.write_all(&body);
        }
        stop_serving(stop, &served);
    }

    /// A standard error that nobody reads, as a pipe that the program that started the daemon
    /// holds and never reads: its first write waits until the test lets it go, and no write after.
    struct Unread(mpsc::Receiver<()>);

    impl io::Write for Unread {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            // Ends once the test drops the sender, and at once from then on.
            let _ = self.0.recv();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A daemon whose standard error nobody reads once answered 602 hooks at a point that the
    /// adapter did not read and then no request at all, a refusal of the door included, since the
    /// hub waited on its standard error under its lock. Whatever the daemon says goes to the writer
    /// of diagnostics, whose thread alone waits on a full pipe (the module doc, The serving): here
    /// a point that no reading of the adapter reads, said once, and starts that name no folder,
    /// each said, twice as many as the queue holds.
    ///
    /// Each hook goes over a connection of its own whose connect waits as long as the system lets
    /// it, and not within the bound of the connect of a command (`CONNECT_MOST` of the client): on
    /// Linux under the load of every test of the crate at once, a connect on the loopback address
    /// once took longer than that bound, in two runs of fourteen, while the daemon answered every
    /// request that reached it. What the test holds is the answer, within [`WAIT`].
    #[test]
    fn a_daemon_whose_standard_error_nobody_reads_answers_every_hook_and_refuses_at_the_door() {
        let home = TestHome::new("unread").expect("a home of the test");
        let (diagnostics, queue) = Diagnostics::new();
        let (let_go, held) = mpsc::channel::<()>();
        queue
            .write_to(Unread(held))
            .expect("the thread of the writer starts");
        let started = started_saying(&home, diagnostics);
        let port = started.port;
        let (stop, served) = serving(started);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let hook = |case: &str, input: &str| {
            let answer = raw_answer(
                port,
                &format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{input}",
                    file.token.as_str(),
                    input.len()
                ),
            );
            let answered = read_answer(&answer).unwrap_or_else(|| {
                panic!(
                    "{case}: no answer within {WAIT:?} while nobody reads the standard error of the daemon: no request waits on it (the module doc, The serving): {}",
                    String::from_utf8_lossy(&answer)
                )
            });
            assert_eq!(
                answered.status,
                200,
                "{case}: {}",
                String::from_utf8_lossy(&answered.body)
            );
        };
        let unread =
            r#"{"session_id":"s-1","cwd":"/work/shop","hook_event_name":"MessageDisplay"}"#;
        for n in 1..=1000 {
            hook(&format!("the hook {n} at the point MessageDisplay"), unread);
        }
        for n in 1..=2 * QUEUE + 100 {
            hook(
                &format!("the start {n} that names no folder"),
                &format!(
                    r#"{{"session_id":"s-{n}","hook_event_name":"SessionStart","source":"startup"}}"#
                ),
            );
        }
        let (status, _) = raw(
            port,
            &format!(
                "GET /v1/runs HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
            ),
        );
        assert_eq!(status, 401, "the door refuses a request without a token");
        // The stop does not wait for the thread of the writer, which still waits on its write.
        stop_serving(stop, &served);
        drop(let_go);
    }

    /// A home on a drive of Windows that WSL mounts, which keeps no modes: every file there reads
    /// as one that others may change, so the clients refused the daemon's own `api.json`, while the
    /// daemon served, and every hook was lost without a word. The test lets others write the file
    /// between its write and its read back, as such a file system shows it, and the reader of the
    /// clients judges it (the module doc, The start).
    #[test]
    fn a_start_whose_api_json_its_clients_refuse_ends_with_why_and_leaves_no_file() {
        let home = TestHome::new("refused").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
        let mut written = None;
        let started = start_read_by(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
            |folder: &Path| {
                let file = folder.join(API_FILE);
                written = Some(std::fs::read(&file)?);
                let_others_write(&file);
                read_api_file(folder)
            },
        );
        let Err(error) = started else {
            panic!(
                "the daemon started behind an api.json that its clients refuse, where no client finds it (the module doc, The start)"
            );
        };
        let text = error.to_string();
        let folder = home.folder().display().to_string();
        assert!(
            text.starts_with(&format!(
                "the api.json that it wrote into {folder} is not this user's own: others may change it. "
            )),
            "the error names the home and why: {text}"
        );
        assert!(
            !home.folder().join(API_FILE).exists(),
            "the daemon leaves no api.json behind: {text}"
        );
        let written: ApiFile =
            serde_json::from_slice(&written.expect("the reader was called")).expect("a file");
        assert!(
            TcpStream::connect_timeout(
                &SocketAddr::from((Ipv4Addr::LOCALHOST, written.port)),
                WAIT
            )
            .is_err(),
            "nothing listens at the port of the file"
        );
    }

    #[test]
    fn a_start_in_a_home_that_others_may_write_says_so_once() {
        let home = TestHome::new("open").expect("a home of the test");
        let (diagnostics, queue) = Diagnostics::new();
        let started = started_saying(&home, diagnostics);
        stop(started).expect("the daemon stops");
        // Every start says which port it took and why (`kept.rs`), and nothing else of its home.
        let said = queue.taken();
        assert_eq!(
            said.lines()
                .filter(|line| !line.starts_with("hive daemon: listens on "))
                .collect::<Vec<_>>(),
            Vec::<&str>::new(),
            "a home of its user alone is said nothing of: {said}"
        );
        // The folder keeps the rights of its owner, and others may write into it.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(home.folder(), std::fs::Permissions::from_mode(0o777))
                .expect("others may write into the home");
        }
        #[cfg(windows)]
        let_others_write(home.folder());
        let (diagnostics, queue) = Diagnostics::new();
        let started = started_saying(&home, diagnostics);
        stop(started).expect("the daemon stops");
        let said = queue.taken();
        let lines: Vec<&str> = said
            .lines()
            .filter(|line| !line.starts_with("hive daemon: listens on "))
            .collect();
        assert_eq!(
            lines,
            [rights_line(home.folder())
                .expect("a line is said of a home that others may write")
                .as_str()],
            "the start says once that others may write into its home"
        );
    }

    /// The pieces in which the test of the close in stages sends a body after the answer: all but
    /// one of them make up [`DRAIN_MOST`] bytes.
    const PIECES: usize = 8;

    #[test]
    fn an_answer_before_the_body_is_followed_by_a_close_in_stages() {
        let home = TestHome::new("stages").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        // Bounds that the test does not reach: the close in stages ends when the client closes.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                body: NEVER,
                drain: NEVER,
                grace: NEVER,
                idle: NEVER,
                write: NEVER,
                spool: NEVER,
            },
        );
        let mut stream = connected(port);
        stream
            .write_all(
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {HOOK_MOST}\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the head is not written: {why}"));
        let answer =
            rest_of(&stream).unwrap_or_else(|why| panic!("no answer within {WAIT:?}: {why}"));
        let answered = read_answer(&answer).unwrap_or_else(|| {
            panic!(
                "the answer does not read: {}",
                String::from_utf8_lossy(&answer)
            )
        });
        assert_eq!(
            answered.status, 401,
            "the door refuses a request without a token"
        );
        // The client goes on with its body after the end of the answer. A connection that the
        // daemon closed outright answers the first piece with a reset, which fails the next.
        let (_open, pause) = mpsc::channel::<()>();
        let piece = vec![b' '; DRAIN_MOST / PIECES];
        for sent in 1..PIECES {
            let _ = pause.recv_timeout(TICK);
            stream.write_all(&piece).unwrap_or_else(|why| {
                panic!(
                    "the piece {sent} of a body after an answer that came before it meets a closed connection: the daemon closes such a connection in stages, and reads on and drops up to DRAIN_MOST bytes until its client closes, so that an answer given before the end of its request arrives rather than a reset (the module doc, The serving): {why}"
                )
            });
        }
        drop(stream);
        stop_serving(stop, &served);
    }

    #[test]
    fn a_head_that_does_not_end_within_its_deadline_is_closed_unanswered() {
        let home = TestHome::new("head").expect("a home of the test");
        let started = started(&home);
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: SHORT,
                ..Bounds::DAEMON
            },
        );
        let held = holding(port);
        let rest = rest_of(&held);
        assert!(
            matches!(&rest, Ok(rest) if rest.is_empty()),
            "a head that never ends is held past its deadline of {SHORT:?}, or answered: the daemon closes its connection unanswered at the deadline of the head (the module doc, The serving): {rest:?}"
        );
        stop_serving(stop, &served);
    }

    #[test]
    fn a_body_that_does_not_come_within_its_deadline_is_closed_unanswered() {
        let home = TestHome::new("body").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving_within(
            started,
            Bounds {
                body: SHORT,
                ..Bounds::DAEMON
            },
        );
        let mut stream = connected(port);
        stream
            .write_all(
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n{}",
                    file.token.as_str(),
                    " ".repeat(99)
                )
                .as_bytes(),
            )
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let rest = rest_of(&stream);
        assert!(
            matches!(&rest, Ok(rest) if rest.is_empty()),
            "a body one byte short of its length is held past its deadline of {SHORT:?}, or answered: the daemon closes its connection unanswered at the deadline of the body (the module doc, The serving): {rest:?}"
        );
        stop_serving(stop, &served);
    }

    /// Whether the head of `answer` says `Connection: close`.
    fn says_close(answer: &[u8]) -> bool {
        String::from_utf8_lossy(answer)
            .split("\r\n\r\n")
            .next()
            .unwrap_or_default()
            .split("\r\n")
            .filter_map(|line| line.split_once(':'))
            .any(|(name, value)| {
                name.eq_ignore_ascii_case("connection")
                    && value.trim().eq_ignore_ascii_case("close")
            })
    }

    #[test]
    fn a_connection_is_closed_after_a_refusal_at_the_door() {
        let home = TestHome::new("refused").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        // Deadlines, a drain and a grace that the test does not reach: only the close that follows
        // an answer ends a connection here.
        let (stop, served) = serving_within(
            started,
            Bounds {
                head: NEVER,
                body: NEVER,
                drain: NEVER,
                grace: NEVER,
                idle: NEVER,
                write: NEVER,
                spool: NEVER,
            },
        );
        let host = format!("Host: 127.0.0.1:{port}\r\n");
        let token = format!("Authorization: Bearer {}\r\n", file.token.as_str());
        let input = r#"{"hook_event_name":"SessionStart","session_id":"one"}"#;
        // Each request asks to keep its connection, as HTTP/1.1 does where it says nothing.
        for (case, request, status) in [
            (
                "a request without a token",
                format!("GET /v1/installation HTTP/1.1\r\n{host}\r\n"),
                401,
            ),
            (
                "a hook without a token, its body sent whole",
                format!(
                    "POST /hooks/claude-code HTTP/1.1\r\n{host}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{input}",
                    input.len()
                ),
                401,
            ),
            (
                "a token that the daemon does not know",
                format!(
                    "GET /v1/installation HTTP/1.1\r\n{host}Authorization: Bearer {}\r\n\r\n",
                    Token::from_bytes([9; 32]).as_str()
                ),
                401,
            ),
            (
                "a Host that is not the daemon's own",
                format!("GET /v1/installation HTTP/1.1\r\nHost: 127.0.0.1:1\r\n{token}\r\n"),
                403,
            ),
            (
                "a page of another origin",
                format!(
                    "GET /v1/installation HTTP/1.1\r\n{host}Origin: http://127.0.0.1:1\r\n{token}\r\n"
                ),
                403,
            ),
            (
                "a method that the API does not take",
                format!("DELETE /v1/installation HTTP/1.1\r\n{host}{token}\r\n"),
                405,
            ),
            (
                "the route that takes a code, and so no credential",
                format!(
                    "POST /v1/open HTTP/1.1\r\n{host}Content-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
                ),
                400,
            ),
        ] {
            let mut stream = connected(port);
            stream
                .write_all(request.as_bytes())
                .unwrap_or_else(|why| panic!("{case}: the request is not written: {why}"));
            let answer = rest_of(&stream).unwrap_or_else(|why| {
                panic!(
                    "{case}: the connection is still open {WAIT:?} after the request: the daemon closes a connection after a refusal of its door, so that a client without a credential keeps none (the module doc, The serving): {why}"
                )
            });
            let answered = read_answer(&answer).unwrap_or_else(|| {
                panic!(
                    "{case}: the answer does not read whole before the end of the connection: {}",
                    String::from_utf8_lossy(&answer)
                )
            });
            assert_eq!(
                answered.status,
                status,
                "{case}: {}",
                String::from_utf8_lossy(&answered.body)
            );
            assert!(
                says_close(&answer),
                "{case}: the answer says that the connection closes: {}",
                String::from_utf8_lossy(&answer)
            );
        }
        stop_serving(stop, &served);
    }

    /// The one answer that comes next on a kept connection: its head up to its end, and as many
    /// bytes of body as its length says, each read within [`WAIT`], a socket timeout.
    fn next_answer(mut stream: &TcpStream) -> Vec<u8> {
        let mut answer = Vec::new();
        let mut byte = [0_u8; 1];
        while !answer.ends_with(b"\r\n\r\n") {
            stream
                .read_exact(&mut byte)
                .unwrap_or_else(|why| panic!("the head of the answer does not come: {why}"));
            answer.push(byte[0]);
        }
        let length = String::from_utf8_lossy(&answer)
            .split("\r\n")
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .and_then(|(_, value)| value.trim().parse::<usize>().ok())
            .unwrap_or_else(|| {
                panic!(
                    "the answer has no length: {}",
                    String::from_utf8_lossy(&answer)
                )
            });
        let mut body = vec![0; length];
        stream
            .read_exact(&mut body)
            .unwrap_or_else(|why| panic!("the body of the answer does not come: {why}"));
        answer.extend_from_slice(&body);
        answer
    }

    #[test]
    fn a_client_that_passed_the_door_keeps_its_connection() {
        let home = TestHome::new("kept").expect("a home of the test");
        let started = started(&home);
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
        let port = started.port;
        let (stop, served) = serving(started);
        let ask = |last: &str| {
            format!(
                "GET /v1/installation HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\n{last}\r\n",
                file.token.as_str()
            )
        };
        let mut stream = connected(port);
        stream
            .write_all(ask("").as_bytes())
            .unwrap_or_else(|why| panic!("the first request is not written: {why}"));
        let first = next_answer(&stream);
        assert_eq!(
            read_answer(&first).map(|answered| answered.status),
            Some(200),
            "the first request is answered: {}",
            String::from_utf8_lossy(&first)
        );
        assert!(
            !says_close(&first),
            "an answer to a client that passed the door keeps its connection: {}",
            String::from_utf8_lossy(&first)
        );
        stream
            .write_all(ask("Connection: close\r\n").as_bytes())
            .unwrap_or_else(|why| panic!("the second request is not written: {why}"));
        let second = rest_of(&stream).unwrap_or_else(|why| {
            panic!("the connection is not closed after its last answer: {why}")
        });
        assert_eq!(
            read_answer(&second).map(|answered| answered.status),
            Some(200),
            "a client that passed the door asks again on the connection that it kept: {}",
            String::from_utf8_lossy(&second)
        );
        stop_serving(stop, &served);
    }
    /// A file of the web UI goes out over the socket as it lies in the binary, with its type and
    /// the headers of a page, to a request without a credential.
    #[test]
    fn a_file_of_the_web_ui_is_sent_with_its_headers_over_the_socket() {
        static ASSETS: &[ui::Asset] = &[
            ui::Asset {
                path: "assets/index-1a2b3c.js",
                bytes: b"export const one = 1;\n",
                content_type: "text/javascript; charset=utf-8",
            },
            ui::Asset {
                path: "index.html",
                bytes: b"<!doctype html><title>Hive</title>\n",
                content_type: "text/html; charset=utf-8",
            },
        ];
        let home = TestHome::new("ui-socket").expect("a home of the test");
        let started = started(&home);
        started
            .hub
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .serving(ASSETS);
        let port = started.port;
        let (stop, served) = serving(started);
        for asset in ASSETS {
            let path = if asset.path == "index.html" {
                "/ui/runs".to_owned()
            } else {
                format!("/{}", asset.path)
            };
            let answer = raw_answer(
                port,
                &format!(
                    "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
                ),
            );
            let text = String::from_utf8_lossy(&answer).into_owned();
            let answered =
                read_answer(&answer).unwrap_or_else(|| panic!("the answer reads: {text}"));
            assert_eq!(answered.status, 200, "{text}");
            assert_eq!(
                answered.body, asset.bytes,
                "{path} sends the bytes of its file"
            );
            let head = text
                .split("\r\n\r\n")
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            for (name, value) in ui::headers_of(asset) {
                let line = format!(
                    "\r\n{}: {}",
                    name.to_ascii_lowercase(),
                    value.to_ascii_lowercase()
                );
                assert!(
                    head.contains(&line),
                    "{path} carries {name}: {value}: {text}"
                );
            }
        }
        stop_serving(stop, &served);
    }

    /// A connection that the listener takes sends without delay (`TCP_NODELAY`), so that a frame
    /// of the live stream does not wait on the acknowledgement of the one before it (the module
    /// doc, The serving).
    #[test]
    fn a_connection_that_the_listener_takes_sends_without_delay() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime of the test");
        runtime.block_on(async {
            let mut listening = Listening {
                listener: tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                    .await
                    .expect("a port that the system gives"),
                bounds: Bounds::DAEMON,
                connections: Arc::default(),
            };
            let address = listening
                .local_addr()
                .expect("the address of the listener");
            let ((taken, _), client) = tokio::join!(
                listening.accept(),
                tokio::net::TcpStream::connect(address)
            );
            let client = client.expect("a connection of the test");
            assert!(
                taken
                    .stream
                    .nodelay()
                    .expect("the option of the connection"),
                "a connection that the listener took sends with a delay, behind what its client has not acknowledged"
            );
            drop(client);
        });
    }
}
