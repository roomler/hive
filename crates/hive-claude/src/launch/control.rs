//! The control of Claude Code: launch, steer, carry over, stop and take up again, as the contract
//! of the adapter has them (`hive_adapter::Control`).
//!
//! Every call that changes a session checks, in this order, before it sends anything: the token is
//! one that the declaration gives, the session's version is the token's (a steer and a stop), and
//! the declaration names the capability that the call needs.
//!
//! A launch and a carry-over then go in this order, and the first step that fails ends the call
//! with nothing of the session started:
//!
//! 1. the person's definition of the launch and how its account signs in, from their seams;
//! 2. the settings files that the session would read, the profile's and the workspace's two, read
//!    as bytes, a file that is not there as none, one that does not read as [`Refused::Unread`], and
//!    one of the workspace that leads to another machine as [`Refused::Away`]; with them the managed
//!    settings that a launch can see, the policy in the registry of the user among them, which is
//!    refused as [`Refused::PolicyUnread`] where nobody can say whether there is one;
//! 3. the plan ([`super::plan`]), which refuses what breaks a rule of a launch;
//! 4. the folder of Anthropic profiles of the session, made for its user alone and holding no
//!    profile ([`make_anthropic_folder`]), so that no profile of the machine ranks above the login
//!    of the placement, and the file of the connectors where the definition gives any, in a folder
//!    of the session's for its user alone ([`render::write_connectors`]);
//! 5. the version of the program, asked with the environment of the plan, which must be the
//!    token's: another is refused with [`ControlError::Untested`] before any process of the session
//!    starts;
//! 6. the key, where the account pays by one ([`Logins::key`]): nothing is left then that could refuse the
//!    launch, so no key is handed for one that does not start;
//! 7. the process, and the brief as its first prompt under the id that Hive gave it
//!    ([`render::first_prompt`]). A brief that does not reach the process ends the process.
//!
//! A carry-over is a launch with another start ([`crate::carry`]).
//!
//! The lines that the session writes go to the stream of the launch ([`super::stream`]), which
//! turns each into what the sink takes, in the context that the seam [`Observing`] gives. Beside
//! each line it states the version of the program that the launch read, until the session's own
//! `init` names one, and from then on the one that the `init` names. So a session that runs
//! another version than the launch read gives no token of the version read: an untested one is
//! observed with a warning on every line, and the token of another tested one is refused by every
//! steer and stop, whose reach holds the version read. A session taken up again
//! ([`Control::reattach`]) is read the same way, from the first line of its stream, with the
//! version that its reach holds until its `init`. A reattach is `Gone` only where the spawn says
//! that the session's process no longer runs (`NotConnected`, [`attached`]); a process that runs
//! and did not answer is `Harness`, so that the daemon keeps the session and asks again.
//!
//! Where the account pays by a key, the `init` has to say that the session has its key from the variable
//! that the launch set ([`super::env::API_KEY`]). The vendor's reference of the stream names the words
//! (`ApiKeySource`, <https://code.claude.com/docs/en/agent-sdk/typescript>). One that names another source, or none,
//! would pay by another login than that of the placement. So the control ends its process, and its context says so
//! ([`Observing::another_login`]). The first request may be out by then, since the `init` follows the first
//! prompt. An end that fails is tried again with each line that the session writes. A session taken up again is not
//! asked, since its reach does not say by what it pays.
//!
//! A race is left. The version is read with `--version` before the process starts, and the brief
//! is sent as soon as it started, before the session's `init` says which version runs. A program
//! that changes between the two is handed the brief, and a steer that comes before the `init` is
//! checked against the version read. What it then runs is known from its `init` on, as above.
//! Ending the process where the two differ would close the race, and is not done here.
//!
//! A steer writes one line on the session's standard input ([`crate::steer`]): a follow-up as a
//! prompt, a prompt under its id as a prompt with that id, an interrupt as a control request, and
//! an answer as the `control_response` to the request that it answers. The control keeps the id of each
//! prompt that it gives a session until the harness says that it takes that prompt up ([`stream::begun`]),
//! which the sink then hears. A control made again after a restart knows none of the ids from before it, so
//! nobody hears of a prompt that waited in the harness over the restart.
//!
//! An answer names the request by the harness's id of the call that waits, the `tool_use_id`. The
//! control keeps, for each session, the requests that wait for Hive's answer, which the reader of
//! its stream opens and closes ([`stream::waits`]): a launch and a carry-over start the session's
//! with none, a stop drops them, and a reattach starts it with none and reads the stream again from
//! its start, which opens again what still waits. The reader opens a request before the events of
//! its line are taken, so that no answer to the request that the stream writes can come before the
//! control holds it (T130). An answer to a permission answers any request that waits, a yes
//! with the input of the call as the session asked for it; an answer to a question answers only a
//! request of the tool of questions ([`steer::QUESTION_TOOL`]). A yes to the permission of that tool
//! would let the question go on with no answer, so it sends nothing and is refused as
//! [`AsksAQuestion`], and the request waits on. Either closes the request it sent. A yes of the
//! person names the input that they were shown, and goes only to a call that waits with that very
//! input ([`ClaudeControl::answer_permission`]): the words that they read can be those of another
//! call, since a hook tells of the calls as well. So do the words with which they answer a question.
//!
//! A request can be read before Hive holds its call open, since the hook that tells of the call takes
//! another way and may wait in the spool. Nobody is told of the request then, so the control keeps its
//! line for as long as the request waits, says so to its context ([`Observing::unheard`]), and gives
//! the sink what the line says once a later look finds the call ([`ClaudeControl::look_again`]). Where
//! the call never comes, as where its hook failed, the request is raised without it, in the turn of
//! the session that its context names ([`ClaudeControl::raise`]). So is one whose line does not read
//! whole, though it waits for an answer.
//!
//! A session taken up again gives its stream from the start, with the requests of calls that ended long
//! ago. The control takes the end of the stream as it stands then ([`super::spawn::Spawn::written`]), once,
//! so that a stream that grows meanwhile does not put it off, and holds back each request that it reads
//! before that end. Each leaves the control with the line that closed it, and nobody is asked of it. Those
//! that still wait at that end are told there, as those that come after it are told as they come. Of a session
//! that is gone none is told ([`super::spawn::Lines::over`]).
//!
//! An answer to no request that waits, one already answered, one that the session closed, or one
//! of another session, sends nothing and is refused with [`ControlError::Gone`]: what it answers
//! is no longer reached. Where the line of an answer does not reach the session, the request waits
//! again, so that the person can answer it again, unless the session closed it meanwhile. A line
//! that broke off on its way is an error of the harness and never `Gone`, since the session may have
//! it. The end of the main thread's turn closes what that thread asked. The request of a worker stays
//! open, since a worker in the background outlives that turn, and Claude Code 2.1.354 takes a yes to it then:
//! until its call or the worker ends, the harness takes the request back, or the session did
//! an interrupt ([`super::stream`] says which line closes what, and what names a worker). An answer to one that
//! the harness closed and that no line told of is sent, and counts as given: the harness drops it, and
//! nothing runs by it.

use std::collections::hash_map::RandomState;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::BuildHasher;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use hive_adapter::{
    Capability, CarryOver, Control, ControlError, Cx, Declaration, HarnessVersion, Input, Launch,
    Launched, Observed, Reach, Sink, Skipped, Steer, Tested, Untested,
};
use hive_core::account::LimitWindow;
use hive_core::clock::Clock;
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::{Data, Event, Source};
use hive_core::id::{AgentId, ExternalId, SessionId, TurnId};
use hive_core::name::RoleName;
use hive_core::placement::{AccountRef, Placement, PlacementFields};
use hive_core::time::Timestamp;

use super::args::Definition;
use super::env::{API_KEY, KeyValue, Login, anthropic_folder, is_default, make_anthropic_folder};
use super::profile::{LOCAL, PROJECT, SERVED, SETTINGS, Settings, Where};
use super::rest::{Busy, Rest};
use super::root::{NoRoot, repository_root, settings_file};
use super::rules::{self, Hook};
use super::spawn::{Held, Lines, Spawn};
use super::stream::Masked;
use super::stream::{Task, Waiting, Waits, Worker, limits};
use super::{Refused, Start, native, plan, stream};
use crate::carry::{Carried, carried};
use crate::{render, steer};

/// The logins of the placements' accounts: the vault's seam.
pub trait Logins: Send + Sync {
    /// How a session placed on this account signs in: by the person's own login of the profile, or
    /// by the key of an API account. It reads no key.
    fn login(&self, account: Option<&AccountRef>) -> io::Result<Login>;

    /// The key of the account of `launch`, for this launch alone. It is asked where its login is
    /// [`Login::Key`], right before the process starts, and whoever gives it records that first. An error says
    /// why there is none, and never a part of it. Here none is given.
    fn key(&self, launch: &Launch) -> io::Result<KeyValue> {
        let _ = launch;
        Err(io::Error::other(
            "nobody gives this launch the key of its account",
        ))
    }

