//! The server that a live play runs against.

use std::fs::{self, File};
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use hive_api::contract::door::{API_FILE, ApiFile};

use super::home::Home;
use super::play::HOME_VAR;
use super::process::{self, Ended, Group, TICK};
use crate::mock_api::{MockApi, Options, StartError, draw};

/// A server of the API under a live play: the mock server on a golden log ([`Mock`]), or the
/// daemon ([`Daemon`]).
pub trait Server: Send + Sync {
    /// The address that it serves the API at.
    fn address(&self) -> SocketAddr;

    /// The token of its `api.json`, as text.
    fn token(&self) -> String;

    /// The temporary home that it runs on.
    fn home(&self) -> &Path;
}

/// A server whose log a test makes grow by hand: the mock server. The daemon is no such server,
/// since its log grows by what it ingests.
pub trait Grows: Server {
    /// How many events of its log are released.
    fn released(&self) -> u32;

    /// Releases events up to this count, or up to the end of the log where it is shorter, and
    /// returns when every open stream has them, or was cut off for taking no frame, or after a
    /// bound of the server's own. A smaller count releases nothing, and nothing released is taken
    /// back.
    fn release_to(&self, count: u32);

    /// Waits until the server cut off every open stream whose client takes nothing, within a bound
    /// of the server's own, and says whether it did. A server that cannot tell does not wait and
    /// says `false`, as this method does where a server has none of its own: the case of the
    /// cut-off then pauses by the real clock.
    fn cut_off(&self) -> bool {
        false
    }
}

/// The mock server as the server of a live play.
pub struct Mock {
    /// The mock server.
    pub api: MockApi,
    /// Its home.
    pub home: Home,
}

impl Mock {
    /// Starts the mock server on the golden log of the folder `log`, on a home of its own, with a
    /// token that [`draw`] drew and the options that `change` makes of those of [`Options::new`]: a
    /// test holds the log with `hold`, and shortens the times of the stream. The server stops, and
    /// its home goes, when the `Mock` is dropped, in that order.
    pub fn start(log: PathBuf, change: impl FnOnce(&mut Options)) -> Result<Self, StartError> {
        let home = Home::new("mock").map_err(|why| StartError::Io("making the home", why))?;
        let mut options = Options::new(log, home.folder().to_owned(), draw());
        change(&mut options);
        let api = MockApi::start(options)?;
        Ok(Self { api, home })
    }
}

impl Server for Mock {
    fn address(&self) -> SocketAddr {
        self.api.address()
    }

    /// The token as the mock wrote it into its `api.json`.
    fn token(&self) -> String {
        self.api.token().as_str().to_owned()
    }

    fn home(&self) -> &Path {
        self.home.folder()
    }
}

/// The file of the home of a daemon that says that it starts, there until it serves.
const STARTING_FILE: &str = "starting.json";

/// The file of the home of a daemon that holds its standard output.
const OUT: &str = "daemon.out";

/// The file of the home of a daemon that holds its standard error.
const ERR: &str = "daemon.err";

/// The daemon as the server of a live play: the program `hive`, started as
/// `hive daemon --until-stdin-ends` on a temporary home of its own, through the process layer.
///
/// It starts as a person starts it, with [`HOME_VAR`] naming its home, and the runner knows that
/// it serves once its `api.json` lies whole in that home and its `starting.json` does not. A daemon
/// whose start takes longer than a moment writes `api.json` while it still reads its events, and
/// answers every request `503 busy` until it serves. The word that it starts stands in the home
/// before that file does, and goes once it serves. It stops at the end of its standard input, which is how the process layer ends
/// a program on every system ([`Daemon::stop`]). Its standard output and error go to files of its
/// home, and a failure shows its standard error. Where no stop came, the drop ends it as the
/// process layer ends what is left, and then removes its home.
pub struct Daemon {
    /// The group of its one program. It drops before the home, so the program has ended when the
    /// home goes.
    group: Group,
    /// The place of the program in the group.
    at: usize,
    /// The id of the process of the program.
    pid: u32,
    /// What its `api.json` said.
    file: ApiFile,
    /// Its home.
    home: Home,
}

/// How a daemon stopped.
#[derive(Debug)]
pub struct Stopped {
    /// How its program ended: by itself with its exit code, or ended by the runner.
    pub ended: Ended,
    /// Whether its `api.json` was still in its home after it ended.
    pub api_file_left: bool,
    /// What of its group still ran after the end ([`Group::left`]).
    pub left: Vec<String>,
    /// Its standard error.
    pub errors: String,
}

