//! The budget of a hook that asks the rules: the daemon answers the calls of a session of Claude
//! Code within the latency budget of block B12, with a list of no rule and with one of fifty.
//!
//! The daemon starts on a home of its own, on its real clock and with its own bounds, and serves
//! its socket on a thread of the test. It runs in the process of the test, since the rules answer
//! only a session that the home launched (`daemon/ruled.rs`), and the test says by hand which one
//! it did. The test posts the hooks of that session over a kept connection, one after another as a
//! harness that waits for each answer does, and states the version of the launch beside each. Every
//! second call is of a tool that the last of the fifty rules refuses, so the list is walked to its
//! end for both, and a decision is written with each refused call. The refusal goes back once it is
//! written, and the sync follows it (`daemon/hub.rs`, The rules). Each answer is read whole and
//! held: a refusal says the reason of its rule, and every other call goes on. A call for which the
//! daemon had no time left to ask is let go or answered `503` (`daemon/ruled.rs`, The time of an
//! answer). The test counts these: one call in a hundred at the most, and half of them on a runner
//! hosted by GitHub. So no answer that came fast because no rule was asked passes for one.
//!
//! # The budget
//!
//! An answer is late after 50 ms, and the 99th percentile of the answers is within that. The
//! machine and the disk are measured in turn with the calls, as the load test of the daemon does
//! (`daemon/load.rs`): the floor is the time of `GET /v1/actor` over the same connection, and the
//! flush the time of one synced append in the home. Where the 99th percentile of the floor is past
//! 20 ms, or that of the flush past 10 ms, those of a node, it is added to the budget, and the test
//! says so. On a runner hosted by GitHub, whose disk other workloads share, the test holds the
//! answers and prints the times. The start of the shim's process is no part of it: the test of
//! block B12 holds that (`hook_budget.rs`).
//!
//! The times are of real time, read through the one reader of the real clock that the test kit
//! gives (`hive_testkit::runner::process::Deadline`). The test waits for none of them.

use std::fs::{File, OpenOptions};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use hive::cli::hook::HARNESS_VERSION;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::read_api_file;
use hive::daemon::hub::Given;
use hive::daemon::kept::keep_a_port_of_the_system;
use hive::daemon::listen::{Config, serve, start_given};
use hive::daemon::ruled::Launches;
use hive::daemon::sources::{SystemClock, SystemEntropy};
use hive::rules::daemon::Rules;
use hive::rules::making::{Definitions, NoProfiles};
use hive_adapter::HarnessVersion;
use hive_core::clock::Clock as _;
use hive_rules::contract::{Point, Unreachable};
use hive_rules::list::defined::{Act, Definition, When};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use tokio::sync::oneshot;

/// The most that the test waits for the daemon to start or to stop, and for one answer.
const WAIT: Duration = Duration::from_secs(60);

/// The budget of a hook at the 99th percentile.
const BUDGET: Duration = Duration::from_millis(50);

/// The 99th percentile of the floor of a node, past which the floor is added to the budget.
const NODE_FLOOR: Duration = Duration::from_millis(20);

/// The 99th percentile of a flush of the disk of a node, past which it is added to the budget.
const NODE_FLUSH: Duration = Duration::from_millis(10);

/// The calls of the session of each list.
const CALLS: usize = 400;

/// The rules of the longer list.
const RULES: usize = 50;

/// A release of Claude Code that the adapter was tested against, which a launch states.
const VERSION: &str = "2.1.346";

/// The reason of the last of the rules.
const WHY: &str = "no command runs in this session";

/// The variable that GitHub sets on each runner of its workflows, and its value on one that it
/// hosts.
const RUNNER: (&str, &str) = ("RUNNER_ENVIRONMENT", "github-hosted");

/// The id that the harness gives the session of the test.
const SESSION: &str = "7c1d2e3f-4a5b-4c6d-8e7f-0a1b2c3d4e5f";

