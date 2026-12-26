//! The shim and the status line command through the binary, as the harness runs them: a session
//! that the fake harness of the test kit plays through the settings that setup writes, into a
//! daemon of the test, whole and with the daemon stopped halfway; the start of a session and its
//! first reading of the status line in either order; the budget of a hook; the form of the
//! command; the stamp; and the end of a status line that the harness cancels. The hooks of
//! the form `http`, which the harness posts itself, are played and measured alike.
//!
//! The fake harness plays the cases of Claude Code of the test kit (`hive_testkit::fake::claude`)
//! from a profile that a test makes as a person makes one: its settings file names the home of
//! Hive of the test under `env`, which the harness gives each hook and the status line in the
//! place of the person's own, and `hive setup claude` adds the hooks and the status line of Hive
//! to it. No test starts Claude Code or reads its configuration on the node that runs the tests.
//! The tests that play no case hand recorded inputs of the fixtures of `hive-claude` to the binary
//! by hand. The tests of this file run one at a time, so that the budget is held on a machine
//! that runs nothing else of them.

use std::collections::BTreeSet;
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read as _, Write as _};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive::cli::statusline::{Around, Hold, Posted, Shell, git_bash, reading_file, shell, show};
use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::home::{HOME_VAR, write_api_file};
use hive::daemon::kept::keep_a_port_of_the_system;
use hive::daemon::listen::{Bounds, Config, serve_within, start};
use hive::daemon::sources::{created, process};
use hive::daemon::spool;
use hive::daemon::stamp::{SEED_BYTES, STAMP, Stamp};
use hive::daemon::watch::HARNESS_PROCESS;
use hive::import::folders;
use hive::import::importer::{Importer, Keep, Part, Progressing};
use hive_adapter::{Adapter as _, Cx, Input, Known, Observed, Resume, Tree};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{ApiFile, Token};
use hive_api::contract::proof::ProofKey;
use hive_claude::adapter::{ClaudeCode, HARNESS};
use hive_claude::hooks::point::HookPoint;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::{Data, Source};
use hive_core::id::{ExternalId, NodeId, PersonId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_testkit::fake::args::{CASE, DIALECT, NotBuilt, ORDER, TRANSCRIPT, VARIABLES, program};
use hive_testkit::fake::claude::case::{Beat, Case, Fired, Order, RELEASE, Run, Start};
use hive_testkit::fake::claude::hooks::{
    CLAUDECODE, PID, PROJECT_DIR, SESSION_ID as SESSION_VAR, SYSTEM,
};
use hive_testkit::fake::claude::settings::{CONFIG_DIR, Settings, Shells};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_testkit::runner::server::{Daemon, Server as _};
use serde_json::Value;

/// The binary under test.
const HIVE: &str = env!("CARGO_BIN_EXE_hive");

/// The hooks of a session of the release 2.1.346 of Claude Code, as the test kit holds them.
const SESSION: &str =
    include_str!("../../hive-claude/fixtures/hooks/release-2.1.346/h1-base/hooks.jsonl");

/// The harness's id of the session that the fake harness plays: invented, in the form in which
/// Claude Code gives one.
const PLAYED: &str = "5b0c3f1e-8d2a-4e7b-9c64-1a2f3e4d5c6b";

/// The time on the clock of a daemon that a test serves in its own process, and of the adapter
/// that a test runs in its own process.
const AT_MS: i64 = 1_893_456_000_000;

/// The most that a test waits for a daemon to start, a process to end or a file to appear.
const WAIT: Duration = Duration::from_secs(60);

/// The pause between two looks for what nothing signals, a channel timeout.
const TICK: Duration = Duration::from_millis(10);

/// The budget of one hook at the 99th percentile: Hive's share of its round trip. Of the form `command`
/// it is the time from the start of the shim's process to its end, above the start of an empty process
/// of the system. Of the form `http` it is the time from the connect to the whole answer, above that of
/// a stand-in for the daemon ([`stand_in`]). Both are measured in turn with the hook (the doc of the load
/// tests).
const BUDGET: Duration = Duration::from_millis(50);

/// The bound of the round trip of one hook at the 99th percentile, the start of its process
/// included: far above the start of any process, so that a hook that hangs fails whatever the
/// start of an empty process took beside it.
const HANG: Duration = Duration::from_secs(1);

/// The calls of the budget of a hook of the form `command`, in each case.
const CALLS: usize = 100;

/// The calls of the budget of a hook of the form `http`, in each case: more than of the form `command`,
/// since a second in which the disk is slow holds a few of them, and the second slowest of a hundred is
/// the 99th percentile already.
const HTTP_CALLS: usize = 1000;

/// How many calls of the form `http` go over one connection before the next opens a new one. The
/// documents of the harness do not say whether it keeps a connection for its next hook, so both are
/// measured: one call in ten holds a connect and the first request of a connection, far more than the one
/// in a hundred that the 99th percentile passes over. With a connection for each call a run would take
/// thousands of ports. Windows and macOS have 16,384 for all that runs there, and hold that of a closed
/// connection for a while.
const KEPT: usize = 10;

/// What the stand-in for the daemon writes for each hook: a page of the journal of the store.
const PAGE: [u8; 4096] = [0; 4096];

/// What the share of a hook of the form `command` is above.
const EMPTY: &str = "an empty process";

/// What the share of a hook of the form `http` is above.
const STAND_IN: &str = "a stand-in for the daemon";

/// How long the stand-in for a slow daemon holds each request of a hook before it closes the
/// connection unanswered ([`slow_daemon`]): far above the budget, and far below [`HANG`].
const SLOW: Duration = Duration::from_millis(300);

/// The calls of the test of a hook that Hive makes slow.
const SLOW_CALLS: usize = 20;

/// The variable that GitHub sets on each runner of its workflows, which says who hosts the runner.
const RUNNER_ENVIRONMENT: &str = "RUNNER_ENVIRONMENT";

/// The value of [`RUNNER_ENVIRONMENT`] on a runner that GitHub hosts.
const GITHUB_HOSTED: &str = "github-hosted";

/// What the test of the budget holds of a hook (the doc of the load tests).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Holds {
    /// Hive's share within the budget and the round trip within [`HANG`]: a person's machine, a
    /// node and a runner that a person hosts, for a hook of either form, and a runner of Linux or
    /// macOS that GitHub hosts for a hook of the form `http`.
    Share,
    /// The round trip within [`HANG`] alone, with the share printed: a runner that GitHub hosts,
    /// of any system, for a hook of the form `command`, and a runner of Windows that GitHub hosts
    /// for a hook of the form `http`.
    Bound,
}

/// The form of a hook of the budget, as the settings of the harness name it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hooked {
    /// The harness starts a process for each hook: the shim, which posts to the daemon or keeps
    /// the hook in the spool.
    Command,
    /// The harness posts the hook to the daemon itself, with no process.
    Http,
}

impl Holds {
    /// What the test holds of a hook of the form `form` under the value of
    /// [`RUNNER_ENVIRONMENT`], `runner`, where the variable is set, on Windows where `windows`
    /// is true.
    fn on(runner: Option<&str>, windows: bool, form: Hooked) -> Self {
        let hosted = runner == Some(GITHUB_HOSTED);
        match form {
            Hooked::Command if hosted => Self::Bound,
            Hooked::Http if hosted && windows => Self::Bound,
            Hooked::Command | Hooked::Http => Self::Share,
        }
    }

    /// What the test holds of a hook of the form `form` on the machine that runs it.
    fn here(form: Hooked) -> Self {
        Self::on(
            std::env::var(RUNNER_ENVIRONMENT).ok().as_deref(),
            cfg!(windows),
            form,
        )
    }
}

/// The variable of the environment that names the file into which a binary built with coverage
/// measured, as the checks of a change build it (`cargo llvm-cov`), writes the counts of its run at
/// its end. A binary built without coverage reads no such variable.
const PROFILE_VAR: &str = "LLVM_PROFILE_FILE";

/// The null device of the system, into which a hook of the budget writes those counts.
const NOWHERE: &str = if cfg!(windows) { "NUL" } else { "/dev/null" };

/// The variable of the environment that makes a run of this binary the person's status line
/// command of [`a_cancelled_status_line_leaves_no_child`]: it names the file into which the child
/// writes the id of its process.
const CHILD_VAR: &str = "HIVE_TEST_STATUS_LINE_CHILD";

/// Holds the tests of this file to one at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The turn of a test of this file.
fn turn() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The inputs of the hooks of [`SESSION`], in their order.
fn inputs() -> Vec<Vec<u8>> {
    SESSION
        .lines()
        .map(|line| {
            let line: Value = serde_json::from_str(line).expect("a line of the fixture");
            serde_json::to_vec(&line["input"]).expect("an input")
        })
        .collect()
}

/// The command of the shim of `binary` for Claude Code in `home`, in the exec form that setup
/// writes: the binary and its words, with no shell. The environment of the test names no process
/// of a harness.
fn shim(binary: &Path, home: &Path) -> Command {
    let mut command = Command::new(binary);
    command
        .args(["hook", "claude-code"])
        .env(HOME_VAR, home)
        .env_remove(PID)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Runs `command` with `input`, and gives its exit code and what it printed.
fn ran(mut command: Command, input: &[u8]) -> (Option<i32>, Vec<u8>) {
    let mut child = command
        .spawn()
        .unwrap_or_else(|why| panic!("the process does not start: {why}"));
    let _ = child.stdin.take().expect("an input").write_all(input);
    let output = child.wait_with_output().expect("the process ends");
    (output.status.code(), output.stdout)
}

/// How long one run of `command` on `input` took, from before its start to its end, on the real
/// clock that the budget is about: what the harness waits for a hook that waits.
fn timed(command: Command, input: &[u8]) -> Duration {
    let deadline = Deadline::after(WAIT);
    let (code, _) = ran(command, input);
    assert_eq!(code, Some(0), "the process ends with the code 0");
    WAIT.saturating_sub(deadline.left())
}

/// Looks at `ready` until it gives a value, with a pause of [`TICK`] between two looks, within
/// [`WAIT`].
fn until<T>(mut ready: impl FnMut() -> Option<T>) -> Option<T> {
    let deadline = Deadline::after(WAIT);
    let (_ticking, ticks) = mpsc::channel::<()>();
    loop {
        if let Some(value) = ready() {
            return Some(value);
        }
        if deadline.passed() {
            return None;
        }
        let _ = ticks.recv_timeout(TICK);
    }
}

/// The 50th, the 90th and the 99th percentiles and the most of `took`.
fn percentiles(mut took: Vec<Duration>) -> [Duration; 4] {
    took.sort();
    let at = |share: usize| took[(took.len() * share).div_ceil(100).saturating_sub(1)];
    [at(50), at(90), at(99), took[took.len() - 1]]
}

/// The empty command of the system, of which no program of Hive is a part: `cmd.exe /d /c rem` on
/// Windows and `true` elsewhere. It starts as [`measured`] starts a hook: in the folder `work`, with
/// the variables of the system that the harness gives a hook, the counts of a binary built with
/// coverage measured into the null device, and its input, its output and its errors through pipes.
fn empty(work: &Path) -> Command {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("cmd.exe");
        command.args(["/d", "/c", "rem"]);
        command
    } else {
        Command::new("true")
    };
    command.current_dir(work).env_clear();
    for name in SYSTEM {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env(PROFILE_VAR, NOWHERE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// `calls` calls of `hook` and of `floor` in turn, one of each in each call, `hook` first in one
/// call and `floor` first in the next, so that what slows the machine for a while slows both alike:
/// the round trip of the hook and the floor of each call.
fn in_turn(
    calls: usize,
    mut hook: impl FnMut(usize) -> Duration,
    mut floor: impl FnMut(usize) -> Duration,
) -> Vec<(Duration, Duration)> {
    (0..calls)
        .map(|n| {
            if n % 2 == 0 {
                let took = hook(n);
                (took, floor(n))
            } else {
                let started = floor(n);
                (hook(n), started)
            }
        })
        .collect()
}

/// The round trips of the hooks of a case and what was measured in turn with them, the floor, which
/// holds nothing of Hive, and what the budget reads of them.
struct Share {
    /// What the floor is: [`EMPTY`] or [`STAND_IN`].
    beside: &'static str,
    /// The 50th, the 90th and the 99th percentiles and the most of the round trips of the hooks.
    hook: [Duration; 4],
    /// The same of the floor.
    floor: [Duration; 4],
    /// The 99th percentile of the hooks less that of the floor.
    apart: Duration,
    /// The 99th percentile of the differences of the calls: each hook less the floor of its own call,
    /// where a difference below nothing counts as nothing.
    paired: Duration,
}

impl Share {
    /// What the budget reads of `calls`: the round trip of a hook and the floor, which is `beside`, in
    /// each call ([`in_turn`]).
    fn of(calls: &[(Duration, Duration)], beside: &'static str) -> Self {
        let hook = percentiles(calls.iter().map(|&(hook, _)| hook).collect());
        let floor = percentiles(calls.iter().map(|&(_, floor)| floor).collect());
        let [_, _, paired, _] = percentiles(
            calls
                .iter()
                .map(|&(hook, floor)| hook.saturating_sub(floor))
                .collect(),
        );
        Self {
            beside,
            hook,
            floor,
            apart: hook[2].saturating_sub(floor[2]),
            paired,
        }
    }

    /// Hive's share of a hook at the 99th percentile, as the budget reckons it: the difference of
    /// the two 99th percentiles (the doc of the load test).
    fn held(&self) -> Duration {
        self.apart
    }

    /// Holds the hooks of the case `case` to the bound [`HANG`], and their share to the budget where
    /// `holds` says so, and says which they are over.
    fn judged(&self, case: &str, holds: Holds) -> Result<(), String> {
        let at_99 = self.hook[2];
        if at_99 > HANG {
            return Err(format!(
                "the 99th percentile of the round trip of a hook with {case} is {at_99:?}, over the bound of {HANG:?}"
            ));
        }
        if holds == Holds::Share && self.held() > BUDGET {
            return Err(format!(
                "Hive's share of a hook with {case} is {:?} at the 99th percentile, over the budget of {BUDGET:?}: the round trip took {at_99:?} and {} in turn with it {:?}",
                self.held(),
                self.beside,
                self.floor[2]
            ));
        }
        Ok(())
    }

    /// The lines that the test prints of the case `case`.
    fn said(&self, case: &str, calls: usize) -> String {
        let [half, ninety, at_99, all] = self.hook;
        let [floor_half, floor_ninety, floor_99, floor_all] = self.floor;
        format!(
            "{case}: p50 {half:?}, p90 {ninety:?}, p99 {at_99:?}, most {all:?} over {calls} calls\n\
             \x20 {} in turn: p50 {floor_half:?}, p90 {floor_ninety:?}, p99 {floor_99:?}, most {floor_all:?}\n\
             \x20 Hive's share at p99: {:?} the difference of the two p99, {:?} the p99 of the differences of the calls",
            self.beside, self.apart, self.paired
        )
    }
}

/// A stand-in for the daemon of `home` that is slow on purpose: `api.json` names a port of the
/// test, which takes each connection of the shim, reads its request and holds it unanswered for
/// [`SLOW`], within the timeout of the socket, and closes it then. The shim, which finds no answer
/// there, keeps the hook in the spool of `home`. The stand-in takes connections for as long as the
/// process of the test runs.
fn slow_daemon(home: &Path) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the stand-in binds a port");
    let port = listener
        .local_addr()
        .expect("the port of the stand-in")
        .port();
    let file = ApiFile {
        api: MAJOR,
        port,
        token: Token::from_bytes([7; 32]),
        proof: ProofKey::from_bytes([9; 32]),
    };
    write_api_file(home, &file).expect("the stand-in writes api.json");
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            thread::spawn(move || {
                // The shim sends its request and waits: the read ends at the timeout of the socket.
                let _ = stream.set_read_timeout(Some(SLOW));
                let mut request = Vec::new();
                let _ = stream.read_to_end(&mut request);
            });
        }
    });
}

