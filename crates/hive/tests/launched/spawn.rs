//! The daemon's spawn over keepers, as the control of Claude Code calls it, over the fake harness
//! and without the hub: a session started in a keeper outlives the spawn that started it, and a
//! spawn made again takes it up with no line lost; a session that ended while no spawn followed it
//! is read from its file; an end leaves no process of the tree, and is no end while a tree that a
//! killed keeper left runs, nor on Windows while a keeper whose backlog is full runs; a follower
//! that gives up says so in the log, without the token, and one whose keeper ended while its
//! follow was broken reads the rest of the stream from its file; the asks again are paced and
//! counted by the daemon's clock; a keeper that tells no reach within the wait, and one whose first
//! follow failed, is killed, and nothing of its session runs once the start gives its error.
//!
//! Each keeper is the helper of [`super::keeper`], which runs the keeper's function, as the
//! program runs it in its mode `keep`, or a fake keeper of this file ([`fake_keeper`]).

use std::io::{BufRead as _, BufReader, ErrorKind, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive::daemon::diagnostics::Diagnostics;
use hive::daemon::launched::keeper::{
    Ask, REACH, Reach, Record, STREAM, TREE, Tell, boot, start_of, write_tell,
};
use hive::daemon::launched::spawn::{AGAIN_PACE, Given, KeeperSpawn, seek};
use hive::daemon::sources::SystemClock;
use hive::sanitizer::allowed::AllowKey;
use hive::sanitizer::{Closed, Guarded, HomeSanitizer, Mark, VaultOf};
use hive_api::contract::proof::{Nonce, ProofKey};
use hive_claude::launch::env::{EnvPlan, EnvValue};
use hive_claude::launch::spawn::{Lines, Plan, Spawn};
use hive_core::clock::SimulatedClock;
use hive_core::id::ExternalId;
use hive_core::time::Timestamp;
use hive_registry::kinds::sanitizer::InForce;
use hive_testkit::fake::args::{DIALECT, HOME, VARIABLES};
use hive_testkit::fake::orphan::{Orphans, kill, runs};
use hive_testkit::fake::script::{Awaited, Step};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_vault::matcher::Matcher;

use super::keeper::{
    HANDLE, HELPER, HELPER_MOST, ONE_THREAD, PLANTED, ROLE, Vault, end_the_line_of_the_harness,
    waiting,
};
use super::tree::{SESSION, WAIT, gone, gone_within, installed, the_orphan};

/// The lines that a spawn gives, each with its byte, as the test hears them. The channel closes
/// as the follower that held them ends.
struct Heard(Mutex<Sender<(u64, Vec<u8>)>>);

impl Lines for Heard {
    fn line(&self, at: u64, line: &[u8]) {
        let _ = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send((at, line.to_vec()));
    }
}

/// What a spawn tells of a stream, in its order: each line, that nothing waits any more, and the end of
/// the reading.
struct InOrder(Mutex<Sender<String>>);

impl InOrder {
    fn tell(&self, what: String) {
        let told = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = told.send(what);
    }
}

impl Lines for InOrder {
    fn line(&self, _: u64, line: &[u8]) {
        self.tell(String::from_utf8_lossy(line).into_owned());
    }

    fn over(&self) {
        self.tell("over".into());
    }

    fn left(&self) {
        self.tell("left".into());
    }
}

/// Where the test hears the lines that a spawn gives, each with its byte.
type Hears = Receiver<(u64, Vec<u8>)>;

/// Lines to give a spawn, and where the test hears them.
fn heard() -> (Arc<dyn Lines>, Hears) {
    let (sender, receiver) = mpsc::channel();
    (Arc::new(Heard(Mutex::new(sender))), receiver)
}

/// The spawn of the daemon, whose keepers are the helper of this executable.
fn spawn() -> KeeperSpawn {
    spawn_as(HELPER)
}

/// The spawn of the daemon, whose keepers are the helper `name` of this executable.
fn spawn_as(name: &str) -> KeeperSpawn {
    KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        vec![
            name.into(),
            "--exact".into(),
            "--ignored".into(),
            ONE_THREAD.into(),
        ],
        Arc::new(SystemClock),
        Diagnostics::new().0,
    )
    .with_var(ROLE, "keep")
}

/// The environment of a session of the fake harness installed in `installed`: none of the kit's
/// variables that the test inherited, its home, and its own dialect.
fn env(installed: &Path) -> EnvPlan {
    EnvPlan {
        remove: VARIABLES.to_vec(),
        set: vec![
            (HOME, EnvValue::Path(installed.to_owned())),
            // The name of the dialect, which a value of a path carries as its text.
            (DIALECT, EnvValue::Path(PathBuf::from("native"))),
        ],
        ..EnvPlan::default()
    }
}

/// The plan of a session of the fake harness installed in `installed`.
fn plan(installed: &Path, home: &Home) -> Plan {
    Plan {
        program: hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}")),
        args: vec!["--session-id".into(), SESSION.into()],
        env: env(installed),
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("one"),
        session: ExternalId::from_reported(SESSION).expect("an id"),
    }
}

/// The variable of the fake keeper of this file: `silent` or `closed`.
const FAKE: &str = "HIVE_LAUNCHED_FAKE_KEEPER";

/// The variable that names the file into which the fake keeper writes its id.
const FAKE_ID: &str = "HIVE_LAUNCHED_FAKE_KEEPER_ID";

/// The variable that names the file into which it writes its reach, as a keeper does before it tells it.
const FAKE_REACH: &str = "HIVE_LAUNCHED_FAKE_KEEPER_REACH";

/// The name of the fake keeper in this executable.
const FAKE_HELPER: &str = "spawn::fake_keeper";

/// A program of the tests below that plays a keeper: it reads its spec to the end and writes its
/// id into the file that [`FAKE_ID`] names; then, as `closed`, it tells a reach whose port refuses
/// each connection, and as `silent` it tells none. It does not end by itself while its
/// test runs: it waits on a channel whose sender it holds. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn fake_keeper() {
    let Some(role) = std::env::var_os(FAKE) else {
        return;
    };
    let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
    if let Some(file) = std::env::var_os(FAKE_ID) {
        std::fs::write(file, std::process::id().to_string()).expect("the id is written");
    }
    if role == "closed" {
        end_the_line_of_the_harness();
        let reach = no_reach();
        if let Some(file) = std::env::var_os(FAKE_REACH) {
            let written = serde_json::to_vec(&reach).expect("JSON");
            std::fs::write(file, written).expect("the reach is written");
        }
        let mut output = std::io::stdout().lock();
        serde_json::to_writer(&mut output, &reach).expect("the reach is told");
        output
            .write_all(b"\n")
            .and_then(|()| output.flush())
            .expect("the reach is told");
    }
    let (_held, wait) = mpsc::channel::<()>();
    let _ = wait.recv_timeout(HELPER_MOST);
}

/// A spawn whose keepers are the fake keeper of this file as `role`, which writes its id into
/// `id`, and which waits five seconds for a reach.
fn fake_spawn(role: &str, id: &Path) -> KeeperSpawn {
    KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        vec![
            FAKE_HELPER.into(),
            "--exact".into(),
            "--ignored".into(),
            ONE_THREAD.into(),
        ],
        Arc::new(SystemClock),
        Diagnostics::new().0,
    )
    .with_var(FAKE, role)
    .with_var(FAKE_ID, id)
    .with_answer_wait(Duration::from_secs(10))
}

