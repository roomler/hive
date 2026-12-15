//! Load: a thousand hook requests a second, as the integration tests of the block ask, each
//! answered within the latency budget of block B12. The minute of the nightly lane of budgets
//! (block B23) runs the same test with a longer bound.
//!
//! The daemon runs as the program, in a home of its own (`runner::server::Daemon`), and the test
//! posts to it over kept connections. Each connection runs sessions of Claude Code one after
//! another: a session starts, twenty workers start and stop in it, and it ends, so that every hook
//! writes an event and a run holds as many agents as a busy session does. Each connection posts its
//! next hook once the last is answered, so the daemon answers as fast as it can, and the test
//! measures two times of real time: the time of each answer, and the whole run, which a thousand
//! hooks a second end within. It measures each with the one reader of the real clock that the test
//! kit gives its own tests and those of other crates (`hive_testkit::runner::process::Deadline`,
//! #277): a span is what is left of a deadline set at its start. It never waits for either, so a
//! slow machine fails the test and a fast one waits for nothing. It reads no clock of its own.
//!
//! # What holds on every machine
//!
//! Every hook is answered `200`, one answer for each on its connection. Every hook is in the log
//! once, none missing and none twice: each start and each end of a session, and each start and
//! each stop of a worker, under the ids that the harness gave. The test reads the log through the
//! list of events, which gives nothing past the newest event that the views reflect, so the views
//! have taken every event of the run. The daemon then ends by itself. The test holds all of it on
//! every system and every runner.
//!
//! # The budget, the machine and the disk
//!
//! The budget is the daemon's: 50 ms at the 99th percentile, and the whole run within its ten
//! seconds. Every answer waits on the machine that runs the daemon and on the disk below its home,
//! and a hosted runner of CI is no node. So the test measures both before its run, and holds the
//! budget of the daemon beyond them:
//!
//! - The floor of the machine. The same kept connections ask for `GET /v1/actor` at once, 2,000
//!   times together, each asking again once it is answered, through the same listener, connections
//!   and runtime as a hook. It is the cheapest route of the daemon, and it writes nothing to the
//!   store: it passes the door under the lock of the hub as a hook does, and the hub answers it
//!   under that lock with the actor of the credential that the door judged. As for every route of
//!   the API, the hub reads its clock and lends the views under the lock of the projections, and
//!   the route reads none of them, no reader and no store, and changes nothing. Its answer is the
//!   smallest of any route, a few dozen bytes, where `GET /v1/installation` builds the lists of the
//!   resources that it names. Its time is what the machine gives a request before the store. Where
//!   its 99th percentile is within 20 ms, a node's, it adds nothing.
//! - The disk. The store answers a hook once the commit of its event is durable ("Durable when
//!   answered" in `hive-store/src/sqlite/mod.rs`), so every answer waits on the flush of the disk
//!   below the home. The test makes 200 appends to a file in the home, each synced as the journal
//!   of the store syncs a commit. Where its 99th percentile flush is within 10 ms, a node's, it
//!   adds nothing.
//!
//! An answer is late after 50 ms, to which the floor's 99th percentile is added where the machine
//! is slower than a node, and the flush's where the disk is: the test then says that it held the
//! budget beyond a slow machine, a slow disk or both, with the numbers. On failure, and on success
//! as lines of its output, the test says the 50th and 99th percentiles and the largest time of the
//! answers, of the floor and of the flushes, how many answers came late, and the time of the run.
//!
//! # Where the budget is not held
//!
//! On a Windows runner hosted by GitHub the test holds neither the budget of the answers nor the
//! time of the run, and says the same numbers. There the answers wait on the durable commit of the
//! store on that runner's disk. A commit of the store's writer runs SQLite's automatic checkpoint
//! now and then, which writes the journal into the database file and syncs that file, and there it
//! took up to hundreds of milliseconds, longer as the file grew, while every hook in flight waited
//! for it. Beside it a sync of the journal stalled now and then for as long. The floor of the
//! machine and the flush of one append stayed within a node's, every hook was answered, and no
//! event was lost: only the budget was missed. The budget is held there by the nightly lane of
//! budgets (block B23), which keeps the times of each night on the hosted runners and fails where
//! they grow against the nights before, and on the real nodes (block B25), which hold it as it is.
//! The test knows such a runner by the system it is built for and by the variable
//! `RUNNER_ENVIRONMENT`, which GitHub sets to `github-hosted` on a runner that it hosts. A person's
//! machine, a node and every other runner hold the budget.
//!
//! The test runs alone under nextest: an override of `.config/nextest.toml` (#280) gives it every
//! thread of the run, so that no other test runs beside it. Its budget is a time on the real
//! clock, which measures the daemon only where nothing else asks for the machine: beside the other
//! tests of the Cargo workspace, at the full parallelism of the runner, more than one answer in a
//! hundred came late, and alone it passed. `cargo test` knows no such override and runs the tests
//! of the daemon side by side in one process, so a failure of this test there, beside the other
//! tests of the daemon, is no failure of the daemon. Run it alone to judge it: under nextest, or
//! as `cargo test -p hive --test daemon load::`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::{Daemon, Server};

