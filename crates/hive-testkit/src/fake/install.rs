//! The installed fake harness that an adapter controls.
//!
//! An installed harness has a version, a journal of every call that reached it, and the processes
//! that run. [`Memory`] keeps all three in the process of the test and plays each session on an
//! engine of that process: it is what the suite runs against over hundreds of cases. [`Folder`]
//! keeps them in a folder and starts the program for each session: it is what an adapter that
//! starts a program is held to, and what a scenario runs against.
//!
//! The folder of an installed fake harness:
//!
//! ```text
//! <folder>/version          the version that the harness reports, or no file where it reports none
//! <folder>/journal.jsonl    one line for each call that reached the harness, in order
//! <folder>/running/<id>     one file for each process that runs, removed as the process ends
//! <folder>/scripts/<id>.json  the script of each session that the harness can play
//! <folder>/scripts/any.json   the script of each session that has none of its own, where a test wrote one
//! <folder>/said/<id>        the count at which a session that is taken up again goes on
//! <folder>/stream/<id>      what the processes of a session wrote on their standard output
//! ```
//!
//! The program writes the journal, the files under `running/` and under `said/`, and the
//! installer writes the version and the scripts, and what each process that it started wrote on its
//! standard output, which is the stream where the session has one. A process of a session writes
//! its line under `running/` as it starts, writes it again with each line that it is sent, and
//! removes it as it ends, by any way it ends but a kill. The count under `said/` is written as the session goes
//! past each step, before the conductor hears that the step is done, so that a process that takes
//! the session up again says nothing twice.
//!
//! # A process, in memory and in a folder
//!
//! The control of an adapter starts, steers and ends processes through [`Install`]. Both kinds of
//! installed harness keep one journal for the same calls: `--version` is one call, a start is one
//! with its flags, and each line on the standard input of a process is one, whether its dialect
//! takes it or not. A start of a session that runs already is refused before it reaches the
//! harness. A start gives the version that its process started with, the version installed at
//! that moment, which the process keeps whatever is installed after it. An end sends the process a
//! stop and ends its standard input: a session that waits for the stop ends with its script, and
//! any other ends at once or at its next wait, as the program does once its standard input ended.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use hive_adapter::HarnessVersion;
use hive_adapter::suite::StandIn;

use super::args;
use super::catch;
use super::claude::{self, Claude};
use super::dialect::Dialect;
use super::engine::{Came, Engine, Next, Surface, Surfaces};
use super::native::{self, HARNESS, Native, Reply};
use super::script::{Awaited, SCRIPT, Script, Step, Timed};
use crate::runner::conductor::{Ask, Grant};

/// How long the installed harness in a folder waits for a process of the program: to connect to
/// its conductor as it starts, to end once it was stopped, and to answer `--version`. It bounds a
/// wait and sets no pace: a process that does what is awaited is taken at once.
const PROCESS_WAIT: Duration = Duration::from_secs(60);

/// The most bytes of what a process writes on its standard error that are kept for a message.
const ERRORS_KEPT: u64 = 64 * 1024;

/// One call that reached the harness, as the journal holds it.
#[derive(Clone, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reached {
    /// The harness's own id of the session.
    pub session: String,
    /// The version that the process of the session started with.
    pub version: Option<String>,
    /// What reached it: the flags of a start, or one line of standard input.
    pub what: String,
}

impl Reached {
    /// The call as one line of the journal, without its line feed.
    pub fn text(&self) -> String {
        serde_json::to_string(self)
            .unwrap_or_else(|error| panic!("a call is JSON of strings: {error}"))
    }
}

/// The flags of a start as the journal and the line of a running process write them: each
/// argument as it came, with one space between two.
pub fn what_of(flags: &[String]) -> String {
    flags.join(" ")
}

/// The line of one process that runs, as `running()` of a stand-in gives it: the session it runs,
/// the version it started with or `-` where none, and what it was sent on its standard input so
/// far, each line as it came, as a JSON array.
pub fn running_line(session: &str, version: Option<&str>, sent: &[String]) -> String {
    let sent = serde_json::to_string(sent)
        .unwrap_or_else(|error| panic!("what a process was sent is JSON of strings: {error}"));
    format!("{session} {} {sent}", version.unwrap_or("-"))
}

