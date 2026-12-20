//! The part `launched`: the sessions that the daemon launched, held across its restarts.
//!
//! At its start the part makes the control of Claude Code over the daemon's spawn
//! ([`super::spawn::KeeperSpawn`]), whose keepers are the program in its mode [`KEEP`], and takes
//! up again each session that it kept ([`KEPT`] in the session's folder under `sessions` of the
//! home). It holds each such session at once, so that a command may name it, and takes them up one
//! after another on one thread of its own: a keeper that does not answer is asked again for up to a
//! minute, and holds back the sessions after it for that long. The control follows such a session's
//! stream from its first byte, so the intake is given every line again: the events of the stream
//! have the ids that the harness's own ids derive, so the store takes each once, and no line that
//! the session wrote while no daemon ran is lost.
//!
//! A kept session whose reach does not read, as one that another build wrote, is said in the log
//! and left as it is: it is neither taken up nor ended. A kept session whose folder holds neither
//! its keeper's reach nor its stream was cut before its keeper started, and is forgotten. A session
//! whose keeper no longer runs is given from its stream's file, and then forgotten once what its
//! keeper left of its tree is ended, since a keeper gone is no tree ended: on Linux and macOS the
//! part ends the harness's group, only where the group is surely of the session's tree
//! (`left::end`); on Windows, where the keeper's job ends the tree as it closes,
//! the part ends the harness where it still runs, and keeps the session and asks again where it
//! cannot (`end_left_tree`). A session whose keeper runs and did not answer is no session gone:
//! the part keeps it, says so in the daemon's log, and asks again after a pause that grows from
//! [`AGAIN_FIRST`] to [`AGAIN_LONGEST`] by the daemon's clock. A session kept for a tree that may
//! run is asked again after a pause of its own that grows to [`AGAIN_TREE_LONGEST`], and what the
//! part says of it is said once, and again only where it changes. The keeper and the harness are
//! each named by their ids and the starts that the keeper recorded ([`Record`]), and a start is
//! only compared for equality with the start of the process that holds the id now, never ordered
//! against another reading of the clock, so that no change of the clock makes another process the
//! keeper or the harness. The spawn takes on Windows any process that holds the keeper's id for the
//! keeper; a process that Windows created at another time than the keeper recorded of itself is
//! not the keeper, and the part takes such a session up as one whose keeper no longer runs
//! (`not_the_keeper`).
//!
//! A launch keeps what reaches its session in the session's folder before the keeper starts, so
//! that a daemon killed at any step of the launch leaves the session to its next start, and the
//! part holds the session from then on. The context of observation that the part hands the
//! control answers the tree of each session that the part holds, so the events of its stream carry
//! the run and the agent that its launch was placed in from its first line. A launch
//! whose folder is there already is refused, so that an id of the harness drawn again never takes
//! the folder of another session. A launch that fails removes what it kept, where the folder
//! holds no reach of a keeper and no record of a tree; where it holds one, the next start takes the
//! session up or ends what is left of it.
//!
//! The commands of the sessions ([`super::commands`]) are checked under the lock of the hub and
//! recorded on the writer of the store. What a command asks of a session is done on a thread of
//! the part's own, once the event that records it is kept: the thread waits for the writer to keep
//! what came before it, and does the act only where the log then holds that event. A command whose
//! record the store did not keep does nothing.
//!
//! A part that stops, or that the daemon drops as a killed daemon would, takes nothing more of the
//! streams that it followed: the sessions run on in their keepers, and the next start of the part
//! takes them up again. The followers of a part that stops while its process goes on run on until
//! their sessions end or their keepers go, each holding a place of its keeper. A command whose
//! record is kept and which the part did not do before the daemon was killed is not done after the
//! restart: the log holds the command, and the session did not take it.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use serde::{Deserialize, Serialize};

use hive_adapter::{
    Control, ControlError, Cx, Declaration, EndedTurn, HarnessVersion, IdScope, Known, Launch,
    Observed, Reach, Sink, Standing, Steer, Tested, Tree,
};
use hive_claude::launch::control::{ClaudeControl, Definitions, Logins, Observing, Seams, id_of};
use hive_claude::launch::spawn::{Held, Spawn};
use hive_core::clock::{Clock, Entropy};
use hive_core::event::EventId;
use hive_core::id::{AgentId, ExternalId, NodeId, RunId, SessionId, TurnId};
use hive_core::placement::AccountRef;
use hive_core::spine::EndCause;

use super::commands::{Commands, LaunchSeams, Recorded};
#[cfg(target_os = "linux")]
use super::keeper::boot;
use super::keeper::{REACH, Record, STREAM, TREE};
use super::spawn::{AGAIN_MOST, AGAIN_PACE, KeeperSpawn};
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::parts::{Part, With};
use crate::daemon::served::Write;

/// The word of the program's mode `keep`, in which it runs the keeper of one session
/// ([`super::keeper::run`]).
pub const KEEP: &str = "keep";

/// The file in a session's folder in which the part keeps what it holds of the session ([`Kept`]).
pub const KEPT: &str = "launched.json";

/// The folder of the home that holds the launched sessions' own folders.
pub const SESSIONS: &str = "sessions";

/// The first pause, in milliseconds by the daemon's clock, before the part asks again to take up a
/// session whose keeper did not answer. Each pause after it is twice as long, up to
/// [`AGAIN_LONGEST`].
pub const AGAIN_FIRST: u64 = 1_000;

/// The longest pause, in milliseconds by the daemon's clock, before the part asks again to take up
/// a session whose keeper did not answer.
pub const AGAIN_LONGEST: u64 = 60_000;

/// The longest pause, in milliseconds by the daemon's clock, before the part asks again for the end
/// of the tree of a session whose keeper is gone, where a process of the tree may run that the part
/// could not end: an hour, since what holds the harness's id then, often a process of another user
/// of which Windows does not tell, may hold it for as long as it runs.
pub const AGAIN_TREE_LONGEST: u64 = 3_600_000;

/// What the part keeps of a session that it launched, in the session's folder, so that the part
/// that starts next holds it again: Hive's ids of the session, its run and its agent, and the
/// reach that the control gave, which no event holds.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// Hive's id of the session.
    pub session: SessionId,
    /// The run of the session.
    pub run: RunId,
    /// The agent of the session.
    pub agent: AgentId,
    /// The reach that the control gave for the session.
    pub reach: String,
}

/// The program that runs a keeper, with the words before which it runs one and the variables it
/// starts with besides the daemon's own.
#[derive(Clone, Debug)]
pub struct Keeper {
    /// The program.
    pub program: PathBuf,
    /// The words before which it runs a keeper.
    pub words: Vec<OsString>,
    /// The variables that it starts with besides the daemon's own.
    pub vars: Vec<(OsString, OsString)>,
    /// How long, in milliseconds by the daemon's clock, a follower asks again a keeper that closes
    /// its asks unanswered: [`AGAIN_MOST`] unless a test makes it shorter.
    pub again_most: u64,
}

impl Keeper {
    /// This program in its mode [`KEEP`]: the keeper of the daemon.
    ///
    /// # Errors
    ///
    /// Where the system does not say where this program is.
    pub fn this_program() -> io::Result<Self> {
        Ok(Self {
            program: std::env::current_exe()?,
            words: vec![KEEP.into()],
            vars: Vec::new(),
            again_most: AGAIN_MOST,
        })
    }
}

/// Where what the control made of a launched session's lines goes: the daemon's intake, which
/// takes each observation once its batch is kept.
pub trait Intake: Send + Sync {
    /// Takes what the control made of one line of the session `session`, in the order of its
    /// lines.
    fn take(&self, session: SessionId, observed: Observed);
}

