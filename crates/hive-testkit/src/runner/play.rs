//! A live play: a scenario played with processes, against a server.
//!
//! The runner makes a home, installs the fake harness in it with one script for each session,
//! starts the conductor and a catcher, and then does one place of the plan at a time: it lets the
//! conductor grant a step of a session, or it does a drive itself, a command line of `hive` or a
//! request to the API, and it sends each session what the place sends it. At the end it ends every
//! process that it started, the last first, waits for the sessions that the server started, fails
//! where a process is left, and gives what the play gave, which its caller holds to what the
//! scenario expects.
//!
//! Who starts a fake session depends on what is under test. Where the server starts sessions
//! itself, as the daemon does, the runner starts none and the sessions find the conductor by their
//! environment. Else the runner starts each session at the place of its first step.
//!
//! # What goes where
//!
//! - **A session** that the runner starts runs the program of the fake harness with the id of its
//!   script, and with none of the variables of the fake harness that the runner has but those of
//!   the setup ([`Setup::variables`]), such as the dialect that it speaks, and those that the
//!   runner sets after them: the installed harness, the conductor, [`HOME_VAR`] naming the home of
//!   the server, and an end for each surface of the session. Its command hooks go where the setup
//!   says ([`Hooks`]): to a catcher of the play, which answers each with nothing, so that the
//!   harness goes on as its script says, or to a command of the setup's, such as
//!   `hive hook claude-code`, which finds the server of the play by [`HOME_VAR`] as a command line
//!   of a drive does. Its HTTP hooks, its status line and its telemetry go to the catcher until
//!   the daemon takes them (B12, B14). Its stream, its standard error and its transcript go to
//!   files of the home.
//! - **What a wait takes**, the steer of the drive that the plan pairs with it or the end of the
//!   workers, goes to the standard input of its session after the place before the wait, and a
//!   stop that no wait takes goes to the session that it ends after the place of its drive, as the
//!   conductor says ([`conductor`]): so a generation that starts after a drive is sent its steer
//!   as it comes to its wait, and the runner pairs nothing of its own. The runner waits until the
//!   journal of the installed harness holds each line, so that the journal keeps the order of the
//!   places: the journal is a file that another process writes, and nothing signals it, so the
//!   runner reads it on from where it last read, between pauses, until a deadline of the real
//!   clock, as the process layer looks for the end of a program.
//! - **A command line** runs the program `hive` of the setup with the words of the line after
//!   `hive`, split at white space, with its standard input closed, and with [`HOME_VAR`] naming the
//!   home of the server, where it finds the server of the play and not the person's own. It gives
//!   what it printed on its standard output once it ended. One that does not end within the wait
//!   of a drive ([`Setup::drive_wait_ms`]) fails the play.
//! - **A request** goes to the server through the client of the kit, with the token of the server
//!   and the body of the drive as JSON, and gives the status and the body of the answer. One that
//!   is not answered within the wait of a drive fails the play.
//! - **An event of Hive** is not the runner's to write: in a live play it is what the log of the
//!   server is held to.
//!
//! # The end
//!
//! However the places went, the conductor tells each session that the play is over, and the runner
//! ends every process that it started, the last started first, as [`Group::end_all`] does: each
//! has one wait of a place to end by itself, and the system then ends what still runs, within a
//! bound of its own. A session that the server started ends as it takes the end of the play: it
//! removes its file under `running/`, and its connection to the conductor ends with its process.
//! So the runner waits, within the wait of a place, until every connection that the conductor led
//! ended or `running/` is empty, and only then reads what is left. A play that failed at a place
//! and left a process says both ([`NotPlayed::Left`]).
//!
//! The clock of the play is the caller's ([`Setup::clock`]). The conductor sets it to the time of
//! each place before the place, so a server in the process of the test stamps what a drive does
//! with the time of the drive.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use hive_core::clock::SimulatedClock;

use super::conductor::{self, Conductor, Schedule, Sent};
use super::home::Home;
use super::process::{self, Ended, Group};
use super::server::Server;
use crate::fake::args;
use crate::fake::catch::Catcher;
use crate::fake::engine::{Came, Emitted, Surface};
use crate::fake::install::{Folder, Installed, Reached};
use crate::fake::native;
use crate::mock_api::{client, http};
use crate::scenario::Drive;
use crate::scenario::expand::Plan;

/// How long the runner pauses between two looks at what nothing signals: the journal of the
/// installed harness, and the files under `running/` at the end.
const TICK: Duration = Duration::from_millis(5);

/// The most bytes of the standard error of a session that a failure shows, from its end.
const SHOWN_MOST: usize = 2048;

/// The file of the journal in the folder of the installed harness, as `Installed::reach` writes it.
const JOURNAL: &str = "journal.jsonl";

/// The variable that names the home of Hive to a command line that a drive runs: the home of the
/// server of the play ([`Server::home`]), whose `api.json` says where the server is and holds its
/// token.
pub const HOME_VAR: &str = "HIVE_HOME";

/// Where the command hooks of a session that the runner starts go.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Hooks {
    /// To the catcher of the play, through the shim of the fake harness, which answers each with
    /// nothing.
    #[default]
    Caught,
    /// To this command, the program and its arguments, as a harness runs its command hook: such as
    /// `hive hook claude-code`, which posts the input to the server of the play.
    Command(Vec<String>),
}

/// How a live play is set up.
pub struct Setup {
    /// The program of the fake harness.
    pub fake: PathBuf,
    /// The program `hive`, where the scenario drives a command line.
    pub hive: Option<PathBuf>,
    /// Whether the runner starts the sessions, or the server does.
    pub runner_starts_sessions: bool,
    /// The most that the runner waits for one place, in milliseconds: for a session to ask for its
    /// place and say that it is done, for the journal to hold a line, and at the end for the
    /// processes to end.
    pub place_wait_ms: u64,
    /// The most that the runner waits for a drive, in milliseconds: for a command line to end, or
    /// for a request to be answered. `None` gives it the wait of a place.
    pub drive_wait_ms: Option<u64>,
    /// The clock of the play. The conductor sets it to the time of each place before the place,
    /// and a server in the process of the test reads it.
    pub clock: Arc<SimulatedClock>,
    /// Where the command hooks of the sessions that the runner starts go.
    pub hooks: Hooks,
    /// The variables that each session that the runner starts gets, by name, such as
    /// `HIVE_FAKE_DIALECT`, which names the dialect that the sessions speak. The runner sets its
    /// own after them, so that none of these stands for the installed harness, the conductor, the
    /// home of the server or the end of a surface.
    pub variables: Vec<(String, OsString)>,
}

/// What a live play gave.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Played {
    /// What each command line of a drive printed, in the order of the drives.
    pub printed: Vec<String>,
    /// The status and the body of the answer to each request of a drive, in their order.
    pub answered: Vec<(u16, String)>,
    /// The journal of the installed fake harness: every call that reached it.
    pub reached: Vec<String>,
    /// The exit code of each session that the runner started and that ended by itself, in the
    /// order of the scripts of the plan, by the harness's own id of the session, as its script
    /// names it: the id of its entry in the scenario (with `${n}` filled, for an entry with a
    /// `count`) for its first generation, and `<that id>.g<n>` for a later one. A session that the
    /// server started is not here: its process is the server's, and the runner sees only its
    /// connection to the conductor end, with no exit code.
    pub exits: Vec<(String, i32)>,
    /// What the catcher took, in the order it came: the hooks, the status lines and the telemetry
    /// of the sessions that the runner started.
    pub caught: Vec<Emitted>,
}

/// Why a live play failed.
#[derive(Debug)]
pub enum NotPlayed {
    /// A place was not done within the wait: the place, and what did not come.
    Waited(u64, String),
    /// A program did not start or a file did not write.
    Io(std::io::Error),
    /// Processes were left after the end, each by name, and why the play failed before its end,
    /// where it did.
    Left {
        /// The processes that were left.
        left: Vec<String>,
        /// Why the places of the play failed, where they did: a process that the runner had to
        /// end after a failure is often the trace of that failure.
        after: Option<Box<NotPlayed>>,
    },
}

/// Plays a plan live against a server.
///
/// A plan that cannot be played one place at a time, and a plan whose sessions report two
/// versions, which one installed harness cannot report, fail as [`NotPlayed::Io`] of the kind
/// `InvalidInput`. Where the server starts the sessions, a place that sends something to a session
/// fails the play: the runner holds the input of no session that it did not start.
pub fn play(plan: &Plan, server: &dyn Server, setup: &Setup) -> Result<Played, NotPlayed> {
    play_with(plan, server, setup, |_, _| {})
}