/// Whether a harness's id of a session can name a file of the installed harness: 1 to 128 ASCII
/// letters, digits, `.`, `_` and `-`, beginning with a letter or a digit.
pub fn file_name(session: &str) -> bool {
    (1..=128).contains(&session.len())
        && session.starts_with(|first: char| first.is_ascii_alphanumeric())
        && session
            .chars()
            .all(|each| each.is_ascii_alphanumeric() || matches!(each, '.' | '_' | '-'))
}

/// An installed fake harness: the stand-in of the suite, with what the control of the native
/// dialect needs of it.
pub trait Install: StandIn {
    /// Gives the harness a script to play for a session.
    fn script(&self, script: Script);

    /// The folder of the installed harness, where it has one.
    fn folder(&self) -> Option<&Path>;

    /// Asks the harness for its version, as `--version` asks it: the call reaches the harness and
    /// is in its journal, and it starts no session. `None` where the harness reports none.
    fn version(&self) -> io::Result<Option<String>>;

    /// Starts a process of a session with these flags of the native dialect, and gives the start
    /// as it reached the harness once the process ran: the harness's id of the session, the
    /// version that the process started with, which it keeps, and the flags. The process runs
    /// with its line among the lines of `running()`, unless it played its script to the end at
    /// once. A start that the dialect does not take, and a start of a session that runs already,
    /// are refused before they reach the harness. A session that the harness has no script for is
    /// refused after its start reached it, as the program ends with the exit code 3.
    fn start(&self, flags: &[String]) -> io::Result<Reached>;

    /// Sends one line, without its line feed, to the standard input of the process of a session.
    fn send(&self, session: &str, line: &str) -> io::Result<()>;

    /// Ends the process of a session, as the module says, and gives back once it ended. A session
    /// that runs no process is ended already, and nothing reaches the harness.
    fn end(&self, session: &str) -> io::Result<()>;

    /// Whether a process of the session runs.
    fn runs(&self, session: &str) -> bool;
}

/// An error of a call that the installed harness refuses before anything reaches it.
fn refused(kind: io::ErrorKind, why: String) -> io::Error {
    io::Error::new(kind, why)
}

/// The harness's id of the session that the flags of a start name, as the program reads them in
/// this dialect.
fn session_of(dialect: &dyn Dialect, flags: &[String]) -> io::Result<(String, bool)> {
    let started = dialect
        .started(flags)
        .map_err(|why| refused(io::ErrorKind::InvalidInput, why))?;
    if started.version_only {
        return Err(refused(
            io::ErrorKind::InvalidInput,
            "`--version` asks for the version and starts no session".into(),
        ));
    }
    let session = started
        .id()
        .map_err(|why| refused(io::ErrorKind::InvalidInput, why))?;
    Ok((session, started.goes_on()))
}

/// The file of the script of each session that has none of its own.
const ANY: &str = "any.json";

/// The folder of an installed fake harness as its program finds it, by `HIVE_FAKE_HOME`: what a
/// process of the program reads and writes there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Installed {
    folder: PathBuf,
}

impl Installed {
    /// The installed harness in this folder, as it is.
    pub fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The folder.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The version that the harness reports, or `None` where it reports none.
    pub fn version(&self) -> Option<String> {
        let text = fs::read_to_string(self.folder.join("version")).ok()?;
        let version = text.trim();
        (!version.is_empty()).then(|| version.to_owned())
    }

    /// Installs a version, or a harness that reports none.
    pub fn install(&self, version: Option<&str>) -> io::Result<()> {
        let path = self.folder.join("version");
        match version {
            Some(version) => fs::write(path, format!("{version}\n")),
            None if path.exists() => fs::remove_file(path),
            None => Ok(()),
        }
    }