/// What the part is given besides what the daemon gives every part ([`With`]): the keeper, the
/// declaration of the adapter, the context of observation, the intake, the source of randomness of
/// made ids, and the seams of a launch.
pub struct Given {
    /// The program that runs a keeper.
    pub keeper: Keeper,
    /// The declaration of the adapter of Claude Code.
    pub declaration: Declaration,
    /// The context in which the lines of the sessions are observed.
    pub observing: Arc<dyn Observing>,
    /// Where what the control made of the lines goes.
    pub intake: Arc<dyn Intake>,
    /// The source of randomness of the ids that the part makes.
    pub entropy: Arc<dyn Entropy>,
    /// The seams of a launch, each given by the block that owns its truth.
    pub seams: LaunchSeams,
}

/// The part `launched`.
pub struct Launched {
    shared: Arc<Shared>,
}

/// What the part and its commands share.
pub(super) struct Shared {
    pub(super) given: Given,
    pub(super) running: Mutex<Option<Running>>,
}

/// The part while it runs.
pub(super) struct Running {
    /// The sessions that the part holds, by Hive's id.
    pub(super) held: BTreeMap<SessionId, Holding>,
    /// Where the commands hand what they ask of a session.
    acts: Sender<Act>,
    /// Open while the part runs: the intake takes nothing once it is shut.
    open: Arc<AtomicBool>,
    /// The thread that does what the commands ask.
    worker: Option<JoinHandle<()>>,
    /// Held while the part runs: the thread that takes up the kept sessions ends its pause once
    /// this is dropped.
    _awake: Sender<()>,
    /// The daemon's log, in which the commands say what they do not tell the client.
    pub(super) diagnostics: Diagnostics,
}

/// A session that the part holds.
#[derive(Clone, Debug)]
pub(super) struct Holding {
    /// What the part keeps of it.
    pub(super) kept: Kept,
    /// The session's own folder.
    folder: PathBuf,
    /// The token of the version that the session started with, where the declaration gives one.
    tested: Option<Tested>,
}

/// What a command asks of a session, done once its record is kept.
pub(super) struct Act {
    /// The event that records the command.
    pub(super) record: Recorded,
    /// What it asks.
    pub(super) what: What,
}

/// What a command asks.
pub(super) enum What {
    /// A launch of a new session, which the part then holds.
    Launch(Box<Launch>, Kept),
    /// A prompt under its id.
    Prompt(SessionId, String, ExternalId),
    /// An interrupt.
    Interrupt(SessionId),
    /// A stop, after which the part holds the session no more.
    Stop(SessionId),
}

impl Launched {
    /// The part, given this.
    pub fn new(given: Given) -> Self {
        Self {
            shared: Arc::new(Shared {
                given,
                running: Mutex::new(None),
            }),
        }
    }

    /// The commands of the sessions, which answer over what the part holds.
    pub fn commands(&self) -> Commands {
        Commands::over(Arc::clone(&self.shared))
    }

    /// Hive's ids of the sessions that the part holds now.
    pub fn held(&self) -> Vec<SessionId> {
        self.shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|running| running.held.keys().copied().collect())
            .unwrap_or_default()
    }

    /// Shuts the part as a killed daemon leaves it: its streams give nothing more, its threads
    /// take no command and take up no session, and nothing of its sessions changes. The thread
    /// that takes up the kept sessions is not waited for, since an attach may wait a minute for a
    /// keeper: it does nothing more once the part is shut, which it reads under the lock. The
    /// followers of the streams are not ended: each runs on until its session ends or its keeper
    /// goes, and gives its sink nothing more (the module doc).
    fn shut(&self) {
        let running = {
            let mut running = self
                .shared
                .running
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(running) = running.as_ref() {
                running.open.store(false, Ordering::SeqCst);
            }
            running.take()
        };
        if let Some(mut running) = running {
            drop(running.acts);
            if let Some(worker) = running.worker.take() {
                let _ = worker.join();
            }
        }
    }
}

impl Drop for Launched {
    fn drop(&mut self) {
        self.shut();
    }
}

/// A seam of a launch that the daemon was not given: a launch never reaches it, since the
/// commands refuse a launch while a seam is missing ([`super::commands`]).
struct NotGiven;

impl Logins for NotGiven {
    fn login(
        &self,
        _: Option<&hive_core::placement::AccountRef>,
    ) -> io::Result<hive_claude::launch::env::Login> {
        Err(io::Error::other("the daemon is given no logins"))
    }
}

impl Definitions for NotGiven {
    fn definition(&self, _: &Launch) -> io::Result<hive_claude::launch::args::Definition> {
        Err(io::Error::other("the daemon is given no definitions"))
    }
}

/// The sink of one session: the intake, while the part runs.
struct SessionSink {
    session: SessionId,
    intake: Arc<dyn Intake>,
    open: Arc<AtomicBool>,
}

impl Sink for SessionSink {
    fn take(&self, observed: Observed) {
        if self.open.load(Ordering::SeqCst) {
            self.intake.take(self.session, observed);
        }
    }
}

/// The context of observation that the part hands the control: the daemon's, in which the part
/// itself answers the tree of each session that it holds, by the harness's id from which Hive's id
/// of the session derives. So the events of a launched session's stream carry the run and the
/// agent that its launch was placed in, whatever the daemon's context knows of the launch.
struct Answering {
    shared: Arc<Shared>,
}

impl Observing for Answering {
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        self.shared.given.observing.with(&mut |cx| {
            let known = Answered {
                shared: &self.shared,
                node: cx.node,
                known: cx.known,
            };
            observe(&Cx::new(cx.node, cx.clock, cx.entropy, &known).with_person(cx.person));
        });
    }
}

/// What Hive knows of the sessions in the context of [`Answering`].
struct Answered<'a> {
    shared: &'a Shared,
    node: NodeId,
    known: &'a dyn Known,
}

impl Known for Answered<'_> {
    fn session(&self, harness_id: &ExternalId) -> Option<Tree> {
        let declaration = &self.shared.given.declaration;
        let scope = match declaration.session_ids {
            IdScope::Node => Some(self.node),
            IdScope::Everywhere => None,
        };
        let session = SessionId::derived(&declaration.harness, scope, harness_id);
        holding(self.shared, session)
            .map(|holding| Tree::new(holding.kept.run, holding.kept.agent, session))
            .or_else(|| self.known.session(harness_id))
    }

    fn ended(&self, session: SessionId) -> Option<EndCause> {
        self.known.ended(session)
    }

    fn started(&self, session: SessionId) -> bool {
        self.known.started(session)
    }

    fn standing(&self, session: SessionId) -> Standing {
        self.known.standing(session)
    }

    fn turn_ends(&self, session: SessionId, turn: TurnId) -> Vec<EndedTurn> {
        self.known.turn_ends(session, turn)
    }

    fn account(&self, session: SessionId) -> Option<AccountRef> {
        self.known.account(session)
    }
}

