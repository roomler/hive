//! What a crate that serves a resource beside the server of phase 1 is given, and how it writes:
//! the state of the daemon and the actor of the request ([`Serving`]), a command that runs on the
//! writer of the store ([`Command`]), work beside the lock of the hub ([`Aside`]), and a command with
//! such work before it ([`Working`]). A part of the daemon writes through the same writer ([`Write`]).
//!
//! # A command
//!
//! A route of a served resource (`parts.rs`, [`Serve`](super::parts::Serve)) answers a request
//! whole, or with a command ([`Reply::Command`]): a job that checks what the command asks and
//! writes the event that records it, both in one job of the writer of the store, against the
//! writer's own copy of each projection that it is checked against ([`Own`]). The hub hands the job
//! to the keeper beside the jobs of the hooks (`keep.rs`), and answers `202` with
//! [`Accepted`](hive_api::contract::command::Accepted) once what it wrote is kept and the
//! projections reflect it: the command, its event, and the cursor of that event, with what the route
//! says beside them ([`Command::saying`]). A job that
//! refuses the command writes nothing of it, and its answer is the route's own (`422
//! command_refused` of the contract). What refused it may stand in the log all the same: a launch that
//! a budget refuses writes the events of that budget ([`Deciding::places`]). A job whose write the
//! store does not keep is answered as a hook whose write is not kept is.
//!
//! The hub reads the id of the command from the header
//! [`COMMAND`](hive_api::contract::command::COMMAND): a command without it, or with an id that is
//! no UUID of version 7, is `400 bad_parameter`, and nothing runs. It keeps what each command was
//! answered with by its id for [`KEPT_HOURS`] (`Ledger`), in the job, on the thread of the keeper,
//! so that the jobs of one id are judged in the order in which they were handed. The same id again
//! with the same path and body is answered as the first was, and its job does not run; the same id
//! with another path or body is answered with the conflict that the route gives with its command
//! (`409 command_conflict` of the contract), and runs nothing. An id whose job wrote and whose
//! write was then not kept is forgotten, so that the client that sends it again is answered anew.
//! The ledger is held in the memory of the daemon: a daemon that starts again knows no id from
//! before its start, but for the commands that act each time that they run, as a launch does, which stand
//! in a file of the home as well (`once.rs`). Of what a command sent it keeps only what it needs to tell the same command
//! from another, the SHA-256 of its path and body ([`Sent`]), which the hub takes of the request
//! in place, with no copy of the body: a body may hold a secret, as the token of a grant that a use
//! of a secret sends, and no copy of it stays in memory for the hours of the ledger.
//!
//! # Work beside the lock
//!
//! A route whose answer reads files does not read them where it answers, since a [`Serve`] answers
//! under the lock of the hub. It copies what it needs of the views and gives the work for the rest
//! ([`Reply::Aside`]), which the socket runs once the lock is free, on a thread that may block and is
//! never the writer's (`live.rs`, Beside the lock). The work gives an answer whole, or a live stream
//! of the resource's own frames ([`Beside`]). What it copied may be old by then, as the work waits for
//! its time, so what has to hold at the answer, as the time that a page states, the work takes itself.
//!
//! A stream is asked for its next frame when its client takes more, and never ahead of it, on a
//! thread that may block as well ([`Frames::next`]). Where it has none, it is asked again once its
//! watch moved. The daemon adds the comment after a silence, cuts off a client that takes nothing,
//! and ends the stream at its stop, as it does for the stream of events. Everything else that the
//! client reads, its `retry` among it, is a frame of the resource.
//!
//! At most [`ASIDE_MOST`](super::live::ASIDE_MOST) of these calls run at once in a daemon, the work of
//! an answer and each call for a frame alike, and the others wait in the order in which they came. So
//! each of them is short: it reads one page or one part and returns, and it waits for nothing. A
//! request whose time does not come soon, or that finds too many waiting, is `503 busy`, and
//! the daemon says a call that does not come back (`live.rs`, Beside the lock).
//!
//! [`Serve`]: super::parts::Serve
//!
//! # Work before a command
//!
//! Every hook waits for the thread of the writer, so the job of a command reads and writes the store
//! and does nothing else. A command that has to run a program first, as git for the commit of a
//! proposal, gives that work beside its job ([`Reply::Working`]). The hub does the following.
//!
//! - **The id is judged first.** One that the ledger knows is answered from it, and no work runs. The
//!   same command sent while the work of the first runs waits for the first and is then judged anew, so
//!   it gets the answer of the first, or runs where the first left none. It waits in a place of the room
//!   of the work and as long as work does for its time, and is `503 busy` past either, in words of its
//!   own: what the first does may stand yet, where any other `busy` says that nothing was done. Another path
//!   or body under that id is the conflict, also of a command with no work before it.
//! - **The work runs in a room of its own**, one at a time, with no lock held and apart from the reads of
//!   files, so no hook, no read and no other command waits for it. A request whose time does not come
//!   soon is `503 busy`, as one with work beside the lock is.
//! - **It is a task of its own.** A client that goes ends its request and not the work, so what the work
//!   did outside is recorded all the same. The stop of the daemon waits for it within its grace.
//! - **It is judged again before its job is handed over**: the credential, the setting on which the route
//!   hangs, and whose the connection is. The command of a process that counts as a session's by now is
//!   refused and writes nothing. A connection of which the system says nothing any more keeps what it
//!   said at first, since the client may have gone.
//! - **Work that acts is judged right before it acts.** Work that only prepares leaves nothing that counts where
//!   that second judgement refuses its command. Work that changes what holds by itself, as a file of the person,
//!   would leave the change to a command that was refused. So it is given the judgement ([`Judges`],
//!   [`Working::acting`]), asks for it as the last thing before the act, and does not act where it refuses. After
//!   the act nobody is refused any more for whose the command is, nor since the person turned steer off after that
//!   answer: its job records what was done. Work that ends without that answer is judged after it, as any other is.
//! - **Its job goes to the writer** as that of any command does, under the id by which it was judged. What
//!   the work refuses is kept under that id too. Work that panicked, that did not run, or whose job is
//!   not kept leaves nothing under it.
//!
//! What the resource keeps to:
//!
//! - It gives the work whatever the state is, and refuses at once only what no state would take, as a
//!   body that does not read. What it claims it claims in the work, and its job holds the claim, which
//!   goes with the job, run or dropped. Else the same command sent again is refused for the claim of the
//!   first.
//! - The work ends by itself within a bound, as nothing ends a thread from outside. Until then its place
//!   and its id are held. The daemon says work that does not come back.
//! - What the work did outside may stand with no event, as after a kill of the daemon in between or
//!   where it outlasts the grace of a stop, so a later command finds it done and records it. The new order of
//!   the accounts is the one that does not: it is refused as a conflict with the order that stands by then, and
//!   its file says what holds (`crate::accounts::command`). The ledger that judges the id before the work is that of
//!   the memory. The file of the home (`once.rs`) is asked before the job, and before what the work refused is
//!   answered: so the work of a command that stands in that file does nothing outside, since after a restart it runs
//!   once more for a command that was done. The new order stands in no such file.
//! - Work that acts stands behind no route that hangs on the setting steer. The job of such a route asks for that
//!   setting once more, so it would refuse what was done where steer was turned off in between.
//!
//! # A read of bodies
//!
//! The writer of the store alone reads a body, and each hook waits for the job of the writer that runs
//! before its own. So an answer that needs bodies ([`Reply::Reading`]) is read in steps, each a job of
//! its own that reads a few bodies and writes nothing ([`step`]), and the next one is handed once the one
//! before gave what it read: a hook that comes meanwhile waits for one step at the most, however long
//! the answer is and however many are read at once, since the reads take turns (`live.rs`, Beside the
//! lock). The answer is made of what was read as work beside the lock. A client that goes ends the read
//! between two steps, and a writer that takes no job answers it `503 busy`.
//!
//! # A part that writes
//!
//! A part of the daemon writes through [`Write`], which its start is given
//! (`parts.rs`, [`With`](super::parts::With)): the job runs on the writer of the store, as the job
//! of a command does, and the call returns once what it wrote is kept and the projections of the
//! hub reflect it. The call waits, so a part calls it from a thread of its own, never from the
//! runtime of the socket, and never under the lock of the hub.
//!
//! The job reaches the bodies of the store as well ([`Writing::bodies`]), for an event that names one. A
//! body whose job then fails goes with what else the job wrote, at the end of its group.
//!
//! # A part that decides
//!
//! A part that does what a command does, as the one that carries the work of a session on once its agent wrote
//! the handoff, hands the job of a command ([`Write::decide`]) and is given what it decided. Nothing but the
//! part itself keeps such a job from running twice, since it has no id. Where it starts a session, the
//! folder and the profiles are read before it, on the thread of the part and with no lock held
//! ([`Write::reads_for_launch`]), as the socket has them read before a launch. The job says by which reading it
//! goes ([`Deciding::goes_by`]), and so does that of a command that starts a session after work of its own. What
//! the daemon shows a part is given under the lock of the hub ([`Write::shows`]). A job starts one session: the
//! price of one is held in it, so a second is refused ([`Deciding::places`]).
//!
//! **Such a job can run and come to nothing.** Where steer goes off while it runs it is undone at its first write, as
//! that of a command, and a write of the store can fail. So a part does nothing outside the store that has to go with
//! what the job records before it has the answer, and what the job itself put outside by then, as a file for a start
//! that is to come, it takes back where its append fails. Where the append went well and the store did not keep what
//! was written, as where the group of the job does not commit, nobody takes the file back: whoever finds it at the next
//! start looks for its record in the log first, and does nothing by it where the log does not have that.
//!
//! **Nothing here looks at whose an event of such a job is**, as with [`Write::write`], so the part answers for the
//! actor that it names: a rule or the schedule where it decides by itself, and the person only for what the person
//! asked for, with the tier and the number of unknown events that they gave. A part never makes a yes of the person
//! out of what it read. A job that failed may stand in the log all the same, so the part looks there before it hands
//! one again.
//!
//! # A part that hands an input
//!
//! A part that reads what a harness wrote, as the importer of transcripts reads its transcripts
//! (`import.rs`), hands each input to the adapter of that harness through [`Write::hand`]. The job
//! runs on the writer of the store as the job of a hook does (the module doc of the hub): the
//! adapter reads the input over the tree and what stands open as the writer sees them, with the
//! clock and the source of randomness of the daemon, and the ingest appends what it gave, filed as
//! the events of a hook are filed. What the part adds of its own from what the adapter gave
//! ([`Adding`]), as the importer adds the progress of a part, is made in the same job, after the
//! adapter and before the ingest, and appended in the same batch, so the two are one change of the
//! log. The call waits as a write does, and gives what the adapter gave once the batch is kept.
//!
//! The batch of an input asks only to be written, as the job of a hook asks (`keep.rs`), so a hook
//! in its group waits for no sync of the disk; a batch with no input, as the progress of an import
//! alone, asks for the sync, as the importer writes it before it takes a mark away
//! (`crate::import::importer`, What a refusal marks).
//!
//! What a part hands may start a session, which the writer of shadow mode decides in a pass
//! (`router.rs`, The writer of shadow mode). The part asks for that pass ([`Write::ask_shadow`])
//! once after a run of inputs that were kept, as the importer of transcripts asks once after a tick
//! that handed one or more, and not once for each input: the pass is a job of the hub, to which the
//! next input gives way, and then to the quiet after it, so a pass for each input would cost a
//! dense import about one pass and one quiet for each part.
//!
//! # A part that controls sessions
//!
//! The part that holds the sessions that Hive launched (`launching.rs`) reads their streams through
//! a control of its own, which observes each line itself, so it hands no input. It asks the daemon
//! for the context of an observation, over the tree and what stands open as the projections of the
//! hub hold them ([`Write::observing`]), and hands what the control made of the line
//! ([`Write::take`]), which the ingest appends as it appends what an adapter gave. The line passes the
//! sanitizer of the home before the control reads it, as the input of a hook does ([`Write::reading`],
//! `through.rs`), and the door by which it was read goes with what was made of it. That call returns
//! once the batch is kept and the projections reflect it, so that the next line is observed over it,
//! and the keeper of the session is told that a line was taken only once the store holds it. The
//! part gives the hub the `Serve` that answers the commands of the sessions ([`Write::steered_by`]),
//! as the server of phase 1 answers the other routes of their resource, and what it knows of its
//! launches ([`Write::launched_by`]), by which the hub asks the rules for a hook of a session. And it
//! gives the hub the way by which the answer to a permission goes into its session
//! ([`Write::answers_into`], `inbox/send.rs`).
//!
//! # The pace
//!
//! The jobs of the hub come first. The hub counts each of its jobs that the writer of the store
//! holds, those of the hooks, the commands, the timers, the closes and the writes of the parts,
//! from its hand-off until its answer, with the time of the last hand-off on its clock ([`Flight`],
//! [`Write::flight`]). It counts neither the inputs that the parts hand nor the parts of a body of
//! telemetry (`telemetry.rs`, In parts). What hands such inputs back to back gives way to the jobs
//! of the hub before each one, by one pace ([`Flight::give_way`]): it hands the input only once
//! the writer holds none of those jobs and the hub has handed it none for [`QUIET`], the budget of
//! the answer to a hook, on the clock of the daemon. It waits on the answers of those jobs and on
//! the timer of the daemon's sources, never past a bound of its own, after which it hands the input
//! whatever comes, so that hooks that never pause hold it back and never stop it. The importer of
//! transcripts gives way so before each part of lines (`import.rs`, The pace), and the socket
//! before each part of a body of telemetry. Neither gives way to the other, as neither is counted.