    /// Whether a session on this account could be given its login, asked before its launch is recorded: with
    /// none before it is placed, and with the account of its placement after. An error says why not. It
    /// reads nothing and waits for nothing, and here it is asked of none.
    fn stands(&self, account: Option<&AccountRef>) -> io::Result<()> {
        let _ = account;
        Ok(())
    }
}

/// The person's definitions that a launch follows: the registry's seam.
pub trait Definitions: Send + Sync {
    /// The definition of this launch: its role, rendered, and what the person's definitions ask
    /// the session to do more.
    fn definition(&self, launch: &Launch) -> io::Result<Definition>;

    /// Whether a launch in the role `role` has a definition, asked before it is recorded. An error says why
    /// not. It waits for nothing, and here it is asked of none.
    fn stands(&self, role: Option<&RoleName>) -> io::Result<()> {
        let _ = role;
        Ok(())
    }
}

/// The context in which the stream of a launched session is observed: the daemon's node, clock and
/// source of randomness, what it knows of its sessions, and the person of the home.
pub trait Observing: Send + Sync {
    /// Runs `observe` with the context as it stands now.
    fn with(&self, observe: &mut dyn FnMut(&Cx<'_>));

    /// What `observe` says of `line`, one line of a stream as it came, in the context as it stands now, or
    /// `None` where nobody observes any more. `observe` reads the bytes that it is given, and may be asked
    /// more than once. A context with a log that holds no secret gives it the line without them, and here it
    /// is given the line as it came. The control takes the words of a request from the line as it came, which
    /// that log does not hold. The sink takes what the line says next, on the same thread.
    fn read(
        &self,
        line: &[u8],
        observe: &mut dyn FnMut(&Cx<'_>, &[u8]) -> Observed,
    ) -> Option<Observed> {
        let mut observed = None;
        self.with(&mut |cx| observed = Some(observe(cx, line)));
        observed
    }

    /// The text `text` of a line as the log names it: here as it came.
    fn masked(&self, text: &str) -> String {
        text.to_owned()
    }

    /// What is known of the line of the session `session` that begins at byte `at` of its stream
    /// and tells a limit of the account, read at `now`. A session taken up again is read from the
    /// first byte of its stream, and a limit has no id by which the store would know it again, so a
    /// context that reads a stream again says which of its lines it gave. The sink takes what the
    /// line says next, on the same thread. A context that reads each stream once, as its lines
    /// come, gives every one the time `now`.
    fn came(&self, session: &ExternalId, at: u64, now: Timestamp) -> Came {
        let _ = (session, at);
        Came::At(now)
    }

    /// The stream asked for the permission of a call and nobody is told of the request, as where Hive
    /// does not hold the call open yet. True where this context has it looked at again
    /// ([`ClaudeControl::look_again`]), for which the control keeps its line. False, as here, where it
    /// is left at that, which [`Observing::unasked`] says then. It is called on the thread that reads the stream.
    fn unheard(&self) -> bool {
        false
    }

    /// The request `request` waits no longer, or is looked at no more, and the control told nobody of it. `names` says whether it named its call and its tool. A stream that is read
    /// again from its start says so of each request that was closed before, of which the log tells whether
    /// anybody was asked. It is called on the thread that found it so, which holds no lock of the control.
    fn unasked(&self, request: &Unheard, names: bool) {
        let _ = (request, names);
    }

    /// The session `session` was launched on an account that pays by a key, and its harness says that it has its key
    /// from `source`, or from nowhere. Its process is ended. It is called on the thread that reads the stream.
    fn another_login(&self, session: &ExternalId, source: Option<&str>) {
        let _ = (session, source);
    }

    /// Whoever gives the stream gave up before the reading came to where the stream stood when the session
    /// was taken up, so whether `request` still waits is not known, and nobody was told of it. It is called on
    /// the thread that gave the stream.
    fn left(&self, request: &Unheard) {
        let _ = request;
    }
}

/// What a request that was raised without its call says ([`ClaudeControl::raise`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Raised {
    /// The call that waits, which an answer reaches.
    Named,
    /// Only that the session waits, and for what words: its call or its tool does not read, so no answer
    /// reaches it from Hive.
    Unread,
}

/// A request for a permission that waits in a session and of which nobody is told, as where Hive does
/// not hold its call open ([`ClaudeControl::look_again`]).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Unheard {
    /// The harness's id of the session.
    pub session: ExternalId,
    /// The harness's id of the call.
    pub call: String,
}

/// When the line of a stream that tells a limit of the account came ([`Observing::came`]). It can be
/// long before the line is read, and of two readings of one window the later one counts: an old
/// share with the time of now would take the place of a newer one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Came {
    /// At this time.
    At(Timestamp),
    /// At a time that nobody kept.
    Unknown,
    /// In a reading before this one, which gave it: it is given no second time.
    Given,
}

/// What the control of Claude Code is built from: its seams, each of which the daemon gives and a
/// test gives one of its own.
pub struct Seams {
    /// Starts the processes of sessions and reaches them.
    pub spawn: Arc<dyn Spawn>,
    /// The logins of the placements' accounts.
    pub logins: Arc<dyn Logins>,
    /// The person's definitions that a launch follows.
    pub definitions: Arc<dyn Definitions>,
    /// The harness's program, by an absolute path.
    pub program: PathBuf,
    /// The folder of the launched sessions' own folders, under the home of the daemon.
    pub sessions: PathBuf,
    /// What the hooks of a launched session run: Hive's program and the home of the daemon.
    pub hook: Hook,
    /// Where the harness reads the settings that the administrator of the machine manages, whether
    /// the files are there or not.
    pub managed: Vec<PathBuf>,
    /// The context in which the streams of the sessions are observed.
    pub observing: Arc<dyn Observing>,
}

/// The requests that wait for Hive's answer, by the harness's id of the session as its reach holds
/// it, then by the `tool_use_id` of the call that waits.
type Open = Arc<Mutex<BTreeMap<String, BTreeMap<String, Asked>>>>;

/// The ids of the prompts that the control gave a session and that the harness has not taken up yet, by the
/// harness's id of the session as its reach holds it.
type Prompts = Arc<Mutex<BTreeMap<String, BTreeSet<ExternalId>>>>;

/// What the stream of each session that the control reads said of its rest, by the harness's id of the session as
/// its reach holds it.
type Streams = Arc<Mutex<BTreeMap<String, Arc<Mutex<Stream>>>>>;

/// What one stream said so far.
#[derive(Default)]
struct Stream {
    rest: Rest,
    /// The version that the last line of it was read with.
    version: Option<HarnessVersion>,
    /// Whether the reading has not come yet to the end that the stream had as the session was taken up.
    behind: bool,
    /// The clock of the control ([`ClaudeControl::with_clock`]).
    clock: Option<Arc<dyn Clock>>,
}

impl Stream {
    /// Takes the next line, read with the harness at `version`.
    fn take(&mut self, line: &[u8], version: Option<&HarnessVersion>) {
        let clock = self.clock.as_deref();
        self.rest.take(line, || Some(clock?.now()));
        self.version = version.cloned();
    }

    /// Why nobody can say now that the session rests.
    fn busy(&mut self) -> Option<Busy> {
        if self.behind {
            return Some(Busy::Behind);
        }
        let now = self.clock.as_deref().map(Clock::now);
        self.rest.busy(self.version.as_ref(), now)
    }
}

/// A request that waits.
struct Asked {
    waiting: Waiting,
    /// Whether an answer to it is on its way now: no other is sent meanwhile.
    answering: bool,
    /// The line that asked, where nobody was told of the request when it was read.
    early: Option<Arc<Early>>,
    /// Whether the reading of the stream has not come yet to the end that it had as the session was taken
    /// up, so that a later line may close the request.
    held_back: bool,
    /// The worker that made the call as Hive holds it, with its session ([`stream::made_by_worker`]).
    made_by: MadeBy,
}

/// What the lines of a stream said of the workers of its session that did not end.
#[derive(Default)]
struct Workers {
    /// Their calls that did not end, by the ids of those, each with its worker.
    calls: BTreeMap<String, Worker>,
    /// The run that each of them is in, by its id.
    runs: BTreeMap<String, String>,
}

impl Workers {
    /// Adds to the worker that the request of the call `call` names what the line of that call says of it.
    fn name(&self, call: &str, worker: &mut Option<Worker>) {
        if let Some(caller) = self.calls.get(call) {
            let worker = worker.get_or_insert_default();
            worker.id = worker.id.take().or_else(|| caller.id.clone());
            worker.started_by.clone_from(&caller.started_by);
        }
    }

