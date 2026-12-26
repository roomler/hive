//! The commands of `hive daemon` over the program as a person runs it: start, stop and status, and
//! a daemon in the background that outlives the command that started it.
//!
//! Each test runs the program `hive` in a home of its own, and stops every daemon that it started,
//! also where it fails ([`Started`]). Each run of a command is bounded by a channel timeout, so a
//! command that waits on a pipe that a daemon holds fails its test, and never hangs it.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive::cli::client::Client;
use hive::daemon::command::{NOT_RUNNING, START_IN_SESSION};
use hive::daemon::harness::{Role, of_the_system};
use hive::daemon::home::{HOME_VAR, write_api_file};
use hive::daemon::kept::{KEPT_FILE, Kept, read_kept, write_kept};
use hive::daemon::lock::HomeLock;
use hive::daemon::logs::{LOG_FILE, LOGS};
use hive::daemon::sources::{Variable, created, pause, process, variable};
use hive::daemon::starting::{STARTING_FILE, Step, Word, word, write_word};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{API_FILE, ApiFile, Token};
use hive_api::contract::proof::ProofKey;
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;

/// The program.
pub(crate) fn hive() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_hive"))
}

/// The most that a test waits for one command to end, a channel timeout: far past the wait of the
/// command itself (`WAIT_MOST`), which only a failure reaches.
pub(crate) const COMMAND_MOST: Duration = Duration::from_secs(90);

/// What one command did.
#[derive(Debug)]
pub(crate) struct Ran {
    /// How it ended.
    pub(crate) status: ExitStatus,
    /// Its standard output, read to its end.
    pub(crate) output: String,
    /// Its standard error, read to its end.
    pub(crate) errors: String,
}

impl Ran {
    /// Its exit code.
    pub(crate) fn code(&self) -> Option<i32> {
        self.status.code()
    }
}

/// Runs `hive <words>` in `home`, with every standard stream a pipe of the test, and gives what it
/// did once it ended and each of its pipes reached its end. A run that does not end so within
/// [`COMMAND_MOST`] fails the test: a daemon that it started and that holds one of its pipes keeps
/// that pipe from its end.
///
/// An agent may run the tests, so a start in the shell of a session is let through.
pub(crate) fn run(home: &Path, words: &[&str]) -> Ran {
    run_below(home, words, "1", None)
}

/// [`run`] with `let_through` in the variable [`START_IN_SESSION`], and as a command that the harness
/// of the process `harness` started, where one is named.
pub(crate) fn run_below(
    home: &Path,
    words: &[&str],
    let_through: &str,
    harness: Option<u32>,
) -> Ran {
    run_in(home, words, let_through, harness, &[], None)
}

/// [`run_below`] with the variables `more`, which gives `says` each line of the standard output as it
/// comes.
fn run_in(
    home: &Path,
    words: &[&str],
    let_through: &str,
    harness: Option<u32>,
    more: &[(&str, &std::ffi::OsStr)],
    says: Option<mpsc::Sender<String>>,
) -> Ran {
    let mut command = Command::new(hive());
    if let Some(harness) = harness {
        command.env("CLAUDE_PID", harness.to_string());
    }
    let mut child = command
        .args(words)
        .envs(more.iter().copied())
        .env(HOME_VAR, home)
        .env(START_IN_SESSION, let_through)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|why| panic!("hive {} does not start: {why}", words.join(" ")));
    drop(child.stdin.take());
    let (done, ends) = mpsc::channel();
    let mut out = BufReader::new(child.stdout.take().expect("the pipe of the output"));
    let mut err = child.stderr.take().expect("the pipe of the errors");
    let reading = thread::spawn(move || {
        let mut output = String::new();
        let mut errors = String::new();
        let mut read = 0;
        while out.read_line(&mut output).is_ok_and(|more| more > 0) {
            if let Some(says) = &says {
                let _ = says.send(output[read..].to_owned());
            }
            read = output.len();
        }
        let _ = err.read_to_string(&mut errors);
        let _ = done.send((output, errors));
    });
    let ended = ends.recv_timeout(COMMAND_MOST);
    note(home);
    let Ok((output, errors)) = ended else {
        let _ = child.kill();
        let _ = child.wait();
        panic!(
            "hive {} did not end, or a pipe of it stayed open, within {COMMAND_MOST:?}",
            words.join(" ")
        );
    };
    let _ = reading.join();
    let status = child.wait().expect("the command ended");
    Ran {
        status,
        output,
        errors,
    }
}

/// The daemons that the commands of the tests started: each process that a `daemon.json` named
/// after a command, with its home.
static SEEN: Mutex<Vec<(PathBuf, Kept)>> = Mutex::new(Vec::new());

/// PROBE: a line past the capture of the tests.
pub(crate) fn says(line: &str) {
    use hive_core::clock::Clock as _;

    let now = hive::daemon::sources::SystemClock.now();
    let _ = writeln!(std::io::stderr(), "PROBE {now} {}", line.replace('\n', " | "));
}