use core::num::NonZeroU32;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hive_adapter::{Cx, Observed, Resume};
use hive_api::contract::command::KEPT_HOURS;
use hive_api::contract::cursor::AnyUuid;
use hive_api::contract::error::ErrorCode;
use hive_api::contract::launch::LaunchBody;
use hive_api::server::read::Views;
use hive_api::server::{Answer, State, refuse};
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::Clock;
use hive_core::event::{Data, EventId, Source};
use hive_core::id::{AgentId, SessionId};
use hive_core::name::HarnessName;
use hive_core::place::Folder;
use hive_core::time::Timestamp;
use hive_orch::inbox::facts::StoreFacts;
use hive_orch::inbox::record::Inbox;
use hive_store::contract::{
    Blobs, Position, Projection, Reader, Store, StoreError, Writer, catch_up,
};
use hive_store::ingest::door::Open;
use hive_store::projections::tasks::Tasks;
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};
use tokio::sync::watch;

use super::defined::moves::Moves;
use super::hub::own::{Facts, Known};
use super::hub::{Hub, NotWritten, Ready, with_the_log_followed, with_the_turn};
use super::inbox::send::HeldSessions;
use super::inbox::sender::Sender;
use super::inbox::serve::Shown;
use super::inbox::unbriefed::NotBriefed;
use super::inbox::uninterrupted::NotInterrupted;
use super::inbox::unresumed::NotResumed;
use super::inbox::unrotated::{GivenBack, NotRotated};
use super::inbox::unstopped::{NotStopped, Still};
use super::live::OwnReader;
use super::parts::Serve;
use super::placing::accepted::Losses;
use super::placing::laid::{self, Laid, Looked, Looks};
use super::placing::launch::{Became, ToPlace};
use super::placing::runs::Runs;
use super::placing::setting;
use super::quiet::Look;
use super::ruled::Launches;
use super::sources::Deadline;
use super::steered::UnderWay;
use super::through::{Appends, JobDoor, LineRead};
use crate::enforce::launch::NoLaunch;
use crate::scheduler::Seams;

