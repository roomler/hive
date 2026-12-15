//! The HTTP/1.1 of the mock server, on std: the requests of a connection read one after another,
//! the head and the body of each bounded, and each answer written whole, or the head of a stream.
//! An answer after which the mock closes the connection says `Connection: close` ([`Then`]), and
//! the mock keeps a connection for another request where the request lets it ([`Head::keeps`]):
//! the contract leaves that to each server (the module doc of `serve.rs`, The connections).
//!
//! The contract bounds the body ([`BODY_MOST`]) and leaves the head to each server, which answers
//! a head that does not read, or is too large, with its own `400` or `431` and no body of the
//! contract. The mock reads a head of at most [`HEAD_MOST`] bytes and answers a longer one with a
//! bare `431`, and a head that is no request of HTTP/1.1 with a bare `400`. A `Content-Length` that
//! the mock cannot hold as a number is such a head. A body is framed by `Content-Length` or by
//! `Transfer-Encoding: chunked`, never by both, and a framing that does not read is
//! `400 bad_body`. A chunked body may carry an extension after a chunk's size (RFC 9112, 7.1.1) and
//! a trailer section after its last chunk (7.1.2): the mock passes over the one and reads and drops
//! the other.
//!
//! The mock reads the head first ([`read_head`]) and asks the door on it. It reads the body
//! ([`read_body`]) only of a request that passed: a request that breaks a rule of the door is
//! answered with that rule's refusal whatever its body is, and its body is never read.
//!
//! Every byte of a request comes through one reader, [`Bounded`], and every read of it is bounded
//! before it is made: the head by [`HEAD_MOST`], the body by [`BODY_MOST`], each line of a chunk's
//! size by [`CHUNK_LINE_MOST`], the whole framing of a chunked body, its trailer section among it,
//! by [`FRAMING_MOST`], and what it reads on after an answer given before the end of a request by
//! [`DRAIN_MOST`], which it drops. A size is compared with what is left before anything is added to
//! it. So a client that never stops sending is read no further than those bounds together,
//! whatever it sends.
//!
//! An answer given before the end of a request, a refusal at the door before a body or a body past
//! [`BODY_MOST`], is followed by a close in stages (RFC 9112, 9.6; the module doc of `door.rs`,
//! "The connection"): the mock stops writing, reads on and drops what comes until the client
//! closes, [`DRAIN_MOST`] bytes came, or a read waits longer than its timeout, and closes then. An
//! answer closed at once while the client is still writing can reach the client as a reset of the
//! connection, which loses the answer.

use std::io::{self, BufRead, Write};

use hive_api::contract::door::BODY_MOST;

/// The longest head of a request that the mock reads, in bytes: the request line and the headers
/// with their line ends, and the empty line that ends them.
pub const HEAD_MOST: usize = 16 * 1024;

/// The longest line of a chunk's size that the mock reads, with its extension and its line end.
pub const CHUNK_LINE_MOST: usize = 1024;

/// The most bytes of framing of one chunked body that the mock reads beside its data: the lines of
/// the sizes, the line ends after each chunk, and the trailer section. A body framed with more is
/// `400 bad_body`.
pub const FRAMING_MOST: usize = 4 * 1024;

/// The most bytes that the mock reads on and drops after an answer that it gave before the end of
/// a request, so that a client that is still sending reads the answer rather than a reset. What a
/// client sends beyond it is left unread, and the client may see a reset.
pub const DRAIN_MOST: usize = 64 * 1024;

/// The content type of every answer of the API but the stream.
pub(crate) const JSON: &str = "application/json";

/// The head of one request as it was read.
#[derive(Debug)]
pub(crate) struct Head {
    /// The method, as it came.
    pub method: String,
    /// The path with its query, as it came.
    pub target: String,
    /// The headers, by name and value, in their order.
    pub headers: Vec<(String, String)>,
    /// How the body is framed, as the headers say.
    pub framing: Framing,
    /// Whether the request lets the server keep the connection for another: a request of HTTP/1.1
    /// with no `close` among the values of its `Connection` (RFC 9112, 9.3). A request of HTTP/1.0
    /// is the last of its connection.
    pub keeps: bool,
}

