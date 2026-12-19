use std::collections::HashMap;
use std::io::{BufRead as _, BufReader};
use std::net::{Shutdown, TcpListener};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

use hive_core::clock::SimulatedClock;
use serde_json::Value;

use super::*;

fn at(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis).expect("a time")
}

fn played(session: &str) -> Played {
    Played {
        session: session.to_owned(),
        work: PathBuf::from("work"),
    }
}

/// A clock that a [`Fake`] moves by the time that it takes to answer.
trait Moved: Clock {
    /// Moves the time that the calling thread reads forward by `by`.
    fn pass(&self, by: hive_core::time::Duration);
}

impl Moved for SimulatedClock {
    fn pass(&self, by: hive_core::time::Duration) {
        self.advance(by);
    }
}

/// A clock with a time of its own for each thread that reads it, each from one start, which a
/// [`Fake`] moves for the thread that calls it alone.
///
/// [`loaded`] makes the asks and the calls of each connection on a thread of its own, and times
/// each from a reading of its clock before it to one after it. On one [`SimulatedClock`] that two
/// fakes move at once, an ask is timed with the steps of the other fake that fell between its
/// two readings, which the order of the threads alone decides. On this clock each ask and each
/// call is timed with the step of its own fake, whatever the other threads do.
struct EachThread {
    start: Timestamp,
    threads: Mutex<HashMap<ThreadId, SimulatedClock>>,
}

impl EachThread {
    fn new(start: Timestamp) -> Self {
        Self {
            start,
            threads: Mutex::default(),
        }
    }

    /// The clock of the calling thread, which stands at the start until that thread moves it.
    fn mine(&self) -> SimulatedClock {
        self.threads
            .lock()
            .expect("the clocks")
            .entry(thread::current().id())
            .or_insert_with(|| SimulatedClock::new(self.start))
            .clone()
    }
}

impl Clock for EachThread {
    fn now(&self) -> Timestamp {
        self.mine().now()
    }
}

impl Moved for EachThread {
    fn pass(&self, by: hive_core::time::Duration) {
        self.mine().advance(by);
    }
}

/// A connection that answers each of its calls in turn from `answers`, and `200` past them, and
/// each of its asks of the floor from `floors` in the same way, moving its clock by `step`
/// milliseconds in each, and keeps what each call posted. It panics in the call `panics`.
///
/// Fakes that share one [`SimulatedClock`] move one time, so a test of more than one of them
/// holds what they move together, as the length of the whole run. A test that holds the time of
/// one ask or one call of them gives them an [`EachThread`].
struct Fake<'c> {
    clock: &'c dyn Moved,
    step: u64,
    answers: Vec<io::Result<u16>>,
    floors: Vec<io::Result<u16>>,
    panics: Option<usize>,
    asked: usize,
    /// The calls made of this connection, which may share `seen` with others.
    made: usize,
    seen: Arc<Mutex<Vec<Seen>>>,
}

/// What one call of a [`Fake`] was given: the session, the point and the id of the call of a tool
/// of its input, and its deadline.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Seen {
    session: String,
    point: String,
    call: String,
    deadline: Timestamp,
}

impl<'c> Fake<'c> {
    fn new(clock: &'c dyn Moved, step: u64, answers: Vec<io::Result<u16>>) -> Self {
        Self {
            clock,
            step,
            answers,
            floors: Vec::new(),
            panics: None,
            asked: 0,
            made: 0,
            seen: Arc::default(),
        }
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().expect("the calls").clone()
    }
}