/// What a served resource is given with a request: the state of the daemon as the server of phase 1
/// is given it, and the actor of the credential that passed the door, which is `None` for the one
/// route that a code reaches.
#[derive(Clone)]
pub struct Serving<'a> {
    /// The state of the daemon at the request.
    pub state: &'a State<'a>,
    /// The actor of the credential of the request: the actor of a command, which no body names.
    pub actor: Option<&'a Actor>,
    /// Who sent the request, where its route asks (`parts::Serve::asks_sender`). An agent reads the
    /// credential of the person, so on such a route this says whose the request is, and not `actor`.
    ///
    /// What it does not say:
    ///
    /// - A worker inside a session runs in the process of the session, so its request is that of the
    ///   session's own agent, and a verifier that runs there cannot be told from the one who did the work.
    /// - What the person types in a session after `!`, or in a terminal that a session opened, is told as that
    ///   agent's, and what a program sends that the session before `/clear` left running as that of the next.
    /// - The tree held the session when the sender was judged. That of `state` is a later one, so a part takes
    ///   an agent that it does not find there for unknown.
    /// - Between the question and the write the session may end, or its agent be joined to another. Nothing
    ///   asks again: a command to which that matters looks the session up in its job, by the tree of the
    ///   writer.
    pub sender: &'a Sender,
    /// The tasks, as the projections of the hub hold them, to read alone: a command on one is judged in
    /// its job, against what the writer holds.
    pub tasks: &'a Tasks,
    /// Where the projects stood, where the daemon reads the files of the person (`defined/moves.rs`).
    pub moves: Option<Arc<Moves>>,
    /// What the routes of the inbox read beside that state (`inbox/serve.rs`).
    pub inbox: Shown<'a>,
    /// What the command that sets a budget reads beside it (`placing/setting.rs`).
    pub budgets: setting::Shown<'a>,
    /// The lost events of the log, and which of them the person accepted (`placing/accepted.rs`).
    pub losses: &'a Losses,
}

/// What a served resource answers a request with.
pub enum Reply {
    /// An answer whole, such as a read, or a request refused before any write.
    Whole(Answer),
    /// A command, which runs on the writer of the store and is answered `202` once it is kept.
    Command(Command),
    /// Work that reads files, which runs once the lock of the hub is free.
    Aside(Aside),
    /// A command with work before it (the module doc, Work before a command).
    Working(Working),
    /// A read that needs bodies, which the writer of the store alone reads (the module doc, A read of
    /// bodies).
    Reading(Box<dyn Reading>),
}

/// Work that the daemon runs on a thread that may block, once the lock of the hub is free (the
/// module doc, Work beside the lock). It holds what it needs of the views, copied.
pub struct Aside(Box<dyn FnOnce() -> Beside + Send>);

impl Aside {
    /// The work `work`.
    pub fn new(work: impl FnOnce() -> Beside + Send + 'static) -> Self {
        Self(Box::new(work))
    }

    /// Does the work, on the thread that calls it.
    pub(crate) fn work(self) -> Beside {
        (self.0)()
    }
}

impl core::fmt::Debug for Aside {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Aside").finish_non_exhaustive()
    }
}

/// What the work of a resource gives ([`Aside`]).
pub enum Beside {
    /// An answer whole.
    Whole(Answer),
    /// A live stream of the resource's own frames, which is answered `503 busy` where every place of
    /// these streams is held.
    Stream(Box<dyn Frames>),
}

/// The frames of a live stream of a resource (the module doc, Work beside the lock). It is dropped
/// once its client went or its stream ended, on whichever thread that is seen, so its drop does not
/// block.
pub trait Frames: Send + 'static {
    /// What the stream does next. It is called on a thread that may block, once the client took what
    /// came before. A call that panics ends the stream.
    fn next(&mut self) -> Next;

    /// A watch that moves where a stream that waits may have more. It is asked for once, before the
    /// first frame. A stream that waits ends where the sender of its watch is gone.
    fn watch(&self) -> watch::Receiver<u64>;
}

/// What a live stream of a resource does next ([`Frames::next`]). It has no `Debug`, since a frame may
/// hold the words of a conversation, which reach no log.
#[derive(Clone, PartialEq, Eq)]
pub enum Next {
    /// Sends this text, a whole frame with the empty line that ends it.
    Frame(String),
    /// Has nothing to send until its watch moves.
    Wait,
    /// Ends. Its client connects again after the `retry` that it was sent.
    End,
}

/// A read that needs bodies of the store (the module doc, A read of bodies). It holds what it needs of
/// the views, copied.
pub trait Reading: Send {
    /// The next body that the answer needs, each once, or `None` where it has them all.
    fn next(&mut self) -> Option<BodyRef>;

    /// Takes the body that [`Reading::next`] named, or `None` where the store does not give it. It runs
    /// on the thread of the writer, so it keeps what the answer needs of the body and does no more.
    fn took(&mut self, body: BodyRef, bytes: Option<Vec<u8>>);

    /// The answer, once every body was taken. It runs beside the lock.
    fn answer(self: Box<Self>) -> Answer;
}

impl core::fmt::Debug for dyn Reading {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Reading").finish_non_exhaustive()
    }
}

/// The most bodies that one step of a read takes.
pub const STEP_BODIES: usize = 16;

/// The bytes past which a step of a read takes no further body.
pub const STEP_BYTES: usize = 128 * 1024;

/// One step of `reading` on the thread of the writer, and whether the read may need another one. No
/// job of the hub gives way to it.
pub(crate) fn step(reading: &mut dyn Reading, blobs: &dyn Blobs) -> bool {
    let (mut bodies, mut bytes) = (0, 0);
    while bodies < STEP_BODIES && bytes < STEP_BYTES {
        let Some(body) = reading.next() else {
            return false;
        };
        let read = blobs.get(&body).ok();
        bodies += 1;
        bytes += read.as_ref().map_or(0, Vec::len);
        reading.took(body, read);
    }
    true
}

/// The writer of the store, as a job of a command or of a part holds it.
pub trait Writing {
    /// Reads the store as the writer sees it: what the commits and the jobs before this one in its
    /// open group wrote. `read` is called once.
    fn view(&self, read: &mut dyn FnMut(&dyn Reader));

    /// The writer, which appends what passed the door of the job (`through.rs`).
    fn writer(&mut self) -> Appends<'_>;

    /// The bodies of the store, which take what the sanitizer gave ([`Passed`](hive_store::contract::Passed))
    /// and nothing else. `None` in a job that was given none, as one of a test over a writer alone. The job of
    /// a command that needs them always has them ([`Deciding::blobs`]).
    fn bodies(&mut self) -> Option<&mut dyn Blobs> {
        None
    }
}

/// The writer of the store as the job of a command of the inbox holds it: beside the writer, its
/// own copy of the inbox, which the jobs of the hooks ask too (`inbox.rs`), and its bodies.
pub trait Deciding: Writing {
    /// Reads the writer's own copy of the inbox, with what the jobs before this one wrote.
    /// `read` is called once.
    ///
    /// # Errors
    ///
    /// The error of the store where the copy did not catch up, and `read` is then not called.
    fn inbox(&mut self, read: &mut dyn FnMut(&Inbox)) -> Result<(), StoreError>;

    /// Reads the writer's own copy of the runs and of what the log tells of the budgets, as
    /// [`Deciding::inbox`] reads that of the inbox. A job of no hub has none.
    ///
    /// # Errors
    ///
    /// The error of the store where the copy did not catch up, or there is none. `read` is then not called.
    fn runs(&mut self, _read: &mut dyn FnMut(Runs<'_>)) -> Result<(), StoreError> {
        Err(StoreError::new("a job of no hub knows no budget"))
    }

    /// The bodies of the store.
    fn blobs(&mut self) -> &mut dyn Blobs;

    /// Places the launch `asked` by the router and holds its price until it spends (`placing/launch.rs`). A
    /// job starts one session, so once it has a place every other launch is refused in words. The job writes the
    /// events of the answer. Where it then refuses the launch, the hub gives back what is held. Where it is not
    /// kept, that stays until the log says that it has no such launch.
    ///
    /// A job of no hub places nothing.
    ///
    /// # Errors
    ///
    /// Where the writer's own view does not read, or an event cannot be made. Nothing is held then.
    fn places(&mut self, _asked: &ToPlace) -> Result<Became, StoreError> {
        let words = "Hive launched nothing, since no router is here that could place it.";
        Ok(Became::refused(NoLaunch::saying(words.to_owned())))
    }

    /// What was found before the job in the folder and on the profiles of the launch (`placing/laid.rs`), or
    /// `None` where nobody looked, or not in time.
    fn looked(&self) -> Option<&Looked> {
        None
    }

    /// Has [`Self::places`] and [`Self::looked`] go by `laid` from here on, which the work before the job read for
    /// its launch (the module doc, A part that decides). A job of no hub places nothing.
    fn goes_by(&mut self, laid: Arc<Laid>) {
        let _ = laid;
    }
}

/// How a job reads the store as the writer sees it (`keep.rs`, `Keeper::own_view`).
pub(crate) type Viewing<S> = fn(&S, &mut dyn FnMut(&dyn Reader));

/// The writer of the store of a hub and its own view, as a job of the hub is given them.
pub(crate) struct On<'a, S> {
    /// The writer.
    pub(crate) writer: &'a mut S,
    /// How the writer's own view is read (`keep.rs`, `Keeper::own_view`).
    pub(crate) view: Viewing<S>,
    /// The door of the job.
    pub(crate) through: &'a JobDoor,
}