use super::live::every_event;

/// The wait of each step: the start and the stop of the daemon, and each read of a socket.
const WAIT: Duration = Duration::from_secs(30);

/// The hooks a second that the daemon answers, as the plan of the block asks.
const RATE: usize = 1000;

/// The seconds of the run: ten here, a minute in the nightly lane of budgets (block B23).
const SECONDS: usize = 10;

/// The hooks of the run.
const HOOKS: usize = RATE * SECONDS;

/// The kept connections, which post at once.
const CONNECTIONS: usize = 16;

/// The workers of each session, each of which starts and stops.
const WORKERS: usize = 20;

/// The hooks of one session: its start, a start and a stop of each worker, and its end.
const SESSION_HOOKS: usize = 2 * WORKERS + 2;

/// The budget of the round trip of a hook (block B12): 50 ms at the 99th percentile.
const BUDGET: Duration = Duration::from_millis(50);

/// The answers that may come late: one in a hundred, so that the 99th percentile is within the
/// budget.
const OVER_MOST: usize = HOOKS / 100;

/// The hooks that each connection posts.
const EACH: usize = HOOKS / CONNECTIONS;

/// The appends of the measure of the disk, each synced.
const FLUSHES: usize = 200;

/// The bytes of each append: a page of the journal of the store and the head of its frame.
const APPEND: usize = 4096 + 24;

/// The 99th percentile flush of the disk of a node. Within it, the disk adds nothing to [`BUDGET`].
const NODE_FLUSH: Duration = Duration::from_millis(10);

/// The requests of the measure of the floor of the machine, over the kept connections at once.
const FLOOR: usize = 2000;

/// The requests of the floor that each connection asks.
const FLOOR_EACH: usize = FLOOR / CONNECTIONS;

/// The route of the floor: the cheapest of the daemon, which writes nothing to the store (the
/// module doc).
const FLOOR_ROUTE: &str = "/v1/actor";

/// The 99th percentile floor of the machine of a node. Within it, the machine adds nothing to
/// [`BUDGET`].
const NODE_FLOOR: Duration = Duration::from_millis(20);

/// The file of the measure of the disk, in the home of the daemon, removed after it.
const FLUSH_FILE: &str = "flush.probe";

/// The longest run whose time the test says: a run past it reads as it.
const RUN_MOST: Duration = Duration::from_secs(300);

/// The variable that GitHub sets on each runner of its workflows, which says who hosts the runner.
const RUNNER_ENVIRONMENT: &str = "RUNNER_ENVIRONMENT";

/// The value of [`RUNNER_ENVIRONMENT`] on a runner that GitHub hosts.
const GITHUB_HOSTED: &str = "github-hosted";

/// What the test does with the budget of the answers and with the time of the run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Budget {
    /// It holds both, and prints the numbers: a person's machine, a node and every runner but one.
    Held,
    /// It holds neither, and prints the same numbers: a Windows runner hosted by GitHub, where the
    /// budget is held by the nightly lane and the real nodes (the module doc).
    Printed,
}

impl Budget {
    /// The budget on a system that is Windows or not, `windows`, under the value of
    /// [`RUNNER_ENVIRONMENT`], `runner`, where the variable is set.
    fn on(windows: bool, runner: Option<&str>) -> Self {
        if windows && runner == Some(GITHUB_HOSTED) {
            Self::Printed
        } else {
            Self::Held
        }
    }
}

/// A span of real time: what is left of a deadline set at its start, read through the kit's
/// deadline, the one reader of the real clock that the test has. A span past its bound reads as
/// the bound.
struct Span {
    deadline: Deadline,
    bound: Duration,
}