    /// The script of a session, or why there is none for it. One that has none of its own plays the script of
    /// any session ([`Installed::put_for_any`]) under its own id.
    pub fn script(&self, session: &str) -> Result<Script, String> {
        if !file_name(session) {
            return Err(format!(
                "`{session}` names no file of an installed harness, so no script"
            ));
        }
        let scripts = self.folder.join("scripts");
        let path = scripts.join(format!("{session}.json"));
        let any = scripts.join(ANY);
        let none = |own: io::Error| format!("no script at {}: {own}", path.display());
        let (path, text) = match fs::read(&path) {
            Ok(text) => (path, text),
            // One of its own that does not read is no reason to play another.
            Err(own) if own.kind() != io::ErrorKind::NotFound => return Err(none(own)),
            Err(own) => match fs::read(&any) {
                Ok(text) => (any, text),
                Err(_) => return Err(none(own)),
            },
        };
        let script = Script::read(&text).map_err(|why| format!("{}: {why}", path.display()))?;
        Ok(if path.ends_with(ANY) {
            Script {
                session: session.to_owned(),
                ..script
            }
        } else {
            script
        })
    }

    /// Writes the script that each session plays that has none of its own, whatever id the script names: for a
    /// session whose id the test does not know before it starts. It takes the place of the one before by a
    /// rename, so that a session that starts meanwhile reads one of the two whole.
    pub fn put_for_any(&self, script: &Script) -> io::Result<()> {
        let scripts = self.folder.join("scripts");
        fs::create_dir_all(&scripts)?;
        let part = scripts.join("any.part");
        fs::write(&part, script.text())?;
        fs::rename(part, scripts.join(ANY))
    }

