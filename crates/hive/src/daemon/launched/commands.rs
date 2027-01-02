//! The commands of the sessions that the daemon launches: `sessions.launch`, `sessions.prompt`,
//! `sessions.interrupt` and `sessions.stop` ([`hive_api::contract::launch::COMMANDS`]).
//!
//! [`Commands`] answers them over what the part `launched` holds ([`super::part`]). Each is checked
//! under the lock of the hub and answered with a command (`served.rs`): its job writes the event
//! that records it, `session.launched`, `session.prompted`, `session.interrupted` or the end
//! `stopped` of `session.ended`, in the session's run and under its agent, with the actor of the
//! request, and hands what it asks to the part's thread, which does it once that event is kept.
//! A prompt, an interrupt and a stop name a session that the part holds; any other is
//! `404 not_found`. A prompt that is the harness's command `/clear`, under any of its names, is refused
//! before anything is written ([`begins_anew`]), so that the person reads why it does not do what it does in
//! the terminal: it would take the session to an id that the daemon does not know.
//!
//! A launch goes through seams, each given by the block that owns its truth:
//!
//! | Seam | What it gives | Its owner |
//! |---|---|---|
//! | placement | where the session runs, its model, effort and account, what started its agent in a run that the asker names, and the events that say so | B36, the router's enforcement |
//! | workspace | the folder of the project's workspace on this node | B27, the project tree |
//! | profile | the home of the account's profile on this node, and the key of an account that pays by one ([`super::keys`]) | B31, accounts |
//! | logins | how the session signs in to its account | B29, the vault |
//! | definitions | the person's definition of the launch, its role rendered | B11, the registry |
//! | runs | the versions of the definitions that stand for a run of a project | B11, the registry |
//! | sanitizer | what the keeper of the session searches by, so that no secret is stored of what it writes | B30, the sanitizer |
//!
//! The placement says as well what the budgets leave the session to spend, and the harness holds the session to
//! that amount ([`Launch::cap`]): no budget of Hive reaches into a turn that runs. A session that a budget
//! holds is not launched where nothing is left, or where nobody knows how much, since it would start as one that
//! no budget holds. Once a session has spent what it was given, it takes no prompt.
//!
//! Whether the seams of the definitions and of the logins could serve a launch is asked in the check. The
//! placement is asked in the job, since what it weighs is what the writer holds then, and after it the
//! workspace, the profile and the account. The definitions of a run of the launch's own are asked for right
//! behind the placement: the files may be others at the check, and the record of the run names those by which
//! the launch was placed. A seam refuses a launch in words for the
//! person with [`NotLaunched`], and nothing of the launch is recorded. Any other error of a seam is said in
//! the daemon's log alone, since it may name a folder of the node.
//!
//! A launch writes, before `session.launched` and in one append with it, the starts that Hive writes of what
//! it launches: `agent.started`, and where the body names no run, `run.started` and `run.defined` of a run of
//! the session's own before it. The events of the placement stand between those starts and the record. So
//! no daemon that stops between them leaves a session without its run. The launch makes the ids of the run
//! and of the agent. The part keeps them with the session, and the adapter is
//! told them for each hook and each line of it, so what the session reports later stands under this agent
//! and opens no second one. A run that the body names is used as it is: a launch into a run that the log does
//! not hold, into one of another project, or into one whose end stands, is refused, and nothing is written.
//!
//! The daemon names the program of the harness on its node as setup finds it (B12), and a prompt's
//! text is kept as a body through the door `stored` (B08's store of bodies, behind B30's
//! sanitizer). Until the daemon is given a seam, a command that needs it is refused
//! `422 command_refused`, with words that name the seam and its owner, and nothing is written.
//!
//! The hub hands these routes to [`Commands`] by their ids, and turns the installation's setting
//! `steer` on only where the part runs: the daemon's lines of contract change #320 (B14).

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use hive_adapter::{Declaration, IdScope, Launch};
use hive_api::contract::door::Reached;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::launch::{LaunchBody, PromptBody};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::path_value;
use hive_api::server::read::{Keep, Views};
use hive_api::server::{Answer, Asking, problem};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::cost::Money;
use hive_core::event::session::{Ended, Interrupted, Launched as LaunchedKind, Prompted};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source, agent, run};
use hive_core::id::{AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId, SessionId};
use hive_core::name::{AgentName, RoleName, RunName};
use hive_core::placement::Placement;
use hive_core::spine::{AgentRole, EndCause, Hosting, Shape, StepInstance, Trigger};
use hive_core::time::Timestamp;
use hive_orch::inbox::record::Inbox;
use hive_store::contract::{
    Appended, Blobs, Claim, Position, Projection as _, Reader, Scope, StoreError, Stored,
};
use hive_store::ingest::ROOT;
use hive_store::projections::tree::Tree;

use hive_claude::launch::control::{Definitions, Logins, account};
use hive_claude::launch::env::KeyValue;
use hive_claude::steer::begins_anew;

use super::keeper::{REACH, Reach};
use super::keys::{KeyOf, Records};
use super::part::{
    Act, COMES, CalledOff, Holding, How, Kept, Launching, Pending, Running, Shared, What,
    at_holding, each_stored, keep_interrupt, keep_launching, keep_pending,
};
use super::spawn::left_behind;
use crate::daemon::diagnostics::Diagnostics;
use crate::daemon::parts::Serve;
use crate::daemon::served::{Command, Decided, Deciding, Reply, Serving, Writing};
use crate::daemon::through::Appends;
use crate::enforce::launch::Left;
use crate::sanitizer::HomeSanitizer;

pub mod own;
pub mod rotate;

/// Where a launched session runs, as the router's enforcement decides it (B36), and what started its
/// agent.
#[derive(Clone, Debug)]
pub struct Placed {
    /// Where it runs, its model, effort and account.
    pub placement: Placement,
    /// The agent that started the agent of the session in a run that the asker names. The agent of a run
    /// of its own has none, whatever this says.
    pub parent: Option<AgentId>,
    /// The step that started it, in a run of a workflow that the asker names. An agent with neither is the
    /// coordinator of its run.
    pub step: Option<StepInstance>,
    /// What the log keeps of the placement: `placement.decided` of the session, and what a budget became by it.
    /// They are written with the launch, before its record and in this order.
    pub events: Vec<Event>,
    /// What the budgets leave the session to spend, to which its harness holds it.
    pub left: Left,
}

/// The most that the harness lets a session spend of which the budgets leave `left`, or why the session is not
/// launched: under a budget none starts whose harness could not be told where to stop.
fn cap_of(left: Left) -> Result<Option<Money>, NotLaunched> {
    match left {
        Left::Unheld => Ok(None),
        Left::Within(Money::ZERO) => Err(NotLaunched::because(
            "Hive launches nothing here: a budget holds this session and has nothing left for it.",
        )),
        Left::Within(most) => Ok(Some(most)),
        Left::Unknown(why) => Err(NotLaunched::because(format!(
            "Hive launches nothing here: a budget holds this session, and nobody knows what is left of it, so the harness could not be told where to stop. {why}"
        ))),
    }
}