/// Reads a message of HTTP whole: its head, and its body, as long as the head says.
fn message(from: &mut impl BufRead) -> io::Result<(String, Vec<u8>)> {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if from.read_line(&mut head)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
    }
    let length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    Ok((head, body))
}

/// A stand-in for the daemon that answers a hook of the form `http` with what every daemon has to do
/// for it on this machine, and with nothing of Hive: it reads the hook whole, a thread that writes for
/// all of them writes a [`PAGE`] to the end of `file`, as the writer of the store writes a commit to its
/// journal, and it answers once the page is written. Behind the answer a third thread syncs the file, as
/// the store syncs its journal. The answer waits for no sync, but the system may have the write wait for
/// the end of a sync of the same file, for as long as the disk takes. So `file` stands in the home of
/// the daemon, on the disk of its journal. The writer holds the hook of the number `n`, from 0 on, for as
/// long as `holds` says.
fn stand_in(file: &Path, holds: impl Fn(usize) -> Duration + Send + 'static) -> StandIn {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the stand-in binds a port");
    let address = listener.local_addr().expect("the port of the stand-in");
    let mut written = File::create(file).expect("the file of the stand-in is made");
    // A handle of its own, as the syncer of the store has one: Windows has one handle do one thing at a time.
    let synced = OpenOptions::new().write(true).open(file);
    let synced = synced.expect("the file of the stand-in opens again");
    let (wakes, woken) = mpsc::channel::<()>();
    let syncs = thread::spawn(move || {
        while woken.recv().is_ok() {
            // One sync is for every page before it.
            while woken.try_recv().is_ok() {}
            synced.sync_data().expect("the stand-in syncs its file");
        }
    });
    let (hands, handed) = mpsc::channel::<mpsc::Sender<()>>();
    let writes = thread::spawn(move || {
        let (_never, nothing) = mpsc::channel::<()>();
        for (n, done) in handed.into_iter().enumerate() {
            let _ = nothing.recv_timeout(holds(n));
            written
                .write_all(&PAGE)
                .expect("the stand-in writes a page");
            let _ = done.send(());
            let _ = wakes.send(());
        }
    });
    let ends = Arc::new(AtomicBool::new(false));
    let ended = Arc::clone(&ends);
    let takes = thread::spawn(move || {
        for stream in listener.incoming() {
            if ended.load(Ordering::SeqCst) {
                break;
            }
            let Ok(stream) = stream else { continue };
            let hands = hands.clone();
            thread::spawn(move || {
                let mut hooks = BufReader::new(&stream);
                // Until the connection is closed. Whoever posts says so where an answer does not come.
                while message(&mut hooks).is_ok() {
                    let (tells, told) = mpsc::channel();
                    hands.send(tells).expect("the writer of the stand-in runs");
                    told.recv().expect("the page of the hook is written");
                    let answer = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
                    if (&stream).write_all(answer).is_err() {
                        break;
                    }
                }
            });
        }
    });
    StandIn {
        address,
        ends,
        threads: vec![takes, writes, syncs],
    }
}

/// A stand-in that runs ([`stand_in`]), until this goes: then its threads end, and nothing holds its
/// file, so that the folder of the file can go. Its writer ends once every connection to it is closed,
/// so what posts to it is made after it, and goes first.
struct StandIn {
    address: SocketAddr,
    ends: Arc<AtomicBool>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl Drop for StandIn {
    fn drop(&mut self) {
        self.ends.store(true, Ordering::SeqCst);
        // The connection has the thread that takes them look whether the stand-in ends.
        if TcpStream::connect(self.address).is_ok() {
            for thread in self.threads.drain(..) {
                let _ = thread.join();
            }
        }
    }
}

/// The events of the log of the daemon of `home`, through the API, in the order of the log.
fn logged(home: &Path) -> Vec<Value> {
    let client = hive::cli::client::Client::find(home)
        .unwrap_or_else(|why| panic!("no client of the daemon: {why}"));
    let page = client
        .ask("GET", "/v1/events?limit=1000", b"", WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not answer: {why}"));
    let page: Value = serde_json::from_slice(&page.body).expect("a page of the log");
    page["items"]
        .as_array()
        .expect("the items of a page")
        .iter()
        .map(|item| item["event"].clone())
        .collect()
}

/// Makes the folder `folder`, with the folders above it, and gives it.
fn made(folder: PathBuf) -> PathBuf {
    std::fs::create_dir_all(&folder)
        .unwrap_or_else(|why| panic!("{} is not made: {why}", folder.display()));
    folder
}

/// A profile of Claude Code in the folder `profile`, set up for the home of Hive `home` as a
/// person sets one up: its settings name `home` under `env`, and `binary` adds the hooks and the
/// status line of Hive to them with `hive setup claude`, which takes a home in which a daemon
/// started.
fn set_up(binary: &Path, profile: PathBuf, home: &Path) -> PathBuf {
    let profile = made(profile);
    let mut env = serde_json::Map::new();
    env.insert(HOME_VAR.to_owned(), Value::from(home.display().to_string()));
    let settings = serde_json::json!({ "env": env });
    std::fs::write(profile.join("settings.json"), format!("{settings:#}\n"))
        .expect("the settings of the profile are written");
    let set = Command::new(binary)
        .args(["setup", "claude", "--config-dir"])
        .arg(&profile)
        .env(HOME_VAR, home)
        .env_remove(CONFIG_DIR)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|why| panic!("setup does not start: {why}"));
    assert!(
        set.status.success(),
        "setup sets the profile up: {}",
        String::from_utf8_lossy(&set.stderr)
    );
    profile
}

/// A profile of Claude Code in the folder `profile` whose hooks are in the form `http`, for the
/// daemon of the home `home`: its settings name `home` under `env`, and hold the entries that
/// `hive setup claude --http` writes, with the key that the daemon gives on
/// `POST /daemon/hook-key`. The command refuses the form where the daemon does not start at logon,
/// which no daemon of a test does, so the test writes what setup plans itself.
fn set_up_http(profile: PathBuf, home: &Path) -> PathBuf {
    use hive::cli::client::Client;
    use hive::setup::claude::{OsFiles, shell};
    use hive_claude::setup::{Entries, Form, hook_url, plan, status_line_command};
    use hive_core::id::ProfileKey;
    use hive_core::place::System;
    let profile = made(profile);
    let client = Client::find(home).unwrap_or_else(|why| panic!("no daemon in the home: {why}"));
    let answered = client
        .ask("POST", "/daemon/hook-key", b"{}", WAIT)
        .unwrap_or_else(|why| panic!("the daemon gives no key: {why}"));
    assert_eq!(
        answered.status,
        200,
        "{}",
        String::from_utf8_lossy(&answered.body)
    );
    let given: Value = serde_json::from_slice(&answered.body).expect("the key reads");
    let port = given["port"]
        .as_u64()
        .and_then(|port| u16::try_from(port).ok())
        .expect("a port");
    let mut env = serde_json::Map::new();
    env.insert(HOME_VAR.to_owned(), Value::from(home.display().to_string()));
    let before = format!("{:#}\n", serde_json::json!({ "env": env }));
    let key = ProfileKey::try_from("0123456789abcdef".to_owned()).expect("a key of a profile");
    let home_text = home.display().to_string();
    let env = |name: &str| std::env::var_os(name);
    let entries = Entries {
        binary: HIVE.to_owned(),
        status_line: status_line_command(
            HIVE,
            &key,
            Some(&home_text),
            System::here(),
            shell(&OsFiles, &env, System::here()),
        ),
        home: Some(home_text.clone()),
        form: Form::Http {
            url: hook_url(port),
            key: given["key"].as_str().expect("a key").to_owned(),
        },
    };
    let planned = plan(Some(before.as_bytes()), &entries).expect("setup plans");
    std::fs::write(profile.join("settings.json"), &planned.after)
        .expect("the settings of the profile are written");
    profile
}

/// The key of the profile that setup wrote into the command of its status line, after
/// `--profile` and before the home that follows it.
fn profile_key(profile: &Path) -> String {
    let settings: Value = serde_json::from_slice(
        &std::fs::read(profile.join("settings.json")).expect("the settings of the profile"),
    )
    .expect("the settings read");
    let line = settings["statusLine"]["command"]
        .as_str()
        .expect("setup wrote a status line");
    let (_, after) = line
        .split_once(" --profile ")
        .expect("the status line names its profile");
    after.split(' ').next().unwrap_or_default().to_owned()
}

/// Plays `case` with the fake harness of the test kit as Claude Code started in the profile
/// `profile` with `flags`, in the folder `work`, the points that the harness fires side by side
/// arriving in the order `order` (`harness` or `reversed`), and gives what the debug file of the
/// session says. The play ends with the code 0, and each hook and each run of the status line
/// ends with the code 0 and says nothing on its standard error, or the test fails with that file.
fn play(profile: &Path, work: &Path, case: Case, order: &str, flags: &[&str]) -> String {
    each_fine(play_to_its_end(profile, work, case, order, flags))
}

/// Plays `case` as [`play`] does, the fake harness writing the transcripts of the session in the
/// folder of the transcripts of `profile`, `projects/`, as Claude Code lays them out.
fn play_transcribed(profile: &Path, work: &Path, case: Case, flags: &[&str]) -> String {
    each_fine(played(profile, work, case, "harness", flags, true))
}

/// The debug file of a session, `debug`, once each hook and each run of the status line in it
/// ended with the code 0 and said nothing on its standard error; the test fails with the file
/// otherwise.
fn each_fine(debug: String) -> String {
    for line in debug.lines() {
        let fine = if line.starts_with("Hooks: ") {
            line.ends_with(" moved to the background")
                || (line.contains(" finished with status 0; ") && line.ends_with("stderr: \"\""))
                || line.contains(" answered with status 200; body: ")
        } else {
            line.starts_with("Status line: ") && line.ends_with(" finished with status 0")
        };
        assert!(
            fine,
            "each hook and each run of the status line ends with the code 0 and says nothing: {line}\n{debug}"
        );
    }
    debug
}

/// Plays `case` as [`play`] does, and gives what the debug file of the session says, whatever
/// each hook did: the play alone ends with the code 0.
fn play_to_its_end(profile: &Path, work: &Path, case: Case, order: &str, flags: &[&str]) -> String {
    played(profile, work, case, order, flags, false)
}

/// Plays `case` as [`play_to_its_end`] does, the fake harness writing the transcripts of the
/// session in the folder of the transcripts of `profile` where `transcribed`, and none otherwise.
fn played(
    profile: &Path,
    work: &Path,
    case: Case,
    order: &str,
    flags: &[&str],
    transcribed: bool,
) -> String {
    let program =
        program().unwrap_or_else(|NotBuilt(why)| panic!("the fake harness is not there: {why}"));
    let mut command = Command::new(program);
    command.args(flags).current_dir(work);
    for name in VARIABLES {
        command.env_remove(name);
    }
    if transcribed {
        command.env(TRANSCRIPT, profile.join("projects"));
    }
    let played = command
        .env(DIALECT, "claude-code")
        .env(CASE, case.name())
        .env(ORDER, order)
        .env(CONFIG_DIR, profile)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|why| panic!("the fake harness does not start: {why}"));
    let session = flags
        .windows(2)
        .find(|pair| matches!(pair[0], "--session-id" | "--resume"))
        .map_or("", |pair| pair[1]);
    let debug = std::fs::read_to_string(profile.join("debug").join(format!("{session}.txt")))
        .unwrap_or_default();
    assert_eq!(
        played.status.code(),
        Some(0),
        "the case `{}` plays to its end: {}\n{debug}",
        case.name(),
        String::from_utf8_lossy(&played.stderr)
    );
    debug
}