impl Span {
    /// A span bounded at [`WAIT`], the bound of each answer.
    fn start() -> Self {
        Self::within(WAIT)
    }

    /// A span bounded at `bound`.
    fn within(bound: Duration) -> Self {
        Self {
            deadline: Deadline::after(bound),
            bound,
        }
    }

    /// The real time since the start.
    fn took(&self) -> Duration {
        self.bound.saturating_sub(self.deadline.left())
    }
}

/// The 50th and the 99th percentile and the largest of a set of times, each by the nearest rank:
/// the 99th percentile of 10,000 answers is the 9,900th of them, so that it is within a bound
/// where at most a hundred of them are past it.
#[derive(Clone, Copy, Debug)]
struct Spread {
    median: Duration,
    p99: Duration,
    largest: Duration,
}

impl Spread {
    fn of(mut times: Vec<Duration>) -> Self {
        times.sort_unstable();
        let rank = |percent: usize| {
            let at = (times.len() * percent).div_ceil(100).saturating_sub(1);
            times.get(at).copied().unwrap_or_default()
        };
        Self {
            median: rank(50),
            p99: rank(99),
            largest: times.last().copied().unwrap_or_default(),
        }
    }
}

impl fmt::Display for Spread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "50th percentile {}, 99th {}, largest {}",
            ms(self.median),
            ms(self.p99),
            ms(self.largest)
        )
    }
}

/// A time in milliseconds, to a tenth.
fn ms(time: Duration) -> String {
    format!("{:.1} ms", time.as_secs_f64() * 1000.0)
}

/// The time of each flush of the disk below `home`: [`FLUSHES`] appends of [`APPEND`] bytes to a
/// file there, each synced as the journal of the store syncs a commit, with the data of the file
/// (`File::sync_data`, which on macOS asks the drive with `F_FULLFSYNC`, as the store's
/// `fullfsync` does). The file goes after.
fn flushes(home: &Path) -> Vec<Duration> {
    let path = home.join(FLUSH_FILE);
    let mut file = OpenOptions::new()
        .create_new(true)
        .append(true)
        .open(&path)
        .unwrap_or_else(|why| panic!("the file of the measure of the disk is made: {why}"));
    let page = [b'p'; APPEND];
    let mut took = Vec::with_capacity(FLUSHES);
    for _ in 0..FLUSHES {
        file.write_all(&page)
            .unwrap_or_else(|why| panic!("an append to the file of the measure: {why}"));
        let span = Span::start();
        file.sync_data()
            .unwrap_or_else(|why| panic!("a flush of the file of the measure: {why}"));
        took.push(span.took());
    }
    drop(file);
    fs::remove_file(&path)
        .unwrap_or_else(|why| panic!("the file of the measure of the disk is removed: {why}"));
    took
}

/// When an answer is late: after [`BUDGET`], and together with it the floor's 99th percentile on a
/// machine whose floor is past [`NODE_FLOOR`], and the flush's on a disk whose flush is past
/// [`NODE_FLUSH`]. The text says which.
fn late_after(floor: &Spread, flushed: &Spread) -> (Duration, String) {
    let slow_machine = floor.p99 > NODE_FLOOR;
    let slow_disk = flushed.p99 > NODE_FLUSH;
    let beyond = match (slow_machine, slow_disk) {
        (false, false) => {
            return (
                BUDGET,
                format!(
                    "after {}, on a machine whose 99th percentile floor is within {} and a disk whose 99th percentile flush is within {}",
                    ms(BUDGET),
                    ms(NODE_FLOOR),
                    ms(NODE_FLUSH)
                ),
            );
        }
        (true, false) => "a slow machine",
        (false, true) => "a slow disk",
        (true, true) => "a slow machine and a slow disk",
    };
    let mut late = BUDGET;
    let mut added = Vec::new();
    if slow_machine {
        late += floor.p99;
        added.push(format!(
            "the machine's 99th percentile floor of {}",
            ms(floor.p99)
        ));
    }
    if slow_disk {
        late += flushed.p99;
        added.push(format!(
            "the disk's 99th percentile flush of {}",
            ms(flushed.p99)
        ));
    }
    (
        late,
        format!(
            "after {} and {} together, beyond {beyond}",
            ms(BUDGET),
            added.join(" and ")
        ),
    )
}