impl Post for Fake<'_> {
    fn post(&mut self, body: &[u8], _: &dyn Clock, deadline: Timestamp) -> io::Result<u16> {
        let input: Value = serde_json::from_slice(body).expect("an input of JSON");
        let text = |key: &str| input[key].as_str().unwrap_or("").to_owned();
        self.seen.lock().expect("the calls").push(Seen {
            session: text("session_id"),
            point: text("hook_event_name"),
            call: text("tool_use_id"),
            deadline,
        });
        let n = self.made;
        self.made += 1;
        assert_ne!(Some(n), self.panics, "the call that panics");
        self.clock
            .pass(hive_core::time::Duration::from_millis(self.step).expect("a length"));
        answer(&mut self.answers, n)
    }

    fn floor(&mut self, _: &dyn Clock, deadline: Timestamp) -> io::Result<u16> {
        self.seen.lock().expect("the calls").push(Seen {
            session: String::new(),
            point: "floor".to_owned(),
            call: String::new(),
            deadline,
        });
        let n = self.asked;
        self.asked += 1;
        self.clock
            .pass(hive_core::time::Duration::from_millis(self.step).expect("a length"));
        answer(&mut self.floors, n)
    }
}

/// The `n`th of `answers`, and `200` past them.
fn answer(answers: &mut [io::Result<u16>], n: usize) -> io::Result<u16> {
    answers
        .get_mut(n)
        .map_or(Ok(200), |answer| std::mem::replace(answer, Ok(200)))
}

#[test]
fn a_connection_plays_its_session_start_and_then_the_two_points_of_each_call_of_a_tool() {
    assert_eq!(hook_of(0), ("SessionStart", 0));
    assert_eq!(hook_of(1), ("PreToolUse", 1));
    assert_eq!(hook_of(2), ("PostToolUse", 1));
    assert_eq!(hook_of(3), ("PreToolUse", 2));
    assert_eq!(hook_of(EACH - 1), ("PostToolUse", (EACH - 1) / 2));
    assert_eq!(
        EACH * CONNECTIONS,
        CALLS,
        "the connections make the calls of the run between them"
    );
    assert_eq!(CALLS, 10_000, "a thousand a second for ten seconds");
    assert_eq!(
        BUDGET_MS, 50,
        "the budget of block B12 for a hook of the form http"
    );

    let clock = SimulatedClock::new(at(1_000));
    let mut fake = Fake::new(&clock, 3, Vec::new());
    let made = posted(&mut fake, &clock, at(4_000_000_000_000), &played("s1"));
    assert_eq!((made.calls, made.answered, made.first), (EACH, EACH, None));
    assert_eq!(
        made.took,
        vec![3; EACH as usize],
        "each call is timed alone"
    );
    let seen = fake.seen();
    let first: Vec<_> = seen
        .iter()
        .take(5)
        .map(|seen| (seen.point.as_str(), seen.call.as_str()))
        .collect();
    assert_eq!(
        first,
        [
            ("SessionStart", ""),
            ("PreToolUse", "toolu_selftest_000001"),
            ("PostToolUse", "toolu_selftest_000001"),
            ("PreToolUse", "toolu_selftest_000002"),
            ("PostToolUse", "toolu_selftest_000002"),
        ]
    );
    assert!(
        seen.iter().all(|seen| seen.session == "s1"),
        "every call is of the session of the connection"
    );
    assert_eq!(
        seen[0].deadline,
        at(1_000 + 5_000),
        "a call is bounded by its own bound where more time is left"
    );
}

#[test]
fn a_connection_makes_no_call_once_the_time_is_gone_and_none_after_one_that_failed() {
    let clock = SimulatedClock::new(at(1_000));
    let mut fake = Fake::new(&clock, 200, Vec::new());
    let made = posted(&mut fake, &clock, at(1_000 + 900), &played("s1"));
    assert_eq!(
        (made.calls, made.answered),
        (5, 5),
        "the calls stop at the deadline of the check"
    );
    assert_eq!(
        fake.seen()[4].deadline,
        at(1_900),
        "a call near the deadline is bounded by it"
    );

    let mut fake = Fake::new(&clock, 1, vec![Ok(200), Ok(200), Ok(503)]);
    let made = posted(&mut fake, &clock, at(4_000_000_000_000), &played("s1"));
    assert_eq!(
        (made.calls, made.answered, made.took.len()),
        (3, 2, 2),
        "a call not answered 200 is not timed, and the connection makes no other"
    );
    assert_eq!(made.first.as_deref(), Some("PostToolUse was answered 503"));

    let broke = io::Error::new(io::ErrorKind::ConnectionReset, "reset");
    let mut fake = Fake::new(&clock, 1, vec![Err(broke)]);
    let made = posted(&mut fake, &clock, at(4_000_000_000_000), &played("s1"));
    assert_eq!((made.calls, made.answered), (1, 0));
    assert_eq!(
        made.first.as_deref(),
        Some("SessionStart was not answered: reset")
    );
}

