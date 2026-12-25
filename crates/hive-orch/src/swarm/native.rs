//! The native spawns of one session: what Hive let through, and which workers showed for it.
//!
//! A harness that starts a worker reports it with its session, its own id and its own word for the
//! worker's type, and no event says which call it came of. So a place is given from a spawn to a worker by
//! count and not by name. Of the workers of a role that showed, as many as can be are taken for those of calls
//! that failed. Only the others have a spawn of the role that did not fail, so no place is given back too early,
//! in whatever order the reports arrive.
//!
//! A worker is counted so only where its role is sure: its type names the role, or every spawn that it can have
//! come of has the same one. Any other counts for each role and leaves the spawns as they are, so it holds one
//! place too many until a turn ends with no worker running on. That is a harness without a word for the type, in
//! a session that asked for workers of two roles.
//!
//! The worker of a call that failed began while the call was open, and no worker is given a spawn that was let
//! through after it began. One order is left in which a place is given away: a worker that began beside the gate,
//! for which nobody asked Hive, passes for that of a spawn that waits, until the worker of that spawn shows as
//! well.

use std::collections::BTreeSet;

use hive_core::id::{AgentId, ExternalId};
use hive_core::name::RoleName;
use hive_core::time::Timestamp;

/// When something was, and for two things of one instant which was told first.
type Moment = (Timestamp, u64);

/// A spawn that was let through.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Spawn {
    /// The harness's own id of the call.
    call: ExternalId,
    /// The agent that asked.
    by: AgentId,
    /// The role that was let through.
    role: RoleName,
    /// When it was let through.
    at: Moment,
    /// When its call failed or was cut off. A worker of it may have begun before that.
    failed: Option<Timestamp>,
}

/// What a worker that showed may have come of. Without a caller it came of no spawn that Hive let through.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Origin {
    /// Its role, where that is sure.
    pub role: Option<RoleName>,
    /// The agents that may have asked for it.
    pub by: Vec<AgentId>,
}

/// The native spawns of a session since nothing ran in it (the module doc).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Spawns {
    spawns: Vec<Spawn>,
    /// The workers that showed and whose role is sure, and when each began.
    shown: Vec<(RoleName, Moment)>,
    /// The order of what was told.
    next: u64,
}

impl Spawn {
    /// Whether a worker that began at `at` can have come of it.
    fn can_be_of(&self, at: Moment) -> bool {
        // Of two things of one instant nobody can tell which was first.
        self.at < at && self.failed.is_none_or(|over| at.0 <= over)
    }
}

impl Spawns {
    /// A spawn was let through at `at`.
    pub fn let_through(&mut self, call: ExternalId, by: AgentId, role: RoleName, at: Timestamp) {
        let at = self.moment(at);
        self.spawns.push(Spawn {
            call,
            by,
            role,
            at,
            failed: None,
        });
    }

    /// A worker showed that began at `at` and whose type names `role`, or no role that is known.
    pub fn showed(&mut self, role: Option<&RoleName>, at: Timestamp) -> Origin {
        let at = self.moment(at);
        let of = self
            .spawns
            .iter()
            .filter(|one| role.is_none_or(|role| *role == one.role) && one.can_be_of(at));
        let (roles, by): (BTreeSet<_>, Vec<_>) = of.map(|one| (one.role.clone(), one.by)).unzip();
        let role = roles.first().filter(|_| roles.len() == 1).cloned();
        if let Some(role) = &role {
            self.shown.push((role.clone(), at));
        }
        self.tidy();
        Origin { role, by }
    }

    /// A call ended without its worker at `over`: it was refused, it failed or it was cut off. Where it `ran`, a
    /// worker that began while it was open may be its own.
    pub fn gave_up(&mut self, call: &ExternalId, ran: bool, over: Timestamp) {
        if ran {
            let mut spawns = self.spawns.iter_mut();
            if let Some(one) = spawns.find(|one| one.call == *call) {
                one.failed = Some(over);
            }
        } else {
            self.spawns.retain(|one| one.call != *call);
        }
        self.tidy();
    }

    /// Nothing ran in the session at `at`, so all that was before is over. How many of the spawns are given up
    /// whose worker did not show: each may have had one.
    pub fn rest(&mut self, at: Timestamp) -> usize {
        let unseen = self.unseen();
        // The workers that showed until then can have come of none of those that are left.
        self.spawns.retain(|one| one.at.0 > at);
        self.tidy();
        unseen.saturating_sub(self.unseen())
    }

    /// Whether a call of `by` for a role was let through and did not fail.
    pub fn holds(&self, call: &ExternalId, by: AgentId, role: &RoleName) -> bool {
        let asked = |one: &Spawn| one.call == *call && one.by == by && one.role == *role;
        let mut spawns = self.spawns.iter();
        spawns.any(|one| asked(one) && one.failed.is_none())
    }

    /// The spawns whose worker did not show.
    pub fn unseen(&self) -> usize {
        let roles: BTreeSet<_> = self.spawns.iter().map(|one| &one.role).collect();
        roles.into_iter().map(|role| self.waiting(role)).sum()
    }

    /// The spawns of a role whose call did not fail and whose worker did not show.
    pub fn waiting(&self, role: &RoleName) -> usize {
        let of = self.spawns.iter().filter(|one| one.role == *role);
        let mut left: Vec<_> = of.collect();
        let mut shown: Vec<_> = self.shown.iter().filter(|(of, _)| of == role).collect();
        // Each worker, in the order in which they began, takes the first spawn that it can have come of: that of
        // the call that failed first, and one that did not fail only where no other is left. No other way finds
        // a call that failed for more of them.
        left.sort_by_key(|one| (one.failed.is_none(), one.failed));
        shown.sort_unstable_by_key(|(_, at)| *at);
        for (_, at) in shown {
            if let Some(nth) = left.iter().position(|one| one.can_be_of(*at)) {
                left.remove(nth);
            }
        }
        left.iter().filter(|one| one.failed.is_none()).count()
    }

    /// Whether nothing is left to be told of any spawn.
    pub fn is_settled(&self) -> bool {
        self.spawns.is_empty()
    }

    /// Forgets the roles of which every spawn has its worker and no call failed: nothing is left to be told of them.
    fn tidy(&mut self) {
        let left = |one: &&Spawn| one.failed.is_some() || self.waiting(&one.role) > 0;
        let left = self.spawns.iter().filter(left);
        let left: BTreeSet<_> = left.map(|one| one.role.clone()).collect();
        self.spawns.retain(|one| left.contains(&one.role));
        self.shown.retain(|(role, _)| left.contains(role));
    }

    fn moment(&mut self, at: Timestamp) -> Moment {
        self.next += 1;
        (at, self.next)
    }
}
