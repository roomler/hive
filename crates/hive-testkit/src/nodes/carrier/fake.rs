//! The fake carrier: the program `hive-fake-carrier`, which answers in the words, the JSON and the
//! exit codes of Roomler's command line, and runs each command on this computer.
//!
//! ```text
//! hive-fake-carrier devices [--org <org>] [--page <n>] [--per-page <n>] --json
//! hive-fake-carrier exec <name> [--shell <shell>] [--timeout <seconds>] [--json] -- <words>...
//! hive-fake-carrier words <word>...
//! ```
//!
//! It takes its world from the folder that `HIVE_FAKE_CARRIER` names:
//!
//! | File | Holds |
//! |---|---|
//! | `devices.json` | the devices, in the form of Roomler's `items`. A name is found without case, as Roomler finds it |
//! | `faults.json` | `{"at_once":4,"planned":[{"node","count","fault"}]}`: how many commands a node runs at once before it is busy, and the failures to play: for a node and the count of its command, from 1, one [`Fault`]. A fault of the node `""` is for the count of the lists of the nodes |
//! | `journal.jsonl` | written by the fake: one line for each call that it got, with its verb, its node, its shell, its limit, its words after `--` as they came and what it answered ([`Got`]), so that a test holds what reached the node |
//! | `running/` | written by the fake: a file for each command that runs, one of the `at_once` places of its node |
//!
//! **A command runs here.** It joins the words after `--` with spaces, as Roomler does, and gives
//! the line to the shell that `--shell` names, as Roomler's service does: `powershell` is
//! `powershell -NoProfile -NonInteractive -NoLogo -Command`, with the line after the words that
//! switch its output to UTF-8 on Windows, or `pwsh` with the same words where `powershell` is not
//! on this computer, as on the runners of macOS and Linux; `sh` is `sh -c`. It ends the command and
//! every process that it started at `--timeout` through the process layer of the kit, keeps 256
//! KiB of each output with `truncated` past it, as Roomler does by default, and answers. So a test
//! of the runner holds the quoting of each shell for real, on every system that has the shell. A
//! node with `is_online` false answers that it is offline, and a node that runs `at_once` commands
//! answers that it is busy, before the command runs.
//!
//! **A fault** is played in the place of the command, or around it:
//!
//! | Fault | Answers |
//! |---|---|
//! | `no_service` | no JSON, the words of Roomler where its service is not running, the code 1 |
//! | `offline` | `error` that the node is offline, the code 1 |
//! | `busy` | `error` that the node is busy, the code 1 |
//! | `refused` | `error` of a gate that is off, the code 1 |
//! | `timed_out` | runs the command and answers `error` that it timed out at its limit |
//! | `stall` | answers nothing until it is ended |
//! | `garbled` | a line that is no JSON, the code 0 |
//! | `truncate` | runs the command and cuts its output at 1 KiB, with `truncated` |
//!
//! The words of each answer are those of [`super::roomler::WORDS`], so that the fake and the reader
//! of the real answers cannot part.
//!
//! **`words`** prints each word that it got, in the hex of its UTF-8, one on a line: the small
//! program of the test of the quoting, whose output no code page of a console changes.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::bounded;
use super::roomler::{Roomler, WORDS};
use crate::runner::process::Deadline;

/// The variable that names the world of the fake.
pub const WORLD_VAR: &str = "HIVE_FAKE_CARRIER";

/// The name of the program.
pub const PROGRAM: &str = "hive-fake-carrier";

/// The variable that names the program, for a test that built it elsewhere, as
/// `HIVE_FAKE_HARNESS` names the fake harness.
pub const PROGRAM_VAR: &str = "HIVE_FAKE_CARRIER_PROGRAM";

/// How many commands a node runs at once where the world does not say: Roomler's own.
pub const AT_ONCE: u32 = 4;

/// The output of a command that the fake keeps, of each of its outputs: Roomler's default.
pub const OUTPUT_MOST: usize = 256 * 1024;

/// The output that the fault `truncate` keeps.
pub const TRUNCATE_AT: usize = 1024;

/// The longest limit of one command that Roomler takes, in seconds.
pub const TIMEOUT_MOST_S: u64 = 300;

/// The limit of a command that names none, in seconds: Roomler's own.
pub const TIMEOUT_DEFAULT_S: u64 = 30;

/// The words with which Roomler's service on Windows has PowerShell write its output in UTF-8.
pub const UTF8_PREFIX: &str = "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; ";