#[test]
fn the_connections_post_at_once_and_their_calls_are_counted_together() {
    let clock = SimulatedClock::new(at(1_000));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let fakes: Vec<_> = (0..3)
        .map(|n| {
            let answers = if n == 1 {
                vec![Ok(200), Ok(401)]
            } else {
                Vec::new()
            };
            Fake {
                seen: Arc::clone(&seen),
                ..Fake::new(&clock, 1, answers)
            }
        })
        .collect();
    let sessions = [played("a"), played("b"), played("c")];
    let loaded = loaded(&clock, at(4_000_000_000_000), fakes, &sessions);
    assert_eq!(
        (
            loaded.posted.calls,
            loaded.posted.answered,
            loaded.posted.took.len()
        ),
        (2 * EACH + 2, 2 * EACH + 1, 2 * EACH as usize + 1)
    );
    assert_eq!(
        loaded.posted.first.as_deref(),
        Some("PreToolUse was answered 401")
    );
    assert_eq!(
        loaded.run_ms,
        u64::from(loaded.posted.calls),
        "the run is timed by the clock given, from before the first call to after the last"
    );
    assert_eq!(
        (
            loaded.floor.calls,
            loaded.floor.answered,
            loaded.floor.took.len()
        ),
        (3 * FLOOR_EACH, 3 * FLOOR_EACH, 3 * FLOOR_EACH as usize),
        "each connection asks for the floor"
    );
    let seen = seen.lock().expect("the calls");
    for session in ["a", "b", "c"] {
        let starts = seen
            .iter()
            .filter(|seen| seen.session == session && seen.point == "SessionStart")
            .count();
        assert_eq!(
            starts, 1,
            "each connection plays a session of its own: {session}"
        );
    }
}

fn loaded_of(calls: u32, answered: u32, took: Vec<u64>, run_ms: u64) -> Loaded {
    Loaded {
        posted: Posted {
            calls,
            answered,
            took,
            first: (answered < calls).then(|| "PreToolUse was answered 500".to_owned()),
        },
        floor: Posted {
            calls: FLOOR,
            answered: FLOOR,
            took: vec![2; FLOOR as usize],
            first: None,
        },
        run_ms,
    }
}

fn said(report: &CheckReport) -> &str {
    report.said.as_deref().unwrap_or("")
}