    /// Whether the end of `worker` in the run `run` counts, and forgets the worker then. The line of an
    /// earlier run can come after the worker was taken up again.
    fn ends(&mut self, worker: &Worker, run: Option<&String>) -> bool {
        if let Some(id) = &worker.id {
            let last = self.runs.get(id);
            if last.zip(run).is_some_and(|(last, run)| last != run) {
                return false;
            }
            self.runs.remove(id);
        }
        self.calls.retain(|_, caller| !caller.is(worker));
        true
    }
}

impl Asked {
    /// Whether a worker of the session asked, and not its main thread.
    fn is_of_a_worker(&self) -> bool {
        self.waiting.worker.is_some() || self.made_by.is_some()
    }

    /// Whether `worker` asked: by the hook of the call where that named the worker, and else by the stream.
    fn is_of(&self, worker: &Worker) -> bool {
        let id = worker.id.as_deref();
        let id = id.and_then(|id| ExternalId::from_reported(id).ok());
        match self.made_by.zip(id) {
            Some(((session, agent), id)) => agent == AgentId::worker(session, &id),
            None => (self.waiting.worker.as_ref()).is_some_and(|asks| asks.is(worker)),
        }
    }

    /// Tells the context that the request, of the call `call`, waits no longer, where nobody was told of it.
    fn gone(&self, call: &str) {
        if let Some(early) = &self.early {
            early.unasked(call, &self.waiting);
        }
    }
}

/// A line that asked for the permission of a call and of which nobody was told, as where Hive did not hold
/// the call open: the hook that tells of the call can reach Hive after the line, as where it waited in
/// the spool.
struct Early {
    declaration: Declaration,
    session: ExternalId,
    /// The version stated beside the line.
    stated: Option<HarnessVersion>,
    observing: Arc<dyn Observing>,
    sink: Arc<dyn Sink>,
    line: Vec<u8>,
    /// Whether the request is whole ([`Waiting::whole`]).
    whole: bool,
}

/// Whether what a line said holds the request of a permission.
fn requests(observed: &Observed) -> bool {
    observed
        .events
        .iter()
        .any(|event| matches!(event.data, Data::PermissionRequested(_)))
}

impl Early {
    /// The request without its call, in the turn `turn`, and whether it names its call, also as the log
    /// holds it.
    fn unheld(&self, waiting: &Waiting, turn: TurnId) -> Option<(Observed, bool)> {
        let mut names = true;
        // The line of the call may name the worker where that of the request does not.
        let worker = waiting.worker.as_ref().map(|worker| Worker {
            id: (worker.id.as_deref()).map(|id| self.observing.masked(id)),
            started_by: None,
        });
        let mut observed = self.observing.read(&self.line, &mut |cx, line| {
            let (call, mut waiting) = match stream::waits(line) {
                Some(Waits::Asked(call, waiting)) => (call, waiting),
                // What is left of the line asks nothing: only that the session waits is told.
                _ => (String::new(), waiting.unnamed()),
            };
            waiting.worker.clone_from(&worker);
            let (observed, named) = stream::observe_unheld(
                &self.declaration,
                Input::new(&Source::LaunchStream, line).with_stated(self.stated.as_ref()),
                &self.session,
                (&call, &waiting),
                turn,
                cx,
            );
            names &= named;
            observed
        })?;
        as_asked(&mut observed, waiting);
        Some((observed, names))
    }

    /// Tells the context that the request `waiting` of the call `call` waits no longer and nobody was told.
    fn unasked(&self, call: &str, waiting: &Waiting) {
        self.observing
            .unasked(&self.unheard(call), waiting.names(call));
    }

    /// What names the request of the call `call`.
    fn unheard(&self, call: &str) -> Unheard {
        Unheard {
            session: self.session.clone(),
            call: call.to_owned(),
        }
    }

    /// What the line says now, or `None` where it still tells no request, as where Hive does not hold its
    /// call open, or where the request is not whole: told under its call, it would seem to take an answer.
    fn look(&self) -> Option<(Observed, MadeBy)> {
        if !self.whole {
            return None;
        }
        observed(
            &self.declaration,
            &self.session,
            &*self.observing,
            (&self.line, self.stated.as_ref()),
        )
        .filter(|(observed, _)| requests(observed))
    }
}

/// The worker that made the call of a request as Hive holds it ([`Asked::made_by`]).
type MadeBy = Option<(SessionId, AgentId)>;

/// What a line of the session `session`, beside which the version `stated` is stated, says in the context as
/// it stands now, and the worker that asks in it, where Hive holds its call as that of one.
fn observed(
    declaration: &Declaration,
    session: &ExternalId,
    observing: &dyn Observing,
    (line, stated): (&[u8], Option<&HarnessVersion>),
) -> Option<(Observed, MadeBy)> {
    let mut made_by = None;
    let mut observed = observing.read(line, &mut |cx, line| {
        let input = Input::new(&Source::LaunchStream, line).with_stated(stated);
        let observed = stream::observe(declaration, input, session, cx);
        made_by = stream::made_by_worker(declaration, &observed, session, cx);
        observed
    })?;
    if !observed.asked.is_empty()
        && let Some(Waits::Asked(_, waiting)) = stream::waits(line)
    {
        as_asked(&mut observed, &waiting);
    }
    Some((observed, made_by))
}

/// Gives the request in `observed` the words of `waiting`, which is read from its line as it came: the
/// person is shown the call that a yes grants, past the door through which the words go to them.
fn as_asked(observed: &mut Observed, waiting: &Waiting) {
    for asked in &mut observed.asked {
        waiting.input.get().clone_into(&mut asked.words);
    }
}

/// Takes the line `early` from the request of `call` in `session`, whose call `made_by` made. False where
/// it waits no longer, or where the call was asked for again.
fn told(open: &Open, session: &str, call: &str, early: &Arc<Early>, made_by: MadeBy) -> bool {
    let mut open = open.lock().unwrap_or_else(PoisonError::into_inner);
    let asked = open.get_mut(session).and_then(|calls| calls.get_mut(call));
    asked.is_some_and(|asked| {
        asked.made_by = asked.made_by.or(made_by);
        let told = asked.early.take_if(|kept| Arc::ptr_eq(kept, early));
        told.is_some()
    })
}

/// The control of Claude Code.
pub struct ClaudeControl {
    declaration: Declaration,
    seams: Seams,
    /// The count of the requests that the control sent, which names the next one.
    requests: AtomicU64,
    /// A part of the id of each request that differs from control to control, so that a control
    /// made again after a restart, which counts its requests from 1 again, gives a session that
    /// it takes up no id that an earlier control gave it.
    run: u64,
    /// The requests of the sessions that wait for Hive's answer.
    open: Open,
    /// The prompts of the sessions that the harness has not taken up yet.
    prompts: Prompts,
    /// What the streams of the sessions said of their rest.
    streams: Streams,
    clock: Option<Arc<dyn Clock>>,
}

impl ClaudeControl {
    /// The control of an adapter with this declaration, over these seams.
    pub fn new(declaration: Declaration, seams: Seams) -> Self {
        Self {
            declaration,
            seams,
            requests: AtomicU64::new(0),
            run: RandomState::new().hash_one(0_u8),
            open: Open::default(),
            prompts: Prompts::default(),
            streams: Streams::default(),
            clock: None,
        }
    }

    /// The same with the clock by which it counts how long ago something ended that may wake an agent
    /// ([`super::rest`]). Without one such a session never counts as one that rests.
    #[must_use]
    pub fn with_clock(self, clock: Arc<dyn Clock>) -> Self {
        Self {
            clock: Some(clock),
            ..self
        }
    }

    /// Why nobody can say that the session of `reach` rests, or `None` where the harness says that it does: no turn
    /// of it runs, no hook, and nothing in its background ([`super::rest`]). It is the word of the lines that were
    /// read: who asks holds as well that the stream was read to its end.
    pub fn busy(&self, reach: &Reach) -> Option<Busy> {
        let Ok(held) = held(reach) else {
            return Some(Busy::Unheld);
        };
        self.in_stream(&held.session, Stream::busy)
            .unwrap_or(Some(Busy::Unheld))
    }

    /// Notes that Hive gives the prompt `prompt` to the session of `reach` no more, after tries of which nobody knows
    /// whether one arrived. It is on its way no longer as far as [`ClaudeControl::busy`] goes. Where one did arrive
    /// the stream says so.
    pub fn lets_go(&self, reach: &Reach, prompt: &ExternalId) {
        if let Ok(held) = held(reach) {
            self.in_stream(&held.session, |stream| stream.rest.gave_not(prompt));
        }
    }

    /// What `look` makes of what the stream of the session `session` said, where the control reads it.
    fn in_stream<T>(&self, session: &str, look: impl FnOnce(&mut Stream) -> T) -> Option<T> {
        let streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        let stream = streams.get(session).map(Arc::clone);
        drop(streams);
        let stream = stream?;
        let mut stream = stream.lock().unwrap_or_else(PoisonError::into_inner);
        Some(look(&mut stream))
    }