/// The text of a line of the fake that is no JSON, for the fault `garbled`.
pub const GARBLED: &str = "{\"node\": unterminated";

/// One failure that the fake plays.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fault {
    /// See the module doc.
    NoService,
    /// See the module doc.
    Offline,
    /// See the module doc.
    Busy,
    /// See the module doc.
    Refused,
    /// See the module doc.
    TimedOut,
    /// See the module doc.
    Stall,
    /// See the module doc.
    Garbled,
    /// See the module doc.
    Truncate,
}

impl Fault {
    /// Every fault.
    pub const ALL: [Fault; 8] = [
        Fault::NoService,
        Fault::Offline,
        Fault::Busy,
        Fault::Refused,
        Fault::TimedOut,
        Fault::Stall,
        Fault::Garbled,
        Fault::Truncate,
    ];

    /// Its name, as `faults.json` and the journal write it.
    pub const fn name(self) -> &'static str {
        match self {
            Fault::NoService => "no_service",
            Fault::Offline => "offline",
            Fault::Busy => "busy",
            Fault::Refused => "refused",
            Fault::TimedOut => "timed_out",
            Fault::Stall => "stall",
            Fault::Garbled => "garbled",
            Fault::Truncate => "truncate",
        }
    }

    /// The words of [`WORDS`] that it answers with, where it answers with a failure of its own.
    pub fn words(self) -> Option<&'static str> {
        let name = match self {
            Fault::NoService => "no_service",
            Fault::Offline => "offline",
            Fault::Busy => "busy",
            Fault::Refused => "refused",
            Fault::TimedOut => "timed_out",
            Fault::Stall | Fault::Garbled | Fault::Truncate => return None,
        };
        WORDS
            .iter()
            .find(|(_, failure)| *failure == name)
            .map(|(words, _)| *words)
    }
}

/// A fault for the `count`th command of a node.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Planned {
    /// The node, or `""` for the lists of the nodes.
    pub node: String,
    /// The command, from 1.
    pub count: u32,
    /// The fault.
    pub fault: Fault,
}

/// One line of the journal.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Got {
    /// `exec` or `devices`.
    pub verb: String,
    /// The node, as the call named it, or `""` for a list of the nodes.
    pub node: String,
    /// The shell.
    pub shell: String,
    /// The limit, in seconds.
    pub timeout: u64,
    /// The words after `--`, as they came, or the words of a list.
    pub words: Vec<String>,
    /// What the fake answered: `ran`, or the name of the failure that it played (`busy` where the
    /// node already ran `at_once` commands, `offline` where it is not online, `unknown` where no
    /// device has the name).
    pub answer: String,
}

/// The world of the fake: a folder that a test makes.
#[derive(Clone, Debug)]
pub struct World {
    folder: PathBuf,
}

/// The file of the devices.
const DEVICES: &str = "devices.json";
/// The file of the faults.
const FAULTS: &str = "faults.json";
/// The file of the journal.
const JOURNAL: &str = "journal.jsonl";
/// The folder of the places of the running commands.
const RUNNING: &str = "running";

/// `faults.json`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
struct Faults {
    #[serde(default = "at_once")]
    at_once: u32,
    #[serde(default)]
    planned: Vec<Planned>,
}

/// [`AT_ONCE`], for serde.
const fn at_once() -> u32 {
    AT_ONCE
}

impl World {
    /// A world in `folder`, with these devices (`items` of Roomler's form) and these faults.
    pub fn make(folder: &Path, devices: &Value, faults: &[Planned]) -> io::Result<Self> {
        fs::create_dir_all(folder.join(RUNNING))?;
        let world = World {
            folder: folder.to_path_buf(),
        };
        fs::write(folder.join(DEVICES), serde_json::to_vec_pretty(devices)?)?;
        world.write_faults(&Faults {
            at_once: AT_ONCE,
            planned: faults.to_vec(),
        })?;
        fs::write(folder.join(JOURNAL), b"")?;
        Ok(world)
    }

    /// Lets each node run `at_once` commands at once before it answers that it is busy.
    pub fn at_once(&self, at_once: u32) -> io::Result<()> {
        let mut faults = self.faults()?;
        faults.at_once = at_once;
        self.write_faults(&faults)
    }

