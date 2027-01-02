//! The carrying of the work of an agent from one session to the next, over the transcripts, the vault, the
//! log and the launched sessions of this daemon.
//!
//! [`Carrying::begin`] gives the job of a rotation whose way is decided. It reads what the way needs, the
//! transcript for a pack, on the thread that calls it, and never on the writer of the store. The job then
//! judges the session again and records the rotation (`daemon/launched/commands/rotate.rs`).
//!
//! Where the way is to ask the agent, the job sends the question, and the rotation waits for the answer
//! ([`super::wait`]). [`Carrying::look`] looks at each wait. Once the answer is there, or none can come, it
//! writes the document, keeps the handoff with its record (`session.handed_off`), and carries the work on.
//!
//! **A rotation ends nothing that works.** One by policy whose agent still writes when the time is up is let
//! go, and so is one in whose session something goes on by then. Only a person who rotates the agent by hand cuts what
//! runs.
//!
//! **What the agent wrote is read only behind the end of its work.** The end of a turn stands in the log before the
//! harness knows whether a hook of the person's sends the agent on, so that end alone is no word of it. The answer is
//! read, kept and carried on once the harness says that the session rests ([`super::word`]), for a handoff that is only
//! kept and for a rotation by hand as well. A session that is gone gives no such word: there the last work that the log
//! holds decides, once the spool holds nothing more of it.
//!
//! **Nor does it start something that nobody asked for.** Where policy rotates a session that rests, its
//! handoff is kept and the session ends, and nothing is launched. The next one starts with the next word to
//! the agent ([`super::wish`]). One with open work goes on at once.
//!
//! A document passes the sanitizer whole before it is kept or sent. While the vault does not say which
//! values it guards, no document is made, and the rotation says so. One that was kept passes it once more before it is sent,
//! in the job that sends it.
//!
//! **A rotation that the person asked for and that is let go is told to them**, with the words that they gave for the next
//! session (`daemon/inbox/unrotated.rs`): their command was answered as the agent was asked. What policy or the scheduler
//! asked for is said in the log of the daemon alone.

use core::num::NonZeroU32;
use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_adapter::{Line, Whose};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::launch::{LaunchBody, PromptBody};
use hive_api::contract::rotation::Held as Refusal;
use hive_api::contract::transcripts::UnreadWhy;
use hive_api::server::{Answer, problem};
use hive_claude::launch::rest::Busy;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, Entropy};
use hive_core::event::session::{CarryHow, HandedOff};
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::spine::EndCause;
use hive_core::time::{Duration, Timestamp};
use hive_orch::handoff::ask::prompt;
use hive_orch::handoff::carried::Carried;
use hive_orch::handoff::format::{Sections, Stands};
use hive_orch::pack::gather::{Gather, Pack};
use hive_orch::pack::tools;
use hive_orch::rotation::await_handoff::{For, Heard, over, settle, starts};
use hive_orch::rotation::decide::Way;
use hive_orch::rotation::kept::{Documents, Prompts};
use hive_orch::rotation::listen::{Listening, SoFar, Still, Words};
use hive_orch::rotation::policy::{Beside, Launcher};
use hive_orch::rotation::read::{Held, Inside, Life, Word};
use hive_rules::sanitizer::{Finder, Why};
use hive_store::contract::{Appended, Reader, StoreError, Stored};
use hive_store::projections::tree::last::{Last, Mark};

use super::plan::{Asks, Plan};
use super::stays::{LastEnd, Stays};
use super::transcript::hear;
use super::wait::{Waiting, Waits, kept_of};
use super::word::{NOT_TAKEN_IN, word};
use crate::daemon::hub::NotWritten;
use crate::daemon::inbox::unrotated::{GivenBack, NotRotated};
use crate::daemon::launched::commands::rotate::{Document, Rotating, Saw, StartsFrom, brief_of};
use crate::daemon::launched::commands::{Asked, Commands};
use crate::daemon::placing::laid::Laid;
use crate::daemon::served::{Decided, Deciding, Job, Writing};
use crate::import::folders::Looks;
use crate::transcript::file::Shelf;
use crate::transcript::{BOUNDS, unread};

/// How the lines of a transcript of one harness are read.
pub type ReadsLines = fn(&[u8], Whose) -> Option<Line>;

/// The values that the vault guards now, or why they cannot be asked for.
pub type Guards = Arc<dyn Fn() -> Result<Arc<dyn Finder + Send + Sync>, String> + Send + Sync>;

/// What is read of the disk for a launch before the job that places it ([`Write::reads_for_launch`]), or `None`
/// where nobody reads.
///
/// [`Write::reads_for_launch`]: crate::daemon::served::Write::reads_for_launch
pub type Lays = Arc<dyn Fn(&LaunchBody) -> Option<Arc<Laid>> + Send + Sync>;

/// What runs in a session as the run tree and the inbox have it now, or `None` where the tree does not hold it. It takes
/// the lock of the hub.
pub type Runs = Arc<dyn Fn(SessionId) -> Option<Inside> + Send + Sync>;

/// Whether a hook of the session of a plan waits to be taken into the log, or may ([`waits_in`](super::word::waits_in)).
pub type Spooled = Arc<dyn Fn(&Plan) -> bool + Send + Sync>;

/// Tells the person that a rotation of theirs was let go, and gives their words back ([`Write::not_rotated`]), or says why
/// they were not told.
///
/// It gives whether the person has the words with that.
///
/// [`Write::not_rotated`]: crate::daemon::served::Write::not_rotated
pub type GivesBack = Arc<dyn Fn(NotRotated) -> Result<GivenBack, String> + Send + Sync>;

/// How many events of the log are not known now, as the installation gives their number ([`Write::unknown_events`]).
///
/// [`Write::unknown_events`]: crate::daemon::served::Write::unknown_events
pub type Unknown = Arc<dyn Fn() -> Option<NonZeroU32> + Send + Sync>;

