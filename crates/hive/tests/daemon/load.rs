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
//! slow machine fails the test and a fast one waits for nothing. It reads no clock of its own. The
//! one wait of real time is the look at the spool after the run (below), bounded by that deadline.
//!
//! Every fourth session of a connection keeps the stop of its last worker in the spool of the
//! home, as the shim keeps a hook that it could not hand over, and each end of a session comes with
//! a stamp, as the shim gives it, later than those before it. The end hands the hooks of the spool
//! of its session to the store ahead of itself, where a pass of the drain did not take them first,
//! and is answered once they are kept (`listen.rs`, The serving): the handing runs under the load
//! of the run, and the answers of the ends hold the same budget as every other.
//!
//! The daemon holds an end within the budget of its shim, counted from its stamp as the shim counts
//! it, and answers it `503 busy` where that budget ran out before what must come before it was
//! kept, or where a hook ahead of it stays for a pass. The shim of block B12 has given up on such
//! an end by then, and keeps it in the spool, where a pass takes it after the hooks ahead of it.
//! So an end answered `503` is what the design means under load, and the test does with it what
//! the shim does: it keeps the end in the spool under its stamp, and counts it among the late
//! answers.
//!
//! # What holds on every machine
//!
//! Every hook is answered, one answer for each on its connection: `200`, or `503` at an end of a
//! session, which the test keeps in the spool as the shim does. Every hook is in the log once,
//! none missing and none twice: each start and each end of a session, and each start and each stop
//! of a worker, under the ids that the harness gave, those kept in the spool too, which are kept
//! before the end of their session: the stop that a session kept in the spool comes before the end
//! of that session in the log, whether the end handed it ahead of itself or a pass took both. The
//! test reads the log once the passes of the drain have emptied the spool, which it looks at again
//! after a short pause until it is empty, within [`WAIT`] on the kit's deadline, and reads it in its
//! order through the list of events, which gives nothing past the newest event that the views
//! reflect, so the views have taken every event of the run. The daemon then ends by itself. The
//! test holds all of it on every system and every runner.
//!
//! # With the export on
//!
//! A second test runs the same load with the export of telemetry on (`export.rs` of the daemon)
//! and its endpoint unreachable: `export.toml` in the home names a port of the loopback address
//! on which the test holds a socket that does not listen, so no post reaches anything, no other
//! test takes the port, and nothing of the test calls the network. Its answers hold the same
//! budget and its run the same time as those of the first test, in the same binary and by the same
//! rule, so the ingest goes on at its rate while every post of the export fails: the export reads
//! the log on a reader and a thread of its own, and nothing of the ingest waits for it.
//!
//! How a post fails there differs by system. Linux and Windows refuse a connection to a socket
//! that is bound and does not listen. macOS drops it unanswered, as it drops every segment to a
//! socket in that state, so the connection waits for the bound of a connection of the export,
//! [`CONNECT`], five seconds, and the post fails then. A collector that begins to listen while a
//! connection waits takes it at the next try of the system, and the post is taken. So the collector
//! of the test listens only once the daemon has said that the export is behind, which it says
//! within [`WAIT`] on every system: a collector that listened at the end of the load would take on
//! macOS the first post, still waiting on its connection, and the export would never have been
//! behind. The test reads what the daemon says from its standard error, which the kit writes to the
//! file [`ERRORS`] of its home, while it runs.
//!
//! Once the load and its checks are done and the export is behind, a collector of the test listens
//! on that socket, and every run of the load reaches it within twice the time for which the
//! endpoint was unreachable and [`CAUGHT_UP`] beside: the export catches up. The export waits after
//! each post that was not taken twice as long as the last time, from a second, so the post after
//! the last wait comes within about as long again as the endpoint was unreachable. The minute of
//! the nightly lane of budgets (block B23) may run this test longer too.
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
//! - The disk. The store answers a hook once the commit of its event is written, and syncs the
//!   journal behind the answer ("Durable when answered, and synced behind" in
//!   `hive-store/src/sqlite/mod.rs`, and the module doc of `daemon/hub.rs`), so an answer waits
//!   on the disk below the home where a write of the journal does, and where a group holds a job
//!   that asks for a sync. The test makes 200 appends to a file in the home, each synced as the
//!   journal of the store syncs a commit. Where its 99th percentile flush is within 10 ms, a
//!   node's, it adds nothing.
//!
//! An answer is late after 50 ms, to which the floor's 99th percentile is added where the machine
//! is slower than a node, and the flush's where the disk is: the test then says that it held the
//! budget beyond a slow machine, a slow disk or both, with the numbers. On failure, and on success
//! as lines of its output, the test says the 50th and 99th percentiles and the largest time of the
//! answers, of the floor and of the flushes, how many answers came late, and the time of the run.
//!
//! # Where the budget is not held
//!
//! On a runner hosted by GitHub, of any system, the test holds neither the budget of the answers
//! nor the time of the run, and says the same numbers. When that was measured, each answer waited
//! on the durable commit of the store on that runner's disk, which other workloads share. A commit
//! of the store's writer ran SQLite's automatic checkpoint now and then, which writes the journal
//! into the database file and syncs that file, and there it took up to hundreds of milliseconds,
//! longer as the file grew, while every hook in flight waited for it. Beside it a sync of the
//! journal stalled now and then for as long. The floor of the machine and the flush of one append
//! stayed within a node's, every hook was answered, and no event was lost: only the budget was
//! missed. It was seen first on Windows, and then on Linux, where three tries of one job each let
//! more than a hundred answers come late (the 99th percentile at 69.5 to 207.5 ms) beside a floor
//! of 1.2 to 1.6 ms. The budget is held there by the nightly lane of budgets (block B23), which
//! keeps the times of each night on the hosted runners and fails where they grow against the nights
//! before, and on the real nodes (block B25), which hold it as it is. Since then the answer of a
//! hook waits for no sync of the journal, and on three hosted runners of Linux the round trip of a
//! hook of the form `http` went from 92 to 266 ms at the 99th percentile to 1 to 42 ms
//! (`daemon/hub.rs`); the rule stands until this test is measured there again. The test knows such
//! a runner by the variable `RUNNER_ENVIRONMENT`, which GitHub sets to `github-hosted` on a runner
//! that it hosts. A person's machine, a node and every runner that a person hosts hold the budget.
//!
//! The test runs alone under nextest: an override of `.config/nextest.toml` (#280) gives it every
//! thread of the run, so that no other test runs beside it. Its budget is a time on the real
//! clock, which measures the daemon only where nothing else asks for the machine: beside the other
//! tests of the Cargo workspace, at the full parallelism of the runner, more than one answer in a
//! hundred came late, and alone it passed. `cargo test` knows no such override and runs the tests
//! of the daemon side by side in one process, so a failure of this test there, beside the other
//! tests of the daemon, is no failure of the daemon. Run it alone to judge it: under nextest, or
//! as `cargo test -p hive --test daemon load::`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive::daemon::sources::pause;
use hive::daemon::spool;
use hive::daemon::stamp::{SEED_BYTES, STAMP, Stamp};
use hive_api::export::otlp::http::CONNECT;
use hive_core::time::Timestamp;
use hive_testkit::runner::play::HOME_VAR;
use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::{Daemon, Server};
use socket2::{Domain, Protocol, Socket, Type};