/// Whether the process `id` ended within ten seconds: a killed keeper ends at once, while the
/// fake keeper, left running, would end only after a minute, as the harness of the tests writes
/// on its closed output that it still runs.
fn gone_soon(id: u32) -> bool {
    let deadline = Deadline::after(Duration::from_secs(10));
    let (_open, pause) = mpsc::channel::<()>();
    loop {
        if runs(id) == Ok(false) {
            return true;
        }
        if deadline.passed() {
            return false;
        }
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
}

/// A program that plays a harness, which its keeper started as the leader of a group of its own and which runs until
/// it is ended.
fn a_harness() -> std::process::Child {
    let mut command = std::process::Command::new(
        std::env::current_exe().expect("the path of the test executable"),
    );
    command
        .args([FAKE_HELPER, "--exact", "--ignored", ONE_THREAD])
        .env(FAKE, "silent")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().expect("a program that runs")
}

/// The id that the fake keeper wrote into `file`.
fn fake_id(file: &Path) -> u32 {
    std::fs::read_to_string(file)
        .unwrap_or_else(|error| panic!("the fake keeper wrote no id within the wait: {error}"))
        .trim()
        .parse()
        .expect("an id")
}

/// A keeper that is late with its reach may have started the harness as the daemon gives it up: a harness that it
/// recorded is ended with it.
#[test]
fn a_keeper_that_tells_no_reach_within_the_wait_is_killed() {
    let home = Home::new("launched-spawn-silent").expect("a folder");
    let id = home.folder().join("keeper.id");
    let (lines, _heard) = heard();
    let plan = plan(home.folder(), &home);
    let mut harness = a_harness();
    let record = Record {
        harness: harness.id(),
        start: start_of(harness.id()),
        keeper_start: None,
        boot: boot(),
    };
    std::fs::create_dir_all(&plan.folder).expect("the folder of the session");
    std::fs::write(
        plan.folder.join(TREE),
        serde_json::to_vec(&record).expect("JSON"),
    )
    .expect("the record of the keeper");
    let started = fake_spawn("silent", &id).start(&plan, lines);
    // By its state: a process has ended a moment before the last of its threads lets it be waited for.
    let runs = !gone(harness.id());
    let _ = harness.kill().and_then(|()| harness.wait());
    assert!(
        !runs && !plan.folder.join(TREE).exists(),
        "the harness of a keeper that was killed runs on: look at keeper in crates/hive/src/daemon/launched/spawn.rs"
    );
    assert!(
        started
            .as_ref()
            .is_err_and(|error| error.kind() == ErrorKind::TimedOut),
        "a start whose keeper told no reach within the wait was not refused for it: {started:?}: look at reach_told in crates/hive/src/daemon/launched/spawn.rs"
    );
    let keeper = fake_id(&id);
    assert!(
        gone_soon(keeper),
        "a keeper that told no reach within the wait runs on ({keeper}): look at keeper in crates/hive/src/daemon/launched/spawn.rs"
    );
}

/// The log names the variables of the daemon that a session does not get, so that a person whose tool finds no
/// login in a session sees why.
#[test]
fn the_variables_that_a_session_does_not_get_are_named_in_the_log() {
    let home = Home::new("launched-spawn-left-out").expect("a folder");
    let (diagnostics, queue) = Diagnostics::new();
    let (said, says) = mpsc::channel();
    queue
        .write_to(Said(Mutex::new(said)))
        .expect("the writer of the log");
    let spawn = KeeperSpawn::new(
        home.folder().join("no-program"),
        Vec::new(),
        Arc::new(SystemClock),
        diagnostics,
    );
    let mut plan = plan(home.folder(), &home);
    plan.env.left_out = vec!["ORCHARD_KEY".into(), "ORCHARD_TOKEN".into()];
    let (lines, _heard) = heard();
    spawn
        .start(&plan, lines)
        .expect_err("a program that is not there starts");
    let line = says.recv_timeout(WAIT).expect("a line of the log");
    assert!(line.contains("ORCHARD_KEY, ORCHARD_TOKEN"), "{line}");
}

/// A keeper that hangs before it started anything is killed as well, and the reach that it wrote goes: nothing says then
/// that something of the session may run.
#[test]
fn a_start_whose_first_follow_failed_kills_its_keeper() {
    let home = Home::new("launched-spawn-unfollowed").expect("a folder");
    let id = home.folder().join("keeper.id");
    let (lines, _heard) = heard();
    let plan = plan(home.folder(), &home);
    std::fs::create_dir_all(&plan.folder).expect("the folder of the session");
    let started = fake_spawn("closed", &id)
        .with_var(FAKE_REACH, plan.folder.join(REACH))
        .start(&plan, lines);
    assert!(
        started.is_err(),
        "a start whose keeper's port refuses its first follow was taken for started: {started:?}"
    );
    let keeper = fake_id(&id);
    assert!(!plan.folder.join(REACH).exists(), "the reach stays");
    assert!(
        gone(keeper),
        "the keeper of a start whose first follow failed runs on ({keeper}): look at start in crates/hive/src/daemon/launched/spawn.rs"
    );
}

/// The variable that makes [`misheard_keeper`] play its part, and that names the file at whose sight the first
/// follow of its start fails.
pub(super) const MISHEARD: &str = "HIVE_LAUNCHED_MISHEARD";

/// The variable by which it takes the asks after that follow all the same, which names the folder of its session.
const HEARS_AFTER: &str = "HIVE_LAUNCHED_MISHEARD_HEARS";

/// The name of [`misheard_keeper`] among the tests of the executable.
pub(super) const MISHEARD_HELPER: &str = "spawn::misheard_keeper";

/// A program of the tests below: a real keeper, whose own word of where it is reached is not read, since it does
/// not begin a line. Once the file that its variable names is there, it says another reach, at which the first
/// follow of its start fails: so the test chooses the step at which the daemon gives the keeper up, as it does with
/// one that answers nothing in time. The port of that reach refuses every ask, or, where the other variable is set,
/// the first one alone. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn misheard_keeper() {
    let Some(goes) = std::env::var_os(MISHEARD).map(PathBuf::from) else {
        return;
    };
    let say = |words: &str| {
        let mut output = std::io::stdout().lock();
        let said = output.write_all(words.as_bytes());
        said.and_then(|()| output.flush()).expect("it is said");
    };
    say("its own word: ");
    std::thread::spawn(move || {
        let deadline = Deadline::after(HELPER_MOST);
        let (_open, pause) = mpsc::channel::<()>();
        while !goes.exists() && !deadline.passed() {
            let _ = pause.recv_timeout(Duration::from_millis(20));
        }
        let mut reach = no_reach();
        let mut takes = None;
        if let Some(folder) = std::env::var_os(HEARS_AFTER).map(PathBuf::from) {
            let own = std::fs::read(folder.join(REACH)).expect("its own reach");
            reach = serde_json::from_slice(&own).expect("a reach");
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
            let keeper = std::mem::replace(&mut reach.port, port_of(&listener));
            takes = Some((listener, keeper));
        }
        let told = serde_json::to_string(&reach).expect("JSON");
        say(&format!("\n{told}\n"));
        if let Some((listener, keeper)) = takes {
            let (mut first, _) = listener.accept().expect("the first follow");
            let mut nonce = String::new();
            let _ = BufReader::new(&first).read_line(&mut nonce);
            first.write_all(b"{}\n").expect("no proof");
            drop(first);
            let (asks, _) = listener.accept().expect("the end");
            let keeper = TcpStream::connect((Ipv4Addr::LOCALHOST, keeper)).expect("the keeper");
            std::thread::scope(|both| {
                both.spawn(|| std::io::copy(&mut &asks, &mut &keeper));
                both.spawn(|| std::io::copy(&mut &keeper, &mut &asks));
            });
        }
    });
    super::keeper::keeps();
}

/// The port of `listener`.
fn port_of(listener: &TcpListener) -> u16 {
    listener.local_addr().expect("the port").port()
}

/// A reach of this process at which nobody answers.
fn no_reach() -> Reach {
    Reach {
        port: NOBODYS,
        token: "d4".repeat(32),
        proof: ProofKey::from_bytes([0x3c; 32]),
        keeper: std::process::id(),
        since: Timestamp::MIN,
    }
}

/// The first follow of a start fails once its keeper recorded the harness, which runs with an orphan: nothing of them is
/// left once the start gives its error.
fn misheard(name: &str, hears_after: bool) {
    let home = Home::new(name).expect("a folder");
    let mut steps = waiting(true);
    // Out of the group of the harness, where only the keeper finds it.
    let new_session = hears_after && cfg!(target_os = "linux");
    steps[1] = Step::Orphan { new_session };
    let installed = installed(&home, steps);
    let orphans = Orphans::of(&installed);
    let goes = home.folder().join("goes");
    let plan = plan(&installed, &home);
    let folder = plan.folder.clone();
    let mut spawn = spawn_as(MISHEARD_HELPER).with_var(MISHEARD, &goes);
    if hears_after {
        spawn = spawn.with_var(HEARS_AFTER, &folder);
    }
    let (lines, _heard) = heard();
    let start = std::thread::spawn(move || spawn.start(&plan, lines));
    let orphan = the_orphan(&orphans);
    let read = |name| std::fs::read(folder.join(name)).expect("what the keeper wrote");
    let record: Record = serde_json::from_slice(&read(TREE)).expect("a record");
    let reach: Reach = serde_json::from_slice(&read(REACH)).expect("a reach");
    assert_eq!(runs(record.harness), Ok(true), "the harness does not run");
    std::fs::write(&goes, "").expect("the word of the test");
    let started = start.join().expect("the start gives back");
    assert!(started.is_err(), "it is taken for started: {started:?}");
    let left = [reach.keeper, record.harness, orphan];
    for (what, id) in ["keeper", "harness", "orphan"].iter().zip(left) {
        assert!(
            gone(id),
            "the {what} ({id}) runs on after its start failed: look at undone in crates/hive/src/daemon/launched/spawn.rs"
        );
    }
    for left in [REACH, TREE] {
        assert!(
            !folder.join(left).exists(),
            "{left} says that something of the session may run"
        );
    }
}

/// The first follow of a start fails while the harness runs, and the daemon ends the keeper, which does not answer.
/// Nothing of the session runs once the start gives its error, and nothing says that it may.
#[test]
fn a_keeper_that_is_ended_leaves_no_harness_that_runs() {
    misheard("launched-spawn-misheard", false);
}

/// The same where the keeper answers the end after all: it ends its whole tree, also what left the group of the harness.
#[test]
fn a_keeper_that_is_ended_and_still_answers_ends_its_whole_tree() {
    misheard("launched-spawn-misheard-first", true);
}

/// A program that no process runs before this is let go: whatever starts it waits, and the system says that it does.
#[cfg(target_os = "linux")]
#[allow(
    unsafe_code,
    reason = "fcntl with a lease and signal, the calls of Linux by which the opening of a file waits, which the standard library does not give"
)]
mod held {
    use std::fs::File;
    use std::os::fd::AsRawFd as _;
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;

    use hive_testkit::runner::process::Deadline;

    pub(super) struct Held(File);

    impl Held {
        /// Over `program`, asked for until `deadline`: the system refuses it for as long as a process that another test
        /// started as the program was written has it open.
        pub(super) fn over(program: &Path, deadline: Deadline) -> Self {
            // The system says with this signal that somebody waits, and it would end the tests.
            // SAFETY: the call sets the action of one signal to the system's own `SIG_IGN`.
            unsafe { libc::signal(libc::SIGIO, libc::SIG_IGN) };
            let file = File::open(program).expect("the program");
            let (_open, pause) = mpsc::channel::<()>();
            // SAFETY: the call takes the file, which is open, and a number.
            while unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLEASE, libc::F_WRLCK) } != 0 {
                let error = std::io::Error::last_os_error();
                let is_open = error.raw_os_error() == Some(libc::EAGAIN);
                assert!(is_open && !deadline.passed(), "{error}");
                let _ = pause.recv_timeout(Duration::from_millis(20));
            }
            Self(file)
        }

        /// Whether a process waits to run it.
        pub(super) fn is_waited_for(&self) -> bool {
            // SAFETY: as above.
            let lease = unsafe { libc::fcntl(self.0.as_raw_fd(), libc::F_GETLEASE) };
            lease != libc::F_WRLCK
        }
    }
}

