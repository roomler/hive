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
//! - **A kept connection** ([`Keeping`], below) ends as a stream does, with a reset when the
//!   client lets it go, or as a request does, with the server's close after an answer that says
//!   `Connection: close`.
//!
//! Both are held by one type, [`Connection`]: it is the one owner of its socket, which the reader
//! of a stream holds only weakly and the watch does not hold at all, and a connection dropped
//! before its client read the server's close ends with a reset at that drop. So a stream ends with
//! a reset when the client lets it go and not when the watch ends its wait, and a server that does
//! not close after its answer fails its case and leaves no port waiting either.
//!
//! # Every wait is bounded
//!
//! A connect waits at most the wait of its request, and one whose wait ran out is an error of the
//! kind `TimedOut` that says that the connection did not come within it ([`connect_within`]), as
//! a read says what did not come. So a request whose wait runs out says the same whether the
//! connect or a read used it up, as a busy machine decides.
//! A read waits at most the wait of its request, by the timeout of its socket, which is set before
//! the request is sent. The whole of a connection that [`ask_within`] or [`open`] makes, from the
//! moment its request is sent, is held to that wait as well, by the watch ([`watch`]): a thread
//! that waits on a condition with a timeout, a tick at a time, as the reaper of the mock does,
//! reads no clock, and marks a connection that is open longer than its wait. A reader of a
//! connection ([`Kept`]) looks at the mark before each read, and does not read a marked
//! connection: that read is a wait that ran out. So a server that sends a byte now and then holds
//! a client at the most for the wait of the connection, two ticks of the watch and the wait of one
//! read, and one that sends nothing for the wait of one read. The watch counts that bound in its
//! ticks: a busy machine lets each tick run late, as it lets every timeout, and so lets the mark
//! come later by as much in all, and never sooner.
//! Every read is bounded in bytes as well: the head of an answer by [`HEAD_MOST`], a body and each
//! frame of a stream by [`ANSWER_MOST`]. A wait that ends so is an error of the kind `TimedOut`
//! that says what did not come.
//!
//! Two bounds so hold one wait, the timeout of the read under way and the mark of the watch, and
//! either may come first: a system lets a timeout run late, and the watch counts ticks. One party
//! notices both, the reader: the mark before a read, and the timeout as the end of that read. No
//! other code of the client or of the check reads the mark. So neither what the client says nor
//! what it sends depends on which came first.
//!
//! - **What it says.** The error of a wait names the part of the answer that did not come,
//!   whichever bound ended it ([`waited`]).
//! - **What it sends.** Nothing. The watch holds no socket, so the connection ends on the wire
//!   where its client drops it, with a reset, whichever bound ended the wait.
//!
//! The watch does not end the read under way, and a change that makes it do so by a shutdown of
//! the socket brings back what the client was mended of. A shutdown of both sides sends a close of
//! the client's own while the server still holds the connection, wherever the tick of the watch
//! comes before the drop: its server read a close in the one order and a reset alone in the other.
//! A shutdown of the reading side alone sends nothing by itself, and did something else on each of
//! the two systems that it was measured on. On Linux it ends the read under way, and bytes that
//! come later are still read. On Windows no shutdown ends a read under way, and a byte that comes
//! later makes the system reset the connection.
//!
//! A read whose wait ran out is the last read of its connection. The reader notes a read that
//! ran out, and a read of that connection after it is the wait that ran out again and does not
//! read the socket, whatever its caller does next: so nothing waits in short steps and reads on.
//! Windows says of a socket whose read timed out that its state is not known and that it is to be
//! closed (the page on `SO_RCVTIMEO` of its sockets). Measured on a busy machine, it gave the
//! error of a read that is still under way, 997, for 4 of 109,520 reads whose timeout ran out.
//! [`ran_out`] takes that error for the timeout that it is.
//!
//! # The connection that a check keeps
//!
//! A place in `TIME_WAIT` lies on the machine of both sides of the loopback, and the check of a
//! server asks thousands of requests: one connection for each made the ports in `TIME_WAIT` of
//! the machine rise by as many with every run, and a machine that ran many runs at once had no
//! free port left. So the check asks through a client that keeps its connection, [`Keeping`], as
//! HTTP/1.1 lets a client do (RFC 9112, 9.3). Its requests do not say `Connection: close`, and it
//! keeps the connection for the next request after an answer framed by its length or in chunks
//! that does not say `Connection: close`. After an answer that says it, it waits for the server's
//! close as after a request that says it. An answer framed by the close of the connection, and a
//! stream, end it as they end it for [`ask_within`]. A request whose case frames its body itself,
//! by a `Transfer-Encoding` of its own, is asked as [`ask_within`] asks it, on a connection of
//! its own that says `Connection: close`, since its server may read its body otherwise than the
//! case wants. So a check opens a connection for its first request, for each request after an
//! answer that ended its connection, and for each stream.
//!
//! Before it asks on a kept connection, the client looks at what waits on it, without waiting: a
//! close or a reset of the server is a connection that the server closed while it was kept, and
//! the request goes on a new connection; a byte is more than the answer before it, which its
//! framing ended, and fails the request with an error that names the request of that answer. So a
//! server that sends more after an answer fails the check whenever the byte comes, with the
//! answer that it followed, as it fails the proof of the nonce of the answer after it.
//!
//! A server may still close a kept connection while the client is about to ask on it (the module
//! doc of `door.rs`, The request as a whole). So a request whose sending failed on a kept
//! connection, which no server read whole, is asked again once, on a new connection. A request
//! that was sent, and to which the connection closed or reset before any byte of an answer came,
//! is asked again once on a new connection where its method is idempotent (RFC 9110, 9.2.2), as
//! `GET`, and fails where it is not: the client never sends a `POST` twice, since a server may
//! have acted on it. Every other failure stands, and so does each on a new connection, so a
//! server that closes a connection unanswered fails as before. The watch holds each request on a
//! kept connection to its wait anew, and a connection that the watch marked while it was kept is
//! not asked on again.

use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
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
/// that sends without end fails a check and does not fill the memory of the client. A longer body or
/// frame is an error of the kind `InvalidData` that says it is longer than this bound.
pub(crate) const ANSWER_MOST: u64 = 16 * 1024 * 1024;

/// The most bytes of the head of an answer that the client reads.
pub(crate) const HEAD_MOST: u64 = 64 * 1024;

/// The tick of the watch, which counts in whole ticks how long a connection is open ([`watch`]).
const TICK: Wait = Wait::from_millis(100);

/// The whole ticks that hold `wait`, one at the least.
fn ticks(wait: Wait) -> u32 {
    u32::try_from(wait.as_millis().div_ceil(TICK.as_millis()))
        .unwrap_or(u32::MAX)
        .max(1)
}

/// Sends one request as it is given, with no header added but `Content-Length` where it has a body
/// or is a `POST` and no `Transfer-Encoding` is given, and `Connection: close`: a case of the door
/// sends no `Host` where it means none, and one with `Transfer-Encoding` frames its body itself.
/// Its reads and writes wait at most [`CLIENT_WAIT`] each, and no watch holds the whole connection.
///
/// A request that could not be sent whole is an error, whatever the server sent before it ended
/// the connection. A server that answers before it has read its whole request reads on, or closes
/// its sending side and lingers, before it closes (RFC 9112, 9.6): a close with bytes unread is a
/// reset on the wire. It fails a write of the client that is still under way, on Windows and Linux
/// as measured and on macOS by its sources, and on Windows it takes the answer that waited with
/// it: measured, bytes that came before a reset are lost there and read on Linux. The mock reads
/// on.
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