impl Part for Launched {
    fn name(&self) -> &'static str {
        "launched"
    }

    fn start(&mut self, with: &With<'_>) -> io::Result<()> {
        self.shut();
        let given = &self.shared.given;
        let sessions = with.home.join(SESSIONS);
        let mut spawn = KeeperSpawn::new(
            given.keeper.program.clone(),
            given.keeper.words.clone(),
            Arc::clone(with.clock),
            with.diagnostics.clone(),
        )
        .with_again_most(given.keeper.again_most);
        for (name, value) in &given.keeper.vars {
            spawn = spawn.with_var(name.clone(), value.clone());
        }
        let spawn = Arc::new(spawn);
        let control = Arc::new(ClaudeControl::new(
            given.declaration.clone(),
            Seams {
                spawn: Arc::clone(&spawn) as Arc<dyn Spawn>,
                logins: given
                    .seams
                    .logins
                    .clone()
                    .unwrap_or_else(|| Arc::new(NotGiven)),
                definitions: given
                    .seams
                    .definitions
                    .clone()
                    .unwrap_or_else(|| Arc::new(NotGiven)),
                program: given.seams.program.clone().unwrap_or_default(),
                sessions: sessions.clone(),
                observing: Arc::new(Answering {
                    shared: Arc::clone(&self.shared),
                }),
            },
        ));
        let open = Arc::new(AtomicBool::new(true));
        let mut held = BTreeMap::new();
        for (folder, kept) in kept_in(&sessions, with.diagnostics) {
            if !reads(&kept.reach) {
                with.diagnostics.say(format!(
                    "launched: the reach of the session {} in {} does not read; the session is neither taken up again nor ended",
                    kept.session,
                    folder.display()
                ));
                continue;
            }
            let tested = tested_of(&given.declaration, &kept.reach);
            held.insert(
                kept.session,
                Holding {
                    kept,
                    folder,
                    tested,
                },
            );
        }
        let kept: Vec<SessionId> = held.keys().copied().collect();
        let (acts, taken) = mpsc::channel();
        let worker = Worker {
            shared: Arc::clone(&self.shared),
            control: Arc::clone(&control),
            spawn,
            sessions,
            writer: Arc::clone(with.writer),
            reader: with.log.reader()?,
            diagnostics: with.diagnostics.clone(),
            open: Arc::clone(&open),
        };
        let (awake, pauses) = mpsc::channel();
        let attacher = Attacher {
            shared: Arc::clone(&self.shared),
            control,
            clock: Arc::clone(with.clock),
            diagnostics: with.diagnostics.clone(),
            open: Arc::clone(&open),
        };
        // The part runs before either thread starts, so that each finds what it holds.
        let mut running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let worker = std::thread::Builder::new()
            .name("hive-launched".into())
            .spawn(move || worker.run(&taken))?;
        *running = Some(Running {
            held,
            acts,
            open: Arc::clone(&open),
            worker: Some(worker),
            _awake: awake,
            diagnostics: with.diagnostics.clone(),
        });
        drop(running);
        if let Err(error) = std::thread::Builder::new()
            .name("hive-launched-attach".into())
            .spawn(move || attacher.run(kept, &pauses))
        {
            self.shut();
            return Err(error);
        }
        Ok(())
    }

    fn stop(&mut self) {
        self.shut();
    }
}

impl Running {
    /// Hands `act` to the thread of the part.
    pub(super) fn hand(&self, act: Act) {
        let _ = self.acts.send(act);
    }
}

/// The token of the version of the session that `reach` reaches, where the declaration gives one.
fn tested_of(declaration: &Declaration, reach: &str) -> Option<Tested> {
    let held: Held = serde_json::from_str(reach).ok()?;
    let version = HarnessVersion::from_reported(&held.version).ok()?;
    declaration.tested(&version).ok()
}

/// Whether `reach` reads as a reach of the control: the harness's id of its session, its version
/// and its folder. One that does not, as one that another build wrote, says nothing of whether its
/// session runs, so the part neither takes it up nor ends it.
fn reads(reach: &str) -> bool {
    serde_json::from_str::<Held>(reach).is_ok_and(|held| {
        ExternalId::from_reported(&held.session).is_ok()
            && HarnessVersion::from_reported(&held.version).is_ok()
    })
}

/// Whether nothing is at `path`, as the system says it: a path that it cannot look at is no path
/// known to be gone.
fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

/// What the part kept in each folder of `sessions`, with the folder. A record that does not read
/// is said in the log and left where it is.
fn kept_in(sessions: &Path, diagnostics: &Diagnostics) -> Vec<(PathBuf, Kept)> {
    let Ok(entries) = fs::read_dir(sessions) else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    for entry in entries.flatten() {
        let folder = entry.path();
        let Ok(bytes) = fs::read(folder.join(KEPT)) else {
            continue;
        };
        match serde_json::from_slice::<Kept>(&bytes) {
            Ok(record) => kept.push((folder, record)),
            Err(error) => diagnostics.say(format!(
                "launched: the record of a session in {} does not read ({error}); the session is not taken up again",
                folder.display()
            )),
        }
    }
    kept
}

/// What [`end_left_tree`] did of the tree of a session whose keeper no longer runs.
struct Left {
    /// Whether the session may be forgotten: nothing of its tree runs that the part could end.
    forget: bool,
    /// What the part says of it in the daemon's log, where it says anything.
    words: Option<String>,
}

/// Ends what a keeper that no longer runs left of its tree in `folder`, where it is surely of the
/// session's tree, and says whether the session may be forgotten, with what to say of it: a keeper
/// gone is no tree ended (#750). On Linux and macOS the harness's group is ended (`left::end`).
/// On Windows the keeper's job ends the tree as the job closes, which the end of the keeper's
/// process does not prove: the harness is ended where the process of its id was created at the
/// start that the keeper recorded, which no change of the clock moves, and a process of its id
/// created at another time is another one, under which nothing of the tree runs. Where the harness
/// runs and cannot be ended, where Windows does not tell, and where the record holds no start of
/// the harness, as one of an earlier build, while a process holds its id, the session is kept,
/// with the record of its tree, and asked again: an id alone ends nothing.
fn end_left_tree(folder: &Path) -> Left {
    let Ok(bytes) = fs::read(folder.join(TREE)) else {
        return Left {
            forget: true,
            words: None,
        };
    };
    let Ok(record) = serde_json::from_slice::<Record>(&bytes) else {
        return Left {
            forget: true,
            words: Some(format!(
                "launched: the record of the tree in {} does not read; nothing of the tree is ended",
                folder.display()
            )),
        };
    };
    #[cfg(unix)]
    let (said, forget) = if left::end(&record, keeper_in(folder)) {
        ("the group of its harness that it left is ended", true)
    } else {
        (
            "no group of its harness runs that is surely of its tree, and nothing is ended",
            true,
        )
    };
    #[cfg(windows)]
    let (said, forget) = {
        use processes::Created;
        match (processes::created(record.harness), record.start) {
            (Created::None, _) => ("no harness of its tree runs", true),
            (Created::At(at), Some(start)) if at != start => (
                "the process that holds the id of its harness was created at another time than the harness, so no harness of its tree runs, and nothing is ended",
                true,
            ),
            (Created::At(at), Some(_)) if processes::end(record.harness, at) => {
                ("the harness that it left ran, and is ended", true)
            }
            (Created::At(_), None) => (
                "a process holds the id of its harness, which the record of an earlier build names by no start, so it is not ended; the session is kept and asked again",
                false,
            ),
            _ => (
                "a harness of its tree may run and is not ended; the session is kept and asked again",
                false,
            ),
        }
    };
    if forget {
        let _ = fs::remove_file(folder.join(TREE));
        let _ = fs::remove_file(folder.join(REACH));
    }
    Left {
        forget,
        words: Some(format!(
            "launched: the keeper of the session in {} no longer runs; {said}",
            folder.display()
        )),
    }
}

/// The id of the keeper of the session in `folder`, from the reach that it wrote, whose bytes are
/// wiped once read: on Linux and macOS also the id of the session that it made.
fn keeper_in(folder: &Path) -> Option<u32> {
    #[derive(Deserialize)]
    struct KeeperOf {
        keeper: u32,
    }
    fs::read(folder.join(REACH)).ok().and_then(|mut bytes| {
        let of = serde_json::from_slice::<KeeperOf>(&bytes).ok();
        bytes.fill(0);
        std::hint::black_box(&bytes);
        of.map(|of| of.keeper)
    })
}

/// Whether the process that holds the id of the keeper of the session in `folder`, which its reach
/// names, is surely not that keeper: Windows created it at another time than the keeper recorded of
/// itself in the record of its tree, as where Windows gave the id of a keeper gone to another
/// process, often after a restart of the system. The two times are compared only for equality, so
/// that no change of the clock makes a live keeper another process, or another process the keeper.
/// The spawn takes any process that holds the id for the keeper (#750), and would keep such a
/// session for as long as that process runs. Where the record holds no start of the keeper, as one
/// of an earlier build, or of a keeper gone before its harness ran, and where Windows does not
/// tell, the process is taken for the keeper. On Linux and macOS the spawn does not ask for the
/// keeper's process.
fn not_the_keeper(folder: &Path) -> bool {
    #[cfg(windows)]
    {
        let recorded = fs::read(folder.join(TREE))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
            .and_then(|record| record.keeper_start);
        matches!(
            (keeper_in(folder).map(processes::created), recorded),
            (Some(processes::Created::At(at)), Some(start)) if at != start
        )
    }
    #[cfg(not(windows))]
    {
        let _ = folder;
        false
    }
}

