//! A client of HTTP/1.1 on std, for the checks of a server of the API: it sends a request exactly
//! as it is given, reads a whole answer by its framing, and reads the frames of a stream one by
//! one.
//!
//! An answer is framed as HTTP/1.1 frames it: by `Transfer-Encoding: chunked`, which the client
//! decodes, else by `Content-Length`, which it reads exactly, else up to the close of the
//! connection. An answer to `HEAD` has no body, whatever its head says. A stream is read through
//! the same decoding as a whole answer ([`body_of`]), so that a server that sends its stream in
//! chunks is read as one that does not.
//!
//! # No port of the client's machine is left waiting
//!
//! The side of a connection that closes it first keeps its place for minutes afterwards
//! (`TIME_WAIT`). On a client that place is a port of the ephemeral range of its machine. A check
//! opens thousands of connections, and when its client closed each first, three checks at once
//! took every ephemeral port of a Windows machine, 16,384 of them: every connection that any
//! program of that machine made then failed for minutes. So the client never ends a connection
//! with a close of its own while the server still holds it, whatever the server does.
//!
//! - **A request** says `Connection: close`, and after the answer [`ask_within`] waits within its
//!   bound for the server to close the connection, as an HTTP/1.1 server does once it answered
//!   such a request (RFC 9112, 9.6). The place then waits on the server's side.
//! - **A stream** does not end by itself, so the client ends it with a reset: it sets the linger of
//!   the socket to zero and closes it, sends no byte and waits for nothing. A reset leaves no place
//!   waiting on either side.
//!
//! Both are held by one type, [`Connection`]: it is the one owner of its socket, which the watch
//! and the reader of a stream hold only weakly, and a connection dropped before its client read
//! the server's close ends with a reset at that drop. So a stream ends with a reset when the
//! client lets it go and not when the watch does, and a server that does not close after its
//! answer fails its case and leaves no port waiting either.
//!
//! # Every wait is bounded
//!
//! A read waits at most the wait of its request, and the whole of a connection that
//! [`ask_within`] or [`open`] makes is held to that wait by the watch ([`watch`]): a thread that
//! waits on a condition with a timeout, a tick at a time, as the reaper of the mock does, reads no
//! clock, and shuts down a connection that is open longer than its wait. So a server that sends a
//! byte now and then holds a client no longer than one that sends nothing. Every read is bounded
//! in bytes as well: the head of an answer by [`HEAD_MOST`], a body and each frame of a stream by
//! [`ANSWER_MOST`]. A wait that ends so is an error of the kind `TimedOut` that says what did not
//! come.
//!
//! Two bounds so hold one wait, the timeout of the read under way and the watch, and either may
//! end it first: a system may let the timeout of a socket run late, and the watch counts ticks.
//! The shutdown of the watch ends the read under way as the close of a server would, with no
//! byte. So a reader of a connection ([`Kept`]) gives an end that the watch made as a wait that
//! ran out, and never as the end of what the server sent: the error of a wait names the same part
//! of the answer whichever bound ended it.

use std::io::{self, BufRead, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Once, OnceLock, Weak};
use std::time::Duration as Wait;

use hive_api::contract::live::{CONTENT_TYPE, LineEnds, LineStep};

/// An answer as a client reads it.
#[derive(Debug)]
pub(crate) struct Answer {
    /// The status.
    pub status: u16,
    /// The headers, by name and value, in their order.
    pub headers: Vec<(String, String)>,
    /// The body.
    pub body: Vec<u8>,
}

impl Answer {
    /// The values of the header `name`, in any case.
    pub(crate) fn header(&self, name: &str) -> Vec<&str> {
        values(&self.headers, name)
    }
}

/// The values of the header `name` among `headers`, in any case.
fn values<'a>(headers: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    headers
        .iter()
        .filter(|(given, _)| given.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
        .collect()
}

/// Whether the one `Content-Type` among `headers` is the media type `want`: its type and subtype
/// compared in any case, and its parameters, such as `; charset=utf-8`, passed over. The one
/// reading of a `Content-Type` of the client and of the check.
pub(crate) fn is_media(headers: &[(String, String)], want: &str) -> bool {
    match values(headers, "content-type").as_slice() {
        [given] => given
            .split(';')
            .next()
            .is_some_and(|media| media.trim().eq_ignore_ascii_case(want)),
        _ => false,
    }
}

