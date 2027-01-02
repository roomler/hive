//! The keeper of a launched session, as the mode `keep` runs it, over the fake harness and without
//! the hub: it keeps the stream whole, a daemon that comes back follows it from where it was and
//! loses no line, a line is sent to the harness, and an end leaves no process of the tree.
//!
//! A helper of this file ([`keeper`]) runs the keeper's function on its standard input, as the
//! program does in its mode `keep`; the test starts it without a console on Windows, as the daemon
//! starts a keeper, and is the daemon: it reads the keeper's reach and asks on its port.

use std::io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use hive::daemon::launched::keeper::{
    self, Ask, KeepSpec, REACH, Reach, Record, STREAM, TREE, Tell, read_tell, write_tell,
};
use hive::daemon::launched::tree::Bounds;
use hive::daemon::sources::SystemClock;
use hive::sanitizer::allowed::AllowKey;
use hive::sanitizer::keeping::Sought;
use hive::sanitizer::{Closed, Guarded, HomeSanitizer, Mark};
use hive_api::contract::proof::{Nonce, ProofKey};
use hive_core::clock::Clock;
use hive_core::handle::Handle;
use hive_core::id::ExternalId;
use hive_core::time::Timestamp;
use hive_testkit::fake::args::{DIALECT, HOME, VARIABLES};
use hive_testkit::fake::orphan::{Orphans, runs};
use hive_testkit::fake::script::{Awaited, Step};
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Deadline;
use hive_vault::matcher::{Known, MatchKey, Matcher};

use super::tree::{SESSION, WAIT, gone_within, installed};

/// The variable that makes [`keeper`] run the keeper's function.
pub(crate) const ROLE: &str = "HIVE_LAUNCHED_KEEPER";

/// The value of [`ROLE`] that makes [`keeper`] wait [`SHORT_HELLO`] for what comes before an ask.
const SHORT: &str = "short";

/// How long a keeper started as [`SHORT`] waits for everything before the ask of a connection.
const SHORT_HELLO: Duration = Duration::from_secs(3);

/// The value of [`ROLE`] that makes [`keeper`] run on one processor, on Windows.
const ONE: &str = "one";

/// The name of [`keeper`] among the tests of the executable.
pub(crate) const HELPER: &str = "keeper::keeper";

/// The word by which the harness of the tests runs a helper program on one thread, and so says
/// nothing of one that runs for more than a minute: the spawn closes the output of a keeper once it
/// read its reach, and the harness ends the program whose output takes no word.
pub(crate) const ONE_THREAD: &str = "--test-threads=1";

/// How long a helper keeper runs at the most: longer than any test, so that one whose failed test
/// could not end it, since it had put another port in the place of the keeper's, does not run on
/// for ever with the harness that it holds.
pub(crate) const HELPER_MOST: Duration = Duration::from_secs(20 * 60);

/// Ends the line on the standard output that the harness of the tests began with the name of the
/// helper, as it does on one thread ([`ONE_THREAD`]): the reach that a keeper tells is a line of its
/// own.
pub(crate) fn end_the_line_of_the_harness() {
    let mut output = std::io::stdout().lock();
    let _ = output.write_all(b"\n").and_then(|()| output.flush());
}

/// The variable that makes [`noisy`] play a harness that writes a line of megabytes.
const NOISY_ROLE: &str = "HIVE_LAUNCHED_NOISY";

/// The value of a vault of the tests, invented, and its handle.
pub(crate) const PLANTED: &str = "planted-value-of-the-vault";
pub(crate) const HANDLE: &str = "vault:shop/planted";

/// The name of [`noisy`] among the tests of the executable.
const NOISY: &str = "keeper::noisy";

/// The length of the long line of [`noisy`]: three mebibytes.
const LONG: usize = 3 * 1024 * 1024;

/// The long line of [`noisy`]: a string of JSON, since a keeper stores of any other line its length alone.
fn long_line() -> Vec<u8> {
    let mut line = vec![b'a'; LONG];
    line[0] = b'"';
    line[LONG - 1] = b'"';
    line
}

/// The short line of [`noisy`], which it writes after its long ones.
const SHORT_LINE: &[u8] = b"{\"short\":true}";

/// A program of the tests below, which runs the keeper's function on its standard input, as the
/// program does in its mode `keep`, and exits with its code. Without its variable it passes at
/// once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn keeper() {
    if std::env::var_os(ROLE).is_none() {
        return;
    }
    if std::env::var(ROLE).as_deref() == Ok(ONE) {
        on_one_processor();
    }
    end_the_line_of_the_harness();
    keeps();
}

/// Runs the function of the keeper on the standard input of this process, and exits with its code.
pub(crate) fn keeps() -> ! {
    keeps_over(
        keeper::standard_input().expect("the spec of the session comes on it"),
        Arc::new(SystemClock),
    )
}

/// The same over `input` and by `clock`.
pub(crate) fn keeps_over(input: impl std::io::Read, clock: Arc<dyn Clock>) -> ! {
    std::thread::spawn(|| {
        let (_held, wait) = mpsc::channel::<()>();
        let _ = wait.recv_timeout(HELPER_MOST);
        std::process::exit(1);
    });
    // The end of the tree waits on the clock of the system, as the daemon's keeper does: a grace
    // of two seconds, then twenty.
    let millis = |millis| hive_core::time::Duration::from_millis(millis).expect("a duration");
    let bounds = Bounds {
        grace: millis(2_000),
        hard: millis(20_000),
    };
    // It waits for what comes before an ask as the mode `keep` does, or briefly where it is asked.
    let hello = if std::env::var(ROLE).as_deref() == Ok(SHORT) {
        SHORT_HELLO
    } else {
        keeper::HELLO_WAIT
    };
    let code = keeper::run(input, clock, bounds, hello);
    std::process::exit(i32::from(code != ExitCode::SUCCESS));
}

/// Keeps this process, and each process that it starts after, on one of the processors on which it
/// may run, on Windows: its threads then take turns, as on a busy runner of the forge, which is
/// where the order in which they end shows.
#[cfg_attr(
    windows,
    allow(
        unsafe_code,
        reason = "the calls of Windows that read and set the processors of a process, which the standard library does not give"
    )
)]
fn on_one_processor() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, GetProcessAffinityMask, SetProcessAffinityMask,
        };
        let (mut allowed, mut system) = (0_usize, 0_usize);
        // SAFETY: the handle of this process needs no close, and both places are this function's.
        let read = unsafe {
            GetProcessAffinityMask(GetCurrentProcess(), &raw mut allowed, &raw mut system)
        };
        assert_ne!(read, 0, "{}", std::io::Error::last_os_error());
        // SAFETY: the handle of this process needs no close, and the mask is the lowest of the
        // processors on which it may run.
        let set =
            unsafe { SetProcessAffinityMask(GetCurrentProcess(), allowed.isolate_lowest_one()) };
        assert_ne!(set, 0, "{}", std::io::Error::last_os_error());
    }
}

/// The file in the folder of the harness that wakes the helper as `late`.
const WAKE: &str = "wake";

/// What the harness that plays `late` writes once the first bytes of a line reached it, which it then leaves
/// where they are until it is woken: a line longer than the pipe is under way from then on.
const BEGUN: &str = r#"{"begun":true}"#;

