//! The live stream over the socket: the third line of the checklist of the block, and the soak,
//! which block B23 runs nightly and which is ignored here.
//!
//! Each test starts the program `hive` as a daemon in a home of its own (`runner::server::Daemon`),
//! grows its log with hooks, and reads its streams over the loopback address. Each read of a socket
//! is bounded by its timeout, and no test waits for real time otherwise. The helpers that ask a
//! daemon take any server of the kit (`Server`), so that the tests of a restart (`restart.rs`) ask
//! the daemon that the `api.json` of their home names.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive::daemon::sources::pause;
use hive::daemon::stamp::{SEED_BYTES, STAMP, Stamp};
use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::live::{EventItem, EventPage, LAST_EVENT_ID, STREAMS_MOST};
use hive_core::time::Timestamp;
use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::{Daemon, Server};
use serde_json::Value;

/// The wait of each step: the start and the stop of the daemon, and each read of a socket.
const WAIT: Duration = Duration::from_secs(30);

/// The daemon of a test.
fn daemon() -> Daemon {
    Daemon::start(Path::new(env!("CARGO_BIN_EXE_hive")), WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"))
}

/// Stops the daemon of a test, which ends by itself with 0.
fn stop(mut daemon: Daemon) {
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert_eq!(
        stopped.ended,
        Ended::Exit(0),
        "the daemon ends by itself; its standard error:\n{}",
        stopped.errors
    );
}

/// A connection to the daemon, with the head of a request written.
fn connect(address: SocketAddr, head: &str) -> TcpStream {
    let mut stream =
        TcpStream::connect(address).unwrap_or_else(|why| panic!("no connection: {why}"));
    stream.set_read_timeout(Some(WAIT)).expect("a timeout");
    stream.set_write_timeout(Some(WAIT)).expect("a timeout");
    stream
        .write_all(head.as_bytes())
        .unwrap_or_else(|why| panic!("the request is not written: {why}"));
    stream
}

/// A request that the daemon answers whole, and the status and the body of its answer.
pub(super) fn ask(daemon: &impl Server, method: &str, target: &str, body: &str) -> (u16, Vec<u8>) {
    ask_with(daemon, method, target, "", body)
}

/// A request with the lines `more` among its headers, each ending in CR LF, that the daemon
/// answers whole, and the status and the body of its answer.
fn ask_with(
    daemon: &impl Server,
    method: &str,
    target: &str,
    more: &str,
    body: &str,
) -> (u16, Vec<u8>) {
    let address = daemon.address();
    let mut stream = connect(
        address,
        &format!(
            "{method} {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\n{more}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            daemon.token(),
            body.len()
        ),
    );
    let mut answer = Vec::new();
    stream
        .read_to_end(&mut answer)
        .unwrap_or_else(|why| panic!("{method} {target}: no whole answer: {why}"));
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("{method} {target}: no head"));
    let head = String::from_utf8_lossy(&answer[..split]).into_owned();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or_else(|| panic!("{method} {target}: no status: {head}"));
    let body = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        let mut reader = Chunked::new(BufReader::new(&answer[split + 4..]));
        let mut whole = Vec::new();
        let _ = reader.read_to_end(&mut whole);
        whole
    } else {
        answer[split + 4..].to_vec()
    };
    (status, body)
}

/// A hook of Claude Code, posted and answered.
pub(super) fn hook(daemon: &impl Server, body: &str) {
    let (status, answer) = ask(daemon, "POST", "/hooks/claude-code", body);
    assert_eq!(
        status,
        200,
        "the hook {body}: {}",
        String::from_utf8_lossy(&answer)
    );
}

/// A hook of Claude Code posted with its stamp, as the shim posts it, and answered.
pub(super) fn stamped_hook(daemon: &impl Server, stamp: &Stamp, body: &str) {
    let more = format!("{STAMP}: {}\r\n", stamp.text());
    let (status, answer) = ask_with(daemon, "POST", "/hooks/claude-code", &more, body);
    assert_eq!(
        status,
        200,
        "the hook {body}: {}",
        String::from_utf8_lossy(&answer)
    );
}

/// The body of a chunked answer, read as it comes.
struct Chunked<R> {
    inner: R,
    left: usize,
    ended: bool,
    /// Whether the body ended with its last chunk, the one of size 0, and not with its connection.
    whole: bool,
}

impl<R: BufRead> Chunked<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            left: 0,
            ended: false,
            whole: false,
        }
    }
}

