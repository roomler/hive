//! A process of Hive that runs on while the log holds an end of its session.
//!
//! The person may open a session that Hive runs in a terminal beside it, to look, and close that one again. The harness
//! tells the end of the terminal as the end of the session, and names no process. From then on every surface shows the
//! session as ended, and the run tree and the inbox take its last process for one of the person (`tree/last.rs` of the
//! store): a prompt is refused and a question of Hive's process is given no answer, while that process waits.
//!
//! The one who knows is the part that holds the process (`launched/part.rs`), so the daemon asks it, and records that
//! the process runs on: a `session.resumed` of Hive that names nobody, as after a stop that was not carried out
//! (`inbox/unstopped.rs`). It takes the end back for all that reads the log.
//!
//! **Which sessions are looked at:** those that the part holds and of which the log holds an end that no start
//! follows, which was no stop. So a tick on which there is none asks nothing of the system and reads nothing of the
//! log. Where the person is in the session again, their start follows the end, and nothing is recorded until they
//! left too. Where they have it open in a second terminal, the end of the first one stands before the start of that one
//! (`whose_end.rs`), so nothing is recorded there either.
//!
//! **Two looks.** A harness that ends tells its end before it is gone, and runs on for some seconds: its hooks run,
//! and it writes its last lines. So nothing is recorded after one look. A later one, [`AGAIN_MS`] after the first at
//! the least, has to find the same process, by its id, its time of creation and the boot of the system, and the same
//! end in the log. Right before the record is written the writer asks both once more. A harness that takes longer
//! than that to end has its end written by the part that holds it, as after any record of this kind.
//!
//! **When it looks:** on the tick of the daemon, and [`LOOK_SOON`] after a hook told an end or the stream of a
//! process asked for a permission, so that a harness which waits for an answer does not wait for the tick. What the
//! last look found is kept in memory alone. A daemon that starts again begins with a first look and finds the same.
//!
//! **Once for an end:** the record follows the end in the log, so the next look does not find that end any more,
//! whichever daemon makes it.
//!
//! The looks ask the system with no lock of the hub held, since a hook waits for that lock. The writer asks on its
//! own thread, of the one process that it is about to say something of.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use hive_core::clock::Clock;
use hive_core::event::session::Resumed;
use hive_core::event::{Data, EventId};
use hive_core::id::SessionId;
use hive_core::spine::EndCause;
use hive_core::time::Timestamp;
use hive_store::contract::{Store, StoreError};
use hive_store::projections::tree::Tree;
use tokio::sync::Notify;

use super::{Hub, Kept, Took, Viewing, Waiting, end_of, inboxed, lock, not_taken, tree_of};
use crate::daemon::inbox as items;
use crate::daemon::launched::keeper::Record;
use crate::daemon::ruled::Launches;

/// How long after the first look, in milliseconds, the second one has to find the same process.
pub const AGAIN_MS: i64 = 10_000;

/// The wait from the first look to the second one: a little more than [`AGAIN_MS`], since the two are measured by the
/// clock of the daemon and waited for on another one.
pub const LOOK_AGAIN: Duration = Duration::from_millis(10_500);

/// The wait from what asks for a look soon to that look: what asked for it is in the log by then.
pub const LOOK_SOON: Duration = Duration::from_secs(2);

/// What a look found: of each session the end that the log holds of it, the process that runs all the same, and since
/// when it was found so.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Found(BTreeMap<SessionId, (EventId, Record, Timestamp)>);

impl Found {
    /// Whether nothing waits for a second look.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Those that were found so for long enough at `now`.
    fn due(&self, now: Timestamp) -> Vec<RunsOn> {
        let is_due = |since: Timestamp| now.unix_millis() - since.unix_millis() >= AGAIN_MS;
        (self.0.iter())
            .filter(|(_, (_, _, since))| is_due(*since))
            .map(|(session, (end, process, _))| RunsOn {
                session: *session,
                end: *end,
                process: *process,
            })
            .collect()
    }
}

/// A process of Hive that runs on, though the log holds the end `end` of its session.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RunsOn {
    session: SessionId,
    end: EventId,
    process: Record,
}

/// What a look needs of the hub, with which it goes on without its lock.
pub struct Look {
    /// The sessions that the part holds and of which an end stands.
    ends: BTreeMap<SessionId, EventId>,
    launches: Arc<dyn Launches>,
    clock: Arc<dyn Clock>,
}