/// Why nobody but a person who looks can say that a session which Hive did not run last has ended, or `None` where it is
/// proven that no process runs it, or where the person says with what they ask what nobody can prove. It looks at the
/// disk.
pub type Open = Arc<dyn Fn(SessionId, &Asks) -> Option<Refusal> + Send + Sync>;

/// Runs a job on the writer of the store and waits until what it wrote is kept.
pub type Decides<'a> = dyn Fn(Job) -> Result<Decided, NotWritten> + 'a;

/// How long the words of a turn that finished may take to reach the transcript, in milliseconds. The
/// harness writes the line and calls its hooks side by side.
const WRITTEN_WITHIN_MS: u64 = 10_000;

/// How long the person is not told again of a rotation that was let go where the inbox took nothing, in milliseconds. It
/// takes nothing while steer is off or the vault is closed, which can be for days.
const TOLD_AGAIN_MS: u64 = 10_000;

/// Why a rotation by policy goes no further than the handoff, of a session that `stays`.
fn goes_on_since(stays: &Stays) -> Next {
    Next::Over(Some(format!("the session {stays}, so it goes on")))
}

/// What the carrying asks of the part that holds the sessions that Hive launched (`daemon/launched`).
pub trait Sessions: Send + Sync {
    /// The sessions that the part holds now.
    fn held(&self) -> Vec<SessionId>;

    /// Why the harness of `session` does not say that the session rests, or `None` where it does
    /// ([`Rests::busy`](crate::daemon::launched::part::Rests::busy)).
    fn busy(&self, session: SessionId) -> Option<Busy>;

    /// How many programs run in `session` that a command left behind, as the keeper of its processes says.
    ///
    /// # Errors
    ///
    /// Why nobody can say it, in words: the part does not hold the session, or its keeper does not answer.
    fn left_behind(&self, session: SessionId) -> Result<usize, String>;

    /// The command that sends `text` to the session of `plan` as a prompt at `at`: the harness's id of the
    /// prompt, and the job that records it.
    ///
    /// # Errors
    ///
    /// The answer that refuses it, as for a session that the part does not hold.
    fn ask(&self, plan: &Plan, text: &str, at: Timestamp) -> Result<(ExternalId, Job), Answer>;

    /// The job that carries `rotating` out.
    ///
    /// # Errors
    ///
    /// The answer that refuses it.
    fn rotate(&self, rotating: Rotating) -> Result<Job, Answer>;

    /// The job that ends the session of `plan`, of which `saw` was seen, as rotated at `at` and starts nothing.
    ///
    /// # Errors
    ///
    /// The answer that refuses it.
    fn rest(&self, plan: &Plan, saw: Saw, at: Timestamp) -> Result<Job, Answer>;

    /// Keeps `text` as a body, as the text of a prompt is kept, or gives the answer where none is kept.
    ///
    /// # Errors
    ///
    /// The error of the store of bodies.
    fn keep(
        &self,
        deciding: &mut dyn Deciding,
        text: &str,
    ) -> Result<Result<BodyRef, Answer>, StoreError>;
}

impl Sessions for Commands {
    fn held(&self) -> Vec<SessionId> {
        Self::held(self)
    }

    fn busy(&self, session: SessionId) -> Option<Busy> {
        Self::busy(self, session)
    }

    fn left_behind(&self, session: SessionId) -> Result<usize, String> {
        Self::left_behind(self, session)
    }

    fn ask(&self, plan: &Plan, text: &str, at: Timestamp) -> Result<(ExternalId, Job), Answer> {
        let body = serde_json::to_vec(&asks_for(text))
            .map_err(|_| refused("The question does not write."))?;
        let recording = self.asked(Asked {
            route: "sessions.prompt",
            session: Some(plan.session),
            body: &body,
            actor: Some(&plan.actor),
            node: plan.node,
            at,
        })?;
        let question = recording.prompt().cloned();
        let question = question.ok_or_else(|| refused("The question has no id."))?;
        Ok((
            question,
            Box::new(move |deciding| recording.record(deciding)),
        ))
    }

    fn rotate(&self, rotating: Rotating) -> Result<Job, Answer> {
        let recording = Self::rotate(self, rotating)?;
        Ok(Box::new(move |deciding| recording.record(deciding)))
    }

    fn rest(&self, plan: &Plan, saw: Saw, at: Timestamp) -> Result<Job, Answer> {
        let recording = Self::rest(self, plan.before(), plan.actor.clone(), at, saw)?;
        Ok(Box::new(move |deciding| recording.record(deciding)))
    }

    fn keep(
        &self,
        deciding: &mut dyn Deciding,
        text: &str,
    ) -> Result<Result<BodyRef, Answer>, StoreError> {
        Self::keep(self, deciding, text)
    }
}