impl<R: BufRead> Read for Chunked<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.ended {
            return Ok(0);
        }
        if self.left == 0 {
            let mut line = String::new();
            self.inner.read_line(&mut line)?;
            if line.trim().is_empty() {
                // The end of the chunk before it.
                line.clear();
                self.inner.read_line(&mut line)?;
            }
            let size = usize::from_str_radix(line.trim(), 16).map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::InvalidData, "no size of a chunk")
            })?;
            if size == 0 {
                self.ended = true;
                self.whole = true;
                return Ok(0);
            }
            self.left = size;
        }
        let most = buf.len().min(self.left);
        let read = self.inner.read(&mut buf[..most])?;
        if read == 0 {
            self.ended = true;
        }
        self.left -= read;
        Ok(read)
    }
}

/// One frame of a stream, as its lines said it.
#[derive(Default, Debug)]
pub(super) struct Got {
    pub(super) id: Option<String>,
    pub(super) event: Option<String>,
    pub(super) data: Option<String>,
    pub(super) comment: bool,
}

/// A live stream of the daemon, read frame by frame.
pub(super) struct Live {
    reader: BufReader<Chunked<BufReader<TcpStream>>>,
}

/// Asks for the live stream after the cursor `after`, in the header of a reconnect, and gives the
/// status of its answer and the stream.
pub(super) fn open(daemon: &impl Server, after: Option<&str>) -> (u16, Live) {
    let address = daemon.address();
    let header = after.map_or_else(String::new, |id| format!("{LAST_EVENT_ID}: {id}\r\n"));
    let stream = connect(
        address,
        &format!(
            "GET /v1/events/live HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\n{header}\r\n",
            daemon.token()
        ),
    );
    let mut reader = BufReader::new(stream);
    let mut head = String::new();
    loop {
        let mut line = String::new();
        let read = reader
            .read_line(&mut line)
            .unwrap_or_else(|why| panic!("the head of the stream did not come: {why}"));
        assert!(read > 0, "the stream ended before its head: {head}");
        if line == "\r\n" {
            break;
        }
        head.push_str(&line);
    }
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|status| status.parse().ok())
        .unwrap_or_else(|| panic!("no status: {head}"));
    (
        status,
        Live {
            reader: BufReader::new(Chunked::new(reader)),
        },
    )
}

impl Live {
    /// Reads the frames that are left to the end of the stream, within the wait of each read, and
    /// says whether its body ended whole, with its last chunk, as a stream that its server ended
    /// ends; a connection that closes in the middle of the body, or that fails, is no such end.
    pub(super) fn ended_whole(&mut self) -> bool {
        let mut line = String::new();
        loop {
            line.clear();
            match self.reader.read_line(&mut line) {
                Ok(0) => return self.reader.get_ref().whole,
                Ok(_) => {}
                Err(_) => return false,
            }
        }
    }

    /// The next frame, within the wait of a read.
    pub(super) fn next(&mut self) -> Got {
        let mut got = Got::default();
        let mut any = false;
        loop {
            let mut line = String::new();
            let read = self
                .reader
                .read_line(&mut line)
                .unwrap_or_else(|why| panic!("no frame within {WAIT:?}: {why}"));
            assert!(read > 0, "the stream ended");
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if any {
                    return got;
                }
                continue;
            }
            any = true;
            if line.starts_with(':') {
                got.comment = true;
            } else if let Some(id) = line.strip_prefix("id: ") {
                got.id = Some(id.to_owned());
            } else if let Some(event) = line.strip_prefix("event: ") {
                got.event = Some(event.to_owned());
            } else if let Some(data) = line.strip_prefix("data: ") {
                got.data = Some(data.to_owned());
            }
        }
    }
}

/// The newest cursor of the daemon, as an answer of the events says it.
fn newest(daemon: &impl Server) -> String {
    let (status, body) = ask(daemon, "GET", "/v1/events?limit=1", "");
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let page: EventPage = serde_json::from_slice(&body).expect("a page of events");
    page.cursor.as_str().to_owned()
}

/// What a client keeps of an item: what it says, without the flag `again`.
pub(super) fn kept(item: &EventItem) -> Value {
    let mut value = serde_json::to_value(item).expect("an item writes");
    if let Some(fields) = value.as_object_mut() {
        fields.remove("again");
    }
    value
}

/// Every event of the daemon, as a new reader gets them, page after page.
pub(super) fn every_event(daemon: &impl Server) -> BTreeMap<AnyUuid, Value> {
    events_after(daemon, None)
}