    /// Writes the script of a session.
    pub fn put(&self, script: &Script) -> io::Result<()> {
        if !file_name(&script.session) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("`{}` names no file of an installed harness", script.session),
            ));
        }
        let scripts = self.folder.join("scripts");
        fs::create_dir_all(&scripts)?;
        fs::write(
            scripts.join(format!("{}.json", script.session)),
            script.text(),
        )
    }

    /// Writes one call that reached the harness at the end of the journal, in one write.
    pub fn reach(&self, reached: &Reached) -> io::Result<()> {
        let mut journal = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join("journal.jsonl"))?;
        journal.write_all(format!("{}\n", reached.text()).as_bytes())?;
        journal.flush()
    }

    /// Every call that reached the harness, each as its line of the journal.
    pub fn reached(&self) -> Vec<String> {
        fs::read_to_string(self.folder.join("journal.jsonl"))
            .map(|text| text.lines().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// Writes the line of a process that starts to run a session.
    pub fn run(&self, session: &str, line: &str) -> io::Result<()> {
        let running = self.folder.join("running");
        fs::create_dir_all(&running)?;
        fs::write(running.join(session), line)
    }

    /// Removes the line of a process that ends.
    pub fn ran(&self, session: &str) {
        let _ = fs::remove_file(self.folder.join("running").join(session));
    }

    /// The line of each process that runs, in the order of their sessions.
    pub fn running(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.folder.join("running")) else {
            return Vec::new();
        };
        let mut running: Vec<(PathBuf, String)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let path = entry.path();
                let line = fs::read_to_string(&path).ok()?;
                Some((path, line))
            })
            .collect();
        running.sort();
        running.into_iter().map(|(_, line)| line).collect()
    }

    /// What the processes of a session that the installer started wrote on their standard output so
    /// far, one process after another, each byte as it came: empty where they wrote nothing yet. The
    /// last line may be in the middle of its write, and has no line feed until it is whole. A
    /// process may have gone past a step whose line is not here yet.
    pub fn stream(&self, session: &str) -> Vec<u8> {
        fs::read(self.folder.join("stream").join(session)).unwrap_or_default()
    }

    /// The count at which a session that is taken up again goes on, 0 where it said nothing yet.
    pub fn said(&self, session: &str) -> u64 {
        fs::read_to_string(self.folder.join("said").join(session))
            .ok()
            .and_then(|text| text.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Writes the count at which a session goes on, by a rename, so that a reader finds the last
    /// count or the one before and never a part of one.
    pub fn say(&self, session: &str, count: u64) -> io::Result<()> {
        let said = self.folder.join("said");
        fs::create_dir_all(&said)?;
        let part = said.join(format!("{session}.part"));
        fs::write(&part, format!("{count}\n"))?;
        fs::rename(part, said.join(session))
    }
}

/// An installed fake harness kept in memory.
///
/// A process of a session is an engine in the process of the test. It plays its script with the
/// stream as its one surface, which goes nowhere, and answers nothing, as the program does with no
/// variable of a surface set. The journal, the lines of the processes and the counts of a resume
/// are kept as the program keeps them in a folder, so that the same calls leave the same journal
/// in memory and in a folder.
///
/// It differs from the program in one thing, where it is made so: [`Memory::waiting`] plays, for
/// a session that it has no script for, a session that starts and waits for a stop, where the
/// program ends with the exit code 3. The suite of `hive-adapter` launches sessions of ids that it
/// draws, and gives no script for them.
#[derive(Default)]
pub struct Memory {
    state: Mutex<State>,
    waiting: bool,
}

#[derive(Default)]
struct State {
    version: Option<HarnessVersion>,
    reached: Vec<Reached>,
    scripts: BTreeMap<String, Script>,
    processes: BTreeMap<String, Process>,
    said: BTreeMap<String, u64>,
}

/// One process of a session, in memory.
struct Process {
    engine: Engine,
    version: Option<String>,
    sent: Vec<String>,
}

impl Memory {
    /// An installed harness in memory that plays, for a session that it has no script for, one
    /// that starts and waits for a stop ([`waiting_script`]).
    pub fn waiting() -> Self {
        Self {
            waiting: true,
            ..Self::default()
        }
    }

    /// The count at which a session that is taken up again goes on, 0 where it said nothing yet,
    /// as [`Installed::said`] gives it of a folder.
    pub fn said(&self, session: &str) -> u64 {
        self.state().said.get(session).copied().unwrap_or(0)
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    /// The version that the harness reports now.
    fn version(&self) -> Option<String> {
        self.version
            .as_ref()
            .map(|version| version.as_str().to_owned())
    }

    /// One line on the standard input of the process of a session, without its line feed: it is
    /// in the journal and in the line of the process, and its engine is given what the dialect
    /// takes of it and plays on.
    fn send(&mut self, session: &str, line: &str) -> io::Result<()> {
        let Some(process) = self.processes.get_mut(session) else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no process of the session `{session}` runs"),
            ));
        };
        let text = line.trim_end_matches(['\r', '\n']);
        if text.is_empty() {
            return Ok(());
        }
        process.sent.push(text.to_owned());
        let version = process.version.clone();
        if let Some(came) = Native.takes(text.as_bytes()) {
            process.engine.came(came);
        }
        self.reached.push(Reached {
            session: session.to_owned(),
            version,
            what: text.to_owned(),
        });
        self.play(session);
        Ok(())
    }

    /// Plays the process of a session until it waits or is done, keeping the count of each step
    /// it goes past, and ends a process that is done.
    fn play(&mut self, session: &str) {
        let Some(process) = self.processes.get_mut(session) else {
            return;
        };
        loop {
            let before = process.engine.next_count();
            match process.engine.step() {
                Next::Say(emitted) => {
                    for one in emitted.iter().filter(|one| one.answered) {
                        process.engine.answered(one.surface, &Reply::GoOn.bytes());
                    }
                    let after = process.engine.next_count();
                    if after != before {
                        self.said.insert(session.to_owned(), after);
                    }
                }
                Next::Wait(_) => return,
                Next::Done(_) => {
                    self.processes.remove(session);
                    return;
                }
            }
        }
    }
}

