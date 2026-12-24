//! What the log says of a session, in the form in which the decision, the policy and the record take
//! it.
//!
//! [`read`] reads the tree, the activity and the cost of the sessions, which the daemon follows. What
//! no event says, the caller gives: whether the daemon holds the session, whether its account has a
//! turn left and stands past its threshold, and how the last handoff stands.
//!
//! A session is Hive's where the log holds its launch **and** the daemon holds it now. The launch
//! alone does not say it: a session that Hive launched may end, and the person may take it up again
//! in a terminal, where it is the person's as if they had started it there.

use hive_core::account::Share;
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_store::log::follow::Followers;
use hive_store::projections::cache::context::Windows;
use hive_store::projections::cost::Cost;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, State};

use super::decide::{Kept, Standing};
use super::policy::{Account, Doing, Launcher, Seen};
use super::record::Before;

/// What the log says of a session at one time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    /// The session, its agent, its run and its node, and how it ended.
    pub before: Before,
    /// Whose it is.
    pub launcher: Launcher,
    /// What it does. A session that has had no prompt yet counts as one that works: its brief is
    /// on its way.
    pub doing: Doing,
    /// The tokens of its context, 0 before its first request.
    pub context: u64,
    /// The share of the window of its model that the context takes, where the window is known.
    pub share: Option<Share>,
    /// When its cache goes cold or went cold, where it has one.
    pub cold_at: Option<Timestamp>,
    /// Whether its cache is warm.
    pub warm: bool,
}

/// What the log says of `session` at `now`, or `None` where it holds no start of the session, or
/// where the daemon does not follow one of the projections. `held` says whether the daemon holds the
/// session as one that it launched, and `windows` gives the window of a model.
pub fn read(
    session: SessionId,
    held: bool,
    seen: &Followers,
    windows: Windows<'_>,
    now: Timestamp,
) -> Option<Reading> {
    let tree = seen.get::<Tree>()?;
    let activity = seen.get::<Activity>()?;
    let cost = seen.get::<Cost>()?;
    let (run, agent) = tree.run_and_agent(session)?;
    let record = tree
        .sessions(agent)
        .into_iter()
        .find(|record| record.id == session)?;
    let cache = cost.cache(session, now);
    let context = cost.context(session, windows);
    Some(Reading {
        before: Before {
            run,
            agent,
            session,
            node: record.placement.node(),
            end: record.end.as_ref().map(|end| end.cause),
        },
        launcher: if held && tree.launched(session) {
            Launcher::Hive
        } else {
            Launcher::Person
        },
        doing: match tree.states(session, activity).last()?.state {
            State::Idle(_) | State::Ended | State::Lost => Doing::Idle,
            State::Waiting => Doing::Waiting,
            State::Starting | State::Running | State::Compacting => Doing::Working,
        },
        context: context.map_or(0, |context| context.tokens.get()),
        share: context.and_then(|context| context.share),
        cold_at: cache.as_ref().map(|cache| cache.cold_at),
        warm: cache.is_some_and(|cache| cache.warm),
    })
}

impl Reading {
    /// The session as the decision takes it.
    pub fn standing(&self, turn_left: bool, handoff: Kept) -> Standing {
        Standing {
            end: self.before.end,
            turn_left,
            warm: self.warm,
            context: self.context,
            handoff,
        }
    }

    /// The session as policy takes it, or `None` where it ended: policy takes up no session that
    /// ended, which is for whoever comes back to it.
    pub fn seen(&self, account: Account, restart: bool) -> Option<Seen> {
        self.before.end.is_none().then_some(Seen {
            launcher: self.launcher,
            doing: self.doing,
            share: self.share,
            cold_at: self.cold_at,
            account,
            restart,
        })
    }
}

#[cfg(test)]
mod tests;
