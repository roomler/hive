//! The socket of the daemon: the start, the serving and the clean stop.
//!
//! # The start
//!
//! The daemon makes its home, binds `127.0.0.1` on a port that the system picks, draws its token
//! and its proof key, makes the node, the person and the project for unfiled work of the home, and
//! writes `api.json` only then: a client that finds the file finds a daemon that listens.
//!
//! The daemon then reads the file back as its clients read it (the module doc of `home.rs`, The
//! readers). A file system that keeps no owner and no rights of its files, as a drive of Windows
//! that WSL mounts, a volume of FAT or exFAT, or some shares of a network, shows every file as one
//! that others may change, and the clients refuse such a file: a daemon behind it would take no
//! hook, and nothing would say so. So where the read fails, the daemon removes the file and ends
//! with an error that names the home and why, before it serves.
//!
//! # The serving
//!
//! The daemon serves HTTP/1.1 with `axum` on the runtime of `tokio`. One handler takes every
//! request, since the door of the API finds the route ([`Hub::handle`]).
//!
//! The door comes before the body (the module doc of `door.rs`, The request as a whole). The
//! handler passes the head of a request through the door of the hub first ([`Hub::door`]), and
//! answers a request that the door refuses with its refusal at once, its body unread. Of a request
//! that passed, it reads the body up to the bound of a hook ([`HOOK_MOST`]), hands the request to
//! the hub under its one lock, and writes the hub's answer. A longer body, as its declared length
//! says or as it comes, is not read whole: the hub is handed a body one byte over the bound, so
//! that a hook is refused after the door as too large, and a route of this build reads no body.
//! Every answer to a request with a nonce carries the proof of it under the proof key of
//! `api.json` (`hive_api::contract::proof`), whatever the hub answered.
//!
//! No request waits on the standard error of the daemon, which the program that started it may
//! hold in a pipe that nobody reads. What the daemon says while it serves, the hub's lines and a
//! panic of a thread alike, goes to the writer of diagnostics (`diagnostics.rs`), whose own thread
//! alone writes to the standard error.
//!
//! Only a client that passed the door with a credential keeps its connection for another request.
//! A refusal of the door, and the answer to a request that passed it without a credential (the
//! route that takes a code, `POST /v1/open`), say `Connection: close`, and the daemon closes the
//! connection after them, so that a program without the token holds no connection of the daemon
//! beyond its one answer. A kept connection idles without a deadline, and nothing bounds how many
//! a client that passed the door keeps.
//!
//! Each connection is read under the deadline of what it waits for, by numbers of the daemon's
//! own ([`Bounds`]): a head within [`Bounds::head`] of the start of the connection, or of the first
//! byte that came after the last answer, and a body within [`Bounds::body`] of the moment its head
//! passed the door. No deadline runs while an answer is under way, nor while a kept connection
//! waits for its next request. A connection whose deadline passed is closed unanswered, which a
//! client takes as a request that was not served. A connection that the daemon closes after an
//! answer is closed in stages (RFC 9112, 9.6), so that an answer given before the end of its
//! request arrives rather than a reset: the daemon stops writing, then reads on and drops what
//! comes until the client closes, [`DRAIN_MOST`] bytes came, or [`Bounds::drain`] passed. Each
//! deadline is a timer of real time from `sources.rs` ([`Deadline`]).
//!
//! # The stop
//!
//! The daemon stops when it is interrupted (Ctrl-C), when the system ends it in one of the usual
//! ways, and, started with `--until-stdin-ends`, when its standard input ends. The usual ways are
//! the signals `TERM` and `HUP` on the systems that have signals, `HUP` being what a closed
//! terminal sends, and on Windows Ctrl-Break, the close of the daemon's console, the logoff of its
//! user and the shutdown of the system. Windows ends the process a few seconds after the last
//! three whatever it does, and tokio holds the system's call until then.
//!
//! The first act of every stop is the removal of `api.json`, so that a client that looks for the
//! daemon from then on finds none, however the rest of the stop goes. The daemon then takes no
//! new connection, answers the requests under way, and ends with the code 0 once they are
//! answered or once its grace has passed ([`Bounds::grace`]), whichever comes first: a connection
//! that is still under way then is closed unanswered. A read of the standard input blocks and
//! cannot be cancelled, so a thread of its own watches it, and the stop does not wait for that
//! thread. A daemon that the system ends at once, as a crash, `kill -9` or a loss of power does,
//! leaves the file, and a client that finds its port closed finds no daemon.