/// A program of the tests below, which plays a harness that writes a line of [`LONG`] bytes, or
/// sixteen as `many` and none as `quiet`, `deaf` or `late`, and a short one, and waits for the end of
/// its input, or as `deaf` reads none of it. As `leaky` it writes [`PLANTED`] first, on its output and
/// among its errors, each cut in two. As `late` it says once a line began to reach it ([`BEGUN`]),
/// reads it once the file [`WAKE`] is in its folder, and writes for each line how long it is and whether it
/// is of one letter alone. Without its variable it passes at once.
#[test]
#[ignore = "a helper program that the tests of this file start; it does nothing without its variable"]
fn noisy() {
    let Some(role) = std::env::var_os(NOISY_ROLE) else {
        return;
    };
    // What stands before the first line of the program on the same line would make it no JSON.
    end_the_line_of_the_harness();
    let mut output = std::io::stdout().lock();
    let mut long = long_line();
    long.push(b'\n');
    let longs = match role.to_str() {
        Some("many") => 16,
        Some("quiet" | "deaf" | "late" | "leaky") => 0,
        _ => 1,
    };
    if role == "leaky" {
        let (before, behind) = PLANTED.split_at(PLANTED.len() / 2);
        for part in ["{\"said\":\"", before, behind, "\"}\n"] {
            output.write_all(part.as_bytes()).expect("a part of a line");
            output.flush().expect("a part of a line");
        }
        for part in ["it does not open with ", before, behind, "\n"] {
            let mut errors = std::io::stderr().lock();
            errors
                .write_all(part.as_bytes())
                .expect("a part of the errors");
        }
    }
    for _ in 0..longs {
        output.write_all(&long).expect("the long line");
    }
    output
        .write_all(b"{\"short\":true}\n")
        .expect("the short line");
    output.flush().expect("the lines");
    drop(output);
    if role == "deaf" {
        let (_held, wait) = mpsc::channel::<()>();
        let _ = wait.recv_timeout(HELPER_MOST);
        return;
    }
    if role == "late" {
        let mut input = std::io::stdin().lock();
        input.fill_buf().expect("the first bytes of a line");
        println!("{BEGUN}");
        let (_held, pause) = mpsc::channel::<()>();
        while !Path::new(WAKE).exists() {
            let _ = pause.recv_timeout(Duration::from_millis(20));
        }
        for line in input.lines() {
            let line = line.expect("a line of text");
            let first = line.chars().next();
            let whole = line.chars().all(|letter| Some(letter) == first);
            println!(r#"{{"read":{},"whole":{whole}}}"#, line.len());
        }
        return;
    }
    let mut rest = String::new();
    while std::io::stdin()
        .read_line(&mut rest)
        .is_ok_and(|read| read > 0)
    {}
}

/// A keeper that a test started, killed as it is dropped, whatever the test asserts.
struct Started {
    child: Child,
    folder: PathBuf,
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Started {
    /// Starts the helper with `spec` on its standard input, which it closes, with no console on
    /// Windows, as the daemon starts a keeper.
    fn start(spec: &KeepSpec) -> Self {
        Self::start_as(spec, "keep")
    }

    /// Starts the helper as [`Started::start`] does, with `role` as the value of [`ROLE`].
    fn start_as(spec: &KeepSpec, role: &str) -> Self {
        let mut command =
            Command::new(std::env::current_exe().expect("the path of the test executable"));
        command
            .args([HELPER, "--exact", "--ignored", ONE_THREAD])
            .env(ROLE, role)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            command.creation_flags(windows_sys::Win32::System::Threading::DETACHED_PROCESS);
        }
        let mut child = command.spawn().expect("the keeper starts");
        let mut input = child.stdin.take().expect("the input of the keeper");
        input
            .write_all(&serde_json::to_vec(spec).expect("the spec as JSON"))
            .expect("the spec is handed");
        drop(input);
        Self {
            child,
            folder: spec.folder.clone(),
        }
    }

    /// The keeper's reach, once it wrote it.
    fn reach(&self) -> Reach {
        let file = self.folder.join(REACH);
        let deadline = Deadline::after(WAIT);
        let (_open, pause) = mpsc::channel::<()>();
        loop {
            if let Some(reach) = std::fs::read(&file)
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            {
                return reach;
            }
            assert!(
                !deadline.passed(),
                "the keeper wrote no reach within {WAIT:?}"
            );
            let _ = pause.recv_timeout(Duration::from_millis(20));
        }
    }

    /// Whether the keeper ended within [`WAIT`], with success.
    fn ended(&mut self) -> Option<bool> {
        let deadline = Deadline::after(WAIT);
        let (_open, pause) = mpsc::channel::<()>();
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Some(status.success());
            }
            if deadline.passed() {
                return None;
            }
            let _ = pause.recv_timeout(Duration::from_millis(20));
        }
    }
}

/// What a home without a vault hands its keepers.
fn sought() -> Sought {
    let home = Home::new("keeper-sought").expect("a home of the test");
    let sanitizer = HomeSanitizer::of(home.folder(), Arc::new(SystemClock));
    sanitizer.sought().expect("no vault is one that is read")
}

/// The spec of a session of the fake harness installed in `installed`, whose own folder is
/// `folder`.
fn spec(installed: &Path, home: &Home) -> KeepSpec {
    let kit = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
    KeepSpec {
        program: kit,
        args: vec!["--session-id".into(), SESSION.into()],
        remove: VARIABLES.iter().map(|name| (*name).to_owned()).collect(),
        set: vec![
            (HOME.into(), installed.display().to_string()),
            (DIALECT.into(), "native".into()),
        ],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("one"),
        sought: sought(),
    }
}

/// Asks the keeper at `reach`, and gives the connection, which gives up a read after [`WAIT`].
fn asked(reach: &Reach, ask: &Ask) -> BufReader<TcpStream> {
    let connection = keeper::ask(reach, ask).expect("the keeper is reached");
    connection
        .get_ref()
        .set_read_timeout(Some(WAIT))
        .expect("a bound of the reads");
    connection
}

/// What the keeper tells next on `connection`.
fn told(connection: &mut BufReader<TcpStream>) -> (Tell, Vec<u8>) {
    read_tell(connection)
        .unwrap_or_else(|error| panic!("the keeper told nothing within {WAIT:?}: {error}"))
        .expect("the keeper told something before it closed the connection")
}

/// Follows the stream from `from`, and gives its lines, each with its byte, and the exit code that
/// the end told.
fn to_the_end(connection: &mut BufReader<TcpStream>) -> (Vec<(u64, Vec<u8>)>, Option<i32>) {
    let mut lines = Vec::new();
    loop {
        match told(connection) {
            (Tell::Line { at, .. }, line) => lines.push((at, line)),
            (Tell::Ended { code }, _) => return (lines, code),
            (other, _) => panic!("a follower was told {other:?}"),
        }
    }
}

/// The stream's file as the lines given, each with its line feed.
fn joined(lines: &[(u64, Vec<u8>)]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|(_, line)| line.iter().copied().chain(*b"\n"))
        .collect()
}

/// A session that starts an orphan, prompts, and waits for a follow-up, then for another where
/// `twice`, and ends.
pub(crate) fn waiting(twice: bool) -> Vec<Step> {
    let mut steps = vec![
        Step::Start { resumed_from: None },
        Step::Orphan { new_session: false },
        Step::Prompt {
            text: "Look at the orchard.".into(),
            nobody: false,
        },
        Step::Stop,
        Step::Await(Awaited::FollowUp),
        Step::Stop,
    ];
    if twice {
        steps.push(Step::Await(Awaited::FollowUp));
    }
    steps.push(Step::End { exit: 0 });
    steps
}

/// A keeper whose harness does not start leaves nothing that says that one may run, though it recorded the process before
/// the system refused its program.
#[test]
fn a_keeper_whose_harness_does_not_start_leaves_no_record() {
    let home = Home::new("launched-keeper-no-program").expect("a folder");
    let mut spec = spec(home.folder(), &home);
    spec.program = home.folder().join("no-program");
    let mut keeper = Started::start(&spec);
    assert_eq!(keeper.ended(), Some(false), "the keeper tells no failure");
    assert!(spec.folder.exists(), "it did not come to the start");
    for left in [TREE, REACH] {
        assert!(!spec.folder.join(left).exists(), "{left} stays");
    }
}