impl Look {
    /// Asks the part which of them run, holds that against what the last look `found`, and gives what this one found and
    /// what is to be recorded.
    pub fn run(self, found: &Found) -> (Found, Vec<RunsOn>) {
        let asked: BTreeSet<SessionId> = self.ends.keys().copied().collect();
        let runs = self.launches.runs(&asked);
        let now = self.clock.now();
        let since = |session: &SessionId, end: EventId, process: Record| {
            let before = found.0.get(session);
            let before = before.filter(|(held, same, _)| (*held, *same) == (end, process));
            // A clock that was set back since begins anew.
            before.map_or(now, |(_, _, since)| (*since).min(now))
        };
        let found = (runs.into_iter())
            .filter_map(|(session, process)| {
                let end = *self.ends.get(&session)?;
                Some((session, (end, process, since(&session, end, process))))
            })
            .collect();
        let found = Found(found);
        let due = found.due(now);
        (found, due)
    }
}

/// The end of a session that no start follows, where it was no stop.
fn ended(tree: &Tree, session: SessionId) -> Option<(Timestamp, EventId)> {
    let end = tree.processes(session)?.ended()?;
    // A stop that was not carried out is tried again by the part, which says it then (`inbox/unstopped.rs`).
    let is_stop = end_of(tree, session)
        .is_some_and(|end| matches!(end.cause, EndCause::Stopped {} | EndCause::Rotated {}));
    (!is_stop).then_some(end)
}

impl<S> Hub<S>
where
    S: Store + Send + 'static,
    S::Reader: hive_store::contract::Reader + Send + Sync,
{
    /// What asks for a look soon.
    pub fn looks_soon(&self) -> Arc<Notify> {
        Arc::clone(&self.looks_soon)
    }

    /// What says which sessions this home holds, where that is known.
    pub fn who_holds(&self) -> Option<Arc<dyn Launches>> {
        self.launches.now()
    }

    /// The look at those of `held`, the sessions that the part holds, of which the log holds an end, or `None` where
    /// it holds none.
    pub fn looks_at(&self, held: &BTreeSet<SessionId>) -> Option<Look> {
        let launches = self.launches.now()?;
        let ends: BTreeMap<SessionId, EventId> = {
            let followers = self.projections();
            let tree = tree_of(&followers);
            let of = |session: &SessionId| Some((*session, ended(tree, *session)?.1));
            held.iter().filter_map(of).collect()
        };
        (!ends.is_empty()).then(|| Look {
            ends,
            launches,
            clock: Arc::clone(&self.clock),
        })
    }

    /// Records that the processes of `found` run on, each where the writer finds that the end which was looked at
    /// stands still and the part says the same of the process once more. It gives the wait for the job, which
    /// [`Hub::recorded`] takes back, or `None` where the writer takes no job: the next look finds them again.
    pub fn records_who_runs_on(&mut self, found: Vec<RunsOn>) -> Option<Waiting> {
        let launches = self.launches.now()?;
        let (taking, sanitizer) = (self.taking(None), Arc::clone(&self.sanitizer));
        let (declarations, viewed) = (Arc::clone(&self.declarations), Arc::clone(&self.viewed));
        let (ingest, node, inbox) = (self.ingest, self.installation.node, self.inbox());
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = lock(&viewed);
            viewed.catch_up(writer, view)?;
            let around = taking.around(declarations.as_ref());
            let of = items::Around {
                node,
                clock: around.clock,
                entropy: around.entropy,
                sanitizer: sanitizer.as_ref(),
            };
            for RunsOn {
                session,
                end,
                process,
            } in found
            {
                let Some((ended, _)) =
                    ended(&viewed.tree, session).filter(|(_, stands)| *stands == end)
                else {
                    continue;
                };
                if launches.runs(&BTreeSet::from([session])).get(&session) != Some(&process) {
                    continue;
                }
                let Some((run, agent)) = viewed.tree.run_and_agent(session) else {
                    continue;
                };
                let at = (around.clock.now()).max(items::unstopped::after(ended).unwrap_or(ended));
                let resumed = Data::SessionResumed(Resumed {
                    rotation: None,
                    placement: None,
                });
                let place = (Some(run), Some(agent), Some(session), None);
                let event = items::event(&of, at, place, None, resumed).map_err(StoreError::new)?;
                ingest
                    .take_given(vec![event].into(), &viewed.tree, writer, &around)
                    .map_err(not_taken)?;
                viewed.catch_up(writer, view)?;
            }
            // What the process asked before that end, and the inbox took for over, is asked again (`inbox.rs`).
            inboxed(
                inbox.as_ref(),
                &mut viewed,
                writer,
                view,
                (ingest, node),
                &around,
                (None, (&taking.through, &[]), None),
            )?;
            Ok(Took::Written)
        };
        self.hand_off(job).ok()
    }

    /// Brings the projections up to those records, and says why where they were not kept: the next look asks again.
    pub fn recorded(&mut self, kept: Kept) {
        if let Err(error) = self.follow_kept(kept) {
            self.diagnostics.say(format!(
                "hive daemon: that a process of Hive runs on though its session counts as ended was not recorded, and is tried again: {error}"
            ));
        }
    }
}