    /// Starts what the stream of the session `session` says of its rest, which is read behind its end where `behind`
    /// says so.
    fn reads(&self, session: &str, behind: bool) -> Arc<Mutex<Stream>> {
        let stream = Arc::new(Mutex::new(Stream {
            behind,
            clock: self.clock.clone(),
            ..Stream::default()
        }));
        let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        streams.insert(session.to_owned(), Arc::clone(&stream));
        stream
    }

    /// Forgets what the stream of the session `session` said of its rest: nobody reads it any more.
    fn reads_no_more(&self, session: &str) {
        let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
        streams.remove(session);
    }

    /// A token that the declaration gives, or `Untested` naming the token's own version.
    fn given(&self, tested: &Tested) -> Result<(), ControlError> {
        if self.declaration.gives(tested) {
            Ok(())
        } else {
            Err(untested(tested.version().clone(), &self.declaration))
        }
    }

    /// A call whose capability the declaration names, or `Cannot`.
    fn able(&self, needs: Option<Capability>) -> Result<(), ControlError> {
        if needs.is_none_or(|needs| self.declaration.can(needs)) {
            Ok(())
        } else {
            Err(ControlError::Cannot)
        }
    }

    /// The session of a reach whose process started with the token's version, or `Gone` where
    /// the reach does not read, and `Untested` naming the session's version where it is another.
    fn reached(&self, reach: &Reach, tested: &Tested) -> Result<Held, ControlError> {
        let held = held(reach)?;
        let version =
            HarnessVersion::from_reported(&held.version).map_err(|_| ControlError::Gone)?;
        if version == *tested.version() {
            Ok(held)
        } else {
            Err(untested(version, &self.declaration))
        }
    }

    /// Starts a launch or a carry-over, in the order of the module doc.
    fn start(
        &self,
        launch: &Launch,
        start: &Start,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        let definition = self
            .seams
            .definitions
            .definition(launch)
            .map_err(harness_error)?;
        let login = self
            .seams
            .logins
            .login(account(&launch.placement))
            .map_err(harness_error)?;
        let settings = Settings {
            managed: managed(&self.seams.managed),
            policy: (self.seams.spawn.policy())
                .map_err(|error| harness_error(Refused::PolicyUnread(error.to_string())))?,
            ..settings(&launch.profile, &launch.workspace).map_err(harness_error)?
        };
        let mut plan = plan(
            launch,
            start,
            &definition,
            login,
            &settings,
            &self.seams.program,
            &self.seams.sessions,
        )
        .map_err(harness_error)?;
        // The daemon knows a secret in a text that its log would name in another way.
        let observing = &self.seams.observing;
        (plan.env).without_secrets(std::env::vars_os(), |value| {
            observing.masked(value) != value
        });
        make_anthropic_folder(&anthropic_folder(&plan.folder)).map_err(harness_error)?;
        if let Some(config) = &definition.connectors {
            render::write_connectors(&plan.folder, config).map_err(harness_error)?;
        }
        let Some(version) = self
            .seams
            .spawn
            .version(&plan.program, &plan.env)
            .map_err(harness_error)?
        else {
            return Err(no_version(&plan.program));
        };
        let reported = HarnessVersion::from_reported(&version).map_err(harness_error)?;
        if reported != *tested.version() {
            return Err(untested(reported, &self.declaration));
        }
        rules::write(&plan.folder, &self.seams.hook).map_err(harness_error)?;
        plan.env
            .launched(&plan.session, &plan.folder, tested.version())
            .map_err(harness_error)?;
        let key = plan.session.reported().into_owned();
        self.none_waits(&key);
        let guard = (login == Login::Key).then(|| {
            Arc::new(Guard {
                spawn: Arc::clone(&self.seams.spawn),
                heard: Mutex::default(),
            })
        });
        let lines: Arc<dyn Lines> = Arc::new(Reader {
            declaration: self.declaration.clone(),
            session: plan.session.clone(),
            version: Mutex::new(Some(reported)),
            observing: Arc::clone(&self.seams.observing),
            sink,
            key: key.clone(),
            open: Arc::clone(&self.open),
            prompts: Arc::clone(&self.prompts),
            stream: self.reads(&key, false),
            streams: Arc::clone(&self.streams),
            until: AtomicU64::new(0),
            behind: AtomicBool::new(false),
            limited: Mutex::default(),
            workers: Mutex::default(),
            asks: self.asks(),
            pays: guard.clone(),
            began: Mutex::default(),
        });
        if login == Login::Key {
            let value = (self.seams.logins.key(launch)).inspect_err(|_| self.reads_no_more(&key));
            (plan.env).signs_in(value.map_err(harness_error)?);
        }
        let process = self
            .seams
            .spawn
            .start(&plan, lines)
            .inspect_err(|_| self.reads_no_more(&key))
            .map_err(harness_error)?;
        // An `init` that came before the process had a name here was heard by nobody who could end it.
        if guard.is_some_and(|guard| guard.started(&process)) {
            let _ = self.seams.spawn.end(&process);
            self.reads_no_more(&key);
            return Err(harness_error(AnotherLogin));
        }
        if let Some(brief) = render::first_prompt(launch) {
            self.gives(&key, launch.prompt.as_ref());
            if let Err(error) = self.seams.spawn.send(&process, &brief) {
                let _ = self.seams.spawn.end(&process);
                self.reads_no_more(&key);
                return Err(harness_error(error));
            }
        }
        let held = Held {
            session: plan.session.reported().into_owned(),
            version,
            process,
        };
        let reach = serde_json::to_string(&held).map_err(harness_error)?;
        Ok(Launched::new(plan.session, Reach::new(reach)))
    }

    /// How the id of each request begins that this control sends a session: `hive-` and its own part.
    fn asks(&self) -> String {
        format!("hive-{:016x}-", self.run)
    }

    /// The id of the next request that the control sends a session: [`ClaudeControl::asks`] and the count of
    /// the request. The control asks a session for an interrupt and for nothing else, and the reader takes the
    /// answer under such an id for that of an interrupt ([`Waits::Answered`]).
    fn request(&self) -> String {
        let count = self.requests.fetch_add(1, Ordering::Relaxed) + 1;
        format!("{}{count}", self.asks())
    }

    /// Keeps the id `prompt` of a prompt that goes to the session `session` now, before it goes: the harness
    /// may take it up before the sending returns.
    fn gives(&self, session: &str, prompt: Option<&ExternalId>) {
        self.in_stream(session, |stream| stream.rest.gives(prompt));
        if let Some(prompt) = prompt {
            let mut prompts = self.prompts.lock().unwrap_or_else(PoisonError::into_inner);
            let given = prompts.entry(session.to_owned()).or_default();
            given.insert(prompt.clone());
        }
    }