use std::future::Future;
use std::io::{self, IoSlice, Read as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::extract::connect_info::Connected;
use axum::http::StatusCode;
use axum::http::header::{CONNECTION, CONTENT_LENGTH};
use axum::response::Response;
use axum::serve::{IncomingStream, Listener};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Asked, Door, Reached, Token, admit};
use hive_api::contract::proof::{ProofKey, proof_header};
use hive_api::server::{self, Answer, InstallationFacts};
use hive_claude::adapter::ClaudeCode;
use hive_core::actor::Actor;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::id::{NodeId, PersonId, ProjectId};
use hive_store::contract::{MemoryStore, StoreId};
use hive_store::ingest::{Home, Ingest};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::oneshot;

use super::diagnostics::Diagnostics;
use super::home::{NotOwn, read_api_file, remove_api_file, write_api_file};
use super::hub::{HOOK_MOST, Hub, Parts, Request};
use super::sources::{Deadline, proof_bytes, token_bytes};

/// How long the daemon waits on a client, by numbers of its own (the module doc, The serving and
/// The stop). The contract binds no server to them.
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
}

impl Bounds {
    /// The bounds of the daemon: a head comes at once from a client of the loopback, and a body of
    /// [`HOOK_MOST`] bytes within a fraction of a second.
    pub const DAEMON: Self = Self {
        head: Duration::from_secs(10),
        body: Duration::from_secs(30),
        drain: Duration::from_secs(2),
        grace: Duration::from_secs(3),
    };
}

/// The most bytes that a close in stages reads on and drops. What a client sends beyond them is
/// left unread, and the client may see a reset.
pub const DRAIN_MOST: usize = 64 * 1024;

/// How the daemon is started.
#[derive(Clone, Debug)]
pub struct Config {
    /// The home.
    pub home: PathBuf,
    /// Whether the daemon stops when its standard input ends.
    pub until_stdin_ends: bool,
}

/// A daemon that listens: its socket, its hub, and what `api.json` says of it.
pub struct Started {
    /// The listener, bound to the loopback address.
    pub listener: TcpListener,
    /// The hub, behind the one lock of the daemon.
    pub hub: Arc<Mutex<Hub<MemoryStore>>>,
    /// The home.
    pub home: PathBuf,
    /// The port that the system picked.
    pub port: u16,
    /// The proof key of `api.json`, with which the daemon proves its answers.
    pub proof: ProofKey,
}

