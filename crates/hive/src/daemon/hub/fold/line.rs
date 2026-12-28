//! The hooks of a session that comes back, which wait in a line while its events are read.
//!
//! The job of the first hook of a session that folded brings its group back, for which the
//! projections take every event of the group again ([`Back::bring`](super::Back::bring)). Read by
//! that job, the events kept the one writer of the store from the hooks of every other session: for
//! 0.6 of the 0.8 s that a session of 40,000 events took on Linux. A hook that asks before a call
//! had no answer in time then, whoever's session came back. So the job reads nothing. It looks
//! before it begins ([`Look`]), and where its session is folded it leaves the writer and waits in the
//! line ([`Line`]).
//!
//! - **One thread serves the line in its order** ([`Line::serve`]), from its first hook to its last. It
//!   reads the events of the session that the first brings back, with no lock held, and hands the writer a job
//!   with them ([`Turn`]), which takes the first. The next goes to the writer without a read. The job then looks at
//!   its session anew over the tree of that moment, and where it is folded and the hook gives anything, it
//!   leaves the hook there and the thread reads. So a hook in the line waits for nothing but those before
//!   it, one read of its own and the writer.
//! - **Who passes the line.** A hook passes those that wait only where it is known to be of another run than
//!   each of them ([`Of::may_pass`]). A later hook of the session waits, and so does one of any other
//!   session of its run, also once the first of them brought the session back. A hook whose session
//!   nobody knows passes none, and none passes it: its session may be one that a session which waits
//!   began, and the log holds no session before what began it. So the log holds the hooks of a run in
//!   the order in which they came to the writer, each written by a job of its own.
//! - **Two runs may become one while a hook of one of them waits**, as where an import brings the lineage
//!   that joins them. So each look first takes the runs of all that wait anew from the tree of the writer.
//! - **A hook that gives the log nothing brings no session back**, as one of a point that its adapter does not
//!   read, so nobody reads for it. What it gives is asked over the tree only where no earlier hook waits that
//!   may change it: the start of a session whose end waits gives nothing yet, and its resume once the end is
//!   written.
//! - **What is no hook waits in no line.** A body of telemetry, an import, or a line of the stream of a
//!   session that Hive launched brings a session that folded back itself, as before, and the hooks then
//!   find it whole. What it writes may so stand before a hook that waits, as before one that comes late
//!   through the spool.
//! - **No read is needed.** Where it fails or panics, the job goes to the writer without it and reads the events
//!   itself, as a job does that brings back a group which no look found. The thread is started only while nobody
//!   waits, so where the system starts none, the hook goes on in the job of its look and passes nobody.
//! - **What the hub took is not refused for a full queue.** The thread waits for room in the queue of the
//!   writer. The door counts instead. While [`WAIT_MOST`] hooks wait, as many as the queue holds, a hook is
//!   refused as where the queue is full, so with those whose look is still queued at most twice as many wait.
//! - **The stop loses none** ([`Line::let_go`]). A hook of the form `http` has no spool, and the daemon took
//!   it once it came whole. So before the writer ends, the stop serves the line itself. It waits for no read:
//!   each job reads the events itself. A turn that has a hook out of the line just then, to ask whether it brings
//!   its session back, takes it.
//! - **Where the writer does not run a job of the line**, because it ended without that call or because the
//!   store opened no transaction, every hook that waits ends as not kept, like the jobs that share a group with one.
//!   Nothing of them is in the log, and a hook of a shim waits in the spool.
//! - **The events of one session at a time** wait for their job, at most the bound of one bring-back
//!   (`fold/before.rs`). A job that reads for itself meanwhile, as one of telemetry, takes as much at
//!   the most, so together they take at most twice what one bring-back does. A second session that comes back
//!   waits for the first, and no hook of a session that stands waits with it.
//! - **What was read may be older than the log**, since the writer goes on meanwhile. The job asks
//!   the log what came since ([`Before::still`]).

