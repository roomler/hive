//! The words of `hive daemon`: the daemon in the foreground, and the commands that start, stop,
//! restart, look at, install and uninstall the daemon of a home.
//!
//! - `hive daemon [--until-stdin-ends] [--detached] [--dev [<origin>]] [--home <home>]` serves in
//!   the foreground until it is stopped. It ends with 0 after a clean stop and with 1 where it
//!   could not start; under `--detached` with 0 also where a daemon of the home runs already.
//! - `hive daemon start` starts the daemon detached and waits until it answers. It ends with 0
//!   where it answers, also where it ran already.
//! - `hive daemon stop` asks the daemon to stop and waits until the lock of the home is free. It
//!   ends with 0 where no daemon runs any more.
//! - `hive daemon restart` is `stop`, then `start`, and ends as `start` does.
//! - `hive daemon status` says whether a daemon of the home runs, its port, process and build. It
//!   ends with 0 where it runs and with 3 where none runs.
//! - `hive daemon install` starts the daemon at each logon of the user, and now. It ends with 0,
//!   also where it was installed.
//! - `hive daemon uninstall` stops it and removes every entry that `install` made. It ends with 0,
//!   also where nothing was installed.
//!
//! Where the home holds a key of the hooks of the type `http` (`hook_key.rs`), a profile of the
//! home may send its hooks to the daemon in that form, and each such hook is lost while the daemon
//! is down: `stop` says so before it stops the daemon, and `uninstall` says so and ends with 1
//! before it removes anything, so that `hive setup claude --undo` takes such hooks out first.
//!
//! `--detached` writes what the daemon says to the logs of the home (`logs.rs`) and, on Windows,
//! lets go of the console where the system gave it one. It is what `start` and the entries of `install`
//! run. A daemon that runs detached and finds the home held by another ends with 0: the home is
//! served, so an entry of `install` that starts again after a failure does not start again for
//! that. `--dev` admits the origin of the dev server of the web UI (`ui.rs`). `--home` names the
//! home in place of `HIVE_HOME`, for the task of Windows, which sets no variable. Any other words
//! are answered with [`USAGE`] and the code 2.
//!
//! `install` and `uninstall` register and remove the entry of the home on this system
//! (`install/`): `install` waits, as `start` does, until the daemon answers, and `uninstall`
//! stops the daemon of the home once its entry is gone.
//!
//! `stop` asks over the API's own door, with the token of `api.json`, at the daemon's own path
//! `POST /daemon/stop` (`paths.rs`), so that it works alike on the three systems. A daemon that
//! does not answer is not killed: the command says so and ends with 1.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;

use super::background::{program, spawn_detached};
use super::hook_key;
use super::install::{self, Done, Entry, Warning};
use super::kept::read_kept;
use super::listen::{self, Config, HomeHeld};
use super::lock::HomeLock;
use super::logs::{LOG_FILE, LOGS};
use super::paths::STOP;
use super::sources::{SystemClock, SystemEntropy, pause};
use crate::cli::client::{Client, NotTheDaemon};

/// What `hive daemon` prints where it does not know its words.
pub const USAGE: &str = "usage: hive daemon [--until-stdin-ends] [--detached] [--dev [<origin>]] [--home <home>] | hive daemon start | stop | restart | status | install | uninstall\n";

/// The code of `hive daemon status` where no daemon of the home runs, as the status of a service
/// says it on Linux.
pub const NOT_RUNNING: u8 = 3;

/// How long `start` waits for the daemon to answer, and `stop` for the lock of the home to be
/// free. A real-time wait of a command line, on `Deadline` of `sources.rs`.
pub const WAIT_MOST: Duration = Duration::from_secs(15);

/// The pause between two looks of a command at the daemon that it waits for: [`WAIT_MOST`] is a
/// count of these (`sources::pause`), so no command reads a clock.
const LOOK_PAUSE: Duration = Duration::from_millis(100);

/// How long one request of a command waits for each step of its answer, a timeout of its socket.
const ASK_WAIT: Duration = Duration::from_secs(5);

/// How many lines of the log of the home a command shows where the daemon that it started ended
/// before it answered.
const LOG_LINES: usize = 12;

/// The origin of the dev server that `--dev` admits where it names none: that of the dev server of
/// the web UI, as the check of the test kit names it.
pub const DEV_ORIGIN: &str = "http://localhost:5173";