impl<S: Store> Writing for On<'_, S> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        (self.view)(self.writer, read);
    }

    fn writer(&mut self) -> Appends<'_> {
        Appends::new(self.writer, self.through)
    }

    fn bodies(&mut self) -> Option<&mut dyn Blobs> {
        Some(self.writer)
    }
}

/// A writer and a reader of one store as a job holds them, for a test that runs the jobs of a part
/// without a hub. A test under `tests/` is built against the crate as it ships, where nothing of
/// `cfg(test)` stands, so this is a type of the crate. Its parameter keeps it out of a build that
/// uses it nowhere, and no code of the daemon names it, which a test holds (`through/tests.rs`), since
/// its texts pass the door unchecked.
pub struct OverStore<'a, R> {
    writer: Over<'a>,
    reader: R,
}

/// What the job of such a test writes to.
enum Over<'a> {
    /// A writer alone, which holds no bodies.
    Writer(&'a mut dyn Writer),
    /// A store.
    Store(&'a mut dyn Holds),
}

/// A writer that holds bodies.
trait Holds: Writer + Blobs {}

impl<S: Writer + Blobs> Holds for S {}

impl<'a, R: Reader> OverStore<'a, R> {
    /// A job writes to `writer`, and sees what `reader` reads: the two are of one store. The job
    /// reaches no bodies.
    pub fn new(writer: &'a mut dyn Writer, reader: R) -> Self {
        Self {
            writer: Over::Writer(writer),
            reader,
        }
    }

    /// The same for a job that puts bodies, which `store` holds.
    pub fn with_bodies<S: Writer + Blobs>(store: &'a mut S, reader: R) -> Self {
        Self {
            writer: Over::Store(store),
            reader,
        }
    }
}

impl<R: Reader> Writing for OverStore<'_, R> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        read(&self.reader);
    }

    fn writer(&mut self) -> Appends<'_> {
        let writer: &mut dyn Writer = match &mut self.writer {
            Over::Writer(writer) => &mut **writer,
            Over::Store(store) => &mut **store,
        };
        Appends::new(writer, &Open)
    }

    fn bodies(&mut self) -> Option<&mut dyn Blobs> {
        match &mut self.writer {
            Over::Writer(_) => None,
            Over::Store(store) => Some(&mut **store),
        }
    }
}

/// What the job of a command decided.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Decided {
    /// The event that records the command, at its position in the log: the event that the job
    /// wrote, or the one that stood already where what the command asks repeats it, and the job
    /// wrote nothing.
    Recorded {
        /// The event.
        event: EventId,
        /// Its position in the log.
        at: Position,
    },
    /// A check refused the command before any write of it: it is answered with this answer, the route's
    /// own `422 command_refused`. What a budget that refused a launch became may be written (the module doc).
    Refused(Answer),
}

/// The job of a command: it checks what the command asks and writes the event that records it.
pub type Job = Box<dyn FnOnce(&mut dyn Deciding) -> Result<Decided, StoreError> + Send>;

/// A command, as a route of a served resource gives it: its job, and its answer to its id sent
/// again with another path or body.
pub struct Command {
    pub(crate) job: Job,
    pub(crate) conflict: Answer,
    /// Whether it was refused before any job, so that its job writes nothing.
    pub(crate) refused: bool,
    /// What its answer says beside that of every command ([`Self::saying`]).
    pub(crate) says: Members,
}

/// The members that stand in the answer to a command beside those of every command.
pub(crate) type Members = Map<String, Value>;

impl Command {
    /// The command whose job is `job`, and whose id sent again with another path or body is
    /// answered with `conflict`: the route's own `409 command_conflict`.
    pub fn new(
        job: impl FnOnce(&mut dyn Writing) -> Result<Decided, StoreError> + Send + 'static,
        conflict: Answer,
    ) -> Self {
        Self::deciding(|deciding| job(deciding), conflict)
    }

    /// The command whose work gave this (the module doc, Work before a command). One that the work refused
    /// writes nothing, and its answer is kept under its id.
    pub(crate) fn worked(gave: Result<Job, Answer>, conflict: Answer) -> Self {
        let job = gave.unwrap_or_else(|refused| Box::new(move |_| Ok(Decided::Refused(refused))));
        Self {
            job,
            conflict,
            refused: false,
            says: Members::new(),
        }
    }

    /// As [`Command::new`], for a job that is judged against the writer's own copy of the inbox
    /// ([`Deciding`]).
    pub fn deciding(
        job: impl FnOnce(&mut dyn Deciding) -> Result<Decided, StoreError> + Send + 'static,
        conflict: Answer,
    ) -> Self {
        Self {
            job: Box::new(job),
            conflict,
            refused: false,
            says: Members::new(),
        }
    }

    /// The command, in whose answer `says` stands beside what every command is answered with, once it is
    /// recorded. It is kept with the command, so the same id again is answered as the first was, whatever holds by
    /// then.
    pub(crate) fn saying(self, says: Members) -> Self {
        Self { says, ..self }
    }

    /// A command that its route refuses at once with `answer`. What came of it before is asked first
    /// (`once.rs`, The same command after a restart).
    pub(crate) fn refused(answer: Answer, conflict: Answer) -> Self {
        Self {
            refused: true,
            ..Self::new(move |_| Ok(Decided::Refused(answer)), conflict)
        }
    }
}

/// Judges a command once more, and gives the answer that refuses it where it does not pass any more (the module
/// doc, Work before a command). It asks the system and the hub, so it is asked with no lock held.
pub type Judges<'a> = &'a dyn Fn() -> Result<(), Answer>;

/// The work before a command: it gives the job of the command, or the answer that refuses it.
pub(crate) type Work = Box<dyn FnOnce() -> Result<Job, Answer> + Send>;

/// Where the door leaves its judgement for work that acts. Until it did, every command is refused.
#[derive(Clone, Default)]
pub(crate) struct Judged(Arc<Mutex<Option<Judgement>>>);

/// The judgement of the door, as [`Judges`] gives it.
type Judgement = Box<dyn Fn() -> Result<(), Answer> + Send>;

impl Judged {
    /// Leaves the judgement here.
    pub(crate) fn by(&self, judges: impl Fn() -> Result<(), Answer> + Send + 'static) {
        *self.held() = Some(Box::new(judges));
    }

    /// Asks for it.
    fn asks(&self) -> Result<(), Answer> {
        match self.held().as_ref() {
            Some(judges) => judges(),
            None => Err(refuse(ErrorCode::Internal)),
        }
    }

    fn held(&self) -> MutexGuard<'_, Option<Judgement>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A command with work before it, as a route of a served resource gives it (the module doc, Work before
/// a command).
pub struct Working {
    pub(crate) work: Work,
    /// What work that acts asks.
    pub(crate) judged: Judged,
    pub(crate) conflict: Answer,
}

impl Working {
    /// The command whose job `work` gives, or the answer that refuses it. Its id sent again with another
    /// path or body is answered with `conflict`, as that of a [`Command`] is.
    pub fn new(
        work: impl FnOnce() -> Result<Job, Answer> + Send + 'static,
        conflict: Answer,
    ) -> Self {
        Self::acting(move |_| work(), conflict)
    }