/// Plays a plan as [`play`] does, and tells `staged` where the sessions find the play before the
/// first place, as the variables of the fake harness name it to a session that the server starts:
/// the address of the conductor (`HIVE_FAKE_CONDUCTOR`) and the folder of the installed harness
/// (`HIVE_FAKE_HOME`). A test that stands in for a server that starts sessions starts them there.
fn play_with(
    plan: &Plan,
    server: &dyn Server,
    setup: &Setup,
    staged: impl FnOnce(SocketAddr, &Path),
) -> Result<Played, NotPlayed> {
    let wait = Duration::from_millis(setup.place_wait_ms);
    let home = Home::new("play").map_err(NotPlayed::Io)?;
    for folder in ["sessions", "drives"] {
        fs::create_dir_all(home.folder().join(folder)).map_err(NotPlayed::Io)?;
    }
    let installed = install(plan, home.folder(), &setup.fake)?;
    let catcher = Catcher::start(|_: &Emitted| Some(Vec::new())).map_err(NotPlayed::Io)?;
    let conductor = Conductor::start(plan, Arc::clone(&setup.clock)).map_err(NotPlayed::Io)?;
    let running = installed.folder().join("running");
    let mut live = Live {
        plan,
        server,
        setup,
        wait,
        drive_wait: setup.drive_wait_ms.map_or(wait, Duration::from_millis),
        home: home.folder(),
        group: Group::watching(running.clone()),
        journal: Journal::new(installed.folder().join(JOURNAL)),
        installed,
        catcher: &catcher,
        conductor: &conductor,
        started: vec![None; plan.scripts.len()],
        printed: Vec::new(),
        answered: Vec::new(),
    };
    staged(conductor.address(), live.installed.folder());
    let places = live.places();
    // The end, however the places went (the module doc, The end).
    conductor.end();
    let ended = live.group.end_all(wait);
    let _ = process::until(wait, TICK, || {
        (conductor.all_gone() || nothing_in(&running)).then_some(())
    });
    let left = live.group.left();
    if !left.is_empty() {
        return Err(NotPlayed::Left {
            left,
            after: places.err().map(Box::new),
        });
    }
    places?;
    if let Some((name, Err(error))) = ended.into_iter().find(|(_, ended)| ended.is_err()) {
        return Err(NotPlayed::Io(io::Error::new(
            error.kind(),
            format!("{name} did not end: {error}"),
        )));
    }
    let mut exits = Vec::new();
    for (script, at) in live.started.iter().enumerate() {
        let Some(at) = at else {
            continue;
        };
        if let Ok(Ended::Exit(code)) = live.group.end(*at, Duration::ZERO) {
            exits.push((plan.scripts[script].session.clone(), code));
        }
    }
    Ok(Played {
        printed: live.printed,
        answered: live.answered,
        reached: live.installed.reached(),
        exits,
        caught: catcher.taken(),
    })
}

/// Installs the fake harness in the home, with the version that its sessions report and the
/// script of each session.
fn install(plan: &Plan, home: &Path, fake: &Path) -> Result<Installed, NotPlayed> {
    let first = plan
        .scripts
        .first()
        .and_then(|script| script.version.as_deref());
    if let Some(other) = plan
        .scripts
        .iter()
        .find(|script| script.version.as_deref() != first)
    {
        return Err(NotPlayed::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "the session {} reports the version {:?}, and the session {} the version {:?}: one installed harness reports one",
                plan.scripts[0].session, first, other.session, other.version
            ),
        )));
    }
    let installed = Folder::new(home.join("harness"), fake.to_owned())
        .map_err(NotPlayed::Io)?
        .installed();
    installed.install(first).map_err(NotPlayed::Io)?;
    for script in &plan.scripts {
        installed.put(script).map_err(NotPlayed::Io)?;
    }
    Ok(installed)
}

/// Whether a folder holds nothing, or is not there.
fn nothing_in(folder: &Path) -> bool {
    fs::read_dir(folder).map_or(true, |mut entries| entries.next().is_none())
}

/// The journal of the installed harness as the runner has read it: the sessions append to it one
/// whole line at a time, and the runner reads it on from where it last read, so that each look
/// reads only what came since the one before.
struct Journal {
    path: PathBuf,
    /// How many bytes of the file the runner has read.
    read: u64,
    /// The bytes of a line whose end the runner has not read yet.
    partial: Vec<u8>,
    /// Every whole line read so far, without its line feed.
    lines: Vec<String>,
}

impl Journal {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            read: 0,
            partial: Vec::new(),
            lines: Vec::new(),
        }
    }

    /// Reads what came since the last read, and keeps each line that it ends. A journal that is
    /// not there yet holds nothing, and a read that fails reads nothing, to be read again at the
    /// next look.
    fn read_on(&mut self) {
        let Ok(mut file) = File::open(&self.path) else {
            return;
        };
        let mut came = Vec::new();
        if file.seek(SeekFrom::Start(self.read)).is_err() || file.read_to_end(&mut came).is_err() {
            return;
        }
        self.read += came.len() as u64;
        self.partial.extend_from_slice(&came);
        while let Some(end) = self.partial.iter().position(|byte| *byte == b'\n') {
            let line: Vec<u8> = self.partial.drain(..=end).collect();
            let text = String::from_utf8_lossy(&line[..end]);
            self.lines
                .push(text.strip_suffix('\r').unwrap_or(&text).to_owned());
        }
    }
}

/// One live play under way.
struct Live<'a> {
    plan: &'a Plan,
    server: &'a dyn Server,
    setup: &'a Setup,
    /// The most that the runner waits for one place.
    wait: Duration,
    /// The most that the runner waits for a drive.
    drive_wait: Duration,
    home: &'a Path,
    installed: Installed,
    /// The journal of the installed harness, as far as the runner has read it.
    journal: Journal,
    catcher: &'a Catcher,
    conductor: &'a Conductor,
    group: Group,
    /// The place in the group of the process of each script, once it started.
    started: Vec<Option<usize>>,
    printed: Vec<String>,
    answered: Vec<(u16, String)>,
}