/// The whole of `hive daemon`: starts in the home of the config, serves until the stop that the
/// config names (the module doc, The stop), and stops. What it says while it serves goes to the
/// standard error through the writer of diagnostics (the module doc, The serving).
pub fn run(config: &Config, clock: Arc<dyn Clock>, entropy: Arc<dyn Entropy>) -> io::Result<()> {
    let until_stdin_ends = config.until_stdin_ends;
    let (diagnostics, queue) = Diagnostics::new();
    queue.write_to(io::stderr())?;
    diagnostics.say_panics();
    let started = start(config, clock, entropy, diagnostics)?;
    serve(started, stopped(until_stdin_ends))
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

/// Starts a daemon as [`start`] does, with `read` as the reader that reads `api.json` back: a test
/// gives one that finds the file as a file system without rights shows it.
fn start_read_by(
    config: &Config,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    diagnostics: Diagnostics,
    read: impl FnOnce(&Path) -> io::Result<ApiFile>,
) -> io::Result<Started> {
    let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
    let port = listener.local_addr()?.port();
    let made = || draw(clock.as_ref(), entropy.as_ref()).map_err(io::Error::other);
    let node = made()?.id(NodeId::new);
    let person = made()?.id(PersonId::new);
    let unfiled = made()?.id(ProjectId::new);
    let store = MemoryStore::new(StoreId::new(made()?));
    let token = Token::from_bytes(token_bytes().map_err(io::Error::other)?);
    let proof = ProofKey::from_bytes(proof_bytes().map_err(io::Error::other)?);
    let installation = InstallationFacts {
        node,
        person,
        zone: "UTC".to_owned(),
    };
    let hub = Hub::new(Parts {
        store,
        ingest: Ingest::new(Home {
            node,
            person,
            unfiled,
        }),
        adapters: vec![Arc::new(ClaudeCode::observing())],
        door: Door::new(port, token.clone(), Actor::Person { person }, Vec::new()),
        installation,
        clock,
        entropy,
        diagnostics,
    });
    write_api_file(
        &config.home,
        &ApiFile {
            api: MAJOR,
            port,
            token,
            proof: proof.clone(),
        },
    )?;
    // A file that the clients refuse names no daemon to them (the module doc, The start). The
    // listener closes as the start ends.
    if let Err(why) = read(&config.home) {
        let removed = remove_api_file(&config.home);
        return Err(not_taken(&config.home, &why, removed));
    }
    Ok(Started {
        listener,
        hub: Arc::new(Mutex::new(hub)),
        home: config.home.clone(),
        port,
        proof,
    })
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

/// Serves a started daemon within `bounds` until `stopped` ends, and then stops it (the module doc,
/// The stop): `api.json` is removed first, and what is under way is answered within the grace. The
/// file is removed again at the end, whether the serving ended well or not, and an error of that
/// removal is the error of the stop.
pub fn serve_within(
    started: Started,
    stopped: impl Future<Output = ()> + Send + 'static,
    bounds: Bounds,
) -> io::Result<()> {
    let Started {
        listener,
        hub,
        home,
        port: _,
        proof,
    } = started;
    let first = home.clone();
    let stopped = async move {
        stopped.await;
        let _ = remove_api_file(&first);
    };
    let served = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .and_then(|runtime| {
            let served = runtime.block_on(transport(listener, hub, proof, stopped, bounds));
            // A connection still under way after the grace is dropped, not waited for.
            runtime.shutdown_background();
            served
        });
    served.and(remove_api_file(&home))
}

/// Ends a daemon that stopped serving: removes `api.json`.
pub fn stop(started: &Started) -> io::Result<()> {
    remove_api_file(&started.home)
}

/// The serving: every request to the one handler, until `stopped` ends and what is under way is
/// answered, or the grace of `bounds` has passed since.
async fn transport(
    listener: TcpListener,
    hub: Arc<Mutex<Hub<MemoryStore>>>,
    proof: ProofKey,
    stopped: impl Future<Output = ()> + Send + 'static,
    bounds: Bounds,
) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let listener = Listening {
        listener: tokio::net::TcpListener::from_std(listener)?,
        bounds,
    };
    let proof = Arc::new(proof);
    let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let hub = Arc::clone(&hub);
        let proof = Arc::clone(&proof);
        async move { answer(&hub, &proof, request).await }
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

/// The answer to one request, with the proof of its nonce: the refusal of the door, or the answer
/// of the hub to the request with its body (the module doc, The serving).
async fn answer(
    hub: &Mutex<Hub<MemoryStore>>,
    proof: &ProofKey,
    request: axum::extract::Request,
) -> Response {
    let pace = request
        .extensions()
        .get::<ConnectInfo<Pace>>()
        .map_or_else(Pace::default, |ConnectInfo(pace)| pace.clone());
    let (head, body) = request.into_parts();
    let headers: Vec<(&str, &str)> = head
        .headers
        .iter()
        .filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?)))
        .collect();
    let proven = proof_header(proof, &headers);
    let asked = Asked {
        method: head.method.as_str(),
        path: head.uri.path(),
        headers: &headers,
    };
    let admitted = admit(
        hub.lock().unwrap_or_else(PoisonError::into_inner).door(),
        &asked,
    );
    let passed = match admitted {
        Ok(passed) => passed,
        Err(code) => {
            pace.begin(Phase::Answer);
            return response(server::refuse(code), proven, true);
        }
    };
    // The route that takes a code passed the door with no credential, and keeps its connection no
    // more than a refusal does (the module doc, The serving).
    let closes = matches!(passed.reach(), Reached::Code { .. });
    pace.begin(Phase::Body);
    let declared = head
        .headers
        .get(CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.parse::<u64>().ok());
    let over = || vec![0; HOOK_MOST + 1];
    let body = if declared.is_some_and(|length| length > HOOK_MOST as u64) {
        over()
    } else {
        axum::body::to_bytes(body, HOOK_MOST)
            .await
            .map_or_else(|_| over(), |read| read.to_vec())
    };
    pace.begin(Phase::Answer);
    let answer = hub
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .handle(&Request {
            method: head.method.as_str(),
            path: head.uri.path(),
            query: head.uri.query().unwrap_or(""),
            headers: &headers,
            body: &body,
        });
    response(answer, proven, closes)
}