use std::collections::{BTreeSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use hive_api::server::rows::SESSIONS;
use hive_core::id::{ExternalId, RunId};
use hive_core::name::HarnessName;
use hive_store::contract::{Reader, StoreError};
use hive_store::log::fold::{FoldedAt, FoldedRead, Key, Mark, Parted as _};
use hive_store::sqlite::Durability;
use serde::Deserialize;
use tokio::sync::oneshot;

use super::super::turn::Apart;
use super::super::{Hands, Settling, Took, Tree, Viewed, Viewing, lock};
use super::Joined;
use super::before::Before;
#[cfg(test)]
use super::{Between, Place};
use crate::daemon::keep::{Busy, QUEUE};
use crate::daemon::served::Flying;

/// How many hooks wait at the most before the door refuses one (the module doc).
const WAIT_MOST: usize = QUEUE;

/// The name of the thread that serves the line.
pub(super) const THREAD: &str = "hive-daemon-back";

/// A job of the hub as the writer runs it.
type Job<S> = Box<dyn FnOnce(&mut S, Viewing<S>) -> Result<Took, StoreError> + Send>;

/// What was read for a job, which it takes as it brings the group back.
pub(super) type Cell = Arc<Mutex<Option<Before>>>;

/// What ends a job that the keeper has: its settle, the answer that is waited for, and its place among the
/// jobs in flight.
pub(in super::super) struct Done {
    pub(in super::super) settling: Settling,
    pub(in super::super) answer: oneshot::Sender<Result<Took, StoreError>>,
    /// The job is no longer in flight once it is answered, or once this is dropped.
    pub(in super::super) flying: Option<Flying>,
}

impl Done {
    /// Ends the job with what it gave, or why it is not kept. It completes a channel and never blocks
    /// (`keep.rs`).
    fn end(self, took: Result<Took, StoreError>) {
        let Self {
            settling,
            answer,
            flying,
        } = self;
        settling.settle(took.is_ok());
        let _ = answer.send(took);
        drop(flying);
    }
}

/// What the look at the session of a hook and the read of its events take of the hub.
#[derive(Clone)]
pub(super) struct Reads {
    pub(super) projections: Apart,
    /// The log as it was last committed.
    pub(super) log: Arc<dyn Reader + Send + Sync>,
    pub(super) joined: Arc<Joined>,
    pub(super) mark: Mark,
    #[cfg(test)]
    pub(super) between: Option<Between>,
}

impl Reads {
    /// Reads the events of the group that `key` finds folded, and of every group that comes back with
    /// it, with no lock held but for a look at the projections. `None` where that fails or panics.
    fn read(&self, key: &Key) -> Option<Before> {
        let read = catch_unwind(AssertUnwindSafe(|| {
            let mut before = Before::new();
            let rows: &dyn FoldedRead = self.joined.as_ref();
            let read = before.read_for(
                &self.projections,
                self.log.as_ref(),
                (rows, &self.mark),
                core::slice::from_ref(key),
            );
            let is_read = read.map(drop).is_ok();
            #[cfg(test)]
            if let Some(between) = &self.between {
                between(Place::Read);
            }
            is_read.then_some(before)
        }));
        read.ok().flatten()
    }
}

/// Whose a hook is, by which another may pass it or not.
#[derive(Debug)]
pub(super) struct Of {
    /// Its session, where its input names one.
    session: Option<Key>,
    /// The runs of the session, or `None` where nobody knows them: that which holds a session that
    /// stands, and every run of the group that a session folded with.
    pub(super) runs: Option<BTreeSet<RunId>>,
}

impl Of {
    /// Of a session as the writer's tree holds it, which knows its runs where it holds its start.
    fn standing(session: Option<Key>, tree: &Tree) -> Self {
        let runs = match &session {
            Some(Key::Harness(harness, id)) => {
                (tree.session_of(harness, id)).map(|(run, _, _)| BTreeSet::from([run]))
            }
            _ => None,
        };
        Self { session, runs }
    }

    /// Of a session that the rows find `folded`. A part stands under an agent that is not of its group,
    /// so the row of its session names the run that holds both.
    pub(super) fn folded(
        session: Key,
        folded: &[FoldedAt],
        rows: &dyn FoldedRead,
    ) -> Result<Self, StoreError> {
        let mut runs = BTreeSet::new();
        for at in folded {
            let Some(group) = rows.group_under(&at.mark, at.group)? else {
                continue;
            };
            if let Some(one) = group.sessions.first()
                && let Some(row) = rows.row(&at.mark, SESSIONS, &one.to_string())?
            {
                runs.extend(row.run);
            }
            runs.extend(group.runs);
        }
        Ok(Self {
            session: Some(session),
            runs: Some(runs).filter(|runs| !runs.is_empty()),
        })
    }

    /// Takes the run that holds its session in `tree` along, where its runs are known: another one may have
    /// absorbed it since the look.
    fn renew(&mut self, tree: &Tree) {
        if let (Some(Key::Harness(harness, id)), Some(runs)) = (&self.session, &mut self.runs)
            && let Some((run, _, _)) = tree.session_of(harness, id)
        {
            runs.insert(run);
        }
    }

    /// Whether the later of two hooks may pass the earlier one: where both are of known runs, and of no
    /// run together.
    pub(super) fn may_pass(&self, earlier: &Self) -> bool {
        match (&self.runs, &earlier.runs) {
            (Some(runs), Some(others)) => {
                self.session != earlier.session && runs.is_disjoint(others)
            }
            _ => false,
        }
    }
}

/// Whether an input gives anything, asked on the thread of the writer.
pub(in super::super) type Gives = Box<dyn Fn(&Viewed) -> bool + Send>;

/// By what a hook is asked whether it brings its session back: at its look, and as the first of the line.
pub(super) struct Asks {
    /// Whether its adapter reads anything of it for the log or for the rules, as the view of the writer
    /// stands.
    pub(super) gives: Gives,
    pub(super) viewed: Arc<Mutex<Viewed>>,
    pub(super) reads: Reads,
    /// Where its job finds what was read.
    pub(super) cell: Cell,
}

impl Asks {
    /// Whether the hook brings `session` back, over the view of the writer as it stands.
    fn brings_back<S>(
        &self,
        session: Option<&Key>,
        writer: &S,
        view: Viewing<S>,
    ) -> Result<bool, StoreError> {
        let Some(session) = session else {
            return Ok(false);
        };
        if self.reads.joined.found(session)?.is_empty() {
            return Ok(false);
        }
        let mut viewed = lock(&self.viewed);
        viewed.catch_up(writer, view)?;
        Ok(!viewed.tree.holds(session) && (self.gives)(&viewed))
    }
}

/// The look of the job of a hook at its session, which it takes before it begins (the module doc).
pub(in super::super) struct Look<S> {
    /// The harness of the hook.
    pub(super) harness: HarnessName,
    /// Its input.
    pub(super) body: Arc<Vec<u8>>,
    pub(super) line: Arc<Line<S>>,
    pub(super) asks: Asks,
}

/// What a look reads of the input of a hook.
#[derive(Deserialize)]
struct Input {
    session_id: Option<String>,
}

impl<S> Look<S> {
    /// The session that the input names, by its id of the harness.
    fn session(&self) -> Option<Key> {
        let input = serde_json::from_slice::<Input>(&self.body).ok()?;
        let id = ExternalId::from_reported(&input.session_id?).ok()?;
        Some(Key::Harness(self.harness.clone(), id))
    }

    /// Whose the hook is where its job waits, or `None` where it goes on: where it passes those that wait,
    /// and brings no session back. Where none waits, a session that did not fold costs a look at the screen of
    /// the keys of the rows.
    fn waits(&self, writer: &S, view: Viewing<S>) -> Result<Option<Of>, StoreError> {
        let session = self.session();
        let rows = self.asks.reads.joined.as_ref();
        let folded = match &session {
            Some(session) => rows.found(session)?,
            None => Vec::new(),
        };
        if folded.is_empty() && self.line.is_empty() {
            return Ok(None);
        }
        let of = {
            let mut viewed = lock(&self.asks.viewed);
            viewed.catch_up(writer, view)?;
            let of = match session {
                Some(session) if !folded.is_empty() && !viewed.tree.holds(&session) => {
                    Of::folded(session, &folded, rows)?
                }
                session => Of::standing(session, &viewed.tree),
            };
            if !self.line.passes(&of, &viewed.tree) {
                return Ok(Some(of));
            }
            of
        };
        // None waits that may change what the hook gives.
        let waits = self.asks.brings_back(of.session.as_ref(), writer, view)?;
        Ok(waits.then_some(of))
    }
}

/// What a thread of the line does.
type Serves = Box<dyn FnOnce() + Send>;

/// What starts a thread for it, and gives whether the system started one.
type Starts = Arc<dyn Fn(Serves) -> bool + Send + Sync>;

/// The hooks of a hub that wait, in the order in which they came to the writer (the module doc). Its lock is the
/// last that anybody takes, and nothing is asked for under it.
pub(super) struct Line<S>(Mutex<Held<S>>);

struct Held<S> {
    /// Only a job of the writer adds one, and takes the first.
    waits: VecDeque<Waits<S>>,
    /// Whether a thread serves the line, or the stop does. While one waits, somebody does.
    is_served: bool,
    /// Whether the daemon stops: nobody reads for the line any more ([`Line::let_go`]).
    stops: bool,
    /// The most hooks that wait before the door refuses one ([`WAIT_MOST`]).
    most: usize,
    /// Starts the thread, and gives whether the system started one.
    starts: Starts,
}

/// A hook that waits: whose it is, what it is asked, and its job with what ends it.
struct Waits<S> {
    of: Of,
    asks: Asks,
    job: Job<S>,
    done: Done,
}

impl<S> Waits<S> {
    /// Runs its job as the job of the writer that this is, with what was `read` for it.
    fn take(
        self,
        read: Option<Before>,
        writer: &mut S,
        view: Viewing<S>,
        ends: &Mutex<Ends>,
    ) -> Result<(), StoreError> {
        let cell = self.asks.cell;
        *lock(&cell) = read;
        lock(ends).done = Some(self.done);
        let took = (self.job)(writer, view)?;
        lock(ends).took = Some(took);
        // What was read and not taken goes with the job.
        drop(lock(&cell).take());
        Ok(())
    }
}

/// The session whose events are to be read, and by what.
type Wanted = (Key, Reads);

impl<S> Default for Line<S> {
    fn default() -> Self {
        Self(Mutex::new(Held {
            waits: VecDeque::new(),
            is_served: false,
            stops: false,
            most: WAIT_MOST,
            starts: Arc::new(|serves| {
                let thread = thread::Builder::new().name(THREAD.to_owned());
                thread.spawn(serves).is_ok()
            }),
        }))
    }
}

impl<S: 'static> Line<S> {
    /// Has `hook` wait, and starts the thread that serves the line where none does. It runs in the job of the look
    /// at the hook. It gives the hook back, for that job to take, where nobody waits and nobody would serve
    /// it: where the system starts no thread, and once the daemon stops.
    fn wait(self: &Arc<Self>, hook: Waits<S>, keeper: &Arc<dyn Hands<S>>) -> Option<Waits<S>> {
        let wanted = (hook.of.session.clone()).map(|key| (key, hook.asks.reads.clone()));
        let starts = {
            let mut held = lock(&self.0);
            if held.stops && held.waits.is_empty() {
                return Some(hook);
            }
            held.waits.push_back(hook);
            if core::mem::replace(&mut held.is_served, true) {
                return None;
            }
            Arc::clone(&held.starts)
        };
        let (line, by) = (Arc::clone(self), Arc::clone(keeper));
        if starts(Box::new(move || line.serve(&by, wanted))) {
            return None;
        }
        let mut held = lock(&self.0);
        held.is_served = false;
        held.waits.pop_back()
    }

    /// Serves the line until nobody waits, each in its turn, after the read that is `wanted` for the first. A
    /// thread does it. The stop does it beside that thread, which may read still: whoever hands a job, it takes
    /// the first of that moment.
    fn serve(self: &Arc<Self>, keeper: &Arc<dyn Hands<S>>, mut wanted: Option<Wanted>) {
        loop {
            let is_read = wanted.is_some();
            let read = wanted.take().and_then(|(key, reads)| reads.read(&key));
            {
                let mut held = lock(&self.0);
                if held.waits.is_empty() {
                    held.is_served = false;
                    return;
                }
            }
            let (tells, told) = mpsc::channel();
            let turn = Turn {
                line: Arc::clone(self),
                is_read,
                read,
                tells,
            };
            // A hook asks that what it wrote be written.
            let handed = handed(
                keeper,
                None,
                (Durability::Written, true),
                move |writer, view, ends| turn.takes(writer, view, ends),
            );
            // The job says that it runs, and then what is to be read, where it takes no hook.
            if handed.is_err() || told.recv().is_err() {
                let left = {
                    let mut held = lock(&self.0);
                    held.is_served = false;
                    core::mem::take(&mut held.waits)
                };
                // Each ends with the lock let go.
                drop(left);
                return;
            }
            wanted = told.recv().ok().flatten();
        }
    }

    /// The daemon stops, and its writer ends next: nobody reads for the line any more, and each hook that waits
    /// goes to the writer now, in its order, whose job reads the events itself. Once this returns none waits,
    /// and none waits later: a hook whose look comes then goes on in the job of the look, and one that a turn has out
    /// of the line in the job of the turn. The writer runs both before it ends. No job of the writer calls it.
    pub(super) fn let_go(self: &Arc<Self>, keeper: &Arc<dyn Hands<S>>) {
        lock(&self.0).stops = true;
        self.serve(keeper, None);
    }
}