/// Whether the process of an id ended, and its end, which the standard library does not give.
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "OpenProcess, WaitForSingleObject and TerminateProcess, by which Windows opens the process of an id, tells whether it ended, and ends it"
)]
mod processes {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};

    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
        TerminateProcess, WaitForSingleObject,
    };

    use super::super::keeper::windows::created as created_at;

    /// When the process that holds an id was created.
    pub(super) enum Created {
        /// No process that runs holds the id.
        None,
        /// The one that holds it was created then, as the keeper records a start
        /// (`keeper::start_of`).
        At(u64),
        /// Windows does not tell.
        Unknown,
    }

    /// The process of `id`, opened with `rights` and the right to wait for it, where one holds it.
    fn open(id: u32, rights: u32) -> Result<OwnedHandle, Created> {
        if id == 0 {
            return Err(Created::Unknown);
        }
        // SAFETY: the call takes numbers and gives a handle or null.
        let handle = unsafe { OpenProcess(rights | PROCESS_SYNCHRONIZE, 0, id) };
        if handle.is_null() {
            let error = std::io::Error::last_os_error();
            return Err(
                if error.raw_os_error() == i32::try_from(ERROR_INVALID_PARAMETER).ok() {
                    Created::None
                } else {
                    Created::Unknown
                },
            );
        }
        // SAFETY: the handle is open and nothing else owns it, so it is closed once.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    /// When the process `process` was created, or `None` where it ended.
    fn created_of(process: &OwnedHandle) -> Created {
        // SAFETY: the handle is open, with the right to wait for the process.
        if unsafe { WaitForSingleObject(process.as_raw_handle(), 0) } == WAIT_OBJECT_0 {
            return Created::None;
        }
        created_at(process).map_or(Created::Unknown, Created::At)
    }

    /// When the process that holds the id `id` was created.
    pub(super) fn created(id: u32) -> Created {
        match open(id, PROCESS_QUERY_LIMITED_INFORMATION) {
            Ok(process) => created_of(&process),
            Err(created) => created,
        }
    }

    /// How long [`end`] waits for the end of the process that it ended, which Windows ends after
    /// the call returns: as the tree of a session waits for its processes (`tree.rs`).
    const ENDED_WITHIN_MILLIS: u32 = 5_000;

    /// Ends the process that holds the id `id` where Windows created it at `at`, and says whether
    /// it ended, within [`ENDED_WITHIN_MILLIS`].
    pub(super) fn end(id: u32, at: u64) -> bool {
        let Ok(process) = open(id, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE) else {
            return false;
        };
        if !matches!(created_of(&process), Created::At(created) if created == at) {
            return false;
        }
        // A process that ends already refuses the call, and is ended all the same.
        // SAFETY: the handle is open with the right to end the process, which its creation just
        // named the harness.
        let _ = unsafe { TerminateProcess(process.as_raw_handle(), 1) };
        // SAFETY: the handle is open, with the right to wait for the process.
        unsafe {
            WaitForSingleObject(process.as_raw_handle(), ENDED_WITHIN_MILLIS) == WAIT_OBJECT_0
        }
    }
}

/// The end of a tree that a killed keeper left, on Linux and macOS.
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "killpg, kill, getsid, the information of a process and the listing of a process group on macOS, the calls of the system that signal a group, say whether a process runs and name its session and its group, which the standard library does not give"
)]
pub(super) mod left {
    use super::super::keeper::{Record, start_of};

    /// Kills the group of the recorded harness where it is surely of the session's tree, and says
    /// whether it did. The group is of the tree where its leader is the harness, the process of
    /// the recorded id that started when the record says; or, once that process ended and
    /// the system reaped it, as a harness does that ends at the end of its input once its keeper
    /// is killed, where a process of the group runs in the session that the keeper made, named by
    /// `keeper`, the keeper's id. The system gives no process an id while a group or a
    /// session of that id lives, so a process of that group in that session is of the tree, as
    /// long as the keeper's id still names the keeper or no process at all: where another process
    /// runs under it, both ids may have been given again since the tree ended, and the session of
    /// that id is that process's, so the session names nothing of the tree. A process that runs
    /// under the keeper's id is the keeper only where it started when the record says
    /// (`keeper_start`). The ids 0 and 1 are refused: `killpg(0)` signals the caller's own group,
    /// and 1 is the system's first process. On Linux, where a start counts from the boot of the
    /// system, a record of another boot names nothing that runs, and nothing is ended.
    pub(crate) fn end(record: &Record, keeper: Option<u32>) -> bool {
        #[cfg(target_os = "linux")]
        if record.boot.is_some() && record.boot != super::boot() {
            return false;
        }
        let Some(group) = id_of(record.harness) else {
            return false;
        };
        let leader = record.start.is_some() && start_of(record.harness) == record.start;
        let left = keeper.and_then(id_of).is_some_and(|session| {
            keeper_or_none(session, record.keeper_start) && in_session(group, session)
        });
        if leader || left {
            // SAFETY: killpg only sends a signal to the group of the recorded harness, which the
            // start of its leader or the session of one of its processes just named the tree's.
            unsafe {
                libc::killpg(group, libc::SIGKILL);
            }
        }
        leader || left
    }

    /// The id of a process, a group or a session of the system, where it may name one that a
    /// launch made: not 0 or 1, and within the system's ids.
    pub(crate) fn id_of(id: u32) -> Option<libc::pid_t> {
        libc::pid_t::try_from(id).ok().filter(|id| *id > 1)
    }

    /// Whether the keeper's id `keeper` names no process that runs, or the keeper itself, the
    /// process that started at `start`. A zombie runs no more, and holds its session's id.
    fn keeper_or_none(keeper: libc::pid_t, start: Option<u64>) -> bool {
        if !lives(keeper) {
            return true;
        }
        let Ok(id) = u32::try_from(keeper) else {
            return false;
        };
        start.is_some() && start_of(id) == start
    }

    /// Whether a process of the id `id` runs and is no zombie, by the state that `/proc` gives;
    /// where it cannot be read, whether the system says that a process of that id is there.
    #[cfg(target_os = "linux")]
    pub(crate) fn lives(id: libc::pid_t) -> bool {
        match std::fs::read_to_string(format!("/proc/{id}/stat")) {
            Ok(text) => text
                .rsplit_once(')')
                .and_then(|(_, after)| after.split_whitespace().next())
                .is_none_or(|state| state != "Z" && state != "X"),
            Err(_) => is_there(id),
        }
    }

