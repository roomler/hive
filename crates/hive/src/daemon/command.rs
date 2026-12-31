//! The words of `hive daemon`: the daemon in the foreground, and the commands that start, stop,
//! restart, look at, install and uninstall the daemon of a home.
//!
//! - `hive daemon [--until-stdin-ends] [--detached] [--dev [<origin>]] [--home <home>]` serves in
//!   the foreground until it is stopped. It ends with 0 after a clean stop and with 1 where it
//!   could not start; under `--detached` with 0 also where a daemon of the home runs already, or
//!   starts.
//! - `hive daemon start` starts the daemon detached and waits until it answers. It ends with 0
//!   where it answers, also where it ran already. On Windows it starts the daemon by the entry of
//!   `install` where that stands for the same program, so that a failure later starts it again, and
//!   says so where nothing would start it again.
//!   In the shell of a session it starts the daemon by the entry of `install` alone, and else refuses
//!   ([`in_a_session`]).
//! - `hive daemon stop` asks the daemon to stop and waits until the lock of the home is free. It
//!   ends with 0 where no daemon runs any more.
//! - `hive daemon restart` is `stop`, then `start`, and ends as `start` does. In the shell of a session it
//!   stops nothing where the home has no entry, or where the system says beforehand that it starts none
//!   by it. Where the start fails after the stop, it says that no daemon runs.
//! - `hive daemon status` says whether a daemon of the home runs, its port, process and build. It
//!   ends with 0 where it runs and with 3 where none runs.
//! - `hive daemon install` starts the daemon at each logon of the user, and now. It ends with 0,
//!   also where it was installed.
//! - `hive daemon uninstall` stops it and removes every entry that `install` made. It ends with 0,
//!   also where nothing was installed.
//! - Both end with 1 where an entry stands that this user may not change, once they have said how it
//!   is taken away and done the rest: the daemon runs, or is stopped. Their last line says so
//!   ([`REST_DONE`]), by which setup and undo go on.
//! - `hive daemon keep` is the keeper of one session that Hive launched (`launched/keeper.rs`),
//!   which the daemon starts detached and which outlives it. It reads what it keeps on its standard
//!   input, and nobody else runs it, so [`USAGE`] does not name it. It ends as its session did.
//!
//! Where the home holds a key of the hooks of the type `http` (`hook_key.rs`), a profile of the
//! home may send its hooks to the daemon in that form, and each such hook is lost while the daemon
//! is down: `stop` says so before it stops the daemon, and `uninstall` says so and ends with 1
//! before it removes anything, so that `hive setup claude --undo` takes such hooks out first.
//!
//! `--detached` writes what the daemon says to the logs of the home (`logs.rs`) and, on Windows,
//! lets go of the console where the system gave it one. It is what `start` and the entries of
//! `install` run. A daemon that runs detached and finds the home held by another that answers, or
//! says that it starts, ends with 0: the home is served, so an entry of `install` that starts again
//! after a failure does not start again for that. Where the home is held and nobody answers, it
//! looks again for a while (`listen.rs`, The start) and ends with 1, so that the entry tries again:
//! the home has no daemon then. The log of the home says the same words once, however often an entry
//! tries. `--dev` admits the origin of the dev server of the web UI (`ui.rs`). `--home` names the
//! home in place of `HIVE_HOME`, for the task of Windows, which sets no variable. Any other words
//! are answered with [`USAGE`] and the code 2.
//!
//! On Windows the entry runs `hive daemon --again [--home <home>]`, which starts the daemon and starts
//! it again after a failure (`again.rs`). It is for the entry alone, so [`USAGE`] does not name it.
//!
//! `install` and `uninstall` register and remove the entry of the home on this system
//! (`install/`): `install` waits, as `start` does, until the daemon answers, and `uninstall`
//! stops the daemon of the home once its entry is gone.
//!
//! A daemon answers once it has read its events, which takes minutes on a home of many, and it says
//! in a file of the home that it starts and how far it is (`starting.rs`). `start`, `stop`,
//! `restart` and `install` wait for as long as that word stands and the process that wrote it runs,
//! and say once how far it is where the wait is longer than a moment: only a daemon that says
//! nothing for [`WAIT_MOST`] has failed. Where the word of one stands still for [`STILL_MOST`],
//! they say so once, with the log and how a person ends that process, and wait on. No wait is longer
//! than [`WHOLE_MOST`]. `start` starts no second daemon beside one that starts, and `status` says of one
//! that it starts, with the code of a daemon that does not run yet.
//!
//! `start` and `install` wait for a daemon that the system started, or another command, as long as that
//! one starts. They know its process by its word alone: once a process that said that it starts ends
//! before it answers, the start failed, and they say so with the log, also where another daemon says by
//! then that it starts: what starts a daemon again after a failure may start one after the other that
//! fails, and each would begin the wait anew.
//!
//! `start` waits on where the daemon that it started ended since the home is held: one that is busy
//! or stops may hold it, and the command ends once a daemon answers, or once its own time is over.
//! Where the one that held it is gone meanwhile and left the home free, `start` starts one more,
//! once.
//!
//! `stop` that finds no daemon says it where the home has an entry of `install`, since the system
//! may start a daemon that failed again later. On Windows it ends what would start one, so none comes
//! before the next logon.
//!
//! `stop` asks over the API's own door, with the token of `api.json`, at the daemon's own path
//! `POST /daemon/stop` (`paths.rs`), so that it works alike on the three systems. A daemon that
//! does not answer is not killed: the command says so and ends with 1. One that took the stop ends by
//! itself once what it has under way is kept, which may take longer than the bound for a daemon that
//! says nothing. So it is waited for up to a minute, and the command says so every ten seconds. On
//! Windows the starter of the home (`again.rs`) ends after its daemon, so it gets [`WAIT_MOST`] of its
//! own from when the home is free, however long the daemon took.

use std::cell::RefCell;
use std::fs;
use std::io::{self, Write};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use hive_api::contract::error::ErrorCode;
use hive_api::contract::unknown_events::UnknownEvents;
use hive_api::contract::views::One;
use serde_json::Value;

use super::background::{Spawned, program, spawn_detached, started_below};
use super::holder;
use super::home::whole;
use super::hook_key;
use super::install::{self, ByEntry, Done, Entry, Installed, Locked, Warning};
use super::kept::read_kept;
use super::launched::keeper::{self, HELLO_WAIT};
use super::launched::part::KEEP;
use super::listen::{self, Config, HomeHeld};
use super::lock::HomeLock;
use super::logs::{LOG_FILE, LOGS};
use super::paths::{STEER, STOP};
use super::placing::lost::{self, Waits};
use super::sources::{SystemClock, SystemEntropy, pause};
use super::starting::{self, Word};
use super::steered::{self, Told};
use crate::cli::client::{Client, NoPort, NotTheDaemon, Silent};
use crate::enforce::launch;

/// What `hive daemon` prints where it does not know its words.
pub const USAGE: &str = "usage: hive daemon [--until-stdin-ends] [--detached] [--dev [<origin>]] [--home <home>] | hive daemon start | stop | restart | status | install | uninstall\n";

/// The code of `hive daemon status` where no daemon of the home runs, as the status of a service
/// says it on Linux.
pub const NOT_RUNNING: u8 = 3;

/// How the last line of the errors of `install` and `uninstall` ends where the entry of the home is one
/// that this user may not change (`install::Locked`), and all else is done.
pub const REST_DONE: &str = "all else is done";

/// How long `start` waits for a daemon that says nothing to answer, and `stop` for the lock of the
/// home to be free. A daemon that says that it starts (`starting.rs`) is waited for as long as it
/// says so. A real-time wait of a command line, on `Deadline` of `sources.rs`.
pub const WAIT_MOST: Duration = Duration::from_secs(15);

/// How long `stop` waits, once the daemon took the stop, for the lock of the home to be free: the
/// daemon keeps what its store has under way first, as in a home of many events.
const TOOK_MOST: Duration = Duration::from_secs(60);

/// How often `stop` says meanwhile what it waits for.
const TOOK_WORD: Duration = Duration::from_secs(10);

/// The pause between two looks of a command at the daemon that it waits for: [`WAIT_MOST`] is a
/// count of these (`sources::pause`), so no command reads a clock.
const LOOK_PAUSE: Duration = Duration::from_millis(100);

/// How many looks at a daemon that says that it starts a command takes before it says that it waits,
/// and how far the daemon is: three seconds.
const LOOKS_BEFORE_WORD: u128 = 30;

/// How long the word of a daemon that starts stands still, with the same step and the same count,
/// before a command that waits for it says so. A migration or one group of many events may hold a
/// step for minutes, so the command waits on.
const STILL_MOST: Duration = Duration::from_secs(10 * 60);

/// The most that a command waits for a daemon in all, whatever that says of its start.
const WHOLE_MOST: Duration = Duration::from_secs(60 * 60);

/// How long one request of a command waits for its answer. Beside a home that is held and silent it
/// takes the whole of that, which counts as so many looks ([`Asked::Late`]).
pub(super) const ASK_WAIT: Duration = Duration::from_secs(5);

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
    /// Start the daemon of this home, or of `HIVE_HOME` where none is named, and start it again after
    /// each failure.
    #[cfg(windows)]
    Again(Option<PathBuf>),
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
    /// Keep one launched session, as the daemon asks on the standard input.
    Keep,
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
    /// The home, named in place of `HIVE_HOME`, as it was given: [`run`] makes it whole.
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
            #[cfg(windows)]
            ["--again"] => Some(Self::Again(None)),
            #[cfg(windows)]
            ["--again", "--home", home] if !home.is_empty() => {
                Some(Self::Again(Some(PathBuf::from(*home))))
            }
            [KEEP] => Some(Self::Keep),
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
            let config = match config_of(run, home) {
                Ok(config) => config,
                Err(error) => {
                    let _ = writeln!(
                        errors,
                        "hive daemon: --home names a relative path, and the folder of this command is not known: {error}"
                    );
                    return ExitCode::FAILURE;
                }
            };
            match listen::run(&config, Arc::new(SystemClock), Arc::new(SystemEntropy)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    let held = HomeHeld::of(&error);
                    if !held.is_some_and(HomeHeld::said) {
                        let _ = writeln!(errors, "hive daemon: {error}");
                    }
                    // The home is served: an entry that starts again after a failure stops here.
                    if config.detached && held.is_some_and(HomeHeld::served) {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
            }
        }
        #[cfg(windows)]
        Command::Again(named) => match super::again::run(named.as_deref().unwrap_or(home)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                let _ = writeln!(errors, "hive daemon --again: {error}");
                ExitCode::FAILURE
            }
        },
        Command::Start => start(home, output, errors),
        Command::Stop => {
            if hook_key::in_home(home) {
                let _ = writeln!(errors, "hive daemon stop: {}", hook_key::DOWN_LINE);
            }
            let runs = HomeLock::probe(home).unwrap_or(true);
            let stopped = stop(home, &mut || pause(LOOK_PAUSE), output, errors);
            // On Windows the stop ended what would start one.
            if !runs
                && !cfg!(windows)
                && let Some(line) = comes_again(&entry_there(home))
            {
                let _ = writeln!(output, "{line}");
            }
            stopped
        }
        Command::Restart if !may_start(home, errors) => ExitCode::FAILURE,
        Command::Restart => match stop(home, &mut || pause(LOOK_PAUSE), output, errors) {
            stopped if stopped == ExitCode::SUCCESS => {
                let started = start(home, output, errors);
                if started != ExitCode::SUCCESS && !HomeLock::probe(home).unwrap_or(true) {
                    let _ = writeln!(errors, "hive daemon restart: {NONE_LEFT}");
                }
                started
            }
            failed => failed,
        },
        Command::Status => status(home, output, errors),
        Command::Install => installed(
            home,
            &mut install::install,
            &mut start,
            &mut again,
            &mut || pause(LOOK_PAUSE),
            output,
            errors,
        ),
        Command::Uninstall => uninstalled(home, &mut install::uninstall, output, errors),
        Command::Keep => match keeper::standard_input() {
            Ok(input) => {
                let clock = Arc::new(SystemClock);
                keeper::run(input, clock, keeper::bounds(), HELLO_WAIT)
            }
            Err(_) => ExitCode::FAILURE,
        },
    }
}

/// How the daemon of `run` serves: in the home that `run` names, made whole ([`whole`]), or else in `home`.
fn config_of(run: Run, home: &Path) -> io::Result<Config> {
    Ok(Config {
        home: run.home.map_or_else(|| Ok(home.to_path_buf()), whole)?,
        until_stdin_ends: run.until_stdin_ends,
        detached: run.detached,
        dev: run.dev,
    })
}

/// Whether the daemon of a home answers `GET /v1/installation` with the proof of its nonce, or says
/// that it starts: a home whose daemon does neither has none that a registration would start twice,
/// or that a start would stand beside.
pub(crate) fn answers(home: &Path) -> bool {
    answering(home).is_some() || starting::word(home).is_some()
}

/// What the system has of the entry of a home for the program that runs now: none where the home is
/// not there, which this does not make.
fn entry_there(home: &Path) -> io::Result<Installed> {
    if !home.is_dir() {
        return Ok(Installed::No);
    }
    install::installed(&Entry::of(&program()?, home)?)
}