/// A home that launched the session of the test, with [`VERSION`].
struct Launched;

impl Launches for Launched {
    fn version(&self, _: &str, session: &str) -> Option<HarnessVersion> {
        (session == SESSION).then(|| HarnessVersion::from_reported(VERSION).expect("a version"))
    }
}

/// `count` rules on the point of a call, each on a tool of its own but the last, which refuses the
/// tool `Bash`.
fn rules(count: usize) -> Definitions {
    let rule = |n: usize| {
        let (tool, reason) = if n == count {
            ("Bash".to_owned(), WHY.to_owned())
        } else {
            (format!("mcp__kit__tool_{n}"), format!("the reason {n}"))
        };
        Definition {
            name: format!("rule-{n}").parse().expect("a name of a rule"),
            at: vec![Point::ToolAboutToRun],
            when: When {
                tool: vec![tool],
                ..When::default()
            },
            act: Act::Deny { reason },
            unreachable: Unreachable::Open,
            reports: false,
        }
    };
    Definitions {
        rules: (1..=count).map(rule).collect(),
        ..Definitions::default()
    }
}

/// The hook `point` of the session of the test, with the keys `more` beside those of every hook.
fn hook(point: &str, more: &str) -> String {
    format!(
        r#"{{"session_id":"{SESSION}","transcript_path":"/work/app/session.jsonl","cwd":"/work/app","hook_event_name":"{point}"{more}}}"#
    )
}

/// The hook before the `n`-th call, of the tool `tool`.
fn call(n: usize, tool: &str) -> String {
    hook(
        "PreToolUse",
        &format!(
            r#","prompt_id":"prompt-1","permission_mode":"default","tool_name":"{tool}","tool_input":{{"command":"just test"}},"tool_use_id":"toolu_{n:04}""#
        ),
    )
}

/// A span of real time, read through the kit's deadline.
fn timed<T>(work: impl FnOnce() -> T) -> (Duration, T) {
    let deadline = Deadline::after(WAIT);
    let gave = work();
    (WAIT.saturating_sub(deadline.left()), gave)
}

/// The 50th and the 99th percentile of `times`, by the nearest rank, and the largest.
fn spread(mut times: Vec<Duration>) -> [Duration; 3] {
    times.sort_unstable();
    let rank = |percent: usize| times[(times.len() * percent).div_ceil(100).saturating_sub(1)];
    [rank(50), rank(99), rank(100)]
}

/// The times of a spread, for a person.
fn said([median, p99, largest]: [Duration; 3]) -> String {
    let ms = |time: Duration| time.as_secs_f64() * 1_000.0;
    format!(
        "50th percentile {:.1} ms, 99th {:.1} ms, largest {:.1} ms",
        ms(median),
        ms(p99),
        ms(largest)
    )
}

/// When an answer is late, beyond the machine and the disk where they are slower than a node's
/// (the module doc).
fn late_after(floor: Duration, flush: Duration) -> Duration {
    let mut late = BUDGET;
    for (time, node) in [(floor, NODE_FLOOR), (flush, NODE_FLUSH)] {
        if time > node {
            late += time;
        }
    }
    late
}

/// A kept connection to the daemon.
struct Kept {
    stream: BufReader<TcpStream>,
    head: String,
}

impl Kept {
    fn open(address: SocketAddr, token: &str) -> Self {
        let stream =
            TcpStream::connect(address).unwrap_or_else(|why| panic!("no connection: {why}"));
        stream.set_read_timeout(Some(WAIT)).expect("a timeout");
        stream.set_write_timeout(Some(WAIT)).expect("a timeout");
        stream.set_nodelay(true).expect("no delay");
        Self {
            stream: BufReader::new(stream),
            head: format!("Host: {address}\r\nAuthorization: Bearer {token}\r\n"),
        }
    }