    /// The same for work that changes what holds by itself. It asks what it is given right before it does, and
    /// does nothing where that refuses.
    pub fn acting(
        work: impl FnOnce(Judges<'_>) -> Result<Job, Answer> + Send + 'static,
        conflict: Answer,
    ) -> Self {
        let judged = Judged::default();
        let asked = judged.clone();
        Self {
            work: Box::new(move || work(&|| asked.asks())),
            judged,
            conflict,
        }
    }
}

/// What a command sent that is under way, and the watch that ends with it.
type First = (Sent, watch::Receiver<()>);

/// The commands whose work runs or waits, each by its id with what it sent. The watch of each ends with it.
#[derive(Clone, Default)]
pub(crate) struct Underway(Arc<Mutex<HashMap<AnyUuid, First>>>);

/// What is under way by the id of a command.
pub(crate) enum Earlier {
    /// The same command: its watch ends with it.
    Same(watch::Receiver<()>),
    /// One with another path or body.
    Other,
}

/// The place of one command among those under way, given back at its drop.
pub(crate) struct Under {
    of: Underway,
    id: AnyUuid,
    /// Its end is what those wait for that sent the same command. It goes after the entry.
    _ends: watch::Sender<()>,
}

impl Underway {
    fn held(&self) -> MutexGuard<'_, HashMap<AnyUuid, First>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is under way by `id`, for a command that sent `sent`.
    pub(crate) fn knows(&self, id: AnyUuid, sent: Sent) -> Option<Earlier> {
        earlier_by(&self.held(), id, sent)
    }

    /// Begins the command `id`, which sent `sent`: it is under way until this is dropped.
    pub(crate) fn begin(&self, id: AnyUuid, sent: Sent) -> Result<Under, Earlier> {
        let mut under_way = self.held();
        if let Some(earlier) = earlier_by(&under_way, id, sent) {
            return Err(earlier);
        }
        let (ends, ended) = watch::channel(());
        under_way.insert(id, (sent, ended));
        Ok(Under {
            of: self.clone(),
            id,
            _ends: ends,
        })
    }

    /// Waits until no command is under way, within `grace`.
    pub(crate) async fn empty(&self, grace: &mut Deadline) {
        let any = || self.held().values().next().map(|(_, ends)| ends.clone());
        let ended = async {
            while let Some(mut one) = any() {
                while one.changed().await.is_ok() {}
            }
        };
        tokio::select! {
            biased;
            () = ended => (),
            () = grace => (),
        }
    }
}

/// What of `under_way` stands by `id`, for a command that sent `sent`.
fn earlier_by(under_way: &HashMap<AnyUuid, First>, id: AnyUuid, sent: Sent) -> Option<Earlier> {
    let (first, ends) = under_way.get(&id)?;
    Some(match *first == sent {
        true => Earlier::Same(ends.clone()),
        false => Earlier::Other,
    })
}

impl Drop for Under {
    fn drop(&mut self) {
        self.of.held().remove(&self.id);
    }
}

/// The writer's own copy of a projection that a command is checked against: it follows the
/// writer's own view ([`Writing::view`]) in each job that reads it, so that it holds what the jobs
/// before that job wrote, in their group too. Where the store fails, the copy starts again from the
/// beginning of the log at its next catch up, and where a group was rolled back, the position it
/// reached names a change that the store no longer holds, and the catch up builds it again from the
/// log (`hive_store::contract::catch_up`).
#[derive(Default)]
pub struct Own<P> {
    projection: P,
    at: Option<Position>,
}

impl<P: Projection + Default> Own<P> {
    /// The copy, caught up through the writer's own view.
    ///
    /// # Errors
    ///
    /// The error of the store where it fails, after which the copy stands reset.
    pub fn caught_up(&mut self, writing: &dyn Writing) -> Result<&P, StoreError> {
        let mut caught = Ok(None);
        let (projection, at) = (&mut self.projection, self.at);
        writing.view(&mut |reader| caught = catch_up(projection, reader, at.as_ref()));
        match caught {
            Ok(reached) => {
                self.at = reached;
                Ok(&self.projection)
            }
            Err(error) => {
                *self = Self::default();
                Err(error)
            }
        }
    }
}

/// What a command was answered with, kept by its id for [`KEPT_HOURS`] (the module doc).
#[derive(Default)]
pub(crate) struct Ledger {
    kept: HashMap<AnyUuid, Kept>,
    order: VecDeque<(Timestamp, AnyUuid)>,
}

/// One command of the ledger: the digest of its path and body, what it decided, and when it was
/// handed.
struct Kept {
    sent: Sent,
    decided: Decided,
    says: Members,
    at: Timestamp,
}

/// What a command sent, as the ledger keeps it (the module doc): the SHA-256 of its path, a line
/// feed and its body, which tells the same command from another and gives nothing of the body back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Sent([u8; 32]);

impl Sent {
    /// The digest of the command sent to `path` with `body`, taken of both in place.
    pub(crate) fn of(path: &str, body: &[u8]) -> Self {
        let mut digest = Sha256::new();
        digest.update(path.as_bytes());
        digest.update(b"\n");
        digest.update(body);
        Self(digest.finalize().into())
    }

    /// The bytes of the digest.
    pub(crate) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// What the ledger knows of a command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Found {
    /// Nothing: its job runs.
    New,
    /// The same command came before, and decided this, and its answer says this beside that.
    Again(Decided, Members),
    /// Its id came before with another path or body.
    Conflict,
}

/// How long the ledger keeps a command, in milliseconds.
fn kept_millis() -> u64 {
    u64::from(KEPT_HOURS) * 3_600_000
}

impl Ledger {
    /// What the ledger knows of the command `id`, which sent `sent` at `at`, once it forgot each
    /// command handed [`KEPT_HOURS`] or more before `at`.
    pub(crate) fn find(&mut self, id: AnyUuid, sent: Sent, at: Timestamp) -> Found {
        while let Some(&(handed, first)) = self.order.front() {
            if at
                .since(handed)
                .is_none_or(|passed| passed.as_millis() < kept_millis())
            {
                break;
            }
            self.order.pop_front();
            if self.kept.get(&first).is_some_and(|kept| kept.at == handed) {
                self.kept.remove(&first);
            }
        }
        match self.kept.get(&id) {
            None => Found::New,
            Some(kept) if kept.sent == sent => {
                Found::Again(kept.decided.clone(), kept.says.clone())
            }
            Some(_) => Found::Conflict,
        }
    }

    /// Keeps what the command `id`, which sent `sent` and was handed at `at`, decided, and what its answer says
    /// beside that.
    pub(crate) fn keep(
        &mut self,
        id: AnyUuid,
        sent: Sent,
        (decided, says): (Decided, Members),
        at: Timestamp,
    ) {
        let kept = Kept {
            sent,
            decided,
            says,
            at,
        };
        self.kept.insert(id, kept);
        self.order.push_back((at, id));
    }

    /// Forgets the command `id` handed at `at`, whose write was not kept.
    pub(crate) fn forget(&mut self, id: AnyUuid, at: Timestamp) {
        if self.kept.get(&id).is_some_and(|kept| kept.at == at) {
            self.kept.remove(&id);
        }
    }
}

/// What looks at what the daemon shows, for [`Write::shows`]: at the views, and at the facts and the inbox
/// beside them.
pub type Sees<'l> = dyn FnMut(&dyn Views, &StoreFacts<'_>, &Inbox) + 'l;

/// What puts the seams of a part over those of the jobs, for [`Write::jobs_ask`].
pub type OverSeams<'l> = dyn FnMut(Arc<dyn Seams>) -> Arc<dyn Seams> + 'l;

/// The job of a part on the writer of the store.
pub type PartJob = Box<dyn FnOnce(&mut dyn Writing) -> Result<(), StoreError> + Send>;

/// The writer of the store, as a part of the daemon reaches it (the module doc, A part that
/// writes).
pub trait Write: Send + Sync {
    /// Runs `job` on the writer of the store, and returns once what it wrote is kept and the
    /// projections of the hub reflect it.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept: the error of the job or of the store, a keeper that takes no
    /// job, or a job that panicked.
    fn write(&self, job: PartJob) -> Result<(), NotWritten>;