/// What `stop` says of a home in which it found no daemon and whose entry is `there`: the system may
/// start a daemon that failed again. Where the system does not say what it has, nothing is said.
fn comes_again(there: &io::Result<Installed>) -> Option<&'static str> {
    matches!(there, Ok(Installed::Yes { .. })).then_some(
        "hive daemon: the home is started at logon. Where its daemon failed, the system may start it again after this command: hive daemon uninstall ends that",
    )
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

/// What registers an entry on the system, as [`install::install`] does.
type Register<'a> = dyn FnMut(&Entry) -> io::Result<(Done, Vec<Warning>)> + 'a;

/// What starts the daemon of a home, as [`start`] does.
type Starts<'a> = dyn FnMut(&Path, &mut dyn Write, &mut dyn Write) -> ExitCode + 'a;

/// `hive daemon install`: registers the entry of the home, which starts the daemon now where none
/// runs, and waits until the daemon answers ([`awaited`]). `register` makes the entry on the system,
/// `starts` starts the daemon beside an entry that is locked, `again` says whether the daemon is started
/// again after a failure ([`again`]), and `pauses` waits between two looks.
fn installed(
    home: &Path,
    register: &mut Register<'_>,
    starts: &mut Starts<'_>,
    again: &mut Again<'_>,
    pauses: &mut dyn FnMut(),
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let Some(entry) = entry_of(home, "install", errors) else {
        return ExitCode::FAILURE;
    };
    let (done, warnings) = match register(&entry) {
        Ok(done) => done,
        Err(error) => {
            let _ = writeln!(
                errors,
                "hive daemon install: the entry {} was not registered: {error}",
                entry.name()
            );
            return not_done(&error, "install", errors, |errors| {
                starts(&entry.home, output, errors)
            });
        }
    };
    for warning in warnings {
        match warning {
            Warning::Locked(locked) => {
                let _ = writeln!(
                    output,
                    "hive daemon: the entry starts this daemon and is left as it is, but {locked}. hive daemon install then registers one that this user may change, and that starts a daemon again after a failure"
                );
            }
            Warning::Older { locked, other } => {
                let starts = other.map_or_else(
                    || "starts this daemon as well, which does no harm".to_owned(),
                    |other| {
                        format!(
                            "starts {} at each logon, so until it is taken away either of the two programs may be the one that runs",
                            other.display()
                        )
                    },
                );
                let _ = writeln!(
                    output,
                    "hive daemon: an entry of an older Hive is left, and {starts}: {locked}"
                );
            }
            Warning::InJob => {
                let _ = writeln!(output, "{IN_JOB}");
            }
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
    let mut seen = Watch::default();
    let waited = awaited(
        &mut seen,
        &mut Looks {
            word: &mut || starting::word(&entry.home),
            gone: &mut starting::gone,
            answered: &mut || asked(&entry.home),
            own: &mut || Ok(Own::None),
            held: &mut || HomeLock::probe(&entry.home).unwrap_or(false),
        },
        &mut |said, word| say_that_it_starts(output, &entry.home, said, word),
        pauses,
    );
    if let Waited::Answered((_, installation)) = waited {
        let _ = writeln!(
            output,
            "hive daemon: the entry {} {said}, and starts the daemon of {} at each logon. It runs {}",
            entry.name(),
            entry.home.display(),
            named(&entry.home, &installation)
        );
        return ExitCode::SUCCESS;
    }
    let _ = writeln!(
        errors,
        "hive daemon install: the entry {} {said}, but {}.{} {}",
        entry.name(),
        unanswered(
            "its daemon",
            &seen,
            HomeLock::probe(&entry.home).unwrap_or(false),
            |word| !matches!(waited, Waited::Failed) && starting::runs(word)
        ),
        said_again(again(&entry.home, None)),
        log_end(&entry.home)
    );
    ExitCode::FAILURE
}

/// The end of the command `words`, an `install` or `uninstall` whose entry failed with `error`: always
/// a failure. Where the entry is one that this user may not change, the `rest` of the command is done
/// all the same, and the last line says so where that went well.
fn not_done(
    error: &io::Error,
    words: &str,
    errors: &mut dyn Write,
    rest: impl FnOnce(&mut dyn Write) -> ExitCode,
) -> ExitCode {
    if Locked::of(error).is_some() && rest(errors) == ExitCode::SUCCESS {
        let _ = writeln!(errors, "hive daemon {words}: {REST_DONE}");
    }
    ExitCode::FAILURE
}

/// `hive daemon uninstall`: removes the entry of the home with `unregister`, and then stops its
/// daemon, also where the entry is one that this user may not remove. The data and the logs of the
/// home stay.
fn uninstalled(
    home: &Path,
    unregister: &mut dyn FnMut(&Entry) -> io::Result<Done>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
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
    let done = match unregister(&entry) {
        Ok(done) => done,
        Err(error) => {
            let name = entry.name();
            let left = match Locked::of(&error) {
                Some(left) if left.name() != name => format!(
                    "the entry {name} is gone, and the entry {} of an older Hive",
                    left.name()
                ),
                _ => format!("the entry {name}"),
            };
            let _ = writeln!(
                errors,
                "hive daemon uninstall: {left} was not removed: {error}"
            );
            return not_done(&error, "uninstall", errors, |errors| {
                stop(&entry.home, &mut || pause(LOOK_PAUSE), output, errors)
            });
        }
    };
    let said = match done {
        Done::NothingInstalled => format!("no entry {} was installed", entry.name()),
        _ => format!("the entry {} is removed", entry.name()),
    };
    let _ = writeln!(output, "hive daemon: {said}");
    stop(&entry.home, &mut || pause(LOOK_PAUSE), output, errors)
}

/// What a question to the daemon of a home gave.
#[derive(Debug)]
enum Asked<T> {
    /// It answered.
    Answered(T),
    /// None answers now.
    No,
    /// None answered within [`ASK_WAIT`].
    Late,
}

/// Asks the daemon of a home `GET /v1/installation`: it answers with the proof of the nonce, and the
/// body of its answer is given.
fn asked(home: &Path) -> Asked<(Client, Value)> {
    let Ok(client) = Client::find(home) else {
        return Asked::No;
    };
    match client.ask("GET", "/v1/installation", b"", ASK_WAIT) {
        Ok(answered) if answered.status == 200 => {
            let body = serde_json::from_slice(&answered.body).unwrap_or(Value::Null);
            Asked::Answered((client, body))
        }
        // A port that nothing holds is a timeout too, of a tenth of a second.
        Err(error) if Silent::of(&error).is_some() || NoPort::of(&error).is_some() => Asked::Late,
        _ => Asked::No,
    }
}

/// The daemon of a home that answers, and the body of its answer ([`asked`]): `None` where none does.
fn answering(home: &Path) -> Option<(Client, Value)> {
    match asked(home) {
        Asked::Answered(answer) => Some(answer),
        Asked::No | Asked::Late => None,
    }
}

/// What of the log waits for the word of the person, as the daemon behind `client` says it, on a line of its own, or nothing where
/// `installation`, its answer, counts nothing. Where the list of it does not come, the number is said as the installation
/// gives it.
fn waits(client: &Client, installation: &Value) -> String {
    let counted = installation.get("unknown_events").and_then(Value::as_u64);
    let Some(counted) = counted.and_then(NonZeroU64::new) else {
        return String::new();
    };
    let list = client.ask("GET", "/v1/unknown-events", b"", ASK_WAIT).ok();
    let list = list.filter(|answered| answered.status == 200);
    let list = list.and_then(|list| serde_json::from_slice::<One<UnknownEvents>>(&list.body).ok());
    let (told, apart) = match list.map(|list| Waits::of(&list.item)) {
        // It was accepted between the two answers.
        Some(None) => return String::new(),
        Some(Some(waits)) => (waits.told(), waits.apart()),
        None => (lost::Told::new(counted, 0), None),
    };
    let apart = apart.map(|apart| format!(" {apart}")).unwrap_or_default();
    format!("hive daemon: {}{apart}\n", launch::lost(told.into()))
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

/// How the wait of a command for a daemon to answer ended.
#[derive(Debug)]
enum Waited<T> {
    /// It answered.
    Answered(T),
    /// The process that the command started ended first, with this code.
    Ended(Option<i32>),
    /// That process ended since another holds the home, and no daemon answered after it.
    Held,
    /// That process ended since another held the home, which nobody holds any more.
    Free,
    /// The system did not say whether that process runs.
    Unknown(io::Error),
    /// The daemon that said that it starts, which the command did not start itself, ended before it
    /// answered.
    Failed,
    /// It did not answer, and said nothing for [`WAIT_MOST`], or it still said that it starts after
    /// [`WHOLE_MOST`].
    Silent,
}

/// What the system says of the process that a command that waits started.
enum Own {
    /// The command started none.
    None,
    /// It runs.
    Runs,
    /// It ended, with this code.
    Ended(Option<i32>),
}

/// What a command that waits for a daemon looks at.
struct Looks<'a, T> {
    /// The word of the daemon that starts.
    word: &'a mut dyn FnMut() -> Option<Word>,
    /// Whether the process of a word has ended.
    gone: &'a mut dyn FnMut(&Word) -> bool,
    /// Asks the daemon.
    answered: &'a mut dyn FnMut() -> Asked<T>,
    /// The process that the command started.
    own: &'a mut dyn FnMut() -> io::Result<Own>,
    /// Whether a process holds the home.
    held: &'a mut dyn FnMut() -> bool,
}

/// What a command says of a daemon that starts while it waits for it, each once in a wait.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Said {
    /// It starts, and how far it is.
    Starts,
    /// Its word stands still for [`STILL_MOST`].
    Still,
}

/// What a command that waits has seen of the word of the daemon. A question that took its whole time
/// counts as the looks that the time holds.
#[derive(Default)]
struct Watch {
    /// All looks.
    all: u128,
    /// The looks that found no word since the last that found one.
    silent: u128,
    /// The looks that found a word.
    starts: u128,
    /// Whether the command said that the daemon starts.
    said_starts: bool,
    /// The looks at which the last word stood as it was.
    still: u128,
    /// Whether the command said that the word stands still.
    said_still: bool,
    /// The last word found.
    last: Option<Word>,
    /// The last word of each process that gave one.
    words: Vec<Word>,
}

impl Watch {
    /// The watch of the next daemon that the command starts: what was seen of the one before is gone, and
    /// the whole bound goes on.
    fn anew(&self) -> Self {
        Self {
            all: self.all,
            ..Self::default()
        }
    }

    /// Whether the command waits on: the daemon said something within [`WAIT_MOST`], and the whole wait
    /// is not over.
    fn waits(&self) -> bool {
        self.silent < looks_within(WAIT_MOST) && !self.over()
    }

    /// Whether the command waited as long as it does at all ([`WHOLE_MOST`]).
    fn over(&self) -> bool {
        self.all >= looks_within(WHOLE_MOST)
    }

    /// The time within which the daemon did not do what the command waited for.
    fn within(&self) -> String {
        if self.over() {
            format!("{} minutes", WHOLE_MOST.as_secs() / 60)
        } else {
            format!("{} s", WAIT_MOST.as_secs())
        }
    }

    /// Takes what one look found, which counts as `looks`, and gives what the command says of it now.
    fn takes(&mut self, word: Option<&Word>, looks: u128) -> Option<Said> {
        self.all += looks;
        let Some(word) = word else {
            self.silent += looks;
            return None;
        };
        self.silent = 0;
        self.starts += looks;
        match self.words.iter_mut().find(|of| of.process == word.process) {
            Some(before) => *before = *word,
            None => self.words.push(*word),
        }
        if self.last.as_ref() == Some(word) {
            self.still += looks;
        } else {
            self.still = 0;
            self.last = Some(*word);
        }
        if self.starts >= LOOKS_BEFORE_WORD && !self.said_starts {
            self.said_starts = true;
            return Some(Said::Starts);
        }
        if self.still >= looks_within(STILL_MOST) && !self.said_still {
            self.said_still = true;
            return Some(Said::Still);
        }
        None
    }
}

/// Waits for the daemon of a home until it answers, for as long as it says that it starts
/// (`starting.rs`), for [`WAIT_MOST`] where it says nothing, and for [`WHOLE_MOST`] at most. `say` gets
/// what `seen` gives of the word ([`Watch::takes`]), and `pauses` waits between two looks.
///
/// Of a daemon that the command did not start itself it knows the process by the word alone. Once a
/// process that said that it starts has ended, that start failed ([`Waited::Failed`]).
///
/// A process that ended with 0 before the daemon answered found the home held by another daemon
/// (`listen.rs`, The start), so the command waits for that one. So it does where the process ended
/// with another code and the home is held: the daemon that holds it may be busy.
/// Once it is held no more, and no daemon says that it starts, there is none to wait for.
fn awaited<T>(
    seen: &mut Watch,
    looks: &mut Looks<'_, T>,
    say: &mut dyn FnMut(Said, &Word),
    pauses: &mut dyn FnMut(),
) -> Waited<T> {
    let mut another = false;
    while seen.waits() {
        // The daemon takes its word back before it can answer, so the word is read first: one that
        // is gone is followed by an answer, or by silence.
        let stands = (looks.word)();
        let took = match (looks.answered)() {
            Asked::Answered(answer) => return Waited::Answered(answer),
            Asked::No => 1,
            Asked::Late => looks_within(ASK_WAIT),
        };
        let said = seen.takes(stands.as_ref(), took);
        if let (Some(said), Some(word)) = (said, &stands) {
            say(said, word);
        }
        if another {
            if stands.is_none() && !(looks.held)() {
                return Waited::Free;
            }
        } else {
            match (looks.own)() {
                Ok(Own::Ended(code)) if code == Some(0) || (looks.held)() => another = true,
                Ok(Own::Ended(code)) => return Waited::Ended(code),
                Ok(Own::None) => {
                    let failed = seen.words.iter().find(|word| (looks.gone)(word)).copied();
                    if failed.is_some() {
                        // What the command says is of the one that failed.
                        seen.last = failed;
                        return Waited::Failed;
                    }
                }
                Ok(Own::Runs) => {}
                Err(error) => return Waited::Unknown(error),
            }
        }
        pauses();
    }
    if another {
        Waited::Held
    } else {
        Waited::Silent
    }
}

/// Says that a command waits for a daemon that starts and how far the daemon is, or that the word of
/// the daemon stands still, where its log is and how a person ends it.
fn say_that_it_starts(output: &mut dyn Write, home: &Path, said: Said, word: &Word) {
    let (id, step) = (word.process.id, word.step);
    let _ = match said {
        Said::Starts => writeln!(
            output,
            "hive daemon: the daemon of {} starts, the process {id}: {step}. This command waits for it",
            home.display()
        ),
        Said::Still => writeln!(
            output,
            "hive daemon: the daemon of {}, the process {id}, says nothing new for {} minutes: {step}. This command waits on. The log of the daemon is {}, and `{}` ends the process",
            home.display(),
            STILL_MOST.as_secs() / 60,
            home.join(LOGS).join(LOG_FILE).display(),
            ends(id)
        ),
    };
    let _ = output.flush();
}

/// The command with which a person ends a process on this system.
fn ends(process: u32) -> String {
    if cfg!(windows) {
        format!("taskkill /F /PID {process}")
    } else {
        format!("kill {process}")
    }
}

/// Why a wait ended with no answer of the daemon that `which` names. A daemon that said that it
/// starts is not said to have been silent: `runs` says whether its process still runs. Where none said
/// so and a process of which the command knows nothing holds the home, as `held` says, that is said.
fn unanswered(which: &str, seen: &Watch, held: bool, runs: impl FnOnce(&Word) -> bool) -> String {
    let within = seen.within();
    match &seen.last {
        None if held => {
            format!("a process holds the home, and no daemon answered within {within}")
        }
        None => format!("{which} did not answer within {within}, and did not say that it starts"),
        Some(word) => {
            let (id, step) = (word.process.id, word.step);
            let runs = runs(word);
            if runs && seen.over() {
                format!(
                    "the daemon of the home, the process {id}, still starts after {within}: {step}. This command waits no longer, and that process goes on"
                )
            } else if runs {
                format!(
                    "the daemon of the home, the process {id}, said that it starts, and did not answer within {within} of its last word: {step}"
                )
            } else {
                format!(
                    "the daemon of the home, the process {id}, said that it starts, and ended before it served. Its last word: {step}"
                )
            }
        }
    }
}

/// What a command says of the daemon that did not answer, by what [`again`] says of the home.
fn said_again(again: Option<bool>) -> &'static str {
    match again {
        Some(true) => " It is started again after a failure, within a minute at most.",
        Some(false) => " Nothing starts it again.",
        None => "",
    }
}