#[test]
fn a_daemon_that_comes_back_follows_the_stream_from_where_it_was() {
    let home = Home::new("launched-keeper-back").expect("a folder");
    let installed = installed(&home, waiting(false));
    let orphans = Orphans::of(&installed);
    let mut started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    // The daemon keeps the first line, and stops.
    let mut first = asked(&reach, &Ask::Follow { from: 0 });
    let (taken, line) = match told(&mut first) {
        (Tell::Line { at, .. }, line) => (at, line),
        (other, _) => panic!("the first thing told was {other:?}"),
    };
    assert_eq!(taken, 0, "the first line does not begin the stream");
    // The harness runs, and waits for its follow-up.
    own_files(&started.folder);
    let record: Record = serde_json::from_slice(
        &std::fs::read(started.folder.join(TREE)).expect("the record of the tree"),
    )
    .expect("a record of a tree");
    assert_eq!(
        runs(record.harness),
        Ok(true),
        "the record names no harness that runs: look at keep in crates/hive/src/daemon/launched/keeper.rs"
    );
    assert_eq!(record.start, keeper::start_of(record.harness));
    assert!(
        record.start.is_some(),
        "the record holds no start of the harness: look at start_of in crates/hive/src/daemon/launched/keeper.rs"
    );
    // Two more lines reach it, and it stops before it keeps them: from then on they are in the
    // file alone.
    for _ in 0..2 {
        assert!(
            matches!(told(&mut first).0, Tell::Line { .. }),
            "the session said fewer than three lines before its wait"
        );
    }
    drop(first);
    // The daemon that comes back follows from the byte after it, and steers the session on.
    let from = taken + line.len() as u64 + 1;
    let mut again = asked(&reach, &Ask::Follow { from });
    let mut sent = asked(
        &reach,
        &Ask::Send {
            line: r#"{"follow_up":"Pick the apples."}"#.into(),
            by: None,
        },
    );
    assert_eq!(told(&mut sent).0, Tell::Sent);
    let (rest, code) = to_the_end(&mut again);
    assert_eq!(code, Some(0), "the harness did not end as its script says");
    assert_eq!(
        rest.first().map(|(at, _)| *at),
        Some(from),
        "the lines did not go on at the byte asked for"
    );
    let mut whole = line.clone();
    whole.push(b'\n');
    whole.extend(joined(&rest));
    let file = std::fs::read(started.folder.join(STREAM)).expect("the stream's file");
    assert_eq!(
        whole, file,
        "the lines followed are not the stream's file: a line was lost or given twice"
    );
    assert!(
        String::from_utf8_lossy(&file).contains("Pick the apples."),
        "the follow-up did not reach the harness"
    );
    assert_eq!(
        started.ended(),
        Some(true),
        "the keeper did not end with its harness"
    );
    assert!(
        !started.folder.join(REACH).exists(),
        "the keeper left its reach"
    );
    let orphan = orphans.ids().unwrap_or_else(|why| panic!("{why}"));
    assert!(
        orphan.iter().all(|&id| gone_within(id)),
        "an orphan of the session runs on after its harness ended: look at keep in crates/hive/src/daemon/launched/keeper.rs"
    );
}

/// Where the memory of the process `id` holds `text`: the ranges that it may read, each with how
/// often it holds it.
#[cfg(target_os = "linux")]
fn held_by(id: u32, text: &[u8]) -> Vec<(String, usize)> {
    use std::io::{Seek as _, SeekFrom};

    let maps = std::fs::read_to_string(format!("/proc/{id}/maps")).expect("the ranges");
    let mut memory = std::fs::File::open(format!("/proc/{id}/mem")).expect("the memory");
    let mut held = Vec::new();
    for range in maps.lines() {
        let mut fields = range.split_whitespace();
        let (Some(bounds), Some(rights)) = (fields.next(), fields.next()) else {
            continue;
        };
        let (from, to) = bounds.split_once('-').expect("a range");
        let at = |text| u64::from_str_radix(text, 16).expect("an address");
        let (from, to) = (at(from), at(to));
        if !rights.starts_with('r') {
            continue;
        }
        let mut bytes = vec![0; usize::try_from(to - from).expect("a length")];
        // The ranges of the kernel's own are not to be read.
        if memory.seek(SeekFrom::Start(from)).is_err() || memory.read_exact(&mut bytes).is_err() {
            continue;
        }
        let times = (0..bytes.len())
            .filter(|at| bytes[*at] == text[0] && bytes[*at..].starts_with(text))
            .count();
        if times > 0 {
            held.push((range.to_owned(), times));
        }
    }
    held
}

/// A value of the vault reaches the harness by its environment, and the keeper, which lives as long
/// as the session, holds no copy of it once the harness started.
#[cfg(target_os = "linux")]
#[test]
fn a_secret_of_the_environment_reaches_the_harness_and_stays_in_no_memory_of_the_keeper() {
    // With a quote, a backslash and a control character, which a text in JSON writes in another way.
    let secret: String = (0..24_u32)
        .map(|at| format!("{:04x}", at * 2_749 + 7_919))
        .collect::<String>()
        + "\"\\\u{1}plum";
    let home = Home::new("launched-keeper-secret").expect("a folder");
    let installed = installed(&home, waiting(false));
    let mut spec = spec(&installed, &home);
    spec.set.push(("ORCHARD_KEY".into(), secret.clone()));
    let mut keeper = Started::start(&spec);
    let reach = keeper.reach();
    let mut follower = asked(&reach, &Ask::Follow { from: 0 });
    let _ = told(&mut follower);
    let record: Record = serde_json::from_slice(
        &std::fs::read(spec.folder.join(TREE)).expect("the record of the tree"),
    )
    .expect("it reads");
    let given = std::fs::read(format!("/proc/{}/environ", record.harness)).expect("its variables");
    let variable = format!("ORCHARD_KEY={secret}");
    assert!(
        given
            .split(|byte| *byte == 0)
            .any(|given| given == variable.as_bytes()),
        "the harness did not get the variable"
    );
    // The end of the value: the system's own list of free memory overwrites the first bytes of what
    // was let go, and would hide a copy.
    let end = &secret[64..];
    let digits: String = end.bytes().map(|byte| format!("{byte:02x}")).collect();
    let held: Vec<_> = [end, &digits]
        .into_iter()
        .flat_map(|text| held_by(keeper.child.id(), text.as_bytes()))
        .collect();
    assert!(
        held.is_empty(),
        "the keeper holds the value of a variable after the start of the harness: {held:?}: look at crates/hive/src/daemon/launched/start.rs"
    );
    let mut ending = asked(&reach, &Ask::End);
    assert!(matches!(told(&mut ending).0, Tell::Ended { .. }));
    assert!(keeper.ended().is_some(), "the keeper runs on after the end");
}

/// The keeper says whether the harness was given any prompt, so that a daemon that starts again knows whether a session had
/// its brief. The answer to a request of the harness is none.
#[test]
fn the_keeper_says_whether_the_harness_was_given_any_prompt() {
    let home = Home::new("launched-keeper-prompted").expect("a folder");
    let installed = installed(&home, super::part::turns(1));
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    let is_prompted = || told(&mut asked(&reach, &Ask::Prompted)).0;
    let sends = |line: String| {
        let sent = told(&mut asked(&reach, &Ask::Send { line, by: None })).0;
        assert_eq!(sent, Tell::Sent);
    };
    assert_eq!(is_prompted(), Tell::Prompted { prompted: false });
    let answer = serde_json::json!({
        "type": "control_response",
        "response": {"subtype": "success", "request_id": "orchard", "response": {}},
    });
    sends(answer.to_string());
    assert_eq!(is_prompted(), Tell::Prompted { prompted: false });
    let id = ExternalId::from_reported("orchard").expect("an id");
    sends(hive_claude::steer::prompt("Pick the apples.", Some(&id)));
    assert_eq!(is_prompted(), Tell::Prompted { prompted: true });
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told(&mut end).0, Tell::Ended { .. }));
}

/// The keeper says of the program that a harness left behind that it runs, and says it of nothing else.
#[test]
fn the_keeper_says_how_many_programs_were_left_behind() {
    for (name, steps, programs) in [
        ("launched-keeper-left", waiting(true), 1),
        ("launched-keeper-none", super::part::turns(1), 0),
    ] {
        let home = Home::new(name).expect("a folder");
        let installed = installed(&home, steps);
        let orphans = Orphans::of(&installed);
        let started = Started::start(&spec(&installed, &home));
        let reach = started.reach();
        let _following = asked(&reach, &Ask::Follow { from: 0 });
        if programs > 0 {
            super::tree::the_orphan(&orphans);
        }
        // The orphan writes its id before the program that started it ends, and is left behind from then on alone.
        let deadline = Deadline::after(WAIT);
        let (_open, pause) = mpsc::channel::<()>();
        let said = loop {
            let said = told(&mut asked(&reach, &Ask::LeftBehind)).0;
            let is_early = programs > 0 && said == (Tell::LeftBehind { programs: 0 });
            if !is_early || deadline.passed() {
                break said;
            }
            let _ = pause.recv_timeout(Duration::from_millis(20));
        };
        assert_eq!(said, Tell::LeftBehind { programs });
        let mut end = asked(&reach, &Ask::End);
        assert!(matches!(told(&mut end).0, Tell::Ended { .. }));
    }
}

