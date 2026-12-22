//! The commands of the sessions that the daemon launches: `sessions.launch`, `sessions.prompt`,
//! `sessions.interrupt` and `sessions.stop` ([`hive_api::contract::launch::COMMANDS`]).
//!
//! [`Commands`] answers them over what the part `launched` holds ([`super::part`]). Each is checked
//! under the lock of the hub and answered with a command (`served.rs`): its job writes the event
//! that records it, `session.launched`, `session.prompted`, `session.interrupted` or the end
//! `stopped` of `session.ended`, in the session's run and under its agent, with the actor of the
//! request, and hands what it asks to the part's thread, which does it once that event is kept.
//! A prompt, an interrupt and a stop name a session that the part holds; any other is
//! `404 not_found`.
//!
//! A launch goes through seams, each given by the block that owns its truth:
//!
//! | Seam | What it gives | Its owner |
//! |---|---|---|
//! | placement | where the session runs, its model, effort and account, and the run and agent that it starts in | B36, the router's enforcement |
//! | workspace | the folder of the project's workspace on this node | B27, the project tree |
//! | profile | the home of the account's profile on this node | B31, accounts |
//! | logins | how the session signs in to its account | B29, the vault |
//! | definitions | the person's definition of the launch, its role rendered | B11, the registry |
//!
//! The daemon names the program of the harness on its node as setup finds it (B12), and a prompt's
//! text is kept as a body through the door `stored` (B08's store of bodies, behind B30's
//! sanitizer). Until the daemon is given a seam, a command that needs it is refused
//! `422 command_refused`, with words that name the seam and its owner, and nothing is written.
//!
//! The hub hands these routes to [`Commands`] by their ids, and turns the installation's setting
//! `steer` on only where the part runs: the daemon's lines of contract change #320 (B14).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use hive_adapter::{Declaration, IdScope, Launch};
use hive_api::contract::door::Reached;
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::launch::{LaunchBody, PromptBody};
use hive_api::contract::resource::Resource;
use hive_api::contract::routes::path_value;
use hive_api::server::{Answer, Asking, problem};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::event::session::{Ended, Interrupted, Launched as LaunchedKind, Prompted};
use hive_core::event::{Data, Event, EventFields, EventId, Source};
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId};
use hive_core::placement::Placement;
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_store::contract::{Appended, StoreError};

use hive_claude::launch::control::{Definitions, Logins};

use super::keeper::{REACH, Reach};
use super::part::{Act, Kept, Launching, Pending, Shared, What, keep_launching, keep_pending};
use crate::daemon::parts::Serve;
use crate::daemon::served::{Command, Decided, Reply, Serving, Writing};

/// Where a launched session runs, and the run and agent that it starts in, as the router's
/// enforcement decides them (B36). The seam is asked while the command is checked, under the lock
/// of the hub, where nothing is written: a record of the run and the agent that B36 makes is
/// written in the command's job, before the record of the launch.
#[derive(Clone, Debug)]
pub struct Placed {
    /// The run of the session.
    pub run: RunId,
    /// The agent of the session.
    pub agent: AgentId,
    /// Where it runs, its model, effort and account.
    pub placement: Placement,
}

/// The placement of a launch: B36's seam.
pub trait Placing: Send + Sync {
    /// Where the launch asked for runs, and the run and agent it starts in.
    fn place(&self, asked: &LaunchBody) -> io::Result<Placed>;
}

/// The workspace of a launch on this node: B27's seam.
pub trait Workspaces: Send + Sync {
    /// The folder of the workspace of `project` on this node, for a session placed so.
    fn workspace(&self, project: ProjectId, placement: &Placement) -> io::Result<PathBuf>;
}

/// The profile of a launch on this node: B31's seam.
pub trait Profiles: Send + Sync {
    /// The home of the profile of the account of `placement` on this node.
    fn profile(&self, placement: &Placement) -> io::Result<PathBuf>;
}