    /// The folder, for [`WORLD_VAR`].
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The journal so far.
    pub fn journal(&self) -> io::Result<Vec<Got>> {
        fs::read_to_string(self.folder.join(JOURNAL))?
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| serde_json::from_str(line).map_err(io::Error::from))
            .collect()
    }

    /// Roomler's command line over the fake program in this world, with `limit` as its longest
    /// limit of one command.
    pub fn carrier(&self, limit: Duration) -> io::Result<Roomler> {
        Ok(Roomler {
            program: program()?,
            org: None,
            limit,
            vars: vec![(
                OsString::from(WORLD_VAR),
                self.folder.clone().into_os_string(),
            )],
        })
    }

    /// The faults of the world.
    fn faults(&self) -> io::Result<Faults> {
        Ok(serde_json::from_slice(&fs::read(
            self.folder.join(FAULTS),
        )?)?)
    }

    /// Writes the faults of the world.
    fn write_faults(&self, faults: &Faults) -> io::Result<()> {
        fs::write(self.folder.join(FAULTS), serde_json::to_vec_pretty(faults)?)
    }

    /// The devices of the world.
    fn devices(&self) -> io::Result<Vec<Value>> {
        let read: Value = serde_json::from_slice(&fs::read(self.folder.join(DEVICES))?)?;
        match read {
            Value::Array(items) => Ok(items),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{DEVICES} of the fake carrier holds no list"),
            )),
        }
    }

    /// Adds a line to the journal, in one write, which a file open to add takes whole.
    fn note(&self, got: &Got) -> io::Result<()> {
        let mut line = serde_json::to_vec(got)?;
        line.push(b'\n');
        fs::OpenOptions::new()
            .append(true)
            .open(self.folder.join(JOURNAL))?
            .write_all(&line)
    }

    /// Takes one of the places of a node, or none where all are taken: a file made only where it
    /// is not there, which no two programs make both.
    fn take_place(&self, node: &str, at_once: u32) -> io::Result<Option<PathBuf>> {
        let key: String = node
            .to_lowercase()
            .bytes()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        for place in 0..at_once {
            let file = self.folder.join(RUNNING).join(format!("{key}-{place}"));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&file)
            {
                Ok(_) => return Ok(Some(file)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Ok(None)
    }
}

/// Why a test did not find the program.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotBuilt(pub String);

/// The program of the fake: found beside the running test, or named by [`PROGRAM_VAR`], or built,
/// as `fake::args::program` finds the fake harness: the variable, the variables that cargo and
/// nextest set for the integration tests of this crate, beside the running test where it is as new
/// as the sources, and else built once with the cargo that runs the test into a target folder of
/// its own.
pub fn program() -> io::Result<PathBuf> {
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
        .map_err(|NotBuilt(why)| io::Error::new(io::ErrorKind::NotFound, why))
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
/// workspace and as its manifest and its lock file.
fn as_new_as_the_sources(program: &Path, workspace: &Path) -> bool {
    let made = |path: &Path| path.metadata().and_then(|meta| meta.modified()).ok();
    let Some(built) = made(program).filter(|_| program.is_file()) else {
        return false;
    };
    let mut files = vec![workspace.join("Cargo.toml"), workspace.join("Cargo.lock")];
    let mut folders = vec![workspace.join("crates")];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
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

/// Builds the program with this cargo into a target folder of its own under `target`, and gives
/// its path, or the command and why it did not build.
fn build(cargo: &OsStr, target: &Path) -> Result<PathBuf, String> {
    let own = target.join(PROGRAM);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let shown = format!(
        "CARGO_TARGET_DIR={} {} build --offline --locked -p hive-testkit --bin {PROGRAM} --manifest-path {}",
        own.display(),
        Path::new(cargo).display(),
        manifest.display()
    );
    let output = Command::new(cargo)
        .args(["build", "--offline", "--locked", "-p", "hive-testkit"])
        .args(["--bin", PROGRAM, "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", &own)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{shown}: it did not start: {error}"))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = said.lines().rev().take(20).collect();
        return Err(format!(
            "{shown}: it failed, {}:\n{}",
            output.status,
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        ));
    }
    let built = own.join("debug").join(file());
    if built.is_file() {
        Ok(built)
    } else {
        Err(format!("{shown}: it built no {}", built.display()))
    }
}

/// What the program prints and its exit code.
struct Answer {
    output: String,
    errors: String,
    code: i32,
}

impl Answer {
    /// A line of JSON on the standard output, and a code.
    fn json(value: &Value, code: i32) -> Self {
        Answer {
            output: format!("{value}\n"),
            errors: String::new(),
            code,
        }
    }

    /// Roomler's way of failing before any JSON: `Error: ` and its words on the standard error,
    /// and the code 1.
    fn error(words: &str) -> Self {
        Answer {
            output: String::new(),
            errors: format!("Error: {words}\n"),
            code: 1,
        }
    }

    /// A command line that Roomler's does not take: the code 2.
    fn usage(words: &str) -> Self {
        Answer {
            output: String::new(),
            errors: format!("error: {words}\n"),
            code: 2,
        }
    }
}

/// The program's `main`, with its words after its name: the exit code.
pub fn main(words: &[String]) -> i32 {
    let answer = match words.first().map(String::as_str) {
        Some("words") => Answer {
            output: words[1..]
                .iter()
                .map(|word| {
                    let hex: String = word.bytes().map(|byte| format!("{byte:02x}")).collect();
                    format!("{hex}\n")
                })
                .collect(),
            errors: String::new(),
            code: 0,
        },
        Some(verb @ ("devices" | "exec")) => match std::env::var_os(WORLD_VAR) {
            Some(folder) => {
                let world = World {
                    folder: PathBuf::from(folder),
                };
                if verb == "devices" {
                    devices(&world, &words[1..])
                } else {
                    exec(&world, &words[1..])
                }
            }
            None => Answer::usage(&format!("{WORLD_VAR} names no world of the fake carrier")),
        },
        _ => Answer::usage("the fake carrier takes `devices`, `exec` or `words`"),
    };
    let mut output = io::stdout().lock();
    let _ = output.write_all(answer.output.as_bytes());
    let _ = output.flush();
    let mut errors = io::stderr().lock();
    let _ = errors.write_all(answer.errors.as_bytes());
    let _ = errors.flush();
    answer.code
}

/// The value of an option, as `--page 2`.
fn option<'a>(words: &'a [String], name: &str) -> Result<Option<&'a str>, String> {
    match words.iter().position(|word| word == name) {
        None => Ok(None),
        Some(at) => words
            .get(at + 1)
            .map(|value| Some(value.as_str()))
            .ok_or_else(|| format!("{name} takes a value")),
    }
}

/// A number of an option, or `default`.
fn number(words: &[String], name: &str, default: u64) -> Result<u64, String> {
    option(words, name)?.map_or(Ok(default), |value| {
        value
            .parse()
            .map_err(|_| format!("{name} takes a number, not {value}"))
    })
}

/// `devices`: one page of the devices of the world.
fn devices(world: &World, words: &[String]) -> Answer {
    let known = ["--org", "--page", "--per-page", "--json"];
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        if !known.contains(&word.as_str()) {
            return Answer::usage(&format!("unexpected argument {word}"));
        }
        if word != "--json" {
            rest.next();
        }
    }
    let (org, page, per_page) = match page_of(words) {
        Ok(read) => read,
        Err(why) => return Answer::usage(&why),
    };
    let (Ok(items), Ok(faults), Ok(journal)) = (world.devices(), world.faults(), world.journal())
    else {
        return Answer::error("the world of the fake carrier does not read");
    };
    let count = 1 + journal.iter().filter(|got| got.verb == "devices").count();
    let fault = planned(&faults, "", count);
    let _ = world.note(&Got {
        verb: "devices".to_owned(),
        node: String::new(),
        shell: String::new(),
        timeout: 0,
        words: words.to_vec(),
        answer: fault.map_or("ran", Fault::name).to_owned(),
    });
    match fault {
        Some(Fault::Stall) => stall(),
        Some(Fault::Garbled) => {
            return Answer {
                output: format!("{GARBLED}\n"),
                errors: String::new(),
                code: 0,
            };
        }
        Some(fault) => {
            if let Some(words) = fault.words() {
                return Answer::error(words);
            }
        }
        None => {}
    }
    if !words.iter().any(|word| word == "--json") {
        return Answer::usage("the fake carrier lists the devices as JSON alone");
    }
    let total = items.len() as u64;
    let pages = total.div_ceil(per_page);
    let start = usize::try_from((page - 1).saturating_mul(per_page)).unwrap_or(usize::MAX);
    let shown: Vec<Value> = items
        .into_iter()
        .skip(start)
        .take(usize::try_from(per_page).unwrap_or(usize::MAX))
        .collect();
    let answer = json!({
        "org": org,
        "items": shown,
        "total": total,
        "page": page,
        "per_page": per_page,
        "total_pages": pages,
        "overlay": "ok",
        "acl_mode": "off",
    });
    Answer {
        output: format!(
            "{}\n",
            serde_json::to_string_pretty(&answer).unwrap_or_default()
        ),
        errors: String::new(),
        code: 0,
    }
}