#[test]
fn an_end_ends_the_tree_and_tells_each_follower() {
    let home = Home::new("launched-keeper-end").expect("a folder");
    let installed = installed(&home, waiting(true));
    let orphans = Orphans::of(&installed);
    let mut started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    let mut following = asked(&reach, &Ask::Follow { from: 0 });
    let orphan = super::tree::the_orphan(&orphans);
    assert_eq!(runs(orphan), Ok(true), "the orphan does not run");
    let mut end = asked(&reach, &Ask::End);
    let (ended, _) = told(&mut end);
    assert!(
        matches!(ended, Tell::Ended { .. }),
        "the end was not told: {ended:?}"
    );
    // The harness ends its session with 0 once its input closes, as the end asks it to first. On
    // Linux and macOS `SIGTERM` goes with the closed input, and the harness may end by either.
    #[cfg(windows)]
    assert_eq!(
        ended,
        Tell::Ended { code: Some(0) },
        "the harness was not asked to end by its input: look at Keep::end_tree in crates/hive/src/daemon/launched/keeper.rs"
    );
    assert!(
        super::tree::gone(orphan),
        "the orphan ({orphan}) runs on after the end: look at answer in crates/hive/src/daemon/launched/keeper.rs"
    );
    let (_, _) = to_the_end(&mut following);
    assert!(
        started.ended().is_some(),
        "the keeper runs on after the end"
    );
}

/// A keeper of a harness that says one line and reads nothing, once it said it.
fn deaf(home: &Home) -> (Started, Reach) {
    let (started, reach, _) = playing("deaf", home);
    (started, reach)
}

/// A keeper of [`noisy`] as `role`, once it said its short line, and the follower that heard it.
fn playing(role: &str, home: &Home) -> (Started, Reach, BufReader<TcpStream>) {
    let spec = KeepSpec {
        program: std::env::current_exe().expect("the path of the test executable"),
        args: [NOISY, "--exact", "--ignored", "--nocapture", ONE_THREAD]
            .map(str::to_owned)
            .to_vec(),
        remove: Vec::new(),
        set: vec![(NOISY_ROLE.into(), role.into())],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("one"),
        sought: sought(),
    };
    let started = Started::start(&spec);
    let reach = started.reach();
    let mut follower = asked(&reach, &Ask::Follow { from: 0 });
    while !matches!(told(&mut follower), (Tell::Line { .. }, line) if line.ends_with(SHORT_LINE)) {}
    (started, reach, follower)
}

/// Waits until the harness that plays `late` says that a line began to reach it.
fn begun(follower: &mut BufReader<TcpStream>) {
    let (_, line) = told(follower);
    assert_eq!(String::from_utf8_lossy(&line), BEGUN);
}

/// A line of `bytes` times this letter.
fn a_line_like(letter: char, bytes: usize) -> Ask {
    Ask::Send {
        line: letter.to_string().repeat(bytes),
        by: None,
    }
}