    /// Runs `job` on the writer of the store as the job of a command runs (the module doc, A part that
    /// decides), and returns what it decided, once what it wrote is kept and the projections of the hub reflect
    /// it. Where steer is off by then it does not run, and where steer goes off while it runs it is undone at its
    /// first write. The answer says so, and a part does nothing outside the store before that answer that has to go
    /// with the record, but for a file that the job takes back itself. A writer that serves no hub runs nothing and says
    /// so.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept: the error of the job or of the store, a keeper that takes no
    /// job, or a job that panicked.
    fn decide(&self, job: Job) -> Result<Decided, NotWritten> {
        let _ = job;
        Err(NotWritten::Lost)
    }

    /// Reads for the launch that `launch` asks for what its job goes by ([`Deciding::goes_by`]), and waits for it
    /// no longer than the socket does (`placing/laid.rs`). `None` where the hub has no router, and from a writer
    /// that serves no hub.
    fn reads_for_launch(&self, launch: &LaunchBody) -> Option<Arc<Laid>> {
        let _ = launch;
        None
    }

    /// How many events of the log are lost that something waits for, as the installation says it. `None` from a
    /// writer that serves no hub. It is there for what the part says and for what it leaves alone. The number in a
    /// launch is the yes of the person, so it is the one that they gave and never this one.
    fn unknown_events(&self) -> Option<NonZeroU32> {
        None
    }

    /// Runs `look` with what the daemon shows now, as a route is given it. It holds the lock of the hub meanwhile,
    /// so `look` copies what it needs and does nothing else. Where it asks for what is folded, that is read with the
    /// hub free and `look` runs again (`hub/fold/ready.rs`): what the last run copied stands, and no run adds to
    /// what one before it left. It runs nine times at most, and comes to more than two or three only where the log
    /// grows under each look. What is still missing in the last run is read by that run itself, so the lock of the hub
    /// waits for the store then. A writer that serves no hub does not run it.
    fn shows(&self, look: &mut Sees<'_>) {
        let _ = look;
    }

    /// Has the asks of the jobs go to what `over` makes of the seams that they go to now, from the next look of the
    /// scheduler on. It is called with the lock of the hub held. A writer that serves no hub has no scheduler.
    fn jobs_ask(&self, over: &mut OverSeams<'_>) {
        let _ = over;
    }

    /// Hands `handing` to the adapter of its harness on the writer of the store, as the job of a
    /// hook hands its input (the module doc, A part that hands an input), and returns what the
    /// adapter gave once the batch is kept and the projections of the hub reflect it.
    ///
    /// # Errors
    ///
    /// Why the batch is not kept: no adapter of the daemon reads the harness, the adapter did not
    /// take the input, what the part adds or the ingest failed, the error of the store, a keeper
    /// that takes no job, or a job that panicked.
    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten>;

    /// Whether `lines`, the next ones of a file, were left for later before
    /// ([`NotWritten::is_taken_later`]) and would be left again: a part looks here before it gives way for
    /// them. A writer that serves no hub leaves nothing.
    fn leaves(&self, lines: &[u8]) -> bool {
        let _ = lines;
        false
    }

    /// Whether something that the last look of the importer left for later ([`Write::looked`]) would be taken now.
    /// It waits for the disk where an answer may come at once, for `within` at most. A writer that serves no hub
    /// leaves nothing.
    fn takes_soon(&self, within: Duration) -> bool {
        let _ = within;
        false
    }

    /// Takes `observed`, what the control of a part made of one line of a session of `harness`
    /// (the module doc, A part that controls sessions), and returns once the batch is kept and the
    /// projections of the hub reflect it. `read` is how [`Write::reading`] read the line; without it the
    /// events pass the door as those of the hub's own jobs. A writer that serves no hub keeps nothing and
    /// says so.
    ///
    /// # Errors
    ///
    /// Why the batch is not kept: the ingest failed, the error of the store, a keeper that takes no
    /// job, or a job that panicked.
    fn take(
        &self,
        harness: &HarnessName,
        observed: Observed,
        read: Option<LineRead>,
    ) -> Result<(), NotWritten> {
        let _ = (harness, observed, read);
        Err(NotWritten::Lost)
    }

    /// What `observe` says of `line`, a line of a stream of a part, in that context: of the line as the
    /// sanitizer of the home leaves it (`through.rs`). `None` from a writer that serves no hub.
    fn reading(
        &self,
        line: &[u8],
        observe: &mut dyn FnMut(&Cx<'_>, &[u8]) -> Observed,
    ) -> Option<(Observed, LineRead)> {
        let _ = (line, observe);
        None
    }

    /// The text `text` of such a line as the log of the daemon may name it: with no value that the
    /// sanitizer knows, and empty where it is withheld. A writer that serves no hub gives none of it.
    fn masked(&self, text: &str) -> String {
        let _ = text;
        String::new()
    }

    /// Runs `observe` once with the context in which the daemon observes now (the module doc, A
    /// part that controls sessions). It holds the lock of the projections of the hub meanwhile, so
    /// `observe` calls nothing of the hub. A writer that serves no hub does not run it.
    fn observing(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let _ = observe;
    }

    /// Gives the hub what answers the commands of the sessions
    /// (those of `hive_api::contract::launch::COMMANDS` but `MESSAGE`). A writer that serves no hub
    /// drops it.
    fn steered_by(&self, commands: Box<dyn Serve>) {
        let _ = commands;
    }

    /// Gives the hub what looks at the folder and the profiles of a launch before its job (`placing/laid.rs`). A
    /// writer that serves no hub drops it.
    fn looked_at_by(&self, looks: Arc<dyn Looks>) {
        let _ = looks;
    }

    /// Tells the hub what the part knows of the sessions that this home launched (`ruled.rs`), in
    /// place of what it was told before. A writer that serves no hub drops it.
    fn launched_by(&self, launches: Arc<dyn Launches>) {
        let _ = launches;
    }

    /// Gives the hub what takes the answers to the permissions that the launched sessions ask for
    /// (`inbox/send.rs`), in place of what it was given before. A writer that serves no hub drops it.
    fn answers_into(&self, sessions: Arc<dyn HeldSessions>) {
        let _ = sessions;
    }

    /// Whether the answer that the event `record` records may go into its session still
    /// ([`Hub::gives_still`]). It waits for the writer. `None` where nothing tells, as of a writer that
    /// serves no hub.
    fn gives_still(&self, record: EventId) -> Option<bool> {
        let _ = record;
        None
    }

    /// What the hub holds of `session`, and what the log holds of it, for whoever goes on with it
    /// ([`super::hub::own`]). It waits for the writer. `None` where the log holds no start of it, and of a writer
    /// that serves no hub.
    fn stands(&self, session: SessionId) -> Option<(Facts, Known)> {
        let _ = session;
        None
    }

    /// Says that a stop of the person was not carried out, and what the part found of the harness
    /// (`inbox/unstopped.rs`): the end of the session is taken back where the harness runs, and the person has an
    /// item about it. `still` is asked once more in the job, on the thread of the writer, whether that holds, and
    /// where it does not nothing is written. A writer that serves no hub keeps nothing.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    fn not_stopped(&self, told: NotStopped, still: Still) -> Result<(), NotWritten> {
        let _ = (told, still);
        Ok(())
    }

    /// Takes away each item about a stop of `session`, a session of `agent`, that waits, once `cause` settled what
    /// became of it. A writer that serves no hub keeps nothing.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    fn stop_over(
        &self,
        session: SessionId,
        agent: AgentId,
        cause: EventId,
    ) -> Result<(), NotWritten> {
        let _ = (session, agent, cause);
        Ok(())
    }