impl<S> Line<S> {
    /// Whether none waits.
    fn is_empty(&self) -> bool {
        lock(&self.0).waits.is_empty()
    }

    /// Whether as many wait as the door lets wait.
    fn is_full(&self) -> bool {
        let held = lock(&self.0);
        held.waits.len() >= held.most
    }

    /// Whether a hook passes every one that waits, whose runs are first taken anew from the `tree` of the
    /// writer ([`Of::renew`]).
    fn passes(&self, of: &Of, tree: &Tree) -> bool {
        (lock(&self.0).waits.iter_mut()).all(|one| {
            one.of.renew(tree);
            of.may_pass(&one.of)
        })
    }

    /// Has the door let `most` hooks wait.
    #[cfg(test)]
    pub(super) fn bounded(&self, most: usize) {
        lock(&self.0).most = most;
    }

    /// Has the system start no thread for the line.
    #[cfg(test)]
    pub(super) fn starts_no_thread(&self) {
        self.starts_no_thread_after(|| {});
    }

    /// Has the system start no thread for the line, and say so once `asked` returns, which runs in the job of
    /// the look that asks for the thread.
    #[cfg(test)]
    pub(super) fn starts_no_thread_after(&self, asked: impl Fn() + Send + Sync + 'static) {
        lock(&self.0).starts = Arc::new(move |_| {
            asked();
            false
        });
    }

