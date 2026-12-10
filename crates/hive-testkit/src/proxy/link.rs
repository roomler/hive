//! The links that a fault proxy stands on.
//!
//! # HTTP
//!
//! [`Http`] listens on `127.0.0.1`, on a port that the system hands out, and takes one request on
//! each connection, whole: its head up to the empty line that ends it, and its body by its
//! framing, `Content-Length` or `Transfer-Encoding: chunked`. One thread takes each request whole
//! before it accepts the next connection, so the requests are numbered in the order that their
//! connections reached the proxy, whatever order their bytes came in. Where two clients connect at
//! the same time, or one right after the other, that order is up to the system, and can change
//! from one run to the next, since a connect can return before its connection reaches the proxy:
//! a test that means an order sends each request once the proxy took the one before
//! ([`Http::taken_within`]). A request whose head or framing does not read, or that is not whole
//! within [`REQUEST_WAIT`] of the moment that the proxy took its connection, is no message: its
//! connection is closed, nothing is passed on and nothing is counted.
//!
//! The order of the core decides each request. A request that is delivered goes to the server
//! behind on a connection of its own, byte for byte. Its client gets the server's answer to its
//! first delivery, read by its framing, as it came, and the answer to each repeat is read and
//! dropped. Where the server gives that first delivery no whole answer, as where it closes or
//! resets its connection before the end of its answer, sends a head that does not end or heads
//! past their bound, or does not answer within [`ANSWER_WAIT`], the client's connection is closed
//! with no answer, whatever the repeats got. A dropped request gets what [`Dropped`] says at once.
//! A request that a fault holds keeps its client waiting until it is delivered, or until the
//! client gives up, and is delivered all the same.
//!
//! The proxy closes the connection of a client after its answer. It adds nothing to the server's
//! answer to say so, as it adds no byte that the server did not write: its own `503` of
//! [`Dropped::Unavailable`] says `Connection: close`, and an answer of the server says it only
//! where the server wrote it. A client that keeps its connections alive, and got an answer that
//! does not say it, may send its next request on that connection, and read a close or a reset and
//! no answer, as from a fault that the plan does not name. So a client of the proxy, in the tests
//! of the ingest (B09) as in any other, says `Connection: close` on each request, or keeps no idle
//! connection.
//!
//! One thread delivers, a request at a time, in the order of the core: the server takes them in
//! that order. While a stall holds requests, that thread looks at the clock of the play every
//! [`TICK`], by the timeout of a wait on a channel, so that a test which moves its simulated clock
//! sees the stall end without a further request.
//!
//! The link ends when the proxy is dropped. The drop wakes the accept with a connection of its
//! own, which comes after every connection that reached the proxy before it, and which the accept
//! knows by its address: so each of those is taken first, as any other, whether it sends a request
//! or nothing, and the accept ends at the drop's own. Then what is still held is delivered, as
//! [`Core::end`] says. An error of `accept` that does not pass, as where no handle is left, can
//! come again at once: the accept pauses the kit's tick (`runner::process::TICK`) after it before
//! it looks again, so that it does not spin on it, and it ends at such an error only while the
//! proxy ends.
//!
//! # Lines
//!
//! [`Lines::carry`] takes one line at a time, with its line feed, as one message, and writes what
//! the core says at once. It looks at the clock as each line comes, since a reader that waits for
//! the next line waits on nothing that has a timeout. A last line without its line feed, at the
//! end of what the link reads or before an error of a read, is no whole message: it is written as
//! it came, after every message, and no fault applies to it; the error comes after it. A line is
//! read up to [`LINE_MOST`] bytes, its line feed among them. A longer one is no message that the
//! link can carry whole: the link writes what the core holds, and nothing of that line, and gives
//! an error.
//!
//! # Every wait is bounded
//!
//! [`Http`] waits in real time on the sockets of its link, and each wait ends by a deadline read
//! from the real clock, however the bytes trickle in or out: a request is whole within
//! [`REQUEST_WAIT`] of the moment that the proxy took its connection, a connection to the server
//! is made within [`CONNECT_WAIT`], the server's whole answer comes within [`ANSWER_WAIT`] of the
//! moment that the proxy connected to it, and a client takes its whole answer within
//! [`ANSWER_WAIT`]. A client that does not has its connection ended with a reset, so that it never
//! reads a part of an answer and then a clean end, as a whole answer that runs to the close reads.
//! The head of a request is read up to [`HEAD_MOST`] bytes, and so are the heads of an answer
//! together, its interim heads (`1xx`) among them, so that a server that sends interim heads
//! without end gives no whole answer; a body, its framing among it, is read up to
//! [`BODY_MOST`]. A server that holds its connection open after an answer that its framing ends is
//! not waited for: the proxy ends that connection with a reset, which leaves no place of a closed
//! connection on either side, unless the request or the answer said `Connection: close`, where the
//! server closes it within the wait of its answer.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use hive_core::clock::Clock;

use super::{Core, Fault, Faults, Order, Unit};
use crate::runner::process::{self, Deadline};

/// How long the proxy waits for a request whole, from the moment that it took its connection.
pub const REQUEST_WAIT: Duration = Duration::from_secs(10);

/// How long the proxy waits for a connection to the server behind it.
pub const CONNECT_WAIT: Duration = Duration::from_secs(10);

/// How long the proxy waits for the whole answer of the server behind, from the moment that it
/// connected to the server; and how long a client has to take its whole answer.
pub const ANSWER_WAIT: Duration = Duration::from_secs(60);

/// How often the thread that delivers looks at the clock of the play while a stall holds.
pub const TICK: Duration = Duration::from_millis(10);

/// The most bytes of the head of a request that the proxy reads, and of the heads of an answer
/// together, its interim heads (`1xx`) among them.
pub const HEAD_MOST: usize = 64 * 1024;

/// The most bytes of a body that the proxy reads, its framing among them.
pub const BODY_MOST: usize = 16 * 1024 * 1024;

/// The most bytes of a line that [`Lines`] reads, its line feed among them.
pub const LINE_MOST: usize = 16 * 1024 * 1024;

/// How long a proxy of HTTP waits in real time for each thing that it waits for: the constants of
/// this module, which a test of its own makes shorter.
#[derive(Clone, Copy, Debug)]
struct Waits {
    /// [`REQUEST_WAIT`].
    request: Duration,
    /// [`CONNECT_WAIT`].
    connect: Duration,
    /// [`ANSWER_WAIT`], for the server's answer.
    answer: Duration,
    /// [`ANSWER_WAIT`], for a client to take its answer.
    given: Duration,
}

impl Waits {
    /// The waits of every proxy.
    const OF_A_PROXY: Self = Self {
        request: REQUEST_WAIT,
        connect: CONNECT_WAIT,
        answer: ANSWER_WAIT,
        given: ANSWER_WAIT,
    };
}

/// What the client of a dropped request gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dropped {
    /// Its connection is closed with no answer.
    Closed,
    /// The answer `503` of a server that is not there.
    Unavailable,
}

/// The whole answer that [`Dropped::Unavailable`] gives.
pub const UNAVAILABLE: &[u8] =
    b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// A proxy of HTTP: it listens on a port that the system hands out and passes each request on to
/// the server behind it.
pub struct Http {
    address: SocketAddr,
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
    deliver: Option<JoinHandle<()>>,
}

/// What the threads of a proxy and the proxy share.
#[derive(Default)]
struct Shared {
    /// Set by the drop, before it wakes the accept.
    ending: AtomicBool,
    /// The address from which the drop wakes the accept, set before that connection is made.
    wake: Mutex<Option<SocketAddr>>,
    /// How many requests the proxy took, and the condition that a wait for them waits on.
    taken: Mutex<u64>,
    took: Condvar,
    /// How many requests the proxy passed on.
    passed: AtomicU64,
}

impl Shared {
    fn taken(&self) -> std::sync::MutexGuard<'_, u64> {
        self.taken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether this connection is the one with which the drop wakes the accept.
    fn is_wake(&self, connection: &TcpStream) -> bool {
        let wake = *self.wake.lock().unwrap_or_else(PoisonError::into_inner);
        wake.is_some() && connection.peer_addr().ok() == wake
    }
}

/// One request as the accept took it, for the thread that delivers.
struct Taken {
    client: TcpStream,
    request: Vec<u8>,
    /// Whether its method is `HEAD`, whose answer has no body.
    head: bool,
    /// Whether it says `Connection: close`.
    close: bool,
}

