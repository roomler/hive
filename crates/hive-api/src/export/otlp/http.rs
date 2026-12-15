//! The post of a batch over HTTP/1.1, written by hand on a socket of the standard library.
//!
//! One connection for each post, closed after the answer (`Connection: close`), so no connection
//! is held between two passes. Every address that the host resolves to is tried in order, so a
//! name such as `localhost`, which resolves to `::1` first on some systems, reaches a collector
//! that listens on `127.0.0.1` alone. The answer is read up to its head, at most [`MOST_HEAD`]
//! bytes, and to [`super::MOST_ANSWER`] bytes of its body by its `Content-Length`; a body of the
//! encoding `chunked` is not read, since only its status matters.
//!
//! # Bounds
//!
//! Every wait of a post is cut in slices of [`SLICE`], by the timeouts of a socket or of a
//! channel, and between two slices the post looks whether the export stopped and whether its
//! deadline passed:
//!
//! - The name of the host is resolved on a short-lived thread, and each address is connected on
//!   another, whose answer the post awaits for at most [`CONNECT`] each.
//! - A write or a read gives up where nothing moved for [`IO`].
//! - The post as a whole ends at its deadline, [`MOST_POST`] after its start on the clock of
//!   Hive, so a collector that answers a byte at a time, or reads one, holds the export no longer.
//!
//! A post that a bound ended is an error of the kind `TimedOut`, which the export takes as a
//! collector that cannot be reached and says as `Behind`.
//!
//! # The stop
//!
//! The daemon stops the export with [`Stop::stop`], which refuses every later post and shuts the
//! socket of the post in flight. On Linux and macOS the shut socket wakes a read or a write that
//! waits, at once. On Windows it wakes neither, and a write that timed out leaves the socket of no
//! use, so there a write is made with the socket non-blocking, and where the collector takes
//! nothing the post waits a slice for its answer instead. A stop therefore ends a post within
//! [`SLICE`] and the time to shut its socket, on every system and in each of its steps. A thread
//! that still resolves or connects is left to end by itself, never joined, and what it gives then
//! is dropped.
//!
//! That is how long the stop of the daemon waits for a post in flight. It waits besides for what
//! is left of the pass in hand, whose later posts are refused at once, and a stop while the
//! export starts waits for [`Exporter::start`](super::super::Exporter::start) to read the whole
//! log.
//!
//! The socket is shared with the stop through an [`Arc`] and never cloned, since a clone of a
//! socket on Windows is inherited by every child process.

use core::fmt;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration as Wait;

use hive_core::clock::Clock;
use hive_core::time::{Duration, Timestamp};

use super::super::settings::{Endpoint, Header, HeaderValue};
use super::{Answer, MOST_ANSWER, Signal, Transport, VERSION};

/// The longest wait for the name of the host, and for a connection to each of its addresses.
pub const CONNECT: Wait = Wait::from_secs(5);

/// The longest wait in which a write or a read of a post moves nothing.
pub const IO: Wait = Wait::from_secs(30);

/// The longest post as a whole, on the clock of Hive: twice [`IO`].
pub const MOST_POST: Wait = Wait::from_secs(2 * IO.as_secs());

/// The slice of a wait, after which a post looks whether the export stopped and whether its
/// deadline passed.
pub const SLICE: Wait = Wait::from_millis(200);

/// The longest head of an answer that the export reads: its status line and its headers.
pub const MOST_HEAD: usize = 16 * 1024;

/// A transport to a collector over HTTP.
pub struct Http {
    endpoint: Endpoint,
    headers: Vec<Header>,
    clock: Arc<dyn Clock>,
    flight: Arc<Flight>,
}

impl fmt::Debug for Http {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Http")
            .field("endpoint", &self.endpoint)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

/// The post in flight, which a stop shuts.
#[derive(Debug, Default)]
struct Flight {
    stream: Mutex<Option<Arc<TcpStream>>>,
    stopped: AtomicBool,
}

impl Flight {
    /// Holds the socket of the post in flight, or none.
    fn hold(&self, stream: Option<Arc<TcpStream>>) {
        *self.stream.lock().unwrap_or_else(PoisonError::into_inner) = stream;
    }

    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }
}

/// What stops a transport from another thread.
#[derive(Clone, Debug)]
pub struct Stop {
    flight: Arc<Flight>,
}