/// The processes that run in the session `session` of the system, which is that of the keeper of this id.
#[cfg(target_os = "linux")]
fn in_the_session_of(session: u32) -> Vec<u32> {
    let all = std::fs::read_dir("/proc").expect("the processes").flatten();
    all.filter_map(|entry| {
        let id = entry.file_name().to_str()?.parse().ok()?;
        let text = std::fs::read_to_string(entry.path().join("stat")).ok()?;
        let (_, after) = text.rsplit_once(')')?;
        let fields: Vec<&str> = after.split_whitespace().collect();
        (fields[0] != "Z" && fields[3].parse() == Ok(session)).then_some(id)
    })
    .collect()
}

/// The first follow of a start fails as its keeper starts the harness: the process is there and does not run its
/// program yet. The daemon ends the keeper, and nothing of the session is there once the start gives its error.
#[cfg(target_os = "linux")]
#[test]
fn a_keeper_that_is_ended_as_it_starts_the_harness_leaves_no_process() {
    let home = Home::new("launched-spawn-as-it-starts").expect("a folder");
    let installed = installed(&home, waiting(false));
    let goes = home.folder().join("goes");
    let mut plan = plan(&installed, &home);
    let program = home.folder().join("fake");
    std::fs::copy(&plan.program, &program).expect("the program of the harness");
    plan.program.clone_from(&program);
    let folder = plan.folder.clone();
    let deadline = Deadline::after(WAIT);
    let held = held::Held::over(&program, deadline);
    let spawn = spawn_as(MISHEARD_HELPER).with_var(MISHEARD, &goes);
    let (lines, _heard) = heard();
    let start = std::thread::spawn(move || spawn.start(&plan, lines));
    let (_open, pause) = mpsc::channel::<()>();
    while !held.is_waited_for() {
        assert!(!deadline.passed(), "nothing starts the harness");
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    let reach = std::fs::read(folder.join(REACH)).expect("the reach of the keeper");
    let reach: Reach = serde_json::from_slice(&reach).expect("a reach");
    std::fs::write(&goes, "").expect("the word of the test");
    let started = start.join().expect("the start gives back");
    assert!(started.is_err(), "it is taken for started: {started:?}");
    assert_eq!(
        in_the_session_of(reach.keeper),
        Vec::<u32>::new(),
        "a harness is left without its keeper, with a record: {}",
        folder.join(TREE).exists()
    );
    for left in [REACH, TREE] {
        assert!(!folder.join(left).exists(), "{left} stays");
    }
    drop(held);
}

/// The next `count` lines heard.
fn next(heard: &Hears, count: usize) -> Vec<(u64, Vec<u8>)> {
    (0..count)
        .map(|_| {
            heard
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| panic!("no line came within {WAIT:?}"))
        })
        .collect()
}

/// Every line heard until the follower ends.
fn to_the_end(heard: &Hears) -> Vec<(u64, Vec<u8>)> {
    let mut lines = Vec::new();
    loop {
        match heard.recv_timeout(WAIT) {
            Ok(line) => lines.push(line),
            Err(mpsc::RecvTimeoutError::Disconnected) => return lines,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                panic!("the follower did not end within {WAIT:?}")
            }
        }
    }
}

/// The lines of the stream's file in `folder`, each with its byte.
fn file_lines(folder: &Path) -> Vec<(u64, Vec<u8>)> {
    let bytes = std::fs::read(folder.join(STREAM)).expect("the stream's file");
    let mut at = 0;
    let mut lines = Vec::new();
    for line in bytes.split_inclusive(|&byte| byte == b'\n') {
        let text = line.strip_suffix(b"\n").unwrap_or(line);
        lines.push((at, text.to_vec()));
        at += line.len() as u64;
    }
    lines
}

/// Whether `file` is gone within [`WAIT`].
fn removed_within(file: &Path) -> bool {
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    loop {
        if !file.exists() {
            return true;
        }
        if deadline.passed() {
            return false;
        }
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
}

/// The line of the kit that follows a session up with this text.
fn follow_up(text: &str) -> String {
    serde_json::json!({ "follow_up": text }).to_string()
}

#[test]
fn a_session_outlives_its_spawn_and_a_spawn_made_again_loses_no_line_of_it() {
    let home = Home::new("launched-spawn-again").expect("a folder");
    let installed = installed(&home, waiting(false));
    let orphans = Orphans::of(&installed);
    let plan = plan(&installed, &home);
    let (lines, first) = heard();
    let process = spawn().start(&plan, lines).expect("the session starts");
    let before = next(&first, 3);
    // The daemon goes; a daemon that comes back makes its spawn again and takes the session up
    // from the start of its stream, as the control does.
    let (lines, again) = heard();
    spawn()
        .attach(&process, 0, lines)
        .expect("the session is taken up again");
    spawn()
        .send(&process, &follow_up("Pick the apples."))
        .expect("the follow-up is sent");
    let after = to_the_end(&again);
    assert_eq!(
        after[..before.len()],
        before[..],
        "the lines of the first turn are not given again as they were"
    );
    assert_eq!(
        after,
        file_lines(&plan.folder),
        "the lines taken up again are not the stream's file: a line was lost or given twice"
    );
    assert!(
        after
            .iter()
            .any(|(_, line)| String::from_utf8_lossy(line).contains("Pick the apples.")),
        "the follow-up did not reach the harness: look at send in crates/hive/src/daemon/launched/spawn.rs"
    );
    assert!(
        removed_within(&plan.folder.join(REACH)),
        "the keeper did not end with its harness"
    );
    spawn()
        .end(&process)
        .expect("an end of a session that ended is done");
    let ids = orphans.ids().unwrap_or_else(|why| panic!("{why}"));
    assert!(
        ids.iter().all(|&id| gone_within(id)),
        "an orphan of the session runs on after it ended"
    );
}

/// How often the harness of [`repeating`] repeats what it is told.
const TURNS: usize = 100;

/// The plan of a session whose harness repeats each follow-up, installed in `home`.
fn repeating(home: &Home) -> Plan {
    let mut steps = vec![Step::Start { resumed_from: None }];
    steps.extend((0..TURNS).map(|_| Step::Await(Awaited::FollowUp)));
    plan(&installed(home, steps), home)
}

/// Tells the session [`PLANTED`], and gives the line in which the harness repeats it, as it is stored.
fn repeated(process: &str, heard: &Hears) -> String {
    spawn()
        .send(process, &follow_up(&format!("Pick {PLANTED}.")))
        .expect("the follow-up is sent");
    loop {
        let (_, line) = heard.recv_timeout(WAIT).expect("the harness repeats it");
        let line = String::from_utf8(line).expect("a text");
        if line.contains("Pick ") {
            return line;
        }
    }
}

/// Whether the keeper masks [`PLANTED`] before the harness said it half as often as it can. It is told on a
/// thread of its own what to search by, so the value may stand in the first lines.
fn masks_soon(process: &str, heard: &Hears) -> bool {
    let (_open, pause) = mpsc::channel::<()>();
    (0..TURNS / 2).any(|_| {
        let _ = pause.recv_timeout(Duration::from_millis(20));
        let line = repeated(process, heard);
        line.contains(HANDLE) && !line.contains(PLANTED)
    })
}

/// The keeper of a session that is taken up again takes what the vault holds then: a value that came into it
/// while no daemon ran is masked in what the session writes from there on.
#[test]
fn a_session_that_is_taken_up_again_is_searched_by_what_the_vault_holds_now() {
    let home = Home::new("launched-spawn-seeks").expect("a folder");
    let plan = repeating(&home);
    let (lines, first) = heard();
    let process = spawn().start(&plan, lines).expect("the session starts");
    assert!(
        repeated(&process, &first).contains(PLANTED),
        "no vault guards it yet"
    );
    let guarding = HomeSanitizer::over(Box::new(Vault), Arc::new(SystemClock));
    let (lines, again) = heard();
    let from = std::fs::metadata(plan.folder.join(STREAM)).expect("the stream");
    let takes_up = spawn().with_sanitizer(guarding);
    takes_up
        .attach(&process, from.len(), lines)
        .expect("the session is taken up again");
    takes_up.seeks_again(&plan.folder);
    assert!(
        masks_soon(&process, &again),
        "the keeper goes on by what it was given at its start: look at seeks_again in crates/hive/src/daemon/launched/spawn.rs"
    );
    assert!(repeated(&process, &again).contains(HANDLE));
    spawn().end(&process).expect("the session ends");
}

/// A vault that guards nothing until its file is there, and then what [`Vault`] does.
struct Filled(PathBuf);

impl Guarded for Filled {
    /// The files of a home without a vault are another mark than none.
    fn mark(&self) -> Mark {
        if self.0.exists() {
            VaultOf("no-home".into()).mark()
        } else {
            Mark::default()
        }
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        if self.0.exists() {
            Vault.matcher()
        } else {
            Ok(Matcher::empty())
        }
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        Ok(false)
    }

    fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
        Ok(None)
    }
}