/// Every event of the daemon in the order of the log, as a new reader lists them, page after page.
pub(super) fn every_event_in_order(daemon: &impl Server) -> Vec<Value> {
    let mut events = Vec::new();
    let mut target = "/v1/events?limit=1000".to_owned();
    loop {
        let (status, body) = ask(daemon, "GET", &target, "");
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        let page: EventPage = serde_json::from_slice(&body).expect("a page of events");
        events.extend(page.items.iter().map(kept));
        let Some(next) = page.next else {
            return events;
        };
        target = format!("/v1/events?limit=1000&after={}", next.as_str());
    }
}

/// The events of the daemon after the cursor `after`, or every event, as a reader that lists them
/// gets them, page after page.
pub(super) fn events_after(daemon: &impl Server, after: Option<&str>) -> BTreeMap<AnyUuid, Value> {
    let mut events = BTreeMap::new();
    let mut target = after.map_or_else(
        || "/v1/events?limit=1000".to_owned(),
        |after| format!("/v1/events?limit=1000&after={after}"),
    );
    loop {
        let (status, body) = ask(daemon, "GET", &target, "");
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        let page: EventPage = serde_json::from_slice(&body).expect("a page of events");
        for item in &page.items {
            events.insert(item.id().expect("an id"), kept(item));
        }
        let Some(next) = page.next else {
            return events;
        };
        target = format!("/v1/events?limit=1000&after={}", next.as_str());
    }
}

/// The hooks of one step of a burst: a session that starts, and every third step one that starts
/// again after a compaction, so that the log holds events of many kinds.
fn burst(step: usize) -> Vec<String> {
    let mut hooks = vec![format!(
        r#"{{"hook_event_name":"SessionStart","session_id":"burst-{step}","cwd":"/work/shop","source":"startup"}}"#
    )];
    if step % 3 == 2 {
        hooks.push(format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"burst-{}","cwd":"/work/shop","source":"compact"}}"#,
            step - 1
        ));
    }
    hooks
}

/// The steps of the burst.
const STEPS: usize = 24;

/// A client that drops its connection at any point of a burst of hooks, after a frame of any kind
/// or before any frame came, and connects again with the id of the last frame that had one, ends
/// with what a new reader of the log gets, and is given no item twice at one cursor.
#[test]
fn a_client_that_reconnects_with_its_cursor_during_a_burst_misses_nothing_and_repeats_nothing() {
    let daemon = daemon();
    let mut keeps: BTreeMap<AnyUuid, Value> = BTreeMap::new();
    let mut given: BTreeMap<String, usize> = BTreeMap::new();
    let mut last: Option<String> = None;
    let (status, mut live) = open(&daemon, None);
    assert_eq!(status, 200);
    // The client reads to the caught_up of the empty log, whose id is its first cursor.
    while last.is_none() {
        last = live.next().id;
    }
    let mut cuts = 0;
    for step in 0..STEPS {
        for body in burst(step) {
            hook(&daemon, &body);
        }
        let newest = newest(&daemon);
        // The client takes this many frames, then drops its connection; the last step reads on
        // to the newest event.
        let take = if step + 1 == STEPS {
            usize::MAX
        } else {
            step % 4
        };
        let mut taken = 0;
        while taken < take && last.as_deref() != Some(newest.as_str()) {
            let got = live.next();
            taken += 1;
            assert_ne!(
                got.event.as_deref(),
                Some("reset"),
                "a cursor of the daemon's own is never unknown"
            );
            if got.comment {
                continue;
            }
            if let Some(id) = &got.id {
                last = Some(id.clone());
            }
            if let (Some("event"), Some(data)) = (got.event.as_deref(), &got.data) {
                let item: EventItem = serde_json::from_str(data).expect("an item");
                let cursor = item.cursor().as_str().to_owned();
                *given.entry(cursor).or_default() += 1;
                let id = item.id().expect("an id");
                if matches!(item, EventItem::Left { .. }) {
                    keeps.remove(&id);
                } else {
                    keeps.insert(id, kept(&item));
                }
            }
        }
        if step + 1 < STEPS {
            cuts += 1;
            let (status, again) = open(&daemon, last.as_deref());
            assert_eq!(status, 200, "a reconnect is served");
            live = again;
        }
    }
    drop(live);
    assert!(cuts > 0);
    let repeated: Vec<_> = given.iter().filter(|(_, count)| **count > 1).collect();
    assert_eq!(
        repeated,
        Vec::<(&String, &usize)>::new(),
        "an item came twice at one cursor"
    );
    assert_eq!(
        keeps,
        every_event(&daemon),
        "the client ends with what a new reader gets"
    );
    stop(daemon);
}