/// A line for the harness of about this many bytes.
fn a_line_of(bytes: usize) -> Ask {
    Ask::Send {
        line: format!(r#"{{"type":"user","text":"{}"}}"#, "a".repeat(bytes)),
        by: None,
    }
}

/// Ends the session, which is told as an end, and holds that the keeper ends with it.
fn ends(started: &mut Started, reach: &Reach) {
    let (ended, _) = told(&mut asked(reach, &Ask::End));
    assert!(
        matches!(ended, Tell::Ended { .. }),
        "the end was not told: {ended:?}: look at Keep::end_tree in crates/hive/src/daemon/launched/keeper.rs"
    );
    assert!(
        started.ended().is_some(),
        "the keeper runs on after the end"
    );
}

/// A line of some length waits in the pipe for a harness that does not read, so the send is told
/// and an end after it is told within its bounds.
#[test]
fn a_line_that_the_harness_does_not_read_holds_neither_its_send_nor_an_end() {
    let home = Home::new("launched-keeper-unread").expect("a folder");
    let (mut started, reach) = deaf(&home);
    assert_eq!(told(&mut asked(&reach, &a_line_of(20_000))).0, Tell::Sent);
    ends(&mut started, &reach);
}

/// A prompt that the daemon tries again behind its own first try, whose write hangs, is written once.
#[test]
fn a_prompt_tried_again_behind_its_first_try_is_written_once() {
    let home = Home::new("launched-keeper-twice").expect("a folder");
    let (mut started, reach, mut follower) = playing("late", &home);
    let id = ExternalId::from_reported("prompt-1").expect("an id");
    let prompt = hive_claude::steer::prompt(&"a".repeat(200_000), Some(&id));
    let long = prompt.len();
    let send = || Ask::Send {
        line: prompt.clone(),
        by: Some("record-1".into()),
    };
    let first = asked(&reach, &send());
    begun(&mut follower);
    let mut again = asked(&reach, &send());
    again
        .get_ref()
        .set_read_timeout(Some(Duration::from_millis(500)))
        .expect("a bound");
    assert!(
        read_tell(&mut again).is_err(),
        "the second try did not wait for the first"
    );
    again
        .get_ref()
        .set_read_timeout(Some(WAIT))
        .expect("a bound");
    drop(first);
    std::fs::write(home.folder().join(WAKE), "").expect("the harness wakes");
    let told_again = told(&mut again).0;
    assert!(
        matches!(&told_again, Tell::Before { by: Some(by), .. } if by == "record-1"),
        "the prompt was written twice: {told_again:?}: look at send in crates/hive/src/daemon/launched/keeper.rs"
    );
    let sent = told(&mut asked(&reach, &a_line_like('d', 11))).0;
    assert_eq!(sent, Tell::Sent);
    for (long, whole) in [(long, false), (11, true)] {
        let read = String::from_utf8(told(&mut follower).1).expect("text");
        assert_eq!(read, format!(r#"{{"read":{long},"whole":{whole}}}"#));
    }
    ends(&mut started, &reach);
}

/// A process outside of the tree, here the test, holds the harness's output. The end is told at
/// once, and the keeper leaves the output after its wait, says so and removes its files, while the
/// output is still held.
#[cfg(target_os = "linux")]
#[test]
fn an_output_held_outside_of_the_tree_holds_the_keeper_only_for_its_wait() {
    let home = Home::new("launched-keeper-held").expect("a folder");
    let (mut started, reach, mut follower) = playing("deaf", &home);
    let record = std::fs::read(started.folder.join(TREE)).expect("the record of the tree");
    let record: Record = serde_json::from_slice(&record).expect("the record reads");
    let held = std::fs::OpenOptions::new()
        .write(true)
        .open(format!("/proc/{}/fd/1", record.harness))
        .expect("the harness's end of its output");
    ends(&mut started, &reach);
    let waited = keeper::OUTPUT_WAIT;
    assert_eq!(told(&mut follower).0, Tell::Held { waited });
    assert!(matches!(told(&mut follower).0, Tell::Ended { .. }));
    for file in [REACH, TREE] {
        assert!(!started.folder.join(file).exists(), "{file} is left");
    }
    drop(held);
}

/// A line longer than the pipe waits for a harness that does not read, and a second one waits for
/// the first. An end waits for neither: it ends the harness, and with it both writes.
#[test]
fn an_end_waits_for_no_line_that_the_harness_does_not_read() {
    let home = Home::new("launched-keeper-stuck").expect("a folder");
    let (mut started, reach) = deaf(&home);
    let (tells, heard) = mpsc::channel();
    for _ in 0..2 {
        let mut sending = asked(&reach, &a_line_of(200_000));
        let tells = tells.clone();
        std::thread::spawn(move || tells.send(told(&mut sending).0));
    }
    assert!(
        heard.recv_timeout(Duration::from_secs(1)).is_err(),
        "a line longer than the pipe was written to a harness that reads nothing"
    );
    ends(&mut started, &reach);
    for _ in 0..2 {
        let sent = heard.recv_timeout(WAIT).expect("the send is answered");
        assert!(matches!(sent, Tell::Refused { .. }), "{sent:?}");
    }
}

/// As many lines as a keeper has places for, each longer than the pipe, come at once for a harness
/// that reads nothing. All but the few that may wait are told that they are not taken, and an end
/// finds its way past those that do.
#[test]
fn an_end_finds_its_way_past_any_number_of_lines_that_are_not_read() {
    let home = Home::new("launched-keeper-lines").expect("a folder");
    let (mut started, reach) = deaf(&home);
    let (tells, heard) = mpsc::channel();
    for _ in 0..keeper::LIVE_MOST {
        let mut sending = asked(&reach, &a_line_of(200_000));
        let tells = tells.clone();
        std::thread::spawn(move || {
            let _ = tells.send(read_tell(&mut sending).ok().flatten().map(|(tell, _)| tell));
        });
    }
    for _ in keeper::SENDS_MOST..keeper::LIVE_MOST {
        let told = heard.recv_timeout(WAIT);
        assert!(
            matches!(told, Ok(Some(Tell::NotYet { .. }))),
            "a line beyond those that may wait was taken: {told:?}: look at Turn in crates/hive/src/daemon/launched/keeper.rs"
        );
    }
    ends(&mut started, &reach);
}

/// A line that waits for its turn as its sender goes never reaches the harness, whenever that
/// reads. So a prompt that is sent again under another id reaches it once, and no interrupt comes
/// late. The one that was written as its sender went does reach it, and so does one whose sender
/// waits.
#[test]
fn a_line_whose_sender_went_while_it_waited_is_not_written() {
    let home = Home::new("launched-keeper-late-line").expect("a folder");
    let (mut started, reach, mut follower) = playing("late", &home);
    let first = asked(&reach, &a_line_like('a', 200_000));
    begun(&mut follower);
    let line = |line: String| Ask::Send { line, by: None };
    let prompt = |id: &str| {
        let id = ExternalId::from_reported(id).expect("an id");
        hive_claude::steer::prompt("Go on.", Some(&id))
    };
    let gone = asked(&reach, &line(prompt("prompt-1")));
    let late = asked(&reach, &line(hive_claude::steer::interrupt("req-1")));
    let again = prompt("prompt-again");
    let long = again.len();
    let mut waits = asked(&reach, &line(again));
    // The end of each connection itself, and not of this process's hold on it alone: a process that another
    // test starts at this moment holds a copy until it runs its own program.
    for sender in [&first, &gone, &late] {
        let shut = sender.get_ref().shutdown(std::net::Shutdown::Both);
        shut.expect("the sender goes");
    }
    std::fs::write(home.folder().join(WAKE), "").expect("the harness wakes");
    assert_eq!(told(&mut waits).0, Tell::Sent);
    let mut last = asked(&reach, &a_line_like('d', 11));
    assert_eq!(told(&mut last).0, Tell::Sent);
    let read: Vec<String> = (0..3)
        .map(|_| String::from_utf8(told(&mut follower).1).expect("a line of text"))
        .collect();
    assert_eq!(
        read,
        [(200_000, true), (long, false), (11, true)]
            .map(|(long, whole)| format!(r#"{{"read":{long},"whole":{whole}}}"#)),
        "look at send in crates/hive/src/daemon/launched/keeper.rs"
    );
    ends(&mut started, &reach);
}

/// Lines of several senders at once, each longer than the pipe, reach the harness one after
/// another, none cut by another.
#[test]
fn lines_sent_at_once_reach_the_harness_whole() {
    let home = Home::new("launched-keeper-whole").expect("a folder");
    let (mut started, reach, mut follower) = playing("late", &home);
    std::fs::write(home.folder().join(WAKE), "").expect("the harness wakes");
    let mut sending: Vec<_> = ('a'..='f')
        .map(|letter| asked(&reach, &a_line_like(letter, 300_000)))
        .collect();
    for sending in &mut sending {
        assert_eq!(told(sending).0, Tell::Sent);
    }
    begun(&mut follower);
    for _ in &sending {
        let (_, line) = told(&mut follower);
        assert_eq!(
            String::from_utf8_lossy(&line),
            r#"{"read":300000,"whole":true}"#,
            "the lines were written through one another: look at Turn in crates/hive/src/daemon/launched/keeper.rs"
        );
    }
    ends(&mut started, &reach);
}

#[test]
fn a_line_of_megabytes_is_kept_whole() {
    let home = Home::new("launched-keeper-long").expect("a folder");
    let spec = KeepSpec {
        program: std::env::current_exe().expect("the path of the test executable"),
        args: vec![
            NOISY.into(),
            "--exact".into(),
            "--ignored".into(),
            "--nocapture".into(),
        ],
        remove: vec![ROLE.into()],
        set: vec![(NOISY_ROLE.into(), "noisy".into())],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("long"),
        sought: sought(),
    };
    let started = Started::start(&spec);
    let reach = started.reach();
    let mut following = asked(&reach, &Ask::Follow { from: 0 });
    let mut lines = Vec::new();
    while !lines
        .iter()
        .any(|(_, line): &(u64, Vec<u8>)| line.as_slice() == SHORT_LINE)
    {
        match told(&mut following) {
            (Tell::Line { at, .. }, line) => lines.push((at, line)),
            (other, _) => panic!("a follower was told {other:?}"),
        }
    }
    assert!(
        lines.iter().any(|(_, line)| *line == long_line()),
        "the line of {LONG} bytes was not given whole: look at take_lines in crates/hive/src/daemon/launched/keeper.rs"
    );
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told(&mut end).0, Tell::Ended { .. }));
    let file = std::fs::read(started.folder.join(STREAM)).expect("the stream's file");
    assert!(
        file.split(|&byte| byte == b'\n')
            .any(|line| line.len() == LONG),
        "the stream's file does not hold the line of {LONG} bytes whole"
    );
    let _ = to_the_end(&mut following);
}

#[test]
fn an_ask_without_the_token_is_refused() {
    let home = Home::new("launched-keeper-token").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    for token in ["0".repeat(64), String::new()] {
        let mut other = reach.clone();
        other.token = token;
        let mut connection = asked(&other, &Ask::End);
        assert!(
            matches!(told(&mut connection).0, Tell::Refused { .. }),
            "an ask with another token was answered"
        );
    }
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told(&mut end).0, Tell::Ended { .. }));
}

/// A vault that guards [`PLANTED`] under the handle [`HANDLE`].
pub(crate) struct Vault;

impl Guarded for Vault {
    fn mark(&self) -> Mark {
        Mark::default()
    }

    fn matcher(&self) -> Result<Matcher, Closed> {
        let key = MatchKey::from_bytes([7; 32]);
        let handle = Handle::try_from(HANDLE.to_owned()).expect("a handle");
        let prints = Known::prints_of(&key, &handle, PLANTED.as_bytes());
        let mut known = Known::under(key.id());
        known.put(&handle, prints.expect("a long value"));
        Ok(Matcher::of(key, known))
    }

    fn keeps_a_short_one(&self) -> Result<bool, Closed> {
        Ok(false)
    }

    fn allow_key(&self) -> std::io::Result<Option<AllowKey>> {
        Ok(None)
    }
}

/// A harness that writes a value of the vault on its output and among its errors, each in parts, leaves no
/// part of it in the files of its session: the handle stands there, and what stands beside it is whole.
#[test]
fn what_a_harness_writes_is_stored_with_the_handle_in_the_place_of_a_value() {
    let home = Home::new("launched-keeper-leaky").expect("a folder");
    let sanitizer = HomeSanitizer::over(Box::new(Vault), Arc::new(SystemClock));
    let spec = KeepSpec {
        program: std::env::current_exe().expect("the path of the test executable"),
        args: [NOISY, "--exact", "--ignored", "--nocapture", ONE_THREAD]
            .map(str::to_owned)
            .to_vec(),
        remove: vec![ROLE.into()],
        set: vec![(NOISY_ROLE.into(), "leaky".into())],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("leaky"),
        sought: sanitizer.sought().expect("the vault is read"),
    };
    let mut started = Started::start(&spec);
    let reach = started.reach();
    let mut follower = asked(&reach, &Ask::Follow { from: 0 });
    let mut given = Vec::new();
    loop {
        let (tell, line) = told(&mut follower);
        assert!(matches!(tell, Tell::Line { .. }), "{tell:?}");
        let last = line.ends_with(SHORT_LINE);
        given.push(String::from_utf8(line).expect("a text"));
        if last {
            break;
        }
    }
    let masked = format!(r#"{{"said":"{HANDLE}","hive_masked":true}}"#);
    assert!(given.contains(&masked), "{given:?}");
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told(&mut end).0, Tell::Ended { .. }));
    assert!(
        started.ended().is_some(),
        "the keeper goes on after its end"
    );
    let read = |name: &str| {
        let bytes = std::fs::read(spec.folder.join(name));
        String::from_utf8(bytes.expect("a file of the session")).expect("a text")
    };
    let (stored, errors) = (read(STREAM), read(keeper::ERRORS));
    assert!(stored.contains(&masked), "{stored}");
    assert!(
        errors.contains(&format!("it does not open with {HANDLE}\n")),
        "look at read_errors in crates/hive/src/daemon/launched/keeper.rs: {errors}"
    );
    for text in [&stored, &errors] {
        assert!(!text.contains(PLANTED), "{text}");
    }
}

/// Holds that each file of the keeper in `folder` is its user's alone, on Linux and macOS.
fn own_files(folder: &Path) {
    #[cfg(unix)]
    for name in [REACH, TREE, STREAM, keeper::ERRORS] {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(folder.join(name))
            .unwrap_or_else(|error| panic!("{name} of the keeper: {error}"))
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o077,
            0,
            "{name} is not its user's alone: look at keep in crates/hive/src/daemon/launched/keeper.rs"
        );
    }
    #[cfg(not(unix))]
    let _ = folder;
}