/// A value that comes into the vault while a session starts finds no keeper yet that could be told of it: the
/// start looks once more, and tells its own.
#[test]
fn a_value_that_comes_while_a_session_starts_is_masked_in_it() {
    let home = Home::new("launched-spawn-meanwhile").expect("a folder");
    let plan = repeating(&home);
    // The keeper makes this file, so it is there once what it searches by was put together.
    let filled = Filled(plan.folder.join(STREAM));
    let sanitizer = HomeSanitizer::over(Box::new(filled), Arc::new(SystemClock));
    let (lines, heard) = heard();
    let process = spawn()
        .with_sanitizer(sanitizer)
        .start(&plan, lines)
        .expect("the session starts");
    assert!(
        masks_soon(&process, &heard),
        "look at start in crates/hive/src/daemon/launched/spawn.rs"
    );
    spawn().end(&process).expect("the session ends");
}

/// What is handed to a keeper while the vault changes is not the last: another may have handed over the newer
/// before it, so the newer is handed over once more behind it.
#[test]
fn a_keeper_is_left_with_what_the_vault_holds_last() {
    let home = Home::new("launched-spawn-last").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the folder of the session");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x5a; 32]);
    let reach = Reach {
        port: listener
            .local_addr()
            .expect("the address of the port")
            .port(),
        token: "b3".repeat(32),
        proof: key.clone(),
        keeper: 41,
        since: Timestamp::MIN,
    };
    let text = serde_json::to_vec(&reach).expect("the reach as JSON");
    std::fs::write(folder.join(REACH), text).expect("the reach is written");
    let file = home.folder().join("filled");
    let sanitizer = HomeSanitizer::over(Box::new(Filled(file.clone())), Arc::new(SystemClock));
    let before = sanitizer.sought().expect("no vault is one that is read");
    let (asked, asks) = mpsc::channel();
    std::thread::spawn(move || {
        for (stream, _) in std::iter::from_fn(|| listener.accept().ok()) {
            let _ = stream.set_read_timeout(Some(WAIT));
            let Some(Ask::Seek { sought }) = ask_heard(&stream, &key) else {
                return;
            };
            // The vault changes after the first was handed over.
            let _ = std::fs::write(&file, "");
            let _ = asked.send(sought);
            let _ = write_tell(&mut &stream, &Tell::Seeks { gave_way: false }, &[]);
        }
    });
    seek(&folder, &sanitizer).expect("the keeper takes it");
    let handed: Vec<_> = asks.try_iter().collect();
    let after = sanitizer.sought().expect("the vault is read");
    assert!(before != after && handed == [before, after]);
}

/// While the file `sanitizer.toml` does not read, a value that comes into the vault goes to the keeper all the
/// same, and whoever hands it over learns that the rest is still to come.
#[test]
fn a_new_value_is_masked_while_the_file_of_the_home_does_not_read() {
    let home = Home::new("launched-spawn-unread").expect("a folder");
    let plan = repeating(&home);
    let file = home.folder().join("filled");
    let sanitizer = HomeSanitizer::over(Box::new(Filled(file.clone())), Arc::new(SystemClock));
    let (lines, heard) = heard();
    let process = spawn()
        .with_sanitizer(sanitizer.clone())
        .start(&plan, lines)
        .expect("the session starts");
    assert!(repeated(&process, &heard).contains(PLANTED));
    sanitizer.adds(InForce {
        unread: Some(3),
        ..InForce::default()
    });
    std::fs::write(&file, "").expect("the vault is filled");
    let why = seek(&plan.folder, &sanitizer).expect_err("the file does not read");
    let why = why.to_string();
    assert!(
        why.contains("the values of the vault alone") && why.contains("line 3"),
        "{why}"
    );
    let line = repeated(&process, &heard);
    assert!(
        line.contains(HANDLE) && !line.contains(PLANTED),
        "the value stands in the clear: look at seek in crates/hive/src/daemon/launched/spawn.rs"
    );
    sanitizer.adds(InForce::default());
    let taken = seek(&plan.folder, &sanitizer);
    assert!(matches!(taken, Ok(false)), "{taken:?}");
    spawn().end(&process).expect("the session ends");
}

/// While the vault cannot be read no session starts, since nobody could take its values out of what the
/// session writes: no keeper runs and no folder of the session is made.
#[test]
fn no_session_starts_while_the_vault_cannot_be_read() {
    struct Shut;

    impl Guarded for Shut {
        fn mark(&self) -> Mark {
            Mark::default()
        }

        fn matcher(&self) -> Result<Matcher, Closed> {
            Err(Closed("the store of the system does not answer".to_owned()))
        }

        fn keeps_a_short_one(&self) -> Result<bool, Closed> {
            Ok(false)
        }

        fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
            Ok(None)
        }
    }

    let home = Home::new("launched-spawn-shut").expect("a folder");
    let plan = plan(home.folder(), &home);
    let (lines, _heard) = heard();
    let shut = HomeSanitizer::over(Box::new(Shut), Arc::new(SystemClock));
    let refused = spawn()
        .with_sanitizer(shut)
        .start(&plan, lines)
        .expect_err("it starts");
    assert!(
        refused.to_string().contains("the vault cannot be read")
            && refused.to_string().contains("does not answer"),
        "{refused}"
    );
    assert!(!plan.folder.exists(), "something of the session was begun");
}

/// A launch that asked for a value, as for the key of its account, and was given none starts nothing. The error names
/// the variable, and no value of another one.
#[test]
fn no_session_starts_without_a_value_that_its_launch_asked_for() {
    let home = Home::new("launched-spawn-lacks").expect("a folder");
    let mut plan = plan(home.folder(), &home);
    let other = "planted-orchard-3e07";
    plan.env
        .set
        .push(("ORCHARD_KEY", EnvValue::Key(other.into())));
    plan.env.asked = vec!["ORCHARD_KEY", "ORCHARD_SECOND"];
    let (lines, _heard) = heard();
    let refused = spawn().start(&plan, lines).expect_err("it starts");
    let refused = refused.to_string();
    assert!(refused.contains("a value of ORCHARD_SECOND"), "{refused}");
    assert!(!refused.contains(other), "the error holds a value");
    assert!(!plan.folder.exists(), "something of the session was begun");
}

/// A spawn that is given no sanitizer takes the vault of the home in which the session stands, here one of
/// which a part is left, and starts none that stands in no home.
#[test]
fn a_spawn_without_a_sanitizer_searches_by_the_vault_of_the_home() {
    let home = Home::new("launched-spawn-of-home").expect("a folder");
    let mut plan = plan(home.folder(), &home);
    let refused = |plan: &Plan| {
        let started = spawn().start(plan, heard().0);
        assert!(!plan.folder.exists(), "something of the session was begun");
        started.expect_err("it starts").to_string()
    };
    let vault = hive::vault::folder(home.folder());
    std::fs::create_dir_all(&vault).expect("the folder of the vault");
    std::fs::write(vault.join("known.json"), "").expect("a file of the vault");
    let why = refused(&plan);
    assert!(why.contains("the vault cannot be read"), "{why}");
    plan.folder = home.folder().join("elsewhere").join("one");
    let why = refused(&plan);
    assert!(why.contains("stands in no home"), "{why}");
}

#[test]
fn a_session_that_ended_while_no_spawn_followed_it_is_read_from_its_file() {
    let home = Home::new("launched-spawn-file").expect("a folder");
    let installed = installed(&home, waiting(false));
    let _orphans = Orphans::of(&installed);
    let plan = plan(&installed, &home);
    let (lines, first) = heard();
    let process = spawn().start(&plan, lines).expect("the session starts");
    let _ = next(&first, 1);
    drop(first);
    spawn()
        .send(&process, &follow_up("Pick the apples."))
        .expect("the follow-up is sent");
    assert!(
        removed_within(&plan.folder.join(REACH)),
        "the keeper did not end with its harness"
    );
    let (lines, again) = heard();
    let attached = spawn().attach(&process, 0, lines);
    assert_eq!(
        attached.map_err(|error| error.kind()),
        Err(std::io::ErrorKind::NotConnected),
        "a session whose keeper ended is taken up as if it ran"
    );
    assert_eq!(
        to_the_end(&again),
        file_lines(&plan.folder),
        "the lines of a session that ended are not given from its file: look at attach in crates/hive/src/daemon/launched/spawn.rs"
    );
}

#[test]
fn an_end_leaves_no_process_of_the_tree() {
    let home = Home::new("launched-spawn-end").expect("a folder");
    let installed = installed(&home, waiting(true));
    let orphans = Orphans::of(&installed);
    let plan = plan(&installed, &home);
    let (lines, heard) = heard();
    let process = spawn().start(&plan, lines).expect("the session starts");
    let orphan = the_orphan(&orphans);
    spawn().end(&process).expect("the session ends");
    assert!(
        gone(orphan),
        "the orphan ({orphan}) runs on after the end: look at end in crates/hive/src/daemon/launched/spawn.rs"
    );
    let _ = to_the_end(&heard);
    assert!(
        removed_within(&plan.folder.join(REACH)),
        "the keeper runs on after the end"
    );
}

#[test]
fn the_version_is_the_word_of_the_answer_that_reads_as_one() {
    let home = Home::new("launched-spawn-version").expect("a folder");
    let installed = installed(&home, waiting(false));
    let version = spawn()
        .version(
            &hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}")),
            &env(&installed),
        )
        .expect("the program answers");
    assert_eq!(version.as_deref(), Some("1.0.0"));
}

#[test]
fn a_keeper_that_closes_the_connection_unanswered_is_not_taken_for_ended() {
    // A port that closes each connection before a word, as a keeper whose places are all taken
    // does.
    not_taken_for_ended("launched-spawn-full", false);
}