/// Connects to `address` within `wait`, a millisecond at the least, trying each address that it
/// names in turn. A connect whose wait ran out says that the connection did not come within it
/// ([`waited`]), as a read whose wait ran out says what did not come. A server whose listener
/// takes no more connections is a wait like any other: Linux drops the request of a connection
/// that the full queue of a listener has no room for, and tries it again for minutes where nothing
/// bounds the connect. On Windows a connect to such a listener and one to a closed port both run
/// longer than a wait of 300 ms, as measured, where Linux refuses the second at once. A busy
/// machine may take longer than a millisecond for any connect.
///
/// The connection sends without delay (`TCP_NODELAY`), so that no part of a request waits on the
/// acknowledgement of the part before it, which a server may hold back for up to 200 ms on Windows.
fn connect_within(address: &str, wait: Wait) -> io::Result<TcpStream> {
    let wait = wait.max(Wait::from_millis(1));
    let mut failed = io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("{address} names no address to connect to"),
    );
    for each in std::net::ToSocketAddrs::to_socket_addrs(address)? {
        match TcpStream::connect_timeout(&each, wait) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(error) => failed = waited(error, wait, "the connection"),
        }
    }
    Err(failed)
}

/// Sends one request as [`send`] does, its connect, each write and each read waiting at most
/// `wait`.
fn send_within(
    address: &str,
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
    wait: Wait,
) -> io::Result<TcpStream> {
    let mut stream = connect_within(address, wait)?;
    stream.set_read_timeout(Some(wait))?;
    stream.set_write_timeout(Some(wait))?;
    stream.write_all(&request(method, target, headers, body, true))?;
    stream.flush()?;
    Ok(stream)
}

/// Whether the case of a request frames its body itself, by a `Transfer-Encoding` of its own.
fn frames_itself(headers: &[(&str, String)]) -> bool {
    headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("transfer-encoding"))
}

/// The bytes of a request as it is given, with no header added but `Content-Length` where it has a
/// body or is a `POST` and its case does not frame its body itself, and `Connection: close` where
/// `close`: its head and its body, which the client sends in one write.
fn request(
    method: &str,
    target: &str,
    headers: &[(&str, String)],
    body: &[u8],
    close: bool,
) -> Vec<u8> {
    let mut head = format!("{method} {target} HTTP/1.1\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if !frames_itself(headers) && (!body.is_empty() || method == "POST") {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    if close {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(body);
    bytes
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
    answer_from(connection.reader(), method, wait)
}

/// Reads the answer to a request of `method` from the reader of its connection: its head, its
/// body by its framing, and the close of the server after it. The first part that does not come
/// within the wait of the connection is the error, said with `wait`, and it is the same part
/// whichever bound ended the wait (the module doc, Every wait is bounded). Of a stream it reads
/// the head alone.
fn answer_from(reader: impl Read, method: &str, wait: Wait) -> io::Result<Answer> {
    answer_on(&mut io::BufReader::new(reader), method, wait, false).map(|(answer, _)| answer)
}

/// Reads the answer to a request of `method` as [`answer_from`] does, from the buffered reader of
/// its connection, and says whether the connection is kept for another request. Where `keeps`,
/// and the answer is framed by its length or in chunks, or answers `HEAD`, and does not say
/// `Connection: close`, it is kept, and the client waits for no close (the module doc, The
/// connection that a check keeps). Else the client waits for the server's close, as after a request
/// that says `Connection: close`. Of a stream it reads the head alone, and the connection is not
/// kept.
fn answer_on<R: Read>(
    reader: &mut io::BufReader<R>,
    method: &str,
    wait: Wait,
    keeps: bool,
) -> io::Result<(Answer, bool)> {
    let (status, headers) = read_head(reader)
        .map_err(|error| headless(waited(error, wait, "the head of the answer")))?;
    let mut body = Vec::new();
    let mut kept = false;
    if !is_media(&headers, CONTENT_TYPE) {
        if method != "HEAD" {
            body_of(&mut *reader, &headers)
                .and_then(|framed| framed.take(ANSWER_MOST + 1).read_to_end(&mut body))
                .map_err(|error| waited(error, wait, "the body of the answer"))?;
            // A body past the bound is the client's own refusal and is said as such. Cut at the
            // bound, its next byte would read as more after the answer that its framing gives.
            if body.len() as u64 > ANSWER_MOST {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "the body of the answer is longer than ANSWER_MOST bytes",
                ));
            }
        }
        let framed = method == "HEAD"
            || !values(&headers, "content-length").is_empty()
            || !values(&headers, "transfer-encoding").is_empty();
        kept = keeps && framed && !says_close(&headers);
        if !kept {
            closes(reader).map_err(|error| {
                waited(
                    error,
                    wait,
                    "the close of the connection after the answer, which an HTTP/1.1 server makes once it answered a request that says Connection: close, or gave an answer that says so,",
                )
            })?;
        }
    }
    Ok((
        Answer {
            status,
            headers,
            body,
        },
        kept,
    ))
}

/// Whether the `Connection` of an answer says `close`, whatever its case, among other values or
/// alone (RFC 9112, 9.6).
fn says_close(headers: &[(String, String)]) -> bool {
    values(headers, "connection").iter().any(|value| {
        value
            .split(',')
            .any(|option| option.trim().eq_ignore_ascii_case("close"))
    })
}

/// A client of one server that keeps its connection across requests where the server keeps it,
/// for the check of a server (the module doc, The connection that a check keeps). It ends the
/// connection that it keeps with a reset when it is dropped.
pub(crate) struct Keeping {
    address: String,
    kept: Option<Carrier>,
}

/// A connection that a [`Keeping`] client holds between two requests, with the reader of its
/// answers, whose buffer holds no byte between them, and the request of the last answer on it.
struct Carrier {
    connection: Connection,
    reader: io::BufReader<Kept>,
    last: String,
}

/// Why a request on a connection was not answered.
enum Unasked {
    /// Its sending failed on a kept connection, so that no server read it whole: it is asked
    /// again on a new connection, whatever its method.
    Unsent,
    /// It was sent on a kept connection, which the server ended before any byte of an answer came:
    /// it is asked again on a new connection where its method is idempotent.
    Closed,
    /// Any other failure, which stands.
    Failed(io::Error),
}

/// Whether a request of `method` may be sent again after a connection that carried it ended
/// unanswered: the methods that RFC 9110, 9.2.2, calls idempotent. A `POST` is not among them.
fn idempotent(method: &str) -> bool {
    matches!(
        method,
        "GET" | "HEAD" | "PUT" | "DELETE" | "OPTIONS" | "TRACE"
    )
}

impl Keeping {
    /// A client of the server at `address`, which holds no connection yet.
    pub(crate) fn new(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            kept: None,
        }
    }

    /// Asks as [`ask_within`] does, each connection that it opens held to `wait` by the watch and
    /// each request on a kept connection held to `wait` anew, on the connection that it keeps where
    /// it keeps one, and keeps the connection after the answer where the server keeps it. A
    /// request that its case frames itself is asked by [`ask_within`].
    pub(crate) fn ask(
        &mut self,
        method: &str,
        target: &str,
        headers: &[(&str, String)],
        body: &[u8],
        wait: Wait,
    ) -> io::Result<Answer> {
        if frames_itself(headers) {
            return ask_within(&self.address, method, target, headers, body, wait);
        }
        let request = request(method, target, headers, body, false);
        let asked = format!("{method} {target}");
        if let Some(held) = self.kept.take()
            && held.again(wait)?
        {
            match held.ask(&request, method, &asked, wait, true) {
                Ok((answer, kept)) => {
                    self.kept = kept;
                    return Ok(answer);
                }
                Err(Unasked::Failed(error)) => return Err(error),
                Err(Unasked::Unsent) => {}
                Err(Unasked::Closed) if idempotent(method) => {}
                Err(Unasked::Closed) => {
                    return Err(no_answer(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        format!(
                            "the server closed the connection that the client kept after {asked} was sent on it, before the head of its answer, and the client does not send a {method} twice"
                        ),
                    )));
                }
            }
        }
        self.ask_anew(&request, method, &asked, wait)
    }

    /// Asks within the wait of the check as [`ask_within`] does, on a connection of its own that
    /// says `Connection: close`, and keeps the connection that it keeps for the request after it.
    pub(crate) fn ask_closing(
        &self,
        method: &str,
        target: &str,
        headers: &[(&str, String)],
        body: &[u8],
        wait: Wait,
    ) -> io::Result<Answer> {
        ask_within(&self.address, method, target, headers, body, wait)
    }

    /// Sends `request` on a new connection and reads its answer, and keeps the connection where the
    /// server keeps it.
    fn ask_anew(
        &mut self,
        request: &[u8],
        method: &str,
        asked: &str,
        wait: Wait,
    ) -> io::Result<Answer> {
        let socket = connect_within(&self.address, wait)
            .and_then(|socket| {
                socket.set_read_timeout(Some(wait))?;
                socket.set_write_timeout(Some(wait))?;
                Ok(socket)
            })
            .map_err(no_answer)?;
        let connection = Connection::new(socket, wait);
        let held = Carrier {
            reader: io::BufReader::new(connection.reader()),
            connection,
            last: String::new(),
        };
        match held.ask(request, method, asked, wait, false) {
            Ok((answer, kept)) => {
                self.kept = kept;
                Ok(answer)
            }
            Err(Unasked::Failed(error)) => Err(error),
            Err(Unasked::Unsent | Unasked::Closed) => Err(no_answer(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the server closed the connection before the head of the answer",
            ))),
        }
    }
}