/// How long a client waits for a server to answer: long enough for a slow machine, and bounded,
/// so that a server that never answers fails a check and does not hang it.
pub(crate) const CLIENT_WAIT: Wait = Wait::from_secs(60);

/// The most bytes of a body, and of a frame of a stream, that the client reads, so that a server
/// that sends without end fails a check and does not fill the memory of the client.
pub(crate) const ANSWER_MOST: u64 = 16 * 1024 * 1024;

/// The most bytes of the head of an answer that the client reads.
pub(crate) const HEAD_MOST: u64 = 64 * 1024;

/// The tick of the watch: it shuts a connection down within one tick after its wait.
const TICK: Wait = Wait::from_millis(100);

/// Sends one request as it is given, with no header added but `Content-Length` where it has a body
/// or is a `POST` and no `Transfer-Encoding` is given, and `Connection: close`: a case of the door
/// sends no `Host` where it means none, and one with `Transfer-Encoding` frames its body itself.
/// Its reads and writes wait at most [`CLIENT_WAIT`] each, and no watch holds the whole connection.
#[cfg(test)]
pub(crate) fn send(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> io::Result<TcpStream> {
    send_within(address, method, target, headers, body, CLIENT_WAIT)
}

/// Sends one request as [`send`] does, each read and write waiting at most `wait`.
fn send_within(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
    wait: Wait,
) -> io::Result<TcpStream> {
    let mut stream = TcpStream::connect(address)?;
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(wait))?;
    let mut head = format!("{method} {target} HTTP/1.1\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    let framed = headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("transfer-encoding"));
    if !framed && (!body.is_empty() || method == "POST") {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("Connection: close\r\n\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()?;
    Ok(stream)
}

/// Sends one request and reads its whole answer by its framing, and then waits for the server to
/// close the connection, all within [`CLIENT_WAIT`]. A stream, which never ends, is read up to its
/// head and ended by the client with a reset, with no body.
#[cfg(test)]
pub(crate) fn ask(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> io::Result<Answer> {
    ask_within(address, method, target, headers, body, CLIENT_WAIT)
}

/// Asks as [`ask`] does, the whole connection held to `wait` by the watch.
pub(crate) fn ask_within(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
    wait: Wait,
) -> io::Result<Answer> {
    let connection = Connection::new(
        send_within(address, method, target, headers, body, wait).map_err(no_answer)?,
        wait,
    );
    // A stream is ended with a reset when the connection is dropped, at the end of this function.
    answer_of(&connection, method, wait)
}

/// Reads the answer to the request of `method` that `connection` sent: its head, its body by its
/// framing, and the close of the server after it. The first part that does not come within the
/// wait of the connection is the error, said with `wait`, and it is the same part whichever bound
/// ended the wait (the module doc, Every wait is bounded). Of a stream it reads the head alone.
fn answer_of(connection: &Connection, method: &str, wait: Wait) -> io::Result<Answer> {
    let watched = connection.watched();
    let mut reader = io::BufReader::new(connection.reader());
    let (status, headers) = read_head(&mut reader)
        .map_err(|error| headless(waited(error, watched, wait, "the head of the answer")))?;
    let mut body = Vec::new();
    if !is_media(&headers, CONTENT_TYPE) {
        if method != "HEAD" {
            body_of(&mut reader, &headers)
                .and_then(|framed| framed.take(ANSWER_MOST).read_to_end(&mut body))
                .map_err(|error| waited(error, watched, wait, "the body of the answer"))?;
        }
        closes(&mut reader).map_err(|error| {
            waited(
                error,
                watched,
                wait,
                "the close of the connection after the answer, which an HTTP/1.1 server makes once it answered a request that says Connection: close,",
            )
        })?;
    }
    Ok(Answer {
        status,
        headers,
        body,
    })
}

/// The error of a request to which the server gave no head at all: the request could not be sent,
/// or the connection was closed or reset before a whole head came. A check takes it as it takes a
/// wait that ran out ([`gave_no_answer`]).
#[derive(Debug)]
struct NoAnswer(io::Error);

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the server gave no answer: {}", self.0)
    }
}

impl std::error::Error for NoAnswer {}

/// The error said as [`NoAnswer`], of its own kind.
fn no_answer(error: io::Error) -> io::Error {
    io::Error::new(error.kind(), NoAnswer(error))
}

/// The error of a read of a head: [`NoAnswer`] where the server closed or reset the connection
/// before a whole head came, else as it is.
fn headless(error: io::Error) -> io::Error {
    if error.kind() == io::ErrorKind::UnexpectedEof || gone(&error) {
        no_answer(error)
    } else {
        error
    }
}

/// Whether an error of [`ask_within`] or [`open`] says that the server gave no head at all.
pub(crate) fn gave_no_answer(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<NoAnswer>())
}

/// Waits for the server to close the connection after its answer. An end or a reset is the close;
/// a byte is more than the answer that its framing gave.
fn closes(reader: &mut impl Read) -> io::Result<()> {
    let mut byte = [0; 1];
    match reader.read(&mut byte) {
        Ok(0) => Ok(()),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the server sends more after the answer that its framing gives",
        )),
        Err(error) if gone(&error) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Whether an error of a read says that the server reset the connection.
fn gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
    )
}