/// The run of the fake harness that plays a case in `work` from `profile` as the session
/// `session`, which `start` started, its points arriving in `order`.
fn run_of(session: &str, start: Start, work: &Path, profile: &Path, order: Order) -> Run {
    let mut run = Run::at(
        session,
        start,
        false,
        &work.display().to_string(),
        &profile.display().to_string(),
    );
    run.order = order;
    run
}

/// What Hive took of the sessions that the adapter reads in the process of a test: the starts,
/// which the reading of a start asks for. Hive started none of them and ended none.
#[derive(Default)]
struct Taken(Mutex<BTreeSet<SessionId>>);

impl Known for Taken {
    fn session(&self, _: &ExternalId) -> Option<Tree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&session)
    }
}

/// The kind of an event of a log, and the harness's id that keys it where its data names one.
fn keyed(event: &Value) -> (String, Option<String>) {
    (
        event["kind"].as_str().unwrap_or_default().to_owned(),
        event["data"]["harness_id"].as_str().map(str::to_owned),
    )
}

/// The kind of an event of a log, the harness's id that keys it, and what it says of a call or of
/// a question where it says it: the outcome of the end of a call, or the verdict of a decision.
fn said(event: &Value) -> (String, Option<String>, Option<String>) {
    let (kind, key) = keyed(event);
    let data = &event["data"];
    let word = data["outcome"]
        .as_str()
        .or_else(|| data["verdict"].as_str())
        .map(str::to_owned);
    (kind, key, word)
}

/// What the adapter of Claude Code reads of the hooks of `case` played in `run`, read in the
/// process of the test in the order in which the harness fires them, as the fixtures of
/// `hive-claude` read their recordings, with a person of the home as the daemon gives one: the
/// kind of each event and the harness's id that keys it, sorted.
fn read_in_process(case: Case, run: &Run) -> Vec<(String, Option<String>)> {
    let at = Timestamp::from_unix_millis(AT_MS).expect("a time");
    let (clock, entropy) = (SimulatedClock::new(at), SeededEntropy::new(7));
    let taken = Taken::default();
    let person = PersonId::new(at, [8; RANDOM_BYTES]);
    let cx = Cx::new(NodeId::new(at, [7; RANDOM_BYTES]), &clock, &entropy, &taken)
        .with_person(Some(person));
    let mut read = Vec::new();
    for fired in case.points(run) {
        let observed = ClaudeCode::observing()
            .observe(Input::new(&Source::Hook, fired.input.as_bytes()), &cx)
            .unwrap_or_else(|why| panic!("the adapter reads no {}: {why:?}", fired.point));
        for event in &observed.events {
            if let (Data::SessionStarted(_), Some(session)) = (&event.data, event.session) {
                taken
                    .0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(session);
            }
            read.push(keyed(
                &serde_json::to_value(event).expect("an event is JSON"),
            ));
        }
    }
    read.sort();
    read
}

/// The events of a log that are of the session whose start names the harness's id `played`.
fn of_session<'a>(log: &'a [Value], played: &str) -> Vec<&'a Value> {
    let session = log
        .iter()
        .find(|event| event["kind"] == "session.started" && event["data"]["harness_id"] == played)
        .map(|event| event["session"].clone());
    log.iter()
        .filter(|event| session.as_ref() == Some(&event["session"]))
        .collect()
}

/// The kinds and the keys of the events of a log that the hooks of the session `played` wrote,
/// sorted.
fn hooked(log: &[Value], played: &str) -> Vec<(String, Option<String>)> {
    hooked_by(log, played, keyed)
}

/// The events of a log that the hooks of the session `played` wrote, each as `key` gives it,
/// sorted.
fn hooked_by<K: Ord>(log: &[Value], played: &str, key: fn(&Value) -> K) -> Vec<K> {
    let mut hooked: Vec<_> = of_session(log, played)
        .into_iter()
        .filter(|event| event["source"] == "hook")
        .map(key)
        .collect();
    hooked.sort();
    hooked
}

/// A session that the fake harness plays through the settings that setup writes reaches the
/// daemon of the test through the shim and the status line command, and the daemon's log holds
/// what the adapter reads of the inputs of its hooks, as the fixtures of `hive-claude` read their
/// recordings, under the session that its start names: in the order in which the harness fires
/// its points, and in the other order where it fires two side by side. The case is a prompt with
/// no call: the base run of the recording of release 2.1.346 but its call, whose events do not
/// depend on the order in which the daemon takes the hooks. The closings of a call at the end of
/// its turn do, and the hook of a call that its shim spooled comes after them. The status line
/// posts at most one reading, of the profile that setup keyed and of the release of the case, and
/// the hook of the end of the session removes the file of the last reading.
#[test]
fn a_session_played_through_the_settings_of_setup_reaches_the_log_as_the_adapter_reads_it() {
    let _turn = turn();
    let mut daemon = Daemon::start(Path::new(HIVE), WAIT)
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
    let place = Home::new("played").expect("a folder of the test");
    let work = made(place.folder().join("shop"));
    let profile = set_up(
        Path::new(HIVE),
        place.folder().join("profile"),
        daemon.home(),
    );
    let key = profile_key(&profile);
    let sessions = [
        (format!("{PLAYED}-1"), Order::Harness, "harness"),
        (format!("{PLAYED}-2"), Order::Reversed, "reversed"),
    ];
    for (session, order, named) in &sessions {
        let _ = play(
            &profile,
            &work,
            Case::Prompt,
            named,
            &["--session-id", session],
        );
        let run = run_of(session, Start::New, &work, &profile, *order);
        let expected = read_in_process(Case::Prompt, &run);
        assert!(
            expected.contains(&(
                "session.ended".to_owned(),
                Some(format!("{session}.start.prompt-2"))
            )),
            "the session ends at the command that ends it: {expected:#?}"
        );
        let log = until(|| {
            let log = logged(daemon.home());
            (hooked(&log, session) == expected).then_some(log)
        })
        .unwrap_or_else(|| {
            panic!(
                "within {WAIT:?} the log holds of the session {session} {:#?}, and the adapter reads {expected:#?}",
                hooked(&logged(daemon.home()), session)
            )
        });
        let readings: Vec<&Value> = of_session(&log, session)
            .into_iter()
            .filter(|event| event["kind"] == "session.status_read")
            .collect();
        assert!(readings.len() <= 1, "{readings:#?}");
        for reading in readings {
            assert_eq!(reading["source"], "status_line", "{reading}");
            assert_eq!(reading["data"]["profile"], key.as_str(), "{reading}");
            assert_eq!(reading["data"]["harness_version"], RELEASE, "{reading}");
        }
        assert!(
            !reading_file(daemon.home(), session).exists(),
            "the end of the session removed the file of its last reading"
        );
    }
    let log = logged(daemon.home());
    let of_hooks = log.iter().filter(|event| event["source"] == "hook").count();
    let of_both: usize = sessions
        .iter()
        .map(|(session, _, _)| hooked(&log, session).len())
        .sum();
    assert_eq!(
        of_hooks, of_both,
        "every event of a hook is of a session played"
    );
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert!(!stopped.api_file_left, "{stopped:?}");
}

/// Sessions with a sub-agent and with a call that the person allows, played in the form `http`
/// into a daemon, the key of the daemon in the header of each hook, reach the log as the adapter
/// reads them, every hook but the start posted by the harness itself.
#[test]
fn a_session_played_in_the_form_http_reaches_the_log_as_the_adapter_reads_it() {
    let _turn = turn();
    let mut daemon = Daemon::start(Path::new(HIVE), WAIT)
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
    let place = Home::new("played-http").expect("a folder of the test");
    let work = made(place.folder().join("shop"));
    let profile = set_up_http(place.folder().join("profile"), daemon.home());
    // The events of the hooks of the whole log: those of a sub-agent are of its own session.
    let of_hooks = |log: &[Value]| {
        let mut read: Vec<_> = log
            .iter()
            .filter(|event| event["source"] == "hook")
            .map(keyed)
            .collect();
        read.sort();
        read
    };
    let mut expected = Vec::new();
    for (at, case) in [Case::WorkerWaited, Case::Allowed].into_iter().enumerate() {
        let session = format!("{PLAYED}-{}", at + 1);
        let debug = play(
            &profile,
            &work,
            case,
            "harness",
            &["--session-id", &session],
        );
        assert!(
            debug.contains(" answered with status 200; body: "),
            "the hooks are posted in the form http: {debug}"
        );
        let run = run_of(&session, Start::New, &work, &profile, Order::Harness);
        expected.extend(read_in_process(case, &run));
        expected.sort();
        until(|| (of_hooks(&logged(daemon.home())) == expected).then_some(()))
            .unwrap_or_else(|| {
                panic!(
                    "within {WAIT:?} the log holds of the hooks after the case `{}` {:#?}, and the adapter reads {expected:#?}",
                    case.name(),
                    of_hooks(&logged(daemon.home()))
                )
            });
    }
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert!(!stopped.api_file_left, "{stopped:?}");
}

/// With the daemon stopped between two sessions of a profile in the form `http`, the second plays
/// to its end: each hook of that form finds no daemon and fails as an error that does not block,
/// which the debug file of the fake harness counts, and the start and the points that a rule can
/// close, which stay commands, keep their inputs in the spool of the home, but for a command in the
/// background that the teardown of the headless session cancels. What the lost hooks said comes back with the import of the
/// transcript (block B13).
#[test]
fn with_the_daemon_stopped_a_session_in_the_form_http_finishes_and_its_hooks_are_lost() {
    let _turn = turn();
    let mut daemon = Daemon::start(Path::new(HIVE), WAIT)
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
    let place = Home::new("http-down").expect("a folder of the test");
    let work = made(place.folder().join("shop"));
    let profile = set_up_http(place.folder().join("profile"), daemon.home());
    let first = format!("{PLAYED}-1");
    let _ = play(
        &profile,
        &work,
        Case::Prompt,
        "harness",
        &["--session-id", &first],
    );
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert!(!stopped.api_file_left, "{stopped:?}");
    let second = format!("{PLAYED}-2");
    let debug = play_to_its_end(
        &profile,
        &work,
        Case::Prompt,
        "harness",
        &["--session-id", &second],
    );
    let settings = Settings::of(&profile).expect("the settings of the profile read");
    let run = run_of(&second, Start::New, &work, &profile, Order::Harness);
    let (mut of_http, mut of_command) = (0, 0);
    for fired in Case::Prompt.points(&run) {
        for handler in settings.handlers(fired.point, fired.matched.as_deref()) {
            if handler.http.is_some() {
                of_http += 1;
            } else {
                of_command += 1;
            }
        }
    }
    let lost = debug
        .lines()
        .filter(|line| line.contains(" failed with a non-blocking error: "))
        .count();
    assert!(of_http > 0, "the case fires hooks of the form http");
    assert_eq!(
        lost, of_http,
        "each hook of the form http is lost and counted, and no other: {debug}"
    );
    // A command in the background that still runs at the teardown of the headless session ends
    // cancelled, and may not have kept its input: each other command keeps it, in its own time.
    let cancelled = debug
        .lines()
        .filter(|line| line.starts_with("Hooks: ") && line.ends_with(" cancelled"))
        .count();
    // A command of the first session in the background may still run as the daemon stops, and
    // keep its input in the spool then: the hooks of the second session alone are counted.
    let waiting = || {
        spool::waiting(daemon.home()).map(|spooled| {
            spooled
                .iter()
                .filter(|hook| {
                    spool::read(hook).is_ok_and(|body| {
                        serde_json::from_slice::<Value>(&body)
                            .is_ok_and(|input| input["session_id"] == second.as_str())
                    })
                })
                .count()
        })
    };
    until(|| {
        waiting()
            .is_ok_and(|n| n + cancelled >= of_command)
            .then_some(())
    })
    .unwrap_or_else(|| {
        panic!(
            "within {WAIT:?} the spool holds {:?} of {of_command} commands, {cancelled} of them cancelled: the start of the session and the points that a rule can close wait in the spool: {debug}",
            waiting().ok()
        )
    });
    assert!(
        waiting().is_ok_and(|n| n <= of_command),
        "the spool holds no more than the commands of the second session: {debug}"
    );
}