/// What waits on a kept connection between two requests, as a look that does not wait sees it.
enum Waiting {
    /// Nothing: the connection can carry the next request.
    Nothing,
    /// The server closed or reset the connection.
    Ended,
    /// A byte, which no request asked for.
    More,
    /// The look could not be made: the connection is not asked on again.
    Unknown,
}

impl Carrier {
    /// Readies a kept connection for another request held to `wait`: the timeouts of its socket
    /// and the watch anew. Says whether it can be asked on: not where the server closed it, a read
    /// of it ran out, or the watch marked it while it was kept. A byte that waits on it is more than
    /// the answer before it, and the error that names the request of that answer (the module doc,
    /// The connection that a check keeps).
    fn again(&self, wait: Wait) -> io::Result<bool> {
        let socket = &self.connection.socket;
        if self.connection.closed() || self.connection.over.load(Ordering::SeqCst) {
            return Ok(false);
        }
        match self.waiting() {
            Waiting::Nothing => {}
            Waiting::Ended => {
                self.connection.closed.store(true, Ordering::SeqCst);
                return Ok(false);
            }
            Waiting::Unknown => return Ok(false),
            Waiting::More => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "the server sent more after the answer to {}, beyond what its framing gives, on the connection that the client kept for the next request",
                        self.last
                    ),
                ));
            }
        }
        Ok(socket.set_read_timeout(Some(wait)).is_ok()
            && socket.set_write_timeout(Some(wait)).is_ok()
            && self.connection.watched.anew(wait))
    }

    /// Looks at what waits on the connection, without waiting: a look at its next byte with the
    /// socket set not to block, which leaves the byte where it is.
    fn waiting(&self) -> Waiting {
        let socket = &*self.connection.socket;
        if socket.set_nonblocking(true).is_err() {
            return Waiting::Unknown;
        }
        let looked = socket.peek(&mut [0; 1]);
        if socket.set_nonblocking(false).is_err() {
            return Waiting::Unknown;
        }
        match looked {
            Ok(0) => Waiting::Ended,
            Ok(_) => Waiting::More,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Waiting::Nothing,
            Err(error) if gone(&error) => Waiting::Ended,
            Err(_) => Waiting::Unknown,
        }
    }

    /// Sends `request` of `method`, which `asked` names, on the connection and reads its answer,
    /// and gives the connection back where it is kept after it. On a connection that was kept
    /// (`reused`), a sending that failed is [`Unasked::Unsent`], and a connection that ended before
    /// any byte of an answer came is [`Unasked::Closed`]: the server closed it while it was kept.
    fn ask(
        mut self,
        request: &[u8],
        method: &str,
        asked: &str,
        wait: Wait,
        reused: bool,
    ) -> Result<(Answer, Option<Self>), Unasked> {
        let sent = (&*self.connection.socket)
            .write_all(request)
            .and_then(|()| (&*self.connection.socket).flush());
        if let Err(error) = sent {
            return Err(if reused && !ran_out(&error) {
                Unasked::Unsent
            } else {
                Unasked::Failed(no_answer(error))
            });
        }
        if reused {
            match self.reader.fill_buf() {
                Ok([]) => return Err(Unasked::Closed),
                Err(error) if gone(&error) => return Err(Unasked::Closed),
                _ => {}
            }
        }
        let (answer, kept) =
            answer_on(&mut self.reader, method, wait, true).map_err(Unasked::Failed)?;
        if !kept {
            return Ok((answer, None));
        }
        // A byte after the answer that its framing gives, read with it, is more than that answer.
        if !self.reader.buffer().is_empty() {
            return Err(Unasked::Failed(io::Error::new(
                io::ErrorKind::InvalidData,
                "the server sends more after the answer that its framing gives",
            )));
        }
        asked.clone_into(&mut self.last);
        Ok((answer, Some(self)))
    }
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
/// client's machine is left waiting". It is the one owner of its socket: the readers that
/// [`Connection::reader`] gives hold it weakly and the watch does not hold it, so that the socket
/// closes when the connection is dropped. Dropped before a read saw the server close it, it ends
/// with a reset.
pub(crate) struct Connection {
    socket: Arc<TcpStream>,
    /// Set by a read of the connection that saw the server close it: an end or a reset.
    closed: Arc<AtomicBool>,
    /// Set by a read of the connection whose timeout ran out: the connection is read no more.
    over: Arc<AtomicBool>,
    watched: Watched,
}

impl Connection {
    /// The connection of a socket that sent its request, put under the watch for `wait`. One read
    /// of it waits as long as the timeout of the socket says, which [`send_within`] set before it
    /// sent the request, until [`Connection::read_within`] says otherwise.
    fn new(socket: TcpStream, wait: Wait) -> Self {
        Self {
            socket: Arc::new(socket),
            closed: Arc::new(AtomicBool::new(false)),
            over: Arc::new(AtomicBool::new(false)),
            watched: watch(wait),
        }
    }

    /// A reader of the connection, which notes a close of the server that it reads, and a read
    /// whose timeout ran out.
    pub(crate) fn reader(&self) -> Kept {
        Kept {
            socket: Arc::downgrade(&self.socket),
            closed: Arc::clone(&self.closed),
            over: Arc::clone(&self.over),
            spent: Arc::clone(&self.watched.spent),
        }
    }

    /// Sets how long one read of the connection waits from now on: the timeout of its socket. The
    /// watch holds the whole connection to the wait that it was made with, whatever this says.
    ///
    /// Where the system refuses the change, the timeout that the socket had last stays, and a read
    /// is still bounded by it. By its sources, and not measured here, macOS refuses every
    /// option of a socket that can neither send nor receive any more, as one that its server
    /// reset: a read of such a socket does not wait at all.
    pub(crate) fn read_within(&self, wait: Wait) {
        let _ = self
            .socket
            .set_read_timeout(Some(wait.max(Wait::from_millis(1))));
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
        self.read_within(wait);
        let mut reader = self.reader();
        let mut rest = [0; 4096];
        loop {
            match reader.read(&mut rest) {
                Ok(0) => return Ok(()),
                Ok(_) => {}
                Err(error) if gone(&error) => return Ok(()),
                Err(error) => return Err(waited(error, wait, part)),
            }
        }
    }
}

impl Drop for Connection {
    /// Ends the connection. Where no read saw the server close it, the linger of the socket is set
    /// to zero first, so that its close is a reset and leaves no port of this machine waiting: a
    /// stream, which the client ends, and a connection whose server did not close after its answer.
    /// The socket closes as this ends, since the readers hold it weakly and the watch does not hold
    /// it.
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
    let (status, headers) = read_head(&mut reader)
        .map_err(|error| headless(waited(error, wait, "the head of the stream")))?;
    let reader = body_of(reader, &headers)?;
    Ok(Opened {
        status,
        headers,
        reader,
        connection,
    })
}