#[test]
fn a_keeper_that_refuses_the_hello_is_not_taken_for_ended() {
    // A port that refuses each hello in place of its proof, as a keeper does where a nonce did not
    // come whole within its wait.
    not_taken_for_ended("launched-spawn-refused", true);
}

/// An end and a follow of a session whose keeper's port answers each connection with nothing, or
/// with a refusal of the hello where `refuses`, are no end of the session and no keeper gone.
fn not_taken_for_ended(name: &str, refuses: bool) {
    let home = Home::new(name).expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "c3".repeat(32),
        proof: ProofKey::from_bytes([0x5e; 32]),
        keeper: 41,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    std::fs::write(folder.join(STREAM), b"{\"type\":\"system\"}\n").expect("the stream is written");
    let closer = std::thread::spawn(move || {
        for _ in 0..64 {
            if let Ok((stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(WAIT));
                let _ = BufReader::new(&stream).read_line(&mut String::new());
                if refuses {
                    let refused = Tell::Refused {
                        why: "no nonce on the first line".into(),
                    };
                    let _ = write_tell(&mut &stream, &refused, &[]);
                }
            }
        }
    });
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let ended = spawn().end(&process);
    assert!(
        ended.is_err(),
        "an end that the keeper closed unanswered or refused was taken for a session that ended: look at end and gone in crates/hive/src/daemon/launched/spawn.rs"
    );
    let (lines, _heard) = heard();
    let attached = spawn().with_again_most(1_000).attach(&process, 0, lines);
    assert!(
        attached
            .as_ref()
            .is_err_and(|error| error.kind() != ErrorKind::NotConnected),
        "a follow that the keeper closed unanswered or refused was taken for a keeper that no longer runs: {attached:?}: look at attach in crates/hive/src/daemon/launched/spawn.rs"
    );
    // The port of the test closes connections on, and its thread ends with the test's process.
    drop(closer);
}

/// The ask of a connection to a keeper of the test that proves under `key`: the nonce answered
/// with its proof, then the token and the ask read.
pub(super) fn ask_heard(stream: &TcpStream, key: &ProofKey) -> Option<Ask> {
    let mut reader = BufReader::new(stream);
    let mut nonce = String::new();
    reader.read_line(&mut nonce).ok()?;
    let nonce = Nonce::read(nonce.trim())?;
    let proof = key.prove(&nonce);
    write_tell(&mut &*stream, &Tell::Proof { proof }, &[]).ok()?;
    let (mut token, mut ask) = (String::new(), String::new());
    reader.read_line(&mut token).ok()?;
    reader.read_line(&mut ask).ok()?;
    serde_json::from_str(&ask).ok()
}

#[test]
fn a_follow_that_the_keeper_closes_unanswered_asks_again_and_loses_no_line() {
    let home = Home::new("launched-spawn-again").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let mut stream = Vec::new();
    let mut lines = Vec::new();
    for count in 1..=4 {
        let line = format!("{{\"count\":{count}}}").into_bytes();
        let at = u64::try_from(stream.len()).expect("a length");
        stream.extend_from_slice(&line);
        stream.push(b'\n');
        lines.push((at, line));
    }
    std::fs::write(folder.join(STREAM), &stream).expect("the stream is written");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x44; 32]);
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "a7".repeat(32),
        proof: key.clone(),
        keeper: 41,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    // The keeper of the test gives the first two lines and lets the follower go, closes the next
    // three asks unanswered, as a keeper whose places are all taken does, and then gives the rest
    // from the byte asked and the end.
    let (asked, asks) = mpsc::channel();
    let told = lines.clone();
    let keeper = std::thread::spawn(move || {
        for each in 0..5 {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.set_read_timeout(Some(WAIT));
            if (1..=3).contains(&each) {
                let _ = BufReader::new(&stream).read_line(&mut String::new());
                continue;
            }
            let Some(Ask::Follow { from }) = ask_heard(&stream, &key) else {
                return;
            };
            let _ = asked.send(from);
            for (at, line) in told.iter().filter(|(at, _)| *at >= from) {
                if each == 0 && *at >= told[2].0 {
                    break;
                }
                let len = u64::try_from(line.len()).expect("a length");
                let _ = write_tell(&mut &stream, &Tell::Line { at: *at, len }, line);
            }
            if each == 4 {
                let _ = write_tell(&mut &stream, &Tell::Ended { code: Some(0) }, &[]);
            }
        }
    });
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let (given, heard) = heard();
    spawn()
        .attach(&process, 0, given)
        .expect("the follow is asked");
    assert_eq!(
        next(&heard, 4),
        lines,
        "the follow lost or repeated a line across the asks closed unanswered: look at follow and asked_again in crates/hive/src/daemon/launched/spawn.rs"
    );
    assert_eq!(asks.recv_timeout(WAIT), Ok(0));
    assert_eq!(
        asks.recv_timeout(WAIT),
        Ok(lines[2].0),
        "the follow was asked again from another byte than the one after its last line"
    );
    let _ = keeper.join();
}

/// The keeper of a session is gone, before the spawn takes the session up or while it follows. The lines
/// that are read from the stream's file then come after the word that nothing waits any more, and the reading
/// says that it ended.
#[test]
fn the_lines_of_a_session_whose_keeper_is_gone_come_as_those_of_one_that_waits_for_nothing() {
    for (follows, expected) in [
        (
            false,
            vec!["over", "{\"count\":1}", "{\"count\":2}", "left"],
        ),
        (true, vec!["{\"count\":1}", "over", "{\"count\":2}", "left"]),
    ] {
        let home = Home::new("launched-spawn-over").expect("a folder");
        let folder = home.folder().join("sessions").join("one");
        std::fs::create_dir_all(&folder).expect("the session's folder");
        std::fs::write(folder.join(STREAM), b"{\"count\":1}\n{\"count\":2}\n")
            .expect("the stream is written");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let key = ProofKey::from_bytes([0x2d; 32]);
        let reach = Reach {
            port: listener.local_addr().expect("the port's address").port(),
            token: "e5".repeat(32),
            proof: key.clone(),
            keeper: NO_PROCESS,
            since: Timestamp::MIN,
        };
        std::fs::write(
            folder.join(REACH),
            serde_json::to_vec(&reach).expect("the reach as JSON"),
        )
        .expect("the reach is written");
        // The keeper gives the first line to a spawn that follows, and its port closes before its connection.
        let (keeper, _held) = if follows {
            let keeper = std::thread::spawn(move || {
                let (stream, _) = listener.accept().ok()?;
                let _ = stream.set_read_timeout(Some(WAIT));
                if ask_heard(&stream, &key).is_some() {
                    let line = b"{\"count\":1}";
                    let len = u64::try_from(line.len()).expect("a length");
                    let _ = write_tell(&mut &stream, &Tell::Line { at: 0, len }, line);
                }
                closed(listener)
            });
            (Some(keeper), None)
        } else {
            (None, closed(listener))
        };
        let process = folder.to_str().expect("a folder of UTF-8").to_owned();
        let (sender, told) = mpsc::channel();
        let attached = spawn().with_again_most(1_000).attach(
            &process,
            0,
            Arc::new(InOrder(Mutex::new(sender))),
        );
        assert_eq!(attached.is_ok(), follows, "{attached:?}");
        let mut order = Vec::new();
        while order.last().is_none_or(|last| last != "left") {
            order.push(told.recv_timeout(WAIT).unwrap_or_else(|_| {
                panic!("no end of the reading is told after {order:?}: look at attach and follow in crates/hive/src/daemon/launched/spawn.rs")
            }));
        }
        assert_eq!(
            order, expected,
            "look at attach and follow in crates/hive/src/daemon/launched/spawn.rs"
        );
        if let Some(keeper) = keeper {
            let _ = keeper.join();
        }
    }
}

/// A sink of the daemon's log that hands each line to the test.
struct Said(Mutex<Sender<String>>);

impl std::io::Write for Said {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let _ = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send(String::from_utf8_lossy(bytes).into_owned());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_follower_that_the_keeper_keeps_out_past_its_bound_says_so_in_the_log() {
    kept_out("launched-spawn-out", false, "unanswered", 5);
}

/// A keeper that proves itself and then closes the follow without a word is asked again after pauses that grow:
/// at once, and after 100, 300, 700 and 1,000 milliseconds, which is the bound of the test.
#[test]
fn a_follower_whose_keeper_closes_each_follow_without_a_word_gives_up_at_its_bound() {
    kept_out("launched-spawn-mute", true, "without a word", 5);
}

/// A keeper of the test gives the follower one line and lets it go, and then closes each of its asks, after
/// its proof where it `proves`: the follower gives up within a second, after at most `most` asks, and says
/// `why` in the log.
fn kept_out(name: &str, proves: bool, why: &str, most: usize) {
    let home = Home::new(name).expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    std::fs::write(folder.join(STREAM), b"{\"count\":1}\n").expect("the stream is written");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x45; 32]);
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "b8".repeat(32),
        proof: key.clone(),
        keeper: 41,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    let asks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asks);
    let keeper = std::thread::spawn(move || {
        for each in 0..64 {
            let Ok((stream, _)) = listener.accept() else {
                return;
            };
            let _ = stream.set_read_timeout(Some(WAIT));
            if each > 0 {
                counted.fetch_add(1, Ordering::SeqCst);
                if proves {
                    let _ = ask_heard(&stream, &key);
                } else {
                    let _ = BufReader::new(&stream).read_line(&mut String::new());
                }
                continue;
            }
            if ask_heard(&stream, &key).is_some() {
                let _ = write_tell(
                    &mut &stream,
                    &Tell::Line { at: 0, len: 11 },
                    b"{\"count\":1}",
                );
            }
        }
    });
    let (diagnostics, queue) = Diagnostics::new();
    let (said, says) = mpsc::channel();
    queue
        .write_to(Said(Mutex::new(said)))
        .expect("the writer of the log");
    let spawn = KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        Vec::new(),
        Arc::new(SystemClock),
        diagnostics,
    )
    .with_again_most(1_000);
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let (given, heard) = heard();
    spawn
        .attach(&process, 0, given)
        .expect("the follow is asked");
    assert_eq!(next(&heard, 1), vec![(0, b"{\"count\":1}".to_vec())]);
    let line = says.recv_timeout(WAIT).unwrap_or_else(|_| {
        panic!("a follower that gave up said nothing in the log: look at follow in crates/hive/src/daemon/launched/spawn.rs")
    });
    said_without_the_token(&line, &process, &reach, why);
    let asks = asks.load(Ordering::SeqCst);
    assert!(
        (2..=most).contains(&asks),
        "the follower asked {asks} times within its bound, and not 2 to {most}: look at follow in crates/hive/src/daemon/launched/spawn.rs"
    );
    assert!(
        heard.recv_timeout(WAIT).is_err(),
        "a follower that gave up gave a line more"
    );
    drop(keeper);
}