    /// How many wait.
    #[cfg(test)]
    pub(super) fn waiting(&self) -> usize {
        lock(&self.0).waits.len()
    }
}

/// The turn of the first hook of the line, a job of the writer.
struct Turn<S> {
    line: Arc<Line<S>>,
    /// Whether the events of the first were asked for already, though the read may have given none.
    is_read: bool,
    /// What was read. Where the stop took the one that it was read for, the job of the next asks it for a group that
    /// it does not hold, and reads that one itself.
    read: Option<Before>,
    /// Says that the job runs, and then what is to be read before the first is taken.
    tells: mpsc::Sender<Option<Wanted>>,
}

impl<S> Turn<S> {
    /// Takes the first hook of the line, or puts it back there and asks for the read of the session that it brings
    /// back. No other job of the writer runs meanwhile, so no look finds the line without it. The stop may, and goes
    /// on where no other waits. So once the daemon stops, the hook is not put back: this job takes it, which the
    /// writer runs to its end before it ends.
    fn takes(self, writer: &mut S, view: Viewing<S>, ends: &Mutex<Ends>) -> Result<(), StoreError> {
        let Self {
            line,
            is_read,
            read,
            tells,
        } = self;
        let _ = tells.send(None);
        let (first, stops) = {
            let mut held = lock(&line.0);
            (held.waits.pop_front(), held.stops)
        };
        let Some(first) = first else {
            return Ok(());
        };
        let session = first.of.session.clone();
        let brings = if is_read || stops {
            Ok(false)
        } else {
            first.asks.brings_back(session.as_ref(), writer, view)
        };
        match (brings, session) {
            (Ok(true), Some(session)) => {
                let wanted = (session, first.asks.reads.clone());
                let mut held = lock(&line.0);
                if !held.stops {
                    held.waits.push_front(first);
                    drop(held);
                    let _ = tells.send(Some(wanted));
                    return Ok(());
                }
            }
            (Err(not), _) => {
                lock(ends).done = Some(first.done);
                return Err(not);
            }
            _ => {}
        }
        // The next is handed meanwhile.
        drop(tells);
        first.take(read, writer, view, ends)
    }
}