impl Http {
    /// Starts a proxy before this server.
    pub fn start(
        behind: SocketAddr,
        faults: Faults,
        dropped: Dropped,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Self> {
        Self::start_with(behind, faults, dropped, clock, Waits::OF_A_PROXY)
    }

    /// Starts a proxy before this server, with these waits.
    fn start_with(
        behind: SocketAddr,
        faults: Faults,
        dropped: Dropped,
        clock: Arc<dyn Clock>,
        waits: Waits,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let shared = Arc::new(Shared::default());
        let (send, taken) = mpsc::channel();
        let delivering = Arc::clone(&shared);
        let deliver = std::thread::Builder::new()
            .name("proxy-deliver".to_owned())
            .spawn(move || {
                Deliverer {
                    behind,
                    dropped,
                    clock,
                    waits,
                    shared: delivering,
                    order: Order::new(faults),
                    waiting: BTreeMap::new(),
                }
                .run(&taken);
            })?;
        // Where the accept cannot start, its sender goes with the closure, and the thread that
        // delivers ends at once.
        let accepting = Arc::clone(&shared);
        let accept = std::thread::Builder::new()
            .name("proxy-accept".to_owned())
            .spawn(move || {
                accept(
                    || listener.accept().map(|(client, _)| client),
                    &send,
                    &accepting,
                    waits.request,
                );
            })?;
        Ok(Self {
            address,
            shared,
            accept: Some(accept),
            deliver: Some(deliver),
        })
    }

    /// The address that a client sends to in place of the server's.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// How many requests the proxy took, and how many it passed on. A request is passed on once
    /// for each of its deliveries that the server answered, and its client gets the answer only
    /// after every delivery of it was made.
    pub fn counted(&self) -> (u64, u64) {
        let taken = *self.shared.taken();
        (taken, self.shared.passed.load(Ordering::SeqCst))
    }

    /// Waits until the proxy has taken `count` requests, at most `wait`, and says whether it has.
    /// A test that moves the clock of the play after its requests waits so first, since the time
    /// at which the proxy takes a request decides when a stall that the request begins ends.
    pub fn taken_within(&self, count: u64, wait: Duration) -> bool {
        let (taken, _) = self
            .shared
            .took
            .wait_timeout_while(self.shared.taken(), wait, |taken| *taken < count)
            .unwrap_or_else(PoisonError::into_inner);
        *taken >= count
    }

    /// Opens the connection with which the drop wakes the accept, from an address that it gives
    /// the accept before it connects, so that the accept knows it whenever it takes it.
    fn wake(&self) -> io::Result<TcpStream> {
        use socket2::{Domain, Socket, Type};
        let socket = Socket::new(Domain::IPV4, Type::STREAM, None)?;
        socket.bind(&SocketAddr::from((Ipv4Addr::LOCALHOST, 0)).into())?;
        *self
            .shared
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = socket.local_addr()?.as_socket();
        socket.connect_timeout(&self.address.into(), CONNECT_WAIT)?;
        Ok(socket.into())
    }
}

impl Drop for Http {
    fn drop(&mut self) {
        self.shared.ending.store(true, Ordering::SeqCst);
        // The accept takes connections in the order that they came, so every connection of a
        // client that came before this one is taken first, and the accept ends at this one, which
        // it knows by its address. It stays open until the accept has ended, and then ends with a
        // reset, so that it leaves no place of a closed connection on either side. It can fail on
        // a machine with no ephemeral port left: then the threads are left running, and the drop
        // says so.
        let wake = match self.wake() {
            Ok(wake) => wake,
            Err(why) => {
                eprintln!(
                    "the proxy on {} leaves its threads running: the connection that wakes them failed ({why})",
                    self.address
                );
                return;
            }
        };
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        let _ = socket2::SockRef::from(&wake).set_linger(Some(Duration::ZERO));
        drop(wake);
        if let Some(deliver) = self.deliver.take() {
            let _ = deliver.join();
        }
    }
}

/// Takes one request on each connection that `next` accepts, whole, and hands it on, until the
/// connection with which the drop wakes it comes. An error of `accept` that does not pass, as
/// where no handle is left, can come again at once: the accept pauses the kit's tick after it
/// before it looks again, so that it does not spin on it, and it ends at such an error only while
/// the proxy ends ([`process::accept_error_passes`] says which errors pass).
fn accept(
    mut next: impl FnMut() -> io::Result<TcpStream>,
    send: &Sender<Taken>,
    shared: &Shared,
    wait: Duration,
) {
    loop {
        let client = match next() {
            Ok(client) => client,
            // A connection that its client ended before the accept took it holds no request.
            Err(error) if process::accept_error_passes(&error) => continue,
            // Any other failure ends the accept while the proxy ends, so that the drop never waits
            // on a listener that takes nothing.
            Err(_) if shared.ending.load(Ordering::SeqCst) => return,
            Err(_) => {
                process::pause(process::TICK);
                continue;
            }
        };
        if shared.is_wake(&client) {
            return;
        }
        // A client that sent nothing, or a request that does not read or is not whole within its
        // wait: its connection closes.
        if let Ok(Some((request, head, close))) = take_request(&client, wait) {
            let taken = Taken {
                client,
                request,
                head,
                close,
            };
            if send.send(taken).is_err() {
                return;
            }
        }
    }
}

/// A socket whose reads and writes all end by one deadline, read from the real clock: each waits
/// at most what is left until it, and none begins once it has passed. A timeout of the socket
/// alone bounds one read, and a peer that sends a byte at a time within it would hold the proxy
/// for as long as it likes.
struct Within<'a> {
    socket: &'a TcpStream,
    deadline: Deadline,
}

impl<'a> Within<'a> {
    /// The socket within `wait` from now.
    fn new(socket: &'a TcpStream, wait: Duration) -> Self {
        Self {
            socket,
            deadline: Deadline::after(wait),
        }
    }

    /// What is left of the wait, or the error of a wait that has passed.
    fn left(&self) -> io::Result<Duration> {
        let left = self.deadline.left();
        if left.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the wait of the proxy has passed",
            ));
        }
        Ok(left)
    }
}

impl Read for Within<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.socket.set_read_timeout(Some(self.left()?))?;
        let mut socket = self.socket;
        socket.read(buf)
    }
}

impl Write for Within<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.socket.set_write_timeout(Some(self.left()?))?;
        let mut socket = self.socket;
        socket.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        let mut socket = self.socket;
        socket.flush()
    }
}

/// Reads one request whole from a client within `wait`: its bytes, whether its method is `HEAD`,
/// and whether it says `Connection: close`. `None` where the client closed before it sent a byte.
fn take_request(client: &TcpStream, wait: Duration) -> io::Result<Option<(Vec<u8>, bool, bool)>> {
    let mut reader = BufReader::new(Within::new(client, wait));
    let Some(head) = read_head(&mut reader, HEAD_MOST)? else {
        return Ok(None);
    };
    let framing = head.framing_of_request()?;
    let mut request = head.bytes.clone();
    read_body(&mut reader, framing, &mut request)?;
    let method = head.first.split(' ').next();
    Ok(Some((request, method == Some("HEAD"), head.says_close())))
}

/// The thread that delivers.
struct Deliverer {
    behind: SocketAddr,
    dropped: Dropped,
    clock: Arc<dyn Clock>,
    waits: Waits,
    shared: Arc<Shared>,
    order: Order<u64>,
    /// Each request that is still to be delivered, by its number.
    waiting: BTreeMap<u64, Taken>,
}