#[test]
fn a_port_that_cannot_prove_the_keeper_learns_no_token_and_no_word() {
    // A program that took the port of a keeper that is gone answers as a keeper would, with a
    // proof under a key of its own.
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("the port's address").port();
    let (heard, hears) = mpsc::channel();
    std::thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else {
            return;
        };
        let _ = stream.set_read_timeout(Some(WAIT));
        let mut reader = BufReader::new(&stream);
        let mut first = String::new();
        let _ = reader.read_line(&mut first);
        if let Some(nonce) = Nonce::read(first.trim()) {
            let proof = ProofKey::from_bytes([0x13; 32]).prove(&nonce);
            let _ = write_tell(&mut &stream, &Tell::Proof { proof }, &[]);
        }
        let mut rest = Vec::new();
        let _ = reader.read_to_end(&mut rest);
        let _ = heard.send(rest);
    });
    let reach = Reach {
        port,
        token: "c3".repeat(32),
        proof: ProofKey::from_bytes([0x5e; 32]),
        keeper: 41,
        since: Timestamp::MIN,
    };
    let refused = keeper::ask(
        &reach,
        &Ask::Send {
            line: "Pick the pears.".into(),
            by: None,
        },
    );
    let error = refused.err().unwrap_or_else(|| {
        panic!("a port without the key was taken for the keeper: look at ask in crates/hive/src/daemon/launched/keeper.rs")
    });
    assert_eq!(error.kind(), ErrorKind::PermissionDenied, "{error}");
    let rest = hears.recv_timeout(WAIT).expect("what the port heard");
    let rest = String::from_utf8_lossy(&rest);
    assert!(
        !rest.contains("c3c3") && !rest.contains("Pick the pears."),
        "the port learnt the token or the words: {rest}"
    );
}

#[test]
fn a_mebibyte_with_no_line_feed_and_no_token_is_refused_at_once() {
    let home = Home::new("launched-keeper-flood").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port");
    // Far less than the keeper's own wait for a line, so that only a keeper that refuses before it
    // reads on is in time.
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a bound of the reads");
    let _ = (&stream).write_all(&vec![b'a'; 1024 * 1024]);
    let told = read_tell(&mut BufReader::new(&stream));
    assert!(
        matches!(told, Ok(Some((Tell::Refused { .. }, _)))),
        "a mebibyte with no line feed was not refused at once: {told:?}: look at answer in crates/hive/src/daemon/launched/keeper.rs"
    );
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

/// What the keeper tells next on `connection`, without the bytes of a line.
fn told_by(connection: &mut BufReader<TcpStream>) -> Tell {
    told(connection).0
}

#[test]
fn a_follower_that_stops_reading_holds_back_no_end() {
    let home = Home::new("launched-keeper-stalled").expect("a folder");
    let spec = KeepSpec {
        program: std::env::current_exe().expect("the path of the test executable"),
        args: vec![
            NOISY.into(),
            "--exact".into(),
            "--ignored".into(),
            "--nocapture".into(),
        ],
        remove: vec![ROLE.into()],
        set: vec![(NOISY_ROLE.into(), "many".into())],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("stalled"),
        sought: sought(),
    };
    let mut started = Started::start(&spec);
    let reach = started.reach();
    // A daemon that asks for the stream and never reads it.
    let stalled = asked(&reach, &Ask::Follow { from: 0 });
    // The harness has written all its lines, far more than the connection holds unread.
    let stream = spec.folder.join(STREAM);
    let deadline = Deadline::after(WAIT);
    let (_open, pause) = mpsc::channel::<()>();
    while std::fs::metadata(&stream).map_or(0, |meta| meta.len()) < 16 * LONG as u64 {
        assert!(
            !deadline.passed(),
            "the harness did not write its lines within {WAIT:?}"
        );
        let _ = pause.recv_timeout(Duration::from_millis(20));
    }
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
    assert!(
        started.ended().is_some(),
        "the keeper waits on a follower that stopped reading: look at follow in crates/hive/src/daemon/launched/keeper.rs"
    );
    drop(stalled);
}

#[test]
fn a_part_of_a_line_that_a_killed_keeper_left_is_ended_before_the_next_line() {
    let home = Home::new("launched-keeper-partial").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let spec = spec(&installed, &home);
    {
        let mut first = Started::start(&spec);
        let reach = first.reach();
        let mut end = asked(&reach, &Ask::End);
        assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
        assert!(first.ended().is_some(), "the first keeper did not end");
    }
    // A keeper killed in the middle of a line leaves its part.
    let stream = spec.folder.join(STREAM);
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&stream)
        .expect("the stream of the first keeper");
    file.write_all(b"{\"cut\":").expect("a part of a line");
    drop(file);
    let mut again = Started::start(&spec);
    let reach = again.reach();
    let mut following = asked(&reach, &Ask::Follow { from: 0 });
    let mut cut = None;
    while cut.is_none() {
        match told(&mut following) {
            (Tell::Line { .. }, line) if line.starts_with(b"{\"cut\":") => cut = Some(line),
            (Tell::Line { .. }, _) => {}
            (other, _) => panic!("the stream ended before the part of a line: {other:?}"),
        }
    }
    // The next keeper's first line follows it.
    assert!(matches!(told_by(&mut following), Tell::Line { .. }));
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
    assert!(again.ended().is_some(), "the second keeper did not end");
    let file = std::fs::read(&stream).expect("the stream");
    assert!(
        file.split(|byte| *byte == b'\n')
            .any(|line| line == b"{\"cut\":"),
        "the next keeper's first line was joined to the part: look at whole_lines in crates/hive/src/daemon/launched/keeper.rs"
    );
}