    /// Starts the requests that wait in a session with none, and gives those that waited.
    fn none_waits(&self, session: &str) -> BTreeMap<String, Asked> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        open.remove(session).unwrap_or_default()
    }

    /// Looks again at each request that waits and of which nobody is told, as where Hive did not hold its
    /// call open when its line was read ([`Observing::unheard`]). Where Hive holds the call now, the
    /// sink of the session takes what the line says, once. A request of a session that `held` does not
    /// name is looked at no more, and neither is one that the session closed meanwhile: the context hears of
    /// both ([`Observing::unasked`]). Gives those of which still nobody is told.
    pub fn look_again(&self, held: &dyn Fn(&ExternalId) -> bool) -> Vec<Unheard> {
        let waiting: Vec<(String, String, Waiting, Arc<Early>)> = {
            let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.iter()
                .flat_map(|(session, calls)| calls.iter().map(move |call| (session, call)))
                .filter(|(_, (_, asked))| !asked.held_back)
                .filter_map(|(session, (call, asked))| {
                    let early = asked.early.as_ref()?;
                    Some((
                        session.clone(),
                        call.clone(),
                        asked.waiting.clone(),
                        Arc::clone(early),
                    ))
                })
                .collect()
        };
        let mut unheard = Vec::new();
        for (session, call, request, early) in waiting {
            if !held(&early.session) {
                if self.told(&session, &call, &early, None) {
                    early.unasked(&call, &request);
                }
                continue;
            }
            let Some((observed, made_by)) = early.look() else {
                unheard.push(Unheard {
                    session: early.session.clone(),
                    call,
                });
                continue;
            };
            if self.told(&session, &call, &early, made_by) {
                early.sink.take(observed);
            }
        }
        unheard
    }

    /// Tells the sink of the session of the request `unheard`, for whose call Hive waited long enough: in
    /// the turn `turn`, with the words of the stream. An end of that turn which Hive holds says nothing of the
    /// request: a turn goes on after it where a hook of the person keeps the agent going, a worker runs on
    /// after it, and the end of the main thread's turn on the stream closes what that thread asked. The
    /// stream names no turn: the id under which it gives a prompt back is not the one by which the hooks name
    /// the turn. A hook that comes later asks of the same request. `None` where the request waits no longer,
    /// or where no event could be made of it.
    pub fn raise(&self, unheard: &Unheard, turn: TurnId) -> Option<Raised> {
        let session = unheard.session.reported();
        let waiting = {
            let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.get(&*session)
                .and_then(|calls| calls.get(&unheard.call))
                .and_then(|asked| Some((asked.waiting.clone(), Arc::clone(asked.early.as_ref()?))))
        };
        let (waiting, early) = waiting?;
        let (observed, names) = early.unheld(&waiting, turn)?;
        if observed.events.is_empty() {
            return None;
        }
        let told = self.told(&session, &unheard.call, &early, None);
        told.then(|| {
            early.sink.take(observed);
            if names { Raised::Named } else { Raised::Unread }
        })
    }

    /// Looks at the request of the line `early` no more. False where it waits no longer, or where the
    /// call was asked for again.
    fn told(&self, session: &str, call: &str, early: &Arc<Early>, made_by: MadeBy) -> bool {
        told(&self.open, session, call, early, made_by)
    }

    /// The id under which the call waits in the session that the log names `call`: the same, or the one that
    /// the log holds masked ([`Observing::masked`]).
    fn came_as(&self, session: &str, call: &str) -> String {
        let waiting: Vec<String> = {
            let open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            let calls = open.get(session).into_iter().flat_map(BTreeMap::keys);
            calls.cloned().collect()
        };
        if waiting.iter().any(|came| came == call) {
            return call.to_owned();
        }
        let mut named =
            (waiting.into_iter()).filter(|came| self.seams.observing.masked(came) == call);
        match (named.next(), named.next()) {
            (Some(came), None) => came,
            _ => call.to_owned(),
        }
    }

    /// The request that waits in the session under the id of its call, of the tool `tool` where one
    /// is given, which an answer is on its way to from now on, or `Gone` where none waits.
    fn take(&self, session: &str, call: &str, tool: Option<&str>) -> Result<Waiting, ControlError> {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let asked = open
            .get_mut(session)
            .and_then(|calls| calls.get_mut(call))
            .filter(|asked| !asked.answering && asked.waiting.whole)
            .filter(|asked| tool.is_none_or(|tool| tool == asked.waiting.tool))
            .ok_or(ControlError::Gone)?;
        asked.answering = true;
        Ok(asked.waiting.clone())
    }

    /// The answer to the request `request` of the call `call` is on its way no longer: the request is
    /// closed where it was sent, and waits again where it was not. One that the session closed
    /// meanwhile stays closed, and one under which the call was asked again stays as it is.
    fn settle(&self, session: &str, call: &str, request: &str, sent: bool) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(calls) = open.get_mut(session) else {
            return;
        };
        if let Some(asked) = calls.get_mut(call)
            && asked.waiting.request == request
        {
            asked.answering = false;
            if sent {
                calls.remove(call);
            }
        }
        if calls.is_empty() {
            open.remove(session);
        }
    }

    /// Gives the session of `reach` what the person `judged` of the permission of the call `call`, as
    /// [`Control::steer`] does, for the record `by`: a process that was given an answer to that request
    /// before refuses this one and names the record of the first ([`Spawn::send_by`]). A yes is given
    /// only where the call that waits has the input that they were shown, byte for byte. It is the
    /// one way by which the daemon gives a person's yes: that of [`Control::steer`] names no input.
    ///
    /// # Errors
    ///
    /// Those of [`Control::steer`], and with nothing sent and the request still waiting [`ShownAnother`],
    /// where the call that waits has another input, and [`HoldsASecret`], where something in it was masked.
    pub fn answer_permission(
        &self,
        reach: &Reach,
        call: &ExternalId,
        judged: &Judged,
        tested: &Tested,
        by: &str,
    ) -> Result<(), ControlError> {
        self.given(tested)?;
        let held = self.reached(reach, tested)?;
        self.able(Some(match judged {
            Judged::Yes { .. } | Judged::No => Capability::AnswerPermission,
            Judged::Words { .. } => Capability::AnswerQuestion,
        }))?;
        self.answer(&held, call, None, Some(by), |waiting| match judged {
            Judged::Yes { shown } if waiting.tool != steer::QUESTION_TOOL => {
                if let Some(masked) = waiting.masked {
                    Err(ControlError::Harness(Box::new(HoldsASecret(masked))))
                } else if shown == waiting.input.get() {
                    Ok(steer::allow(&waiting.request, &waiting.input))
                } else {
                    Err(ControlError::Harness(Box::new(ShownAnother)))
                }
            }
            Judged::Yes { .. } => Err(ControlError::Harness(Box::new(AsksAQuestion))),
            Judged::Words { shown, text }
                if waiting.tool == steer::QUESTION_TOOL && shown == waiting.input.get() =>
            {
                steer::answer(&waiting.request, &waiting.input, text)
                    .map_err(|error| ControlError::Harness(Box::new(error)))
            }
            Judged::Words { .. } => Err(ControlError::Harness(Box::new(ShownAnother))),
            Judged::No => Ok(steer::deny(&waiting.request)),
        })
    }

    /// What it says that the session of `reach` was given a yes to the call `call`
    /// ([`stream::observe_allowed`]), for the caller to keep: this alone writes nothing. `None` where the reach
    /// does not read or nothing observes any more.
    pub fn allowed(&self, reach: &Reach, call: &ExternalId, tested: &Tested) -> Option<Observed> {
        let held = held(reach).ok()?;
        let session = ExternalId::from_reported(&held.session).ok()?;
        let mut observed = None;
        self.seams.observing.with(&mut |cx| {
            observed = Some(stream::observe_allowed(
                &self.declaration,
                tested,
                &session,
                call,
                cx,
            ));
        });
        observed
    }

    /// Sends the verdict on a permission that waits in the session of `held`.
    fn permission(
        &self,
        held: &Held,
        call: &ExternalId,
        verdict: PermissionVerdict,
    ) -> Result<(), ControlError> {
        self.answer(held, call, None, None, |waiting| match verdict {
            PermissionVerdict::Allow if waiting.tool == steer::QUESTION_TOOL => {
                Err(ControlError::Harness(Box::new(AsksAQuestion)))
            }
            PermissionVerdict::Allow => match waiting.masked {
                Some(masked) => Err(ControlError::Harness(Box::new(HoldsASecret(masked)))),
                None => Ok(steer::allow(&waiting.request, &waiting.input)),
            },
            PermissionVerdict::Deny => Ok(steer::deny(&waiting.request)),
        })
    }

    /// Sends the answer to a request that waits in the session of `held`, and closes the
    /// request. Where the line does not reach the session, the request waits again. `Gone` says that
    /// no such request waits, or that nothing is left that would take the line, and never that the
    /// line broke off on its way.
    fn answer(
        &self,
        held: &Held,
        call: &ExternalId,
        tool: Option<&str>,
        by: Option<&str>,
        line: impl FnOnce(&Waiting) -> Result<String, ControlError>,
    ) -> Result<(), ControlError> {
        let call = self.came_as(&held.session, &call.reported());
        let waiting = self.take(&held.session, &call, tool)?;
        let sent = line(&waiting).and_then(|line| {
            let spawn = &self.seams.spawn;
            match by {
                Some(by) => spawn.send_by(&held.process, &line, by),
                None => spawn.send(&held.process, &line),
            }
            .map_err(|error| match error.kind() {
                io::ErrorKind::BrokenPipe => harness_error(error),
                _ => sent_error(error),
            })
        });
        self.settle(&held.session, &call, &waiting.request, sent.is_ok());
        sent
    }
}

/// The settings files of a launch, each as its bytes: the profile's user settings, the
/// workspace's two, and the local settings at the root of the workspace's repository where that
/// root is not the workspace ([`repository_root`]). A file that is not there is none, and one that
/// is there and cannot be read is refused as one that does not read. A `.git` file that does not
/// read leaves the root unknown, as does a `commondir` to which it leads, and is refused with that
/// reason ([`Refused::UnreadGit`]). Files of git that lead to another machine leave it unknown too
/// ([`Refused::Elsewhere`]), and so does a workspace whose own path can be read in more than one way
/// ([`Refused::Unsure`]). A settings file of the checkout that leads elsewhere is refused as such
/// ([`Refused::Away`]). The file of the profile is the person's own, and is opened as it stands.
pub fn settings(profile: &Path, workspace: &Path) -> Result<Settings, Refused> {
    let of = settings_of(profile)?;
    Ok(Settings {
        project: settings_file(workspace, PROJECT, Where::Project)?,
        local: settings_file(workspace, LOCAL, Where::Local)?,
        root_local: match repository_root(workspace) {
            Ok(Some(root)) if root != workspace => settings_file(&root, LOCAL, Where::RootLocal)?,
            Ok(_) => None,
            Err(NoRoot::Unread(_)) => return Err(Refused::UnreadGit),
            Err(NoRoot::Elsewhere) => return Err(Refused::Elsewhere),
            Err(NoRoot::Unsure) => return Err(Refused::Unsure),
        },
        ..of
    })
}

