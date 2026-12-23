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
//! What holds on every machine it asserts: every hook answered with 200 or kept in the spool, and
//! no more than one in [`KEPT_ONE_IN`] kept, every session of the week in the store, the memory and
//! the handles level by the rule of a leak (`hive_testkit::nightly::usage::level`), the record of
//! the hooks taken within its own bound, the file of the store within [`MOST_BYTES_AN_EVENT`] bytes
//! an event, and no answer of a query slower than [`MOST_QUERY`]. The measures of the play and the
//! rule of a leak come before any route is asked, so that a route that does not answer takes
//! nothing from them. What depends on the machine it
//! prints as lines of the budget [`BUDGET`], and the lane judges them against the trend of the
//! nights: the hooks a second, the resident memory and the handles of the last day, the bytes an
//! event, the journal of the store at the end of the week, and the percentiles of each query. The
//! hooks kept are bounded by [`KEPT_ONE_IN`] and not by the trend: a week keeps none, so the median
//! of their nights is 0, and the trend would fail a night that kept a single hook.
//!
//! The week ends [`LEAD_MS`], a day and an hour, before the daemon's present
//! (`hive_testkit::nightly::week`, The clock of the week): the test asks the daemon for the time of
//! its clock ([`present`]), since a real daemon closes a run and folds a group by its own clock, and
//! a week stamped past it would close and fold nothing. Every group of the week is then past the
//! hold of a fold when it is posted, the close of its run an hour after its end among it, so each
//! day of the week holds alike, and the rule of a leak compares like with like. After the play, and
//! before any route is asked, the test holds that the daemon closed the runs of the first sessions
//! of the week that ended, at the time that the rule of the run tree names, and that each close, the
//! latest end of its group, lies more than the hold of a fold before the daemon's present
//! (`docs/concepts/storage.md`, A group folds), so that what the fold keeps level is what the week
//! measures. The fold's hold itself is held by the tests of the fold, on the clock of the kit.
//!
//! The daemon keeps a take of each hook that it took, so that a hook that comes again is taken
//! once (`hive::daemon::taken`), and lets a take go a day of the hooks' own time after its stamp,
//! but not within two of its ticks after the end of the generation that holds it. A tick that
//! counts comes a minute of waits after the one before it at the soonest, and the work of the ticks
//! between them is not counted (`hub/fold.rs`, The tick): while the daemon folds, thirty ticks two
//! seconds apart make one that counts, so it comes some two minutes later on a fast machine and ten
//! on a slow one, and no count of minutes says how many ticks have passed. The test sees them: a
//! tick that counts begins a new file of the record once the hooks' own time moved a quarter of a
//! day since the last one began, and removes the files that it lets go. So before it plays each step
//! the test reads the names of the files, and keeps what they show ([`Seen`]). A file that is full
//! begins the next one without a tick, and the test tells the two by its size.
//!
//! At the end of each day the test reads the record from the home ([`takes`]), prints its takes and
//! the ticks seen, and holds that no take is left of a file that the ticks seen let go, and that
//! the daemon still ticks ([`takes_bounded`]). It judges the memory by the rule of a leak from the
//! day that fills it ([`filled`]): the second, or a later one that ends after the first tick seen,
//! since until that tick nothing folds, and a fast machine posts days of the week before it. The rule leaves out the growth of the table of the record from that day to each later
//! day ([`without_takes`]). That growth is never more than the table truly grew: the table of the
//! day that fills is sized from every hook that came by its end, which the table cannot have
//! outgrown, and the table of a later day from the takes that the files of the record surely held
//! at the end of a day up to it, which it cannot be smaller than, so only what the table surely
//! grew is left out of the rule.
//!
//! The fake harness has a case whose session ends in nothing, [`CRASH`]: a start, a turn and a
//! tool call, then nothing, and the process gone. No rule of the daemon ends such a session within
//! a week played in minutes: it ends one a day of its own clock after it last took an event of it.
//! Played on every day, the sessions of that case would stand and grow the memory day by day, and
//! the rule of a leak would count them. The week so plays every session of that case on its first
//! day (`hive_testkit::nightly::week`, A case on the first day), as many as a week played them on
//! every day, so that they stand from the first day and lie in each day from which the rule of a
//! leak may judge. The other cases are played on every day as before. At the end of the week the test
//! reads the sessions that stand, those with no end, from the list of the sessions ([`STANDING`]),
//! and holds that they are those of that case and no others ([`stands_as_crashed`]).
//!
//! The day of the week at scale 1 runs on every change, so that the soak cannot rot between two
//! nights: the same play, one day long, asserts the answers, the sessions and the queries. Beside
//! it, the play and the judgement of a week run against stand-ins for the daemon ([`Mode`]): one
//! whose routes give no answer, which is what a daemon that grows slow does to the soak, one that
//! answers, and one that answers every hook 503, which the rule of [`KEPT_ONE_IN`] fails.

use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use hive::daemon::listen::CLOSE_EVERY;
use hive::daemon::sources::pause;
use hive::daemon::spool;
use hive::daemon::stamp::{SEED_BYTES, STAMP, Stamp};
use hive::daemon::taken::{FILE_FULL, SETTLE_TICKS, TAKEN};
use hive_core::time::Timestamp;
use hive_store::contract::Position;
use hive_store::projections::tree::CLOSE_AFTER_MS;
use hive_testkit::fake::claude::case::Case;
use hive_testkit::nightly::budget::{Measure, Spread, Unit};
use hive_testkit::nightly::usage::{self, Usage};
use hive_testkit::nightly::week::{self, DAY, STEPS, Week};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::{Deadline, Ended};
use hive_testkit::runner::server::{Daemon, Server};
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

/// How long an answer may be out before the test looks at the store, and again after each such time.
/// A hook that is held longer is a late hook.
const LOOK: Duration = Duration::from_secs(5);

/// How long the test listens on for the answer of a hook that did not come within [`WAIT`], so that
/// the failure tells a daemon that is slow from one that hangs.
const LISTEN_ON: Duration = Duration::from_secs(300);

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
/// with its indexes, and a busy week of many short sessions writes smaller events. It bounds the
/// file of the store without its journal, which a checkpoint empties into the file: the journal of
/// each day is printed beside it as context.
const MOST_BYTES_AN_EVENT: u64 = 1_200;

/// A daemon that answers more than one hook in this many with 503, which the test keeps in the
/// spool, fails the week: a week on every hosted system kept none of 702,612 hooks, and a daemon
/// that answered every hook 503 would otherwise pass, its hooks all taken by the drain. The trend
/// does not judge the hooks kept (the module doc): this bound does, on every machine.
const KEPT_ONE_IN: usize = 10;

/// The slowest answer of a query that any machine gives, at the scale of the night. A slow query
/// that stays under it is caught by the trend.
const MOST_QUERY: Duration = Duration::from_secs(2);

/// The steps that lie at the most between the last step that every connection has surely posted
/// and the step that the test plays next: [`AHEAD`] that wait for a connection, the one that it
/// posts, and the one that the test plays.
const LAG: u32 = AHEAD as u32 + 2;

/// The least real time without a tick seen after which the daemon ticks no more, in ticks of a
/// minute: the bound is the posting of two days where that is longer ([`takes_bounded`]).
const QUIET_TICKS: u32 = 5;

/// The bytes of a line of the record of the takes where no file of the record reads now: the stamp
/// of 46 characters, a space, the position of a change of six digits, and the end of the line.
const LINE_BYTES: u64 = 96;

/// The most bytes that a line of the record of the takes can hold: a stamp whose time has as many
/// digits as an `i64` holds, a point and its seed, a space, the longest position, and the end of
/// the line. A file that does not read holds at least its bytes over these of takes.
const LONGEST_LINE: u64 = (19 + 1 + 2 * SEED_BYTES + 1 + Position::MAX_TEXT + 1) as u64;

/// The budget that the soak prints its measures under.
const BUDGET: &str = "soak.week";

/// The bound of the span of a whole week, which only bounds what a span can say.
const WEEK_MOST: Duration = Duration::from_secs(7 * 24 * 3600);

/// The name of the harness in the route of a hook and in the spool.
const HARNESS: &str = "claude-code";

/// The route whose answer tells the daemon's present: every page of the API names the time of the
/// daemon's clock at which it was made (`at`), and a page of one event is made apart from the
/// views, so it answers at once at any scale.
const PRESENT: &str = "/v1/events?limit=1";

/// The hold of a fold: a group folds once a day has passed by the daemon's clock since its end
/// (`docs/concepts/storage.md`, What stands).
const HOLD_MS: i64 = 24 * 60 * 60 * 1000;

/// How far before the daemon's present the week ends: the hold of a fold and the hour after which
/// a quiet run closes (`CLOSE_AFTER_MS`), so that the group of every session of the week, its close
/// among its ends, is past the hold when it is posted.
const LEAD_MS: i64 = HOLD_MS + 60 * 60 * 1000;

/// How many sessions of the first day of the week the test follows to the close of their runs.
const PROBES: usize = 3;

/// The most that the test waits for the runs of its probes to close: the daemon closes runs on a
/// tick of its own, once a minute of the real clock (`hive::daemon::listen::CLOSE_EVERY`), so
/// that a week played in less than a minute waits for the first tick. It bounds a failure alone:
/// at the scale of the night the runs of the first day closed days of the week before its end.
const CLOSE_WAIT: Duration = Duration::from_secs(300);

/// The case of the fake harness whose session ends in nothing: a start, a turn and a tool call,
/// then nothing, and the process gone. The week plays its sessions on its first day alone (the
/// module doc), and they are the sessions that stand at its end.
const CRASH: Case = Case::TreeEnded;

/// The list of the sessions that stand, in every state but ended, a page of the most items at a
/// time: the sessions with no end.
const STANDING: &str =
    "/v1/sessions?state=starting,running,idle,waiting,compacting,lost&limit=1000";

/// How many sessions of each side a failure of the sessions that stand names.
const NAMED: usize = 5;

/// What the soak plays into: the daemon, or the stand-in of a test of the soak itself.
trait Under: Server {
    /// The process whose resident memory and handles are measured.
    fn process(&self) -> u32;

    /// Waits until the hooks kept in the spool are taken: the daemon's passes of the drain take
    /// them.
    fn drain(&self) {
        drained(self.home());
    }

    /// What fails of the closes of the runs of `week` by the clock of what the week was played
    /// into ([`closed`]): nothing for a stand-in, which holds no clock and closes no run.
    fn closes(&self, _week: Week) -> Vec<String> {
        Vec::new()
    }
}

impl Under for Daemon {
    fn process(&self) -> u32 {
        self.pid()
    }

