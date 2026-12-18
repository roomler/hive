//! The soak of block B23: a busy simulated week through a real daemon, run once a night on each
//! system, built for release, at the scale of the night (`hive_testkit::nightly::week`).
//!
//! The test posts the hooks of the week as a shim posts them, stamped, over [`CONNECTIONS`]
//! connections, the hooks of one session over one connection in order. A hook that the daemon
//! answers `503` the test keeps in the spool, as the shim keeps it, and a pass of the drain takes
//! it. At the end of each simulated day it takes what the daemon holds, its resident memory and its
//! open handles, and the size of its store, and prints them with the hooks a second of that day, so
//! that a week that the runner stops still tells how its rate went as the daemon grew. At the end
//! of the week it asks each route of [`QUERIES`] [`ASKS`] times and takes the spread of the
//! answers.
//!
//! What holds on every machine it asserts: every hook answered with 200 or kept in the spool, every
//! session of the week in the store, the memory and the handles level by the rule of a leak
//! (`hive_testkit::nightly::usage::level`), the store within [`MOST_BYTES_AN_EVENT`] bytes an
//! event, and no answer of a query slower than [`MOST_QUERY`]. What depends on the machine it
//! prints as lines of the budget [`BUDGET`], and the lane judges them against the trend of the
//! nights: the hooks a second, the resident memory and the handles of the last day, the bytes an
//! event, and the percentiles of each query.
//!
//! The day of the week at scale 1 runs on every change, so that the soak cannot rot between two
//! nights: the same play, one day long, asserts the answers, the sessions and the queries.

use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive::daemon::sources::pause;
use hive::daemon::spool;
use hive::daemon::stamp::{STAMP, Stamp};
use hive_core::time::Timestamp;
use hive_testkit::nightly::budget::{Measure, Spread, Unit};
use hive_testkit::nightly::usage::{self, Usage};
use hive_testkit::nightly::week::{self, DAY, STEPS, Week};
use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::{Daemon, Server as _};
use serde_json::Value;

/// The binary under test.
const HIVE: &str = env!("CARGO_BIN_EXE_hive");

/// The connections that post the hooks side by side, as the shims of many sessions do. They stay
/// open for the whole week, so that the ephemeral ports of Windows are not used up.
const CONNECTIONS: usize = 16;

/// How long the daemon may take to start, and to stop.
const START: Duration = Duration::from_secs(60);

/// The most that one answer, or the drain of the spool, may take before the test fails.
const WAIT: Duration = Duration::from_secs(60);

/// The steps that a connection may be behind the test before the test waits for it.
const AHEAD: usize = 4;

/// The routes that are asked at the end of the week, by the name of their measures: the lists that
/// the cockpit opens first and the page of events from its start.
const QUERIES: &[(&str, &str)] = &[
    ("sessions", "/v1/sessions?limit=100"),
    ("runs", "/v1/runs?limit=100"),
    ("events", "/v1/events?limit=1000"),
    ("cost", "/v1/cost"),
];

/// How many times each route is asked at the end of the week.
const ASKS: usize = 200;

/// How many times each route is asked at the end of the day that runs on every change.
const DAY_ASKS: usize = 10;

/// The handles that a level daemon may gain over a week beside a fifth: the connections of the
/// test and the files of the store that a checkpoint opens.
const HANDLE_SLACK: u64 = 2 * CONNECTIONS as u64 + 16;

/// The bound of the store, in bytes an event. The ep-7 of block B08 measures 786 bytes an event
/// with its indexes, and a busy week of many short sessions writes smaller events.
const MOST_BYTES_AN_EVENT: u64 = 1_200;

/// The slowest answer of a query that any machine gives, at the scale of the night. A slow query
/// that stays under it is caught by the trend.
const MOST_QUERY: Duration = Duration::from_secs(2);

/// The budget that the soak prints its measures under.
const BUDGET: &str = "soak.week";