impl Deliverer {
    fn run(mut self, taken: &Receiver<Taken>) {
        loop {
            let next = if self.order.stalled() {
                taken.recv_timeout(TICK)
            } else {
                taken
                    .recv()
                    .map_err(|mpsc::RecvError| RecvTimeoutError::Disconnected)
            };
            match next {
                Ok(request) => self.take(request),
                Err(RecvTimeoutError::Timeout) => {
                    let due = self.order.moved(self.now());
                    self.deliver(due);
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let mut due = self.order.moved(self.now());
        due.extend(self.order.end());
        self.deliver(due);
    }

    fn now(&self) -> i64 {
        self.clock.now().unix_millis()
    }

    fn take(&mut self, request: Taken) {
        let number = self.order.taken() + 1;
        if self.order.fault(number) == Fault::Drop {
            refuse(request.client, self.dropped, self.waits.given);
        } else {
            self.waiting.insert(number, request);
        }
        let due = self.order.take(number, self.now());
        *self.shared.taken() += 1;
        self.shared.took.notify_all();
        self.deliver(due);
    }

    /// Delivers these requests in their order, and then gives each client the answer to the first
    /// delivery of its request, where the server gave that delivery a whole answer. Every delivery
    /// of one request comes in one call, so a request delivered here is done, and its client is
    /// closed as it is dropped, with its answer or, where its first delivery got none, without
    /// one, whatever its repeats got.
    fn deliver(&mut self, due: Vec<u64>) {
        let mut delivered = BTreeSet::new();
        let mut answers = Vec::new();
        for number in &due {
            let Some(waiting) = self.waiting.get(number) else {
                continue;
            };
            let answer = forward(self.behind, waiting, self.waits).ok();
            if answer.is_some() {
                self.shared.passed.fetch_add(1, Ordering::SeqCst);
            }
            if delivered.insert(*number)
                && let Some(answer) = answer
            {
                answers.push((*number, answer));
            }
        }
        for (number, answer) in answers {
            if let Some(waiting) = self.waiting.get(&number) {
                give(&waiting.client, &answer, self.waits.given);
            }
        }
        for number in due {
            self.waiting.remove(&number);
        }
    }
}

/// Gives the client of a dropped request what the link says, and closes its connection.
fn refuse(client: TcpStream, dropped: Dropped, wait: Duration) {
    if dropped == Dropped::Unavailable {
        give(&client, UNAVAILABLE, wait);
    }
}

/// Writes a whole answer to a client within `wait`. A client that does not take it whole in
/// that time, or that went away, has its connection ended with a reset, so that it never reads a
/// part of an answer and then the end of its connection, as a whole answer that runs to the close
/// would read.
fn give(client: &TcpStream, answer: &[u8], wait: Duration) {
    let mut within = Within::new(client, wait);
    if within
        .write_all(answer)
        .and_then(|()| within.flush())
        .is_err()
    {
        let _ = socket2::SockRef::from(client).set_linger(Some(Duration::ZERO));
    }
}

/// Sends one request to the server behind, byte for byte, on a connection of its own, and reads
/// its answer as it came, the whole within the wait of an answer.
fn forward(behind: SocketAddr, taken: &Taken, waits: Waits) -> io::Result<Vec<u8>> {
    let server = TcpStream::connect_timeout(&behind, waits.connect)?;
    let mut within = Within::new(&server, waits.answer);
    within.write_all(&taken.request)?;
    within.flush()?;
    let mut reader = BufReader::new(within);
    let mut answer = Vec::new();
    let (closed, close) = loop {
        // The heads of the answer are read up to HEAD_MOST bytes together: an interim head has no
        // body, so what the answer holds before its last head is its heads.
        let head = read_head(&mut reader, HEAD_MOST - answer.len())?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the server closed the connection before it answered",
            )
        })?;
        answer.extend_from_slice(&head.bytes);
        // An answer of the class 1xx comes before the answer to the request.
        if head
            .status()
            .is_some_and(|status| (100..200).contains(&status))
        {
            continue;
        }
        let framing = head.framing_of_answer(taken.head);
        break (
            read_body(&mut reader, framing, &mut answer)?,
            head.says_close(),
        );
    };
    if !closed {
        if close || taken.close {
            // The server closes the connection after this answer: the proxy waits for that close,
            // so that the place that a closed connection keeps lies on the server's side.
            let _ = reader.take(BODY_MOST as u64).read_to_end(&mut Vec::new());
        } else {
            let _ = socket2::SockRef::from(&server).set_linger(Some(Duration::ZERO));
        }
    }
    Ok(answer)
}

/// The head of a request or of an answer, as it came, and what the proxy reads of it.
struct Head {
    /// Its bytes, up to and with the empty line that ends it.
    bytes: Vec<u8>,
    /// Its first line without its line end: the request line, or the status line.
    first: String,
    /// Its headers, by name and value, the value without the spaces around it.
    headers: Vec<(String, String)>,
}

/// How the body of a message is framed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Framing {
    /// It has none.
    None,
    /// It has this many bytes.
    Length(usize),
    /// It comes in chunks.
    Chunked,
    /// It runs to the close of the connection, as an answer may.
    Close,
}

impl Head {
    /// The values of the header `name`, in any case.
    fn values(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(given, _)| given.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
            .collect()
    }

    /// Whether it says `Connection: close`.
    fn says_close(&self) -> bool {
        self.values("connection").iter().any(|value| {
            value
                .split(',')
                .any(|token| token.trim().eq_ignore_ascii_case("close"))
        })
    }

    /// The status of an answer.
    fn status(&self) -> Option<u16> {
        let mut parts = self.first.split(' ');
        match (parts.next(), parts.next()) {
            (Some(version), Some(status)) if version.starts_with("HTTP/") => status.parse().ok(),
            _ => None,
        }
    }

    /// How the body of a request is framed. A framing that the proxy cannot follow makes the
    /// request no message.
    fn framing_of_request(&self) -> io::Result<Framing> {
        match (
            self.values("content-length").as_slice(),
            self.values("transfer-encoding").as_slice(),
        ) {
            ([], []) => Ok(Framing::None),
            ([length], []) => match length.parse::<usize>() {
                Ok(length) if length <= BODY_MOST => Ok(Framing::Length(length)),
                _ => Err(broken(
                    "a Content-Length that is no number of at most BODY_MOST",
                )),
            },
            ([], [coding]) if coding.eq_ignore_ascii_case("chunked") => Ok(Framing::Chunked),
            _ => Err(broken(
                "a framing other than one Content-Length or chunks alone",
            )),
        }
    }

    /// How the body of an answer is framed: none for an answer to `HEAD` and for 204 and 304,
    /// else by its headers, else up to the close of the connection. An answer whose status line
    /// does not read runs to the close as well, so that it goes back as it came.
    fn framing_of_answer(&self, to_head: bool) -> Framing {
        let Some(status) = self.status() else {
            return Framing::Close;
        };
        if to_head || status == 204 || status == 304 {
            return Framing::None;
        }
        let chunked = self
            .values("transfer-encoding")
            .last()
            .and_then(|codings| codings.split(',').next_back())
            .is_some_and(|coding| coding.trim().eq_ignore_ascii_case("chunked"));
        if chunked {
            return Framing::Chunked;
        }
        match self.values("content-length").as_slice() {
            [length] => length.parse().map_or(Framing::Close, Framing::Length),
            _ => Framing::Close,
        }
    }
}

/// The error of a message that does not read, ends before its end, or runs past its bound.
fn broken(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_owned())
}

/// One line with its `\n`, of at most `most` bytes, or what came before the end or the bound.
fn read_line(reader: &mut impl BufRead, most: usize) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    reader
        .by_ref()
        .take(most as u64)
        .read_until(b'\n', &mut line)?;
    Ok(line)
}

/// Reads a head of at most `most` bytes, what is left of [`HEAD_MOST`] for the heads of its
/// message: `None` where the reader ends before its first byte. Empty lines before its first line
/// are a part of it, as they came.
fn read_head(reader: &mut impl BufRead, most: usize) -> io::Result<Option<Head>> {
    let mut bytes = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    loop {
        let line = read_line(reader, most - bytes.len())?;
        if line.is_empty() && bytes.is_empty() && most > 0 {
            return Ok(None);
        }
        if !line.ends_with(b"\n") {
            return Err(broken(
                "a head that ends before its empty line, or heads of a message longer than HEAD_MOST together",
            ));
        }
        bytes.extend_from_slice(&line);
        let text = line.strip_suffix(b"\n").unwrap_or(&line);
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        if text.is_empty() {
            if lines.is_empty() {
                continue;
            }
            break;
        }
        lines.push(String::from_utf8_lossy(text).into_owned());
    }
    let first = lines.remove(0);
    let headers = lines
        .iter()
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| {
            (
                name.trim().to_owned(),
                value.trim_matches([' ', '\t']).to_owned(),
            )
        })
        .collect();
    Ok(Some(Head {
        bytes,
        first,
        headers,
    }))
}

/// Reads exactly `count` bytes onto `bytes`, within what is `left` of the bound of a body.
fn read_exact_onto(
    reader: &mut impl BufRead,
    count: usize,
    left: &mut usize,
    bytes: &mut Vec<u8>,
) -> io::Result<()> {
    if count > *left {
        return Err(broken("a body longer than BODY_MOST"));
    }
    let start = bytes.len();
    bytes.resize(start + count, 0);
    reader.read_exact(&mut bytes[start..])?;
    *left -= count;
    Ok(())
}

/// Reads one line of the framing of a chunked body onto `bytes`, within what is `left`, and gives
/// it.
fn read_framing_line(
    reader: &mut impl BufRead,
    left: &mut usize,
    bytes: &mut Vec<u8>,
) -> io::Result<Vec<u8>> {
    let line = read_line(reader, (*left).min(HEAD_MOST))?;
    if !line.ends_with(b"\n") {
        return Err(broken(
            "a line of the framing of a chunked body that does not end within its bound",
        ));
    }
    *left -= line.len();
    bytes.extend_from_slice(&line);
    Ok(line)
}

