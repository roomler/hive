//! The command line of the program `hive-fake-harness`, and the way a test finds the program.
//!
//! ```text
//! hive-fake-harness [the flags of its dialect]        one session of the harness
//! hive-fake-harness shim hook --to <address>          a command hook that asks a server
//! hive-fake-harness shim status-line --to <address>   a status-line command that asks a server
//! hive-fake-harness shim env --to <address> [<word>...]  a command that reports its environment
//! ```
//!
//! The shim `env` sends its input to the server under `/env`, with the names of all its variables,
//! the values of those that the harness sets and of the two homes ([`REPORTED`]), and the words
//! that it got after its address, so that a test holds what a process of a harness gets and how a
//! shell split its line. It reports no other value, since a session of a harness that runs the
//! tests may hold a token in its own, and prints the names alone, in one line:
//! `names: <name> <name> ...`.
//!
//! A session takes everything else from its environment, as a harness takes its settings, so that
//! its command line is the command line of its harness and nothing more:
//!
//! | Variable | Holds |
//! |---|---|
//! | `HIVE_FAKE_HOME` | the folder of the installed fake harness (`install.rs`) |
//! | `HIVE_FAKE_DIALECT` | the name of the dialect: `native`, where it is not set, or `claude-code` |
//! | `HIVE_FAKE_CONDUCTOR` | the address of the conductor, where a runner conducts the session |
//! | `HIVE_FAKE_HOOK_HTTP` | the address of the HTTP hook |
//! | `HIVE_FAKE_TELEMETRY` | the address of telemetry, and for a case the endpoint of its logs on loopback, as `http://127.0.0.1:4318/v1/logs` (`claude/telemetry.rs`) |
//! | `HIVE_FAKE_HOOK_COMMAND`, `HIVE_FAKE_STATUS_LINE` | the command of each of the two, as a JSON array of the program and its arguments, so that a path with a space stays one argument |
//! | `HIVE_FAKE_TRANSCRIPT` | the transcript file, and for a case the folder of its transcripts (`claude/transcript.rs`) |
//! | `HIVE_FAKE_HOOK_WAIT_MS` | how long a hook is waited for, in milliseconds, 60000 where it is not set |
//! | `HIVE_FAKE_END_WAIT_MS` | how long the end of a session that its conductor ended waits for its standard output and to say why it ends, in milliseconds, 1000 where it is not set |
//! | `HIVE_FAKE_CASE` | a case of Claude Code that the session plays in the place of a script, by its name (`claude/case.rs`) |
//! | `HIVE_FAKE_ORDER` | the order in which the points of a case that the harness fires side by side arrive: `harness`, where it is not set, or `reversed` |
//! | `ANTHROPIC_API_KEY`, `CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS` | Claude Code's own: where the stream says that its key comes from, and whether it says what the session does (`claude/stream.rs`) |
//!
//! **A program that something else starts by itself**, as a daemon that finds it on its path, gets the
//! variables that this one gives, and Hive gives a session that it launches none of its own. So a test puts
//! the program into a folder of its own under the name of the harness, and beside it the file
//! `<the name of the program>.vars.json`, an object of variables of the table above and their texts
//! ([`put_beside`]). The program reads there each variable that its environment does not have
//! ([`Vars`]). Which script it plays is a file as well (`install.rs`, `scripts/any.json`).
//!
//! A session has each surface whose variable is set, and the stream on its standard output
//! always. It shows the line that its status-line command printed on its standard error, as
//! `status-line: <line>`.
//!
//! The dialect of a real harness finds these where that harness finds them, in its settings file,
//! and the variables are then not set. A case of Claude Code does: it reads its hooks and its
//! status line from `settings.json` of the folder that `CLAUDE_CONFIG_DIR` names, the variable of
//! Claude Code's own, and refuses the variables of the surfaces of a script beside it but those of
//! its transcripts and its telemetry, which say where it writes them (`claude/play.rs`).
//!
//! # The exit codes of a session
//!
//! - The exit code of the script's [`Step::End`](super::script::Step::End), or 0 where the script
//!   runs out. A session that came to the end of its script ends with that code, whatever ends
//!   its process then. Where what its last step says cannot be written, it ends with 1, as
//!   below, whatever ends its process then.
//! - 0 where a stop ends the session, where its standard input ends while its script waits for a
//!   line, and where the conductor says that the play is over before the end of the script.
//! - 1 where the session cannot write what it has to: its start in the journal, its line under
//!   `running/` as it starts, a line of the stream or of the transcript, its count under `said/`,
//!   or a line of its standard input in the journal or in its line under `running/`, where it
//!   next looks for a line. `--version` ends with 1 as well where its question cannot be written
//!   in the journal or its answer cannot be printed.
//! - 2 for a command line or an environment that it does not take.
//! - 3 where the installed harness has no script for the session.
//! - 4 where the conductor is gone: it is not there as the session starts, the connection to it
//!   ended, or it said a line longer than any grant.
//!
//! A session that plays a case ends with the codes of `claude/play.rs`, and with 2 where its
//! environment or its settings file does not read.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use super::carry::Ends;
use super::claude::{settings, stream};
use super::engine::{Surface, Surfaces};
use super::orphan;
use crate::runner::process::{Ended, Group};

/// The name of the program.
pub const PROGRAM: &str = "hive-fake-harness";

/// The variable that names the program, for a runner that built it elsewhere.
pub const PROGRAM_VAR: &str = "HIVE_FAKE_HARNESS";

/// The variable of the folder of the installed harness.
pub const HOME: &str = "HIVE_FAKE_HOME";
/// The variable of the name of the dialect.
pub const DIALECT: &str = "HIVE_FAKE_DIALECT";
/// The variable of the address of the conductor.
pub const CONDUCTOR: &str = "HIVE_FAKE_CONDUCTOR";
/// The variable of the address of the HTTP hook.
pub const HOOK_HTTP: &str = "HIVE_FAKE_HOOK_HTTP";
/// The variable of the address of telemetry.
pub const TELEMETRY: &str = "HIVE_FAKE_TELEMETRY";
/// The variable of the command of the command hook.
pub const HOOK_COMMAND: &str = "HIVE_FAKE_HOOK_COMMAND";
/// The variable of the command of the status line.
pub const STATUS_LINE: &str = "HIVE_FAKE_STATUS_LINE";
/// The variable of the transcript file.
pub const TRANSCRIPT: &str = "HIVE_FAKE_TRANSCRIPT";
/// The variable of the wait for a hook, in milliseconds.
pub const HOOK_WAIT_MS: &str = "HIVE_FAKE_HOOK_WAIT_MS";
/// The variable of the wait of the end of a session for its standard output, in milliseconds.
pub const END_WAIT_MS: &str = "HIVE_FAKE_END_WAIT_MS";
/// The variable of the case of Claude Code that a session plays.
pub const CASE: &str = "HIVE_FAKE_CASE";
/// The variable of the order of arrival of the points of a case that the harness fires side by
/// side.
pub const ORDER: &str = "HIVE_FAKE_ORDER";

/// The variables that say what a session does and writes, for a runner that starts one with none of them that it
/// inherited: those of the kit, and those of Claude Code's own that change what its stream says.
///
/// A session reads these beside them, and a runner that wants none inherited takes them away by name:
/// `CLAUDE_CONFIG_DIR`, the folder of the configuration, which a case needs its runner to name, and where a command of
/// a hook may need a shell, `PATH` and `CLAUDE_CODE_GIT_BASH_PATH`, by which the shells of the node are found. A case
/// passes the variables of the system on to its hooks as well (`claude/hooks.rs`, `SYSTEM`).
pub const VARIABLES: &[&str] = &[
    HOME,
    DIALECT,
    CONDUCTOR,
    HOOK_HTTP,
    TELEMETRY,
    HOOK_COMMAND,
    STATUS_LINE,
    TRANSCRIPT,
    HOOK_WAIT_MS,
    END_WAIT_MS,
    CASE,
    ORDER,
    stream::KEY,
    stream::STATES,
];

/// What follows the name of the program in the name of the file of its variables.
const BESIDE: &str = ".vars.json";

/// The file of the variables beside `program`.
fn beside(program: &Path) -> PathBuf {
    let mut name = program.file_name().unwrap_or_default().to_owned();
    name.push(BESIDE);
    program.with_file_name(name)
}

/// Gives `program`, which stands in a folder of its own, variables that it reads where its environment has
/// none of the name: each is one of [`VARIABLES`], with its text.
pub fn put_beside(program: &Path, vars: &[(&str, &str)]) -> io::Result<()> {
    let vars: BTreeMap<&str, &str> = vars.iter().copied().collect();
    fs::write(beside(program), serde_json::to_vec(&vars)?)
}

/// The variables of a session: each as the environment of the process has it, and one that it does not have
/// as the file beside the program says (the module words). A variable that says what a session does or writes is read here
/// and nowhere else. One that [`VARIABLES`] does not name stops the program at once, but for the folder of the
/// configuration, so that no runner leaves out one that it does not know of.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Vars(BTreeMap<String, String>);

impl Vars {
    /// The variables of the process that runs this.
    pub fn of_this_program() -> Result<Self, String> {
        match std::env::current_exe() {
            Ok(program) => Self::of(&program),
            Err(error) => Err(format!("the program does not find itself: {error}")),
        }
    }

    /// The variables of `program`. Without a file beside it they are those of the environment.
    fn of(program: &Path) -> Result<Self, String> {
        let file = beside(program);
        let text = match fs::read(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(format!("{} does not read: {error}", file.display())),
        };
        let vars: BTreeMap<String, String> = serde_json::from_slice(&text)
            .map_err(|error| format!("{} holds no variables: {error}", file.display()))?;
        match vars.keys().find(|name| !VARIABLES.contains(&name.as_str())) {
            Some(name) => Err(format!(
                "{} names `{name}`, which is no variable of the fake harness",
                file.display()
            )),
            None => Ok(Self(vars)),
        }
    }

    /// The text of the variable `name`.
    pub fn get(&self, name: &str) -> Option<String> {
        match std::env::var_os(listed(name)) {
            Some(value) => value.into_string().ok(),
            None => self.0.get(name).cloned(),
        }
    }

    /// The value of the variable `name`, which may be a path.
    pub fn os(&self, name: &str) -> Option<OsString> {
        std::env::var_os(listed(name)).or_else(|| self.0.get(name).map(OsString::from))
    }
}

/// This name of a variable, which a runner knows of.
fn listed(name: &str) -> &str {
    assert!(
        VARIABLES.contains(&name) || name == settings::CONFIG_DIR,
        "a session reads the variable {name}, which no runner takes away from it: name it in VARIABLES in crates/hive-testkit/src/fake/args.rs"
    );
    name
}

/// The wait for a hook where its variable is not set, in milliseconds.
pub const HOOK_WAIT_DEFAULT_MS: u64 = 60_000;

/// What the program was started as.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Role {
    /// One session of the harness, with the flags of its dialect as they came.
    Session(Vec<String>),
    /// A command hook that asks the server at this address and prints its answer.
    ShimHook(String),
    /// A status-line command that asks the server at this address and prints its line.
    ShimStatusLine(String),
    /// A command that reports its input, its environment and the words after the address to the
    /// server at this address.
    ShimEnv(String, Vec<String>),
    /// The process between a session and its orphan, with the file of the orphan, and whether the
    /// orphan leaves the session of its harness (`crate::fake::orphan`).
    OrphanStart(PathBuf, bool),
    /// The orphan of a session, with its file.
    OrphanStay(PathBuf),
}

/// The variables whose values the shim `env` reports: those that a harness sets for a process that
/// it runs, and the home folder and the home of Hive, which a test gives a hook through the
/// settings file of the harness in the place of the person's.
pub const REPORTED: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_PID",
    "CLAUDE_PROJECT_DIR",
    "COLUMNS",
    "LINES",
    "HOME",
    "HIVE_HOME",
];

/// Reads the command line, without the name of the program.
pub fn role(args: &[String]) -> Result<Role, String> {
    match args {
        [shim, env, to, address, words @ ..] if shim == "shim" && env == "env" && to == "--to" => {
            Ok(Role::ShimEnv(address.clone(), words.to_vec()))
        }
        [shim, what, to, address] if shim == "shim" && to == "--to" => match what.as_str() {
            "hook" => Ok(Role::ShimHook(address.clone())),
            "status-line" => Ok(Role::ShimStatusLine(address.clone())),
            other => Err(format!(
                "`shim {other}` is no shim: `hook`, `status-line` and `env` are"
            )),
        },
        [word, start, file] if word == orphan::WORD && start == "start" => {
            Ok(Role::OrphanStart(PathBuf::from(file), false))
        }
        [word, start, file, flag]
            if word == orphan::WORD && start == "start" && flag == orphan::NEW_SESSION =>
        {
            Ok(Role::OrphanStart(PathBuf::from(file), true))
        }
        [word, stay, file] if word == orphan::WORD && stay == "stay" => {
            Ok(Role::OrphanStay(PathBuf::from(file)))
        }
        other => Ok(Role::Session(other.to_vec())),
    }
}

/// A command as its variable holds it: a JSON array of the program and its arguments.
pub fn command_text(argv: &[String]) -> String {
    serde_json::to_string(argv)
        .unwrap_or_else(|error| panic!("a command is a list of strings: {error}"))
}

/// The ends and the surfaces of a session, from the variables that `var` gives.
pub fn ends(var: &dyn Fn(&str) -> Option<String>) -> Result<(Ends, Surfaces), String> {
    let address = |name: &str| -> Result<Option<SocketAddr>, String> {
        var(name)
            .map(|text| {
                text.parse()
                    .map_err(|_| format!("{name} holds no address of a socket: `{text}`"))
            })
            .transpose()
    };
    let command = |name: &str| -> Result<Option<Vec<String>>, String> {
        var(name)
            .map(|text| {
                serde_json::from_str::<Vec<String>>(&text)
                    .ok()
                    .filter(|argv| !argv.is_empty())
                    .ok_or_else(|| {
                        format!(
                            "{name} holds no command, a JSON array of the program and its arguments: `{text}`"
                        )
                    })
            })
            .transpose()
    };
    let hook_wait_ms = var(HOOK_WAIT_MS)
        .map(|text| {
            text.parse()
                .map_err(|_| format!("{HOOK_WAIT_MS} holds no count of milliseconds: `{text}`"))
        })
        .transpose()?
        .unwrap_or(HOOK_WAIT_DEFAULT_MS);
    let ends = Ends {
        hook_http: address(HOOK_HTTP)?,
        hook_command: command(HOOK_COMMAND)?,
        status_line: command(STATUS_LINE)?,
        transcript: var(TRANSCRIPT).map(PathBuf::from),
        telemetry: address(TELEMETRY)?,
        hook_wait_ms,
    };
    let surfaces = Surface::ALL
        .iter()
        .copied()
        .filter(|surface| match surface {
            Surface::HookHttp => ends.hook_http.is_some(),
            Surface::HookCommand => ends.hook_command.is_some(),
            Surface::StatusLine => ends.status_line.is_some(),
            Surface::Stream => true,
            Surface::Transcript => ends.transcript.is_some(),
            Surface::Telemetry => ends.telemetry.is_some(),
        })
        .collect();
    Ok((ends, Surfaces(surfaces)))
}