/// Holds a line of the log of a follower that gave up: it names the session's folder `process`
/// and `why`, and no part of the token of `reach`.
fn said_without_the_token(line: &str, process: &str, reach: &Reach, why: &str) {
    assert!(
        line.contains(process) && line.contains("no more") && line.contains(why),
        "the log did not say which session is followed no more, and why ({why}): {line}"
    );
    assert!(
        !line.contains(&reach.token[..16]) && !line.contains(&reach.token[48..]),
        "the log holds the keeper's token: look at follow in crates/hive/src/daemon/launched/spawn.rs"
    );
}

#[test]
fn a_follower_whose_keeper_refuses_the_stream_says_so_in_the_log() {
    let refused = Tell::Refused {
        why: "the stream cannot be read".into(),
    };
    gives_up_and_says_so(
        "launched-spawn-refuses",
        Some(refused),
        "the stream cannot be read",
    );
}

#[test]
fn a_follower_whose_keeper_closed_its_port_says_so_in_the_log() {
    // The keeper's id is the test's process, which runs: on Windows a port that refuses is no
    // proof that the keeper is gone, and the follower gives up at its bound; on Linux and macOS it is, and the
    // follower reads the rest of the stream from its file, here no line more.
    let why = if cfg!(windows) {
        "asked for the stream again"
    } else {
        "read from its file"
    };
    gives_up_and_says_so("launched-spawn-closes", None, why);
}

#[test]
fn a_follower_whose_keeper_tells_no_line_says_so_in_the_log() {
    gives_up_and_says_so(
        "launched-spawn-sent",
        Some(Tell::Sent),
        "told Sent in place of a line",
    );
}

/// A keeper of the test gives the follower one line and lets it go, then tells `then` to the next
/// follow after its proof, or closes its port where there is none: the follower says in the log
/// that it follows the session no more, which session, and `why`, with no part of the token.
fn gives_up_and_says_so(name: &str, then: Option<Tell>, why: &str) {
    let home = Home::new(name).expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    std::fs::write(folder.join(STREAM), b"{\"count\":1}\n").expect("the stream is written");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x46; 32]);
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "0f1e2d3c4b5a6978".repeat(4),
        proof: key.clone(),
        keeper: std::process::id(),
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    let keeper = std::thread::spawn(move || {
        let (first, _) = listener.accept().ok()?;
        let _ = first.set_read_timeout(Some(WAIT));
        if ask_heard(&first, &key).is_some() {
            let line = Tell::Line { at: 0, len: 11 };
            let _ = write_tell(&mut &first, &line, b"{\"count\":1}");
        }
        let Some(then) = then else {
            return closed(listener);
        };
        drop(first);
        let (next, _) = listener.accept().ok()?;
        let _ = next.set_read_timeout(Some(WAIT));
        if ask_heard(&next, &key).is_some() {
            let _ = write_tell(&mut &next, &then, &[]);
        }
        None
    });
    let (diagnostics, queue) = Diagnostics::new();
    let (said, says) = mpsc::channel();
    queue
        .write_to(Said(Mutex::new(said)))
        .expect("the writer of the log");
    let spawn = KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        Vec::new(),
        Arc::new(SystemClock),
        diagnostics,
    )
    .with_again_most(1_000);
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let (given, heard) = heard();
    spawn
        .attach(&process, 0, given)
        .expect("the follow is asked");
    assert_eq!(next(&heard, 1), vec![(0, b"{\"count\":1}".to_vec())]);
    let line = says.recv_timeout(WAIT).unwrap_or_else(|_| {
        panic!("a follower that gave up said nothing in the log: look at follow in crates/hive/src/daemon/launched/spawn.rs")
    });
    said_without_the_token(&line, &process, &reach, why);
    let _ = keeper.join();
}

/// A follow for which the keeper has no place is asked again, and gets its lines once there is one.
/// Where there is none for as long as a follow is asked again, it is given up, and the log says so.
#[test]
fn a_follow_with_no_place_is_asked_again_until_its_bound() {
    const MOST: u64 = 1_000;
    let bound = MOST / AGAIN_PACE;
    for (full, given) in [(bound - 1, true), (u64::MAX, false)] {
        let home = Home::new("launched-spawn-place").expect("a folder");
        let folder = home.folder().join("sessions").join("one");
        std::fs::create_dir_all(&folder).expect("the session's folder");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let key = ProofKey::from_bytes([0x48; 32]);
        let reach = Reach {
            port: listener.local_addr().expect("the port's address").port(),
            token: "5e6f708192a3b4c5".repeat(4),
            proof: key.clone(),
            keeper: std::process::id(),
            since: Timestamp::MIN,
        };
        std::fs::write(
            folder.join(REACH),
            serde_json::to_vec(&reach).expect("the reach as JSON"),
        )
        .expect("the reach is written");
        // It ends with the test's process, where it still waits for an ask.
        std::thread::spawn(move || {
            let mut asked = 0;
            while let Ok((stream, _)) = listener.accept() {
                let _ = stream.set_read_timeout(Some(WAIT));
                if ask_heard(&stream, &key).is_none() {
                    continue;
                }
                asked += 1;
                if asked <= full {
                    let why = "every place is taken".into();
                    let _ = write_tell(&mut &stream, &Tell::NotYet { why }, &[]);
                    continue;
                }
                let line = Tell::Line { at: 0, len: 11 };
                let _ = write_tell(&mut &stream, &line, b"{\"count\":1}");
                let _ = write_tell(&mut &stream, &Tell::Ended { code: Some(0) }, &[]);
            }
        });
        let (diagnostics, queue) = Diagnostics::new();
        let (said, says) = mpsc::channel();
        queue
            .write_to(Said(Mutex::new(said)))
            .expect("the writer of the log");
        let spawn = KeeperSpawn::new(
            std::env::current_exe().expect("the path of the test executable"),
            Vec::new(),
            Arc::new(SystemClock),
            diagnostics,
        )
        .with_again_most(MOST);
        let process = folder.to_str().expect("a folder of UTF-8").to_owned();
        let (lines, heard) = heard();
        spawn
            .attach(&process, 0, lines)
            .expect("the follow is asked");
        if given {
            assert_eq!(next(&heard, 1), vec![(0, b"{\"count\":1}".to_vec())]);
        } else {
            let line = says
                .recv_timeout(WAIT)
                .expect("a follow that is given up is said");
            said_without_the_token(&line, &process, &reach, "gave the follow no place");
        }
    }
}

/// A keeper that left the output of the session, which a process outside of the tree holds, tells so
/// before the end: the daemon says it in its log and takes the end as one.
#[test]
fn an_output_that_was_left_is_said_in_the_log_and_the_end_is_taken() {
    let home = Home::new("launched-spawn-held").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x47; 32]);
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "4d5e6f7081920a1b".repeat(4),
        proof: key.clone(),
        keeper: std::process::id(),
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    let keeper = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("the follow");
        let _ = stream.set_read_timeout(Some(WAIT));
        ask_heard(&stream, &key).expect("the ask of the follow");
        let _ = write_tell(&mut &stream, &Tell::Held { waited: 10_000 }, &[]);
        let _ = write_tell(&mut &stream, &Tell::Ended { code: Some(0) }, &[]);
    });
    let (diagnostics, queue) = Diagnostics::new();
    let (said, says) = mpsc::channel();
    queue
        .write_to(Said(Mutex::new(said)))
        .expect("the writer of the log");
    let spawn = KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        Vec::new(),
        Arc::new(SystemClock),
        diagnostics,
    )
    .with_again_most(1_000);
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    spawn
        .attach(&process, 0, heard().0)
        .expect("the follow is asked");
    let line = says.recv_timeout(WAIT).expect("a line of the log");
    assert!(
        line.contains(&process) && line.contains("still held its output 10 seconds"),
        "the log did not say that the output was left: {line}"
    );
    assert!(
        says.recv_timeout(Duration::from_secs(2)).is_err(),
        "the end after it was not taken as one"
    );
    assert_eq!(
        spawn.given(&process),
        Some(Given::Whole),
        "the stream before the end was not taken as whole"
    );
    let _ = keeper.join();
}

/// An id that no process holds: Windows gives far smaller ones, and Linux and macOS read no id.
const NO_PROCESS: u32 = 4_000_000_000;

