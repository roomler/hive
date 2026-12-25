//! The budget of a hook that asks the rules: the daemon answers the calls of a session of Claude
//! Code within the latency budget of block B12, with a list of no rule and with one of fifty.
//!
//! The daemon starts on a home of its own, on its real clock and with its own bounds, and serves
//! its socket on a thread of the test. The rules answer only a session that the home launched
//! (`daemon/ruled.rs`), so the home of the test holds the record of the launch of its session, and
//! the daemon learns of it from there as of any other. What reaches the keeper of the session does
//! not read, so no process stands behind it, and the daemon holds the session on and asks for its
//! keeper again (`daemon/launched/part.rs`). The test posts the hooks of that session over a kept
//! connection, one after another as a harness that waits for each answer does, and states the version
//! of the launch beside each. Every second call is of a tool that the last of the fifty rules
//! refuses, so the list is walked to its end for both, and a decision is written with each refused
//! call. The refusal goes back once it is written, and the sync follows it (`daemon/hub.rs`, The
//! rules).
//!
//! # What became of each call
//!
//! An answer that lets a call go on does not say whether a rule was asked. So the test puts one rule
//! of its own before each list, which lets everything pass and notes the calls that the list is asked
//! about, and it reads what the daemon counted as late in its home (`daemon/ruled/late.rs`). It holds
//! three numbers apart ([`Became`]), and each fails with words of its own:
//!
//! - **The calls about which the list was not asked**, though the daemon counted no lack of time for
//!   them: none, on every machine. They would come back fast, and prove nothing of the budget.
//! - **The calls that were answered otherwise than the rules say**: none, on every machine.
//! - **The calls for which the daemon had no time left**, as it counted them itself: it lets such a
//!   call go or answers it `503` (`daemon/ruled.rs`, The time of an answer). They are one in a
//!   hundred at the most. On a runner hosted by GitHub, and where the machine or the disk is slower
//!   than a node's by the measure of the budget below, they are one in four, so that the calls of one
//!   of the two tools, which are half of all, are late as a whole on no machine.
//!
//! A slow machine moves the third number alone, since the daemon counts each call that it lets go
//! for want of time.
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

use std::collections::BTreeSet;
use std::fs::{File, OpenOptions};
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive::cli::hook::HARNESS_VERSION;
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::read_api_file;
use hive::daemon::hub::Given;
use hive::daemon::kept::keep_a_port_of_the_system;
use hive::daemon::launched::keeper::REACH;
use hive::daemon::launched::part::{KEPT, Kept as Record, SESSIONS};
use hive::daemon::launching::OfThisHome;
use hive::daemon::listen::{Config, serve, start_given};
use hive::daemon::ruled::late;
use hive::daemon::sources::{SystemClock, SystemEntropy};
use hive::rules::daemon::Rules;
use hive::rules::making::{Definitions, NoProfiles};
use hive_claude::adapter::harness;
use hive_claude::launch::spawn::Held;
use hive_core::clock::Clock as _;
use hive_core::id::{ExternalId, SessionId};
use hive_core::name::RuleName;
use hive_rules::contract::{
    Answered, Ask, Point, Rule, Runner, SanitizerRules, Subject, Unreachable, Verdict,
};
use hive_rules::list::defined::{Act, Definition, When};
use hive_rules::list::{Ordered, Origin};
use hive_rules::points;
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

/// The tools of the calls, in turn: one that no rule refuses, and the one that the last of the rules
/// does.
const TOOLS: [&str; 2] = ["Read", "Bash"];

/// The rules of the longer list.
const RULES: usize = 50;

/// A release of Claude Code that the adapter was tested against, with which the home launched the
/// session.
const VERSION: &str = "2.1.346";

/// The reason of the last of the rules.
const WHY: &str = "no command runs in this session";

/// The variable that GitHub sets on each runner of its workflows, and its value on one that it
/// hosts.
const RUNNER: (&str, &str) = ("RUNNER_ENVIRONMENT", "github-hosted");

/// The id that the harness gives the session of the test.
const SESSION: &str = "7c1d2e3f-4a5b-4c6d-8e7f-0a1b2c3d4e5f";

/// Hive's id of the run and of the agent in which the session was launched, invented.
const PLACE: &str = "019af463-8f9b-7001-8203-04050607080a";

