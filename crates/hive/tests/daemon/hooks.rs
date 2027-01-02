//! The hooks over the socket: kept connections, the proven hello, the bound of an idle connection
//! and the limit of the connections, and the stop beside connections that idle.
//!
//! Each test starts a daemon in the process of the test, in a home of its own, within bounds of
//! its own (`listen::Bounds`), so that a bound that a test reaches is a fraction of a second and
//! one that it must not reach is an hour. The daemon serves on a thread of the test until the test
//! stops it. No test waits for real time but through the timeouts of its sockets and channels.

use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpStream};
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive::cli::client::read_answer;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::read_api_file;
use hive::daemon::hub::HOOK_MOST;
use hive::daemon::listen::{Bounds, CONNECTIONS_MOST, Config, serve_within, start};
use hive_api::contract::door::ApiFile;
use hive_api::contract::proof::{NONCE, Nonce, PROOF};
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use tokio::sync::oneshot;

/// The most that a test waits for each step, a socket and channel timeout: a bound far past what a
/// step takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(30);

/// A bound that no test reaches: an hour.
const NEVER: Duration = Duration::from_secs(3600);

/// A bound that a test waits for: a fraction of a second, far below [`WAIT`].
const SHORT: Duration = Duration::from_millis(200);

/// A daemon of a test, serving on a thread.
struct Serving {
    home: Home,
    file: ApiFile,
    stop: Option<oneshot::Sender<()>>,
    end: mpsc::Receiver<io::Result<()>>,
}

impl Serving {
    /// A daemon started in a home of its own, on a simulated clock and seeded randomness, which
    /// serves within `bounds`.
    fn start(word: &str, bounds: Bounds) -> Self {
        let home = Home::new(word).expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
        hive::daemon::kept::keep_a_port_of_the_system(home.folder(), at).expect("a port is kept");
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
        let file = read_api_file(home.folder()).expect("api.json is written at the start");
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
        Self {
            home,
            file,
            stop: Some(stop),
            end,
        }
    }

    /// A new connection to the daemon, with the timeouts of a test.
    fn connected(&self) -> TcpStream {
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.file.port))
            .unwrap_or_else(|why| panic!("no connection to the daemon of the test: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream
    }

    /// The head of `method target` up to its credential, with `more` lines after it, and the end of
    /// a head with a body of `length` bytes.
    fn head(&self, method: &str, target: &str, more: &str, length: usize) -> String {
        format!(
            "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\n{more}Content-Length: {length}\r\n\r\n",
            self.file.port,
            self.file.token.as_str()
        )
    }

    /// Stops the daemon, and waits within [`WAIT`] until its serving ended well and its `api.json`
    /// is gone.
    fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.end
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the serving did not end within {WAIT:?}: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
        assert!(
            read_api_file(self.home.folder()).is_err(),
            "the daemon removes api.json at its stop"
        );
    }
}

/// The bounds of a test that reaches none of them.
const LONG: Bounds = Bounds {
    head: NEVER,
    body: NEVER,
    drain: SHORT,
    grace: SHORT,
    idle: NEVER,
    write: NEVER,
    spool: NEVER,
    ruled: NEVER,
    steer: NEVER,
    search: NEVER,
};

/// The next answer on a kept connection, whole: its head and the body of its length.
fn next_answer(mut stream: &TcpStream) -> Vec<u8> {
    let mut answer = Vec::new();
    let mut byte = [0_u8; 1];
    while !answer.ends_with(b"\r\n\r\n") {
        stream
            .read_exact(&mut byte)
            .unwrap_or_else(|why| panic!("the head of the answer does not come: {why}"));
        answer.push(byte[0]);
    }
    let length = header(&answer, "content-length")
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or_default();
    let mut body = vec![0; length];
    stream
        .read_exact(&mut body)
        .unwrap_or_else(|why| panic!("the body of the answer does not come: {why}"));
    answer.extend_from_slice(&body);
    answer
}