/// The size of a chunk from its line: hexadecimal digits, then an extension after `;` or none.
fn chunk_size(line: &[u8]) -> Option<usize> {
    let text = std::str::from_utf8(line).ok()?;
    let digits = text.split(';').next()?.trim();
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    usize::from_str_radix(digits, 16).ok()
}

/// Reads a body by its framing onto `bytes`, as it came, and says whether it ran to the close of
/// the connection.
fn read_body(reader: &mut impl BufRead, framing: Framing, bytes: &mut Vec<u8>) -> io::Result<bool> {
    let mut left = BODY_MOST;
    match framing {
        Framing::None => Ok(false),
        Framing::Length(length) => {
            read_exact_onto(reader, length, &mut left, bytes).map(|()| false)
        }
        Framing::Close => {
            let start = bytes.len();
            reader.take(BODY_MOST as u64 + 1).read_to_end(bytes)?;
            if bytes.len() - start > BODY_MOST {
                return Err(broken("a body longer than BODY_MOST"));
            }
            Ok(true)
        }
        Framing::Chunked => loop {
            let line = read_framing_line(reader, &mut left, bytes)?;
            let size =
                chunk_size(&line).ok_or_else(|| broken("a chunk's size that does not read"))?;
            if size == 0 {
                // The trailer section, up to the empty line that ends the body.
                loop {
                    let line = read_framing_line(reader, &mut left, bytes)?;
                    if line == b"\r\n" || line == b"\n" {
                        return Ok(false);
                    }
                }
            }
            read_exact_onto(reader, size, &mut left, bytes)?;
            let end = bytes.len();
            read_exact_onto(reader, 2, &mut left, bytes)?;
            if bytes[end..] != *b"\r\n" {
                return Err(broken("a chunk that does not end with a line end"));
            }
        },
    }
}

/// A proxy of lines: it reads lines from one end and writes them to the other, until the end of
/// what it reads.
pub struct Lines;

impl Lines {
    /// Carries every line from `from` to `to` under these faults, and gives how many it took and
    /// how many it wrote. At the end of what it reads, or at an error of a read, it writes what
    /// the core still holds, then the last line without its line feed where one came, and then
    /// gives the error where there was one. A line longer than [`LINE_MOST`] is an error, before
    /// which it writes what the core holds and nothing of that line.
    pub fn carry(
        from: &mut impl BufRead,
        to: &mut impl Write,
        faults: Faults,
        clock: &dyn Clock,
    ) -> io::Result<(u64, u64)> {
        let mut core = Core::new(faults);
        let (mut taken, mut written) = (0_u64, 0_u64);
        loop {
            let mut line = Vec::new();
            // A byte past the bound tells a line that is too long from one that fills it.
            let read = from
                .by_ref()
                .take(LINE_MOST as u64 + 1)
                .read_until(b'\n', &mut line);
            if line.len() > LINE_MOST {
                write_units(to, core.end(), &mut written)?;
                return Err(broken("a line longer than LINE_MOST"));
            }
            match read {
                Ok(_) if line.ends_with(b"\n") => {
                    taken += 1;
                    let due = core.take(Unit(line), clock.now().unix_millis());
                    write_units(to, due, &mut written)?;
                }
                // The end of what the link reads or an error of a read, each after a last line
                // without its line feed or none.
                read => {
                    write_units(to, core.end(), &mut written)?;
                    if !line.is_empty() {
                        taken += 1;
                        write_units(to, vec![Unit(line)], &mut written)?;
                    }
                    return read.map(|_| (taken, written));
                }
            }
        }
    }
}

/// Writes these units whole, in their order, and counts them.
fn write_units(to: &mut impl Write, units: Vec<Unit>, written: &mut u64) -> io::Result<()> {
    for unit in units {
        to.write_all(&unit.0)?;
        *written += 1;
    }
    to.flush()
}

#[cfg(test)]
mod tests {
    use std::net::Shutdown;
    use std::sync::atomic::AtomicI64;

    use hive_core::clock::SimulatedClock;
    use hive_core::strategy::config;
    use hive_core::time::{Duration as Span, Timestamp};
    use proptest::collection::vec;
    use proptest::prelude::*;

    use super::*;
    use crate::runner::process::pause;

    /// How long a test waits for what it waits for.
    const WAIT: Duration = Duration::from_secs(30);

    /// The time at which the clock of a test stands first.
    fn start() -> Timestamp {
        "2030-01-07T08:00:00.000Z".parse().expect("a time")
    }

    /// What the server behind does with one request, by the count of the requests that it took.
    #[derive(Clone, Debug)]
    enum Answer {
        /// It writes these bytes and closes; or, where `open` says so, holds the connection open
        /// after them until the proxy ends it or [`WAIT`] passes.
        Gives { bytes: Vec<u8>, open: bool },
        /// It closes before it answers.
        Closes,
        /// It writes these bytes, a part of an answer, and ends the connection with a reset.
        Resets(Vec<u8>),
        /// It never answers: it holds the connection open until the proxy ends it or [`WAIT`]
        /// passes.
        Never,
    }