/// What the carrying asks of the daemon.
pub struct Given {
    /// The folder in which the waits are kept.
    pub folder: PathBuf,
    /// The sessions that Hive launched.
    pub sessions: Arc<dyn Sessions>,
    /// What reads the disk for the launch of a next session.
    pub lays: Lays,
    /// What runs in a session.
    pub runs: Runs,
    /// What looks into the spool.
    pub spooled: Spooled,
    /// What looks whether a process of somebody else may run a session.
    pub open: Open,
    /// What counts the events that are not known.
    pub unknown: Unknown,
    /// The transcripts.
    pub shelf: Arc<dyn Shelf>,
    /// The harnesses whose transcripts can be read, by their names.
    pub readers: Vec<(&'static str, ReadsLines)>,
    /// The values that no document may hold.
    pub guards: Guards,
    /// The log, on a reader of its own.
    pub log: Box<dyn Reader>,
    /// What tells the person of a rotation that was let go.
    pub gives_back: GivesBack,
    /// The clock of the daemon.
    pub clock: Arc<dyn Clock>,
    /// The randomness of the ids that it makes.
    pub entropy: Arc<dyn Entropy>,
    /// The log of the daemon.
    pub says: Arc<dyn Fn(String) + Send + Sync>,
}

/// The carrying of the work from session to session.
pub struct Carrying {
    sessions: Arc<dyn Sessions>,
    lays: Lays,
    runs: Runs,
    spooled: Spooled,
    open: Open,
    unknown: Unknown,
    shelf: Arc<dyn Shelf>,
    readers: Vec<(&'static str, ReadsLines)>,
    guards: Guards,
    log: Mutex<Box<dyn Reader>>,
    gives_back: GivesBack,
    clock: Arc<dyn Clock>,
    entropy: Arc<dyn Entropy>,
    says: Arc<dyn Fn(String) + Send + Sync>,
    waits: Arc<Waits>,
    /// What wakes the thread that looks at the waits, where one runs.
    awake: Arc<Mutex<Option<Sender<()>>>>,
    /// What each wait heard so far, so that a look reads on where the last one stopped.
    hearing: Mutex<BTreeMap<SessionId, Hearing>>,
    /// Since when the document of a wait could not be carried on.
    held_back: Mutex<BTreeMap<SessionId, Timestamp>>,
    /// When the inbox last took nothing of a rotation that was let go.
    untold: Mutex<Option<Timestamp>>,
}

/// What the log says of a session that a rotation is decided for.
#[derive(Clone, Debug)]
pub struct Looked {
    /// What was seen, which the job of the rotation reads on from.
    pub saw: Saw,
    /// The document that is kept of the session.
    pub documents: Documents,
    /// Who gave its prompts.
    pub prompts: Prompts,
    /// What the harness counted at the end of its last turn, and what came after it.
    pub life: Life,
    /// Whether the log holds a launch of the session.
    pub launched: bool,
    /// Whose process was the last one on the session, by the rule of the run tree. A launch counts as the record of Hive
    /// that it went on with one, so a session of Hive's that the person took up in a terminal is theirs from then on.
    ran: Last,
    /// What became of its last end for a next session.
    pub(super) last_end: LastEnd,
    /// What the session was launched with, where that was a document.
    pub carried: Option<CarryHow>,
    /// The run and the agent of a launch with a brief, whose text was not looked up yet.
    briefed: Option<(RunId, AgentId)>,
}

impl Looked {
    /// What is known of a session of the agent `agent` before its log is read.
    pub(super) fn new(agent: AgentId) -> Self {
        Self {
            saw: Saw::default(),
            documents: Documents::new(agent),
            prompts: Prompts::default(),
            life: Life::default(),
            launched: false,
            ran: Last::default(),
            last_end: LastEnd::default(),
            carried: None,
            briefed: None,
        }
    }

    /// Why no next session goes on with the work of the session of `plan`, whoever asks: somebody took it up beside the
    /// process that Hive runs in it, as in a terminal, and Hive ends no process that it did not start. `None` where nothing
    /// says so, and for the return to a session, since nothing runs in that one any more.
    pub(super) fn beside(&self, plan: &Plan) -> Option<String> {
        let lives = plan.end.is_none() && !plan.asks.returns;
        self.ran.in_it_since().filter(|_| lives)?;
        Some(format!(
            "The session {} was taken up in a terminal as well, and nothing says that it was closed there. Hive ends no process that it did not start, and no next session begins beside one. Close it there first. Where that terminal is gone, stop the session and go on with its work then.",
            plan.session
        ))
    }

    /// Whether the last process on the session is one that Hive started.
    pub(super) fn is_hives(&self) -> bool {
        self.ran.is_hives()
    }

    /// Takes an event of the session.
    fn take(&mut self, stored: &Stored) {
        self.life.take(stored);
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        if let Some(mark) = Mark::of(event) {
            self.ran.take(mark, event.at, event.id);
        }
        if let Data::SessionLaunched(launched) = &event.data {
            self.launched = true;
            self.carried = launched.carry.as_ref().map(|carry| carry.how);
            let from_a_brief = launched.carry.is_none();
            self.briefed = event.run.zip(event.agent).filter(|_| from_a_brief);
        }
        self.last_end.take(event);
        self.documents.take(event);
        self.prompts.take(event);
    }