impl Stop {
    /// Shuts the socket of the post in flight, if any, and refuses every later post.
    pub fn stop(&self) {
        // The flag is set before the socket is looked at, and a post holds its socket before it
        // looks at the flag, so a post that starts beside a stop sees one or the other.
        self.flight.stopped.store(true, Ordering::SeqCst);
        let flight = self
            .flight
            .stream
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(stream) = flight {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

impl Http {
    /// A transport to the endpoint, which sends the headers with every post and reads the
    /// deadline of each post on `clock`, the clock of Hive. A header given by a handle is not
    /// sent: the settings of phase 1 refuse it.
    pub fn new(endpoint: Endpoint, headers: Vec<Header>, clock: Arc<dyn Clock>) -> Self {
        Self {
            endpoint,
            headers,
            clock,
            flight: Arc::default(),
        }
    }

    /// What stops it.
    pub fn stop(&self) -> Stop {
        Stop {
            flight: Arc::clone(&self.flight),
        }
    }

    /// Connects, writes the post, and reads the bytes of its answer.
    fn exchanged(&self, watch: &Watch<'_>, signal: Signal, body: &[u8]) -> io::Result<Vec<u8>> {
        watch.look()?;
        let stream = Arc::new(connect(&self.endpoint, watch)?);
        self.flight.hold(Some(Arc::clone(&stream)));
        let exchanged = watch.look().and_then(|()| {
            exchange(
                &stream,
                &request(&self.endpoint, signal, &self.headers, body),
                watch,
            )
        });
        self.flight.hold(None);
        let _ = stream.shutdown(Shutdown::Both);
        exchanged
    }
}

impl Transport for Http {
    fn post(&mut self, signal: Signal, body: &[u8]) -> io::Result<Answer> {
        let watch = Watch::new(&self.flight, &*self.clock);
        match self.exchanged(&watch, signal, body) {
            Ok(bytes) => answer(&bytes).map_err(|NotHttp(why)| {
                if self.flight.stopped() {
                    stopped()
                } else {
                    io::Error::new(io::ErrorKind::InvalidData, why)
                }
            }),
            // A post that outlived a bound is no post that a stop ended.
            Err(error) if self.flight.stopped() && error.kind() != io::ErrorKind::TimedOut => {
                Err(stopped())
            }
            Err(error) => Err(error),
        }
    }
}

/// The error of a post that a stop ended or refused.
fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, "the export stopped")
}

/// What a post looks at between two slices of a wait: the stop, and its deadline.
struct Watch<'a> {
    flight: &'a Flight,
    clock: &'a dyn Clock,
    /// The end of the post on the clock of Hive; none where the clock stands within
    /// [`MOST_POST`] of the end of its range.
    deadline: Option<Timestamp>,
}

impl<'a> Watch<'a> {
    /// The watch of a post that starts now.
    fn new(flight: &'a Flight, clock: &'a dyn Clock) -> Self {
        let most = u64::try_from(MOST_POST.as_millis())
            .ok()
            .and_then(|millis| Duration::from_millis(millis).ok());
        Self {
            flight,
            clock,
            deadline: most.and_then(|most| clock.now().checked_add(most)),
        }
    }

    /// An error of the kind `Interrupted` where the export stopped, and of the kind `TimedOut`
    /// where the deadline passed.
    fn look(&self) -> io::Result<()> {
        if self.flight.stopped() {
            return Err(stopped());
        }
        if self
            .deadline
            .is_some_and(|deadline| self.clock.now() >= deadline)
        {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the post did not end within its bound",
            ));
        }
        Ok(())
    }
}

/// Does `work` on a short-lived thread, and awaits its answer in slices of [`SLICE`], giving up
/// after `most` with the error `late`. The stop and the deadline are looked at before the thread
/// starts, so no work starts after a stop, and after each slice before its bound, so a stop wins
/// over a bound that ends in the same slice. A thread whose answer is not
/// awaited is left to end by itself, never joined: what it gives then is dropped, and a socket
/// with it is closed.
fn aside<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
    watch: &Watch<'_>,
    most: Wait,
    late: &'static str,
) -> io::Result<T> {
    watch.look()?;
    let (give, answer) = mpsc::channel();
    thread::Builder::new()
        .name("hive-export-aside".to_owned())
        .spawn(move || {
            let _ = give.send(work());
        })?;
    let mut waited = Wait::ZERO;
    loop {
        match answer.recv_timeout(SLICE) {
            Ok(given) => return given,
            Err(RecvTimeoutError::Timeout) => {
                // The stop is looked at before the bound, so a stop that lands in the slice in
                // which the bound ends wins, and the post is not said to be behind.
                watch.look()?;
                waited += SLICE;
                if waited >= most {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, late));
                }
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::other("the thread aside ended with no answer"));
            }
        }
    }
}

