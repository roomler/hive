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

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use hive_api::contract::command::KEPT_HOURS;
use hive_api::contract::cursor::AnyUuid;
use hive_api::server::{Answer, State};
use hive_core::actor::Actor;
use hive_core::event::EventId;
use hive_core::time::Timestamp;
use hive_store::contract::{Position, Projection, Reader, Store, StoreError, Writer, catch_up};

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
}

#[cfg(test)]
mod tests;