/// What a command says of a daemon that lives in the job of the command line.
const IN_JOB: &str = "hive daemon: the job of this command line lets no process leave it, so the daemon ends when the job does";

/// What a command says of a daemon that it started and that nothing starts again.
const UNWATCHED: &str = "where this daemon fails, nothing starts it again";

/// What says whether the daemon of a home is started again after a failure, as [`again`] does.
type Again<'a> = dyn FnMut(&Path, Option<u32>) -> Option<bool> + 'a;

/// Whether something starts another daemon of the home after a failure: of the process `daemon`, or
/// of whichever comes where none is named. `None` where the system does it itself, as on macOS and
/// Linux for the daemon of the entry, and does not say so of one process.
#[cfg(windows)]
#[expect(clippy::unnecessary_wraps, reason = "the other systems say nothing")]
fn again(home: &Path, daemon: Option<u32>) -> Option<bool> {
    Some(daemon.map_or_else(
        || super::again::stands(home),
        |daemon| super::again::watches(home, daemon),
    ))
}

#[cfg(not(windows))]
fn again(_: &Path, _: Option<u32>) -> Option<bool> {
    None
}

/// Starts the daemon of the home detached, or says why it did not start.
fn spawned(home: &Path, errors: &mut dyn Write) -> Option<Spawned> {
    let spawned = program().and_then(|program| spawn_detached(&program, home));
    spawned
        .map_err(|error| {
            let _ = writeln!(
                errors,
                "hive daemon start: the daemon did not start: {error}"
            );
        })
        .ok()
}

/// What `restart` says where its stop was done and its start was not.
const NONE_LEFT: &str = "the daemon is stopped, and none runs now";

/// The variable that lets `hive daemon start` start a daemon in the shell of a session, where it is `1`:
/// for the tests of Hive that an agent runs, whose daemons end with their test. It opens nothing: the
/// refusal keeps a daemon from ending with a session, and is no wall against a program of the user.
pub const START_IN_SESSION: &str = "HIVE_START_IN_SESSION";

/// The id of the harness below which this process runs, by what the inbox and `hive open` tell a
/// process of a session ([`holder::harness_above`]).
///
/// A daemon that a command in the shell of a session starts stands in the tree of that session, and so
/// does each keeper that it starts later. A stop of the session ends its tree, and would end every
/// session that Hive launched with it.
pub(crate) fn in_a_session() -> Option<u32> {
    holder::harness_above(std::process::id(), &mut holder::OfTheSystem::default())
}

/// The harness for which a start is refused: none where [`START_IN_SESSION`] lets it through.
pub(crate) fn refused_for() -> Option<u32> {
    if let_through() { None } else { in_a_session() }
}

/// Whether [`START_IN_SESSION`] is set.
fn let_through() -> bool {
    std::env::var_os(START_IN_SESSION).is_some_and(|value| value == "1")
}

/// The harness below which [`START_IN_SESSION`] lets a start through.
pub(super) fn let_through_below() -> Option<u32> {
    let_through().then(in_a_session).flatten()
}

/// What a daemon says in its log where [`START_IN_SESSION`] let it start in the shell of a session. The
/// variable itself does not reach the daemon (`background.rs`).
pub(super) fn started_in_a_session() -> Option<String> {
    let harness = started_below()?;
    Some(format!(
        "hive daemon: started in the shell of a session, whose harness is the process {harness}, since {START_IN_SESSION} is 1: it may end with that session"
    ))
}

/// The entry of the home by which the system starts the daemon of `program`, `None` where it has none
/// ([`install::starts_alone`]).
fn entry_alone(program: &Path, home: &Path) -> io::Result<Option<Entry>> {
    if !home.is_dir() {
        return Ok(None);
    }
    let entry = Entry::of(program, home)?;
    Ok(install::starts_alone(&entry)?.then_some(entry))
}

/// The id of the harness of the session in whose shell this process runs, where `hive daemon start`
/// of `program` in `home` would be refused for it: setup asks before it makes anything.
pub fn start_refused_for(program: &Path, home: &Path) -> Option<u32> {
    let harness = refused_for()?;
    (!matches!(entry_alone(program, home), Ok(Some(_)))).then_some(harness)
}

/// Whether `hive daemon restart` can start the daemon that it stops, or the refusal said.
fn may_start(home: &Path, errors: &mut dyn Write) -> bool {
    let Some(harness) = refused_for() else {
        return true;
    };
    let why = match program().and_then(|program| entry_alone(&program, home)) {
        Ok(Some(_)) => return true,
        Ok(None) => None,
        Err(error) => Some(error),
    };
    let _ = writeln!(
        errors,
        "hive daemon restart: {} The daemon is not stopped.",
        refusal("restart", harness, why.as_ref())
    );
    false
}

/// Why `hive daemon <word>` starts no daemon in the shell of the session whose harness is the process
/// `harness`, and what the person does: `why` the entry of the home starts none, where it has one.
pub(super) fn refusal(word: &str, harness: u32, why: Option<&io::Error>) -> String {
    let (entry, later) = why.map_or_else(
        || {
            (
                "This home has no start at logon for this program, by which the system would start it"
                    .to_owned(),
                " Once hive daemon install was typed there, it works in a session too.",
            )
        },
        |why| (format!("The start at logon of the home starts none: {why}"), ""),
    );
    format!(
        "this command comes from a process of a session: it belongs to the process {harness}, which runs the session. A daemon that it starts ends with that session, and so does every session that Hive launched. {entry}. Type hive daemon {word} in a terminal that no session started.{later}"
    )
}

/// `hive daemon start` in the shell of a session, whose harness is the process `harness`: `alone` has
/// the system start the daemon by the entry of the home, and says whether it has one. Nothing else
/// starts it. The rest is as in [`start_with`].
fn start_in_a_session(
    home: &Path,
    harness: u32,
    alone: &mut dyn FnMut(&Path) -> io::Result<bool>,
    again: &mut Again<'_>,
    pauses: &mut dyn FnMut(),
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let why = RefCell::new(None);
    start_with(
        home,
        &mut |home| match alone(home) {
            Ok(true) => Some(ByEntry { broke_away: true }),
            Ok(false) => None,
            Err(error) => {
                *why.borrow_mut() = Some(error);
                None
            }
        },
        &mut |_, errors| {
            let said = refusal("start", harness, why.borrow().as_ref());
            let _ = writeln!(errors, "hive daemon start: {said}");
            None
        },
        again,
        pauses,
        output,
        errors,
    )
}

/// `hive daemon start`: done where the daemon of the home answers already, and else once the one
/// that it starts detached answers ([`awaited`]). Where a daemon of the home says that it starts,
/// it starts none, and waits for that one. Where the one that it started ended for a home that
/// another held and that is free now, as beside a daemon that was in its stop, it starts one more.
///
/// On Windows it starts the daemon by the entry of the home where that stands for this program
/// (`install::windows::start`): a stop ended the starter of the entry, and nothing would start a daemon
/// that this command started itself again after a failure. Where nothing does, it says so.
///
/// In the shell of a session it is [`start_in_a_session`].
fn start(home: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    if let Some(harness) = refused_for() {
        let mut alone = |home: &Path| {
            let entry = entry_alone(&program()?, home)?;
            entry.as_ref().map(install::start_alone).transpose()?;
            Ok(entry.is_some())
        };
        return start_in_a_session(
            home,
            harness,
            &mut alone,
            &mut again,
            &mut || pause(LOOK_PAUSE),
            output,
            errors,
        );
    }
    start_with(
        home,
        &mut by_entry,
        &mut spawned,
        &mut again,
        &mut || pause(LOOK_PAUSE),
        output,
        errors,
    )
}

/// Starts the daemon of the home by its entry: `None` where that starts none.
#[cfg(windows)]
fn by_entry(home: &Path) -> Option<ByEntry> {
    if !home.is_dir() {
        return None;
    }
    let program = program().ok()?;
    install::windows::start(&Entry::of(&program, home).ok()?)
}

/// The daemon is started beside its entry on macOS and Linux.
#[cfg(not(windows))]
fn by_entry(_: &Path) -> Option<ByEntry> {
    None
}

/// What starts the daemon of a home detached, as [`spawned`] does.
type Spawns<'a> = dyn FnMut(&Path, &mut dyn Write) -> Option<Spawned> + 'a;