/// A port that refuses each connection. The system gives port 1 to nobody, while a port that was let go can be
/// another program's by now.
const NOBODYS: u16 = 1;

/// Closes the port of `listener`, which then refuses each connection. The connection that this makes to it and
/// gives keeps the port from every other program for as long as it is held.
fn closed(listener: TcpListener) -> Option<[TcpStream; 2]> {
    let there = TcpStream::connect(listener.local_addr().ok()?).ok()?;
    let (here, _) = listener.accept().ok()?;
    Some([there, here])
}

#[test]
fn a_follower_whose_keeper_ended_while_its_follow_was_broken_reads_the_rest_from_the_file() {
    let home = Home::new("launched-spawn-broken").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    std::fs::write(folder.join(STREAM), b"{\"count\":1}\n").expect("the stream is written");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x47; 32]);
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "5a69".repeat(16),
        proof: key.clone(),
        keeper: NO_PROCESS,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    // The keeper of the test gives the first line; then, while the connection of the follow is
    // broken, it keeps two lines more and ends: its reach goes and its port closes, and then the
    // connection.
    let (stream, gone) = (folder.join(STREAM), folder.join(REACH));
    let keeper = std::thread::spawn(move || {
        let (first, _) = listener.accept().ok()?;
        let _ = first.set_read_timeout(Some(WAIT));
        if ask_heard(&first, &key).is_some() {
            let line = Tell::Line { at: 0, len: 11 };
            let _ = write_tell(&mut &first, &line, b"{\"count\":1}");
        }
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&stream)
            .expect("the stream");
        file.write_all(b"{\"count\":2}\n{\"count\":3}\n")
            .expect("two lines more");
        drop(file);
        let _ = std::fs::remove_file(&gone);
        let held = closed(listener);
        drop(first);
        held
    });
    let (diagnostics, queue) = Diagnostics::new();
    let (said, says) = mpsc::channel();
    queue
        .write_to(Said(Mutex::new(said)))
        .expect("the writer of the log");
    let spawn = KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        Vec::new(),
        Arc::new(SystemClock),
        diagnostics,
    )
    .with_again_most(1_000);
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let (given, heard) = heard();
    spawn
        .attach(&process, 0, given)
        .expect("the follow is asked");
    assert_eq!(
        to_the_end(&heard),
        file_lines(&folder),
        "the lines that a keeper kept while the follow was broken were lost as it ended: look at follow in crates/hive/src/daemon/launched/spawn.rs"
    );
    assert_eq!(file_lines(&folder).len(), 3);
    let line = says.recv_timeout(WAIT).unwrap_or_else(|_| {
        panic!("a follower that read the rest from the file said nothing in the log: look at follow in crates/hive/src/daemon/launched/spawn.rs")
    });
    said_without_the_token(&line, &process, &reach, "read from its file");
    let _ = keeper.join();
}

/// A clock that the test moves by hand, and that counts how often it is read.
#[cfg(windows)]
struct Counted {
    clock: SimulatedClock,
    reads: AtomicUsize,
}

#[cfg(windows)]
impl hive_core::clock::Clock for Counted {
    fn now(&self) -> Timestamp {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.clock.now()
    }
}

/// The process of a keeper of the test, which is ended as this is dropped, whatever the test asserts.
#[cfg(windows)]
struct Runs(std::process::Child);

#[cfg(windows)]
impl Drop for Runs {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Windows closes the port of a killed keeper a moment before its process counts as ended. A follower that asks in that
/// moment does not give the session up: it asks again after its pace by the daemon's clock, finds the keeper ended then,
/// and gives the rest of the stream from its file. The keeper here is a port of the test and a process that runs until
/// the follower was refused.
#[cfg(windows)]
#[test]
fn a_follower_whose_keeper_closed_its_port_before_it_ended_reads_the_rest_from_the_file() {
    let home = Home::new("launched-spawn-half-gone").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let whole = b"{\"count\":1}\n{\"count\":2}\n";
    std::fs::write(folder.join(STREAM), whole).expect("the stream is written");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x48; 32]);
    let runs_still = Runs(a_harness());
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "6b7a".repeat(16),
        proof: key.clone(),
        keeper: runs_still.0.id(),
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    let keeper = std::thread::spawn(move || {
        let (first, _) = listener.accept().ok()?;
        let _ = first.set_read_timeout(Some(WAIT));
        if ask_heard(&first, &key).is_some() {
            let line = Tell::Line { at: 0, len: 11 };
            let _ = write_tell(&mut &first, &line, b"{\"count\":1}");
        }
        let held = closed(listener);
        drop(first);
        held
    });
    let (diagnostics, queue) = Diagnostics::new();
    let (said, says) = mpsc::channel();
    queue
        .write_to(Said(Mutex::new(said)))
        .expect("the writer of the log");
    let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
    let clock = Arc::new(Counted {
        clock: SimulatedClock::new(at),
        reads: AtomicUsize::new(0),
    });
    let spawn = KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        Vec::new(),
        Arc::clone(&clock) as Arc<dyn hive_core::clock::Clock>,
        diagnostics,
    )
    .with_again_most(1_000);
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let (given, heard) = heard();
    spawn
        .attach(&process, 0, given)
        .expect("the follow is asked");
    assert_eq!(next(&heard, 1), vec![(0, b"{\"count\":1}".to_vec())]);
    // The port refuses from here on. A follower that waits for its pace reads the clock over and over.
    let port = keeper.join().expect("the port of the keeper");
    let before = clock.reads.load(Ordering::SeqCst);
    let deadline = Deadline::after(WAIT);
    while clock.reads.load(Ordering::SeqCst) < before + 20 {
        let given_up = says.recv_timeout(Duration::from_millis(20));
        assert!(
            given_up.is_err() && !deadline.passed(),
            "a follower gave up a keeper whose process still ran as its port refused: {given_up:?}: look at follow in crates/hive/src/daemon/launched/spawn.rs"
        );
    }
    drop(runs_still);
    let pace = hive_core::time::Duration::from_millis(AGAIN_PACE).expect("a duration");
    clock.clock.advance(pace);
    let mut all = vec![(0, b"{\"count\":1}".to_vec())];
    all.extend(to_the_end(&heard));
    assert_eq!(all, file_lines(&folder), "the rest of the stream is lost");
    assert_eq!(spawn.given(&process), Some(Given::Whole));
    let line = says.recv_timeout(WAIT).expect("the log says it");
    said_without_the_token(&line, &process, &reach, "read from its file");
    drop(port);
}

#[test]
fn a_take_up_again_takes_a_refused_port_for_a_keeper_gone_on_windows_only_where_its_process_ended()
{
    let home = Home::new("launched-spawn-unread").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    std::fs::write(folder.join(STREAM), b"{\"count\":1}\n").expect("the stream is written");
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    // On Windows the id 0, which names no process that a check can open, and 4, the system's own
    // process, which runs and which an account may not be let open, are each taken for a keeper
    // that runs, so that the rule fails closed; an id that no process holds is a keeper gone. On
    // Linux and macOS a port that refuses says that no keeper listens.
    for (keeper, gone) in [(0, !cfg!(windows)), (4, !cfg!(windows)), (NO_PROCESS, true)] {
        let reach = Reach {
            port: NOBODYS,
            token: "d4".repeat(32),
            proof: ProofKey::from_bytes([0x3c; 32]),
            keeper,
            since: Timestamp::MIN,
        };
        std::fs::write(
            folder.join(REACH),
            serde_json::to_vec(&reach).expect("the reach as JSON"),
        )
        .expect("the reach is written");
        let (lines, heard) = heard();
        let attached = spawn().attach(&process, 0, lines);
        assert_eq!(
            attached
                .as_ref()
                .is_err_and(|error| error.kind() == ErrorKind::NotConnected),
            gone,
            "a take-up again of a session whose port refuses and whose keeper is the id {keeper} gave {attached:?}: look at attach and keeper_ended in crates/hive/src/daemon/launched/spawn.rs"
        );
        if gone {
            assert_eq!(next(&heard, 1), vec![(0, b"{\"count\":1}".to_vec())]);
        }
    }
}

/// Nobody takes the newer values for a session whose keeper is gone. That is done where its tree ended, since
/// nothing more is written, and an error where a process of it may run.
#[test]
fn the_values_for_a_session_whose_keeper_is_gone_are_refused_while_its_tree_may_run() {
    let home = Home::new("launched-spawn-no-keeper").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let reach = Reach {
        port: NOBODYS,
        token: "d4".repeat(32),
        proof: ProofKey::from_bytes([0x3c; 32]),
        keeper: NO_PROCESS,
        since: Timestamp::MIN,
    };
    let reach = serde_json::to_vec(&reach).expect("the reach as JSON");
    std::fs::write(folder.join(REACH), reach).expect("the reach is written");
    let guarding = HomeSanitizer::over(Box::new(Vault), Arc::new(SystemClock));
    let taken = seek(&folder, &guarding);
    assert!(matches!(taken, Ok(false)), "{taken:?}");
    std::fs::write(folder.join(TREE), b"{}").expect("the record of a tree");
    let why = seek(&folder, &guarding).expect_err("a process of the tree may run");
    assert!(why.to_string().contains("may still run"), "{why}");
}