#[test]
fn a_nonce_sent_a_byte_within_each_read_is_refused_once_the_wait_has_passed() {
    let home = Home::new("launched-keeper-slow").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start_as(&spec(&installed, &home), SHORT);
    let reach = started.reach();
    let stream =
        Arc::new(TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port"));
    // A byte at each fifth of the wait, so that no read of the keeper waits long and the whole
    // nonce takes more than six waits.
    let nonce = format!("{}\n", Nonce::from_bytes([0x17; 16]).text());
    let sender = {
        let stream = Arc::clone(&stream);
        std::thread::spawn(move || {
            let (_open, pause) = mpsc::channel::<()>();
            for byte in nonce.bytes() {
                if (&*stream).write_all(&[byte]).is_err() {
                    return;
                }
                let _ = pause.recv_timeout(SHORT_HELLO / 5);
            }
        })
    };
    stream
        .set_read_timeout(Some(WAIT))
        .expect("a bound of the reads");
    let told = read_tell(&mut BufReader::new(&*stream));
    assert!(
        matches!(told, Ok(Some((Tell::Refused { .. }, _)))),
        "a nonce sent a byte at a time past the wait was answered: {told:?}: look at answer and Before in crates/hive/src/daemon/launched/keeper.rs"
    );
    let _ = sender.join();
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

#[test]
fn a_daemon_is_answered_while_every_place_is_held_by_a_connection_that_says_nothing() {
    let home = Home::new("launched-keeper-idle").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    // The oldest is answered its proof before the others are made, and then says nothing: so the
    // keeper accepted it first, which connections made one after another do not show, since Linux
    // may accept them in another order.
    let mut oldest = BufReader::new(
        TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port"),
    );
    oldest
        .get_ref()
        .set_read_timeout(Some(WAIT))
        .expect("a bound of the reads");
    let nonce = format!("{}\n", Nonce::from_bytes([0x17; 16]).text());
    oldest
        .get_ref()
        .write_all(nonce.as_bytes())
        .expect("the nonce sent");
    assert!(matches!(
        read_tell(&mut oldest),
        Ok(Some((Tell::Proof { .. }, _)))
    ));
    let _idle: Vec<TcpStream> = (1..keeper::LIVE_MOST)
        .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port"))
        .collect();
    // Each ask of the daemon takes the place of the oldest connection that gave no token.
    let mut first = keeper::ask(&reach, &Ask::Follow { from: 0 }).unwrap_or_else(|error| {
        panic!("the daemon was kept out by connections that said nothing: {error}: look at Live in crates/hive/src/daemon/launched/keeper.rs")
    });
    first
        .get_ref()
        .set_read_timeout(Some(WAIT))
        .expect("a bound of the reads");
    assert!(matches!(told_by(&mut first), Tell::Line { .. }));
    let mut heard = Vec::new();
    let read = oldest.read_to_end(&mut heard);
    assert!(
        heard.is_empty()
            && !read.is_err_and(|error| {
                matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
            }),
        "the oldest connection that said nothing was not closed for the daemon"
    );
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

#[test]
fn a_follow_and_a_line_beyond_the_places_are_not_taken_yet_and_an_end_is_answered() {
    let home = Home::new("launched-keeper-full").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    let followers: Vec<BufReader<TcpStream>> = (0..keeper::LIVE_MOST)
        .map(|_| {
            let mut follower = asked(&reach, &Ask::Follow { from: 0 });
            assert!(matches!(told_by(&mut follower), Tell::Line { .. }));
            follower
        })
        .collect();
    for beyond in [Ask::Follow { from: 0 }, a_line_of(20)] {
        let told = told_by(&mut asked(&reach, &beyond));
        assert!(
            matches!(told, Tell::NotYet { .. }),
            "an ask beyond the places was answered with {told:?}: look at Asking in crates/hive/src/daemon/launched/keeper.rs"
        );
    }
    let told = told_by(&mut asked(&reach, &Ask::End));
    assert!(
        matches!(told, Tell::Ended { .. }),
        "an end found no place beside the follows: {told:?}: look at answer in crates/hive/src/daemon/launched/keeper.rs"
    );
    drop(followers);
    drop(started);
}

#[test]
fn a_follow_whose_daemon_went_gives_its_place_back_while_the_session_writes_nothing() {
    let home = Home::new("launched-keeper-left").expect("a folder");
    let spec = KeepSpec {
        program: std::env::current_exe().expect("the path of the test executable"),
        args: vec![
            NOISY.into(),
            "--exact".into(),
            "--ignored".into(),
            "--nocapture".into(),
        ],
        remove: vec![ROLE.into()],
        set: vec![(NOISY_ROLE.into(), "quiet".into())],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("left"),
        sought: sought(),
    };
    let mut started = Started::start(&spec);
    let reach = started.reach();
    // Every place taken by a follow that was given each line of the session up to its short one,
    // after which the session writes nothing, as one that waits for the person does; then each
    // follower goes, as the follow of a daemon that stops goes.
    let followers: Vec<BufReader<TcpStream>> = (0..keeper::LIVE_MOST)
        .map(|_| {
            let mut follower = asked(&reach, &Ask::Follow { from: 0 });
            while !matches!(told(&mut follower), (Tell::Line { .. }, line) if line.ends_with(SHORT_LINE))
            {}
            follower
        })
        .collect();
    drop(followers);
    // The places come back with no line written: a follow is answered soon after.
    let deadline = Deadline::after(Duration::from_secs(15));
    let (_open, pause) = mpsc::channel::<()>();
    let mut again = loop {
        let mut again = asked(&reach, &Ask::Follow { from: 0 });
        match told_by(&mut again) {
            Tell::Line { .. } => break again,
            told => assert!(
                !deadline.passed(),
                "a follow was kept out by followers that went while the session wrote nothing: {told:?}: look at watched and follow in crates/hive/src/daemon/launched/keeper.rs"
            ),
        }
        let _ = pause.recv_timeout(Duration::from_millis(20));
    };
    // A follow that ends while the keeper runs closes its connection, its watch with it.
    let mut beyond = asked(&reach, &Ask::Follow { from: u64::MAX });
    beyond
        .get_ref()
        .set_read_timeout(Some(Duration::from_secs(15)))
        .expect("a bound of the reads");
    assert!(matches!(told_by(&mut beyond), Tell::Refused { .. }));
    assert!(
        matches!(read_tell(&mut beyond), Ok(None)),
        "a follow that ended left its connection open: look at let_go in crates/hive/src/daemon/launched/keeper.rs"
    );
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
    let _ = to_the_end(&mut again);
    assert!(
        started.ended().is_some(),
        "the keeper did not end once its session ended"
    );
}

/// How many followers the test below holds.
const LATE: usize = 32;

#[test]
fn each_follower_that_reads_only_after_the_keeper_ended_is_told_the_end_whole() {
    let home = Home::new("launched-keeper-late").expect("a folder");
    let spec = KeepSpec {
        program: std::env::current_exe().expect("the path of the test executable"),
        args: vec![
            NOISY.into(),
            "--exact".into(),
            "--ignored".into(),
            "--nocapture".into(),
        ],
        remove: vec![ROLE.into()],
        set: vec![(NOISY_ROLE.into(), "quiet".into())],
        dir: home.folder().to_owned(),
        folder: home.folder().join("sessions").join("late"),
        sought: sought(),
    };
    // The keeper runs on one processor, so that a connection that it closes only after the count
    // of its answers fell is still open as it exits, as on a busy runner of the forge.
    let mut started = Started::start_as(&spec, ONE);
    let reach = started.reach();
    // Followers that each take the session's line, so that each follow is under way, and then read
    // nothing until the keeper has ended, as a daemon that is slow to read does.
    let followers: Vec<BufReader<TcpStream>> = (0..LATE)
        .map(|_| {
            let mut follower = asked(&reach, &Ask::Follow { from: 0 });
            while !matches!(told(&mut follower), (Tell::Line { .. }, line) if line.ends_with(SHORT_LINE))
            {}
            follower
        })
        .collect();
    let end = asked(&reach, &Ask::End);
    // On Linux and macOS the harness may end by the signal that goes with its closed input, and the
    // keeper then ends with a failure: that it ended is what counts here.
    assert!(
        started.ended().is_some(),
        "the keeper did not end once its session ended"
    );
    // What the keeper told reaches each of them whole after it ended, and then the end of the
    // connection. A connection that a process leaves open as it exits is reset on Windows, and the
    // reset loses what its peer had not yet read.
    for (which, mut connection) in std::iter::once(end).chain(followers).enumerate() {
        let last = loop {
            match read_tell(&mut connection) {
                Ok(Some((Tell::Line { .. }, _))) => {}
                other => break other,
            }
        };
        assert!(
            matches!(last, Ok(Some((Tell::Ended { .. }, _)))),
            "connection {which} (0 the end, then each follower) was told {last:?} once the keeper had ended: look at answer and serve in crates/hive/src/daemon/launched/keeper.rs"
        );
        let after = read_tell(&mut connection);
        assert!(
            matches!(after, Ok(None)),
            "connection {which} (0 the end, then each follower) did not end cleanly after the end: {after:?}: look at answer and serve in crates/hive/src/daemon/launched/keeper.rs"
        );
    }
}

#[test]
fn a_port_that_closes_before_a_word_is_no_port_without_the_key() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("the port's address").port();
    // It reads the nonce, so that its close ends the connection and resets no write of the asker.
    let closer = std::thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(WAIT));
            let _ = BufReader::new(&stream).read_line(&mut String::new());
        }
    });
    let reach = Reach {
        port,
        token: "c3".repeat(32),
        proof: ProofKey::from_bytes([0x5e; 32]),
        keeper: 41,
        since: Timestamp::MIN,
    };
    let error = keeper::ask(&reach, &Ask::End)
        .expect_err("a port that closed at once was taken for the keeper");
    assert_ne!(
        error.kind(),
        ErrorKind::PermissionDenied,
        "a port that closed before a word was taken for a port without the key: {error}: look at ask in crates/hive/src/daemon/launched/keeper.rs"
    );
    let _ = closer.join();
}