/// What the mock does with a connection after an answer, which the head of the answer says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Then {
    /// It reads the next request. The answer says nothing of the connection, which HTTP/1.1 keeps.
    Keep,
    /// It closes the connection, and the answer says `Connection: close`.
    Close,
}

/// How the body of a request is framed, as its head says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Framing {
    /// No body.
    None,
    /// A body of this many bytes, by `Content-Length`.
    Length(u64),
    /// A body in chunks, by `Transfer-Encoding: chunked`.
    Chunked,
    /// A framing that does not read: `400 bad_body` once the request passed the door.
    Broken(&'static str),
}

/// One request read whole: its head and its body.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct Request {
    /// The head.
    pub head: Head,
    /// The body.
    pub body: Body,
}

/// The body of a request.
#[derive(Debug)]
pub(crate) enum Body {
    /// The body, of at most [`BODY_MOST`] bytes.
    Bytes(Vec<u8>),
    /// A body longer than [`BODY_MOST`], whose rest is left unread.
    TooLong,
}

impl Body {
    /// The body as the readers of the contract take it: a body past [`BODY_MOST`] stands as that
    /// many bytes and one more, so that the reader of the route refuses it in its own words.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        match self {
            Self::Bytes(bytes) => bytes.clone(),
            Self::TooLong => vec![0; BODY_MOST + 1],
        }
    }
}

/// Why a request was not read.
#[derive(Debug)]
pub(crate) enum Unread {
    /// The client closed the connection before a request, or the socket failed.
    Gone,
    /// A head longer than [`HEAD_MOST`]: a bare `431`.
    HeadTooLong,
    /// A head that is no request of HTTP/1.1: a bare `400`.
    Malformed,
    /// A body whose framing does not read: `400 bad_body`.
    Framing(&'static str),
}

/// One line as [`Bounded::line`] read it.
enum Line {
    /// The line with its `\n`, within the bound.
    Whole(Vec<u8>),
    /// As many bytes as the bound and no `\n` among them.
    Over,
    /// What came before the client closed, with no `\n`.
    Ended(Vec<u8>),
}

/// The one reader of a request: every read from the socket goes through it, and each is bounded
/// by its caller before it is made.
pub(crate) struct Bounded<'a, R> {
    inner: &'a mut R,
}

impl<'a, R: BufRead> Bounded<'a, R> {
    /// A reader of `inner`.
    pub(crate) fn new(inner: &'a mut R) -> Self {
        Self { inner }
    }

    /// One line of at most `most` bytes with its `\n`. No more than `most` bytes are taken.
    fn line(&mut self, most: usize) -> Result<Line, Unread> {
        let mut line = Vec::new();
        io::Read::take(&mut *self.inner, most as u64)
            .read_until(b'\n', &mut line)
            .map_err(|_| Unread::Gone)?;
        Ok(if line.ends_with(b"\n") {
            Line::Whole(line)
        } else if line.len() == most {
            Line::Over
        } else {
            Line::Ended(line)
        })
    }

    /// Reads and drops at most `count` bytes, up to the close of the client, a read that fails, or
    /// a read that waits past the timeout of the socket.
    pub(crate) fn drain(&mut self, count: usize) {
        let _ = io::copy(
            &mut io::Read::take(&mut *self.inner, count as u64),
            &mut io::sink(),
        );
    }

    /// Exactly `count` bytes, which the caller has held to its bound.
    fn exact(&mut self, count: usize) -> Result<Vec<u8>, Unread> {
        let mut bytes = vec![0; count];
        self.inner
            .read_exact(&mut bytes)
            .map_err(|_| Unread::Gone)?;
        Ok(bytes)
    }
}

/// Reads one request whole: its head, then its body.
#[cfg(test)]
pub(crate) fn read_request(reader: &mut impl BufRead) -> Result<Request, Unread> {
    let mut reader = Bounded::new(reader);
    let head = read_head(&mut reader)?;
    let body = read_body(&mut reader, head.framing)?;
    Ok(Request { head, body })
}

