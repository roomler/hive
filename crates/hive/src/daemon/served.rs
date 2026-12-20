//! What a crate that serves a resource beside the server of phase 1 is given, and how it writes:
//! the state of the daemon and the actor of the request ([`Serving`]), and a command that runs on
//! the writer of the store ([`Command`]). A part of the daemon writes through the same writer
//! ([`Write`]).
//!
//! # A command
//!
//! A route of a served resource (`parts.rs`, [`Serve`](super::parts::Serve)) answers a request
//! whole, or with a command ([`Reply::Command`]): a job that checks what the command asks and
//! writes the event that records it, both in one job of the writer of the store, against the
//! writer's own copy of each projection that it is checked against ([`Own`]). The hub hands the job
//! to the keeper beside the jobs of the hooks (`keep.rs`), and answers `202` with
//! [`Accepted`](hive_api::contract::command::Accepted) once what it wrote is kept and the
//! projections reflect it: the command, its event, and the cursor of that event. A job that
//! refuses the command writes nothing, and its answer is the route's own (`422 command_refused` of
//! the contract). A job whose write the store does not keep is answered as a hook whose write is
//! not kept is.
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
//! before its start.
//!
//! # A part that writes
//!
//! A part of the daemon writes through [`Write`], which its start is given
//! (`parts.rs`, [`With`](super::parts::With)): the job runs on the writer of the store, as the job
//! of a command does, and the call returns once what it wrote is kept and the projections of the
//! hub reflect it. The call waits, so a part calls it from a thread of its own, never from the
//! runtime of the socket, and never under the lock of the hub.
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
//! What a part hands may start a session, which the writer of shadow mode decides in a pass
//! (`router.rs`, The writer of shadow mode). The part asks for that pass ([`Write::ask_shadow`])
//! once after a run of inputs that were kept, as the importer of transcripts asks once after a tick
//! that handed one or more, and not once for each input: the pass is a job of the hub, to which the
//! next input gives way, and then to the quiet after it, so a pass for each input would cost a
//! dense import about one pass and one quiet for each part.
//!
//! The jobs of the hub come first. The hub counts each of its jobs that the writer of the store
//! holds, those of the hooks, the telemetry, the commands, the timers, the closes and the writes of
//! the parts, from its hand-off until its answer, with the time of the last hand-off on its clock
//! ([`Flight`], [`Write::flight`]), and not the inputs that the parts hand. A part that hands
//! inputs back to back, as the importer does, looks at it and gives way between two inputs while
//! the jobs of the hub come (`import.rs`, The pace). The batch of an input asks only to be
//! written, as the job of a hook asks (`keep.rs`), so a hook in its group waits for no sync of the
//! disk; a batch with no input, as the progress of an import alone, asks for the sync, as the
//! importer writes it before it takes a mark away (`crate::import::importer`, What a refusal
//! marks).

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use hive_adapter::{Observed, Resume};
use hive_api::contract::command::KEPT_HOURS;
use hive_api::contract::cursor::AnyUuid;
use hive_api::server::{Answer, State};
use hive_core::actor::Actor;
use hive_core::event::{Data, EventId, Source};
use hive_core::time::Timestamp;
use hive_store::contract::{Position, Projection, Reader, Store, StoreError, Writer, catch_up};
use tokio::sync::watch;

use super::hub::{Hub, NotWritten};

/// What a served resource is given with a request: the state of the daemon as the server of phase 1
/// is given it, and the actor of the credential that passed the door, which is `None` for the one
/// route that a code reaches.
#[derive(Clone, Copy)]
pub struct Serving<'a> {
    /// The state of the daemon at the request.
    pub state: &'a State<'a>,
    /// The actor of the credential of the request: the actor of a command, which no body names.
    pub actor: Option<&'a Actor>,
}

/// What a served resource answers a request with.
pub enum Reply {
    /// An answer whole, such as a read, or a request refused before any write.
    Whole(Answer),
    /// A command, which runs on the writer of the store and is answered `202` once it is kept.
    Command(Command),
}

/// The writer of the store, as a job of a command or of a part holds it.
pub trait Writing {
    /// Reads the store as the writer sees it: what the commits and the jobs before this one in its
    /// open group wrote. `read` is called once.
    fn view(&self, read: &mut dyn FnMut(&dyn Reader));

    /// The writer, which appends.
    fn writer(&mut self) -> &mut dyn Writer;
}

/// How a job reads the store as the writer sees it (`keep.rs`, `Keeper::own_view`).
pub(crate) type Viewing<S> = fn(&S, &mut dyn FnMut(&dyn Reader));