    /// The bytes of the usual answer of the server behind: `answer <count>`, and a close.
    fn answered(count: u64) -> Vec<u8> {
        let body = format!("answer {count}");
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    /// The usual answer of the server behind.
    fn usual(count: u64) -> Answer {
        Answer::Gives {
            bytes: answered(count),
            open: false,
        }
    }

    /// How the server behind saw a connection that it held open end.
    #[derive(Debug, PartialEq, Eq)]
    enum Held {
        /// The proxy ended it.
        Ended,
        /// No end came within the wait.
        Waited,
    }

    /// A request that the server behind took, as it came, and the time of the play's clock at
    /// which it took it.
    struct Took {
        bytes: Vec<u8>,
        at_ms: i64,
    }

    /// A server behind the proxy: it takes one request on each connection, read by its own reader
    /// and not the proxy's, gives each to the test as it came with the time of the play at which
    /// it took it, and does with it what its [`Answer`] says. Where it holds a connection open, it
    /// tells the test how that connection ended.
    struct Behind {
        address: SocketAddr,
        took: Receiver<Took>,
        held: Receiver<Held>,
        ending: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Behind {
        fn start(clock: &SimulatedClock, answer: impl Fn(u64) -> Answer + Send + 'static) -> Self {
            let listener =
                TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port for the server behind");
            let address = listener
                .local_addr()
                .expect("the address of the server behind");
            let (give, took) = mpsc::channel();
            let (tell, held) = mpsc::channel();
            let ending = Arc::new(AtomicBool::new(false));
            let ends = Arc::clone(&ending);
            let clock = clock.clone();
            let thread = std::thread::spawn(move || {
                let mut count = 0;
                for connection in listener.incoming() {
                    if ends.load(Ordering::SeqCst) {
                        return;
                    }
                    let Ok(mut connection) = connection else {
                        continue;
                    };
                    let _ = connection.set_read_timeout(Some(WAIT));
                    let Some(request) = request_of(&connection) else {
                        continue;
                    };
                    count += 1;
                    let _ = give.send(Took {
                        bytes: request,
                        at_ms: clock.now().unix_millis(),
                    });
                    let open = match answer(count) {
                        Answer::Gives { bytes, open } => {
                            let _ = connection.write_all(&bytes);
                            open
                        }
                        Answer::Closes => false,
                        Answer::Resets(bytes) => {
                            let _ = connection.write_all(&bytes);
                            let _ = socket2::SockRef::from(&connection)
                                .set_linger(Some(Duration::ZERO));
                            false
                        }
                        Answer::Never => true,
                    };
                    if open {
                        let mut byte = [0; 1];
                        let _ = tell.send(match connection.read(&mut byte) {
                            Ok(0) => Held::Ended,
                            Err(error)
                                if error.kind() == io::ErrorKind::ConnectionReset
                                    || error.kind() == io::ErrorKind::ConnectionAborted =>
                            {
                                Held::Ended
                            }
                            _ => Held::Waited,
                        });
                    }
                }
            });
            Self {
                address,
                took,
                held,
                ending,
                thread: Some(thread),
            }
        }

        /// The next request that the server took, as it came, with the time at which it took it.
        fn next(&self, what: &str) -> Took {
            self.took.recv_timeout(WAIT).unwrap_or_else(|_| {
                panic!("the server behind the proxy took no request within {WAIT:?}, where {what} comes")
            })
        }
    }

    impl Drop for Behind {
        /// Wakes the accept with a connection of its own, waits for its thread, and then ends that
        /// connection with a reset, so that it leaves no place of a closed connection behind.
        fn drop(&mut self) {
            self.ending.store(true, Ordering::SeqCst);
            let Ok(wake) = TcpStream::connect_timeout(&self.address, WAIT) else {
                return;
            };
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
            let _ = socket2::SockRef::from(&wake).set_linger(Some(Duration::ZERO));
        }
    }

    /// One request read the server's way: the head up to its empty line, then a body by its
    /// `Content-Length`, or chunks up to the last one and its trailer section. The chunks of the
    /// tests hold no line end of their own.
    fn request_of(connection: &TcpStream) -> Option<Vec<u8>> {
        let mut reader = BufReader::new(connection);
        let mut request = Vec::new();
        let mut line = Vec::new();
        let (mut length, mut chunked) = (0, false);
        loop {
            line.clear();
            if reader.read_until(b'\n', &mut line).ok()? == 0 {
                return None;
            }
            request.extend_from_slice(&line);
            let text = String::from_utf8_lossy(&line).to_ascii_lowercase();
            if let Some(value) = text.strip_prefix("content-length:") {
                length = value.trim().parse().ok()?;
            }
            chunked |= text.starts_with("transfer-encoding:") && text.contains("chunked");
            if line == b"\r\n" {
                break;
            }
        }
        if chunked {
            let mut last = false;
            loop {
                line.clear();
                if reader.read_until(b'\n', &mut line).ok()? == 0 {
                    return None;
                }
                request.extend_from_slice(&line);
                if last && line == b"\r\n" {
                    break;
                }
                last |= line.starts_with(b"0\r\n") || line.starts_with(b"0;");
            }
        } else {
            let start = request.len();
            request.resize(start + length, 0);
            reader.read_exact(&mut request[start..]).ok()?;
        }
        Some(request)
    }

    /// Opens a connection to the proxy and sends one request on it, whole.
    fn send(proxy: &Http, request: &[u8]) -> TcpStream {
        let mut client =
            TcpStream::connect_timeout(&proxy.address(), WAIT).expect("a connection to the proxy");
        client.set_read_timeout(Some(WAIT)).expect("a timeout");
        client.write_all(request).expect("the request sent");
        client
    }

    /// What a client read up to the close of its connection by the proxy.
    fn answer_of(mut client: TcpStream, what: &str) -> Vec<u8> {
        let mut answer = Vec::new();
        client.read_to_end(&mut answer).unwrap_or_else(|error| {
            panic!(
                "the client of {what} read {} bytes and then {error}, where it reads to a clean close of its connection within {WAIT:?}",
                answer.len()
            )
        });
        answer
    }

    /// A request with a body of its length.
    fn post(body: &[u8]) -> Vec<u8> {
        let mut request = format!(
            "POST /hook HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        request.extend_from_slice(body);
        request
    }

    /// What the core delivers of these requests under these faults, all taken at the start of the
    /// play, with a move of the clock and the end after them, each with the time of the play at
    /// which the core gives it: the time of the call that gives it.
    fn core_says(requests: &[Vec<u8>], faults: &Faults, moved_ms: i64) -> Vec<(Vec<u8>, i64)> {
        let mut core = Core::new(faults.clone());
        let at = start().unix_millis();
        let moved = at + moved_ms;
        let mut said: Vec<(Unit, i64)> = requests
            .iter()
            .flat_map(|request| core.take(Unit(request.clone()), at))
            .map(|unit| (unit, at))
            .collect();
        said.extend(core.moved(moved).into_iter().map(|unit| (unit, moved)));
        said.extend(core.end().into_iter().map(|unit| (unit, moved)));
        said.into_iter().map(|(unit, at)| (unit.0, at)).collect()
    }

    /// The server behind takes every request whole, in the order of the core and at the time of
    /// the play at which the core gives it: a body that holds a request, chunks with an extension
    /// and a trailer, an empty body, every byte, a large body, repeats, a late request, and a
    /// stall that a move of the clock ends, before which none of the requests that it holds
    /// comes. Only the test moves the clock, once, after the server took what the core gives
    /// before the stall. It sends each request once the proxy took the one before: connections
    /// made one right after the other can reach the proxy in another order on a busy machine, and
    /// the proxy numbers the requests in the order that it takes them. Under the whole kit on
    /// Linux it once took the fourth before the third.
    #[test]
    fn a_message_is_never_cut_or_joined_on_http() {
        let clock = SimulatedClock::new(start());
        let behind = Behind::start(&clock, usual);
        let faults = Faults(BTreeMap::from([
            (2, Fault::Repeat(2)),
            (3, Fault::After(2)),
            (5, Fault::Stall(1_000)),
            (7, Fault::After(9)),
        ]));
        let proxy = Http::start(
            behind.address,
            faults.clone(),
            Dropped::Closed,
            Arc::new(clock.clone()),
        )
        .expect("a proxy");
        let requests = vec![
            post(b"{\"a\":1}\r\n\r\nPOST /hook HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc"),
            b"GET /status HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n".to_vec(),
            b"POST /telemetry HTTP/1.1\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n5;part=one\r\nfirst\r\n6\r\nsecond\r\n0\r\nChecked: yes\r\n\r\n".to_vec(),
            post(b""),
            post(&(0..=255).collect::<Vec<u8>>()),
            post(&vec![b'x'; 100_000]),
            post(b"late"),
            post(b"last"),
        ];
        let clients: Vec<TcpStream> = requests
            .iter()
            .zip(1..)
            .map(|(request, count)| {
                let client = send(&proxy, request);
                assert!(
                    proxy.taken_within(count, WAIT),
                    "the proxy took {:?} of {count} requests within {WAIT:?}",
                    proxy.counted()
                );
                client
            })
            .collect();
        let said = core_says(&requests, &faults, 1_000);
        let mut took: Vec<Took> = (0..5)
            .map(|n| behind.next(&format!("delivery {} of the core before the stall", n + 1)))
            .collect();
        clock.advance(Span::from_millis(1_000).expect("a second"));
        took.extend((5..9).map(|n| {
            behind.next(&format!(
                "delivery {} of the core, which the stall held until the clock moved",
                n + 1
            ))
        }));
        drop(proxy);
        took.push(behind.next("the late request, which comes at the end of the link"));
        assert!(
            took.len() == said.len()
                && took
                    .iter()
                    .zip(&said)
                    .all(|(took, (said, _))| took.bytes == *said),
            "the server behind took {} requests, where the core says {}, and they differ at {:?}: a request is cut, joined or out of the order of the core in Http of proxy/link.rs",
            took.len(),
            said.len(),
            took.iter()
                .zip(&said)
                .position(|(took, (said, _))| took.bytes != *said)
        );
        let first = start().unix_millis();
        for (number, (took, (_, at))) in took.iter().zip(&said).enumerate() {
            assert!(
                took.at_ms == *at,
                "the server behind took delivery {} at {} ms of the play, where the core gives it at {} ms: a request that a stall holds comes once the clock has reached the end of the stall, and not before (Deliverer in proxy/link.rs)",
                number + 1,
                took.at_ms - first,
                at - first
            );
        }
        for (number, client) in clients.into_iter().enumerate() {
            let answer = answer_of(client, &format!("request {}", number + 1));
            assert!(
                answer.starts_with(b"HTTP/1.1 200 OK\r\n"),
                "the client of request {} read {:?}, where every request that is not dropped gets the server's answer",
                number + 1,
                String::from_utf8_lossy(&answer)
            );
        }
    }

    /// A dropped request gets what the link says, a close or a 503, and never reaches the server;
    /// the next request does.
    #[test]
    fn a_dropped_request_gets_what_the_link_says() {
        for (dropped, gets) in [
            (Dropped::Closed, &b""[..]),
            (Dropped::Unavailable, UNAVAILABLE),
        ] {
            let clock = SimulatedClock::new(start());
            let behind = Behind::start(&clock, usual);
            let proxy = Http::start(
                behind.address,
                Faults(BTreeMap::from([(1, Fault::Drop)])),
                dropped,
                Arc::new(clock),
            )
            .expect("a proxy");
            let first = answer_of(send(&proxy, &post(b"dropped")), "the dropped request");
            assert!(
                first == gets,
                "the client of a request dropped under {dropped:?} read {:?}, where it reads {:?}",
                String::from_utf8_lossy(&first),
                String::from_utf8_lossy(gets)
            );
            let second = answer_of(send(&proxy, &post(b"passed")), "the request after it");
            assert_eq!(
                String::from_utf8_lossy(&second),
                String::from_utf8_lossy(&answered(1)),
                "the request after a dropped one gets the server's first answer"
            );
            assert_eq!(
                behind.next("the request after the dropped one").bytes,
                post(b"passed"),
                "the server behind takes the request after the dropped one, and never the dropped one"
            );
            assert_eq!(
                proxy.counted(),
                (2, 1),
                "the proxy took two requests and passed one on"
            );
            drop(proxy);
            assert!(
                behind.took.try_recv().is_err(),
                "the server behind took a request after the proxy ended, where it took the one that passed alone"
            );
        }
    }

    /// The client gets the server's answer byte for byte, whatever its framing: chunks with an
    /// extension and a trailer, a body up to the close, a server that keeps its connection open,
    /// an answer to `HEAD`, an interim answer before the answer, no content, a status line that
    /// does not read and so runs to the close; and the answer to the first delivery of a repeated
    /// request.
    #[test]
    fn the_answer_goes_back_untouched() {
        let held = &b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nheld"[..];
        let answers: Vec<Vec<u8>> = [
            &b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nX-Odd:   spaced \r\n\r\n4;note=x\r\nabcd\r\n0\r\nTrailer-One: t\r\n\r\n"[..],
            b"HTTP/1.1 200 OK\r\nX-Body: to-the-close\r\n\r\nall of this, up to the close",
            b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nheld",
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n",
            b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
            b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n",
            b"NOT A STATUS LINE\r\nX-Body: to-the-close\r\n\r\nall of this as it came",
        ]
        .iter()
        .map(|bytes| bytes.to_vec())
        .collect();
        let given = answers.clone();
        let clock = SimulatedClock::new(start());
        let behind = Behind::start(&clock, move |count| {
            usize::try_from(count - 1)
                .ok()
                .and_then(|at| given.get(at))
                .map_or_else(
                    || usual(count),
                    |bytes| Answer::Gives {
                        bytes: bytes.clone(),
                        open: bytes == held,
                    },
                )
        });
        let proxy = Http::start(
            behind.address,
            Faults(BTreeMap::from([(8, Fault::Repeat(1))])),
            Dropped::Closed,
            Arc::new(clock),
        )
        .expect("a proxy");
        let keep_alive = b"POST /hook HTTP/1.1\r\nContent-Length: 2\r\n\r\nka".to_vec();
        let requests = [
            post(b"chunked"),
            post(b"to the close"),
            keep_alive,
            b"HEAD /status HTTP/1.1\r\nConnection: close\r\n\r\n".to_vec(),
            post(b"interim"),
            post(b"no content"),
            post(b"no status"),
            post(b"repeated"),
        ];
        for (at, request) in requests.iter().enumerate() {
            let answer = answer_of(send(&proxy, request), &format!("request {}", at + 1));
            let expected = answers.get(at).cloned().unwrap_or_else(|| answered(8));
            assert!(
                answer == expected,
                "the client of request {} read {:?}, where the server answered {:?}: the answer goes back untouched, from the first delivery",
                at + 1,
                String::from_utf8_lossy(&answer),
                String::from_utf8_lossy(&expected)
            );
            if at == 2 {
                assert_eq!(
                    behind.held.recv_timeout(WAIT),
                    Ok(Held::Ended),
                    "the proxy waited for the close of a server that keeps its connection open, where it ends that connection once the framing of the answer ended"
                );
            }
        }
        drop(proxy);
        let took: Vec<Vec<u8>> = (0..9)
            .map(|_| behind.next("every delivery").bytes)
            .collect();
        assert_eq!(
            took.last(),
            requests.last(),
            "the server took the repeat of the last request"
        );
    }

    /// Interim heads (`102 Processing`), each well within [`HEAD_MOST`] and more than it together,
    /// and then a whole answer.
    fn interim_past_the_bound() -> Vec<u8> {
        let interim = format!(
            "HTTP/1.1 102 Processing\r\nX-Pad: {}\r\n\r\n",
            "p".repeat(1_000)
        );
        let mut bytes = interim.repeat(HEAD_MOST / interim.len() + 1).into_bytes();
        bytes.extend_from_slice(&answered(1));
        bytes
    }

    /// Where the server behind gives a delivery no whole answer, the client of the request reads a
    /// close and no byte, also where a dropped request gets a 503, and the proxy goes on: a server
    /// that closes before it answers, that ends its connection with a reset in the middle of its
    /// answer, that sends a head that ends before its empty line, that sends interim heads of more
    /// than [`HEAD_MOST`] bytes together before its answer, or that never answers within the wait
    /// of the proxy for an answer, after which the proxy ends its connection.
    #[test]
    fn a_client_gets_a_close_where_the_server_gives_no_answer() {
        let fails = [
            ("closes before it answers", Answer::Closes),
            (
                "resets its connection in the middle of its answer",
                Answer::Resets(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nhalf".to_vec()),
            ),
            (
                "sends a head that ends before its empty line",
                Answer::Gives {
                    bytes: b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n".to_vec(),
                    open: false,
                },
            ),
            (
                "sends interim heads past the bound of the heads of an answer",
                Answer::Gives {
                    bytes: interim_past_the_bound(),
                    open: false,
                },
            ),
            ("never answers", Answer::Never),
        ];
        for (what, fails) in fails {
            let clock = SimulatedClock::new(start());
            let first = fails.clone();
            let behind = Behind::start(&clock, move |count| {
                if count == 1 {
                    first.clone()
                } else {
                    usual(count)
                }
            });
            let proxy = Http::start_with(
                behind.address,
                Faults::default(),
                Dropped::Unavailable,
                Arc::new(clock),
                Waits {
                    answer: Duration::from_millis(500),
                    ..Waits::OF_A_PROXY
                },
            )
            .expect("a proxy");
            let failed = answer_of(
                send(&proxy, &post(b"first")),
                &format!("the request to a server that {what}"),
            );
            assert!(
                failed.is_empty(),
                "the client of a request to a server that {what} read {} bytes, {:?} first, where it reads a close and no byte",
                failed.len(),
                String::from_utf8_lossy(&failed[..failed.len().min(120)])
            );
            assert_eq!(
                behind
                    .next(&format!("the request to a server that {what}"))
                    .bytes,
                post(b"first"),
                "the server behind takes the request, and then {what}"
            );
            if matches!(fails, Answer::Never) {
                assert_eq!(
                    behind.held.recv_timeout(WAIT),
                    Ok(Held::Ended),
                    "the proxy did not end the connection of a server that never answers once its wait for an answer had passed"
                );
            }
            let next = answer_of(
                send(&proxy, &post(b"next")),
                &format!("the request after one to a server that {what}"),
            );
            assert!(
                next == answered(2),
                "the client of the request after one to a server that {what} read {:?}, where the proxy goes on and it gets the server's answer",
                String::from_utf8_lossy(&next)
            );
            assert_eq!(
                proxy.counted(),
                (2, 1),
                "the proxy took two requests and passed on the one that the server answered, where the server {what}"
            );
        }
    }

    /// A client gets the answer to the first delivery of its request alone, and the answer to
    /// each repeat is read and dropped: where the server gives the first delivery no answer and
    /// answers its repeat, the client reads a close and no byte.
    #[test]
    fn a_client_gets_the_answer_of_the_first_delivery_alone() {
        let clock = SimulatedClock::new(start());
        let behind = Behind::start(&clock, |count| {
            if count == 1 {
                Answer::Closes
            } else {
                usual(count)
            }
        });
        let proxy = Http::start(
            behind.address,
            Faults(BTreeMap::from([(1, Fault::Repeat(1))])),
            Dropped::Closed,
            Arc::new(clock),
        )
        .expect("a proxy");
        let answer = answer_of(send(&proxy, &post(b"repeated")), "the repeated request");
        assert!(
            answer.is_empty(),
            "the client of a request whose first delivery got no answer read {:?}, the answer to its repeat, where it gets the answer to its first delivery alone: a close and no byte",
            String::from_utf8_lossy(&answer)
        );
        for delivery in ["its first delivery", "its repeat"] {
            assert_eq!(
                behind
                    .next(&format!("the repeated request, {delivery}"))
                    .bytes,
                post(b"repeated"),
                "the server behind takes the repeated request, {delivery}"
            );
        }
        assert_eq!(
            proxy.counted(),
            (1, 1),
            "the proxy took one request and passed it on once, for the repeat that the server answered"
        );
    }

    /// The drop of the proxy ends the link at its own connection alone: a client that connected
    /// before the drop and closes with nothing sent while the proxy ends does not end the accept,
    /// and the request of a client that came after that one, and before the drop's own connection,
    /// is taken and answered. The test makes each of those orders sure, as a test that means an
    /// order does (the module doc, HTTP): it says that the proxy ends, as the drop does first, and
    /// then closes the side of the client that sent nothing; the other client connects once the
    /// proxy ended that connection, and the drop comes, with its own connection, once the proxy
    /// took the other client's request.
    #[test]
    fn every_connection_before_the_end_is_taken() {
        let clock = SimulatedClock::new(start());
        let behind = Behind::start(&clock, usual);
        let proxy = Http::start(
            behind.address,
            Faults::default(),
            Dropped::Closed,
            Arc::new(clock),
        )
        .expect("a proxy");
        let mut silent = TcpStream::connect_timeout(&proxy.address(), WAIT)
            .expect("a connection to the proxy that sends nothing");
        silent.set_read_timeout(Some(WAIT)).expect("a timeout");
        proxy.shared.ending.store(true, Ordering::SeqCst);
        silent
            .shutdown(Shutdown::Write)
            .expect("the client that sends nothing closes its side");
        let ended = silent.read(&mut [0; 1]);
        assert!(
            matches!(ended, Ok(0)),
            "the proxy, which ends, did not end the connection of a client that closed with nothing sent within {WAIT:?}: its read gave {ended:?}"
        );
        let client = send(&proxy, &post(b"before the end"));
        assert!(
            proxy.taken_within(1, WAIT),
            "the proxy, which ends, did not take within {WAIT:?} the request of a client that came after one that closed with nothing sent: the accept ended at that one"
        );
        let dropping = std::thread::spawn(move || drop(proxy));
        let answer = answer_of(client, "the request that came before the end");
        assert!(
            answer == answered(1),
            "the client that came before the drop's own connection, behind one that closed with nothing sent, read {:?}, where every connection that reached the proxy before that one is taken",
            String::from_utf8_lossy(&answer)
        );
        dropping.join().expect("the drop of the proxy");
        assert_eq!(
            behind.next("the request that came before the end").bytes,
            post(b"before the end"),
            "the server behind takes the request that came before the drop"
        );
    }

    /// An error of `accept` that does not pass, as where no handle is left, can come again at each
    /// look: the accept pauses the kit's tick after each before it looks again, so that it does
    /// not spin, and it ends at none of them while the proxy runs, only at the first that comes
    /// once the proxy ends.
    #[test]
    fn an_error_of_accept_that_does_not_pass_is_followed_by_a_pause() {
        const ERRORS: u32 = 20;
        let shared = Shared::default();
        let (send, _taken) = mpsc::channel();
        let mut looks = 0;
        let paced = Deadline::after(process::TICK * (ERRORS - 1));
        accept(
            || {
                looks += 1;
                if looks > ERRORS {
                    shared.ending.store(true, Ordering::SeqCst);
                }
                Err(io::Error::other("no handle is left"))
            },
            &send,
            &shared,
            WAIT,
        );
        assert_eq!(
            looks,
            ERRORS + 1,
            "the accept looked {looks} times, where it looks again after each of {ERRORS} errors that do not pass while the proxy runs, and ends at the first that comes once the proxy ends"
        );
        assert!(
            paced.passed(),
            "the accept looked {looks} times within {:?}, where it pauses the kit's tick of {:?} after each of {ERRORS} errors that do not pass",
            process::TICK * (ERRORS - 1),
            process::TICK
        );
    }

    /// A request is whole within its wait from the moment that the proxy took its connection,
    /// however its bytes trickle in: a client that sends a byte at a time, each well within that
    /// wait after the last, is cut off once the wait has passed, its request is no message, and
    /// the request of the next client is the first that the proxy takes.
    #[test]
    fn a_request_is_whole_within_its_wait() {
        let clock = SimulatedClock::new(start());
        let behind = Behind::start(&clock, usual);
        let wait = Duration::from_millis(300);
        let proxy = Http::start_with(
            behind.address,
            Faults::default(),
            Dropped::Closed,
            Arc::new(clock),
            Waits {
                request: wait,
                ..Waits::OF_A_PROXY
            },
        )
        .expect("a proxy");
        let request = post(b"trickles in");
        let mut slow =
            TcpStream::connect_timeout(&proxy.address(), WAIT).expect("a connection to the proxy");
        slow.set_nodelay(true).expect("no delay of small writes");
        let every = wait / 6;
        let mut sent = 0;
        while sent < request.len() && slow.write_all(&request[sent..=sent]).is_ok() {
            sent += 1;
            pause(every);
        }
        assert!(
            sent < request.len(),
            "the proxy took all {sent} bytes of a request that came a byte each {every:?}, for far longer than its wait of {wait:?}, where it cuts the client off once that wait has passed"
        );
        let next = answer_of(
            send(&proxy, &post(b"next")),
            "the request after one that trickled in",
        );
        assert!(
            next == answered(1),
            "the client after one that trickled in read {:?}, where it gets the server's first answer",
            String::from_utf8_lossy(&next)
        );
        assert_eq!(
            behind.next("the request after one that trickled in").bytes,
            post(b"next"),
            "the server behind takes the request after the one that trickled in, and never that one"
        );
        assert_eq!(
            proxy.counted(),
            (1, 1),
            "the proxy took one request: one that is not whole within its wait is no message"
        );
    }

    /// A connection to the proxy whose receive buffer is small, so that an answer of
    /// [`BODY_MOST`] bytes cannot wait whole in the buffers of its two sides.
    fn narrow_client(proxy: &Http) -> TcpStream {
        use socket2::{Domain, Socket, Type};
        let socket = Socket::new(Domain::IPV4, Type::STREAM, None).expect("a socket");
        socket
            .set_recv_buffer_size(4 * 1024)
            .expect("a small receive buffer");
        socket
            .connect_timeout(&proxy.address().into(), WAIT)
            .expect("a connection to the proxy");
        let client: TcpStream = socket.into();
        client.set_read_timeout(Some(WAIT)).expect("a timeout");
        client
    }

    /// A client that sends its request and never reads holds the proxy no longer than the wait for
    /// a client to take its answer, and the next client gets its answer. Where the buffers of the
    /// two sides take the whole answer, as those of Windows take one of [`BODY_MOST`] bytes, the
    /// client reads it whole when it reads at last; where they do not, as on Linux and macOS, the
    /// proxy ends its connection with a reset once the wait has passed, so that it reads a part of
    /// its answer and then an error. It never reads a part and then a clean end.
    #[test]
    fn a_client_that_never_reads_holds_the_proxy_no_longer_than_its_wait() {
        let clock = SimulatedClock::new(start());
        let mut large =
            format!("HTTP/1.1 200 OK\r\nContent-Length: {BODY_MOST}\r\nConnection: close\r\n\r\n")
                .into_bytes();
        large.resize(large.len() + BODY_MOST, b'x');
        let whole = large.len();
        let behind = Behind::start(&clock, move |count| {
            if count == 1 {
                Answer::Gives {
                    bytes: large.clone(),
                    open: false,
                }
            } else {
                usual(count)
            }
        });
        let proxy = Http::start_with(
            behind.address,
            Faults::default(),
            Dropped::Closed,
            Arc::new(clock),
            Waits {
                given: Duration::from_millis(500),
                ..Waits::OF_A_PROXY
            },
        )
        .expect("a proxy");
        let mut deaf = narrow_client(&proxy);
        deaf.write_all(&post(b"never reads"))
            .expect("the request sent");
        // The next request comes once the proxy took this one, so that this one is the first that
        // the server behind takes (the module doc, HTTP).
        assert!(
            proxy.taken_within(1, WAIT),
            "the proxy did not take the request of the client that never reads within {WAIT:?}"
        );
        let next = answer_of(
            send(&proxy, &post(b"next")),
            "the request after the one whose client never reads",
        );
        assert!(
            next == answered(2),
            "the client after one that never reads read {:?}, where it gets the server's answer once the proxy gave up on the one before",
            String::from_utf8_lossy(&next)
        );
        let mut read = Vec::new();
        let ended = deaf.read_to_end(&mut read);
        assert!(
            ended.is_err() || read.len() == whole,
            "the client that never read its answer of {whole} bytes read {} bytes and then a clean end, where it reads the whole answer or, where the proxy could not give it whole within its wait, a part and then the reset of its connection",
            read.len()
        );
    }

    /// A clock that moves on by a step each time it is read, so that a stall can end between two
    /// lines.
    struct Stepping {
        at: AtomicI64,
        step: i64,
    }

    impl Stepping {
        /// The time at which it stands, read without a step.
        fn stands(&self) -> i64 {
            self.at.load(Ordering::SeqCst)
        }
    }

    impl Clock for Stepping {
        fn now(&self) -> Timestamp {
            let at = self.at.fetch_add(self.step, Ordering::SeqCst);
            Timestamp::from_unix_millis(at).unwrap_or(Timestamp::MAX)
        }
    }

    /// A reader that gives at most `most` bytes at each read.
    struct Trickle {
        bytes: Vec<u8>,
        at: usize,
        most: usize,
    }

    impl Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let count = buf.len().min(self.most).min(self.bytes.len() - self.at);
            buf[..count].copy_from_slice(&self.bytes[self.at..self.at + count]);
            self.at += count;
            Ok(count)
        }
    }

    /// A writer that takes at most `most` bytes at each write, and notes for each byte the time at
    /// which the clock stood when it came.
    struct Narrow<'a> {
        bytes: Vec<u8>,
        times: Vec<i64>,
        most: usize,
        clock: &'a Stepping,
    }

    impl Write for Narrow<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            let count = buf.len().min(self.most);
            self.bytes.extend_from_slice(&buf[..count]);
            self.times
                .extend(std::iter::repeat_n(self.clock.stands(), count));
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Any fault.
    fn fault() -> impl Strategy<Value = Fault> {
        prop_oneof![
            Just(Fault::Pass),
            Just(Fault::Drop),
            (0..4_u8).prop_map(Fault::Repeat),
            (0..6_u8).prop_map(Fault::After),
            (0..3_000_u64).prop_map(Fault::Stall),
        ]
    }

    proptest! {
        #![proptest_config(config())]

        /// The lines that come out are the lines of the core, each whole and with its line feed
        /// and at the time of the play at which the core gives it, however the bytes are cut on
        /// the way in and on the way out; and a last line without its line feed comes last as it
        /// came. The link reads the clock once as each whole line comes, so a line that a stall
        /// holds comes with the first line that comes once the stall has ended, and not before.
        #[test]
        fn a_message_is_never_cut_or_joined_on_lines(
            lines in vec(vec(prop_oneof![Just(b'\r'), Just(b' '), Just(b'{'), any::<u8>()].prop_filter("no line feed", |byte| *byte != b'\n'), 0..30), 0..14),
            last in proptest::option::of(vec(any::<u8>().prop_filter("no line feed", |byte| *byte != b'\n'), 1..20)),
            faults in vec(proptest::option::of(fault()), 14),
            (into, out, step) in (1..9_usize, 1..9_usize, 0..900_i64),
        ) {
            let faults = Faults(
                faults
                    .into_iter()
                    .zip(1_u64..)
                    .filter_map(|(fault, number)| fault.map(|fault| (number, fault)))
                    .collect(),
            );
            let mut bytes = Vec::new();
            for line in &lines {
                bytes.extend_from_slice(line);
                bytes.push(b'\n');
            }
            bytes.extend(last.iter().flatten());
            let mut from = BufReader::with_capacity(into, Trickle { bytes, at: 0, most: into });
            let first = start().unix_millis();
            let clock = Stepping { at: AtomicI64::new(first), step };
            let mut to = Narrow { bytes: Vec::new(), times: Vec::new(), most: out, clock: &clock };
            let counted = Lines::carry(&mut from, &mut to, faults.clone(), &clock)
                .map_err(|error| TestCaseError::fail(format!("the lines were not carried: {error}")))?;
            // The core played at the times that the link read: each line taken at the reading of
            // its own, what that take gives written once the clock stands a step on, and what the
            // end gives written at the time where the clock stands last.
            let mut core = Core::new(faults.clone());
            let mut said: Vec<(Unit, i64)> = Vec::new();
            let mut at = first;
            for line in &lines {
                let mut unit = line.clone();
                unit.push(b'\n');
                let given = core.take(Unit(unit), at);
                at += step;
                said.extend(given.into_iter().map(|unit| (unit, at)));
            }
            said.extend(core.end().into_iter().map(|unit| (unit, at)));
            let whole = u64::from(last.is_some());
            prop_assert_eq!(
                counted,
                (lines.len() as u64 + whole, said.len() as u64 + whole),
                "Lines::carry counts each line that it took and each that it wrote"
            );
            let mut expected = Vec::new();
            let mut times = Vec::new();
            for (unit, at) in &said {
                expected.extend_from_slice(&unit.0);
                times.extend(std::iter::repeat_n(*at, unit.0.len()));
            }
            for byte in last.iter().flatten() {
                expected.push(*byte);
                times.push(at);
            }
            prop_assert!(
                to.bytes == expected,
                "Lines::carry wrote {} bytes where the core says {} under {:?}, and they differ from byte {:?}: a line is cut, joined or out of the order of the core in proxy/link.rs",
                to.bytes.len(),
                expected.len(),
                faults,
                to.bytes.iter().zip(&expected).position(|(wrote, said)| wrote != said)
            );
            let late = to.times.iter().zip(&times).position(|(wrote, said)| wrote != said);
            prop_assert!(
                late.is_none(),
                "Lines::carry wrote byte {:?} at {:?} ms of the play, where the core gives it at {:?} ms under {:?}, with a step of {} ms: a line that a stall holds comes with the first line that comes once the clock reached the end of the stall, and not before nor later (Lines::carry in proxy/link.rs)",
                late,
                late.map(|byte| to.times[byte] - first),
                late.map(|byte| times[byte] - first),
                faults,
                step
            );
        }
    }

    /// A reader that gives its bytes and then, in place of their end, an error of this kind.
    struct Breaks {
        bytes: Vec<u8>,
        at: usize,
        error: io::ErrorKind,
    }

    impl Read for Breaks {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.at == self.bytes.len() {
                return Err(io::Error::new(self.error, "the reader broke"));
            }
            let count = buf.len().min(self.bytes.len() - self.at);
            buf[..count].copy_from_slice(&self.bytes[self.at..self.at + count]);
            self.at += count;
            Ok(count)
        }
    }