/// A connection of the client, under the watch, as the module doc says under "No port of the
/// client's machine is left waiting". It is the one owner of its socket: the watch and the readers
/// that [`Connection::reader`] gives hold it weakly, so that the socket closes when the connection
/// is dropped. Dropped before a read saw the server close it, it ends with a reset.
pub(crate) struct Connection {
    socket: Arc<TcpStream>,
    /// Set by a read of the connection that saw the server close it: an end or a reset.
    closed: Arc<AtomicBool>,
    watched: Watched,
}

impl Connection {
    /// The connection of a socket that sent its request, put under the watch for `wait`.
    fn new(socket: TcpStream, wait: Wait) -> Self {
        let socket = Arc::new(socket);
        let watched = watch(&socket, wait);
        Self {
            socket,
            closed: Arc::new(AtomicBool::new(false)),
            watched,
        }
    }

    /// A reader of the connection, which notes a close of the server that it reads.
    pub(crate) fn reader(&self) -> Kept {
        Kept {
            socket: Arc::downgrade(&self.socket),
            closed: Arc::clone(&self.closed),
            spent: Arc::clone(&self.watched.spent),
        }
    }

    /// The socket, whose read timeout a reader may shorten.
    pub(crate) fn socket(&self) -> &TcpStream {
        &self.socket
    }

    /// The watch of the connection.
    pub(crate) fn watched(&self) -> &Watched {
        &self.watched
    }

    /// Whether a read saw the server close the connection.
    pub(crate) fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// Waits within `wait` for the server to close the connection after an answer that the client
    /// read only in part, passing over what comes meanwhile. A close that does not come is an error
    /// of the kind `TimedOut` that says so, and the connection then ends with a reset when it is
    /// dropped.
    pub(crate) fn await_close(&self, wait: Wait) -> io::Result<()> {
        let part = "the close of the connection after the answer,";
        let _ = self.socket.set_read_timeout(Some(wait));
        let mut reader = self.reader();
        let mut rest = [0; 4096];
        loop {
            match reader.read(&mut rest) {
                Ok(0) if self.closed() => return Ok(()),
                Ok(_) if !self.watched.spent() => {}
                Ok(_) => {
                    return Err(waited(
                        io::Error::from(io::ErrorKind::TimedOut),
                        &self.watched,
                        wait,
                        part,
                    ));
                }
                Err(error) if gone(&error) => return Ok(()),
                Err(error) => return Err(waited(error, &self.watched, wait, part)),
            }
        }
    }
}

impl Drop for Connection {
    /// Ends the connection. Where no read saw the server close it, the linger of the socket is set
    /// to zero first, so that its close is a reset and leaves no port of this machine waiting: a
    /// stream, which the client ends, and a connection whose server did not close after its answer.
    /// The socket closes as this ends, since the watch and the readers hold it weakly.
    fn drop(&mut self) {
        if !self.closed() {
            let _ = socket2::SockRef::from(&*self.socket).set_linger(Some(Wait::ZERO));
        }
    }
}

/// A stream as [`open`] opens it: its status and headers, its body through the decoding of its
/// framing, and its connection. Dropped, it ends the stream with a reset.
pub(crate) struct Opened {
    /// The status.
    pub status: u16,
    /// The headers, by name and value, in their order.
    pub headers: Vec<(String, String)>,
    /// The body, decoded by its framing.
    pub reader: Box<dyn BufRead>,
    /// The connection.
    pub connection: Connection,
}