    fn closes(&self, week: Week) -> Vec<String> {
        closed(self, week)
    }
}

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

    /// Posts one hook under its stamp, and gives the status of its answer and how long the daemon
    /// held it. A late hook ([`LOOK`]) is said, with what the files of the store of `home` held
    /// meanwhile, which shows whether the writer went on. A hook with no answer within [`WAIT`]
    /// fails the week, once the answer came or [`LISTEN_ON`] more has passed.
    fn post(&mut self, body: &str, stamp: &Stamp, home: &Path) -> (u16, Duration) {
        let request = format!(
            "POST /hooks/{HARNESS} HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\n{STAMP}: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.address,
            self.token,
            stamp.text(),
            body.len()
        );
        let held = Span::within(WAIT + LISTEN_ON);
        let mut store = Vec::new();
        let answer = self.ask_within(&request, WAIT + LISTEN_ON, &mut || {
            store.push(format!(
                "{:.0} s: {}",
                held.took().as_secs_f64(),
                written(home)
            ));
        });
        let took = held.took();
        let said = format!(
            "after {:.1} s; the store meanwhile: {}",
            took.as_secs_f64(),
            store.join("; ")
        );
        match answer {
            Ok((status, _)) if took <= WAIT => {
                if !store.is_empty() {
                    println!("a late hook was answered with {status} {said}");
                }
                (status, took)
            }
            Ok((status, _)) => {
                panic!("a hook got no answer within {WAIT:?}: it was answered with {status} {said}")
            }
            Err(why) => panic!("a hook got no answer: {why}, {said}"),
        }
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
        self.ask_within(request, WAIT, &mut || {})
    }

    /// Reads the first line of an answer within `most`, and calls `waiting` each [`LOOK`] that it is
    /// out.
    fn first_line(&mut self, most: Duration, waiting: &mut dyn FnMut()) -> Result<String, String> {
        let waits = |each| {
            (self.stream.set_read_timeout(Some(each))).map_err(|why| format!("no timeout: {why}"))
        };
        waits(LOOK)?;
        let until = Deadline::after(most);
        let mut line = String::new();
        loop {
            match self.answers.read_line(&mut line) {
                Ok(0) => return Err("the daemon closed the connection".to_owned()),
                Ok(_) => break,
                Err(why)
                    if matches!(why.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
                        && !until.passed() =>
                {
                    waiting();
                }
                Err(why) => return Err(format!("no answer: {why}")),
            }
        }
        waits(WAIT)?;
        Ok(line)
    }

    /// [`Kept::ask`], with the first line of the answer within `most` ([`Kept::first_line`]).
    fn ask_within(
        &mut self,
        request: &str,
        most: Duration,
        waiting: &mut dyn FnMut(),
    ) -> Result<(u16, Vec<u8>), String> {
        (&*self.stream)
            .write_all(request.as_bytes())
            .map_err(|why| format!("the request is not written: {why}"))?;
        let mut line = self.first_line(most, waiting)?;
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

/// What the files of the store and of the record of the takes of `home` hold now, for a late hook:
/// the record grows with each hook that the writer commits, the journal with each commit until it
/// starts again, and the file as a checkpoint copies.
fn written(home: &Path) -> String {
    let (file, journal) = store_bytes(home);
    let record: u64 = (std::fs::read_dir(home.join(TAKEN))
        .into_iter()
        .flatten()
        .flatten())
    .filter_map(|entry| std::fs::metadata(entry.path()).ok())
    .map(|meta| meta.len())
    .sum();
    format!("file {file}, journal {journal}, takes {record} bytes")
}

/// The stamp of a hook of the week.
fn stamp_of(hook: &week::Hook) -> Stamp {
    Stamp {
        at: Timestamp::from_unix_millis(hook.at_ms).expect("a time of the week"),
        seed: hook.seed,
    }
}

/// The daemon's present, in unix milliseconds: the time of its clock at its answer to [`PRESENT`].
/// The test reads no clock of the system: the daemon reads its own, and names the time.
fn present(daemon: &impl Server) -> i64 {
    let mut kept = Kept::open(daemon.address(), &daemon.token());
    let (status, body) = kept
        .get(PRESENT)
        .unwrap_or_else(|why| panic!("GET {PRESENT}: {why}"));
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let page: Value = serde_json::from_slice(&body).expect("a page of events");
    page["at"]
        .as_str()
        .and_then(|at| at.parse::<Timestamp>().ok())
        .unwrap_or_else(|| panic!("a page names the time at which it was made: {page}"))
        .unix_millis()
}

/// The week at `scale` that ends [`LEAD_MS`], a day and an hour, before the daemon's present, so
/// that the daemon closes its runs and folds its groups at its ticks (`week.rs`, The clock of the
/// week), and every group of every day is past the hold of a fold when it is posted.
fn week_of(daemon: &impl Server, scale: u32) -> Week {
    let present = present(daemon);
    let week = played_week(scale).ending_at(present - LEAD_MS);
    println!(
        "the week at scale {scale} ends a day and an hour before the daemon's present, {}",
        Timestamp::from_unix_millis(present).expect("a present")
    );
    week
}

/// The week that the soak plays at `scale`: the sessions of [`CRASH`] of the whole week on its
/// first day, and every other case on every day (the module doc).
fn played_week(scale: u32) -> Week {
    Week::at(scale).gathering(CRASH)
}

/// A session of the week whose run the test follows to its close: one that names no session but
/// its own and ends.
struct Probe {
    /// The harness's id of the session.
    id: String,
    /// The step that played it.
    step: u32,
    /// The time of its `SessionEnd`, in unix milliseconds.
    ended_ms: i64,
}

impl Probe {
    /// The first sessions of the first day of `week` that name no session but their own and that
    /// fire a `SessionEnd`, at most [`PROBES`], in the order in which they were played.
    fn of(week: Week) -> Vec<Self> {
        let mut probes = Vec::new();
        for step in 0..DAY {
            let hooks = week.step(step);
            for session in 0..week.scale {
                let id = Week::session_of(step, session);
                let own: Vec<(Value, i64)> = hooks
                    .iter()
                    .filter(|hook| hook.session == session)
                    .map(|hook| {
                        let input: Value =
                            serde_json::from_str(&hook.input).expect("a hook is JSON");
                        (input, hook.at_ms)
                    })
                    .collect();
                let alone = own
                    .iter()
                    .all(|(input, _)| input["session_id"] == id.as_str());
                let ended = own
                    .iter()
                    .filter(|(input, _)| input["hook_event_name"] == "SessionEnd")
                    .map(|(_, at)| *at)
                    .max();
                if let (true, Some(ended_ms)) = (alone, ended) {
                    probes.push(Self { id, step, ended_ms });
                    if probes.len() == PROBES {
                        return probes;
                    }
                }
            }
        }
        probes
    }

    /// The name that the ingest gives the run that it opens around the session, where no run of
    /// its project holds it yet: `session-` and the first eight letters and digits of the harness's
    /// id, in lower case (`hive_store::ingest`). A session of another project may hold the same
    /// name, so the test finds the run of the probe among them by the time at which it started.
    fn run_name(&self) -> String {
        let short: String = self
            .id
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .take(8)
            .collect();
        format!("session-{short}")
    }
}

/// What the log of the daemon holds of the runs of the probes of `week` once it has closed them:
/// what fails of the close by its clock and of the end of each group before the hold of a fold.
///
/// The closes are read from the log (`GET /v1/events`), which the daemon pages apart from its
/// views, from its start and by run, and never by kind, which reads the whole log for a page. They
/// are not read from the list of runs, whose time the soak judges as a route of its own: a slow
/// list of runs fails the week once, as a slow route. The runs close on a tick of the daemon, so
/// the test asks again, over a new connection where an ask gives no answer, until each run has
/// closed or [`CLOSE_WAIT`] has passed.
fn closed(daemon: &impl Server, week: Week) -> Vec<String> {
    let probes = Probe::of(week);
    if probes.is_empty() {
        return vec!["the first day of the week holds a session that ends alone".to_owned()];
    }
    let waited = Deadline::after(CLOSE_WAIT);
    let mut kept = Kept::open(daemon.address(), &daemon.token());
    let mut ask = |target: &str| -> Option<Value> {
        match kept.get(target) {
            Ok((200, body)) => Some(serde_json::from_slice(&body).expect("a page of events")),
            Ok((status, body)) => {
                panic!("GET {target}: {status} {}", String::from_utf8_lossy(&body))
            }
            Err(why) => {
                println!("GET {target} gave no answer, asked again: {why}");
                kept = Kept::open(daemon.address(), &daemon.token());
                None
            }
        }
    };
    let mut present = None;
    // The run that the ingest opened around each probe: the one of its name that started in the
    // step of the probe, among the first events of the log. A narrowing by kind reads the whole log
    // for a page, so the test reads the log from its start, and stops once it has passed the steps
    // of the probes and those that the connections may post ahead of them.
    let past = probes
        .iter()
        .map(|probe| week.step_from_ms(probe.step + 1))
        .max()
        .unwrap_or_default()
        + i64::try_from(AHEAD + 1).expect("a few steps") * week::STEP_MS;
    let mut runs: Vec<Option<String>> = probes.iter().map(|_| None).collect();
    let mut target = "/v1/events?limit=1000".to_owned();
    while runs.iter().any(Option::is_none) && !waited.passed() {
        let Some(page) = ask(&target) else {
            pause(Duration::from_millis(500));
            continue;
        };
        let items = page["items"].as_array().expect("the items of a page");
        for item in items {
            let event = &item["event"];
            for (probe, run) in probes.iter().zip(runs.iter_mut()) {
                let from = week.step_from_ms(probe.step);
                if run.is_none()
                    && event["kind"] == "run.started"
                    && event["data"]["name"] == probe.run_name().as_str()
                    && millis(&event["at"])
                        .is_some_and(|at| (from..from + week::STEP_MS).contains(&at))
                {
                    *run = event["run"].as_str().map(str::to_owned);
                }
            }
        }
        let passed = items
            .last()
            .and_then(|item| millis(&item["event"]["at"]))
            .is_some_and(|at| at >= past);
        match page["next"].as_str() {
            Some(next) if !passed => target = format!("/v1/events?limit=1000&after={next}"),
            _ => break,
        }
    }
    // The end of each of those runs, once the daemon has written it.
    let mut ends: Vec<Option<Value>> = probes.iter().map(|_| None).collect();
    while !waited.passed() {
        for (run, end) in runs.iter().zip(ends.iter_mut()) {
            if let Some(run) = run
                && end.is_none()
                && let Some(page) = ask(&format!("/v1/events?run={run}&limit=1000"))
            {
                // The events of one run are read through the index of the store.
                present = millis(&page["at"]).or(present);
                *end = page["items"]
                    .as_array()
                    .and_then(|items| {
                        items
                            .iter()
                            .rev()
                            .find(|item| item["event"]["kind"] == "run.ended")
                    })
                    .map(|item| item["event"].clone());
            }
        }
        if runs
            .iter()
            .zip(&ends)
            .all(|(run, end)| run.is_none() || end.is_some())
        {
            break;
        }
        pause(Duration::from_millis(500));
    }
    let present = present.unwrap_or(i64::MIN);
    let close_after = i64::try_from(CLOSE_AFTER_MS).expect("an hour");
    let mut failures = Vec::new();
    for ((probe, run), end) in probes.iter().zip(&runs).zip(&ends) {
        let Some(run) = run else {
            failures.push(format!(
                "the log names the start of the run {} of the session {} within {CLOSE_WAIT:?}",
                probe.run_name(),
                probe.id
            ));
            continue;
        };
        let Some(end) = end else {
            failures.push(format!(
                "the daemon closes the run {run} of the session {} within {CLOSE_WAIT:?}, by its clock",
                probe.id
            ));
            continue;
        };
        // The rule of the run tree closes the run an hour after the last end of its sessions. The
        // close is then the latest end of its group, from which the hold of a fold runs
        // (`docs/concepts/storage.md`, A group).
        let at = millis(&end["at"]);
        let quiet = at.map(|at| at - close_after);
        let as_the_rule = end["data"]["outcome"] == "closed"
            && end["actor"].is_null()
            && quiet.is_some_and(|quiet| quiet >= probe.ended_ms)
            && at.is_some_and(|at| at <= present);
        if !as_the_rule {
            failures.push(format!(
                "the run {run} of the session {} is closed an hour after the last end of its sessions, before the daemon's present {present}: {end}",
                probe.id
            ));
        }
        if !at.is_some_and(|at| at < present - HOLD_MS) {
            failures.push(format!(
                "the group of the session {}, closed with its run, ended more than the hold of a fold before the daemon's present {present}: {end}",
                probe.id
            ));
        }
    }
    println!(
        "the runs of {} sessions of the first day closed by the daemon's clock, their groups past the hold of a fold: {}",
        probes.len(),
        failures.is_empty()
    );
    failures
}

/// The unix milliseconds of a time of an answer, or `None` where the answer names none.
fn millis(value: &Value) -> Option<i64> {
    value
        .as_str()
        .and_then(|at| at.parse::<Timestamp>().ok())
        .map(Timestamp::unix_millis)
}

/// What one connection did with the hooks of one step.
#[derive(Default)]
struct Posted {
    /// Hooks answered 503 and kept in the spool.
    kept: usize,
    /// Hooks answered anything else, with the status.
    refused: Vec<(String, u16)>,
    /// The longest that the daemon held a hook.
    longest: Duration,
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
    /// The longest that the daemon held a hook since the last day ended.
    longest: Duration,
    /// The usage of the daemon at the end of each day.
    days: Vec<Usage>,
    /// The bytes of the file of the store and of its journal at the end of each day.
    bytes: Vec<(u64, u64)>,
    /// What the record of the takes of the daemon held at the end of each day.
    takes: Vec<Takes>,
    /// What the files of the record of the takes showed the test before each step.
    seen: Seen,
    /// The hooks of each step, in order.
    steps: Vec<usize>,
    /// The hooks posted on each day, and the real time of their posting, without the time of the
    /// measures at the ends of the days.
    posted: Vec<(usize, Duration)>,
    /// The real time of the posting, without the time of the measures at the ends of the days.
    posting: Duration,
    /// The harness's id of each session that fired a `SessionStart`, as its input names it.
    started: BTreeSet<String>,
    /// The harness's id of each session that a hook of the play names.
    sessions: BTreeSet<String>,
    /// The harness's id of each session that a hook of [`CRASH`] names: the sessions that end in
    /// nothing.
    crashed: BTreeSet<String>,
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

/// A tick of the daemon that lets takes go, as the files of the record show it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Tick {
    /// The step that the test was about to play when it saw the tick.
    step: u32,
    /// The real time of posting until then.
    at: Duration,
}

/// What the files of the record of the takes showed the test, which looks before it plays each step.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
struct Seen {
    /// The step before which each file was there first, in the order of the files. The start of the
    /// daemon begins the first.
    begun: Vec<u32>,
    /// The ticks, in order. A tick that begins no file and removes none is not among them.
    ticks: Vec<Tick>,
    /// The names of the files seen, those that are gone since among them.
    names: BTreeSet<i64>,
    /// The names of the files that the last look found.
    stand: BTreeSet<i64>,
}

impl Seen {
    /// Looks at the files of the record of `home` before the step `step`, at the time of posting
    /// `at`. A new file is a tick, but the first and one after a file that was full, and so is a file
    /// that is gone. A file stands for two ticks at the least after its end, so its size is read. A
    /// tick removes files and then begins one, and a look between the two sees one tick twice. Two
    /// ticks that count are a minute of waits apart, so what shows within half of it is one tick.
    fn look(&mut self, home: &Path, step: u32, at: Duration) {
        let stand = generations(home);
        let mut ticked = !self.stand.is_subset(&stand);
        for name in &stand {
            if self.names.contains(name) {
                continue;
            }
            let full = self.names.last().is_some_and(|before| {
                let file = home.join(TAKEN).join(before.to_string());
                std::fs::metadata(file).is_ok_and(|meta| meta.len() >= FILE_FULL as u64)
            });
            ticked |= !self.names.is_empty() && !full;
            self.begun.push(step);
            self.names.insert(*name);
        }
        self.stand = stand;
        let again =
            (self.ticks.last()).is_some_and(|last| at.saturating_sub(last.at) < CLOSE_EVERY / 2);
        if ticked && !again {
            self.ticks.push(Tick { step, at });
        }
    }

    /// What the test had seen before the step `end`.
    fn before(&self, end: u32) -> Self {
        Self {
            begun: (self.begun.iter().copied())
                .take_while(|step| *step < end)
                .collect(),
            ticks: (self.ticks.iter().copied())
                .take_while(|tick| tick.step < end)
                .collect(),
            ..Self::default()
        }
    }

    /// Whether the ticks let go of the file `at`, counted from 0: one of them is the tick
    /// [`SETTLE_TICKS`] after the end of the file, or a later one, and every hook of a step a day
    /// after its end was posted before it. A hook is stamped within its step, so a hook of a step
    /// more than a day later is stamped a day after every hook of the file.
    fn let_go(&self, at: usize) -> bool {
        self.begun.get(at + 1).is_some_and(|end| {
            self.ticks
                .iter()
                .filter(|tick| tick.step > *end)
                .skip(usize::try_from(SETTLE_TICKS - 1).expect("a count of ticks"))
                .any(|tick| tick.step >= end + DAY + 1 + LAG)
        })
    }
}

/// The names of the files of the record of the takes of `home`, in order.
fn generations(home: &Path) -> BTreeSet<i64> {
    std::fs::read_dir(home.join(TAKEN))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| generation(&entry))
        .collect()
}

/// The name of the generation whose file `entry` is, or `None` for what is no file of one.
fn generation(entry: &std::fs::DirEntry) -> Option<i64> {
    let name = entry.file_name();
    let name = name.to_str()?;
    name.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| name.parse().ok())?
}