/// Why a seam launches nothing, or keeps no text, in words that the person reads: they are the answer to the
/// command, and the daemon's log says them too. They name no folder but one that the person needs for what
/// helps, as the definition file that is to be mended or the folder in which a command is to be typed, and no
/// program, no key and no text of the person.
#[derive(Debug)]
pub struct NotLaunched {
    words: String,
    events: Vec<Event>,
}

impl NotLaunched {
    /// The refusal in these words. A seam gives it as its error, by [`From`].
    pub fn because(words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            events: Vec::new(),
        }
    }

    /// The refusal, of which the log keeps `events`, as that a budget refused the launch. The job writes
    /// them in this order and records no launch. Those of the placement alone are written: the other seams
    /// decide nothing that the log keeps.
    #[must_use]
    pub fn writing(self, events: Vec<Event>) -> Self {
        Self { events, ..self }
    }
}

impl core::fmt::Display for NotLaunched {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.words)
    }
}

impl core::error::Error for NotLaunched {}

impl From<NotLaunched> for io::Error {
    fn from(not: NotLaunched) -> Self {
        Self::other(not)
    }
}

/// A launch as the seam of the placement is asked about it.
#[derive(Clone, Debug)]
pub struct ToPlace {
    /// What the asker asks for.
    pub body: LaunchBody,
    /// Who asks.
    pub actor: Option<Actor>,
    /// The daemon's node.
    pub node: NodeId,
    /// The time of the request, by the daemon's clock.
    pub at: Timestamp,
    /// The run of the session.
    pub run: RunId,
    /// Whether the launch opens that run. The log then holds nothing of it, so an event of a refusal does not
    /// name it.
    pub opens: bool,
    /// The agent of the session, which the launch starts.
    pub agent: AgentId,
    /// The session.
    pub session: SessionId,
}

/// The placement of a launch: B36's seam.
pub trait Placing: Send + Sync {
    /// Where the launch asked for runs. It is asked in the job of the command, on the thread of the writer, once
    /// the run that the asker names is known to be one that the session may join. What it holds for the launch it
    /// gives back itself where the job then refuses the launch.
    fn place(&self, asked: &ToPlace, deciding: &mut dyn Deciding) -> io::Result<Placed>;
}

/// The definitions that stand for the runs that launches open: a seam of B11.
pub trait Runs: Send + Sync {
    /// The definitions that stand for a run of `project`, which `run.defined` names: those by which its launch was
    /// placed. They are asked for in the job of the command, right behind [`Placing::place`], so this answers from
    /// memory.
    fn defined(&self, project: ProjectId) -> io::Result<run::Defined>;
}

/// The workspace of a launch on this node: B27's seam.
pub trait Workspaces: Send + Sync {
    /// The folder of the workspace of `project` on this node, for a session placed so. It is asked in the job
    /// of the command, so it answers from memory.
    fn workspace(&self, project: ProjectId, placement: &Placement) -> io::Result<PathBuf>;
}

/// The profile of a launch on this node: B31's seam.
pub trait Profiles: Send + Sync {
    /// The home of the profile of the account of `placement` on this node. It is asked in the job of the
    /// command, so it answers from memory.
    fn profile(&self, placement: &Placement) -> io::Result<PathBuf>;

    /// Whether the session of `launch`, whose record is kept, may still start on its profile in its workspace.
    /// It is asked right before the harness starts, on the thread of the session, so it may wait for the disk:
    /// what a session takes up from the two can change while the launch waits for its turn. A refusal is a
    /// launch that did not begin, and its words stand in the daemon's log.
    ///
    /// # Errors
    ///
    /// Why it may not.
    fn still(&self, _launch: &Launch) -> io::Result<()> {
        Ok(())
    }

    /// The key of the account of this launch, which pays by one, for its session alone. It is asked as the last thing
    /// before the harness starts, on the thread of the session, so it may wait for the store of the person.
    /// `records` is called with the events of the use before the key is given, and with those of a refusal.
    ///
    /// # Errors
    ///
    /// Why there is none, in words that hold no part of a key. The session does not begin. So it is where the part of
    /// the accounts has no answer of its own.
    fn key(&self, _of: KeyOf<'_>, _records: &Records<'_>) -> io::Result<KeyValue> {
        Err(io::Error::other("this daemon hands out none"))
    }
}

/// The store of bodies behind the door `stored`: B08's seam, behind B30's sanitizer.
pub trait Bodies: Send + Sync {
    /// Keeps `text` as a body in `blobs`, the bodies of the writer, in whose job it is asked, and gives its
    /// reference.
    fn keep(&self, blobs: &mut dyn Blobs, text: &str) -> io::Result<BodyRef>;
}

/// The seams of the commands, each `None` until the daemon is given it.
#[derive(Clone, Default)]
pub struct LaunchSeams {
    /// Where a session runs: B36.
    pub placement: Option<Arc<dyn Placing>>,
    /// The folder of its workspace: B27.
    pub workspace: Option<Arc<dyn Workspaces>>,
    /// The home of its profile: B31.
    pub profile: Option<Arc<dyn Profiles>>,
    /// How it signs in: B29.
    pub logins: Option<Arc<dyn Logins>>,
    /// The person's definition of the launch: B11.
    pub definitions: Option<Arc<dyn Definitions>>,
    /// The definitions that stand for a run: B11.
    pub runs: Option<Arc<dyn Runs>>,
    /// The program of the harness on this node, by an absolute path, as setup finds it (B12), or `None` also
    /// where what is there is no program that the daemon can start by itself.
    pub program: Option<PathBuf>,
    /// Where the harness reads the settings that the administrator of the machine manages, whether
    /// the files are there or not. Where one keeps Hive's hooks from running, a launch is refused.
    pub managed: Vec<PathBuf>,
    /// The store of bodies, in which the text of a prompt is kept: B08 behind B30.
    pub bodies: Option<Arc<dyn Bodies>>,
    /// The sanitizer of the home, by which the keeper of a session masks what the session writes: B30. It has
    /// to be the one that is given what the file `sanitizer.toml` adds. Without one no session is launched,
    /// and one that was launched before is searched by the vault of the home alone.
    pub sanitizer: Option<HomeSanitizer>,
}

/// A seam that a command needs and the daemon was not given.
fn missing(name: &str, owner: &str, what: &str) -> Answer {
    refused(&format!(
        "This daemon is not given the seam of the {name} ({owner}), so it {what}."
    ))
}

/// The refusal of a launch on a node with no program of the harness.
const NO_PROGRAM: &str = "The daemon found no program of Claude Code on this node when it started that it can start by itself, which has to be a program of the system and no script. hive doctor says where it looked. Install it, and start the daemon again.";