/// PROBE: the command line of a process, asked of Windows at once, so that the kill after it is not late.
#[cfg(windows)]
#[allow(unsafe_code)]
fn command_of(id: u32) -> String {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtQueryInformationProcess(
            process: HANDLE,
            class: i32,
            into: *mut std::ffi::c_void,
            size: u32,
            needs: *mut u32,
        ) -> i32;
    }
    let mut words = vec![0_u64; 4096];
    let mut needs = 0;
    // SAFETY: the calls take an id, a handle that is open until it is closed here, and 32768 bytes.
    let status = unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
        if process.is_null() {
            return "not opened".to_owned();
        }
        // 60 is the command line: its length in bytes, a pointer, and the text after the two.
        let into = words.as_mut_ptr().cast();
        let status = NtQueryInformationProcess(process, 60, into, 32_768, &raw mut needs);
        CloseHandle(process);
        status
    };
    if status != 0 {
        return format!("not read, {status:#x}");
    }
    let length = usize::from(words[0] as u16) / 2;
    let text: Vec<u16> = words[2..]
        .iter()
        .flat_map(|word| (0..4).map(move |at| (word >> (16 * at)) as u16))
        .take(length)
        .collect();
    String::from_utf16_lossy(&text)
}

/// PROBE: whose process has the id of a daemon that a home noted, as that home goes.
fn says_whose(home: &Path, daemon: &Kept) {
    let of = home.file_name().unwrap_or_default().to_string_lossy();
    let id = daemon.process;
    let noted = daemon.started_at;
    let Some(made) = hive::daemon::sources::created(id) else {
        return says(&format!("end of {of}: {id} of {noted} is free"));
    };
    let program = program_of(id);
    if made <= noted {
        return says(&format!("end of {of}: {id} of {noted} is its own daemon still"));
    }
    if !program.as_ref().is_some_and(|program| same(program, hive())) {
        let name = program.as_deref().and_then(Path::file_name);
        return says(&format!("end of {of}: {id} of {noted} is GIVEN AGAIN at {made} to {name:?}"));
    }
    #[cfg(windows)]
    let line = command_of(id);
    #[cfg(not(windows))]
    let line = "";
    says(&format!(
        "end of {of}: {id} of {noted} is GIVEN AGAIN at {made} to HIVE: {line}"
    ));
}

/// Notes the daemon that the `daemon.json` of the home names now.
pub(crate) fn note(home: &Path) {
    if let Ok(Some(kept)) = read_kept(home) {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = (home.to_owned(), kept);
        if !seen.contains(&entry) {
            seen.push(entry);
        }
    }
}

/// A home in which the test starts daemons: its drop stops the daemon of the home with
/// `hive daemon stop`, and then ends every daemon that a `daemon.json` of the home named after a
/// command and that still runs, so that no daemon outlives a test that failed, also one whose lock did
/// not hold. A later process with the id of such a daemon is left alone ([`end_process`]). The home goes
/// after it.
pub(crate) struct Started {
    /// The folder of the home.
    pub(crate) folder: PathBuf,
    /// Dropped after the stop.
    _home: Home,
}

impl Started {
    /// A new home of the test, with this word in its name.
    pub(crate) fn new(word: &str) -> Self {
        let home = Home::new(word).expect("a home of the test");
        Self {
            folder: home.folder().to_owned(),
            _home: home,
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // Between two tries a starter holds nothing of the home, and its next daemon would.
        #[cfg(windows)]
        let tries = hive::daemon::again::stands(&self.folder);
        #[cfg(not(windows))]
        let tries = false;
        if tries || held(&self.folder) {
            let _ = run(&self.folder, &["daemon", "stop"]);
        }
        note(&self.folder);
        let seen: Vec<Kept> = {
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            let (these, others) = seen.drain(..).partition(|(home, _)| *home == self.folder);
            *seen = others;
            these.into_iter().map(|(_, daemon)| daemon).collect()
        };
        for daemon in seen {
            says_whose(&self.folder, &daemon);
            // A test may have written the file itself: only the program of the test ends.
            if program_of(daemon.process).is_some_and(|program| same(&program, hive())) {
                let ended = end_process(daemon.process, daemon.started_at);
                says(&format!("the end of it, by the mend: {} ended: {ended}", daemon.process));
            }
        }
    }
}

/// The daemon that the `daemon.json` of the home names, where that reads.
pub(crate) fn daemon_of(home: &Path) -> Option<Kept> {
    read_kept(home).ok().flatten()
}

/// Whether `now` is another daemon than `before`. The time of its start tells it, since the system may
/// give the id of a process that ended to the next one, as Windows does.
pub(crate) fn is_another(now: &Kept, before: &Kept) -> bool {
    (now.process, now.started_at) != (before.process, before.started_at)
}

/// A daemon that has the id of the one before it is another one, and the same one stays itself.
#[test]
fn a_daemon_is_another_one_by_the_time_of_its_start() {
    let at = |millis| Timestamp::from_unix_millis(millis).expect("a time");
    let before = Kept {
        port: 4317,
        process: 8,
        started_at: at(1_893_456_000_000),
    };
    let later = Kept {
        started_at: at(1_893_456_009_000),
        ..before
    };
    assert!(is_another(&later, &before), "the same id, given out again");
    assert!(!is_another(&before, &before));
}

/// Whether a process holds the lock of the home.
pub(crate) fn held(home: &Path) -> bool {
    HomeLock::probe(home).unwrap_or(false)
}

/// Whether two paths name one program.
fn same(one: &Path, other: &Path) -> bool {
    let full = |path: &Path| {
        std::fs::canonicalize(path)
            .unwrap_or_else(|_| path.to_owned())
            .to_string_lossy()
            .into_owned()
    };
    if cfg!(windows) {
        full(one).eq_ignore_ascii_case(&full(other))
    } else {
        full(one) == full(other)
    }
}

/// The program that a running process of this id runs, `None` where none runs.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of the system that name the program of a process, for the guard of the tests"
)]
fn program_of(process: u32) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt as _;

    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    // SAFETY: OpenProcess takes no pointer; a handle that is not null is closed below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    if handle.is_null() {
        return None;
    }
    let mut name = vec![0_u16; 32_768];
    let mut size = u32::try_from(name.len()).unwrap_or(u32::MAX);
    // SAFETY: the buffer holds `size` wide characters, and the handle is open.
    let named = unsafe { QueryFullProcessImageNameW(handle, 0, name.as_mut_ptr(), &raw mut size) };
    // SAFETY: the handle is open, and closed once.
    unsafe { CloseHandle(handle) };
    if named == 0 {
        return None;
    }
    let size = usize::try_from(size).ok()?;
    Some(PathBuf::from(OsString::from_wide(name.get(..size)?)))
}