/// What the record of the hooks taken holds in a home at a moment.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
struct Takes {
    /// Its takes: the lines of the files that read, and a file that does not read at the bytes of
    /// a line of those that read.
    takes: u64,
    /// The takes that its files surely hold: the lines of the files that read, and a file that does
    /// not read at [`LONGEST_LINE`] bytes a take. The record writes a take once its batch is kept,
    /// and lets the takes of a generation go from its table with the file, so the table of the
    /// record holds at least these.
    least: u64,
    /// The bytes of its files.
    bytes: u64,
}

/// The record of the hooks taken of `home` (`hive::daemon::taken`): a file for each generation,
/// named by digits alone, of one take to a line. A file that does not read now, as the file of the
/// generation that stands, which the daemon holds open alone on Windows, counts its bytes at the
/// bytes of a line of the files that read, or at [`LINE_BYTES`] where none reads, and at
/// [`LONGEST_LINE`] for the takes that it surely holds. A home without the folder holds none.
fn takes(home: &Path) -> Takes {
    let Ok(entries) = std::fs::read_dir(home.join(TAKEN)) else {
        return Takes::default();
    };
    let (mut lines, mut read, mut unread) = (0u64, 0u64, 0u64);
    for entry in entries.flatten() {
        if generation(&entry).is_none() {
            continue;
        }
        match std::fs::read(entry.path()) {
            Ok(bytes) => {
                lines += bytes.iter().filter(|byte| **byte == b'\n').count() as u64;
                read += bytes.len() as u64;
            }
            Err(_) => unread += std::fs::metadata(entry.path()).map_or(0, |meta| meta.len()),
        }
    }
    let line = read.checked_div(lines).unwrap_or(LINE_BYTES);
    Takes {
        takes: lines + unread / line.max(1),
        least: lines + unread / LONGEST_LINE,
        bytes: read + unread,
    }
}

/// The buckets of the table of a `HashMap` of the std into which `takes` takes were put, by the
/// rule of hashbrown 0.17 (`capacity_to_buckets` and `bucket_mask_to_capacity` of its `raw`),
/// which the std of the toolchain of Hive (`rust-toolchain.toml`) builds on: 4, 8 or 16 for fewer
/// than 15, which hold 3, 7 and 14, and above them the power of two at or above eight for each
/// seven, which holds seven for each eight. A table that holds `takes` at once has at least these
/// buckets, since it holds no more than it may. A table into which no more than `takes` were ever
/// put has at most these: it grows only on a put that finds every bucket that it may fill full or
/// let go, which takes one more put than it may hold, and then to the buckets of that one more.
fn buckets(takes: u64) -> u64 {
    match takes {
        0 => 0,
        1..=3 => 4,
        4..=7 => 8,
        8..=14 => 16,
        _ => (takes.saturating_mul(8) / 7).next_power_of_two(),
    }
}

/// The bytes of resident memory that the table of the record of the takes of the daemon holds,
/// with the [`buckets`] of `takes`: each bucket holds a stamp, what the record keeps of it (the
/// generation, and the position of its take), and a byte of control. The sum of these sizes is no
/// more than the size of a bucket, which pads them. It mirrors the record of
/// `hive::daemon::taken`, and stands for it in the rule of a leak alone ([`without_takes`]).
fn record_memory(takes: u64) -> u64 {
    let bucket = (size_of::<Stamp>() + size_of::<i64>() + size_of::<Option<Position>>() + 1) as u64;
    buckets(takes).saturating_mul(bucket)
}

/// The day, counted from 0, from which the rule of a leak judges a week of `days` days: the second,
/// or the first later one that ends after the first of `ticks`, and the last but two at the latest.
/// The daemon folds nothing before that tick, and the tick shows once its work is done, so until
/// then the memory grows with the posting, however level the daemon is. A machine posts a day in
/// seconds or in minutes, so no fixed day lies after that tick. A daemon that never ticks is judged
/// over the last two days, and holds its record to no tick either ([`takes_bounded`]).
fn filled(days: usize, ticks: &[Tick]) -> usize {
    let latest = days.saturating_sub(3).max(1);
    (1..latest)
        .find(|day| {
            ticks
                .first()
                .is_some_and(|tick| tick.step < (*day as u32 + 1) * DAY)
        })
        .unwrap_or(latest)
}

/// The usage of each day, which the rule of a leak judges, without the growth of the table of the
/// record of the takes from the day `from`, counted from 0, to that day ([`record_memory`]): the
/// record is held to its own bound ([`takes_bounded`]). The growth left out is never more than the
/// table truly grew. The table of the day `from` is sized from every hook that came by its end, the
/// hooks posted up to it in `posted` and the `kept` of the week, which the drain takes again, since
/// a take puts one hook into the table, so the table of that day held no more. The table of a later
/// day is sized from the most takes that the files of the record surely held at the end of a day up
/// to it ([`Takes::least`]), and a table never gives back its room, so the table of that day held
/// no less. The days up to `from` lose nothing.
fn without_takes(
    days: &[Usage],
    takes: &[Takes],
    posted: &[(usize, Duration)],
    kept: usize,
    from: usize,
) -> Vec<Usage> {
    let came: usize = posted.iter().take(from + 1).map(|(hooks, _)| hooks).sum();
    let filled = record_memory(came.saturating_add(kept) as u64);
    let mut most = 0;
    days.iter()
        .zip(takes.iter().map(Some).chain(std::iter::repeat(None)))
        .map(|(usage, held)| {
            most = most.max(held.map_or(0, |held| held.least));
            let grew = record_memory(most).saturating_sub(filled);
            Usage {
                resident: usage.resident.saturating_sub(grew),
                handles: usage.handles,
            }
        })
        .collect()
}

/// What fails of the record of the takes against its own bound, by what the test saw of its files
/// (`seen`), the hooks of each step in `steps`, the hooks and the real time of the posting of each day
/// in `posted`, and the hooks `kept` in the spool, whose takes may pass on to a later file.
///
/// - **No take of a file let go.** The daemon lets a file go at the first tick that counts which
///   is [`SETTLE_TICKS`] ticks after its end and finds a hook stamped a day after its newest. So at
///   the end of a day the record surely holds no more takes ([`Takes::least`]) than the hooks
///   posted since the oldest file began that no tick seen let go. The bound counts ticks and not
///   minutes, so it is as strict where a tick takes ten minutes as where it takes one. A tick that
///   is not seen only lets the record hold more.
/// - **The daemon still ticks.** A daemon that ticks no more lets nothing go, and shows no tick to
///   hold its record to. So at the end of a day the last tick seen, or the start, lies no further
///   back than the posting of two days, or [`QUIET_TICKS`] minutes where they are longer.
fn takes_bounded(
    takes: &[Takes],
    seen: &Seen,
    steps: &[usize],
    posted: &[(usize, Duration)],
    kept: usize,
) -> Option<String> {
    for (day, held) in takes.iter().enumerate() {
        let end = steps.len().min((day + 1) * DAY as usize);
        let seen = seen.before(end as u32);
        let oldest = (0..seen.begun.len())
            .find(|at| !seen.let_go(*at))
            .map_or(0, |at| (seen.begun[at] + 1).saturating_sub(LAG) as usize);
        let bound = (steps[oldest..end].iter().sum::<usize>() + kept) as u64;
        if held.least > bound {
            return Some(format!(
                "the record of the hooks taken holds at least {} takes at the end of day {}, where the hooks posted since the start of its oldest file that no tick seen let go, {bound}, may; the steps before which its files began: {:?}; the ticks seen: {:?}",
                held.least,
                day + 1,
                seen.begun,
                seen.ticks
            ));
        }
        let time =
            |days: &[(usize, Duration)]| days.iter().map(|(_, took)| *took).sum::<Duration>();
        let until = &posted[..posted.len().min(day + 1)];
        let last = seen.ticks.last().map_or(Duration::ZERO, |tick| tick.at);
        let quiet = time(until).saturating_sub(last);
        let most = time(&until[until.len().saturating_sub(2)..]).max(CLOSE_EVERY * QUIET_TICKS);
        if quiet > most {
            return Some(format!(
                "no tick of the daemon that lets takes go was seen in the last {} s of the posting at the end of day {}, where {} s may pass; the ticks seen: {:?}",
                quiet.as_secs(),
                day + 1,
                most.as_secs(),
                seen.ticks
            ));
        }
    }
    None
}

/// The hooks a second of a posting.
fn rate(hooks: usize, took: Duration) -> f64 {
    hooks as f64 / took.as_secs_f64().max(f64::EPSILON)
}