/// One command line of `hive daemon`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    /// Serve in the foreground.
    Run(Run),
    /// Start detached.
    Start,
    /// Stop the running daemon.
    Stop,
    /// Stop, then start.
    Restart,
    /// Say whether a daemon runs.
    Status,
    /// Start at each logon.
    Install,
    /// Undo `install`.
    Uninstall,
}

/// How the daemon serves in the foreground.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Run {
    /// It stops when its standard input ends, as the runner of the test kit stops it.
    pub until_stdin_ends: bool,
    /// It writes to the logs of the home and holds no console.
    pub detached: bool,
    /// The origin of a dev server of the web UI that the door admits.
    pub dev: Option<String>,
    /// The home, named in place of `HIVE_HOME`.
    pub home: Option<PathBuf>,
}

impl Command {
    /// The command of the words after `daemon`, or `None` for words that name none.
    pub fn parse(words: &[&str]) -> Option<Self> {
        match words {
            ["start"] => Some(Self::Start),
            ["stop"] => Some(Self::Stop),
            ["restart"] => Some(Self::Restart),
            ["status"] => Some(Self::Status),
            ["install"] => Some(Self::Install),
            ["uninstall"] => Some(Self::Uninstall),
            flags => Self::run_of(flags).map(Self::Run),
        }
    }

    /// The flags of a run in the foreground, each at most once, in any order.
    fn run_of(flags: &[&str]) -> Option<Run> {
        let mut run = Run::default();
        let mut rest = flags.iter().peekable();
        while let Some(flag) = rest.next() {
            match *flag {
                "--until-stdin-ends" if !run.until_stdin_ends => run.until_stdin_ends = true,
                "--detached" if !run.detached => run.detached = true,
                "--dev" if run.dev.is_none() => {
                    let origin = rest.next_if(|word| !word.starts_with("--"));
                    run.dev = Some(origin.map_or(DEV_ORIGIN, |origin| *origin).to_owned());
                }
                "--home" if run.home.is_none() => {
                    run.home = Some(PathBuf::from(*rest.next().filter(|home| !home.is_empty())?));
                }
                _ => return None,
            }
        }
        Some(run)
    }
}

/// Runs `hive daemon` with the words after `daemon`, in the home `home`. What it prints goes to
/// `output`, what goes wrong to `errors`.
pub fn run(
    home: &Path,
    words: &[&str],
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let Some(command) = Command::parse(words) else {
        let _ = errors.write_all(USAGE.as_bytes());
        return ExitCode::from(2);
    };
    match command {
        Command::Run(run) => {
            let config = Config {
                home: run.home.unwrap_or_else(|| home.to_path_buf()),
                until_stdin_ends: run.until_stdin_ends,
                detached: run.detached,
                dev: run.dev,
            };
            match listen::run(&config, Arc::new(SystemClock), Arc::new(SystemEntropy)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    let _ = writeln!(errors, "hive daemon: {error}");
                    // The home is served: an entry that starts again after a failure stops here.
                    if config.detached && HomeHeld::of(&error) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
            }
        }
        Command::Start => start(home, output, errors),
        Command::Stop => {
            if hook_key::in_home(home) {
                let _ = writeln!(errors, "hive daemon stop: {}", hook_key::DOWN_LINE);
            }
            stop(home, output, errors)
        }
        Command::Restart => match stop(home, output, errors) {
            stopped if stopped == ExitCode::SUCCESS => start(home, output, errors),
            failed => failed,
        },
        Command::Status => status(home, output, errors),
        Command::Install => installed(home, output, errors),
        Command::Uninstall => uninstalled(home, output, errors),
    }
}

/// Whether the daemon of a home answers `GET /v1/installation` with the proof of its nonce.
#[cfg_attr(
    not(any(windows, target_os = "macos")),
    allow(
        dead_code,
        reason = "systemd starts a unit as it is enabled, so only the registrations of Windows and macOS ask whether the daemon answers"
    )
)]
pub(crate) fn answers(home: &Path) -> bool {
    answering(home).is_some()
}