use super::collector::Collector;
use super::live::every_event_in_order;

/// The wait of each step: the start and the stop of the daemon, each read of a socket, and the
/// wait until the daemon says that the export is behind, which holds the bound of a connection of
/// the export, [`CONNECT`], six times over.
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

/// Every how many sessions of a connection one keeps the stop of its last worker in the spool.
const SPOOLED_EVERY: usize = 4;

/// The first time of the stamps of the run, the first millisecond of the year 2100: later than the
/// clock of the daemon, so that the daemon counts the budget of each end from the moment that the
/// end came, as a shim counts it from the start of its process, and the whole budget is left then.
/// It still runs out where the end waits in the daemon past it, and the end is then answered `503`
/// (the module doc).
const STAMPED_FROM: i64 = 4_102_444_800_000;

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

/// What the wait for every run of the load to reach the collector, once it listens, may take beside
/// twice the time for which the endpoint was unreachable: the posts of the runs (the module doc).
const CAUGHT_UP: Duration = Duration::from_secs(30);

/// What the daemon says where a post of the export was not taken, and what the second test waits
/// for before its collector listens (the module doc).
const BEHIND: &str = "the export is behind";

/// The file of the home of the daemon of a play to which the kit writes its standard error.
const ERRORS: &str = "daemon.err";

/// The settings of the export of the second test, which name the port of the endpoint: a run is
/// sent once it has been still for a second, and the first send of a run that Hive opened around a
/// session waits a second at most for its lineage.
fn export_settings(port: u16) -> String {
    format!("endpoint = \"http://127.0.0.1:{port}\"\nsettle = 1\ninterval = 1\nlate = 1\n")
}