/// The value of the header `name` of an answer, where it has one.
fn header(answer: &[u8], name: &str) -> Option<String> {
    String::from_utf8_lossy(answer)
        .split("\r\n\r\n")
        .next()
        .unwrap_or_default()
        .split("\r\n")
        .filter_map(|line| line.split_once(':'))
        .find(|(named, _)| named.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim().to_owned())
}

/// The status of an answer.
fn status(answer: &[u8]) -> u16 {
    read_answer(answer)
        .unwrap_or_else(|| {
            panic!(
                "the answer does not read: {}",
                String::from_utf8_lossy(answer)
            )
        })
        .status
}

/// Whether the daemon closed `stream` within [`WAIT`]: a read ends, or the connection is reset.
fn closed(mut stream: &TcpStream) -> bool {
    let mut byte = [0_u8; 1];
    match stream.read(&mut byte) {
        Ok(0) => true,
        Ok(_) => false,
        Err(why) => !matches!(
            why.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
        ),
    }
}

/// The input of a start of a session of Claude Code by the person, in a folder of the test.
fn session_start(session: &str) -> String {
    format!(
        r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"startup"}}"#
    )
}

#[test]
fn a_kept_connection_carries_a_proven_hello_and_then_its_hooks() {
    let daemon = Serving::start("kept-hooks", LONG);
    let stream = daemon.connected();
    let nonce = Nonce::from_bytes([5; 16]);
    (&stream)
        .write_all(
            daemon
                .head(
                    "GET",
                    "/v1/installation",
                    &format!("{NONCE}: {}\r\n", nonce.text()),
                    0,
                )
                .as_bytes(),
        )
        .unwrap_or_else(|why| panic!("the hello is not written: {why}"));
    let hello = next_answer(&stream);
    assert_eq!(status(&hello), 200, "{}", String::from_utf8_lossy(&hello));
    let proof = header(&hello, PROOF).expect("the answer to a nonce carries its proof");
    assert!(
        daemon.file.proof.proves(&nonce, &proof),
        "the proof is the proof of the nonce under the key of api.json"
    );
    let sessions = ["first", "second", "third"];
    for session in sessions {
        let body = session_start(session);
        let mut request = daemon
            .head("POST", "/hooks/claude-code", "", body.len())
            .into_bytes();
        request.extend_from_slice(body.as_bytes());
        (&stream)
            .write_all(&request)
            .unwrap_or_else(|why| panic!("the hook of {session} is not written: {why}"));
        let answer = next_answer(&stream);
        assert_eq!(
            status(&answer),
            200,
            "the hook of {session} is answered on the connection of the hello: {}",
            String::from_utf8_lossy(&answer)
        );
    }
    let again = Nonce::from_bytes([6; 16]);
    (&stream)
        .write_all(
            daemon
                .head(
                    "GET",
                    "/v1/installation",
                    &format!("{NONCE}: {}\r\n", again.text()),
                    0,
                )
                .as_bytes(),
        )
        .unwrap_or_else(|why| panic!("the second hello is not written: {why}"));
    let hello = next_answer(&stream);
    assert_eq!(status(&hello), 200, "{}", String::from_utf8_lossy(&hello));
    assert!(
        header(&hello, PROOF).is_some_and(|proof| daemon.file.proof.proves(&again, &proof)),
        "the connection that carried the hooks still carries proven answers"
    );
    (&stream)
        .write_all(daemon.head("GET", "/v1/sessions", "", 0).as_bytes())
        .unwrap_or_else(|why| panic!("the read of the sessions is not written: {why}"));
    let read = next_answer(&stream);
    assert_eq!(status(&read), 200, "{}", String::from_utf8_lossy(&read));
    let text = String::from_utf8_lossy(&read);
    for session in sessions {
        assert!(
            text.contains(&format!("\"{session}\"")),
            "the session {session} that a hook started is read on the same connection: {text}"
        );
    }
    drop(stream);
    daemon.stop();
}