/// The wait of the end of a session for its standard output, where the variable [`END_WAIT_MS`]
/// that `var` gives sets one: the program waits a second where it does not. A test sets it far
/// past what a thread, of the test or of the end, takes on a loaded machine.
pub fn end_wait(var: &dyn Fn(&str) -> Option<String>) -> Result<Option<Duration>, String> {
    var(END_WAIT_MS)
        .map(|text| {
            text.parse()
                .map(Duration::from_millis)
                .map_err(|_| format!("{END_WAIT_MS} holds no count of milliseconds: `{text}`"))
        })
        .transpose()
}

/// Why a test did not find the program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotBuilt(pub String);

/// The most that a test that nextest runs waits for the build of the program ([`program`]), and
/// so the most that it waits for the program. Built into a target folder of its own, the program
/// is built with every crate that it needs, which takes minutes on a loaded machine, and seconds
/// once that folder holds a build. A build that has not ended within this bound is ended with
/// what it started, and the test fails with the command that builds the program, well before
/// nextest stops it after three minutes (`.config/nextest.toml`), which says nothing of what it
/// waited for. Cargo keeps what it finished, so the next build goes on from there.
pub const BUILD_WAIT: Duration = Duration::from_secs(100);

/// The most that a test that nextest does not run waits for the build of the program, as under
/// a plain `cargo test`: no runner stops such a test, so the build takes as long as it takes on
/// a loaded machine, and only a build that does not end reaches this bound.
pub const BUILD_WAIT_OUTSIDE_NEXTEST: Duration = Duration::from_secs(30 * 60);

/// The variable that nextest sets in every test that it runs, to the id of its run.
const NEXTEST_RUN: &str = "NEXTEST_RUN_ID";

/// The bound of the build of the program in this run of the tests: [`BUILD_WAIT`] where nextest
/// runs them, which stops a test after three minutes, and [`BUILD_WAIT_OUTSIDE_NEXTEST`] where
/// it does not.
pub fn build_wait() -> Duration {
    build_wait_of(&|name| std::env::var_os(name))
}

/// The bound of the build, given the variables: nextest names its run in [`NEXTEST_RUN`].
fn build_wait_of(var: &dyn Fn(&str) -> Option<OsString>) -> Duration {
    if var(NEXTEST_RUN).is_some() {
        BUILD_WAIT
    } else {
        BUILD_WAIT_OUTSIDE_NEXTEST
    }
}

/// The file in the target folder of the build of the program that holds what cargo wrote on its
/// standard error.
const BUILD_ERR: &str = "build.err";

/// The most lines of the standard error of a build that its failure shows, from its end.
const BUILD_ERR_LINES: usize = 20;

/// The program, for a test of any crate. It looks, in this order, at the variable
/// [`PROGRAM_VAR`], at the variable that cargo or nextest sets for the integration tests of this
/// crate, and beside the running test, in each of the six folders above it, which holds the
/// program where cargo puts a test three or five folders below it. Where none holds it, it builds
/// the program once with the cargo that runs the test, offline, into a target folder of its own
/// under the target folder of the test, within the bound of [`build_wait`], and says so on
/// standard error first. A test that does not get the program fails with the command that builds
/// it, and never passes without it.
///
/// A run that builds the tests of another crate and not those of this one, as `cargo test -p hive`,
/// has no program beside its tests, and a build in a test is a build of every crate that the
/// program needs: the features of a build of this crate alone are not those of the run, so no
/// crate that the run built serves it. Such a run builds the tests of this crate beside, or
/// builds the program first with the command that the failure names, or names it in
/// [`PROGRAM_VAR`]. CI chooses this crate with `hive` for that (`tools/ci/crates.mjs`).
///
/// Cargo builds the program with the tests of this crate because the crate has an integration
/// test, and not where it builds the tests of the library alone: so a program beside a test may be
/// from before the change under test. One is taken only where no file of the crates of the Cargo
/// workspace, and neither its manifest nor its lock file, changed after the program was built. The
/// build of its own is always as new as the sources, since cargo checks it.
pub fn program() -> Result<PathBuf, NotBuilt> {
    static FOUND: OnceLock<Result<PathBuf, NotBuilt>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            let exe = std::env::current_exe().ok();
            let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from(env!("CARGO")));
            let workspace = Path::new(env!("CARGO_MANIFEST_DIR"))
                .ancestors()
                .nth(2)
                .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")));
            find(
                &|name| std::env::var_os(name),
                exe.as_deref(),
                workspace,
                &|target| build(&cargo, target),
            )
        })
        .clone()
}

/// The name of the program's file on this system.
fn file() -> String {
    format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX)
}

/// The lookup of [`program`], given the variables, the test's executable, the folder of the Cargo
/// workspace and the build.
fn find(
    var: &dyn Fn(&str) -> Option<OsString>,
    exe: Option<&Path>,
    workspace: &Path,
    build: &dyn Fn(&Path) -> Result<PathBuf, String>,
) -> Result<PathBuf, NotBuilt> {
    if let Some(named) = var(PROGRAM_VAR) {
        let named = PathBuf::from(named);
        return if named.is_file() {
            Ok(named)
        } else {
            Err(NotBuilt(format!(
                "{PROGRAM_VAR} names {}, which is no file",
                named.display()
            )))
        };
    }
    let underscored = PROGRAM.replace('-', "_");
    for name in [
        format!("CARGO_BIN_EXE_{PROGRAM}"),
        format!("NEXTEST_BIN_EXE_{PROGRAM}"),
        format!("NEXTEST_BIN_EXE_{underscored}"),
    ] {
        if let Some(path) = var(&name).map(PathBuf::from)
            && path.is_file()
        {
            return Ok(path);
        }
    }
    if let Some(beside) = exe
        .into_iter()
        .flat_map(|exe| {
            exe.ancestors()
                .skip(1)
                .take(6)
                .map(|folder| folder.join(file()))
        })
        .find(|beside| as_new_as_the_sources(beside, workspace))
    {
        return Ok(beside);
    }
    let target = exe
        .and_then(|exe| {
            exe.ancestors()
                .skip(1)
                .find(|folder| folder.join("CACHEDIR.TAG").is_file())
                .map(Path::to_path_buf)
        })
        .or_else(|| var("CARGO_TARGET_DIR").map(PathBuf::from))
        .unwrap_or_else(|| workspace.join("target"));
    build(&target).map_err(NotBuilt)
}

/// Whether a program that cargo built is as new as every file under `crates/` of the Cargo
/// workspace and as its manifest and its lock file: where one of them changed after it, the
/// program may be from before the change. A file whose time cannot be read is taken for an old
/// one.
fn as_new_as_the_sources(program: &Path, workspace: &Path) -> bool {
    let made = |path: &Path| path.metadata().and_then(|meta| meta.modified()).ok();
    let Some(built) = made(program).filter(|_| program.is_file()) else {
        return false;
    };
    let mut files = vec![workspace.join("Cargo.toml"), workspace.join("Cargo.lock")];
    let mut folders = vec![workspace.join("crates")];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                Ok(kind) if kind.is_file() => files.push(entry.path()),
                _ => {}
            }
        }
    }
    files
        .iter()
        .all(|file| made(file).is_none_or(|changed| changed <= built))
}