/// What the asker is told where the seam named `seam` launched nothing because of `error`, and what the log
/// keeps of it. The daemon's log says each, and the words of a [`NotLaunched`] reach the asker.
fn not_launched(
    seam: &str,
    error: io::Error,
    diagnostics: Option<&Diagnostics>,
) -> (Answer, Vec<Event>) {
    let say = |words: &dyn core::fmt::Display| {
        if let Some(diagnostics) = diagnostics {
            diagnostics.say(format!("launched: the {seam} of a launch failed: {words}"));
        }
    };
    match error.downcast::<NotLaunched>() {
        Ok(not) => {
            say(&not);
            (refused(&not.words), not.events)
        }
        Err(error) => {
            say(&error);
            let words = format!("The {seam} of the launch failed; the daemon's log says why.");
            (refused(&words), Vec::new())
        }
    }
}

/// `422 command_refused` with these words.
fn refused(message: &str) -> Answer {
    problem(&Problem::new(ErrorCode::CommandRefused, message), &[])
}

impl LaunchSeams {
    /// The refusal of a launch for the first seam of the table of the module doc that is missing,
    /// with the program and the store of bodies before the sanitizer.
    fn launch_missing(&self) -> Option<Answer> {
        const LAUNCHES: &str = "launches no session";
        if self.placement.is_none() {
            return Some(missing(
                "placement",
                "B36, the router's enforcement",
                LAUNCHES,
            ));
        }
        if self.workspace.is_none() {
            return Some(missing("workspace", "B27, the project tree", LAUNCHES));
        }
        if self.profile.is_none() {
            return Some(missing("profile", "B31, accounts", LAUNCHES));
        }
        if self.logins.is_none() {
            return Some(missing("logins", "B29, the vault", LAUNCHES));
        }
        if self.definitions.is_none() {
            return Some(missing("definitions", "B11, the registry", LAUNCHES));
        }
        if self.runs.is_none() {
            return Some(missing(
                "definitions of a run",
                "B11, the registry",
                LAUNCHES,
            ));
        }
        if self.program.is_none() {
            return Some(refused(NO_PROGRAM));
        }
        self.bodies_missing(LAUNCHES).or_else(|| {
            let missing = || missing("sanitizer", "B30, the sanitizer", LAUNCHES);
            self.sanitizer.is_none().then(missing)
        })
    }

    /// The refusal of a command that keeps a text, where the store of bodies is missing.
    fn bodies_missing(&self, what: &str) -> Option<Answer> {
        self.bodies
            .is_none()
            .then(|| missing("store of bodies", "B08 behind B30's sanitizer", what))
    }
}

/// A request to one of the commands, as the hub hands it: the id of its route, the session that
/// its path names, its body, the actor of its credential, the daemon's node and the time.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// The id of the route.
    pub route: &'a str,
    /// The session that the path names, where it names one.
    pub session: Option<SessionId>,
    /// The body.
    pub body: &'a [u8],
    /// The actor of the request's credential.
    pub actor: Option<&'a Actor>,
    /// The daemon's node.
    pub node: NodeId,
    /// The time of the request, by the daemon's clock.
    pub at: Timestamp,
}

/// The event that records a command, once written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Recorded {
    /// The event.
    pub event: EventId,
}

/// The commands of the sessions, over what the part holds.
#[derive(Clone)]
pub struct Commands {
    shared: Arc<Shared>,
}

/// A command checked, whose job writes its record and hands what it asks to the part.
pub struct Recording {
    shared: Arc<Shared>,
    fields: EventFields,
    asks: Asks,
    /// The folder in which the command is kept until it is done.
    folder: PathBuf,
}

/// What a command asks for.
enum Asks {
    /// A launch, whose place its job asks for.
    Launch(Box<ToLaunch>),
    /// That Hive goes on with a session of which nothing runs.
    GoesOn(Box<own::GoesOn>),
    /// The next session of an agent that is there.
    Rotate(Box<rotate::ToCarry>),
    /// The end of a session that rests, whose next one waits for a word.
    Rest(Box<rotate::ToRest>),
    /// The stop of a session that waits until this one left its folder, and did not begin.
    CallOff(SessionId),
    /// Any other, with the text of a prompt, kept as a body in the job.
    Other(What, Option<String>),
}

/// A launch that was checked.
struct ToLaunch {
    asked: ToPlace,
    /// The id that the harness is given for the session.
    harness_id: ExternalId,
    /// The id of its first prompt.
    prompt: ExternalId,
    /// What the part keeps of the session.
    kept: Kept,
    /// What is kept of the launch until it began.
    launching: Launching,
    /// The starts that it writes before its record.
    starts: Starts,
}

/// The starts that a launch writes before its record: of its agent, and of a run of its own.
struct Starts {
    /// The project of the launch.
    project: ProjectId,
    /// The id of the start of the agent.
    id: EventId,
    /// The start of the agent, whose brief is kept as a body in the job.
    agent: agent::Started,
    /// The run of its own that the launch opens, and `None` where the body names a run.
    run: Option<OwnRun>,
    /// The runs around the sessions of the run that the body names ([`Recording::beside`]).
    around: BTreeSet<RunId>,
}

/// The start of a run of a launch's own.
struct OwnRun {
    /// The id of its start.
    id: EventId,
    /// The id of the record of its definitions.
    defined_id: EventId,
    /// Who asked for the launch, who owns the run.
    owner: PersonId,
    /// The names that it may take, in the order in which they are tried.
    names: Vec<RunName>,
}

impl Starts {
    /// The texts of these starts, in their order, in the tree of `fields`, the record of the launch, whose
    /// first prompt is the body `brief`. A run of its own, for which `defined` stands, claims its name first.
    fn texts(
        self,
        writing: &mut dyn Writing,
        fields: &EventFields,
        brief: BodyRef,
        defined: Option<run::Defined>,
    ) -> Result<Vec<String>, StoreError> {
        let Some(id) = fields.run else {
            return Err(StoreError::new("a launch has no run"));
        };
        let of_the_run = |id, actor, data| EventFields {
            id,
            agent: None,
            session: None,
            actor,
            data,
            ..fields.clone()
        };
        let mut texts = Vec::new();
        if let Some((own, defined)) = self.run.zip(defined) {
            let mut held = None;
            for name in own.names {
                if writing.writer().claim(self.project, &name, id)? == Claim::Held {
                    held = Some(name);
                    break;
                }
            }
            let name = held
                .ok_or_else(|| StoreError::new("other runs hold every name of the launch's run"))?;
            let started = run::Started {
                project: self.project,
                name,
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: Some(Shape::OneAgent {}),
                ticket: None,
                owner: own.owner,
            };
            texts.push(text_of(of_the_run(
                own.id,
                fields.actor.clone(),
                started.into(),
            ))?);
            texts.push(text_of(of_the_run(own.defined_id, None, defined.into()))?);
        }
        let started = agent::Started {
            brief: Some(brief),
            ..self.agent
        };
        texts.push(text_of(EventFields {
            id: self.id,
            session: None,
            data: started.into(),
            ..fields.clone()
        })?);
        Ok(texts)
    }
}