/// A reader of a [`Connection`], which holds its socket weakly, so that the socket closes with
/// the connection. A read that sees the server close the connection, by an end or a reset, notes
/// it.
///
/// It is the one party that notices the end of a wait (the module doc, Every wait is bounded).
/// Before each read it looks at the mark of the watch, and at its own note of a read whose timeout
/// ran out: a read of a marked connection, and a read after one that ran out, is the wait that ran
/// out, an error of the kind `TimedOut`, and does not read the socket. Any other read gives what
/// the socket gives, its timeout among it, which the reader notes. The reader does not look at the
/// mark after a read, so what a read gave stands, whenever the mark came. The note is the readers'
/// own: a read of the connection sets it and the next one sees it, and no other party does either.
///
/// A read that a signal interrupted is no end and no wait that ran out: the reader reads again,
/// and looks at the mark and the note before it as before any read, so that the watch still ends
/// it. Linux interrupts a read of a socket that has a timeout at every signal that a handler of
/// the process takes, whatever the handler asked, and at a stop and a continue of the process
/// (signal(7)). A test process takes such signals wherever anything in it handles one, as a
/// runtime that waits for its child processes may.
pub(crate) struct Kept {
    socket: Weak<TcpStream>,
    closed: Arc<AtomicBool>,
    over: Arc<AtomicBool>,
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
        self.read_from(&mut &*socket, buf)
    }
}

impl Kept {
    /// One read of `source`, the socket of the connection, by the rule of the reader.
    fn read_from(&self, source: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.spent.load(Ordering::SeqCst) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the watch marked the connection at the end of its wait",
                ));
            }
            if self.over.load(Ordering::SeqCst) {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "the timeout of a read of the connection ran out before, and it is read no more",
                ));
            }
            let read = source.read(buf);
            match &read {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Ok(0) if !buf.is_empty() => self.closed.store(true, Ordering::SeqCst),
                Err(error) if gone(error) => self.closed.store(true, Ordering::SeqCst),
                Err(error) if ran_out(error) => self.over.store(true, Ordering::SeqCst),
                _ => {}
            }
            return read;
        }
    }
}

/// Whether an error of a read says that its wait ran out: the timeout of its socket, as each
/// system says it, or what [`Kept`] says as the kind `TimedOut` in place of a read, the mark of the
/// watch or a read after one whose timeout ran out.
///
/// Windows gives one more error for a timeout that ran out: now and then it says that the read is
/// still under way (the module doc, Every wait is bounded). Its kind has no name in std, so it is
/// told by its number.
pub(crate) fn ran_out(error: &io::Error) -> bool {
    /// `WSA_IO_PENDING`, the error of Windows for an operation that is still under way.
    const STILL_UNDER_WAY: i32 = 997;
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    ) || (cfg!(windows) && error.raw_os_error() == Some(STILL_UNDER_WAY))
}

/// The error of a read whose wait ran out ([`ran_out`]), said as what did not come within `wait`;
/// any other error as it is. It goes by the error alone and does not look at the mark of the
/// watch, which may have come after the read gave something else.
pub(crate) fn waited(error: io::Error, wait: Wait, part: &str) -> io::Error {
    if ran_out(&error) {
        io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{part} did not come within {wait:?}"),
        )
    } else {
        error
    }
}

/// A connection under the watch, marked once it is open longer than its wait. The watch holds the
/// mark and no socket, and the reader of the connection alone reads the mark (the module doc,
/// Every wait is bounded).
struct Held {
    number: u64,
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