#[test]
fn sixteen_streams_are_served_and_the_seventeenth_is_busy() {
    let daemon = daemon();
    let streams: Vec<Live> = (0..STREAMS_MOST)
        .map(|n| {
            let (status, mut live) = open(&daemon, None);
            assert_eq!(status, 200, "the stream {n} is served");
            assert!(
                live.next().data.is_none(),
                "the stream {n} begins with its retry"
            );
            live
        })
        .collect();
    let (status, _) = open(&daemon, None);
    assert_eq!(status, 503, "the stream past {STREAMS_MOST} is busy");
    let (status, body) = ask(&daemon, "GET", "/v1/installation", "");
    assert_eq!(
        status,
        200,
        "a route is served while every place of a stream is held: {}",
        String::from_utf8_lossy(&body)
    );
    drop(streams);
    stop(daemon);
}

/// The steps of the simulated week: one every ten minutes of the clock of the stamps, for seven
/// days.
const WEEK_STEPS: u32 = 7 * 24 * 6;

/// The time between two steps of the week, in milliseconds of the clock of the stamps.
const STEP_MS: i64 = 10 * 60 * 1000;

/// The first time of the week: 2030-01-01T00:00:00.000Z, past every time that the kit plays.
const WEEK_FROM_MS: i64 = 1_893_456_000_000;

/// The hooks of one step of the week, at the pace of the seed: a session starts, two workers start
/// and stop in it, and every other session is taken up again after a compaction before it ends.
fn week_step(step: u32) -> Vec<String> {
    let session = format!("week-{step}");
    let mut hooks = vec![format!(
        r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"startup"}}"#
    )];
    for worker in 0..2 {
        for (event, _) in [("SubagentStart", ()), ("SubagentStop", ())] {
            hooks.push(format!(
                r#"{{"hook_event_name":"{event}","session_id":"{session}","agent_id":"{session}-w{worker}","agent_type":"Explore"}}"#
            ));
        }
    }
    if step.is_multiple_of(2) {
        hooks.push(format!(
            r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"compact"}}"#
        ));
    }
    hooks.push(format!(
        r#"{{"hook_event_name":"SessionEnd","session_id":"{session}","cwd":"/work/shop","reason":"prompt_input_exit"}}"#
    ));
    hooks
}

/// The stamp of the hook `n` of the step `step` of the week: the time of the step on the simulated
/// clock of the week, a millisecond for each hook, and a seed of its own, as a shim draws them.
fn week_stamp(step: u32, n: usize) -> Stamp {
    let mut seed = [0_u8; SEED_BYTES];
    seed[..4].copy_from_slice(&step.to_le_bytes());
    seed[4..8].copy_from_slice(&u32::try_from(n).expect("a hook of a step").to_le_bytes());
    seed[SEED_BYTES - 1] = 0x7e;
    let at = WEEK_FROM_MS + i64::from(step) * STEP_MS + i64::try_from(n).expect("a hook of a step");
    Stamp {
        at: Timestamp::from_unix_millis(at).expect("a time of the week"),
        seed,
    }
}

/// What a client of the soak kept: each item by its id, how many times it was given an item at
/// each cursor, how many times it connected again, and how many of its connections were answered
/// `503 busy` first.
#[derive(Default)]
struct Followed {
    keeps: BTreeMap<AnyUuid, Value>,
    given: BTreeMap<String, usize>,
    cuts: usize,
    busy: usize,
}

/// A client of the soak: it follows the stream, drops its connection after every `pace` frames and
/// connects again with the id of the last frame that had one, until `newest` names the cursor of
/// the last hook of the week and it has read to that cursor. Its first stream reads to the
/// `caught_up` of the empty log, whose id is its first cursor, before the week begins: it says so
/// on `ready`, since a stream asked without a cursor starts after the newest event. A connection
/// that is answered `503 busy` while the place of the client's last stream is not given back yet is
/// asked again after a short pause, as the client of the check of the kit asks again, within
/// [`WAIT`]. A client stops at its next frame where the test gave up (`given_up`), so that a
/// failure ends the soak: a stream that has caught up sends a comment after every silence.
fn follow(
    daemon: &Daemon,
    pace: usize,
    newest: &Mutex<Option<String>>,
    ready: &mpsc::Sender<()>,
    given_up: &AtomicBool,
) -> Followed {
    let mut followed = Followed::default();
    let (status, mut live) = open(daemon, None);
    assert_eq!(
        status, 200,
        "a client of the soak is served before the week"
    );
    let mut last: Option<String> = None;
    while last.is_none() {
        last = live.next().id;
    }
    ready.send(()).expect("the test waits for its clients");
    loop {
        for _ in 0..pace {
            let done = newest
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if (done.is_some() && done == last) || given_up.load(Ordering::SeqCst) {
                return followed;
            }
            let got = live.next();
            assert_ne!(
                got.event.as_deref(),
                Some("reset"),
                "a cursor of the daemon's own is never unknown"
            );
            if got.comment {
                continue;
            }
            if let Some(id) = &got.id {
                last = Some(id.clone());
            }
            if let (Some("event"), Some(data)) = (got.event.as_deref(), &got.data) {
                let item: EventItem = serde_json::from_str(data).expect("an item");
                *followed
                    .given
                    .entry(item.cursor().as_str().to_owned())
                    .or_default() += 1;
                let id = item.id().expect("an id");
                if matches!(item, EventItem::Left { .. }) {
                    followed.keeps.remove(&id);
                } else {
                    followed.keeps.insert(id, kept(&item));
                }
            }
        }
        followed.cuts += 1;
        drop(live);
        let bound = Deadline::after(WAIT);
        live = loop {
            match open(daemon, last.as_deref()) {
                (200, live) => break live,
                (503, _) if !bound.passed() => {
                    followed.busy += 1;
                    pause(Duration::from_millis(10));
                }
                (status, _) => panic!("a client of the soak is answered {status}"),
            }
        };
    }
}