/// The program that a running process of this id runs, `None` where none runs.
#[cfg(target_os = "linux")]
fn program_of(process: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{process}/exe")).ok()
}

/// The program that a running process of this id runs, `None` where none runs.
#[cfg(not(any(windows, target_os = "linux")))]
fn program_of(process: u32) -> Option<PathBuf> {
    let listed = Command::new("ps")
        .args(["-o", "comm=", "-p", &process.to_string()])
        .output()
        .ok()?;
    let program = String::from_utf8_lossy(&listed.stdout).trim().to_owned();
    (listed.status.success() && !program.is_empty()).then(|| PathBuf::from(program))
}

/// Whether the process that the system made at `made`, which runs, is the one that had its id at `at`.
/// The system gives the id of a process that ended to a later one, and only that one is made after `at`.
fn had_the_id(made: Option<Timestamp>, at: Timestamp) -> bool {
    made.is_some_and(|made| made <= at)
}

/// Ends the process that had the id `process` at `at`, as a daemon has at the start that its `daemon.json`
/// names, and says whether it still ran. A later process with that id is left alone: it may be the daemon
/// of another home, or a starter that waits to start one, and a program that the test started all the same.
pub(crate) fn end_process(process: u32, at: Timestamp) -> bool {
    if !had_the_id(created(process), at) {
        return false;
    }
    let id = process.to_string();
    #[cfg(windows)]
    let ended = Command::new("taskkill").args(["/PID", &id, "/F"]).output();
    #[cfg(not(windows))]
    let ended = Command::new("kill").args(["-9", &id]).output();
    drop(ended);
    true
}

/// Ends this daemon, which runs ([`end_process`]).
pub(crate) fn end_daemon(daemon: &Kept) {
    assert!(
        end_process(daemon.process, daemon.started_at),
        "the daemon that the test ends has ended before: {daemon:?}"
    );
}

/// A process that was made after the time at which a test knew its id is a later one, and one that has
/// ended is none.
#[test]
fn a_process_has_its_id_from_the_time_at_which_it_was_made() {
    let at = |millis| Timestamp::from_unix_millis(millis).expect("a time");
    let known = at(1_893_456_000_000);
    assert!(had_the_id(Some(at(1_893_455_999_990)), known), "the daemon");
    assert!(had_the_id(Some(known), known), "in the same millisecond");
    assert!(
        !had_the_id(Some(at(1_893_456_000_001)), known),
        "a later one"
    );
    assert!(!had_the_id(None, known), "it has ended");
}