    /// Says that an interrupt of the person did not reach its session, or that nobody knows whether it did
    /// (`inbox/uninterrupted.rs`), and the person has an item about it. A writer that serves no hub keeps nothing.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    fn not_interrupted(&self, told: NotInterrupted) -> Result<(), NotWritten> {
        let _ = told;
        Ok(())
    }

    /// Says that a session which Hive launched never had its brief, since the daemon ended first, and that Hive ended it
    /// (`inbox/unbriefed.rs`), and the person has an item about it. A writer that serves no hub keeps nothing.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    fn not_briefed(&self, told: NotBriefed) -> Result<(), NotWritten> {
        let _ = told;
        Ok(())
    }

    /// Says that Hive did not go on with a session, though the log holds the record that it does (`inbox/unresumed.rs`),
    /// and the person has an item about it. A writer that serves no hub keeps nothing.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    fn not_resumed(&self, told: NotResumed) -> Result<(), NotWritten> {
        let _ = told;
        Ok(())
    }

    /// Says that a rotation of the person was let go after its command was answered (`inbox/unrotated.rs`), and the person
    /// has an item about it, with the words that they gave for the next session. A writer that serves no hub keeps nothing
    /// and says so, since whoever asks drops the words behind it. It gives whether the item has them.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept, that nobody can say now what the words hold, and that steer is off, while which no item
    /// is raised.
    fn not_rotated(&self, told: NotRotated) -> Result<GivenBack, NotWritten> {
        let _ = told;
        Err(NotWritten::Lost)
    }

    /// Takes away each item about an interrupt of `session`, a session of `agent`, that waits, once `cause` records a
    /// later one that reached it. A writer that serves no hub keeps nothing.
    ///
    /// # Errors
    ///
    /// Why what it wrote is not kept.
    fn interrupt_over(
        &self,
        session: SessionId,
        agent: AgentId,
        cause: EventId,
    ) -> Result<(), NotWritten> {
        let _ = (session, agent, cause);
        Ok(())
    }

    /// Whether steer is on in this daemon, and the person did not turn it off. A writer that serves no hub
    /// steers nothing.
    fn steers(&self) -> bool {
        false
    }

    /// The guard of one act by steer toward the session `session` ([`Withdrawn::acts`]), and `None` where steer is off.
    fn acts(&self, session: SessionId) -> Option<UnderWay> {
        let _ = session;
        None
    }

    /// A reader of the log of its own, for a part that reads it later than at its start
    /// ([`parts::Log`](super::parts::Log) is lent for the start alone).
    ///
    /// # Errors
    ///
    /// Where the store gives none, and of a writer that serves no hub.
    fn reader(&self) -> std::io::Result<Box<dyn Reader>> {
        Err(std::io::Error::other("this writer reads no log"))
    }

    /// Asks for a pass of the writer of shadow mode, once after a run of inputs that the part
    /// handed and that were kept (the module doc, A part that hands an input).
    fn ask_shadow(&self);

    /// The jobs of the hub that the writer holds, to which a part that hands its inputs back to
    /// back gives way (the module doc, The pace).
    fn flight(&self) -> Arc<Flight>;

    /// Tells the hub what a look of the importer of transcripts found, so that a session whose
    /// transcripts stay quiet ends `lost` (`quiet.rs`). It writes nothing. A writer that serves no
    /// hub, as the double of a test of another part, takes the look and drops it.
    fn looked(&self, look: Look) {
        let _ = look;
    }

    /// Tells the hub whether the importer of transcripts of `harness` runs, so that no session that
    /// nothing sees ends before its first whole look (`unseen.rs`, The first looks). It writes
    /// nothing. A writer that serves no hub drops it.
    fn importing(&self, harness: &str, runs: bool) {
        let _ = (harness, runs);
    }
}

/// An input that a part hands the adapter of a harness ([`Write::hand`]).
pub struct Handing {
    /// The harness, by the name under which the adapters of the daemon know it.
    pub harness: String,
    /// The source of the input.
    pub source: Source,
    /// The input.
    pub bytes: Vec<u8>,
    /// The folder of the file out of which the part read the input, as a transcript: a folder that the
    /// input names is asked of the file system beside it alone (`Resolve::resolve_named`), since whoever
    /// may write the file wrote it. `None` for what a session says that runs on this node, whose
    /// folder is asked for as it is, as that of a hook.
    pub file: Option<Folder>,
    /// The resume of the input before it, where the adapter goes on from one.
    pub resume: Option<Resume>,
    /// What the part adds to the batch from what the adapter gave.
    pub adding: Adding,
}

/// What a part adds to the batch of an input that it hands, from what the adapter gave: the data
/// of events of Hive's own, each appended from the source `hive` after the events of the adapter,
/// under a made id, at the time of the job, in no run and with no actor. It is called once, on
/// the writer of the store, and its error drops the batch.
pub type Adding = Box<dyn FnOnce(&Observed) -> Result<Vec<Data>, StoreError> + Send>;

/// The jobs of the hub that the writer of the store holds, each from its hand-off until its answer,
/// and the time of the last hand-off (the module doc, The pace). A part watches
/// it ([`Flight::watch`]) to give way to those jobs.
#[derive(Debug)]
pub struct Flight(watch::Sender<Aloft>);

/// What a [`Flight`] holds at one time.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Aloft {
    /// The jobs of the hub that the writer holds.
    pub jobs: usize,
    /// When the hub last handed one to the writer, on the clock of the hub, or `None` before the
    /// first.
    pub last: Option<Timestamp>,
}

impl Default for Flight {
    fn default() -> Self {
        Self(watch::Sender::new(Aloft::default()))
    }
}

impl Flight {
    /// Counts one job more, handed at `at`, until the guard that it gives goes: once the job is
    /// answered, or once the keeper drops it unanswered.
    pub fn flying(self: &Arc<Self>, at: Timestamp) -> Flying {
        self.0.send_modify(|aloft| {
            aloft.jobs += 1;
            aloft.last = Some(aloft.last.map_or(at, |last| last.max(at)));
        });
        Flying(Arc::clone(self))
    }

    /// A watch of what it holds, woken at each change.
    pub fn watch(&self) -> watch::Receiver<Aloft> {
        self.0.subscribe()
    }

    /// How many watches of it stand: the parts that look at it now.
    pub fn watching(&self) -> usize {
        self.0.receiver_count()
    }

    /// Wakes each watch, so that a part that gives way looks again at what else it waits for, as
    /// the stop of the daemon.
    pub fn wake(&self) {
        self.0.send_modify(|_| {});
    }
}

/// One job of the hub that the writer holds ([`Flight::flying`]).
#[derive(Debug)]
pub struct Flying(Arc<Flight>);

impl Drop for Flying {
    fn drop(&mut self) {
        self.0
            .0
            .send_modify(|aloft| aloft.jobs = aloft.jobs.saturating_sub(1));
    }
}

/// How long the hub must have handed no job to the writer before a part that gives way hands its
/// next input (the module doc, The pace): the budget of the answer to a hook (block B12).
pub const QUIET: Duration = Duration::from_millis(50);

impl Flight {
    /// Whether a part that gives way ([`Flight::give_way`]) waits at `now`.
    pub fn holds(&self, now: Timestamp) -> bool {
        waits(&self.0.borrow(), now) != Waits::Nothing
    }

    /// Gives way to the jobs of the hub (the module doc, The pace): returns once the writer holds
    /// none of them and the hub has handed it none for [`QUIET`] on `clock`, once `most` has
    /// passed, or once `stops` says so, which it asks at each look; [`Flight::wake`] makes it look
    /// again. It waits on the answers of those jobs, on its watch, and on the rest of the quiet, on
    /// the timer of the daemon's sources, so it runs on a runtime whose time is enabled.
    pub async fn give_way(
        &self,
        clock: &dyn Clock,
        most: &mut Deadline,
        stops: &(dyn Fn() -> bool + Sync),
    ) {
        let mut watch = self.watch();
        loop {
            // What the watch holds is marked as read before the stop is asked, so that a stop that
            // begins between the two wakes the wait below and is found at the next look.
            let aloft = *watch.borrow_and_update();
            if stops() {
                return;
            }
            let looked = match waits(&aloft, clock.now()) {
                Waits::Nothing => return,
                Waits::Answers => None,
                Waits::Quiet(rest) => Some(rest),
            };
            // The rest of the quiet, on the timer; the answers of the jobs, on the watch.
            let looked = async {
                match looked {
                    Some(rest) => Deadline::after(rest).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                changed = watch.changed() => {
                    if changed.is_err() {
                        return;
                    }
                }
                () = looked => {}
                () = &mut *most => return,
            }
        }
    }
}

/// What a part that gives way waits for (the module doc, The pace).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Waits {
    /// Nothing: the writer holds no job of the hub, and the hub has handed it none for [`QUIET`],
    /// or none ever, or its last one later than now, as a clock set back gives.
    Nothing,
    /// The answers of the jobs of the hub that the writer holds.
    Answers,
    /// The rest of the quiet after the last job that the hub handed.
    Quiet(Duration),
}