    /// Reads on in the log of `session`, and hands each new event to `each` as well.
    fn on(
        &mut self,
        log: &dyn Reader,
        session: SessionId,
        each: &mut dyn FnMut(&Event),
    ) -> Result<(), String> {
        let mut saw = core::mem::take(&mut self.saw);
        let read = saw.on(log, session, &mut |stored| {
            self.take(stored);
            if let ReadEvent::Read(event) = &stored.event {
                each(event);
            }
        });
        self.saw = saw;
        let read = read.and_then(|()| {
            // The start of the agent is no event of its session.
            if let Some((run, agent)) = self.briefed.take()
                && let Some(brief) = brief_of(log, run, agent)?
            {
                self.prompts.started_from(&brief);
            }
            Ok(())
        });
        read.map_err(|error| format!("the log does not read: {error}"))
    }
}

/// What is said of a session outside the log at one look.
pub(super) struct Told {
    /// When the look began.
    at: Timestamp,
    /// The word of its harness.
    pub(super) word: Word,
    /// Whether the spool holds a hook of it.
    waits: bool,
}

/// What the log said of a session that was asked for its handoff.
#[derive(Clone)]
struct Hearing {
    listening: Listening,
    looked: Looked,
}

/// Whether a rotation leaves a session that lives and stands so without a next one, until somebody speaks to
/// the agent. Words that came with it are such a word.
fn rests(plan: &Plan, wanted: For, stands: Stands) -> bool {
    plan.end.is_none() && !goes_on(plan, wanted, stands)
}

/// Whether the next session starts at once.
fn goes_on(plan: &Plan, wanted: For, stands: Stands) -> bool {
    starts(wanted, stands) || plan.words.is_some()
}

/// `422 command_refused` with these words.
pub(super) fn refused(message: &str) -> Answer {
    refuses(because(message, None))
}

/// What a command is refused with: these words, and the field of its body that takes the refusal away, where one does.
pub(super) fn because(message: impl Into<String>, parameter: Option<&str>) -> Refusal {
    Refusal {
        message: message.into(),
        parameter: parameter.map(str::to_owned),
    }
}

/// The answer that refuses a command as `refusal` says, `422 command_refused`.
pub(super) fn refuses(refusal: Refusal) -> Answer {
    let Refusal { message, parameter } = refusal;
    let refused = Problem {
        parameter,
        ..Problem::new(ErrorCode::CommandRefused, message)
    };
    problem(&refused, &[])
}

/// Why the sanitizer holds a document back, in words that quote nothing of it.
fn held_back(why: Why) -> &'static str {
    match why {
        Why::Layers => "the document holds more layers of escapes than the sanitizer reads",
        Why::Size => "the document is larger than the sanitizer reads",
        Why::Stays => "a value of the vault stands in the document in a form that cannot be masked",
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What becomes of a wait at one look.
enum Next {
    /// It goes on.
    Waits,
    /// It is over, and these words say why, where there is something to say.
    Over(Option<String>),
}

impl Carrying {
    /// The carrying over what the daemon gives it, with the waits that its folder keeps.
    ///
    /// # Errors
    ///
    /// The error of a folder that does not read.
    pub fn new(given: Given) -> io::Result<Self> {
        Ok(Self {
            waits: Arc::new(Waits::kept_in(given.folder, given.says.as_ref())?),
            sessions: given.sessions,
            lays: given.lays,
            runs: given.runs,
            spooled: given.spooled,
            open: given.open,
            unknown: given.unknown,
            shelf: given.shelf,
            readers: given.readers,
            guards: given.guards,
            log: Mutex::new(given.log),
            gives_back: given.gives_back,
            clock: given.clock,
            entropy: given.entropy,
            says: given.says,
            awake: Arc::default(),
            hearing: Mutex::default(),
            held_back: Mutex::default(),
            untold: Mutex::default(),
        })
    }

    /// What the log says of the session of `plan` now.
    ///
    /// # Errors
    ///
    /// Why the log does not read, in words.
    pub fn looked(&self, plan: &Plan) -> Result<Looked, String> {
        let mut looked = Looked::new(plan.agent);
        looked.on(lock(&self.log).as_ref(), plan.session, &mut |_| {})?;
        Ok(looked)
    }

    /// Whose `session` is: Hive's where the log holds its launch and the daemon holds it now. One that the
    /// person took up again in a terminal after Hive launched it is the person's.
    pub(super) fn launcher(&self, session: SessionId, looked: &Looked) -> Launcher {
        if looked.launched && self.held().contains(&session) {
            Launcher::Hive
        } else {
            Launcher::Person
        }
    }

    /// Why nobody can say that `session` has ended ([`Open`]), by what the person says with `asks`.
    pub(super) fn open(&self, session: SessionId, asks: &Asks) -> Option<Refusal> {
        (self.open)(session, asks)
    }

    /// The sessions that the daemon holds now.
    pub(super) fn held(&self) -> Vec<SessionId> {
        self.sessions.held()
    }

    /// The part that holds the sessions.
    pub(super) fn sessions(&self) -> &dyn Sessions {
        self.sessions.as_ref()
    }

    /// Says `line` in the log of the daemon.
    pub(super) fn say(&self, line: String) {
        (self.says)(line);
    }

    /// Wakes `awake` each time that a session is asked for its handoff.
    pub(super) fn wakes(&self, awake: Sender<()>) {
        *lock(&self.awake) = Some(awake);
    }

    /// Whether no session is waited for.
    pub(super) fn is_quiet(&self) -> bool {
        self.waits.all().is_empty()
    }

    /// Whether a rotation of the person was let go of which they have no item yet, as while steer is off.
    pub(super) fn owes(&self) -> bool {
        !self.waits.over().is_empty()
    }

    /// The clock by which it waits.
    pub(super) fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    /// Whether a rotation of `session` waits for a handoff.
    pub fn waits(&self, session: SessionId) -> bool {
        self.waits.of(session).is_some()
    }

    /// What the harness of the session of `plan` and the spool say of it now. Whoever asks reads the log behind it: what
    /// the session did up to this word is there then, since a hook is answered once the log has it, and one that
    /// reached no daemon leaves the spool after that.
    pub(super) fn told(&self, plan: &Plan) -> Told {
        let at = self.clock.now();
        let busy = self.sessions.busy(plan.session);
        let waits = (self.spooled)(plan);
        Told {
            at,
            word: word(busy, waits),
            waits,
        }
    }

    /// What runs in `session` now, as the run tree and the inbox say it.
    pub(super) fn inside(&self, session: SessionId) -> Option<Inside> {
        (self.runs)(session)
    }

    /// How many events of the log are not known now.
    pub(super) fn unknown(&self) -> Option<NonZeroU32> {
        (self.unknown)()
    }

    /// The job of the rotation `plan`, which goes the way `way`, over what the log said of the session.
    /// `wanted` says what a handoff is for that the agent is asked for.
    ///
    /// # Errors
    ///
    /// The answer to a rotation that cannot be carried out: a transcript that does not read, a vault that
    /// does not say what it guards, or a refusal of the part that holds the sessions.
    pub fn begin(&self, plan: Plan, way: Way, wanted: For, looked: Looked) -> Result<Job, Answer> {
        if !plan.is_of_its_actor(wanted) {
            return Err(refused("Only a person asks for that."));
        }
        if wanted == For::Later && way != Way::Ask {
            return Err(refused(
                "A handoff that is only kept is asked of the agent, and neither ends its session nor starts one.",
            ));
        }
        // No agent is asked for a handoff from which no session could begin.
        if wanted == For::Person
            && let Some(why) = looked.beside(&plan)
        {
            return Err(refused(&why));
        }
        let from = match way {
            Way::Ask => return self.ask(plan, wanted, looked.saw),
            // A session that goes on is carried nowhere: one that lives takes a prompt, and the return to one that
            // ended is a command of its own.
            Way::Resume => return Err(refused("The session goes on as it is.")),
            Way::Latest => {
                // The transcript is read only where it decides something.
                if wanted == For::Policy && plan.end.is_none() && plan.words.is_none() {
                    let stands = self.stands(&plan, &looked).map_err(|why| refused(&why))?;
                    if rests(&plan, wanted, stands) {
                        return self.rest(&plan, looked.saw);
                    }
                }
                let (_, document) = looked.documents.kept();
                let document = document
                    .ok_or_else(|| refused("The session wrote no handoff that is kept."))?;
                StartsFrom {
                    cause: plan.cause,
                    how: document.how,
                    // Its job masks it once more, since the vault may guard more by now than as it was kept.
                    document: Document::Stored(document.body.clone()),
                }
            }
            Way::Pack => {
                let unpacked = |why: String| {
                    refused(&format!(
                        "No pack can be made of the session {}: {why}",
                        plan.session
                    ))
                };
                let gathered = self.gathered(&plan, &looked).map_err(unpacked)?;
                let stands = gathered.stands();
                if rests(&plan, wanted, stands) {
                    return self.rest(&plan, looked.saw);
                }
                let packed = self
                    .pack(&gathered, &looked.prompts)
                    .and_then(|pack| self.document(&plan, CarryHow::Pack, stands, &pack.sections))
                    .map_err(unpacked)?;
                StartsFrom {
                    cause: plan.cause,
                    how: CarryHow::Pack,
                    document: Document::Made(packed.text().to_owned()),
                }
            }
        };
        self.onward(&plan, from, looked.saw)
    }

    /// The job that launches the next session of the agent of `plan`, which starts from `from`. The folder and the
    /// profiles of its launch are read here, on the thread that calls it, and never in the job.
    fn onward(&self, plan: &Plan, from: StartsFrom, saw: Saw) -> Result<Job, Answer> {
        let mut rotating = Rotating {
            before: plan.before(),
            named: plan.harness_id.clone(),
            project: plan.project,
            role: plan.role.clone(),
            ran: plan.ran.clone(),
            tier: plan.asks.tier,
            unknown_events: plan.asks.unknown_events,
            returns: plan.asks.returns,
            from,
            words: plan.words.clone(),
            actor: plan.actor.clone(),
            node: plan.node,
            at: self.clock.now(),
            saw,
            laid: None,
        };
        rotating.laid = (self.lays)(&rotating.launch());
        self.sessions.rotate(rotating)
    }

    /// The job that ends the session of `plan`, whose next one waits for a word.
    fn rest(&self, plan: &Plan, saw: Saw) -> Result<Job, Answer> {
        self.sessions.rest(plan, saw, self.clock.now())
    }

    /// The job that asks the agent for its handoff and keeps the wait for it. It asks nothing of a session
    /// that went on or ended since `saw`, and nothing of one that is being stopped: a question by hand would take that stop
    /// back, as each prompt of the person does.
    fn ask(&self, plan: Plan, wanted: For, saw: Saw) -> Result<Job, Answer> {
        let asked = self.clock.now();
        let (question, asks) = self.sessions.ask(&plan, &prompt(), asked)?;
        let wait = Waiting {
            plan,
            wanted,
            question,
            asked,
        };
        let (waits, awake) = (Arc::clone(&self.waits), Arc::clone(&self.awake));
        let sessions = Arc::clone(&self.sessions);
        Ok(Box::new(move |deciding| {
            let session = wait.plan.session;
            if sessions.busy(session) == Some(Busy::Stopped) {
                return Ok(Decided::Refused(refused(&format!(
                    "The session {session} is being stopped already."
                ))));
            }
            if saw.went_on(session, &*deciding)? {
                return Ok(Decided::Refused(refused(&format!(
                    "The session {session} went on or ended since this was asked for. Ask again."
                ))));
            }
            // It is kept before the question is recorded, so that a daemon that stops in between finds it and
            // forgets it, and one that stops later goes on with it.
            match waits.keep(wait) {
                Ok(true) => {}
                Ok(false) => {
                    return Ok(Decided::Refused(refused(&format!(
                        "The session {session} is writing its handoff already."
                    ))));
                }
                Err(error) => {
                    return Ok(Decided::Refused(refused(&format!(
                        "The rotation is not kept on the disk, so it is not begun: {error}"
                    ))));
                }
            }
            let recorded = asks(deciding);
            if !matches!(recorded, Ok(Decided::Recorded { .. })) {
                waits.forget(session);
            } else if let Some(awake) = lock(&awake).as_ref() {
                let _ = awake.send(());
            }
            recorded
        }))
    }

    /// What the transcript of the session of `plan` gives, of which the log says what was `looked` up, or why it
    /// does not read.
    pub(super) fn hear(&self, plan: &Plan, looked: &Looked) -> Result<Gather, UnreadWhy> {
        let harness = plan.harness.as_str();
        let reads = self.readers.iter().find(|(name, _)| *name == harness);
        let (_, reads) = reads.ok_or(UnreadWhy::NoReader)?;
        let looks = Looks::default();
        let look = self.shelf.open(&plan.transcript(), &looks)?;
        looked.prompts.with(|givers| {
            hear(
                &look,
                &|line| reads(line, Whose::Session),
                tools::of(&plan.harness),
                looked.carried,
                givers,
                &BOUNDS,
            )
        })
    }

    /// The same, with why it does not read in words.
    fn gathered(&self, plan: &Plan, looked: &Looked) -> Result<Gather, String> {
        self.hear(plan, looked)
            .map_err(|why| unread::says(why).says)
    }

    /// How the work of the session of `plan` stands, or why nobody can say.
    fn stands(&self, plan: &Plan, looked: &Looked) -> Result<Stands, String> {
        Ok(self.gathered(plan, looked)?.stands())
    }

    /// The document of `sections`, with each value of the vault masked, or why there is none.
    fn document(
        &self,
        plan: &Plan,
        how: CarryHow,
        stands: Stands,
        sections: &Sections,
    ) -> Result<Carried, String> {
        let finder = (self.guards)()?;
        Carried::of(how, &plan.front(), stands, sections, finder.as_ref())
            .map_err(|held| held_back(held.why()).to_owned())
    }

    /// The pack of what a transcript gave, whose prompts the log knows as `prompts`, or why there is none.
    fn pack(&self, gathered: &Gather, prompts: &Prompts) -> Result<Pack, String> {
        let finder = (self.guards)()?;
        Ok(prompts.with(|givers| gathered.pack(finder.as_ref(), givers)))
    }

    /// Looks at each session that was asked for its handoff, and carries on what can be. It is called on a
    /// thread of the part, and `decides` waits for the writer. `is_known` says whether every event of the log is known.
    /// While one is not, a handoff that policy asked for is kept and the session goes on, since nothing could be
    /// launched after it. Of a rotation of the person that is let go they are told.
    pub fn look(&self, is_known: bool, decides: &Decides<'_>) {
        for mut wait in self.waits.all() {
            let session = wait.plan.session;
            let by_hand = by_hand(&wait);
            if wait.wanted == For::Policy && !is_known {
                wait.wanted = For::Later;
            }
            let next = match self.next(wait, decides) {
                Ok(next) => {
                    lock(&self.held_back).remove(&session);
                    next
                }
                Err(why) => self.again(session, why),
            };
            if let Next::Over(why) = next {
                match by_hand.zip(why.clone()) {
                    Some((by_hand, why)) => {
                        // While the disk does not take it the wait stands, and is looked at again.
                        if (self.waits.lets_go(NotRotated { why, ..by_hand })).is_err() {
                            continue;
                        }
                    }
                    None => self.waits.forget(session),
                }
                lock(&self.held_back).remove(&session);
                lock(&self.hearing).remove(&session);
                if let Some(why) = why {
                    self.say(format!(
                        "hive daemon: the session {session} was asked for its handoff, and the work does not go on from it: {why}"
                    ));
                }
            }
        }
        self.tells();
    }

    /// Tells the person of each rotation of theirs that was let go. One that the inbox does not take stays kept, and is told
    /// at a later look.
    fn tells(&self) {
        let now = self.clock.now();
        let untold = *lock(&self.untold);
        if untold.is_some_and(|untold| !passed(untold, TOLD_AGAIN_MS, now)) {
            return;
        }
        let mut is_taken = true;
        for told in self.waits.over() {
            match (self.gives_back)(told.clone()) {
                Ok(has) => self.waits.is_told(&told, has),
                Err(_) => is_taken = false,
            }
        }
        *lock(&self.untold) = (!is_taken).then_some(now);
    }

    /// Whether what stood in the way of `session` is tried again: for as long as a turn has to write its
    /// words, counted from the first of the looks at which something did.
    fn again(&self, session: SessionId, why: String) -> Next {
        let now = self.clock.now();
        let since = *lock(&self.held_back).entry(session).or_insert(now);
        if passed(since, WRITTEN_WITHIN_MS, now) {
            Next::Over(Some(why))
        } else {
            Next::Waits
        }
    }

    /// What the log says of the session of `wait` until now, or why it does not read. A log that no longer
    /// knows the place of the last look is read from its beginning at the next one.
    fn heard(&self, wait: &Waiting) -> Result<Hearing, String> {
        let session = wait.plan.session;
        let mut all = lock(&self.hearing);
        let hearing = all.entry(session).or_insert_with(|| Hearing {
            listening: Listening::new(wait.plan.agent, wait.question.clone()),
            looked: Looked::new(wait.plan.agent),
        });
        let listening = &mut hearing.listening;
        let read = (hearing.looked).on(lock(&self.log).as_ref(), session, &mut |event| {
            listening.take(event);
        });
        let heard = hearing.clone();
        if read.is_err() {
            all.remove(&session);
        }
        read.map(|()| heard)
    }

    /// Why nothing that the session of `plan` wrote is read yet, or `None` where it may be: the session rests, or it is
    /// gone and the log has all that its hooks told.
    fn moves(&self, plan: &Plan, told: &Told, looked: &Looked) -> Result<Option<Held>, String> {
        if plan.end.is_some() {
            let held = || Held::Said(NOT_TAKEN_IN.to_owned(), Beside::Unknown);
            return Ok(told.waits.then(held));
        }
        let inside = self.inside(plan.session);
        let inside = inside.ok_or("the run tree does not hold the session")?;
        Ok(inside.held(&looked.life, &told.word))
    }

    /// What becomes of `wait` now, or what stands in its way.
    ///
    /// The harness is asked before the log is read, and what runs in the session after that ([`Self::told`]). What the
    /// session does behind the look its job finds ([`Saw::went_on`]).
    fn next(&self, wait: Waiting, decides: &Decides<'_>) -> Result<Next, String> {
        let told = self.told(&wait.plan);
        let Hearing {
            listening,
            mut looked,
        } = self.heard(&wait)?;
        if told.word == Word::Rests {
            looked.saw.rests();
        }
        let end = listening.ended();
        if end == Some(EndCause::Rotated {}) {
            // The rotation was recorded, and the daemon stopped before it forgot the wait.
            return Ok(Next::Over(None));
        }
        let Waiting {
            plan,
            wanted,
            asked,
            ..
        } = wait;
        // A yes of the person to events that are not known is to the number that they were shown. The job asks for the number
        // of then, before the session is ended, and refuses where it is another one.
        let plan = match end {
            Some(end) => plan.ended(end),
            None => plan,
        };
        let (session, lives) = (plan.session, plan.end.is_none());
        let goes_on = end.is_none_or(EndCause::is_loss);
        let now = self.clock.now();
        let is_over = over(asked, now);
        let so_far = listening.so_far();
        let is_read = match so_far {
            SoFar::HandedOff => wanted != For::Later && goes_on,
            SoFar::Answered(_) => wanted == For::Later || goes_on,
            _ => false,
        };
        let held = if is_read {
            self.moves(&plan, &told, &looked)?
        } else {
            None
        };
        // A program that a command left behind is no work of the agent, so what it wrote stands. It ends with the session.
        let left = if is_read && held.is_none() && lives && wanted == For::Policy {
            self.left_behind(session)
        } else {
            None
        };
        // The word that the agent took the question up comes to the daemon that gave it alone. Where the log has it all the
        // same, a turn that has no end there holds the session.
        let is_unheard = so_far == SoFar::Waits
            && self.waits.is_of_before(session)
            && self.moves(&plan, &told, &looked)?.is_none();
        // The transcript is read once, and only where something is made of it.
        let mut gathered = None;
        let heard = match so_far {
            SoFar::NotAsked if is_over => {
                let why = "the daemon ended before the agent was asked for its handoff";
                return Ok(Next::Over((wanted == For::Person).then(|| why.to_owned())));
            }
            SoFar::Waits if is_unheard => Heard::Unheard,
            SoFar::Waits if is_over => Heard::Runs,
            SoFar::NotAsked | SoFar::Waits => return Ok(Next::Waits),
            SoFar::HandedOff if wanted == For::Later => return Ok(Next::Over(None)),
            SoFar::Prompted => Heard::Prompted,
            _ if wanted != For::Later && !goes_on => end.map_or(Heard::Failed, Heard::Ended),
            SoFar::HandedOff | SoFar::Answered(_) if held.is_some() => match held {
                _ if !is_over => return Ok(Next::Waits),
                Some(held) if lives && wanted != For::Person => {
                    return Ok(goes_on_since(&Stays::Held(held)));
                }
                _ => end.map_or(Heard::Runs, Heard::Ended),
            },
            SoFar::HandedOff => {
                if let Some(left) = &left {
                    return Ok(goes_on_since(left));
                }
                if !lives && !self::goes_on(&plan, wanted, self.stands(&plan, &looked)?) {
                    // It ended by itself, and its next one waits for a word as well.
                    return Ok(Next::Over(None));
                }
                let job = self
                    .begin(plan, Way::Latest, wanted, looked)
                    .map_err(said)?;
                return decided(decides(job));
            }
            SoFar::Ended => end.map_or(Heard::Failed, Heard::Ended),
            SoFar::CutOff => Heard::Interrupted,
            SoFar::Failed => Heard::Failed,
            SoFar::Answered(answer) => {
                let read = self.gathered(&plan, &looked)?;
                let still = if lives {
                    Still::Rests(told.at)
                } else {
                    Still::Gone
                };
                let words = answer.words(still, || read.answer().map(str::to_owned));
                gathered = Some(read);
                match words {
                    Some(words) => Heard::Words(words),
                    // The harness says in its own words that a turn failed, and the agent says nothing.
                    None if passed(answer.at(), WRITTEN_WITHIN_MS, now) || is_over => Heard::Failed,
                    None => return Ok(Next::Waits),
                }
            }
        };
        // Policy ends nothing that runs. What the agent wrote is kept all the same.
        let kept_alone = left.filter(|_| matches!(heard, Heard::Words(_)));
        let wanted = if kept_alone.is_some() {
            For::Later
        } else {
            wanted
        };

        // The pack is built only where a section is missing, and what stands in its way is said.
        let mut unpacked = None;
        let settled = settle(wanted, &heard, || {
            self.sections(&plan, &looked, &mut gathered)
                .unwrap_or_else(|why| {
                    unpacked = Some(why);
                    Sections::default()
                })
        });
        let settled = match settled {
            Ok(settled) => settled,
            Err(why) => {
                return Ok(match &kept_alone {
                    Some(held) => goes_on_since(held),
                    // The log tells a session that was taken up in a terminal as one that was prompted. The person is told
                    // what it was, since the terminal is what they have to close.
                    None => {
                        let why = looked.beside(&plan).unwrap_or_else(|| why.to_string());
                        Next::Over(Some(why))
                    }
                });
            }
        };
        if settled.how == CarryHow::Pack
            && let Some(why) = unpacked
        {
            return Err(why);
        }
        // What the agent wrote or a pack holds was read from the transcript, which says this as well.
        let stands = match &gathered {
            Some(gathered) => gathered.stands(),
            None => self.stands(&plan, &looked)?,
        };
        let document = self.document(&plan, settled.how, stands, &settled.sections)?;
        let saw = looked.saw.clone();
        let text = document.text().to_owned();
        let handed_off = (settled.how == CarryHow::Handoff)
            .then(|| self.handed_off(&plan, settled.complete))
            .transpose()?;
        // The person ends a turn that is still running once its time is up.
        if matches!(heard, Heard::Runs) {
            looked.saw.cuts();
        }
        let onward = if wanted == For::Later {
            None
        } else if rests(&plan, wanted, stands) {
            Some(self.rest(&plan, looked.saw).map_err(said)?)
        } else if !self::goes_on(&plan, wanted, stands) {
            None
        } else {
            let from = StartsFrom {
                cause: plan.cause,
                how: settled.how,
                document: Document::Made(text.clone()),
            };
            Some(match self.onward(&plan, from, looked.saw) {
                Ok(job) => job,
                // What the agent wrote is kept all the same, and the next look starts from that.
                Err(answer) => Box::new(move |_: &mut dyn Deciding| Ok(Decided::Refused(answer))),
            })
        };
        if handed_off.is_none() && onward.is_none() {
            // The session ended by itself while it rested, and gave nothing to keep.
            return Ok(Next::Over(None));
        }
        let words = match heard {
            Heard::Words(words) => Some(words),
            _ => None,
        };
        let sessions = Arc::clone(&self.sessions);
        let next = decided(decides(Box::new(move |deciding| {
            // The agent can have gone on while the transcript was read and the document made.
            if let Some(words) = &words
                && !(still_stand(words, session, listening, saw, &*deciding)?)
            {
                return Ok(Decided::Refused(refused(&format!(
                    "The session {session} went on or ended since its handoff was read."
                ))));
            }
            let mut kept = None;
            if let Some(fields) = handed_off {
                match keep(sessions.as_ref(), deciding, &text, fields)? {
                    Ok(decided) => kept = Some(decided),
                    Err(refusal) => return Ok(Decided::Refused(refusal)),
                }
            }
            match (onward, kept) {
                (Some(onward), _) => onward(deciding),
                (None, Some(kept)) => Ok(kept),
                (None, None) => Err(StoreError::new("a wait gives no document")),
            }
        })))?;
        Ok(match next {
            Next::Over(None) => kept_alone.map_or(Next::Over(None), |held| goes_on_since(&held)),
            next => next,
        })
    }

    /// What was `gathered` of the transcript of the session of `plan`, which is read now where it was not yet.
    fn read_once<'a>(
        &self,
        plan: &Plan,
        looked: &Looked,
        gathered: &'a mut Option<Gather>,
    ) -> Result<&'a Gather, String> {
        Ok(match gathered {
            Some(gathered) => gathered,
            None => gathered.insert(self.gathered(plan, looked)?),
        })
    }