/// The end of a home of the tests ends the daemon that its `daemon.json` names, and not a later process
/// of the program that got the id of that daemon, as the starter or the daemon of another home may.
#[test]
fn the_end_of_a_home_of_the_tests_leaves_a_later_process_with_the_id_of_its_daemon() {
    let other = Started::new("id-later");
    let started = run(&other.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let later = daemon_of(&other.folder).expect("a daemon");
    // The daemon of a home that goes had the same id a minute before.
    let before = Kept {
        started_at: Timestamp::from_unix_millis(later.started_at.unix_millis() - 60_000)
            .expect("a time"),
        ..later
    };
    let home = Started::new("id-before");
    write_kept(&home.folder, &before).expect("daemon.json is written");
    drop(home);
    let status = run(&other.folder, &["daemon", "status"]);
    assert_eq!(
        status.code(),
        Some(0),
        "the end of a home ended the daemon of another one: {status:?}"
    );
    assert_eq!(daemon_of(&other.folder), Some(later), "and it is the same");
    // A home that names the daemon itself, whose lock it does not hold, ends it.
    let home = Started::new("id-its-own");
    write_kept(&home.folder, &later).expect("daemon.json is written");
    drop(home);
    assert!(
        until(|| !had_the_id(created(later.process), later.started_at)),
        "the end of a home left its daemon"
    );
}

/// How many pauses of a tenth of a second a test waits at most for what nothing signals, a count
/// of `sources::pause`: a minute.
const LOOKS: u32 = 600;

/// Waits until `ready` holds, a pause apart, at most [`LOOKS`] times.
pub(crate) fn until(mut ready: impl FnMut() -> bool) -> bool {
    for _ in 0..LOOKS {
        if ready() {
            return true;
        }
        pause(Duration::from_millis(100));
    }
    ready()
}

/// The port of the daemon of the home, as its `api.json` names it, once it answers its proof.
pub(crate) fn answering(home: &Path) -> Option<u16> {
    let client = Client::find(home).ok()?;
    let answered = client
        .ask("GET", "/v1/installation", b"", Duration::from_secs(10))
        .ok()?;
    (answered.status == 200).then(|| read_kept(home).ok().flatten().map(|kept| kept.port))?
}

/// A process that runs the program `claude`, as the harness of a session does, until the test lets go of
/// it: the program of the test under that name, as a daemon of a home of its own.
pub(crate) struct Harness {
    child: std::process::Child,
    file: PathBuf,
    _home: Home,
}

impl Harness {
    /// The id of its process.
    pub(crate) fn id(&self) -> u32 {
        self.child.id()
    }

    pub(crate) fn start() -> Self {
        let home = Home::new("harness").expect("a home of the test");
        let file = home
            .folder()
            .join(format!("claude{}", std::env::consts::EXE_SUFFIX));
        // macOS may name any process of a file with two names by either of them, so there a second name
        // would make a harness of every daemon of the tests.
        let linked = !cfg!(target_os = "macos") && std::fs::hard_link(hive(), &file).is_ok();
        if !linked {
            std::fs::copy(hive(), &file).expect("the program of the test under another name");
        }
        let child = Command::new(&file)
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home.folder())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("the harness starts");
        // The system may name the program that started it until it runs its own.
        assert!(until(|| answering(home.folder()).is_some()), "it serves");
        Self {
            child,
            file,
            _home: home,
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

/// What the environment of the daemon `id` holds of the variable `name`.
pub(crate) fn variable_of(id: u32, name: &str) -> Variable {
    variable(process(id).expect("the daemon runs"), name)
}

/// A stand-in of `systemctl` on the `PATH` and the unit of the home in a folder of configuration of the
/// test, so that a start by the entry runs without the manager of the user. The real one is asked in
/// `logon.rs`. In the shell of a session a start and a restart go through the entry, and the daemon stands
/// below no harness. A restart stops nothing where the manager does not answer, nor where the unit runs
/// another program, and where the start fails after the stop it says that no daemon runs.
///
/// The stand-in starts the daemon in its home, as Hive starts one: under a measurement of the tests a
/// process with no environment writes its counts into the folder in which it runs.
#[cfg(target_os = "linux")]
#[test]
fn a_start_and_a_restart_in_a_session_go_through_the_unit_of_the_home() {
    use hive::daemon::install::{Entry, linux};

    let home = Started::new("start-by-unit");
    let harness = Harness::start();
    let beside = Home::new("systemctl").expect("a folder of the test");
    let at = |name: &str| beside.folder().join(name);
    let entry = Entry::of(hive(), &home.folder).expect("the entry of the home");
    let unit = linux::file(&entry, &at("config"));
    std::fs::create_dir_all(unit.parent().expect("a folder")).expect("a folder");
    std::fs::write(&unit, linux::unit(&entry)).expect("the unit is written");
    let tool = format!(
        r#"#!/bin/sh
case "$*" in
"--user show-environment") test ! -e '{away}' ;;
"--user start {name}.service")
    test ! -e '{masked}' || {{ echo 'the unit is masked' >&2; exit 1; }}
    cd '{home}' || exit 1
    env -i HOME='{user}' HIVE_HOME='{home}' setsid '{hive}' daemon --detached </dev/null >/dev/null 2>&1 & ;;
*) echo "not asked for: $*" >&2; exit 1 ;;
esac
"#,
        away = at("away").display(),
        masked = at("masked").display(),
        name = entry.name(),
        user = beside.folder().display(),
        home = home.folder.display(),
        hive = hive().display(),
    );
    // A shell writes it: a child of another test would inherit a file that this process holds open.
    std::fs::create_dir_all(at("bin")).expect("a folder");
    let mut writes = Command::new("sh")
        .args(["-c", "cat > \"$1\" && chmod +x \"$1\"", "sh"])
        .arg(at("bin").join("systemctl"))
        .stdin(Stdio::piped())
        .spawn()
        .expect("a shell runs");
    std::io::Write::write_all(
        &mut writes.stdin.take().expect("its input"),
        tool.as_bytes(),
    )
    .expect("it reads");
    assert!(writes.wait().expect("it ends").success());

    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::iter::once(at("bin")).chain(std::env::split_paths(&path));
    let path = std::env::join_paths(path).expect("a path");
    let config = at("config");
    let in_a_session = |word: &str| {
        let more = [
            ("PATH", path.as_os_str()),
            ("XDG_CONFIG_HOME", config.as_os_str()),
        ];
        run_in(
            &home.folder,
            &["daemon", word],
            "",
            Some(harness.id()),
            &more,
            None,
        )
    };
    let kept = || {
        let kept = read_kept(&home.folder).expect("daemon.json reads");
        kept.expect("a daemon wrote it")
    };
    let started = in_a_session("start");
    assert_eq!(started.code(), Some(0), "{started:?}");
    let first = kept();
    assert_eq!(variable_of(first.process, "CLAUDE_PID"), Variable::Unset);
    let again = in_a_session("restart");
    assert_eq!(again.code(), Some(0), "{again:?}");
    assert!(is_another(&kept(), &first), "another daemon serves");

    std::fs::write(at("away"), "").expect("the manager answers no more");
    let second = kept();
    let refused = in_a_session("restart");
    assert_eq!(refused.code(), Some(1), "{refused:?}");
    assert!(
        refused.errors.contains("no manager of the user"),
        "{refused:?}"
    );
    assert!(
        refused.errors.contains("The daemon is not stopped"),
        "{refused:?}"
    );
    assert!(answering(&home.folder).is_some(), "the daemon still runs");
    assert_eq!(kept(), second);

    std::fs::remove_file(at("away")).expect("it answers again");
    let another = Entry::of(&at("bin").join("systemctl"), &home.folder).expect("another entry");
    std::fs::write(&unit, linux::unit(&another)).expect("the unit runs another program");
    let refused = in_a_session("restart");
    assert_eq!(refused.code(), Some(1), "{refused:?}");
    assert!(
        refused
            .errors
            .contains("no start at logon for this program"),
        "{refused:?}"
    );
    assert!(answering(&home.folder).is_some(), "the daemon still runs");
    assert_eq!(kept(), second, "the unit of another program starts none");

    std::fs::write(&unit, linux::unit(&entry)).expect("the unit is that of the home again");
    std::fs::write(at("masked"), "").expect("the unit is masked");
    let failed = in_a_session("restart");
    assert_eq!(failed.code(), Some(1), "{failed:?}");
    assert!(failed.errors.contains("the unit is masked"), "{failed:?}");
    assert!(failed.errors.contains("none runs now"), "{failed:?}");
    assert!(
        !failed.errors.contains("Once hive daemon install"),
        "{failed:?}"
    );
    assert!(!held(&home.folder), "no daemon runs");
}

