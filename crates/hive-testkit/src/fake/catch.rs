//! The stub daemon: a server of the loopback that takes what fake sessions send over HTTP, keeps
//! it in the order it came, and answers each as its test says.
//!
//! It stands in for the daemon in the tests of the fake harness and in a live play, until the
//! daemon takes hooks itself. It takes the HTTP hook and telemetry from a fake session, and the
//! command hook and the status line from the two shims of the program, each as a `POST` to the
//! path of its surface (`carry::path_of`), and keeps each as the [`Emitted`] that the session said.
//!
//! # HTTP
//!
//! It reads a request and writes its answer with the framing of the mock server
//! (`mock_api::http`), the one framing of HTTP of the kit: a head of at most 16 KiB, a body framed
//! by its length or in chunks, and one answer with `Connection: close`. What it does not take it
//! answers with the status that the mock gives the same fault, with no body, and keeps nothing of
//! it: `400` for a head or a framing that does not read, `431` for a head that is too long, `404`
//! for a path of no surface, `405` for a method other than `POST`, and `413` for a body past its
//! bound. An answer given before the end of its request is followed by a close in stages, as the
//! mock's is (the module doc of `mock_api/http.rs`).
//!
//! One piece is its own. The mock's framing reads a body of at most the bound of a body of the
//! API, 16 KiB, which the contract of the API sets for its routes and not for a hook: a hook
//! carries the input of a tool, which can be a whole file. So the catcher reads a body framed by
//! its length itself, within a bound of its own of 16 MiB, and leaves to the mock's framing only a
//! body in chunks, which neither a fake session nor a shim sends.
//!
//! # Connections
//!
//! It serves one connection at a time, in the order they come. It reads the whole request of a
//! hook before it answers it, and closes first, so that the place that a close leaves waiting is
//! its own and not a port of the client's machine. A hook that its test gives no answer is held
//! until its client ends the connection, and then reset. Every read and write waits at most
//! [`SERVER_WAIT`], by the timeout of its socket. An error of `accept` that does not pass, as
//! where no handle is left, can come again at once: it pauses the kit's tick after it before
//! it looks again, so that it does not spin on it, and it still ends at the drop.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::carry::surface_of;
use super::engine::{Emitted, Surface};
use crate::mock_api::http::{self, Body, Framing, Unread};
use crate::runner::process::{TICK, accept_error_passes, pause};

/// How long the catcher waits for each read and write of a connection, and for a client that it
/// gives no answer to to end its connection.
pub const SERVER_WAIT: Duration = Duration::from_secs(60);

/// How long the drop of a catcher waits for its server to end once woken: a read under way of the
/// connection that it serves, [`SERVER_WAIT`], and a second more for the connection that wakes it.
const ENDS_WITHIN: Duration = SERVER_WAIT.saturating_add(Duration::from_secs(1));

/// The most bytes of the body of a hook that the catcher reads, where the body is framed by its
/// length. The mock's framing holds a body to the 16 KiB of a body of the API (the module doc,
/// HTTP).
const BODY_MOST: u64 = 16 * 1024 * 1024;

/// What a catcher answers to one thing that it took: the body of its answer, or `None` to give no
/// answer and hold the connection until its client ends it.
pub type Answers = dyn Fn(&Emitted) -> Option<Vec<u8>> + Send + Sync;

/// The stub daemon of one test.
pub struct Catcher {
    address: SocketAddr,
    taken: Arc<Mutex<Vec<Emitted>>>,
    ending: Arc<AtomicBool>,
    server: Option<JoinHandle<()>>,
    /// Ends with the thread of the server, which holds its other end.
    ended: mpsc::Receiver<()>,
}