/// The script that [`Memory::waiting`] plays for a session that it has no script for: the session
/// starts, waits for a stop, and ends with 0.
pub fn waiting_script(session: &str, version: Option<String>) -> Script {
    let steps = [
        Step::Start { resumed_from: None },
        Step::Await(Awaited::Stop),
        Step::End { exit: 0 },
    ];
    Script {
        script: SCRIPT,
        harness: HARNESS.to_owned(),
        version,
        session: session.to_owned(),
        parent: None,
        model: "model-a".to_owned(),
        workspace: "workspace".to_owned(),
        start_ms: 0,
        steps: steps
            .into_iter()
            .zip(1..)
            .map(|(step, turn_of)| Timed {
                at_ms: 0,
                turn_of,
                step,
            })
            .collect(),
    }
}

impl StandIn for Memory {
    fn install(&self, version: Option<HarnessVersion>) {
        self.state().version = version;
    }

    fn reached(&self) -> Vec<String> {
        self.state().reached.iter().map(Reached::text).collect()
    }

    fn running(&self) -> Vec<String> {
        self.state()
            .processes
            .iter()
            .map(|(session, process)| {
                running_line(session, process.version.as_deref(), &process.sent)
            })
            .collect()
    }
}

impl Install for Memory {
    fn script(&self, script: Script) {
        self.state().scripts.insert(script.session.clone(), script);
    }

    fn folder(&self) -> Option<&Path> {
        None
    }

    fn version(&self) -> io::Result<Option<String>> {
        let mut state = self.state();
        let version = state.version();
        state.reached.push(Reached {
            session: String::new(),
            version: version.clone(),
            what: "--version".to_owned(),
        });
        Ok(version)
    }

    fn start(&self, flags: &[String]) -> io::Result<Reached> {
        let (session, goes_on) = session_of(&Native, flags)?;
        let mut state = self.state();
        if state.processes.contains_key(&session) {
            return Err(refused(
                io::ErrorKind::AlreadyExists,
                format!("a process of the session `{session}` runs already"),
            ));
        }
        let version = state.version();
        let reached = Reached {
            session: session.clone(),
            version: version.clone(),
            what: what_of(flags),
        };
        state.reached.push(reached.clone());
        let script = if file_name(&session) {
            state.scripts.get(&session).cloned().or_else(|| {
                self.waiting
                    .then(|| waiting_script(&session, version.clone()))
            })
        } else {
            None
        };
        let Some(script) = script else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("the installed harness has no script of the session `{session}`"),
            ));
        };
        let going_on = if goes_on {
            state.said.get(&session).copied().unwrap_or(0)
        } else {
            0
        };
        let engine = Engine::new(script, Box::new(Native), Surfaces(vec![Surface::Stream]))
            .going_on_at(going_on);
        state.processes.insert(
            session.clone(),
            Process {
                engine,
                version,
                sent: Vec::new(),
            },
        );
        state.play(&session);
        Ok(reached)
    }

    fn send(&self, session: &str, line: &str) -> io::Result<()> {
        self.state().send(session, line)
    }

    /// Sends the stop and ends the standard input of the process, under one lock, so that no
    /// other call comes between the two.
    fn end(&self, session: &str) -> io::Result<()> {
        let mut state = self.state();
        if !state.processes.contains_key(session) {
            return Ok(());
        }
        state.send(session, &native::input_of(&Came::Stop))?;
        // Its standard input ends: a process that still runs waits, and ends there.
        state.processes.remove(session);
        Ok(())
    }

    fn runs(&self, session: &str) -> bool {
        self.state().processes.contains_key(session)
    }
}

/// An installed fake harness kept in a folder, whose sessions are processes of the program.
///
/// Each process is started with the variables of the folder and of its dialect, the native one
/// where [`Folder::with_dialect`] names no other, with none of the variables of the fake harness that the test inherited, and with a conductor of its own
/// on the loopback that grants each place as the session asks for it. So it plays freely, and it
/// ends with the process of the test that started it, since a session whose conductor is gone
/// ends. Its standard output, the stream, is read to its end and kept in the folder, by the session
/// ([`Installed::stream`]). A process that is left when the folder is dropped is killed.
pub struct Folder {
    folder: PathBuf,
    program: PathBuf,
    /// The dialect that its processes speak, as `HIVE_FAKE_DIALECT` names it.
    dialect: String,
    processes: Mutex<BTreeMap<String, Spawned>>,
}