#[test]
fn a_kept_connection_that_idles_past_its_bound_is_closed() {
    let daemon = Serving::start(
        "idle",
        Bounds {
            idle: SHORT,
            ..LONG
        },
    );
    let stream = daemon.connected();
    (&stream)
        .write_all(daemon.head("GET", "/v1/installation", "", 0).as_bytes())
        .unwrap_or_else(|why| panic!("the request is not written: {why}"));
    let answer = next_answer(&stream);
    assert_eq!(status(&answer), 200, "{}", String::from_utf8_lossy(&answer));
    assert!(
        closed(&stream),
        "a kept connection that idles past its bound is closed within {WAIT:?}"
    );
    drop(stream);
    daemon.stop();
}

/// A connection of `daemon` that its client keeps after one answer, and that idles.
fn idling(daemon: &Serving) -> TcpStream {
    let stream = daemon.connected();
    (&stream)
        .write_all(daemon.head("GET", "/v1/installation", "", 0).as_bytes())
        .unwrap_or_else(|why| panic!("the request is not written: {why}"));
    let answer = next_answer(&stream);
    assert_eq!(status(&answer), 200, "{}", String::from_utf8_lossy(&answer));
    stream
}

/// Waits for [`SHORT`] on a channel that nothing comes on. The daemon takes a connection for idle at
/// the read that follows its answer, which nothing tells the client and a busy machine makes late.
fn paused() {
    let (_open, pause) = mpsc::channel::<()>();
    let _ = pause.recv_timeout(SHORT);
}

/// Sends on over `stream` after its request was answered. A connection that was closed outright
/// answers the first piece with a reset, which fails a later one.
fn sends_on(mut stream: &TcpStream) {
    for piece in 1..5 {
        paused();
        stream.write_all(&[b' '; 1024]).unwrap_or_else(|why| {
            panic!("the piece {piece} after the answer meets a closed connection: {why}")
        });
    }
}

/// The bounds of a stop that waits for its clients: a close in stages and the grace last an hour.
const STAGES: Bounds = Bounds {
    drain: NEVER,
    grace: NEVER,
    ..LONG
};

/// A client that keeps its connection and does not look at it holds no stop: the daemon closes a
/// connection that idles at once, and waits neither for its client nor for the bound of a close in
/// stages.
#[test]
fn a_stop_beside_a_kept_connection_that_idles_waits_for_no_client() {
    let daemon = Serving::start("stop-idle", STAGES);
    let kept = [idling(&daemon), idling(&daemon)];
    paused();
    // Both stay open past the end of the serving, for which the stop waits within WAIT.
    daemon.stop();
    for stream in &kept {
        assert!(closed(stream), "the stop closes a connection that idles");
    }
}

/// A request under way as the stop begins is answered, and its connection is closed in stages: the
/// daemon reads on until the client closes, so that no reset loses the answer.
#[test]
fn a_request_under_way_beside_a_stop_is_answered() {
    let mut daemon = Serving::start("stop-under-way", STAGES);
    let (idle, stream) = (idling(&daemon), idling(&daemon));
    let body = session_start("late");
    // The second request on the kept connection has its head whole and no body yet.
    let head = daemon.head(
        "POST",
        "/hooks/claude-code",
        "Expect: 100-continue\r\n",
        body.len(),
    );
    (&stream)
        .write_all(head.as_bytes())
        .unwrap_or_else(|why| panic!("the head of the hook is not written: {why}"));
    // The daemon asks for the body, so the request is under way before the stop.
    let mut goes_on = [0_u8; 25];
    (&stream)
        .read_exact(&mut goes_on)
        .unwrap_or_else(|why| panic!("the daemon does not ask for the body: {why}"));
    assert_eq!(&goes_on, b"HTTP/1.1 100 Continue\r\n\r\n");
    paused();
    let stop = daemon.stop.take().expect("the daemon serves");
    stop.send(()).expect("the daemon is told to stop");
    // The one that idles is closed once the stop began, while the request is under way.
    assert!(closed(&idle), "the stop closes a connection that idles");
    (&stream)
        .write_all(body.as_bytes())
        .unwrap_or_else(|why| panic!("the body of the hook is not written: {why}"));
    let answer = next_answer(&stream);
    assert_eq!(
        status(&answer),
        200,
        "a request under way as the stop begins is answered: {}",
        String::from_utf8_lossy(&answer)
    );
    assert_eq!(
        header(&answer, "connection").as_deref(),
        Some("close"),
        "the answer says that its connection closes"
    );
    sends_on(&stream);
    drop(stream);
    daemon.stop();
}