/// The listener of the daemon: every connection that it takes is paced ([`Paced`]).
struct Listening {
    listener: tokio::net::TcpListener,
    bounds: Bounds,
}

impl Listener for Listening {
    type Io = Paced;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Paced, SocketAddr) {
        let (stream, address) =
            <tokio::net::TcpListener as Listener>::accept(&mut self.listener).await;
        (Paced::new(stream, self.bounds), address)
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.listener.local_addr()
    }
}

/// What a connection waits for, and so which deadline runs (the module doc, The serving).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Phase {
    /// The head of a request, within [`Bounds::head`].
    Head,
    /// The body of a request whose head passed the door, within [`Bounds::body`].
    Body,
    /// The answer, under no deadline, up to the first byte of the next request.
    Answer,
}

/// The phase of one connection, which the handler of its requests begins and its reader follows:
/// the count of the phases begun on it, times four, and the phase. A deadline runs anew from each
/// beginning, of the phase that was among them.
#[derive(Clone, Default, Debug)]
struct Pace(Arc<AtomicU64>);

impl Pace {
    /// Begins `phase`.
    fn begin(&self, phase: Phase) {
        let code = match phase {
            Phase::Head => 0,
            Phase::Body => 1,
            Phase::Answer => 2,
        };
        self.0.update(Ordering::SeqCst, Ordering::SeqCst, |was| {
            ((was >> 2).wrapping_add(1) << 2) | code
        });
    }

    /// The phase begun last, with the count of phases begun.
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The phase of a value of [`Pace::now`].
fn phase(now: u64) -> Phase {
    match now & 3 {
        0 => Phase::Head,
        1 => Phase::Body,
        _ => Phase::Answer,
    }
}

impl Connected<IncomingStream<'_, Listening>> for Pace {
    fn connect_info(stream: IncomingStream<'_, Listening>) -> Self {
        stream.io().pace.clone()
    }
}

/// One connection of the daemon: read under the deadline of its phase, and closed in stages (the
/// module doc, The serving).
struct Paced {
    stream: tokio::net::TcpStream,
    pace: Pace,
    bounds: Bounds,
    /// The value of [`Pace::now`] for which `deadline` was set.
    set_for: u64,
    /// The deadline of a head or of a body, and none while an answer is under way.
    deadline: Option<Deadline>,
    /// Whether a deadline passed. The connection is then neither read nor written, and its drop
    /// closes it unanswered.
    passed: bool,
    /// The close in stages, once it began: the bytes that it dropped, and its deadline.
    closing: Option<(usize, Deadline)>,
}

impl Paced {
    /// A connection that the listener took: its first head begins at once.
    fn new(stream: tokio::net::TcpStream, bounds: Bounds) -> Self {
        let pace = Pace::default();
        Self {
            stream,
            set_for: pace.now(),
            pace,
            bounds,
            deadline: Some(Deadline::after(bounds.head)),
            passed: false,
            closing: None,
        }
    }

    /// Whether the deadline of the phase has passed. A phase that began since the last look sets
    /// its deadline first. Until the deadline passes, the waker of `cx` is woken when it does.
    fn overdue(&mut self, cx: &mut Context<'_>) -> bool {
        let now = self.pace.now();
        if now != self.set_for {
            self.set_for = now;
            self.deadline = match phase(now) {
                Phase::Head => Some(Deadline::after(self.bounds.head)),
                Phase::Body => Some(Deadline::after(self.bounds.body)),
                Phase::Answer => None,
            };
        }
        if let Some(deadline) = &mut self.deadline {
            self.passed |= deadline.passed(cx);
        }
        self.passed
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
        if paced.overdue(cx) {
            return Poll::Ready(Err(overdue()));
        }
        let before = buf.filled().len();
        let read = Pin::new(&mut paced.stream).poll_read(cx, buf);
        if buf.filled().len() > before && phase(paced.pace.now()) == Phase::Answer {
            // The first byte after an answer begins the head of the next request.
            paced.pace.begin(Phase::Head);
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
        if paced.passed {
            return Poll::Ready(Err(overdue()));
        }
        Pin::new(&mut paced.stream).poll_write(cx, buf)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let paced = self.get_mut();
        if paced.passed {
            return Poll::Ready(Err(overdue()));
        }
        Pin::new(&mut paced.stream).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().stream).poll_flush(cx)
    }