/// Keeps in `home` the record of the launch of the session of the test, with [`VERSION`], and a reach
/// of its keeper that does not read (the module doc).
fn launch(home: &Path) {
    let folder = home.join(SESSIONS).join(SESSION);
    let id = ExternalId::from_reported(SESSION).expect("an id of a session");
    let held = Held {
        session: SESSION.to_owned(),
        version: VERSION.to_owned(),
        process: folder.to_str().expect("a path of text").to_owned(),
    };
    let record = Record {
        session: SessionId::derived(&harness(), None, &id),
        run: PLACE.parse().expect("an id of a run"),
        agent: PLACE.parse().expect("an id of an agent"),
        reach: serde_json::to_string(&held).expect("a reach"),
    };
    let record = serde_json::to_vec(&record).expect("a record");
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(folder.join(KEPT), record))
        .and_then(|()| std::fs::write(folder.join(REACH), "{}"))
        .unwrap_or_else(|why| panic!("the record of the session is not kept: {why}"));
}

/// The rule of the test before each list, which lets everything pass and notes the input of each call
/// that the list is asked about.
struct Witness {
    name: RuleName,
    asked: Arc<Mutex<BTreeSet<String>>>,
}

impl Rule for Witness {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &[Point::ToolAboutToRun]
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }
    fn answered(&self) -> Answered {
        Answered::Node
    }
    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        if let Subject::ToolCall { input, .. } = &ask.subject {
            let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
            asked.insert(input.get().to_owned());
        }
        None
    }
}

/// Puts a [`Witness`] before the rules of the list in force in `rules`, and gives the inputs that it
/// notes.
fn witnessed(rules: &Rules) -> Arc<Mutex<BTreeSet<String>>> {
    let asked = Arc::<Mutex<BTreeSet<String>>>::default();
    let witness = Witness {
        name: "witness-of-the-test".parse().expect("a name of a rule"),
        asked: Arc::clone(&asked),
    };
    let list = rules.asker().in_force();
    let others = (list.rules())
        .filter(|(_, origin)| **origin != Origin::Sanitizer)
        .map(|(rule, _)| Arc::clone(rule));
    let list = Ordered::of(
        SanitizerRules::of_this_build(),
        vec![Arc::new(witness)],
        others.collect(),
    );
    rules
        .asker()
        .replace(list.unwrap_or_else(|why| panic!("the list is not made: {why:?}")));
    asked
}