/// The settings files of the profile `profile` alone, as [`settings`] reads them: what they refuse, they refuse in each
/// workspace.
pub fn settings_of(profile: &Path) -> Result<Settings, Refused> {
    Ok(Settings {
        served: of_profile(profile, SERVED, Where::Served)?,
        profile: of_profile(profile, SETTINGS, Where::Profile)?,
        default: is_default(profile, std::env::home_dir().as_deref()),
        ..Settings::default()
    })
}

/// The bytes of the file `name` of the profile, or `None` where none is there.
fn of_profile(profile: &Path, name: &str, at: Where) -> Result<Option<Vec<u8>>, Refused> {
    match fs::read(profile.join(name)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Refused::Unread(at)),
    }
}

/// The bytes of each file of managed settings that is there and that the user can read. A launch
/// asks of them only whether they keep its hooks from running, so one that cannot be read is
/// passed over here; the doctor says it.
fn managed(files: &[PathBuf]) -> Vec<Vec<u8>> {
    files
        .iter()
        .filter_map(|file| fs::read(file).ok())
        .collect()
}

/// The account of a placement, where it names one.
pub fn account(placement: &Placement) -> Option<&AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.as_ref()
        }
    }
}

/// The harness's id of a new session of a launch: the one that Hive gave the harness, and
/// otherwise Hive's own id of the session, a UUID as `--session-id` takes one.
pub fn id_of(launch: &Launch) -> Result<ExternalId, ControlError> {
    match &launch.harness_id {
        Some(id) => Ok(id.clone()),
        None => ExternalId::from_reported(&launch.session.to_string()).map_err(|error| {
            harness_error(io::Error::other(format!(
                "the id of the session gives no id of the harness: {error}"
            )))
        }),
    }
}

/// The session that a reach holds, or `Gone` where it does not read.
fn held(reach: &Reach) -> Result<Held, ControlError> {
    serde_json::from_str(reach.as_str()).map_err(|_| ControlError::Gone)
}

/// `Untested`, naming the harness of the declaration and this version.
fn untested(version: HarnessVersion, declaration: &Declaration) -> ControlError {
    ControlError::Untested(Untested {
        harness: declaration.harness.clone(),
        version,
    })
}

/// An error of the harness, with its words.
fn harness_error(error: impl std::error::Error + Send + Sync + 'static) -> ControlError {
    ControlError::Harness(Box::new(error))
}

/// The error of a harness whose program `program` answers and names no version, as a wrapper does that finds nothing to
/// run.
fn no_version(program: &Path) -> ControlError {
    let program = program.display();
    harness_error(io::Error::other(format!(
        "{program} --version: the answer names no version"
    )))
}

/// An error of the spawn's attach to a session: `Gone` where its process no longer runs, as the
/// spawn says with `NotConnected` once it gave the lines that the session left (the doc of
/// [`Spawn::attach`]), and `Harness` for any other, such as a process that runs and did not
/// answer: the session is still there, and the daemon asks again.
fn attached(error: io::Error) -> ControlError {
    match error.kind() {
        io::ErrorKind::NotConnected => ControlError::Gone,
        _ => harness_error(error),
    }
}

/// The person's answer to a permission ([`ClaudeControl::answer_permission`]).
#[derive(Clone, PartialEq, Eq)]
pub enum Judged {
    /// A yes to the call that they were shown.
    Yes {
        /// The input of that call as it was shown: the words that the reader of the stream handed
        /// over beside the request ([`hive_adapter::Asked::words`]), whole and unchanged.
        shown: String,
    },
    /// The words that answer the question of the agent that they were shown. A call of another tool takes
    /// none.
    Words {
        /// The input of the call that asks, as [`Judged::Yes`] has it.
        shown: String,
        /// The answer, one for the whole call ([`steer::answer`]).
        text: String,
    },
    /// A no, which grants nothing and so names nothing.
    No,
}

impl std::fmt::Debug for Judged {
    /// The words may hold a secret, and are not printed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Yes { shown } => write!(f, "Yes({} bytes)", shown.len()),
            Self::Words { shown, text } => {
                write!(f, "Words({} bytes to {} bytes)", text.len(), shown.len())
            }
            Self::No => f.write_str("No"),
        }
    }
}

/// The refusal of a yes to another call than the one that waits: the input that the person was
/// shown is not, byte for byte, the one that the session asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShownAnother;

impl std::fmt::Display for ShownAnother {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "the person was shown another input than the one that the call which waits would run with",
        )
    }
}

impl std::error::Error for ShownAnother {}

/// The refusal of a yes to a call in whose input something was masked ([`Waiting::masked`]): Hive holds no
/// value of a secret, so it cannot send the input back as the session wrote it. What could not be searched
/// for secrets is not kept either.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HoldsASecret(pub Masked);

impl std::fmt::Display for HoldsASecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            Masked::Secret => {
                "the call holds a secret, which Hive masks before it keeps it, and a yes would let the call run with the name of the secret in the place of its value: say no"
            }
            Masked::Unsearched => {
                "a part of the call could not be searched for secrets, so Hive keeps words in its place, and a yes would let the call run with those words: say no"
            }
        })
    }
}

impl std::error::Error for HoldsASecret {}

/// The refusal of a yes to the call by which the agent asks the person a question: the call takes
/// the text of an answer ([`Steer::AnswerQuestion`]) or a no.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AsksAQuestion;

impl std::fmt::Display for AsksAQuestion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(
            "the call asks the person a question, and a yes gives it no answer: answer the question, or say no",
        )
    }
}

impl std::error::Error for AsksAQuestion {}

/// An error of a line sent to a session: `Gone` where its process no longer takes one.
fn sent_error(error: io::Error) -> ControlError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::BrokenPipe => ControlError::Gone,
        _ => harness_error(error),
    }
}

/// The reader of the stream of a launched session, which turns each of its lines into what its sink
/// takes ([`stream::observe`]).
struct Reader {
    declaration: Declaration,
    /// The harness's id of the session.
    session: ExternalId,
    /// The version stated beside each line: the one that the launch read from the program until
    /// the session's own `init` names one, and from then on the one that it names, or none where
    /// it names none that reads.
    version: Mutex<Option<HarnessVersion>>,
    observing: Arc<dyn Observing>,
    sink: Arc<dyn Sink>,
    /// The harness's id of the session as its reach holds it, under which its requests wait.
    key: String,
    /// The requests of the sessions that wait for Hive's answer, which the line opens or closes
    /// before the sink takes what it says.
    open: Open,
    /// The prompts of the sessions that the harness has not taken up yet.
    prompts: Prompts,
    /// What the stream said so far of the rest of the session, and where the control keeps it.
    stream: Arc<Mutex<Stream>>,
    streams: Streams,
    /// Where the stream ended as the session was taken up, by its bytes, and 0 for one that starts.
    until: AtomicU64,
    /// Whether the reading has not come to `until` yet.
    behind: AtomicBool,
    /// The last reading of each window, by its time and the share by which it was ordered.
    limited: Mutex<BTreeMap<LimitWindow, (Timestamp, u32)>>,
    /// The workers that began in the session, by the harness's id, and that no line said to be stopped.
    began: Mutex<BTreeSet<String>>,
    /// What the lines read so far said of the workers.
    workers: Mutex<Workers>,
    /// How the id of each request of the control to the session begins ([`ClaudeControl::asks`]).
    asks: String,
    /// What ends the session where it pays by another login than the key that the launch gave it.
    pays: Option<Arc<Guard>>,
}

/// The harness of a session has its key from elsewhere than the launch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AnotherLogin;

impl std::fmt::Display for AnotherLogin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the harness does not pay by the API key that the launch gave it, so its process was ended")
    }
}

impl std::error::Error for AnotherLogin {}

/// Ends a session that was launched on an account that pays by a key, where its harness says that it has its key from
/// elsewhere.
struct Guard {
    spawn: Arc<dyn Spawn>,
    heard: Mutex<Heard>,
}

/// What is known of a session that should pay by the key of its launch.
#[derive(Default)]
struct Heard {
    /// What reaches its process, once it started.
    process: Option<String>,
    /// Whether it said that it pays by another login.
    another: bool,
    /// Whether its end is under way or done.
    ends: bool,
}

impl Guard {
    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes what reaches the process, and gives whether it was heard by then to pay by another login.
    fn started(&self, process: &str) -> bool {
        let mut heard = self.heard();
        heard.process = Some(process.to_owned());
        heard.another
    }

    /// Ends the process of a session that pays by another login, on a thread of its own, since the one that calls it
    /// reads the stream. Each line asks for it, so an end that failed is tried again with the next one: a session that
    /// writes nothing spends nothing.
    fn ends(self: &Arc<Self>) {
        let mut heard = self.heard();
        if !heard.another || heard.ends {
            return;
        }
        let Some(process) = heard.process.clone() else {
            return;
        };
        heard.ends = true;
        drop(heard);
        let guard = Arc::clone(self);
        let ends = move || {
            if guard.spawn.end(&process).is_err() {
                guard.heard().ends = false;
            }
        };
        let thread = std::thread::Builder::new().name("hive-another-login".into());
        if thread.spawn(ends).is_err() {
            self.heard().ends = false;
        }
    }
}

