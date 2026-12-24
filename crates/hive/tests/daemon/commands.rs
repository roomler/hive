//! The commands of `hive daemon` over the program as a person runs it: start, stop and status, and
//! a daemon in the background that outlives the command that started it.
//!
//! Each test runs the program `hive` in a home of its own, and stops every daemon that it started,
//! also where it fails ([`Started`]). Each run of a command is bounded by a channel timeout, so a
//! command that waits on a pipe that a daemon holds fails its test, and never hangs it.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, PoisonError, mpsc};
use std::thread;
use std::time::Duration;

use hive::cli::client::Client;
use hive::daemon::command::NOT_RUNNING;
use hive::daemon::home::{HOME_VAR, write_api_file};
use hive::daemon::kept::{KEPT_FILE, read_kept};
use hive::daemon::lock::HomeLock;
use hive::daemon::sources::{pause, process};
use hive::daemon::starting::{STARTING_FILE, Step, Word, word, write_word};
use hive_api::contract::MAJOR;
use hive_api::contract::door::{API_FILE, ApiFile, Token};
use hive_api::contract::proof::ProofKey;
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
pub(crate) fn run(home: &Path, words: &[&str]) -> Ran {
    let mut child = Command::new(hive())
        .args(words)
        .env(HOME_VAR, home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|why| panic!("hive {} does not start: {why}", words.join(" ")));
    drop(child.stdin.take());
    let (done, ends) = mpsc::channel();
    let mut out = child.stdout.take().expect("the pipe of the output");
    let mut err = child.stderr.take().expect("the pipe of the errors");
    let reading = thread::spawn(move || {
        let mut output = String::new();
        let mut errors = String::new();
        let _ = out.read_to_string(&mut output);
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
static SEEN: Mutex<Vec<(PathBuf, u32)>> = Mutex::new(Vec::new());

/// Notes the process that the `daemon.json` of the home names now.
pub(crate) fn note(home: &Path) {
    if let Ok(Some(kept)) = read_kept(home) {
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = (home.to_owned(), kept.process);
        if !seen.contains(&entry) {
            seen.push(entry);
        }
    }
}

/// A home in which the test starts daemons: its drop stops the daemon of the home with
/// `hive daemon stop`, and then ends every process of the program of the test that a
/// `daemon.json` of the home named after a command and that still runs, so that no daemon outlives
/// a test that failed, also one whose lock did not hold. The home goes after it.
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
        let seen: Vec<u32> = {
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            let (these, others) = seen.drain(..).partition(|(home, _)| *home == self.folder);
            *seen = others;
            these.into_iter().map(|(_, process)| process).collect()
        };
        for process in seen {
            // A process that ended may give its id to another: only the program of the test ends.
            if program_of(process).is_some_and(|program| same(&program, hive())) {
                end_process(process);
            }
        }
    }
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

/// Ends the process of this id, a daemon of a home of the test.
pub(crate) fn end_process(process: u32) {
    let id = process.to_string();
    #[cfg(windows)]
    let ended = Command::new("taskkill").args(["/PID", &id, "/F"]).output();
    #[cfg(not(windows))]
    let ended = Command::new("kill").args(["-9", &id]).output();
    drop(ended);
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
    let start = thread::spawn(move || run(&folder, &["daemon", "start"]));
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