impl Daemon {
    /// Starts the program `hive` at this path as the daemon of a play (the type's doc), and waits
    /// within `wait` until it serves.
    pub fn start(hive: &Path, wait: Duration) -> io::Result<Self> {
        Self::start_with(wait, |home| {
            let mut command = Command::new(hive);
            command
                .args(["daemon", "--until-stdin-ends"])
                .env(HOME_VAR, home);
            command
        })
    }

    /// Starts the command that `command` makes for a new temporary home, and waits within `wait`
    /// until it serves (the type's doc). A program that ends first, or that does not serve within
    /// the wait, is ended, and the error says what came and what the program wrote on its standard
    /// error.
    pub fn start_with(wait: Duration, command: impl FnOnce(&Path) -> Command) -> io::Result<Self> {
        let home = Home::new("daemon")?;
        let out = File::create(home.folder().join(OUT))?;
        let err = File::create(home.folder().join(ERR))?;
        let mut group = Group::new();
        let at = group.start_with("the daemon", command(home.folder()), out.into(), err.into())?;
        let pid = group
            .at(at)
            .map(|started| started.id())
            .ok_or_else(|| io::Error::other("the group holds no daemon at the place it gave"))?;
        let path = home.folder().join(API_FILE);
        let starting = home.folder().join(STARTING_FILE);
        let came = process::until(wait, TICK, || {
            // The daemon moves a whole file into place, so a file that does not read is one
            // that is not there yet. Its word is looked for after the file: it stands before the
            // file does, so where the file is there and the word is not, the start is over.
            if let Some(file) = fs::read(&path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<ApiFile>(&bytes).ok())
                && matches!(starting.try_exists(), Ok(false))
            {
                return Some(Ok(file));
            }
            match group.at(at).map(process::Proc::exited) {
                Some(Ok(None)) => None,
                Some(Ok(Some(code))) => Some(Err(format!(
                    "the daemon ended with the exit code {code} before it served"
                ))),
                Some(Err(error)) => Some(Err(format!(
                    "the system did not say whether the daemon still runs: {error}"
                ))),
                None => Some(Err("the group holds no daemon".to_owned())),
            }
        });
        let failed = match came {
            Some(Ok(file)) => {
                return Ok(Self {
                    group,
                    at,
                    pid,
                    file,
                    home,
                });
            }
            Some(Err(why)) => why,
            None => match fs::read_to_string(&starting) {
                Ok(word) => format!("the daemon still starts after {wait:?}, and says {word}"),
                Err(_) => format!("the daemon wrote no whole {API_FILE} within {wait:?}"),
            },
        };
        let ended = group.end(at, Duration::ZERO);
        let errors = fs::read_to_string(home.folder().join(ERR)).unwrap_or_default();
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            format!("{failed} (it was then ended: {ended:?}); its standard error:\n{errors}"),
        ))
    }

    /// The id of the process that [`Daemon::start`] or [`Daemon::start_with`] started, as the
    /// system names it: a test reads the memory and the handles of the daemon by it. It names the
    /// process after the daemon stopped as well, when the system may have given the id to another.
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// Stops the daemon as the process layer ends a program: its standard input ends, and it has
    /// `wait` to end by itself before the system ends it. It says how the program ended, whether
    /// its `api.json` was left, and what of its group still runs.
    pub fn stop(&mut self, wait: Duration) -> io::Result<Stopped> {
        let ended = self.group.end(self.at, wait)?;
        Ok(Stopped {
            ended,
            api_file_left: self.home.folder().join(API_FILE).exists(),
            left: self.group.left(),
            errors: fs::read_to_string(self.home.folder().join(ERR)).unwrap_or_default(),
        })
    }
}

impl Server for Daemon {
    fn address(&self) -> SocketAddr {
        SocketAddr::from((Ipv4Addr::LOCALHOST, self.file.port))
    }

    /// The token as the daemon wrote it into its `api.json`.
    fn token(&self) -> String {
        self.file.token.as_str().to_owned()
    }

    fn home(&self) -> &Path {
        self.home.folder()
    }
}

impl Grows for Mock {
    fn released(&self) -> u32 {
        self.api.released()
    }