/// What a part that gives way waits for at `now`, where the jobs of the hub stand as `aloft` says.
fn waits(aloft: &Aloft, now: Timestamp) -> Waits {
    if aloft.jobs > 0 {
        return Waits::Answers;
    }
    let Some(since) = aloft.last.and_then(|last| now.since(last)) else {
        return Waits::Nothing;
    };
    QUIET
        .checked_sub(Duration::from_millis(u64::from(since)))
        .filter(|rest| !rest.is_zero())
        .map_or(Waits::Nothing, Waits::Quiet)
}

/// The writer of the store through the hub that holds it: the [`Write`] of the parts.
pub struct Through<S: Store>(pub Arc<Mutex<Hub<S>>>);

impl<S> Write for Through<S>
where
    S: OwnReader + Send,
    S::Reader: Send + Sync + 'static,
{
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let waiting = with_the_turn(&self.0, |_| false, |hub| hub.write(job))?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn decide(&self, job: Job) -> Result<Decided, NotWritten> {
        let waiting = with_the_turn(&self.0, |_| false, |hub| hub.decide(job))?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::decided)
    }

    fn reads_for_launch(&self, launch: &LaunchBody) -> Option<Arc<Laid>> {
        let ahead = with_the_turn(&self.0, |_| true, |hub| hub.reads_for_launch(launch))?;
        Some(laid::read_here(ahead))
    }

    fn unknown_events(&self) -> Option<NonZeroU32> {
        with_the_turn(&self.0, |_| false, |hub| hub.unknown_events())
    }

    fn shows(&self, look: &mut Sees<'_>) {
        let mut ready = Ready::default();
        while let Err(wanted) = with_the_turn(&self.0, |_| true, |hub| hub.shows(ready, look)) {
            ready = wanted.read();
        }
    }

    fn jobs_ask(&self, over: &mut OverSeams<'_>) {
        with_the_turn(&self.0, |_| false, |hub| hub.jobs_ask(over));
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        // The sanitizer reads the part with no lock held and off the writer, behind which a hook waits.
        let doors = with_the_turn(&self.0, |_| false, |hub| hub.doors());
        let reading = doors.read(&handing.bytes);
        let (waiting, gave) = with_the_turn(&self.0, |_| false, |hub| hub.hand(handing, reading))?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)?;
        let observed = gave.lock().unwrap_or_else(PoisonError::into_inner).take();
        observed.ok_or(NotWritten::Lost)
    }

    fn leaves(&self, lines: &[u8]) -> bool {
        let leaving = with_the_turn(&self.0, |_| false, |hub| hub.leaving());
        leaving.is_some_and(|leaving| leaving.leaves(lines))
    }

    fn takes_soon(&self, within: Duration) -> bool {
        let leaving = with_the_turn(&self.0, |_| false, |hub| hub.leaving());
        leaving.is_some_and(|leaving| leaving.takes_soon(within))
    }

    fn ask_shadow(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ask_shadow();
    }

    fn flight(&self) -> Arc<Flight> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .flight()
    }

    fn take(
        &self,
        harness: &HarnessName,
        observed: Observed,
        read: Option<LineRead>,
    ) -> Result<(), NotWritten> {
        let waiting = with_the_turn(&self.0, |_| false, |hub| hub.take(harness, observed, read))?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn reading(
        &self,
        line: &[u8],
        observe: &mut dyn FnMut(&Cx<'_>, &[u8]) -> Observed,
    ) -> Option<(Observed, LineRead)> {
        // The sanitizer reads the line with no lock held, as it reads the input of a hook.
        let (doors, now) =
            with_the_turn(&self.0, |_| false, |hub| (hub.doors(), hub.now_observed()));
        let mut read = Some(doors.read(line));
        let mut observed = None;
        now.with(&mut |cx| {
            let read = read.take();
            observed = read.map(|read| read.line(line, &mut |line| observe(cx, line)));
        });
        observed
    }

    fn masked(&self, text: &str) -> String {
        let doors = with_the_turn(&self.0, |_| false, |hub| hub.doors());
        let line = serde_json::Value::from(text).to_string();
        doors.read(line.as_bytes()).text(text)
    }

    fn observing(&self, observe: &mut dyn FnMut(&Cx<'_>)) {
        let now = with_the_turn(&self.0, |_| false, |hub| hub.now_observed());
        now.with(observe);
    }

    fn steered_by(&self, commands: Box<dyn Serve>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .steered_by(commands);
    }

    fn looked_at_by(&self, looks: Arc<dyn Looks>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .looked_at_by(looks);
    }

    fn launched_by(&self, launches: Arc<dyn Launches>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .launched_by(launches);
    }

    fn answers_into(&self, sessions: Arc<dyn HeldSessions>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answers_into(sessions);
    }

    fn gives_still(&self, record: EventId) -> Option<bool> {
        let (waiting, says) =
            with_the_turn(&self.0, |_| false, |hub| hub.gives_still(record)).ok()?;
        let is_kept = waiting.kept_now().is_kept();
        let says = says.lock().unwrap_or_else(PoisonError::into_inner);
        says.filter(|_| is_kept)
    }

    fn stands(&self, session: SessionId) -> Option<(Facts, Known)> {
        with_the_turn(
            &self.0,
            |_| true,
            |hub| hub.facts_of(session).zip(hub.known_of(session)),
        )
    }

    fn not_stopped(&self, told: NotStopped, still: Still) -> Result<(), NotWritten> {
        let waiting = with_the_turn(&self.0, |_| false, |hub| hub.not_stopped(told, still))?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn stop_over(
        &self,
        session: SessionId,
        agent: AgentId,
        cause: EventId,
    ) -> Result<(), NotWritten> {
        let over = |hub: &mut Hub<S>| hub.stop_over((session, agent), cause);
        let waiting = with_the_turn(&self.0, |_| false, over)?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn not_interrupted(&self, told: NotInterrupted) -> Result<(), NotWritten> {
        let tell = |hub: &mut Hub<S>| hub.not_interrupted(told);
        let waiting = with_the_turn(&self.0, |_| false, tell)?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn not_briefed(&self, told: NotBriefed) -> Result<(), NotWritten> {
        let tell = |hub: &mut Hub<S>| hub.not_briefed(told);
        let waiting = with_the_turn(&self.0, |_| false, tell)?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn not_resumed(&self, told: NotResumed) -> Result<(), NotWritten> {
        let tell = |hub: &mut Hub<S>| hub.not_resumed(told);
        let waiting = with_the_turn(&self.0, |_| false, tell)?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn not_rotated(&self, told: NotRotated) -> Result<GivenBack, NotWritten> {
        let tell = |hub: &mut Hub<S>| hub.not_rotated(told);
        let (waiting, has) = with_the_turn(&self.0, |_| false, tell)?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)?;
        let has = *has.lock().unwrap_or_else(PoisonError::into_inner);
        has.ok_or(NotWritten::Lost)
    }

    fn interrupt_over(
        &self,
        session: SessionId,
        agent: AgentId,
        cause: EventId,
    ) -> Result<(), NotWritten> {
        let over = |hub: &mut Hub<S>| hub.interrupt_over((session, agent), cause);
        let waiting = with_the_turn(&self.0, |_| false, over)?;
        with_the_log_followed(&self.0, waiting.kept_now(), Hub::written)
    }

    fn steers(&self) -> bool {
        with_the_turn(&self.0, |_| false, |hub| hub.steer_is_on())
    }

    fn acts(&self, session: SessionId) -> Option<UnderWay> {
        // The hub is let go before the act.
        with_the_turn(&self.0, |_| false, |hub| hub.lets_act())?.acts(session)
    }

    fn reader(&self) -> std::io::Result<Box<dyn Reader>> {
        super::parts::Log::reader(&*self.0)
    }

    fn looked(&self, look: Look) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .looked(look);
    }

    fn importing(&self, harness: &str, runs: bool) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .importing(harness, runs);
    }
}

#[cfg(test)]
mod tests;