impl Live<'_> {
    /// Plays every place, one at a time.
    fn places(&mut self) -> Result<(), NotPlayed> {
        let schedule: &Schedule = self.conductor.schedule();
        let mut sent = schedule.sent.iter().peekable();
        let mut drives = self.plan.drives.iter().peekable();
        for place in 1..=self.plan.last {
            // What the sessions did with what the place before sent comes before anything of
            // this place, the start of a session among it.
            self.settled(place - 1)?;
            if self.setup.runner_starts_sessions {
                for (script, starts) in schedule.starts.iter().enumerate() {
                    if *starts == Some(place) {
                        self.start(script)?;
                    }
                }
            }
            self.conductor
                .play_to(place, self.wait)
                .map_err(|error| self.failed(place, &error))?;
            if let Some((_, drive)) = drives.next_if(|(at, _)| at.turn_of == place) {
                self.drive(place, drive)?;
            }
            while let Some(one) = sent.next_if(|one| one.place == place) {
                self.send(one)?;
            }
        }
        self.settled(self.plan.last)
    }

    /// Waits until the sessions did what they do with what the places up to this one sent.
    fn settled(&self, place: u64) -> Result<(), NotPlayed> {
        self.conductor
            .play_to(place, self.wait)
            .map(drop)
            .map_err(|error| self.failed(place, &error))
    }

    /// The failure of a place: what the conductor says did not come, with what the sessions of the
    /// place wrote on their standard error.
    fn failed(&self, place: u64, error: &io::Error) -> NotPlayed {
        let mut what = error.to_string();
        for script in self.conductor.schedule().about(place) {
            let session = &self.plan.scripts[script].session;
            let errors = fs::read(self.file("sessions", session, "err")).unwrap_or_default();
            let errors = String::from_utf8_lossy(&errors);
            let errors = errors.trim();
            if !errors.is_empty() {
                let from = errors
                    .char_indices()
                    .rev()
                    .nth(SHOWN_MOST)
                    .map_or(0, |(at, _)| at);
                what.push_str(&format!(
                    "; the session {session} wrote on its standard error: {}",
                    &errors[from..]
                ));
            }
        }
        NotPlayed::Waited(place, what)
    }

    /// A file of the home, for a session or a drive.
    fn file(&self, folder: &str, name: &str, kind: &str) -> PathBuf {
        self.home.join(folder).join(format!("{name}.{kind}"))
    }

    /// Starts the session of a script.
    fn start(&mut self, script: usize) -> Result<(), NotPlayed> {
        let session = self.plan.scripts[script].session.clone();
        let catcher = self.catcher.address().to_string();
        let fake = self.setup.fake.to_string_lossy().into_owned();
        let shim = |what: &str| {
            args::command_text(&[
                fake.clone(),
                "shim".to_owned(),
                what.to_owned(),
                "--to".to_owned(),
                catcher.clone(),
            ])
        };
        let hook = match &self.setup.hooks {
            Hooks::Caught => shim("hook"),
            Hooks::Command(argv) => args::command_text(argv),
        };
        let mut command = Command::new(&self.setup.fake);
        command.args(["--session-id", &session]);
        for name in args::VARIABLES {
            command.env_remove(name);
        }
        for (name, value) in &self.setup.variables {
            command.env(name, value);
        }
        command
            .env(HOME_VAR, self.server.home())
            .env(args::HOME, self.installed.folder())
            .env(args::CONDUCTOR, self.conductor.address().to_string());
        for surface in &self.plan.sessions[script].surfaces.0 {
            match surface {
                Surface::HookHttp => command.env(args::HOOK_HTTP, &catcher),
                Surface::HookCommand => command.env(args::HOOK_COMMAND, &hook),
                Surface::StatusLine => command.env(args::STATUS_LINE, shim("status-line")),
                Surface::Transcript => command.env(
                    args::TRANSCRIPT,
                    self.file("sessions", &session, "transcript.jsonl"),
                ),
                Surface::Telemetry => command.env(args::TELEMETRY, &catcher),
                Surface::Stream => &mut command,
            };
        }
        let out = File::create(self.file("sessions", &session, "out")).map_err(NotPlayed::Io)?;
        let err = File::create(self.file("sessions", &session, "err")).map_err(NotPlayed::Io)?;
        let at = self
            .group
            .start_with(&session, command, out.into(), err.into())
            .map_err(|error| {
                NotPlayed::Io(io::Error::new(
                    error.kind(),
                    format!("the session {session} did not start: {error}"),
                ))
            })?;
        self.started[script] = Some(at);
        Ok(())
    }

    /// Sends a session what a place sends it. The plan sends only to a session that runs: what a
    /// wait takes as the session comes to the wait, and a stop to the session that it ends.
    fn send(&mut self, one: &Sent) -> Result<(), NotPlayed> {
        if !self.setup.runner_starts_sessions {
            return Err(NotPlayed::Io(io::Error::new(
                io::ErrorKind::Unsupported,
                format!(
                    "the place {} sends {} to the session {}, and where the server starts the sessions the runner holds the input of none",
                    one.place,
                    conductor::named(&one.came),
                    self.plan.scripts[one.script].session
                ),
            )));
        }
        self.write(one.script, one.place, &one.came)
    }

    /// Writes one line on the standard input of the session of a script, and waits until its
    /// journal holds it: a session writes each line in the journal before it acts on it.
    fn write(&mut self, script: usize, place: u64, came: &Came) -> Result<(), NotPlayed> {
        let session = self.plan.scripts[script].session.clone();
        let line = native::input_of(came);
        let heard = Reached {
            session: session.clone(),
            version: self.installed.version(),
            what: line.clone(),
        }
        .text();
        self.journal.read_on();
        let before = self.journal.lines.len();
        let input = self.started[script]
            .and_then(|at| self.group.at(at))
            .and_then(process::Proc::input)
            .ok_or_else(|| {
                NotPlayed::Waited(
                    place,
                    format!("the session {session} has no standard input to send `{line}` to"),
                )
            })?;
        input
            .write_all(format!("{line}\n").as_bytes())
            .and_then(|()| input.flush())
            .map_err(|error| {
                NotPlayed::Waited(
                    place,
                    format!("the session {session} was not sent `{line}`: {error}"),
                )
            })?;
        let journal = &mut self.journal;
        let took = process::until(self.wait, TICK, || {
            journal.read_on();
            journal.lines[before..].contains(&heard).then_some(())
        });
        if took.is_some() {
            return Ok(());
        }
        Err(NotPlayed::Waited(
            place,
            format!(
                "the session {session} did not take `{line}` within {:?}: the journal of the installed harness does not hold it",
                self.wait
            ),
        ))
    }

    /// Does the drive of a place: a command line or a request. A steer is what the place sends.
    fn drive(&mut self, place: u64, drive: &Drive) -> Result<(), NotPlayed> {
        if let Some(line) = &drive.run {
            self.run(place, line)
        } else if let Some(api) = &drive.api {
            self.ask(place, api, drive.body.as_ref())
        } else {
            Ok(())
        }
    }

    /// Runs a command line of `hive` to its end, and keeps what it printed.
    fn run(&mut self, place: u64, line: &str) -> Result<(), NotPlayed> {
        let mut words = line.split_whitespace();
        if words.next() != Some("hive") {
            return Err(NotPlayed::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "the drive at the place {place} runs `{line}`, which is no command line of hive"
                ),
            )));
        }
        let Some(hive) = &self.setup.hive else {
            return Err(NotPlayed::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "the drive at the place {place} runs `{line}`, and the setup names no program hive"
                ),
            )));
        };
        let name = place.to_string();
        let printed = self.file("drives", &name, "out");
        let mut command = Command::new(hive);
        command.args(words);
        for variable in args::VARIABLES {
            command.env_remove(variable);
        }
        command.env(HOME_VAR, self.server.home());
        let out = File::create(&printed).map_err(NotPlayed::Io)?;
        let err = File::create(self.file("drives", &name, "err")).map_err(NotPlayed::Io)?;
        let at = self
            .group
            .start_with(
                &format!("hive at the place {place}"),
                command,
                out.into(),
                err.into(),
            )
            .map_err(|error| {
                NotPlayed::Io(io::Error::new(
                    error.kind(),
                    format!("`{line}` at the place {place} did not start: {error}"),
                ))
            })?;
        // Its input ends at once, and it has the wait of a drive to end.
        match self.group.end(at, self.drive_wait) {
            Ok(Ended::Exit(_)) => {}
            Ok(Ended::Killed) => {
                return Err(NotPlayed::Waited(
                    place,
                    format!(
                        "the command line `{line}` did not end within {:?}",
                        self.drive_wait
                    ),
                ));
            }
            Err(error) => {
                return Err(NotPlayed::Waited(
                    place,
                    format!("the command line `{line}` did not end: {error}"),
                ));
            }
        }
        let text = fs::read(&printed).map_err(NotPlayed::Io)?;
        self.printed
            .push(String::from_utf8_lossy(&text).into_owned());
        Ok(())
    }

    /// Sends a request to the server, and keeps its answer.
    fn ask(
        &mut self,
        place: u64,
        api: &str,
        body: Option<&serde_json::Value>,
    ) -> Result<(), NotPlayed> {
        let Some((method, target)) = api.trim().split_once(' ') else {
            return Err(NotPlayed::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "the drive at the place {place} calls `{api}`, which is no method and path, as `POST /v1/...`"
                ),
            )));
        };
        let body = body
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|error| NotPlayed::Io(io::Error::other(error)))?
            .unwrap_or_default();
        let address = self.server.address().to_string();
        let mut headers = vec![
            ("Host", address.clone()),
            ("Authorization", format!("Bearer {}", self.server.token())),
            ("Accept", http::JSON.to_owned()),
        ];
        if !body.is_empty() {
            headers.push(("Content-Type", http::JSON.to_owned()));
        }
        let answer = client::ask_within(
            &address,
            method,
            target.trim(),
            &headers,
            &body,
            self.drive_wait,
        )
        .map_err(|error| {
            NotPlayed::Waited(
                place,
                format!("the request `{api}` to the server at {address}: {error}"),
            )
        })?;
        self.answered.push((
            answer.status,
            String::from_utf8_lossy(&answer.body).into_owned(),
        ));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{BufRead, BufReader, Read};
    use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
    use std::process::{Child, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex, MutexGuard, PoisonError, mpsc};
    use std::thread::{self, JoinHandle};

    use hive_adapter::{Adapter, Control, Cx, Declaration, Input, ObserveError, Observed, Tested};
    use hive_core::clock::Clock;
    use hive_core::event::Source;
    use hive_core::time::Timestamp;
    use hive_rules::contract::{Answer, Point};
    use serde_json::Value;

    use super::*;
    use crate::fake::adapter::NativeAdapter;
    use crate::fake::args::PROGRAM_VAR;
    use crate::fake::args::live::{Process, Scratch, WAIT, the_program};
    use crate::fake::carry;
    use crate::fake::catch;
    use crate::fake::install::running_line;
    use crate::fake::native::Line;
    use crate::fake::script::Step;
    use crate::runner::bench;
    use crate::runner::conductor::{Ask, Grant};
    use crate::scenario::expand::expand;
    use crate::scenario::read::read;

    /// The head of each scenario of these tests.
    const HEAD: &str = "scenario: 1\nname: a test\nclock: simulated\nstart: 2030-01-07T08:00:00Z\n";

    /// What the server of a test answers to each request that it answers.
    const ANSWER: &str = "{\"heard\":true}";

    /// The token of the server of a test.
    const TOKEN: &str = "a-token-of-a-test";

    /// The wait of what a test means to fail: a drive that is not done, or a place that no session
    /// asks for. In [`a_drive_fails`] it is the wait of the drive alone, and the places have the
    /// kit's wait, [`WAIT`]; a test that means no session to ask for a place gives it to every
    /// place of its play, and so to the end of the play as well. It is short, since the test waits
    /// it out.
    const FAILS_WITHIN: Duration = Duration::from_secs(3);

    /// How long a session may take to end after its connection to the conductor ended: far past
    /// what it takes, and well within the minute that the shim of a command line waits for its
    /// answer, so that a session whose connection the shim holds fails the test before the shim
    /// ends.
    const ENDS_WITHIN: Duration = Duration::from_secs(20);

    /// The step at which a test looks again at what nothing signals: the files under `running/`,
    /// and the connection that the relay of a test waits for.
    const TICK: Duration = Duration::from_millis(5);

    /// The variable that makes the process of a test the runner of the play that the test
    /// watches. It holds the address of the test's server.
    const RUNNER: &str = "HIVE_TESTKIT_LEASHED_RUNNER";

    /// Three sessions whose steps take turns: a worker that its coordinator waits for, a wait that a
    /// follow-up ends, and a wait that a stop ends.
    const TURNS: &str = "sessions:\n  - id: coordinator\n    surfaces: [hook_http, hook_command, status_line, telemetry]\n    plays:\n      - prompt: Plan the work.\n      - spawn: worker\n      - pause: 20s\n      - usage: { input: 1200, cache_read: 4000, output: 300 }\n      - pause: 20s\n      - status\n      - wait: workers\n      - wait: follow_up\n      - tool: { name: Bash, input: ls }\n      - stop\n  - id: worker\n    parent: coordinator\n    starts: 5s\n    surfaces: [hook_http, telemetry]\n    plays:\n      - tool: { name: Bash, input: cargo test, takes: 20s }\n      - permission: { tool: Bash, input: git push }\n      - stop\n  - id: other\n    starts: 10s\n    plays:\n      - prompt: Look around.\n      - pause: 20s\n      - tool: { name: Read, input: notes.md }\n      - wait: stop\n      - end\ndrive:\n  - when: \"+2m\"\n    steer: follow_up\n    session: coordinator\n    text: Go on.\n  - when: \"+3m\"\n    steer: stop\n    session: other\n";

    /// Every kind of step that a session says over HTTP, and a generation after a rotation, which
    /// the runner starts as a process of its own.
    const KINDS: &str = "sessions:\n  - id: writer\n    surfaces: [hook_http, hook_command, status_line, telemetry]\n    plays:\n      - prompt: Write the chapter.\n      - work: { requests: 3, tools: 2, usage: { input: 900, cache_read: 3000, output: 200 }, over: 2m }\n      - limit: { window: five_hour, used_percent: 80, resets_in: 1h }\n      - status\n      - compact\n      - rotate: { why: context, from: handoff }\n      - tool: { name: Edit, input: chapter.md, result: edited }\n      - question: Which ending?\n      - stop\n  - id: reader\n    starts: 30s\n    plays:\n      - prompt: Read the draft.\n      - permission: { tool: Bash, input: git push }\n      - tool: { name: Bash, input: exit 1, fails: true }\n      - stop\n";

    /// A session that rotates and is steered twice, with a wait for a follow-up in each of its two
    /// generations, and a session that takes turns with both. The first follow-up comes at +30s,
    /// while the first generation waits for it, and the second at +1m, while the first generation
    /// still runs: the plan pairs it with the wait of the next generation, which starts at +1m50s
    /// and is sent the follow-up as it comes to that wait.
    const GENERATIONS: &str = "sessions:\n  - id: writer\n    surfaces: [hook_http, hook_command, status_line, telemetry]\n    plays:\n      - prompt: Draft the chapter.\n      - usage: { input: 900, cache_read: 3000, output: 200 }\n      - wait: follow_up\n      - tool: { name: Edit, input: chapter.md, takes: 20s }\n      - pause: 1m\n      - rotate: { why: context, from: handoff }\n      - prompt: Go on from the handoff.\n      - wait: follow_up\n      - tool: { name: Bash, input: make, takes: 20s }\n      - stop\n  - id: reader\n    starts: 10s\n    surfaces: [hook_http, telemetry]\n    plays:\n      - prompt: Read the draft.\n      - pause: 30s\n      - tool: { name: Read, input: draft.md }\n      - pause: 1m\n      - tool: { name: Read, input: notes.md }\n      - pause: 30s\n      - stop\ndrive:\n  - when: \"+30s\"\n    steer: follow_up\n    session: writer\n    text: Tighten the opening.\n  - when: \"+1m\"\n    steer: follow_up\n    session: writer\n    text: Now the ending.\n";

    /// A session that rotates, and a stop that the file pairs with the wait of its second
    /// generation but that comes at +1m, while the first generation runs: it ends the first
    /// generation then, and the second never starts. The steps of a second session come right
    /// after the stop.
    const STOPS: &str = "sessions:\n  - id: writer\n    surfaces: [hook_http, hook_command, status_line, telemetry]\n    plays:\n      - prompt: Draft the chapter.\n      - usage: { input: 900, cache_read: 3000, output: 200 }\n      - pause: 2m\n      - rotate: { why: context, from: handoff }\n      - prompt: Go on from the handoff.\n      - wait: stop\n      - end\n  - id: reader\n    starts: 10s\n    surfaces: [hook_http, telemetry]\n    plays:\n      - prompt: Read the draft.\n      - pause: 1m\n      - tool: { name: Read, input: draft.md }\n      - pause: 1m\n      - stop\ndrive:\n  - when: \"+1m\"\n    steer: stop\n    session: writer\n";

    /// The plan of a scenario.
    fn planned(text: &str) -> Plan {
        let scenario = read(Path::new("test.yaml"), text)
            .unwrap_or_else(|why| panic!("the scenario of the test does not read: {why}"));
        expand(&scenario)
            .unwrap_or_else(|why| panic!("the scenario of the test does not expand: {why}"))
    }

    /// A clock of a play, which the conductor sets at each place.
    fn clock() -> Arc<SimulatedClock> {
        let zero =
            Timestamp::from_unix_millis(0).unwrap_or_else(|error| panic!("0 is a time: {error:?}"));
        Arc::new(SimulatedClock::new(zero))
    }

    /// The setup of a play of this plan on this clock: the runner starts the sessions, `hive` is
    /// the program of the fake harness, whose shim stands in for a command line that sends a
    /// request and prints the answer, and a drive has the wait of a place.
    fn setup(plan: &Plan, place_wait: Duration, clock: &Arc<SimulatedClock>) -> Setup {
        let start = Timestamp::from_unix_millis(plan.start_ms)
            .unwrap_or_else(|error| panic!("the start of the plan is no time: {error:?}"));
        clock.set(start);
        Setup {
            fake: the_program(),
            hive: Some(the_program()),
            runner_starts_sessions: true,
            place_wait_ms: millis(place_wait),
            drive_wait_ms: None,
            clock: Arc::clone(clock),
            hooks: Hooks::Caught,
            variables: Vec::new(),
        }
    }

    /// A wait in milliseconds, as a setup takes it.
    fn millis(wait: Duration) -> u64 {
        u64::try_from(wait.as_millis()).unwrap_or(u64::MAX)
    }

    /// The setup of a play whose drive the test means to fail: each place has the kit's wait,
    /// and a drive [`FAILS_WITHIN`].
    fn a_drive_fails(plan: &Plan, clock: &Arc<SimulatedClock>) -> Setup {
        Setup {
            drive_wait_ms: Some(millis(FAILS_WITHIN)),
            ..setup(plan, WAIT, clock)
        }
    }

    /// A play that the test expects to be played.
    fn played(plan: &Plan, server: &Recorder, setup: &Setup) -> Played {
        play(plan, server, setup).unwrap_or_else(|why| panic!("the play failed: {why:?}"))
    }

    /// The place and the words of a play that failed on a place that was not done.
    fn waited(result: Result<Played, NotPlayed>) -> (u64, String) {
        match result {
            Err(NotPlayed::Waited(place, what)) => (place, what),
            other => panic!("the play did not fail on a place that was not done: {other:?}"),
        }
    }

    /// The place of the first drive of a plan.
    fn drive_place(plan: &Plan) -> u64 {
        plan.drives
            .first()
            .map(|(place, _)| place.turn_of)
            .unwrap_or_else(|| panic!("the plan of the test has no drive"))
    }

    /// The line of the native dialect that some bytes hold.
    fn line_of(bytes: &[u8]) -> Line {
        serde_json::from_slice(bytes).unwrap_or_else(|error| {
            panic!(
                "{:?} is no line of the native dialect: {error}",
                String::from_utf8_lossy(bytes)
            )
        })
    }

    /// The line of the native dialect that one thing said holds.
    fn line(one: &Emitted) -> Line {
        line_of(&one.bytes)
    }

    /// One input of an adapter: its source and its bytes.
    type Given = (Source, Vec<u8>);

    /// The adapter of the native dialect, which also notes each input that it observes, in the
    /// order it came.
    struct Noting {
        native: NativeAdapter,
        given: Arc<Mutex<Vec<Given>>>,
    }

    impl Adapter for Noting {
        fn declaration(&self) -> &Declaration {
            self.native.declaration()
        }

        fn observe(&self, input: Input<'_>, cx: &Cx<'_>) -> Result<Observed, ObserveError> {
            self.given
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((input.source.clone(), input.bytes.to_vec()));
            self.native.observe(input, cx)
        }

        fn reply(&self, point: Point, answer: &Answer, tested: Option<&Tested>) -> Vec<u8> {
            self.native.reply(point, answer, tested)
        }

        fn control(&self) -> Option<&dyn Control> {
            self.native.control()
        }
    }

    /// What the bench gives the adapter of a plan: the plan played by `bench::play_with` in the
    /// native dialect, with its adapter for each harness, which notes each input, and each input
    /// in the order it came.
    fn bench_gave(plan: &Plan) -> Vec<Given> {
        let given = Arc::new(Mutex::new(Vec::new()));
        let noted = Arc::clone(&given);
        let adapter_of = move |harness: &str| -> Arc<dyn Adapter> {
            let name = harness.parse().unwrap_or_else(|error| {
                panic!("the plan of the test names the harness `{harness}`: {error:?}")
            });
            Arc::new(Noting {
                native: NativeAdapter::observing(name),
                given: Arc::clone(&noted),
            })
        };
        let native =
            |_: &str| -> Box<dyn crate::fake::dialect::Dialect> { Box::new(native::Native) };
        bench::play_with(plan, &adapter_of, &native)
            .unwrap_or_else(|why| panic!("the plan of the test does not play on the bench: {why}"));
        std::mem::take(&mut *given.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The inputs of the sources that go over HTTP to the catcher, in their order: the sources of
    /// the surfaces that a carrier sends to a path.
    fn over_http(given: &[Given]) -> Vec<Given> {
        let sources: Vec<Source> = Surface::ALL
            .iter()
            .filter(|surface| carry::path_of(**surface).is_some())
            .map(|surface| surface.source())
            .collect();
        given
            .iter()
            .filter(|(source, _)| sources.contains(source))
            .cloned()
            .collect()
    }

    /// What the catcher of a play took, in the order it came, each as the input that it is to an
    /// adapter: the source of its surface and its bytes.
    fn caught(played: &Played) -> Vec<Given> {
        played
            .caught
            .iter()
            .map(|one| (one.surface.source(), one.bytes.clone()))
            .collect()
    }

    /// Each input by its session, the count of its step, its moment and its source: what places
    /// it in the order of a play.
    fn keys(given: &[Given]) -> Vec<String> {
        given
            .iter()
            .map(|(source, bytes)| {
                let line = line_of(bytes);
                format!(
                    "{} {} {:?} {source:?}",
                    line.session, line.count, line.moment
                )
            })
            .collect()
    }

    /// Inputs, each as a line that a failing test shows: its source and its bytes.
    fn shown(given: &[Given]) -> Vec<String> {
        given
            .iter()
            .map(|(source, bytes)| format!("{source:?} {}", String::from_utf8_lossy(bytes)))
            .collect()
    }

    /// One request that the server of a test took.
    #[derive(Clone, PartialEq, Eq, Debug)]
    struct Heard {
        method: String,
        target: String,
        authorization: Option<String>,
        body: String,
        /// The time of the clock of the play as it came.
        at: Timestamp,
    }

    /// What the server of a test does with a request that it read.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Answering {
        /// It answers with [`ANSWER`].
        Answers,
        /// It gives no answer, and holds the connection until it is dropped.
        Holds,
    }

    /// What the threads of the server of a test share.
    #[derive(Default)]
    struct Taken {
        heard: Vec<Heard>,
        /// The connections that it holds without an answer.
        held: Vec<Arc<TcpStream>>,
    }

    /// A server of the loopback for a test, which is the server of a play: it keeps each request
    /// with the time of the clock of the play as it came, and answers it or holds it.
    struct Recorder {
        address: SocketAddr,
        home: Home,
        taken: Arc<(Mutex<Taken>, Condvar)>,
        stopping: Arc<AtomicBool>,
        accept: Option<JoinHandle<()>>,
    }

    impl Recorder {
        fn start(clock: &Arc<SimulatedClock>, answering: Answering) -> Self {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
                .unwrap_or_else(|error| panic!("the server of the test did not start: {error}"));
            let address = listener
                .local_addr()
                .unwrap_or_else(|error| panic!("the address of the server of the test: {error}"));
            let taken = Arc::new((Mutex::new(Taken::default()), Condvar::new()));
            let stopping = Arc::new(AtomicBool::new(false));
            let accept = {
                let (taken, stopping, clock) =
                    (Arc::clone(&taken), Arc::clone(&stopping), Arc::clone(clock));
                thread::spawn(move || {
                    for stream in listener.incoming() {
                        if stopping.load(Ordering::SeqCst) {
                            break;
                        }
                        let Ok(stream) = stream else {
                            continue;
                        };
                        let (taken, clock) = (Arc::clone(&taken), Arc::clone(&clock));
                        thread::spawn(move || serve(stream, &taken, &clock, answering));
                    }
                })
            };
            Self {
                address,
                home: Home::new("server").unwrap_or_else(|error| {
                    panic!("the home of the server of the test was not made: {error}")
                }),
                taken,
                stopping,
                accept: Some(accept),
            }
        }

        fn taken(&self) -> MutexGuard<'_, Taken> {
            self.taken.0.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// The requests that it took, in their order.
        fn heard(&self) -> Vec<Heard> {
            self.taken().heard.clone()
        }

        /// Waits within `wait` until it holds a connection, and gives whether it does.
        fn holds_within(&self, wait: Duration) -> bool {
            let (lock, changed) = &*self.taken;
            let taken = lock.lock().unwrap_or_else(PoisonError::into_inner);
            let (taken, _) = changed
                .wait_timeout_while(taken, wait, |taken| taken.held.is_empty())
                .unwrap_or_else(PoisonError::into_inner);
            !taken.held.is_empty()
        }

        /// Whether it holds connections and the client ended each within `wait`: a process that
        /// ends ends its connections.
        fn held_ended_within(&self, wait: Duration) -> bool {
            let held = self.taken().held.clone();
            !held.is_empty() && held.iter().all(|stream| ended_within(stream, wait))
        }
    }

    impl Server for Recorder {
        fn address(&self) -> SocketAddr {
            self.address
        }

        fn token(&self) -> String {
            TOKEN.to_owned()
        }

        fn home(&self) -> &Path {
            self.home.folder()
        }
    }

    impl Drop for Recorder {
        /// Wakes the accept with a connection of its own, waits for it, and ends that connection
        /// with a reset then ([`catch::wake`]), and ends every connection that it holds.
        fn drop(&mut self) {
            self.stopping.store(true, Ordering::SeqCst);
            let accept = self.accept.take();
            let _ = catch::wake(self.address, WAIT, || {
                if let Some(accept) = accept {
                    let _ = accept.join();
                }
            });
            for stream in std::mem::take(&mut self.taken().held) {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }

    /// Serves one connection: reads its request with the framing of the kit, keeps it, and
    /// answers it or holds it.
    fn serve(
        stream: TcpStream,
        taken: &(Mutex<Taken>, Condvar),
        clock: &SimulatedClock,
        answering: Answering,
    ) {
        let _ = stream.set_read_timeout(Some(WAIT));
        let Ok(request) = http::read_request(&mut BufReader::new(&stream)) else {
            return;
        };
        let heard = Heard {
            method: request.head.method.clone(),
            target: request.head.target.clone(),
            authorization: request
                .head
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("authorization"))
                .map(|(_, value)| value.clone()),
            body: String::from_utf8_lossy(&request.body.bytes()).into_owned(),
            at: clock.now(),
        };
        let stream = Arc::new(stream);
        {
            let (lock, changed) = taken;
            let mut taken = lock.lock().unwrap_or_else(PoisonError::into_inner);
            taken.heard.push(heard);
            if answering == Answering::Holds {
                taken.held.push(Arc::clone(&stream));
            }
            changed.notify_all();
        }
        if answering == Answering::Answers {
            let _ = http::write_answer(
                &mut &*stream,
                200,
                vec![("Connection", "close".to_owned())],
                Some(http::JSON.to_owned()),
                ANSWER.as_bytes(),
                false,
                None,
            );
            let _ = stream.shutdown(Shutdown::Write);
            let _ = (&*stream).read(&mut [0; 1]);
        }
    }

    /// Whether the client of a connection ended it within `wait`: a read gives its end, or the
    /// reset of a process that ended.
    fn ended_within(stream: &TcpStream, wait: Duration) -> bool {
        let _ = stream.set_read_timeout(Some(wait.max(Duration::from_millis(1))));
        let mut reader = stream;
        match reader.read(&mut [0; 1]) {
            Ok(0) => true,
            Ok(_) => false,
            Err(error) => !matches!(
                error.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
            ),
        }
    }

    #[test]
    fn a_live_play_has_the_order_of_the_bench() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!("{HEAD}{TURNS}"));
        let bench = keys(&over_http(&bench_gave(&plan)));
        let turns = bench
            .windows(2)
            .filter(|pair| pair[0].split(' ').next() != pair[1].split(' ').next())
            .count();
        assert!(
            turns >= 6,
            "the sessions of the test take turns {turns} times on the bench, which shows little of an order: {bench:#?}"
        );
        let played = played(&plan, &server, &setup(&plan, WAIT, &clock));
        assert_eq!(
            keys(&caught(&played)),
            bench,
            "the catcher took the things of the sessions in another order than the bench gave them to the adapter: look at Conductor::play_to and the schedule in crates/hive-testkit/src/runner/conductor.rs, and at Live::places in play.rs"
        );
        assert_eq!(
            played.exits.len(),
            plan.scripts.len(),
            "every session ended: {:?}",
            played.exits
        );
        assert!(
            played.exits.iter().all(|(_, code)| *code == 0),
            "a session ended with a code other than 0: {:?}",
            played.exits
        );
    }

    #[test]
    fn a_live_play_gives_the_catcher_what_the_bench_gave_the_adapter() {
        for scenario in [TURNS, KINDS] {
            let clock = clock();
            let server = Recorder::start(&clock, Answering::Answers);
            let plan = planned(&format!("{HEAD}{scenario}"));
            let bench = shown(&over_http(&bench_gave(&plan)));
            let played = played(&plan, &server, &setup(&plan, WAIT, &clock));
            assert_eq!(
                shown(&caught(&played)),
                bench,
                "the catcher did not take what the bench gave the adapter from the sources that go over HTTP, byte for byte: look at Live::start in crates/hive-testkit/src/runner/play.rs"
            );
            assert_eq!(
                played.exits.len(),
                plan.scripts.len(),
                "every generation ran as a process of its own: {:?}",
                played.exits
            );
        }
    }

    /// A steer goes to the generation of the wait that the plan pairs it with, in a live play as on
    /// the bench: the first follow-up of [`GENERATIONS`] to the first generation, and the second,
    /// sent before the next generation starts, to the next as it comes to its wait: the runner
    /// holds it until then. The steps of both generations come in the order of the bench, with
    /// the bytes of the bench.
    #[test]
    fn a_live_play_steers_a_later_generation_as_the_bench_does() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!("{HEAD}{GENERATIONS}"));
        let next = plan
            .scripts
            .iter()
            .find(|script| script.session == "writer.g2")
            .and_then(|script| script.steps.first())
            .map(|timed| timed.turn_of)
            .unwrap_or_else(|| panic!("the plan of the test has no second generation of writer"));
        let [first, second] = [0, 1].map(|at| {
            plan.drives
                .get(at)
                .map(|(place, _)| place.turn_of)
                .unwrap_or_else(|| panic!("the plan of the test has no drive {at}"))
        });
        assert!(
            first < next && second < next,
            "the follow-ups come at the places {first} and {second}, and the second generation starts at the place {next}: both are to come before it, so that the second waits for the generation of its wait"
        );
        let bench = over_http(&bench_gave(&plan));
        let played = played(&plan, &server, &setup(&plan, WAIT, &clock));
        let caught = caught(&played);
        assert_eq!(
            keys(&caught),
            keys(&bench),
            "the catcher took the things of the generations in another order than the bench gave them to the adapter: look at Schedule::of in crates/hive-testkit/src/runner/conductor.rs, which sends what a wait takes as the plan pairs it, and at Live::send in play.rs"
        );
        assert_eq!(
            shown(&caught),
            shown(&bench),
            "the catcher did not take what the bench gave the adapter from the sources that go over HTTP, byte for byte: look at Schedule::of in crates/hive-testkit/src/runner/conductor.rs"
        );
        assert!(
            played.exits.len() == plan.scripts.len()
                && played.exits.iter().all(|(_, code)| *code == 0),
            "every generation ran as a process of its own and ended with 0: {:?}",
            played.exits
        );
    }

    /// A stop that no wait takes ends the generation that runs, in a live play as on the bench:
    /// the stop of [`STOPS`] ends the first generation of the writer, which ends before the next
    /// step of the reader, and the second generation never starts.
    #[test]
    fn a_live_play_stops_a_session_as_the_bench_does() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!("{HEAD}{STOPS}"));
        let stop = drive_place(&plan);
        let next = plan
            .scripts
            .iter()
            .find(|script| script.session == "writer.g2")
            .and_then(|script| script.steps.first())
            .map(|timed| timed.turn_of)
            .unwrap_or_else(|| panic!("the plan of the test has no second generation of writer"));
        assert!(
            stop < next,
            "the stop comes at the place {stop}, and the second generation starts at {next}: the stop is to come before it"
        );
        let bench = over_http(&bench_gave(&plan));
        let played = played(&plan, &server, &setup(&plan, WAIT, &clock));
        let caught = caught(&played);
        assert_eq!(
            keys(&caught),
            keys(&bench),
            "the catcher took the things of the sessions in another order than the bench gave them to the adapter: look at Schedule::of and Conductor::settle in crates/hive-testkit/src/runner/conductor.rs"
        );
        assert_eq!(
            shown(&caught),
            shown(&bench),
            "the catcher did not take what the bench gave the adapter from the sources that go over HTTP, byte for byte"
        );
        let mut exits: Vec<&str> = played
            .exits
            .iter()
            .map(|(session, _)| session.as_str())
            .collect();
        exits.sort_unstable();
        assert_eq!(
            exits,
            ["reader", "writer"],
            "the first generation of the writer and the reader ran, and the second generation never started: {:?}",
            played.exits
        );
        assert!(
            played.exits.iter().all(|(_, code)| *code == 0),
            "a session ended with a code other than 0: {:?}",
            played.exits
        );
    }

    #[test]
    fn a_drive_runs_at_its_place() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    surfaces: [hook_http]\n    plays:\n      - prompt: Begin.\n      - pause: 30s\n      - tool: {{ name: Bash, input: ls }}\n      - wait: follow_up\n      - tool: {{ name: Bash, input: pwd }}\n      - stop\n  - id: two\n    starts: 2m30s\n    surfaces: [hook_http]\n    plays:\n      - prompt: Begin too.\n      - pause: 1m\n      - tool: {{ name: Bash, input: date }}\n      - stop\ndrive:\n  - when: \"+1m\"\n    run: hive shim hook --to {}\n  - when: \"+2m\"\n    api: POST /v1/drive\n    body: {{ word: two }}\n  - when: \"+3m\"\n    steer: follow_up\n    session: one\n    text: Again.\n",
            server.address()
        ));
        let played = played(&plan, &server, &setup(&plan, WAIT, &clock));
        let at = |after_ms: i64| {
            Timestamp::from_unix_millis(plan.start_ms + after_ms)
                .unwrap_or_else(|error| panic!("a time of the test: {error:?}"))
        };
        let heard = server.heard();
        assert_eq!(
            heard
                .iter()
                .map(|one| (one.method.as_str(), one.target.as_str(), one.at))
                .collect::<Vec<_>>(),
            [
                ("POST", "/hook/command", at(60_000)),
                ("POST", "/v1/drive", at(120_000)),
            ],
            "the command line and the request each reach the server once, while the clock of the play stands at the time of their place: look at Live::drive in crates/hive-testkit/src/runner/play.rs"
        );
        assert_eq!(
            heard[1].body, "{\"word\":\"two\"}",
            "the body of the request"
        );
        assert_eq!(
            heard[1].authorization.as_deref(),
            Some(format!("Bearer {TOKEN}").as_str()),
            "the request carries the token of the server"
        );
        assert_eq!(played.printed, [ANSWER], "what the command line printed");
        assert_eq!(
            played.answered,
            [(200, ANSWER.to_owned())],
            "the answer to the request"
        );
        let lines: Vec<Line> = played.caught.iter().map(line).collect();
        let prompt = |text: &str| Step::Prompt {
            text: text.into(),
            nobody: false,
        };
        let again = lines
            .iter()
            .position(|line| line.step == prompt("Again."))
            .unwrap_or_else(|| panic!("no hook took the follow-up: {lines:#?}"));
        assert!(
            again > 0
                && lines[again - 1].step == prompt("Begin too.")
                && lines.get(again + 1).is_some_and(
                    |after| matches!(&after.step, Step::Tool { input, .. } if input == "pwd")
                ),
            "the follow-up came between the place before it, the prompt of two, and the place after it, the next tool call of one: {lines:#?}"
        );
    }

    #[test]
    fn a_place_that_is_not_done_fails_with_what_did_not_come() {
        let clock = clock();
        let holder = Recorder::start(&clock, Answering::Holds);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - stop\n"
        ));
        let mut by_the_server = setup(&plan, FAILS_WITHIN, &clock);
        by_the_server.runner_starts_sessions = false;
        let (place, what) = waited(play(&plan, &holder, &by_the_server));
        assert!(
            place == 1
                && what.contains("did not ask for its place 1 within")
                && what.contains("it never said anything to the conductor"),
            "a session that no one starts fails its first place, and the failure says that it never came: {place} {what}"
        );
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - pause: 5m\n      - stop\ndrive:\n  - when: \"+1m\"\n    run: hive shim hook --to {}\n",
            holder.address()
        ));
        let (place, what) = waited(play(&plan, &holder, &a_drive_fails(&plan, &clock)));
        assert!(
            place == drive_place(&plan)
                && what.contains(&format!(
                    "the command line `hive shim hook --to {}` did not end within {FAILS_WITHIN:?}",
                    holder.address()
                )),
            "a command line that does not end fails its place within the wait of a drive, and the failure names it: {place} {what}"
        );
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - pause: 5m\n      - stop\ndrive:\n  - when: \"+1m\"\n    api: GET /v1/nothing\n"
        ));
        let (place, what) = waited(play(&plan, &holder, &a_drive_fails(&plan, &clock)));
        assert!(
            place == drive_place(&plan)
                && what.contains("the request `GET /v1/nothing`")
                && what.contains(&format!("within {FAILS_WITHIN:?}")),
            "a request that gets no answer fails its place within the wait of a drive, and the failure names it and what did not come: {place} {what}"
        );
    }

    #[test]
    fn a_failed_play_leaves_no_process() {
        let clock = clock();
        let holder = Recorder::start(&clock, Answering::Holds);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - wait: follow_up\n      - stop\n  - id: two\n    starts: 10s\n    plays:\n      - prompt: Begin too.\n      - pause: 5m\n      - stop\ndrive:\n  - when: \"+1m\"\n    run: hive shim hook --to {}\n  - when: \"+2m\"\n    steer: follow_up\n    session: one\n    text: Again.\n",
            holder.address()
        ));
        let (place, what) = waited(play(&plan, &holder, &a_drive_fails(&plan, &clock)));
        assert_eq!(
            place,
            drive_place(&plan),
            "the play fails at the command line that does not end, with one session in a wait and one between two places, and leaves no process, else it fails with what is left: {what}"
        );
        assert!(
            holder.held_ended_within(FAILS_WITHIN),
            "the command line that did not end still holds its connection after the play: look at the end of play in crates/hive-testkit/src/runner/play.rs"
        );
    }

    /// How long the relay of [`a_session_that_the_server_started_is_waited_for_at_the_end`] holds
    /// the end of the play: long beside the moment between the end of the conductor and the
    /// runner's look at what is left, and short beside [`WAIT`], which bounds the wait of the
    /// runner at the end of that test.
    const HELD: Duration = Duration::from_secs(1);

    /// A relay between a session that a test starts and the conductor of a play: it passes every
    /// line both ways, and holds the end of the play for [`HELD`], tells `passed`, and only then
    /// passes it on. So the session takes the end, and removes its file under `running/`, well
    /// after the conductor ended. Its connection to the conductor ends with the session's. It
    /// waits for the session within [`WAIT`], and its threads end with the connection of the
    /// session, which ends with its process. Each socket is shared by the two threads that use it,
    /// and cloned by neither.
    fn holds_the_end(conductor: SocketAddr, passed: mpsc::Sender<()>) -> SocketAddr {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap_or_else(|error| panic!("the relay of the test found no port: {error}"));
        let address = listener
            .local_addr()
            .unwrap_or_else(|error| panic!("the address of the relay of the test: {error}"));
        listener.set_nonblocking(true).unwrap_or_else(|error| {
            panic!("the relay of the test does not wait by looks: {error}")
        });
        thread::spawn(move || {
            let Some((session, _)) = process::until(WAIT, TICK, || listener.accept().ok()) else {
                return;
            };
            // On Windows and macOS a connection that the listener takes does not block, as the
            // listener does not, and the relay reads it by blocking.
            if session.set_nonblocking(false).is_err() {
                return;
            }
            let Ok(led) = TcpStream::connect_timeout(&conductor, WAIT) else {
                return;
            };
            let _ = (session.set_nodelay(true), led.set_nodelay(true));
            let (session, led) = (Arc::new(session), Arc::new(led));
            {
                let (session, led) = (Arc::clone(&session), Arc::clone(&led));
                thread::spawn(move || {
                    let _ = io::copy(&mut &*session, &mut &*led);
                    let _ = led.shutdown(Shutdown::Both);
                });
            }
            let mut lines = BufReader::new(&*led);
            loop {
                let mut line = String::new();
                match lines.read_line(&mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if serde_json::from_str::<Grant>(line.trim_end()).ok() == Some(Grant::End) {
                    process::pause(HELD);
                    // Told before the session can take the end, so the test that is told reads
                    // it before anything that the end makes.
                    let _ = passed.send(());
                }
                if (&*session).write_all(line.as_bytes()).is_err() {
                    break;
                }
            }
            let _ = session.shutdown(Shutdown::Write);
        });
        address
    }

    /// A play that fails at a place ends the sessions that wait for their next place. A session
    /// that the server started ends as it takes the end of the play, and removes its file under
    /// `running/` then: the runner waits for that, or for its connection to end, before it reads
    /// what is left, so the play fails with what did not come and leaves nothing. In a play that
    /// passes, no session waits for the end of the play: each ends with its script, after its last
    /// place. So the test is of a play that fails. The test stands in for the server: it
    /// starts the session `one` itself, through a relay that holds the end of the play, and stands
    /// in for `two` with a connection that asks the conductor for the place 0, which no place is,
    /// and says nothing more. The grant of the place of `two` fails at once then, while `one`
    /// waits for its next place. Each place has the kit's wait, [`WAIT`], which the process of
    /// `one` has to start in and the runner to wait for its end in.
    #[test]
    fn a_session_that_the_server_started_is_waited_for_at_the_end() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - pause: 1m\n      - stop\n  - id: two\n    starts: 10s\n    plays:\n      - prompt: Look around.\n      - stop\n"
        ));
        let by_the_server = Setup {
            runner_starts_sessions: false,
            ..setup(&plan, WAIT, &clock)
        };
        let (passed, heard) = mpsc::channel();
        let mut session = None;
        let failed = play_with(&plan, &server, &by_the_server, |conductor, harness| {
            let relay = holds_the_end(conductor, passed);
            session = Some(Process::start(
                &["--session-id", "one"],
                &[
                    (args::HOME, harness.as_os_str().to_owned()),
                    (args::CONDUCTOR, relay.to_string().into()),
                ],
            ));
            let mut asks = TcpStream::connect_timeout(&conductor, WAIT).unwrap_or_else(|error| {
                panic!("the test did not connect to the conductor for the session two: {error}")
            });
            let ask = serde_json::to_string(&Ask::Ready {
                session: "two".into(),
                turn_of: 0,
            })
            .unwrap_or_else(|error| panic!("an ask is JSON: {error}"));
            asks.write_all(format!("{ask}\n").as_bytes())
                .and_then(|()| asks.shutdown(Shutdown::Write))
                .unwrap_or_else(|error| {
                    panic!("the test did not ask the conductor for the place 0 of the session two: {error}")
                });
        });
        match failed {
            Err(NotPlayed::Waited(_, what)) => assert!(
                what.contains("the session two asked for its place 0 where its place"),
                "the play fails at the place of the session two, which asked for the place 0: {what}"
            ),
            other => panic!(
                "the play of a session that the server started, which takes the end of the play {HELD:?} after the conductor ended, fails at once at the first place of the session two, which asked for the place 0, and leaves nothing: {other:?}. The end of play in crates/hive-testkit/src/runner/play.rs waits until the connection of the session ended or its file under running/ went before it reads what is left"
            ),
        }
        assert!(
            heard.try_recv().is_ok(),
            "the play returned before the session was passed the end of the play, so the test held nothing of the wait at the end"
        );
        let (_, code) = session
            .as_mut()
            .unwrap_or_else(|| panic!("the test started no session"))
            .rest();
        assert_eq!(code, 0, "the session ended as it took the end of the play");
    }

    /// The exit codes of a play are of the sessions that the runner started: a session that the
    /// server started has none, since nothing tells the runner how it ended. The test stands in for
    /// the server and starts the one session itself.
    #[test]
    fn a_play_gives_no_exit_code_of_a_session_that_the_server_started() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - stop\n"
        ));
        let by_the_server = Setup {
            runner_starts_sessions: false,
            ..setup(&plan, WAIT, &clock)
        };
        let mut session = None;
        let played = play_with(&plan, &server, &by_the_server, |conductor, harness| {
            session = Some(Process::start(
                &["--session-id", "one"],
                &[
                    (args::HOME, harness.as_os_str().to_owned()),
                    (args::CONDUCTOR, conductor.to_string().into()),
                ],
            ));
        })
        .unwrap_or_else(|why| {
            panic!("the play of a session that the server started failed: {why:?}")
        });
        let (_, code) = session
            .as_mut()
            .unwrap_or_else(|| panic!("the test started no session"))
            .rest();
        assert_eq!(code, 0, "the session ended with the code of its script");
        assert!(
            played.exits.is_empty(),
            "the runner gives no exit code of a session that it did not start: {:?}",
            played.exits
        );
    }

    /// A play that failed at a place and left a process says both: what did not come, and what was
    /// left. The process stands for a session that the server started and that never came to the
    /// conductor: its file under `running/`, written as the installed harness writes it.
    #[test]
    fn a_play_that_failed_and_left_a_process_says_both() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - stop\n"
        ));
        let by_the_server = Setup {
            runner_starts_sessions: false,
            ..setup(&plan, FAILS_WITHIN, &clock)
        };
        let failed = play_with(&plan, &server, &by_the_server, |_, harness| {
            Installed::at(harness.to_owned())
                .run("one", &running_line("one", None, &[]))
                .unwrap_or_else(|error| {
                    panic!("the test did not write the file of a session under running/: {error}")
                });
        });
        match failed {
            Err(NotPlayed::Left {
                left,
                after: Some(after),
            }) => {
                assert_eq!(
                    left,
                    ["running/one"],
                    "what was left: the file of the session that never came"
                );
                assert!(
                    matches!(&*after, NotPlayed::Waited(1, what) if what.contains("did not ask for its place 1")),
                    "the play says why it failed before its end, at its place 1: {after:?}"
                );
            }
            other => panic!(
                "a play that failed at its place 1 and left a process did not say both, what did not come and what was left: {other:?}"
            ),
        }
    }

    /// The name of [`shows_its_home`] among the tests of this executable.
    fn shows_its_home_test() -> String {
        let path = module_path!();
        format!(
            "{}::shows_its_home",
            path.split_once("::").map_or(path, |(_, inside)| inside)
        )
    }

    /// The command line of [`a_command_line_finds_the_home_of_its_server`]: this test executable,
    /// run with this test alone, prints the home of Hive that it was given, between `<` and `>`.
    /// It prints nothing where it was given none, as in a run of every test.
    #[test]
    #[ignore = "a command line that a test of this module runs; it prints only the home that it was given"]
    fn shows_its_home() {
        if let Some(home) = std::env::var_os(HOME_VAR) {
            println!("\nthe home of Hive: <{}>", Path::new(&home).display());
        }
    }

    #[test]
    fn a_command_line_finds_the_home_of_its_server() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - pause: 2m\n      - stop\ndrive:\n  - when: \"+1m\"\n    run: \"hive {} --exact --ignored --nocapture\"\n",
            shows_its_home_test()
        ));
        let the_test_is_hive =
            Setup {
                hive: Some(std::env::current_exe().unwrap_or_else(|error| {
                    panic!("the test does not know its own program: {error}")
                })),
                ..setup(&plan, WAIT, &clock)
            };
        let played = played(&plan, &server, &the_test_is_hive);
        let home = format!("<{}>", server.home().display());
        assert!(
            played.printed.len() == 1 && played.printed[0].contains(&home),
            "a command line runs with {HOME_VAR} naming the home of the server of the play, where it finds the server and not the person's own: it printed {:?}, where it prints the home {home}",
            played.printed
        );
    }

    /// The variable that names the file where [`keeps_its_hooks`] keeps what it is given.
    const KEPT: &str = "HIVE_TESTKIT_KEPT_HOOKS";

    /// The name of [`keeps_its_hooks`] among the tests of this executable.
    fn keeps_its_hooks_test() -> String {
        let path = module_path!();
        format!(
            "{}::keeps_its_hooks",
            path.split_once("::").map_or(path, |(_, inside)| inside)
        )
    }

    /// The command hook of [`a_hook_goes_to_the_command_of_the_setup_in_the_dialect_of_its_variables`]:
    /// this test executable, run with this test alone, appends a line to the file that [`KEPT`]
    /// names, with the home of Hive that it was given and the input of the hook on its standard
    /// input, and answers nothing of its own. It does nothing where no file was named, as in a run
    /// of every test.
    #[test]
    #[ignore = "a command hook that a test of this module runs; it keeps only what it was given"]
    fn keeps_its_hooks() {
        let Some(kept) = std::env::var_os(KEPT) else {
            return;
        };
        let mut input = String::new();
        io::stdin()
            .read_to_string(&mut input)
            .unwrap_or_else(|error| panic!("the hook reads no input: {error}"));
        let home = std::env::var_os(HOME_VAR).map(|home| home.to_string_lossy().into_owned());
        let line = serde_json::json!({ "home": home, "input": input }).to_string();
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(kept)
            .unwrap_or_else(|error| panic!("the hook opens no file to keep it in: {error}"));
        writeln!(file, "{line}").unwrap_or_else(|error| panic!("the hook keeps no line: {error}"));
    }

    #[test]
    fn a_hook_goes_to_the_command_of_the_setup_in_the_dialect_of_its_variables() {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    harness: claude-code\n    surfaces: [hook_command]\n    plays:\n      - prompt: Begin.\n      - stop\n      - end\n"
        ));
        let scratch = Scratch::new();
        let kept = scratch.path().join("kept.jsonl");
        let test = std::env::current_exe()
            .unwrap_or_else(|error| panic!("the test does not know its own program: {error}"));
        let to_the_test = Setup {
            hooks: Hooks::Command(vec![
                test.to_string_lossy().into_owned(),
                keeps_its_hooks_test(),
                "--exact".to_owned(),
                "--ignored".to_owned(),
                "--nocapture".to_owned(),
            ]),
            variables: vec![
                (args::DIALECT.to_owned(), "claude-code".into()),
                (KEPT.to_owned(), kept.clone().into_os_string()),
            ],
            ..setup(&plan, WAIT, &clock)
        };
        let played = played(&plan, &server, &to_the_test);
        assert!(
            played.caught.is_empty(),
            "the catcher of the play takes no hook that went to the command of the setup: {:?}",
            played.caught
        );
        let text = fs::read_to_string(&kept)
            .unwrap_or_else(|error| panic!("the command of the setup kept no hook: {error}"));
        let lines: Vec<Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).expect("a kept line is JSON"))
            .collect();
        let points: Vec<String> = lines
            .iter()
            .map(|line| {
                let input: Value = serde_json::from_str(line["input"].as_str().unwrap_or_default())
                    .unwrap_or_default();
                input["hook_event_name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            })
            .collect();
        assert_eq!(
            points,
            ["SessionStart", "SessionEnd"],
            "the session speaks the dialect that a variable of the setup names, to the command of the setup: {text}"
        );
        let home = server.home().to_string_lossy().into_owned();
        assert!(
            lines.iter().all(|line| line["home"] == home.as_str()),
            "a command hook runs with {HOME_VAR} naming the home of the server of the play, {home}: {text}"
        );
    }

    /// The journal is read on from where it was read: each line comes once, whole, and a line
    /// whose end has not come yet waits for it. The file is the one that the harness writes.
    #[test]
    fn the_journal_is_read_on_from_where_it_was_read() {
        let scratch = Scratch::new();
        let installed = Installed::at(scratch.path().to_owned());
        let mut journal = Journal::new(scratch.path().join(JOURNAL));
        journal.read_on();
        assert!(
            journal.lines.is_empty(),
            "a journal that is not there holds nothing"
        );
        let reached = |what: &str| Reached {
            session: "one".into(),
            version: None,
            what: what.into(),
        };
        let reach = |what: &str| {
            installed
                .reach(&reached(what))
                .unwrap_or_else(|error| panic!("the harness did not write its journal: {error}"));
        };
        reach("first");
        journal.read_on();
        reach("second");
        let third = reached("third").text();
        let (head, tail) = third.split_at(third.len() / 2);
        let mut file = fs::OpenOptions::new()
            .append(true)
            .open(scratch.path().join(JOURNAL))
            .unwrap_or_else(|error| panic!("the journal of the test does not open: {error}"));
        let mut append = |text: &str| {
            file.write_all(text.as_bytes())
                .unwrap_or_else(|error| panic!("the test did not write the journal: {error}"));
        };
        append(head);
        journal.read_on();
        assert_eq!(
            journal.lines,
            [reached("first").text(), reached("second").text()],
            "each whole line once, in its order, and no line whose end has not come"
        );
        append(&format!("{tail}\n"));
        journal.read_on();
        assert_eq!(
            journal.lines,
            installed.reached(),
            "the journal as read on holds what the installed harness says it holds"
        );
    }

    /// The runner of the play of [`a_session_ends_with_its_connection_while_another_harness_runs`],
    /// in a process of its own: two sessions between two places, and a command line that asks
    /// the test's server at `address`, which gives no answer, so that the runner waits for it.
    fn leashed_runner(address: &str) {
        let clock = clock();
        let server = Recorder::start(&clock, Answering::Answers);
        let plan = planned(&format!(
            "{HEAD}sessions:\n  - id: one\n    plays:\n      - prompt: Begin.\n      - pause: 5m\n      - stop\n  - id: two\n    starts: 10s\n    plays:\n      - prompt: Begin too.\n      - pause: 5m\n      - stop\ndrive:\n  - when: \"+1m\"\n    run: hive shim hook --to {address}\n"
        ));
        let _ = play(&plan, &server, &setup(&plan, WAIT, &clock));
    }

    /// The process of the runner in [`a_session_ends_with_its_connection_while_another_harness_runs`],
    /// killed where the test ends before it did.
    struct Runner(Child);

    impl Runner {
        /// Kills the runner alone, with no word to the processes that it started, and waits for
        /// its end.
        fn kill(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    impl Drop for Runner {
        fn drop(&mut self) {
            self.kill();
        }
    }

    /// The folder `running/` of the installed harness of the play that a runner plays with its
    /// temporary folder at `folder`.
    fn running_under(folder: &Path) -> PathBuf {
        let home = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .find(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("hive-play-"))
            })
            .unwrap_or_else(|| panic!("the runner made no home under {}", folder.display()));
        home.join("harness").join("running")
    }

    /// The names of the files in a folder.
    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The test is the runner where [`RUNNER`] names the address of the test's server. Else it
    /// starts itself as the runner, with the temporary folder of the runner in a folder of the
    /// test, waits until the runner waits for its command line, and kills the runner alone.
    #[test]
    fn a_session_ends_with_its_connection_while_another_harness_runs() {
        if let Ok(address) = std::env::var(RUNNER) {
            leashed_runner(&address);
            return;
        }
        let program = the_program();
        let scratch = Scratch::new();
        let holder = Recorder::start(&clock(), Answering::Holds);
        let path = module_path!();
        let test = format!(
            "{}::a_session_ends_with_its_connection_while_another_harness_runs",
            path.split_once("::").map_or(path, |(_, inside)| inside)
        );
        let errors = scratch.path().join("runner.err");
        let exe = std::env::current_exe()
            .unwrap_or_else(|error| panic!("the test does not know its own program: {error}"));
        let err = fs::File::create(&errors)
            .unwrap_or_else(|error| panic!("the file of the runner's errors: {error}"));
        let mut runner = Runner(
            Command::new(exe)
                .args([test.as_str(), "--exact", "--nocapture", "--test-threads=1"])
                .env(RUNNER, holder.address().to_string())
                .env(PROGRAM_VAR, &program)
                .env("TMP", scratch.path())
                .env("TEMP", scratch.path())
                .env("TMPDIR", scratch.path())
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(err)
                .spawn()
                .unwrap_or_else(|error| panic!("the runner did not start: {error}")),
        );
        assert!(
            holder.holds_within(WAIT),
            "the runner did not run its command line within {WAIT:?}: it wrote {}",
            fs::read_to_string(&errors).unwrap_or_default()
        );
        let running = running_under(scratch.path());
        assert_eq!(
            names_in(&running).len(),
            2,
            "both sessions run while the runner waits for its command line"
        );
        runner.kill();
        // A thread looks at `running/` between pauses, and the test waits for its word on a
        // channel, whose timeout is the bound. A count of pauses is none: on Windows a pause of
        // `TICK` lasts a tick of the system's timer, about 15 ms, as measured, and the bound has to
        // pass well before the command line ends by its own wait.
        let (said, heard) = mpsc::channel();
        let looking = Arc::new(AtomicBool::new(true));
        {
            let (running, looking) = (running.clone(), Arc::clone(&looking));
            thread::spawn(move || {
                while looking.load(Ordering::SeqCst) {
                    if names_in(&running).is_empty() {
                        let _ = said.send(());
                        return;
                    }
                    process::pause(TICK);
                }
            });
        }
        let ended = heard.recv_timeout(ENDS_WITHIN).is_ok();
        looking.store(false, Ordering::SeqCst);
        assert!(
            ended,
            "the sessions {:?} still ran {ENDS_WITHIN:?} after the process that held their connections to the conductor ended, while a harness process that it started after them ran: that process holds a handle of their connections, as a clone of a socket on Windows is inherited",
            names_in(&running)
        );
        assert!(
            !holder.held_ended_within(Duration::from_millis(20)),
            "the command line ended with the runner, so the test shows nothing of a harness process that runs on"
        );
        drop(holder);
    }
}