/// The stand-in of a harness is one, and a daemon that runs beside it is none, however often it is asked
/// and the system looks the file of the stand-in up. On macOS other stand-ins come and go meanwhile.
#[test]
fn a_stand_in_of_a_harness_makes_no_harness_of_a_daemon_beside_it() {
    let home = Started::new("beside-harness");
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let runs = read_kept(&home.folder).expect("daemon.json reads");
    let daemon = runs.expect("it runs").process;
    let harness = Harness::start();
    let role = |id: u32| of_the_system(process(id).expect("it runs"));
    let others = if cfg!(target_os = "macos") { 5 } else { 0 };
    thread::scope(|scope| {
        let come_and_go = scope.spawn(|| (0..others).for_each(|_| drop(Harness::start())));
        let mut asked = 0;
        while asked < 200 || !come_and_go.is_finished() {
            std::fs::metadata(&harness.file).expect("the file of the stand-in");
            assert_eq!(role(daemon), Role::Other, "the daemon {daemon}");
            assert_eq!(role(harness.id()), Role::Harness, "the stand-in");
            asked += 1;
        }
    });
}

/// In the shell of a session, in a home with no start at logon, a start is refused and starts nothing,
/// and a restart is refused before it stops anything. Where the variable of the tests lets the start
/// through, the daemon says so in its log.
#[test]
fn a_start_and_a_restart_in_a_session_are_refused_without_a_start_at_logon() {
    let home = Started::new("start-in-session");
    let harness = Harness::start();
    let id = harness.id();
    let names = format!("the process {id}");
    let refused = |word: &str| {
        let ran = run_below(&home.folder, &["daemon", word], "", Some(id));
        assert_eq!(ran.code(), Some(1), "{word}: {ran:?}");
        assert!(ran.errors.contains(&names), "{word}: {ran:?}");
        let way = format!("Type hive daemon {word} in a terminal that no session started");
        assert!(ran.errors.contains(&way), "{word}: {ran:?}");
    };
    refused("start");
    assert!(!held(&home.folder), "no daemon was started");
    let started = run_below(&home.folder, &["daemon", "start"], "1", Some(id));
    assert_eq!(started.code(), Some(0), "{started:?}");
    let runs = read_kept(&home.folder).expect("daemon.json reads");
    let daemon = runs.as_ref().expect("it runs").process;
    for name in ["CLAUDE_PID", START_IN_SESSION] {
        assert_eq!(variable_of(daemon, name), Variable::Unset, "{name}");
    }
    refused("restart");
    assert!(answering(&home.folder).is_some(), "the daemon still runs");
    assert_eq!(read_kept(&home.folder).expect("daemon.json reads"), runs);
    let log = home.folder.join(LOGS).join(LOG_FILE);
    let log = std::fs::read_to_string(log).expect("the log of the home");
    assert!(log.contains("started in the shell of a session"), "{log}");
    assert!(log.contains(&names), "{log}");
}