/// The entry of the home for the program that runs now, or the error said.
fn entry_of(home: &Path, words: &str, errors: &mut dyn Write) -> Option<Entry> {
    match program().and_then(|program| Entry::of(&program, home)) {
        Ok(entry) => Some(entry),
        Err(error) => {
            let _ = writeln!(
                errors,
                "hive daemon {words}: the entry of the home {} is not known: {error}",
                home.display()
            );
            None
        }
    }
}

/// `hive daemon install`: registers the entry of the home, which starts the daemon now where none
/// runs, and waits within [`WAIT_MOST`] until the daemon answers.
fn installed(home: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    let Some(entry) = entry_of(home, "install", errors) else {
        return ExitCode::FAILURE;
    };
    let (done, warnings) = match install::install(&entry) {
        Ok(done) => done,
        Err(error) => {
            let _ = writeln!(
                errors,
                "hive daemon install: the entry {} was not registered: {error}",
                entry.name()
            );
            return ExitCode::FAILURE;
        }
    };
    for warning in warnings {
        match warning {
            Warning::NoLingering => {
                let _ = writeln!(
                    output,
                    "hive daemon: lingering is off for this user, so the daemon ends at logout and starts at the next logon: loginctl enable-linger keeps it running"
                );
            }
        }
    }
    let said = match done {
        Done::AlreadyInstalled => "was installed already",
        _ => "is installed",
    };
    for _ in 0..looks() {
        if let Some((_, installation)) = answering(&entry.home) {
            let _ = writeln!(
                output,
                "hive daemon: the entry {} {said}, and starts the daemon of {} at each logon. It runs {}",
                entry.name(),
                entry.home.display(),
                named(&entry.home, &installation)
            );
            return ExitCode::SUCCESS;
        }
        pause(LOOK_PAUSE);
    }
    let _ = writeln!(
        errors,
        "hive daemon install: the entry {} {said}, but its daemon did not answer within {} s. The end of its log:\n{}",
        entry.name(),
        WAIT_MOST.as_secs(),
        log_end(&entry.home)
    );
    ExitCode::FAILURE
}

/// `hive daemon uninstall`: removes the entry of the home, and then stops its daemon. The data and
/// the logs of the home stay.
fn uninstalled(home: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    let Some(entry) = entry_of(home, "uninstall", errors) else {
        return ExitCode::FAILURE;
    };
    if hook_key::in_home(&entry.home) {
        let _ = writeln!(
            errors,
            "hive daemon uninstall: {}. Run `hive setup claude --undo` for those profiles first, or remove {} where no profile sends its hooks so; nothing is uninstalled",
            hook_key::DOWN_LINE,
            entry.home.join(hook_key::FILE).display()
        );
        return ExitCode::FAILURE;
    }
    let done = match install::uninstall(&entry) {
        Ok(done) => done,
        Err(error) => {
            let _ = writeln!(
                errors,
                "hive daemon uninstall: the entry {} was not removed: {error}",
                entry.name()
            );
            return ExitCode::FAILURE;
        }
    };
    let said = match done {
        Done::NothingInstalled => format!("no entry {} was installed", entry.name()),
        _ => format!("the entry {} is removed", entry.name()),
    };
    let _ = writeln!(output, "hive daemon: {said}");
    stop(&entry.home, output, errors)
}

/// The daemon of a home that answers `GET /v1/installation` with the proof of its nonce, and the
/// body of its answer: `None` where none does.
fn answering(home: &Path) -> Option<(Client, Value)> {
    let client = Client::find(home).ok()?;
    let answered = client
        .ask("GET", "/v1/installation", b"", ASK_WAIT)
        .ok()
        .filter(|answered| answered.status == 200)?;
    let body = serde_json::from_slice(&answered.body).unwrap_or(Value::Null);
    Some((client, body))
}

/// The line that names a daemon that answers: its port, its process and when it started, as its
/// `daemon.json` says, and its build, as it answered.
fn named(home: &Path, installation: &Value) -> String {
    let build = installation
        .get("build")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    match read_kept(home) {
        Ok(Some(kept)) => format!(
            "on 127.0.0.1:{}, the process {} since {}, the build {build}",
            kept.port, kept.process, kept.started_at
        ),
        _ => format!("the build {build}"),
    }
}