/// `hive daemon start` as [`start`] says it: `by_entry` starts the daemon by the entry of the home,
/// `spawned` starts it where that did not, `again` says whether the daemon is started again after a
/// failure ([`again`]), and `pauses` waits between two looks.
fn start_with(
    home: &Path,
    by_entry: &mut dyn FnMut(&Path) -> Option<ByEntry>,
    spawned: &mut Spawns<'_>,
    again: &mut Again<'_>,
    pauses: &mut dyn FnMut(),
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    if let Some((client, installation)) = answering(home) {
        let _ = writeln!(
            output,
            "hive daemon: runs already in {}, {}",
            home.display(),
            named(home, &installation)
        );
        let _ = output.write_all(waits(&client, &installation).as_bytes());
        return ExitCode::SUCCESS;
    }
    let held = || HomeLock::probe(home).unwrap_or(false);
    // The one that holds the home now may be gone as the daemon that the command starts ends for it.
    let mut beside = held();
    let mut own = None;
    let mut entry = None;
    if starting::word(home).is_none() {
        entry = by_entry(home);
        if entry.is_none() {
            own = spawned(home, errors);
            if own.is_none() {
                return ExitCode::FAILURE;
            }
        }
    }
    let mut more = true;
    let mut seen = Watch::default();
    let waited = loop {
        seen = seen.anew();
        let waited = awaited(
            &mut seen,
            &mut Looks {
                word: &mut || starting::word(home),
                gone: &mut starting::gone,
                answered: &mut || asked(home),
                own: &mut || match own.as_mut().map(Spawned::ended).transpose()? {
                    None => Ok(Own::None),
                    Some(None) => Ok(Own::Runs),
                    Some(Some(code)) => Ok(Own::Ended(code)),
                },
                held: &mut || held(),
            },
            &mut |said, word| say_that_it_starts(output, home, said, word),
            pauses,
        );
        let free = match waited {
            Waited::Free => true,
            Waited::Ended(_) => beside && !held(),
            _ => false,
        };
        if !free || !more {
            break waited;
        }
        (more, beside) = (false, false);
        own = spawned(home, errors);
        if own.is_none() {
            return ExitCode::FAILURE;
        }
    };
    match waited {
        Waited::Answered((client, installation)) => {
            let _ = writeln!(
                output,
                "hive daemon: started in {}, {}",
                home.display(),
                named(home, &installation)
            );
            let _ = output.write_all(waits(&client, &installation).as_bytes());
            let broke_away = own.map_or(entry.is_none_or(|entry| entry.broke_away), |own| {
                own.broke_away
            });
            if !broke_away {
                let _ = writeln!(output, "{IN_JOB}");
            }
            let serves = read_kept(home).ok().flatten().map(|kept| kept.process);
            if again(home, serves) == Some(false) {
                let how = if entry.is_some() {
                    ", since the process that would has ended. hive daemon restart starts both anew"
                } else {
                    ". hive daemon install, and then hive daemon restart, change that"
                };
                let _ = writeln!(output, "hive daemon: {UNWATCHED}{how}");
            }
            return ExitCode::SUCCESS;
        }
        Waited::Ended(code) => {
            let code = code.map_or_else(
                || "no exit code".to_owned(),
                |code| format!("the exit code {code}"),
            );
            let _ = writeln!(
                errors,
                "hive daemon start: the daemon ended with {code} before it answered. {}",
                log_end(home)
            );
        }
        Waited::Held => {
            let _ = writeln!(
                errors,
                "hive daemon start: another process holds the home, and no daemon answered within {}. {}",
                seen.within(),
                log_end(home)
            );
        }
        Waited::Free => {
            let _ = writeln!(
                errors,
                "hive daemon start: another process held the home twice as a daemon started, and nobody holds it now: run it again. {}",
                log_end(home)
            );
        }
        Waited::Unknown(error) => {
            let _ = writeln!(
                errors,
                "hive daemon start: the system did not say whether the daemon runs: {error}"
            );
        }
        Waited::Failed | Waited::Silent => {
            let failed = matches!(waited, Waited::Failed);
            let (which, left, held) = own.map_or_else(
                || {
                    let left = said_again(again(home, None)).to_owned();
                    ("the daemon".to_owned(), left, held())
                },
                |own| {
                    (
                        format!("the daemon, the process {},", own.process),
                        format!(" The process {} is left running.", own.process),
                        false,
                    )
                },
            );
            let _ = writeln!(
                errors,
                "hive daemon start: {}.{left} {}",
                unanswered(&which, &seen, held, |word| {
                    !failed && starting::runs(word)
                }),
                log_end(home)
            );
        }
    }
    ExitCode::FAILURE
}

/// `hive daemon stop`: asks the daemon of the home to stop through its own door, and waits within
/// [`WAIT_MOST`] until the lock of the home is free, and within [`TOOK_MOST`] once the daemon took the
/// stop, which it says every [`TOOK_WORD`]. Done where no daemon runs. A daemon that says
/// that it starts takes no stop yet: the command waits for it, and asks it then. A daemon that does
/// not answer is not killed: the command says so, and ends with 1. `pauses` waits between two looks.
///
/// On Windows the starter of the home (`again.rs`) is told first, so that it starts no other daemon,
/// whatever becomes of the stop. The stop is done once it has ended, for which it gets [`WAIT_MOST`]
/// while the home is free.
fn stop(
    home: &Path,
    pauses: &mut dyn FnMut(),
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    #[cfg(windows)]
    let mut starter = {
        let found = home.is_dir().then(|| super::again::Starter::of(home));
        let mut found = found.and_then(|found| looked_for(found, errors));
        move || found.as_mut().and_then(super::again::Starter::runs)
    };
    #[cfg(not(windows))]
    let mut starter = || None;
    let mut seen = Watch::default();
    stop_beside(home, &mut seen, &mut starter, pauses, output, errors)
}

/// What the look for the starter of a home found. Where the system does not let the command look, it says
/// so, since a starter that was not told may start another daemon.
#[cfg(windows)]
fn looked_for<T>(found: io::Result<T>, errors: &mut dyn Write) -> Option<T> {
    found
        .inspect_err(|error| {
            let _ = writeln!(
                errors,
                "hive daemon stop: the process that starts a daemon again after a failure was not looked for, so another daemon may come: {error}"
            );
        })
        .ok()
}

/// What runs of the starter of a home, by the ids of the processes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Runs {
    /// The starter.
    pub starter: u32,
    /// The daemon that it started, while that runs.
    pub daemon: Option<u32>,
}

/// `hive daemon stop` as [`stop`] says it. `starter` tells what starts the daemon again after a failure
/// to start none any more, and says what runs while its process does: it ends once the daemon that it started
/// has ended. Where the home is free and it runs still, its daemon may have been made just before it was
/// told, and is asked to stop once it holds the home. `seen` is what the command saw of the daemon
/// before, and takes what this wait sees.
fn stop_beside(
    home: &Path,
    seen: &mut Watch,
    starter: &mut dyn FnMut() -> Option<Runs>,
    pauses: &mut dyn FnMut(),
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    if !home.is_dir() {
        let _ = writeln!(output, "hive daemon: no daemon runs in {}", home.display());
        return ExitCode::SUCCESS;
    }
    let told = starter();
    // What runs of the starter where the home is free and it runs still, and whether that was so at any look.
    let (mut left, mut young) = (None, false);
    let mut took = false;
    let mut why = asked_to_stop(home);
    // The looks at a home that is held still by a daemon that took the stop, and those at one that is
    // free while the starter runs still: it ends after its daemon, and gets a time of its own.
    let (mut ending, mut going) = (0, 0);
    // A daemon that took the stop lets go of the lock of its home last. One that did not, and
    // holds the lock all the same, may be in its start or its stop: the wait gives it the time,
    // and a daemon in its start that writes its api.json meanwhile is asked then.
    while seen.waits()
        || (!seen.over()
            && ((why.is_none() && ending < looks_within(TOOK_MOST))
                || (left.is_some() && going < looks_within(WAIT_MOST))))
    {
        let stands = starting::word(home);
        let said = seen.takes(stands.as_ref(), 1);
        if let Some(word) = &stands {
            if let Some(said) = said {
                say_that_it_starts(output, home, said, word);
            }
            why = Some(NotAsked {
                text: "it starts, and takes no stop yet".to_owned(),
                again: true,
            });
            pauses();
            continue;
        }
        match HomeLock::probe(home) {
            Ok(false) => {
                took |= why.is_none();
                left = starter();
                if left.is_none() {
                    let said = if took {
                        format!("hive daemon: stopped in {}", home.display())
                    } else {
                        format!("hive daemon: no daemon runs in {}", home.display())
                    };
                    let _ = writeln!(output, "{said}");
                    return ExitCode::SUCCESS;
                }
                young = true;
                going += 1;
                why = Some(NotAsked {
                    text: "it was only just started".to_owned(),
                    again: true,
                });
            }
            Ok(true) => left = None,
            Err(error) => {
                let _ = writeln!(
                    errors,
                    "hive daemon stop: the lock of the home does not read: {error}"
                );
                return ExitCode::FAILURE;
            }
        }
        if left.is_none() && why.as_ref().is_some_and(|why| why.again || young) {
            why = asked_to_stop(home);
        }
        if why.is_none() {
            ending += 1;
            if ending % looks_within(TOOK_WORD) == 0 && ending < looks_within(TOOK_MOST) {
                let _ = writeln!(
                    output,
                    "hive daemon: the daemon of {}{} took the stop {} s ago, and keeps what it has under way before it ends. This command waits for it",
                    home.display(),
                    process_of(home),
                    TOOK_WORD.as_secs()
                        * u64::try_from(ending / looks_within(TOOK_WORD)).unwrap_or(0)
                );
            }
        }
        pauses();
    }
    if let Some(Runs { starter, daemon }) = left {
        let daemon = daemon.map_or_else(String::new, |daemon| {
            format!(" with the daemon that it started, the process {daemon},")
        });
        let _ = writeln!(
            errors,
            "hive daemon stop: no daemon holds {}, and the process {starter}, which starts one again after a failure,{daemon} did not end within {}. It starts none any more",
            home.display(),
            seen.within()
        );
        return ExitCode::FAILURE;
    }
    let none = if told.or_else(starter).is_some() {
        ". No other one is started in its place before the next logon"
    } else {
        ""
    };
    let why = why.map(|why| why.text);
    let within = if why.is_none() && !seen.over() {
        format!("{} s", TOOK_MOST.as_secs())
    } else {
        seen.within()
    };
    let why = why.map_or_else(
        || "it took the stop and still holds the lock of the home".to_owned(),
        |why| format!("{why}, and a process holds the lock of the home"),
    );
    let _ = writeln!(
        errors,
        "hive daemon stop: the daemon of {}{} did not stop within {within}: {why}. It is not killed{none}",
        home.display(),
        process_of(home)
    );
    ExitCode::FAILURE
}

/// The process of the daemon that served in the home last, as a line names it, or nothing where the
/// home does not say it.
fn process_of(home: &Path) -> String {
    let kept = read_kept(home).ok().flatten();
    kept.map_or_else(String::new, |kept| {
        format!(", the process {}", kept.process)
    })
}

/// Why a stop was not taken: what the command says of it, and whether it asks again, as it does where
/// the home held no `api.json` or the daemon was busy: one that starts is the one or the other.
struct NotAsked {
    text: String,
    again: bool,
}