    /// Whether a process of the id `id` runs and is no zombie, by the information of macOS, which
    /// the argument 1 asks of a zombie too: without it the call finds no zombie, and the system
    /// says that a zombie is there. Where it cannot be read, whether the system says that a
    /// process of that id is there.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn lives(id: libc::pid_t) -> bool {
        // SAFETY: the information is plain data, of which all zeros is a value.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let Ok(size) = libc::c_int::try_from(size_of::<libc::proc_bsdinfo>()) else {
            return is_there(id);
        };
        // SAFETY: the call writes at most `size` bytes into `info`, which lives through it.
        let written = unsafe {
            libc::proc_pidinfo(id, libc::PROC_PIDTBSDINFO, 1, (&raw mut info).cast(), size)
        };
        if written == size {
            info.pbi_status != libc::SZOMB
        } else {
            is_there(id)
        }
    }

    /// Whether the system says that a process of the id `id` is there, one of another user too.
    fn is_there(id: libc::pid_t) -> bool {
        // SAFETY: a signal of 0 is sent to nobody: the call only says whether the process is there.
        let there = unsafe { libc::kill(id, 0) } == 0;
        there || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }

    /// Whether a process of the group `group` that has not ended runs in the session `session`,
    /// by the state, the group and the session that `/proc` gives of each process.
    #[cfg(target_os = "linux")]
    pub(crate) fn in_session(group: libc::pid_t, session: libc::pid_t) -> bool {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return false;
        };
        entries.flatten().any(|entry| {
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<u32>().ok())
            else {
                return false;
            };
            let Ok(text) = std::fs::read_to_string(format!("/proc/{id}/stat")) else {
                return false;
            };
            let Some((_, after)) = text.rsplit_once(')') else {
                return false;
            };
            let fields: Vec<&str> = after.split_whitespace().collect();
            matches!(
                (fields.first(), fields.get(2), fields.get(3)),
                (Some(state), Some(of_group), Some(of_session))
                    if *state != "Z"
                        && of_group.parse() == Ok(group)
                        && of_session.parse() == Ok(session)
            )
        })
    }

    /// Whether a process of the group `group` runs in the session `session`, by the processes
    /// of the group that macOS lists and the session of each.
    #[cfg(not(target_os = "linux"))]
    pub(crate) fn in_session(group: libc::pid_t, session: libc::pid_t) -> bool {
        let mut ids: Vec<libc::pid_t> = vec![0; 4096];
        let Ok(room) = libc::c_int::try_from(ids.len() * size_of::<libc::pid_t>()) else {
            return false;
        };
        // SAFETY: the call writes at most `room` bytes of ids into `ids`, which lives through it.
        let listed = unsafe { libc::proc_listpgrppids(group, ids.as_mut_ptr().cast(), room) };
        if listed < 0 {
            return false;
        }
        ids.iter()
            .filter(|id| **id > 0)
            // SAFETY: getsid only reads the session of the process of this id.
            .any(|id| unsafe { libc::getsid(*id) } == session)
    }
}

/// The thread of the part, which does what the commands ask once their records are kept.
struct Worker {
    shared: Arc<Shared>,
    control: Arc<ClaudeControl>,
    /// The spawn of the control, which ends a session whose version the declaration does not test.
    spawn: Arc<KeeperSpawn>,
    /// The folder of the home that holds the sessions' own folders.
    sessions: PathBuf,
    writer: Arc<dyn Write>,
    reader: Box<dyn hive_store::contract::Reader>,
    diagnostics: Diagnostics,
    open: Arc<AtomicBool>,
}

impl Worker {
    /// Does each act handed, until the part shuts.
    fn run(&self, taken: &Receiver<Act>) {
        while let Ok(act) = taken.recv() {
            if !self.open.load(Ordering::SeqCst) {
                return;
            }
            if !self.kept(act.record.event) {
                self.diagnostics.say(format!(
                    "launched: the record {} of a command was not kept; the command does nothing",
                    act.record.event
                ));
                continue;
            }
            self.act(act.what);
        }
    }

    /// Whether the log holds `event` once the writer kept what came before this call.
    fn kept(&self, event: EventId) -> bool {
        if self.writer.write(Box::new(|_| Ok(()))).is_err() {
            return false;
        }
        matches!(
            self.reader.get(uuid::Uuid::from_bytes(*event.as_bytes())),
            Ok(Some(_))
        )
    }

    /// Does what a command asks.
    fn act(&self, what: What) {
        match what {
            What::Launch(launch, kept) => self.launch(*launch, kept),
            What::Prompt(session, text, prompt) => {
                self.steer(session, Steer::Prompt { text, prompt }, "prompt");
            }
            What::Interrupt(session) => self.steer(session, Steer::Interrupt, "interrupt"),
            What::Stop(session) => self.stop(session),
        }
    }

    /// Launches a session and holds it. What reaches the session is known before its keeper
    /// starts: the harness's id that the launch gives, the folder of that id and the version that
    /// the control tests, which the program must report for the launch to start. It is kept in the
    /// session's folder first, so that a daemon killed at any step after leaves the session to its
    /// next start, and a folder that is there already refuses the launch (the module doc).
    fn launch(&self, launch: Launch, mut kept: Kept) {
        let session = kept.session;
        let failed = |why: String| {
            self.diagnostics.say(format!(
                "launched: the launch of the session {session} failed: {why}"
            ));
        };
        let tested = match self.control.installed() {
            Ok(tested) => tested,
            Err(error) => return failed(error.to_string()),
        };
        let harness_id = match id_of(&launch) {
            Ok(harness_id) => harness_id,
            Err(error) => return failed(error.to_string()),
        };
        let folder = hive_claude::launch::folder(&self.sessions, &harness_id);
        if !absent(&folder) {
            return failed(format!(
                "its folder {} is there already, so it would be another session's",
                folder.display()
            ));
        }
        let Some(process) = folder.to_str() else {
            return failed("its folder is no text, which its reach must be".into());
        };
        let reach = serde_json::to_string(&Held {
            session: harness_id.reported().into_owned(),
            version: tested.version().as_str().to_owned(),
            process: process.to_owned(),
        });
        kept.reach = match reach {
            Ok(reach) => reach,
            Err(error) => return failed(error.to_string()),
        };
        if let Err(error) = keep(&folder, &kept) {
            return failed(format!("what reaches it is not kept: {error}"));
        }
        // Held from here on, so that the context of observation answers the session's tree from
        // its first line; a command that names it meanwhile is done after the launch, on this
        // thread.
        let mut holding = Holding {
            kept,
            folder,
            tested: Some(tested.clone()),
        };
        self.hold(session, Some(holding.clone()));
        let sink = Arc::new(SessionSink {
            session,
            intake: Arc::clone(&self.shared.given.intake),
            open: Arc::clone(&self.open),
        });
        match self.control.launch(launch, &tested, sink) {
            Ok(launched) if launched.reach.as_str() != holding.kept.reach => {
                launched.reach.as_str().clone_into(&mut holding.kept.reach);
                if let Err(error) = keep(&holding.folder, &holding.kept) {
                    self.diagnostics.say(format!(
                        "launched: the reach of the session {session} is not kept for the next start of the daemon: {error}"
                    ));
                }
                self.hold(session, Some(holding));
            }
            Ok(_) => {}
            Err(error) => {
                self.hold(session, None);
                self.unkeep(session, &holding.folder);
                failed(error.to_string());
            }
        }
    }

    /// Holds the session `session` as `holding` says, or holds it no more where it is `None`.
    fn hold(&self, session: SessionId, holding: Option<Holding>) {
        if let Some(running) = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            match holding {
                Some(holding) => running.held.insert(session, holding),
                None => running.held.remove(&session),
            };
        }
    }

    /// Removes what a launch of the session `session` that failed kept in `folder`, where the
    /// folder holds no reach of a keeper and no record of a tree: where it holds one, a keeper or
    /// a tree of the launch may be left, which the next start takes up or ends.
    fn unkeep(&self, session: SessionId, folder: &Path) {
        if absent(&folder.join(REACH)) && absent(&folder.join(TREE)) {
            let _ = fs::remove_file(folder.join(KEPT));
        } else {
            self.diagnostics.say(format!(
                "launched: the session {session} whose launch failed is kept for the next start of the daemon, since a keeper or a tree of it may be left in {}",
                folder.display()
            ));
        }
    }

    /// Steers the session `session`.
    fn steer(&self, session: SessionId, steer: Steer, what: &str) {
        let Some(holding) = holding(&self.shared, session) else {
            return;
        };
        let Some(tested) = &holding.tested else {
            self.diagnostics.say(format!(
                "launched: the {what} of the session {session} is not sent: its version is not tested"
            ));
            return;
        };
        if let Err(error) =
            self.control
                .steer(&Reach::new(holding.kept.reach.clone()), steer, tested)
        {
            self.diagnostics.say(format!(
                "launched: the {what} of the session {session} failed: {error}"
            ));
        }
    }

    /// Stops the session `session`, and holds it no more. A session whose version the declaration
    /// does not test, as after an update of the harness, is ended through the spawn: its keeper
    /// ends its tree whatever the harness's version.
    fn stop(&self, session: SessionId) {
        let Some(holding) = holding(&self.shared, session) else {
            return;
        };
        let reach = Reach::new(holding.kept.reach.clone());
        let stopped = match &holding.tested {
            Some(tested) => self.control.stop(&reach, tested),
            None => serde_json::from_str::<Held>(&holding.kept.reach)
                .map_err(|error| ControlError::Harness(Box::new(error)))
                .and_then(|held| {
                    self.spawn
                        .end(&held.process)
                        .map_err(|error| ControlError::Harness(Box::new(error)))
                }),
        };
        if let Err(error) = stopped {
            self.diagnostics.say(format!(
                "launched: the stop of the session {session} failed: {error}"
            ));
            return;
        }
        let _ = fs::remove_file(holding.folder.join(KEPT));
        self.hold(session, None);
    }
}