/// `hive daemon start`: done where the daemon of the home answers already, and else once the one
/// that it starts detached answers, within [`WAIT_MOST`].
fn start(home: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    if let Some((_, installation)) = answering(home) {
        let _ = writeln!(
            output,
            "hive daemon: runs already in {}, {}",
            home.display(),
            named(home, &installation)
        );
        return ExitCode::SUCCESS;
    }
    let spawned = program().and_then(|program| spawn_detached(&program, home));
    let mut spawned = match spawned {
        Ok(spawned) => spawned,
        Err(error) => {
            let _ = writeln!(
                errors,
                "hive daemon start: the daemon did not start: {error}"
            );
            return ExitCode::FAILURE;
        }
    };
    for _ in 0..looks() {
        if let Some((_, installation)) = answering(home) {
            let _ = writeln!(
                output,
                "hive daemon: started in {}, {}",
                home.display(),
                named(home, &installation)
            );
            if !spawned.broke_away {
                let _ = writeln!(
                    output,
                    "hive daemon: the job of this command line lets no process leave it, so the daemon ends when the job does"
                );
            }
            return ExitCode::SUCCESS;
        }
        match spawned.ended() {
            Ok(Some(code)) => {
                let code = code.map_or_else(
                    || "no exit code".to_owned(),
                    |code| format!("the exit code {code}"),
                );
                let _ = writeln!(
                    errors,
                    "hive daemon start: the daemon ended with {code} before it answered. The end of its log:\n{}",
                    log_end(home)
                );
                return ExitCode::FAILURE;
            }
            Ok(None) => {}
            Err(error) => {
                let _ = writeln!(
                    errors,
                    "hive daemon start: the system did not say whether the daemon runs: {error}"
                );
                return ExitCode::FAILURE;
            }
        }
        pause(LOOK_PAUSE);
    }
    let _ = writeln!(
        errors,
        "hive daemon start: the daemon, the process {}, did not answer within {} s. It is left running. The end of its log:\n{}",
        spawned.process,
        WAIT_MOST.as_secs(),
        log_end(home)
    );
    ExitCode::FAILURE
}

/// `hive daemon stop`: asks the daemon of the home to stop through its own door, and waits within
/// [`WAIT_MOST`] until the lock of the home is free. Done where no daemon runs. A daemon that does
/// not answer is not killed: the command says so, and ends with 1.
fn stop(home: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    if !home.is_dir() {
        let _ = writeln!(output, "hive daemon: no daemon runs in {}", home.display());
        return ExitCode::SUCCESS;
    }
    let mut why = asked_to_stop(home);
    // A daemon that took the stop lets go of the lock of its home last. One that did not, and
    // holds the lock all the same, may be in its start or its stop: the wait gives it the time,
    // and a daemon in its start that writes its api.json meanwhile is asked then.
    for _ in 0..looks() {
        match HomeLock::probe(home) {
            Ok(false) => {
                let said = if why.is_none() {
                    format!("hive daemon: stopped in {}", home.display())
                } else {
                    format!("hive daemon: no daemon runs in {}", home.display())
                };
                let _ = writeln!(output, "{said}");
                return ExitCode::SUCCESS;
            }
            Ok(true) => {}
            Err(error) => {
                let _ = writeln!(
                    errors,
                    "hive daemon stop: the lock of the home does not read: {error}"
                );
                return ExitCode::FAILURE;
            }
        }
        if why.as_ref().is_some_and(|why| why.missing) {
            why = asked_to_stop(home);
        }
        pause(LOOK_PAUSE);
    }
    let why = why.map(|why| why.text);
    let process = read_kept(home)
        .ok()
        .flatten()
        .map_or_else(String::new, |kept| {
            format!(", the process {}", kept.process)
        });
    let why = why.map_or_else(
        || "it took the stop and still holds the lock of the home".to_owned(),
        |why| format!("{why}, and a process holds the lock of the home"),
    );
    let _ = writeln!(
        errors,
        "hive daemon stop: the daemon of {}{process} did not stop within {} s: {why}. It is not killed",
        home.display(),
        WAIT_MOST.as_secs()
    );
    ExitCode::FAILURE
}

/// Why a stop was not taken: what the command says of it, and whether the home held no `api.json`,
/// as it holds none while its daemon starts.
struct NotAsked {
    text: String,
    missing: bool,
}