    /// Releases, and then settles twice. One settle waits at most five quarters of the cut-off of
    /// the mock. A stream whose write began late on a busy machine, after the first quarter of
    /// that wait, is still within its cut-off when the first settle gives up, and the second
    /// waits for it once more; where every stream settled, it returns at once.
    fn release_to(&self, count: u32) {
        self.api.release(count);
        self.api.settle();
        self.api.settle();
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::net::TcpListener;

    use hive_api::contract::MAJOR;
    use hive_api::contract::door::Token;
    use hive_api::contract::proof::ProofKey;

    use super::*;
    use crate::golden::format::GoldenLog;
    use crate::mock_api::seed;

    fn on_the_seed_log(hold: bool) -> Mock {
        Mock::start(seed::folder(), |options| options.hold = hold)
            .unwrap_or_else(|why| panic!("the mock starts on the seed log: {why}"))
    }

    #[test]
    fn the_token_of_the_mock_is_the_one_of_its_api_file() {
        let mock = on_the_seed_log(false);
        let text = std::fs::read_to_string(mock.home().join(API_FILE))
            .expect("the mock writes api.json into its home");
        let file: ApiFile = serde_json::from_str(&text).expect("api.json reads");
        assert!(
            file.token.is(&mock.token()),
            "Mock::token gives the token of api.json, as a client of the server reads it"
        );
        assert_eq!(file.port, mock.address().port(), "api.json names its port");
    }

    #[test]
    fn release_to_releases_up_to_the_count_and_never_takes_back() {
        let mock = on_the_seed_log(true);
        let len = GoldenLog::read(&seed::folder())
            .expect("the seed log reads")
            .len();
        assert_eq!(mock.released(), 0, "a held mock releases nothing at first");
        mock.release_to(5);
        assert_eq!(mock.released(), 5);
        mock.release_to(3);
        assert_eq!(mock.released(), 5, "a smaller count releases nothing");
        mock.release_to(u32::MAX);
        assert_eq!(
            mock.released(),
            len,
            "a count past the end releases the log"
        );
    }

    /// The kit's wait for a daemon to serve and to stop: far past what either takes.
    const WAIT: Duration = Duration::from_secs(60);

    /// The name of [`stands_for_a_daemon`] among the tests of this executable.
    fn stands_for_a_daemon_test() -> String {
        let path = module_path!();
        format!(
            "{}::stands_for_a_daemon",
            path.split_once("::").map_or(path, |(_, inside)| inside)
        )
    }

    /// This test executable, run with these arguments, for a home.
    fn this_test(args: Vec<String>) -> impl FnOnce(&Path) -> Command {
        move |home| {
            let program = std::env::current_exe()
                .unwrap_or_else(|error| panic!("the test does not know its own program: {error}"));
            let mut command = Command::new(program);
            command.args(args).env(HOME_VAR, home);
            command
        }
    }

    /// The file of the home of [`stands_for_a_daemon`] that names the id of its process.
    const PID_FILE: &str = "pid";

    /// The file of the home of [`stands_for_a_daemon`] that makes its start a long one, where the
    /// test laid it there.
    const LONG_FILE: &str = "long";

    /// How often [`stands_for_a_daemon`] says how far its long start is: many looks of the kit.
    const STEPS: u32 = 10;

    /// The daemon of the tests of this module: this test executable, run with this test alone,
    /// binds a port of the loopback and moves an `api.json` that names it into the home that
    /// [`HOME_VAR`] names, as the daemon does once it is bound, after it wrote the id of its process
    /// into [`PID_FILE`] of the home. Where [`LONG_FILE`] lies in the home, its word that it starts
    /// stands there before that file and until all its steps are said, as in a long start of the
    /// daemon. At the end of its standard input it removes the file and ends with 0. It does nothing
    /// where no home was given, as in a run of every test.
    #[test]
    #[ignore = "a daemon that a test of this module runs; it serves nothing"]
    fn stands_for_a_daemon() {
        let Some(home) = std::env::var_os(HOME_VAR) else {
            return;
        };
        let home = PathBuf::from(home);
        fs::write(home.join(PID_FILE), std::process::id().to_string())
            .unwrap_or_else(|error| panic!("the daemon of the test writes no {PID_FILE}: {error}"));
        let bound = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|error| panic!("the daemon of the test binds no port: {error}"));
        let port = bound
            .local_addr()
            .unwrap_or_else(|error| panic!("the bound port has no address: {error}"))
            .port();
        let text = serde_json::to_string(&ApiFile {
            api: MAJOR,
            port,
            token: Token::from_bytes(draw()),
            proof: ProofKey::from_bytes(draw()),
        })
        .unwrap_or_else(|error| panic!("an api.json writes: {error}"));
        let lay = |name: &str, text: &str| {
            let partial = home.join("partial");
            fs::write(&partial, text).unwrap_or_else(|error| panic!("no file writes: {error}"));
            fs::rename(&partial, home.join(name))
                .unwrap_or_else(|error| panic!("the file moves into place: {error}"));
        };
        let long = home.join(LONG_FILE).exists();
        if long {
            lay(STARTING_FILE, "0");
        }
        lay(API_FILE, &text);
        if long {
            for step in 1..=STEPS {
                process::pause(TICK);
                lay(STARTING_FILE, &step.to_string());
            }
            fs::remove_file(home.join(STARTING_FILE))
                .unwrap_or_else(|error| panic!("the word of the start goes: {error}"));
        }
        let mut input = Vec::new();
        let _ = std::io::stdin().read_to_end(&mut input);
        fs::remove_file(home.join(API_FILE))
            .unwrap_or_else(|error| panic!("the daemon of the test removes no api.json: {error}"));
        drop(bound);
    }