impl Catcher {
    /// Starts a catcher on a port of the loopback that the system hands out, answering as
    /// `answers` says.
    pub fn start(
        answers: impl Fn(&Emitted) -> Option<Vec<u8>> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let address = listener.local_addr()?;
        let taken = Arc::new(Mutex::new(Vec::new()));
        let ending = Arc::new(AtomicBool::new(false));
        let answers: Box<Answers> = Box::new(answers);
        let (ends, ended) = mpsc::channel::<()>();
        let server = {
            let (taken, ending) = (Arc::clone(&taken), Arc::clone(&ending));
            thread::Builder::new()
                .name("catcher".into())
                .spawn(move || {
                    let _ends = ends;
                    for stream in listener.incoming() {
                        if ending.load(Ordering::SeqCst) {
                            break;
                        }
                        match stream {
                            Ok(stream) => serve(&stream, &*answers, &taken),
                            // It can come again at once, as where no handle is left (the module
                            // doc, Connections).
                            Err(error) if !accept_error_passes(&error) => pause(TICK),
                            Err(_) => {}
                        }
                    }
                })?
        };
        Ok(Self {
            address,
            taken,
            ending,
            server: Some(server),
            ended,
        })
    }

    /// The address that sessions send to.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Everything taken so far, in the order it came.
    pub fn taken(&self) -> Vec<Emitted> {
        self.taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Catcher {
    /// Ends the server: a connection of its own wakes it, which it takes for the sign to end, and
    /// which ends with a reset once the server ended, so that it leaves no place waiting
    /// (`wake`). It waits for the server to end within [`SERVER_WAIT`] and a second more
    /// (`ENDS_WITHIN`), by the timeout of a channel that ends with the thread of the server, and
    /// joins the thread then. A server that has not ended by then, or that no connection woke, is
    /// left, and the drop says so on standard error.
    fn drop(&mut self) {
        self.ending.store(true, Ordering::SeqCst);
        let Some(server) = self.server.take() else {
            return;
        };
        let (address, ended) = (self.address, &self.ended);
        // A failed write of a message is let go: the drop never unwinds.
        let woken = wake(address, SERVER_WAIT, || {
            match ended.recv_timeout(ENDS_WITHIN) {
                Ok(()) | Err(RecvTimeoutError::Disconnected) => {
                    let _ = server.join();
                }
                Err(RecvTimeoutError::Timeout) => {
                    let _ = writeln!(
                        io::stderr(),
                        "hive-testkit: the catcher at {address} did not end within {ENDS_WITHIN:?}, and its thread is left"
                    );
                }
            }
        });
        if let Err(why) = woken {
            let _ = writeln!(
                io::stderr(),
                "hive-testkit: the catcher at {address} is left with its thread: the connection that wakes it failed ({why})"
            );
        }
    }
}

/// A request as the catcher reads it.
enum Asked {
    /// A hook of a surface, with its body.
    Hook(Surface, Vec<u8>),
    /// What the catcher answers with this status and keeps nothing of. `early` where the answer
    /// comes before the end of the request, which then closes in stages.
    Refused { status: u16, early: bool },
    /// Nothing to answer: the client ended the connection before a whole request, or a read failed
    /// or waited past [`SERVER_WAIT`].
    Gone,
}

/// Serves one connection: reads its request, keeps a hook, and answers it or holds it.
fn serve(stream: &TcpStream, answers: &Answers, taken: &Mutex<Vec<Emitted>>) {
    if stream.set_read_timeout(Some(SERVER_WAIT)).is_err()
        || stream.set_write_timeout(Some(SERVER_WAIT)).is_err()
    {
        return;
    }
    let mut reader = BufReader::new(stream);
    let mut out = stream;
    let (surface, bytes) = match request(&mut reader) {
        Asked::Hook(surface, bytes) => (surface, bytes),
        Asked::Refused { status, early } => {
            let allow = if status == 405 {
                vec![("Allow", "POST".to_owned())]
            } else {
                Vec::new()
            };
            let _ = http::write_answer(&mut out, status, allow, None, b"", false, None);
            if early {
                close_in_stages(stream, &mut reader);
            }
            return;
        }
        Asked::Gone => return,
    };
    let emitted = Emitted {
        surface,
        bytes,
        answered: !matches!(surface, Surface::Telemetry),
    };
    taken
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(emitted.clone());
    match answers(&emitted) {
        Some(answer) => {
            let json = Some(http::JSON.to_owned());
            let _ = http::write_answer(&mut out, 200, Vec::new(), json, &answer, false, None);
        }
        None => {
            // Held until the client ends the connection: what it sends meanwhile is read and
            // dropped, as after an answer that the mock gives early.
            http::Bounded::new(&mut reader).drain(http::DRAIN_MOST);
            reset(stream);
        }
    }
}

/// Reads one request: its head by the mock's framing, which says its surface and its method,
/// and then the body of a hook.
fn request(reader: &mut impl BufRead) -> Asked {
    let refused = |status, early| Asked::Refused { status, early };
    let head = match http::read_head(&mut http::Bounded::new(&mut *reader)) {
        Ok(head) => head,
        Err(Unread::Gone) => return Asked::Gone,
        Err(Unread::HeadTooLong) => return refused(431, true),
        Err(Unread::Malformed | Unread::Framing(_)) => return refused(400, true),
    };
    let early = head.framing != Framing::None;
    let Some(surface) = surface_of(&head.target) else {
        return refused(404, early);
    };
    if head.method != "POST" {
        return refused(405, early);
    }
    let body = match head.framing {
        // The piece of the catcher's own (the module doc, HTTP): `http::read_body` holds a body to
        // the bound of a body of the API, and the mock's framing has no read of a bound of its
        // caller's. The read is bounded before it is made, as every read of the mock's framing is.
        Framing::Length(length) if length > BODY_MOST => return refused(413, true),
        Framing::Length(length) => {
            let mut body = Vec::new();
            match reader.by_ref().take(length).read_to_end(&mut body) {
                Ok(_) if u64::try_from(body.len()).ok() == Some(length) => body,
                _ => return Asked::Gone,
            }
        }
        framing => match http::read_body(&mut http::Bounded::new(reader), framing) {
            Ok(Body::Bytes(body)) => body,
            Ok(Body::TooLong) => return refused(413, true),
            Err(Unread::Framing(_)) => return refused(400, true),
            Err(_) => return Asked::Gone,
        },
    };
    Asked::Hook(surface, body)
}

/// Closes a connection in stages after an answer given before the end of its request, as the mock
/// does: it stops writing, so that the client reads the answer and its end, then reads on and
/// drops what comes until the client closes, `http::DRAIN_MOST` bytes came, or a read waits past
/// [`SERVER_WAIT`]. The mock's own is a step of its server, which the catcher cannot call.
fn close_in_stages(stream: &TcpStream, reader: &mut impl BufRead) {
    let _ = stream.shutdown(Shutdown::Write);
    http::Bounded::new(reader).drain(http::DRAIN_MOST);
}

/// Ends a connection with a reset when it is dropped: no byte sent and no place left waiting. A
/// connection that wakes an accept is reset only once the accept took it ([`wake`]).
pub(crate) fn reset(stream: &TcpStream) {
    let _ = socket2::SockRef::from(stream).set_linger(Some(Duration::ZERO));
}

/// Wakes the accept of the listener at `address` with a connection of its own, made within
/// `wait`, runs `ended`, which waits until that accept took the connection and ended, and then
/// ends the connection with a reset ([`reset`]). The reset comes after the accept took the
/// connection: on Linux a reset that reaches the listener before the last acknowledgement of the
/// handshake ends the connection half made, which the listener then never hands out, and the
/// accept waits on. Where the connection is not made, as on a machine with no ephemeral port left,
/// `ended` does not run, and the error says why. The catcher, the installed harness in a folder and
/// the servers of the tests of a play and of a live run wake their accept so.
pub(crate) fn wake(address: SocketAddr, wait: Duration, ended: impl FnOnce()) -> io::Result<()> {
    let connection = TcpStream::connect_timeout(&address, wait)?;
    ended();
    reset(&connection);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use hive_api::contract::door::BODY_MOST as API_BODY_MOST;

    use super::*;
    use crate::fake::carry;
    use crate::mock_api::client::{self, CLIENT_WAIT};

    /// How long the test of a wake reads the side of the connection that the accept took, to see
    /// that no reset came while `ended` runs: far past what a reset on the loopback takes, and
    /// short, since a test that passes waits it out.
    const QUIET: Duration = Duration::from_millis(20);

    /// The connection that wakes an accept is reset only once `ended` returned, after the accept
    /// took it: the side that the accept took reads no reset while `ended` runs, and the reset
    /// after. On Linux a connection reset before its accept took it can be lost, and the accept
    /// then waits on: the drop of the server of a test of a play, which reset its connection at
    /// once and then joined its accept, hung so in a whole run of the kit under WSL.
    #[test]
    fn a_wake_is_reset_only_after_its_accept_ended() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|error| panic!("a listener of the loopback: {error}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("the address of the listener: {error}"));
        let (sent, taken) = mpsc::channel();
        let accept = thread::spawn(move || {
            let _ = sent.send(listener.accept().map(|(stream, _)| stream));
        });
        let mut seen = None;
        wake(address, SERVER_WAIT, || {
            let stream = taken
                .recv_timeout(SERVER_WAIT)
                .unwrap_or_else(|error| panic!("the accept took no connection: {error}"))
                .unwrap_or_else(|error| panic!("the accept failed: {error}"));
            let _ = accept.join();
            let _ = stream.set_read_timeout(Some(QUIET));
            let during = (&stream).read(&mut [0; 1]);
            seen = Some((stream, during));
        })
        .unwrap_or_else(|error| panic!("the wake did not connect: {error}"));
        let (stream, during) = seen.unwrap_or_else(|| panic!("wake ran no `ended`"));
        // A read whose timeout ran out, as each system says it: Windows now and then says error
        // 997 for it, which has no kind of its own (the module doc of `mock_api/client.rs`).
        assert!(
            matches!(&during, Err(error) if carry::ran_out(error)),
            "the side of the wake that the accept took read {during:?} while `ended` ran, where it reads nothing until `ended` returned: wake in fake/catch.rs resets its connection only after `ended`"
        );
        let _ = stream.set_read_timeout(Some(SERVER_WAIT));
        let after = (&stream).read(&mut [0; 1]).map_err(|error| error.kind());
        assert_eq!(
            after,
            Err(io::ErrorKind::ConnectionReset),
            "the wake ends with a reset after `ended`: wake in fake/catch.rs"
        );
    }

    /// A catcher that answers each hook with the count of its bytes.
    fn counting() -> Catcher {
        Catcher::start(|one| Some(one.bytes.len().to_string().into_bytes()))
            .unwrap_or_else(|error| panic!("the catcher did not start: {error}"))
    }

    /// A hook longer than a body of the API is taken whole and answered: the catcher reads a body
    /// framed by its length within its own bound, and not within the 16 KiB of the mock's framing.
    #[test]
    fn a_hook_longer_than_a_body_of_the_api_is_taken_whole() {
        let catcher = counting();
        let hook = vec![b'a'; 4 * API_BODY_MOST];
        let address = catcher.address().to_string();
        let answer = carry::ask(&address, "/hook/http", &hook, CLIENT_WAIT);
        assert!(
            matches!(&answer, Ok(Some(said)) if *said == hook.len().to_string().into_bytes()),
            "a hook of {} bytes was answered {answer:?}, where the catcher takes it whole and answers its count: request in crates/hive-testkit/src/fake/catch.rs reads a body framed by its length within BODY_MOST, where http::read_body holds it to the {API_BODY_MOST} bytes of a body of the API",
            hook.len()
        );
        assert_eq!(
            catcher.taken(),
            vec![Emitted {
                surface: Surface::HookHttp,
                bytes: hook,
                answered: true,
            }],
            "the catcher did not keep the long hook as it was sent"
        );
    }

    /// Sends `request` as it is on a connection of its own, and gives what came back up to the end
    /// of the connection, as text, and how the connection ended: `Ok` where the catcher closed it,
    /// and the error of the read where it was reset or the wait ran out.
    fn sent_as_is(address: SocketAddr, request: &[u8]) -> (String, io::Result<usize>) {
        let mut stream = TcpStream::connect_timeout(&address, CLIENT_WAIT)
            .unwrap_or_else(|error| panic!("the catcher took no connection: {error}"));
        stream
            .set_read_timeout(Some(CLIENT_WAIT))
            .and_then(|()| stream.set_write_timeout(Some(CLIENT_WAIT)))
            .and_then(|()| stream.write_all(request))
            .unwrap_or_else(|error| panic!("the request did not go out: {error}"));
        let mut answer = Vec::new();
        let ended = stream.read_to_end(&mut answer);
        (String::from_utf8_lossy(&answer).into_owned(), ended)
    }

    /// What is no hook of a surface is answered with the status that the mock gives the same
    /// fault, whether the catcher answers it before its body or after it, and nothing of it is
    /// kept. An answer given before the end of its request ends with the close of the catcher and
    /// not with a reset, which can take the answer from its client. The request answered `413`
    /// sends a body of half of what the close in stages drains, more than the reader of the
    /// catcher holds, so that a close at once would leave bytes of it unread and send a reset.
    #[test]
    fn what_is_no_hook_is_answered_with_the_status_of_its_fault_and_not_kept() {
        let catcher = counting();
        let address = catcher.address().to_string();
        let host = [("Host", address.clone())];
        for (method, path, body, status) in [
            ("GET", "/hook/http", &b""[..], 405),
            ("PUT", "/telemetry", &b"{}"[..], 405),
            ("POST", "/elsewhere", &b"{}"[..], 404),
        ] {
            let answer = client::ask_within(&address, method, path, &host, body, CLIENT_WAIT)
                .unwrap_or_else(|error| panic!("`{method} {path}` got no answer: {error}"));
            assert_eq!(
                answer.status, status,
                "`{method} {path}` was answered {}, where it is no hook: request in crates/hive-testkit/src/fake/catch.rs",
                answer.status
            );
        }
        for (request, status) in [
            ("POST /hook/http HTTP/1.1 more\r\n\r\n".to_owned(), 400),
            (
                format!(
                    "POST /hook/http HTTP/1.1\r\nX: {}\r\n\r\n",
                    "a".repeat(http::HEAD_MOST)
                ),
                431,
            ),
            (
                format!(
                    "POST /hook/http HTTP/1.1\r\nContent-Length: {}\r\n\r\n{}",
                    BODY_MOST + 1,
                    "a".repeat(http::DRAIN_MOST / 2)
                ),
                413,
            ),
            (
                "POST /hook/http HTTP/1.1\r\nTransfer-Encoding: gzip\r\n\r\n{}".to_owned(),
                400,
            ),
        ] {
            let (answered, ended) = sent_as_is(catcher.address(), request.as_bytes());
            let shown: String = request.chars().take(80).collect();
            assert!(
                answered.starts_with(&format!("HTTP/1.1 {status} ")),
                "the request {shown:?} was answered {answered:?}, where the catcher answers it {status}: request in crates/hive-testkit/src/fake/catch.rs"
            );
            assert!(
                ended.is_ok(),
                "the answer to {shown:?} ended with {ended:?}, where the catcher closes after it in stages, so that no reset takes it from its client: close_in_stages in crates/hive-testkit/src/fake/catch.rs"
            );
        }
        assert_eq!(
            catcher.taken(),
            Vec::new(),
            "the catcher kept what is no hook"
        );
    }
}