/// A call that the person refused reaches the log alike whatever the order in which the daemon
/// takes the two hooks that the harness fires side by side at the refusal, the `PermissionRequest`
/// of the call and the `Interrupt` that refuses it (D33). Played in the order in which the harness
/// fires them, the log of the session holds the end of the call `refused` and the decision `deny`;
/// played in the other order, it holds the same events, each with the same key, the same outcome
/// of a call and the same verdict of a decision, its session's id in the place of the first.
#[test]
fn a_call_refused_by_the_person_reaches_the_log_alike_in_both_orders() {
    let _turn = turn();
    let mut daemon = Daemon::start(Path::new(HIVE), WAIT)
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
    let place = Home::new("refused").expect("a folder of the test");
    let work = made(place.folder().join("shop"));
    let profile = set_up(
        Path::new(HIVE),
        place.folder().join("profile"),
        daemon.home(),
    );
    // The events of a session as `said` gives them, its id in its keys as `<session>`.
    let held = |session: &str| -> Vec<(String, Option<String>, Option<String>)> {
        let mut held: Vec<_> = hooked_by(&logged(daemon.home()), session, said)
            .into_iter()
            .map(|(kind, key, word)| (kind, key.map(|key| key.replace(session, "<session>")), word))
            .collect();
        held.sort();
        held
    };
    let says = |held: &[(String, Option<String>, Option<String>)], kind: &str, word: &str| {
        held.iter()
            .any(|(of, _, said)| of == kind && said.as_deref() == Some(word))
    };
    let first = format!("{PLAYED}-1");
    let _ = play(
        &profile,
        &work,
        Case::RefusedByPerson,
        "harness",
        &["--session-id", &first],
    );
    let fired = until(|| {
        let fired = held(&first);
        (says(&fired, "tool.finished", "refused")
            && says(&fired, "permission.decided", "deny")
            && fired.iter().any(|(kind, _, _)| kind == "session.ended"))
        .then_some(fired)
    })
    .unwrap_or_else(|| {
        panic!(
            "within {WAIT:?} the log of the order of the harness holds no refusal of the call: {:#?}",
            held(&first)
        )
    });
    let second = format!("{PLAYED}-2");
    let _ = play(
        &profile,
        &work,
        Case::RefusedByPerson,
        "reversed",
        &["--session-id", &second],
    );
    let alike = until(|| (held(&second) == fired).then_some(()));
    let reversed = held(&second);
    let stopped = daemon
        .stop(WAIT)
        .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
    assert!(!stopped.api_file_left, "{stopped:?}");
    assert!(
        alike.is_some(),
        "within {WAIT:?} the log of the other order holds {reversed:#?}, and that of the order of the harness {fired:#?}"
    );
}

/// A daemon of the binary's own code in a home of a test, served on a thread of the test until
/// its stop, with a port of the system kept for it and the clock and the randomness of a test, so
/// that two homes draw the same node and their logs name the same sessions. A daemon that starts
/// drains the spool of its home.
struct Served {
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    ended: mpsc::Receiver<io::Result<()>>,
}

impl Served {
    /// Starts and serves the daemon of `home`.
    fn start(home: &Path) -> Self {
        let at = Timestamp::from_unix_millis(AT_MS).expect("a time");
        keep_a_port_of_the_system(home, at).expect("a port is kept");
        let started = start(
            &Config {
                home: home.to_owned(),
                until_stdin_ends: false,
                detached: false,
                dev: None,
            },
            Arc::new(SimulatedClock::new(at)),
            Arc::new(SeededEntropy::new(7)),
            Diagnostics::new().0,
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let (stop, stops) = tokio::sync::oneshot::channel::<()>();
        let (served, ended) = mpsc::channel();
        thread::spawn(move || {
            let _ = served.send(serve_within(
                started,
                async move {
                    let _ = stops.await;
                },
                Bounds::DAEMON,
            ));
        });
        Self {
            stop: Some(stop),
            ended,
        }
    }

    /// Stops the daemon, and waits within [`WAIT`], a channel timeout, until it stopped.
    fn stop(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        self.ended
            .recv_timeout(WAIT)
            .unwrap_or_else(|why| panic!("the daemon did not stop: {why}"))
            .unwrap_or_else(|why| panic!("the daemon stopped badly: {why}"));
    }
}

/// The events of the log of the daemon of `home`, through the API, once its spool is empty and the
/// log holds `ends` ends of a session.
fn settled(home: &Path, ends: usize) -> Vec<Value> {
    until(|| {
        let drained = spool::waiting(home).is_ok_and(|hooks| hooks.is_empty());
        let log = logged(home);
        let ended = log
            .iter()
            .filter(|event| event["kind"] == "session.ended")
            .count();
        (drained && ended >= ends).then_some(log)
    })
    .unwrap_or_else(|| {
        panic!(
            "within {WAIT:?} the spool of {} is empty and the log holds {ends} ends",
            home.display()
        )
    })
}

/// The tree that the log `log` and the events of an import `imported` make together: the events of
/// the sessions, their turns, their steps, their agents, their runs, their requests to a model and
/// their permissions, without the readings of the status line. An event of the import whose id the
/// log or the import holds already is passed over, as the store holds an event of a keyed id once.
/// Each is without its id and its time, which the stamp of its hook or the line of its transcript
/// gives, in a sorted order. A reading of the status line that the daemon did not take is not kept
/// for it.
///
/// A meeting of a session (`session.met`) is left out where a start of the same session comes
/// after it, in the log or in the import that follows the log, as that start replaces it and the
/// tree of the store leaves nothing of it. A meeting that comes after a start of its session is
/// kept, so that a daemon that meets a session whose start it holds fails the test
/// ([`a_meeting_after_the_start_of_its_session_stays_in_the_tree`]). The harness runs its
/// status line as soon as it fired the start of a session, and does not wait for the hook of the
/// start, which setup writes `async`: so a daemon takes the first reading of the session before its
/// start or after it, and meets the session where the reading comes first
/// ([`a_reading_taken_before_the_start_leaves_the_tree_of_the_start_taken_first`]). A session that
/// the log and the import meet twice fails the test.
fn tree(log: &[Value], imported: Vec<Value>) -> Vec<String> {
    let mut ids: BTreeSet<String> = log.iter().map(|event| event["id"].to_string()).collect();
    let events: Vec<Value> = log
        .iter()
        .cloned()
        .chain(
            imported
                .into_iter()
                .filter(|event| ids.insert(event["id"].to_string())),
        )
        .collect();
    let sessions = |kind: &str| -> Vec<String> {
        events
            .iter()
            .filter(|event| event["kind"] == kind)
            .map(|event| event["session"].to_string())
            .collect()
    };
    let met = sessions("session.met");
    assert_eq!(
        met.iter().collect::<BTreeSet<_>>().len(),
        met.len(),
        "the log and the import meet each session once at most: {met:?}"
    );
    let started_after = |at: usize, session: &Value| {
        events[at + 1..]
            .iter()
            .any(|later| later["kind"] == "session.started" && later["session"] == *session)
    };
    let mut tree: Vec<String> = events
        .iter()
        .enumerate()
        .filter(|(at, event)| {
            let kind = event["kind"].as_str().unwrap_or("");
            let replaced = kind == "session.met" && started_after(*at, &event["session"]);
            kind != "session.status_read"
                && !replaced
                && [
                    "session.",
                    "turn.",
                    "step.",
                    "agent.",
                    "run.",
                    "model_request.",
                    "permission.",
                ]
                .iter()
                .any(|of| kind.starts_with(of))
        })
        .map(|(_, event)| {
            let mut event = event.clone();
            if let Some(fields) = event.as_object_mut() {
                fields.remove("id");
                fields.remove("at");
            }
            event.to_string()
        })
        .collect();
    tree.sort();
    tree
}

/// The node of the daemon that wrote the log `log`, which its first event names.
fn node_of(log: &[Value]) -> NodeId {
    serde_json::from_value(log.first().expect("the log holds an event")["node"].clone())
        .expect("the node of an event")
}

/// Takes into `taken` the starts of the sessions that the log `log` holds, as the tree of the
/// daemon knows them.
fn knows(taken: &Taken, log: &[Value]) {
    let mut started = taken.0.lock().unwrap_or_else(PoisonError::into_inner);
    for event in log
        .iter()
        .filter(|event| event["kind"] == "session.started")
    {
        started.insert(serde_json::from_value(event["session"].clone()).expect("a session"));
    }
}

/// The keeper of an import in the process of a test: the importer of transcripts of block B13
/// hands it each part, and it hands the part to the adapter of Claude Code as an input of the
/// source `transcript_import` in its context, as the keeper of the daemon hands a hook, and keeps
/// the events of each batch with the progress of the batch, as the log keeps them across a stop of
/// the daemon.
struct Imported<'a> {
    cx: Cx<'a>,
    batches: Vec<(Vec<Value>, Option<Value>)>,
}

impl Imported<'_> {
    /// The events of every batch, in their order.
    fn events(&self) -> Vec<Value> {
        self.batches
            .iter()
            .flat_map(|(events, _)| events.iter().cloned())
            .collect()
    }
}

impl Keep for Imported<'_> {
    fn stored(&mut self, kind: &str) -> io::Result<Vec<Value>> {
        assert_eq!(kind, "import.progressed");
        Ok(self
            .batches
            .iter()
            .filter_map(|(_, body)| body.clone())
            .collect())
    }

    fn take(&mut self, part: Part<'_>, progress: Progressing) -> io::Result<Observed> {
        let observed = ClaudeCode::observing()
            .observe(read_as_imported(part.bytes, part.resume), &self.cx)
            .map_err(|why| io::Error::other(format!("{why:?}")))?;
        let body = progress(&observed);
        let events = observed
            .events
            .iter()
            .map(|event| serde_json::to_value(event).expect("an event is JSON"))
            .collect();
        self.batches.push((events, body));
        Ok(observed)
    }
}

/// The transcript of the session `session` that the fake harness wrote in the folder of the
/// transcripts `projects`: the one file named after the session in a folder of it. The harness
/// names that folder after the folder of the session as its process finds it, which is the
/// physical path, as Claude Code does. On macOS the temporary folder `/var/folders` is a link to
/// `/private/var/folders`, so a name made from the path that the test gave the harness names
/// another folder there. The test fails where no such file stands, or more than one.
fn transcript_of(projects: &Path, session: &str) -> PathBuf {
    let name = format!("{session}.jsonl");
    let found: Vec<PathBuf> = std::fs::read_dir(projects)
        .unwrap_or_else(|why| {
            panic!(
                "the fake harness made no folder of the transcripts {}: {why}",
                projects.display()
            )
        })
        .map(|entry| {
            entry
                .expect("an entry of the folder of the transcripts reads")
                .path()
                .join(&name)
        })
        .filter(|path| path.is_file())
        .collect();
    match found.as_slice() {
        [one] => one.clone(),
        _ => panic!(
            "the fake harness wrote one transcript {name} under {}: {found:?}",
            projects.display()
        ),
    }
}

/// The input of the source `transcript_import` that holds `bytes`, after the part of `resume`.
fn read_as_imported<'a>(bytes: &'a [u8], resume: Option<&'a Resume>) -> Input<'a> {
    match resume {
        Some(resume) => Input::resumed(&Source::TranscriptImport, bytes, resume),
        None => Input::new(&Source::TranscriptImport, bytes),
    }
}

/// A context of the adapter of Claude Code in the process of a test, as the daemon of the log
/// `log` gives one: its node and the person of its home, which the actor of its events names, the
/// clock and the randomness of a test, and the starts of the sessions that `taken` knows.
fn context<'a>(
    log: &[Value],
    clock: &'a SimulatedClock,
    entropy: &'a SeededEntropy,
    taken: &'a Taken,
) -> Cx<'a> {
    let person: PersonId = log
        .iter()
        .find(|event| event["actor"]["kind"] == "person")
        .map(|event| serde_json::from_value(event["actor"]["person"].clone()))
        .expect("an event of the log names the person of the home")
        .expect("a person");
    Cx::new(node_of(log), clock, entropy, taken).with_person(Some(person))
}