/// What the job of the keeper and its end share: what ends it, which a job that waits in the line took
/// along, and what it gave.
#[derive(Default)]
struct Ends {
    done: Option<Done>,
    took: Option<Took>,
}

/// Hands `run` to `keeper`, with what ends it where it is known already, as durable as it asks, and with
/// whether it waits for room in the queue.
fn handed<S>(
    keeper: &Arc<dyn Hands<S>>,
    done: Option<Done>,
    (durability, waits): (Durability, bool),
    run: impl FnOnce(&mut S, Viewing<S>, &Mutex<Ends>) -> Result<(), StoreError> + Send + 'static,
) -> Result<(), Busy> {
    let ends = Arc::new(Mutex::new(Ends { done, took: None }));
    let running = Arc::clone(&ends);
    let write = Box::new(move |writer: &mut S, view| run(writer, view, &running));
    let written = Box::new(move |kept: Result<(), StoreError>| {
        let Ends { done, took } = core::mem::take(&mut *lock(&ends));
        // A job that waits in the line ends with the one that takes it.
        if let Some(done) = done {
            done.end(kept.and_then(|()| {
                took.ok_or_else(|| StoreError::new("the job of the hub gave nothing"))
            }));
        }
    });
    if waits {
        keeper.hand_in_turn(write, written, durability)
    } else {
        keeper.hand(write, written, durability)
    }
}