#[test]
fn the_load_holds_only_with_every_call_made_and_answered_within_the_budget_and_the_rate() {
    let quick = |slow: usize, at: u64| {
        let mut took = vec![5; CALLS as usize - slow];
        took.extend(vec![at; slow]);
        took
    };
    let (report, load) = held(&loaded_of(CALLS, CALLS, quick(100, 400), 9_000));
    assert_eq!(report.outcome, Outcome::Passed, "{report:?}");
    assert_eq!(
        load,
        Some(Load {
            p99_ms: 5,
            budget_ms: 50,
            floor_p99_ms: Some(2),
        }),
        "one answer in a hundred may be late, and the floor is kept beside"
    );
    let mut floored = loaded_of(CALLS, CALLS, quick(0, 5), 9_000);
    floored.floor.took = vec![80; FLOOR as usize];
    let (report, load) = held(&floored);
    assert_eq!(
        (report.outcome, load.and_then(|load| load.floor_p99_ms)),
        (Outcome::Passed, Some(80)),
        "the floor is a figure beside the calls and holds nothing"
    );
    let (report, _) = held(&Loaded {
        floor: Posted::default(),
        ..floored.clone()
    });
    assert_eq!(report.outcome, Outcome::Passed, "{report:?}");
    floored.posted.took = vec![60; CALLS as usize];
    let (report, load) = held(&floored);
    assert_eq!(
        (report.outcome, load.map(|load| load.p99_ms)),
        (Outcome::Failed, Some(60)),
        "the floor is never taken from the calls"
    );

    let (report, load) = held(&loaded_of(CALLS, CALLS, quick(101, 400), 9_000));
    assert_eq!(report.outcome, Outcome::Failed);
    assert_eq!(
        said(&report),
        "an answer under load took 400 ms at the 99th percentile, over its budget of 50 ms"
    );
    assert_eq!(
        load.map(|load| load.p99_ms),
        Some(400),
        "the report keeps it"
    );
    let (report, _) = held(&loaded_of(CALLS, CALLS, quick(101, 50), 9_000));
    assert_eq!(report.outcome, Outcome::Passed, "the budget itself is kept");
    let (report, _) = held(&loaded_of(CALLS, CALLS, quick(101, 51), 9_000));
    assert_eq!(report.outcome, Outcome::Failed);

    let (report, _) = held(&loaded_of(CALLS, CALLS, quick(0, 5), 10_000));
    assert_eq!(report.outcome, Outcome::Passed, "ten seconds are the rate");
    let (report, _) = held(&loaded_of(CALLS, CALLS, quick(0, 5), 10_001));
    assert_eq!(
        said(&report),
        "the 10000 calls took 10001 ms, more than the 10 s of 1000 a second"
    );

    let (report, _) = held(&loaded_of(
        CALLS - 1,
        CALLS - 1,
        quick(1, 5)[1..].to_vec(),
        60_000,
    ));
    assert_eq!(
        said(&report),
        "9999 of 10000 calls were made within the time of the check",
        "the calls that the time cut are said before the rate"
    );

    let mut took = quick(200, 400);
    took.truncate(CALLS as usize - 3);
    let (report, load) = held(&loaded_of(CALLS, CALLS - 3, took, 60_000));
    assert_eq!(
        said(&report),
        "3 of 10000 calls were not answered 200 within their bound: PreToolUse was answered 500",
        "a call not answered is said before the times"
    );
    assert!(load.is_some());

    let (report, load) = held(&loaded_of(1, 0, Vec::new(), 0));
    assert_eq!(report.outcome, Outcome::Failed);
    assert_eq!(load, None, "no answer keeps no time");
    let (report, _) = held(&loaded_of(0, 0, Vec::new(), 0));
    assert_eq!(
        said(&report),
        "0 of 10000 calls were made within the time of the check",
        "no call made holds nothing"
    );
}