#[test]
fn an_end_of_a_session_whose_keeper_was_killed_is_done_only_where_its_tree_ended() {
    let home = Home::new("launched-spawn-killed").expect("a folder");
    let installed = installed(&home, waiting(true));
    let orphans = Orphans::of(&installed);
    let plan = plan(&installed, &home);
    let (lines, first) = heard();
    let process = spawn().start(&plan, lines).expect("the session starts");
    let orphan = the_orphan(&orphans);
    let reach: Reach = serde_json::from_slice(
        &std::fs::read(plan.folder.join(REACH)).expect("the reach of the keeper"),
    )
    .expect("a reach");
    // The orphan may stand before the keeper has written a line of the stream: a line is heard once the
    // file holds it, and a keeper killed before that leaves none for the take-up again below.
    let _ = next(&first, 1);
    kill(reach.keeper);
    // Windows closes the port of a killed process a moment before the process counts as ended.
    assert!(
        gone_within(reach.keeper),
        "the keeper runs on after it was killed"
    );
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    while !TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port))
        .is_err_and(|error| error.kind() == ErrorKind::ConnectionRefused)
    {
        assert!(
            !deadline.passed(),
            "the port of a killed keeper did not close within {WAIT:?}"
        );
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    let error = spawn().end(&process).expect_err(
        "an end of a session whose killed keeper left the record of its tree was taken for done: look at ended_without_keeper in crates/hive/src/daemon/launched/spawn.rs",
    );
    assert!(error.to_string().contains(TREE), "{error}");
    if cfg!(not(windows)) {
        assert_eq!(
            runs(orphan),
            Ok(true),
            "the orphan of a killed keeper's tree no longer runs, which the end did not say"
        );
    }
    // The keeper's process ended, and a take-up again says so, with the lines of the file.
    let (lines, heard) = heard();
    let attached = spawn().attach(&process, 0, lines);
    assert!(
        attached
            .as_ref()
            .is_err_and(|error| error.kind() == ErrorKind::NotConnected),
        "a take-up again of a session whose keeper was killed did not say that it no longer runs: {attached:?}: look at attach and keeper_ended in crates/hive/src/daemon/launched/spawn.rs"
    );
    assert!(
        !to_the_end(&heard).is_empty(),
        "a take-up again of a session whose keeper was killed gave none of the lines of its file"
    );
}

/// On Windows a listener whose backlog is full refuses connections while it runs: an end and a
/// take-up again of a session whose keeper's process runs, with the record of its tree left, are
/// then no end and no keeper gone. The keeper here is a listener of the test that accepts nothing,
/// its process the test's own.
#[cfg(windows)]
#[test]
fn a_keeper_that_runs_and_refuses_connections_is_not_taken_for_gone() {
    let home = Home::new("launched-spawn-backlog").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    std::fs::write(folder.join(STREAM), b"{\"count\":1}\n").expect("the stream is written");
    std::fs::write(folder.join(TREE), b"{}").expect("the record is written");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "e5".repeat(32),
        proof: ProofKey::from_bytes([0x2a; 32]),
        keeper: std::process::id(),
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    let mut held = Vec::new();
    loop {
        match TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)) {
            Ok(stream) => held.push(stream),
            Err(error) if error.kind() == ErrorKind::ConnectionRefused => break,
            Err(error) => panic!("a connection to the listener failed: {error}"),
        }
        assert!(
            held.len() < 4096,
            "the backlog of the listener took 4096 connections and refused none"
        );
    }
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let error = spawn().end(&process).expect_err(
        "an end of a session whose keeper runs and refuses connections was taken for done: look at ended_without_keeper in crates/hive/src/daemon/launched/spawn.rs",
    );
    assert!(error.to_string().contains(TREE), "{error}");
    let (lines, _heard) = heard();
    let attached = spawn().attach(&process, 0, lines);
    assert!(
        attached
            .as_ref()
            .is_err_and(|error| error.kind() != ErrorKind::NotConnected),
        "a keeper that runs and refuses connections was taken for one that no longer runs: {attached:?}: look at attach in crates/hive/src/daemon/launched/spawn.rs"
    );
    drop(held);
}

#[test]
fn a_follower_paces_its_asks_again_by_the_daemons_clock_and_counts_them() {
    let home = Home::new("launched-spawn-pace").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    std::fs::write(folder.join(STREAM), b"{\"count\":1}\n").expect("the stream is written");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "c3".repeat(32),
        proof: ProofKey::from_bytes([0x5e; 32]),
        keeper: 41,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    // A port that closes each ask unanswered, as a keeper whose places are all taken does, and
    // counts them. Its thread ends with the test's process.
    let asks = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&asks);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            counted.fetch_add(1, Ordering::SeqCst);
            let _ = stream.set_read_timeout(Some(WAIT));
            let _ = BufReader::new(&stream).read_line(&mut String::new());
        }
    });
    let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
    let clock = Arc::new(SimulatedClock::new(at));
    let spawn = KeeperSpawn::new(
        std::env::current_exe().expect("the path of the test executable"),
        Vec::new(),
        Arc::clone(&clock) as Arc<dyn hive_core::clock::Clock>,
        Diagnostics::new().0,
    )
    .with_again_most(1_000);
    let process = folder.to_str().expect("a folder of UTF-8").to_owned();
    let (gave, given) = mpsc::channel();
    std::thread::spawn(move || {
        let (lines, _heard) = heard();
        let _ = gave.send(spawn.attach(&process, 0, lines));
    });
    let (_open, pause) = mpsc::channel::<()>();
    let reached = |count: usize| {
        let deadline = Deadline::after(WAIT);
        while asks.load(Ordering::SeqCst) < count {
            assert!(
                !deadline.passed(),
                "the follower asked {} times within {WAIT:?}, and not {count}",
                asks.load(Ordering::SeqCst)
            );
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
    };
    let pace = hive_core::time::Duration::from_millis(AGAIN_PACE).expect("a duration");
    reached(1);
    // No ask again while the daemon's clock stands, however long the real time.
    let _ = pause.recv_timeout(Duration::from_millis(400));
    assert_eq!(
        asks.load(Ordering::SeqCst),
        1,
        "the follower asked again before the daemon's clock passed its pace: look at paused in crates/hive/src/daemon/launched/spawn.rs"
    );
    // The clock moved a pace, and set back to where it stood, at each other look: a pause that the
    // follower began before the move ends at the move, and one that it began after it ends as the
    // clock is set back, while the clock never passes the follower's bound of a second.
    let ahead =
        Timestamp::from_unix_millis(1_790_000_000_000 + i64::try_from(AGAIN_PACE).expect("a pace"))
            .expect("a time");
    let deadline = Deadline::after(WAIT);
    let mut moved = false;
    while asks.load(Ordering::SeqCst) < 2 {
        assert!(
            !deadline.passed(),
            "the follower did not ask again within {WAIT:?} once the daemon's clock passed its pace: look at paused in crates/hive/src/daemon/launched/spawn.rs"
        );
        moved = !moved;
        clock.set(if moved { ahead } else { at });
        let _ = pause.recv_timeout(Duration::from_millis(10));
    }
    // The clock set back an hour: its bound by the clock is then an hour away, and the follower
    // gives up once it asked as many times as its bound holds paces, five. The clock is moved a
    // pace at each look, so that a follower that began its pause after the clock was set back
    // ends it all the same, and stays an hour before the first ask, so that only the count ends
    // the asks.
    clock.set(Timestamp::from_unix_millis(1_790_000_000_000 - 3_600_000).expect("a time"));
    for count in 3..=5 {
        let deadline = Deadline::after(WAIT);
        while asks.load(Ordering::SeqCst) < count {
            assert!(
                !deadline.passed(),
                "the follower asked {} times within {WAIT:?}, and not {count}",
                asks.load(Ordering::SeqCst)
            );
            clock.advance(pace);
            let _ = pause.recv_timeout(Duration::from_millis(10));
        }
    }
    let attached = given.recv_timeout(WAIT).unwrap_or_else(|_| {
        panic!("a follower whose clock was set back asked on past the count of its bound: look at asked_again in crates/hive/src/daemon/launched/spawn.rs")
    });
    assert!(
        attached
            .as_ref()
            .is_err_and(|error| error.kind() != ErrorKind::NotConnected),
        "{attached:?}"
    );
    assert_eq!(
        asks.load(Ordering::SeqCst),
        5,
        "the follower asked again past its count"
    );
}

/// A keeper that proves itself, reads the ask and closes the connection without an answer, as one
/// that ends as it is asked, leaves the ask unanswered: the part asks it again.
#[test]
fn an_ask_that_the_keeper_heard_and_closed_without_an_answer_is_unanswered() {
    let home = Home::new("launched-spawn-heard").expect("a folder");
    let folder = home.folder().join("sessions").join("one");
    std::fs::create_dir_all(&folder).expect("the session's folder");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let key = ProofKey::from_bytes([0x47; 32]);
    let reach = Reach {
        port: listener.local_addr().expect("the port's address").port(),
        token: "d4".repeat(32),
        proof: key.clone(),
        keeper: 41,
        since: Timestamp::MIN,
    };
    std::fs::write(
        folder.join(REACH),
        serde_json::to_vec(&reach).expect("the reach as JSON"),
    )
    .expect("the reach is written");
    let keeper = std::thread::spawn(move || {
        for stream in listener.incoming().take(2).flatten() {
            let _ = stream.set_read_timeout(Some(WAIT));
            assert!(ask_heard(&stream, &key).is_some(), "no ask came");
        }
    });
    let process = folder.to_str().expect("a folder of UTF-8");
    for answer in [
        spawn().send(process, &follow_up("Count them.")),
        spawn().end(process),
    ] {
        assert_eq!(
            answer.expect_err("nothing was answered").kind(),
            ErrorKind::ConnectionAborted,
            "look at answered in crates/hive/src/daemon/launched/spawn.rs"
        );
    }
    keeper.join().expect("both asks were heard");
}