#[test]
fn a_refusal_before_the_ask_reaches_an_asker_that_sent_on() {
    let home = Home::new("launched-keeper-drain").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    let stream =
        Arc::new(TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port"));
    stream
        .set_read_timeout(Some(WAIT))
        .expect("a bound of the reads");
    let mut reader = BufReader::new(&*stream);
    let nonce = format!("{}\n", Nonce::from_bytes([0x29; 16]).text());
    (&*stream)
        .write_all(nonce.as_bytes())
        .expect("the nonce is sent");
    assert!(matches!(
        read_tell(&mut reader),
        Ok(Some((Tell::Proof { .. }, _)))
    ));
    // A wrong token and a mebibyte after it, all sent before the refusal is read, so that a keeper
    // that closed without reading them would have reset the connection.
    let mut words = b"0\n".to_vec();
    words.extend(std::iter::repeat_n(b'a', 1024 * 1024));
    let sent = {
        let stream = Arc::clone(&stream);
        std::thread::spawn(move || (&*stream).write_all(&words).is_ok())
    };
    assert!(
        sent.join().expect("the sender"),
        "the keeper reset a connection that it refused before it read what came after: look at refuse_hello in crates/hive/src/daemon/launched/keeper.rs"
    );
    let told = read_tell(&mut reader);
    assert!(
        matches!(told, Ok(Some((Tell::Refused { .. }, _)))),
        "the refusal was lost: {told:?}: look at refuse_hello in crates/hive/src/daemon/launched/keeper.rs"
    );
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

#[test]
fn a_follow_from_inside_a_line_is_refused() {
    let home = Home::new("launched-keeper-inside").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    let mut first = asked(&reach, &Ask::Follow { from: 0 });
    let (at, len) = match told(&mut first) {
        (Tell::Line { at, len }, _) => (at, len),
        (other, _) => panic!("the first thing told was {other:?}"),
    };
    for from in [at + 1, at + len] {
        let mut inside = asked(&reach, &Ask::Follow { from });
        let told = told_by(&mut inside);
        assert!(
            matches!(told, Tell::Refused { .. }),
            "a follow from byte {from}, inside a line, was answered with {told:?}: look at follow in crates/hive/src/daemon/launched/keeper.rs"
        );
    }
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

#[test]
fn a_daemon_is_answered_soon_after_twice_as_many_connections_as_places_say_nothing() {
    let home = Home::new("launched-keeper-burst").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start_as(&spec(&installed, &home), SHORT);
    let reach = started.reach();
    // The keeper serves once its harness started, after it wrote its reach: until then the system
    // holds the connections, 128 at most for a listener of the standard library, and on Windows
    // refuses the next. The burst below is that many, so it begins once a follow is answered.
    let mut serves = asked(&reach, &Ask::Follow { from: 0 });
    assert!(matches!(told_by(&mut serves), Tell::Line { .. }));
    drop(serves);
    let connect =
        || TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port");
    let mut silent: Vec<TcpStream> = (0..keeper::LIVE_MOST).map(|_| connect()).collect();
    // A pause in which the keeper begins a read of each, then as many again, each of which takes
    // the place of one of the first, which the keeper shuts while its read waits.
    let (_open, pause) = mpsc::channel::<()>();
    let _ = pause.recv_timeout(Duration::from_millis(300));
    silent.extend((0..keeper::LIVE_MOST).map(|_| connect()));
    // The daemon is answered within a third of the wait, long before the wait of the first has
    // passed: a shut connection gives its place up at once, on Windows by the cancel of its read.
    let deadline = Deadline::after(SHORT_HELLO / 3);
    let mut first = loop {
        match keeper::ask(&reach, &Ask::Follow { from: 0 }) {
            Ok(connection) => break connection,
            Err(error) => assert!(
                !deadline.passed(),
                "the daemon was kept out for a third of the wait by connections that said nothing: {error}: look at Live and Before in crates/hive/src/daemon/launched/keeper.rs"
            ),
        }
        let _ = pause.recv_timeout(Duration::from_millis(20));
    };
    first
        .get_ref()
        .set_read_timeout(Some(WAIT))
        .expect("a bound of the reads");
    assert!(matches!(told_by(&mut first), Tell::Line { .. }));
    drop(silent);
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

#[test]
fn a_nonce_that_comes_after_a_pause_within_the_wait_is_proven() {
    let home = Home::new("launched-keeper-pause").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port");
    stream
        .set_read_timeout(Some(WAIT))
        .expect("a bound of the reads");
    // Longer than one read of the keeper waits, far shorter than its wait for the line.
    let (_open, pause) = mpsc::channel::<()>();
    let _ = pause.recv_timeout(Duration::from_millis(400));
    let nonce = Nonce::from_bytes([0x31; 16]);
    (&stream)
        .write_all(format!("{}\n", nonce.text()).as_bytes())
        .expect("the nonce is sent");
    let told = read_tell(&mut BufReader::new(&stream));
    assert!(
        matches!(&told, Ok(Some((Tell::Proof { proof }, _))) if reach.proof.proves(&nonce, proof)),
        "a nonce that came within the wait, after a pause longer than a read, was not proven: {told:?}: look at line_of in crates/hive/src/daemon/launched/keeper.rs"
    );
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

/// Sends `bytes` on `stream` in `parts` parts, each after a pause of about a tenth of a second.
fn in_parts(
    stream: &TcpStream,
    bytes: &[u8],
    parts: usize,
    pauses: &mut impl Iterator<Item = u64>,
) -> std::io::Result<()> {
    let (_open, pause) = mpsc::channel::<()>();
    let size = bytes.len().div_ceil(parts).max(1);
    for part in bytes.chunks(size) {
        let _ = pause.recv_timeout(Duration::from_millis(pauses.next().unwrap_or(100)));
        (&*stream).write_all(part)?;
    }
    Ok(())
}

#[test]
fn a_hello_sent_in_parts_about_a_tenth_of_a_second_apart_is_proven_and_answered() {
    let home = Home::new("launched-keeper-parts").expect("a folder");
    let installed = installed(&home, waiting(true));
    let _orphans = Orphans::of(&installed);
    let started = Started::start(&spec(&installed, &home));
    let reach = started.reach();
    // Sixteen hellos at once, the nonce and the token of each in six parts, the parts 85 to 115
    // milliseconds apart: each read of the keeper that waits for a part waits about that long.
    let hellos: Vec<_> = (0..16_u64)
        .map(|each| {
            let reach = reach.clone();
            std::thread::spawn(move || {
                let mut pauses = (0..).map(move |at: u64| 85 + (each * 7 + at * 13) % 31);
                let stream =
                    TcpStream::connect((Ipv4Addr::LOCALHOST, reach.port)).expect("the keeper's port");
                stream.set_read_timeout(Some(WAIT)).expect("a bound of the reads");
                let nonce = Nonce::from_bytes([u8::try_from(each).expect("a byte"); 16]);
                if let Err(error) =
                    in_parts(&stream, format!("{}\n", nonce.text()).as_bytes(), 6, &mut pauses)
                {
                    return format!("the nonce is not sent: {error}");
                }
                let mut reader = BufReader::new(&stream);
                let proof = read_tell(&mut reader);
                if !matches!(&proof, Ok(Some((Tell::Proof { proof }, _))) if reach.proof.proves(&nonce, proof)) {
                    return format!("no proof: {proof:?}");
                }
                let mut words = format!("{}\n", reach.token).into_bytes();
                serde_json::to_writer(&mut words, &Ask::Follow { from: u64::MAX }).expect("an ask");
                words.push(b'\n');
                if let Err(error) = in_parts(&stream, &words, 6, &mut pauses) {
                    return format!("the token is not sent: {error}");
                }
                match read_tell(&mut reader) {
                    Ok(Some((Tell::Refused { why }, _))) if why == "the stream does not reach that byte" => {
                        "answered".to_owned()
                    }
                    other => format!("not answered: {other:?}"),
                }
            })
        })
        .collect();
    let outcomes: Vec<String> = hellos
        .into_iter()
        .map(|hello| hello.join().expect("a hello"))
        .collect();
    assert!(
        outcomes.iter().all(|outcome| outcome == "answered"),
        "a hello sent in parts was not proven and answered: {outcomes:?}: look at line_of in crates/hive/src/daemon/launched/keeper.rs"
    );
    let mut end = asked(&reach, &Ask::End);
    assert!(matches!(told_by(&mut end), Tell::Ended { .. }));
}

#[test]
fn a_refusal_of_the_hello_is_no_port_without_the_key() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
    let port = listener.local_addr().expect("the port's address").port();
    // It reads the nonce and refuses it, as a keeper does whose wait for the nonce passed.
    let refuser = std::thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            let _ = stream.set_read_timeout(Some(WAIT));
            let _ = BufReader::new(&stream).read_line(&mut String::new());
            let refused = Tell::Refused {
                why: "no nonce on the first line".into(),
            };
            let _ = write_tell(&mut &stream, &refused, &[]);
        }
    });
    let reach = Reach {
        port,
        token: "c3".repeat(32),
        proof: ProofKey::from_bytes([0x5e; 32]),
        keeper: 41,
        since: Timestamp::MIN,
    };
    let error =
        keeper::ask(&reach, &Ask::End).expect_err("a refused hello was taken for an answer");
    assert_eq!(
        error.kind(),
        ErrorKind::ConnectionAborted,
        "a refusal of the hello is not told apart from a port without the key: {error}: look at ask in crates/hive/src/daemon/launched/keeper.rs"
    );
    assert!(
        error.to_string().contains("no nonce on the first line"),
        "{error}"
    );
    let _ = refuser.join();
}