    /// Closes the connection in stages, or at once where a deadline passed.
    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let paced = self.get_mut();
        if paced.passed {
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

/// Ends when the daemon is to stop (the module doc, The stop). A way that cannot be listened for
/// stops nothing, and the others still do.
async fn stopped(until_stdin_ends: bool) {
    let input = async move {
        if until_stdin_ends {
            input_ended().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    tokio::select! {
        Ok(()) = tokio::signal::ctrl_c() => {}
        () = ended_by_the_system() => {}
        () = input => {}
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
/// shutdown of the system. Without a listener of these the system ends the process at once, and
/// `api.json` stays behind.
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
    use std::io::Write as _;
    use std::net::TcpStream;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use hive_api::contract::door::API_FILE;
    use hive_api::contract::proof::{NONCE, Nonce, PROOF};
    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home as TestHome;

    use super::*;
    use crate::cli::client::{Client, read_answer};
    use crate::daemon::diagnostics::QUEUE;
    use crate::daemon::home::testing::let_others_write;

    /// The wait of each step of a request of a test, a socket timeout: far past what a step takes.
    const WAIT: Duration = Duration::from_secs(30);

    /// A daemon started in a home of a test, on a simulated clock and seeded randomness. What it
    /// says is dropped and counted, as no thread writes it.
    fn started(home: &TestHome) -> Started {
        started_saying(home, Diagnostics::new().0)
    }

    /// A daemon started as [`started`] starts one, which says what it says to `diagnostics`.
    fn started_saying(home: &TestHome, diagnostics: Diagnostics) -> Started {
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        start(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            diagnostics,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"))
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

    /// The reviewer's repro of a daemon whose standard error nobody reads: the daemon answered 602
    /// hooks at the point `Stop` and then no request at all, a refusal of the door included, since
    /// the hub waited on its standard error under its lock. Whatever the daemon says goes to the
    /// writer of diagnostics, whose thread alone waits on a full pipe (the module doc, The
    /// serving): here a point not read, said once, and starts that name no folder, each said,
    /// twice as many as the queue holds.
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
        let client = Client::find(home.folder()).expect("api.json is written at the start");
        let hook = |case: &str, input: &str| {
            let answered = client
                .ask("POST", "/hooks/claude-code", input.as_bytes(), WAIT)
                .unwrap_or_else(|why| {
                    panic!(
                        "{case}: no answer within {WAIT:?} while nobody reads the standard error of the daemon: no request waits on it (the module doc, The serving): {why}"
                    )
                });
            assert_eq!(
                answered.status,
                200,
                "{case}: {}",
                String::from_utf8_lossy(&answered.body)
            );
        };
        let at_stop = r#"{"session_id":"s-1","cwd":"/work/shop","hook_event_name":"Stop","stop_hook_active":false}"#;
        for n in 1..=1000 {
            hook(&format!("the hook {n} at the point Stop"), at_stop);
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

    /// The reviewer's repro of a home on a drive of Windows that WSL mounts, which keeps no modes:
    /// every file there reads as one that others may change, so the clients refused the daemon's
    /// own `api.json`, while the daemon served, and every hook was lost without a word.
    /// The test lets others write the file between its write and its read back, as such a file
    /// system shows it, and the reader of the clients judges it (the module doc, The start).
    #[test]
    fn a_start_whose_api_json_its_clients_refuse_ends_with_why_and_leaves_no_file() {
        let home = TestHome::new("refused").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        let mut written = None;
        let started = start_read_by(
            &Config {
                home: home.folder().to_owned(),
                until_stdin_ends: false,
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
                501,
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
}
