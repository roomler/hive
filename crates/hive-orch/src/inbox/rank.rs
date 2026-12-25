//! The order of the inbox: by what the wait costs (`docs/concepts/needs-you.md`, ordered by what
//! waiting costs).
//!
//! Three tiers. An item whose deadline, or the reset of a window that it is about, falls within
//! [`HORIZON_MILLIS`] comes first, the nearest first: after that time the answer no longer counts,
//! or the work that it holds up would have used the old window and now waits into the new one. A
//! limit item is about its own window; any other item is about the windows with room on the
//! accounts of the sessions of the agents that it blocks ([`Facts::resets_at`]).
//! Every other item follows by its pressure, the largest first: the money at risk within the
//! horizon, which is what writing the context again costs for each blocked session whose cache
//! goes cold within it, and the blocked agents, each counted at [`AGENT_MINUTE`] for each minute of
//! the horizon. An item that the person put aside comes after every other, the nearest end of its
//! deferral first, until that end. Items of one place in their tier go by the time they were
//! raised and then by id.
//!
//! An agent is blocked by an item where it asked it and has not ended, or where it is an ancestor
//! of an agent that the item blocks, stands, and has no child that works: it waits for nothing but
//! its children. An item with no agent blocks the agents of its run that neither work nor ended,
//! and an item with no run blocks none.
//!
//! The order depends only on the items that wait, the facts and `now`: never on the order in which
//! the events came, which the projection of the inbox already does not keep, and never on a clock.

use core::cmp::Reverse;
use std::collections::BTreeSet;

use hive_core::cost::Money;
use hive_core::id::{AgentId, RunId};
use hive_core::needs::NeedsYouId;
use hive_core::time::{Duration, Timestamp};

use super::give::to_be_given;
use super::item::{Entry, Number, State};
use super::record::Inbox;

/// How far ahead the order looks: fifteen minutes, in milliseconds.
pub const HORIZON_MILLIS: u64 = 15 * 60 * 1000;

/// The minutes of the horizon.
const HORIZON_MINUTES: u64 = HORIZON_MILLIS / 60_000;

/// How far ahead the order looks, as a duration.
pub fn horizon() -> Duration {
    Duration::from_millis(HORIZON_MILLIS).expect("fifteen minutes is a duration")
}

/// What a blocked agent counts for each minute that it stands, in micro-dollars: one cent.
pub const AGENT_MINUTE: u64 = 10_000;

/// Where an agent stands, as the order needs it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Standing {
    /// Its session runs a turn, starts or compacts.
    Works,
    /// Its session is idle or waits, or it has no session yet.
    Stands,
    /// It ended, or its session ended or was lost.
    Ended,
}

/// The cache of an agent's live session, where it is warm, as the projection of cost gives it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cache {
    /// When it goes cold.
    pub cold_at: Timestamp,
    /// What the next message costs on a cold cache, or `None` where the price table prices no
    /// such write.
    pub cold_start: Option<Money>,
}

/// What the order reads besides the inbox: the tree, the states of the sessions, their caches
/// and the windows of the accounts. The daemon gives them from the projections of the hub
/// ([`super::facts::StoreFacts`]), and a test from a table.
pub trait Facts {
    /// The parent of an agent.
    fn parent(&self, agent: AgentId) -> Option<AgentId>;
    /// The children of an agent.
    fn children(&self, agent: AgentId) -> Vec<AgentId>;
    /// The agents of a run.
    fn agents(&self, run: RunId) -> Vec<AgentId>;
    /// Where an agent stands at `at`.
    fn standing(&self, agent: AgentId, at: Timestamp) -> Standing;
    /// The cache of an agent's live session at `at`, or `None` where none is warm or known.
    fn cache(&self, agent: AgentId, at: Timestamp) -> Option<Cache>;
    /// When a window that an item is about resets, as known at `at`, or `None`: for a limit item,
    /// the window of its limit; for any other, the earliest reset after `at` and within the
    /// horizon of a window with room on the accounts of the live sessions of `blocked`, the agents
    /// that it blocks.
    fn resets_at(&self, entry: &Entry, blocked: &[AgentId], at: Timestamp) -> Option<Timestamp>;
}

/// What a wait costs, as the order and the line of an item read it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Pressure {
    /// The agents it blocks, by id.
    pub blocked: Vec<AgentId>,
    /// The first time a blocked session's cache goes cold within the horizon.
    pub cold_first: Option<Timestamp>,
    /// What writing the context again costs for the blocked sessions whose caches go cold within
    /// the horizon: what a late answer costs.
    pub late_costs: Money,
    /// Whether a cache at risk has no price, so that `late_costs` counts less than it costs.
    pub unpriced: bool,
}

impl Pressure {
    /// The weight of the pressure in micro-dollars: the money at risk, and each blocked agent at
    /// [`AGENT_MINUTE`] for each minute of the horizon.
    pub fn weight(&self) -> u64 {
        let agents = u64::try_from(self.blocked.len()).unwrap_or(u64::MAX);
        agents
            .saturating_mul(AGENT_MINUTE.saturating_mul(HORIZON_MINUTES))
            .saturating_add(self.late_costs.micros())
    }
}