    /// Counts a tick for every connection under the watch and marks each that is open longer than
    /// its wait. It does not touch a socket (the module doc, Every wait is bounded). It waits on
    /// its condition, with no timeout while it holds nothing and for a whole tick while it holds a
    /// connection, and reads no clock.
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
                if held.ticks > held.most {
                    held.spent.store(true, Ordering::SeqCst);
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

#[cfg(test)]
impl Watched {
    /// Whether the watch marked the connection at the end of its wait.
    fn spent(&self) -> bool {
        self.spent.load(Ordering::SeqCst)
    }
}

impl Watched {
    /// Starts the wait of the watch anew, with `wait`, where the watch has not marked the
    /// connection, and says whether it had not: a connection that a client keeps is held to the
    /// wait of each request anew, and a test lets the wait run out in the part of an exchange that
    /// it holds, and not before. The watch marks under the same lock, so a mark comes before this
    /// or counts from it.
    fn anew(&self, wait: Wait) -> bool {
        let mut holding = the_watch().lock();
        if self.spent.load(Ordering::SeqCst) {
            return false;
        }
        if let Some(held) = holding
            .held
            .iter_mut()
            .find(|held| held.number == self.number)
        {
            held.ticks = 0;
            held.most = ticks(wait);
        }
        true
    }
}

impl Drop for Watched {
    fn drop(&mut self) {
        let number = self.number;
        the_watch().lock().held.retain(|held| held.number != number);
    }
}

/// Puts a connection under the watch, which marks it once it is open longer than `wait`: no
/// sooner than `wait`, and within two of its ticks after it, as the watch counts. The watch counts
/// whole ticks, the first of which may be a short one, and a wait that is no whole number of ticks
/// counts as the next that is. It reads no clock, and each tick lasts at least [`TICK`]: a busy
/// machine that lets each tick run late lets the mark come later by as much in all, as a timeout
/// of 100 ms took up to 130 ms on Windows. A reader of the connection sees the mark at its next
/// read.
pub(crate) fn watch(wait: Wait) -> Watched {
    let most = ticks(wait);
    let spent = Arc::new(AtomicBool::new(false));
    let watch = the_watch();
    let mut holding = watch.lock();
    let first = holding.held.is_empty();
    holding.numbered += 1;
    let number = holding.numbered;
    holding.held.push(Held {
        number,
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

    /// How the client of a test ended, as its server saw it: the count of bytes of the read after
    /// its answer, or the kind of the first error that any call of the server met. One end has
    /// one saying here, whichever call of the server met it first: Linux gives the error of a
    /// reset once, to the first read or write that meets it, and a read after it ends with no
    /// byte, as at a close.
    type After = Result<usize, io::ErrorKind>;

    /// The kind of an error of the server of a test, with a wait that ran out as `TimedOut`
    /// however the system says it.
    fn kind(error: io::Error) -> io::ErrorKind {
        if ran_out(&error) {
            io::ErrorKind::TimedOut
        } else {
            error.kind()
        }
    }

    /// The server of one answer of a test.
    struct Served {
        /// Where it listens.
        address: String,
        /// Signalled once the server has sent its whole answer.
        written: mpsc::Receiver<()>,
        /// How the client ended, as the server saw it.
        tell: mpsc::Receiver<After>,
    }

    /// A server of one answer, on a thread: it reads the head of a request, sends `answer`, and
    /// then reads on until the client ends the connection or until `held` passes. It tells how
    /// the client ended, by the first end that any of its calls met: `Ok(0)` where it closed the
    /// connection in the usual way while the server still held it, the error of a reset where it
    /// reset it (the kind `ConnectionReset` where a read met it, and on macOS, by its sources,
    /// another kind where a write did), and `TimedOut` where it left it open.
    fn one_answer(answer: impl AsRef<[u8]> + Send + 'static, held: Wait) -> Served {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        let address = listener
            .local_addr()
            .expect("the address of the listener")
            .to_string();
        let (wrote, written) = mpsc::channel();
        let (told, tell) = mpsc::channel();
        std::thread::spawn(move || {
            let serve = || -> After {
                let (mut connection, _) = listener.accept().map_err(kind)?;
                // A system may refuse the timeout of a connection that its client ended already,
                // and a read of such a connection does not wait: so neither result is held.
                let _ = connection.set_read_timeout(Some(CLIENT_WAIT));
                let mut head = Vec::new();
                let mut byte = [0; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    if connection.read(&mut byte).map_err(kind)? == 0 {
                        return Ok(0);
                    }
                    head.push(byte[0]);
                }
                connection.write_all(answer.as_ref()).map_err(kind)?;
                let _ = wrote.send(());
                let _ = connection.set_read_timeout(Some(held));
                // The client sends nothing more: a read that ends before `held` is its end.
                connection.read(&mut byte).map_err(kind)
            };
            let _ = told.send(serve());
        });
        Served {
            address,
            written,
            tell,
        }
    }

    /// Whether the server of a test read nothing after its answer until its own wait ran out: the
    /// client left the connection to it.
    fn left_open(after: After) -> bool {
        after == Err(io::ErrorKind::TimedOut)
    }

    #[test]
    fn the_error_of_windows_for_a_read_still_under_way_is_a_wait_that_ran_out_there_alone() {
        let still_under_way = io::Error::from_raw_os_error(997);
        assert_eq!(
            ran_out(&still_under_way),
            cfg!(windows),
            "the error 997 is {still_under_way:?}, which Windows now and then gives for a read whose timeout ran out and which means nothing of the kind on another system: ran_out in mock_api/client.rs (the module doc of client.rs, Every wait is bounded)"
        );
        for kind in [io::ErrorKind::WouldBlock, io::ErrorKind::TimedOut] {
            assert!(
                ran_out(&io::Error::from(kind)),
                "an error of the kind {kind:?} is the timeout of a read that ran out, as Linux and macOS say it or as Windows does: ran_out in mock_api/client.rs"
            );
        }
        assert!(
            !ran_out(&io::Error::from(io::ErrorKind::ConnectionReset)),
            "a reset is no wait that ran out: ran_out in mock_api/client.rs"
        );
    }

    #[test]
    fn a_connection_is_read_no_more_after_a_read_whose_timeout_ran_out() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        let address = listener.local_addr().expect("the address of the listener");
        let socket = TcpStream::connect(address).expect("a connection of the test");
        let (mut server, _) = listener.accept().expect("the server of the test takes it");
        let connection = Connection::new(socket, CLIENT_WAIT);
        let mut reader = connection.reader();
        let mut byte = [0; 1];
        // The server sends nothing, so the first read runs out.
        connection.read_within(Wait::from_millis(100));
        let first = reader.read(&mut byte).map_err(kind);
        assert_eq!(
            first,
            Err(io::ErrorKind::TimedOut),
            "a read of a server that sends nothing, with a timeout of 100 ms"
        );
        // A byte comes after it, and a read would now wait long enough to take it.
        server
            .write_all(b"x")
            .expect("the server of the test writes a byte");
        connection.read_within(CLIENT_WAIT);
        // The same reader, and another reader of the connection, as the wait for a close makes.
        for (which, read) in [
            ("the same reader", reader.read(&mut byte).map_err(kind)),
            (
                "another reader of the connection",
                connection.reader().read(&mut byte).map_err(kind),
            ),
        ] {
            assert_eq!(
                read,
                Err(io::ErrorKind::TimedOut),
                "a read by {which} after a read whose timeout ran out, with a byte of the server waiting: Kept::read in mock_api/client.rs notes a read that ran out and does not read the socket of that connection again, since Windows says that the state of such a socket is not known (the module doc of client.rs, Every wait is bounded)"
            );
        }
        assert!(
            !connection.watched.spent() && !connection.closed(),
            "the timeout of the read ended the wait: the watch has not marked the connection, and no read saw a close"
        );
    }

    #[test]
    fn a_read_that_a_signal_interrupted_is_read_again_until_the_mark_of_the_watch() {
        /// A socket whose reads a signal interrupts `left` times, after which it gives a byte. The
        /// mark of the watch comes at the read numbered `marked`, where one is given.
        struct Interrupted {
            left: usize,
            reads: usize,
            marked: Option<(usize, Arc<AtomicBool>)>,
        }
        impl Read for Interrupted {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.reads += 1;
                if let Some((at, spent)) = &self.marked
                    && self.reads == *at
                {
                    spent.store(true, Ordering::SeqCst);
                }
                if self.left > 0 {
                    self.left -= 1;
                    return Err(io::Error::from(io::ErrorKind::Interrupted));
                }
                buf[0] = b'x';
                Ok(1)
            }
        }
        let kept = || Kept {
            socket: Weak::new(),
            closed: Arc::new(AtomicBool::new(false)),
            over: Arc::new(AtomicBool::new(false)),
            spent: Arc::new(AtomicBool::new(false)),
        };
        let mut byte = [0; 1];

        let reader = kept();
        let mut socket = Interrupted {
            left: 3,
            reads: 0,
            marked: None,
        };
        let read = reader.read_from(&mut socket, &mut byte).map_err(kind);
        assert_eq!(
            (read, socket.reads),
            (Ok(1), 4),
            "a read that a signal interrupts three times gives the byte at its fourth try: Kept::read_from in client.rs reads again after an interrupted read, which is no end and no wait that ran out"
        );
        assert!(
            !reader.closed.load(Ordering::SeqCst) && !reader.over.load(Ordering::SeqCst),
            "an interrupted read notes neither a close nor a wait that ran out"
        );

        let reader = kept();
        let mut socket = Interrupted {
            left: usize::MAX,
            reads: 0,
            marked: Some((5, Arc::clone(&reader.spent))),
        };
        let read = reader.read_from(&mut socket, &mut byte).map_err(kind);
        assert_eq!(
            (read, socket.reads),
            (Err(io::ErrorKind::TimedOut), 5),
            "a read that signals interrupt without end ends at the mark of the watch, which the reader looks at before each try: Kept::read_from in client.rs"
        );
    }

    /// A listener of the loopback whose queue is full, with the connections that fill it, each
    /// tried within `wait` up to the first that fails: it takes none of them. Its address is the
    /// second.
    fn full_queue(wait: Wait) -> (socket2::Socket, std::net::SocketAddr, Vec<TcpStream>) {
        let listener = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)
            .expect("a socket of the test");
        listener
            .bind(&std::net::SocketAddr::from(([127, 0, 0, 1], 0)).into())
            .expect("the socket of the test is bound");
        listener.listen(1).expect("the socket of the test listens");
        let address = listener
            .local_addr()
            .expect("the address of the socket of the test")
            .as_socket()
            .expect("an address of IP");
        let mut queued = Vec::new();
        for _ in 0..16 {
            match TcpStream::connect_timeout(&address, wait) {
                Ok(connection) => queued.push(connection),
                Err(_) => break,
            }
        }
        (listener, address, queued)
    }

    #[test]
    fn a_listener_that_takes_no_more_connections_holds_a_request_no_longer_than_its_wait() {
        const WAIT: Wait = Wait::from_millis(300);
        let (_listener, address, queued) = full_queue(WAIT);
        let (sent, ended) = mpsc::channel();
        std::thread::spawn(move || {
            let result = send_within(&address.to_string(), "GET", "/", &[], b"", WAIT);
            let _ = sent.send(result.err().map(|error| error.kind()));
        });
        let ended = ended.recv_timeout(WAIT * 20);
        assert!(
            ended.is_ok(),
            "a request to a listener whose queue is full did not end within {:?}, where its wait is {WAIT:?}: send_within in client.rs connects within its wait, where the system tries again for minutes",
            WAIT * 20
        );
        drop(queued);
    }

    #[test]
    fn a_connect_whose_wait_ran_out_says_that_the_connection_did_not_come_within_it() {
        const WAIT: Wait = Wait::from_millis(300);
        // A closed port of the loopback: on Windows the connect runs longer than the wait, and
        // Linux refuses it at once.
        let closed = TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("a port of the test, closed when its listener drops");
        // A listener whose queue is full: Linux drops the connection that finds no room, and on
        // Windows the connect runs longer than the wait as well.
        let (_listener, full, queued) = full_queue(WAIT);
        let mut ran_out_at = Vec::new();
        for (address, what) in [
            (closed, "a closed port of the loopback"),
            (full, "a listener whose queue is full"),
        ] {
            let Err(error) = send_within(&address.to_string(), "GET", "/", &[], b"", WAIT) else {
                panic!("a request to {what} is sent, where no server takes it");
            };
            if ran_out(&error) {
                let said = error.to_string();
                assert!(
                    said.contains(&format!("the connection did not come within {WAIT:?}")),
                    "the connect to {what} ran out, and its error says {said:?}: connect_within in client.rs says a connection that did not come within its wait as such, as a read says what did not come (the module doc of client.rs, Every wait is bounded)"
                );
                ran_out_at.push(what);
            }
        }
        drop(queued);
        // Measured: both run out on Windows, and the full queue on Linux. macOS is held wherever
        // its connect runs out.
        if cfg!(any(windows, target_os = "linux")) {
            assert!(
                !ran_out_at.is_empty(),
                "no connect of the test ran out, so the test holds nothing on this system: a closed port and a full queue run out on Windows, and a full queue on Linux"
            );
        }
    }

    #[test]
    fn the_client_waits_for_the_server_to_close_after_its_answer() {
        let held = Wait::from_millis(500);
        let served = one_answer(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok", held);
        let answer = ask_within(&served.address, "GET", "/", &[], b"", Wait::from_secs(20))
            .unwrap_or_else(|why| {
                panic!("the answer of a server that closes in time reads: {why}")
            });
        assert_eq!(answer.body, b"ok", "the body of the answer");
        let after = served
            .tell
            .recv_timeout(CLIENT_WAIT)
            .expect("the server of the test tells who closed");
        assert!(
            left_open(after),
            "the client ended the connection after the answer while the server still held it, its server read {after:?}: ask_within in mock_api/client.rs waits for the server to close after its answer, so that the TIME_WAIT of each request lies on the port of the server and not on an ephemeral port of the client (the module doc of client.rs, No port of the client's machine is left waiting)"
        );
    }

    /// How a connection of a scripted server ends after its last answer.
    #[derive(Clone, Copy)]
    enum Last {
        /// The server closes it, and reads nothing more of it.
        Closes,
        /// The server closes it in stages: it stops writing, reads on, and tells what the client
        /// sent after the last answer or how the client ended it.
        Ends,
        /// The server reads on, and tells how the client ended it.
        Reads,
        /// The server reads one more head of a request, tells it as it tells each, and closes the
        /// connection with no answer to it.
        Unanswered,
    }

    /// Ends the server of a test when it is dropped, at the end of the test: a server that waits
    /// for a connection stops waiting at its next look (`accepted`).
    struct Ending(Arc<AtomicBool>);

    impl Drop for Ending {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// How long a server of a test pauses between two looks for a connection.
    const ACCEPT_PAUSE: Wait = Wait::from_millis(5);

    /// How long a test waits for a server that waits for a connection to end once the test let go
    /// of it: far past [`ACCEPT_PAUSE`], and far short of the bound of its wait, [`CLIENT_WAIT`].
    const SERVER_ENDS: Wait = Wait::from_secs(10);

    /// The next connection of `listener`, which does not block, as it comes within
    /// [`CLIENT_WAIT`], or `None` where none came by then or the test that started the server
    /// ended (`ended`), so that the thread of the server waits for no connection past its test.
    /// The connection blocks, with the timeout of a read of [`CLIENT_WAIT`].
    fn accepted(listener: &TcpListener, ended: &AtomicBool) -> Option<TcpStream> {
        let deadline = crate::runner::process::Deadline::after(CLIENT_WAIT);
        loop {
            match listener.accept() {
                Ok((connection, _)) => {
                    connection.set_nonblocking(false).ok()?;
                    connection.set_read_timeout(Some(CLIENT_WAIT)).ok()?;
                    return Some(connection);
                }
                Err(error)
                    if error.kind() == io::ErrorKind::WouldBlock
                        && !ended.load(Ordering::SeqCst)
                        && !deadline.passed() =>
                {
                    pause(ACCEPT_PAUSE);
                }
                Err(_) => return None,
            }
        }
    }

    /// A listener of a test on a port that the system hands out, which does not block, its
    /// address, and what ends the server that takes its connections.
    fn listening() -> (TcpListener, String, Ending, Arc<AtomicBool>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a listener of the test");
        listener
            .set_nonblocking(true)
            .expect("the listener of the test does not block");
        let address = listener
            .local_addr()
            .expect("the address of the listener")
            .to_string();
        let ended = Arc::new(AtomicBool::new(false));
        (listener, address, Ending(Arc::clone(&ended)), ended)
    }

    /// Reads one head of a request, up to its empty line, and says whether it came.
    fn head_read(heads: &mut impl BufRead) -> bool {
        let mut line = String::new();
        while line != "\r\n" {
            line.clear();
            if heads.read_line(&mut line).unwrap_or(0) == 0 {
                return false;
            }
        }
        true
    }

    /// A server of a test that takes connections one after another, and on each reads one head of
    /// a request after another and writes the next of its answers, up to the last, after which it
    /// ends the connection as its `Last` says. It tells the number of the connection, from 1, of
    /// each request that it read, and what came of a connection that it reads on after its last
    /// answer. It ends when the [`Ending`] that it gives is dropped.
    fn scripted(
        connections: Vec<(Vec<&'static [u8]>, Last)>,
    ) -> (String, mpsc::Receiver<usize>, mpsc::Receiver<After>, Ending) {
        let (listener, address, ending, ended) = listening();
        let (read, reads) = mpsc::channel();
        let (told, tell) = mpsc::channel();
        std::thread::spawn(move || {
            for (number, (answers, last)) in (1..).zip(connections) {
                let Some(connection) = accepted(&listener, &ended) else {
                    return;
                };
                let mut heads = io::BufReader::new(&connection);
                for answer in answers {
                    if !head_read(&mut heads) {
                        return;
                    }
                    let _ = read.send(number);
                    if (&connection).write_all(answer).is_err() {
                        return;
                    }
                }
                if let Last::Unanswered = last
                    && head_read(&mut heads)
                {
                    let _ = read.send(number);
                }
                if let Last::Ends = last {
                    let _ = connection.shutdown(std::net::Shutdown::Write);
                }
                if let Last::Ends | Last::Reads = last {
                    let _ = told.send(heads.read(&mut [0; 1]).map_err(kind));
                }
            }
        });
        (address, reads, tell, ending)
    }

    #[test]
    fn a_kept_connection_carries_the_next_request_until_the_server_ends_it() {
        let length = b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\na";
        let chunks = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nb\r\n0\r\n\r\n";
        let close = b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\nConnection: close\r\n\r\nc";
        let last = b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nd";
        // The first connection keeps two answers and is closed by the server while the client
        // keeps it; the second answer of its own says Connection: close, after which its server
        // closes it in stages; the third is kept.
        let (address, reads, tell, _ending) = scripted(vec![
            (vec![&length[..], &chunks[..]], Last::Closes),
            (vec![&close[..]], Last::Ends),
            (vec![&last[..]], Last::Reads),
        ]);
        let mut client = Keeping::new(&address);
        let mut bodies = Vec::new();
        for _ in 0..4 {
            let answer = client
                .ask("GET", "/", &[], b"", Wait::from_secs(20))
                .unwrap_or_else(|why| {
                    panic!("the answers of a server that keeps a connection read: {why}")
                });
            bodies.push(String::from_utf8_lossy(&answer.body).into_owned());
        }
        let on: Vec<usize> = (0..4)
            .map_while(|_| reads.recv_timeout(CLIENT_WAIT).ok())
            .collect();
        assert_eq!(
            (bodies.join(""), on),
            ("abcd".to_owned(), vec![1, 1, 2, 3]),
            "the four requests of a client that keeps its connection are answered, and asked on the connections given, where the client asks on the connection that it keeps while the server keeps it, after an answer framed by its length and one in chunks, asks again on a new connection a request whose kept connection the server closed before it answered, and asks on a new connection after an answer that says Connection: close: Keeping::ask and Carrier::ask in mock_api/client.rs (the module doc of client.rs, The connection that a check keeps)"
        );
        let after = tell
            .recv_timeout(CLIENT_WAIT)
            .expect("the server of the test tells what came after its answer that says close");
        assert_eq!(
            after,
            Ok(0),
            "after an answer that says Connection: close, the server of the test read {after:?} on its connection, where the client asks nothing more on it and closes it once the server closed it: Ok(1) is a byte of the next request. answer_on in mock_api/client.rs keeps no connection after an answer that says close"
        );
        drop(client);
        let after = tell
            .recv_timeout(CLIENT_WAIT)
            .expect("the server of the test tells how the client ended its kept connection");
        assert_eq!(
            after,
            Err(io::ErrorKind::ConnectionReset),
            "the client let go of the connection that it kept, and its server read {after:?}, where the client ends a kept connection with a reset, so that no port of its machine is left waiting: Ok(0) is a close in the usual way. Drop of Connection in mock_api/client.rs"
        );
    }

    #[test]
    fn a_get_is_sent_again_and_a_post_never_when_a_kept_connection_closes_after_it() {
        let first = b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\na";
        let again = b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nb";
        let twice = b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nc";
        // Each of the first two connections answers one request, keeps the connection, reads the
        // request after it and closes unanswered: a GET on the first, a POST on the second. The
        // third answers a POST sent twice.
        let (address, reads, _tell, ending) = scripted(vec![
            (vec![&first[..]], Last::Unanswered),
            (vec![&again[..]], Last::Unanswered),
            (vec![&twice[..]], Last::Closes),
        ]);
        let wait = Wait::from_secs(20);
        let mut client = Keeping::new(&address);
        let mut bodies = String::new();
        for _ in 0..2 {
            let answer = client
                .ask("GET", "/", &[], b"", wait)
                .unwrap_or_else(|why| panic!("a GET to a server that keeps a connection: {why}"));
            bodies.push_str(&String::from_utf8_lossy(&answer.body));
        }
        let post = client.ask("POST", "/", &[], b"", wait);
        // The server told each request that it read before it closed the connection after it, and
        // the client saw that close before its ask ended.
        let on: Vec<usize> = reads.try_iter().collect();
        let refused = post
            .as_ref()
            .is_err_and(|why| gave_no_answer(why) && why.to_string().contains("POST /"));
        assert!(
            bodies == "ab" && refused && on == [1, 1, 2, 2],
            "a GET whose kept connection the server closed after it read it is sent again on a new connection, and a POST is not: the client gave the bodies {bodies:?} where it gives \"ab\", the POST {:?} where it fails as a request to which the server gave no answer, naming it, and its server read the requests on the connections {on:?}, where they are [1, 1, 2, 2] and a POST sent twice reads 3: Keeping::ask and idempotent in mock_api/client.rs (the module doc of client.rs, The connection that a check keeps)",
            post.map(|answer| String::from_utf8_lossy(&answer.body).into_owned())
        );
        // The server waits for a third connection, which does not come: it stops waiting once the
        // test lets go of it, and the end of its thread ends the channel of what it read.
        drop(ending);
        let after = reads.recv_timeout(SERVER_ENDS);
        assert_eq!(
            after,
            Err(mpsc::RecvTimeoutError::Disconnected),
            "the server of the test, which waits for a connection that does not come, still runs {SERVER_ENDS:?} after its test let go of it: accepted in the tests of mock_api/client.rs looks at the Ending between two looks for a connection"
        );
    }

    #[test]
    fn a_byte_after_a_kept_answer_fails_the_next_request_on_it_and_names_the_answer_before() {
        let (listener, address, _ending, ended) = listening();
        let (go, gate) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            let Some(connection) = accepted(&listener, &ended) else {
                return;
            };
            let mut heads = io::BufReader::new(&connection);
            if !head_read(&mut heads)
                || (&connection)
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\na")
                    .is_err()
            {
                return;
            }
            // The byte more comes once the client read the whole answer, and not with it.
            if gate.recv_timeout(CLIENT_WAIT).is_ok() {
                let _ = (&connection).write_all(b"x");
            }
            let _ = heads.read(&mut [0; 64]);
        });
        let wait = Wait::from_secs(20);
        let mut client = Keeping::new(&address);
        let first = client
            .ask("GET", "/first", &[], b"", wait)
            .unwrap_or_else(|why| panic!("the first answer of the server of the test: {why}"));
        go.send(())
            .expect("the server of the test waits for its gate");
        // A read that leaves the byte where it is waits for it, within the timeout of the socket.
        let arrived = client
            .kept
            .as_ref()
            .map(|kept| kept.connection.socket.peek(&mut [0; 1]).map_err(kind));
        let second = client.ask("GET", "/second", &[], b"", wait);
        let named = second.as_ref().is_err_and(|why| {
            why.kind() == io::ErrorKind::InvalidData && why.to_string().contains("GET /first")
        });
        assert!(
            first.body == b"a" && arrived == Some(Ok(1)) && named,
            "a byte that came on a kept connection after the answer to GET /first ({arrived:?} of it, where Some(Ok(1)) is the byte waiting on the connection that the client kept) fails the next request on it, GET /second, with an error that names GET /first, where it gave {:?}: Carrier::again and Carrier::waiting in mock_api/client.rs (the module doc of client.rs, The connection that a check keeps)",
            second.map(|answer| String::from_utf8_lossy(&answer.body).into_owned())
        );
    }

    #[test]
    fn a_body_longer_than_answer_most_is_refused_as_the_bound_of_the_client() {
        let most = usize::try_from(ANSWER_MOST).expect("ANSWER_MOST is a count of bytes in memory");
        let answer_of = |length: usize| {
            let mut answer =
                format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\n\r\n").into_bytes();
            answer.resize(answer.len() + length, b'a');
            answer
        };
        let served = one_answer(answer_of(most), Wait::from_millis(200));
        let answer = ask_within(&served.address, "GET", "/", &[], b"", Wait::from_secs(20))
            .unwrap_or_else(|why| {
                panic!("an answer whose body is ANSWER_MOST bytes long does not read: {why}. answer_from in mock_api/client.rs reads a body of up to ANSWER_MOST bytes whole")
            });
        assert_eq!(
            answer.body.len(),
            most,
            "the body of an answer of ANSWER_MOST bytes"
        );
        let served = one_answer(answer_of(most + 1), Wait::from_millis(200));
        let error = ask_within(&served.address, "GET", "/", &[], b"", Wait::from_secs(20))
            .expect_err("an answer whose body is longer than ANSWER_MOST is refused");
        assert!(
            error.kind() == io::ErrorKind::InvalidData
                && error.to_string().contains("longer than ANSWER_MOST"),
            "an answer whose body is one byte longer than ANSWER_MOST gave {:?}: {error}. answer_from in mock_api/client.rs refuses a body past ANSWER_MOST as the bound of the client, an error of the kind InvalidData that says so, and not as more after the answer that its framing gives",
            error.kind()
        );
    }

    #[test]
    fn the_client_passes_over_a_chunk_extension_and_drops_a_trailer_section() {
        let served = one_answer(
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1;name=\"a value that is longer than the sixty-four bytes of a line of a size\"\r\no\r\n1;more\r\nk\r\n0;last\r\nX-Sum: 1\r\nX-More: 2\r\n\r\n",
            Wait::from_millis(200),
        );
        let answer = ask_within(&served.address, "GET", "/", &[], b"", Wait::from_secs(20))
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
            "the server of a stream that its client let go reads {sent:?}, where the client ends a stream with a reset at once and sends no byte: Ok(0) is a close in the usual way, which leaves a port of the client's machine waiting, Ok(1) a byte, and a timeout a reset that did not go out. Drop of Connection in mock_api/client.rs sets the linger of the socket to zero, the readers hold the socket weakly and the watch does not hold it (the module doc of client.rs)"
        );
    }

    #[test]
    fn a_server_that_holds_the_connection_after_its_answer_fails_within_the_wait_and_is_reset() {
        let served = one_answer(
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok",
            CLIENT_WAIT,
        );
        // Both bounds of this ask run from its start. On a machine that holds a thread for the
        // whole wait, the wait runs out in an earlier part than the close, and the test holds
        // what is true then as well: the ask fails as a wait that ran out. The test of the two
        // bounds below holds which part the client names, on a machine however slow.
        let wait = Wait::from_millis(300);
        let error = ask_within(&served.address, "GET", "/", &[], b"", wait)
            .expect_err("a server that holds the connection after its answer fails the ask");
        assert!(
            error.kind() == io::ErrorKind::TimedOut,
            "a server that holds the connection after its answer gives {error:?}, where the ask ends within its wait and says what did not come: closes() and waited() in mock_api/client.rs"
        );
        let after = served
            .tell
            .recv_timeout(CLIENT_WAIT)
            .expect("the server of the test tells how the client ended");
        // A client that names the close had the whole answer, so its server was at its last
        // read when the reset came. Where the wait ran out earlier, the reset came before the
        // server had sent its answer, and which call of the server meets it then, and with which
        // error, differs by system: the test of the two bounds holds the reset in every part.
        if error.to_string().contains("the close") {
            assert_eq!(
                after,
                Err(io::ErrorKind::ConnectionReset),
                "the client ended a connection whose server held it after the answer by {after:?}, where it resets it, so that no port of its machine is left waiting: Drop of Connection in mock_api/client.rs"
            );
        }
    }

    /// Which of the two bounds of a wait ends it. The other is [`CLIENT_WAIT`], far behind it.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum First {
        /// The timeout of the read under way.
        Read,
        /// The mark of the watch.
        Watch,
    }