impl Reader {
    /// Holds what the `init` of the session says of its key against the launch.
    fn holds_the_key(&self, line: &[u8]) {
        let Some(guard) = &self.pays else { return };
        if let Some(source) = stream::key_source(line, &self.session)
            && source.as_deref() != Some(API_KEY)
        {
            self.observing
                .another_login(&self.session, source.as_deref());
            guard.heard().another = true;
        }
        guard.ends();
    }

    /// The prompt of Hive's that the line says the harness takes up, once: the control keeps it no longer.
    fn begun(&self, line: &[u8]) -> Option<ExternalId> {
        let begun = stream::begun(line)?;
        let mut prompts = self.prompts.lock().unwrap_or_else(PoisonError::into_inner);
        let given = prompts.get_mut(&self.key)?;
        let was_given = given.remove(&begun);
        if given.is_empty() {
            prompts.remove(&self.key);
        }
        was_given.then_some(begun)
    }

    /// Opens or closes the requests that wait in the session, as the line says, and tells the context of
    /// those that it closes before anybody was told of them. Gives the call and the id of the request that
    /// the line opens, and whether that request is whole.
    fn wait(&self, line: &[u8], held_back: bool) -> Option<(String, String, bool)> {
        let waits = stream::waits(line)?;
        let mut opened = None;
        let mut gone: Vec<(String, Asked)> = Vec::new();
        let mut untold = None;
        let mut workers = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let calls = open.entry(self.key.clone()).or_default();
        match waits {
            Waits::Asked(call, mut waiting) => {
                workers.name(&call, &mut waiting.worker);
                // Two requests that name no call wait beside each other.
                let call = if call.is_empty() {
                    format!("of the request {}", waiting.request)
                } else {
                    call
                };
                opened = Some((call.clone(), waiting.request.clone(), waiting.whole));
                let asked = Asked {
                    waiting,
                    answering: false,
                    early: None,
                    held_back,
                    made_by: None,
                };
                calls.insert(call, asked);
            }
            Waits::Closed(closed) => {
                for call in closed {
                    workers.calls.remove(&call);
                    if let Some(asked) = calls.remove(&call) {
                        gone.push((call, asked));
                    }
                }
            }
            // It closes all that was asked before this line, so also what was asked after the interrupt went out.
            Waits::Answered(request, done) if request.starts_with(&self.asks) => {
                if done {
                    *workers = Workers::default();
                    gone.extend(std::mem::take(calls));
                }
            }
            // It stays open for an answer that comes again, as after a restart that came before anybody was told
            // what became of the first: whoever keeps the session knows which one it was given.
            Waits::Answered(request, _) => {
                let mut waits = calls.iter_mut();
                let answered = waits.find(|(_, asked)| asked.waiting.request == request);
                if let Some((call, asked)) = answered
                    && let Some(early) = asked.early.take()
                {
                    untold = Some((early, call.clone(), asked.waiting.clone()));
                }
            }
            Waits::Cancelled(request) => {
                gone.extend(calls.extract_if(.., |_, asked| asked.waiting.request == request));
            }
            Waits::Ended => gone.extend(calls.extract_if(.., |_, asked| !asked.is_of_a_worker())),
            Waits::Called(made, worker) => {
                for call in made {
                    workers.calls.insert(call.clone(), worker.clone());
                    // The harness writes its requests past its messages, so the one can overtake the other.
                    if let Some(asked) = calls.get_mut(&call) {
                        workers.name(&call, &mut asked.waiting.worker);
                    }
                }
            }
            Waits::Runs(task, run) => {
                workers.runs.insert(task, run);
            }
            Waits::WorkerEnded(worker, run) => {
                if workers.ends(&worker, run.as_ref()) {
                    gone.extend(calls.extract_if(.., |_, asked| asked.is_of(&worker)));
                }
            }
        }
        if calls.is_empty() {
            open.remove(&self.key);
        }
        drop(open);
        drop(workers);
        for (call, asked) in gone {
            asked.gone(&call);
        }
        if let Some((early, call, waiting)) = untold {
            early.unasked(&call, &waiting);
        }
        opened
    }

    /// Keeps that `made_by` made the call `call`, where it still waits.
    fn made(&self, call: &str, made_by: MadeBy) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(asked) = (open.get_mut(&self.key)).and_then(|calls| calls.get_mut(call)) {
            asked.made_by = made_by;
        }
    }

    /// Leaves the request `request` of the call `call`, where it still waits, at that nobody is told of it.
    fn leave(&self, call: &str, request: &str) {
        let left = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.get_mut(&self.key)
                .and_then(|calls| calls.get_mut(call))
                .filter(|asked| asked.waiting.request == request)
                .and_then(|asked| Some((asked.early.take()?, asked.waiting.clone())))
        };
        if let Some((early, waiting)) = left {
            early.unasked(call, &waiting);
        }
    }

    /// Tells the sink of each request that waits at the end of the stream as it stood when the session was
    /// taken up, once the reading came there. The context hears of one that still tells no request.
    fn caught_up(&self) {
        if !self.behind.swap(false, Ordering::SeqCst) {
            return;
        }
        (self.stream.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .behind = false;
        let waiting: Vec<(String, String, Arc<Early>)> = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            open.get_mut(&self.key)
                .into_iter()
                .flatten()
                .filter_map(|(call, asked)| {
                    asked.held_back = false;
                    let early = Arc::clone(asked.early.as_ref()?);
                    Some((call.clone(), asked.waiting.request.clone(), early))
                })
                .collect()
        };
        for (call, request, early) in waiting {
            if let Some((observed, made_by)) = early.look() {
                if told(&self.open, &self.key, &call, &early, made_by) {
                    self.sink.take(observed);
                }
            } else if !self.observing.unheard() {
                self.leave(&call, &request);
            }
        }
    }

    /// Keeps the worker that the line says to begin, and gives the one that it says to be stopped. A session that
    /// is taken up is read from its beginning, so no worker of it is missed.
    fn stopped(&self, line: &[u8]) -> Option<ExternalId> {
        let task = stream::task(line, &self.session)?;
        let mut workers = self.began.lock().unwrap_or_else(PoisonError::into_inner);
        match task {
            Task::Worker(id) => {
                workers.insert(id.as_str().to_owned());
                None
            }
            Task::Stopped(id) => workers.remove(id.as_str()).then_some(id),
        }
    }

    /// Keeps `early` beside the request `request` of the call `call`, where it still waits, or nothing.
    fn keep(&self, call: &str, request: &str, early: Option<Arc<Early>>) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let asked = open
            .get_mut(&self.key)
            .and_then(|calls| calls.get_mut(call))
            .filter(|asked| asked.waiting.request == request);
        if let Some(asked) = asked {
            asked.early = early;
        }
    }
}

impl Reader {
    /// The event of the line that begins at `at`, where it is one of a limit with the time at which
    /// the line came, and any other as it is. None where the limit was given before, where its
    /// window was reset since, or where nobody kept its time, but for a refusal whose reset is
    /// ahead: until then it stays true, whatever its age, and has the time of now.
    ///
    /// The later of two readings of a window counts, and the ids order two of one time
    /// ([`limits::id`]): in one session by their places in the stream, and between two sessions by
    /// their shares, so that the larger one stands. A reading that is given a second time, as after
    /// a daemon that was killed before it kept that the first was taken, has the id of the first.
    fn limit(
        &self,
        begins: u64,
        line: &[u8],
        event: Event,
        skipped: &mut Vec<Skipped>,
    ) -> Option<Event> {
        let Data::AccountLimitObserved(limit) = &event.data else {
            return Some(event);
        };
        let now = event.at;
        let came = self.observing.came(&self.session, begins, now);
        if came == Came::Given {
            return None;
        }
        if limit.resets_at.is_some_and(|reset| reset <= now) {
            skipped.push(limits::WAS_RESET);
            return None;
        }
        let at = match came {
            Came::At(came) => came,
            _ if limit.resets_at.is_some() && limits::refused(line) => now,
            _ => {
                skipped.push(limits::NO_TIME);
                return None;
            }
        };
        let mut share = limit.used.parts();
        let mut limited = self.limited.lock().unwrap_or_else(PoisonError::into_inner);
        let last = limited.entry(limit.window.clone()).or_insert((at, share));
        if last.0 == at {
            // No less than that of the line before it, so that the place decides between the two.
            share = share.max(last.1);
        }
        *last = (at, share);
        drop(limited);
        let of = serde_json::to_string(&(&self.session, &limit.account, &limit.window)).ok()?;
        let mut fields = event.into_fields();
        fields.id = limits::id(at, share, begins, &of);
        fields.at = at;
        Event::new(fields).ok()
    }
}