/// The organisation, the page and the size of a page of `devices`.
fn page_of(words: &[String]) -> Result<(String, u64, u64), String> {
    Ok((
        option(words, "--org")?.unwrap_or("primary").to_owned(),
        number(words, "--page", 1)?.max(1),
        number(words, "--per-page", 50)?.clamp(1, 100),
    ))
}

/// The shell and the limit of `exec`.
fn shell_of(head: &[String]) -> Result<(String, u64), String> {
    Ok((
        option(head, "--shell")?.unwrap_or("").to_owned(),
        number(head, "--timeout", TIMEOUT_DEFAULT_S)?,
    ))
}

/// The fault planned for the `count`th call of `node`.
fn planned(faults: &Faults, node: &str, count: usize) -> Option<Fault> {
    faults
        .planned
        .iter()
        .find(|planned| {
            planned.node.eq_ignore_ascii_case(node)
                && usize::try_from(planned.count).is_ok_and(|planned| planned == count)
        })
        .map(|planned| planned.fault)
}

/// Answers nothing until the program is ended: it waits on nothing that comes.
fn stall() -> ! {
    loop {
        std::thread::park();
    }
}

/// The answer of a command that did not run, with Roomler's `error`.
fn refusal(node: &str, error: &str) -> Answer {
    Answer::json(
        &json!({
            "node": node,
            "exit_code": null,
            "stdout": "",
            "stderr": "",
            "truncated": false,
            "duration_ms": 0,
            "error": error,
        }),
        1,
    )
}

