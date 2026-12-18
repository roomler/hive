//! The job `handoff`, the timer of the idle handoff (`docs/concepts/rotation.md`): a session that
//! stands idle for a while gets its handoff written while its cache is still warm, so that writing
//! it reads the context from the cache. The handoff itself is B35's, which the daemon asks; until
//! its seam joins, the daemon answers that it is not built and the firing is idle.
//!
//! The job wants one timer for each session that is idle and has had no handoff since its last
//! turn. The timer stands at the session, is due when the session became idle plus the idle time
//! of the settings (four minutes where they give none), and is keyed by when the session became
//! idle, which is the end of its last turn or the event that left it idle. A turn that comes moves
//! the session out of idle, so the job no longer wants the timer and the look cancels it as
//! unwanted. A timer of the job that fired at a key is the handoff of that idle time: no other is
//! wanted at that key, whatever its due time, since no event kind of a handoff exists yet.
//!
//! It reads two projections that the daemon follows: the tree and the activity of the sessions
//! (`hive_store`), whose states, as the tree has them, say which sessions are idle and since when.
//! Where the daemon follows either one not, the job wants no timer.

use std::collections::BTreeMap;

use hive_core::id::SessionId;
use hive_core::time::{Duration, Timestamp};
use hive_store::log::follow::Followers;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, State, StateAt};

use super::settings::{Settings, Unread, length_or};
use super::{Job, ask};
use crate::timers::book::Book;
use crate::timers::drive::{Ask, Done, Run};
use crate::timers::plan::{Firing, Want, Wish};
use crate::timers::record::{JobName, Place, TimerKey};

/// The name of the job.
pub const NAME: &str = "handoff";

/// How long a session stands idle before its handoff where the settings give no length: well
/// within the shorter lifetime of a cache.
pub const IDLE_MS: u64 = 4 * 60_000;

/// The job `handoff`.
#[derive(Clone, Debug)]
pub struct Handoff {
    idle: Duration,
}

impl Handoff {
    /// The job with the idle time of the settings.
    pub fn of(settings: &Settings) -> Result<Self, Unread> {
        let otherwise = Duration::from_millis(IDLE_MS).unwrap_or(Duration::ZERO);
        Ok(Self {
            idle: length_or(settings.handoff.idle.as_deref(), otherwise)?,
        })
    }

    /// The key of the timer of an idle time that began at `since`.
    pub fn key(since: Timestamp) -> Option<TimerKey> {
        format!("after-{}", since.unix_millis()).parse().ok()
    }

    /// A timer for each idle session that has had no handoff since it became idle, in the order of
    /// the ids of the sessions.
    pub fn wishes(&self, book: &Book, seen: &Followers) -> Vec<Wish> {
        let (Some(tree), Some(activity)) = (seen.get::<Tree>(), seen.get::<Activity>()) else {
            return Vec::new();
        };
        let name = self.name();
        let handed: Vec<(Place, Option<&TimerKey>)> = book
            .fired(&name)
            .into_iter()
            .filter_map(|(_, fired)| book.entry(fired.timer))
            .map(|entry| (entry.place, entry.key.as_ref()))
            .collect();
        sessions(tree, activity)
            .into_iter()
            .filter_map(|(place, last)| {
                if !matches!(last.state, State::Idle(_)) {
                    return None;
                }
                let key = Self::key(last.since)?;
                let due = last.since.checked_add(self.idle)?;
                let handed_off = handed
                    .iter()
                    .any(|(at, fired)| *at == place && *fired == Some(&key));
                (!handed_off).then_some(Wish {
                    place,
                    key: Some(key),
                    due,
                })
            })
            .collect()
    }
}

impl Job for Handoff {
    fn name(&self) -> JobName {
        NAME.parse()
            .unwrap_or_else(|_| unreachable!("the name of the job keeps the rule of a name"))
    }

    fn want(&self, book: &Book, seen: &Followers, now: Timestamp) -> Want {
        let _ = now;
        Want::These(self.wishes(book, seen))
    }

    fn run(&mut self, firing: &Firing, seen: &Followers, now: Timestamp) -> Run {
        let _ = (seen, now);
        match firing.place.session {
            Some(session) => ask(Ask::Handoff(session)),
            None => Run::Done(Done::idle()),
        }
    }
}

/// The sessions of the tree that have not ended, each with where it stands and the last of its
/// states as the tree has them ([`Tree::states`]), in the order of their ids. A session whose run
/// or agent the tree does not hold is left out, as is one with no state.
pub(super) fn sessions(tree: &Tree, activity: &Activity) -> Vec<(Place, StateAt)> {
    let mut sessions: BTreeMap<SessionId, (Place, StateAt)> = BTreeMap::new();
    for run in tree.runs() {
        for agent in tree.agents(run.id) {
            for session in tree.sessions(agent.agent.id) {
                let Some((run, agent)) = tree.run_and_agent(session.id) else {
                    continue;
                };
                let Some(last) = tree.states(session.id, activity).last().copied() else {
                    continue;
                };
                if matches!(last.state, State::Ended | State::Lost) {
                    continue;
                }
                let place = Place {
                    run: Some(run),
                    agent: Some(agent),
                    session: Some(session.id),
                };
                sessions.insert(session.id, (place, last));
            }
        }
    }
    sessions.into_values().collect()
}