/// Asks for a stream, `GET target`, and reads its head, the whole connection held to `wait` by the
/// watch. The client ends the stream by dropping it, with a reset.
pub(crate) fn open(
    address: &str,
    target: &str,
    headers: &[(&str, String)],
    wait: Wait,
) -> io::Result<Opened> {
    let connection = Connection::new(
        send_within(address, "GET", target, headers, b"", wait).map_err(no_answer)?,
        wait,
    );
    let mut reader = io::BufReader::new(connection.reader());
    let (status, headers) = read_head(&mut reader).map_err(|error| {
        headless(waited(
            error,
            connection.watched(),
            wait,
            "the head of the stream",
        ))
    })?;
    let reader = body_of(reader, &headers)?;
    Ok(Opened {
        status,
        headers,
        reader,
        connection,
    })
}

/// A reader of a [`Connection`], which holds its socket weakly, so that a timeout set on the
/// socket holds for it and the socket closes with the connection. A read that sees the server
/// close the connection, by an end or a reset, notes it. Once the watch shut the connection down,
/// a read that gives no byte is the wait that ran out, an error of the kind `TimedOut`, whatever
/// the socket gave: the end that the shutdown makes is not the server's, and no caller is left to
/// tell the two apart (the module doc, Every wait is bounded).
pub(crate) struct Kept {
    socket: Weak<TcpStream>,
    closed: Arc<AtomicBool>,
    spent: Arc<AtomicBool>,
}

impl Read for Kept {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let Some(socket) = self.socket.upgrade() else {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                "the connection of this reader was dropped",
            ));
        };
        let read = Read::read(&mut &*socket, buf);
        let (nothing, ended) = match &read {
            Ok(0) => (!buf.is_empty(), !buf.is_empty()),
            Ok(_) => (false, false),
            Err(error) => (true, gone(error)),
        };
        if nothing && self.spent.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the watch shut the connection down at the end of its wait",
            ));
        }
        if ended {
            self.closed.store(true, Ordering::SeqCst);
        }
        read
    }
}

/// The error of a read whose wait ended, the watch having shut the connection down or one read
/// having waited the whole wait, said as what did not come within `wait`; any other error as it
/// is.
pub(crate) fn waited(error: io::Error, watched: &Watched, wait: Wait, part: &str) -> io::Error {
    let ended = watched.spent()
        || matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        );
    if ended {
        io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{part} did not come within {wait:?}"),
        )
    } else {
        error
    }
}

/// A connection under the watch, shut down once it is open longer than its wait. The watch holds
/// its socket weakly, so that the socket closes when its client drops it and not when the watch
/// lets it go.
struct Held {
    number: u64,
    socket: Weak<TcpStream>,
    ticks: u32,
    most: u32,
    spent: Arc<AtomicBool>,
}

/// What the watch holds: the number of the last connection, and the connections.
#[derive(Default)]
struct Holding {
    numbered: u64,
    held: Vec<Held>,
}

/// The watch of the connections of the clients of a process.
#[derive(Default)]
struct Watch {
    holding: Mutex<Holding>,
    /// Signalled when the first connection comes under the watch.
    changed: Condvar,
}

impl Watch {
    fn lock(&self) -> MutexGuard<'_, Holding> {
        self.holding
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Counts a tick for every connection under the watch and shuts down each that is open longer
    /// than its wait. It waits on its condition, with no timeout while it holds nothing and for a
    /// whole tick while it holds a connection, and reads no clock.
    fn run(&self) {
        let mut holding = self.lock();
        loop {
            holding = self
                .changed
                .wait_while(holding, |holding| holding.held.is_empty())
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            holding = self
                .changed
                .wait_timeout_while(holding, TICK, |_| true)
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .0;
            for held in &mut holding.held {
                held.ticks = held.ticks.saturating_add(1);
                if held.ticks > held.most
                    && !held.spent.swap(true, Ordering::SeqCst)
                    && let Some(socket) = held.socket.upgrade()
                {
                    let _ = socket.shutdown(Shutdown::Both);
                }
            }
        }
    }
}

/// The one watch of the process, its thread started with it.
fn the_watch() -> &'static Watch {
    static WATCH: OnceLock<Watch> = OnceLock::new();
    static STARTED: Once = Once::new();
    let watch: &'static Watch = WATCH.get_or_init(Watch::default);
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("client-watch".to_owned())
            .spawn(move || watch.run());
    });
    watch
}

/// A connection under the watch, until this is dropped.
pub(crate) struct Watched {
    number: u64,
    spent: Arc<AtomicBool>,
}