/// One process of the program that a folder started.
struct Spawned {
    child: Child,
    stdin: Option<ChildStdin>,
    /// Hears the end of its standard output.
    heard: Receiver<Heard>,
    /// The connection of its conductor, shared with the thread that grants its places.
    conductor: Arc<Conducted>,
}

/// The connection of a process to the conductor that its folder plays for it: one socket, which
/// the thread that grants its places reads and writes on, and the end of the process writes on.
/// Each grant is written whole under the lock, so that two never mix. The socket is shared, and
/// never cloned: on Windows a clone of a socket is inherited by every process that the test
/// starts while it is open, and such a process would hold the connection open.
struct Conducted {
    stream: TcpStream,
    writing: Mutex<()>,
}

impl Conducted {
    /// Says a grant to the session, in one line.
    fn say(&self, grant: &Grant) -> io::Result<()> {
        let text = serde_json::to_string(grant).map_err(io::Error::other)?;
        let _whole = self.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let mut stream = &self.stream;
        stream.write_all(format!("{text}\n").as_bytes())?;
        stream.flush()
    }
}

impl Spawned {
    fn runs(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

/// What the installed harness in a folder hears of a process that it started.
enum Heard {
    /// The process connected to its conductor: it runs, and its line is under `running/`.
    Connected(TcpStream),
    /// The process ended its standard output: it ended.
    Ended,
}

impl Folder {
    /// An installed fake harness in this folder, which is made empty, that starts this program.
    pub fn new(folder: PathBuf, program: PathBuf) -> std::io::Result<Self> {
        Self::with_dialect(folder, program, "native")
    }

    /// An installed fake harness in this folder, which is made empty, that starts this program
    /// in this dialect: `native`, or the name of a harness whose dialect the program speaks.
    pub fn with_dialect(folder: PathBuf, program: PathBuf, dialect: &str) -> std::io::Result<Self> {
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        for each in ["running", "scripts", "said", "stream"] {
            fs::create_dir_all(folder.join(each))?;
        }
        Ok(Self {
            folder,
            program,
            dialect: dialect.to_owned(),
            processes: Mutex::new(BTreeMap::new()),
        })
    }

    /// The program that the harness starts.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The folder as the program finds it.
    pub fn installed(&self) -> Installed {
        Installed::at(self.folder.clone())
    }

    fn processes(&self) -> MutexGuard<'_, BTreeMap<String, Spawned>> {
        self.processes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The dialect that its processes speak, which reads the flags of a start.
    fn speaks(&self) -> Box<dyn Dialect> {
        if self.dialect == claude::HARNESS {
            Box::new(Claude)
        } else {
            Box::new(Native)
        }
    }

    /// The program, with the variables of this folder and of its dialect and none of the variables
    /// of the fake harness that the process of the test inherited.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        for name in args::VARIABLES {
            command.env_remove(name);
        }
        command
            .env(args::HOME, &self.folder)
            .env(args::DIALECT, &self.dialect);
        command
    }