#[test]
fn a_connection_asks_for_the_floor_before_its_calls_and_makes_none_after_an_ask_that_failed() {
    assert_eq!(
        FLOOR_EACH * CONNECTIONS,
        FLOOR,
        "the connections ask for the floor between them"
    );
    assert_eq!(FLOOR_ROUTE, "/v1/actor", "the floor of block B14");
    let clock = SimulatedClock::new(at(1_000));
    let fake = Fake::new(&clock, 1, Vec::new());
    let seen = Arc::clone(&fake.seen);
    let one = loaded(&clock, at(4_000_000_000_000), vec![fake], &[played("a")]);
    let points: Vec<String> = seen
        .lock()
        .expect("the calls")
        .iter()
        .map(|seen| seen.point.clone())
        .collect();
    assert_eq!(points.len(), (FLOOR_EACH + EACH) as usize);
    assert!(
        points[..FLOOR_EACH as usize]
            .iter()
            .all(|point| point == "floor"),
        "the floor first: {points:?}"
    );
    assert_eq!(points[FLOOR_EACH as usize], "SessionStart");
    assert_eq!(
        one.run_ms,
        u64::from(EACH),
        "the run is that of the calls, without the floor"
    );
    assert_eq!(one.floor.took, vec![1; FLOOR_EACH as usize]);

    let each = EachThread::new(at(1_000));
    let failing = Fake {
        floors: vec![Ok(200), Ok(500)],
        ..Fake::new(&each, 1, Vec::new())
    };
    let fine = Fake::new(&each, 1, Vec::new());
    let two = loaded(
        &each,
        at(4_000_000_000_000),
        vec![failing, fine],
        &[played("a"), played("b")],
    );
    assert_eq!(
        (two.floor.calls, two.floor.answered),
        (FLOOR_EACH + 2, FLOOR_EACH + 1)
    );
    assert_eq!(
        two.floor.took,
        vec![1; FLOOR_EACH as usize + 1],
        "each ask that was answered is timed by its own answer, while the other connection asks"
    );
    assert_eq!(
        two.floor.first.as_deref(),
        Some("the floor was answered 500")
    );
    assert_eq!(
        two.posted.calls, EACH,
        "the connection whose ask of the floor failed makes no call"
    );
    let (report, load) = held(&two);
    assert_eq!(
        said(&report),
        format!(
            "1 of {} asks of the floor were not answered 200 within their bound: the floor was answered 500",
            FLOOR_EACH + 2
        ),
        "an ask of the floor not answered is said before the calls that it cut"
    );
    assert_eq!(load.and_then(|load| load.floor_p99_ms), Some(1));

    let panics = Fake {
        panics: Some(2),
        ..Fake::new(&clock, 1, Vec::new())
    };
    let three = loaded(&clock, at(4_000_000_000_000), vec![panics], &[played("a")]);
    assert_eq!(
        (three.posted.calls, three.posted.answered),
        (1, 0),
        "a thread that panicked made one call, which failed"
    );
    assert_eq!(
        three.posted.first.as_deref(),
        Some("the thread of a connection panicked")
    );
    assert_eq!(
        said(&held(&three).0),
        "1 of 1 calls were not answered 200 within their bound: the thread of a connection panicked"
    );
}

#[test]
fn each_connection_plays_a_session_of_its_own() {
    use hive_core::clock::SeededEntropy;
    let clock = SimulatedClock::new(at(1_000));
    let drawn = sessions(&clock, &SeededEntropy::new(7), Path::new("work")).expect("ids");
    let ids: std::collections::BTreeSet<_> =
        drawn.iter().map(|played| played.session.as_str()).collect();
    assert_eq!(
        (drawn.len(), ids.len()),
        (CONNECTIONS as usize, CONNECTIONS as usize)
    );
    assert!(
        drawn.iter().all(|played| played.work == Path::new("work")),
        "every session is in the folder work of the prefix"
    );
    struct Empty;
    impl Entropy for Empty {
        fn draw(&self) -> Result<[u8; 10], hive_core::clock::NoEntropy> {
            Err(hive_core::clock::NoEntropy)
        }
    }
    assert_eq!(
        sessions(&clock, &Empty, Path::new("work")),
        None,
        "no randomness, no session"
    );
}

/// What a server of the test read of one request: its head and its body.
fn request(reader: &mut BufReader<&std::net::TcpStream>) -> Option<(Vec<String>, String)> {
    let mut head = Vec::new();
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end().to_owned();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("Content-Length: ") {
            length = value.parse().ok()?;
        }
        head.push(line);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some((head, String::from_utf8(body).ok()?))
}