/// Reads the head of one request, up to [`HEAD_MOST`] bytes, and reads no byte of its body.
pub(crate) fn read_head<R: BufRead>(reader: &mut Bounded<'_, R>) -> Result<Head, Unread> {
    let mut lines = Vec::new();
    let mut left = HEAD_MOST;
    loop {
        let mut line = match reader.line(left)? {
            Line::Whole(line) => line,
            Line::Over => return Err(Unread::HeadTooLong),
            Line::Ended(line) if line.is_empty() && lines.is_empty() => return Err(Unread::Gone),
            Line::Ended(_) => return Err(Unread::Malformed),
        };
        left -= line.len();
        line.pop();
        if line.ends_with(b"\r") {
            line.pop();
        }
        if line.is_empty() {
            if lines.is_empty() {
                continue;
            }
            break;
        }
        lines.push(String::from_utf8(line).map_err(|_| Unread::Malformed)?);
    }
    let (method, target, version) = request_line(&lines[0])?;
    let mut headers = Vec::new();
    for line in &lines[1..] {
        headers.push(header(line)?);
    }
    let framing = framing(&headers)?;
    let closes = values(&headers, "connection").iter().any(|value| {
        value
            .split(',')
            .any(|option| option.trim().eq_ignore_ascii_case("close"))
    });
    Ok(Head {
        method,
        target,
        headers,
        framing,
        keeps: version == "HTTP/1.1" && !closes,
    })
}

/// The method, the target and the version of the request line `<method> <target> HTTP/1.1`.
fn request_line(line: &str) -> Result<(String, String, &str), Unread> {
    let mut parts = line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Unread::Malformed);
    };
    let token = !method.is_empty() && method.bytes().all(|b| b.is_ascii_alphabetic());
    let known = version == "HTTP/1.1" || version == "HTTP/1.0";
    if token && known && target.starts_with('/') {
        Ok((method.to_owned(), target.to_owned(), version))
    } else {
        Err(Unread::Malformed)
    }
}

/// One header, `name: value`, the value without the spaces around it.
fn header(line: &str) -> Result<(String, String), Unread> {
    let (name, value) = line.split_once(':').ok_or(Unread::Malformed)?;
    let token = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b));
    if !token {
        return Err(Unread::Malformed);
    }
    Ok((name.to_owned(), value.trim_matches([' ', '\t']).to_owned()))
}

/// The values of the header `name`, in any case.
fn values<'a>(headers: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    headers
        .iter()
        .filter(|(given, _)| given.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
        .collect()
}

/// How the body is framed, by the headers. A `Content-Length` that is no number that the mock can
/// hold is a head that does not read; a framing that the mock does not take is a framing that
/// does not read, which it answers only once the request passed the door.
fn framing(headers: &[(String, String)]) -> Result<Framing, Unread> {
    let lengths = values(headers, "content-length");
    let codings = values(headers, "transfer-encoding");
    Ok(match (lengths.as_slice(), codings.as_slice()) {
        ([], []) => Framing::None,
        ([length], []) => {
            let digits = !length.is_empty() && length.bytes().all(|b| b.is_ascii_digit());
            let length: u64 = length
                .parse()
                .ok()
                .filter(|_| digits)
                .ok_or(Unread::Malformed)?;
            if length == 0 {
                Framing::None
            } else {
                Framing::Length(length)
            }
        }
        ([], [coding]) if coding.eq_ignore_ascii_case("chunked") => Framing::Chunked,
        ([], _) => Framing::Broken("the only Transfer-Encoding that the server reads is chunked"),
        _ => Framing::Broken(
            "a body is framed by one Content-Length or by Transfer-Encoding, and never by both",
        ),
    })
}

/// The body of a request whose head was read, by its framing: up to [`BODY_MOST`] bytes, and a
/// longer one as [`Body::TooLong`] with its rest unread.
pub(crate) fn read_body<R: BufRead>(
    reader: &mut Bounded<'_, R>,
    framing: Framing,
) -> Result<Body, Unread> {
    match framing {
        Framing::None => Ok(Body::Bytes(Vec::new())),
        Framing::Length(length) => match usize::try_from(length) {
            Ok(length) if length <= BODY_MOST => reader.exact(length).map(Body::Bytes),
            _ => Ok(Body::TooLong),
        },
        Framing::Chunked => chunked(reader),
        Framing::Broken(why) => Err(Unread::Framing(why)),
    }
}