/// A session whose daemon stops halfway, and the import of its transcript: the fake harness plays
/// the session while the daemon serves, and then its resume while no daemon runs, writing the
/// transcript of the session as Claude Code does. The shim keeps each hook of the resume in the
/// spool, and the next start of the daemon takes them. The importer of transcripts of block B13
/// runs as the part of the daemon would: it reads the start of the transcript while the daemon
/// serves, stops with it, and at its next start reads on from the progress that it kept. The tree
/// that the log and the import make together then holds what a daemon that ran throughout holds
/// with one reading of the whole transcript: the sessions, the turns, the agents and the runs of
/// both processes of the session, and the requests to a model and the mode of permissions that only
/// the transcript names. The status line posts no reading while the daemon is down, and no reading
/// is kept for it, so the readings are left out of what the two trees hold. Each daemon takes the
/// first reading of the session before its start or after it, and meets the session where the
/// reading comes first, so the meeting that a start replaces is left out as well ([`tree`]).
///
/// The daemon runs the importer as a part of its own, in `daemon/import.rs`, which ticks on the
/// timer of the daemon. So that the test says where each reading of the transcript ends, and waits
/// for no tick, it also runs the importer in its own process beside the daemon of the test, over
/// the folder of the transcripts of the profile on the list of the home, as
/// `hive import transcripts` puts it there, with a keeper that hands each part to the adapter of Claude
/// Code in the context that the daemon gives a hook: its node, the person of its home and the starts
/// that its log holds. The tree is the log and the events that the adapter gave of the import in the
/// process of the test, each of a keyed id once, as the store holds them, so what the part of the
/// daemon read as well counts once.
#[test]
fn with_the_daemon_stopped_mid_scenario_the_tree_is_complete_after_the_import() {
    let _turn = turn();
    let place = Home::new("mid-scenario").expect("a folder of the test");
    let work = made(place.folder().join("shop"));
    let start_flags = ["--session-id", PLAYED];
    let resume_flags = ["--resume", PLAYED];
    let at = Timestamp::from_unix_millis(AT_MS).expect("a time");

    let throughout = made(place.folder().join("throughout"));
    let served = Served::start(&throughout);
    let profile = set_up(
        Path::new(HIVE),
        place.folder().join("profile-1"),
        &throughout,
    );
    let _ = play_transcribed(&profile, &work, Case::Prompt, &start_flags);
    let _ = play_transcribed(&profile, &work, Case::Prompt, &resume_flags);
    let log = settled(&throughout, 2);
    served.stop();
    let transcript = transcript_of(&profile.join("projects"), PLAYED);
    let transcript = std::fs::read(&transcript).unwrap_or_else(|why| {
        panic!(
            "the fake harness wrote no transcript {}: {why}",
            transcript.display()
        )
    });
    let one_reading = {
        let (clock, entropy, taken) = (
            SimulatedClock::new(at),
            SeededEntropy::new(7),
            Taken::default(),
        );
        knows(&taken, &log);
        ClaudeCode::observing()
            .observe(
                read_as_imported(&transcript, None),
                &context(&log, &clock, &entropy, &taken),
            )
            .unwrap_or_else(|why| panic!("the adapter reads no transcript: {why:?}"))
            .events
            .iter()
            .map(|event| serde_json::to_value(event).expect("an event is JSON"))
            .collect()
    };
    let expected = tree(&log, one_reading);
    assert!(
        expected
            .iter()
            .any(|event| event.contains("\"session.resumed\"")),
        "the session is taken up again in the log: {expected:#?}"
    );
    let requests = |tree: &[String]| {
        tree.iter()
            .filter(|event| event.contains("\"model_request.completed\""))
            .count()
    };
    assert!(
        requests(&expected) >= 2,
        "the transcript names a request to a model in each process of the session: {expected:#?}"
    );
    assert!(
        expected
            .iter()
            .any(|event| event.contains("\"permission.mode_set\"")),
        "the transcript names the mode of permissions of the session: {expected:#?}"
    );

    let stopped = made(place.folder().join("stopped"));
    let served = Served::start(&stopped);
    let profile = set_up(Path::new(HIVE), place.folder().join("profile-2"), &stopped);
    assert!(
        folders::add(&stopped, HARNESS, &profile.join("projects"))
            .expect("the folder of the transcripts is listed"),
        "the folder of the transcripts is new to the list"
    );
    let _ = play_transcribed(&profile, &work, Case::Prompt, &start_flags);
    let log = settled(&stopped, 1);
    let (clock, entropy, taken) = (
        SimulatedClock::new(at),
        SeededEntropy::new(7),
        Taken::default(),
    );
    knows(&taken, &log);
    let mut kept = Imported {
        cx: context(&log, &clock, &entropy, &taken),
        batches: Vec::new(),
    };
    let mut importer = Importer::claude_code(&stopped, &mut kept)
        .unwrap_or_else(|why| panic!("the importer does not start: {why}"));
    let ticked = importer.tick(&mut kept);
    assert!(
        ticked.parts > 0 && ticked.said.is_empty(),
        "the importer reads the start of the transcript while the daemon serves: {ticked:?}"
    );
    let ticked = importer.stop(&mut kept);
    assert!(ticked.said.is_empty(), "{ticked:?}");
    served.stop();
    let _ = play_transcribed(&profile, &work, Case::Prompt, &resume_flags);
    let settings = Settings::of(&profile).expect("the settings of the profile read");
    let resumed = run_of(PLAYED, Start::Resumed, &work, &profile, Order::Harness);
    let hooks = Case::Prompt
        .points(&resumed)
        .iter()
        .filter(|fired| {
            !settings
                .handlers(fired.point, fired.matched.as_deref())
                .is_empty()
        })
        .count();
    assert_eq!(
        spool::waiting(&stopped).map(|spooled| spooled.len()).ok(),
        Some(hooks),
        "each hook of the resume waits in the spool"
    );
    let served = Served::start(&stopped);
    let log = settled(&stopped, 2);
    knows(&taken, &log);
    let mut importer = Importer::claude_code(&stopped, &mut kept)
        .unwrap_or_else(|why| panic!("the importer does not start again: {why}"));
    let mut ticks = 0;
    loop {
        let ticked = importer.tick(&mut kept);
        assert!(ticked.said.is_empty(), "{ticked:?}");
        if ticked.parts == 0 {
            break;
        }
        ticks += 1;
        assert!(
            ticks < 100,
            "the importer ends at the end of the transcript"
        );
    }
    let ticked = importer.stop(&mut kept);
    assert!(ticked.said.is_empty(), "{ticked:?}");
    served.stop();
    let got = tree(&log, kept.events());
    assert_eq!(
        got, expected,
        "the log after the start and the import hold the tree of the session that a daemon that ran throughout holds with one reading of the transcript"
    );
}

/// A reading of the status line that the daemon takes before the start of its session meets the
/// session (`session.met`), and the start that comes after it replaces the meeting: the tree that
/// [`tree`] gives is the one of a daemon that took the start first and met nobody. The harness
/// does not wait for the hook of the start, so each of the two daemons of
/// [`with_the_daemon_stopped_mid_scenario_the_tree_is_complete_after_the_import`] takes the start
/// and the first reading in an order of its own. Here each order is played by hand, into a daemon
/// of its own: the start of the case through the command that setup registers, as the harness
/// starts it, and its first reading through the status line in the process of the test, each once
/// the daemon took the one before it.
#[test]
fn a_reading_taken_before_the_start_leaves_the_tree_of_the_start_taken_first() {
    let _turn = turn();
    let place = Home::new("reading-first").expect("a folder of the test");
    let work = made(place.folder().join("shop"));
    let at = Timestamp::from_unix_millis(AT_MS).expect("a time");
    let played = |name: &str, reading_first: bool| -> Vec<Value> {
        let home = made(place.folder().join(name));
        let served = Served::start(&home);
        let profile = set_up(
            Path::new(HIVE),
            place.folder().join(format!("profile-{name}")),
            &home,
        );
        let settings = Settings::of(&profile).expect("the settings of the profile read");
        let run = run_of(PLAYED, Start::New, &work, &profile, Order::Harness);
        let beats = Case::Prompt.beats(&run);
        let start = beats
            .iter()
            .find_map(|beat| match beat {
                Beat::Fire(fired) if fired.point == "SessionStart" => Some(fired),
                _ => None,
            })
            .expect("the case starts its session");
        let reading = beats
            .iter()
            .find_map(|beat| match beat {
                Beat::Status { input, .. } => Some(input),
                _ => None,
            })
            .expect("the case runs its status line");
        let holds = |kind: &str| {
            until(|| {
                logged(&home)
                    .iter()
                    .any(|event| event["kind"] == kind)
                    .then_some(())
            })
            .unwrap_or_else(|| panic!("within {WAIT:?} the log of {name} holds a {kind}"));
        };
        let take_start = || {
            let hook = hook_of(&settings, &profile, &work, start)
                .expect("setup registers a hook at the start");
            let (code, _) = ran(hook, start.input.as_bytes());
            assert_eq!(code, Some(0), "the shim of the start ends with the code 0");
            holds("session.started");
        };
        let take_reading = || {
            let around = Around {
                shell: shell(git_bash(&|name| std::env::var_os(name), &Path::is_file)),
                stamp: Some(Stamp {
                    at,
                    seed: [0x5a; SEED_BYTES],
                }),
                wait: WAIT,
                hold: Hold::OnceMade,
                within: false,
            };
            let shown = show(
                &profile_key(&profile),
                Some(&home),
                &mut reading.as_bytes(),
                &mut Vec::new(),
                &around,
            );
            assert_eq!(shown.posted, Posted::Taken, "the daemon takes the reading");
            holds("session.status_read");
        };
        if reading_first {
            take_reading();
            take_start();
        } else {
            take_start();
            take_reading();
        }
        let log = logged(&home);
        served.stop();
        log
    };
    let start_first = played("start-first", false);
    let reading_first = played("reading-first", true);
    let met = |log: &[Value]| {
        log.iter()
            .filter(|event| event["kind"] == "session.met")
            .count()
    };
    assert_eq!(
        (met(&start_first), met(&reading_first)),
        (0, 1),
        "the daemon that took the reading first met the session, and the other met nobody"
    );
    assert_eq!(
        tree(&reading_first, Vec::new()),
        tree(&start_first, Vec::new()),
        "the start replaces the meeting in the tree, whichever of the two the daemon took first"
    );
}

/// A meeting of a session stays in the tree that [`tree`] gives where it comes after a start of
/// its session, in the log or in the import that follows the log, so that a daemon that meets a
/// session whose start it holds makes a tree of its own. A meeting that comes before the start is
/// left out, as the start replaces it.
#[test]
fn a_meeting_after_the_start_of_its_session_stays_in_the_tree() {
    let event = |id: &str, kind: &str| {
        serde_json::json!({
            "id": id,
            "at": "2026-01-01T00:00:00Z",
            "kind": kind,
            "session": "session-of-the-case",
        })
    };
    let started = || event("one", "session.started");
    let met = || event("two", "session.met");
    let whole = tree(&[started()], Vec::new());
    assert_eq!(
        tree(&[met(), started()], Vec::new()),
        whole,
        "the start that comes after a meeting in the log replaces it"
    );
    assert_eq!(
        tree(&[met()], vec![started()]),
        whole,
        "the start in the import, which follows the log, replaces a meeting in the log"
    );
    assert_ne!(
        tree(&[started(), met()], Vec::new()),
        whole,
        "a meeting after the start of its session in the log stays in the tree"
    );
    assert_ne!(
        tree(&[started()], vec![met()]),
        whole,
        "a meeting in the import after the start of its session in the log stays in the tree"
    );
}