#[test]
fn start_is_done_when_the_daemon_answers_and_again_when_it_ran_already() {
    let home = Started::new("start");
    let first = run(&home.folder, &["daemon", "start"]);
    assert_eq!(first.code(), Some(0), "start is done: {first:?}");
    assert!(
        first.output.contains("started in"),
        "start says that it started the daemon: {first:?}"
    );
    let port = answering(&home.folder).expect("the daemon answers once start is done");
    let kept = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    assert!(
        first.output.contains(&format!("127.0.0.1:{port}"))
            && first.output.contains(&kept.process.to_string()),
        "start names the port and the process: {first:?}"
    );
    let again = run(&home.folder, &["daemon", "start"]);
    assert_eq!(again.code(), Some(0), "start is done again: {again:?}");
    assert!(
        again.output.contains("runs already"),
        "a start where the daemon answers starts none: {again:?}"
    );
    assert_eq!(
        read_kept(&home.folder).expect("daemon.json reads"),
        Some(kept),
        "the daemon that runs is the first"
    );
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "stop is done: {stopped:?}");
    assert!(
        !held(&home.folder),
        "no daemon holds the home after the stop"
    );
}

/// The first start on a new node: `hive daemon start` in a home that is not there yet, nor the
/// folder above it, makes the home and starts the daemon in it, which answers.
#[test]
fn start_in_a_home_that_is_not_there_yet_makes_it_and_starts_the_daemon() {
    let place = Home::new("start-new").expect("a folder of the test");
    let home = Started {
        folder: place.folder().join("not-yet").join("home"),
        _home: place,
    };
    assert!(
        !home.folder.exists(),
        "the home is not there before the start"
    );
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(
        started.code(),
        Some(0),
        "start is done in a home that was not there: {started:?}"
    );
    assert!(home.folder.is_dir(), "the start made the home");
    assert!(
        answering(&home.folder).is_some(),
        "the daemon started in the new home answers"
    );
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "stop is done: {stopped:?}");
    assert!(
        !held(&home.folder),
        "no daemon holds the home after the stop"
    );
}

#[test]
fn stop_waits_for_the_lock_of_the_home_and_is_done_where_none_runs() {
    let home = Started::new("stop");
    let none = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(
        none.code(),
        Some(0),
        "stop where none runs is done: {none:?}"
    );
    assert!(none.output.contains("no daemon runs"), "{none:?}");
    let nowhere = run(&home.folder.join("missing"), &["daemon", "stop"]);
    assert_eq!(
        nowhere.code(),
        Some(0),
        "stop of a home that is not there is done: {nowhere:?}"
    );
    // A daemon in the foreground, which a stop from another command line stops.
    let mut foreground = Foreground::start(&home.folder);
    assert!(
        until(|| answering(&home.folder).is_some()),
        "the daemon in the foreground answers"
    );
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "stop is done: {stopped:?}");
    assert!(stopped.output.contains("stopped in"), "{stopped:?}");
    assert!(
        !held(&home.folder),
        "stop is done once the lock of the home is free"
    );
    assert!(
        !home.folder.join(API_FILE).exists(),
        "the stopped daemon took its api.json"
    );
    let ended = foreground.ended();
    assert_eq!(ended.code(), Some(0), "the stopped daemon ended well");
    // An api.json that a killed daemon left, at a port where nothing listens.
    let free = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = free.local_addr().expect("an address").port();
    drop(free);
    write_api_file(
        &home.folder,
        &ApiFile {
            api: MAJOR,
            port,
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([9; 32]),
        },
    )
    .expect("an api.json that a killed daemon left");
    let stale = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(
        stale.code(),
        Some(0),
        "stop beside an api.json that a killed daemon left is done: {stale:?}"
    );
}

#[test]
fn status_ends_with_three_where_no_daemon_runs() {
    let home = Started::new("status");
    let none = run(&home.folder, &["daemon", "status"]);
    assert_eq!(
        none.code(),
        Some(i32::from(NOT_RUNNING)),
        "status where no daemon runs: {none:?}"
    );
    assert!(none.errors.contains("no daemon runs"), "{none:?}");
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let runs = run(&home.folder, &["daemon", "status"]);
    assert_eq!(
        runs.code(),
        Some(0),
        "status where the daemon runs: {runs:?}"
    );
    let kept = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    assert!(
        runs.output.contains(&format!("127.0.0.1:{}", kept.port))
            && runs
                .output
                .contains(&format!("the process {}", kept.process))
            && runs.output.contains("the build "),
        "status names the port, the process and the build: {runs:?}"
    );
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    let after = run(&home.folder, &["daemon", "status"]);
    assert_eq!(after.code(), Some(i32::from(NOT_RUNNING)), "{after:?}");
}