/// The writer of the store of a hub and its own view, as a job of the hub is given them.
pub(crate) struct On<'a, S> {
    /// The writer.
    pub(crate) writer: &'a mut S,
    /// How the writer's own view is read (`keep.rs`, `Keeper::own_view`).
    pub(crate) view: Viewing<S>,
}

impl<S: Store> Writing for On<'_, S> {
    fn view(&self, read: &mut dyn FnMut(&dyn Reader)) {
        (self.view)(self.writer, read);
    }

    fn writer(&mut self) -> &mut dyn Writer {
        self.writer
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
    /// A check refused the command before any write: it is answered with this answer, the route's
    /// own `422 command_refused`.
    Refused(Answer),
}

/// The job of a command: it checks what the command asks and writes the event that records it.
pub type Job = Box<dyn FnOnce(&mut dyn Writing) -> Result<Decided, StoreError> + Send>;

/// A command, as a route of a served resource gives it: its job, and its answer to its id sent
/// again with another path or body.
pub struct Command {
    pub(crate) job: Job,
    pub(crate) conflict: Answer,
}

impl Command {
    /// The command whose job is `job`, and whose id sent again with another path or body is
    /// answered with `conflict`: the route's own `409 command_conflict`.
    pub fn new(
        job: impl FnOnce(&mut dyn Writing) -> Result<Decided, StoreError> + Send + 'static,
        conflict: Answer,
    ) -> Self {
        Self {
            job: Box::new(job),
            conflict,
        }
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

/// One command of the ledger: its path and body, what it decided, and when it was handed.
struct Kept {
    asked: Vec<u8>,
    decided: Decided,
    at: Timestamp,
}

/// What the ledger knows of a command.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Found {
    /// Nothing: its job runs.
    New,
    /// The same command came before, and decided this.
    Again(Decided),
    /// Its id came before with another path or body.
    Conflict,
}

/// How long the ledger keeps a command, in milliseconds.
fn kept_millis() -> u64 {
    u64::from(KEPT_HOURS) * 3_600_000
}

impl Ledger {
    /// What the ledger knows of the command `id`, sent with `asked` at `at`, once it forgot each
    /// command handed [`KEPT_HOURS`] or more before `at`.
    pub(crate) fn find(&mut self, id: AnyUuid, asked: &[u8], at: Timestamp) -> Found {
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
            Some(kept) if kept.asked == asked => Found::Again(kept.decided.clone()),
            Some(_) => Found::Conflict,
        }
    }

    /// Keeps what the command `id`, sent with `asked` and handed at `at`, decided.
    pub(crate) fn keep(&mut self, id: AnyUuid, asked: Vec<u8>, decided: Decided, at: Timestamp) {
        self.kept.insert(id, Kept { asked, decided, at });
        self.order.push_back((at, id));
    }

    /// Forgets the command `id` handed at `at`, whose write was not kept.
    pub(crate) fn forget(&mut self, id: AnyUuid, at: Timestamp) {
        if self.kept.get(&id).is_some_and(|kept| kept.at == at) {
            self.kept.remove(&id);
        }
    }
}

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

    /// Asks for a pass of the writer of shadow mode, once after a run of inputs that the part
    /// handed and that were kept (the module doc, A part that hands an input).
    fn ask_shadow(&self);

    /// The jobs of the hub that the writer holds, to which a part that hands its inputs back to
    /// back gives way (the module doc, A part that hands an input).
    fn flight(&self) -> Arc<Flight>;
}

/// An input that a part hands the adapter of a harness ([`Write::hand`]).
pub struct Handing {
    /// The harness, by the name under which the adapters of the daemon know it.
    pub harness: String,
    /// The source of the input.
    pub source: Source,
    /// The input.
    pub bytes: Vec<u8>,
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
/// and the time of the last hand-off (the module doc, A part that hands an input). A part watches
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

/// The writer of the store through the hub that holds it: the [`Write`] of the parts.
pub struct Through<S: Store>(pub Arc<Mutex<Hub<S>>>);

impl<S> Write for Through<S>
where
    S: Store + Send,
    S::Reader: Send + Sync + 'static,
{
    fn write(&self, job: PartJob) -> Result<(), NotWritten> {
        let waiting = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(job)?;
        let kept = waiting.kept_now();
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .written(kept)
    }

    fn hand(&self, handing: Handing) -> Result<Observed, NotWritten> {
        let (waiting, gave) = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .hand(handing)?;
        let kept = waiting.kept_now();
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .written(kept)?;
        let observed = gave.lock().unwrap_or_else(PoisonError::into_inner).take();
        observed.ok_or(NotWritten::Lost)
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
}

#[cfg(test)]
mod tests;