/// The bound of the span of a whole week, which only bounds what a span can say.
const WEEK_MOST: Duration = Duration::from_secs(7 * 24 * 3600);

/// The name of the harness in the route of a hook and in the spool.
const HARNESS: &str = "claude-code";

/// A span of real time: what is left of a deadline set at its start, read through the kit's
/// deadline, the one reader of the real clock that the test has.
struct Span {
    deadline: Deadline,
    bound: Duration,
}

impl Span {
    fn within(bound: Duration) -> Self {
        Self {
            deadline: Deadline::after(bound),
            bound,
        }
    }

    fn took(&self) -> Duration {
        self.bound.saturating_sub(self.deadline.left())
    }
}

/// The reading side of a kept connection.
struct ReadHalf(Arc<TcpStream>);

impl std::io::Read for ReadHalf {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        (&*self.0).read(buffer)
    }
}

/// A kept connection to the daemon, which posts hooks and asks routes, and reads their answers.
struct Kept {
    stream: Arc<TcpStream>,
    answers: BufReader<ReadHalf>,
    address: SocketAddr,
    token: String,
}

impl Kept {
    fn open(address: SocketAddr, token: &str) -> Self {
        let stream =
            TcpStream::connect(address).unwrap_or_else(|why| panic!("no connection: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream.set_nodelay(true).expect("no delay");
        let stream = Arc::new(stream);
        Self {
            answers: BufReader::new(ReadHalf(Arc::clone(&stream))),
            stream,
            address,
            token: token.to_owned(),
        }
    }

    /// Posts one hook under its stamp, and gives the status of its answer.
    fn post(&mut self, body: &str, stamp: &Stamp) -> u16 {
        let request = format!(
            "POST /hooks/{HARNESS} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n{STAMP}: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.address,
            self.token,
            stamp.text(),
            body.len()
        );
        self.ask(&request).unwrap_or_else(|why| panic!("{why}")).0
    }

    /// Asks for `target`, and gives the status and the body of its answer, or what went wrong.
    fn get(&mut self, target: &str) -> Result<(u16, Vec<u8>), String> {
        let request = format!(
            "GET {target} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n\r\n",
            self.address, self.token
        );
        self.ask(&request)
    }

    /// Writes one request whole, and reads its answer whole, which names its length, or gives
    /// what went wrong: a request not written, or an answer not read within [`WAIT`].
    fn ask(&mut self, request: &str) -> Result<(u16, Vec<u8>), String> {
        (&*self.stream)
            .write_all(request.as_bytes())
            .map_err(|why| format!("the request is not written: {why}"))?;
        let mut line = String::new();
        self.answers
            .read_line(&mut line)
            .map_err(|why| format!("no answer: {why}"))?;
        let status = line
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .ok_or_else(|| format!("no status: {line:?}"))?;
        let mut length = None;
        loop {
            line.clear();
            self.answers
                .read_line(&mut line)
                .map_err(|why| format!("no head: {why}"))?;
            let header = line.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = Some(
                    value
                        .trim()
                        .parse()
                        .map_err(|why| format!("a length {value:?}: {why}"))?,
                );
            }
        }
        let length: usize = length.ok_or("an answer names its length")?;
        let mut body = vec![0; length];
        self.answers
            .read_exact(&mut body)
            .map_err(|why| format!("no body: {why}"))?;
        Ok((status, body))
    }
}

/// The stamp of a hook of the week.
fn stamp_of(hook: &week::Hook) -> Stamp {
    Stamp {
        at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
        seed: hook.seed,
    }
}

/// What one connection did with the hooks of one step.
#[derive(Default)]
struct Posted {
    /// Hooks answered 503 and kept in the spool.
    kept: usize,
    /// Hooks answered anything else, with the status.
    refused: Vec<(String, u16)>,
}

/// What a play of the week saw.
struct Played {
    /// Hooks posted.
    hooks: usize,
    /// Hooks answered 503 and kept in the spool.
    kept: usize,
    /// Hooks answered neither 200 nor 503, with the status, the first few.
    refused: Vec<(String, u16)>,
    /// How many hooks were refused.
    refused_count: usize,
    /// The usage of the daemon at the end of each day.
    days: Vec<Usage>,
    /// The bytes of the file of the store and of its journal at the end of each day.
    bytes: Vec<(u64, u64)>,
    /// The real time of the posting, without the time of the measures at the ends of the days.
    posting: Duration,
    /// The harness's id of each session that fired a `SessionStart`, as its input names it.
    started: BTreeSet<String>,
    /// The harness's id of each session that a hook of the play names.
    sessions: BTreeSet<String>,
}

/// The bytes of the store of the home: its file, and its journal, which a checkpoint empties into
/// the file and which only explains the file.
fn store_bytes(home: &Path) -> (u64, u64) {
    let file = home.join(hive_store::sqlite::FILE);
    let journal = home.join(format!("{}-wal", hive_store::sqlite::FILE));
    let size = |path: &Path| std::fs::metadata(path).map_or(0, |meta| meta.len());
    let bytes = size(&file);
    assert!(bytes > 0, "the store lies at {}", file.display());
    (bytes, size(&journal))
}

/// Plays the steps `0..steps` of `week` into the daemon, and measures at the end of each day.
fn play(daemon: &Daemon, week: Week, steps: u32) -> Played {
    let (address, token) = (daemon.address(), daemon.token());
    let home = daemon.home().to_path_buf();
    let (report, reports) = mpsc::channel::<Posted>();
    let mut batches = Vec::with_capacity(CONNECTIONS);
    let posting: Vec<_> = (0..CONNECTIONS)
        .map(|_| {
            let (batch, steps) = mpsc::sync_channel::<Vec<week::Hook>>(AHEAD);
            batches.push(batch);
            let (token, report, home) = (token.clone(), report.clone(), home.clone());
            thread::spawn(move || {
                let mut kept = Kept::open(address, &token);
                for hooks in steps {
                    let mut posted = Posted::default();
                    for hook in hooks {
                        let stamp = stamp_of(&hook);
                        match kept.post(&hook.input, &stamp) {
                            200 => {}
                            503 => {
                                // The daemon was busy: the shim keeps the hook in the spool under
                                // its stamp, and a pass of the drain takes it.
                                let spooled = spool::keep(
                                    &home,
                                    HARNESS,
                                    &stamp,
                                    hook.input.as_bytes(),
                                    &spool::BOUND,
                                );
                                assert!(
                                    matches!(spooled, Ok(spool::Kept::File(_))),
                                    "a hook answered 503 is kept in the spool: {spooled:?}"
                                );
                                posted.kept += 1;
                            }
                            status => posted.refused.push((hook.input, status)),
                        }
                    }
                    if report.send(posted).is_err() {
                        return;
                    }
                }
            })
        })
        .collect();
    drop(report);
    let mut played = Played {
        hooks: 0,
        kept: 0,
        refused: Vec::new(),
        refused_count: 0,
        days: Vec::new(),
        bytes: Vec::new(),
        posting: Duration::ZERO,
        started: BTreeSet::new(),
        sessions: BTreeSet::new(),
    };
    let (mut sent, mut heard) = (0, 0);
    let mut measuring = Duration::ZERO;
    let whole = Span::within(WEEK_MOST);
    let (mut today, mut posted_today) = (Span::within(WEEK_MOST), 0usize);
    for step in 0..steps {
        let mut each: Vec<Vec<week::Hook>> = (0..CONNECTIONS).map(|_| Vec::new()).collect();
        for hook in week.step(step) {
            played.hooks += 1;
            posted_today += 1;
            // A case may name more sessions than its own, as a clear or a resume does: the
            // harness's id of each comes from the input itself.
            let input: Value = serde_json::from_str(&hook.input).expect("a hook is JSON");
            let session = input["session_id"].as_str().unwrap_or_default().to_owned();
            if input["hook_event_name"] == "SessionStart" {
                played.started.insert(session.clone());
            }
            played.sessions.insert(session);
            each[hook.session as usize % CONNECTIONS].push(hook);
        }
        for (batch, hooks) in batches.iter().zip(each) {
            batch.send(hooks).expect("a connection of the test posts");
            sent += 1;
        }
        // The reports that came, so that they do not pile up over a week.
        while let Ok(posted) = reports.try_recv() {
            heard += 1;
            tally(&mut played, posted);
        }
        if Week::ends_a_day(step) || step + 1 == steps {
            while heard < sent {
                let posted = reports
                    .recv_timeout(WAIT * 10)
                    .expect("every connection reports its steps");
                heard += 1;
                tally(&mut played, posted);
            }
            let rate = posted_today as f64 / today.took().as_secs_f64().max(f64::EPSILON);
            let measure = Span::within(WAIT * 10);
            let usage = usage::of(daemon.pid())
                .unwrap_or_else(|why| panic!("the usage of the daemon: {why}"));
            let bytes = store_bytes(&home);
            played.days.push(usage);
            played.bytes.push(bytes);
            measuring += measure.took();
            // The measures of a day are printed as it ends, so that a week that the runner stops
            // still tells how far it came and how its rate went as the daemon grew.
            for measure in day_measures(played.days.len(), rate, usage, bytes) {
                measure.print();
            }
            (today, posted_today) = (Span::within(WEEK_MOST), 0);
        }
    }
    drop(batches);
    for connection in posting {
        connection.join().expect("a connection of the test posts");
    }
    played.posting = whole.took().saturating_sub(measuring);
    played
}

/// The measures of the day `day` of a play, counted from 1: the hooks a second of its posting, and
/// the usage of the daemon and the bytes of its store at its end.
fn day_measures(day: usize, rate: f64, usage: Usage, bytes: (u64, u64)) -> [Measure; 5] {
    [
        Measure::new(
            BUDGET,
            &format!("hooks.per_second.day{day}"),
            Unit::PerSecond,
            rate,
        ),
        Measure::new(
            BUDGET,
            &format!("resident.day{day}"),
            Unit::Bytes,
            usage.resident as f64,
        ),
        Measure::new(
            BUDGET,
            &format!("handles.day{day}"),
            Unit::Count,
            usage.handles as f64,
        ),
        Measure::new(
            BUDGET,
            &format!("bytes.day{day}"),
            Unit::Bytes,
            bytes.0 as f64,
        ),
        Measure::new(
            BUDGET,
            &format!("journal.day{day}"),
            Unit::Bytes,
            bytes.1 as f64,
        ),
    ]
    .map(Measure::context)
}

/// Adds what a connection did in a step to what the play saw.
fn tally(played: &mut Played, posted: Posted) {
    played.kept += posted.kept;
    played.refused_count += posted.refused.len();
    let room = 5usize.saturating_sub(played.refused.len());
    played.refused.extend(posted.refused.into_iter().take(room));
}

/// Waits until the passes of the drain have emptied the spool.
fn drained(daemon: &Daemon) {
    let emptied = Deadline::after(WAIT);
    let left = loop {
        let left = spool::waiting(daemon.home()).map(|hooks| hooks.len());
        if matches!(left, Ok(0)) || emptied.passed() {
            break left;
        }
        pause(Duration::from_millis(20));
    };
    assert!(
        matches!(left, Ok(0)),
        "the passes of the drain empty the spool within {WAIT:?}: {left:?} hooks left"
    );
}

/// What the store holds of a play: how many events, and the harness's id of each session that
/// started.
struct Held {
    events: u64,
    started: BTreeSet<String>,
}

/// Reads every event of the daemon, page after page, over one kept connection.
fn held(daemon: &Daemon) -> Held {
    let mut kept = Kept::open(daemon.address(), &daemon.token());
    let mut held = Held {
        events: 0,
        started: BTreeSet::new(),
    };
    let mut target = "/v1/events?limit=1000".to_owned();
    loop {
        let (status, body) = kept
            .get(&target)
            .unwrap_or_else(|why| panic!("GET {target}: {why}"));
        assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
        let page: Value = serde_json::from_slice(&body).expect("a page of events");
        for item in page["items"].as_array().expect("the items of a page") {
            held.events += 1;
            let event = &item["event"];
            if event["kind"] == "session.started"
                && let Some(id) = event["data"]["harness_id"].as_str()
            {
                held.started.insert(id.to_owned());
            }
        }
        let Some(next) = page["next"].as_str() else {
            return held;
        };
        target = format!("/v1/events?limit=1000&after={next}");
    }
}

/// What the asks of one route found: the spread of its answers, and what went wrong where it
/// gave no answer.
struct Asked {
    name: &'static str,
    spread: Spread,
    unanswered: Option<String>,
}

/// Asks each route of [`QUERIES`] `asks` times over a kept connection, and gives the spread of
/// the answers of each, by the name of the route. A route that gives no answer within [`WAIT`]
/// is a slow route: the time that it was waited for is one of its times, it is asked no more, and
/// the next route is asked over a new connection.
fn asked(daemon: &Daemon, asks: usize) -> Vec<Asked> {
    let mut kept = Kept::open(daemon.address(), &daemon.token());
    QUERIES
        .iter()
        .map(|(name, target)| {
            let mut times = Vec::with_capacity(asks);
            let mut unanswered = None;
            for _ in 0..asks {
                let span = Span::within(WAIT);
                let answer = kept.get(target);
                times.push(span.took());
                match answer {
                    Ok((status, body)) => assert_eq!(
                        status,
                        200,
                        "GET {target}: {}",
                        String::from_utf8_lossy(&body)
                    ),
                    Err(why) => {
                        let took = times.last().copied().unwrap_or(WAIT);
                        println!("GET {target} gave no answer after {took:?}: {why}");
                        unanswered = Some(format!("GET {target} after {took:?}: {why}"));
                        kept = Kept::open(daemon.address(), &daemon.token());
                        break;
                    }
                }
            }
            Asked {
                name,
                spread: Spread::of(times),
                unanswered,
            }
        })
        .collect()
}

/// What holds of every play: each hook answered, each session in the store, and the store holds
/// what it holds.
fn checked(daemon: &Daemon, played: &Played) -> Held {
    assert!(
        played.refused_count == 0,
        "every hook is answered 200, or 503 and kept in the spool: {} of {} were not, the first: {:?}",
        played.refused_count,
        played.hooks,
        played.refused
    );
    drained(daemon);
    let held = held(daemon);
    let missing: Vec<&String> = played.started.difference(&held.started).take(5).collect();
    assert!(
        missing.is_empty(),
        "every session that started is in the store: {} of {} are not, the first: {missing:?}",
        played.started.difference(&held.started).count(),
        played.started.len()
    );
    let invented: Vec<&String> = held.started.difference(&played.sessions).take(5).collect();
    assert!(
        invented.is_empty(),
        "the store holds no session that the play did not start: {invented:?}"
    );
    held
}

/// The lines of the standard error of a daemon that a failure carries: its last.
const ERROR_LINES: usize = 20;

/// Stops the daemon, which ends by itself: what went wrong where it does not, with the last lines
/// of its standard error.
fn stopped(mut daemon: Daemon) -> Option<String> {
    let stopped = match daemon.stop(START) {
        Ok(stopped) => stopped,
        Err(why) => return Some(format!("the daemon does not stop: {why}")),
    };
    (stopped.ended != Ended::Exit(0)).then(|| {
        let lines: Vec<&str> = stopped.errors.lines().collect();
        format!(
            "the daemon ends by itself, and it ended {:?}; the last lines of its standard error:\n{}",
            stopped.ended,
            lines[lines.len().saturating_sub(ERROR_LINES)..].join("\n")
        )
    })
}

#[test]
#[ignore = "every night: a busy simulated week through a real daemon, at the scale of HIVE_SOAK_SCALE"]
fn a_busy_week_through_a_real_daemon_stays_level() {
    let week = Week::at(week::scale());
    let daemon = Daemon::start(Path::new(HIVE), START)
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    let played = play(&daemon, week, STEPS);
    // The measures of the play, and the rule of a leak, come before any route is asked, so that a
    // route that does not answer takes neither from the trend.
    let seconds = played.posting.as_secs_f64().max(f64::EPSILON);
    let last = played.days.last().copied().expect("a week has days");
    let measures = [
        Measure::new(
            BUDGET,
            "hooks.per_second",
            Unit::PerSecond,
            played.hooks as f64 / seconds,
        )
        .higher(),
        Measure::new(BUDGET, "resident.last", Unit::Bytes, last.resident as f64),
        Measure::new(BUDGET, "handles.last", Unit::Count, last.handles as f64),
        Measure::new(BUDGET, "hooks", Unit::Count, played.hooks as f64).context(),
        Measure::new(BUDGET, "kept", Unit::Count, played.kept as f64).context(),
    ];
    for measure in &measures {
        measure.print();
    }
    // What holds on every machine, each found in turn and all named at the end.
    let mut failures = Vec::new();
    if let Err(grew) = usage::level(&played.days, HANDLE_SLACK) {
        let leak = format!(
            "the daemon leaks over a week at scale {}: {grew}; each day: {:?}",
            week.scale, played.days
        );
        println!("{leak}");
        failures.push(leak);
    }
    let held = checked(&daemon, &played);
    let (bytes, _) = played.bytes.last().copied().unwrap_or_default();
    let per_event = bytes / held.events.max(1);
    Measure::new(BUDGET, "bytes_per_event", Unit::Bytes, per_event as f64).print();
    Measure::new(BUDGET, "events", Unit::Count, held.events as f64)
        .context()
        .print();
    if per_event > MOST_BYTES_AN_EVENT {
        failures.push(format!(
            "the store holds {per_event} bytes an event, where {MOST_BYTES_AN_EVENT} may: {bytes} bytes for {} events",
            held.events
        ));
    }
    let queries = asked(&daemon, ASKS);
    failures.extend(stopped(daemon));
    for query in &queries {
        for measure in query.spread.measures(BUDGET, query.name) {
            measure.print();
        }
    }
    let slow: Vec<String> = queries
        .iter()
        .filter(|query| query.spread.p99 > MOST_QUERY || query.unanswered.is_some())
        .map(|query| match &query.unanswered {
            Some(why) => format!("{} gave no answer: {why}", query.name),
            None => format!("{} at {:?}", query.name, query.spread.p99),
        })
        .collect();
    if !slow.is_empty() {
        failures.push(format!(
            "no query is slower than {MOST_QUERY:?} at the 99th percentile: {slow:?}"
        ));
    }
    assert!(
        failures.is_empty(),
        "the week at scale {} fails what holds on every machine:\n{}",
        week.scale,
        failures.join("\n")
    );
}

#[test]
fn a_day_of_the_week_at_scale_one_is_answered() {
    let daemon = Daemon::start(Path::new(HIVE), START)
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    let played = play(&daemon, Week::at(1), DAY);
    assert_eq!(played.days.len(), 1, "a day is measured once");
    let held = checked(&daemon, &played);
    assert!(
        held.events >= played.hooks as u64 / 2,
        "the hooks of a day make events: {} events of {} hooks",
        held.events,
        played.hooks
    );
    let queries = asked(&daemon, DAY_ASKS);
    assert_eq!(queries.len(), QUERIES.len());
    let unanswered: Vec<&String> = queries
        .iter()
        .filter_map(|query| query.unanswered.as_ref())
        .collect();
    assert!(
        unanswered.is_empty(),
        "every route answers a day: {unanswered:?}"
    );
    if let Some(why) = stopped(daemon) {
        panic!("{why}");
    }
}