#[test]
fn a_kept_connection_posts_with_the_token_and_reads_each_answer_whole() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let answers: [&[u8]; 4] = [
        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}",
        b"HTTP/1.1 200 OK\r\ncontent-length: 14\r\nContent-Type: application/json\r\n\r\n{\"continue\":1}",
        b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: 20\r\n\r\n{\"actor\":\"the-test\"}",
    ];
    let clock = SimulatedClock::new(at(1_000));
    let deadline = at(1_000 + 30_000);
    let (heard, statuses, bounds, floor, closed) = thread::scope(|scope| {
        let server = scope.spawn(|| {
            let (stream, _) = listener.accept().expect("a connection");
            let mut reader = BufReader::new(&stream);
            let mut heard = Vec::new();
            for answer in answers {
                heard.push(request(&mut reader).expect("a request"));
                (&stream).write_all(answer).expect("an answer");
            }
            heard
        });
        let mut kept = Kept::open(port, "the-token", &clock, deadline).expect("a connection");
        let mut statuses = Vec::new();
        let mut bounds = Vec::new();
        for n in 0..3 {
            let status = kept
                .post(format!("{{\"n\":{n}}}").as_bytes(), &clock, deadline)
                .expect("an answer");
            statuses.push(status);
            bounds.push((
                kept.stream.read_timeout().expect("its bound of a read"),
                kept.stream.write_timeout().expect("its bound of a write"),
            ));
            clock.advance(hive_core::time::Duration::from_millis(1_000).expect("a second"));
        }
        let floor = kept.floor(&clock, deadline).expect("the floor");
        let heard = server.join().expect("the server");
        let closed = kept.post(b"{}", &clock, deadline);
        (heard, statuses, bounds, floor, closed)
    });
    let left = |seconds| Some(Duration::from_secs(seconds));
    assert_eq!(
        bounds,
        [
            (left(30), left(30)),
            (left(29), left(29)),
            (left(28), left(28))
        ],
        "a read and a write are bounded by the time left of the call, as the clock reads it"
    );
    assert_eq!(floor, 200, "the floor is read whole as an answer");
    assert_eq!(
        statuses,
        [200, 200, 503],
        "each answer is read whole, so the next is read from its own head"
    );
    let closed = closed.expect_err("the server closed the connection");
    assert_ne!(closed.kind(), io::ErrorKind::TimedOut, "{closed}");
    let (floor_head, floor_body) = &heard[3];
    assert_eq!(floor_head[0], "GET /v1/actor HTTP/1.1");
    assert!(
        floor_head
            .iter()
            .any(|line| line == "Authorization: Bearer the-token"),
        "{floor_head:?}"
    );
    assert!(floor_body.is_empty(), "the floor sends no body");
    for (n, (head, body)) in heard[..3].iter().enumerate() {
        assert_eq!(head[0], "POST /hooks/claude-code HTTP/1.1");
        assert!(
            head.iter()
                .any(|line| line == "Authorization: Bearer the-token"),
            "{head:?}"
        );
        assert!(
            head.iter()
                .any(|line| line == "Content-Type: application/json"),
            "{head:?}"
        );
        assert_eq!(body, &format!("{{\"n\":{n}}}"));
    }
}

#[test]
fn a_call_whose_time_is_gone_writes_nothing_and_a_head_that_does_not_read_is_refused() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let clock = SimulatedClock::new(at(1_000));
    let gone = Kept::open(port, "t", &clock, at(1_000)).err();
    assert_eq!(
        gone.map(|error| error.kind()),
        Some(io::ErrorKind::TimedOut),
        "no connect is made once the time is gone"
    );
    let mut kept = Kept::open(port, "t", &clock, at(2_000)).expect("a connection");
    let (stream, _) = listener.accept().expect("the connection");
    let error = kept
        .post(b"{}", &clock, at(1_000))
        .expect_err("the time is gone");
    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert_eq!(error.to_string(), "the time of the call was gone");
    drop(kept);
    let mut read = Vec::new();
    (&stream).read_to_end(&mut read).expect("the end");
    assert!(read.is_empty(), "nothing was written: {read:?}");

    assert_eq!(
        head_of(b"HTTP/1.1 200 OK\r\nCONTENT-LENGTH: 7\r\n\r\n").expect("a head"),
        (200, 7)
    );
    assert_eq!(
        head_of(b"HTTP/1.1 204 No Content\r\n\r\n").expect("a head"),
        (204, 0)
    );
    for head in [
        &b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"[..],
        b"HTTP/1.1 OK\r\n\r\n",
        b"{}HTTP/1.1 200 OK\r\n\r\n",
        b"HTTP/1.1 200 OK\r\nContent-Length: many\r\n\r\n",
    ] {
        assert!(head_of(head).is_err(), "{}", String::from_utf8_lossy(head));
    }
}