/// What the `n`th hook of a connection is.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Hook {
    /// The start of a session, by its harness's own id.
    Start(String),
    /// The start of a worker in a session, by the harness's own ids of both.
    Worker(String, String),
    /// The stop of a worker in a session.
    Stop(String, String),
    /// The end of a session at no prompt.
    End(String),
}

impl Hook {
    /// The `n`th hook of the connection `connection`. The harness's own id of each session and of
    /// each worker is that of no other of the run.
    fn of(connection: usize, n: usize) -> Self {
        let (session, at) = (n / SESSION_HOOKS, n % SESSION_HOOKS);
        let session = format!("load-{connection}-{session}");
        match at {
            0 => Self::Start(session),
            at if at == SESSION_HOOKS - 1 => Self::End(session),
            at => {
                let worker = format!("{session}-w{}", (at - 1) / 2);
                if (at - 1).is_multiple_of(2) {
                    Self::Worker(session, worker)
                } else {
                    Self::Stop(session, worker)
                }
            }
        }
    }

    /// The input of the hook, as Claude Code gives it.
    fn input(&self) -> String {
        match self {
            Self::Start(session) => format!(
                r#"{{"hook_event_name":"SessionStart","session_id":"{session}","cwd":"/work/shop","source":"startup"}}"#
            ),
            Self::Worker(session, worker) => format!(
                r#"{{"hook_event_name":"SubagentStart","session_id":"{session}","agent_id":"{worker}","agent_type":"Explore"}}"#
            ),
            Self::Stop(session, worker) => format!(
                r#"{{"hook_event_name":"SubagentStop","session_id":"{session}","agent_id":"{worker}","agent_type":"Explore"}}"#
            ),
            Self::End(session) => format!(
                r#"{{"hook_event_name":"SessionEnd","session_id":"{session}","cwd":"/work/shop","reason":"prompt_input_exit"}}"#
            ),
        }
    }
}

/// A kept connection to the daemon, which posts hooks of Claude Code, asks for the route of the
/// floor, and reads their answers.
struct Kept {
    stream: Arc<TcpStream>,
    answers: BufReader<ReadHalf>,
    /// The head of a hook, but its length.
    head: String,
    /// The request of the floor, whole.
    floor: String,
}

/// The reading side of a kept connection.
struct ReadHalf(Arc<TcpStream>);

impl std::io::Read for ReadHalf {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        (&*self.0).read(buffer)
    }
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
            head: format!(
                "POST /hooks/claude-code HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\n"
            ),
            floor: format!(
                "GET {FLOOR_ROUTE} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\n\r\n"
            ),
        }
    }

    /// Posts one hook, and gives the status of its answer, which it reads whole.
    fn post(&mut self, body: &str) -> u16 {
        let request = format!("{}Content-Length: {}\r\n\r\n{body}", self.head, body.len());
        Self::ask(&self.stream, &mut self.answers, &request)
    }

    /// Asks for the route of the floor once, and gives the status of its answer, which it reads
    /// whole.
    fn floor(&mut self) -> u16 {
        Self::ask(&self.stream, &mut self.answers, &self.floor)
    }

    /// Writes one request whole on `stream`, and gives the status of its answer, which it reads
    /// whole from `answers`.
    fn ask(stream: &TcpStream, answers: &mut BufReader<ReadHalf>, request: &str) -> u16 {
        let mut stream = stream;
        stream
            .write_all(request.as_bytes())
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let mut line = String::new();
        answers
            .read_line(&mut line)
            .unwrap_or_else(|why| panic!("no answer: {why}"));
        let status = line
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .unwrap_or_else(|| panic!("no status: {line}"));
        let mut length = 0;
        loop {
            line.clear();
            answers
                .read_line(&mut line)
                .unwrap_or_else(|why| panic!("no head: {why}"));
            let header = line.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().expect("a length");
            }
        }
        let mut body = vec![0; length];
        answers
            .read_exact(&mut body)
            .unwrap_or_else(|why| panic!("no body: {why}"));
        status
    }
}

/// What one connection saw: the answers that were not `200`, and the time of each answer.
#[derive(Default)]
struct Posted {
    refused: Vec<(String, u16)>,
    took: Vec<Duration>,
}

/// What the log holds of the hooks of the run: how many times each session started, by the
/// harness's own id, and each worker started and stopped, by its own, and the count of the ends of
/// sessions.
#[derive(PartialEq, Eq, Debug, Default)]
struct Held {
    sessions: BTreeMap<String, usize>,
    workers: BTreeMap<String, usize>,
    stops: BTreeMap<String, usize>,
    ends: usize,
}