/// `exec`: runs one command of the world, or plays its fault.
fn exec(world: &World, words: &[String]) -> Answer {
    let Some(split) = words.iter().position(|word| word == "--") else {
        return Answer::usage("the command comes after `--`");
    };
    let (head, command) = (&words[..split], &words[split + 1..]);
    if command.is_empty() {
        return Answer::usage("the command after `--` is required");
    }
    let Some(node) = head.first().filter(|node| !node.starts_with('-')) else {
        return Answer::usage("exec takes a device first");
    };
    let mut rest = head[1..].iter();
    while let Some(word) = rest.next() {
        match word.as_str() {
            "--json" => {}
            "--shell" | "--timeout" => {
                rest.next();
            }
            other => return Answer::usage(&format!("unexpected argument {other}")),
        }
    }
    let (shell, timeout) = match shell_of(head) {
        Ok(read) => read,
        Err(why) => return Answer::usage(&why),
    };
    if timeout == 0 || timeout > TIMEOUT_MOST_S {
        return Answer::usage(&format!(
            "--timeout takes from 1 to {TIMEOUT_MOST_S} seconds, not {timeout}"
        ));
    }
    let json = head.iter().any(|word| word == "--json");
    let (Ok(items), Ok(faults), Ok(journal)) = (world.devices(), world.faults(), world.journal())
    else {
        return Answer::error("the world of the fake carrier does not read");
    };
    let count = 1 + journal
        .iter()
        .filter(|got| got.verb == "exec" && got.node.eq_ignore_ascii_case(node))
        .count();
    let named = |item: &&Value| {
        item.get("name")
            .and_then(Value::as_str)
            .is_some_and(|name| name.eq_ignore_ascii_case(node))
    };
    let device = items.iter().find(named);
    let fault = planned(&faults, node, count);
    let mut place = None;
    let answer = match (fault, device) {
        (Some(fault), _) => fault.name(),
        (None, None) => "unknown",
        (None, Some(device)) if device.get("is_online") != Some(&Value::Bool(true)) => "offline",
        (None, Some(_)) => match world.take_place(node, faults.at_once) {
            Ok(Some(taken)) => {
                place = Some(taken);
                "ran"
            }
            Ok(None) => "busy",
            Err(_) => return Answer::error("the fake carrier could not take a place of the node"),
        },
    };
    let got = Got {
        verb: "exec".to_owned(),
        node: node.clone(),
        shell: shell.clone(),
        timeout,
        words: command.to_vec(),
        answer: answer.to_owned(),
    };
    if world.note(&got).is_err() {
        return Answer::error("the fake carrier could not write its journal");
    }
    let line = command.join(" ");
    let answered = match answer {
        "ran" => run(node, &shell, &line, timeout, OUTPUT_MOST, false),
        "unknown" => refusal(node, &format!("no device named {node:?} in this org")),
        "stall" => stall(),
        "garbled" => Answer {
            output: format!("{GARBLED}\n"),
            errors: String::new(),
            code: 0,
        },
        "timed_out" => run(node, &shell, &line, timeout, OUTPUT_MOST, true),
        "truncate" => run(node, &shell, &line, timeout, TRUNCATE_AT, false),
        "no_service" => Answer::error(Fault::NoService.words().unwrap_or_default()),
        other => {
            let fault = Fault::ALL.into_iter().find(|fault| fault.name() == other);
            refusal(node, fault.and_then(Fault::words).unwrap_or(other))
        }
    };
    if let Some(place) = place {
        let _ = fs::remove_file(place);
    }
    if json {
        answered
    } else {
        // Roomler's plain form: the command's outputs as they were.
        match serde_json::from_str::<Value>(answered.output.trim()) {
            Ok(value) => Answer {
                output: value["stdout"].as_str().unwrap_or("").to_owned(),
                errors: format!(
                    "{}{}",
                    value["stderr"].as_str().unwrap_or(""),
                    value["error"]
                        .as_str()
                        .map(|error| format!("{node}: {error}\n"))
                        .unwrap_or_default()
                ),
                code: answered.code,
            },
            Err(_) => answered,
        }
    }
}