/// The addresses of the host: an address as it is written, and a name as the system resolves it,
/// on a thread aside.
fn resolve(host: &str, port: u16, watch: &Watch<'_>) -> io::Result<Vec<SocketAddr>> {
    if let Ok(address) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(address, port)]);
    }
    let name = host.to_owned();
    aside(
        move || {
            (name.as_str(), port)
                .to_socket_addrs()
                .map(Iterator::collect)
        },
        watch,
        CONNECT,
        "the name of the host did not resolve within the bound of a connection",
    )
}

/// A connection to the endpoint: each address that its host resolves to, in order, until one
/// answers, as [`reach`] tries them.
fn connect(endpoint: &Endpoint, watch: &Watch<'_>) -> io::Result<TcpStream> {
    let host = endpoint
        .host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(&endpoint.host);
    let addresses = resolve(host, endpoint.port, watch)?;
    let stream = reach(addresses, watch, |address| {
        TcpStream::connect_timeout(&address, CONNECT)
    })?;
    stream.set_read_timeout(Some(SLICE))?;
    #[cfg(not(windows))]
    stream.set_write_timeout(Some(SLICE))?;
    // Each post is one write of the whole request: no delay is saved by holding it.
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// What `dial` reaches of the addresses, tried in order until one answers, each on a thread
/// aside that is awaited for at most [`CONNECT`]. The stop and the deadline are looked at before
/// each address, so an address that they cut short ends the post, and while each is tried.
fn reach<T: Send + 'static>(
    addresses: Vec<SocketAddr>,
    watch: &Watch<'_>,
    dial: impl Fn(SocketAddr) -> io::Result<T> + Clone + Send + 'static,
) -> io::Result<T> {
    let mut last = io::Error::new(io::ErrorKind::NotFound, "the host has no address");
    for address in addresses {
        let dial = dial.clone();
        match aside(
            move || dial(address),
            watch,
            CONNECT,
            "the address did not answer within the bound of a connection",
        ) {
            Ok(reached) => return Ok(reached),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Writes the request and reads the bytes of the answer, as far as [`wanted`] says. A read waits
/// in slices of [`SLICE`], and ends where the export stopped, where the deadline passed, or where
/// no byte came for [`IO`].
fn exchange(stream: &TcpStream, request: &[u8], watch: &Watch<'_>) -> io::Result<Vec<u8>> {
    send(stream, request, watch)?;
    let mut reader = stream;
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 8192];
    let mut idle = Wait::ZERO;
    loop {
        if let Some(length) = wanted(&bytes)
            && bytes.len() >= length
        {
            bytes.truncate(length);
            return Ok(bytes);
        }
        watch.look()?;
        match reader.read(&mut chunk) {
            Ok(0) => return Ok(bytes),
            Ok(read) => {
                bytes.extend_from_slice(&chunk[..read]);
                idle = Wait::ZERO;
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                watch.look()?;
                idle += SLICE;
                if idle >= IO {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "the collector sent nothing within the bound of a read",
                    ));
                }
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// What one slice of a write did.
enum Wrote {
    /// The socket took these bytes.
    Bytes(usize),
    /// The socket took nothing within the slice.
    Nothing,
    /// The collector answered, or closed, before it took the whole post: what it said is read.
    Answered,
}

/// Writes the request in the pieces that the socket takes, a slice at most each. The stop and the
/// deadline are looked at before each piece, and the write gives up where the socket took
/// nothing for [`IO`].
fn send(stream: &TcpStream, request: &[u8], watch: &Watch<'_>) -> io::Result<()> {
    let mut rest = request;
    let mut idle = Wait::ZERO;
    while !rest.is_empty() {
        watch.look()?;
        match write_slice(stream, rest)? {
            Wrote::Bytes(written) => {
                rest = &rest[written..];
                idle = Wait::ZERO;
            }
            Wrote::Nothing => {
                watch.look()?;
                idle += SLICE;
                if idle >= IO {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "the collector took nothing of the post within the bound of a write",
                    ));
                }
            }
            Wrote::Answered => return Ok(()),
        }
    }
    Ok(())
}

/// Writes what the socket takes of `bytes` within a slice, by the timeout of the socket. A shut
/// socket wakes the write at once.
#[cfg(not(windows))]
fn write_slice(stream: &TcpStream, bytes: &[u8]) -> io::Result<Wrote> {
    let mut writer = stream;
    match writer.write(bytes) {
        Ok(0) => Err(io::ErrorKind::WriteZero.into()),
        Ok(written) => Ok(Wrote::Bytes(written)),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ) =>
        {
            answered(stream, false)
        }
        Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(Wrote::Bytes(0)),
        Err(error) => Err(error),
    }
}

/// Writes what the socket takes of `bytes` at once, with the socket non-blocking: on Windows a
/// shut socket does not wake a write that waits, and a write that timed out leaves the socket of
/// no use. Where the socket takes nothing, the post waits a slice for an answer instead.
#[cfg(windows)]
fn write_slice(stream: &TcpStream, bytes: &[u8]) -> io::Result<Wrote> {
    stream.set_nonblocking(true)?;
    let mut writer = stream;
    let written = writer.write(bytes);
    stream.set_nonblocking(false)?;
    match written {
        Ok(0) => Err(io::ErrorKind::WriteZero.into()),
        Ok(written) => Ok(Wrote::Bytes(written)),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => answered(stream, true),
        Err(error) if error.kind() == io::ErrorKind::Interrupted => Ok(Wrote::Bytes(0)),
        Err(error) => Err(error),
    }
}

/// Whether the collector answered, or closed, while the socket took nothing of the post: a peek,
/// which waits a slice for it, by the timeout of the socket, where `wait`, and looks at once where
/// not.
fn answered(stream: &TcpStream, wait: bool) -> io::Result<Wrote> {
    if !wait {
        stream.set_nonblocking(true)?;
    }
    let peeked = stream.peek(&mut [0_u8; 1]);
    if !wait {
        stream.set_nonblocking(false)?;
    }
    match peeked {
        Ok(_) => Ok(Wrote::Answered),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(Wrote::Nothing)
        }
        Err(error) => Err(error),
    }
}