/// The command of the hook that the settings of `profile` register at the point of `fired`, as
/// the fake harness starts it: the program and its words, in the folder `work`, with the
/// environment that the harness gives a hook. That is the variables of the system that a process
/// needs, the configuration folder, the variables `env` of the settings, which name the home of
/// Hive, and what the harness says to a hook, with this process as the harness. `None` where the
/// settings register no hook there.
fn hook_of(settings: &Settings, profile: &Path, work: &Path, fired: &Fired) -> Option<Command> {
    let handler = settings
        .handlers(fired.point, fired.matched.as_deref())
        .into_iter()
        .next()?;
    let launch = handler
        .command
        .as_ref()?
        .launch(&work.display().to_string(), &Shells::find())
        .unwrap_or_else(|why| panic!("the hook at {} does not start: {why}", fired.point));
    let input: Value = serde_json::from_str(&fired.input).expect("an input of the case");
    let mut command = Command::new(&launch.argv[0]);
    command
        .args(&launch.argv[1..])
        .current_dir(work)
        .env_clear();
    for name in SYSTEM {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
        .env(CONFIG_DIR, profile)
        .envs(&settings.env)
        .env(CLAUDECODE, "1")
        .env(
            SESSION_VAR,
            input["session_id"].as_str().unwrap_or_default(),
        )
        .env(PID, std::process::id().to_string())
        .env(PROJECT_DIR, work)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    Some(command)
}

/// The command of the hook of `fired` as [`hook_of`] gives it, run as the budget measures it: a
/// binary built with coverage measured writes the counts of its run into the null device at its
/// end, and not into a file of its own in the folder of the hook (the doc of the load test).
fn measured(settings: &Settings, profile: &Path, work: &Path, fired: &Fired) -> Option<Command> {
    let mut hook = hook_of(settings, profile, work, fired)?;
    hook.env(PROFILE_VAR, NOWHERE);
    Some(hook)
}

/// Whether the harness waits for the hook of the point named `point` (`HookPoint::waits`).
fn waits(point: &str) -> bool {
    HookPoint::named(point).is_some_and(HookPoint::waits)
}

/// The ends of a turn or of a call with hooks beside them, in the cases of the fake harness: each
/// beat in which the harness fires a point that it waits for side by side with other points that
/// the settings of `profile` hook, as the end of a turn and the points of a worker in the
/// background, or the `PermissionRequest` and the `Interrupt` of a call that the person refuses
/// (`hive_testkit::fake::claude::case`, Orders of arrival).
fn ends_beside(settings: &Settings, profile: &Path, work: &Path, run: &Run) -> Vec<Vec<Fired>> {
    Case::all()
        .flat_map(|case| case.beats(run))
        .filter_map(|beat| match beat {
            Beat::Together { fired, .. } => Some(fired),
            Beat::Fire(_) | Beat::Status { .. } | Beat::Trust | Beat::Gone | Beat::Teardown => None,
        })
        .map(|fired| {
            fired
                .into_iter()
                .filter(|one| hook_of(settings, profile, work, one).is_some())
                .collect::<Vec<_>>()
        })
        .filter(|fired| fired.len() > 1 && fired.iter().any(|one| waits(one.point)))
        .collect()
}

/// How long the process of the point that the harness waits for in `beat` took, from its start to
/// its end, on the real clock that the budget is about, while the processes of the other points of
/// the beat run beside it: each starts as `started` starts the process of its point, in the order
/// of the beat, and the harness waits for none but the one that it waits for. The budget starts
/// the hook of each point as it measures one ([`measured`]), and the floor an empty process in
/// the place of each ([`empty`]).
fn beside(beat: &[Fired], mut started: impl FnMut(&Fired) -> Command) -> Duration {
    let mut waited = None;
    let mut others = Vec::new();
    for fired in beat {
        let mut hook = started(fired);
        let deadline = Deadline::after(WAIT);
        let mut child = hook
            .spawn()
            .unwrap_or_else(|why| panic!("the process does not start: {why}"));
        let _ = child
            .stdin
            .take()
            .expect("an input")
            .write_all(fired.input.as_bytes());
        if waited.is_none() && waits(fired.point) {
            waited = Some((child, deadline));
        } else {
            others.push(child);
        }
    }
    let (child, deadline) = waited.expect("a point that the harness waits for");
    let ended = child.wait_with_output().expect("the process ends");
    let took = WAIT.saturating_sub(deadline.left());
    assert_eq!(
        ended.status.code(),
        Some(0),
        "the process ends with the code 0"
    );
    for other in others {
        let ended = other.wait_with_output().expect("the process ends");
        assert_eq!(
            ended.status.code(),
            Some(0),
            "the process ends with the code 0"
        );
    }
    took
}

/// The budget reads Hive's share of a hook and not the start of its process: a start of a process
/// that is slow for the hook and the empty process alike leaves a share within the budget though
/// the round trip is far over it, a hook that Hive makes slow fails, and a hook that hangs fails
/// the bound whatever its share. Where the test holds the bound alone, the slow hook passes and the
/// hook that hangs still fails. The times are invented, and no process runs.
#[test]
fn the_budget_holds_the_share_of_hive_and_not_the_start_of_a_process() {
    let ms = Duration::from_millis;
    // Each start of a process takes 200 to 299 ms, and Hive's share 10 to 19 ms.
    let slow_floor: Vec<_> = (0..100)
        .map(|n| (ms(200 + n + 10 + n % 10), ms(200 + n)))
        .collect();
    let share = Share::of(&slow_floor, EMPTY);
    assert!(
        share.hook[2] > BUDGET,
        "{}",
        share.said("a slow floor", 100)
    );
    assert_eq!(share.judged("a slow floor", Holds::Share), Ok(()));
    // Each start of a process takes 10 to 19 ms, and Hive's share 90 ms.
    let slow_hive: Vec<_> = (0..100)
        .map(|n| (ms(10 + n % 10 + 90), ms(10 + n % 10)))
        .collect();
    let slow_hive = Share::of(&slow_hive, EMPTY);
    let why = slow_hive
        .judged("a slow hook", Holds::Share)
        .expect_err("a hook that Hive makes slow fails");
    assert!(why.contains("over the budget"), "{why}");
    assert_eq!(slow_hive.judged("a slow hook", Holds::Bound), Ok(()));
    // Each start of a process takes 1.2 s, and Hive's share 10 ms.
    let hangs: Vec<_> = (0..100)
        .map(|n| (ms(1200 + n + 10), ms(1200 + n)))
        .collect();
    let hangs = Share::of(&hangs, EMPTY);
    for holds in [Holds::Share, Holds::Bound] {
        let why = hangs
            .judged("a hook that hangs", holds)
            .expect_err("a hook that hangs fails");
        assert!(why.contains("over the bound"), "{holds:?}: {why}");
    }
}

/// The share of a hook of the form `command` is held everywhere but on a runner that GitHub
/// hosts, of any system, and that of a hook of the form `http` everywhere but on a runner of
/// Windows that GitHub hosts: both are held where the variable is not set, as on a
/// person's machine, and where it names a runner that GitHub does not host.
#[test]
fn the_share_is_held_everywhere_but_on_a_runner_hosted_by_github() {
    use Hooked::{Command, Http};
    for (runner, windows, form, holds) in [
        (Some("github-hosted"), true, Command, Holds::Bound),
        (Some("github-hosted"), false, Command, Holds::Bound),
        (Some("github-hosted"), true, Http, Holds::Bound),
        (Some("github-hosted"), false, Http, Holds::Share),
        (None, true, Command, Holds::Share),
        (None, false, Command, Holds::Share),
        (None, true, Http, Holds::Share),
        (None, false, Http, Holds::Share),
        (Some("self-hosted"), true, Command, Holds::Share),
        (Some("self-hosted"), false, Command, Holds::Share),
        (Some("self-hosted"), true, Http, Holds::Share),
        (Some("self-hosted"), false, Http, Holds::Share),
        (Some(""), false, Command, Holds::Share),
        (Some("GitHub-hosted"), false, Command, Holds::Share),
        (Some("GitHub-hosted"), true, Http, Holds::Share),
    ] {
        assert_eq!(
            Holds::on(runner, windows, form),
            holds,
            "a hook of the form {form:?} under {RUNNER_ENVIRONMENT} {runner:?}, on Windows {windows}"
        );
    }
}

/// The load tests of this file, which nextest runs alone (`.config/nextest.toml`).
///
/// # Where the share is not held
///
/// On a runner that GitHub hosts, of any system, the test of a hook of the form `command` prints
/// Hive's share and holds the round trip within [`HANG`] alone ([`Holds`]), as the load test of the
/// daemon holds no budget on such a runner. On a runner of Windows that GitHub hosts the start of
/// an empty process stayed steady, about 7 ms at the 99th percentile, while the hook took 61 to 106
/// ms more than it at the 99th percentile over three tries of one run, with about 15 ms at the
/// median. On three runners of Linux that GitHub hosts (ubuntu-24.04), a sync of 4 KiB took 0.2 to
/// 0.3 ms at the median and 2 to 210 ms at the 99th percentile, at most 173 to 284 ms, and over six
/// rounds on each, three of them beside a stream of synced writes, where an empty process took
/// about 1 ms and no answer of the daemon waited for a sync (block B14), the hook went past the
/// budget at the 99th percentile in 6 rounds of 18 with the daemon up, in 6 at an end with hooks
/// beside it, and in 11 with no daemon. That tail follows the syncs of the disk of the runner,
/// which other workloads share: with no daemon the shim keeps each hook in the spool with four
/// syncs, and with the daemon up it does so for a hook that the daemon does not answer within its
/// wait. The share is held on a person's machine, a node and every runner that a person hosts, and
/// on a node with endpoint protection by the line of block B12 for the real nodes. On the runners
/// that GitHub hosts the nightly lane of budgets (block B23) keeps the share that this test prints
/// and does not hold it: this test prints no line `hive-budget`, so the trend of the budgets judges
/// nothing of it. The test knows a runner that GitHub hosts by the variable `RUNNER_ENVIRONMENT`,
/// which GitHub sets to `github-hosted` on such a runner, as the load test of the daemon does.
///
/// Hive's share of a hook of the form `http` is held within the budget on every runner but a
/// runner of Windows that GitHub hosts, those of Linux and macOS that GitHub hosts included. Such a hook
/// starts no process and makes no keep of the spool, so its round trip is the daemon's own path of an
/// answer, and its share is above that of a stand-in for the daemon ([`stand_in`]).
/// On those runners of Linux the round trip went past the budget at the 99th percentile in 12 rounds of 18, at
/// 92 to 266 ms, while each answer of a hook waited for a sync of the store, and in none, at 1 to
/// 42 ms, once none did (block B14). On a runner of Windows that GitHub hosts its test prints the
/// share and holds each round trip within [`HANG`] alone: the round trip was past the budget there
/// while each answer waited for a sync of the store.
mod load {
    use super::*;

    /// Hive's share of the round trip of a hook of the form `command`, the one that setup writes:
    /// within the budget at the 99th percentile over a hundred calls, and the round trip itself
    /// within [`HANG`]. On a runner that GitHub hosts, of any system, the share is printed and not
    /// held (the doc of the module). Each call is the hook that the settings that setup writes
    /// register at a point of a case of the fake harness, a call that the person allows, started as
    /// the fake harness starts it, with the input of that point. The hundred begin with the first
    /// hook of the test: setup and the daemon ran the binary before it, as setup runs it first on a
    /// node, so that no call reads a new binary from the disk. On a runner of CI the first call
    /// took 14.5 ms, and the next 12.0.
    ///
    /// The harness starts a process for each hook of this form, and the start of a process is the
    /// system's and not Hive's. On a node with endpoint protection an empty process took 66 ms at
    /// the 50th percentile and 127 ms at the 99th over a hundred calls, and on a runner of Windows
    /// hosted by GitHub the 99th percentile of the round trip ranged from 92 to 339 ms over three
    /// tries while its 50th stayed near 15 ms. So each call of a hook goes in turn with a start of
    /// the empty command of the system ([`empty`]), started as the hook is started and handed the
    /// same input, the hook first in one call and the empty process first in the next
    /// ([`in_turn`]), and the budget holds Hive's share of the two ([`Share::held`]): the
    /// difference of the two 99th percentiles, and not the 99th percentile of the differences of
    /// the calls. A pause of the machine slows one call in a hundred, the hook's or the empty
    /// process's, so the differences of the calls carry the pauses of both, while each 99th
    /// percentile takes its own and their difference takes the one from the other. On a Windows
    /// machine that other work kept busy, over six runs of the two cases that the test holds, the
    /// difference of the two 99th percentiles ranged from 0 to 130 ms and was within the budget in
    /// ten of the twelve, and the 99th percentile of the differences from 9 to 224 ms and within
    /// it in six. On Linux, where an empty process took about 1 ms, the two stayed within 0.6 ms of
    /// each other. The test prints both.
    ///
    /// The round trip itself is held to [`HANG`], far above the start of any process, so that a
    /// hook that hangs fails whatever the start of a process took beside it. A hook of the form
    /// `http` starts no process, and has a test of its own below.
    ///
    /// The binary that the checks of a change test is built with coverage measured (`cargo
    /// llvm-cov`), and such a binary writes the counts of its run into a file at its end: the file
    /// that `LLVM_PROFILE_FILE` names, and a file of its own in the folder in which it runs where
    /// its environment names none, as that of a hook does not. On a runner of Windows hosted by
    /// GitHub, the hooks of one run of this test wrote 354 to 373 such files of 1.9 MB, about
    /// 700 MB in twelve seconds, and the syncs of its disk stalled for 0.2 to 0.75 s every 1.3 to
    /// 1.4 s, with the daemon stopped as well. What synced in a stall waited for its end: the
    /// commit of the daemon's store, a keep of the spool, the end of a process. The 99th
    /// percentile rose to as much as 590 ms, where a call took 17 ms at the median. Those counts
    /// are no part of a hook of the binary that a person installs, so the hooks of this test and
    /// the empty processes beside them write them into the null device ([`measured`], [`empty`]):
    /// a binary built without coverage reads no such variable. The same runner then gave 25 ms at
    /// the 99th percentile with the daemon up and 24 ms at an end with hooks beside it, and no sync
    /// stalled. The counts of the code of the shim come from its other tests.
    ///
    /// The hook of a point that the harness waits for, fired beside other points whose hooks run
    /// at the same time, is held to the budget alike over a hundred calls: the ends of a turn and
    /// of a call in the cases of the fake harness (`ends_beside`). There the daemon takes the hooks
    /// of the spool from before the point first, and the shim waits longer for its answer. The
    /// empty processes in turn with them start as the same beat, an empty process in the place of
    /// each hook.
    ///
    /// The test holds the hooks with the daemon up, and prints the cost of a hook with the daemon
    /// down without holding it. With no daemon the shim keeps the hook in the spool
    /// (`spool::keep`). When the budget was first measured, the spool wrote a file for each hook
    /// and synced it and its folder to the disk, about 12 ms on the machine of the measure, so that
    /// a spooled hook cost 40 to 67 ms at the 99th percentile there on Windows and 75 ms on Linux.
    /// A hook that is spooled is one that the daemon could not take. Its cost is that of a node
    /// whose daemon is down, which `hive doctor` (block B22) reports, and the harness waits for it
    /// at four points alone, those that setup writes without `async`. A cheaper spool is the
    /// daemon's to weigh (block B14), and the nightly budgets (block B23) measure both. The node of
    /// the person's line runs the test again on a machine with endpoint protection.
    #[test]
    fn the_share_of_hive_in_a_hook_stays_within_fifty_ms_at_p99_over_100_calls() {
        let _turn = turn();
        let binary = PathBuf::from(HIVE);
        let mut daemon = Daemon::start(&binary, WAIT)
            .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let place = Home::new("budget").expect("a folder of the test");
        let work = made(place.folder().join("shop"));
        let profile = set_up(&binary, place.folder().join("profile"), daemon.home());
        let mut settings = Settings::of(&profile).expect("the settings of the profile read");
        let run = run_of(PLAYED, Start::New, &work, &profile, Order::Harness);
        let points: Vec<Fired> = Case::Allowed
            .points(&run)
            .into_iter()
            .filter(|fired| hook_of(&settings, &profile, &work, fired).is_some())
            .collect();
        let call = |settings: &Settings, n: usize| {
            let fired = &points[n % points.len()];
            let hook = measured(settings, &profile, &work, fired).expect("a hook of the point");
            timed(hook, fired.input.as_bytes())
        };
        let floor = |n: usize| timed(empty(&work), points[n % points.len()].input.as_bytes());
        // Setup and the daemon ran the binary before the first hook.
        let up = in_turn(CALLS, |n| call(&settings, n), floor);
        let ends = ends_beside(&settings, &profile, &work, &run);
        assert!(
            ends.iter()
                .any(|beat| beat.iter().any(|one| one.point == "Stop")),
            "an end of a turn with hooks beside it: {ends:#?}"
        );
        let at_ends = in_turn(
            CALLS,
            |n| {
                beside(&ends[n % ends.len()], |fired| {
                    measured(&settings, &profile, &work, fired).expect("a hook of the point")
                })
            },
            |n| beside(&ends[n % ends.len()], |_| empty(&work)),
        );
        assert!(
            logged(daemon.home())
                .iter()
                .any(|event| event["kind"] == "session.started"),
            "the daemon took the hooks"
        );
        let stopped = daemon
            .stop(WAIT)
            .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
        assert!(!stopped.api_file_left, "{stopped:?}");
        let nobody = Home::new("budget-nobody").expect("a home of the test");
        settings
            .env
            .insert(HOME_VAR.to_owned(), nobody.folder().display().to_string());
        // The hooks name the home of setup, which stands before the variable: they are pointed at
        // the home with no daemon as well.
        for group in settings.hooks.values_mut().flatten() {
            for handler in &mut group.hooks {
                let args = handler
                    .command
                    .as_mut()
                    .and_then(|command| command.args.as_mut());
                if let Some(args) = args
                    && let Some(at) = args.iter().position(|arg| arg == "--home")
                {
                    args[at + 1] = nobody.folder().display().to_string();
                }
            }
        }
        // The first hook with no daemon makes the folders of the spool.
        let _ = call(&settings, 0);
        let down = in_turn(CALLS, |n| call(&settings, n), floor);
        let spooled = spool::waiting(nobody.folder()).map_or(0, |hooks| hooks.len());
        assert_eq!(spooled, CALLS + 1, "each hook with no daemon is spooled");
        let here = Holds::here(Hooked::Command);
        if here == Holds::Bound {
            println!(
                "on a runner that GitHub hosts the share is printed, and the round trip is held within {HANG:?}"
            );
        }
        let mut over = Vec::new();
        for (case, calls, holds) in [
            ("no daemon", down, false),
            ("the daemon up", up, true),
            ("an end with hooks beside it, the daemon up", at_ends, true),
        ] {
            let share = Share::of(&calls, EMPTY);
            println!("{}", share.said(case, CALLS));
            if holds && let Err(why) = share.judged(case, here) {
                over.push(why);
            }
        }
        assert!(over.is_empty(), "{}", over.join("\n"));
    }

    /// A hook that Hive makes slow fails its share, while the start of an empty process in turn
    /// with it stays as it was. The shim hands each hook to a stand-in for the daemon of its home
    /// that holds the request unanswered for [`SLOW`] ([`slow_daemon`]), at a point that the
    /// harness waits for, where the shim waits up to a second for the answer, and then keeps the
    /// hook in the spool. The share of such a hook is over the budget, while its round trip stays
    /// far within [`HANG`]: the bound alone would not see it.
    #[test]
    fn a_hook_that_hive_makes_slow_fails_its_share_while_the_floor_holds() {
        let _turn = turn();
        let place = Home::new("budget-slow").expect("a folder of the test");
        let work = made(place.folder().join("shop"));
        let home = place.folder().join("home");
        slow_daemon(&home);
        let waited: Vec<Vec<u8>> = inputs()
            .into_iter()
            .filter(|input| {
                let input: Value = serde_json::from_slice(input).expect("an input");
                waits(input["hook_event_name"].as_str().unwrap_or_default())
            })
            .collect();
        assert!(!waited.is_empty(), "the session holds a point that waits");
        let hook = |n: usize| {
            let mut hook = shim(Path::new(HIVE), &home);
            hook.current_dir(&work).env(PROFILE_VAR, NOWHERE);
            timed(hook, &waited[n % waited.len()])
        };
        let floor = |n: usize| timed(empty(&work), &waited[n % waited.len()]);
        // The first hook makes the folders of the spool.
        let _ = hook(0);
        let share = Share::of(&in_turn(SLOW_CALLS, hook, floor), EMPTY);
        let case = format!("a daemon that holds each hook for {SLOW:?}");
        println!("{}", share.said(&case, SLOW_CALLS));
        assert!(
            share.hook[0] >= SLOW,
            "each hook waits for the slow daemon: {}",
            share.said(&case, SLOW_CALLS)
        );
        assert!(
            share.floor[0] < SLOW,
            "the start of an empty process is not slowed: {}",
            share.said(&case, SLOW_CALLS)
        );
        assert!(
            share.held() > BUDGET && share.judged(&case, Holds::Share).is_err(),
            "a hook that Hive makes slow fails its share: {}",
            share.said(&case, SLOW_CALLS)
        );
    }

    /// The request of the hook of the form `http` that the settings register at the point of
    /// `fired`: the address of its URL, and the head that the harness sends before the input, with
    /// the headers of the handler. `None` where the point has no such hook.
    fn http_of(settings: &Settings, fired: &Fired) -> Option<(SocketAddr, String)> {
        let handler = settings
            .handlers(fired.point, fired.matched.as_deref())
            .into_iter()
            .next()?;
        let http = handler.http.as_ref()?;
        let (authority, path) = http.url.strip_prefix("http://")?.split_once('/')?;
        let address: SocketAddr = authority.parse().ok()?;
        let mut head = format!(
            "POST /{path} HTTP/1.1\r\nHost: {authority}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
            fired.input.len()
        );
        for (name, value) in &http.headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        Some((address, head))
    }

    /// Where hooks of the form `http` are posted, each once the one before it is answered: over a
    /// connection that is kept for [`KEPT`] of them.
    struct Posts {
        address: SocketAddr,
        kept: Option<BufReader<TcpStream>>,
        posted: usize,
    }

    impl Posts {
        fn to(address: SocketAddr) -> Self {
            Self {
                address,
                kept: None,
                posted: 0,
            }
        }

        /// Posts `input` behind `head` and gives how long the round trip took on the real clock that the
        /// budget is about: from the connect, where a new connection is due, to the whole answer, which
        /// is `200`.
        fn post(&mut self, head: &str, input: &str) -> Duration {
            if self.posted.is_multiple_of(KEPT) {
                self.kept = None;
            }
            self.posted += 1;
            let hook = [head, input].concat();
            let deadline = Deadline::after(WAIT);
            let on = self.kept.get_or_insert_with(|| {
                let stream = TcpStream::connect(self.address)
                    .unwrap_or_else(|why| panic!("no connection for the hook: {why}"));
                stream.set_nodelay(true).expect("no delay");
                stream.set_read_timeout(Some(WAIT)).expect("a timeout");
                BufReader::new(stream)
            });
            on.get_mut()
                .write_all(hook.as_bytes())
                .unwrap_or_else(|why| panic!("the hook is not sent: {why}"));
            let (head, body) =
                message(on).unwrap_or_else(|why| panic!("the answer does not come whole: {why}"));
            let took = WAIT.saturating_sub(deadline.left());
            assert!(
                head.starts_with("HTTP/1.1 200"),
                "the hook is taken: {head}{}",
                String::from_utf8_lossy(&body)
            );
            took
        }

        /// Posts the input of `fired` as the harness posts a hook of the form `http`, with the head that
        /// the settings give it.
        fn posted(&mut self, settings: &Settings, fired: &Fired) -> Duration {
            let (_, head) = http_of(settings, fired).expect("a hook of the form http");
            self.post(&head, &fired.input)
        }
    }

    /// How long the points of `beat`, fired together, each over the connection of its place in `over`,
    /// took until each was answered: the harness waits for every hook of the form `http`.
    fn together(settings: &Settings, beat: &[Fired], over: &mut [Posts]) -> Duration {
        assert!(beat.len() <= over.len(), "a connection for each hook");
        thread::scope(|scope| {
            let posts: Vec<_> = beat
                .iter()
                .zip(over)
                .map(|(fired, over)| scope.spawn(move || over.posted(settings, fired)))
                .collect();
            posts
                .into_iter()
                .map(|post| post.join().expect("a post ends"))
                .max()
                .unwrap_or_default()
        })
    }

    /// Hive's share of the round trip of a hook of the form `http`, which the harness posts itself with
    /// no process and so with no start of a process beneath it: within [`BUDGET`] at the 99th percentile
    /// over [`HTTP_CALLS`] calls with the daemon up, and at the ends of a turn and of a call the hooks of
    /// that form of the points fired together there, each round trip within [`HANG`]. The end of a turn
    /// itself is a command, as every point that a rule can close is. On a runner of Windows that GitHub
    /// hosts the share is printed and not held, and on every other runner it is held, those of Linux and
    /// macOS that GitHub hosts included (the doc of the module). Each call posts the input of a point of
    /// a case of the fake harness to the URL that the settings name, with the headers of its handler and
    /// so the key of the daemon, as the fake harness posts it. The calls go over connections that are kept
    /// for [`KEPT`] of them.
    ///
    /// Each call goes in turn with the same request to a stand-in that holds nothing of Hive
    /// ([`stand_in`]), and the share is the difference of the two 99th percentiles, as that of the form
    /// `command` is. The daemon answers once the commit of the hook is written and waits for no sync. But
    /// where the hook before it left a sync of the journal running, the system may have the write of the
    /// commit wait for the end of it. On a machine of Linux with ext4 whose disk other work shares, calls
    /// took 30 ms and more in 3 of 100 rounds of 1,000. In the one of them that was measured inside the
    /// store, the disk took 28 to 172 ms for each sync over 0.7 s: a commit took 101 ms beside a sync of
    /// 172, and 45 beside one of 60, and nothing else of the daemon was slow. The stand-in took up to
    /// 56 ms there, and 2.5 at the most with no file to write. Of those calls, the 99th percentile of a
    /// hundred was past the budget 2 times in 1,000, and the share over 1,000 calls was 5 ms at the most.
    /// Over 400 calls the share was past it once in 150 rounds, while a gigabyte was written to that disk
    /// beside it. Over 1,000 calls it was 24 ms at the most in eight rounds beside such a gigabyte, and
    /// 16 ms in 100 rounds without one.
    ///
    /// On such a disk a daemon that syncs before it answers may be as slow as the stand-in, so no time tells
    /// the two apart. That an answer waits for no sync is held with the sync held open, by
    /// `a_job_handed_as_written_is_answered_with_no_sync_between_its_commit_and_its_answer` of the store
    /// and by `an_answer_that_holds_a_call_back_waits_for_no_sync` of the daemon.
    #[test]
    fn the_share_of_hive_in_a_hook_of_the_form_http_stays_within_fifty_ms_at_p99_over_1000_calls() {
        let _turn = turn();
        let mut daemon = Daemon::start(Path::new(HIVE), WAIT)
            .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
        let place = Home::new("budget-http").expect("a folder of the test");
        let work = made(place.folder().join("shop"));
        let profile = set_up_http(place.folder().join("profile"), daemon.home());
        let settings = Settings::of(&profile).expect("the settings of the profile read");
        let run = run_of(PLAYED, Start::New, &work, &profile, Order::Harness);
        let points: Vec<Fired> = Case::Allowed
            .points(&run)
            .into_iter()
            .filter(|fired| http_of(&settings, fired).is_some())
            .collect();
        assert!(!points.is_empty(), "the case holds hooks of the form http");
        // In the home, so on the disk of the journal of the daemon.
        let floor = stand_in(&daemon.home().join("stand-in"), |_| Duration::ZERO);
        let (daemons, _) = http_of(&settings, &points[0]).expect("a hook of the form http");
        let point = |n: usize| &points[n % points.len()];
        let (mut hive, mut beside) = (Posts::to(daemons), Posts::to(floor.address));
        let up = in_turn(
            HTTP_CALLS,
            |n| hive.posted(&settings, point(n)),
            |n| beside.posted(&settings, point(n)),
        );
        let ends: Vec<(bool, Vec<Fired>)> = Case::all()
            .flat_map(|case| case.beats(&run))
            .filter_map(|beat| match beat {
                Beat::Together { fired, .. } => Some(fired),
                _ => None,
            })
            .filter(|fired| fired.len() > 1 && fired.iter().any(|one| waits(one.point)))
            .map(|fired| {
                let of_a_turn = fired.iter().any(|one| one.point == "Stop");
                let posted: Vec<Fired> = fired
                    .into_iter()
                    .filter(|one| http_of(&settings, one).is_some())
                    .collect();
                (of_a_turn, posted)
            })
            .filter(|(_, posted)| !posted.is_empty())
            .collect();
        assert!(
            ends.iter().any(|(of_a_turn, _)| *of_a_turn),
            "an end of a turn with hooks of the form http beside it: {ends:#?}"
        );
        let ends: Vec<Vec<Fired>> = ends.into_iter().map(|(_, posted)| posted).collect();
        let end = |n: usize| &ends[n % ends.len()];
        let most = ends.iter().map(Vec::len).max().unwrap_or_default();
        let all = |address| -> Vec<Posts> { (0..most).map(|_| Posts::to(address)).collect() };
        let (mut hive, mut beside) = (all(daemons), all(floor.address));
        let at_ends = in_turn(
            HTTP_CALLS,
            |n| together(&settings, end(n), &mut hive),
            |n| together(&settings, end(n), &mut beside),
        );
        let stopped = daemon
            .stop(WAIT)
            .unwrap_or_else(|why| panic!("the daemon does not stop: {why}"));
        assert!(!stopped.api_file_left, "{stopped:?}");
        let here = Holds::here(Hooked::Http);
        let mut over = Vec::new();
        for (case, calls) in [
            ("the form http and the daemon up", up),
            ("the form http at an end with hooks beside it", at_ends),
        ] {
            let share = Share::of(&calls, STAND_IN);
            println!("{}", share.said(case, HTTP_CALLS));
            if share.hook[3] > HANG {
                over.push(format!(
                    "{case}: a round trip took {:?}, past {HANG:?}",
                    share.hook[3]
                ));
            }
            if let Err(why) = share.judged(case, here) {
                over.push(why);
            }
        }
        assert!(over.is_empty(), "{}", over.join("\n"));
    }

    /// Where the first hook of each connection is held for [`SLOW`], and no other, the share of the form
    /// `http` fails, while the stand-in in turn with it answers as before. The daemon that holds them is a
    /// second stand-in, to which one hook goes at a time, so the first of each connection is one in [`KEPT`].
    #[test]
    fn a_hook_of_the_form_http_that_is_held_fails_its_share_while_the_stand_in_answers() {
        let _turn = turn();
        let place = Home::new("budget-held").expect("a folder of the test");
        let floor = stand_in(&place.folder().join("floor"), |_| Duration::ZERO);
        let slow = stand_in(&place.folder().join("slow"), |n| {
            if n.is_multiple_of(KEPT) {
                SLOW
            } else {
                Duration::ZERO
            }
        });
        let input = "{}";
        let head = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", input.len());
        let (mut held, mut beside) = (Posts::to(slow.address), Posts::to(floor.address));
        let calls = in_turn(
            CALLS,
            |_| held.post(&head, input),
            |_| beside.post(&head, input),
        );
        let share = Share::of(&calls, STAND_IN);
        let case = format!("the first hook of each connection held for {SLOW:?}");
        println!("{}", share.said(&case, CALLS));
        let why = share
            .judged(&case, Holds::Share)
            .expect_err("a hook that is held fails its share");
        assert!(why.contains("over the budget"), "{why}");
        assert!(share.hook[0] < SLOW, "{}", share.said(&case, CALLS));
    }
}

/// The form of the command that setup writes runs from a binary whose path holds spaces and
/// letters outside ASCII, with no shell, as the fake harness runs the hooks of a profile that
/// that binary set up: each hook names that binary by its whole path, and the session reaches the
/// daemon, at once or, where the first start of a new copy of the binary outlasts the wait of the
/// shim, through the spool, which the daemon drains on its tick.
#[test]
fn the_exec_form_runs_from_a_path_with_spaces_and_non_ascii() {
    let _turn = turn();
    let place = Home::new("exec-form").expect("a folder of the test");
    let folder = made(place.folder().join("Prüfung des Bienenstocks"));
    let name = format!("hive ö{}", std::env::consts::EXE_SUFFIX);
    let binary = folder.join(name);
    std::fs::copy(HIVE, &binary).expect("the binary is copied");
    let daemon = Daemon::start(Path::new(HIVE), WAIT)
        .unwrap_or_else(|why| panic!("the daemon of the test does not start: {why}"));
    let work = made(place.folder().join("shop"));
    let profile = set_up(&binary, place.folder().join("profile"), daemon.home());
    let settings = Settings::of(&profile).expect("the settings of the profile read");
    let hooks: Vec<_> = settings
        .hooks
        .values()
        .flatten()
        .flat_map(|group| &group.hooks)
        .collect();
    assert!(!hooks.is_empty(), "{settings:#?}");
    for hook in hooks {
        let command = hook.command.as_ref().expect("a hook of the type command");
        assert_eq!(
            (Path::new(&command.command), command.args.as_deref()),
            (
                binary.as_path(),
                Some(
                    &[
                        "hook".to_owned(),
                        "claude-code".to_owned(),
                        "--home".to_owned(),
                        daemon.home().display().to_string()
                    ][..]
                )
            ),
            "each hook runs the binary that set the profile up, in the exec form, and names the \
             home of setup"
        );
    }
    let _ = play(
        &profile,
        &work,
        Case::Prompt,
        "harness",
        &["--session-id", PLAYED],
    );
    let ended = until(|| {
        logged(daemon.home())
            .iter()
            .any(|event| event["kind"] == "session.ended")
            .then_some(())
    });
    assert!(
        ended.is_some(),
        "the daemon took the session from its start to its end within {WAIT:?}"
    );
}

/// The shim stamps its input with the time at which the system made its process, and names the
/// process of the harness that the harness names to it: the binary does as the library does. That
/// the harness makes the processes of its hooks in the order of their points rests on the
/// recording of release 2.1.347, of the hooks as setup writes them, which shows it.
#[test]
fn the_shim_stamps_with_the_time_its_process_was_made_and_names_the_harness() {
    let _turn = turn();
    let home = Home::new("stamp").expect("a home of the test");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("the test binds a port");
    let port = listener.local_addr().expect("a port").port();
    hive::daemon::home::write_api_file(
        home.folder(),
        &hive_api::contract::door::ApiFile {
            api: hive_api::contract::MAJOR,
            port,
            token: hive_api::contract::door::Token::from_bytes([7; 32]),
            proof: hive_api::contract::proof::ProofKey::from_bytes([8; 32]),
        },
    )
    .expect("api.json is written");
    let mut command = shim(Path::new(HIVE), home.folder());
    command.env("CLAUDE_PID", "4242");
    let mut child = command
        .spawn()
        .unwrap_or_else(|why| panic!("the shim does not start: {why}"));
    // The shim waits for its input: the system says when it made the process meanwhile.
    let made = created(child.id()).expect("the system says when it made the shim");
    let _ = child
        .stdin
        .take()
        .expect("an input")
        .write_all(&inputs()[0]);
    let (stream, _) = listener.accept().expect("the shim connects");
    stream
        .set_read_timeout(Some(WAIT))
        .expect("a socket timeout");
    let mut head = Vec::new();
    let mut byte = [0];
    let mut stream = stream;
    while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
        head.push(byte[0]);
    }
    drop(stream);
    let head = String::from_utf8_lossy(&head).into_owned();
    let output = child.wait_with_output().expect("the shim ends");
    assert_eq!(output.status.code(), Some(0));
    let header = |name: &str| {
        head.split("\r\n")
            .find_map(|line| line.strip_prefix(&format!("{name}: ")))
            .map(str::to_owned)
    };
    let stamp = header(STAMP).unwrap_or_else(|| panic!("the request has a stamp: {head}"));
    let (at, _) = stamp.split_once('.').expect("a stamp of a time and a seed");
    let at: i64 = at.parse().expect("a time in milliseconds");
    // Linux keeps a tick since its start, which two processes reckon in milliseconds of Unix time
    // each from its own readings of the clock, between which a loaded machine may hold it.
    let within = if cfg!(target_os = "linux") { 20 } else { 0 };
    assert!(
        (at - made.unix_millis()).abs() <= within,
        "the stamp {at} is the time at which the system made the process of the shim, {}",
        made.unix_millis()
    );
    assert_eq!(header(HARNESS_PROCESS).as_deref(), Some("4242"));
}