    /// Waits for a process that was started to connect to its conductor, and keeps it, or ends it
    /// and gives why it did not run.
    fn connected(
        &self,
        session: &str,
        mut child: Child,
        listener: &Arc<TcpListener>,
    ) -> io::Result<Spawned> {
        let address = listener.local_addr()?;
        let (sender, heard) = mpsc::channel();
        let output = child.stdout.take();
        let ended = sender.clone();
        let kept = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.folder.join("stream").join(session));
        thread::spawn(move || {
            if let Some(mut output) = output {
                if let Ok(mut kept) = kept {
                    let _ = io::copy(&mut output, &mut kept);
                }
                // What could not be kept is still read, so that the process never waits to write.
                let _ = io::copy(&mut output, &mut io::sink());
            }
            let _ = ended.send(Heard::Ended);
        });
        let errors = child.stderr.take();
        let errors = thread::spawn(move || {
            let mut kept = Vec::new();
            if let Some(mut errors) = errors {
                let _ = (&mut errors).take(ERRORS_KEPT).read_to_end(&mut kept);
                let _ = io::copy(&mut errors, &mut io::sink());
            }
            kept
        });
        // The thread that waits for the connection shares the listener, which is not cloned, for
        // the reason that Conducted gives.
        let accepting = Arc::clone(listener);
        let accept = thread::spawn(move || {
            if let Ok((stream, _)) = accepting.accept() {
                let _ = sender.send(Heard::Connected(stream));
            }
        });
        let why = match heard.recv_timeout(PROCESS_WAIT) {
            Ok(Heard::Connected(stream)) => {
                let conductor = Arc::new(Conducted {
                    stream,
                    writing: Mutex::new(()),
                });
                conduct(Arc::clone(&conductor));
                let stdin = child.stdin.take();
                return Ok(Spawned {
                    child,
                    stdin,
                    heard,
                    conductor,
                });
            }
            Ok(Heard::Ended) => match child.wait() {
                Ok(status) => format!("it ended with {status} before it ran"),
                Err(error) => format!("it ended before it ran: {error}"),
            },
            Err(_) => format!("it did not connect to its conductor within {PROCESS_WAIT:?}"),
        };
        let _ = child.kill();
        let _ = child.wait();
        // A process that is killed writes nothing more, and the line it wrote as it started, where
        // it wrote one, goes with it.
        self.installed().ran(session);
        // The thread that waits for a connection takes this one, and ends. The connection ends
        // with a reset once it did, as the wake-up of the catcher does, so that no port of it is
        // left waiting (`catch::wake`).
        let _ = catch::wake(address, PROCESS_WAIT, || {
            let _ = accept.join();
        });
        let errors = errors.join().unwrap_or_default();
        Err(io::Error::other(format!(
            "the process of the session `{session}` did not run: {why}. It wrote on its standard error: {}",
            String::from_utf8_lossy(&errors).trim()
        )))
    }
}