/// Builds the program with this cargo into a target folder of its own under `target`, within
/// the bound of this run ([`build_wait`]), and gives its path, or the command and why it did not
/// build.
fn build(cargo: &OsStr, target: &Path) -> Result<PathBuf, String> {
    let own = target.join(PROGRAM);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let shown = format!(
        "CARGO_TARGET_DIR={} {} build --offline --locked -p hive-testkit --bin {PROGRAM} --manifest-path {}",
        own.display(),
        Path::new(cargo).display(),
        manifest.display()
    );
    let mut command = Command::new(cargo);
    command
        .args(["build", "--offline", "--locked", "-p", "hive-testkit"])
        .args(["--bin", PROGRAM, "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", &own);
    // A test that waits for a build says so, as a runner that stops it shows what it wrote.
    let wait = build_wait();
    let _ = writeln!(
        io::stderr(),
        "hive-testkit: the program {PROGRAM} is not beside the test, nor named by {PROGRAM_VAR}: it is built, within {wait:?}: {shown}"
    );
    build_with(command, &own, wait).map_err(|why| format!("{shown}: {why}"))
}

/// Runs `command`, a build of the program into the target folder `own`, within `wait`, and gives
/// the program that it built, or why it did not. Its standard error goes to a file of that folder,
/// and not to a pipe: a pipe is read to its end once every process that holds it has ended, and a
/// process that cargo starts may outlive it. A build that has not ended within `wait` is ended
/// with what it started, as the process layer ends a program ([`Group::end`]).
fn build_with(command: Command, own: &Path, wait: Duration) -> Result<PathBuf, String> {
    fs::create_dir_all(own)
        .map_err(|error| format!("its target folder {} was not made: {error}", own.display()))?;
    let said = own.join(BUILD_ERR);
    let errors =
        File::create(&said).map_err(|error| format!("{} was not made: {error}", said.display()))?;
    let mut group = Group::new();
    let at = group
        .start_with("cargo", command, Stdio::null(), errors.into())
        .map_err(|error| format!("it did not start: {error}"))?;
    let ended = group.end(at, wait);
    let tail = || {
        let text = fs::read_to_string(&said).unwrap_or_default();
        let lines: Vec<&str> = text.lines().rev().take(BUILD_ERR_LINES).collect();
        lines.into_iter().rev().collect::<Vec<_>>().join("\n")
    };
    match ended {
        Ok(Ended::Exit(0)) => {}
        Ok(Ended::Exit(code)) => {
            return Err(format!("it failed with the exit code {code}:\n{}", tail()));
        }
        Ok(Ended::Killed) => {
            return Err(format!(
                "it did not end within {wait:?}, and was ended with what it started. Cargo keeps what it finished, and a run of this command before the tests spares them the wait. What it wrote last:\n{}",
                tail()
            ));
        }
        Err(error) => return Err(format!("it did not end: {error}")),
    }
    let built = own.join("debug").join(file());
    if built.is_file() {
        Ok(built)
    } else {
        Err(format!("it built no {}", built.display()))
    }
}

/// What the tests of the program share: a folder of their own, the program as a process that no
/// test leaves behind, a conductor of one session, and waits that are each bounded and each name
/// what did not come.
#[cfg(test)]
pub(crate) mod live {
    use std::ffi::OsString;
    use std::fs;
    use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::path::{Path, PathBuf};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::{self, Receiver};
    use std::thread;
    use std::time::Duration;

    use super::{NotBuilt, VARIABLES, program};
    use crate::runner::conductor::{Ask, Grant};
    use crate::runner::process::{TICK, until};

    /// How long a test waits for anything that a process of the program does: a line, its end, a
    /// connection. It bounds a wait and sets no pace: a test that gets what it waits for goes on
    /// at once, and only a test that fails waits it out.
    pub(crate) const WAIT: Duration = Duration::from_secs(60);

    /// The program, or the test fails with the command that builds it.
    pub(crate) fn the_program() -> PathBuf {
        program().unwrap_or_else(|NotBuilt(why)| {
            panic!("the program of the fake harness is not there: {why}")
        })
    }

    /// A folder of one test under the temporary folder of the system, made empty, and removed as
    /// it is dropped.
    pub(crate) struct Scratch(PathBuf);

    impl Scratch {
        pub(crate) fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "hive-fake-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap_or_else(|error| {
                panic!(
                    "the folder of the test {} could not be made: {error}",
                    path.display()
                )
            });
            Self(path)
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// One line that a process wrote, with its line feed, or `None` for the end of what it writes
    /// there.
    type Written = Option<String>;

    /// Reads what a process writes on one of its outputs, line by line, on a thread of its own.
    fn read_lines(output: Option<impl Read + Send + 'static>) -> Receiver<Written> {
        let (sender, lines) = mpsc::channel();
        if let Some(output) = output {
            thread::spawn(move || {
                let mut output = BufReader::new(output);
                loop {
                    let mut line = Vec::new();
                    let written = match output.read_until(b'\n', &mut line) {
                        Ok(0) | Err(_) => None,
                        Ok(_) => Some(String::from_utf8_lossy(&line).into_owned()),
                    };
                    let ended = written.is_none();
                    if sender.send(written).is_err() || ended {
                        return;
                    }
                }
            });
        }
        lines
    }

    /// A process of the program, killed and waited for as it is dropped, so that no test leaves
    /// one behind, whatever it asserts.
    pub(crate) struct Process {
        child: Child,
        stdin: Option<ChildStdin>,
        out: Receiver<Written>,
        err: Receiver<Written>,
        shown: String,
    }

    impl Process {
        /// Starts the program with these arguments and these variables, and with none of the
        /// variables of the fake harness that the test inherited.
        pub(crate) fn start(args: &[&str], vars: &[(&str, OsString)]) -> Self {
            Self::started(args, vars, Stdio::piped())
        }

        /// Starts the program as [`Process::start`] does, in the folder `folder`.
        pub(crate) fn start_in(args: &[&str], vars: &[(&str, OsString)], folder: &Path) -> Self {
            let (mut process, output) = Self::spawned_in(args, vars, Stdio::piped(), Some(folder));
            process.out = read_lines(output);
            process
        }

        /// Starts the program as [`Process::start`] does, with a standard error whose reader is
        /// gone before the program starts, as the reader of a session's standard error is once
        /// the test that read it died: each write of the program there fails.
        pub(crate) fn start_with_errors_gone(args: &[&str], vars: &[(&str, OsString)]) -> Self {
            let (reader, writer) = std::io::pipe().unwrap_or_else(|error| {
                panic!("the pipe of the standard error of the program was not made: {error}")
            });
            drop(reader);
            Self::started(args, vars, Stdio::from(writer))
        }

        /// Starts the program as [`Process::start`] does, and gives its standard output to the
        /// test, which reads it as it means to, as a reader that stops reading it does. Its lines
        /// then come to no call of the process: its end is seen by [`Process::ended_within`].
        pub(crate) fn start_with_output_taken(
            args: &[&str],
            vars: &[(&str, OsString)],
        ) -> (Self, ChildStdout) {
            let (process, output) = Self::spawned(args, vars, Stdio::piped());
            let shown = &process.shown;
            let output =
                output.unwrap_or_else(|| panic!("`{shown}` was started with no standard output"));
            (process, output)
        }

        /// Starts the program as [`Process::start`] says, with its standard error to `errors`.
        fn started(args: &[&str], vars: &[(&str, OsString)], errors: Stdio) -> Self {
            let (mut process, output) = Self::spawned(args, vars, errors);
            process.out = read_lines(output);
            process
        }

        /// Starts the program as [`Process::start`] says, with its standard error to `errors`,
        /// and gives its standard output unread.
        fn spawned(
            args: &[&str],
            vars: &[(&str, OsString)],
            errors: Stdio,
        ) -> (Self, Option<ChildStdout>) {
            Self::spawned_in(args, vars, errors, None)
        }

        /// Starts the program as [`Process::spawned`] does, in `folder` where one is named.
        fn spawned_in(
            args: &[&str],
            vars: &[(&str, OsString)],
            errors: Stdio,
            folder: Option<&Path>,
        ) -> (Self, Option<ChildStdout>) {
            let mut command = Command::new(the_program());
            if let Some(folder) = folder {
                command.current_dir(folder);
            }
            command
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(errors);
            for name in VARIABLES {
                command.env_remove(name);
            }
            for (name, value) in vars {
                command.env(name, value);
            }
            let shown = format!("hive-fake-harness {}", args.join(" "));
            let mut child = command
                .spawn()
                .unwrap_or_else(|error| panic!("`{shown}` did not start: {error}"));
            let stdin = child.stdin.take();
            let output = child.stdout.take();
            let err = read_lines(child.stderr.take());
            let process = Self {
                child,
                stdin,
                out: read_lines(None::<ChildStdout>),
                err,
                shown,
            };
            (process, output)
        }

        /// The id of its process.
        pub(crate) fn id(&self) -> u32 {
            self.child.id()
        }

        /// Writes one line on its standard input.
        pub(crate) fn send(&mut self, line: &str) {
            let shown = &self.shown;
            let Some(stdin) = &mut self.stdin else {
                panic!("the standard input of `{shown}` is closed");
            };
            stdin
                .write_all(format!("{line}\n").as_bytes())
                .and_then(|()| stdin.flush())
                .unwrap_or_else(|error| panic!("`{shown}` was not sent `{line}`: {error}"));
        }

        /// Ends its standard input.
        pub(crate) fn close(&mut self) {
            self.stdin = None;
        }

        /// What it wrote on its standard error so far, for the message of a failure.
        fn errors(&self) -> String {
            self.err.try_iter().flatten().collect()
        }

        /// The next line on one of its outputs.
        fn awaited_line(&self, lines: &Receiver<Written>, which: &str) -> String {
            match lines.recv_timeout(WAIT) {
                Ok(Some(line)) => line,
                Ok(None) => panic!(
                    "`{}` ended its {which} where a line was awaited. It wrote on its standard error: {}",
                    self.shown,
                    self.errors()
                ),
                Err(_) => panic!(
                    "no line came on the {which} of `{}` within {WAIT:?}. It wrote on its standard error: {}",
                    self.shown,
                    self.errors()
                ),
            }
        }

        /// The next line on its standard output, with its line feed.
        pub(crate) fn line(&self) -> String {
            self.awaited_line(&self.out, "standard output")
        }

        /// The next line on its standard error, with its line feed.
        pub(crate) fn error_line(&self) -> String {
            self.awaited_line(&self.err, "standard error")
        }

        /// The next line on its standard error, with its line feed, or `None` where it ended its
        /// standard error first, for a test that names what it found missing itself. The test
        /// fails where neither came within [`WAIT`].
        pub(crate) fn error_line_or_end(&self) -> Option<String> {
            self.err.recv_timeout(WAIT).unwrap_or_else(|_| {
                panic!(
                    "no line came on the standard error of `{}` within {WAIT:?}, and it did not end it",
                    self.shown
                )
            })
        }

        /// Every line that it writes on its standard output up to the end of it, and its exit
        /// code.
        pub(crate) fn rest(&mut self) -> (Vec<String>, i32) {
            self.rest_within(WAIT)
        }

        /// Every line that it writes on its standard output up to the end of it, each within
        /// `wait`, and its exit code.
        pub(crate) fn rest_within(&mut self, wait: Duration) -> (Vec<String>, i32) {
            let mut lines = Vec::new();
            loop {
                match self.out.recv_timeout(wait) {
                    Ok(Some(line)) => lines.push(line),
                    Ok(None) => break,
                    Err(_) => panic!(
                        "`{}` did not end its standard output within {wait:?} after the lines {lines:?}. It wrote on its standard error: {}",
                        self.shown,
                        self.errors()
                    ),
                }
            }
            let status = self.child.wait().unwrap_or_else(|error| {
                panic!("the end of `{}` was not seen: {error}", self.shown)
            });
            let code = status
                .code()
                .unwrap_or_else(|| panic!("`{}` was ended by a signal: {status}", self.shown));
            (lines, code)
        }

        /// Whether it still runs.
        pub(crate) fn runs(&mut self) -> bool {
            matches!(self.child.try_wait(), Ok(None))
        }

        /// Its exit code once it ended, looked at by the kit's bounded wait, or the test fails
        /// where it did not end within `wait`. It reads none of its outputs.
        pub(crate) fn ended_within(&mut self, wait: Duration) -> i32 {
            let child = &mut self.child;
            let status = match until(wait, TICK, || child.try_wait().transpose()) {
                Some(Ok(status)) => status,
                Some(Err(error)) => panic!("the end of `{}` was not seen: {error}", self.shown),
                None => panic!(
                    "`{}` did not end within {wait:?}. It wrote on its standard error: {}",
                    self.shown,
                    self.errors()
                ),
            };
            status
                .code()
                .unwrap_or_else(|| panic!("`{}` was ended by a signal: {status}", self.shown))
        }
    }

    impl Drop for Process {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }

    /// A server of the loopback in a test: it takes the connections of processes that the test
    /// starts. Its listener is shared with the thread that waits for a connection, and a
    /// connection that it takes is read and written as one socket: neither is cloned, since on
    /// Windows a clone of a socket is inherited by every process that any test starts while it is
    /// open, and such a process would hold it open.
    pub(crate) struct Serving {
        listener: Arc<TcpListener>,
    }

    impl Serving {
        pub(crate) fn new() -> Self {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap_or_else(|error| {
                panic!("the server of the test found no port of the loopback: {error}")
            });
            Self {
                listener: Arc::new(listener),
            }
        }

        /// The address that a process finds it at.
        pub(crate) fn address(&self) -> OsString {
            self.listener
                .local_addr()
                .unwrap_or_else(|error| panic!("the server of the test has no address: {error}"))
                .to_string()
                .into()
        }

        /// The next connection, once a process made it, or the test fails naming the connection
        /// that did not come.
        pub(crate) fn accept(&self, what: &str) -> TcpStream {
            let listener = Arc::clone(&self.listener);
            let (sender, accepted) = mpsc::channel();
            thread::spawn(move || {
                let _ = sender.send(listener.accept().map(|(stream, _)| stream));
            });
            match accepted.recv_timeout(WAIT) {
                Ok(Ok(stream)) => stream,
                Ok(Err(error)) => panic!("the server of the test did not take {what}: {error}"),
                Err(_) => {
                    // The thread that waits takes this one, and ends.
                    if let Ok(at) = self.listener.local_addr() {
                        let _ = TcpStream::connect_timeout(&at, WAIT);
                    }
                    panic!("{what} did not come within {WAIT:?}")
                }
            }
        }
    }

    /// The conductor of one session in a test: it hears what the session says, and grants each
    /// place as the test says.
    pub(crate) struct Conducting {
        serving: Serving,
    }

    impl Conducting {
        pub(crate) fn new() -> Self {
            Self {
                serving: Serving::new(),
            }
        }

        /// The address that the session finds it at.
        pub(crate) fn address(&self) -> OsString {
            self.serving.address()
        }

        /// The connection of the session, once it connected.
        pub(crate) fn accept(&self) -> Led {
            Led::new(
                self.serving
                    .accept("the connection of the session to its conductor"),
            )
        }
    }

    /// The connection of one conducted session: one socket, read through a buffer and written
    /// directly.
    pub(crate) struct Led {
        lines: BufReader<TcpStream>,
    }

    impl Led {
        fn new(stream: TcpStream) -> Self {
            stream
                .set_read_timeout(Some(WAIT))
                .unwrap_or_else(|error| panic!("the connection of the session: {error}"));
            Self {
                lines: BufReader::new(stream),
            }
        }

        /// What the session says next.
        pub(crate) fn heard(&mut self) -> Ask {
            let mut line = String::new();
            match self.lines.read_line(&mut line) {
                Ok(0) => panic!("the session ended its connection where it was to say something"),
                Ok(_) => serde_json::from_str(line.trim_end()).unwrap_or_else(|error| {
                    panic!("the session said `{line}` to its conductor, which reads as nothing that a session says: {error}")
                }),
                Err(error) => panic!("the session said nothing to its conductor within {WAIT:?}: {error}"),
            }
        }

        /// Says a grant to the session.
        pub(crate) fn grant(&mut self, grant: &Grant) {
            let text = serde_json::to_string(grant)
                .unwrap_or_else(|error| panic!("a grant is JSON: {error}"));
            let mut stream = self.lines.get_ref();
            stream
                .write_all(format!("{text}\n").as_bytes())
                .and_then(|()| stream.flush())
                .unwrap_or_else(|error| panic!("the session was not granted {grant:?}: {error}"));
        }

        /// Says these bytes to the session as they are, as a broken conductor would. A write that
        /// fails is let go: the session may end its connection before it read them all.
        pub(crate) fn say(&mut self, bytes: &[u8]) {
            let mut stream = self.lines.get_ref();
            let _ = stream.write_all(bytes).and_then(|()| stream.flush());
        }

        /// Waits for the connection of the session to end, as the end of its process ends it once
        /// no other process holds it: closed, or reset where the system ends it so, as Windows
        /// does for a process that exits. The test fails where the session says something
        /// instead, or where the connection stays open past the wait.
        pub(crate) fn ended(&mut self, why: &str) {
            let mut line = String::new();
            match self.lines.read_line(&mut line) {
                Ok(0) => {}
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                    ) => {}
                Ok(_) => panic!(
                    "the session said `{}` to its conductor where its connection was to end: {why}",
                    line.trim_end()
                ),
                Err(error) => panic!(
                    "the connection of the session to its conductor did not end within {WAIT:?}: {why}: {error}"
                ),
            }
        }

        /// Hears the session ready for a place, grants it, and hears it done.
        pub(crate) fn place(&mut self, session: &str, place: u64) {
            assert_eq!(
                self.heard(),
                Ask::Ready {
                    session: session.into(),
                    turn_of: place
                },
                "the session did not ask for the place that comes next: look at Session::granted in crates/hive-testkit/src/fake/program.rs"
            );
            self.grant(&Grant::Go { turn_of: place });
            assert_eq!(
                self.heard(),
                Ask::Done {
                    session: session.into(),
                    turn_of: place
                },
                "the session did not say that the place it was granted is done: look at Session::play in crates/hive-testkit/src/fake/program.rs"
            );
        }

        /// Grants each place as the session asks for it, as a conductor that plays it freely does,
        /// until the session ends its connection.
        pub(crate) fn grant_each(&mut self) {
            loop {
                let mut line = String::new();
                match self.lines.read_line(&mut line) {
                    Ok(0) => return,
                    Err(error)
                        if matches!(
                            error.kind(),
                            ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                        ) =>
                    {
                        return;
                    }
                    Err(error) => panic!(
                        "the session neither asked its conductor for a place nor ended its connection within {WAIT:?}: {error}"
                    ),
                    Ok(_) => {}
                }
                let asked: Ask = serde_json::from_str(line.trim_end()).unwrap_or_else(|error| {
                    panic!("the session said `{line}` to its conductor, which reads as nothing that a session says: {error}")
                });
                if let Ask::Ready { turn_of, .. } = asked {
                    self.grant(&Grant::Go { turn_of });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::io::{self, BufRead, BufReader, Read};
    use std::net::{Ipv4Addr, TcpListener};
    use std::process::ChildStdout;
    use std::sync::Mutex;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, SystemTime};

    use hive_adapter::HarnessVersion;
    use hive_adapter::suite::StandIn;

    use super::live::{Conducting, Led, Process, Scratch, Serving, WAIT, the_program};
    use super::*;
    use crate::fake::carry::{self, Direct};
    use crate::fake::catch::Catcher;
    use crate::fake::dialect::Moment;
    use crate::fake::engine::{Came, Emitted, Engine, Next};
    use crate::fake::install::{Folder, Install, Reached, running_line, what_of};
    use crate::fake::native::{self, Line, Native, Reply};
    use crate::fake::script::example::{START_MS, every_step, script, tool};
    use crate::fake::script::{Awaited, Script, Step, ToolEnd, Usage};
    use crate::runner::conductor::{Ask, Grant};
    use crate::runner::process::tests::{LEASH_WAIT, Leashes, helper_program};
    use crate::runner::process::{KILLED_WAIT, until};

    /// The session of the scripts of these tests.
    const SESSION: &str = "coordinator";

    /// The installed harness of a test, at the version 1.0.0, with the script of its session.
    fn harness(scratch: &Scratch, script: &Script) -> Folder {
        let folder = Folder::new(scratch.path().join("harness"), the_program())
            .unwrap_or_else(|error| panic!("the installed harness of the test: {error}"));
        let version = HarnessVersion::from_reported("1.0.0")
            .unwrap_or_else(|error| panic!("1.0.0 is a version: {error:?}"));
        folder.install(Some(version));
        folder.script(script.clone());
        folder
    }

    /// The variables of a session of this installed harness, with these besides.
    fn vars(
        folder: &Folder,
        besides: &[(&'static str, OsString)],
    ) -> Vec<(&'static str, OsString)> {
        let mut vars = vec![(HOME, folder.installed().folder().as_os_str().to_owned())];
        vars.extend(besides.iter().cloned());
        vars
    }

    /// The command of a shim of the program that asks the catcher.
    fn shim(what: &str, catcher: &Catcher) -> OsString {
        command_text(&[
            the_program().display().to_string(),
            "shim".into(),
            what.into(),
            "--to".into(),
            catcher.address().to_string(),
        ])
        .into()
    }

    /// The start of the session of these tests.
    const STARTED: [&str; 2] = ["--session-id", SESSION];

    /// Starts a session, sends it these lines on its standard input and ends that, and gives what
    /// it wrote on its standard output and its exit code.
    fn played(args: &[&str], vars: &[(&str, OsString)], sent: &[Came]) -> (Vec<String>, i32) {
        let mut process = Process::start(args, vars);
        for came in sent {
            process.send(&native::input_of(came));
        }
        process.close();
        process.rest()
    }

    /// The answers of these tests. A hook rewrites the input of the first tool call before it
    /// runs and refuses the second, the status line shows one line, and anything else goes on.
    fn answer(one: &Emitted) -> Option<Vec<u8>> {
        let line: Line = serde_json::from_slice(&one.bytes).ok()?;
        Some(match (one.surface, line.moment, &line.step) {
            (Surface::StatusLine, ..) => b"model-a 40% of five_hour\n".to_vec(),
            (Surface::Telemetry, ..) => b"{}".to_vec(),
            (_, Moment::Before, Step::Tool { id, .. }) if id == "coordinator.t1" => {
                Reply::Rewritten {
                    input: "cargo test --offline".into(),
                }
                .bytes()
            }
            (_, Moment::Before, Step::Tool { id, .. }) if id == "coordinator.t2" => {
                Reply::Refused {
                    why: "not in this workspace".into(),
                }
                .bytes()
            }
            _ => Reply::GoOn.bytes(),
        })
    }

    /// What one engine says when it is played through `Direct` to its end, in its order, each
    /// answered thing answered by `answer`. It is given `came` before it plays.
    fn direct(
        mut engine: Engine,
        came: &[Came],
        answer: fn(&Emitted) -> Option<Vec<u8>>,
    ) -> Vec<Emitted> {
        for one in came {
            engine.came(one.clone());
        }
        let mut said = Vec::new();
        let exit = carry::play(
            &mut engine,
            &mut Direct(|one: &Emitted| {
                said.push(one.clone());
                answer(one)
            }),
        )
        .unwrap_or_else(|error| panic!("the play through Direct did not end: {error}"));
        assert_eq!(exit, 0, "the play through Direct ended with {exit}");
        said
    }

    /// A session of this script on these surfaces.
    fn engine(script: &Script, surfaces: &[Surface]) -> Engine {
        Engine::new(
            script.clone(),
            Box::new(Native),
            Surfaces(surfaces.to_vec()),
        )
    }

    /// The text that the things said on one surface make, one after the other.
    fn text_on(said: &[Emitted], surface: Surface) -> String {
        said.iter()
            .filter(|one| one.surface == surface)
            .map(|one| String::from_utf8_lossy(&one.bytes).into_owned())
            .collect()
    }

    /// The things said that go over HTTP to a catcher, in their order: a hook, through a shim
    /// where it is a command, the status line through its shim, and telemetry.
    fn over_http(said: &[Emitted]) -> Vec<Emitted> {
        said.iter()
            .filter(|one| !matches!(one.surface, Surface::Stream | Surface::Transcript))
            .cloned()
            .collect()
    }

    /// Things said, each as a line that a failing test shows.
    fn shown(said: &[Emitted]) -> Vec<String> {
        said.iter()
            .map(|one| {
                format!(
                    "{:?} answered={} {:?}",
                    one.surface,
                    one.answered,
                    String::from_utf8_lossy(&one.bytes)
                )
            })
            .collect()
    }

    /// The line that one line of text holds.
    fn line_of(text: &str) -> Line {
        serde_json::from_str(text)
            .unwrap_or_else(|error| panic!("`{text}` is no line of the native dialect: {error}"))
    }

    /// The script of every step without its wait for a stop: a session that is sent all it waits
    /// for before it plays does not play that wait, since a stop sent before its wait ends the
    /// session.
    fn every_step_sent_ahead() -> Script {
        let mut script = every_step();
        script
            .steps
            .retain(|timed| timed.step != Step::Await(Awaited::Stop));
        script
    }

    /// What the script of [`every_step_sent_ahead`] waits for, in its order.
    fn sent_ahead() -> Vec<Came> {
        vec![
            Came::WorkersEnded,
            Came::FollowUp("Go on.".into()),
            Came::Interrupt,
        ]
    }

    /// A model request of the scripts of these tests.
    fn request() -> Step {
        Step::Request(Usage {
            input: 1200,
            cache_read: 48_000,
            cache_write: 0,
            output: 900,
            takes_ms: 4000,
            model: None,
        })
    }

    /// The call of a start or of a line of standard input, as the journal holds it.
    fn reached(session: &str, version: Option<&str>, what: &str) -> String {
        Reached {
            session: session.into(),
            version: version.map(str::to_owned),
            what: what.into(),
        }
        .text()
    }

    /// One script played by a process over the wire says on each surface what a play through
    /// `Direct` says, byte for byte and in the same order, the answers of its hooks included.
    #[test]
    fn the_wire_carries_what_direct_carries() {
        let scratch = Scratch::new();
        let script = every_step_sent_ahead();
        let folder = harness(&scratch, &script);
        let catcher = Catcher::start(answer)
            .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        let transcript = scratch.path().join("transcript.jsonl");
        let address = OsString::from(catcher.address().to_string());
        let (lines, exit) = played(
            &STARTED,
            &vars(
                &folder,
                &[
                    (HOOK_HTTP, address.clone()),
                    (HOOK_COMMAND, shim("hook", &catcher)),
                    (STATUS_LINE, shim("status-line", &catcher)),
                    (TRANSCRIPT, transcript.clone().into()),
                    (TELEMETRY, address),
                ],
            ),
            &sent_ahead(),
        );
        assert_eq!(exit, 0, "the session ended with {exit}");
        let said = direct(engine(&script, Surface::ALL), &sent_ahead(), answer);
        assert_eq!(
            lines.concat(),
            text_on(&said, Surface::Stream),
            "the stream of the process is not the stream of Direct: look at Wire::carry in crates/hive-testkit/src/fake/carry.rs and Session::place in program.rs"
        );
        assert_eq!(
            fs::read_to_string(&transcript).unwrap_or_default(),
            text_on(&said, Surface::Transcript),
            "the transcript of the process is not the transcript of Direct: look at Wire::carry in crates/hive-testkit/src/fake/carry.rs"
        );
        assert_eq!(
            shown(&catcher.taken()),
            shown(&over_http(&said)),
            "what the process sent over HTTP is not what Direct says, in its order: look at Wire::carry and ask in crates/hive-testkit/src/fake/carry.rs, and at the shims in program.rs"
        );
    }

    /// The harness waits for the answer of an HTTP hook before it goes on, and acts on it: what the
    /// hook answers is chosen only after the harness asked, and the line of the tool call holds it.
    #[test]
    fn an_http_hook_waits_for_its_answer() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (1000, tool("coordinator.t1", "cargo test")),
            (41_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let (asking, asked) = mpsc::channel();
        let (opening, held) = mpsc::channel::<Vec<u8>>();
        let (asking, held) = (Mutex::new(asking), Mutex::new(held));
        let catcher = Catcher::start(move |one| {
            let line: Line = serde_json::from_slice(&one.bytes).ok()?;
            if line.moment != Moment::Before {
                return Some(Reply::GoOn.bytes());
            }
            let _ = asking.lock().map(|asking| asking.send(()));
            held.lock().ok()?.recv_timeout(WAIT).ok()
        })
        .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        // Dropped before the catcher, so that a failing test never leaves the catcher waiting.
        let gate = opening;
        let mut process = Process::start(
            &STARTED,
            &vars(
                &folder,
                &[(HOOK_HTTP, catcher.address().to_string().into())],
            ),
        );
        asked.recv_timeout(WAIT).unwrap_or_else(|_| {
            panic!("the hook of the tool call before it runs did not come within {WAIT:?}")
        });
        gate.send(
            Reply::Refused {
                why: "chosen after the harness asked".into(),
            }
            .bytes(),
        )
        .unwrap_or_else(|error| panic!("the answer did not reach the catcher: {error}"));
        process.close();
        let (lines, exit) = process.rest();
        assert_eq!(exit, 0, "the session ended with {exit}");
        let ran = lines
            .iter()
            .map(|text| line_of(text))
            .find(|line| matches!(line.step, Step::Tool { .. }))
            .unwrap_or_else(|| panic!("the stream holds no tool call: {lines:?}"));
        assert_eq!(
            ran.step,
            Step::Tool {
                id: "coordinator.t1".into(),
                name: "Bash".into(),
                input: "cargo test".into(),
                takes_ms: 0,
                ends: ToolEnd::Refused {
                    text: "chosen after the harness asked".into()
                },
            },
            "the tool call did not end as the answer of its hook said, so the harness did not wait for it: look at ask in crates/hive-testkit/src/fake/carry.rs and Session::place in program.rs"
        );
        let asked: Vec<(u64, Moment)> = catcher
            .taken()
            .iter()
            .map(|one| {
                let line: Line = serde_json::from_slice(&one.bytes)
                    .unwrap_or_else(|error| panic!("the hook sent no line: {error}"));
                (line.count, line.moment)
            })
            .collect();
        assert_eq!(
            asked,
            vec![
                (0, Moment::After),
                (1, Moment::After),
                (2, Moment::Before),
                (2, Moment::After),
                (3, Moment::After),
            ],
            "the HTTP hook was not asked once for each step, and twice for the tool call"
        );
    }

    /// A command hook gets the bytes of the hook on its standard input, and what it writes on its
    /// standard output is the answer that the harness acts on.
    #[test]
    fn a_command_hook_is_fed_on_standard_input_and_its_output_is_the_answer() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (1000, tool("coordinator.t1", "cargo test")),
            (41_000, tool("coordinator.t2", "cargo build")),
            (81_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let catcher = Catcher::start(answer)
            .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        let (lines, exit) = played(
            &STARTED,
            &vars(&folder, &[(HOOK_COMMAND, shim("hook", &catcher))]),
            &[],
        );
        assert_eq!(exit, 0, "the session ended with {exit}");
        let said = direct(
            engine(&script, &[Surface::HookCommand, Surface::Stream]),
            &[],
            answer,
        );
        assert_eq!(
            shown(&catcher.taken()),
            shown(&over_http(&said)),
            "the command hook was not fed the bytes of each step on its standard input: look at Commands::run in crates/hive-testkit/src/fake/carry.rs"
        );
        assert_eq!(
            lines.concat(),
            text_on(&said, Surface::Stream),
            "the harness did not act on the output of the command hook: look at Commands::run in crates/hive-testkit/src/fake/carry.rs"
        );
        let tools: Vec<Step> = lines
            .iter()
            .map(|text| line_of(text).step)
            .filter(|step| matches!(step, Step::Tool { .. }))
            .collect();
        assert!(
            matches!(&tools[..], [Step::Tool { input: first, .. }, Step::Tool { ends: ToolEnd::Refused { text }, .. }] if first == "cargo test --offline" && text == "not in this workspace"),
            "the answers of the command hook did not rewrite the first call and refuse the second: {tools:?}"
        );
    }

    /// The status-line command gets the status and a limit on its standard input, and the line it
    /// writes is the line that the harness shows.
    #[test]
    fn the_status_line_command_is_fed_and_its_line_is_taken() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (1000, Step::Status),
            (
                2000,
                Step::Limit {
                    window: "five_hour".into(),
                    used_percent: 40,
                    resets_at_ms: 18_000_000,
                },
            ),
            (3000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let catcher = Catcher::start(answer)
            .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        let mut process = Process::start(
            &STARTED,
            &vars(&folder, &[(STATUS_LINE, shim("status-line", &catcher))]),
        );
        process.close();
        for _ in 0..2 {
            assert_eq!(
                process.error_line(),
                "status-line: model-a 40% of five_hour\n",
                "the harness did not show the line of its status-line command: look at Session::place in crates/hive-testkit/src/fake/program.rs"
            );
        }
        let (_, exit) = process.rest();
        assert_eq!(exit, 0, "the session ended with {exit}");
        let said = direct(
            engine(&script, &[Surface::StatusLine, Surface::Stream]),
            &[],
            answer,
        );
        let taken = catcher.taken();
        assert_eq!(
            shown(&taken),
            shown(&over_http(&said)),
            "the status-line command was not fed the status and the limit: look at Commands::run in crates/hive-testkit/src/fake/carry.rs"
        );
        let steps: Vec<Step> = taken
            .iter()
            .map(|one| line_of(&String::from_utf8_lossy(&one.bytes)).step)
            .collect();
        assert!(
            matches!(&steps[..], [Step::Status, Step::Limit { .. }]),
            "the status line was fed other steps than the status and the limit: {steps:?}"
        );
    }

    /// The stream is one line on standard output for each step that it states, each ended by a
    /// line feed alone, and nothing else is written there.
    #[test]
    fn the_stream_is_lines_on_standard_output() {
        let scratch = Scratch::new();
        let script = every_step_sent_ahead();
        let folder = harness(&scratch, &script);
        let (lines, exit) = played(&STARTED, &vars(&folder, &[]), &sent_ahead());
        assert_eq!(exit, 0, "the session ended with {exit}");
        let said = direct(engine(&script, &[Surface::Stream]), &sent_ahead(), answer);
        assert_eq!(
            lines.concat(),
            text_on(&said, Surface::Stream),
            "the standard output is not the stream of Direct: look at Wire::carry in crates/hive-testkit/src/fake/carry.rs"
        );
        for text in &lines {
            assert!(
                text.ends_with('\n') && !text.ends_with("\r\n") && text.matches('\n').count() == 1,
                "a line of the stream is not one line ended by a line feed alone: {text:?}"
            );
            line_of(text);
        }
    }

    /// The transcript is appended to, and it holds whole lines whenever the session is between two
    /// places: before the conductor grants a place and after the session says it is done.
    #[test]
    fn the_transcript_grows_by_whole_lines() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (2000, request()),
            (6000, tool("coordinator.t1", "cargo test")),
            (46_000, Step::Stop),
            (47_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let transcript = scratch.path().join("transcript.jsonl");
        let earlier = "{\"earlier\":\"a line that the harness wrote before\"}\n";
        fs::write(&transcript, earlier)
            .unwrap_or_else(|error| panic!("the transcript could not be begun: {error}"));
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(
                &folder,
                &[
                    (TRANSCRIPT, transcript.clone().into()),
                    (CONDUCTOR, conductor.address()),
                ],
            ),
        );
        let mut led = conductor.accept();
        let mut grown = String::from(earlier);
        let mut stepped = engine(&script, &[Surface::Stream, Surface::Transcript]);
        while let Some(place) = stepped.turn_of() {
            while stepped.turn_of() == Some(place) {
                match stepped.step() {
                    Next::Say(emitted) => grown.push_str(&text_on(&emitted, Surface::Transcript)),
                    other => panic!("the script of the test waits or ends early: {other:?}"),
                }
            }
            let before = fs::read_to_string(&transcript).unwrap_or_default();
            led.place(SESSION, place);
            let after = fs::read_to_string(&transcript).unwrap_or_default();
            for (moment, text) in [("before", &before), ("after", &after)] {
                assert!(
                    text.starts_with(earlier)
                        && text.ends_with('\n')
                        && text
                            .lines()
                            .all(|line| serde_json::from_str::<serde_json::Value>(line).is_ok()),
                    "the transcript {moment} the place {place} is not whole lines that follow what it held: {text:?}"
                );
            }
            assert_eq!(
                after, grown,
                "the transcript after the place {place} is not what Direct says up to it: look at append in crates/hive-testkit/src/fake/carry.rs"
            );
        }
        let (_, exit) = process.rest();
        assert_eq!(exit, 0, "the session ended with {exit}");
    }

    /// Telemetry is one request for each model request, tool call and limit, in their order, and
    /// the harness waits for no answer from it.
    #[test]
    fn telemetry_is_one_request_for_each_step_that_states_it() {
        let scratch = Scratch::new();
        let script = every_step_sent_ahead();
        let folder = harness(&scratch, &script);
        let catcher = Catcher::start(answer)
            .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        let (_, exit) = played(
            &STARTED,
            &vars(
                &folder,
                &[(TELEMETRY, catcher.address().to_string().into())],
            ),
            &sent_ahead(),
        );
        assert_eq!(exit, 0, "the session ended with {exit}");
        let said = direct(
            engine(&script, &[Surface::Stream, Surface::Telemetry]),
            &sent_ahead(),
            answer,
        );
        let taken = catcher.taken();
        assert_eq!(
            shown(&taken),
            shown(&over_http(&said)),
            "the telemetry of the process is not the telemetry of Direct: look at Wire::carry in crates/hive-testkit/src/fake/carry.rs"
        );
        let kinds: Vec<&str> = taken
            .iter()
            .map(
                |one| match line_of(&String::from_utf8_lossy(&one.bytes)).step {
                    Step::Request(_) => "request",
                    Step::Tool { .. } => "tool",
                    Step::Limit { .. } => "limit",
                    _ => "another step",
                },
            )
            .collect();
        assert_eq!(
            kinds,
            ["request", "tool", "tool", "tool", "limit", "request"],
            "telemetry is not one request for each model request, tool call and limit"
        );
        assert!(
            taken.iter().all(|one| !one.answered),
            "telemetry is taken for a surface that is answered"
        );
    }

    /// A session of Claude Code whose start names a settings file waits for the hook of that file
    /// before a call and acts on its answer: a refusal stops the call, which its stream then says,
    /// and an empty answer lets it run. A file that is missing, does not read, or holds what a
    /// script does not play ends the start, with nothing played.
    #[test]
    fn a_refusal_by_a_hook_of_the_settings_of_a_start_stops_the_call() {
        let scratch = Scratch::new();
        let mut script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (1000, tool("coordinator.t1", "cargo test")),
            (41_000, Step::End { exit: 0 }),
        ]);
        script.harness = crate::fake::claude::HARNESS.into();
        let folder = harness(&scratch, &script);
        let file = scratch.path().join("given.json");
        let play = |file: &Path| {
            let named = file.display().to_string();
            let flags = [
                "--session-id",
                STARTED[1],
                "-p",
                "--output-format",
                "stream-json",
                "--verbose",
                "--settings",
                &named,
            ];
            let mut given = vars(&folder, &[]);
            given.push((DIALECT, crate::fake::claude::HARNESS.into()));
            played(&flags, &given, &[])
        };
        for refuses in [true, false] {
            let catcher = Catcher::start(move |_| {
                Some(if refuses {
                    br#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"a rule refuses it"}}"#.to_vec()
                } else {
                    Vec::new()
                })
            })
            .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
            let argv: Vec<String> = serde_json::from_str(&shim("hook", &catcher).to_string_lossy())
                .unwrap_or_else(|error| panic!("the shim is no list of words: {error}"));
            let settings = serde_json::json!({ "hooks": { "PreToolUse": [{ "hooks": [{
                "type": "command",
                "command": argv[0],
                "args": argv[1..],
                "timeout": 60,
            }] }] } });
            fs::write(&file, settings.to_string()).unwrap_or_else(|why| panic!("{why}"));
            let (lines, exit) = play(&file);
            assert_eq!(exit, 0, "{lines:?}");
            assert_eq!(
                lines.concat().contains("a rule refuses it"),
                refuses,
                "look at Session::place in crates/hive-testkit/src/fake/program.rs: {lines:?}"
            );
            let points: Vec<Option<String>> = catcher
                .taken()
                .iter()
                .map(|one| {
                    let input: serde_json::Value = serde_json::from_slice(&one.bytes).ok()?;
                    Some(input.get("hook_event_name")?.as_str()?.to_owned())
                })
                .collect();
            assert_eq!(
                points,
                [Some("PreToolUse".to_owned())],
                "the hook of the file runs at its own point alone"
            );
        }
        for text in [
            None,
            Some("{,}"),
            Some(r#"{"env":{"A":"b"}}"#),
            Some(
                r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"x","async":true}]}]}}"#,
            ),
        ] {
            let _ = fs::remove_file(&file);
            if let Some(text) = text {
                fs::write(&file, text).unwrap_or_else(|why| panic!("{why}"));
            }
            let (lines, exit) = play(&file);
            assert_eq!((lines.len(), exit), (0, 2), "{text:?}: {lines:?}");
        }
    }

    /// A hook that gives no answer within the wait of the harness, over HTTP or as a command, lets
    /// the harness go on: the session plays as its script says, as with no hook at all.
    #[test]
    fn a_hook_that_does_not_answer_in_time_lets_the_harness_go_on() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (1000, tool("coordinator.t1", "cargo test")),
            (41_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let holding = Catcher::start(|_| None)
            .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        let (lines, exit) = played(
            &STARTED,
            &vars(
                &folder,
                &[
                    (HOOK_HTTP, holding.address().to_string().into()),
                    (HOOK_COMMAND, shim("hook", &holding)),
                    (HOOK_WAIT_MS, "200".into()),
                ],
            ),
            &[],
        );
        assert_eq!(exit, 0, "the session ended with {exit}");
        let said = direct(
            engine(
                &script,
                &[Surface::HookHttp, Surface::HookCommand, Surface::Stream],
            ),
            &[],
            |_| None,
        );
        assert_eq!(
            lines.concat(),
            text_on(&said, Surface::Stream),
            "a hook that gave no answer changed what the session did: look at ask and Commands::run in crates/hive-testkit/src/fake/carry.rs"
        );
        let taken = holding.taken();
        assert_eq!(
            shown(taken.get(..1).unwrap_or_default()),
            shown(said.get(..1).unwrap_or_default()),
            "the first hook was not asked as Direct says it, of {} that the catcher took: the session waits 200 ms for each hook and then resets its connection, and a connection reset before the catcher read it is not taken, which a busy system may show. Look at Catcher in crates/hive-testkit/src/fake/catch.rs and at ask in carry.rs",
            taken.len()
        );
    }

    /// A follow-up on standard input is said as the prompt of the turn that it begins, at the
    /// count of the step that waited for it, and the journal holds the line.
    #[test]
    fn a_follow_up_on_standard_input_begins_a_turn() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (2000, request()),
            (6000, Step::Stop),
            (60_000, Step::Await(Awaited::FollowUp)),
            (61_000, request()),
            (70_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let mut process = Process::start(&STARTED, &vars(&folder, &[]));
        let before: Vec<Line> = (0..4).map(|_| line_of(&process.line())).collect();
        assert_eq!(
            (before[3].step.clone(), before[3].turn),
            (Step::Stop, Some(1)),
            "the first turn did not end before the session waits"
        );
        let follow_up = native::input_of(&Came::FollowUp("Add the tests.".into()));
        process.send(&follow_up);
        let prompt = line_of(&process.line());
        assert_eq!(
            (prompt.step, prompt.count, prompt.turn),
            (
                Step::Prompt {
                    text: "Add the tests.".into(),
                    nobody: false
                },
                4,
                Some(4)
            ),
            "the follow-up was not said as the prompt of the turn that it begins: look at Engine::step in crates/hive-testkit/src/fake/engine.rs and read_input in program.rs"
        );
        let next = line_of(&process.line());
        assert_eq!(
            (next.count, next.turn),
            (5, Some(4)),
            "the step after the follow-up is not in its turn"
        );
        process.close();
        let (rest, exit) = process.rest();
        assert_eq!(
            (rest.len(), exit),
            (1, 0),
            "the session did not end with its last step: {rest:?}"
        );
        assert_eq!(
            folder.reached(),
            [
                reached(SESSION, Some("1.0.0"), "--session-id coordinator"),
                reached(SESSION, Some("1.0.0"), &follow_up),
            ],
            "the journal does not hold the start and the line of standard input: look at Running::sent in crates/hive-testkit/src/fake/program.rs"
        );
    }

    /// An interrupt ends the turn that runs, and the process stays: it shows under `running/`
    /// with what it was sent, and it takes the next prompt.
    #[test]
    fn an_interrupt_ends_the_turn_and_the_process_stays() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (2000, request()),
            (30_000, Step::Await(Awaited::Interrupt)),
            (60_000, Step::Await(Awaited::FollowUp)),
            (61_000, request()),
            (70_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let mut process = Process::start(&STARTED, &vars(&folder, &[]));
        for _ in 0..3 {
            process.line();
        }
        let interrupt = native::input_of(&Came::Interrupt);
        process.send(&interrupt);
        let ended = line_of(&process.line());
        assert_eq!(
            (ended.step, ended.count, ended.turn),
            (Step::Await(Awaited::Interrupt), 3, Some(1)),
            "the interrupt was not said as the end of the turn that ran: look at Engine::step in crates/hive-testkit/src/fake/engine.rs"
        );
        assert!(
            process.runs(),
            "the process ended with the interrupt: look at Session::place in crates/hive-testkit/src/fake/program.rs"
        );
        assert_eq!(
            folder.running(),
            [running_line(SESSION, Some("1.0.0"), &[interrupt])],
            "the process does not show under running/ with what it was sent: look at Running in crates/hive-testkit/src/fake/program.rs"
        );
        process.send(&native::input_of(&Came::FollowUp("Go on.".into())));
        let prompt = line_of(&process.line());
        assert_eq!(
            (prompt.count, prompt.turn),
            (4, Some(4)),
            "the process that an interrupt stopped did not take the next prompt"
        );
        process.close();
        let (_, exit) = process.rest();
        assert_eq!(exit, 0, "the session ended with {exit}");
        assert!(
            folder.running().is_empty(),
            "the process left its line under running/"
        );
    }

    /// A stop ends the process at once, while its standard input stays open, and its line under
    /// `running/` goes with it.
    #[test]
    fn a_stop_ends_the_process_and_its_file_under_running() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (2000, request()),
            (60_000, Step::Await(Awaited::FollowUp)),
            (61_000, request()),
            (70_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let mut process = Process::start(&STARTED, &vars(&folder, &[]));
        for _ in 0..3 {
            process.line();
        }
        assert_eq!(
            folder.running(),
            [running_line(SESSION, Some("1.0.0"), &[])],
            "the process that runs does not show under running/: look at Running::start in crates/hive-testkit/src/fake/program.rs"
        );
        process.send(&native::input_of(&Came::Stop));
        let (rest, exit) = process.rest();
        assert_eq!(
            (rest, exit),
            (Vec::new(), 0),
            "the stop did not end the process at once: look at Engine::came in crates/hive-testkit/src/fake/engine.rs and Session::place in program.rs"
        );
        assert!(
            folder.running().is_empty(),
            "the process that a stop ended left its line under running/: look at Running::end in crates/hive-testkit/src/fake/program.rs"
        );
    }

    /// A session taken up again goes on after the last step that its earlier process said, and
    /// says nothing twice: each process says what an engine that goes on at its count says.
    #[test]
    fn a_resume_goes_on_after_the_last_step_that_was_said() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (2000, request()),
            (6000, Step::End { exit: 0 }),
            (
                60_000,
                Step::Start {
                    resumed_from: Some(SESSION.into()),
                },
            ),
            (
                60_000,
                Step::Prompt {
                    text: "Go on.".into(),
                    nobody: false,
                },
            ),
            (61_000, request()),
            (65_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let resumed = ["--resume", SESSION];
        let plays = [
            played(&STARTED, &vars(&folder, &[]), &[]),
            played(&resumed, &vars(&folder, &[]), &[]),
            played(&resumed, &vars(&folder, &[]), &[]),
        ];
        for (index, (count, (lines, exit))) in [0, 4, 8].into_iter().zip(&plays).enumerate() {
            let said = direct(
                engine(&script, &[Surface::Stream]).going_on_at(count),
                &[],
                answer,
            );
            assert_eq!(
                (lines.concat(), *exit),
                (text_on(&said, Surface::Stream), 0),
                "the process {index} did not go on at the count {count}: look at Installed::said and the count that Session::place keeps in crates/hive-testkit/src/fake/program.rs"
            );
        }
        let counts: Vec<u64> = plays
            .iter()
            .flat_map(|(lines, _)| lines.iter().map(|text| line_of(text).count))
            .collect();
        assert_eq!(
            counts,
            (0..8).collect::<Vec<u64>>(),
            "the processes of the session did not say each step once"
        );
        assert_eq!(
            folder.reached(),
            [
                reached(SESSION, Some("1.0.0"), "--session-id coordinator"),
                reached(SESSION, Some("1.0.0"), "--resume coordinator"),
                reached(SESSION, Some("1.0.0"), "--resume coordinator"),
            ],
            "the journal does not hold the three starts"
        );
    }

    /// `--version` prints the name and the version of the installed harness, or the name alone
    /// where it reports none, and plays nothing.
    #[test]
    fn the_version_flag_prints_the_installed_version_and_plays_nothing() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &every_step());
        let asked = played(&["--version"], &vars(&folder, &[]), &[]);
        assert_eq!(
            asked,
            (vec!["hive-fake 1.0.0\n".to_owned()], 0),
            "--version did not print the installed version alone: look at session in crates/hive-testkit/src/fake/program.rs"
        );
        folder.install(None);
        let asked = played(&["--version"], &vars(&folder, &[]), &[]);
        assert_eq!(
            asked,
            (vec!["hive-fake\n".to_owned()], 0),
            "--version of a harness that reports no version did not print the name alone"
        );
        assert_eq!(
            folder.reached(),
            [
                reached("", Some("1.0.0"), "--version"),
                reached("", None, "--version"),
            ],
            "the journal does not hold the two questions for the version"
        );
        assert!(
            folder.running().is_empty() && folder.installed().said(SESSION) == 0,
            "--version played a session"
        );
    }

    /// The code of a file of the sources before its tests. Its tests begin where the line behind `#[cfg(test)]` opens a
    /// body: a line that names the file of a module of tests ends nothing. No code stands behind the first body of
    /// tests, as clippy has it.
    fn code_of(text: &str) -> &str {
        let mark = "\n#[cfg(test)]\n";
        let mut tests = text.match_indices(mark).map(|(at, _)| at).filter(|at| {
            let behind = text[at + mark.len()..].lines().next();
            behind.is_some_and(|line| line.ends_with('{'))
        });
        &text[..tests.next().unwrap_or(text.len())]
    }

    /// The files of the sources in this folder and below it, each with its code before its tests. A file of which the
    /// cut leaves nothing that opens a body, though one stands in it, was cut too early.
    fn code_below(folder: &Path, files: &mut Vec<(String, String)>) {
        for entry in fs::read_dir(folder).expect("a folder of the sources") {
            let path = entry.expect("an entry of the folder").path();
            if path.is_dir() {
                code_below(&path, files);
            } else if path.extension().is_some_and(|ending| ending == "rs") {
                let text = fs::read_to_string(&path).expect("a file of the sources");
                let text = text.replace("\r\n", "\n");
                let code = code_of(&text);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let a_body = |text: &str| {
                    (text.lines()).any(|line| line.ends_with('{') && !line.trim().starts_with("//"))
                };
                assert_eq!(
                    a_body(code),
                    a_body(&text),
                    "no code of {} is looked at: look at code_of",
                    path.display()
                );
                files.push((name.into_owned(), code.to_owned()));
            }
        }
    }

    /// A runner that takes [`VARIABLES`] away takes away every variable that says what a session does and writes:
    /// [`Vars`] gives no other but the folder of the configuration, and what else of the fake harness reads the
    /// environment is named here with its reason.
    #[test]
    fn no_session_reads_a_variable_that_no_runner_knows_of() {
        for name in VARIABLES.iter().chain([&settings::CONFIG_DIR]) {
            let _ = (Vars::default().get(name), Vars::default().os(name));
        }
        for read in [
            |vars: Vars| vars.get("HIVE_FAKE_OF_NOBODY").is_some(),
            |vars: Vars| vars.os("HIVE_FAKE_OF_NOBODY").is_some(),
        ] {
            let gave = std::panic::catch_unwind(|| read(Vars::default()));
            assert!(
                gave.is_err(),
                "a session read a variable that VARIABLES does not name"
            );
        }
        let mut files = Vec::new();
        code_below(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src/fake"),
            &mut files,
        );
        let mut reads: Vec<(&str, usize)> = (files.iter())
            .map(|(name, code)| (name.as_str(), code.matches("env::var").count()))
            .filter(|(_, reads)| *reads > 0)
            .collect();
        reads.sort_unstable();
        assert_eq!(
            reads,
            [
                // Two of Vars, and three of a test that looks for the program and builds it.
                ("args.rs", 5),
                // What a hook gets of the system, by the names of hooks::SYSTEM.
                ("hooks.rs", 2),
                // The shim that reports the environment of a hook.
                ("program.rs", 1),
                // Where the shells of the node are: PATH and CLAUDE_CODE_GIT_BASH_PATH.
                ("settings.rs", 2),
            ],
            "the fake harness reads the environment beside Vars: read a variable of a session through Vars in crates/hive-testkit/src/fake/args.rs"
        );
    }

    /// A session says the installed version on every line, the version that its start in the
    /// journal says, whatever version its script names: a harness reports the version of the
    /// program that runs.
    #[test]
    fn a_session_says_the_installed_version_whatever_its_script_names() {
        let scratch = Scratch::new();
        let mut script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (1000, Step::End { exit: 0 }),
        ]);
        script.version = Some("0.9.0".into());
        let folder = harness(&scratch, &script);
        let (lines, exit) = played(&STARTED, &vars(&folder, &[]), &[]);
        assert_eq!(exit, 0, "the session ended with {exit}");
        let versions: Vec<Option<String>> =
            lines.iter().map(|text| line_of(text).version).collect();
        assert_eq!(
            versions,
            [Some("1.0.0".to_owned()), Some("1.0.0".to_owned())],
            "the lines of a session installed at 1.0.0 whose script names 0.9.0 do not say 1.0.0: look at session in crates/hive-testkit/src/fake/program.rs"
        );
        assert_eq!(
            folder.reached(),
            [reached(
                SESSION,
                Some("1.0.0"),
                &what_of(&STARTED.map(str::to_owned))
            )],
            "the journal does not hold the start at the installed version"
        );
    }

    /// A session whose start cannot be written in the journal ends with 1 and plays nothing, and
    /// `--version` whose question cannot be written there ends with 1 and prints nothing: the
    /// installed harness reads the start of a process from the journal. The journal is a folder
    /// here, which no system lets a process append to.
    #[test]
    fn a_start_that_cannot_be_written_in_the_journal_ends_with_1() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &every_step());
        let journal = folder.installed().folder().join("journal.jsonl");
        fs::create_dir_all(&journal).unwrap_or_else(|error| {
            panic!("the folder {} was not made: {error}", journal.display())
        });
        let mut started = Process::start(&STARTED, &vars(&folder, &[]));
        started.close();
        let ended = started.rest();
        assert_eq!(
            ended,
            (Vec::<String>::new(), 1),
            "the session whose start could not be written in the journal did not end with 1 before its first step: look at session in crates/hive-testkit/src/fake/program.rs"
        );
        let said = started.error_line();
        assert!(
            said.starts_with(
                "hive-fake-harness: the start of the session could not be written in the journal: "
            ),
            "the session did not say why it ended: {said:?}"
        );
        assert!(
            folder.running().is_empty() && folder.installed().said(SESSION) == 0,
            "the session whose start could not be written played"
        );
        assert_eq!(
            played(&["--version"], &vars(&folder, &[]), &[]),
            (Vec::new(), 1),
            "--version whose question could not be written in the journal did not end with 1 and print nothing"
        );
    }

    /// A journal whose last line was cut, as a write that failed part way leaves it, takes the
    /// start of the next process onto that line, where it reads as no start. The start through
    /// the folder then fails and ends the process, and an older start of the session with the same
    /// flags does not stand in for it: the folder reads the start of a process among the lines
    /// that came after the process was started (`Install::start` of `Folder`). A process that
    /// could not write its start does not run at all (the test above).
    #[test]
    fn an_older_start_does_not_stand_in_for_a_start_that_the_journal_cannot_read() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &waiting_for_a_follow_up());
        let flags = STARTED.map(str::to_owned);
        let journal = folder.installed().folder().join("journal.jsonl");
        let older = reached(SESSION, Some("0.9.0"), &what_of(&flags));
        fs::write(&journal, format!("{older}\n{{\"session\":\"{SESSION}")).unwrap_or_else(
            |error| panic!("the journal {} was not written: {error}", journal.display()),
        );
        let started = folder.start(&flags);
        assert!(
            matches!(&started, Err(error) if error.to_string().contains("is not in the journal")),
            "the start of a session whose own start the journal cannot read gave {started:?}, where the older start of the session was not to stand in for it: look at Install::start of Folder in crates/hive-testkit/src/fake/install.rs"
        );
        assert!(
            !folder.runs(SESSION) && folder.running().is_empty(),
            "the process whose start the journal cannot read was not ended"
        );
    }

    /// A session that cannot write a line of its standard input in the journal ends with 1 where
    /// it next looks for a line, here the wait of its script, and plays nothing of the line: the
    /// journal is the record of what reached
    /// the harness, which a live play waits on and the suite of an adapter reads, and a session
    /// that played the line without it would play a line that its record says never came. The
    /// journal is a folder here once the session started, which no system lets a process append
    /// to.
    #[test]
    fn a_line_of_the_standard_input_that_cannot_be_written_ends_the_session_with_1() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &waiting_for_a_follow_up());
        let mut process = Process::start(&STARTED, &vars(&folder, &[]));
        // The lines of its start and its prompt: its start is in the journal, and it goes on to
        // its wait for a follow-up.
        process.line();
        process.line();
        let journal = folder.installed().folder().join("journal.jsonl");
        fs::remove_file(&journal)
            .and_then(|()| fs::create_dir(&journal))
            .unwrap_or_else(|error| {
                panic!(
                    "the journal {} was not made a folder: {error}",
                    journal.display()
                )
            });
        process.send(&native::input_of(&Came::FollowUp("Go on.".into())));
        process.close();
        assert_eq!(
            process.rest(),
            (Vec::<String>::new(), 1),
            "the session whose follow-up could not be written in the journal did not end with 1 at its wait: look at read_input and Session::place in crates/hive-testkit/src/fake/program.rs"
        );
        let said = process.error_line();
        assert!(
            said.starts_with(
                "hive-fake-harness: a line of the standard input could not be written in the journal: "
            ),
            "the session did not say why it ended: {said:?}"
        );
        assert!(
            folder.running().is_empty() && folder.installed().said(SESSION) == 2,
            "the session whose follow-up could not be written played it, or left its line under running/"
        );
    }

    /// A session that waits for the grant of its conductor looks for a stop meanwhile, and a line
    /// there that it cannot write in the journal ends it with 1, whatever the line: a stop whose
    /// record failed would else go by, and the session would wait for a grant that a conductor
    /// gives no session that it sent a stop. The conductor here grants nothing after the first
    /// two places, and stays.
    #[test]
    fn a_line_that_cannot_be_written_ends_a_session_that_waits_for_its_grant() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &waiting_for_a_follow_up());
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(&folder, &[(CONDUCTOR, conductor.address())]),
        );
        let mut led = conductor.accept();
        led.place(SESSION, 1);
        led.place(SESSION, 2);
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 3
            },
            "the session did not ask for the place of its wait"
        );
        let journal = folder.installed().folder().join("journal.jsonl");
        fs::remove_file(&journal)
            .and_then(|()| fs::create_dir(&journal))
            .unwrap_or_else(|error| {
                panic!(
                    "the journal {} was not made a folder: {error}",
                    journal.display()
                )
            });
        process.send(&native::input_of(&Came::Stop));
        let (lines, exit) = process.rest_within(WITH_ITS_SESSION);
        assert_eq!(
            (lines.len(), exit),
            (2, 1),
            "the session whose stop could not be written in the journal as it waited for its grant did not end with 1 there: look at Session::granted in crates/hive-testkit/src/fake/program.rs"
        );
        assert!(
            folder.running().is_empty(),
            "the session whose stop could not be written left its line under running/"
        );
        drop(led);
    }

    /// A session ends with 4 as soon as its conductor is gone, whatever it waits for, and leaves
    /// no line under `running/`; a session whose conductor is not there ends so as it starts.
    #[test]
    fn a_session_ends_when_its_conductor_is_gone() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (60_000, Step::Await(Awaited::FollowUp)),
            (61_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(&folder, &[(CONDUCTOR, conductor.address())]),
        );
        let mut led = conductor.accept();
        led.place(SESSION, 1);
        led.place(SESSION, 2);
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 3
            },
            "the session did not ask for the place of its wait"
        );
        led.grant(&Grant::Go { turn_of: 3 });
        // The session now waits for a follow-up on its standard input, which stays open.
        drop(led);
        let (lines, exit) = process.rest();
        assert_eq!(
            (lines.len(), exit),
            (2, 4),
            "the session whose conductor is gone did not end with 4 after its two steps: look at Conductor::connect in crates/hive-testkit/src/fake/program.rs"
        );
        assert!(
            folder.running().is_empty(),
            "the session whose conductor is gone left its line under running/"
        );
        let nowhere = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .and_then(|listener| listener.local_addr())
            .unwrap_or_else(|error| panic!("no port of the loopback: {error}"));
        let alone = played(
            &STARTED,
            &vars(&folder, &[(CONDUCTOR, nowhere.to_string().into())]),
            &[],
        );
        assert_eq!(
            alone,
            (Vec::new(), 4),
            "a session whose conductor is not there did not end with 4 before its first step"
        );
        assert!(
            folder.running().is_empty(),
            "a session whose conductor is not there left its line under running/"
        );
    }

    /// The script of a session that says its start and its prompt, each at a place of its own,
    /// and then waits for a follow-up that no test sends.
    fn waiting_for_a_follow_up() -> Script {
        script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (60_000, Step::Await(Awaited::FollowUp)),
            (61_000, Step::End { exit: 0 }),
        ])
    }

    /// Plays the first two places of a session of [`waiting_for_a_follow_up`] and grants the
    /// third, where the session then waits.
    fn led_to_its_wait(led: &mut Led) {
        led.place(SESSION, 1);
        led.place(SESSION, 2);
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 3
            },
            "the session did not ask for the place of its wait"
        );
        led.grant(&Grant::Go { turn_of: 3 });
    }

    /// A session whose standard error is gone ends with 4 as soon as its conductor is gone, as
    /// another does, while its standard input stays open, and leaves no line under `running/`.
    /// The thread that hears the conductor ends the process: it says why on standard error and
    /// lets that write fail. A thread that panicked on the write would leave the process parked
    /// for ever, its line removed and its main thread waiting for a follow-up on standard input.
    #[test]
    fn a_session_whose_standard_error_is_gone_ends_when_its_conductor_is_gone() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &waiting_for_a_follow_up());
        let conductor = Conducting::new();
        let mut process = Process::start_with_errors_gone(
            &STARTED,
            &vars(&folder, &[(CONDUCTOR, conductor.address())]),
        );
        let mut led = conductor.accept();
        led_to_its_wait(&mut led);
        drop(led);
        let (lines, exit) = process.rest_within(WITH_ITS_SESSION);
        assert_eq!(
            (lines.len(), exit),
            (2, 4),
            "the session whose standard error is gone did not end with 4 after its two steps as its conductor went: look at the end of the session in Conductor::connect in crates/hive-testkit/src/fake/program.rs, where nothing may panic"
        );
        assert!(
            folder.running().is_empty(),
            "the session whose conductor is gone left its line under running/"
        );
    }

    /// A session reads a line of its conductor up to a bound far past any grant, and a line past
    /// it ends the session with 4, as a conductor that is gone does: a broken conductor that never
    /// ends its line does not keep the session reading it.
    #[test]
    fn a_line_of_the_conductor_past_any_grant_ends_the_session() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &waiting_for_a_follow_up());
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(&folder, &[(CONDUCTOR, conductor.address())]),
        );
        let mut led = conductor.accept();
        led_to_its_wait(&mut led);
        // Twice the bound of a line that the session reads from its conductor, 64 KiB
        // (GRANT_MOST in program.rs), with no line feed.
        led.say(&vec![b'x'; 128 * 1024]);
        let (lines, exit) = process.rest_within(WITH_ITS_SESSION);
        assert_eq!(
            (lines.len(), exit),
            (2, 4),
            "the session whose conductor said a line past any grant did not end with 4 after its two steps: look at the bound of the line in Conductor::connect in crates/hive-testkit/src/fake/program.rs"
        );
        assert!(
            folder.running().is_empty(),
            "the session that a broken conductor ended left its line under running/"
        );
    }

    /// A session that came to the end of its script ends with the exit code of its script,
    /// whichever thread of it ends the process. A conductor says that the play is over once it
    /// heard that the last place is done, and the thread that hears it would else end the process
    /// with 0. Here the conductor says so while the session still waits for the hook of its step
    /// `end`, whose answer the catcher holds, so that on every system the thread that hears the
    /// conductor ends the process.
    #[test]
    fn a_session_that_came_to_the_end_of_its_script_ends_with_its_code() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (1000, Step::End { exit: 7 }),
        ]);
        let folder = harness(&scratch, &script);
        let (asking, asked) = mpsc::channel();
        let (opening, held) = mpsc::channel::<Vec<u8>>();
        let (asking, held) = (Mutex::new(asking), Mutex::new(held));
        let catcher = Catcher::start(move |one| {
            let line: Line = serde_json::from_slice(&one.bytes).ok()?;
            if !matches!(line.step, Step::End { .. }) {
                return Some(Reply::GoOn.bytes());
            }
            let _ = asking.lock().map(|asking| asking.send(()));
            held.lock().ok()?.recv_timeout(WAIT).ok()
        })
        .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        // Dropped before the catcher, so that a failing test never leaves the catcher waiting.
        let _gate = opening;
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(
                &folder,
                &[
                    (CONDUCTOR, conductor.address()),
                    (HOOK_HTTP, catcher.address().to_string().into()),
                ],
            ),
        );
        let mut led = conductor.accept();
        led.place(SESSION, 1);
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 2
            },
            "the session did not ask for the place of its end"
        );
        led.grant(&Grant::Go { turn_of: 2 });
        asked
            .recv_timeout(WAIT)
            .unwrap_or_else(|_| panic!("the hook of the step end did not come within {WAIT:?}"));
        led.grant(&Grant::End);
        let (_, exit) = process.rest_within(WITH_ITS_SESSION);
        assert_eq!(
            exit, 7,
            "the session that played its step end with the exit code 7 ended with {exit} as its conductor said that the play is over: look at Running::script_ended and at the end of the session in Conductor::connect in crates/hive-testkit/src/fake/program.rs"
        );
        assert!(
            folder.running().is_empty(),
            "the session that its conductor ended left its line under running/"
        );
    }

    /// A play that is over while a command hook of the session runs ends the session with 0, before
    /// it says its start on the stream, and its connection to the conductor ends with it at once.
    /// The session says its start on the command hook, and its play is over while it waits for the
    /// hook's answer: the end of the session ends the hook and waits for its end
    /// (`carry::Commands::end`), so no process that the session started is left to hold what it
    /// inherited of the session.
    ///
    /// It does not hold that the socket of the session is never cloned, though on Windows a
    /// process that the session starts inherits a socket that `try_clone` made: no hook outlives
    /// its session for such a clone to stay open in, and the hook would have to leave a process of
    /// its own behind, which no program of the kit does without a shell. Clippy refuses
    /// `try_clone` of a socket in every crate of the workspace, which holds that rule on every
    /// system.
    #[test]
    fn a_play_over_while_a_command_hook_runs_ends_the_session_and_its_connection() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (61_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        // The server that the hook asks takes its connection and answers nothing, so that the
        // hook runs until the test lets it go.
        let asked = Serving::new();
        let hook = command_text(&[
            the_program().display().to_string(),
            "shim".into(),
            "hook".into(),
            "--to".into(),
            asked.address().to_string_lossy().into_owned(),
        ]);
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(
                &folder,
                &[
                    (CONDUCTOR, conductor.address()),
                    (HOOK_COMMAND, hook.into()),
                    (HOOK_WAIT_MS, WAIT.as_millis().to_string().into()),
                ],
            ),
        );
        let mut led = conductor.accept();
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 1
            },
            "the session did not ask for its first place"
        );
        led.grant(&Grant::Go { turn_of: 1 });
        let held = asked.accept("the connection of the command hook to its server");
        // The hook runs, and the session waits for its answer. The play is over now.
        led.grant(&Grant::End);
        led.ended(
            "the session did not end as its play was over, or a process that it started holds its connection: look at the end of the session in Conductor::connect in crates/hive-testkit/src/fake/program.rs and at Commands::end in carry.rs",
        );
        drop(held);
        let (lines, exit) = process.rest();
        assert_eq!(
            (lines, exit),
            (Vec::<String>::new(), 0),
            "the session whose play was over as its hook ran did not end with 0 before it said its start on the stream"
        );
    }

    /// How long a test waits for what ends with a session, where a hook that outlived the session
    /// would end by itself only after the wait of its shim, 60 s: the end of the output of the
    /// session, and the end of the hook. Far longer than an end takes, and far shorter than that
    /// wait, so that a hook that outlives its session fails the test before it ends by itself.
    const WITH_ITS_SESSION: Duration = Duration::from_secs(20);

    /// A hook that still runs as its session ends ends with the session, so that a reader of the
    /// output of the session reads it to its end without a wait for the hook. A process that the
    /// session starts inherits what of the session can be inherited, and on Windows that is the
    /// standard output of the session: a hook that ran on would hold it open. The session says its
    /// start on a command hook, a shim whose server answers nothing, and its play is over while it
    /// waits for the answer. The end of the hook shows as the end of its connection to its server.
    /// Nothing comes on the output of the session after its end either: a session that went on
    /// past its hook as the hook ended would say its start on the stream whenever it got there
    /// before its process ended, which a run shows now and then.
    #[test]
    fn reading_the_output_of_a_session_does_not_wait_for_a_hook_that_outlives_it() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (61_000, Step::End { exit: 0 }),
        ]);
        let folder = harness(&scratch, &script);
        let asked = Serving::new();
        let hook = command_text(&[
            the_program().display().to_string(),
            "shim".into(),
            "hook".into(),
            "--to".into(),
            asked.address().to_string_lossy().into_owned(),
        ]);
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(
                &folder,
                &[
                    (CONDUCTOR, conductor.address()),
                    (HOOK_COMMAND, hook.into()),
                    (HOOK_WAIT_MS, WAIT.as_millis().to_string().into()),
                ],
            ),
        );
        let mut led = conductor.accept();
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 1
            },
            "the session did not ask for its first place"
        );
        led.grant(&Grant::Go { turn_of: 1 });
        let mut held = asked.accept("the connection of the command hook to its server");
        led.grant(&Grant::End);
        let ended = process.rest_within(WITH_ITS_SESSION);
        assert_eq!(
            ended,
            (Vec::<String>::new(), 0),
            "the session whose play was over as its hook ran did not end with 0 before it said its start on the stream: look at the end of the session in Conductor::connect in crates/hive-testkit/src/fake/program.rs, which holds the standard output before it ends the hook"
        );
        held.set_read_timeout(Some(WITH_ITS_SESSION))
            .unwrap_or_else(|error| panic!("the connection of the hook: {error}"));
        let mut request = Vec::new();
        match held.read_to_end(&mut request) {
            Ok(_) => {}
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted
                ) => {}
            Err(error) => panic!(
                "the hook still ran {WITH_ITS_SESSION:?} after its session ended, since its connection to its server did not end: {error}: look at Commands in crates/hive-testkit/src/fake/carry.rs and at Conductor::connect in program.rs"
            ),
        }
    }

    /// The length of a line far past what the pipe of a standard output holds on any of the three
    /// systems, which hold some KiB up to 64 KiB.
    const PAST_ANY_PIPE: usize = 4 * 1024 * 1024;

    /// Starts a session of `folder` under `conductor`, with these variables besides, whose script
    /// says its start and then a prompt of [`PAST_ANY_PIPE`] bytes, each at a place of its own. It
    /// plays the first place, grants the place of the prompt, and reads the line of the start and
    /// the first bytes of the line of the prompt on a thread of its own: the session then waits in
    /// the write of that line, which the pipe does not hold, as long as no one reads on. It gives
    /// the process, the connection of the session to its conductor, and the standard output,
    /// unread after those bytes.
    fn waiting_in_a_write(
        folder: &Folder,
        conductor: &Conducting,
        besides: &[(&'static str, OsString)],
    ) -> (Process, Led, BufReader<ChildStdout>) {
        let mut given = vec![(CONDUCTOR, conductor.address())];
        given.extend(besides.iter().cloned());
        let (process, output) = Process::start_with_output_taken(&STARTED, &vars(folder, &given));
        let mut led = conductor.accept();
        led.place(SESSION, 1);
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 2
            },
            "the session did not ask for the place of its prompt"
        );
        led.grant(&Grant::Go { turn_of: 2 });
        // Read on a thread of its own, which gives the output back, unread after them.
        let (sender, begun) = mpsc::channel();
        thread::spawn(move || {
            let mut output = BufReader::new(output);
            let mut start = Vec::new();
            let read = output
                .read_until(b'\n', &mut start)
                .is_ok_and(|read| read > 0)
                && output.fill_buf().is_ok_and(|bytes| !bytes.is_empty());
            let _ = sender.send((read, output));
        });
        let (read, unread) = begun.recv_timeout(WAIT).unwrap_or_else(|_| {
            panic!("the session did not begin the line of its prompt within {WAIT:?}")
        });
        assert!(
            read,
            "the standard output of the session ended before the line of its prompt"
        );
        (process, led, unread)
    }

    /// The script of a session that says its start, then a prompt that the pipe of a standard
    /// output does not hold, and its end a minute later.
    fn a_prompt_past_any_pipe() -> Script {
        script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "x".repeat(PAST_ANY_PIPE),
                    nobody: false,
                },
            ),
            (61_000, Step::End { exit: 0 }),
        ])
    }

    /// A session whose standard output a reader holds open and does not read ends as soon as its
    /// play is over, with 0, and leaves no line under `running/`. The session waits in the write of
    /// its prompt ([`waiting_in_a_write`]) and so holds its standard output, which the end of the
    /// session waits for a second at the most (`END_WAIT` in program.rs). The test knows that the
    /// session writes that line as the play ends, and reads nothing after its first bytes.
    #[test]
    fn a_session_whose_output_is_not_read_ends_when_its_play_is_over() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &a_prompt_past_any_pipe());
        let conductor = Conducting::new();
        let (mut process, mut led, _unread) = waiting_in_a_write(&folder, &conductor, &[]);
        led.grant(&Grant::End);
        let exit = process.ended_within(WITH_ITS_SESSION);
        assert_eq!(
            exit, 0,
            "the session whose play was over as it wrote a line that no one reads ended with {exit}"
        );
        assert!(
            folder.running().is_empty(),
            "the session that its conductor ended left its line under running/"
        );
    }

    /// The end wait that a test gives a session whose standard output stays held to its end
    /// ([`END_WAIT_MS`]), so that the end waits it out: far past what a thread of the end takes to
    /// say why on a loaded machine, and far within [`WITH_ITS_SESSION`], within which the test
    /// waits for the end.
    const HELD_TO_THE_END: Duration = Duration::from_secs(5);

    /// A session whose standard output a reader holds open and does not read says on its standard
    /// error that its conductor is gone, where its connection to its conductor ends, and ends with
    /// 4 within its end wait, its output still held. The session waits in the write of its prompt
    /// ([`waiting_in_a_write`]) and so holds its standard output, and the end of the session waits
    /// for that output for the whole of its end wait, [`HELD_TO_THE_END`]: the end says why on a
    /// thread of its own beside it. Said behind the wait for the output, it would never be said,
    /// and the session would end after its end wait with nothing on its standard error.
    #[test]
    fn a_session_whose_output_is_not_read_says_that_its_conductor_is_gone() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &a_prompt_past_any_pipe());
        let conductor = Conducting::new();
        let (mut process, led, _unread) = waiting_in_a_write(
            &folder,
            &conductor,
            &[(END_WAIT_MS, HELD_TO_THE_END.as_millis().to_string().into())],
        );
        drop(led);
        assert_eq!(
            process.error_line_or_end(),
            Some(format!(
                "hive-fake-harness: the conductor is gone, and {SESSION} ends\n"
            )),
            "the session whose conductor's connection ended as it waited in a write that no one reads did not say so on its standard error: look at held_at_the_end in crates/hive-testkit/src/fake/program.rs, which says why on a thread beside the one that holds the output"
        );
        let exit = process.ended_within(WITH_ITS_SESSION);
        assert_eq!(
            exit, 4,
            "the session whose conductor's connection ended as it waited in a write that no one reads ended with {exit}"
        );
        assert!(
            folder.running().is_empty(),
            "the session whose conductor is gone left its line under running/"
        );
    }

    /// The end wait that a test gives a session ([`END_WAIT_MS`]) whose end it holds for a step of
    /// its own: far past what that step takes, a thread of the test held on a loaded machine among
    /// it, so that the session waits there for the test whatever the load.
    const PAST_ANY_LOAD: Duration = Duration::from_secs(30);

    /// The script of a session whose last step is a prompt that the pipe of a standard output does
    /// not hold: it says its start, and then that prompt, and runs out after it, with 0.
    fn a_last_prompt_past_any_pipe() -> Script {
        script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "x".repeat(PAST_ANY_PIPE),
                    nobody: false,
                },
            ),
        ])
    }

    /// A session whose last step cannot be written ends with 1, in place of the code of its
    /// script, where its conductor ends it: the thread that hears the conductor reads the code
    /// after its wait for the standard output, which the write of that step holds. The script is
    /// [`a_last_prompt_past_any_pipe`], and the session waits in the write of its prompt. Then the
    /// play is over, and the test waits until the line under `running/` is gone: the thread that
    /// hears the conductor ended the process there, and waits for the standard output within the
    /// end wait that the test gives the session, [`PAST_ANY_LOAD`]. The test then closes the
    /// output, the write fails, and the session keeps 1, which the thread reads after its wait.
    ///
    /// No test holds the lock of the standard output that the last step takes for every write of
    /// its own and its count (`Session::place` in program.rs): without it, the write still holds
    /// the output, and the failure is kept a few calls after the write lets the output go, a window
    /// that no test can make sure of.
    #[test]
    fn a_last_step_that_cannot_be_written_ends_the_session_with_1_where_its_conductor_ends_it() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &a_last_prompt_past_any_pipe());
        let conductor = Conducting::new();
        let (mut process, mut led, unread) = waiting_in_a_write(
            &folder,
            &conductor,
            &[(END_WAIT_MS, PAST_ANY_LOAD.as_millis().to_string().into())],
        );
        led.grant(&Grant::End);
        assert!(
            until(WAIT, LOOKED_AGAIN, || folder
                .running()
                .is_empty()
                .then_some(()))
            .is_some(),
            "the session did not remove its line under running/ within {WAIT:?} after its play was over"
        );
        drop(unread);
        let exit = process.ended_within(WITH_ITS_SESSION);
        assert_eq!(
            exit, 1,
            "the session whose last step could not be written as its play ended, with a script that runs out with 0, ended with {exit}: look at Running::unwritten, and at the end of the session in Conductor::connect, which reads the code after its wait for the standard output, in crates/hive-testkit/src/fake/program.rs"
        );
    }

    /// A session whose last step cannot be written ends with 1, in place of the code of its
    /// script, where its main thread ends it. The script is [`a_last_prompt_past_any_pipe`], and
    /// the reader of the standard output of the session closes it before the place of the prompt,
    /// so that the write of the prompt fails. The prompt is past any pipe, so that the write waits
    /// in a full pipe until the last copy of the output is closed, and fails then: on Linux a
    /// process that another test starts holds a copy of every pipe of the test process until it
    /// runs its program, and a shorter prompt would go into the pipe while such a copy is open.
    /// The session then ends inside that place, by its main thread: its connection to its
    /// conductor ends with nothing said of the place, while the conductor, which says nothing
    /// more, holds it open. The session says on its standard error what could not be written.
    #[test]
    fn a_last_step_that_cannot_be_written_ends_the_session_with_1_where_its_main_thread_ends_it() {
        let scratch = Scratch::new();
        let folder = harness(&scratch, &a_last_prompt_past_any_pipe());
        let conductor = Conducting::new();
        let (mut process, output) = Process::start_with_output_taken(
            &STARTED,
            &vars(&folder, &[(CONDUCTOR, conductor.address())]),
        );
        let mut led = conductor.accept();
        led.place(SESSION, 1);
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 2
            },
            "the session did not ask for the place of its last step"
        );
        drop(output);
        led.grant(&Grant::Go { turn_of: 2 });
        led.ended(
            "the session whose last step could not be written did not end inside that place: look at Session::place in crates/hive-testkit/src/fake/program.rs",
        );
        let exit = process.ended_within(WITH_ITS_SESSION);
        assert_eq!(
            exit, 1,
            "the session whose last step could not be written, with a script that runs out with 0, ended with {exit} where its main thread ended it: look at the failure of a carry in Session::place in crates/hive-testkit/src/fake/program.rs"
        );
        let said = process.error_line();
        assert!(
            said.starts_with("hive-fake-harness: Stream could not be written: "),
            "the session did not say why it ended: {said:?}"
        );
    }

    /// The end wait of a session is what its variable says, in milliseconds, and none where the
    /// variable is not set, so that the program waits its own second. A variable that holds no
    /// count of milliseconds is refused, as the wait of a hook is.
    #[test]
    fn the_end_wait_of_a_session_is_what_its_variable_says() {
        fn given(text: &'static str) -> impl Fn(&str) -> Option<String> {
            move |name| (name == END_WAIT_MS).then(|| text.to_owned())
        }
        assert_eq!(
            end_wait(&given("30000")),
            Ok(Some(Duration::from_secs(30))),
            "the end wait of 30000 ms was not read: look at end_wait in crates/hive-testkit/src/fake/args.rs"
        );
        assert_eq!(
            end_wait(&|_| None),
            Ok(None),
            "an end wait was read where its variable is not set"
        );
        assert_eq!(
            end_wait(&given("a second")),
            Err(format!(
                "{END_WAIT_MS} holds no count of milliseconds: `a second`"
            )),
            "an end wait that holds no count of milliseconds was not refused"
        );
    }

    /// How often the test looks at the journal again while it waits for a line of it.
    const LOOKED_AGAIN: Duration = Duration::from_millis(5);

    /// A steer followed at once by a stop reaches the session in that order, and the steer plays
    /// first: the session takes one line of its standard input at a time, where it waits, and plays
    /// to its next wait before it takes the next. Both lines are sent, and the standard input
    /// ended, while the session plays its first place, as the installed harness in a folder sends
    /// them when an adapter steers and then stops the session. The hook of the start holds its
    /// answer until the journal shows that the process read both, so that on every system both
    /// wait for the session as it comes out of its first place, where it waits for nothing.
    ///
    /// The script waits for the follow-up and then for the stop, and plays on to its end after
    /// both. The count of the session under `said/` shows how far it went. A session that took
    /// every line that came before its next place, or every line that came while it waited for
    /// the grant of that place, would take the stop where no step awaits one, and end at once, at
    /// the wait for the follow-up (the count 2). One that dropped the stop would end at the wait
    /// for the stop as its standard input ends (the count 3). Only one that takes the steer and
    /// then the stop, each at its wait, plays every step.
    #[test]
    fn a_steer_followed_at_once_by_a_stop_plays_the_steer_first() {
        let scratch = Scratch::new();
        let script = script(vec![
            (0, Step::Start { resumed_from: None }),
            (
                0,
                Step::Prompt {
                    text: "Deliver the ticket.".into(),
                    nobody: false,
                },
            ),
            (1000, Step::Await(Awaited::FollowUp)),
            (2000, Step::Await(Awaited::Stop)),
            (3000, Step::End { exit: 0 }),
        ]);
        let every_step = u64::try_from(script.steps.len()).unwrap_or(u64::MAX);
        let folder = harness(&scratch, &script);
        let (asking, asked) = mpsc::channel();
        let (opening, held) = mpsc::channel::<Vec<u8>>();
        let (asking, held) = (Mutex::new(asking), Mutex::new(held));
        let catcher = Catcher::start(move |one| {
            let line: Line = serde_json::from_slice(&one.bytes).ok()?;
            if !matches!(line.step, Step::Start { .. }) {
                return Some(Reply::GoOn.bytes());
            }
            let _ = asking.lock().map(|asking| asking.send(()));
            held.lock().ok()?.recv_timeout(WAIT).ok()
        })
        .unwrap_or_else(|error| panic!("the catcher did not start: {error}"));
        // Dropped before the catcher, so that a failing test never leaves the catcher waiting.
        let gate = opening;
        let conductor = Conducting::new();
        let mut process = Process::start(
            &STARTED,
            &vars(
                &folder,
                &[
                    (CONDUCTOR, conductor.address()),
                    (HOOK_HTTP, catcher.address().to_string().into()),
                ],
            ),
        );
        let mut led = conductor.accept();
        assert_eq!(
            led.heard(),
            Ask::Ready {
                session: SESSION.into(),
                turn_of: 1
            },
            "the session did not ask for its first place first: look at Session::granted in crates/hive-testkit/src/fake/program.rs"
        );
        led.grant(&Grant::Go { turn_of: 1 });
        asked
            .recv_timeout(WAIT)
            .unwrap_or_else(|_| panic!("the hook of the start did not come within {WAIT:?}"));
        let steer = native::input_of(&Came::FollowUp("Go on.".into()));
        let stop = native::input_of(&Came::Stop);
        process.send(&steer);
        process.send(&stop);
        process.close();
        let sent = [
            reached(
                SESSION,
                Some("1.0.0"),
                &what_of(&STARTED.map(str::to_owned)),
            ),
            reached(SESSION, Some("1.0.0"), &steer),
            reached(SESSION, Some("1.0.0"), &stop),
        ];
        let journal = until(WAIT, LOOKED_AGAIN, || {
            let journal = folder.reached();
            (journal.len() >= sent.len()).then_some(journal)
        })
        .unwrap_or_else(|| folder.reached());
        assert_eq!(
            journal, sent,
            "the process did not read the steer and the stop while the hook of its start waited, within {WAIT:?}, or its journal holds others than the start, the steer and the stop, in that order: look at read_input in crates/hive-testkit/src/fake/program.rs"
        );
        gate.send(Reply::GoOn.bytes())
            .unwrap_or_else(|error| panic!("the answer did not reach the catcher: {error}"));
        led.grant_each();
        let (_, code) = process.rest();
        assert_eq!(
            code, 0,
            "the session that played to its step end with the exit code 0 ended with {code}"
        );
        let said = folder.installed().said(SESSION);
        assert_eq!(
            said, every_step,
            "the session ended at the count {said}, where it was to take the steer at its wait at the count 2, say it, take the stop at its wait at the count 3 and play on to its end, the count {every_step}: at 2 the stop came to the engine before the steer, at 3 the stop was dropped. Look at Session::play and Session::granted in crates/hive-testkit/src/fake/program.rs, and at Native::takes in native.rs"
        );
        assert!(
            folder.running().is_empty(),
            "the session that played to its end left its line under running/"
        );
    }

    /// A shim whose server gives no answer ends with 1 and says why on its standard error once:
    /// where it sent the hook, and what the client of the kit says the server did.
    #[test]
    fn a_shim_that_gets_no_answer_says_why_once() {
        let server = Serving::new();
        let address = server.address().to_string_lossy().into_owned();
        let mut shim = Process::start(&["shim", "hook", "--to", address.as_str()], &[]);
        shim.close();
        // The server takes the connection and closes it, unanswered.
        drop(server.accept("the connection of the shim"));
        let said = shim.error_line();
        let ended = shim.rest();
        assert_eq!(
            ended,
            (Vec::<String>::new(), 1),
            "the shim whose server gave no answer did not end with 1 and print nothing"
        );
        assert!(
            said.starts_with(&format!(
                "hive-fake-harness: the shim sent /hook/command to {address}: "
            )) && said.matches("no answer").count() == 1,
            "the shim did not say once where it sent the hook and that the server gave no answer: {said:?}: look at shim in crates/hive-testkit/src/fake/program.rs"
        );
    }

    /// The program is found by its variable, by the variables of cargo and nextest, and beside the
    /// test, in the folders of either layout of cargo, where no source changed after it; else it
    /// is built into the target folder of the test, and a build that fails names its command. The
    /// program that a test gets runs.
    #[test]
    fn the_program_is_found_or_the_test_fails_with_the_command() {
        let scratch = Scratch::new();
        let workspace = scratch.path().join("work space");
        let source = workspace.join("crates").join("core").join("lib.rs");
        let manifest = workspace.join("Cargo.toml");
        let target = scratch.path().join("tar get");
        let beside = target.join("debug").join(file());
        let exe = format!("tests{}", std::env::consts::EXE_SUFFIX);
        let layouts = [
            target.join("debug").join("deps").join(&exe),
            target
                .join("debug")
                .join("build")
                .join("hive-testkit")
                .join("0123")
                .join("out")
                .join(&exe),
        ];
        for path in layouts.iter().chain([&source, &manifest, &beside]) {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)
                    .unwrap_or_else(|error| panic!("{}: {error}", parent.display()));
            }
            fs::write(path, "").unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        }
        fs::write(target.join("CACHEDIR.TAG"), "")
            .unwrap_or_else(|error| panic!("the tag of the target folder: {error}"));
        let at = |path: &Path, hours: u64| {
            let time = SystemTime::UNIX_EPOCH
                + Duration::from_millis(START_MS.unsigned_abs())
                + Duration::from_secs(hours * 3600);
            fs::OpenOptions::new()
                .write(true)
                .open(path)
                .and_then(|file| file.set_modified(time))
                .unwrap_or_else(|error| panic!("the time of {}: {error}", path.display()));
        };
        at(&source, 0);
        at(&manifest, 0);
        at(&beside, 1);
        let built = scratch.path().join("built");
        let build = |given: &Path| {
            if given == target.as_path() {
                Ok(built.clone())
            } else {
                Err(format!("the build was given {}", given.display()))
            }
        };
        let none = |_: &str| -> Option<OsString> { None };
        let named = |value: &Path| {
            let value = value.as_os_str().to_owned();
            move |name: &str| (name == PROGRAM_VAR).then(|| value.clone())
        };
        let by_cargo = |name: &'static str| {
            let value = beside.as_os_str().to_owned();
            move |asked: &str| (asked == name).then(|| value.clone())
        };
        let [old, new] = &layouts;
        assert_eq!(
            find(&named(&source), Some(new), &workspace, &build),
            Ok(source.clone()),
            "the program that its variable names was not taken"
        );
        assert!(
            matches!(find(&named(&scratch.path().join("gone")), Some(new), &workspace, &build), Err(NotBuilt(why)) if why.contains(PROGRAM_VAR)),
            "a variable that names no file did not fail with its name"
        );
        for name in [
            "CARGO_BIN_EXE_hive-fake-harness",
            "NEXTEST_BIN_EXE_hive-fake-harness",
            "NEXTEST_BIN_EXE_hive_fake_harness",
        ] {
            assert_eq!(
                find(&by_cargo(name), None, &workspace, &build),
                Ok(beside.clone()),
                "the program that {name} names was not taken"
            );
        }
        for exe in [old, new] {
            assert_eq!(
                find(&none, Some(exe), &workspace, &build),
                Ok(beside.clone()),
                "the program beside the test {}, as new as the sources, was not taken",
                exe.display()
            );
        }
        for changed in [&source, &manifest] {
            at(changed, 2);
            for exe in [old, new] {
                assert_eq!(
                    find(&none, Some(exe), &workspace, &build),
                    Ok(built.clone()),
                    "a program beside the test {} that is older than {} was taken, or the build was not given the target folder of the test",
                    exe.display(),
                    changed.display()
                );
            }
            at(changed, 0);
        }
        let failed = build_with_no_cargo(&target);
        for part in [
            "build --offline --locked -p hive-testkit --bin hive-fake-harness --manifest-path",
            &target.join(PROGRAM).display().to_string(),
            "did not start",
        ] {
            assert!(
                failed.contains(part),
                "a build that fails does not name `{part}`: {failed}"
            );
        }
        assert_eq!(
            played(&["--version"], &[], &[]),
            (vec!["hive-fake\n".to_owned()], 0),
            "the program that the test got does not run"
        );
    }

    /// The wait that [`a_build_that_does_not_end_is_ended_within_its_wait`] gives its build: short,
    /// since the test waits it out.
    const BUILD_TEST_WAIT: Duration = Duration::from_secs(1);

    /// A build of the program that does not end is ended at the end of its wait, with what it
    /// started, and fails with its wait and with the command that builds the program, where a read
    /// of its output to the end, as the build once was, waits for as long as it runs. A helper
    /// that ignores its input and stays until its test lets it go stands for cargo.
    #[test]
    fn a_build_that_does_not_end_is_ended_within_its_wait() {
        let scratch = Scratch::new();
        let own = scratch.path().join(PROGRAM);
        let mut leashes = Leashes::new();
        let cargo = helper_program("stays", leashes.at());
        let (tell, told) = mpsc::channel();
        let building = {
            let own = own.clone();
            thread::spawn(move || {
                let _ = tell.send(build_with(cargo, &own, BUILD_TEST_WAIT));
            })
        };
        leashes.take(1);
        let bound = BUILD_TEST_WAIT + KILLED_WAIT + LEASH_WAIT;
        let built = told.recv_timeout(bound).unwrap_or_else(|why| {
            panic!(
                "the build did not return within {bound:?}, its wait of {BUILD_TEST_WAIT:?} and the bounds of its end ({why})"
            )
        });
        building.join().expect("the thread of the build");
        match built {
            Err(why) => assert!(
                why.contains(&format!("it did not end within {BUILD_TEST_WAIT:?}")),
                "a build that does not end did not fail with its wait: {why}"
            ),
            Ok(path) => panic!(
                "a build that does not end gave the program {}",
                path.display()
            ),
        }
        assert!(
            own.join(BUILD_ERR).is_file(),
            "the build wrote its standard error into no file of its target folder"
        );
        leashes.all_gone("the end of the build at its wait");
    }

    /// The build of the program in a test is bound to [`BUILD_WAIT`] where nextest runs the test,
    /// which it stops after three minutes, and to a long bound where it does not, as under a
    /// plain `cargo test`, so that a run without the program builds it as long as that takes.
    #[test]
    fn the_build_is_bound_under_nextest_and_takes_its_time_outside_it() {
        let nextest = |name: &str| (name == NEXTEST_RUN).then(|| OsString::from("a-run"));
        assert_eq!(
            build_wait_of(&nextest),
            BUILD_WAIT,
            "where nextest runs the test, the build is bound to BUILD_WAIT, under the three minutes after which nextest stops it"
        );
        assert_eq!(
            build_wait_of(&|_| None),
            BUILD_WAIT_OUTSIDE_NEXTEST,
            "where nextest does not run the test, the build has the long bound"
        );
        assert!(
            BUILD_WAIT < Duration::from_secs(180)
                && BUILD_WAIT_OUTSIDE_NEXTEST >= Duration::from_secs(30 * 60),
            "the bound under nextest, {BUILD_WAIT:?}, is under its stop of three minutes, and the bound outside it, {BUILD_WAIT_OUTSIDE_NEXTEST:?}, is half an hour or more"
        );
    }

    /// The error of a build with a cargo that is not there.
    fn build_with_no_cargo(target: &Path) -> String {
        build(OsStr::new("no-cargo-of-the-test"), target)
            .err()
            .unwrap_or_else(|| panic!("a build with no cargo built"))
    }
}