/// The refusal of a launch into the run `run` where the log holds no start of it, or one in another project
/// than `project`, and where the run ended. Whether an end that the log holds still stands is the tree's to
/// say, since a session that goes on takes back the end of a run that Hive opened around it: so the tree is made
/// of the events of the run and of the runs `around` its sessions, which may be absorbed into it, where there is
/// an end, and is not made for a run that never ended.
fn not_joined(
    writing: &dyn Writing,
    run: RunId,
    around: &BTreeSet<RunId>,
    project: ProjectId,
) -> Result<Option<Answer>, StoreError> {
    let (mut of, mut read) = (None, Ok(()));
    let mut ended = false;
    writing.view(&mut |reader| {
        let each_of_all = |each: &mut dyn FnMut(&Stored)| {
            let others = around.iter().copied().filter(|other| *other != run);
            std::iter::once(run)
                .chain(others)
                .try_for_each(|run| each_stored(reader, &Scope::Run(run), &mut *each))
        };
        read = each_of_all(&mut |stored| {
            if let ReadEvent::Read(event) = &stored.event {
                match &event.data {
                    Data::RunStarted(started) if event.run == Some(run) => {
                        of = of.or(Some(started.project));
                    }
                    Data::RunEnded(_) => ended = true,
                    _ => {}
                }
            }
        });
        if ended && read.is_ok() {
            let mut tree = Tree::default();
            read = each_of_all(&mut |stored| tree.apply(stored));
            ended = tree.run(run).is_some_and(|run| run.end.is_some());
        }
    });
    read.map_err(|error| StoreError::new(format!("the run {run} does not read: {error}")))?;
    Ok(match of {
        Some(of) if of == project && ended => Some(refused(&format!(
            "The run {run} has ended, so no session joins it."
        ))),
        Some(of) if of == project => None,
        Some(_) => Some(refused(&format!("The run {run} is of another project."))),
        None => Some(refused(&format!("Hive holds no run {run}."))),
    })
}

/// The text of the event of `fields`.
pub(super) fn text_of(fields: EventFields) -> Result<String, StoreError> {
    let event = Event::new(fields)
        .map_err(|error| StoreError::new(format!("the record does not make: {error}")))?;
    written(&event)
}

/// The text of `event`.
pub(super) fn written(event: &Event) -> Result<String, StoreError> {
    serde_json::to_string(event)
        .map_err(|error| StoreError::new(format!("the record does not write: {error}")))
}

/// The names that a run of its own of the session `harness_id` may take: that of the ingest for a session
/// started by hand, `session-` and the first eight letters and digits of the id, and the same with the first
/// eight of the run's own id.
fn names_of(harness_id: &ExternalId, run: RunId) -> Vec<RunName> {
    let first = |text: &str| -> String {
        let plain = text.chars().filter(char::is_ascii_alphanumeric);
        plain.map(|c| c.to_ascii_lowercase()).take(8).collect()
    };
    // The end of the id of the run is random, where its beginning is the time.
    let own: String = run.to_string().chars().rev().collect();
    let name = format!("session-{}", first(harness_id.as_str()));
    [name.clone(), format!("{name}-{}", first(&own))]
        .iter()
        .filter_map(|text| text.parse().ok())
        .collect()
}

impl Commands {
    /// The commands over what the part shares with them.
    pub(super) fn over(shared: Arc<Shared>) -> Self {
        Self { shared }
    }

    /// How many programs run in `session` that a command left behind, as its keeper says, so that whoever ends a
    /// session unasked can leave one alone that has any. The keeper is asked without the lock of the part.
    ///
    /// # Errors
    ///
    /// Why nobody can say it, in words: the part does not hold the session, or its keeper does not answer.
    pub fn left_behind(&self, session: SessionId) -> Result<usize, String> {
        let folder = {
            let running = self.shared.running.lock();
            let running = running.unwrap_or_else(PoisonError::into_inner);
            let held = running
                .as_ref()
                .and_then(|running| running.held.get(&session));
            held.map(|holding| holding.folder.clone())
        };
        let folder = folder.ok_or("Hive does not hold the session")?;
        left_behind(&folder).map_err(|error| error.to_string())
    }

    /// Checks `asked`, and gives the command that records it, or the answer that refuses it.
    ///
    /// # Errors
    ///
    /// The answer to a command refused before anything is written: a route that is no command of
    /// a session, a body that does not read, a seam that the daemon is not given, a part that does
    /// not run, or a session that the part does not hold.
    pub fn asked(&self, asked: Asked<'_>) -> Result<Recording, Answer> {
        let seams = &self.shared.given.seams;
        let running = self
            .shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(running) = running.as_ref() else {
            return Err(refused(
                "The part launched does not run in this daemon, so it launches, prompts, interrupts and stops no session.",
            ));
        };
        let mut random = || {
            self.shared
                .given
                .entropy
                .draw()
                .map_err(|_| refused("The system gave no randomness for an id of the command."))
        };
        let fields = |id: EventId, run, agent, session, data| EventFields {
            id,
            at: asked.at,
            node: asked.node,
            source: Source::Hive,
            run: Some(run),
            agent: Some(agent),
            session: Some(session),
            turn: None,
            actor: asked.actor.cloned(),
            data,
        };
        if asked.route == "sessions.launch" {
            let body: LaunchBody = read_body(asked.body)?;
            if let Some(refusal) = seams.launch_missing() {
                return Err(refusal);
            }
            let launch = launch_of(
                seams,
                &self.shared.given.declaration,
                &asked,
                body,
                &mut random,
                &running.diagnostics,
            )?;
            let (id, kept) = (launch.launching.event, &launch.kept);
            let data = Data::SessionLaunched(LaunchedKind {
                rotation: None,
                carry: None,
                continues: None,
            });
            return Ok(Recording {
                shared: Arc::clone(&self.shared),
                fields: fields(id, kept.run, kept.agent, kept.session, data),
                asks: Asks::Launch(Box::new(launch)),
                folder: running.launching.clone(),
            });
        }
        let Some(session) = asked.session else {
            return Err(problem(
                &Problem::new(
                    ErrorCode::NotFound,
                    "This route is no command of a session.",
                ),
                &[],
            ));
        };
        let not_held = || {
            problem(
                &Problem::new(
                    ErrorCode::NotFound,
                    format!("No session that this daemon launched and holds has the id {session}."),
                ),
                &[],
            )
        };
        let (text, data, what) = match asked.route {
            "sessions.prompt" => {
                let body: PromptBody = read_body(asked.body)?;
                if begins_anew(&body.text) {
                    return Err(refused(
                        "Hive does not follow a session through /clear yet. Start a new session instead.",
                    ));
                }
                if let Some(refusal) = seams.bodies_missing("sends no prompt") {
                    return Err(refusal);
                }
                let prompt = uuid_of(random()?);
                (
                    Some(body.text.clone()),
                    None,
                    What::Prompt(
                        session,
                        body.text,
                        prompt,
                        matches!(asked.actor, Some(Actor::Person { .. })),
                    ),
                )
            }
            "sessions.interrupt" => (
                None,
                Some(Data::SessionInterrupted(Interrupted {})),
                What::Interrupt(session),
            ),
            "sessions.stop" => (
                None,
                Some(Data::SessionEnded(Ended {
                    cause: EndCause::Stopped {},
                    harness_id: None,
                })),
                What::Stop(session),
            ),
            _ => {
                return Err(problem(
                    &Problem::new(
                        ErrorCode::NotFound,
                        "This route is no command of a session.",
                    ),
                    &[],
                ));
            }
        };
        let Some(holding) = running.held.get(&session) else {
            let Some(before) = before(running, session) else {
                return Err(not_held());
            };
            let (What::Stop(_), Some(data)) = (&what, data) else {
                return Err(refused(&format!(
                    "The session {session} has not begun: it waits until the session {} has ended. Ask again in a moment.",
                    before.kept.session
                )));
            };
            let id = EventId::new(asked.at, random()?);
            return Ok(Recording {
                shared: Arc::clone(&self.shared),
                fields: fields(id, before.kept.run, before.kept.agent, session, data),
                asks: Asks::CallOff(before.kept.session),
                folder: running.launching.clone(),
            });
        };
        if let What::Prompt(..) = &what
            && let Some(why) = holding.ends()
        {
            return Err(refused(&why));
        }
        // Its harness would answer a prompt with the end of the turn, and the prompt would be lost.
        if matches!(what, What::Prompt(..)) && holding.has_spent() {
            return Err(refused(&format!(
                "The session {session} has spent what its budget left it when it was launched, so its harness does nothing more and it takes no prompt. You can stop it, and launch another once the budget has something left."
            )));
        }
        let kept = &holding.kept;
        let id = EventId::new(asked.at, random()?);
        // A prompt's data is made in the job, once its text is kept as a body.
        let data = data.unwrap_or(Data::SessionInterrupted(Interrupted {}));
        Ok(Recording {
            shared: Arc::clone(&self.shared),
            fields: fields(id, kept.run, kept.agent, kept.session, data),
            asks: Asks::Other(what, text),
            folder: holding.pending(),
        })
    }
}