    #[test]
    fn a_daemon_serves_once_its_api_file_is_whole_and_stops_at_the_end_of_its_input() {
        let mut daemon = Daemon::start_with(
            WAIT,
            this_test(vec![
                stands_for_a_daemon_test(),
                "--exact".to_owned(),
                "--ignored".to_owned(),
            ]),
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not serve: {why}"));
        let text = fs::read_to_string(daemon.home().join(API_FILE))
            .expect("the daemon wrote api.json into its home");
        let file: ApiFile = serde_json::from_str(&text).expect("api.json reads");
        assert_eq!(
            daemon.address(),
            SocketAddr::from((Ipv4Addr::LOCALHOST, file.port)),
            "the daemon serves at the port of its api.json, on the loopback"
        );
        assert!(
            file.token.is(&daemon.token()),
            "Daemon::token gives the token of api.json, as a client of the daemon reads it"
        );
        let stopped = daemon
            .stop(WAIT)
            .unwrap_or_else(|why| panic!("the daemon of the test does not stop: {why}"));
        assert_eq!(
            (
                stopped.ended,
                stopped.api_file_left,
                stopped.left.as_slice()
            ),
            (Ended::Exit(0), false, &[][..]),
            "the daemon ends by itself at the end of its input, with its api.json gone and nothing left: {}",
            stopped.errors
        );
        let home = daemon.home().to_owned();
        drop(daemon);
        assert!(!home.exists(), "the home goes when the daemon is dropped");
    }

    #[test]
    fn a_daemon_that_still_says_that_it_starts_does_not_serve_yet() {
        let run = this_test(vec![
            stands_for_a_daemon_test(),
            "--exact".to_owned(),
            "--ignored".to_owned(),
        ]);
        let mut daemon = Daemon::start_with(WAIT, |home| {
            fs::write(home.join(LONG_FILE), "").expect("the home takes a file");
            run(home)
        })
        .unwrap_or_else(|why| panic!("the daemon of the test does not serve: {why}"));
        assert!(
            !daemon.home().join(STARTING_FILE).exists(),
            "the wait ends once the word that the daemon starts is gone, and not at its api.json"
        );
        let stopped = daemon
            .stop(WAIT)
            .unwrap_or_else(|why| panic!("the daemon of the test does not stop: {why}"));
        assert_eq!(stopped.ended, Ended::Exit(0), "{}", stopped.errors);
    }

    #[test]
    fn a_daemon_names_the_process_that_it_started() {
        let mut daemon = Daemon::start_with(
            WAIT,
            this_test(vec![
                stands_for_a_daemon_test(),
                "--exact".to_owned(),
                "--ignored".to_owned(),
            ]),
        )
        .unwrap_or_else(|why| panic!("the daemon of the test does not serve: {why}"));
        let written = fs::read_to_string(daemon.home().join(PID_FILE))
            .expect("the daemon of the test wrote the id of its process before its api.json");
        assert_eq!(
            daemon.pid().to_string(),
            written,
            "Daemon::pid names the process that the daemon is, as it names itself"
        );
        assert_ne!(
            daemon.pid(),
            std::process::id(),
            "the daemon is a process of its own"
        );
        let stopped = daemon
            .stop(WAIT)
            .unwrap_or_else(|why| panic!("the daemon of the test does not stop: {why}"));
        assert_eq!(stopped.ended, Ended::Exit(0), "{}", stopped.errors);
    }

    #[test]
    fn a_daemon_that_ends_before_it_serves_is_said_with_its_exit() {
        let failed = Daemon::start_with(
            WAIT,
            this_test(vec![
                "--exact".to_owned(),
                "no-test-of-this-name".to_owned(),
            ]),
        );
        match failed {
            Ok(_) => panic!("a program that ends at once serves as a daemon"),
            Err(why) => assert!(
                why.to_string()
                    .contains("the daemon ended with the exit code 0 before it served"),
                "{why}"
            ),
        }
    }

    #[test]
    fn the_home_of_the_mock_goes_with_it() {
        let mock = on_the_seed_log(false);
        let home = mock.home().to_owned();
        assert!(home.join(API_FILE).is_file(), "api.json lies in the home");
        drop(mock);
        assert!(!home.exists(), "the home goes when the mock is dropped");
    }
}