    /// The reader of a connection of a test, which starts the bound under test at the first read
    /// that the server has nothing for: once the server has sent all that it sends and the client
    /// has read all of it. Every read before that one has the long bounds of the connection. So
    /// the part of the answer in which the wait runs out is the one that the test names, on a
    /// machine however slow.
    struct Bounded<'a> {
        connection: &'a Connection,
        kept: Kept,
        /// Signalled once the server has sent all that it sends.
        written: mpsc::Receiver<()>,
        /// The bytes that the server sends and the client has not read yet.
        unread: usize,
        first: First,
        wait: Wait,
        /// Whether the bound under test has begun.
        begun: bool,
    }

    /// How long a test lets the watch take for a mark, counted in pauses of [`TICK`]: three
    /// hundred of them, thirty seconds and a hundred times the wait of 300 ms that the tests give
    /// the watch.
    const MARK_TRIES: u32 = 300;

    impl Read for Bounded<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.unread == 0 && !self.begun {
                self.begun = true;
                let _ = self.written.recv_timeout(CLIENT_WAIT);
                match self.first {
                    First::Read => self.connection.read_within(self.wait),
                    First::Watch => {
                        // The watch cannot end a read under way, so the mark is let come first:
                        // the read below is then the first read of a marked connection.
                        self.connection.watched.anew(self.wait);
                        let mut tries = 0;
                        while !self.connection.watched.spent() && tries < MARK_TRIES {
                            pause(TICK);
                            tries += 1;
                        }
                    }
                }
            }
            let read = self.kept.read(buf)?;
            self.unread = self.unread.saturating_sub(read);
            Ok(read)
        }
    }

    /// How an ask of a test ended on the side of its client.
    #[derive(Debug)]
    struct Ended {
        /// What the client said of it.
        said: String,
        /// Whether the watch had marked the connection.
        marked: bool,
    }

    /// Asks a server of a test that sends `sent` and then holds the connection, with a wait that
    /// `first` ends in the first part that the server does not send. Says how the ask ended, and
    /// gives the channel on which the server tells how its client ended.
    fn asked_until(
        sent: &'static [u8],
        first: First,
        wait: Wait,
        held: Wait,
    ) -> (Ended, mpsc::Receiver<After>) {
        let served = one_answer(sent, held);
        let ended = match send_within(&served.address, "GET", "/", &[], b"", CLIENT_WAIT) {
            Ok(socket) => {
                let connection = Connection::new(socket, CLIENT_WAIT);
                let mut reader = Bounded {
                    connection: &connection,
                    kept: connection.reader(),
                    written: served.written,
                    unread: sent.len(),
                    first,
                    wait,
                    begun: false,
                };
                let said = match answer_from(&mut reader, "GET", wait) {
                    Ok(answer) => format!("an answer of {}", answer.status),
                    Err(error) => format!("{:?}: {error}", error.kind()),
                };
                // The connection is dropped here, which ends it on the wire.
                Ended {
                    said,
                    marked: connection.watched.spent(),
                }
            }
            Err(error) => Ended {
                said: format!("{:?}: {error}", error.kind()),
                marked: false,
            },
        };
        (ended, served.tell)
    }

    #[test]
    fn a_wait_that_ran_out_says_the_same_and_ends_with_a_reset_whichever_bound_ended_it() {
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
        // An ask that neither bound ends fails the test here, and does not hold it for the other
        // bound of CLIENT_WAIT. The server of an ask holds its connection as long, so that it
        // tells of a client that left the connection open.
        let within = Wait::from_secs(20);
        // Each ask runs on a thread of its own against a server of its own, so that the test takes
        // one wait and not ten.
        let asked: Vec<_> = parts
            .iter()
            .map(|&(sent, part)| {
                let by = |first: First| {
                    let (told, tell) = mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = told.send(asked_until(sent, first, wait, within));
                    });
                    tell
                };
                (sent, part, by(First::Read), by(First::Watch))
            })
            .collect();
        for (sent, part, by_read, by_watch) in asked {
            let sent = String::from_utf8_lossy(sent);
            let ended = |tell: mpsc::Receiver<(Ended, mpsc::Receiver<After>)>, first: First| {
                let (ended, server) = tell.recv_timeout(within).unwrap_or_else(|_| {
                    panic!(
                        "a server that sends {sent:?} and then holds the connection holds the client past {within:?}, where {first:?} ends the wait after {wait:?} and the other bound is {CLIENT_WAIT:?}: the timeout of the socket bounds a read (Connection::read_within in mock_api/client.rs), the watch marks a connection after its wait (watch()), and Kept::read does not read a marked connection (the module doc of client.rs, Every wait is bounded)"
                    )
                });
                // The test holds each order only where it made that order.
                assert_eq!(
                    ended.marked,
                    first == First::Watch,
                    "the ask of a server that sends {sent:?} and then holds the connection ended as {ended:?}, where {first:?} ends its wait: the watch marks the connection in the one order and has not marked it in the other"
                );
                (ended, server)
            };
            let (by_read, read_server) = ended(by_read, First::Read);
            let (by_watch, watch_server) = ended(by_watch, First::Watch);
            let says = |said: &str| {
                said.starts_with(&format!("TimedOut: {part}"))
                    && said.ends_with(&format!("did not come within {wait:?}"))
            };
            assert!(
                says(&by_read.said) && by_watch.said == by_read.said,
                "a server that sends {sent:?} and then holds the connection gives {:?} where the timeout of the read ends the wait, and {:?} where the mark of the watch does, where both say that {part} did not come within {wait:?}: waited() in mock_api/client.rs says a wait that ran out alike whichever bound ended it (the module doc of client.rs, Every wait is bounded)",
                by_read.said,
                by_watch.said
            );
            // A server whose client left the connection open tells so after `within`.
            let saw = |tell: mpsc::Receiver<After>| tell.recv_timeout(CLIENT_WAIT).ok();
            let (read_server, watch_server) = (saw(read_server), saw(watch_server));
            let reset = Some(Err(io::ErrorKind::ConnectionReset));
            assert!(
                read_server == reset && watch_server == reset,
                "a server that sends {sent:?} and then holds the connection saw its client end by {read_server:?} where the timeout of the read ends the wait, and by {watch_server:?} where the mark of the watch does, where it reads a reset and nothing before it in both: Ok(0) is a close of the client's own, which a watch that shuts the socket down sends before the reset of the drop, and TimedOut a client that left the connection open. The watch marks a connection and holds no socket: Watch::run in mock_api/client.rs (the module doc of client.rs, Every wait is bounded)"
            );
        }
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
            // One byte of a header every 20 ms, far inside the wait of each read, until the test
            // ends: no read of the client runs out, so the mark of the watch alone can end the
            // ask. The channel is the timer, since no code sleeps. On a machine that holds this
            // thread longer than the wait of a read, the timeout of that read ends the ask, with
            // the same error.
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                stopped.recv_timeout(Wait::from_millis(20))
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
                    "a server that sends a byte of its head now and then holds the client past 20s, where the watch marks the connection at the end of its wait of {wait:?} and the reader looks at the mark before each read: a read of a marked connection is the wait that ran out. watch() and Kept::read in mock_api/client.rs"
                )
            })
            .expect_err("a server that never ends its head fails the ask");
        assert!(
            error.kind() == io::ErrorKind::TimedOut,
            "a server that sends a byte of its head now and then gives {error:?}, where the watch marks the connection at the end of its wait and a read of a marked connection is the wait that ran out: watch() and Kept::read in mock_api/client.rs"
        );
    }
}