/// The person's status line command of [`a_cancelled_status_line_leaves_no_child`], where this
/// binary runs as it: it writes the id of its process, and waits for its end, which nothing but
/// the end of the command that started it brings. In any other run it does nothing.
#[test]
fn a_status_line_child_of_the_test() {
    let Some(file) = std::env::var_os(CHILD_VAR) else {
        return;
    };
    std::fs::write(file, std::process::id().to_string()).expect("the id is written");
    let (_held, never) = mpsc::channel::<()>();
    let _ = never.recv();
}

/// A status line whose command the harness ends while the person's command runs leaves no process
/// of the person's command: on Windows the job of the child ends with the command, and elsewhere
/// the signal that ends the command ends the group of the child.
#[test]
fn a_cancelled_status_line_leaves_no_child() {
    let _turn = turn();
    let home = Home::new("cancel").expect("a home of the test");
    let key = "0123456789abcdef";
    let this = std::env::current_exe().expect("the path of this test");
    let this = this.to_string_lossy().replace('\\', "/");
    let words = "--exact a_status_line_child_of_the_test --nocapture --test-threads=1";
    let persons = match shell(git_bash(&|name| std::env::var_os(name), &Path::is_file)) {
        Shell::Sh | Shell::GitBash(_) => format!("'{this}' {words}"),
        Shell::PowerShell => format!("& '{this}' {words}"),
    };
    hive::setup::claude::record::write(
        &hive::setup::claude::OsFiles,
        &hive::setup::claude::record_folder(
            home.folder(),
            &hive_core::id::ProfileKey::try_from(key.to_owned()).expect("a key"),
        ),
        &hive_claude::setup::Record {
            before: Some(b"{}".to_vec()),
            after: b"{}".to_vec(),
            chained: Some(serde_json::to_vec(&persons).expect("a JSON string")),
            made: hive_claude::setup::Made::default(),
        },
    )
    .expect("the record is written");
    let id_file = home.folder().join("child");
    let mut status = Command::new(HIVE)
        .args(["statusline", "--profile", key])
        .env(HOME_VAR, home.folder())
        .env(CHILD_VAR, &id_file)
        .env_remove("CLAUDE_PID")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|why| panic!("the status line does not start: {why}"));
    let _ = status
        .stdin
        .take()
        .expect("an input")
        .write_all(br#"{"session_id":"one"}"#);
    let id: u32 = until(|| std::fs::read_to_string(&id_file).ok()?.trim().parse().ok())
        .unwrap_or_else(|| {
            let _ = cancel(&mut status);
            panic!("the person's command did not start within {WAIT:?}")
        });
    let child = process(id).expect("the person's command runs");
    cancel(&mut status).unwrap_or_else(|why| panic!("the status line does not end: {why}"));
    let _ = status.wait();
    let gone = until(|| (process(id) != Some(child)).then_some(()));
    if gone.is_none() {
        end_by_force(id);
        panic!("the person's command still runs {WAIT:?} after the harness ended the status line");
    }
}

/// Ends the status line as the harness does: on Windows its process ends, and elsewhere it is
/// asked to end by `SIGTERM`.
fn cancel(status: &mut Child) -> io::Result<()> {
    if cfg!(windows) {
        status.kill()
    } else {
        let ended = Command::new("kill")
            .args(["-TERM", &status.id().to_string()])
            .status()?;
        if ended.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("kill ended with {ended}")))
        }
    }
}

/// Ends the process `id` that a failed test left.
fn end_by_force(id: u32) {
    let id = id.to_string();
    let _ = if cfg!(windows) {
        Command::new("taskkill").args(["/F", "/PID", &id]).status()
    } else {
        Command::new("kill").args(["-KILL", &id]).status()
    };
}