/// Asks the daemon of the home to stop: `None` where it took the stop.
fn asked_to_stop(home: &Path) -> Option<NotAsked> {
    let not = |text: String| Some(NotAsked { text, again: false });
    match Client::find(home).map(|client| client.ask("POST", STOP, b"", ASK_WAIT)) {
        Ok(Ok(answered)) if answered.status == 202 => None,
        Ok(Ok(answered)) => Some(NotAsked {
            text: format!(
                "the daemon answered the stop with the status {}",
                answered.status
            ),
            again: answered.status == ErrorCode::Busy.status(),
        }),
        Ok(Err(error)) if NotTheDaemon::of(&error).is_some() => not(error.to_string()),
        Ok(Err(error)) => not(format!("the daemon did not answer: {error}")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Some(NotAsked {
            text: "the home holds no api.json".to_owned(),
            again: true,
        }),
        Err(error) => not(format!("its api.json does not read: {error}")),
    }
}

/// `hive daemon status`: names the daemon of the home that answers, and ends with
/// [`NOT_RUNNING`] where none does. It says of one that starts that it starts, and how far it is, and
/// how the setting steer stands where the person ever turned it.
fn status(home: &Path, output: &mut dyn Write, errors: &mut dyn Write) -> ExitCode {
    if let Some((client, installation)) = answering(home) {
        let _ = writeln!(
            output,
            "hive daemon: runs in {}, {}",
            home.display(),
            named(home, &installation)
        );
        if let Ok(answered) = client.ask("GET", STEER, b"", ASK_WAIT)
            && answered.status == 200
            && let Some(Told { says, advice }) = steered::told(&answered.body)
        {
            let advice = advice.map_or_else(String::new, |advice| format!(". {advice}"));
            let _ = writeln!(output, "hive daemon: {says}{advice}");
        }
        return ExitCode::SUCCESS;
    }
    let _ = match starting::word(home) {
        Some(word) => writeln!(
            errors,
            "hive daemon: the daemon of {} starts, the process {}: {}. It does not answer yet",
            home.display(),
            word.process.id,
            word.step
        ),
        None if HomeLock::probe(home).unwrap_or(false) => writeln!(
            errors,
            "hive daemon: no daemon of {} answers, and a process holds the home: a daemon that is busy, stops or hangs, or another process. Its log is {}",
            home.display(),
            home.join(LOGS).join(LOG_FILE).display()
        ),
        #[cfg(windows)]
        None if super::again::stands(home) => writeln!(
            errors,
            "hive daemon: no daemon runs in {}. One is started within a minute: where the last one failed, the log says why, {}",
            home.display(),
            home.join(LOGS).join(LOG_FILE).display()
        ),
        None => writeln!(errors, "hive daemon: no daemon runs in {}", home.display()),
    };
    ExitCode::from(NOT_RUNNING)
}

/// How many looks a command takes within a time.
fn looks_within(time: Duration) -> u128 {
    time.as_millis() / LOOK_PAUSE.as_millis()
}

/// Where the log of the home is, and its last lines, or why there are none.
fn log_end(home: &Path) -> String {
    let log = home.join(LOGS).join(LOG_FILE);
    let end = match fs::read(&log) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            lines[lines.len().saturating_sub(LOG_LINES)..].join("\n")
        }
        Err(error) => format!("(no log: {error})"),
    };
    format!("The end of the log, {}:\n{end}", log.display())
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader};
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::{ApiFile, Token};
    use hive_api::contract::proof::{NONCE, Nonce, PROOF, ProofKey};
    use hive_core::time::Timestamp;
    use hive_testkit::runner::home::Home;
    use serde_json::json;

    use super::super::home::write_api_file;
    use super::super::hook_key::{Ask, Keys};
    use super::super::sources::{Process, process};
    use super::super::starting::{STARTING_FILE, Step, write_word};
    use super::*;

    /// How many looks a command takes at a daemon that says nothing.
    fn looks() -> u128 {
        looks_within(WAIT_MOST)
    }

    /// The word of a daemon that has read some of its events.
    const STARTS: Word = Word {
        process: Process { id: 41, made: 7 },
        step: Step::Reads {
            read: 120,
            of: 1800,
        },
    };

    /// What a wait for a daemon did: how it ended, how many pauses it took, and the words that it
    /// said. The daemon says that it starts for its first `starts` looks and answers after
    /// `answers` of them, and the process that the command started ends at the look `ends` with its
    /// code.
    fn waited(
        starts: u128,
        answers: Option<u128>,
        ends: Option<(u128, i32)>,
    ) -> (Waited<()>, u128, Vec<(Said, Word)>) {
        // A process that ended with 0 ended beside a daemon that serves the home.
        let held = ends.is_some_and(|(_, code)| code == 0);
        waited_beside(starts, answers, ends, if held { u128::MAX } else { 0 })
    }

    /// What a wait did as [`waited`] says it, with another process that holds the home for the first
    /// `held` looks.
    fn waited_beside(
        starts: u128,
        answers: Option<u128>,
        ends: Option<(u128, i32)>,
        held: u128,
    ) -> (Waited<()>, u128, Vec<(Said, Word)>) {
        let look = std::cell::Cell::new(0_u128);
        let mut said = Vec::new();
        let ended = awaited(
            &mut Watch::default(),
            &mut Looks {
                word: &mut || (look.get() < starts).then_some(STARTS),
                gone: &mut |_| panic!("the command knows its own process"),
                answered: &mut || match answers {
                    Some(at) if look.get() >= at => Asked::Answered(()),
                    _ => Asked::No,
                },
                own: &mut || {
                    Ok(match ends {
                        Some((at, code)) if look.get() >= at => Own::Ended(Some(code)),
                        _ => Own::Runs,
                    })
                },
                held: &mut || look.get() < held,
            },
            &mut |what, word| said.push((what, *word)),
            &mut || look.set(look.get() + 1),
        );
        (ended, look.get(), said)
    }

    /// What a wait for a daemon that the command did not start itself did: how it ended, after how many
    /// pauses, and the last word that it speaks of. `word` gives the word at each look, `gone` says
    /// whether the process of this id has ended by then, and `asked` is what each question gives.
    fn waited_for_another(
        word: &dyn Fn(u128) -> Option<Word>,
        gone: &dyn Fn(u128, u32) -> bool,
        asked: &dyn Fn(u128) -> Asked<()>,
    ) -> (Waited<()>, u128, Watch) {
        let look = std::cell::Cell::new(0_u128);
        let mut seen = Watch::default();
        let ended = awaited(
            &mut seen,
            &mut Looks {
                word: &mut || word(look.get()),
                gone: &mut |word| gone(look.get(), word.process.id),
                answered: &mut || asked(look.get()),
                own: &mut || Ok(Own::None),
                held: &mut || panic!("the command started no process"),
            },
            &mut |_, _| (),
            &mut || {
                look.set(look.get() + 1);
                assert!(look.get() < 100_000, "the wait has no bound");
            },
        );
        (ended, look.get(), seen)
    }

    /// The word of the process `id`, at the count `read`.
    fn word_of(id: u32, read: u128) -> Word {
        Word {
            process: Process { id, made: 7 },
            step: Step::Reads {
                read: u64::try_from(read).expect("a count"),
                of: 1_000_000,
            },
        }
    }

    /// A daemon that the entry started and that fails late in its start ends the wait as its process
    /// does, also where the next one says by then that it starts: the entry starts one after the other,
    /// and each set the bound for silence back, so that the wait had no end. A word that is gone while its
    /// process runs is that of a daemon that is ready.
    #[test]
    fn a_daemon_of_the_entry_that_fails_late_in_its_start_ends_the_wait() {
        // Each starts for 70 s, and the next one comes 5 s after its end.
        let round = 750;
        let first = |look: u128| (look < 700).then(|| word_of(41, look));
        let next = |look: u128| {
            let id = u32::try_from(41 + look / round).expect("an id");
            (look % round < 700).then(|| word_of(id, look % round))
        };
        let (ended, pauses, seen) =
            waited_for_another(&next, &|look, _| look >= 700, &|_| Asked::No);
        assert!(matches!(ended, Waited::Failed), "{ended:?}");
        assert_eq!(pauses, 700);
        assert_eq!(seen.last, Some(word_of(41, 699)));
        // The end of the process takes until the next one has said that it starts.
        let slow = |look: u128, id: u32| id == 41 && look >= round + 3;
        let (ended, pauses, seen) = waited_for_another(&next, &slow, &|_| Asked::No);
        assert!(matches!(ended, Waited::Failed), "{ended:?}");
        assert_eq!(pauses, round + 3);
        assert_eq!(seen.last, Some(word_of(41, 699)), "the one that failed");
        // One that is ready answers some looks later.
        let (ended, pauses, _) = waited_for_another(&first, &|_, _| false, &|look| {
            if look < 705 {
                Asked::No
            } else {
                Asked::Answered(())
            }
        });
        assert!(matches!(ended, Waited::Answered(())), "{ended:?}");
        assert_eq!(pauses, 705);
    }

    /// A daemon that moves its store to a newer schema says one word for as long as that takes. A command
    /// waits for it beyond the bound of a silent one, here for two minutes, also where the system started
    /// that daemon, and says what it does.
    #[test]
    fn a_daemon_that_moves_its_store_for_two_minutes_is_waited_for() {
        let two_minutes = looks_within(Duration::from_secs(120));
        assert!(two_minutes > looks());
        let word = Word {
            process: Process { id: 41, made: 7 },
            step: Step::Migrates,
        };
        let (ended, pauses, seen) = waited_for_another(
            &|look| (look < two_minutes).then_some(word),
            &|_, _| false,
            &|look| {
                if look < two_minutes {
                    Asked::No
                } else {
                    Asked::Answered(())
                }
            },
        );
        assert!(matches!(ended, Waited::Answered(())), "{ended:?}");
        assert_eq!(pauses, two_minutes);
        assert!(!seen.said_still, "two minutes are no standstill");
        let mut output = Vec::new();
        say_that_it_starts(&mut output, Path::new("home"), Said::Starts, &word);
        let said = String::from_utf8(output).expect("words");
        assert!(
            said.contains("it moves its store to a newer schema") && said.contains("waits for it"),
            "{said}"
        );
    }

    /// No wait is longer than an hour, also for a daemon whose word moves all the time, and what the
    /// command says then is that the daemon still starts.
    #[test]
    fn a_daemon_that_starts_for_ever_is_not_waited_for_beyond_the_whole_bound() {
        let starts = |look| Some(word_of(41, look));
        let (ended, pauses, seen) = waited_for_another(&starts, &|_, _| false, &|_| Asked::No);
        assert!(matches!(ended, Waited::Silent), "{ended:?}");
        assert_eq!((pauses, looks_within(WHOLE_MOST)), (36_000, 36_000));
        let said = unanswered("the daemon", &seen, true, |_| true);
        assert!(
            said.contains("the process 41, still starts after 60 minutes: it has read 35999"),
            "{said}"
        );
        // A question that takes its whole time is as long as fifty looks.
        let late = |_| Asked::Late;
        let (_, pauses, _) = waited_for_another(&starts, &|_, _| false, &late);
        assert_eq!(pauses, 36_000 / 50);
        let (ended, pauses, _) = waited_for_another(&|_| None, &|_, _| false, &late);
        assert!(matches!(ended, Waited::Silent), "{ended:?}");
        assert_eq!(pauses, 3, "three questions of 5 s");
    }

    /// The hour is that of the command and not of each daemon: where it starts another one, that one has
    /// what is left of the hour, and all of the bound for silence.
    #[test]
    fn a_second_daemon_has_what_the_first_left_of_the_whole_bound() {
        let mut seen = Watch::default();
        for look in 0..35_800 {
            let _ = seen.takes(Some(&word_of(41, look)), 1);
        }
        for _ in 0..100 {
            let _ = seen.takes(None, 1);
        }
        let mut seen = seen.anew();
        assert_eq!(
            (seen.last, seen.words.len()),
            (None, 0),
            "nothing of the first"
        );
        assert!(!seen.said_starts && !seen.said_still, "nothing is said yet");
        let mut left = 0;
        while seen.waits() {
            let _ = seen.takes(Some(&word_of(42, left)), 1);
            left += 1;
            assert!(left <= 36_000, "the hour begins anew");
        }
        assert_eq!(left, 100);
        assert!(seen.over());
        let mut silent = Watch {
            silent: 100,
            ..Watch::default()
        }
        .anew();
        while silent.waits() {
            let _ = silent.takes(None, 1);
        }
        assert_eq!(silent.all, looks());
    }

    /// A daemon that reads many events says that it starts for minutes before it answers: the wait
    /// goes on for as long as it does, and says once how far it is. The start of a home of 1.8
    /// million events took more than two minutes and was called a failure after fifteen seconds.
    #[test]
    fn a_daemon_that_says_that_it_starts_is_waited_for_until_it_answers() {
        let slow = 20 * looks();
        let (ended, pauses, said) = waited(slow, Some(slow + 3), None);
        assert!(matches!(ended, Waited::Answered(())), "{ended:?}");
        assert_eq!(pauses, slow + 3);
        assert_eq!(said, [(Said::Starts, STARTS)], "how far it is, said once");
        // A start of a moment says nothing.
        let (ended, _, said) = waited(5, Some(5), None);
        assert!(matches!(ended, Waited::Answered(())), "{ended:?}");
        assert_eq!(said, []);
    }

    /// The bound holds for a daemon that says nothing, counted from its last word.
    #[test]
    fn a_daemon_that_says_nothing_is_waited_for_within_the_bound() {
        let (ended, pauses, said) = waited(0, None, None);
        assert!(matches!(ended, Waited::Silent), "{ended:?}");
        assert_eq!(pauses, looks());
        assert_eq!(said, []);
        let (ended, pauses, _) = waited(400, None, None);
        assert!(matches!(ended, Waited::Silent), "{ended:?}");
        assert_eq!(pauses, 400 + looks());
    }

    /// A process that failed ends the wait at once, also beside its last word. One that ended with
    /// 0 found the home held by another daemon, and the wait goes on for that one.
    #[test]
    fn a_process_that_ended_ends_the_wait_but_where_another_daemon_holds_the_home() {
        let (ended, pauses, _) = waited(400, None, Some((7, 1)));
        assert!(matches!(ended, Waited::Ended(Some(1))), "{ended:?}");
        assert_eq!(pauses, 7);
        let (ended, _, _) = waited(400, Some(402), Some((7, 0)));
        assert!(matches!(ended, Waited::Answered(())), "{ended:?}");
        let (ended, pauses, _) = waited(0, None, Some((7, 0)));
        assert!(matches!(ended, Waited::Held), "{ended:?}");
        assert_eq!(pauses, looks());
    }

    /// A process that failed since a daemon that is busy holds the home is no end of the wait: the
    /// command goes on until that one answers, or until its own time is over.
    #[test]
    fn a_process_that_failed_beside_a_busy_daemon_does_not_end_the_wait() {
        let last = looks() - 1;
        let (ended, pauses, _) = waited_beside(0, Some(last), Some((7, 1)), u128::MAX);
        assert!(matches!(ended, Waited::Answered(())), "{ended:?}");
        assert_eq!(pauses, last);
        let (ended, pauses, _) = waited_beside(0, None, Some((7, 1)), u128::MAX);
        assert!(matches!(ended, Waited::Held), "{ended:?}");
        assert_eq!(pauses, looks());
    }

    /// A home that the other let go of is free, with whatever code the process of the command ended,
    /// and the command waits no longer for a daemon that is gone. One that says that it starts is
    /// waited for, whether its lock is seen or not.
    #[test]
    fn a_home_that_the_other_let_go_of_is_free() {
        for code in [0, 1] {
            let (ended, pauses, _) = waited_beside(0, None, Some((7, code)), 20);
            assert!(matches!(ended, Waited::Free), "{ended:?}");
            assert_eq!(pauses, 20);
        }
        let (ended, pauses, _) = waited_beside(30, Some(40), Some((7, 0)), 0);
        assert!(matches!(ended, Waited::Free), "{ended:?}");
        assert_eq!(pauses, 30, "once the word is gone");
    }

    /// A stop that found no daemon says that one may come again where the home has an entry, and
    /// nowhere else.
    #[test]
    fn a_stop_says_that_an_entry_may_start_the_daemon_again() {
        let there = Installed::Yes {
            program: PathBuf::from("hive"),
        };
        let line = comes_again(&Ok(there)).expect("a line");
        assert!(line.contains("hive daemon uninstall"), "{line}");
        assert_eq!(comes_again(&Ok(Installed::No)), None);
        assert_eq!(comes_again(&Err(io::Error::other("no answer"))), None);
    }

    /// A word that stands still for ten minutes is said once, and the wait goes on. A word that moves
    /// is none that stands still, however long the start takes.
    #[test]
    fn a_word_that_stands_still_for_ten_minutes_is_said_once_and_waited_for() {
        let still = looks_within(STILL_MOST);
        assert_eq!(still, 6_000);
        let (ended, pauses, said) = waited(3 * still, Some(3 * still), None);
        assert!(matches!(ended, Waited::Answered(())), "{ended:?}");
        assert_eq!(pauses, 3 * still);
        assert_eq!(said, [(Said::Starts, STARTS), (Said::Still, STARTS)]);
        let (_, _, said) = waited(still, Some(still), None);
        assert_eq!(said, [(Said::Starts, STARTS)], "a moment less than that");
        let mut seen = Watch::default();
        let mut said = Vec::new();
        for look in 0..3 * still {
            let moves = Word {
                step: Step::Reads {
                    read: u64::try_from(look / 1_000).expect("a count"),
                    of: 1800,
                },
                ..STARTS
            };
            said.extend(seen.takes(Some(&moves), 1));
        }
        assert_eq!(said, [Said::Starts], "a word that moves");
        let mut output = Vec::new();
        say_that_it_starts(&mut output, Path::new("home"), Said::Still, &STARTS);
        let output = String::from_utf8(output).expect("text");
        for part in [
            "the process 41, says nothing new for 10 minutes: it has read 120 of its 1800 events",
            "waits on",
            "daemon.log",
            if cfg!(windows) {
                "`taskkill /F /PID 41`"
            } else {
                "`kill 41`"
            },
        ] {
            assert!(output.contains(part), "{part}: {output}");
        }
    }

    /// The words of a wait that ended with no answer say what was seen: a daemon that said that it
    /// starts and was killed did not keep silent.
    #[test]
    fn a_daemon_that_ended_in_its_start_is_not_said_to_have_kept_silent() {
        let mut seen = Watch::default();
        let unknown = |_: &Word| panic!("no process is known");
        let said = unanswered("the daemon", &seen, false, unknown);
        assert_eq!(
            said,
            "the daemon did not answer within 15 s, and did not say that it starts"
        );
        let said = unanswered("the daemon", &seen, true, unknown);
        assert_eq!(
            said,
            "a process holds the home, and no daemon answered within 15 s"
        );
        seen.takes(Some(&STARTS), 1);
        seen.takes(None, 1);
        let ended = unanswered("the daemon", &seen, true, |_| false);
        assert_eq!(
            ended,
            "the daemon of the home, the process 41, said that it starts, and ended before it served. Its last word: it has read 120 of its 1800 events"
        );
        let runs = unanswered("the daemon", &seen, true, |_| true);
        assert!(
            runs.contains("did not answer within 15 s of its last word") && !runs.contains("ended"),
            "{runs}"
        );
    }

    /// A home in which this process stands for a daemon that starts: it holds the lock and writes the
    /// word. The gives of `after` run in the pauses of a command: at the pause `until` the daemon
    /// takes its word back, and its lock where `frees` says so.
    fn starts_until(home: &Path, until: u128, frees: bool) -> impl FnMut() {
        let mut lock = Some(HomeLock::take(home).expect("the lock of the home"));
        let starts = Word {
            process: process(std::process::id()).expect("the system names this process"),
            step: Step::Opens,
        };
        write_word(home, &starts).expect("the word is written");
        let home = home.to_owned();
        let mut pauses = 0;
        move || {
            pauses += 1;
            if pauses == until {
                std::fs::remove_file(home.join(STARTING_FILE)).expect("the word goes");
                if frees {
                    drop(lock.take());
                }
            }
        }
    }

    /// A stop of a daemon that starts waits for as long as the daemon says so, far beyond the bound
    /// for one that says nothing, and says how far it is. It ends once the lock of the home is free.
    #[test]
    fn a_stop_waits_beyond_its_bound_for_a_daemon_that_says_that_it_starts() {
        let home = Home::new("stop-waits").expect("a home of the test");
        let slow = 3 * looks();
        let mut daemon = starts_until(home.folder(), slow, true);
        let mut pauses = 0;
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = stop(
            home.folder(),
            &mut || {
                pauses += 1;
                daemon();
            },
            &mut output,
            &mut errors,
        );
        let said = String::from_utf8_lossy(&output).into_owned();
        assert_eq!(
            code,
            ExitCode::SUCCESS,
            "{}",
            String::from_utf8_lossy(&errors)
        );
        assert_eq!(pauses, slow, "it ends at the first look after the word");
        assert_eq!(
            said.matches(" starts, the process ").count(),
            1,
            "how far it is, said once: {said}"
        );
        assert!(said.contains("no daemon runs in"), "{said}");
    }

    /// A starter that runs, with the daemon that it started or without.
    fn runs(daemon: Option<u32>) -> Runs {
        Runs {
            starter: 41,
            daemon,
        }
    }

    /// What a stop beside a starter did in a home that `pauses` changes, by the count of the pauses: its
    /// end, that count, and all that it said. `starter` says what runs of the starter.
    fn stopped_beside(
        home: &Path,
        starter: &mut dyn FnMut() -> Option<Runs>,
        changes: &mut dyn FnMut(u128),
    ) -> (ExitCode, u128, String) {
        stopped_after(&mut Watch::default(), home, starter, changes)
    }

    /// What a stop did as [`stopped_beside`] says it, by a command that saw `seen` before.
    fn stopped_after(
        seen: &mut Watch,
        home: &Path,
        starter: &mut dyn FnMut() -> Option<Runs>,
        changes: &mut dyn FnMut(u128),
    ) -> (ExitCode, u128, String) {
        let mut pauses = 0;
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = stop_beside(
            home,
            seen,
            starter,
            &mut || {
                pauses += 1;
                assert!(pauses < 10_000, "the wait has no bound");
                changes(pauses);
            },
            &mut output,
            &mut errors,
        );
        output.extend(errors);
        (code, pauses, String::from_utf8_lossy(&output).into_owned())
    }

    /// A starter that does not end keeps the stop from being done, though no process holds the home, and
    /// the failure names its process.
    #[test]
    fn a_stop_is_not_done_while_a_starter_runs() {
        let home = Home::new("stop-starter").expect("a home of the test");
        for (daemon, says) in [
            (None, "after a failure, did not end within 15 s"),
            (
                Some(43),
                "after a failure, with the daemon that it started, the process 43, did not end",
            ),
        ] {
            let mut starter = || Some(runs(daemon));
            let (code, pauses, said) = stopped_beside(home.folder(), &mut starter, &mut |_| ());
            assert_eq!(code, ExitCode::FAILURE, "{said}");
            assert_eq!(pauses, looks());
            assert!(
                said.contains("the process 41, which") && said.contains(says),
                "{said}"
            );
        }
        let left = std::cell::Cell::new(4);
        let mut starter = || {
            left.set(left.get() - 1);
            (left.get() > 0).then_some(runs(None))
        };
        let (code, pauses, said) = stopped_beside(home.folder(), &mut starter, &mut |_| ());
        assert_eq!((code, pauses), (ExitCode::SUCCESS, 2), "{said}");
        assert!(said.contains("no daemon runs in"), "{said}");
    }

    /// A starter ends after its daemon, so it gets the whole of its time once the home is free, also
    /// where the daemon took longer to end than a silent one is waited for, or let go of the home at the
    /// last look for one that did not take the stop. One that ends within that time leaves the stop done.
    /// One that does not is said, after the time that the command names.
    #[test]
    fn a_starter_gets_its_time_after_a_daemon_that_was_slow_to_end() {
        let took: &'static [&'static str] = &["202 Accepted"];
        let refused: &'static [&'static str] = &["500 Internal Server Error"];
        let (slow, last) = (2 * looks(), looks() - 1);
        for (answers, frees, lasts, code, waited, says) in [
            (took, slow, Some(5), ExitCode::SUCCESS, 5, "stopped in"),
            (
                took,
                slow,
                Some(looks() - 1),
                ExitCode::SUCCESS,
                looks() - 1,
                "stopped in",
            ),
            (
                took,
                slow,
                None,
                ExitCode::FAILURE,
                looks(),
                "after a failure, did not end within 15 s. It starts none any more",
            ),
            (
                refused,
                last,
                Some(5),
                ExitCode::SUCCESS,
                5,
                "no daemon runs in",
            ),
            (
                refused,
                last,
                None,
                ExitCode::FAILURE,
                looks(),
                "after a failure, did not end within 15 s. It starts none any more",
            ),
        ] {
            let home = Home::new("stop-slow").expect("a home of the test");
            let mut lock = Some(HomeLock::take(home.folder()).expect("the lock of the home"));
            let _took = answers_stops(home.folder(), answers);
            let lives = std::cell::Cell::new(true);
            let (ended, pauses, said) = stopped_beside(
                home.folder(),
                &mut || lives.get().then_some(runs(None)),
                &mut |pause| {
                    if pause == frees {
                        drop(lock.take());
                    }
                    lives.set(lasts.is_none_or(|lasts| pause < frees + lasts));
                },
            );
            assert_eq!((ended, pauses), (code, frees + waited), "{lasts:?}: {said}");
            assert!(said.contains(says), "{lasts:?}: {said}");
        }
    }

    /// The whole bound of a command ends the time of a starter too, and the command names that bound
    /// then, and not a time that the starter did not get.
    #[test]
    fn a_starter_gets_no_time_beyond_the_whole_bound() {
        let home = Home::new("stop-whole").expect("a home of the test");
        let mut lock = Some(HomeLock::take(home.folder()).expect("the lock of the home"));
        let _took = answers_stops(home.folder(), &["202 Accepted"]);
        let left = 2 * looks() + 40;
        let mut seen = Watch {
            all: looks_within(WHOLE_MOST) - left,
            ..Watch::default()
        };
        let (code, pauses, said) = stopped_after(
            &mut seen,
            home.folder(),
            &mut || Some(runs(None)),
            &mut |pause| {
                if pause == 2 * looks() {
                    drop(lock.take());
                }
            },
        );
        assert_eq!((code, pauses), (ExitCode::FAILURE, left), "{said}");
        assert!(
            said.contains("after a failure, did not end within 60 minutes."),
            "{said}"
        );
    }

    /// A stop that fails since a process holds the home has told the starter, and says so.
    #[test]
    fn a_stop_that_fails_says_that_no_other_daemon_comes() {
        let home = Home::new("stop-held").expect("a home of the test");
        let _lock = HomeLock::take(home.folder()).expect("the lock of the home");
        for (runs, says) in [(Some(runs(None)), true), (None, false)] {
            let mut told = 0;
            let mut starter = || {
                told += 1;
                runs
            };
            let (code, _, said) = stopped_beside(home.folder(), &mut starter, &mut |_| ());
            assert_eq!(code, ExitCode::FAILURE, "{said}");
            assert!(told > 0, "the starter is told");
            assert_eq!(said.contains("No other one is started"), says, "{said}");
        }
    }

    /// A look for a starter that the system does not let the command make is said.
    #[cfg(windows)]
    #[test]
    fn a_starter_that_is_not_looked_for_is_said() {
        let mut errors = Vec::new();
        assert_eq!(looked_for(Ok(41), &mut errors), Some(41));
        assert!(errors.is_empty());
        let refused = Err::<u32, _>(io::ErrorKind::PermissionDenied.into());
        assert_eq!(looked_for(refused, &mut errors), None);
        let said = String::from_utf8_lossy(&errors).into_owned();
        assert!(said.contains("another daemon may come"), "{said}");
    }

    /// A daemon that its starter had only just made as the stop came holds the home later, in which the
    /// `api.json` of one before may lie: the stop asks it once it answers. It says that it stopped one,
    /// also where the starter ends some looks after its daemon.
    #[test]
    fn a_daemon_that_was_only_just_started_is_stopped_too() {
        let home = Home::new("stop-young").expect("a home of the test");
        let folder = home.folder();
        let mut lock = None;
        let mut took: Option<Arc<AtomicBool>> = None;
        let mut ends = 0;
        let lives = std::cell::Cell::new(true);
        stale_api_file(folder);
        let (code, _, said) = stopped_beside(
            folder,
            &mut || lives.get().then_some(runs(None)),
            &mut |pause| {
                if pause == 3 {
                    lock = Some(HomeLock::take(folder).expect("the lock of the home"));
                }
                if pause == 6 {
                    took = Some(answers_stops(folder, &["202 Accepted"]));
                }
                if took
                    .as_ref()
                    .is_some_and(|took| took.load(Ordering::SeqCst))
                {
                    drop(lock.take());
                    ends += 1;
                    lives.set(ends < 3);
                }
            },
        );
        assert_eq!(code, ExitCode::SUCCESS, "{said}");
        assert!(took.is_some_and(|took| took.load(Ordering::SeqCst)));
        assert!(said.contains("stopped in"), "{said}");
    }

    /// Writes the `api.json` of a daemon that is gone, whose port another program took: that one answers
    /// each request at once, without the proof of the daemon. A port that nobody holds would keep a
    /// request beside a held home for the whole of its time.
    fn stale_api_file(home: &Path) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        write_api_file(home, &api_file(&listener)).expect("api.json is written");
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.expect("a request comes");
                let head = BufReader::new(&stream).lines();
                let _ = head.map_while(Result::ok).find(String::is_empty);
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
            }
        });
    }

    /// The `api.json` of a daemon that listens on `listener`.
    fn api_file(listener: &TcpListener) -> ApiFile {
        ApiFile {
            api: MAJOR,
            port: listener.local_addr().expect("its address").port(),
            token: Token::from_bytes([7; 32]),
            proof: ProofKey::from_bytes([9; 32]),
        }
    }

    /// A daemon of the home that answers one stop after the other with `statuses`, and says once it took
    /// one.
    fn answers_stops(home: &Path, statuses: &'static [&'static str]) -> Arc<AtomicBool> {
        let answers = statuses.iter().map(|status| (*status, String::new()));
        answers_with(home, answers.collect())
    }

    /// The same, each answer with its body.
    fn answers_with(home: &Path, answers: Vec<(&'static str, String)>) -> Arc<AtomicBool> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        let file = api_file(&listener);
        write_api_file(home, &file).expect("api.json is written");
        let took = Arc::new(AtomicBool::new(false));
        let takes = Arc::clone(&took);
        thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().expect("the stop is asked");
                let mut nonce = None;
                for line in BufReader::new(&stream).lines() {
                    let line = line.expect("the head reads");
                    if line.is_empty() {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case(NONCE)
                    {
                        nonce = Nonce::read(value.trim());
                    }
                }
                takes.store(status.starts_with("202"), Ordering::SeqCst);
                let proof = file.proof.prove(&nonce.expect("a nonce"));
                write!(
                    stream,
                    "HTTP/1.1 {status}\r\n{PROOF}: {proof}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .expect("the answer goes");
            }
        });
        took
    }

    /// `hive daemon start` says on the screen what of the log waits for the word of the person, also of a daemon that runs
    /// already, in the words of the question about a launch. It says nothing of it where nothing waits, and the number alone
    /// where the list does not come.
    #[test]
    fn a_start_says_what_of_the_log_waits_for_the_person() {
        let counts = |held: u64| ("200 OK", json!({ "unknown_events": held }).to_string());
        let list = |held: u64, hidden: u64, unlisted: u64| {
            let rows: Vec<Value> = (0..held - unlisted)
                .map(|row| json!({ "change": row + 1, "why": "its text is no JSON" }))
                .collect();
            let item = json!({
                "held": held, "accepted": 0, "unlisted": unlisted, "hidden": hidden, "rows": rows,
            });
            let one = json!({ "cursor": "m1-0.1", "at": "2030-01-07T10:00:00.000Z", "item": item });
            ("200 OK", one.to_string())
        };
        let lost = |events: u64, nameless: u64| {
            let events = NonZeroU64::new(events).expect("a number");
            launch::lost(lost::Told::new(events, 0).lacking(nameless).into())
        };
        let hides = " 1 of these is only hidden by a damaged index: nothing of it is lost, and Hive makes that index anew where it can, once the rest is accepted.";
        for (case, answers, says) in [
            ("nothing", vec![("200 OK", "{}".to_owned())], None),
            ("one row", vec![counts(1), list(1, 0, 0)], Some(lost(1, 0))),
            ("no row", vec![counts(1), list(1, 0, 1)], Some(lost(1, 1))),
            (
                "one is hidden",
                vec![counts(3), list(3, 1, 1)],
                Some(lost(3, 0) + hides),
            ),
            ("accepted since", vec![counts(1), list(0, 0, 0)], None),
            (
                "no list",
                vec![counts(2), ("501 Not Implemented", "{}".to_owned())],
                Some(lost(2, 0)),
            ),
        ] {
            for runs in [true, false] {
                let home = Home::new("start-lost").expect("a home of the test");
                let (mut output, mut errors) = (Vec::new(), Vec::new());
                if runs {
                    answers_with(home.folder(), answers.clone());
                }
                let code = start_with(
                    home.folder(),
                    &mut |home| {
                        assert!(!runs, "one runs already");
                        answers_with(home, answers.clone());
                        Some(ByEntry { broke_away: true })
                    },
                    &mut |_, _| panic!("the entry starts it"),
                    &mut |_, _| Some(true),
                    &mut || (),
                    &mut output,
                    &mut errors,
                );
                let said = String::from_utf8(output).expect("text");
                assert_eq!(code, ExitCode::SUCCESS, "{case}: {errors:?}");
                let mut lines = said.lines();
                let first = lines.next().expect("a line");
                let begins = if runs {
                    "runs already in"
                } else {
                    "started in"
                };
                assert!(first.contains(begins), "{case}: {said}");
                let says = says.as_ref().map(|says| format!("hive daemon: {says}"));
                assert_eq!(lines.next(), says.as_deref(), "{case}");
                assert_eq!(lines.next(), None, "{case}");
            }
        }
    }

    /// A stop that a daemon answered with `503` asks again though no word says any more that the daemon
    /// starts: the start ended between the two, and the daemon went on for good.
    #[test]
    fn a_stop_that_a_starting_daemon_refused_asks_again() {
        let home = Home::new("stop-again").expect("a home of the test");
        let mut lock = Some(HomeLock::take(home.folder()).expect("the lock of the home"));
        let took = answers_stops(home.folder(), &["503 Service Unavailable", "202 Accepted"]);
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = stop(
            home.folder(),
            &mut || {
                if took.load(Ordering::SeqCst) {
                    drop(lock.take());
                }
            },
            &mut output,
            &mut errors,
        );
        assert_eq!(
            code,
            ExitCode::SUCCESS,
            "{}",
            String::from_utf8_lossy(&errors)
        );
        assert!(String::from_utf8_lossy(&output).contains("stopped in"));
    }

    /// A daemon that took the stop is waited for beyond the bound for one that says nothing, up to a
    /// minute, and the command says every ten seconds what it waits for. One that did not take it is
    /// waited for no longer than before, and nothing is said meanwhile.
    #[test]
    fn a_stop_that_the_daemon_took_is_waited_for_up_to_a_minute() {
        let minute = looks_within(TOOK_MOST);
        let refuses = "500 Internal Server Error";
        for (status, ends, code, waited, lines) in [
            ("202 Accepted", Some(2), ExitCode::SUCCESS, 2, 0),
            (
                "202 Accepted",
                Some(2 * looks()),
                ExitCode::SUCCESS,
                2 * looks(),
                3,
            ),
            ("202 Accepted", None, ExitCode::FAILURE, minute, 5),
            (refuses, None, ExitCode::FAILURE, looks(), 0),
        ] {
            let home = Home::new("stop-took").expect("a home of the test");
            let mut lock = Some(HomeLock::take(home.folder()).expect("the lock of the home"));
            let statuses: &'static [&'static str] = if status == refuses {
                &["500 Internal Server Error"]
            } else {
                &["202 Accepted"]
            };
            let _took = answers_stops(home.folder(), statuses);
            let (ended, pauses, said) = stopped_beside(home.folder(), &mut || None, &mut |pause| {
                if Some(pause) == ends {
                    drop(lock.take());
                }
            });
            assert_eq!((ended, pauses), (code, waited), "{status}: {said}");
            assert_eq!(
                said.matches("took the stop ").count(),
                lines + usize::from(status != refuses && ends.is_none()),
                "{said}"
            );
            assert_eq!(said.matches(" s ago, and keeps").count(), lines, "{said}");
            assert_eq!(said.contains("took the stop 10 s ago"), lines > 0, "{said}");
            assert_eq!(
                said.contains("did not stop within 60 s: it took the stop and still"),
                status != refuses && ends.is_none(),
                "{said}"
            );
            assert_eq!(
                said.contains("did not stop within 15 s"),
                status == refuses,
                "{said}"
            );
        }
    }

    /// A start goes through the entry of the home first, and starts a daemon of its own only where that
    /// did not. Where a daemon of the home says that it starts, it does neither.
    #[test]
    fn a_start_goes_through_the_entry_first() {
        for by_entry in [true, false] {
            let home = Home::new("start-entry").expect("a home of the test");
            let (mut asked, mut spawned, mut pauses) = (0, 0, 0);
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = start_with(
                home.folder(),
                &mut |_| {
                    asked += 1;
                    by_entry.then_some(ByEntry { broke_away: true })
                },
                &mut |_, _| {
                    spawned += 1;
                    None
                },
                &mut |_, daemon| {
                    assert_eq!(daemon, None, "none answers");
                    Some(true)
                },
                &mut || pauses += 1,
                &mut output,
                &mut errors,
            );
            let said = String::from_utf8_lossy(&errors).into_owned();
            assert_eq!(code, ExitCode::FAILURE, "nothing serves: {said}");
            assert_eq!((asked, spawned), (1, u32::from(!by_entry)));
            assert_eq!(pauses, if by_entry { looks() } else { 0 });
            assert_eq!(
                said.contains("It is started again after a failure"),
                by_entry,
                "{said}"
            );
        }
        let home = Home::new("start-beside").expect("a home of the test");
        let mut daemon = starts_until(home.folder(), 2, false);
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = start_with(
            home.folder(),
            &mut |_| panic!("one starts already"),
            &mut |_, _| panic!("one starts already"),
            &mut |_, _| None,
            &mut || daemon(),
            &mut output,
            &mut errors,
        );
        assert_eq!(code, ExitCode::FAILURE, "that one never answers");
    }

    /// In the shell of a session the daemon is started by the entry of the home alone. Without one, and
    /// where the entry starts none, the start is refused, and the words name the process of the harness
    /// and where to type the command. A daemon that runs already is done, as anywhere.
    #[test]
    fn a_start_in_a_session_goes_through_the_entry_alone() {
        let start = |home: &Path, alone: &mut dyn FnMut(&Path) -> io::Result<bool>| {
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = start_in_a_session(
                home,
                4242,
                alone,
                &mut |_, _| None,
                &mut || (),
                &mut output,
                &mut errors,
            );
            let said = |of: Vec<u8>| String::from_utf8(of).expect("text");
            (code, said(output), said(errors))
        };
        let home = Home::new("start-session").expect("a home of the test");
        let (none, fails) = ("has no start at logon", "the scheduler sleeps");
        for (has, not) in [(none, fails), (fails, none)] {
            let mut alone = |_: &Path| {
                if has == none {
                    Ok(false)
                } else {
                    Err(io::Error::other(fails))
                }
            };
            let (code, _, errors) = start(home.folder(), &mut alone);
            assert_eq!(code, ExitCode::FAILURE);
            assert!(errors.contains("the process 4242"), "{errors}");
            assert!(errors.contains(has) && !errors.contains(not), "{errors}");
            let way = "Type hive daemon start in a terminal that no session started";
            assert!(errors.contains(way), "{errors}");
            // An install changes nothing where the entry stands and starts none.
            let install = errors.contains("Once hive daemon install was typed there");
            assert_eq!(install, has == none, "{errors}");
            assert!(!errors.contains(START_IN_SESSION), "{errors}");
        }
        let mut alone = |home: &Path| {
            // It answers this start, and the one after it.
            answers_stops(home, &["200 OK", "200 OK"]);
            Ok(true)
        };
        let (code, output, errors) = start(home.folder(), &mut alone);
        assert_eq!(code, ExitCode::SUCCESS, "{errors}");
        assert!(output.contains("started in"), "{output}");
        let (code, output, _) = start(home.folder(), &mut |_| panic!("one runs already"));
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(output.contains("runs already"), "{output}");
    }

    /// What a start by the entry said, whose daemon answers at once: that its starter could not leave
    /// the job of the command line, by `broke_away`, and what `again` gives of the daemon.
    fn started_by_the_entry(broke_away: bool, again: Option<bool>) -> String {
        let home = Home::new("start-says").expect("a home of the test");
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = start_with(
            home.folder(),
            &mut |home| {
                answers_stops(home, &["200 OK"]);
                Some(ByEntry { broke_away })
            },
            &mut |_, _| panic!("the entry starts it"),
            &mut |_, _| again,
            &mut || (),
            &mut output,
            &mut errors,
        );
        let said = String::from_utf8_lossy(&output).into_owned();
        assert_eq!(code, ExitCode::SUCCESS, "{errors:?}");
        assert!(said.contains("started in"), "{said}");
        said
    }

    /// A start by the entry says that the daemon ends with the job of the command line where what starts
    /// it could not leave that, and that nothing starts the daemon again where that is so.
    #[test]
    fn a_start_by_the_entry_says_what_becomes_of_the_daemon() {
        for broke_away in [true, false] {
            let said = started_by_the_entry(broke_away, Some(true));
            assert_eq!(said.contains(IN_JOB), !broke_away, "{said}");
            assert!(!said.contains(UNWATCHED), "{said}");
        }
        assert!(started_by_the_entry(true, Some(false)).contains(UNWATCHED));
        assert!(!started_by_the_entry(true, None).contains(UNWATCHED));
    }

    /// A program that waits for its input, and stands for a daemon that starts and then fails.
    struct Fails(std::process::Child);

    impl Fails {
        /// It says in `home` that it starts.
        fn starting(home: &Path) -> Self {
            let program = if cfg!(windows) { "findstr.exe" } else { "cat" };
            let mut command = std::process::Command::new(program);
            if cfg!(windows) {
                command.arg("x");
            }
            let child = command
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::null())
                .spawn()
                .expect("it starts");
            let word = Word {
                process: process(child.id()).expect("the system names it"),
                step: Step::Opens,
            };
            write_word(home, &word).expect("the word is written");
            Self(child)
        }
    }

    impl Drop for Fails {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Where each daemon that the entry starts fails late in its start, a start and an install end with
    /// the first one, name it, say that another is started, and where the log is.
    #[test]
    fn a_start_and_an_install_end_as_the_daemon_of_the_entry_fails() {
        for install in [false, true] {
            let home = Home::new("start-fails").expect("a home of the test");
            let daemon = std::cell::RefCell::new(None);
            let starts = |home: &Path| *daemon.borrow_mut() = Some(Fails::starting(home));
            let first = std::cell::Cell::new(0);
            let mut pauses = 0;
            let mut pause = || {
                pauses += 1;
                if pauses == 1 {
                    first.set(daemon.borrow().as_ref().map_or(0, |daemon| daemon.0.id()));
                }
                // Each starts for 70 s, and the next one comes 5 s after its end.
                match pauses % 750 {
                    700 => drop(daemon.borrow_mut().take()),
                    0 => starts(home.folder()),
                    _ => {}
                }
                assert!(pauses < 10_000, "the command waits for each");
            };
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let code = if install {
                installed(
                    home.folder(),
                    &mut |entry| {
                        starts(&entry.home);
                        Ok((Done::Installed, vec![Warning::InJob]))
                    },
                    &mut |_, _, _| panic!("the entry starts the daemon"),
                    &mut |_, _| Some(true),
                    &mut pause,
                    &mut output,
                    &mut errors,
                )
            } else {
                start_with(
                    home.folder(),
                    &mut |home| {
                        starts(home);
                        Some(ByEntry { broke_away: true })
                    },
                    &mut |_, _| panic!("the entry starts the daemon"),
                    &mut |_, _| Some(true),
                    &mut pause,
                    &mut output,
                    &mut errors,
                )
            };
            let errors = String::from_utf8_lossy(&errors).into_owned();
            let output = String::from_utf8_lossy(&output).into_owned();
            assert_eq!(code, ExitCode::FAILURE, "{errors}");
            assert_eq!(pauses, 700, "{errors}");
            let log = Path::new(LOGS).join(LOG_FILE);
            for part in [
                format!(
                    "the process {}, said that it starts, and ended",
                    first.get()
                ),
                "It is started again after a failure".to_owned(),
                format!("{}:", log.display()),
            ] {
                assert!(errors.contains(&part), "{part}: {errors}");
            }
            assert_eq!(output.contains(IN_JOB), install, "{output}");
        }
    }

    /// The port of a daemon that is gone answers a question soon, and does not count as one that took the
    /// whole of its time: the next daemon would have a second to come.
    #[test]
    fn a_question_to_a_port_that_nothing_holds_is_a_short_one() {
        let home = Home::new("ask-gone").expect("a home of the test");
        assert!(matches!(asked(home.folder()), Asked::No), "no api.json");
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("a port");
        // The system gives port 1 to nobody, while a port that was let go can be another program's by now.
        let gone = ApiFile {
            port: 1,
            ..api_file(&listener)
        };
        write_api_file(home.folder(), &gone).expect("api.json is written");
        let gone = asked(home.folder());
        assert!(matches!(gone, Asked::No), "{gone:?}");
    }

    /// A home that a process holds in silence is said to be held, and not that the daemon was silent.
    #[test]
    fn a_start_by_the_entry_beside_a_home_that_is_held_says_so() {
        let home = Home::new("start-held").expect("a home of the test");
        let _lock = HomeLock::take(home.folder()).expect("the lock of the home");
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = start_with(
            home.folder(),
            &mut |_| Some(ByEntry { broke_away: true }),
            &mut |_, _| panic!("the entry starts the daemon"),
            &mut |_, _| Some(false),
            &mut || (),
            &mut output,
            &mut errors,
        );
        let said = String::from_utf8_lossy(&errors).into_owned();
        assert_eq!(code, ExitCode::FAILURE);
        assert!(
            said.contains("a process holds the home, and no daemon answered within 15 s"),
            "{said}"
        );
        assert!(said.contains("Nothing starts it again"), "{said}");
    }

    /// An install beside a daemon of the home that starts, as one that another command started,
    /// waits for that one as long as it says so. The entry that it registers is one of the test, and
    /// none of the system.
    #[test]
    fn an_install_waits_beyond_its_bound_for_a_daemon_that_says_that_it_starts() {
        let home = Home::new("install-waits").expect("a home of the test");
        let slow = 3 * looks();
        let mut daemon = starts_until(home.folder(), slow, false);
        let mut pauses = 0;
        let mut registered = 0;
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = installed(
            home.folder(),
            &mut |_| {
                registered += 1;
                Ok((Done::Installed, Vec::new()))
            },
            &mut |_, _, _| panic!("the entry starts the daemon"),
            &mut |_, _| None,
            &mut || {
                pauses += 1;
                daemon();
            },
            &mut output,
            &mut errors,
        );
        let output = String::from_utf8_lossy(&output).into_owned();
        let errors = String::from_utf8_lossy(&errors).into_owned();
        assert_eq!(registered, 1);
        assert_eq!(
            output.matches(" starts, the process ").count(),
            1,
            "how far it is, said once: {output}"
        );
        // This process takes its word back and never answers, so the bound holds from then on.
        assert_eq!(pauses, slow + looks(), "{errors}");
        assert_eq!(code, ExitCode::FAILURE, "{errors}");
        assert!(
            errors.contains("said that it starts, and did not answer within 15 s"),
            "{errors}"
        );
    }

    /// An entry that this user may not change ends the command once the rest is done, which its last
    /// line says, with the command that takes the entry away. Any other failure ends it at once.
    #[test]
    fn a_locked_entry_is_said_with_the_way_out_and_the_rest_is_done() {
        let remove = "schtasks /Delete /TN hive-daemon /F";
        let locked = Locked::Own {
            name: "hive-daemon".to_owned(),
            why: "schtasks ended with 1: ERROR: x".to_owned(),
            remove: remove.to_owned(),
        };
        let home = Home::new("locked-entry").expect("a home of the test");
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = uninstalled(
            home.folder(),
            &mut |_| Err(io::Error::other(locked.clone())),
            &mut output,
            &mut errors,
        );
        let output = String::from_utf8_lossy(&output).into_owned();
        let errors = String::from_utf8_lossy(&errors).into_owned();
        assert_eq!(code, ExitCode::FAILURE, "{errors}");
        assert!(errors.trim_end().ends_with(REST_DONE), "{errors}");
        assert!(output.contains("no daemon runs in"), "{output}");
        assert_eq!(errors.matches(remove).count(), 1, "{errors}");
        // The home of the test is not the default one, so the entry that stays is an older one.
        assert!(
            errors.contains(" is gone, and the entry hive-daemon of an older Hive was not removed"),
            "{errors}"
        );

        // An install over it starts the daemon, once.
        let mut started = 0;
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = installed(
            home.folder(),
            &mut |_| Err(io::Error::other(locked.clone())),
            &mut |of, _, _| {
                started += 1;
                assert!(of.ends_with(home.folder().file_name().expect("a name")));
                ExitCode::SUCCESS
            },
            &mut |_, _| panic!("the daemon is that of the start"),
            &mut || panic!("no entry is waited for"),
            &mut output,
            &mut errors,
        );
        let errors = String::from_utf8_lossy(&errors).into_owned();
        assert_eq!((code, started), (ExitCode::FAILURE, 1), "{errors}");
        assert!(errors.trim_end().ends_with(REST_DONE), "{errors}");
        assert_eq!(errors.matches(remove).count(), 1, "{errors}");

        let mut errors = Vec::new();
        for (error, rest) in [
            (io::Error::other(locked), Some(ExitCode::FAILURE)),
            (io::Error::other("no answer"), None),
        ] {
            let code = not_done(&error, "install", &mut errors, |_| {
                rest.expect("nothing is done after another failure")
            });
            assert_eq!(code, ExitCode::FAILURE);
        }
        assert!(errors.is_empty(), "no word says that the rest is done");
    }

    /// An install that keeps a locked entry says so, and how it is taken away.
    #[test]
    fn an_install_that_keeps_a_locked_entry_says_how_it_is_taken_away() {
        let home = Home::new("kept-entry").expect("a home of the test");
        let remove = "schtasks /Delete /TN hive-daemon /F";
        let locked = Locked::Own {
            name: "hive-daemon".to_owned(),
            why: "schtasks ended with 1: ERROR: x".to_owned(),
            remove: remove.to_owned(),
        };
        let (mut output, mut errors) = (Vec::new(), Vec::new());
        let code = installed(
            home.folder(),
            &mut |_| {
                Ok((
                    Done::AlreadyInstalled,
                    vec![Warning::Locked(locked.clone())],
                ))
            },
            &mut |_, _, _| panic!("the entry starts the daemon"),
            &mut |_, _| None,
            &mut || {},
            &mut output,
            &mut errors,
        );
        let output = String::from_utf8_lossy(&output).into_owned();
        assert_eq!(output.matches(remove).count(), 1, "{output}");
        assert!(output.contains("is left as it is"), "{output}");
        assert_eq!(code, ExitCode::FAILURE, "no daemon of the test answers");

        // One of an older Hive beside the entry does harm only where it runs another program.
        for (other, words) in [
            (None, "does no harm"),
            (Some("before.exe".into()), "starts before.exe at each logon"),
        ] {
            let (mut output, mut errors) = (Vec::new(), Vec::new());
            let warning = Warning::Older {
                locked: locked.clone(),
                other,
            };
            let code = installed(
                home.folder(),
                &mut |_| Ok((Done::Installed, vec![warning.clone()])),
                &mut |_, _, _| panic!("the entry starts the daemon"),
                &mut |_, _| None,
                &mut || {},
                &mut output,
                &mut errors,
            );
            let output = String::from_utf8_lossy(&output).into_owned();
            assert_eq!(code, ExitCode::FAILURE, "no daemon of the test answers");
            assert_eq!(output.matches(remove).count(), 1, "{output}");
            assert_eq!(
                output.matches("does no harm").count(),
                usize::from(words == "does no harm")
            );
            assert!(output.contains(words), "{output}");
        }
    }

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

    /// The keeper of a session is a word of its own, which the usage does not name: the daemon
    /// alone runs it.
    #[test]
    fn the_word_keep_names_the_keeper_of_a_session_and_stands_in_no_usage() {
        assert_eq!(Command::parse(&["keep"]), Some(Command::Keep));
        assert!(!USAGE.contains(KEEP));
    }

    /// The daemon hands its home on to the hooks of the sessions that it launches, which run in other
    /// folders, so a relative `--home` is made whole before it serves.
    #[test]
    fn a_daemon_serves_a_relative_home_by_its_whole_path() {
        let of = |words: &[&str], home: &Path| match Command::parse(words) {
            Some(Command::Run(run)) => config_of(run, home).expect("a home").home,
            other => panic!("no run in the foreground: {other:?}"),
        };
        let folder = std::env::current_dir().expect("the folder of the test");
        let own = folder.join("own");
        assert_eq!(of(&["--home", "there"], &own), folder.join("there"));
        assert_eq!(of(&["--detached"], &own), own);
    }

    #[test]
    fn a_flag_given_twice_and_an_unknown_word_name_no_command() {
        assert_eq!(Command::parse(&["--detached", "--detached"]), None);
        let again = Command::parse(&["--again", "--home", "there"]);
        #[cfg(windows)]
        {
            assert_eq!(again, Some(Command::Again(Some(PathBuf::from("there")))));
            assert_eq!(Command::parse(&["--again"]), Some(Command::Again(None)));
        }
        #[cfg(not(windows))]
        assert_eq!(again, None, "the task of Windows alone runs so");
        assert_eq!(Command::parse(&["--again", "--home", ""]), None);
        assert_eq!(Command::parse(&["--again", "--detached"]), None);
        assert_eq!(Command::parse(&["begin"]), None);
        assert_eq!(Command::parse(&["start", "now"]), None);
        assert_eq!(Command::parse(&["keep", "now"]), None);
    }
}