/// Hands `job` to `keeper`, with what ends it. Where `look` finds its session folded, or a hook that it
/// may not pass, the job waits in the line, and the writer goes on with the next. While too many wait, it is
/// refused as where the queue of the keeper is full.
pub(in super::super) fn hand<S: 'static>(
    keeper: &Arc<dyn Hands<S>>,
    look: Option<Look<S>>,
    (job, done): (Job<S>, Done),
    durability: Durability,
) -> Result<(), Busy> {
    if look.as_ref().is_some_and(|look| look.line.is_full()) {
        return Err(Busy::Full);
    }
    // The keeper has the job and the job a way to the keeper only until it ran.
    let again = look.is_some().then(|| Arc::clone(keeper));
    let run = move |writer: &mut S, view: Viewing<S>, ends: &Mutex<Ends>| {
        if let (Some(look), Some(keeper)) = (look, again)
            && let Some(of) = look.waits(writer, view)?
        {
            let done = lock(ends).done.take();
            let Some(done) = done else {
                return Err(StoreError::new("the job of the hub ended before it ran"));
            };
            let Look { line, asks, .. } = look;
            let hook = Waits {
                of,
                asks,
                job,
                done,
            };
            return match line.wait(hook, &keeper) {
                Some(hook) => hook.take(None, writer, view, ends),
                None => Ok(()),
            };
        }
        let took = job(writer, view)?;
        lock(ends).took = Some(took);
        Ok(())
    };
    handed(keeper, Some(done), (durability, false), run)
}