/// A chunked body, up to [`BODY_MOST`] bytes of data and [`FRAMING_MOST`] of framing, its trailer
/// section read and dropped.
fn chunked<R: BufRead>(reader: &mut Bounded<'_, R>) -> Result<Body, Unread> {
    const OVER: &str = "a line of a chunk's size is longer than 1024 bytes, or the framing of the body, its trailer section among it, longer than 4096";
    let mut bytes = Vec::new();
    let mut framing = FRAMING_MOST;
    loop {
        let line = match reader.line(CHUNK_LINE_MOST.min(framing))? {
            Line::Whole(line) => line,
            Line::Over => return Err(Unread::Framing(OVER)),
            Line::Ended(_) => return Err(Unread::Gone),
        };
        framing -= line.len();
        let size = chunk_size(&line).ok_or(Unread::Framing(
            "a chunk's size is no number of hexadecimal digits",
        ))?;
        if size == 0 {
            loop {
                let line = match reader.line(framing)? {
                    Line::Whole(line) => line,
                    Line::Over => return Err(Unread::Framing(OVER)),
                    Line::Ended(_) => return Err(Unread::Gone),
                };
                framing -= line.len();
                if line == b"\r\n" || line == b"\n" {
                    return Ok(Body::Bytes(bytes));
                }
            }
        }
        if size > BODY_MOST - bytes.len() {
            return Ok(Body::TooLong);
        }
        bytes.extend(reader.exact(size)?);
        if framing < 2 {
            return Err(Unread::Framing(
                "the framing of the body is longer than 4096 bytes",
            ));
        }
        framing -= 2;
        if reader.exact(2)? != b"\r\n" {
            return Err(Unread::Framing("a chunk does not end with a line end"));
        }
    }
}

/// The size of a chunk from its line: hexadecimal digits, then an extension after `;` or none.
/// A size past what a `usize` holds does not read.
fn chunk_size(line: &[u8]) -> Option<usize> {
    let line = line.strip_suffix(b"\n")?;
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let digits = line.split(|b| *b == b';').next()?;
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    usize::from_str_radix(core::str::from_utf8(digits).ok()?, 16).ok()
}

/// The reason phrase of a status.
fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        410 => "Gone",
        413 => "Content Too Large",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    }
}

/// Writes the head of an answer: the status line, the headers given, and `Connection: close`.
pub(crate) fn write_head(
    out: &mut impl Write,
    status: u16,
    headers: &[(&str, String)],
) -> io::Result<()> {
    write_head_then(out, status, headers, Then::Close)
}

/// Writes the head of an answer: the status line, the headers given, and `Connection: close`
/// where the connection ends after the answer.
pub(crate) fn write_head_then(
    out: &mut impl Write,
    status: u16,
    headers: &[(&str, String)],
    then: Then,
) -> io::Result<()> {
    let mut head = format!("HTTP/1.1 {status} {}\r\n", reason(status));
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if then == Then::Close {
        head.push_str("Connection: close\r\n");
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes())
}

/// Writes a whole answer, after which the connection ends: as [`write_answer_then`] does with
/// [`Then::Close`].
pub(crate) fn write_answer(
    out: &mut impl Write,
    status: u16,
    headers: Vec<(&str, String)>,
    content_type: Option<String>,
    body: &[u8],
    head: bool,
    chunks: Option<usize>,
) -> io::Result<()> {
    write_answer_then(
        out,
        status,
        headers,
        content_type,
        body,
        head,
        chunks,
        Then::Close,
    )
}

/// Writes a whole answer: the head with the headers given, the `Content-Type` of a body where it
/// has one, and its `Content-Length`, or `Transfer-Encoding: chunked` where `chunks` names the most
/// bytes of a chunk, and `Connection: close` where `then` closes the connection, then the body, in
/// chunks of at most that many bytes and the last. An answer to `HEAD` (`head`) has the same head
/// and no body.
#[expect(
    clippy::too_many_arguments,
    reason = "the parts of one answer, and what follows it on the connection, each of which a caller gives of its own"
)]
pub(crate) fn write_answer_then(
    out: &mut impl Write,
    status: u16,
    mut headers: Vec<(&str, String)>,
    content_type: Option<String>,
    body: &[u8],
    head: bool,
    chunks: Option<usize>,
    then: Then,
) -> io::Result<()> {
    if let Some(content_type) = content_type {
        headers.push(("Content-Type", content_type));
    }
    if chunks.is_some() {
        headers.push(("Transfer-Encoding", "chunked".to_owned()));
    } else {
        headers.push(("Content-Length", body.len().to_string()));
    }
    write_head_then(out, status, &headers, then)?;
    if !head {
        if let Some(most) = chunks {
            write_chunks(out, body, most)?;
            out.write_all(b"0\r\n\r\n")?;
        } else {
            out.write_all(body)?;
        }
    }
    out.flush()
}