/// `count` rules on the point of a call, each on a tool of its own but the last, which refuses the
/// second of the [`TOOLS`].
fn rules(count: usize) -> Definitions {
    let rule = |n: usize| {
        let (tool, reason) = if n == count {
            (TOOLS[1].to_owned(), WHY.to_owned())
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

/// The input of the `n`-th call, which no other call has.
fn input(n: usize) -> String {
    format!(r#"{{"command":"just test {n}"}}"#)
}

/// The hook before the `n`-th call, of the tool `tool`.
fn call(n: usize, tool: &str) -> String {
    hook(
        "PreToolUse",
        &format!(
            r#","prompt_id":"prompt-1","permission_mode":"default","tool_name":"{tool}","tool_input":{},"tool_use_id":"toolu_{n:04}""#,
            input(n)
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

/// How many of the [`CALLS`] may be late at the most: more on a runner that GitHub hosts, where
/// `hosted`, and where an answer is late only after more than the [`BUDGET`], `late`, since the machine
/// or the disk is slower than a node's ([`late_after`]). With it goes the reason, in words.
fn most_late(hosted: bool, late: Duration) -> (usize, &'static str) {
    if hosted {
        (CALLS / 4, "since GitHub hosts this runner")
    } else if late > BUDGET {
        (
            CALLS / 4,
            "since the machine or the disk is slower than a node's",
        )
    } else {
        (
            CALLS / 100,
            "since the machine and the disk are as fast as a node's",
        )
    }
}

/// What became of the calls of one list, in three numbers that are never taken for one another (the
/// module doc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Became {
    /// Those about which the list was not asked, beyond those that were late.
    unasked: usize,
    /// Those for which the daemon had no time left, as it counted them.
    late: usize,
    /// Those that the list was asked about in time and that were answered otherwise than it says.
    otherwise: usize,
}

impl Became {
    /// Of the calls of a list about `unasked` of which it was not asked, while `otherwise` more came
    /// back otherwise than it says, and of which the daemon counted `late`.
    ///
    /// A late call is one of these, or one that goes on in any case. So what the daemon counted
    /// explains as many of them, the calls that were not asked first, and no more.
    fn of(unasked: usize, otherwise: usize, late: usize) -> Self {
        Self {
            unasked: unasked.saturating_sub(late),
            late,
            otherwise: otherwise.saturating_sub(late.saturating_sub(unasked)),
        }
    }

    /// What is wrong with the calls, of which `most` may be late for the reason `why`.
    fn fault(self, (most, why): (usize, &str)) -> Option<String> {
        let Self {
            unasked,
            late,
            otherwise,
        } = self;
        if unasked > 0 {
            return Some(format!(
                "the rules were not asked about {unasked} of {CALLS} calls, and the daemon counted no lack of time for them: look at which sessions it takes for launched ones (daemon/launching.rs)"
            ));
        }
        if otherwise > 0 {
            return Some(format!(
                "{otherwise} of {CALLS} calls were answered otherwise than the rules say, though the rules were asked in time"
            ));
        }
        (late > most).then(|| {
            format!(
                "the daemon had no time left for {late} of {CALLS} calls, and {most} at the most may be late, {why}"
            )
        })
    }
}

/// How many asks about a call the daemon counted as late in `home`, which it writes at its stop.
fn counted_late(home: &Path) -> usize {
    let days = late::read(home).unwrap_or_else(|why| panic!("the count does not read: {why}"));
    (days.values())
        .filter_map(|points| points.get(points::name(Point::ToolAboutToRun)))
        .map(|asks| usize::try_from(asks.passed + asks.refused).expect("a count of the test"))
        .sum()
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
    /// The inputs of the calls that the list was asked about.
    asked: Arc<Mutex<BTreeSet<String>>>,
    stop: oneshot::Sender<()>,
    end: mpsc::Receiver<std::io::Result<()>>,
}

impl Serving {
    /// Starts the daemon on a home of its own that launched the session of the test, with `count`
    /// rules in force ([`rules`]) behind the rule of the test ([`Witness`]).
    fn start(count: usize) -> Self {
        let home = Home::new("rules-budget").unwrap_or_else(|why| panic!("a home: {why}"));
        let folder = home.folder();
        launch(folder);
        keep_a_port_of_the_system(folder, SystemClock.now())
            .unwrap_or_else(|why| panic!("a port is not kept: {why}"));
        let (kept, said) = Rules::start(folder, Ok(rules(count)), Arc::new(NoProfiles), false)
            .unwrap_or_else(|why| panic!("the asker does not start: {why}"));
        assert_eq!(said, Vec::<String>::new());
        let asked = witnessed(&kept);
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
                // As a start that is given nothing reads them, for the hooks before the part runs.
                launches: Some(Arc::new(OfThisHome::kept_in(folder))),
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
        Self {
            home,
            asked,
            stop,
            end,
        }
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

    /// Stops the daemon, whose serving ends well, and gives its home and the inputs of the calls that
    /// the list was asked about.
    fn stop(self) -> (Home, BTreeSet<String>) {
        let _ = self.stop.send(());
        self.end
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"))
            .unwrap_or_else(|why| panic!("the serving ended badly: {why}"));
        let asked = std::mem::take(&mut *self.asked.lock().unwrap_or_else(PoisonError::into_inner));
        (self.home, asked)
    }
}

/// Plays the session into a daemon with `count` rules in force, holds every answer, and gives the
/// times of the answers, of the floor and of the flushes, and what became of the calls.
fn played(count: usize) -> ([[Duration; 3]; 3], Became) {
    let daemon = Serving::start(count);
    let mut kept = daemon.kept();
    let mut disk = measure(daemon.home.folder());
    kept.post(&hook("SessionStart", r#","source":"startup""#));
    kept.post(&hook(
        "UserPromptSubmit",
        r#","prompt_id":"prompt-1","permission_mode":"default","prompt":"run the tests""#,
    ));
    let (mut answers, mut floors, mut flushes) = (Vec::new(), Vec::new(), Vec::new());
    let mut otherwise = Vec::new();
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
        let tool = TOOLS[n % TOOLS.len()];
        let hook = call(n, tool);
        let (took, answer) = timed(|| kept.post(&hook));
        answers.push(took);
        let refuses = count > 0 && tool == TOOLS[1];
        // A call that goes on where a rule refuses it may be a late one, as a `503` is. No late call is
        // refused, since none of the rules closes the point.
        if answer
            .as_ref()
            .is_none_or(|answer| refuses && !answer.contains("permissionDecision"))
        {
            otherwise.push(n);
            continue;
        }
        let answer = answer.unwrap_or_default();
        let is_refused = answer.contains(r#""permissionDecision":"deny""#) && answer.contains(WHY);
        assert!(
            is_refused == refuses && answer.contains("permissionDecision") == refuses,
            "the call {n} of {tool} was answered otherwise than the rules say: {answer}"
        );
    }
    drop(kept);
    let (home, asked) = daemon.stop();
    let is_asked = |n: &usize| asked.contains(&input(*n));
    let became = Became::of(
        (0..CALLS).filter(|n| !is_asked(n)).count(),
        otherwise.iter().filter(|n| is_asked(n)).count(),
        counted_late(home.folder()),
    );
    ([spread(answers), spread(floors), spread(flushes)], became)
}

/// The answers of a hook that asks the rules are within the budget at the 99th percentile, with a
/// list of no rule and with one of fifty (the module doc).
#[test]
fn a_hook_that_asks_the_rules_is_answered_within_the_budget_with_none_and_with_fifty() {
    let hosted = std::env::var(RUNNER.0).is_ok_and(|runner| runner == RUNNER.1);
    for count in [0, RULES] {
        let ([answers, floor, flush], became) = played(count);
        let late = late_after(floor[1], flush[1]);
        let (most, why) = most_late(hosted, late);
        let numbers = format!(
            "{count} rules: the answers {}; the floor {}; the flushes {}; an answer is late after {:.1} ms; {} of {CALLS} calls had no time left, and {most} at the most may be late, {why}",
            said(answers),
            said(floor),
            said(flush),
            late.as_secs_f64() * 1_000.0,
            became.late
        );
        println!("{numbers}");
        if let Some(fault) = became.fault((most, why)) {
            panic!("{fault}; {numbers}");
        }
        assert!(
            hosted || answers[1] <= late,
            "the 99th percentile of the answers is past the budget; {numbers}"
        );
    }
}

/// A daemon that asks no rule, one that answers otherwise than the rules say, and one that has no time
/// left are told apart, and the first two fail on a hosted runner and on a slow machine as on a node.
#[test]
fn a_call_that_no_rule_was_asked_about_is_no_late_one() {
    let half = CALLS / 2;
    let slower = BUDGET + Duration::from_millis(1);
    let most = [(false, BUDGET), (true, BUDGET), (false, slower)];
    let most = most.map(|(hosted, late)| most_late(hosted, late));
    assert_eq!(most.map(|(most, _)| most), [4, 100, 100]);
    let [node, _, slow] = most;
    for (unasked, otherwise, late, on_a_node, on_a_slow_one) in [
        (0, 0, 0, None, None),
        // Single late calls, of which one was asked too late and one goes on in any case.
        (1, 1, 3, None, None),
        // No rule is asked about any call, or about those of one tool.
        (CALLS, 0, 0, Some("not asked"), Some("not asked")),
        (half, 0, 0, Some("not asked"), Some("not asked")),
        // One call more than the daemon counted as late.
        (
            3,
            0,
            2,
            Some("not asked about 1 "),
            Some("not asked about 1 "),
        ),
        (
            1,
            2,
            2,
            Some("1 of 400 calls were answered"),
            Some("1 of 400 calls were answered"),
        ),
        (0, half, 0, Some("otherwise"), Some("otherwise")),
        // Every call of one tool is late, whether it was asked about or not.
        (half, 0, half, Some("no time left"), Some("no time left")),
        (0, half, half, Some("no time left"), Some("no time left")),
        // A slow machine.
        (0, 60, 100, Some("no time left"), None),
        (0, 5, 5, Some("no time left"), None),
        (4, 0, 4, None, None),
    ] {
        let became = Became::of(unasked, otherwise, late);
        for (most, words) in [(node, on_a_node), (slow, on_a_slow_one)] {
            let fault = became.fault(most);
            let is_said = match (&fault, words) {
                (Some(fault), Some(words)) => fault.contains(words),
                (fault, words) => fault.is_none() && words.is_none(),
            };
            assert!(is_said, "{became:?}, at the most {most:?}: {fault:?}");
        }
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