/// How many bytes of the answer are read: its head and as much of its body as [`answer`] keeps.
/// `None` while the head may still come; the bytes as they are where they can no longer be an
/// answer, which [`answer`] then says.
fn wanted(bytes: &[u8]) -> Option<usize> {
    match read_head(bytes) {
        Ok(head) => {
            let body = if head.chunked {
                0
            } else {
                head.length.unwrap_or(MOST_ANSWER).min(MOST_ANSWER)
            };
            Some(head.end.saturating_add(body))
        }
        Err(Unread::More(_)) => None,
        Err(Unread::Never(_)) => Some(bytes.len()),
    }
}

/// The bytes of a post: its line, `Host`, `Content-Type: application/json`, its length,
/// `Connection: close`, `User-Agent`, the person's headers, and the body.
///
/// A header given by a handle is left out, and so is a header whose name or value holds a line
/// break, which would end the head: the settings refuse both, so neither comes here from them.
pub fn request(endpoint: &Endpoint, signal: Signal, headers: &[Header], body: &[u8]) -> Vec<u8> {
    let mut head = format!(
        "POST {}{} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nUser-Agent: hive/{VERSION}\r\n",
        endpoint.path,
        signal.path(),
        endpoint.host,
        endpoint.port,
        body.len(),
    );
    for header in headers {
        let HeaderValue::Plain(value) = &header.value else {
            continue;
        };
        let breaks = |text: &str| text.contains(['\r', '\n']);
        if breaks(&header.name) || breaks(value) {
            continue;
        }
        head.push_str(&header.name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

/// Why the bytes of an answer are not an answer of HTTP/1.1.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotHttp(pub &'static str);

/// The head of an answer, as far as the export reads it.
struct Head {
    /// The status.
    status: u16,
    /// The wait that `Retry-After` asks for.
    retry_after: Option<Duration>,
    /// The length that `Content-Length` gives.
    length: Option<usize>,
    /// Whether the body has the encoding `chunked`.
    chunked: bool,
    /// Where the body starts.
    end: usize,
}

/// Why the bytes read so far are not the head of an answer.
enum Unread {
    /// More bytes may still make them one.
    More(NotHttp),
    /// No more bytes make them one.
    Never(NotHttp),
}

/// Reads the head of an answer: a status line of HTTP/1.0 or HTTP/1.1 and headers, ended by an
/// empty line, within [`MOST_HEAD`] bytes. A header line that is not a name and a value is passed
/// over.
///
/// Each whole interim head before it, of a status from 100 to 199, is passed over, as RFC 9110
/// asks of a client that asked for none: a collector, or a proxy before it, may send
/// `100 Continue` before the answer. A 101 switches the protocol, which the export never asks
/// for, and is no answer. The interim heads count towards [`MOST_HEAD`], so a collector that
/// sends nothing but interim heads is read no further than that.
fn head(bytes: &[u8]) -> Result<Head, NotHttp> {
    read_head(bytes).map_err(|(Unread::More(why) | Unread::Never(why))| why)
}

/// [`head`], which says besides whether more bytes may still make one.
fn read_head(bytes: &[u8]) -> Result<Head, Unread> {
    let mut start = 0;
    loop {
        let rest = &bytes[start..];
        let ends = |bytes: &[u8]| bytes.windows(4).any(|window| window == b"\r\n\r\n");
        let status = status(rest).map_err(|why| {
            if rest.len() < 12 && !ends(rest) && bytes.len() <= MOST_HEAD {
                Unread::More(why)
            } else {
                Unread::Never(why)
            }
        })?;
        let Some(end) = rest
            .windows(4)
            .take(MOST_HEAD.saturating_sub(start))
            .position(|window| window == b"\r\n\r\n")
        else {
            return Err(if bytes.len() > MOST_HEAD {
                Unread::Never(NotHttp(
                    "the head of the answer is longer than the export reads",
                ))
            } else {
                Unread::More(NotHttp("the head of the answer does not end"))
            });
        };
        match status {
            101 => {
                return Err(Unread::Never(NotHttp(
                    "the collector switched protocols, which the export never asks for",
                )));
            }
            100..=199 => start += end + 4,
            _ => return fields(status, &rest[..end], start + end + 4).map_err(Unread::Never),
        }
    }
}

/// The head of an answer of `status`, from the lines of its head after the status line, `lines`,
/// whose body starts at `end`.
fn fields(status: u16, lines: &[u8], end: usize) -> Result<Head, NotHttp> {
    let mut head = Head {
        status,
        retry_after: None,
        length: None,
        chunked: false,
        end,
    };
    for line in lines.split(|&byte| byte == b'\n').skip(1) {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let Some(colon) = line.iter().position(|&byte| byte == b':') else {
            continue;
        };
        let name = &line[..colon];
        let value = String::from_utf8_lossy(&line[colon + 1..]);
        let value = value.trim();
        if name.eq_ignore_ascii_case(b"content-length") {
            let length = value
                .parse()
                .map_err(|_| NotHttp("the length of the answer is not a number"))?;
            head.length = Some(length);
        } else if name.eq_ignore_ascii_case(b"transfer-encoding") {
            head.chunked = value.to_ascii_lowercase().contains("chunked");
        } else if name.eq_ignore_ascii_case(b"retry-after") {
            head.retry_after = retry_after(value);
        }
    }
    Ok(head)
}

/// The status of the status line: `HTTP/1.x`, a space, three digits, and a reason or none.
fn status(bytes: &[u8]) -> Result<u16, NotHttp> {
    let refused = NotHttp("the answer has no status line of HTTP/1.1");
    let line = bytes.get(..12).ok_or(refused.clone())?;
    let version_and_space =
        line.starts_with(b"HTTP/1.") && line[7].is_ascii_digit() && line[8] == b' ';
    let digits = &line[9..12];
    if !version_and_space || !digits.iter().all(u8::is_ascii_digit) {
        return Err(refused);
    }
    if !matches!(bytes.get(12), None | Some(b' ' | b'\r')) {
        return Err(refused);
    }
    Ok(digits
        .iter()
        .fold(0, |status, digit| status * 10 + u16::from(digit - b'0')))
}

/// The wait of `Retry-After` in whole seconds. The form of a date is not read: the backoff of the
/// export then holds alone.
fn retry_after(value: &str) -> Option<Duration> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let seconds: u64 = value.parse().ok()?;
    Duration::from_millis(seconds.checked_mul(1000)?).ok()
}

/// Reads an answer: its status, its header `Retry-After` in seconds, and its body as far as
/// `Content-Length` and [`super::MOST_ANSWER`] allow. Without `Content-Length` the body is what
/// follows the head, up to the same bound; a body of the encoding `chunked` is left empty.
pub fn answer(bytes: &[u8]) -> Result<Answer, NotHttp> {
    let head = head(bytes)?;
    let rest = &bytes[head.end..];
    let body = if head.chunked {
        &[][..]
    } else {
        let length = head
            .length
            .unwrap_or(rest.len())
            .min(MOST_ANSWER)
            .min(rest.len());
        &rest[..length]
    };
    Ok(Answer {
        status: head.status,
        retry_after: head.retry_after,
        body: body.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use hive_core::clock::SimulatedClock;

    use super::*;

    fn clock() -> SimulatedClock {
        SimulatedClock::new(Timestamp::from_unix_millis(1_765_000_000_000).expect("a time"))
    }

    fn endpoint(path: &str) -> Endpoint {
        Endpoint {
            host: "collector.example".to_owned(),
            port: 4318,
            path: path.to_owned(),
        }
    }

    fn plain(name: &str, value: &str) -> Header {
        Header {
            name: name.to_owned(),
            value: HeaderValue::Plain(value.to_owned()),
        }
    }

    fn text(bytes: &[u8]) -> &str {
        core::str::from_utf8(bytes).expect("the head of a post is text")
    }

    #[test]
    fn the_bytes_of_a_post_name_the_path_the_length_and_every_header() {
        let body = br#"{"resourceSpans":[]}"#;
        let headers = [plain("x-scope", "team-a"), plain("x-tenant", "blue")];
        let bytes = request(&endpoint("/otlp"), Signal::Traces, &headers, body);
        let expected = format!(
            "POST /otlp/v1/traces HTTP/1.1\r\nHost: collector.example:4318\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nUser-Agent: hive/{VERSION}\r\nx-scope: team-a\r\nx-tenant: blue\r\n\r\n{}",
            body.len(),
            text(body),
        );
        assert_eq!(text(&bytes), expected);

        let bytes = request(&endpoint(""), Signal::Metrics, &[], b"{}");
        assert!(text(&bytes).starts_with("POST /v1/metrics HTTP/1.1\r\n"));
        assert!(text(&bytes).contains("\r\nContent-Length: 2\r\n"));
        assert!(text(&bytes).ends_with("\r\n\r\n{}"));
    }

    #[test]
    fn a_header_that_would_break_the_head_or_names_a_handle_is_not_written() {
        let handle = Header {
            name: "authorization".to_owned(),
            value: HeaderValue::Handle(
                hive_core::handle::Handle::try_from("vault:otel/token".to_owned())
                    .expect("a handle"),
            ),
        };
        let headers = [
            handle,
            plain("x-one", "a\r\nx-injected: b"),
            plain("x-two\n", "c"),
            plain("x-kept", "d"),
        ];
        let bytes = request(&endpoint(""), Signal::Traces, &headers, b"");
        let head = text(&bytes);
        assert!(!head.contains("authorization"));
        assert!(!head.contains("x-injected"));
        assert!(!head.contains("x-two"));
        assert!(head.contains("\r\nx-kept: d\r\n"));
    }

    #[test]
    fn an_answer_is_read_to_its_status_its_retry_after_and_its_bounded_body() {
        let read = answer(
            b"HTTP/1.1 503 Service Unavailable\r\nRetry-After: 7\r\nContent-Length: 5\r\n\r\nbusy!and more",
        )
        .expect("an answer");
        assert_eq!(read.status, 503);
        assert_eq!(read.retry_after, Duration::from_millis(7000).ok());
        assert_eq!(read.body, b"busy!", "the body ends at its length");

        let read = answer(b"HTTP/1.0 200\r\ncontent-length:2\r\n\r\n{}").expect("an answer");
        assert_eq!((read.status, read.body.as_slice()), (200, &b"{}"[..]));
        assert_eq!(read.retry_after, None);

        let read = answer(b"HTTP/1.1 200 OK\r\n\r\n{\"partialSuccess\":{}}").expect("an answer");
        assert_eq!(
            read.body, b"{\"partialSuccess\":{}}",
            "without a length the body is what follows the head"
        );

        let read = answer(
            b"HTTP/1.1 429 Too Many Requests\r\nRetry-After: Wed, 21 Oct 2026 07:28:00 GMT\r\n\r\n",
        )
        .expect("an answer");
        assert_eq!(read.retry_after, None, "a date in Retry-After is not read");

        let read =
            answer(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n")
                .expect("an answer");
        assert!(read.body.is_empty(), "a chunked body is not read");

        let mut long = b"HTTP/1.1 400 Bad Request\r\nContent-Length: 100000\r\n\r\n".to_vec();
        long.resize(long.len() + 100_000, b'x');
        let read = answer(&long).expect("an answer");
        assert_eq!(
            read.body.len(),
            MOST_ANSWER,
            "the body is read to its bound"
        );

        let mut wide = b"HTTP/1.1 200 OK\r\nx-padding: ".to_vec();
        wide.resize(wide.len() + MOST_HEAD, b'p');
        wide.extend_from_slice(b"\r\n\r\n");
        assert!(answer(&wide).is_err(), "a head longer than its bound");
    }

    #[test]
    fn an_answer_without_a_status_line_is_not_http() {
        for bytes in [
            &b""[..],
            b"HTTP/1.1",
            b"SSH-2.0-server\r\n\r\n",
            b"<html><body>refused</body></html>",
            b"HTTP/2 200\r\n\r\n",
            b"HTTP/1.1 20 OK\r\n\r\n",
            b"HTTP/1.1 2000 OK\r\n\r\n",
            b"http/1.1 200 OK\r\n\r\n",
        ] {
            assert!(
                answer(bytes).is_err(),
                "{:?}",
                String::from_utf8_lossy(bytes)
            );
        }
        assert_eq!(
            answer(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n"),
            Err(NotHttp("the head of the answer does not end"))
        );
        assert_eq!(
            answer(b"HTTP/1.1 200 OK\r\nContent-Length: two\r\n\r\n{}"),
            Err(NotHttp("the length of the answer is not a number"))
        );
    }

    #[test]
    fn the_bytes_read_of_an_answer_stop_at_its_length() {
        assert_eq!(wanted(b"HTTP/1.1 200 OK\r\nContent-Le"), None);
        let head = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n";
        assert_eq!(wanted(head), Some(head.len() + 2));
        let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
        assert_eq!(wanted(chunked), Some(chunked.len()));
        let open = b"HTTP/1.1 200 OK\r\n\r\n";
        assert_eq!(wanted(open), Some(open.len() + MOST_ANSWER));
        let garbage = b"SSH-2.0-server\r\n";
        assert_eq!(
            wanted(garbage),
            Some(garbage.len()),
            "no more is read of what is not HTTP"
        );
        let bad = b"HTTP/1.1 200 OK\r\nContent-Length: two\r\n\r\n";
        assert_eq!(wanted(bad), Some(bad.len()));
    }

    #[test]
    fn an_interim_head_is_passed_over_and_a_switch_of_protocol_is_no_answer() {
        let read =
            answer(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                .expect("an answer after an interim head");
        assert_eq!((read.status, read.body.as_slice()), (200, &b"{}"[..]));
        let read = answer(
            b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early Hints\r\nLink: </a>\r\n\r\nHTTP/1.1 503 Busy\r\nRetry-After: 7\r\nContent-Length: 0\r\n\r\n",
        )
        .expect("an answer after two interim heads");
        assert_eq!(
            (read.status, read.retry_after),
            (503, Duration::from_millis(7000).ok()),
            "the headers are those of the answer, not of an interim head"
        );
        let switched = b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: h2c\r\n\r\n";
        assert_eq!(
            answer(switched),
            Err(NotHttp(
                "the collector switched protocols, which the export never asks for"
            ))
        );
        assert_eq!(
            wanted(switched),
            Some(switched.len()),
            "no more is read after a 101"
        );

        let interim = b"HTTP/1.1 100 Continue\r\n\r\n";
        assert_eq!(wanted(interim), None, "the answer is still to come");
        let mut started = interim.to_vec();
        started.extend_from_slice(b"HTTP/1.1 2");
        assert_eq!(wanted(&started), None, "the answer has begun");
        let whole = b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n";
        assert_eq!(wanted(whole), Some(whole.len() + 2));

        let mut endless = Vec::new();
        while endless.len() <= MOST_HEAD {
            endless.extend_from_slice(interim);
        }
        assert_eq!(
            wanted(&endless),
            Some(endless.len()),
            "interim heads count towards the bound of the head"
        );
        assert!(answer(&endless).is_err());
    }

    #[test]
    fn a_stopped_transport_refuses_every_post() {
        let mut http = Http::new(endpoint(""), Vec::new(), Arc::new(clock()));
        http.stop().stop();
        let error = http
            .post(Signal::Traces, b"{}")
            .expect_err("a stopped transport posts nothing");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    /// A stop ends the wait for a thread aside, such as the lookup of a name that hangs, within a
    /// slice, and leaves the thread to end by itself.
    #[test]
    fn a_stop_ends_the_wait_for_a_thread_aside_and_leaves_it() {
        let flight = Arc::new(Flight::default());
        let stop = Stop {
            flight: Arc::clone(&flight),
        };
        let clock = clock();
        let watch = Watch::new(&flight, &clock);
        let (began, begun) = mpsc::channel();
        let (hold, held) = mpsc::channel::<()>();
        let stopping = thread::spawn(move || {
            if begun.recv().is_ok() {
                stop.stop();
            }
        });
        let waited = aside(
            move || {
                let _ = began.send(());
                let _ = held.recv();
                Ok(())
            },
            &watch,
            IO,
            "no answer within the bound",
        );
        let error = waited.expect_err("the stop ends the wait");
        assert_eq!(
            error.kind(),
            io::ErrorKind::Interrupted,
            "the stop ended the wait, not its bound: {error}"
        );
        drop(hold);
        stopping.join().expect("the stop");
    }

    /// A stop while an address is tried ends the post within a slice, and no later address is
    /// tried: the connection waits on a thread aside, and the stop is looked at before each
    /// address.
    #[test]
    fn a_stop_while_an_address_is_tried_ends_the_post_and_tries_no_other() {
        let flight = Arc::new(Flight::default());
        let stop = Stop {
            flight: Arc::clone(&flight),
        };
        let dialled = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (dialling, begun) = mpsc::channel();
        let (hold, held) = mpsc::channel::<()>();
        let held = Arc::new(Mutex::new(held));
        let dial = {
            let dialled = Arc::clone(&dialled);
            move |_: SocketAddr| -> io::Result<()> {
                dialled.fetch_add(1, Ordering::SeqCst);
                let _ = dialling.clone().send(());
                // A connection that hangs until the test ends.
                let _ = held.lock().unwrap_or_else(PoisonError::into_inner).recv();
                Ok(())
            }
        };
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let clock = clock();
            let watch = Watch::new(&flight, &clock);
            let addresses = vec![
                SocketAddr::from(([127, 0, 0, 1], 4318)),
                SocketAddr::from(([127, 0, 0, 2], 4318)),
            ];
            let _ = ended.send(reach(addresses, &watch, dial).map_err(|error| error.kind()));
        });
        begun.recv_timeout(IO).expect("the first address is tried");
        stop.stop();
        let reached = end
            .recv_timeout(IO / 2)
            .expect("the stop ended the post before the bound of a connection");
        drop(hold);
        assert_eq!(reached, Err(io::ErrorKind::Interrupted));
        assert_eq!(
            dialled.load(Ordering::SeqCst),
            1,
            "no other address is tried"
        );
    }

    /// A stop that lands in the slice in which the bound of a thread aside ends wins: the wait
    /// ends as stopped, and not as a bound that ended, which the export would say as `Behind`.
    #[test]
    fn a_stop_in_the_slice_in_which_a_bound_ends_wins() {
        let flight = Arc::new(Flight::default());
        let stop = Stop {
            flight: Arc::clone(&flight),
        };
        let clock = clock();
        let watch = Watch::new(&flight, &clock);
        let (hold, held) = mpsc::channel::<()>();
        // The work stops the export once it runs, within the one slice of its bound, and then
        // hangs until the test ends.
        let error = aside(
            move || {
                stop.stop();
                held.recv().map_err(io::Error::other)
            },
            &watch,
            SLICE,
            "no answer within the bound",
        )
        .expect_err("no answer within the bound");
        drop(hold);
        assert_eq!(
            error.kind(),
            io::ErrorKind::Interrupted,
            "the stop wins over the bound that ends in its slice: {error}"
        );
    }

    /// No thread aside starts after a stop: the work is dropped where it is, and never runs.
    #[test]
    fn no_thread_aside_starts_after_a_stop() {
        let flight = Flight::default();
        flight.stopped.store(true, Ordering::SeqCst);
        let clock = clock();
        let watch = Watch::new(&flight, &clock);
        let (kept, alive) = mpsc::channel::<()>();
        let (hold, held) = mpsc::channel::<()>();
        let error = aside(
            move || {
                let _kept = kept;
                held.recv().map_err(io::Error::other)
            },
            &watch,
            IO,
            "no answer within the bound",
        )
        .expect_err("a stopped watch starts nothing");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert_eq!(
            alive.try_recv(),
            Err(mpsc::TryRecvError::Disconnected),
            "the work was dropped, and no thread holds it"
        );
        drop(hold);
    }

    /// A thread aside is awaited no longer than its bound, nor past the deadline of the post, and
    /// an answer that comes is taken.
    #[test]
    fn a_thread_aside_is_awaited_within_its_bound_and_the_deadline() {
        let flight = Flight::default();
        let clock = clock();
        let watch = Watch::new(&flight, &clock);
        let (hold, held) = mpsc::channel::<()>();
        let late = aside(
            move || held.recv().map_err(io::Error::other),
            &watch,
            SLICE,
            "no answer within the bound",
        )
        .expect_err("no answer within a slice");
        assert_eq!(
            (late.kind(), late.to_string()),
            (
                io::ErrorKind::TimedOut,
                "no answer within the bound".to_owned()
            )
        );
        let most = u64::try_from(MOST_POST.as_millis()).expect("a minute");
        clock.advance(Duration::from_millis(most).expect("a minute"));
        let (still, unheld) = mpsc::channel::<()>();
        let past = aside(
            move || unheld.recv().map_err(io::Error::other),
            &watch,
            IO,
            "no answer within the bound",
        )
        .expect_err("the deadline passed");
        assert_eq!(past.kind(), io::ErrorKind::TimedOut);
        assert_eq!(past.to_string(), "the post did not end within its bound");
        drop((hold, still));
        let fresh = Watch::new(&flight, &clock);
        assert_eq!(
            aside(|| Ok(7), &fresh, IO, "no answer within the bound").ok(),
            Some(7)
        );
        assert_eq!(
            resolve("127.0.0.1", 4318, &fresh).ok(),
            Some(vec![SocketAddr::from(([127, 0, 0, 1], 4318))]),
            "an address is not looked up"
        );
    }
}