impl Recording {
    /// Hive's id of the session that the command names, or that a launch launches: what the
    /// answer to the command may name.
    pub fn session(&self) -> Option<SessionId> {
        self.fields.session
    }

    /// The id that a launch gives the harness for its new session, from which Hive's id of it is
    /// derived; `None` for a command that launches nothing.
    pub fn harness_id(&self) -> Option<&ExternalId> {
        match &self.asks {
            Asks::Launch(launch) => Some(&launch.harness_id),
            Asks::Rotate(carry) => Some(carry.harness_id()),
            Asks::GoesOn(_) | Asks::Rest(_) | Asks::CallOff(_) | Asks::Other(..) => None,
        }
    }

    /// The harness's id of the prompt that the command sends, where it is one: the turn that answers it is
    /// derived from that id.
    pub fn prompt(&self) -> Option<&ExternalId> {
        match &self.asks {
            Asks::Other(What::Prompt(_, _, prompt, _), _) => Some(prompt),
            Asks::Other(..)
            | Asks::Launch(_)
            | Asks::GoesOn(_)
            | Asks::Rotate(_)
            | Asks::Rest(_)
            | Asks::CallOff(_) => None,
        }
    }

    /// The launch that the command asks for, where it is one.
    fn launch(&self) -> Option<&ToLaunch> {
        match &self.asks {
            Asks::Launch(launch) => Some(launch),
            Asks::GoesOn(_)
            | Asks::Rotate(_)
            | Asks::Rest(_)
            | Asks::CallOff(_)
            | Asks::Other(..) => None,
        }
    }

    /// The run that the body of a launch names, and `None` where it names none and for any other command.
    pub fn joins(&self) -> Option<RunId> {
        self.launch()?.asked.body.run
    }

    /// The launch into a run in whose tree `sessions` stand. The run that Hive opened around one of them, where
    /// it did, is absorbed into the run that the body names or absorbed that one, and its events count for both:
    /// the job looks at them too as it asks whether the end of the run stands.
    #[must_use]
    pub fn beside(mut self, sessions: impl IntoIterator<Item = SessionId>) -> Self {
        if let Asks::Launch(launch) = &mut self.asks {
            launch.starts.around = sessions.into_iter().map(RunId::derived).collect();
        }
        self
    }

    /// Writes the event that records the command and hands what it asks to the part, which does
    /// it once the event is kept: the job of the command (`served.rs`). A command that the disk
    /// does not take is refused, and neither recorded nor done, and so is one that a seam refuses.
    ///
    /// # Errors
    ///
    /// The error of the store, or of the store of bodies, where the record is not written.
    pub fn record(self, writing: &mut dyn Deciding) -> Result<Decided, StoreError> {
        let Self {
            shared,
            mut fields,
            asks,
            folder,
        } = self;
        let (what, launching, mut texts) = match asks {
            Asks::Launch(launch) => {
                let launching = launch.launching.clone();
                match launch.placed(&shared, writing, &fields)? {
                    Ok((what, texts)) => (what, Some(launching), texts),
                    Err(refusal) => return Ok(Decided::Refused(refusal)),
                }
            }
            Asks::GoesOn(on) => match on.placed(&shared, writing, &mut fields, &folder)? {
                Ok((what, launching, texts)) => (what, Some(launching), texts),
                Err(refusal) => return Ok(Decided::Refused(refusal)),
            },
            Asks::Rotate(carry) => return carry.record(&shared, writing, &folder),
            Asks::Rest(rest) => return rest.record(&shared, writing),
            Asks::CallOff(before) => return called_off(&shared, writing, fields, before),
            Asks::Other(what, text) => {
                if let (Some(text), What::Prompt(session, _, prompt, _)) = (text, &what) {
                    if shared.unsettled().contains(session) {
                        return Ok(Decided::Refused(refused(COMES)));
                    }
                    if let Some(why) = ends(&shared, *session) {
                        return Ok(Decided::Refused(refused(&why)));
                    }
                    let body = match kept_text(&shared, writing, &text)? {
                        Ok(body) => body,
                        Err(refusal) => return Ok(Decided::Refused(refusal)),
                    };
                    fields.data = Prompted::new(Some(prompt.clone()), body).into();
                }
                (what, None, Vec::new())
            }
        };
        let id = fields.id;
        texts.push(text_of(fields)?);
        // A launch, a prompt and a stop are kept for the next start of the part before their record
        // is written, so that a daemon killed, or a part stopped, before the act loses none.
        let kept = match &what {
            What::Launch(..) => launching.map(|launching| keep_launching(&folder, &launching)),
            What::Prompt(_, text, prompt, person) => Some(keep_pending(
                &folder,
                &Pending::Prompt {
                    event: id,
                    text: text.clone(),
                    prompt: prompt.clone(),
                    person: *person,
                },
            )),
            What::Stop(_) => Some(keep_pending(&folder, &Pending::Stop { event: id })),
            // For the next start to tell of alone. One that the disk does not take is done all the same.
            What::Interrupt(_) => {
                let session = folder.parent().unwrap_or(&folder);
                keep_interrupt(session, id).ok().map(Ok)
            }
            What::Answer(..)
            | What::NotBegun(_)
            | What::Cut(_)
            | What::GivenUp(_)
            | What::EndedLate(_) => None,
        };
        let pending = match kept.transpose() {
            Ok(pending) => pending,
            Err(error) => {
                not_kept(&shared, &folder, &error);
                return Ok(Decided::Refused(not_taken_by_the_disk(&what, &folder)));
            }
        };
        let launches = match &what {
            What::Launch(_, kept, _) => Some(kept),
            _ => None,
        };
        // The starts of a launch and its record in one append, so that none stands without the others.
        let record = texts.len() - 1;
        let at = append(
            &shared,
            writing,
            texts,
            record,
            pending.as_slice(),
            launches,
        )?;
        if let Some(running) = shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_mut()
        {
            match &what {
                // A stop after a rotation ends the work of the agent, so the session that waits for this one to
                // leave does not begin.
                What::Stop(session) => {
                    if let Some(holding) = running.held.get_mut(*session) {
                        holding.calls_off(CalledOff::Stopped);
                    }
                }
                What::Prompt(session, ..) => {
                    if let Some(holding) = running.held.get_mut(*session) {
                        holding.comes(id);
                    }
                }
                _ => {}
            }
            running.hand(Act {
                record: Recorded { event: id },
                what,
                pending,
            });
        }
        Ok(Decided::Recorded { event: id, at })
    }
}