/// The thread of the part that takes up again the sessions that it kept, at its start.
struct Attacher {
    shared: Arc<Shared>,
    control: Arc<ClaudeControl>,
    clock: Arc<dyn Clock>,
    diagnostics: Diagnostics,
    open: Arc<AtomicBool>,
}

/// When the part asks again for a session that it keeps, by the milliseconds that the pauses of
/// its thread counted, and the pause after which it asks the time after.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Again {
    at: u64,
    pause: u64,
}

impl Default for Again {
    fn default() -> Self {
        Self {
            at: 0,
            pause: AGAIN_FIRST,
        }
    }
}

impl Again {
    /// The next ask a pause after `now`, and the pause after it twice as long, up to `longest`.
    fn after(&mut self, now: u64, longest: u64) {
        self.at = now.saturating_add(self.pause.min(longest));
        self.pause = self.pause.saturating_mul(2).min(longest);
    }
}

impl Attacher {
    /// Takes up each session of `kept` again, and asks again after a pause of its own each one
    /// whose keeper did not answer, or whose keeper is gone and whose tree may run, until each is
    /// taken up or forgotten or the part shuts. `pauses` gives nothing, and ends a pause once the
    /// part shuts.
    fn run(&self, kept: Vec<SessionId>, pauses: &Receiver<()>) {
        // The milliseconds by the daemon's clock that the pauses of this thread counted.
        let mut now = 0_u64;
        let mut pending: BTreeMap<SessionId, Again> = kept
            .into_iter()
            .map(|session| (session, Again::default()))
            .collect();
        let mut asked: BTreeMap<SessionId, u32> = BTreeMap::new();
        // The sessions whose keeper is gone and whose stream was given, which wait only for the
        // end of what their keeper left, with what the part last said of each: they are not given
        // again, and the same words are not said again.
        let mut given: BTreeMap<SessionId, Option<String>> = BTreeMap::new();
        loop {
            let due: Vec<(SessionId, u64)> = pending
                .iter()
                .filter(|(_, again)| again.at <= now)
                .map(|(session, again)| (*session, again.pause))
                .collect();
            for (session, pause) in due {
                if !self.open.load(Ordering::SeqCst) {
                    return;
                }
                match self.take_up(session, pause, &mut asked, &mut given) {
                    Some(longest) => {
                        if let Some(again) = pending.get_mut(&session) {
                            again.after(now, longest);
                        }
                    }
                    None => {
                        pending.remove(&session);
                    }
                }
            }
            let Some(next) = pending.values().map(|again| again.at).min() else {
                return;
            };
            if !paused(&*self.clock, next.saturating_sub(now), pauses) {
                return;
            }
            now = next;
        }
    }

    /// Takes up the session `session` again, and gives the longest pause after which it is asked
    /// again where it is kept, or `None` where it is taken up, forgotten or no longer held. `pause`
    /// is the pause after which it would be asked again.
    fn take_up(
        &self,
        session: SessionId,
        pause: u64,
        asked: &mut BTreeMap<SessionId, u32>,
        given: &mut BTreeMap<SessionId, Option<String>>,
    ) -> Option<u64> {
        // A session no longer held was stopped first.
        let holding = holding(&self.shared, session)?;
        let kept_for_its_tree = |given: &mut BTreeMap<SessionId, Option<String>>| {
            (!self.forget(session, &holding.folder, given)).then_some(AGAIN_TREE_LONGEST)
        };
        if given.contains_key(&session) {
            return kept_for_its_tree(given);
        }
        if absent(&holding.folder.join(REACH)) && absent(&holding.folder.join(STREAM)) {
            self.diagnostics.say(format!(
                "launched: the session {session} was cut before its keeper started; it is forgotten"
            ));
            given.insert(session, None);
            return kept_for_its_tree(given);
        }
        let sink = Arc::new(SessionSink {
            session,
            intake: Arc::clone(&self.shared.given.intake),
            open: Arc::clone(&self.open),
        });
        let reach = Reach::new(holding.kept.reach.clone());
        let mut attached = self
            .control
            .reattach(&reach, Arc::clone(&sink) as Arc<dyn Sink>);
        if matches!(attached, Err(ControlError::Harness(_))) && not_the_keeper(&holding.folder) {
            // The reach is a keeper's that is gone: without it the spawn gives the stream's lines
            // from its file and says that the keeper no longer runs.
            self.diagnostics.say(format!(
                "launched: the process that holds the id of the keeper of the session {session} was created at another time than the keeper recorded of itself, so it is not the keeper; the session is taken up as one whose keeper no longer runs"
            ));
            let _ = fs::remove_file(holding.folder.join(REACH));
            attached = self.control.reattach(&reach, sink);
        }
        match attached {
            Ok(()) => {
                if let Some(times) = asked.get(&session) {
                    self.diagnostics.say(format!(
                        "launched: the session {session} is taken up again, after {times} asks that its keeper did not answer"
                    ));
                }
                None
            }
            Err(ControlError::Gone) => {
                given.insert(session, None);
                kept_for_its_tree(given)
            }
            Err(error) => {
                let times = asked.entry(session).or_default();
                *times += 1;
                self.diagnostics.say(format!(
                    "launched: the keeper of the session {session} did not answer ({error}); the session is kept, and asked again in {} s",
                    pause.min(AGAIN_LONGEST) / 1000
                ));
                Some(AGAIN_LONGEST)
            }
        }
    }

    /// Forgets the session `session`, whose keeper no longer runs: ends the tree that its keeper
    /// left, removes what the part kept of it, and holds it no more. False, and the session kept,
    /// where a process of its tree may run that the part could not end (`end_left_tree`). What the
    /// part says of a session that it keeps is said once, and again only where it changes, as
    /// `said` holds what was said last. The end is done outside the lock of the part, since on
    /// Windows it may wait for the end of a harness and on Linux it reads every process, while each
    /// command's check waits for that lock. Nothing is forgotten once the part is shut, which it
    /// reads under the lock, so that a part started since is not changed.
    fn forget(
        &self,
        session: SessionId,
        folder: &Path,
        said: &mut BTreeMap<SessionId, Option<String>>,
    ) -> bool {
        if !self.open.load(Ordering::SeqCst) {
            return true;
        }
        let left = end_left_tree(folder);
        if let Some(words) = left.words {
            let again = said.get(&session).and_then(Option::as_ref) == Some(&words);
            if left.forget || !again {
                self.diagnostics.say(words.clone());
            }
            said.insert(session, Some(words));
        }
        if !left.forget {
            return false;
        }
        said.remove(&session);
        let mut running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !self.open.load(Ordering::SeqCst) {
            return true;
        }
        let _ = fs::remove_file(folder.join(KEPT));
        if let Some(running) = running.as_mut() {
            running.held.remove(&session);
        }
        true
    }
}

/// Waits `millis` by `clock`, in slices of real time of at most [`AGAIN_PACE`], counting only the
/// time by which the clock moves on, so that a clock set back does not lengthen the pause. False
/// where `pauses` ends first, as it does once the part shuts.
fn paused(clock: &dyn Clock, millis: u64, pauses: &Receiver<()>) -> bool {
    let mut last = clock.now();
    let mut passed = 0_u64;
    while passed < millis {
        let slice = std::time::Duration::from_millis(AGAIN_PACE.min(millis - passed));
        if !matches!(pauses.recv_timeout(slice), Err(RecvTimeoutError::Timeout)) {
            return false;
        }
        let now = clock.now();
        passed = passed.saturating_add(now.since(last).map_or(0, |moved| moved.as_millis()));
        last = now;
    }
    true
}