/// Writes `bytes` as chunks of at most `most` bytes each, its size in hexadecimal before each.
/// No bytes are no chunk, since an empty chunk is the last. The chunks are framed in one buffer
/// and written at once: three writes to the socket for each chunk of one byte made a whole log
/// of the seed outlast [`Options::request`](super::serve::Options::request) on a loaded host,
/// and the reaper shut the connection within a chunk.
pub(crate) fn write_chunks(out: &mut impl Write, bytes: &[u8], most: usize) -> io::Result<()> {
    let most = most.max(1);
    let mut framed = Vec::with_capacity(bytes.len() + bytes.len().div_ceil(most) * 12);
    for chunk in bytes.chunks(most) {
        framed.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        framed.extend_from_slice(chunk);
        framed.extend_from_slice(b"\r\n");
    }
    out.write_all(&framed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &[u8]) -> Result<Request, Unread> {
        read_request(&mut io::BufReader::new(text))
    }

    #[test]
    fn a_request_is_read_with_its_headers_and_its_body() {
        let request = read(
            b"POST /v1/open?x=1 HTTP/1.1\r\nHost: 127.0.0.1:1\r\nContent-Length: 4\r\n\r\nbody",
        )
        .expect("a request");
        assert_eq!(request.head.method, "POST");
        assert_eq!(request.head.target, "/v1/open?x=1");
        assert_eq!(
            request.head.headers[0],
            ("Host".to_owned(), "127.0.0.1:1".to_owned())
        );
        assert_eq!(request.body.bytes(), b"body");
        let chunked = read(
            b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n1\r\nc\r\n0\r\n\r\n",
        )
        .expect("a chunked request");
        assert_eq!(chunked.body.bytes(), b"abc");
    }

    #[test]
    fn a_request_of_http_1_1_keeps_its_connection_unless_it_says_close() {
        for (head, keeps) in [
            (&b"GET / HTTP/1.1\r\n\r\n"[..], true),
            (b"GET / HTTP/1.1\r\nConnection: keep-alive\r\n\r\n", true),
            (b"GET / HTTP/1.1\r\nConnection: close\r\n\r\n", false),
            (
                b"GET / HTTP/1.1\r\nconnection: Keep-Alive, CLOSE\r\n\r\n",
                false,
            ),
            (
                b"GET / HTTP/1.1\r\nConnection: x\r\nConnection: close\r\n\r\n",
                false,
            ),
            (b"GET / HTTP/1.0\r\n\r\n", false),
        ] {
            let read = read(head).map(|request| request.head.keeps);
            assert!(
                matches!(read, Ok(kept) if kept == keeps),
                "the request {:?} is read to {read:?}, where it lets the server keep the connection: {keeps}. A request of HTTP/1.1 keeps it unless a value of its Connection is close, whatever its case (RFC 9112, 9.3): read_head in mock_api/http.rs",
                String::from_utf8_lossy(head)
            );
        }
    }

    #[test]
    fn the_head_and_the_body_are_bounded() {
        let long = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(HEAD_MOST));
        assert!(
            matches!(read(long.as_bytes()), Err(Unread::HeadTooLong)),
            "a head past HEAD_MOST is refused as too long"
        );
        let large = format!(
            "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            BODY_MOST + 1
        );
        let request = read(large.as_bytes()).expect("a head");
        assert!(
            matches!(request.body, Body::TooLong),
            "a body declared past BODY_MOST is too long"
        );
        assert_eq!(request.body.bytes().len(), BODY_MOST + 1);
        let chunk = format!(
            "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n",
            BODY_MOST + 1
        );
        assert!(
            matches!(read(chunk.as_bytes()).map(|r| r.body), Ok(Body::TooLong)),
            "chunks past BODY_MOST are too long"
        );
    }

    #[test]
    fn a_head_or_a_framing_that_does_not_read_is_refused() {
        for head in [
            &b"GET / HTTP/1.1 more\r\n\r\n"[..],
            b"GET nothing HTTP/1.1\r\n\r\n",
            b"GET / HTTP/1.1\r\nno colon\r\n\r\n",
            b"GET / HTTP/1.1\r\n",
        ] {
            assert!(matches!(read(head), Err(Unread::Malformed)), "{head:?}");
        }
        let past_every_number = format!(
            "POST / HTTP/1.1\r\nContent-Length: 1{}\r\n\r\n",
            "0".repeat(30)
        );
        for head in [
            past_every_number.as_bytes(),
            b"POST / HTTP/1.1\r\nContent-Length: -1\r\n\r\n",
            b"POST / HTTP/1.1\r\nContent-Length: x\r\n\r\n",
        ] {
            let read = read(head);
            assert!(
                matches!(read, Err(Unread::Malformed)),
                "the head {:?} is read to {read:?}, where a Content-Length that the server cannot hold as a number is a head that does not read, a bare 400: framing() in http.rs",
                String::from_utf8_lossy(head)
            );
        }
        for head in [
            &b"POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\nab"[..],
            b"POST / HTTP/1.1\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n",
            b"POST / HTTP/1.1\r\nTransfer-Encoding: gzip\r\n\r\n",
        ] {
            assert!(matches!(read(head), Err(Unread::Framing(_))), "{head:?}");
        }
        assert!(
            matches!(read(b""), Err(Unread::Gone)),
            "a client that sends nothing is gone"
        );
    }

    /// A client that never stops sending: `start`, then `again` over and over, with a count of
    /// every byte that the server took.
    struct Endless {
        start: Vec<u8>,
        again: Vec<u8>,
        taken: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl io::Read for Endless {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let taken = self.taken.get();
            for (at, byte) in buf.iter_mut().enumerate() {
                let n = taken + at;
                *byte = match self.start.get(n) {
                    Some(byte) => *byte,
                    None => self.again[(n - self.start.len()) % self.again.len()],
                };
            }
            self.taken.set(taken + buf.len());
            Ok(buf.len())
        }
    }

    /// The buffer between the socket and the reader in the test: small, so that what the reader
    /// takes is close to what it asks.
    const BUFFER: usize = 64;

    #[test]
    fn a_client_that_never_stops_sending_is_read_no_further_than_the_bounds_in_every_state() {
        let head =
            |more: &str| format!("POST /v1/open HTTP/1.1\r\nHost: 127.0.0.1:1\r\n{more}\r\n");
        let chunked = head("Transfer-Encoding: chunked\r\n");
        let large = format!("{:x}\r\n{}\r\n", 4096, "a".repeat(4096));
        // Each state of the parser: what the client sends first, what it sends then without end,
        // how the read ends, and the most that it may take beyond what came first.
        let states: Vec<(&str, String, Vec<u8>, &str, usize)> = vec![
            (
                "the request line",
                String::new(),
                b"a".to_vec(),
                "HeadTooLong",
                HEAD_MOST,
            ),
            (
                "a header",
                "GET / HTTP/1.1\r\nX: ".to_owned(),
                b"a".to_vec(),
                "HeadTooLong",
                HEAD_MOST,
            ),
            (
                "the headers",
                "GET / HTTP/1.1\r\n".to_owned(),
                b"X: a\r\n".to_vec(),
                "HeadTooLong",
                HEAD_MOST,
            ),
            (
                "the empty lines before a request",
                String::new(),
                b"\r\n".to_vec(),
                "HeadTooLong",
                HEAD_MOST,
            ),
            (
                "a body declared past the most",
                head(&format!(
                    "Content-Length: {}
",
                    u64::MAX
                )),
                b"a".to_vec(),
                "TooLong",
                0,
            ),
            (
                "a body by its length",
                head(&format!("Content-Length: {BODY_MOST}\r\n")),
                b"a".to_vec(),
                "Bytes",
                BODY_MOST,
            ),
            (
                "a line of a chunk's size",
                chunked.clone(),
                b"1".to_vec(),
                "Framing",
                CHUNK_LINE_MOST,
            ),
            (
                "an extension of a chunk's size",
                format!("{chunked}1;"),
                b"x".to_vec(),
                "Framing",
                CHUNK_LINE_MOST,
            ),
            (
                "chunks of one byte",
                chunked.clone(),
                b"1\r\na\r\n".to_vec(),
                "Framing",
                FRAMING_MOST + BODY_MOST,
            ),
            (
                "large chunks",
                chunked.clone(),
                large.into_bytes(),
                "TooLong",
                FRAMING_MOST + BODY_MOST,
            ),
            (
                "a line of the trailer section",
                format!("{chunked}0\r\n"),
                b"a".to_vec(),
                "Framing",
                FRAMING_MOST,
            ),
            (
                "the lines of the trailer section",
                format!("{chunked}0\r\n"),
                b"X: a\r\n".to_vec(),
                "Framing",
                FRAMING_MOST,
            ),
            (
                "the end of a chunk",
                format!("{chunked}1\r\na"),
                b"b".to_vec(),
                "Framing",
                2,
            ),
            (
                "a size past every number",
                chunked.clone(),
                b"f".to_vec(),
                "Framing",
                CHUNK_LINE_MOST,
            ),
        ];
        for (state, start, again, ends, most) in states {
            let taken = std::rc::Rc::new(std::cell::Cell::new(0));
            let endless = Endless {
                start: start.clone().into_bytes(),
                again,
                taken: std::rc::Rc::clone(&taken),
            };
            let read = read_request(&mut io::BufReader::with_capacity(BUFFER, endless));
            let ended = match &read {
                Ok(Request {
                    body: Body::Bytes(_),
                    ..
                }) => "Bytes",
                Ok(Request {
                    body: Body::TooLong,
                    ..
                }) => "TooLong",
                Err(Unread::HeadTooLong) => "HeadTooLong",
                Err(Unread::Framing(_)) => "Framing",
                Err(Unread::Malformed) => "Malformed",
                Err(Unread::Gone) => "Gone",
            };
            assert_eq!(
                ended, ends,
                "a client that sends without end in {state} is read to {read:?}, where the read ends as {ends}"
            );
            let bound = start.len() + most + BUFFER;
            assert!(
                taken.get() <= bound,
                "the server takes {} bytes of a client that sends without end in {state}, more than the {bound} of its bounds: every read of a request goes through Bounded in http.rs, bounded before it is made",
                taken.get()
            );
        }
    }

    #[test]
    fn a_chunked_body_ends_with_an_empty_line_and_its_sizes_are_compared_before_they_are_added() {
        let chunked = "POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n";
        for (good, why) in [
            (format!("{chunked}2;x=y\r\nab\r\n0\r\n\r\n"), "an extension"),
            (
                format!(
                    "{chunked}2;name=\"{}\"\r\nab\r\n0;last\r\n\r\n",
                    "v".repeat(200)
                ),
                "an extension longer than 64 bytes",
            ),
            (
                format!("{chunked}2\r\nab\r\n0\r\nOne: x\r\nTwo: y\r\n\r\n"),
                "a trailer section",
            ),
            (
                format!("{chunked}2\nab\r\n0\nOne: x\n\n"),
                "a trailer section with bare line feeds",
            ),
        ] {
            let read = read(good.as_bytes());
            assert!(
                matches!(&read, Ok(request) if request.body.bytes() == b"ab"),
                "a chunked body with {why} is read to {read:?}, where the server passes over a chunk extension (RFC 9112, 7.1.1) and reads and drops a trailer section (7.1.2): chunked() in http.rs"
            );
        }
        for (bad, why) in [
            (
                format!("{chunked}1\r\nab\r\n0\r\n\r\n"),
                "a chunk longer than its size",
            ),
            (format!("{chunked}\r\n"), "an empty size"),
            (format!("{chunked}g\r\n"), "a size that is no hexadecimal"),
            (
                format!("{chunked}{}\r\n", "f".repeat(17)),
                "a size past what a usize holds",
            ),
        ] {
            assert!(
                matches!(read(bad.as_bytes()), Err(Unread::Framing(_))),
                "{why} reads as a chunked body: chunked() in http.rs"
            );
        }
        let past = format!(
            "{chunked}{BODY_MOST:x}\r\n{}\r\n{:x}\r\n",
            "a".repeat(BODY_MOST),
            usize::MAX
        );
        assert!(
            matches!(read(past.as_bytes()).map(|r| r.body), Ok(Body::TooLong)),
            "a size that would overflow the body once added is not refused as too long"
        );
    }
}