/// A body past its bound is answered unread. A stop that comes while its client still sends closes
/// the connection in stages all the same, so the client reads the answer once it sent its body.
#[test]
fn the_answer_to_a_body_past_its_bound_arrives_beside_a_stop() {
    let mut daemon = Serving::start("stop-past", STAGES);
    let (idle, stream) = (idling(&daemon), daemon.connected());
    let head = daemon.head("POST", "/hooks/claude-code", "", HOOK_MOST + 1);
    (&stream)
        .write_all(head.as_bytes())
        .unwrap_or_else(|why| panic!("the head of the hook is not written: {why}"));
    paused();
    let stop = daemon.stop.take().expect("the daemon serves");
    stop.send(()).expect("the daemon is told to stop");
    assert!(closed(&idle), "the stop closes a connection that idles");
    sends_on(&stream);
    let answer = next_answer(&stream);
    assert_eq!(status(&answer), 413, "{}", String::from_utf8_lossy(&answer));
    drop(stream);
    daemon.stop();
}

#[test]
fn connections_past_the_limit_are_closed_at_once_and_the_others_are_served() {
    let daemon = Serving::start("limit", LONG);
    let port = daemon.file.port;
    // Connections that hold a head under way, which are not idle: the first line of a head with no
    // credential yet.
    let holding: Vec<TcpStream> = (0..CONNECTIONS_MOST)
        .map(|_| {
            let stream = daemon.connected();
            (&stream)
                .write_all(
                    format!("GET /v1/installation HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n")
                        .as_bytes(),
                )
                .unwrap_or_else(|why| panic!("the start of a head is not written: {why}"));
            stream
        })
        .collect();
    let past = daemon.connected();
    assert!(
        closed(&past),
        "a connection past the limit, where none idles, is closed at once"
    );
    let rest = format!(
        "Authorization: Bearer {}\r\n\r\n",
        daemon.file.token.as_str()
    );
    let mut holding = holding.into_iter();
    let served = |stream: &TcpStream| {
        (&*stream)
            .write_all(rest.as_bytes())
            .unwrap_or_else(|why| panic!("the rest of the head is not written: {why}"));
        let answer = next_answer(stream);
        assert_eq!(
            status(&answer),
            200,
            "a connection within the limit is served: {}",
            String::from_utf8_lossy(&answer)
        );
    };
    let (first, second) = (
        holding.next().expect("a connection"),
        holding.next().expect("a connection"),
    );
    served(&first);
    served(&second);
    // Both idle now, the first since before the second. A new connection makes room by closing the
    // one that went idle first.
    let new = daemon.connected();
    (&new)
        .write_all(daemon.head("GET", "/v1/installation", "", 0).as_bytes())
        .unwrap_or_else(|why| panic!("the request is not written: {why}"));
    let answer = next_answer(&new);
    assert_eq!(
        status(&answer),
        200,
        "a connection past the limit is served where one idles: {}",
        String::from_utf8_lossy(&answer)
    );
    assert!(
        closed(&first),
        "the connection that went idle first is closed to make room"
    );
    (&second)
        .write_all(daemon.head("GET", "/v1/installation", "", 0).as_bytes())
        .unwrap_or_else(|why| panic!("the request is not written: {why}"));
    let answer = next_answer(&second);
    assert_eq!(
        status(&answer),
        200,
        "the connection that went idle later keeps its place: {}",
        String::from_utf8_lossy(&answer)
    );
    drop((past, first, second, new, holding));
    daemon.stop();
}