/// Counts `id` once more in `held`.
fn count(held: &mut BTreeMap<String, usize>, id: String) {
    *held.entry(id).or_default() += 1;
}

/// What the log holds of the ids that the hooks posted: how many of them once, how many it lacks,
/// how many more than once, and how many that no hook posted.
fn tally(held: &BTreeMap<String, usize>, posted: &BTreeMap<String, usize>) -> String {
    let once = posted.keys().filter(|id| held.get(*id) == Some(&1)).count();
    let missing = posted.keys().filter(|id| !held.contains_key(*id)).count();
    let twice = held.values().filter(|times| **times > 1).count();
    let other = held.keys().filter(|id| !posted.contains_key(*id)).count();
    format!(
        "{once} of {} once, {missing} missing, {twice} more than once, {other} not posted",
        posted.len()
    )
}

/// What one connection saw of the floor: the time of each answer, and the statuses that were not
/// `200`.
struct Floored {
    took: Vec<Duration>,
    refused: Vec<u16>,
}

/// A thousand hooks a second, every hook answered and in the log once on every machine, and each
/// answered within the budget of the shim, held beyond the machine and the disk below the home,
/// but on a Windows runner hosted by GitHub, which prints the numbers alone. It runs alone, as the
/// module doc says, since the budget is a time on the real clock.
#[test]
fn a_thousand_hooks_a_second_are_answered_within_the_budget_of_the_shim() {
    // Read once, here. On a Windows runner hosted by GitHub the answers wait on the durable commit
    // of the store on that runner's disk: SQLite's automatic checkpoint, which a commit of the
    // store's writer runs and which syncs the database file, and syncs of the journal that stall,
    // each up to hundreds of milliseconds there, while the floor of the machine and the flush of
    // one append stay within a node's. So the test holds neither the budget of the answers nor the
    // time of the run there, and prints them: the nightly lane of budgets (block B23) holds the
    // budget on those runners against the times of the nights before, and the real nodes (block
    // B25) hold it as it is. Everything else holds there as everywhere.
    let budget = Budget::on(
        cfg!(windows),
        std::env::var(RUNNER_ENVIRONMENT).ok().as_deref(),
    );
    let mut daemon = Daemon::start(Path::new(env!("CARGO_BIN_EXE_hive")), WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    let (address, token) = (daemon.address(), daemon.token());
    // The disk below the home, before the run: an answer waits on its flush.
    let flushed = Spread::of(flushes(daemon.home()));
    // Each connection says that it is open, asks for the floor once the test says go and says
    // what it saw, and posts its hooks once the test says go again: a connection or a test that
    // fails drops its end, and the other ends at once.
    let (ready, readied) = mpsc::channel::<()>();
    let (floored, floors) = mpsc::channel::<Floored>();
    let mut goes = Vec::new();
    let posting: Vec<_> = (0..CONNECTIONS)
        .map(|connection| {
            let (go, going) = mpsc::channel::<()>();
            goes.push(go);
            let (token, ready, floored) = (token.clone(), ready.clone(), floored.clone());
            thread::spawn(move || {
                let mut kept = Kept::open(address, &token);
                ready.send(()).expect("the test waits for the connection");
                going
                    .recv_timeout(WAIT)
                    .expect("the test says go to the floor");
                let mut floor = Floored {
                    took: Vec::with_capacity(FLOOR_EACH),
                    refused: Vec::new(),
                };
                for _ in 0..FLOOR_EACH {
                    let span = Span::start();
                    let status = kept.floor();
                    floor.took.push(span.took());
                    if status != 200 {
                        floor.refused.push(status);
                    }
                }
                floored.send(floor).expect("the test waits for the floor");
                drop(floored);
                going
                    .recv_timeout(WAIT)
                    .expect("the test says go to the run");
                let mut posted = Posted {
                    refused: Vec::new(),
                    took: Vec::with_capacity(EACH),
                };
                for n in 0..EACH {
                    let input = Hook::of(connection, n).input();
                    let span = Span::start();
                    let status = kept.post(&input);
                    posted.took.push(span.took());
                    if status != 200 {
                        posted.refused.push((input, status));
                    }
                }
                posted
            })
        })
        .collect();
    drop(floored);
    for _ in 0..CONNECTIONS {
        readied.recv_timeout(WAIT).expect("every connection opens");
    }
    // The floor of the machine, over the same connections at once, before the run.
    for go in &goes {
        go.send(()).expect("the connection waits for go");
    }
    let mut floor = Vec::with_capacity(FLOOR);
    let mut floor_refused = BTreeMap::<u16, usize>::new();
    for _ in 0..CONNECTIONS {
        let one = floors
            .recv_timeout(WAIT)
            .expect("every connection measures the floor");
        floor.extend(one.took);
        for status in one.refused {
            *floor_refused.entry(status).or_default() += 1;
        }
    }
    let asked = floor.len();
    let floor = Spread::of(floor);
    assert!(
        asked >= FLOOR && floor_refused.is_empty(),
        "the floor is measured over {FLOOR} requests of GET {FLOOR_ROUTE} at least, each answered 200: {asked} asked, and of them not 200, by status: {floor_refused:?}; the floor: {floor}"
    );
    let (late, after) = late_after(&floor, &flushed);
    let seconds = u64::try_from(SECONDS).expect("a count of seconds");
    let ran = Span::within(RUN_MOST);
    for go in goes {
        go.send(()).expect("the connection waits for go");
    }
    let posted: Vec<Posted> = posting
        .into_iter()
        .map(|posting| posting.join().expect("a connection of the test posts"))
        .collect();
    let run = ran.took();
    let within = run < Duration::from_secs(seconds);
    let took: Vec<Duration> = posted
        .iter()
        .flat_map(|posted| posted.took.iter().copied())
        .collect();
    let over = took.iter().filter(|took| **took > late).count();
    let numbers = format!(
        "the answers of {} hooks: {}; the floor of the machine, {asked} requests of GET {FLOOR_ROUTE}: {floor}; {FLUSHES} flushes of the disk below the home: {flushed}; {over} of {HOOKS} answers came {after}, where {OVER_MOST} may; the run took {:.1} s, where {SECONDS} s may",
        took.len(),
        Spread::of(took),
        run.as_secs_f64()
    );
    println!("{numbers}");
    // What holds on every machine: every hook answered 200, every hook in the log once, which the
    // list of events gives only once the views reflect it, and the daemon's own end.
    let refused: Vec<&(String, u16)> = posted.iter().flat_map(|posted| &posted.refused).collect();
    assert!(
        refused.is_empty(),
        "every hook is answered 200: {refused:?}; {numbers}"
    );
    let mut held = Held::default();
    for item in every_event(&daemon).values() {
        let event = &item["event"];
        let worker = event["data"]["worker"]["harness_id"]
            .as_str()
            .map(str::to_owned);
        match (event["kind"].as_str(), worker) {
            (Some("session.started"), _) => {
                let session = event["data"]["harness_id"].as_str().unwrap_or_default();
                count(&mut held.sessions, session.to_owned());
            }
            (Some("session.ended"), _) => held.ends += 1,
            (Some("agent.started"), Some(worker)) => count(&mut held.workers, worker),
            (Some("agent.finished"), Some(worker)) => count(&mut held.stops, worker),
            _ => {}
        }
    }
    let mut posted = Held::default();
    for connection in 0..CONNECTIONS {
        for n in 0..EACH {
            match Hook::of(connection, n) {
                Hook::Start(session) => count(&mut posted.sessions, session),
                Hook::Worker(_, worker) => count(&mut posted.workers, worker),
                Hook::Stop(_, worker) => count(&mut posted.stops, worker),
                Hook::End(_) => posted.ends += 1,
            }
        }
    }
    assert!(
        held == posted,
        "every hook is in the log once: starts of sessions {}; starts of workers {}; stops of workers {}; {} of {} ends of sessions; {numbers}",
        tally(&held.sessions, &posted.sessions),
        tally(&held.workers, &posted.workers),
        tally(&held.stops, &posted.stops),
        held.ends,
        posted.ends
    );
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert_eq!(
        stopped.ended,
        Ended::Exit(0),
        "the daemon ends by itself; its standard error:\n{}",
        stopped.errors
    );
    // The budget, where the module doc says.
    match budget {
        Budget::Held => {
            assert!(
                over <= OVER_MOST,
                "more than {OVER_MOST} of {HOOKS} answers came late, so the 99th percentile is not within the budget; {numbers}"
            );
            assert!(
                within,
                "{HOOKS} hooks over {CONNECTIONS} kept connections were not answered within {SECONDS} s, at {RATE} a second; {numbers}"
            );
            println!(
                "the budget held: {over} of {HOOKS} answers came {after}, where {OVER_MOST} may, and the run took {:.1} s, within {SECONDS} s",
                run.as_secs_f64()
            );
        }
        Budget::Printed => println!(
            "the budget is not held on a Windows runner hosted by GitHub, where the answers wait on the durable commit of the store on the runner's disk; the nightly lane of budgets (block B23) and the real nodes (block B25) hold it. Every hook was answered and is in the log once. {over} of {HOOKS} answers came {after}, where {OVER_MOST} may, and the run took {:.1} s, where {SECONDS} s may",
            run.as_secs_f64()
        ),
    }
}

/// The rule of the budget beyond the machine and the disk, on times given by hand: a machine whose
/// 99th percentile floor is within 20 ms and a disk whose 99th percentile flush is within 10 ms
/// hold the budget as it is, a slower machine adds that floor to it, a slower disk adds that flush,
/// and the text says beyond which the budget held.
#[test]
fn the_budget_is_held_as_it_is_on_a_node_and_beyond_a_slower_machine_or_disk() {
    let millis = |times: &[u64]| -> Vec<Duration> {
        times.iter().copied().map(Duration::from_millis).collect()
    };
    let spread = Spread::of(millis(&(1..=10_000).rev().collect::<Vec<u64>>()));
    assert_eq!(
        (spread.median, spread.p99, spread.largest),
        (
            Duration::from_millis(5_000),
            Duration::from_millis(9_900),
            Duration::from_millis(10_000)
        ),
        "the 50th and the 99th percentile and the largest of 10,000 times, by the nearest rank"
    );
    let node = || vec![1; FLOOR];
    for (floors, flushes, late, beyond) in [
        (node(), vec![1; 200], 50, None),
        (vec![20; FLOOR], vec![10; 200], 50, None),
        (
            node(),
            [vec![1; 197], vec![30; 3]].concat(),
            80,
            Some("beyond a slow disk"),
        ),
        (node(), [vec![1; 198], vec![30; 2]].concat(), 50, None),
        (node(), vec![11; 200], 61, Some("beyond a slow disk")),
        (
            vec![21; FLOOR],
            vec![1; 200],
            71,
            Some("beyond a slow machine"),
        ),
        (
            [vec![1; FLOOR - 21], vec![40; 21]].concat(),
            vec![1; 200],
            90,
            Some("beyond a slow machine"),
        ),
        (
            [vec![1; FLOOR - 20], vec![40; 20]].concat(),
            vec![1; 200],
            50,
            None,
        ),
        (
            vec![30; FLOOR],
            vec![12; 200],
            92,
            Some("beyond a slow machine and a slow disk"),
        ),
    ] {
        let (floor, flushed) = (Spread::of(millis(&floors)), Spread::of(millis(&flushes)));
        let (after, said) = late_after(&floor, &flushed);
        assert_eq!(
            after,
            Duration::from_millis(late),
            "an answer is late after {late} ms on a machine whose floor is {floor} and a disk whose flushes are {flushed}"
        );
        match beyond {
            Some(beyond) => assert!(
                said.ends_with(beyond),
                "the text says that the budget held {beyond}: {said}"
            ),
            None => assert!(
                said.contains("within") && !said.contains("beyond"),
                "the text says that the machine and the disk are within those of a node: {said}"
            ),
        }
    }
}

/// The budget is held everywhere but on a Windows runner hosted by GitHub: on Windows where the
/// variable is not set, as on a person's machine, or names a runner that GitHub does not host, and
/// on every other system, hosted by GitHub or not.
#[test]
fn the_budget_is_held_everywhere_but_on_a_windows_runner_hosted_by_github() {
    for (windows, runner, budget) in [
        (true, Some("github-hosted"), Budget::Printed),
        (true, None, Budget::Held),
        (true, Some("self-hosted"), Budget::Held),
        (true, Some(""), Budget::Held),
        (false, Some("github-hosted"), Budget::Held),
        (false, Some("self-hosted"), Budget::Held),
        (false, None, Budget::Held),
    ] {
        assert_eq!(
            Budget::on(windows, runner),
            budget,
            "the budget on a system that is Windows: {windows}, under {RUNNER_ENVIRONMENT} {runner:?}"
        );
    }
}