    /// Posts the hook `body` with the version stated beside it, and gives what the harness reads, or
    /// `None` where the daemon answers that it had no time left (`503`).
    fn post(&mut self, body: &str) -> Option<String> {
        let request = format!(
            "POST /hooks/claude-code HTTP/1.1\r\n{}{HARNESS_VERSION}: {VERSION}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.head,
            body.len()
        );
        let (status, body) = self.ask(&request);
        assert!(status == 200 || status == 503, "{status}: {body}");
        (status == 200).then_some(body)
    }

    /// Asks for the cheapest route of the daemon.
    fn floor(&mut self) {
        let request = format!("GET /v1/actor HTTP/1.1\r\n{}\r\n", self.head);
        let (status, body) = self.ask(&request);
        assert_eq!(status, 200, "{body}");
    }

    /// Writes `request`, and gives the status and the body of its answer.
    fn ask(&mut self, request: &str) -> (u16, String) {
        self.stream
            .get_mut()
            .write_all(request.as_bytes())
            .unwrap_or_else(|why| panic!("the request is not written: {why}"));
        let mut head = Vec::new();
        loop {
            let mut line = String::new();
            self.stream
                .read_line(&mut line)
                .unwrap_or_else(|why| panic!("no answer: {why}"));
            let line = line.trim_end().to_ascii_lowercase();
            if line.is_empty() {
                break;
            }
            head.push(line);
        }
        let length = head
            .iter()
            .find_map(|line| line.strip_prefix("content-length:"))
            .map_or(0, |length| length.trim().parse().expect("a length"));
        let mut body = vec![0; length];
        self.stream
            .read_exact(&mut body)
            .unwrap_or_else(|why| panic!("no body: {why}"));
        let body = String::from_utf8(body).expect("a body of text");
        let status = head[0]
            .split(' ')
            .nth(1)
            .and_then(|status| status.parse().ok())
            .unwrap_or_else(|| panic!("no status: {head:?}"));
        (status, body)
    }
}

/// The file below `home` whose synced appends are the measure of the disk.
fn measure(home: &Path) -> File {
    OpenOptions::new()
        .create_new(true)
        .append(true)
        .open(home.join("flushes.measure"))
        .unwrap_or_else(|why| panic!("the file of the measure is made: {why}"))
}

/// A daemon that serves on a thread of the test.
struct Serving {
    home: Home,
    stop: oneshot::Sender<()>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// Starts the daemon on a home of its own with `count` rules in force ([`rules`]).
    fn start(count: usize) -> Self {
        let home = Home::new("rules-budget").unwrap_or_else(|why| panic!("a home: {why}"));
        let folder = home.folder();
        keep_a_port_of_the_system(folder, SystemClock.now())
            .unwrap_or_else(|why| panic!("a port is not kept: {why}"));
        let (kept, said) = Rules::start(folder, Ok(rules(count)), Arc::new(NoProfiles), false)
            .unwrap_or_else(|why| panic!("the asker does not start: {why}"));
        assert_eq!(said, Vec::<String>::new());
        let started = start_given(
            &Config {
                home: folder.to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SystemClock),
            Arc::new(SystemEntropy),
            Diagnostics::new().0,
            Given {
                rules: Some(Arc::new(kept)),
                launches: Some(Arc::new(Launched)),
                ..Given::default()
            },
        )
        .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
        let (stop, stops) = oneshot::channel::<()>();
        let (ended, end) = mpsc::channel();
        thread::spawn(move || {
            let served = serve(started, async move {
                let _ = stops.await;
            });
            let _ = ended.send(served);
        });
        Self { home, stop, end }
    }

    /// A kept connection to the daemon.
    fn kept(&self) -> Kept {
        let file = read_api_file(self.home.folder())
            .unwrap_or_else(|why| panic!("api.json is not read: {why}"));
        Kept::open(
            SocketAddr::from((Ipv4Addr::LOCALHOST, file.port)),
            file.token.as_str(),
        )
    }