    /// A last line without its line feed is written as it came, after every message, before an
    /// error of a read as at the end of what the link reads, and the error comes after it.
    #[test]
    fn a_last_line_before_an_error_is_written_as_at_the_end() {
        let bytes = b"one\ntwo\nthr".to_vec();
        let faults = Faults(BTreeMap::from([(1, Fault::After(5))]));
        let clock = SimulatedClock::new(start());
        let mut ended = Vec::new();
        let counted = Lines::carry(
            &mut BufReader::new(&bytes[..]),
            &mut ended,
            faults.clone(),
            &clock,
        )
        .expect("the lines carried to their end");
        assert!(
            counted == (3, 3) && ended == b"two\none\nthr",
            "Lines::carry counted {counted:?} and wrote {:?} at the end of what it reads, where it writes the line that the core holds and then the last line as it came",
            String::from_utf8_lossy(&ended)
        );
        let mut broke = Vec::new();
        let error = Lines::carry(
            &mut BufReader::new(Breaks {
                bytes,
                at: 0,
                error: io::ErrorKind::ConnectionReset,
            }),
            &mut broke,
            faults,
            &clock,
        )
        .expect_err("an error of the read");
        assert_eq!(
            error.kind(),
            io::ErrorKind::ConnectionReset,
            "Lines::carry gives the error of the read"
        );
        assert!(
            broke == ended,
            "Lines::carry wrote {:?} before an error of the read, where it writes what it writes at the end of what it reads, {:?}",
            String::from_utf8_lossy(&broke),
            String::from_utf8_lossy(&ended)
        );
    }