/// What the part holds of the session before `session`, which did not begin and waits for that one to leave its folder.
fn before(running: &Running, session: SessionId) -> Option<&Holding> {
    let mut held = running.held.values();
    held.find(|holding| (holding.onward.as_ref()).is_some_and(|onward| onward.session == session))
}

/// Writes the stop `fields` of a session that waits for the session `before` to leave its folder, and has it not begin:
/// the job of the command. It is called off first, so that it cannot begin behind the record. It may have begun since the
/// command was checked, and is refused then: a stop of a session that the part holds is another command.
fn called_off(
    shared: &Shared,
    deciding: &mut dyn Deciding,
    fields: EventFields,
    before: SessionId,
) -> Result<Decided, StoreError> {
    let session = fields.session;
    let is_off = at_holding(shared, before, |holding| {
        let waits = (holding.onward.as_ref()).is_some_and(|of| Some(of.session) == session);
        if waits {
            holding.calls_off(CalledOff::Itself);
        }
        waits
    });
    if is_off != Some(true) {
        return Ok(Decided::Refused(refused(
            "The session began or was given up since this was asked for. Ask again.",
        )));
    }
    let id = fields.id;
    let at = append(shared, deciding, vec![text_of(fields)?], 0, &[], None)?;
    Ok(Decided::Recorded { event: id, at })
}

/// Why the session `session` takes no prompt any more, asked in the job that records one: it may have ended, or its
/// keeper may be asked to end it, since the prompt was checked.
fn ends(shared: &Shared, session: SessionId) -> Option<String> {
    let running = shared.running.lock();
    let running = running.unwrap_or_else(PoisonError::into_inner);
    // What a part that shut was asked for is kept for its next start.
    match running.as_ref()?.held.get(&session) {
        Some(holding) => holding.ends(),
        None => Some(format!(
            "The session {session} has ended, so it takes no prompt."
        )),
    }
}

/// The id that the harness is given for a new session on `node`, drawn by `random`, and the id of Hive that it gives the
/// session.
fn drawn(
    declaration: &Declaration,
    node: NodeId,
    random: &mut dyn FnMut() -> Result<[u8; hive_core::id::RANDOM_BYTES], Answer>,
) -> Result<(ExternalId, SessionId), Answer> {
    let harness_id = uuid_of(random()?);
    let scope = match declaration.session_ids {
        IdScope::Node => Some(node),
        IdScope::Everywhere => None,
    };
    let session = SessionId::derived(&declaration.harness, scope, &harness_id);
    Ok((harness_id, session))
}

/// Says in the daemon's log that a command is refused, since the disk did not keep it in `folder`.
fn not_kept(shared: &Shared, folder: &Path, error: &io::Error) {
    if let Some(running) = shared
        .running
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        running.diagnostics.say(format!(
            "launched: a command is refused, since it is not kept in {}: {error}",
            folder.display()
        ));
    }
}

/// Appends `texts` in one append, and gives the position of the one at `record`, which records the
/// command. Where it is not written, the files of `kept` are removed: a command whose record is not
/// written does nothing, at the next start too. The launch of the session that the command `launches` is known to be
/// under way before its record is written ([`Shared::begins`]).
fn append(
    shared: &Shared,
    deciding: &mut dyn Deciding,
    texts: Vec<String>,
    record: usize,
    kept: &[PathBuf],
    launches: Option<&Kept>,
) -> Result<Position, StoreError> {
    if let Some(launched) = launches {
        shared.begins(launched.session, launched.agent);
    }
    let appended = deciding.writer().append(texts);
    if let Ok(Some(Appended::New(at) | Appended::Replaced { position: at, .. })) =
        appended.as_ref().map(|appended| appended.get(record))
    {
        return Ok(*at);
    }
    for path in kept {
        let _ = std::fs::remove_file(path);
    }
    if let Some(launched) = launches {
        shared.is_settled(launched.session);
    }
    appended?;
    Err(StoreError::new("the store kept the record out"))
}

/// Keeps `text`, that of a prompt, as a body in the store of `deciding`, or the answer where its seam keeps
/// none of it, in words for the person.
fn kept_text(
    shared: &Shared,
    deciding: &mut dyn Deciding,
    text: &str,
) -> Result<Result<BodyRef, Answer>, StoreError> {
    let bodies = shared.given.seams.bodies.as_ref();
    let bodies = bodies.ok_or_else(|| StoreError::new("the daemon is given no store of bodies"))?;
    match bodies
        .keep(deciding.blobs(), text)
        .map_err(io::Error::downcast)
    {
        Ok(body) => Ok(Ok(body)),
        Err(Ok(NotLaunched { words, .. })) => Ok(Err(refused(&words))),
        Err(Err(error)) => Err(StoreError::new(format!("the prompt is not kept: {error}"))),
    }
}

/// Where a launch runs, as its seams say.
struct RunsAt {
    placed: Placed,
    /// The definitions that stand for the run, where the launch opens it.
    defined: Option<run::Defined>,
    /// The most that the harness lets the session spend.
    cap: Option<Money>,
    workspace: PathBuf,
    profile: PathBuf,
}