/// The mark that the test of the soak gave up, set as it leaves the scope of its clients.
struct GivesUp<'a>(&'a AtomicBool);

impl Drop for GivesUp<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// Many clients on the live stream for a simulated week (the soak of the block, which block B23
/// runs nightly): the daemon takes a week of hooks at the pace of the seed, each stamped with its
/// time on the simulated clock of the week (the stamp of the shim, `stamp.rs`), while
/// [`STREAMS_MOST`] clients follow the stream, each dropping its connection at a pace of its own
/// and connecting again with its cursor. Each client ends with what a new reader of the log gets,
/// and is given no item twice at one cursor, and every place of a stream is free again at the end.
#[test]
#[ignore = "soak: block B23 runs it nightly"]
fn many_clients_on_the_live_stream_for_a_simulated_week() {
    let daemon = daemon();
    let newest_of_the_week: Mutex<Option<String>> = Mutex::new(None);
    let given_up = AtomicBool::new(false);
    let followed: Vec<Followed> = thread::scope(|scope| {
        // The test gives up as it leaves the scope, by its end or by a failure, and its clients
        // stop.
        let _giving_up = GivesUp(&given_up);
        // A client that fails drops its end, and the wait of the test for it ends within WAIT.
        let (ready, readied) = mpsc::channel();
        let clients: Vec<_> = (0..STREAMS_MOST)
            .map(|client| {
                let (daemon, newest, ready, given_up) =
                    (&daemon, &newest_of_the_week, ready.clone(), &given_up);
                scope.spawn(move || follow(daemon, 40 + 17 * client, newest, &ready, given_up))
            })
            .collect();
        drop(ready);
        for _ in 0..STREAMS_MOST {
            readied
                .recv_timeout(WAIT)
                .expect("every client of the soak follows from the empty log");
        }
        for step in 0..WEEK_STEPS {
            for (n, body) in week_step(step).iter().enumerate() {
                stamped_hook(&daemon, &week_stamp(step, n), body);
            }
        }
        *newest_of_the_week
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(newest(&daemon));
        clients
            .into_iter()
            .map(|client| client.join().expect("a client of the soak follows"))
            .collect()
    });
    let log = every_event(&daemon);
    let first: i64 = WEEK_FROM_MS;
    assert!(
        log.values().any(|item| item["event"]["at"]
            .as_str()
            .and_then(|at| at.parse::<Timestamp>().ok())
            .is_some_and(|at| at.unix_millis() - first > 6 * 24 * 3_600_000)),
        "the log holds the last day of the week"
    );
    for (client, followed) in followed.iter().enumerate() {
        let repeated: Vec<_> = followed
            .given
            .iter()
            .filter(|(_, count)| **count > 1)
            .collect();
        assert!(
            repeated.is_empty(),
            "the client {client} was given an item twice at one cursor: {repeated:?}"
        );
        assert!(
            followed.cuts > 0 && followed.busy <= followed.cuts,
            "the client {client} connected again, each time at most once answered busy first: {} times, {} answered busy",
            followed.cuts,
            followed.busy
        );
        assert!(
            followed.keeps == log,
            "the client {client} ends with what a new reader gets: {} of {} events",
            followed.keeps.len(),
            log.len()
        );
    }
    let streams: Vec<Live> = (0..STREAMS_MOST)
        .map(|n| {
            let (status, live) = open(&daemon, None);
            assert_eq!(status, 200, "the place {n} is free again after the week");
            live
        })
        .collect();
    drop(streams);
    stop(daemon);
}