/// Plays the steps `0..steps` of `week` into the daemon, and measures at the end of each day,
/// with `print` for each measure of a day as the day ends.
fn play(daemon: &impl Under, week: Week, steps: u32, print: &mut dyn FnMut(&Measure)) -> Played {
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
                        let (_sent, waited) = waits::gate();
                        if waited {
                            // The daemon closes a connection that says nothing for a while.
                            kept = Kept::open(address, &token);
                        }
                        if waits::spools() {
                            let spooled = spool::keep(&home, HARNESS, &stamp, hook.input.as_bytes(), &spool::BOUND);
                            assert!(matches!(spooled, Ok(spool::Kept::File(_))), "{spooled:?}");
                            posted.kept += 1;
                            continue;
                        }
                        let (status, took) = kept.post(&hook.input, &stamp, &home);
                        waits::note(took);
                        posted.longest = posted.longest.max(took);
                        match status {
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
        longest: Duration::ZERO,
        days: Vec::new(),
        bytes: Vec::new(),
        takes: Vec::new(),
        seen: Seen::default(),
        steps: Vec::new(),
        posted: Vec::new(),
        posting: Duration::ZERO,
        started: BTreeSet::new(),
        sessions: BTreeSet::new(),
        crashed: BTreeSet::new(),
    };
    let (mut sent, mut heard) = (0, 0);
    let mut measuring = Duration::ZERO;
    let whole = Span::within(WEEK_MOST);
    let (mut today, mut posted_today) = (Span::within(WEEK_MOST), 0usize);
    waits::say(&home);
    for step in 0..steps {
        waits::step(step);
        let earlier: Duration = played.posted.iter().map(|(_, took)| *took).sum();
        played.seen.look(&home, step, earlier + today.took());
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
            if hook.case == CRASH {
                played.crashed.insert(session.clone());
            }
            played.sessions.insert(session);
            each[hook.session as usize % CONNECTIONS].push(hook);
        }
        played.steps.push(each.iter().map(Vec::len).sum());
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
            let took = today.took();
            played.posted.push((posted_today, took));
            let measure = Span::within(WAIT * 10);
            let usage = usage::of(daemon.process())
                .unwrap_or_else(|why| panic!("the usage of the daemon: {why}"));
            let bytes = store_bytes(&home);
            let held = takes(&home);
            played.days.push(usage);
            played.bytes.push(bytes);
            played.takes.push(held);
            measuring += measure.took();
            // The measures of a day are printed as it ends, so that a week that the runner stops
            // still tells how far it came and how its rate went as the daemon grew.
            let day = played.days.len();
            for measure in day_measures(day, rate(posted_today, took), usage, bytes, held) {
                print(&measure);
            }
            let longest = std::mem::take(&mut played.longest).as_secs_f64() * 1000.0;
            print(&Measure::new(BUDGET, &format!("held.day{day}"), Unit::Ms, longest).context());
            let ticks = played.seen.ticks.len();
            print(
                &Measure::new(
                    BUDGET,
                    &format!("ticks.day{day}"),
                    Unit::Count,
                    ticks as f64,
                )
                .context(),
            );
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
/// the usage of the daemon, the bytes of its store and the takes of its record at its end.
fn day_measures(
    day: usize,
    rate: f64,
    usage: Usage,
    bytes: (u64, u64),
    held: Takes,
) -> [Measure; 6] {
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
        Measure::new(
            BUDGET,
            &format!("takes.day{day}"),
            Unit::Count,
            held.takes as f64,
        ),
    ]
    .map(Measure::context)
}

/// Adds what a connection did in a step to what the play saw.
fn tally(played: &mut Played, posted: Posted) {
    played.kept += posted.kept;
    played.longest = played.longest.max(posted.longest);
    played.refused_count += posted.refused.len();
    let room = 5usize.saturating_sub(played.refused.len());
    played.refused.extend(posted.refused.into_iter().take(room));
}