    /// The sections of a pack of the session of `plan`, or why there are none.
    fn sections(
        &self,
        plan: &Plan,
        looked: &Looked,
        gathered: &mut Option<Gather>,
    ) -> Result<Sections, String> {
        let gathered = self.read_once(plan, looked, gathered)?;
        Ok(self.pack(gathered, &looked.prompts)?.sections)
    }

    /// The record of a handoff of the session of `plan`, whose document the job adds.
    fn handed_off(&self, plan: &Plan, complete: bool) -> Result<HandingOff, String> {
        let at = self.clock.now();
        let random = self.entropy.draw().map_err(|error| error.to_string())?;
        Ok(HandingOff {
            id: EventId::new(at, random),
            at,
            plan: plan.clone(),
            complete,
        })
    }
}

/// The body of the prompt `text` that asks an agent for its handoff. That the session is open elsewhere as well is the word
/// of a person for a prompt of their own, and no rotation says it: where a terminal is open in the session the question may
/// be refused for it, and the rotation does not go on.
fn asks_for(text: &str) -> PromptBody {
    PromptBody::new(text.to_owned())
}

/// The rotation of `wait` as the person is told of it where it is let go, or `None` of one that no person asked for.
fn by_hand(wait: &Waiting) -> Option<NotRotated> {
    (wait.wanted == For::Person).then(|| NotRotated {
        session: wait.plan.session,
        run: wait.plan.run,
        agent: wait.plan.agent,
        question: wait.question.clone(),
        words: wait.plan.words.clone(),
        why: String::new(),
        kept: kept_of(wait.plan.session, &wait.question),
    })
}

/// The record of a handoff that is about to be kept.
struct HandingOff {
    id: EventId,
    at: Timestamp,
    plan: Plan,
    complete: bool,
}

/// Keeps the handoff `text` as a body and writes its record.
fn keep(
    sessions: &dyn Sessions,
    deciding: &mut dyn Deciding,
    text: &str,
    handing: HandingOff,
) -> Result<Result<Decided, Answer>, StoreError> {
    let body = match sessions.keep(deciding, text)? {
        Ok(body) => body,
        Err(refusal) => return Ok(Err(refusal)),
    };
    let HandingOff {
        id,
        at,
        plan,
        complete,
    } = handing;
    let event = Event::new(EventFields {
        id,
        at,
        node: plan.node,
        source: Source::Hive,
        run: Some(plan.run),
        agent: Some(plan.agent),
        session: Some(plan.session),
        turn: None,
        actor: Some(plan.actor),
        data: HandedOff { body, complete }.into(),
    })
    .map_err(|error| StoreError::new(format!("the record of a handoff does not make: {error}")))?;
    let text = serde_json::to_string(&event).map_err(|error| {
        StoreError::new(format!("the record of a handoff does not write: {error}"))
    })?;
    let appended = deciding.writer().append(vec![text])?;
    match appended.first() {
        Some(Appended::New(at) | Appended::Replaced { position: at, .. }) => {
            Ok(Ok(Decided::Recorded { event: id, at: *at }))
        }
        _ => Err(StoreError::new(
            "the store kept the record of a handoff out",
        )),
    }
}

/// Whether `words` of `session` are still its handoff in the log that a job of the writer sees, where `listening` and
/// `saw` are what was heard of it as they were read.
fn still_stand(
    words: &Words,
    session: SessionId,
    mut listening: Listening,
    mut saw: Saw,
    writing: &dyn Writing,
) -> Result<bool, StoreError> {
    if saw.went_on(session, writing)? {
        return Ok(false);
    }
    let mut read = Ok(());
    writing.view(&mut |reader| {
        read = saw.on(reader, session, &mut |stored| {
            if let ReadEvent::Read(event) = &stored.event {
                listening.take(event);
            }
        });
    });
    read.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
    Ok(words.stand(listening.so_far()))
}

/// What the writer made of the end of a wait.
fn decided(decided: Result<Decided, NotWritten>) -> Result<Next, String> {
    match decided {
        Ok(Decided::Recorded { .. }) => Ok(Next::Over(None)),
        Ok(Decided::Refused(answer)) => Err(said(answer)),
        Err(not) => Err(not.to_string()),
    }
}

/// The words of a refusal.
pub(super) fn said(answer: Answer) -> String {
    serde_json::from_slice::<Problem>(&answer.body).map_or_else(
        |_| format!("it is refused with {}", answer.status),
        |problem| problem.message,
    )
}

/// Whether `millis` passed from `since` to `now`. A clock set back starts nothing again.
pub(super) fn passed(since: Timestamp, millis: u64, now: Timestamp) -> bool {
    Duration::from_millis(millis)
        .ok()
        .and_then(|most| since.checked_add(most))
        .is_none_or(|until| now >= until)
}

#[cfg(test)]
pub(super) mod tests;