    /// A line is carried whole up to [`LINE_MOST`] bytes, its line feed among them. A longer one is
    /// an error, before which the link writes what the core holds and nothing of that line. The
    /// link reads no more of it than its bound, a byte, and what its reader holds in its buffer,
    /// so that a line that never ends ends the link and not its memory.
    #[test]
    fn a_line_past_its_bound_is_an_error() {
        let mut bytes = b"first\n".to_vec();
        bytes.resize(bytes.len() + LINE_MOST - 1, b'x');
        bytes.push(b'\n');
        // Twice the bound with no line feed: a link that reads a line with no bound reads it all.
        let long = 2 * LINE_MOST as u64;
        let mut from = BufReader::new((&bytes[..]).chain(io::repeat(b'y').take(long)));
        let mut to = Vec::new();
        let error = Lines::carry(
            &mut from,
            &mut to,
            Faults(BTreeMap::from([(1, Fault::After(5))])),
            &SimulatedClock::new(start()),
        )
        .expect_err(
            "Lines::carry ends with an error at a line longer than LINE_MOST, and not with its counts",
        );
        assert_eq!(
            error.kind(),
            io::ErrorKind::InvalidData,
            "Lines::carry gave {error}, where a line longer than LINE_MOST is no message that it can carry whole"
        );
        let read = long - from.get_ref().get_ref().1.limit();
        assert!(
            read <= LINE_MOST as u64 + 1 + from.capacity() as u64,
            "Lines::carry read {read} bytes of a line with no line feed, where it reads no more of it than LINE_MOST, a byte, and what its reader holds in its buffer"
        );
        assert!(
            to.len() == LINE_MOST + 6
                && to[..LINE_MOST] == bytes[6..6 + LINE_MOST]
                && to[LINE_MOST..] == *b"first\n",
            "Lines::carry wrote {} bytes before a line longer than LINE_MOST, where it writes the line of LINE_MOST bytes, then the line that the core holds, and nothing of the longer one",
            to.len()
        );
    }
}