    /// Stops the daemon, whose serving ends well.
    fn stop(self) {
        let _ = self.stop.send(());
        self.end
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
    }
}

/// Plays the session into a daemon with `count` rules in force, holds every answer, and gives the
/// times of the answers, of the floor and of the flushes, and how many calls no rule was asked of
/// in time.
fn played(count: usize) -> ([[Duration; 3]; 3], usize) {
    let daemon = Serving::start(count);
    let mut kept = daemon.kept();
    let mut disk = measure(daemon.home.folder());
    kept.post(&hook("SessionStart", r#","source":"startup""#));
    kept.post(&hook(
        "UserPromptSubmit",
        r#","prompt_id":"prompt-1","permission_mode":"default","prompt":"run the tests""#,
    ));
    let (mut answers, mut floors, mut flushes) = (Vec::new(), Vec::new(), Vec::new());
    let mut missed = 0;
    for n in 0..CALLS {
        floors.push(timed(|| kept.floor()).0);
        flushes.push(
            timed(|| {
                disk.write_all(&[b'p'; 4096])
                    .and_then(|()| disk.sync_data())
                    .unwrap_or_else(|why| panic!("a flush of the measure: {why}"));
            })
            .0,
        );
        let tool = if n % 2 == 0 { "Read" } else { "Bash" };
        let hook = call(n, tool);
        let (took, answer) = timed(|| kept.post(&hook));
        answers.push(took);
        let Some(answer) = answer else {
            missed += 1;
            continue;
        };
        if count > 0 && tool == "Bash" {
            if !answer.contains("permissionDecision") {
                missed += 1;
                continue;
            }
            assert!(
                answer.contains(r#""permissionDecision":"deny""#) && answer.contains(WHY),
                "the call {n} is refused by the last rule: {answer}"
            );
        } else {
            assert!(
                !answer.contains("permissionDecision"),
                "the call {n} goes on: {answer}"
            );
        }
    }
    drop(kept);
    daemon.stop();
    ([spread(answers), spread(floors), spread(flushes)], missed)
}

/// The answers of a hook that asks the rules are within the budget at the 99th percentile, with a
/// list of no rule and with one of fifty (the module doc).
#[test]
fn a_hook_that_asks_the_rules_is_answered_within_the_budget_with_none_and_with_fifty() {
    let hosted = std::env::var(RUNNER.0).is_ok_and(|runner| runner == RUNNER.1);
    for count in [0, RULES] {
        let ([answers, floor, flush], missed) = played(count);
        let late = late_after(floor[1], flush[1]);
        let numbers = format!(
            "{count} rules: the answers {}; the floor {}; the flushes {}; an answer is late after {:.1} ms; {missed} of {CALLS} calls had no time left",
            said(answers),
            said(floor),
            said(flush),
            late.as_secs_f64() * 1_000.0
        );
        println!("{numbers}");
        let most = CALLS / if hosted { 2 } else { 100 };
        assert!(
            missed <= most,
            "more than {most} calls were not asked in time; {numbers}"
        );
        assert!(
            hosted || answers[1] <= late,
            "the 99th percentile of the answers is past the budget; {numbers}"
        );
    }
}

/// The budget is held as it is on a machine and a disk as fast as a node's, and beyond a slower
/// one of either.
#[test]
fn the_budget_grows_by_what_is_slower_than_a_node_and_by_nothing_else() {
    let ms = Duration::from_millis;
    for (floor, flush, late) in [
        (1, 1, 50),
        (20, 10, 50),
        (21, 1, 71),
        (1, 11, 61),
        (30, 12, 92),
    ] {
        assert_eq!(
            late_after(ms(floor), ms(flush)),
            ms(late),
            "{floor} {flush}"
        );
    }
    let times = (1..=400).rev().map(ms).collect();
    assert_eq!(spread(times), [ms(200), ms(396), ms(400)]);
}