impl Watched {
    /// Whether the watch shut the connection down at the end of its wait.
    pub(crate) fn spent(&self) -> bool {
        self.spent.load(Ordering::SeqCst)
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let number = self.number;
        the_watch().lock().held.retain(|held| held.number != number);
    }
}

/// Puts a connection under the watch, which shuts it down once it is open longer than `wait`:
/// between `wait` and one [`TICK`] more.
pub(crate) fn watch(socket: &Arc<TcpStream>, wait: Wait) -> Watched {
    let socket = Arc::downgrade(socket);
    let most = u32::try_from(wait.as_millis() / TICK.as_millis()).unwrap_or(u32::MAX);
    let spent = Arc::new(AtomicBool::new(false));
    let watch = the_watch();
    let mut holding = watch.lock();
    let first = holding.held.is_empty();
    holding.numbered += 1;
    let number = holding.numbered;
    holding.held.push(Held {
        number,
        socket,
        ticks: 0,
        most,
        spent: Arc::clone(&spent),
    });
    drop(holding);
    if first {
        watch.changed.notify_all();
    }
    Watched { number, spent }
}

/// Lets `wait` pass on a condition that nothing signals, as the watch does between its ticks: the
/// client reads no clock and does not sleep.
pub(crate) fn pause(wait: Wait) {
    let lock = Mutex::new(());
    let held = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let _ = Condvar::new().wait_timeout_while(held, wait, |()| true);
}

/// The body of an answer whose head was read from `reader`, decoded by its framing: chunks, a
/// length, or the rest of the connection. A stream is read through it as well.
pub(crate) fn body_of<'a, R: BufRead + 'a>(
    reader: R,
    headers: &[(String, String)],
) -> io::Result<Box<dyn BufRead + 'a>> {
    let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_owned());
    let codings = values(headers, "transfer-encoding");
    let lengths = values(headers, "content-length");
    match (codings.as_slice(), lengths.as_slice()) {
        ([], []) => Ok(Box::new(reader)),
        ([], [length]) => {
            let length: u64 = length
                .parse()
                .map_err(|_| bad("the Content-Length of the answer is no whole number"))?;
            Ok(Box::new(reader.take(length)))
        }
        ([coding], []) if coding.eq_ignore_ascii_case("chunked") => {
            Ok(Box::new(io::BufReader::new(Chunks {
                inner: reader,
                left: 0,
                done: false,
            })))
        }
        _ => Err(bad(
            "the answer is framed by one Content-Length or by Transfer-Encoding: chunked, and never by both",
        )),
    }
}

/// The longest line of a chunk's size that the client reads, with its extension and its line end.
const CHUNK_LINE_MOST: u64 = 1024;

/// The most bytes of the trailer section of a body in chunks that the client reads and drops.
const TRAILER_MOST: u64 = 4 * 1024;

/// A body sent in chunks, read as the bytes that the chunks carry. It passes over an extension
/// after a chunk's size (RFC 9112, 7.1.1) and reads and drops a trailer section (7.1.2), as the
/// mock does of a request.
struct Chunks<R> {
    inner: R,
    /// The bytes left of the chunk under way.
    left: u64,
    /// Whether the last chunk came.
    done: bool,
}

impl<R: BufRead> Read for Chunks<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_owned());
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        if self.left == 0 {
            let mut line = String::new();
            (&mut self.inner)
                .take(CHUNK_LINE_MOST)
                .read_line(&mut line)?;
            if !line.ends_with('\n') {
                return Err(bad(
                    "a line of a chunk's size of the answer is longer than 1024 bytes, or the answer ends within it",
                ));
            }
            let digits = line.trim_end().split(';').next().unwrap_or_default().trim();
            let size = u64::from_str_radix(digits, 16)
                .map_err(|_| bad("a chunk of the answer has no size"))?;
            if size == 0 {
                self.done = true;
                let mut trailer = (&mut self.inner).take(TRAILER_MOST);
                loop {
                    let mut line = String::new();
                    trailer.read_line(&mut line)?;
                    if line == "\r\n" || line == "\n" {
                        return Ok(0);
                    }
                    if !line.ends_with('\n') {
                        return Err(bad(
                            "the trailer section of the answer is longer than 4096 bytes, or the answer ends within it",
                        ));
                    }
                }
            }
            self.left = size;
        }
        let most = usize::try_from(self.left)
            .unwrap_or(usize::MAX)
            .min(buf.len());
        let read = self.inner.read(&mut buf[..most])?;
        if read == 0 {
            return Err(bad("the answer ends within a chunk"));
        }
        self.left -= read as u64;
        if self.left == 0 {
            let mut end = [0; 2];
            self.inner.read_exact(&mut end)?;
            if &end != b"\r\n" {
                return Err(bad("a chunk of the answer does not end with a line end"));
            }
        }
        Ok(read)
    }
}