/// Whether a program is on the path of programs of this computer.
pub fn on_path(program: &str) -> bool {
    let file = format!("{program}{}", std::env::consts::EXE_SUFFIX);
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|folder| folder.join(&file).is_file()))
}

/// The program and the words that run `line` in the shell that Roomler's `--shell` names, here.
pub fn shell_command(shell: &str, line: &str) -> Result<Command, String> {
    let powershell = |program: &str| {
        let mut command = Command::new(program);
        let line = if cfg!(windows) {
            format!("{UTF8_PREFIX}{line}")
        } else {
            line.to_owned()
        };
        command
            .args(["-NoProfile", "-NonInteractive", "-NoLogo", "-Command"])
            .arg(line);
        command
    };
    match (shell, cfg!(windows)) {
        ("powershell", _) | ("" | "auto", true) => {
            Ok(powershell(if cfg!(windows) || on_path("powershell") {
                "powershell"
            } else {
                "pwsh"
            }))
        }
        ("pwsh", _) => Ok(powershell("pwsh")),
        ("sh", _) | ("" | "auto", false) => {
            let mut command = Command::new("sh");
            command.arg("-c").arg(line);
            Ok(command)
        }
        (other, _) => Err(format!(
            "unsupported shell {other:?} on this device (have: powershell, pwsh, sh)"
        )),
    }
}

/// Runs a line in a shell within `timeout` seconds and answers as Roomler does. Where `timed_out`
/// is played, the answer is that it timed out, whatever it did.
fn run(node: &str, shell: &str, line: &str, timeout: u64, keep: usize, timed_out: bool) -> Answer {
    let command = match shell_command(shell, line) {
        Ok(command) => command,
        Err(why) => return refusal(node, &why),
    };
    let limit = Duration::from_secs(timeout);
    let started = Deadline::after(limit);
    let ran = bounded::run("command", command, None, limit, keep);
    let took_ms =
        u64::try_from(limit.saturating_sub(started.left()).as_millis()).unwrap_or(u64::MAX);
    let ran = match ran {
        Ok(ran) => ran,
        Err(error) => return refusal(node, &format!("the command did not start: {error}")),
    };
    let timed_out_words = Fault::TimedOut.words().unwrap_or_default();
    let (exit_code, error) = match ran.code {
        Some(code) if !timed_out => (Some(code), None),
        _ => (
            None,
            Some(format!("{timed_out_words} {}ms", timeout * 1000)),
        ),
    };
    let code = match (&error, exit_code) {
        (Some(_), _) => 1,
        (None, Some(code)) => code,
        (None, None) => 0,
    };
    Answer::json(
        &json!({
            "node": node,
            "exit_code": exit_code,
            "stdout": String::from_utf8_lossy(&ran.output),
            "stderr": String::from_utf8_lossy(&ran.errors),
            "truncated": ran.cut || keep == TRUNCATE_AT,
            "duration_ms": took_ms,
            "error": error,
        }),
        code,
    )
}