/// Where the launch `asked` runs, asked of its seams, or the answer that refuses it. What the log keeps of
/// a refusal is written here.
fn runs_at(
    shared: &Shared,
    deciding: &mut dyn Deciding,
    asked: &ToPlace,
) -> Result<Result<RunsAt, Answer>, StoreError> {
    let diagnostics = {
        let running = shared.running.lock();
        let running = running.unwrap_or_else(PoisonError::into_inner);
        running.as_ref().map(|running| running.diagnostics.clone())
    };
    let refuses = |seam, error| not_launched(seam, error, diagnostics.as_ref());
    let seams = &shared.given.seams;
    let (Some(placing), Some(runs), Some(workspaces), Some(profiles), Some(logins)) = (
        &seams.placement,
        &seams.runs,
        &seams.workspace,
        &seams.profile,
        &seams.logins,
    ) else {
        return Ok(Err(refused("A seam of the launch is missing.")));
    };
    let placed = match placing.place(asked, deciding) {
        Ok(placed) => placed,
        Err(error) => {
            let (refusal, events) = refuses("placement", error);
            let texts = events.iter().map(written).collect::<Result<Vec<_>, _>>()?;
            if !texts.is_empty() {
                deciding.writer().append(texts)?;
            }
            return Ok(Err(refusal));
        }
    };
    let project = asked.body.project;
    let defined = match asked.opens.then(|| runs.defined(project)).transpose() {
        Ok(defined) => defined,
        Err(error) => return Ok(Err(refuses("definitions of a run", error).0)),
    };
    let cap = match cap_of(placed.left.clone()) {
        Ok(cap) => cap,
        Err(no) => return Ok(Err(refuses("placement", no.into()).0)),
    };
    let workspace = match workspaces.workspace(project, &placed.placement) {
        Ok(workspace) => workspace,
        Err(error) => return Ok(Err(refuses("workspace", error).0)),
    };
    let profile = match profiles.profile(&placed.placement) {
        Ok(profile) => profile,
        Err(error) => return Ok(Err(refuses("profile", error).0)),
    };
    if let Some(account) = account(&placed.placement)
        && let Err(error) = logins.stands(Some(account))
    {
        return Ok(Err(refuses("login", error).0));
    }
    Ok(Ok(RunsAt {
        placed,
        defined,
        cap,
        workspace,
        profile,
    }))
}

impl ToLaunch {
    /// Places the launch, whose record is `fields`, and gives what the part does and the texts that stand
    /// before the record, or the answer that refuses it.
    fn placed(
        self,
        shared: &Shared,
        deciding: &mut dyn Deciding,
        fields: &EventFields,
    ) -> Result<Result<(What, Vec<String>), Answer>, StoreError> {
        let Self {
            asked,
            harness_id,
            prompt,
            kept,
            starts,
            ..
        } = self;
        let project = asked.body.project;
        if let Some(run) = asked.body.run
            && let Some(refusal) = not_joined(&*deciding, run, &starts.around, project)?
        {
            return Ok(Err(refusal));
        }
        let RunsAt {
            placed,
            defined,
            cap,
            workspace,
            profile,
        } = match runs_at(shared, deciding, &asked)? {
            Ok(runs) => runs,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let brief = match kept_text(shared, deciding, &asked.body.brief)? {
            Ok(brief) => brief,
            Err(refusal) => return Ok(Err(refusal)),
        };
        // The agent of a run of the launch's own is its coordinator, whatever the placement says.
        let (parent, step) = if asked.opens {
            (None, None)
        } else {
            (placed.parent, placed.step)
        };
        let name = match name_of(parent.is_none() && step.is_none(), asked.body.role.as_ref()) {
            Ok(name) => name,
            Err(refusal) => return Ok(Err(refusal)),
        };
        let starts = Starts {
            agent: agent::Started {
                name,
                parent,
                step,
                ..starts.agent
            },
            ..starts
        };
        let mut texts = starts.texts(&mut *deciding, fields, brief, defined)?;
        for event in &placed.events {
            texts.push(written(event)?);
        }
        let mut launch = Launch::new(
            kept.session,
            placed.placement,
            workspace,
            profile,
            asked.body.brief,
        );
        launch.harness_id = Some(harness_id);
        launch.role = asked.body.role;
        launch.prompt = Some(prompt);
        launch.cap = cap;
        Ok(Ok((What::Launch(Box::new(launch), kept, How::Anew), texts)))
    }
}

/// The writer of a store as the job of a command holds it, with an inbox that holds nothing, for a test that
/// runs the jobs of these commands without a hub. A test under `tests/` is built against the crate as it
/// ships and cannot name the writer of a job, so this is a type of the crate. No code of the daemon uses it.
pub struct WithoutHub<'a> {
    writing: &'a mut dyn Writing,
    bodies: &'a mut dyn Blobs,
}

impl<'a> WithoutHub<'a> {
    /// A job writes by `writing`, and keeps its bodies in `bodies`.
    pub fn new(writing: &'a mut dyn Writing, bodies: &'a mut dyn Blobs) -> Self {
        Self { writing, bodies }
    }
}

impl Writing for WithoutHub<'_> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        self.writing.view(read);
    }

    fn writer(&mut self) -> Appends<'_> {
        self.writing.writer()
    }
}

impl Deciding for WithoutHub<'_> {
    fn inbox(&mut self, read: &mut dyn FnMut(&Inbox)) -> Result<(), StoreError> {
        read(&Inbox::new());
        Ok(())
    }

    fn blobs(&mut self) -> &mut dyn Blobs {
        self.bodies
    }
}

/// The body of a command, read strictly, or `400 bad_body`.
fn read_body<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Answer> {
    serde_json::from_slice(body).map_err(|error| {
        problem(
            &Problem::new(
                ErrorCode::BadBody,
                format!("The body does not read at {}.", super::unread(&error)),
            ),
            &[],
        )
    })
}