/// Reads the head of an answer, at most [`HEAD_MOST`] bytes: its status and its headers.
pub(crate) fn read_head(reader: &mut impl BufRead) -> io::Result<(u16, Vec<(String, String)>)> {
    let bad = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_owned());
    let mut head = Read::take(&mut *reader, HEAD_MOST);
    let mut line = String::new();
    head.read_line(&mut line)?;
    if line.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "the server closed the connection before the head of the answer",
        ));
    }
    let status = line
        .strip_prefix("HTTP/1.1 ")
        .and_then(|rest| rest.get(..3))
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| bad("an answer starts with HTTP/1.1 and a status"))?;
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 {
            return Err(if head.limit() == 0 {
                bad("the head of the answer is longer than HEAD_MOST bytes")
            } else {
                io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "the server closed the connection within the head of the answer",
                )
            });
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            return Ok((status, headers));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| bad("a header of the answer has no colon"))?;
        headers.push((name.to_owned(), value.trim().to_owned()));
    }
}

/// Reads the text of the next frame of a stream, up to the empty line that ends it, or `None`
/// where the server closed the stream. Its lines are split by the splitter of the contract,
/// [`LineEnds`], at a line feed, a return with a line feed, and a return alone, and given each with
/// a line feed, the frame with the empty line after it. The line ends before its first line are
/// passed over. A frame is at most [`ANSWER_MOST`] bytes.
pub(crate) fn next_frame(reader: &mut impl BufRead) -> io::Result<Option<String>> {
    let mut ends = LineEnds::default();
    let mut frame = Vec::new();
    let mut line = Vec::new();
    let mut taken: u64 = 0;
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(None);
        }
        let mut used = 0;
        let mut ended = false;
        for byte in buffer {
            used += 1;
            match ends.step(*byte) {
                LineStep::Byte => line.push(*byte),
                LineStep::Passed => {}
                LineStep::End if line.is_empty() => {
                    if !frame.is_empty() {
                        ended = true;
                        break;
                    }
                }
                LineStep::End => {
                    frame.append(&mut line);
                    frame.push(b'\n');
                }
            }
        }
        reader.consume(used);
        taken += used as u64;
        if ended {
            frame.push(b'\n');
            return String::from_utf8(frame).map(Some).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "a frame of the stream is no UTF-8",
                )
            });
        }
        if taken > ANSWER_MOST {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a frame of the stream is longer than ANSWER_MOST bytes",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::mpsc;

    use super::*;

    /// What the server of a test read after its answer, while it still held the connection: the
    /// count of bytes, or the kind of the error.
    type After = Result<usize, io::ErrorKind>;

    /// A server of one answer, on a thread: it reads the head of a request, sends `answer`, and
    /// then reads on until the client closes or until `held` passes. It gives what that read gave:
    /// `Ok(0)` where the client closed the connection in the usual way while the server still
    /// held it, the kind `ConnectionReset` where it reset it, and a timeout where it left it open.
    fn one_answer(answer: &'static [u8], held: Wait) -> (String, mpsc::Receiver<After>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        let address = listener
            .local_addr()
            .expect("the address of the listener")
            .to_string();
        let (told, tell) = mpsc::channel();
        std::thread::spawn(move || {
            let Ok((mut connection, _)) = listener.accept() else {
                return;
            };
            let mut head = Vec::new();
            let mut byte = [0; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match connection.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            let _ = connection.write_all(answer);
            let _ = connection.set_read_timeout(Some(held));
            // The client sends nothing more: a read that ends before `held` is its end.
            let _ = told.send(connection.read(&mut byte).map_err(|error| error.kind()));
        });
        (address, tell)
    }

    /// Whether the server of a test read nothing but a timeout after its answer: the client left
    /// the connection to it.
    fn left_open(after: After) -> bool {
        matches!(
            after,
            Err(io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
        )
    }

    #[test]
    fn the_client_waits_for_the_server_to_close_after_its_answer() {
        let held = Wait::from_millis(500);
        let (address, tell) = one_answer(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", held);
        let answer = ask_within(&address, "GET", "/", &[], b"", Wait::from_secs(20))
            .unwrap_or_else(|why| {
                panic!("the answer of a server that closes in time reads: {why}")
            });
        assert_eq!(answer.body, b"ok", "the body of the answer");
        let after = tell
            .recv_timeout(CLIENT_WAIT)
            .expect("the server of the test tells who closed");
        assert!(
            left_open(after),
            "the client ended the connection after the answer while the server still held it, its server read {after:?}: ask_within in mock_api/client.rs waits for the server to close after its answer, so that the TIME_WAIT of each request lies on the port of the server and not on an ephemeral port of the client (the module doc of client.rs, No port of the client's machine is left waiting)"
        );
    }

    #[test]
    fn the_client_passes_over_a_chunk_extension_and_drops_a_trailer_section() {
        let (address, _tell) = one_answer(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1;name=\"a value that is longer than the sixty-four bytes of a line of a size\"\r\no\r\n1;more\r\nk\r\n0;last\r\nX-Sum: 1\r\nX-More: 2\r\n\r\n",
            Wait::from_millis(200),
        );
        let answer = ask_within(&address, "GET", "/", &[], b"", Wait::from_secs(20))
            .unwrap_or_else(|why| {
                panic!(
                    "an answer in chunks with extensions and a trailer section does not read: {why}. The client passes over a chunk extension (RFC 9112, 7.1.1) and reads and drops a trailer section (7.1.2): Chunks in mock_api/client.rs"
                )
            });
        assert_eq!(
            answer.body, b"ok",
            "the body of an answer in chunks with extensions and a trailer section"
        );
    }

    #[test]
    fn the_client_ends_a_stream_with_a_reset_and_sends_nothing() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        let address = listener
            .local_addr()
            .expect("the address of the listener")
            .to_string();
        let (told, tell) = mpsc::channel();
        std::thread::spawn(move || {
            let Ok((mut connection, _)) = listener.accept() else {
                return;
            };
            let mut head = Vec::new();
            let mut byte = [0; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match connection.read(&mut byte) {
                    Ok(1) => head.push(byte[0]),
                    _ => break,
                }
            }
            let _ = connection.write_all(
                format!("HTTP/1.1 200 OK\r\nContent-Type: {CONTENT_TYPE}\r\n\r\nretry: 1000\n\n")
                    .as_bytes(),
            );
            let _ = connection.set_read_timeout(Some(CLIENT_WAIT));
            // The first thing that the client sends ends the stream: a byte, its close or a reset.
            let sent = connection.read(&mut byte).map_err(|error| error.kind());
            let _ = told.send(sent);
        });
        let wait = Wait::from_secs(20);
        let opened = open(&address, "/", &[], wait).expect("the stream of the test opens");
        drop(opened);
        let sent = tell
            .recv_timeout(CLIENT_WAIT)
            .expect("the server of the test tells what the client sent");
        assert_eq!(
            sent,
            Err(io::ErrorKind::ConnectionReset),
            "the server of a stream that its client let go reads {sent:?}, where the client ends a stream with a reset at once and sends no byte: Ok(0) is a close in the usual way, which leaves a port of the client's machine waiting, Ok(1) a byte, and a timeout a reset that did not go out. Drop of Connection in mock_api/client.rs sets the linger of the socket to zero, and the watch and the readers hold the socket weakly (the module doc of client.rs)"
        );
    }

    #[test]
    fn a_server_that_holds_the_connection_after_its_answer_fails_within_the_wait_and_is_reset() {
        let (address, tell) = one_answer(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
            CLIENT_WAIT,
        );
        let wait = Wait::from_millis(300);
        let error = ask_within(&address, "GET", "/", &[], b"", wait)
            .expect_err("a server that holds the connection after its answer fails the ask");
        assert!(
            error.kind() == io::ErrorKind::TimedOut && error.to_string().contains("the close"),
            "a server that holds the connection after its answer gives {error:?}, where the ask ends within its wait and says that the close did not come: closes() and waited() in mock_api/client.rs"
        );
        let after = tell
            .recv_timeout(CLIENT_WAIT)
            .expect("the server of the test tells how the client ended");
        assert_eq!(
            after,
            Err(io::ErrorKind::ConnectionReset),
            "the client ended a connection whose server held it after the answer by {after:?}, where it resets it, so that no port of its machine is left waiting: Drop of Connection in mock_api/client.rs"
        );
    }

    /// Which of the two bounds of a wait ends it. The other is [`CLIENT_WAIT`], far behind it.
    #[derive(Clone, Copy, Debug)]
    enum First {
        /// The timeout of the read under way.
        Timeout,
        /// The watch.
        Watch,
    }

    /// Asks the server of a test with a wait that `first` ends, and says what came of it.
    fn asked_until(address: &str, first: First, wait: Wait) -> String {
        let (timeout, watch) = match first {
            First::Timeout => (wait, CLIENT_WAIT),
            First::Watch => (CLIENT_WAIT, wait),
        };
        let asked = send_within(address, "GET", "/", &[], b"", timeout)
            .and_then(|socket| answer_of(&Connection::new(socket, watch), "GET", wait));
        match asked {
            Ok(answer) => format!("an answer of {}", answer.status),
            Err(error) => format!("{:?}: {error}", error.kind()),
        }
    }

    #[test]
    fn a_wait_that_ran_out_names_the_same_part_of_the_answer_whichever_bound_ended_it() {
        // What a server sends before it holds the connection, and the part that does not come.
        let parts: [(&'static [u8], &str); 5] = [
            (b"", "the head of the answer"),
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nok",
                "the body of the answer",
            ),
            (
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nok",
                "the body of the answer",
            ),
            (b"HTTP/1.1 200 OK\r\n\r\nok", "the body of the answer"),
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
                "the close of the connection after the answer",
            ),
        ];
        let wait = Wait::from_millis(300);
        // Each ask runs on a thread of its own against a server of its own, so that the test takes
        // one wait and not ten.
        std::thread::scope(|scope| {
            let asked: Vec<_> = parts
                .iter()
                .map(|&(sent, part)| {
                    let by = |first: First| {
                        scope.spawn(move || {
                            let (address, _tell) = one_answer(sent, CLIENT_WAIT);
                            asked_until(&address, first, wait)
                        })
                    };
                    (sent, part, by(First::Timeout), by(First::Watch))
                })
                .collect();
            for (sent, part, by_timeout, by_watch) in asked {
                let by_timeout = by_timeout.join().expect("the ask that its timeout ends");
                let by_watch = by_watch.join().expect("the ask that the watch ends");
                let says = |said: &str| {
                    said.starts_with(&format!("TimedOut: {part}"))
                        && said.ends_with(&format!("did not come within {wait:?}"))
                };
                assert!(
                    says(&by_timeout) && by_watch == by_timeout,
                    "a server that sends {:?} and then holds the connection gives {by_timeout:?} where the timeout of the read ends the wait, and {by_watch:?} where the watch does, where both say that {part} did not come within {wait:?}: Kept::read in mock_api/client.rs gives an end that the watch made as a wait that ran out, and never as the end of what the server sent (the module doc of client.rs, Every wait is bounded)",
                    String::from_utf8_lossy(sent)
                );
            }
        });
    }

    #[test]
    fn a_server_that_sends_a_byte_now_and_then_is_cut_at_the_end_of_the_wait() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        let address = listener
            .local_addr()
            .expect("the address of the listener")
            .to_string();
        let (stop, stopped) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            let Ok((mut connection, _)) = listener.accept() else {
                return;
            };
            let _ = connection.write_all(b"HTTP/1.1 200 OK\r\nX-Slow: ");
            // One byte of a header every 100 ms, shorter than the wait of each read, until the
            // test ends: the channel is the timer, since no code sleeps.
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                stopped.recv_timeout(Wait::from_millis(100))
            {
                if connection.write_all(b"x").is_err() {
                    return;
                }
            }
        });
        let wait = Wait::from_millis(500);
        // The ask runs on a thread of its own, so that a client that the trickle holds fails this
        // test at its bound and does not hold it for HEAD_MOST bytes.
        let (asked, answered) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = asked.send(ask_within(&address, "GET", "/", &[], b"", wait));
        });
        let ended = answered.recv_timeout(Wait::from_secs(20));
        drop(stop);
        let error = ended
            .unwrap_or_else(|_| {
                panic!(
                    "a server that sends a byte of its head now and then holds the client past 20s, where the watch shuts the connection down at the end of its wait of {wait:?}: watch() in mock_api/client.rs"
                )
            })
            .expect_err("a server that never ends its head fails the ask");
        assert!(
            error.kind() == io::ErrorKind::TimedOut,
            "a server that sends a byte of its head now and then gives {error:?}, where the watch shuts the connection down at the end of its wait: watch() in mock_api/client.rs"
        );
    }
}
