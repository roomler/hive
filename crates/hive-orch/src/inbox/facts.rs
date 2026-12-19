//! The facts of the order from the projections of `hive-store`, which the hub of the daemon
//! follows: the tree for parents, children and agents and, with the activity, for where a session
//! stands; the cost for the cache of a session; and the limits for when a window resets.
//!
//! The account of a session is that of its placement as the tree gives it: the account of the
//! first report on its start that states one, else the account of the placement that Hive decided
//! for it. A session whose account only the profile of its status names has none here, so the
//! windows of its account bring no item forward: the map from a profile to its account is the
//! daemon's, from the person's accounts file, and joins these facts with the daemon's lines of
//! the inbox.
//!
//! An agent stands where its live session stands: the last of its own sessions, or for an agent
//! hosted in its parent's session that session. An agent with an end, and one whose live session
//! ended or is lost, has ended. An agent with no session known stands: it waits to start.

use hive_core::account::{Account, Share};
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::needs::NeedsYouKind;
use hive_core::placement::{AccountRef, PlacementFields};
use hive_core::time::Timestamp;
use hive_store::projections::cost::Cost;
use hive_store::projections::limits::Limits;
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::activity::{Activity, Online, State};

use super::item::Entry;
use super::rank::{Cache, Facts, Standing, horizon};

/// The facts of the order as the projections of the hub hold them at one time.
#[derive(Clone, Copy, Debug)]
pub struct StoreFacts<'a> {
    /// The tree.
    pub tree: &'a Tree,
    /// The activity of the sessions.
    pub activity: &'a Activity,
    /// The cost, from which the cache of a session is read.
    pub cost: &'a Cost,
    /// The limits.
    pub limits: &'a Limits,
    /// The accounts of the person's list.
    pub accounts: &'a [Account],
    /// When a node counts as online.
    pub online: Online,
}

impl StoreFacts<'_> {
    /// The live session of an agent: the last of its own, or the session that hosts it.
    fn live(&self, agent: AgentId) -> Option<SessionId> {
        let own = self.tree.sessions(agent).last().map(|session| session.id);
        own.or_else(|| self.tree.host(agent).map(|session| session.id))
    }

    /// The account of a session: that of the last placement that it ran with, where it names one.
    fn account(&self, session: SessionId) -> Option<AccountRef> {
        let (_, placement) = self.tree.placements(session).pop()?;
        match &*placement {
            PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
                account.clone()
            }
        }
    }
}

impl Facts for StoreFacts<'_> {
    fn parent(&self, agent: AgentId) -> Option<AgentId> {
        self.tree.agent(agent).and_then(|node| node.agent.parent)
    }

    fn children(&self, agent: AgentId) -> Vec<AgentId> {
        let Some(node) = self.tree.agent(agent) else {
            return Vec::new();
        };
        let parent = node.agent.id;
        self.tree
            .agents(node.agent.run)
            .into_iter()
            .filter(|child| child.agent.parent == Some(parent))
            .map(|child| child.agent.id)
            .collect()
    }

    fn agents(&self, run: RunId) -> Vec<AgentId> {
        self.tree
            .agents(run)
            .into_iter()
            .map(|node| node.agent.id)
            .collect()
    }

    fn standing(&self, agent: AgentId, at: Timestamp) -> Standing {
        if self.tree.end(agent).is_some() {
            return Standing::Ended;
        }
        let Some(session) = self.live(agent) else {
            return Standing::Stands;
        };
        let state = self.tree.state(session, self.activity, at, self.online);
        match state.map(|state| state.state) {
            Some(State::Starting | State::Running | State::Compacting) => Standing::Works,
            Some(State::Ended | State::Lost) => Standing::Ended,
            Some(State::Idle(_) | State::Waiting) | None => Standing::Stands,
        }
    }

    fn cache(&self, agent: AgentId, at: Timestamp) -> Option<Cache> {
        let state = self.cost.cache(self.live(agent)?, at)?;
        state.warm.then(|| Cache {
            cold_at: state.cold_at,
            cold_start: state.cold_start.ok(),
        })
    }

    fn resets_at(&self, entry: &Entry, blocked: &[AgentId], at: Timestamp) -> Option<Timestamp> {
        if let NeedsYouKind::Limit {
            used_up, window, ..
        } = &entry.raised.kind
        {
            let (Some(account), Some(window)) = (used_up, window) else {
                return None;
            };
            return self
                .limits
                .of(account, self.accounts, at)
                .into_iter()
                .filter(|state| state.limit.window == *window)
                .find_map(|state| state.limit.resets_at);
        }
        let end = at.checked_add(horizon());
        let mut accounts: Vec<AccountRef> = Vec::new();
        for account in blocked
            .iter()
            .filter_map(|agent| self.account(self.live(*agent)?))
        {
            if !accounts.contains(&account) {
                accounts.push(account);
            }
        }
        accounts
            .iter()
            .flat_map(|account| self.limits.of(account, self.accounts, at))
            .filter(|state| state.used_now < Share::WHOLE)
            .filter_map(|state| state.limit.resets_at)
            .filter(|resets| *resets > at && end.is_none_or(|end| *resets <= end))
            .min()
    }
}