/// The session `session` as the part holds it.
fn holding(shared: &Shared, session: SessionId) -> Option<Holding> {
    shared
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
        .and_then(|running| running.held.get(&session).cloned())
}

/// Writes `kept` in `folder`, for its user alone, whole or not at all, and makes the folder for
/// its user alone where it is missing.
fn keep(folder: &Path, kept: &Kept) -> io::Result<()> {
    let bytes = serde_json::to_vec(kept).map_err(io::Error::other)?;
    crate::daemon::home::write_own_file(folder, KEPT, &bytes).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use crate::daemon::launched::keeper::start_of;

    #[test]
    fn a_record_reads_back_and_takes_no_field_it_does_not_name() {
        let at = hive_core::time::Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let kept = Kept {
            session: SessionId::new(at, [1; hive_core::id::RANDOM_BYTES]),
            run: RunId::new(at, [2; hive_core::id::RANDOM_BYTES]),
            agent: AgentId::new(at, [3; hive_core::id::RANDOM_BYTES]),
            reach: "{}".into(),
        };
        let text = serde_json::to_string(&kept).expect("a record");
        assert_eq!(serde_json::from_str::<Kept>(&text).ok(), Some(kept));
        let mut value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
        value["more"] = serde_json::json!(1);
        assert!(serde_json::from_value::<Kept>(value).is_err());
    }

    /// Waits within the wait of the test kit until `until` holds, and says whether it did.
    #[cfg(unix)]
    fn within(mut until: impl FnMut() -> bool) -> bool {
        let deadline =
            hive_testkit::runner::process::Deadline::after(std::time::Duration::from_secs(60));
        let (_open, pause) = mpsc::channel::<()>();
        loop {
            if until() {
                return true;
            }
            if deadline.passed() {
                return false;
            }
            let _ = pause.recv_timeout(std::time::Duration::from_millis(20));
        }
    }

    /// A process that the test started, killed and reaped as this is dropped, whatever the test
    /// asserts.
    #[cfg(unix)]
    struct Sleeping(std::process::Child);

    #[cfg(unix)]
    impl Drop for Sleeping {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[cfg(unix)]
    impl Sleeping {
        /// Whether it ends within the wait of the test kit.
        fn ends(&mut self) -> bool {
            within(|| matches!(self.0.try_wait(), Ok(Some(_))))
        }

        /// Whether it still runs.
        fn runs(&mut self) -> bool {
            matches!(self.0.try_wait(), Ok(None))
        }
    }

    /// A process that a process of the test started, killed by its id as this is dropped where
    /// that id still names it by its start, whatever the test asserts.
    #[cfg(unix)]
    struct Started {
        id: u32,
        start: Option<u64>,
    }

    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "kill, which ends a process that the test made by its id and the standard library gives no other way to end, since it is no child of the test"
    )]
    impl Drop for Started {
        fn drop(&mut self) {
            if let Some(id) = left::id_of(self.id)
                && self.start.is_some()
                && start_of(self.id) == self.start
            {
                // SAFETY: kill only sends a signal to the process of this id, which its start
                // just named the one that the test made.
                unsafe {
                    libc::kill(id, libc::SIGKILL);
                }
            }
        }
    }

    #[cfg(unix)]
    impl Started {
        /// Whether it runs and is no zombie.
        fn lives(&self) -> bool {
            left::id_of(self.id).is_some_and(left::lives)
        }
    }

    /// A process that leads a session of its own, as a keeper does: `sh` with `script`, its
    /// output piped to the test.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "setsid in the child before it runs, so that it leads a session of its own as a keeper does, which the standard library does not give"
    )]
    fn leader(script: &str) -> Sleeping {
        use std::os::unix::process::CommandExt as _;
        use std::process::{Command, Stdio};
        let mut leader = Command::new("sh");
        leader
            .args(["-c", script])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        // SAFETY: setsid is safe to call between fork and exec, and touches no memory.
        unsafe {
            leader.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Sleeping(leader.spawn().expect("a shell in a session of its own"))
    }

    /// A [`leader`] whose first line of output is the id of a job that it put in a group of its
    /// own in its session, as a harness is. Gives the leader and the job.
    #[cfg(unix)]
    #[allow(
        unsafe_code,
        reason = "getpgid, which names the group of the job, and which the standard library does not give"
    )]
    fn session_with_a_job(script: &str) -> (Sleeping, Started) {
        use std::io::BufRead as _;
        let mut leader = leader(script);
        let mut line = String::new();
        let mut output =
            std::io::BufReader::new(leader.0.stdout.take().expect("the shell's output"));
        output
            .read_line(&mut line)
            .expect("the shell names its job");
        // The output is given back, for a test that waits for its end.
        leader.0.stdout = Some(output.into_inner());
        let id: u32 = line.trim().parse().expect("the id of the job");
        let job = Started {
            id,
            start: start_of(id),
        };
        let group = left::id_of(id).expect("an id of a job");
        assert!(
            // SAFETY: getpgid only reads the group of the process of this id.
            within(|| unsafe { libc::getpgid(group) } == group),
            "the job of the shell is in no group of its own"
        );
        (leader, job)
    }

    /// The job of [`session_with_a_job`]: a `sleep` in a group of its own, which writes nothing on
    /// the output of its shell.
    #[cfg(unix)]
    const JOB: &str = "perl -e 'setpgrp(0, 0); exec q(sleep), q(120)' >/dev/null 2>&1 & echo $!";

    /// The sweep names no group by the ids 0 and 1, nor by an id beyond those of processes:
    /// `killpg` of 0 signals the daemon's own group, and 1 is the system's first process. Windows
    /// ends no group by an id.
    #[cfg(unix)]
    #[test]
    fn the_ids_0_and_1_name_no_group_of_a_launch() {
        assert_eq!(
            left::id_of(0),
            None,
            "killpg(0) signals the daemon's own group"
        );
        assert_eq!(left::id_of(1), None, "1 is the system's first process");
        assert_eq!(left::id_of(u32::MAX), None);
        assert_eq!(left::id_of(2), Some(2));
    }

    /// The sweep by the start of the group's leader alone: with no keeper named, a group
    /// whose leader is the recorded harness by its start is ended, and one whose leader started
    /// at another time is not.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_a_group_whose_leader_is_the_harness_by_its_start() {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let mut harness = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let id = harness.0.id();
        let start = start_of(id);
        assert!(
            start.is_some(),
            "the start of a process that runs is not read"
        );
        let stale = Record {
            harness: id,
            start: start.map(|start| start.wrapping_add(1)),
            keeper_start: None,
            boot: None,
        };
        assert!(
            !left::end(&stale, None) && harness.runs(),
            "a group whose leader started at another time than the record says was ended: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        let record = Record {
            harness: id,
            start,
            keeper_start: None,
            boot: None,
        };
        assert!(
            left::end(&record, None),
            "the sweep did not take the harness by its start: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(
            harness.ends(),
            "the group of the harness runs on after the sweep"
        );
    }

    /// The sweep of a killed keeper's tree where the harness ended: the keeper, a leader of
    /// its own session, ended and left a job in a group of its own in that session, as a killed
    /// keeper leaves the orphans of its harness. The record's start of the harness is stale, as
    /// where the harness ended, so only the keeper's session names the group.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_a_group_left_in_the_session_of_a_keeper_that_no_longer_runs() {
        let (mut keeper, job) = session_with_a_job(JOB);
        let keeper_id = keeper.0.id();
        let keeper_start = start_of(keeper_id);
        assert!(
            keeper.ends(),
            "the shell does not end once it named its job"
        );
        assert!(job.lives(), "the job ended with its shell");
        let record = Record {
            harness: job.id,
            start: Some(1),
            keeper_start,
            boot: None,
        };
        assert!(
            left::end(&record, Some(keeper_id)),
            "a group in the session of a keeper that no longer runs was not ended: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(within(|| !job.lives()), "the group runs on after the sweep");
    }

    /// A live session leader that is not the keeper, as a process that the system gave the
    /// keeper's id again once the keeper's tree ended, with a job in a group of its own, as a
    /// harness's id given again. Nothing is ended, whatever start the record holds of the keeper,
    /// but the leader's own.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_nothing_where_another_process_than_the_keeper_runs_under_its_id() {
        let (leader, job) = session_with_a_job(&format!("{JOB}; exec sleep 120"));
        let leader_id = leader.0.id();
        let leader_start = start_of(leader_id);
        for keeper_start in [
            None,
            Some(1),
            leader_start.map(|start| start.wrapping_add(1)),
        ] {
            let record = Record {
                harness: job.id,
                start: Some(1),
                keeper_start,
                boot: None,
            };
            assert!(
                !left::end(&record, Some(leader_id)),
                "a group in the session of a process that is not the keeper by its start ({keeper_start:?}) was ended: look at left::end in crates/hive/src/daemon/launched/part.rs"
            );
            assert!(job.lives(), "the job of another session was ended");
        }
    }

    /// The guard of the keeper's id holds the sweep by the keeper's session, and not the
    /// sweep by the start of the group's leader. Under the keeper's id runs a live session leader
    /// that is not the keeper by its start, with a job in a group of its own: the sweep by the
    /// session ends nothing, while the harness, the leader of a group of its own by its start, is
    /// ended all the same.
    #[cfg(unix)]
    #[test]
    fn the_guard_of_the_keepers_id_holds_the_sweep_by_the_session_and_not_the_sweep_by_the_start() {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let (leader, job) = session_with_a_job(&format!("{JOB}; exec sleep 120"));
        let leader_id = leader.0.id();
        let other = start_of(leader_id).map(|start| start.wrapping_add(1));
        let mut harness = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let harness_id = harness.0.id();
        assert!(
            !left::end(
                &Record {
                    harness: job.id,
                    start: Some(1),
                    keeper_start: other,
                    boot: None,
                },
                Some(leader_id),
            ) && job.lives(),
            "the sweep by the session ended a group under a keeper's id that another process holds: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(
            left::end(
                &Record {
                    harness: harness_id,
                    start: start_of(harness_id),
                    keeper_start: other,
                    boot: None,
                },
                Some(leader_id),
            ),
            "the sweep by the leader's start was held back by the guard of the keeper's id: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(harness.ends(), "the harness runs on after the sweep");
        assert!(job.lives(), "the job of another session was ended");
    }

    /// A group that the record names in another session than the keeper's is left alone, and a
    /// group in the session of the keeper, which runs and is the keeper by its start, is ended.
    /// A group of an id lives in one session only, so a process of the named group outside the
    /// keeper's session is a group in another session: the test's own.
    #[cfg(unix)]
    #[test]
    fn the_sweep_ends_a_group_in_the_keepers_session_and_leaves_alone_a_group_of_the_id_in_another()
    {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let mut keeper = leader("exec sleep 120");
        let mut outside = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let keeper_id = keeper.0.id();
        let keeper_start = start_of(keeper_id);
        // The group of `outside` named as the harness's, with no start, under the keeper's
        // session: `outside` runs in the test's session.
        assert!(!left::end(
            &Record {
                harness: outside.0.id(),
                start: None,
                keeper_start,
                boot: None,
            },
            Some(keeper_id),
        ));
        assert!(
            outside.runs(),
            "a group of the named id in another session than the keeper's was ended: look at left::in_session in crates/hive/src/daemon/launched/part.rs"
        );
        // The group of the keeper's own session, whose leader the record does not name by its
        // start.
        assert!(left::end(
            &Record {
                harness: keeper_id,
                start: None,
                keeper_start,
                boot: None,
            },
            Some(keeper_id),
        ));
        assert!(
            keeper.ends(),
            "a group in the keeper's session runs on after the sweep: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        // With no keeper named, and no start, nothing is ended.
        assert!(!left::end(
            &Record {
                harness: outside.0.id(),
                start: None,
                keeper_start: None,
                boot: None,
            },
            None,
        ));
        assert!(
            outside.runs(),
            "a group was ended with no start and no keeper named"
        );
    }

    /// The pause before a session is asked again grows twice as long at each ask: up to a minute
    /// for a keeper that does not answer, and up to an hour for a tree that may run and that the
    /// part could not end, so that a process that holds the harness's id for as long as it runs is
    /// not asked of each minute.
    #[test]
    fn the_pause_before_an_ask_again_grows_to_a_minute_for_a_keeper_and_to_an_hour_for_a_tree() {
        let pauses = |longest| {
            let (mut again, mut now) = (Again::default(), 0);
            let mut pauses = Vec::new();
            for _ in 0..14 {
                again.after(now, longest);
                pauses.push(again.at - now);
                now = again.at;
            }
            pauses
        };
        assert_eq!(
            pauses(AGAIN_LONGEST),
            [
                1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 60_000, 60_000, 60_000, 60_000, 60_000,
                60_000, 60_000, 60_000
            ]
        );
        assert_eq!(
            pauses(AGAIN_TREE_LONGEST),
            [
                1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 64_000, 128_000, 256_000, 512_000,
                1_024_000, 2_048_000, 3_600_000, 3_600_000
            ],
            "the pause before the end of a tree is asked again does not grow past a minute: look at Again in crates/hive/src/daemon/launched/part.rs"
        );
    }

    /// A zombie under the keeper's id runs no more: the keeper ended, and its parent has not yet
    /// reaped it. The sweep by its session then ends the group that it left, whatever start the
    /// record holds of the keeper, since no other process holds its id.
    #[cfg(unix)]
    #[test]
    fn a_zombie_under_the_keepers_id_is_no_process_that_runs_and_the_sweep_by_its_session_ends_the_group()
     {
        let (mut keeper, job) = session_with_a_job(JOB);
        let keeper_id = keeper.0.id();
        let other = start_of(keeper_id).map(|start| start.wrapping_add(1));
        // The shell ends once it named its job, so its output ends, since the job writes on none
        // of it; and the test does not reap it until the end.
        let mut rest = Vec::new();
        std::io::Read::read_to_end(
            &mut keeper.0.stdout.take().expect("the shell's output"),
            &mut rest,
        )
        .expect("the shell's output ends");
        assert!(
            start_of(keeper_id).is_some(),
            "the shell is reaped: it is no zombie"
        );
        assert!(
            within(|| left::id_of(keeper_id).is_some_and(|id| !left::lives(id))),
            "a shell that ended and is not reaped counts as a process that runs: look at left::lives in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(job.lives(), "the job ended with its shell");
        assert!(
            left::end(
                &Record {
                    harness: job.id,
                    start: Some(1),
                    keeper_start: other,
                    boot: None,
                },
                Some(keeper_id),
            ),
            "a group in the session of a keeper that is a zombie was not ended: look at left::lives in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(within(|| !job.lives()), "the group runs on after the sweep");
        drop(keeper);
    }

    /// On Linux a start counts from the boot of the system, so a record of another boot names no
    /// process that runs, even one of the id and the start that it holds: the sweep ends nothing.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_sweep_ends_nothing_by_a_record_of_another_boot_of_the_system() {
        use std::os::unix::process::CommandExt as _;
        use std::process::Command;
        let mut harness = Sleeping(
            Command::new("sleep")
                .arg("120")
                .process_group(0)
                .spawn()
                .expect("a process in a group of its own"),
        );
        let id = harness.0.id();
        let boot = crate::daemon::launched::keeper::boot();
        assert!(boot.is_some(), "the boot of the system is not read");
        let other = Record {
            harness: id,
            start: start_of(id),
            keeper_start: None,
            boot: boot.map(|boot| uuid::Uuid::from_u128(boot.as_u128() ^ 1)),
        };
        assert!(
            !left::end(&other, None) && harness.runs(),
            "a record of another boot ended a group of this one: look at left::end in crates/hive/src/daemon/launched/part.rs"
        );
        assert!(
            left::end(&Record { boot, ..other }, None),
            "a record of this boot did not end the harness by its start"
        );
        assert!(harness.ends(), "the harness runs on after the sweep");
    }
}