/// A UUID of version 4, as the harness takes the id of a session or of a prompt, made of the ten
/// random bytes given, the first six of which it gives again as its last six: 74 random bits, once
/// the bits of the version and the variant are set.
fn uuid_of(random: [u8; hive_core::id::RANDOM_BYTES]) -> ExternalId {
    let mut bytes = [0_u8; 16];
    bytes[..random.len()].copy_from_slice(&random);
    bytes[10..].copy_from_slice(&random[..6]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let text = uuid::Uuid::from_bytes(bytes).hyphenated().to_string();
    ExternalId::from_reported(&text)
        .unwrap_or_else(|_| unreachable!("a UUID is an id of a harness"))
}

/// The launch that `body` asks for, checked, with the ids of all that it writes. The
/// harness's id of the session is a new UUID, and Hive's id of the session is the one derived from
/// it, as Hive derives the id of any session of the harness ([`Tree::by_hand`]): so the stream's
/// events name the session that `session.launched` names before the harness says anything, also
/// where the context of observation does not know the launch.
///
/// The run is the one that `body` names, and else one of its own, which only a person opens so: a run that an
/// agent or a rule starts names what started it, which the body of a launch does not.
///
/// [`Tree::by_hand`]: hive_adapter::Tree::by_hand
fn launch_of(
    seams: &LaunchSeams,
    declaration: &Declaration,
    asked: &Asked<'_>,
    body: LaunchBody,
    random: &mut dyn FnMut() -> Result<[u8; hive_core::id::RANDOM_BYTES], Answer>,
    diagnostics: &Diagnostics,
) -> Result<ToLaunch, Answer> {
    let failed = |seam: &str, error| not_launched(seam, error, Some(diagnostics)).0;
    let (Some(definitions), Some(logins)) = (&seams.definitions, &seams.logins) else {
        return Err(refused("A seam of the launch is missing."));
    };
    let run = match body.run {
        Some(run) => run,
        None => RunId::new(asked.at, random()?),
    };
    let agent = AgentId::new(asked.at, random()?);
    let (harness_id, session) = drawn(declaration, asked.node, random)?;
    let own = match (body.run, asked.actor) {
        (Some(_), _) => None,
        (None, Some(Actor::Person { person })) => Some(OwnRun {
            id: EventId::new(asked.at, random()?),
            defined_id: EventId::new(asked.at, random()?),
            owner: *person,
            names: names_of(&harness_id, run),
        }),
        (None, _) => {
            return Err(refused(
                "Only a person launches a session into a run of its own; name the run that it joins.",
            ));
        }
    };
    // What these two would refuse only as the session starts is refused before anything is recorded.
    definitions
        .stands(body.role.as_ref())
        .map_err(|error| failed("definition", error))?;
    logins
        .stands(None)
        .map_err(|error| failed("login", error))?;
    let starts = Starts {
        project: body.project,
        id: EventId::new(asked.at, random()?),
        agent: agent::Started {
            name: name_of(own.is_some(), body.role.as_ref())?,
            // What the placement says, once it is asked.
            parent: None,
            step: None,
            template: None,
            role: body.role.clone().map(|role| AgentRole::Role { role }),
            hosting: Hosting::OwnSession,
            brief: None,
            worker: None,
        },
        run: own,
        around: BTreeSet::new(),
    };
    let opens = starts.run.is_some();
    Ok(ToLaunch {
        harness_id: harness_id.clone(),
        prompt: uuid_of(random()?),
        launching: Launching {
            event: EventId::new(asked.at, random()?),
            end: EventId::new(asked.at, random()?),
            run_end: if opens {
                Some(EventId::new(asked.at, random()?))
            } else {
                None
            },
            node: asked.node,
            session,
            run,
            agent,
            harness_id: Some(harness_id),
        },
        kept: Kept {
            session,
            run,
            agent,
            reach: String::new(),
        },
        asked: ToPlace {
            body,
            actor: asked.actor.cloned(),
            node: asked.node,
            at: asked.at,
            run,
            opens,
            agent,
            session,
        },
        starts,
    })
}

/// The name of the agent of a launch in the role `role`: that of the root of a run where it is the
/// `coordinator`, and otherwise that of its role, or `worker` where it has none. Of two agents of one name the
/// tree tells the address.
fn name_of(coordinator: bool, role: Option<&RoleName>) -> Result<AgentName, Answer> {
    let name = match role {
        _ if coordinator => ROOT,
        Some(role) => role.as_str(),
        None => "worker",
    };
    name.parse()
        .map_err(|_| refused("The role of the launch is no name of an agent."))
}

/// The answer to a command that the disk of Hive's home did not take. A stop says how the session is
/// ended by hand, since a session that the person means to end goes on.
fn not_taken_by_the_disk(what: &What, folder: &Path) -> Answer {
    const DISK: &str = "The disk that holds Hive's home did not take the command, so it is neither recorded nor done. Free space on that disk and ask again";
    if !matches!(what, What::Stop(_)) {
        return refused(&format!("{DISK}."));
    }
    let keeper = folder
        .parent()
        .and_then(|session| std::fs::read(session.join(REACH)).ok())
        .and_then(|bytes| serde_json::from_slice::<Reach>(&bytes).ok());
    refused(&match keeper {
        Some(reach) => format!(
            "{DISK}, or end the session by hand: end the process {} on this node, which keeps it.",
            reach.keeper
        ),
        None => format!("{DISK}. No process keeps the session now."),
    })
}

/// The answer to a command whose id came before with another path or body.
fn conflict() -> Answer {
    problem(
        &Problem::new(
            ErrorCode::CommandConflict,
            "This id of a command came before with another path or body.",
        ),
        &[],
    )
}

/// The sessions in the tree of `run`. The list of them is asked, since the whole tree of a run of many
/// sessions takes several times as long and the hub waits meanwhile. The list holds none of a run that was
/// absorbed into another, and the tree does.
///
/// # Errors
///
/// A [`Problem`] where the views do not read.
pub fn sessions_in(views: &dyn Views, run: RunId) -> Result<Vec<SessionId>, Problem> {
    let keep = Keep {
        run: Some(run),
        ..Keep::default()
    };
    let (mut sessions, _) = views.sessions(&keep, None, usize::MAX)?;
    if sessions.is_empty() {
        sessions = (views.run_tree(run)?).map_or_else(Vec::new, |tree| tree.sessions);
    }
    Ok(sessions.into_iter().map(|view| view.session.id).collect())
}

impl Serve for Commands {
    /// None: the hub hands it the routes of [`hive_api::contract::launch::COMMANDS`] by their ids,
    /// and the resource `sessions` stays the server's.
    fn resources(&self) -> &'static [Resource] {
        &[]
    }

    fn answer(&self, asking: Asking<'_>, serving: &Serving<'_>) -> Reply {
        let body = asking.body;
        let Reached::Credential { route, params, .. } = asking.passed.reach() else {
            return Reply::Whole(problem(
                &Problem::new(
                    ErrorCode::NotFound,
                    "This route is no command of a session.",
                ),
                &[],
            ));
        };
        let session = if route.path.contains("{session}") {
            match path_value::<SessionId>(&params, "session") {
                Ok(session) => Some(session),
                Err(bad) => {
                    return Reply::Whole(problem(
                        &Problem::new(ErrorCode::BadParameter, bad.to_string()),
                        &[],
                    ));
                }
            }
        } else {
            None
        };
        let asked = Asked {
            route: route.id,
            session,
            body,
            actor: serving.actor,
            node: serving.state.installation.node,
            at: serving.state.at,
        };
        let mut recording = match self.asked(asked) {
            Ok(recording) => recording,
            Err(answer) => return Reply::Whole(answer),
        };
        if let Some(run) = recording.joins() {
            match sessions_in(serving.state.views, run) {
                Ok(sessions) => recording = recording.beside(sessions),
                Err(unread) => return Reply::Whole(problem(&unread, &[])),
            }
        }
        Reply::Command(Command::deciding(
            move |deciding| recording.record(deciding),
            conflict(),
        ))
    }
}