/// What the test does with the budget of the answers and with the time of the run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Budget {
    /// It holds both, and prints the numbers: a person's machine, a node and a runner that a person
    /// hosts.
    Held,
    /// It holds neither, and prints the same numbers: a runner hosted by GitHub, where the budget
    /// is held by the nightly lane and the real nodes (the module doc).
    Printed,
}

impl Budget {
    /// The budget under the value of [`RUNNER_ENVIRONMENT`], `runner`, where the variable is set.
    fn on(runner: Option<&str>) -> Self {
        if runner == Some(GITHUB_HOSTED) {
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

    /// Whether the `n`th hook of a connection is kept in the spool and not posted: the stop of the
    /// last worker of every [`SPOOLED_EVERY`]th session.
    fn spooled(n: usize) -> bool {
        let (session, at) = (n / SESSION_HOOKS, n % SESSION_HOOKS);
        session % SPOOLED_EVERY == SPOOLED_EVERY - 1 && at == SESSION_HOOKS - 2
    }

    /// The stamp of the `n`th hook of the connection `connection`, that of no other hook of the run,
    /// later than the stamp of every hook before it on the connection.
    fn stamp(connection: usize, n: usize) -> Stamp {
        let at = i64::try_from(connection * EACH + n).expect("a count of hooks");
        let mut seed = [0; SEED_BYTES];
        seed[..8].copy_from_slice(&(connection as u64).to_be_bytes());
        seed[8..].copy_from_slice(&(n as u64).to_be_bytes());
        Stamp {
            at: Timestamp::from_unix_millis(STAMPED_FROM + at).expect("a time"),
            seed,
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

    /// Posts one hook, with `stamp` where it is given, and gives the status of its answer, which it
    /// reads whole.
    fn post(&mut self, body: &str, stamp: Option<&Stamp>) -> u16 {
        let stamp = stamp.map_or_else(String::new, |stamp| {
            format!("{STAMP}: {}\r\n", stamp.text())
        });
        let request = format!(
            "{}{stamp}Content-Length: {}\r\n\r\n{body}",
            self.head,
            body.len()
        );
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

/// What one connection saw: the answers that were neither `200` nor the `503` of an end, the time
/// of each answer `200`, and the time of each end answered `503`, which it kept in the spool.
#[derive(Default)]
struct Posted {
    refused: Vec<(String, u16)>,
    took: Vec<Duration>,
    busy: Vec<Duration>,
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

/// What the hooks of the run posted, as [`Held`] counts what the log holds of them.
fn hooks_posted() -> Held {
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
    posted
}

/// What the log of the daemon holds of the hooks of the run, read through its API, with the place
/// in the log of the end of each session, by the harness's id of the session, and of the stop of
/// each worker, by its own, and the runs of the log, which the export sends.
struct Logged {
    held: Held,
    ended_at: BTreeMap<String, usize>,
    stopped_at: BTreeMap<String, usize>,
    runs: BTreeSet<String>,
}

/// Reads [`Logged`] from the daemon.
fn logged(daemon: &impl Server) -> Logged {
    let mut held = Held::default();
    // The runs of the log, which the export sends.
    let mut runs = BTreeSet::new();
    // The harness's id of each session by the id of the session in the envelope.
    let (mut ended_at, mut stopped_at, mut harness_ids) =
        (BTreeMap::new(), BTreeMap::new(), BTreeMap::new());
    for (at, item) in every_event_in_order(daemon).iter().enumerate() {
        let event = &item["event"];
        let worker = event["data"]["worker"]["harness_id"]
            .as_str()
            .map(str::to_owned);
        match (event["kind"].as_str(), worker) {
            (Some("run.started"), _) => {
                if let Some(run) = event["run"].as_str() {
                    runs.insert(run.to_owned());
                }
            }
            (Some("session.started"), _) => {
                let session = event["data"]["harness_id"].as_str().unwrap_or_default();
                count(&mut held.sessions, session.to_owned());
                if let Some(id) = event["session"].as_str() {
                    harness_ids.insert(id.to_owned(), session.to_owned());
                }
            }
            (Some("session.ended"), _) => {
                held.ends += 1;
                // The envelope names the session of an end, whose `harness_id` names its prompt.
                let session = event["session"].as_str().and_then(|id| harness_ids.get(id));
                ended_at.insert(session.cloned().unwrap_or_default(), at);
            }
            (Some("agent.started"), Some(worker)) => count(&mut held.workers, worker),
            (Some("agent.finished"), Some(worker)) => {
                stopped_at.insert(worker.clone(), at);
                count(&mut held.stops, worker);
            }
            _ => {}
        }
    }
    Logged {
        held,
        ended_at,
        stopped_at,
        runs,
    }
}

/// What one connection saw of the floor: the time of each answer, and the statuses that were not
/// `200`.
struct Floored {
    took: Vec<Duration>,
    refused: Vec<u16>,
}

/// What the load of one test saw before its daemon stops.
struct Loaded {
    /// What the test does with the budget of the answers and with the time of the run.
    budget: Budget,
    /// The numbers of the run, which the test says.
    numbers: String,
    /// How many answers came late, and why.
    lateness: String,
    /// The answers that came late.
    over: usize,
    /// The answers.
    answered: usize,
    /// Whether the run took no more than its seconds.
    within: bool,
    /// The time of the run.
    run: Duration,
    /// The runs of the log, by their ids.
    runs: BTreeSet<String>,
}

/// A thousand hooks a second, every hook answered and in the log once on every machine, and each
/// answered within the budget of the shim, held beyond the machine and the disk below the home,
/// but on a runner hosted by GitHub, which prints the numbers alone. It runs alone, as the
/// module doc says, since the budget is a time on the real clock.
#[test]
fn a_thousand_hooks_a_second_are_answered_within_the_budget_of_the_shim() {
    let mut daemon = Daemon::start(Path::new(env!("CARGO_BIN_EXE_hive")), WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    let loaded = load(&daemon);
    stopped_within_the_budget(&mut daemon, &loaded);
}

/// The same load with the export on and its endpoint unreachable holds the same budget, and every
/// run of the load reaches the collector once it listens (the module doc, With the export on).
#[test]
fn with_the_export_on_and_its_endpoint_unreachable_the_load_holds_the_same_budget_and_every_run_reaches_the_collector_later()
 {
    // A port of the loopback address that nothing listens on: the test holds a socket bound to it
    // that does not listen, so a connection to it fails, at once or at the bound of a connection
    // as the system has it (the module doc), and no other test takes the port, until the collector
    // listens on that same socket.
    let held = Socket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP))
        .and_then(|socket| {
            socket.bind(&SocketAddr::from(([127, 0, 0, 1], 0)).into())?;
            Ok(socket)
        })
        .unwrap_or_else(|why| panic!("a port of the loopback address: {why}"));
    let port = held
        .local_addr()
        .ok()
        .and_then(|address| address.as_socket())
        .unwrap_or_else(|| panic!("the address of the held port"))
        .port();
    let unreachable = Span::within(RUN_MOST);
    let mut daemon = Daemon::start_with(WAIT, |home| {
        fs::write(home.join("export.toml"), export_settings(port))
            .unwrap_or_else(|why| panic!("the settings of the export are written: {why}"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    let loaded = load(&daemon);
    // The collector listens only once the export is behind (the module doc).
    let behind = said_behind(&daemon).unwrap_or_else(|errors| {
        panic!(
            "the daemon says within {WAIT:?} that the export is behind, as it says on every system within {CONNECT:?} of a post that waits on its connection, while its endpoint does not listen: {errors}"
        )
    });
    let behind_after = unreachable.took();
    held.listen(128)
        .unwrap_or_else(|why| panic!("the collector listens on the port {port}: {why}"));
    let collector = Collector::on(TcpListener::from(held));
    let bound = unreachable.took() * 2 + CAUGHT_UP;
    let missing = collector.until_every_run(&loaded.runs, bound);
    assert!(
        missing.is_empty(),
        "every run of the load reaches the collector within {bound:?} of its start: {} of {} did not, {:?} among them; {}",
        missing.len(),
        loaded.runs.len(),
        missing.iter().take(3).collect::<Vec<_>>(),
        loaded.numbers
    );
    let caught_up = unreachable.took().saturating_sub(behind_after);
    drop(collector);
    println!(
        "the daemon had said that the export was behind by {:.1} s after its start, before the collector listened, in the line {behind:?}; every run then reached the collector within {:.1} s",
        behind_after.as_secs_f64(),
        caught_up.as_secs_f64()
    );
    let errors = stopped_within_the_budget(&mut daemon, &loaded);
    let on = format!("the export sends traces and metrics to http://127.0.0.1:{port}");
    assert!(
        errors.contains(&on) && errors.contains(&behind),
        "the daemon says that the export is on and was behind: {errors}"
    );
}

/// The line in which `daemon` says that its export is behind, once its standard error holds it
/// within [`WAIT`], or what its standard error held at that bound. A line counts once its end is
/// written, so a line that is still being written is read again at the next look.
fn said_behind(daemon: &Daemon) -> Result<String, String> {
    let deadline = Deadline::after(WAIT);
    loop {
        let errors = fs::read_to_string(daemon.home().join(ERRORS)).unwrap_or_default();
        if let Some(line) = errors
            .split_inclusive('\n')
            .find(|line| line.ends_with('\n') && line.contains(BEHIND))
        {
            return Ok(line.trim_end().to_owned());
        }
        if deadline.passed() {
            return Err(errors);
        }
        pause(Duration::from_millis(20));
    }
}

/// Runs the load on `daemon` and holds what holds on every machine, up to the stop of the daemon.
fn load(daemon: &Daemon) -> Loaded {
    // Read once, here. On a runner hosted by GitHub the answers waited on the durable commit of the
    // store on that runner's disk: SQLite's automatic checkpoint, which a commit of the store's
    // writer ran and which synced the database file, and syncs of the journal that stalled, each up
    // to hundreds of milliseconds there, while the floor of the machine and the flush of one append
    // stayed within a node's (the module doc, Where the budget is not held). So the test holds
    // neither the budget of the answers nor the time of the run there, and prints them: the nightly
    // lane of budgets (block B23) holds the budget on those runners against the times of the
    // nights before, and the real nodes (block B25) hold it as it is. Everything else holds there
    // as everywhere.
    let budget = Budget::on(std::env::var(RUNNER_ENVIRONMENT).ok().as_deref());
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
            let home = daemon.home().to_path_buf();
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
                    busy: Vec::new(),
                };
                for n in 0..EACH {
                    let hook = Hook::of(connection, n);
                    let input = hook.input();
                    let stamp = Hook::stamp(connection, n);
                    if Hook::spooled(n) {
                        // The shim could not hand the hook over, and keeps it in the spool.
                        let spooled = spool::keep(
                            &home,
                            "claude-code",
                            &stamp,
                            input.as_bytes(),
                            &spool::BOUND,
                        );
                        assert!(
                            matches!(spooled, Ok(spool::Kept::File(_))),
                            "the hook is kept in the spool: {spooled:?}"
                        );
                        continue;
                    }
                    let stamped = matches!(hook, Hook::End(_)).then_some(stamp);
                    let span = Span::start();
                    let status = kept.post(&input, stamped.as_ref());
                    let took = span.took();
                    if status == 503
                        && let Some(stamp) = &stamped
                    {
                        // The daemon gave up on the end within its budget, which is that of its
                        // shim: the shim keeps the end in the spool under its stamp, and a pass
                        // takes it after the hooks ahead of it. Its answer is late.
                        let spooled = spool::keep(
                            &home,
                            "claude-code",
                            stamp,
                            input.as_bytes(),
                            &spool::BOUND,
                        );
                        assert!(
                            matches!(spooled, Ok(spool::Kept::File(_))),
                            "the end answered 503 is kept in the spool: {spooled:?}"
                        );
                        posted.busy.push(took);
                        continue;
                    }
                    posted.took.push(took);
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
    let busy: Vec<Duration> = posted
        .iter()
        .flat_map(|posted| posted.busy.iter().copied())
        .collect();
    // An end answered `503` is late, whatever its time: its shim gave up on it.
    let slow = took.iter().filter(|took| **took > late).count();
    let over = slow + busy.len();
    let answered = took.len() + busy.len();
    let lateness = format!(
        "{over} of {answered} answers were late, where {OVER_MOST} may: {slow} came {after}, and {} ends of sessions were answered 503 and kept in the spool, as the shim keeps them",
        busy.len()
    );
    let numbers = format!(
        "the answers of {answered} hooks, beside those kept in the spool: {}; the floor of the machine, {asked} requests of GET {FLOOR_ROUTE}: {floor}; {FLUSHES} flushes of the disk below the home: {flushed}; {lateness}; the run took {:.1} s, where {SECONDS} s may",
        Spread::of([took, busy].concat()),
        run.as_secs_f64()
    );
    println!("{numbers}");
    // What holds on every machine: every hook answered 200, or 503 at an end, which the test kept
    // in the spool, every hook in the log once, which the list of events gives only once the views
    // reflect it, and the daemon's own end.
    let refused: Vec<&(String, u16)> = posted.iter().flat_map(|posted| &posted.refused).collect();
    assert!(
        refused.is_empty(),
        "every hook is answered 200, or 503 at an end of a session: {refused:?}; {numbers}"
    );
    // The ends answered 503 wait in the spool for a pass of the drain, as may the hooks that an end
    // handed and whose files it settles after its answer: the log holds every hook of the run once
    // the passes have taken them. The test asks the daemon through its API, and does not read the
    // spool while the daemon drains it: on Windows a listing that a pass renames a file beside may
    // name it under neither name (the module doc of the spool).
    let posted = hooks_posted();
    let taken = Deadline::after(WAIT);
    let Logged {
        held,
        ended_at,
        stopped_at,
        runs,
    } = loop {
        let logged = logged(daemon);
        if logged.held == posted || taken.passed() {
            break logged;
        }
        pause(Duration::from_millis(100));
    };
    assert!(
        held == posted,
        "every hook is in the log once within {WAIT:?}: starts of sessions {}; starts of workers {}; stops of workers {}; {} of {} ends of sessions; {numbers}",
        tally(&held.sessions, &posted.sessions),
        tally(&held.workers, &posted.workers),
        tally(&held.stops, &posted.stops),
        held.ends,
        posted.ends
    );
    // The stop that a session kept in the spool comes before the end of that session in the log:
    // the end handed it ahead of itself, where no pass took it first.
    let mut kept_stops = 0;
    let mut after_the_end = Vec::new();
    for connection in 0..CONNECTIONS {
        for n in (0..EACH).filter(|n| Hook::spooled(*n)) {
            if let Hook::Stop(session, worker) = Hook::of(connection, n) {
                kept_stops += 1;
                let (stopped, ended) = (stopped_at.get(&worker), ended_at.get(&session));
                if !matches!((stopped, ended), (Some(stopped), Some(ended)) if stopped < ended) {
                    after_the_end.push(session);
                }
            }
        }
    }
    assert!(
        after_the_end.is_empty(),
        "the stop kept in the spool comes before the end of its session in the log, but not in {} of {kept_stops} sessions: {after_the_end:?}; {numbers}",
        after_the_end.len()
    );
    Loaded {
        budget,
        numbers,
        lateness,
        over,
        answered,
        within,
        run,
        runs,
    }
}

/// Stops `daemon`, which ends by itself, and holds the budget of `loaded` where the module doc
/// says. It gives the standard error of the daemon.
fn stopped_within_the_budget(daemon: &mut Daemon, loaded: &Loaded) -> String {
    let Loaded {
        budget,
        numbers,
        lateness,
        over,
        answered,
        within,
        run,
        ..
    } = loaded;
    let (over, answered, within, run) = (*over, *answered, *within, *run);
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
                "more than {OVER_MOST} of {answered} answers came late, so the 99th percentile is not within the budget; {numbers}"
            );
            assert!(
                within,
                "{HOOKS} hooks over {CONNECTIONS} kept connections were not answered within {SECONDS} s, at {RATE} a second; {numbers}"
            );
            println!(
                "the budget held: {lateness}; and the run took {:.1} s, within {SECONDS} s",
                run.as_secs_f64()
            );
        }
        Budget::Printed => println!(
            "the budget is not held on a runner hosted by GitHub, whose disk other workloads share; the nightly lane of budgets (block B23) and the real nodes (block B25) hold it. Every hook was answered and is in the log once. {lateness}; and the run took {:.1} s, where {SECONDS} s may",
            run.as_secs_f64()
        ),
    }
    stopped.errors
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

/// The budget is held everywhere but on a runner hosted by GitHub: where the variable is not set,
/// as on a person's machine, or names a runner that GitHub does not host.
#[test]
fn the_budget_is_held_everywhere_but_on_a_runner_hosted_by_github() {
    for (runner, budget) in [
        (Some("github-hosted"), Budget::Printed),
        (None, Budget::Held),
        (Some("self-hosted"), Budget::Held),
        (Some(""), Budget::Held),
        (Some("GitHub-hosted"), Budget::Held),
    ] {
        assert_eq!(
            Budget::on(runner),
            budget,
            "the budget under {RUNNER_ENVIRONMENT} {runner:?}"
        );
    }
}