impl Lines for Reader {
    fn line(&self, at: u64, line: &[u8]) {
        let until = self.until.load(Ordering::SeqCst);
        let of_the_past = at < until;
        if !of_the_past {
            // The line that reached the end may have been given to a reader before this one.
            self.caught_up();
        }
        // The version is stated beside every later line, so it is named as the log names it.
        let named = stream::init_version(line, &self.session).map(|named| {
            let named = self.observing.masked(named?.as_str());
            HarnessVersion::from_reported(&named).ok()
        });
        let stated = {
            let mut version = self.version.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(named) = named {
                *version = named;
            }
            version.clone()
        };
        (self.stream.lock())
            .unwrap_or_else(PoisonError::into_inner)
            .take(line, stated.as_ref());
        self.holds_the_key(line);
        let opened = self.wait(line, of_the_past);
        let observed = if let Some(prompt) = self.begun(line) {
            self.observing
                .read(line, &mut |cx, line| {
                    let input =
                        Input::new(&Source::LaunchStream, line).with_stated(stated.as_ref());
                    stream::observe_begun(&self.declaration, input, &self.session, &prompt, cx)
                })
                .map(|observed| (observed, None))
        } else if let Some(worker) = self.stopped(line) {
            self.observing
                .read(line, &mut |cx, line| {
                    let input =
                        Input::new(&Source::LaunchStream, line).with_stated(stated.as_ref());
                    stream::observe_stopped(&self.declaration, input, &self.session, &worker, cx)
                })
                .map(|observed| (observed, None))
        } else {
            observed(
                &self.declaration,
                &self.session,
                &*self.observing,
                (line, stated.as_ref()),
            )
        };
        if let Some((mut observed, made_by)) = observed {
            if let Some((call, ..)) = &opened {
                self.made(call, made_by);
            }
            let early = opened.filter(|(.., whole)| of_the_past || !whole || !requests(&observed));
            if let Some((call, request, whole)) = &early {
                let kept = Early {
                    declaration: self.declaration.clone(),
                    session: self.session.clone(),
                    stated,
                    observing: Arc::clone(&self.observing),
                    sink: Arc::clone(&self.sink),
                    line: line.to_vec(),
                    whole: *whole,
                };
                self.keep(call, request, Some(Arc::new(kept)));
            }
            if early.is_some() {
                observed
                    .events
                    .retain(|event| !matches!(event.data, Data::PermissionRequested(_)));
                observed.asked.clear();
            }
            let events = std::mem::take(&mut observed.events).into_iter();
            observed.events = events
                .filter_map(|event| self.limit(at, line, event, &mut observed.skipped))
                .collect();
            self.sink.take(observed);
            // Kept before it is said, so that no look comes too early for it.
            if let Some((call, request, _)) = early
                && !of_the_past
                && !self.observing.unheard()
            {
                self.leave(&call, &request);
            }
        }
        let ends = u64::try_from(line.len()).map_or(u64::MAX, |len| at.saturating_add(len));
        if of_the_past && ends.saturating_add(1) >= until {
            self.caught_up();
        }
    }

    /// Holds back each request from now on, and tells none: nothing waits in a session that is gone.
    fn over(&self) {
        self.until.store(u64::MAX, Ordering::SeqCst);
        self.behind.store(true, Ordering::SeqCst);
    }

    /// Leaves each request of which nobody was told. Where the session is gone none waits any more. Where only
    /// the reading was given up, those that it held back may wait or not, and the context hears of them
    /// ([`Observing::left`]); one that it did not hold back is still looked at.
    fn left(&self) {
        {
            let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
            // The session may have been taken up again since, by another reader.
            if (streams.get(&self.key)).is_some_and(|stream| Arc::ptr_eq(stream, &self.stream)) {
                streams.remove(&self.key);
            }
        }
        let over = self.until.load(Ordering::SeqCst) == u64::MAX;
        if over {
            let mut prompts = self.prompts.lock().unwrap_or_else(PoisonError::into_inner);
            prompts.remove(&self.key);
        }
        let left: Vec<(String, Asked)> = {
            let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
            let calls = open.get_mut(&self.key);
            let left = calls.map(|calls| calls.extract_if(.., |_, asked| over || asked.held_back));
            left.into_iter().flatten().collect()
        };
        for (call, asked) in left {
            if over {
                asked.gone(&call);
            } else if let Some(early) = &asked.early {
                self.observing.left(&early.unheard(&call));
            }
        }
    }
}

impl Control for ClaudeControl {
    fn installed(&self) -> Result<Tested, ControlError> {
        native(&self.seams.program).map_err(harness_error)?;
        let Some(version) = self
            .seams
            .spawn
            .version(&self.seams.program, &super::env::EnvPlan::default())
            .map_err(harness_error)?
        else {
            return Err(no_version(&self.seams.program));
        };
        let version = HarnessVersion::from_reported(&version).map_err(harness_error)?;
        self.declaration
            .tested(&version)
            .map_err(ControlError::Untested)
    }

    fn launch(
        &self,
        launch: Launch,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        let start = Start::New(id_of(&launch)?);
        self.start(&launch, &start, tested, sink)
    }

    fn steer(&self, reach: &Reach, steer: Steer, tested: &Tested) -> Result<(), ControlError> {
        self.given(tested)?;
        let held = self.reached(reach, tested)?;
        self.able(Some(steer.needs()))?;
        let line = match &steer {
            Steer::FollowUp(text) => {
                self.gives(&held.session, None);
                steer::prompt(text, None)
            }
            Steer::Prompt { text, prompt } => {
                self.gives(&held.session, Some(prompt));
                steer::prompt(text, Some(prompt))
            }
            Steer::Interrupt => steer::interrupt(&self.request()),
            Steer::AnswerPermission { request, verdict } => {
                return self.permission(&held, request, *verdict);
            }
            Steer::AnswerQuestion { question, text } => {
                return self.answer(
                    &held,
                    question,
                    Some(steer::QUESTION_TOOL),
                    None,
                    |waiting| {
                        steer::answer(&waiting.request, &waiting.input, text)
                            .map_err(|error| ControlError::Harness(Box::new(error)))
                    },
                );
            }
            _ => return Err(ControlError::Cannot),
        };
        let sent = self.seams.spawn.send(&held.process, &line);
        sent.map_err(sent_error).inspect_err(|error| {
            // Of any other error nobody knows whether the prompt arrived.
            if let (ControlError::Gone, Steer::Prompt { prompt, .. }) = (error, &steer) {
                self.in_stream(&held.session, |stream| stream.rest.gave_not(prompt));
            }
        })
    }

    fn carry(
        &self,
        carry: CarryOver,
        tested: &Tested,
        sink: Arc<dyn Sink>,
    ) -> Result<Launched, ControlError> {
        self.given(tested)?;
        self.able(carry.needs())?;
        let Carried { launch, start } = carried(carry)?;
        self.start(&launch, &start, tested, sink)
    }

    fn stop(&self, reach: &Reach, tested: &Tested) -> Result<(), ControlError> {
        self.given(tested)?;
        let held = self.reached(reach, tested)?;
        self.seams.spawn.end(&held.process).map_err(harness_error)?;
        self.reads_no_more(&held.session);
        // Only now: a session that the stop did not end still waits for the answers that it asked.
        for (call, asked) in self.none_waits(&held.session) {
            asked.gone(&call);
        }
        let mut prompts = self.prompts.lock().unwrap_or_else(PoisonError::into_inner);
        prompts.remove(&held.session);
        Ok(())
    }

    fn reattach(&self, reach: &Reach, sink: Arc<dyn Sink>) -> Result<(), ControlError> {
        let held = held(reach)?;
        let session = ExternalId::from_reported(&held.session).map_err(|_| ControlError::Gone)?;
        let version =
            HarnessVersion::from_reported(&held.version).map_err(|_| ControlError::Gone)?;
        let until = self.seams.spawn.written(&held.process).map_err(attached)?;
        self.none_waits(&held.session);
        let lines: Arc<dyn Lines> = Arc::new(Reader {
            declaration: self.declaration.clone(),
            session,
            version: Mutex::new(Some(version)),
            observing: Arc::clone(&self.seams.observing),
            sink,
            key: held.session.clone(),
            open: Arc::clone(&self.open),
            prompts: Arc::clone(&self.prompts),
            stream: self.reads(&held.session, until > 0),
            streams: Arc::clone(&self.streams),
            until: AtomicU64::new(until),
            behind: AtomicBool::new(until > 0),
            limited: Mutex::default(),
            workers: Mutex::default(),
            asks: self.asks(),
            pays: None,
            began: Mutex::default(),
        });
        self.seams
            .spawn
            .attach(&held.process, 0, lines)
            .inspect_err(|_| self.reads_no_more(&held.session))
            .map_err(attached)
    }
}