/// Asks the daemon of the home to stop: `None` where it took the stop.
fn asked_to_stop(home: &Path) -> Option<NotAsked> {
    let not = |text: String| {
        Some(NotAsked {
            text,
            missing: false,
        })
    };
    match Client::find(home).map(|client| client.ask("POST", STOP, b"", ASK_WAIT)) {
        Ok(Ok(answered)) if answered.status == 202 => None,
        Ok(Ok(answered)) => not(format!(
            "the daemon answered the stop with the status {}",
            answered.status
        )),
        Ok(Err(error)) if NotTheDaemon::of(&error).is_some() => not(error.to_string()),
        Ok(Err(error)) => not(format!("the daemon did not answer: {error}")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(NotAsked {
            text: "the home holds no api.json".to_owned(),
            missing: true,
        }),
        Err(error) => not(format!("its api.json does not read: {error}")),
    }
}

/// `hive daemon status`: names the daemon of the home that answers, and ends with
/// [`NOT_RUNNING`] where none does.
fn status(home: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    if let Some((_, installation)) = answering(home) {
        let _ = writeln!(
            output,
            "hive daemon: runs in {}, {}",
            home.display(),
            named(home, &installation)
        );
        return ExitCode::SUCCESS;
    }
    let _ = writeln!(errors, "hive daemon: no daemon runs in {}", home.display());
    ExitCode::from(NOT_RUNNING)
}

/// How many looks a command takes within [`WAIT_MOST`].
fn looks() -> u128 {
    WAIT_MOST.as_millis() / LOOK_PAUSE.as_millis()
}

/// The last lines of the log of the home, or a line that says why there are none.
fn log_end(home: &Path) -> String {
    match fs::read(home.join(LOGS).join(LOG_FILE)) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            lines[lines.len().saturating_sub(LOG_LINES)..].join("\n")
        }
        Err(error) => format!("(no log: {error})"),
    }
}

#[cfg(test)]
mod tests {
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;

    use super::super::hook_key::{Ask, Keys};
    use super::*;

    /// A stop says that the hooks of the form http are lost while the daemon is down, and an
    /// uninstall refuses before it removes anything, where the home holds a key of the hooks.
    #[test]
    fn stop_and_uninstall_say_that_the_hooks_of_the_form_http_are_lost() {
        let home = Home::new("down").expect("a home of the test");
        let at = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
        let (keys, _) = Keys::load(home.folder());
        let ran = |words: &[&str]| {
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = run(home.folder(), words, &mut output, &mut errors);
            (code, String::from_utf8_lossy(&errors).into_owned())
        };
        let (_, said) = ran(&["stop"]);
        assert!(
            !said.contains(hook_key::DOWN_LINE),
            "no key, no warning: {said}"
        );
        keys.give(Ask::Give, at, 4317, || Some([1; 32]))
            .expect("a key is kept");
        let (_, said) = ran(&["stop"]);
        assert!(
            said.contains(hook_key::DOWN_LINE),
            "{said}: look at crates/hive/src/daemon/command.rs"
        );
        let (code, said) = ran(&["uninstall"]);
        assert_eq!(code, ExitCode::FAILURE, "{said}");
        assert!(
            said.contains(hook_key::DOWN_LINE)
                && said.contains("hive setup claude --undo")
                && said.contains("nothing is uninstalled"),
            "{said}: look at crates/hive/src/daemon/command.rs"
        );
        assert!(hook_key::in_home(home.folder()), "the key stays");
    }

    #[test]
    fn the_words_of_the_walking_skeleton_still_run_in_the_foreground() {
        assert_eq!(Command::parse(&[]), Some(Command::Run(Run::default())));
        assert_eq!(
            Command::parse(&["--until-stdin-ends"]),
            Some(Command::Run(Run {
                until_stdin_ends: true,
                ..Run::default()
            }))
        );
    }

    #[test]
    fn dev_without_an_origin_admits_the_dev_server_of_the_web_ui() {
        assert_eq!(
            Command::parse(&["--dev", "--detached"]),
            Some(Command::Run(Run {
                detached: true,
                dev: Some(DEV_ORIGIN.to_owned()),
                ..Run::default()
            }))
        );
    }

    #[test]
    fn a_flag_given_twice_and_an_unknown_word_name_no_command() {
        assert_eq!(Command::parse(&["--detached", "--detached"]), None);
        assert_eq!(Command::parse(&["begin"]), None);
        assert_eq!(Command::parse(&["start", "now"]), None);
    }
}