/// Waits until the passes of the drain have emptied the spool of `home`.
fn drained(home: &Path) {
    let emptied = Deadline::after(WAIT);
    let left = loop {
        let left = spool::waiting(home).map(|hooks| hooks.len());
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
fn held(daemon: &impl Server) -> Held {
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

/// The harness's id of each session that stands in the daemon, one with no end ([`STANDING`]),
/// read page after page over one kept connection, or what went wrong where a page gives no answer
/// or the pages do not end. The play named `sessions` sessions, and a page holds at least one
/// session where more follow, so a list of them ends within one page more than that: a `next` that
/// comes again, or a page past that bound, is an error, and the reading ends.
fn standing(daemon: &impl Server, sessions: usize) -> Result<BTreeSet<String>, String> {
    let mut kept = Kept::open(daemon.address(), &daemon.token());
    let mut stood = BTreeSet::new();
    let mut nexts = BTreeSet::new();
    let most = sessions + 1;
    let mut target = STANDING.to_owned();
    for _ in 0..most {
        let (status, body) = kept
            .get(&target)
            .map_err(|why| format!("GET {target}: {why}"))?;
        if status != 200 {
            return Err(format!(
                "GET {target}: {status} {}",
                String::from_utf8_lossy(&body)
            ));
        }
        let page: Value = serde_json::from_slice(&body)
            .map_err(|why| format!("GET {target}: a page of sessions: {why}"))?;
        for item in page["items"].as_array().into_iter().flatten() {
            let session = &item["session"];
            if session["end"].is_null() {
                let id = session["harness_id"].as_str().unwrap_or_default();
                stood.insert(id.to_owned());
            }
        }
        let Some(next) = page["next"].as_str() else {
            return Ok(stood);
        };
        if !nexts.insert(next.to_owned()) {
            return Err(format!(
                "GET {target}: the page names the next {next:?} again, which an earlier page named"
            ));
        }
        target = format!("{STANDING}&next={next}");
    }
    Err(format!(
        "GET {STANDING}: the pages do not end within {most}, more than the {sessions} sessions of the play fill"
    ))
}

/// What fails of the sessions that stand at the end of a play, `stood`, against the sessions of
/// [`CRASH`] that it played, `crashed`: they are those, and no session of another case stands.
fn stands_as_crashed(crashed: &BTreeSet<String>, stood: &BTreeSet<String>) -> Option<String> {
    let others: Vec<&String> = stood.difference(crashed).collect();
    let ended: Vec<&String> = crashed.difference(stood).collect();
    (!others.is_empty() || !ended.is_empty()).then(|| {
        format!(
            "the sessions that stand at the end are the {} of the case {} and no others: {} of another case stand, the first: {:?}; {} of the case do not, the first: {:?}",
            crashed.len(),
            CRASH.name(),
            others.len(),
            &others[..others.len().min(NAMED)],
            ended.len(),
            &ended[..ended.len().min(NAMED)]
        )
    })
}

/// What fails of the sessions that stand in the daemon at the end of `played`
/// ([`stands_as_crashed`]), or that the list of them gives no answer.
fn stands(daemon: &impl Server, played: &Played) -> Option<String> {
    let stood = match standing(daemon, played.sessions.len()) {
        Ok(stood) => stood,
        Err(why) => return Some(format!("the sessions that stand are read: {why}")),
    };
    println!(
        "{} sessions stand at the end, of which {} of the case {}",
        stood.len(),
        stood.intersection(&played.crashed).count(),
        CRASH.name()
    );
    stands_as_crashed(&played.crashed, &stood)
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
fn asked(daemon: &impl Server, asks: usize) -> Vec<Asked> {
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
fn checked(daemon: &impl Under, played: &Played) -> Held {
    assert!(
        played.refused_count == 0,
        "every hook is answered 200, or 503 and kept in the spool: {} of {} were not, the first: {:?}",
        played.refused_count,
        played.hooks,
        played.refused
    );
    daemon.drain();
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

/// What the answers of a play say: more than one hook in [`KEPT_ONE_IN`] answered 503 and kept in
/// the spool fails the week.
fn answered(hooks: usize, kept: usize) -> Option<String> {
    (kept.saturating_mul(KEPT_ONE_IN) > hooks).then(|| {
        format!("the daemon answers no more than one hook in {KEPT_ONE_IN} with 503: it answered {kept} of {hooks} so")
    })
}

/// What fails of a play by the rule of a leak, from the day that fills the memory of the daemon
/// ([`filled`]). A play of fewer than three days has no two days to compare, and leaks nothing.
fn leaked(played: &Played, scale: u32) -> Option<String> {
    if played.days.len() < 3 {
        return None;
    }
    let from = filled(played.days.len(), &played.seen.ticks);
    let without = without_takes(
        &played.days,
        &played.takes,
        &played.posted,
        played.kept,
        from,
    );
    let grew = usage::level(&without, from, HANDLE_SLACK).err()?;
    let leak = format!(
        "the daemon leaks over a week at scale {scale}, without the growth of the table of its record of the takes: {grew}; each day: {:?}; the takes of each day: {:?}",
        played.days, played.takes
    );
    println!("{leak}");
    Some(leak)
}

/// Plays the steps `0..steps` of `week` into the daemon, asks each route `asks` times, and gives
/// what fails of what holds on every machine, each found in turn, with `print` for each measure.
/// The measures of the play, the rule of a leak, the closes of the runs and the sessions that stand
/// come before any route is asked, so that a route that does not answer takes none of them: at the scale of the night the
/// list of runs held the daemon for minutes after the ask that it did not answer.
fn judged(
    daemon: &impl Under,
    week: Week,
    steps: u32,
    asks: usize,
    print: &mut dyn FnMut(&Measure),
) -> Vec<String> {
    let played = play(daemon, week, steps, print);
    let last = played.days.last().copied().expect("a week has days");
    let (_, journal) = played.bytes.last().copied().expect("a week has days");
    let last_takes = played.takes.last().copied().unwrap_or_default();
    // The journal at the end of the week is judged, so that a store that stops emptying it into
    // its file is a regression; the hooks kept are bounded by `answered` alone (the module doc).
    let measures = [
        Measure::new(
            BUDGET,
            "hooks.per_second",
            Unit::PerSecond,
            rate(played.hooks, played.posting),
        )
        .higher(),
        Measure::new(BUDGET, "resident.last", Unit::Bytes, last.resident as f64),
        Measure::new(BUDGET, "handles.last", Unit::Count, last.handles as f64),
        Measure::new(BUDGET, "journal.last", Unit::Bytes, journal as f64),
        Measure::new(BUDGET, "hooks", Unit::Count, played.hooks as f64).context(),
        Measure::new(BUDGET, "kept", Unit::Count, played.kept as f64).context(),
        Measure::new(BUDGET, "takes.last", Unit::Count, last_takes.takes as f64).context(),
    ];
    for measure in &measures {
        print(measure);
    }
    let mut failures = Vec::new();
    failures.extend(answered(played.hooks, played.kept));
    // The record of the takes is held to its own bound, and left out of the rule of a leak.
    println!(
        "the files of the record of the takes began before the steps {:?}, and the ticks seen are {:?}",
        played.seen.begun, played.seen.ticks
    );
    failures.extend(takes_bounded(
        &played.takes,
        &played.seen,
        &played.steps,
        &played.posted,
        played.kept,
    ));
    failures.extend(leaked(&played, week.scale));
    let held = checked(daemon, &played);
    let (bytes, _) = played.bytes.last().copied().unwrap_or_default();
    let per_event = bytes / held.events.max(1);
    print(&Measure::new(
        BUDGET,
        "bytes_per_event",
        Unit::Bytes,
        per_event as f64,
    ));
    print(&Measure::new(BUDGET, "events", Unit::Count, held.events as f64).context());
    if per_event > MOST_BYTES_AN_EVENT {
        failures.push(format!(
            "the file of the store holds {per_event} bytes an event, where {MOST_BYTES_AN_EVENT} may: {bytes} bytes for {} events",
            held.events
        ));
    }
    failures.extend(daemon.closes(week));
    // The sessions that stand are read once the closes have come, before the routes are asked.
    failures.extend(stands(daemon, &played));
    let queries = asked(daemon, asks);
    for query in &queries {
        for measure in query.spread.measures(BUDGET, query.name) {
            print(&measure);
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
    failures
}

#[test]
#[ignore = "every night: a busy simulated week through a real daemon, at the scale of HIVE_SOAK_SCALE"]
fn a_busy_week_through_a_real_daemon_stays_level() {
    let daemon = Daemon::start(Path::new(HIVE), START)
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    let week = week_of(&daemon, week::scale());
    let mut failures = judged(&daemon, week, STEPS, ASKS, &mut Measure::print);
    failures.extend(stopped(daemon));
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
    let week = week_of(&daemon, 1);
    let played = play(&daemon, week, DAY, &mut Measure::print);
    assert_eq!(played.days.len(), 1, "a day is measured once");
    let held = played.takes.first().copied().unwrap_or_default();
    assert!(
        held.takes > 0 && held.takes <= played.hooks as u64 && held.bytes > 0,
        "the record of the takes is read from the home: {held:?} for {} hooks",
        played.hooks
    );
    assert_eq!(
        played.seen.begun.first(),
        Some(&0),
        "the first file of the record is that of the start of the daemon"
    );
    assert_eq!(
        takes_bounded(
            &played.takes,
            &played.seen,
            &played.steps,
            &played.posted,
            played.kept
        ),
        None
    );
    // The week ends a day and an hour before the daemon's present: the close of its last run,
    // an hour after the end of its sessions, lies a hold of a fold before that present.
    assert!(
        week.ends_ms() + i64::try_from(CLOSE_AFTER_MS).expect("an hour")
            <= present(&daemon) - HOLD_MS,
        "the week ends a day and an hour before the daemon's present, so every close of it is past the hold of a fold"
    );
    assert_eq!(answered(played.hooks, played.kept), None);
    let held = checked(&daemon, &played);
    assert!(
        held.events >= played.hooks as u64 / 2,
        "the hooks of a day make events: {} events of {} hooks",
        held.events,
        played.hooks
    );
    // The day plays every session of the crash case of the week, and they alone stand.
    let every: usize = (0..STEPS)
        .map(|step| {
            Week::at(1)
                .sessions(step)
                .iter()
                .filter(|(_, case)| *case == CRASH)
                .count()
        })
        .sum();
    assert_eq!(played.crashed.len(), every, "the crash case of the week");
    assert_eq!(stands(&daemon, &played), None);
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

/// What a stand-in for the daemon does with what it is asked.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// It answers every hook 200 and every route.
    Answering,
    /// It answers every hook 200, and closes the connection of a route other than the events and
    /// the sessions that stand unanswered, as a daemon that grew slow is given up on.
    Slow,
    /// It answers every hook 503, as a daemon that is always busy, and its drain takes the hooks
    /// that the play kept in the spool.
    Busy,
}

/// A stand-in for the daemon, for the tests of the soak itself: it keeps the session of each
/// `SessionStart` and of each `SessionEnd` that it takes, serves the sessions that started as the
/// events of its store and those that did not end as the sessions that stand ([`STANDING`]), and
/// counts the asks of the other routes, which it answers with an empty list, each as its [`Mode`]
/// says.
struct StandIn {
    address: SocketAddr,
    home: Home,
    mode: Mode,
    asked: Arc<AtomicUsize>,
    taken: Arc<Mutex<Taken>>,
}

/// What a stand-in took of the sessions.
#[derive(Default)]
struct Taken {
    /// The session of each `SessionStart`, in the order taken.
    started: Vec<String>,
    /// The session of each `SessionEnd`.
    ended: BTreeSet<String>,
    /// A session whose `SessionEnd` the stand-in does not take, so that it stands, as a daemon
    /// that leaves a session of another case standing.
    left: Option<String>,
    /// How the stand-in gives the `next` of its pages of the sessions that stand.
    paging: Paging,
    /// How many pages of the sessions that stand it served.
    pages: usize,
}

/// How many sessions a page of the sessions that stand of a stand-in holds at most: fewer than the
/// limit that [`STANDING`] asks for, as a daemon may give, so that the end check of every test
/// against a stand-in reads them over several pages.
const STAND_IN_PAGE: usize = 4;

/// How a stand-in gives the `next` of its pages of the sessions that stand.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Paging {
    /// The place after the last session of a page, where more follow, as the daemon gives it.
    #[default]
    Placed,
    /// The `next` of the first page on every page, so that the list never moves on.
    Repeated,
    /// A `next` of its own on every page, past the last session too, so that the list never ends.
    Endless,
}

/// The token of the stand-in.
const STAND_IN_TOKEN: &str = "stand-in";

impl StandIn {
    fn start(mode: Mode) -> Self {
        Self::leaving(mode, None)
    }

    /// A stand-in that takes no `SessionEnd` of the session `left`, which so stands.
    fn leaving(mode: Mode, left: Option<String>) -> Self {
        let home = Home::new("soak").expect("a home");
        // A store of a few bytes, which the play measures.
        std::fs::write(home.folder().join(hive_store::sqlite::FILE), [0u8; 64]).expect("a store");
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let address = listener.local_addr().expect("an address");
        let asked = Arc::new(AtomicUsize::new(0));
        let taken = Arc::new(Mutex::new(Taken {
            left,
            ..Taken::default()
        }));
        let (counted, serving) = (Arc::clone(&asked), Arc::clone(&taken));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let (asked, taken) = (Arc::clone(&counted), Arc::clone(&serving));
                thread::spawn(move || serve(stream, mode, &asked, &taken));
            }
        });
        Self {
            address,
            home,
            mode,
            asked,
            taken,
        }
    }

    /// How many times a route other than the events was asked.
    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Server for StandIn {
    fn address(&self) -> SocketAddr {
        self.address
    }

    fn token(&self) -> String {
        STAND_IN_TOKEN.to_owned()
    }

    fn home(&self) -> &Path {
        self.home.folder()
    }
}

impl Under for StandIn {
    fn process(&self) -> u32 {
        std::process::id()
    }

    /// A busy stand-in takes the hooks of the spool itself, in one drain, as the daemon's passes
    /// would once it is free; the others take none, and the spool is empty.
    fn drain(&self) {
        if self.mode == Mode::Busy {
            let taken = spool::drain(self.home(), |_, body| {
                took(body, &self.taken);
                Ok(())
            });
            assert!(
                matches!(&taken, Ok(drained) if drained.unread == 0 && drained.left.is_empty()),
                "the stand-in takes every hook of the spool: {taken:?}"
            );
        }
        drained(self.home());
    }
}

/// Keeps the session of the hook `body` where it is a `SessionStart` or a `SessionEnd`, but the
/// end of the session that the stand-in leaves standing.
fn took(body: &[u8], taken: &Mutex<Taken>) {
    let input: Value = serde_json::from_slice(body).expect("a hook is JSON");
    let id = input["session_id"].as_str().unwrap_or_default().to_owned();
    let mut taken = taken.lock().expect("the sessions");
    if input["hook_event_name"] == "SessionStart" {
        taken.started.push(id);
    } else if input["hook_event_name"] == "SessionEnd" && taken.left.as_ref() != Some(&id) {
        taken.ended.insert(id);
    }
}

/// Serves one connection of the stand-in, request after request, until it closes. Each answer is
/// written whole in one write, on a connection that does not hold back small writes, as a real
/// server writes: an answer in several small writes waits on Linux for the delayed acknowledgement
/// of the first, about 40 ms a hook.
fn serve(stream: TcpStream, mode: Mode, asked: &AtomicUsize, taken: &Mutex<Taken>) {
    stream.set_nodelay(true).expect("no delay");
    let stream = Arc::new(stream);
    let mut answers = BufReader::new(ReadHalf(Arc::clone(&stream)));
    loop {
        let mut line = String::new();
        if !matches!(answers.read_line(&mut line), Ok(read) if read > 0) {
            return;
        }
        let target = line.split(' ').nth(1).unwrap_or_default().to_owned();
        let mut length = 0;
        loop {
            let mut header = String::new();
            if answers.read_line(&mut header).is_err() {
                return;
            }
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            if let Some((name, value)) = header.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().unwrap_or(0);
            }
        }
        let mut body = vec![0; length];
        if answers.read_exact(&mut body).is_err() {
            return;
        }
        let (status, answer) = if target.starts_with("/hooks/") {
            if mode == Mode::Busy {
                ("503 Service Unavailable", "{}".to_owned())
            } else {
                took(&body, taken);
                ("200 OK", "{}".to_owned())
            }
        } else if target.starts_with(STANDING) {
            let mut taken = taken.lock().expect("the sessions");
            let stood: BTreeSet<&String> = taken
                .started
                .iter()
                .filter(|id| !taken.ended.contains(*id))
                .collect();
            let from = target
                .split_once("&next=s.")
                .and_then(|(_, at)| at.parse::<usize>().ok())
                .unwrap_or(0);
            let after = from + STAND_IN_PAGE;
            let items: Vec<Value> = stood
                .iter()
                .skip(from)
                .take(STAND_IN_PAGE)
                .map(|id| serde_json::json!({ "session": { "harness_id": id, "end": null }, "state": "running" }))
                .collect();
            let next = match taken.paging {
                Paging::Placed => (after < stood.len()).then(|| format!("s.{after}")),
                Paging::Repeated => Some(format!("s.{STAND_IN_PAGE}")),
                Paging::Endless => Some(format!("s.{after}")),
            };
            taken.pages += 1;
            (
                "200 OK",
                serde_json::json!({ "items": items, "next": next }).to_string(),
            )
        } else if target.starts_with("/v1/events") {
            let items: Vec<Value> = taken
                .lock()
                .expect("the sessions")
                .started
                .iter()
                .map(|id| {
                    serde_json::json!({ "event": { "kind": "session.started", "data": { "harness_id": id } } })
                })
                .collect();
            (
                "200 OK",
                serde_json::json!({ "items": items, "next": null }).to_string(),
            )
        } else {
            asked.fetch_add(1, Ordering::SeqCst);
            if mode == Mode::Slow {
                return;
            }
            ("200 OK", r#"{"items":[]}"#.to_owned())
        };
        let whole = format!(
            "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{answer}",
            answer.len()
        );
        if (&*stream).write_all(whole.as_bytes()).is_err() {
            return;
        }
    }
}

/// The names of the measures that a week prints before it asks any route.
const MEASURED_FIRST: &[&str] = &[
    "hooks.per_second",
    "resident.last",
    "handles.last",
    "journal.last",
    "hooks",
    "kept",
    "takes.last",
    "bytes_per_event",
    "events",
];

#[test]
fn a_week_is_measured_before_a_route_is_asked_and_a_route_that_gives_no_answer_fails_it() {
    let stand_in = StandIn::start(Mode::Slow);
    let mut printed = Vec::new();
    let failures = judged(&stand_in, played_week(1), 2 * DAY, 3, &mut |measure| {
        printed.push((measure.measure.clone(), stand_in.asked()));
    });
    for name in MEASURED_FIRST {
        let found: Vec<usize> = printed
            .iter()
            .filter(|(measure, _)| measure == name)
            .map(|(_, asked)| *asked)
            .collect();
        assert_eq!(
            found,
            [0],
            "{name} is printed once, before any route is asked"
        );
    }
    // Each route that gives no answer is asked once, and the next over a new connection.
    assert_eq!(
        stand_in.asked(),
        3,
        "sessions, runs and cost are each asked once"
    );
    assert!(
        printed
            .iter()
            .any(|(measure, asked)| measure == "cost.p99" && *asked == 3),
        "the spread of a slow route is printed after it was asked: {printed:?}"
    );
    assert_eq!(failures.len(), 1, "{failures:?}");
    for name in ["sessions", "runs", "cost"] {
        assert!(
            failures[0].contains(&format!("{name} gave no answer")),
            "{failures:?}"
        );
    }
    assert!(
        !failures[0].contains("events gave no answer"),
        "{failures:?}"
    );
    // A stand-in whose routes answer passes.
    let answering = StandIn::start(Mode::Answering);
    let failures = judged(&answering, played_week(1), 2 * DAY, 3, &mut |_| {});
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(
        answering.asked(),
        9,
        "sessions, runs and cost are each asked three times"
    );
}

/// An answer that is late is read all the same, and a connection that ends says so.
#[test]
fn the_first_line_of_an_answer_is_read_or_the_end_of_the_connection_said() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let address = listener.local_addr().expect("an address");
    let line = "HTTP/1.1 200 OK\r\n";
    for (answer, read) in [
        (line, Ok(line.to_owned())),
        ("", Err("the daemon closed the connection".to_owned())),
    ] {
        let mut kept = Kept::open(address, STAND_IN_TOKEN);
        let (mut taken, _) = listener.accept().expect("a connection");
        taken.write_all(answer.as_bytes()).expect("an answer");
        drop(taken);
        assert_eq!(kept.first_line(WAIT, &mut || {}), read);
    }
}

#[test]
fn the_rate_of_a_day_counts_its_hooks_over_its_posting_alone() {
    let stand_in = StandIn::start(Mode::Answering);
    let week = played_week(1);
    let mut rates = Vec::new();
    let played = play(&stand_in, week, 2 * DAY, &mut |measure| {
        if measure.measure.starts_with("hooks.per_second.day") {
            rates.push((measure.measure.clone(), measure.value));
        }
    });
    let each: Vec<usize> = (0..2)
        .map(|day| {
            (day * DAY..(day + 1) * DAY)
                .map(|step| week.step(step).len())
                .sum()
        })
        .collect();
    let posted: Vec<usize> = played.posted.iter().map(|(hooks, _)| *hooks).collect();
    assert_eq!(posted, each, "each day counts the hooks of its own steps");
    assert_eq!(each.iter().sum::<usize>(), played.hooks);
    let expected: Vec<(String, f64)> = played
        .posted
        .iter()
        .enumerate()
        .map(|(at, (hooks, took))| {
            (
                format!("hooks.per_second.day{}", at + 1),
                rate(*hooks, *took),
            )
        })
        .collect();
    assert_eq!(rates, expected);
    assert!(
        played
            .posted
            .iter()
            .map(|(_, took)| *took)
            .sum::<Duration>()
            <= played.posting,
        "the time of the measures at the ends of the days is left out of each day: {:?} against {:?}",
        played.posted,
        played.posting
    );
}

#[test]
fn a_daemon_that_keeps_more_than_one_hook_in_ten_fails_the_week() {
    assert_eq!(answered(702_612, 0), None);
    assert_eq!(answered(100, 10), None);
    assert!(answered(100, 11).is_some());
    assert_eq!(
        answered(100, 100).as_deref(),
        Some("the daemon answers no more than one hook in 10 with 503: it answered 100 of 100 so")
    );
}

/// The steps that the busy stand-in is played: an hour of the week. Each hook that it answers 503
/// is kept in the spool with the syncs of the shim, which take tens of milliseconds a hook on some
/// Linux file systems, so a whole day of them would take minutes.
const BUSY_STEPS: u32 = 6;

#[test]
fn a_daemon_that_answers_every_hook_503_fails_the_week_though_its_drain_takes_them_all() {
    let busy = StandIn::start(Mode::Busy);
    let failures = judged(&busy, played_week(1), BUSY_STEPS, 1, &mut |_| {});
    assert!(
        failures.iter().any(|failure| failure
            .starts_with("the daemon answers no more than one hook in 10 with 503: it answered")),
        "the rule of no more than one hook in {KEPT_ONE_IN} kept fails a daemon that answers every hook 503: {failures:?}"
    );
    assert_eq!(failures.len(), 1, "{failures:?}");
}

/// The record of the takes is read from the files of `<home>/taken/` that are named by digits, one
/// take to a line, and a file of another name, as one that a rewrite left, is passed over; a home
/// without the folder holds none.
#[test]
fn the_record_of_the_takes_is_read_from_the_home() {
    let home = Home::new("soak-takes").expect("a home");
    assert_eq!(takes(home.folder()), Takes::default());
    let folder = home.folder().join(TAKEN);
    std::fs::create_dir(&folder).expect("the folder of the record");
    let line = "1893484800000.0123456789abcdef0123456789abcdef 0123456789abcdef0123456789abcdef.12.0000abcd\n";
    for (name, lines) in [("100", 3), ("200", 2), ("200.new", 4)] {
        std::fs::write(folder.join(name), line.repeat(lines)).expect("a file of the record");
    }
    assert_eq!(
        takes(home.folder()),
        Takes {
            takes: 5,
            least: 5,
            bytes: 5 * line.len() as u64,
        }
    );
}

/// The buckets of the table of the record are those of hashbrown: 4, 8 and 16 for fewer than 15
/// takes, and above them the power of two at or above eight for each seven, so that a count whose
/// eight sevenths are a power of two fills that power and no more. Each bucket holds
/// [`RECORD_BUCKET`] bytes.
#[test]
fn the_table_of_the_record_of_the_takes_is_sized_as_the_map_of_the_std_sizes_it() {
    let sized: Vec<u64> = [0, 1, 3, 4, 7, 8, 14, 15, 28, 29, 114_688, 114_689, 187_021]
        .into_iter()
        .map(buckets)
        .collect();
    assert_eq!(
        sized,
        [0, 4, 4, 8, 8, 16, 16, 32, 32, 64, 131_072, 262_144, 262_144]
    );
    assert_eq!(record_memory(0), 0);
    assert_eq!(record_memory(187_021), 262_144 * RECORD_BUCKET);
}

/// The bytes of a bucket of the table of the record in the weeks of the tests of the record of the
/// takes, counted apart from [`record_memory`], so that a test holds it: a stamp of 24 bytes, a
/// generation of 8, a position of 32, and a byte of control.
const RECORD_BUCKET: u64 = 24 + 8 + 32 + 1;

/// The resident memory of the table of the record in the weeks of the tests of the record of the
/// takes, where it held `takes` at once.
fn record_table(takes: u64) -> u64 {
    buckets(takes) * RECORD_BUCKET
}

/// The hooks posted on each day of the weeks of the tests of the record of the takes.
const RECORD_HOOKS: usize = 1_000 * DAY as usize;

/// The resident memory of the weeks of the tests of the record of the takes, but their records.
const RECORD_BASE: u64 = 200 * 1024 * 1024;

/// A week of the tests of the record of the takes, of [`RECORD_HOOKS`] hooks posted a day in a
/// minute: the files of the record hold `held` takes at the end of each day, and the resident
/// memory of a day is [`RECORD_BASE`], the table of the record when it held `table` takes at once,
/// and `leaked` beside.
fn record_week(held: &[u64], table: &[u64], leaked: &[u64]) -> (Vec<Usage>, Vec<Takes>) {
    let takes = held
        .iter()
        .map(|held| Takes {
            takes: *held,
            least: *held,
            bytes: held * LINE_BYTES,
        })
        .collect();
    let days = table
        .iter()
        .zip(leaked)
        .map(|(table, leaked)| Usage {
            resident: RECORD_BASE + record_table(*table) + leaked,
            handles: 100,
        })
        .collect();
    (days, takes)
}

/// The days of a week of the tests of the record of the takes, posted a day in `seconds`.
fn record_posted(seconds: u64) -> Vec<(usize, Duration)> {
    vec![(RECORD_HOOKS, Duration::from_secs(seconds)); 7]
}

/// What the test sees of the record of a daemon that begins its first file as the week starts and a
/// file more at each tick, the first of which ends `first` seconds after the start and each next
/// `every` seconds later, in a week posted a day in `day` seconds.
fn record_seen(day: u64, first: u64, every: u64) -> Seen {
    let ticks: Vec<Tick> = (0..)
        .map(|tick| first + tick * every)
        .take_while(|at| *at < 7 * day)
        .map(|at| Tick {
            step: (at * u64::from(DAY)).div_ceil(day) as u32,
            at: Duration::from_secs(at),
        })
        .collect();
    Seen {
        begun: std::iter::once(0)
            .chain(ticks.iter().map(|tick| tick.step))
            .collect(),
        ticks,
        ..Seen::default()
    }
}

/// What the record of a week of the tests holds at the end of each day, where a file begins at the
/// start and at each tick of `seen`, and goes at the first tick that is `settle` ticks after its end
/// and comes a day of steps after it.
fn record_of(seen: &Seen, settle: usize) -> Vec<Takes> {
    let held: Vec<u64> = (1..=7)
        .map(|day| {
            // The files that stand, by the step at which each began and that and the number of the
            // tick at which it ended.
            let mut files: Vec<(u32, Option<(u32, usize)>)> = vec![(0, None)];
            for (tick, Tick { step, .. }) in seen.ticks.iter().enumerate() {
                if *step >= day * DAY {
                    break;
                }
                files.retain(|(_, ended)| {
                    ended.is_none_or(|(end, by)| tick - by < settle || *step < end + DAY)
                });
                if let Some((_, ended)) = files.last_mut() {
                    *ended = Some((*step, tick));
                }
                files.push((*step, None));
            }
            u64::from(day * DAY - files[0].0) * (RECORD_HOOKS / DAY as usize) as u64
        })
        .collect();
    record_week(&held, &held, &[0; 7]).1
}

/// [`takes_bounded`] of a week of the tests posted a day in `day` seconds.
fn record_bounded(takes: &[Takes], seen: &Seen, day: u64) -> Option<String> {
    let steps = vec![RECORD_HOOKS / DAY as usize; STEPS as usize];
    takes_bounded(takes, seen, &steps, &record_posted(day), 0)
}

/// The record of the takes is judged apart from the rule of a leak. A week whose resident memory
/// grows by the table of a record that holds the whole week, as the record of a week played in a
/// few minutes does, and by nothing else, is level without that table, and grows past a fifth
/// with it.
#[test]
fn the_record_of_the_takes_is_left_out_of_the_rule_of_a_leak() {
    let whole: Vec<u64> = (1..=7).map(|day| day * RECORD_HOOKS as u64).collect();
    let (days, week) = record_week(&whole, &whole, &[0; 7]);
    assert!(
        usage::level(&days, 1, HANDLE_SLACK).is_err(),
        "with the table of the record, the week grows past a fifth: {days:?}"
    );
    for from in [1, 3] {
        assert_eq!(
            usage::level(
                &without_takes(&days, &week, &record_posted(60), 0, from),
                from,
                HANDLE_SLACK
            ),
            Ok(()),
            "without it, the week is level from day {}",
            from + 1
        );
    }
}

/// The record is held to the ticks that the test saw, and to no count of minutes. The record of a
/// daemon that lets each file go when it is due passes, however fast the machine posts a day and
/// however far its ticks stand apart, also where a day takes 900 s and a tick 600 s and the record
/// holds more than the hooks of two days and five minutes. The record of a daemon that ticks and
/// lets nothing go fails, and so does that of one that lets each file go three ticks late where
/// those ticks take longer than a day of posting. Where three days are posted between two ticks no
/// file is due within the week, and the record may hold it whole.
#[test]
fn the_record_of_the_takes_is_held_to_the_ticks_that_the_test_saw() {
    let mut most = 0;
    for (day, first, every) in [
        (900, 500, 800),
        (900, 300, 600),
        (600, 60, 60),
        (120, 70, 90),
        (60, 60, 60),
        (20, 60, 60),
    ] {
        let seen = record_seen(day, first, every);
        let kept = record_of(&seen, 2);
        assert_eq!(record_bounded(&kept, &seen, day), None, "a day in {day} s");
        if day == 900 {
            most = most.max(kept.iter().map(|held| held.takes).max().unwrap_or_default());
        }
        for settle in [5, usize::MAX] {
            let failure = record_bounded(&record_of(&seen, settle), &seen, day);
            // Five ticks within a day of posting are over before the hooks a day later come, and
            // where a day takes a third of a tick no file is due within the week.
            if day == 20 || (settle == 5 && 5 * every < day) {
                assert_eq!(failure, None, "a day in {day} s, {settle} ticks");
                continue;
            }
            let failure = failure.unwrap_or_else(|| {
                panic!("a day in {day} s, a file let go {settle} ticks after its end")
            });
            assert!(failure.contains("no tick seen let go"), "{failure}");
        }
    }
    assert!(
        most > (2 * RECORD_HOOKS + RECORD_HOOKS / 3) as u64,
        "a record swept on time held {most} takes, more than two days and five minutes"
    );
}

/// A file goes at the second tick after its end, and only once every hook of a step a day after it
/// was posted before that tick.
#[test]
fn a_file_of_the_record_goes_two_ticks_and_a_day_of_hooks_after_its_end() {
    let seen = |begun: &[u32], ticks: &[u32]| Seen {
        begun: begun.to_vec(),
        ticks: ticks
            .iter()
            .map(|step| Tick {
                step: *step,
                at: Duration::ZERO,
            })
            .collect(),
        ..Seen::default()
    };
    let day = 100 + DAY + 1 + LAG;
    for (begun, ticks, goes, why) in [
        (vec![0], vec![day], false, "a file that stands"),
        (vec![0, 100], vec![100], false, "a file that just ended"),
        (
            vec![0, 100],
            vec![100, day],
            false,
            "one tick after its end",
        ),
        (
            vec![0, 100],
            vec![100, 110, day],
            true,
            "two ticks and a day",
        ),
        (
            vec![0, 100],
            vec![110, day],
            true,
            "the end of a full file is no tick",
        ),
        (
            vec![0, 100],
            vec![100, 110, day - 1],
            false,
            "less than a day surely posted",
        ),
    ] {
        assert_eq!(seen(&begun, &ticks).let_go(0), goes, "{why}");
    }
}

/// The ticks are seen by the files: a file that is there after another is a tick, but where that one
/// was full, and so is a file that is gone. The first file is the start, and a look that finds what
/// the last one found is nothing.
#[test]
fn the_ticks_are_seen_by_the_files_that_begin_and_go() {
    let home = Home::new("soak-seen").expect("a home");
    let taken = home.folder().join(TAKEN);
    std::fs::create_dir(&taken).expect("the folder of the record");
    let mut seen = Seen::default();
    let mut look = |step: u32| {
        seen.look(home.folder(), step, CLOSE_EVERY * step / 4);
        let ticks: Vec<u32> = seen.ticks.iter().map(|tick| tick.step).collect();
        (seen.begun.clone(), ticks)
    };
    let write = |name: &str| std::fs::write(taken.join(name), b"a take\n").expect("a file");
    write("9");
    write("ends");
    assert_eq!(look(0), (vec![0], vec![]), "the start");
    assert_eq!(look(1), (vec![0], vec![]), "nothing new");
    write("10");
    assert_eq!(look(4), (vec![0, 4], vec![4]), "a new file");
    std::fs::File::create(taken.join("10"))
        .and_then(|file| file.set_len(FILE_FULL as u64))
        .expect("a full file");
    write("11");
    assert_eq!(look(8), (vec![0, 4, 8], vec![4]), "a file after a full one");
    std::fs::remove_file(taken.join("9")).expect("the file goes");
    assert_eq!(
        look(12),
        (vec![0, 4, 8], vec![4, 12]),
        "a file that is gone"
    );
    write("12");
    let files = vec![0, 4, 8, 13];
    assert_eq!(look(13), (files.clone(), vec![4, 12]), "the same tick");
    assert_eq!(look(16), (files, vec![4, 12]), "nothing new");
}

/// A daemon that ticks no more lets nothing go, and shows no tick to hold its record to. The week
/// fails once the last tick seen lies further back than the posting of two days, or than five
/// minutes where they are longer.
#[test]
fn a_daemon_that_ticks_no_more_fails_the_week() {
    let start = record_seen(900, 300, 600).before(1);
    assert_eq!((start.begun.len(), start.ticks.len()), (1, 0));
    let whole = record_of(&start, 2);
    let failure = record_bounded(&whole, &start, 900).expect("a daemon that never ticks fails");
    assert!(
        failure.starts_with("no tick of the daemon that lets takes go was seen in the last 2700 s of the posting at the end of day 3, where 1800 s may pass"),
        "{failure}"
    );
    assert_eq!(
        record_bounded(&whole, &start, 40),
        None,
        "280 s say nothing of a tick"
    );
    // The last tick ends 1,500 s after the start, on the second day.
    let stops = record_seen(900, 300, 600).before(2 * DAY);
    let failure = record_bounded(&record_of(&stops, 2), &stops, 900)
        .expect("a daemon that stops ticking fails");
    assert!(failure.contains("at the end of day 4"), "{failure}");
}

/// The rule of a leak judges from the second day, or from the first later one that ends after the
/// first tick seen, and from the fifth of seven at the latest.
#[test]
fn the_rule_of_a_leak_judges_from_the_first_day_that_ends_after_the_first_tick() {
    let from = |day, first| filled(7, &record_seen(day, first, 60).ticks);
    assert_eq!(from(900, 60), 1, "a tick on the first day");
    assert_eq!(from(40, 70), 1, "a tick on the second day");
    assert_eq!(from(20, 70), 3, "a tick on the fourth day");
    assert_eq!(from(20, 90), 4, "a tick on the fifth day");
    assert_eq!(from(20, 110), 4, "a tick on the sixth day");
    assert_eq!(filled(7, &[]), 4, "no tick");
    assert_eq!(filled(3, &[]), 1, "a play of three days");
}

/// The growth of the table of the record that the rule of a leak leaves out hides no leak beside
/// it. A week whose memory grows by the table of a record of the whole week and by a fifth of the
/// second day and a mebibyte beside fails the rule, and one that grows by a fifth less a mebibyte
/// beside the table passes, so that the growth left out is the table's, neither more nor less. A
/// record whose files held fewer takes at the end of the second day than its table held during it
/// grows no table that the last day does not hold already, and a leak of a fifth and a mebibyte
/// beside it fails too: the table of the second day is sized from every hook that came by then.
#[test]
fn a_leak_beside_the_record_of_the_takes_fails_the_week() {
    const MEBIBYTE: u64 = 1024 * 1024;
    let posted = record_posted(60);
    let whole: Vec<u64> = (1..=7).map(|day| day * RECORD_HOOKS as u64).collect();
    let second = RECORD_BASE + record_table(whole[1]);
    let leaked = |leak: u64| -> Vec<u64> { [0, 0, 0, 0, 0, 0, leak].to_vec() };
    let judged = |held: &[u64], table: &[u64], leak: u64| {
        let (days, week) = record_week(held, table, &leaked(leak));
        usage::level(&without_takes(&days, &week, &posted, 0, 1), 1, HANDLE_SLACK)
    };
    assert!(
        judged(&whole, &whole, second / 5 + MEBIBYTE).is_err(),
        "a leak of a fifth and a mebibyte beside the table of the record fails the week"
    );
    assert_eq!(
        judged(&whole, &whole, second / 5 - MEBIBYTE),
        Ok(()),
        "a growth of a fifth less a mebibyte beside the table of the record is level"
    );
    let two = 2 * RECORD_HOOKS as u64;
    let lower = [
        RECORD_HOOKS as u64,
        RECORD_HOOKS as u64,
        two,
        two,
        two,
        two,
        two,
    ];
    let table = [RECORD_HOOKS as u64, two, two, two, two, two, two];
    assert_eq!(judged(&lower, &table, 0), Ok(()), "without a leak, level");
    assert!(
        judged(&lower, &table, second / 5 + MEBIBYTE).is_err(),
        "a record read low on the second day hides no leak"
    );
}

/// The sessions of [`CRASH`] that `week` has played by the end of each of its days: the sessions
/// that end in nothing, which stand from then to the end of the week.
fn crashed_by_day(week: Week) -> Vec<u64> {
    let mut by = 0;
    (0..STEPS / DAY)
        .map(|day| {
            by += (day * DAY..(day + 1) * DAY)
                .map(|step| {
                    week.sessions(step)
                        .iter()
                        .filter(|(_, case)| *case == CRASH)
                        .count() as u64
                })
                .sum::<u64>();
            by
        })
        .collect()
}

/// The resident memory beside the sessions of the crash case in the weeks of the tests of that
/// case: about what the daemon held on the second day of the week at the scale of the night.
const CRASH_REST: u64 = 600 * 1024 * 1024;

/// A week of the tests of the crash case whose resident memory at the end of each day is
/// [`CRASH_REST`] and `bytes` for each session of the case that stands then, `crashed`.
fn crash_week(crashed: &[u64], bytes: u64) -> Vec<Usage> {
    crashed
        .iter()
        .map(|stand| Usage {
            resident: CRASH_REST + stand * bytes,
            handles: 100,
        })
        .collect()
}

/// The week that the soak plays holds every session of the crash case of the week from its first
/// day, so those sessions lie in the second day, from which the rule of a leak judges, and grow
/// nothing after it: a week whose memory is theirs and a level rest is level however much each of
/// them holds, here a mebibyte a session, more than the rest together.
#[test]
fn a_week_whose_crash_sessions_stand_from_the_first_day_gives_no_leak() {
    let every: u64 = crashed_by_day(Week::at(week::NIGHT))
        .last()
        .copied()
        .unwrap_or_default();
    let crashed = crashed_by_day(played_week(week::NIGHT));
    assert!(every > 0, "the week plays the crash case");
    assert_eq!(
        crashed,
        vec![every; crashed.len()],
        "every session of the crash case of the week stands from the first day"
    );
    let days = crash_week(&crashed, 1024 * 1024);
    assert!(days[1].resident > 2 * CRASH_REST, "{days:?}");
    assert_eq!(usage::level(&days, 1, HANDLE_SLACK), Ok(()), "{days:?}");
}

/// The crash case played on every day grows the memory from the second day to the last by the
/// sessions of five days, which the rule of a leak counts against a fifth of the second day: with
/// a level rest of [`CRASH_REST`], it fails where a session of the case holds more than that rest
/// over five times the sessions of the last day less six times those of the second, and passes
/// below. At the scale of the night a session of the case held some 44 KB of live memory, about
/// half that bound, and the resident memory of the night grew by more than a fifth with them, the
/// rest of its growth beside them. The week that the soak plays is level at ten times the bound.
#[test]
fn the_crash_case_played_on_every_day_fails_the_rule_of_a_leak() {
    let crashed = crashed_by_day(Week::at(week::NIGHT));
    let (second, last) = (crashed[1], crashed[crashed.len() - 1]);
    assert!(
        last > 3 * second,
        "the sessions of the case stand more each day: {crashed:?}"
    );
    let bound = CRASH_REST / (5 * last - 6 * second);
    let over = crash_week(&crashed, bound + 1024);
    assert!(
        usage::level(&over, 1, HANDLE_SLACK).is_err(),
        "a crash case of {} bytes a session played every day fails the rule: {over:?}",
        bound + 1024
    );
    let under = crash_week(&crashed, bound - 1024);
    assert_eq!(usage::level(&under, 1, HANDLE_SLACK), Ok(()), "{under:?}");
    let first = crash_week(&crashed_by_day(played_week(week::NIGHT)), 10 * bound);
    assert_eq!(usage::level(&first, 1, HANDLE_SLACK), Ok(()), "{first:?}");
}

/// The sessions that stand at the end of a play are those of the crash case and no others: a
/// stand-in that leaves standing a session of another case, one that ended, fails the week by them
/// alone, and names that session; a crash session that does not stand fails it too; and so do as
/// many sessions as the case played, where they are not its sessions, naming each side.
#[test]
fn a_session_of_another_case_left_standing_fails_the_end_check() {
    let week = played_week(1);
    let left = Probe::of(week)
        .into_iter()
        .next()
        .expect("the first day holds a session that ends")
        .id;
    let leaving = StandIn::leaving(Mode::Answering, Some(left.clone()));
    let failures = judged(&leaving, week, DAY, 1, &mut |_| {});
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        failures[0].starts_with("the sessions that stand at the end are the ")
            && failures[0].contains(&format!("of the case {}", CRASH.name()))
            && failures[0].contains(&format!("1 of another case stand, the first: [{left:?}]"))
            && failures[0].contains("0 of the case do not"),
        "{failures:?}"
    );
    let crashed: BTreeSet<String> = ["week-7-0", "week-45-0"].map(str::to_owned).into();
    assert_eq!(stands_as_crashed(&crashed, &crashed), None);
    let one: BTreeSet<String> = ["week-7-0"].map(str::to_owned).into();
    let failure = stands_as_crashed(&crashed, &one).expect("a crash session that does not stand");
    assert!(
        failure.contains("0 of another case stand")
            && failure.contains("1 of the case do not, the first: [\"week-45-0\"]"),
        "{failure}"
    );
    let other: BTreeSet<String> = ["week-7-0", "week-9-0"].map(str::to_owned).into();
    assert_eq!(other.len(), crashed.len());
    let failure = stands_as_crashed(&crashed, &other).expect("as many sessions, but not the same");
    assert!(
        failure.contains("1 of another case stand, the first: [\"week-9-0\"]")
            && failure.contains("1 of the case do not, the first: [\"week-45-0\"]"),
        "{failure}"
    );
}

/// A stand-in with these sessions started, none ended, whose pages of the sessions that stand
/// give their `next` as `paging` says.
fn paged_stand_in(ids: &[String], paging: Paging) -> StandIn {
    let stand_in = StandIn::start(Mode::Answering);
    let mut taken = stand_in.taken.lock().expect("the sessions");
    taken.started.extend(ids.iter().cloned());
    taken.paging = paging;
    drop(taken);
    stand_in
}

/// The sessions that stand are read over every page that the list gives, and a list whose `next`
/// comes again, or whose pages run past what the sessions of the play can fill, is an error and
/// not a reading without end.
#[test]
fn the_sessions_that_stand_are_read_over_every_page_and_the_pages_are_bounded() {
    let ids: Vec<String> = (0..3 * STAND_IN_PAGE + 1)
        .map(|n| format!("week-7-{n}"))
        .collect();
    let all: BTreeSet<String> = ids.iter().cloned().collect();
    let placed = paged_stand_in(&ids, Paging::Placed);
    assert_eq!(standing(&placed, ids.len()), Ok(all));
    assert_eq!(
        placed.taken.lock().expect("the sessions").pages,
        4,
        "a page of {STAND_IN_PAGE} at a time"
    );
    let repeated = paged_stand_in(&ids, Paging::Repeated);
    let failure = standing(&repeated, ids.len()).expect_err("a next that comes again");
    assert!(
        failure.contains("names the next \"s.4\" again"),
        "{failure}"
    );
    assert_eq!(repeated.taken.lock().expect("the sessions").pages, 2);
    let endless = paged_stand_in(&ids, Paging::Endless);
    let failure = standing(&endless, ids.len()).expect_err("pages without end");
    assert!(
        failure.contains(&format!(
            "the pages do not end within {}, more than the {} sessions of the play fill",
            ids.len() + 1,
            ids.len()
        )),
        "{failure}"
    );
    assert_eq!(
        endless.taken.lock().expect("the sessions").pages,
        ids.len() + 1
    );
}

/// What the hooks waited, a line a minute, and a posting at slow rates from a step on: a probe.
mod waits {
    #![allow(clippy::all, clippy::pedantic, clippy::disallowed_methods, clippy::disallowed_types, missing_docs)]
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
    use std::time::{Duration, Instant};
    static TOOK: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static BEGAN: Mutex<Option<Instant>> = Mutex::new(None);
    static STEP: AtomicU64 = AtomicU64::new(0);
    /// The hooks that the spool still gets.
    static SPOOL: AtomicI64 = AtomicI64::new(-1);
    /// From when on, in seconds after the slow posting began, and at how many hooks a second.
    const RATES: [(u64, u64); 3] = [(0, 10), (1_200, 50), (1_680, 10)];
    /// The hooks that go into the spool at the last change of the rate.
    const SPOOLED: i64 = 5_000;
    fn switch(name: &str) -> Option<u64> {
        std::env::var(name).ok()?.trim().parse().ok()
    }
    /// The seconds since the slow posting began, faster by a factor where a try asks for it.
    fn since() -> Option<u64> {
        let began = (*BEGAN.lock().unwrap())?;
        Some(began.elapsed().as_secs() * switch("HIVE_PROBE_PACE_FACTOR").unwrap_or(1))
    }
    /// The hooks a second now, 0 where the posting is as fast as it goes.
    fn rate() -> u64 {
        let Some(since) = since() else { return 0 };
        if switch("HIVE_PROBE_PLAN") == Some(2) {
            return if since < 2_880 { 50 } else { 10 };
        }
        if switch("HIVE_PROBE_PLAN") == Some(3) {
            return 10;
        }
        if switch("HIVE_PROBE_PLAN") == Some(4) {
            return RATE.load(Ordering::SeqCst);
        }
        RATES.iter().rev().find(|(from, _)| *from <= since).map_or(0, |(_, rate)| *rate)
    }
    /// Whether the next hook goes into the spool, as where the daemon is down.
    pub fn spools() -> bool {
        // Plan 3 is a spool of 3,000 hooks every six minutes, beside 10 hooks a second.
        if switch("HIVE_PROBE_PLAN") == Some(3) {
            static ROUND: AtomicU64 = AtomicU64::new(0);
            let round = since().unwrap_or(0) / 360;
            if round > 0 && ROUND.fetch_max(round, Ordering::SeqCst) < round {
                SPOOL.store(3_000, Ordering::SeqCst);
            }
            return round > 0 && SPOOL.load(Ordering::SeqCst) > 0 && SPOOL.fetch_sub(1, Ordering::SeqCst) > 0;
        }
        let due = !matches!(switch("HIVE_PROBE_PLAN"), Some(2 | 4)) && since().is_some_and(|since| since >= RATES[2].0);
        if !due {
            return false;
        }
        let _ = SPOOL.compare_exchange(-1, SPOOLED, Ordering::SeqCst, Ordering::SeqCst);
        SPOOL.load(Ordering::SeqCst) > 0 && SPOOL.fetch_sub(1, Ordering::SeqCst) > 0
    }
    /// Plan 4: eight turns of four minutes, whole and parts in turn, four at 50 hooks a second and
    /// four at 10. Between two turns nothing is sent until the last sync of the turn before has
    /// ended and 60 s have passed, so no minute holds what another way left behind.
    static RATE: AtomicU64 = AtomicU64::new(0);
    static STANDS: AtomicBool = AtomicBool::new(false);
    static SENT: AtomicI64 = AtomicI64::new(0);
    /// The turn and its way, for the lines of the waits.
    static TURN: Mutex<(u64, &str)> = Mutex::new((0, "none"));
    const TURNS: u64 = 8;
    const LASTS: Duration = Duration::from_secs(240);
    const QUIET: f64 = 60.0;
    pub struct Sent;
    impl Drop for Sent {
        fn drop(&mut self) {
            SENT.fetch_sub(1, Ordering::SeqCst);
        }
    }
    /// Holds a hook back while nothing is to be sent.
    pub fn gate() -> (Sent, bool) {
        let mut waited = false;
        loop {
            SENT.fetch_add(1, Ordering::SeqCst);
            if !STANDS.load(Ordering::SeqCst) {
                return (Sent, waited);
            }
            SENT.fetch_sub(1, Ordering::SeqCst);
            waited = true;
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    fn wall() -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64()
    }
    /// The seconds of the wall at which the last sync of the daemon ended, and up to which its log
    /// is written.
    fn synced(log: &Path) -> (f64, f64) {
        let text = std::fs::read_to_string(log).unwrap_or_default();
        let at = |line: &str| line.split(' ').nth(1).and_then(|at| at.parse::<f64>().ok());
        let began = text.lines().find_map(|line| line.split_once("WALL ")?.1.trim().parse::<f64>().ok()).unwrap_or(0.0);
        let last = text.lines().rev().find(|line| line.contains(" SYNC ")).and_then(at).unwrap_or(0.0);
        let to = text.lines().rev().find_map(|line| line.strip_prefix("STAT {\"at\":")?.split([',', '}']).next()?.parse::<f64>().ok()).unwrap_or(0.0);
        (began + last, began + to)
    }
    fn conduct() {
        let log = PathBuf::from(std::env::var_os("HIVE_PROBE_LOG").expect("the log of the probe"));
        let file = PathBuf::from(std::env::var_os("HIVE_PROBE_WAY").expect("the file of the way"));
        // Nothing was sent for a minute too, so that no two turns share a minute of the wall.
        let quiet = |what: &str, ended: f64| loop {
            std::thread::sleep(Duration::from_secs(1));
            let (last, to) = synced(&log);
            if SENT.load(Ordering::SeqCst) == 0
                && to - last >= QUIET
                && wall() - last >= QUIET
                && wall() - ended >= QUIET
            {
                println!("QUIET {what} at={:.0} last_sync={last:.0} log_to={to:.0}", wall());
                return;
            }
        };
        let from = switch("HIVE_PROBE_FROM_WALL").unwrap_or(0) as f64;
        quiet("before the first turn", 0.0);
        while wall() < from {
            std::thread::sleep(Duration::from_secs(1));
        }
        let parts_first = switch("HIVE_PROBE_PARTS_FIRST") == Some(1);
        for turn in 0..TURNS {
            let way = if (turn % 2 == 0) == parts_first { "parts" } else { "whole" };
            let rate = if turn < TURNS / 2 { 50 } else { 10 };
            std::fs::write(&file, way).unwrap();
            std::thread::sleep(Duration::from_secs(1));
            *TURN.lock().unwrap() = (turn + 1, way);
            RATE.store(rate, Ordering::SeqCst);
            println!("TURN {} begins way={way} rate={rate} at={:.0}", turn + 1, wall());
            STANDS.store(false, Ordering::SeqCst);
            std::thread::sleep(switch("HIVE_PROBE_LASTS").map_or(LASTS, Duration::from_secs));
            STANDS.store(true, Ordering::SeqCst);
            let ended = wall();
            println!("TURN {} ends at={ended:.0}", turn + 1);
            quiet(&format!("after turn {}", turn + 1), ended);
        }
        // The last minute is said, and the log of the daemon is written, before the end.
        std::thread::sleep(Duration::from_secs(65));
        println!("PLAYED all {TURNS} turns");
        std::process::exit(0);
    }
    /// Keeps a wait, and where the posting is slow holds the connection for its part of the rate.
    pub fn note(took: Duration) {
        TOOK.lock().unwrap().push(took.as_millis() as u32);
        let rate = rate();
        if rate > 0 {
            let each = Duration::from_millis(1_000 * super::CONNECTIONS as u64 / rate);
            std::thread::sleep(each.saturating_sub(took));
        }
    }
    pub fn step(step: u32) {
        STEP.store(u64::from(step), Ordering::Relaxed);
        if switch("HIVE_PROBE_PACE_FROM").is_some_and(|from| u64::from(step) >= from) {
            let mut began = BEGAN.lock().unwrap();
            if began.is_none() && switch("HIVE_PROBE_PLAN") == Some(4) {
                STANDS.store(true, Ordering::SeqCst);
                std::thread::spawn(conduct);
            }
            began.get_or_insert_with(Instant::now);
        }
    }
    pub fn say(home: &Path) {
        static ONCE: AtomicBool = AtomicBool::new(false);
        if switch("HIVE_PROBE_WAITS") != Some(1) || ONCE.swap(true, Ordering::Relaxed) {
            return;
        }
        let home: PathBuf = home.to_path_buf();
        // The witness: this process, which is not the daemon's, writes and syncs 1 MB to the same disk each
        // second, and says for each minute of the wall how long that took.
        if switch("HIVE_PROBE_WITNESS") == Some(1) {
            let path = home.parent().unwrap_or(&home).join("witness.bin");
            std::thread::spawn(move || {
                use std::io::{Seek as _, Write as _};
                let wall = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
                let bytes = vec![7_u8; 1 << 20];
                let mut file = std::fs::File::create(&path).unwrap();
                let (mut minute, mut took) = (wall().as_secs() / 60, Vec::new());
                loop {
                    let (at, began) = (wall(), Instant::now());
                    let wrote = file.rewind().and_then(|()| file.write_all(&bytes)).and_then(|()| file.sync_all());
                    let ms = began.elapsed().as_millis() as u64;
                    if wrote.is_err() || ms > 1_000 {
                        println!("WITNESSED at={} ms={ms} ok={}", at.as_secs(), wrote.is_ok());
                    }
                    // A write that began in a minute counts for it, however long it stood.
                    let of = at.as_secs() / 60;
                    if of != minute {
                        took.sort_unstable();
                        let at = |part: f64| took.get(((took.len().max(1) - 1) as f64 * part) as usize).copied().unwrap_or(0);
                        println!("WITNESS wall={minute} n={} p50={} p99={} max={}", took.len(), at(0.5), at(0.99), at(1.0));
                        took.clear();
                        minute = of;
                    }
                    took.push(ms);
                    std::thread::sleep(Duration::from_secs(1).saturating_sub(began.elapsed()));
                }
            });
        }
        std::thread::spawn(move || {
            let mut minute = 0;
            loop {
                // Up to the next minute of the wall, by which the daemon changes its way too.
                let wall = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
                let ended = wall().as_secs() / 60;
                std::thread::sleep(Duration::from_secs((ended + 1) * 60).saturating_sub(wall()));
                minute += 1;
                let mut took = std::mem::take(&mut *TOOK.lock().unwrap());
                took.sort_unstable();
                let at = |part: f64| took.get(((took.len().max(1) - 1) as f64 * part) as usize).copied().unwrap_or(0);
                let over = |ms: u32| took.iter().filter(|took| **took > ms).count();
                let left = (SPOOL.load(Ordering::SeqCst) >= 0)
                    .then(|| super::spool::waiting(&home).map_or(-1, |hooks| hooks.len() as i64));
                let (turn, way) = *TURN.lock().unwrap();
                println!(
                    "WAITS turn={turn} way={way} wall={ended} minute={minute} step={} rate={} n={} p50={} p99={} p999={} max={} over1s={} over5s={} spool={left:?}",
                    STEP.load(Ordering::Relaxed), rate(), took.len(), at(0.5), at(0.99), at(0.999), at(1.0), over(1_000), over(5_000)
                );
            }
        });
    }
}