/// A daemon that reads its events answers nobody for minutes on a home of many, and says so in its
/// home. The process of the test stands for it, and writes its word: `status` says that the daemon
/// starts and how far it is, and `start` starts no second daemon beside it, and waits for the one
/// of the home, here a daemon in the foreground, until it answers.
#[test]
fn start_waits_for_a_daemon_that_says_that_it_starts_and_starts_none_beside_it() {
    let home = Started::new("starts");
    let starts = Word {
        process: process(std::process::id()).expect("the system names the process of the test"),
        step: Step::Reads {
            read: 120,
            of: 1800,
        },
    };
    write_word(&home.folder, &starts).expect("the word is written");
    let status = run(&home.folder, &["daemon", "status"]);
    assert_eq!(status.code(), Some(i32::from(NOT_RUNNING)), "{status:?}");
    assert!(
        status.errors.contains("it has read 120 of its 1800 events")
            && !status.errors.contains("no daemon runs"),
        "status says that the daemon starts: {status:?}"
    );
    let folder = home.folder.clone();
    let (says, said) = mpsc::channel();
    let start =
        thread::spawn(move || run_in(&folder, &["daemon", "start"], "1", None, &[], Some(says)));
    // `start` looks at the lock of the home before it waits, and holds it for that instant. A daemon that
    // starts just then takes the process of the test, whose word stands there, for the one that holds the
    // lock, and ends. Once `start` says that it waits it looks at the lock no more.
    let waits = said
        .recv_timeout(COMMAND_MOST)
        .expect("start says that it waits for the daemon");
    assert!(
        waits.contains("it has read 120 of its 1800 events")
            && waits.contains("This command waits for it"),
        "{waits}"
    );
    let mut foreground = Foreground::start(&home.folder);
    let started = start.join().expect("the command ran");
    assert_eq!(started.code(), Some(0), "start is done: {started:?}");
    let kept = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    assert!(
        started.output.contains(&kept.process.to_string()),
        "start names the daemon that answers: {started:?}"
    );
    assert!(
        !home.folder.join("logs").join("daemon.log").exists(),
        "start started no daemon in the background, which writes the log of its home"
    );
    assert_eq!(word(&home.folder), None, "the daemon took its word back");
    assert!(!home.folder.join(STARTING_FILE).exists());
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "stop is done: {stopped:?}");
    assert_eq!(foreground.ended().code(), Some(0));
}

/// A stop of a daemon that starts waits until the daemon takes a stop, and does not say that none
/// runs: the test holds the lock of the home and the word of a start, as such a daemon does, and
/// lets go of both after a second. That the wait goes on beyond the bound for a daemon that says
/// nothing is held by the tests of `command.rs`, which take no real time.
#[test]
fn stop_waits_for_a_daemon_that_says_that_it_starts() {
    let home = Started::new("stop-starts");
    let lock = HomeLock::take(&home.folder).expect("the lock of the home");
    let starts = Word {
        process: process(std::process::id()).expect("the system names the process of the test"),
        step: Step::Opens,
    };
    write_word(&home.folder, &starts).expect("the word is written");
    let folder = home.folder.clone();
    let stop = thread::spawn(move || run(&folder, &["daemon", "stop"]));
    pause(Duration::from_secs(1));
    assert!(
        !stop.is_finished(),
        "the stop waits while the daemon starts"
    );
    std::fs::remove_file(home.folder.join(STARTING_FILE)).expect("the word goes");
    drop(lock);
    let stopped = stop.join().expect("the command ran");
    assert_eq!(stopped.code(), Some(0), "stop is done: {stopped:?}");
}

#[test]
fn a_daemon_started_in_the_background_outlives_the_command_and_holds_none_of_its_handles() {
    let home = Started::new("background");
    // The run reads every pipe of the command to its end: a daemon that held one would keep it
    // open, and fail the run.
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let kept = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    assert!(
        answering(&home.folder).is_some(),
        "the daemon outlives the command that started it"
    );
    assert!(held(&home.folder), "the daemon holds the lock of its home");
    #[cfg(target_os = "linux")]
    {
        let session = |stat: &str| -> String {
            // The fields after the name of the program, which ends with its last parenthesis.
            let rest = &stat[stat.rfind(')').expect("a stat") + 2..];
            rest.split(' ').nth(3).expect("the session").to_owned()
        };
        let own = std::fs::read_to_string("/proc/self/stat").expect("the stat of the test");
        let its = std::fs::read_to_string(format!("/proc/{}/stat", kept.process))
            .expect("the stat of the daemon");
        assert_ne!(
            session(&own),
            session(&its),
            "the daemon begins a session of its own"
        );
        assert_eq!(
            session(&its),
            kept.process.to_string(),
            "the daemon leads its session"
        );
        for stream in 0..3 {
            let target = std::fs::read_link(format!("/proc/{}/fd/{stream}", kept.process))
                .expect("a standard stream of the daemon");
            assert_eq!(
                target,
                Path::new("/dev/null"),
                "each standard stream of the daemon is the null device"
            );
        }
    }
    let log = std::fs::read_to_string(home.folder.join("logs").join("daemon.log"))
        .expect("the daemon in the background writes the log of its home");
    assert!(
        log.contains(&format!("listens on 127.0.0.1:{}", kept.port)),
        "the log says where the daemon listens: {log}"
    );
    let stopped = run(&home.folder, &["daemon", "stop"]);
    assert_eq!(stopped.code(), Some(0), "{stopped:?}");
    assert!(
        home.folder.join(KEPT_FILE).exists(),
        "daemon.json stays for the next start"
    );
}