/// The tier of an item. The order of the variants is the order of the tiers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Tier {
    /// Its deadline or its window's reset falls within the horizon, or has passed.
    Due {
        /// That time.
        at: Timestamp,
    },
    /// Every other item, by its pressure in micro-dollars, the largest first.
    Costly {
        /// The pressure, as money.
        weight: Reverse<u64>,
    },
    /// Put aside by the person.
    Aside {
        /// Until when.
        until: Timestamp,
    },
}

/// One item in its place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ranked {
    /// The item.
    pub item: NeedsYouId,
    /// Its number.
    pub number: Number,
    /// Its tier.
    pub tier: Tier,
    /// What its wait costs.
    pub pressure: Pressure,
}

/// The agents an item blocks at `at`, by id.
pub fn blocked(entry: &Entry, facts: &dyn Facts, at: Timestamp) -> Vec<AgentId> {
    let mut blocked = BTreeSet::new();
    match (entry.agent, entry.run) {
        (Some(asker), _) => {
            if facts.standing(asker, at) == Standing::Ended {
                return Vec::new();
            }
            blocked.insert(asker);
            let mut child = asker;
            // A ring of agents that name each other as parents ends the walk where it comes back.
            while let Some(parent) = facts.parent(child) {
                let waits = facts.standing(parent, at) == Standing::Stands
                    && facts
                        .children(parent)
                        .into_iter()
                        .all(|other| facts.standing(other, at) != Standing::Works);
                if !waits || !blocked.insert(parent) {
                    break;
                }
                child = parent;
            }
        }
        (None, Some(run)) => {
            blocked.extend(
                facts
                    .agents(run)
                    .into_iter()
                    .filter(|agent| facts.standing(*agent, at) == Standing::Stands),
            );
        }
        (None, None) => {}
    }
    blocked.into_iter().collect()
}

/// What an item's wait costs at `now`: the agents it blocks, and the caches of theirs that go
/// cold after `now` and within the horizon. A cache that is cold already is no longer at risk.
pub fn pressure(entry: &Entry, facts: &dyn Facts, now: Timestamp) -> Pressure {
    let blocked = blocked(entry, facts, now);
    let end = now.checked_add(horizon());
    let mut pressure = Pressure::default();
    for agent in &blocked {
        let Some(cache) = facts.cache(*agent, now) else {
            continue;
        };
        if cache.cold_at <= now || end.is_some_and(|end| cache.cold_at > end) {
            continue;
        }
        pressure.cold_first = Some(
            pressure
                .cold_first
                .map_or(cache.cold_at, |first| first.min(cache.cold_at)),
        );
        match cache.cold_start {
            // A sum past what money holds is no sum of caches: it keeps the largest it reached.
            Some(cost) => {
                pressure.late_costs = pressure
                    .late_costs
                    .checked_add(cost)
                    .unwrap_or(pressure.late_costs);
            }
            None => pressure.unpriced = true,
        }
    }
    pressure.blocked = blocked;
    pressure
}

/// The tier of an item at `now`, with its pressure.
pub fn tier(entry: &Entry, pressure: &Pressure, facts: &dyn Facts, now: Timestamp) -> Tier {
    if let Some(deferral) = entry.deferred.filter(|_| entry.deferred_at(now)) {
        return Tier::Aside {
            until: deferral.until,
        };
    }
    let resets = facts.resets_at(entry, &pressure.blocked, now);
    let end = now.checked_add(horizon());
    let due = [entry.raised.deadline, resets]
        .into_iter()
        .flatten()
        .filter(|at| end.is_none_or(|end| *at <= end))
        .min();
    match due {
        Some(at) => Tier::Due { at },
        None => Tier::Costly {
            weight: Reverse(pressure.weight()),
        },
    }
}

/// The items that wait for the person, in the order of the inbox at `now`.
pub fn rank(inbox: &Inbox, facts: &dyn Facts, now: Timestamp) -> Vec<Ranked> {
    rank_with(inbox, facts, &|_| false, now)
}

/// Whether an answered permission is under way still: its request waits, and its session may not have the
/// answer, which `under_way` says of an item from what became of each of its answers.
pub fn waits_on(inbox: &Inbox, entry: &Entry, under_way: &dyn Fn(&Entry) -> bool) -> bool {
    matches!(entry.state(), State::Answered(_)) && to_be_given(inbox, entry) && under_way(entry)
}

/// [`rank`], and with those items each answered permission that is under way still ([`waits_on`]). It stands
/// where it stood, since its session waits on.
pub fn rank_with(
    inbox: &Inbox,
    facts: &dyn Facts,
    under_way: &dyn Fn(&Entry) -> bool,
    now: Timestamp,
) -> Vec<Ranked> {
    let mut placed: Vec<(Tier, Timestamp, Ranked)> = inbox
        .waiting()
        .into_iter()
        .chain((inbox.answered().into_iter()).filter(|entry| waits_on(inbox, entry, under_way)))
        .filter_map(|entry| {
            let number = inbox.number(entry.raised.id)?;
            let pressure = pressure(&entry, facts, now);
            let tier = tier(&entry, &pressure, facts, now);
            let ranked = Ranked {
                item: entry.raised.id,
                number,
                tier,
                pressure,
            };
            Some((tier, entry.raised_at, ranked))
        })
        .collect();
    placed.sort_by_key(|(tier, raised_at, ranked)| (*tier, *raised_at, ranked.item));
    placed.into_iter().map(|(_, _, ranked)| ranked).collect()
}