/// Grants each place that a session asks its conductor for, on a thread of its own, until the
/// session ends its connection.
fn conduct(conductor: Arc<Conducted>) {
    thread::spawn(move || {
        let mut lines = BufReader::new(&conductor.stream);
        loop {
            let mut line = String::new();
            match lines.read_line(&mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            if let Ok(Ask::Ready { turn_of, .. }) = serde_json::from_str(line.trim_end())
                && conductor.say(&Grant::Go { turn_of }).is_err()
            {
                return;
            }
        }
    });
}

impl Drop for Folder {
    /// Kills every process that is left, and removes its line.
    fn drop(&mut self) {
        let left = std::mem::take(&mut *self.processes());
        for (session, mut spawned) in left {
            let _ = spawned.child.kill();
            let _ = spawned.child.wait();
            self.installed().ran(&session);
        }
    }
}

impl StandIn for Folder {
    /// Writes the version, or removes it. A folder that cannot be written fails the test that
    /// installs into it.
    fn install(&self, version: Option<HarnessVersion>) {
        self.installed()
            .install(version.as_ref().map(HarnessVersion::as_str))
            .unwrap_or_else(|error| {
                panic!(
                    "the version could not be installed in {}: {error}",
                    self.folder.display()
                )
            });
    }

    fn reached(&self) -> Vec<String> {
        self.installed().reached()
    }

    fn running(&self) -> Vec<String> {
        self.installed().running()
    }
}

impl Install for Folder {
    /// Writes the script under `scripts/`. A script that cannot be written fails the test that
    /// gives it.
    fn script(&self, script: Script) {
        self.installed().put(&script).unwrap_or_else(|error| {
            panic!(
                "the script of {} could not be written in {}: {error}",
                script.session,
                self.folder.display()
            )
        });
    }

    fn folder(&self) -> Option<&Path> {
        Some(&self.folder)
    }

    /// Runs the program with `--version`, and reads the version from what it prints:
    /// `<harness> <version>`, or the name alone where the harness reports none.
    fn version(&self) -> io::Result<Option<String>> {
        let mut child = self
            .command()
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let output = child.stdout.take();
        let (sender, printed) = mpsc::channel();
        thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(output) = output {
                let _ = output.take(ERRORS_KEPT).read_to_end(&mut text);
            }
            let _ = sender.send(text);
        });
        let Ok(text) = printed.recv_timeout(PROCESS_WAIT) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!("`--version` printed nothing within {PROCESS_WAIT:?}"),
            ));
        };
        let status = child.wait()?;
        if !status.success() {
            return Err(io::Error::other(format!("`--version` ended with {status}")));
        }
        let text = String::from_utf8_lossy(&text);
        Ok(text
            .lines()
            .next()
            .and_then(|line| line.split_once(' '))
            .map(|(_, version)| version.trim().to_owned())
            .filter(|version| !version.is_empty()))
    }

    /// Runs the program with the flags and a conductor of its own, and waits for it to connect.
    /// The process wrote its start in the journal before it connected, with the version it
    /// started with, or ended with 1, and that line of the journal is what the start gives: the
    /// start of the session with these flags among the lines that came after the process was
    /// started, since no other process of the session starts while one runs. An older start of
    /// the session never stands in for it.
    fn start(&self, flags: &[String]) -> io::Result<Reached> {
        let (session, _) = session_of(self.speaks().as_ref(), flags)?;
        let mut processes = self.processes();
        if let Some(spawned) = processes.get_mut(&session) {
            if spawned.runs() {
                return Err(refused(
                    io::ErrorKind::AlreadyExists,
                    format!("a process of the session `{session}` runs already"),
                ));
            }
            if let Some(mut ended) = processes.remove(&session) {
                let _ = ended.child.wait();
            }
        }
        let listener = Arc::new(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?);
        let before = self.installed().reached().len();
        let child = self
            .command()
            .args(flags)
            .env(args::CONDUCTOR, listener.local_addr()?.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut spawned = self.connected(&session, child, &listener)?;
        let what = what_of(flags);
        let reached = self
            .installed()
            .reached()
            .iter()
            .skip(before)
            .rev()
            .filter_map(|line| serde_json::from_str::<Reached>(line).ok())
            .find(|reached| reached.session == session && reached.what == what);
        let Some(reached) = reached else {
            let _ = spawned.child.kill();
            let _ = spawned.child.wait();
            self.installed().ran(&session);
            return Err(io::Error::other(format!(
                "the process of the session `{session}` ran, and its start `{what}` is not in the journal"
            )));
        };
        processes.insert(session, spawned);
        Ok(reached)
    }

    fn send(&self, session: &str, line: &str) -> io::Result<()> {
        let mut processes = self.processes();
        let Some(spawned) = processes.get_mut(session) else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no process of the session `{session}` runs"),
            ));
        };
        let Some(stdin) = &mut spawned.stdin else {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                format!("the standard input of the session `{session}` ended"),
            ));
        };
        stdin.write_all(format!("{line}\n").as_bytes())?;
        stdin.flush()
    }

    /// Sends the stop, ends the standard input, and waits for the end of the process. A process
    /// that does not end within the wait is told by its conductor that the play is over, and one
    /// that still runs after a second wait is killed, and its line removed.
    fn end(&self, session: &str) -> io::Result<()> {
        let Some(mut spawned) = self.processes().remove(session) else {
            return Ok(());
        };
        if let Some(mut stdin) = spawned.stdin.take() {
            let stop = format!("{}\n", native::input_of(&Came::Stop));
            let _ = stdin
                .write_all(stop.as_bytes())
                .and_then(|()| stdin.flush());
        }
        let ended = |spawned: &Spawned| {
            matches!(spawned.heard.recv_timeout(PROCESS_WAIT), Ok(Heard::Ended))
        };
        if !ended(&spawned) {
            let _ = spawned.conductor.say(&Grant::End);
            if !ended(&spawned) {
                let _ = spawned.child.kill();
                self.installed().ran(session);
            }
        }
        spawned.child.wait()?;
        Ok(())
    }

    fn runs(&self, session: &str) -> bool {
        self.processes().get_mut(session).is_some_and(Spawned::runs)
    }
}