/// Sends `message` to `window` as the system sends it at a logoff, and gives the answer once the
/// procedure of the window returned, or `None` where it did not within [`COMMAND_MOST`], a timeout
/// of the call.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the call of Windows that sends a window a message, as the system sends it"
)]
fn sent_to(
    window: windows_sys::Win32::Foundation::HWND,
    message: u32,
    word: usize,
) -> Option<usize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ENDSESSION_LOGOFF, SMTO_NORMAL, SendMessageTimeoutW,
    };

    let long = isize::try_from(ENDSESSION_LOGOFF).unwrap_or(0);
    let most = u32::try_from(COMMAND_MOST.as_millis()).unwrap_or(u32::MAX);
    let mut result = 0_usize;
    // SAFETY: the call takes the handle and the words by value, and writes the answer into
    // `result`, which outlives it.
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            message,
            word,
            long,
            SMTO_NORMAL,
            most,
            &raw mut result,
        )
    };
    (sent != 0).then_some(result)
}

/// The window of the daemon of the process `process` (`hive::daemon::session`), `None` where it
/// has none.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "the calls of Windows that find a window of a class and name its process"
)]
fn window_of(process: u32) -> Option<windows_sys::Win32::Foundation::HWND> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};

    let class: Vec<u16> = hive::daemon::session::CLASS
        .encode_utf16()
        .chain([0])
        .collect();
    let mut window = std::ptr::null_mut();
    loop {
        // SAFETY: the class ends with a zero and outlives the call; the window after which the
        // search goes on is the one that the call before gave, or none.
        window = unsafe {
            FindWindowExW(
                std::ptr::null_mut(),
                window,
                class.as_ptr(),
                std::ptr::null(),
            )
        };
        if window.is_null() {
            return None;
        }
        let mut its = 0_u32;
        // SAFETY: the window is one that the search gave, and the id is written into `its`.
        unsafe { GetWindowThreadProcessId(window, &raw mut its) };
        if its == process {
            return Some(window);
        }
    }
}

/// On Windows a daemon in the background, which has no console, learns of the end of the session of
/// its user through its window, and lets the session end only once it stopped cleanly: `api.json`
/// is gone, the lock of the home is free, and the next start finds a store that was closed. The
/// test sends the window what the system sends at a logoff; the session of the person goes on.
#[cfg(windows)]
#[test]
fn a_daemon_in_the_background_stops_cleanly_at_the_end_of_the_session_before_it_lets_it_end() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{WM_ENDSESSION, WM_QUERYENDSESSION};

    let home = Started::new("session");
    let started = run(&home.folder, &["daemon", "start"]);
    assert_eq!(started.code(), Some(0), "{started:?}");
    let kept = read_kept(&home.folder)
        .expect("daemon.json reads")
        .expect("daemon.json is written");
    let window = window_of(kept.process).expect("the daemon has a window of its own");
    assert_eq!(
        sent_to(window, WM_QUERYENDSESSION, 0),
        Some(1),
        "the daemon lets the session end"
    );
    assert!(
        home.folder.join(API_FILE).exists(),
        "the question before the end stops nothing"
    );
    assert_eq!(
        sent_to(window, WM_ENDSESSION, 1),
        Some(0),
        "the window answers the end of the session within {COMMAND_MOST:?}"
    );
    assert!(
        !home.folder.join(API_FILE).exists(),
        "api.json is gone before the window lets the session end"
    );
    assert!(
        !held(&home.folder),
        "the lock of the home is free before the window lets the session end"
    );
    assert!(
        until(|| program_of(kept.process).is_none()),
        "the daemon ends after the end of the session"
    );
    let again = run(&home.folder, &["daemon", "start"]);
    assert_eq!(again.code(), Some(0), "{again:?}");
    let log = home.folder.join("logs").join("daemon.log");
    let read = || std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        until(|| read().matches("listens on 127.0.0.1:").count() == 2),
        "the log says where each daemon listens: {}",
        read()
    );
    assert!(
        !read().contains("did not stop cleanly") && !read().contains("did not close cleanly"),
        "the daemon closed its store before the session ended: {}",
        read()
    );
}

/// A daemon that runs in the foreground with `--until-stdin-ends`, whose standard input the test
/// holds. Its drop ends its input, and ends it where it does not end then.
pub(crate) struct Foreground {
    child: Option<Child>,
}

impl Foreground {
    /// Starts `hive daemon --until-stdin-ends` in `home`.
    pub(crate) fn start(home: &Path) -> Self {
        let child = Command::new(hive())
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|why| panic!("the daemon in the foreground does not start: {why}"));
        Self { child: Some(child) }
    }

    /// Waits within [`COMMAND_MOST`] until the daemon ends, and gives how it ended, with its
    /// standard error.
    pub(crate) fn ended(&mut self) -> Ran {
        let mut child = self.child.take().expect("a daemon that runs");
        let mut err = child.stderr.take().expect("the pipe of its errors");
        let (done, ends) = mpsc::channel();
        thread::spawn(move || {
            let mut errors = String::new();
            let _ = err.read_to_string(&mut errors);
            let _ = done.send(errors);
        });
        let Ok(errors) = ends.recv_timeout(COMMAND_MOST) else {
            let _ = child.kill();
            let _ = child.wait();
            panic!("the daemon in the foreground did not end within {COMMAND_MOST:?}");
        };
        let status = child.wait().expect("the daemon ended");
        Ran {
            status,
            output: String::new(),
            errors,
        }
    }
}

impl Drop for Foreground {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            if let Some(mut input) = child.stdin.take() {
                let _ = input.write_all(b"");
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