#[test]
fn a_socket_whose_time_ran_out_says_that_the_time_of_the_call_was_gone() {
    for kind in [io::ErrorKind::WouldBlock, io::ErrorKind::TimedOut] {
        let said = silent_or(io::Error::new(kind, "the system's words"));
        assert_eq!(
            (said.kind(), said.to_string()),
            (
                io::ErrorKind::TimedOut,
                "the time of the call was gone".to_owned()
            ),
            "{kind:?}: Unix says WouldBlock where Windows says TimedOut"
        );
    }
    let reset = silent_or(io::Error::new(io::ErrorKind::ConnectionReset, "reset"));
    assert_eq!(
        (reset.kind(), reset.to_string()),
        (io::ErrorKind::ConnectionReset, "reset".to_owned()),
        "another error is said as it came"
    );
}

#[test]
fn an_answer_of_more_than_its_most_bytes_is_refused() {
    let long = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
        ANSWER_MOST + 1
    )
    .into_bytes();
    let mut endless = b"HTTP/1.1 200 OK\r\n".to_vec();
    while endless.len() <= ANSWER_MOST {
        endless.extend_from_slice(b"X-Pad: 0123456789abcdef0123456789abcdef\r\n");
    }
    for answer in [long, endless] {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let clock = SimulatedClock::new(at(1_000));
        let deadline = at(1_000 + 30_000);
        let error = thread::scope(|scope| {
            let server = scope.spawn(|| {
                let (stream, _) = listener.accept().expect("a connection");
                let mut reader = BufReader::new(&stream);
                request(&mut reader).expect("a request");
                (&stream).write_all(&answer).expect("the answer");
                stream
                    .shutdown(Shutdown::Write)
                    .expect("the end of the answer");
                let mut rest = Vec::new();
                let _ = (&stream).read_to_end(&mut rest);
            });
            let mut kept = Kept::open(port, "t", &clock, deadline).expect("a connection");
            let error = kept
                .post(b"{}", &clock, deadline)
                .expect_err("an answer too long");
            drop(kept);
            server.join().expect("the server");
            error
        });
        assert_eq!(
            error.to_string(),
            format!("an answer of more than {ANSWER_MOST} bytes"),
            "{}",
            String::from_utf8_lossy(&answer[..40])
        );
    }
}

#[test]
fn load_reads_the_port_of_its_daemon_from_the_home_and_fails_where_it_takes_no_connection() {
    use hive_api::contract::MAJOR;
    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::ProofKey;
    use hive_core::clock::SeededEntropy;
    use hive_testkit::runner::home::Home;

    let folder = Home::new("selftest-load-run").expect("a folder of the test");
    let home = folder.folder().join("home");
    let work = folder.folder().join("work");
    let clock = SimulatedClock::new(at(1_000));
    let entropy = SeededEntropy::new(5);
    let deadline = at(1_000 + 60_000);
    let (report, load) = run_by(&home, &work, &clock, &entropy, deadline);
    assert_eq!(report.outcome, Outcome::Failed);
    assert!(
        said(&report).starts_with("the daemon names no port: "),
        "{report:?}"
    );
    assert_eq!(load, None);

    let port = {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        listener.local_addr().expect("its address").port()
    };
    let file = ApiFile {
        api: MAJOR,
        port,
        token: Token::from_bytes([7; 32]),
        proof: ProofKey::from_bytes([8; 32]),
    };
    crate::daemon::home::write_api_file(&home, &file).expect("api.json");
    let (report, load) = run_by(&home, &work, &clock, &entropy, deadline);
    assert_eq!(report.outcome, Outcome::Failed);
    assert!(
        said(&report).starts_with("the daemon took no connection: "),
        "{report:?}"
    );
    assert_eq!(load, None);
}