/// The store of bodies behind the door `stored`: B08's seam, behind B30's sanitizer.
pub trait Bodies: Send + Sync {
    /// Keeps `text` as a body, and gives its reference.
    fn keep(&self, text: &str) -> io::Result<BodyRef>;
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
    /// The program of the harness on this node, by an absolute path, as setup finds it (B12).
    pub program: Option<PathBuf>,
    /// Where the harness reads the settings that the administrator of the machine manages, whether
    /// the files are there or not. Where one keeps Hive's hooks from running, a launch is refused.
    pub managed: Vec<PathBuf>,
    /// The store of bodies, in which the text of a prompt is kept: B08 behind B30.
    pub bodies: Option<Arc<dyn Bodies>>,
}

/// A seam that a command needs and the daemon was not given.
fn missing(name: &str, owner: &str, what: &str) -> Answer {
    refused(&format!(
        "This daemon is not given the seam of the {name} ({owner}), so it {what}."
    ))
}

/// `422 command_refused` with these words.
fn refused(message: &str) -> Answer {
    problem(&Problem::new(ErrorCode::CommandRefused, message), &[])
}

impl LaunchSeams {
    /// The refusal of a launch for the first seam of the table of the module doc that is missing,
    /// then the program and the store of bodies.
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
        if self.program.is_none() {
            return Some(missing("program of the harness", "B12, setup", LAUNCHES));
        }
        self.bodies_missing("launches no session")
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
pub struct Commands {
    shared: Arc<Shared>,
}

/// A command checked, whose job writes its record and hands what it asks to the part.
pub struct Recording {
    shared: Arc<Shared>,
    fields: EventFields,
    /// The text of a prompt, kept as a body in the job.
    text: Option<String>,
    what: What,
    /// The folder in which the command is kept until it is done.
    folder: PathBuf,
    /// What is kept of a launch until it began.
    launching: Option<Launching>,
}

impl Commands {
    /// The commands over what the part shares with them.
    pub(super) fn over(shared: Arc<Shared>) -> Self {
        Self { shared }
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
            let (launch, kept) = launch_of(
                seams,
                &self.shared.given.declaration,
                asked.node,
                &body,
                &mut random,
                &running.diagnostics,
            )?;
            let id = EventId::new(asked.at, random()?);
            let launching = Launching {
                event: id,
                end: EventId::new(asked.at, random()?),
                node: asked.node,
                session: kept.session,
                run: kept.run,
                agent: kept.agent,
                harness_id: launch.harness_id.clone(),
            };
            let data = Data::SessionLaunched(LaunchedKind {
                rotation: None,
                carry: None,
                continues: None,
            });
            return Ok(Recording {
                shared: Arc::clone(&self.shared),
                fields: fields(id, kept.run, kept.agent, kept.session, data),
                text: None,
                what: What::Launch(Box::new(launch), kept),
                folder: running.launching.clone(),
                launching: Some(launching),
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
            return Err(not_held());
        };
        // It is held for the lines of its stream alone, and would take no prompt.
        if holding.stopped && matches!(what, What::Prompt(..)) {
            return Err(refused(&format!(
                "The session {session} was stopped and has ended, so it takes no prompt."
            )));
        }
        let kept = &holding.kept;
        let id = EventId::new(asked.at, random()?);
        // A prompt's data is made in the job, once its text is kept as a body.
        let data = data.unwrap_or(Data::SessionInterrupted(Interrupted {}));
        Ok(Recording {
            shared: Arc::clone(&self.shared),
            fields: fields(id, kept.run, kept.agent, kept.session, data),
            text,
            what,
            folder: holding.pending(),
            launching: None,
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
        match &self.what {
            What::Launch(launch, _) => launch.harness_id.as_ref(),
            _ => None,
        }
    }

    /// Writes the event that records the command and hands what it asks to the part, which does
    /// it once the event is kept: the job of the command (`served.rs`). A command that the disk
    /// does not take is refused, and neither recorded nor done.
    ///
    /// # Errors
    ///
    /// The error of the store, or of the store of bodies, where the record is not written.
    pub fn record(self, writing: &mut dyn Writing) -> Result<Decided, StoreError> {
        let Self {
            shared,
            mut fields,
            text,
            what,
            folder,
            launching,
        } = self;
        if let (Some(text), What::Prompt(_, _, prompt, _)) = (text, &what) {
            let bodies = shared
                .given
                .seams
                .bodies
                .clone()
                .ok_or_else(|| StoreError::new("the daemon is given no store of bodies"))?;
            let body = bodies
                .keep(&text)
                .map_err(|error| StoreError::new(format!("the prompt is not kept: {error}")))?;
            fields.data = Data::SessionPrompted(Prompted {
                prompt: Some(prompt.clone()),
                body,
            });
        }
        let event = Event::new(fields)
            .map_err(|error| StoreError::new(format!("the record does not make: {error}")))?;
        let id = event.id;
        let text = serde_json::to_string(&event)
            .map_err(|error| StoreError::new(format!("the record does not write: {error}")))?;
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
            What::Interrupt(_) | What::Answer(..) | What::NotBegun(_) => None,
        };
        let pending = match kept.transpose() {
            Ok(pending) => pending,
            Err(error) => {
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
                return Ok(Decided::Refused(not_taken_by_the_disk(&what, &folder)));
            }
        };
        let appended = writing.writer().append(vec![text]);
        let at = match appended.as_deref() {
            Ok(
                [
                    Appended::New(at) | Appended::Replaced { position: at, .. },
                    ..,
                ],
            ) => *at,
            _ => {
                // A command whose record is not written does nothing, at the next start too.
                if let Some(pending) = &pending {
                    let _ = std::fs::remove_file(pending);
                }
                appended?;
                return Err(StoreError::new("the store kept the record out"));
            }
        };
        if let Some(running) = shared
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
        {
            running.hand(Act {
                record: Recorded { event: id },
                what,
                pending,
            });
        }
        Ok(Decided::Recorded { event: id, at })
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

/// The launch that `body` asks for, through the seams, with what the part keeps of it. The
/// harness's id of the session is a new UUID, and Hive's id of the session is the one derived from
/// it, as Hive derives the id of any session of the harness ([`Tree::by_hand`]): so the stream's
/// events name the session that `session.launched` names before the harness says anything, also
/// where the context of observation does not know the launch.
///
/// The error of a seam is said in the daemon's log (`diagnostics`), not to the client: it may
/// name a folder of the node.
///
/// [`Tree::by_hand`]: hive_adapter::Tree::by_hand
fn launch_of(
    seams: &LaunchSeams,
    declaration: &Declaration,
    node: NodeId,
    body: &LaunchBody,
    random: &mut dyn FnMut() -> Result<[u8; hive_core::id::RANDOM_BYTES], Answer>,
    diagnostics: &crate::daemon::diagnostics::Diagnostics,
) -> Result<(Launch, Kept), Answer> {
    let failed = |seam: &str, error: io::Error| {
        diagnostics.say(format!("launched: the {seam} of a launch failed: {error}"));
        refused(&format!(
            "The {seam} of the launch failed; the daemon's log says why."
        ))
    };
    let (Some(placing), Some(workspaces), Some(profiles)) =
        (&seams.placement, &seams.workspace, &seams.profile)
    else {
        return Err(refused("A seam of the launch is missing."));
    };
    let placed = placing
        .place(body)
        .map_err(|error| failed("placement", error))?;
    let workspace = workspaces
        .workspace(body.project, &placed.placement)
        .map_err(|error| failed("workspace", error))?;
    let profile = profiles
        .profile(&placed.placement)
        .map_err(|error| failed("profile", error))?;
    let harness_id = uuid_of(random()?);
    let scope = match declaration.session_ids {
        IdScope::Node => Some(node),
        IdScope::Everywhere => None,
    };
    let session = SessionId::derived(&declaration.harness, scope, &harness_id);
    let mut launch = Launch::new(
        session,
        placed.placement,
        workspace,
        profile,
        body.brief.clone(),
    );
    launch.harness_id = Some(harness_id);
    launch.role.clone_from(&body.role);
    launch.prompt = Some(uuid_of(random()?));
    let kept = Kept {
        session,
        run: placed.run,
        agent: placed.agent,
        reach: String::new(),
    };
    Ok((launch, kept))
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
        match self.asked(asked) {
            Ok(recording) => Reply::Command(Command::new(
                move |writing| recording.record(writing),
                conflict(),
            )),
            Err(answer) => Reply::Whole(answer),
        }
    }
}
