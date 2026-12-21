//! The rate of escalation per route: of the work whose tier a route gave, how much was tried again
//! one rung up its ladder.
//!
//! It is read from the decisions that the router recorded at `advise` and `enforce`, each with the
//! agent of its envelope, whose session or whose work it placed. A decision whose tier a route gave
//! is a first try of that route (`TierSource::Rule`), and one whose tier the route's ladder gave is
//! an escalation of it (`TierSource::Escalation`). A decision at `shadow` placed nothing and is not
//! counted, and a decision whose tier no route gave belongs to no route. A route is named by its
//! name and the project that declares it, so two routes of one name in two projects are two routes.
//!
//! A rotation is no new try: the next session of an agent goes on with the same work and gets a
//! decision of its own, with the source of the tier before it. So the first try of a route counts
//! once for an agent, however many sessions the agent went through. The next session of an agent
//! whose work escalated keeps its retry, so its source is `Escalation` again, at the same tier: an
//! escalation counts once for an agent and a tier, which are one rung of the ladder, since a climb
//! never comes back to a tier.
//!
//! A retry names no first try, so the rate of a route is its escalations over its first tries.
//! With a ladder of one rung that is the share of its first tries that were tried again; with a
//! longer ladder one first try may escalate more than once. A failure that raised an item in place
//! of a retry, as at the last rung or beyond the budget, is not in it. At `advise` the person or the
//! coordinator may have passed the choice over, which the decision does not say, so a route whose
//! advice is often not taken shows a lower rate than its work had. The analyser turns a rate into
//! proposals for the router's file: a route whose work escalates often gives too cheap a tier.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::placement::{Decided, Level};
use hive_core::id::{AgentId, ProjectId};
use hive_core::name::RuleName;
use hive_core::placement::{Tier, TierSource};

/// A route, by its name and the project whose router's file declares it, or `None` for a route of
/// the installation's own.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct RouteRef {
    /// The name of the route.
    pub rule: RuleName,
    /// The project that declares it, or `None` for the installation's own.
    pub project: Option<ProjectId>,
}

/// The work that one route placed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Rate {
    /// The route.
    pub route: RouteRef,
    /// The first tries whose tier the route gave, each once however often its agent rotated.
    pub tried: u64,
    /// The retries whose tier its ladder gave, each once however often its agent rotated.
    pub escalated: u64,
}

impl Rate {
    /// The escalations per thousand first tries, rounded down, or `None` where the route has no
    /// first try.
    pub fn per_mille(&self) -> Option<u64> {
        (self.tried > 0).then(|| self.escalated.saturating_mul(1000) / self.tried)
    }
}

/// The agents that a route placed: those that it gave a first try, and the tiers to which its
/// ladder took each that escalated.
#[derive(Default)]
struct Placed {
    tried: BTreeSet<AgentId>,
    escalated: BTreeMap<AgentId, Vec<Tier>>,
}

/// The rate of each route that placed work at `advise` or `enforce`, in the order of the routes:
/// by name, then by project, the installation's own first. Each decision comes with the agent of
/// its envelope, in any order.
pub fn rates<'a>(decisions: impl IntoIterator<Item = (AgentId, &'a Decided)>) -> Vec<Rate> {
    let mut counted: BTreeMap<RouteRef, Placed> = BTreeMap::new();
    for (agent, decided) in decisions {
        if decided.level == Level::Shadow {
            continue;
        }
        let (rule, project, escalation) = match &decided.placement.reason.tier {
            TierSource::Rule { rule, project } => (rule, project, false),
            TierSource::Escalation { rule, project } => (rule, project, true),
            TierSource::Role { .. }
            | TierSource::Template { .. }
            | TierSource::Workflow { .. }
            | TierSource::Default {}
            | TierSource::Person { .. } => continue,
        };
        let route = RouteRef {
            rule: rule.clone(),
            project: *project,
        };
        let placed = counted.entry(route).or_default();
        if escalation {
            let tiers = placed.escalated.entry(agent).or_default();
            if !tiers.contains(&decided.placement.tier) {
                tiers.push(decided.placement.tier);
            }
        } else {
            placed.tried.insert(agent);
        }
    }
    counted
        .into_iter()
        .map(|(route, placed)| Rate {
            route,
            tried: number(placed.tried.len()),
            escalated: number(placed.escalated.values().map(Vec::len).sum()),
        })
        .collect()
}

/// A count of things held in memory.
fn number(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use hive_core::id::{RANDOM_BYTES, SessionId, WorkspaceId};

    use super::*;
    use crate::contract::{Decision, For, NodeState, Router as _, State};
    use crate::escalate::after;
    use crate::escalate::tests::{
        NOW, at, chosen, declared, harness, policy, project, reviewer, reviewers, rule,
    };
    use crate::rules::Rules;

    fn agent(seed: u8) -> AgentId {
        AgentId::new(at(NOW), [seed; RANDOM_BYTES])
    }

    fn decided(level: Level, source: TierSource) -> Decided {
        Decided {
            placement: chosen(Tier::Standard, source),
            level,
        }
    }

    /// The decisions, each for an agent of its own.
    fn apart(decisions: &[Decided]) -> Vec<(AgentId, &Decided)> {
        (1..).map(agent).zip(decisions).collect()
    }

    fn first(name: &str, of: Option<u8>) -> TierSource {
        TierSource::Rule {
            rule: rule(name),
            project: of.map(project),
        }
    }

    fn again(name: &str, of: Option<u8>) -> TierSource {
        TierSource::Escalation {
            rule: rule(name),
            project: of.map(project),
        }
    }

    fn route(name: &str, of: Option<u8>) -> RouteRef {
        RouteRef {
            rule: rule(name),
            project: of.map(project),
        }
    }

    #[test]
    fn a_route_counts_its_first_tries_and_its_escalations_at_advise_and_enforce() {
        let decisions = [
            decided(Level::Enforce, first("reviewers", Some(1))),
            decided(Level::Enforce, first("reviewers", Some(1))),
            decided(Level::Advise, first("reviewers", Some(1))),
            decided(Level::Enforce, first("reviewers", Some(1))),
            decided(Level::Enforce, again("reviewers", Some(1))),
            // In shadow nothing was placed, so nothing escalated.
            decided(Level::Shadow, first("reviewers", Some(1))),
            decided(Level::Shadow, again("reviewers", Some(1))),
            // No route gave these tiers.
            decided(Level::Enforce, TierSource::Default {}),
        ];
        let rates = rates(apart(&decisions));
        assert_eq!(
            rates,
            vec![Rate {
                route: route("reviewers", Some(1)),
                tried: 4,
                escalated: 1,
            }]
        );
        assert_eq!(rates[0].per_mille(), Some(250));
    }

    /// Records a decision at `enforce`, and gives it back.
    fn enforced(log: &mut Vec<Decided>, decision: Decision) -> Decision {
        let record = decision
            .clone()
            .record(Level::Enforce)
            .unwrap_or_else(|why| panic!("a launch is recorded at enforce: {why}"));
        log.push(record);
        decision
    }

    #[test]
    fn a_rotation_is_no_new_try_and_no_new_escalation() {
        let router = Rules::new(policy(vec![reviewers()]));
        let harnesses = declared();
        let mut asked = reviewer();
        let workspace = WorkspaceId::new(at(NOW), [4; RANDOM_BYTES]);
        asked.for_ = For::Launch;
        asked.workspaces.push(workspace);
        let mut node = NodeState::new(chosen(Tier::Deep, TierSource::Default {}).node);
        node.harnesses.push(harness());
        node.workspaces.push(workspace);
        let nodes = [node];
        let state = State::new(at(NOW), &harnesses, &[], &nodes);
        let mut log = Vec::new();
        // One step: launched, rotated three times, failed its check, tried again one rung up, and
        // rotated twice more with its retry kept.
        let place = |asked: &crate::contract::Request| {
            router
                .route(asked, &state)
                .unwrap_or_else(|why| panic!("a placement: {why}"))
        };
        let mut last = enforced(&mut log, place(&asked));
        let rotated = |last: &Decision, seed: u8| For::Rotation {
            of: SessionId::new(at(NOW), [seed; RANDOM_BYTES]),
            placement: last
                .chosen()
                .placement()
                .unwrap_or_else(|why| panic!("a chosen placement: {why}")),
        };
        for seed in 1..=3 {
            asked.for_ = rotated(&last, seed);
            last = enforced(&mut log, place(&asked));
            assert!(last.chosen().reason.keeps_any(), "a rotation keeps a part");
        }
        asked.retry = crate::escalate::retry(last.chosen());
        let again = after(&router, &asked, last.chosen(), &state)
            .unwrap_or_else(|raise| panic!("the retry is placed: {raise:?}"));
        last = enforced(&mut log, again);
        for seed in 4..=5 {
            asked.for_ = rotated(&last, seed);
            last = enforced(&mut log, place(&asked));
            assert!(
                matches!(last.chosen().reason.tier, TierSource::Escalation { .. }),
                "a rotation that keeps its retry is decided by the ladder again"
            );
        }
        assert_eq!(log.len(), 7);
        let rates = rates(log.iter().map(|decided| (agent(1), decided)));
        assert_eq!(
            rates,
            vec![Rate {
                route: route("reviewers", Some(1)),
                tried: 1,
                escalated: 1,
            }],
            "one step that failed once"
        );
        assert_eq!(rates[0].per_mille(), Some(1000));
    }

    #[test]
    fn an_agent_that_climbs_two_rungs_escalates_twice() {
        let climbed = |tier: Tier| Decided {
            placement: chosen(tier, again("reviewers", Some(1))),
            level: Level::Enforce,
        };
        let log = [
            decided(Level::Enforce, first("reviewers", Some(1))),
            climbed(Tier::Deep),
            climbed(Tier::Deep),
            climbed(Tier::Max),
        ];
        let rates = rates(log.iter().map(|decided| (agent(1), decided)));
        assert_eq!((rates[0].tried, rates[0].escalated), (1, 2));
    }

    #[test]
    fn two_routes_of_one_name_in_two_projects_are_two_routes_in_order() {
        let decisions = [
            decided(Level::Enforce, first("reviewers", Some(2))),
            decided(Level::Enforce, again("reviewers", Some(2))),
            decided(Level::Enforce, first("coordinators", None)),
            decided(Level::Enforce, first("reviewers", Some(1))),
            decided(Level::Enforce, first("reviewers", None)),
        ];
        let got: Vec<(RouteRef, u64, u64)> = rates(apart(&decisions))
            .into_iter()
            .map(|rate| (rate.route, rate.tried, rate.escalated))
            .collect();
        let mut want = vec![
            (route("coordinators", None), 1, 0),
            (route("reviewers", None), 1, 0),
            (route("reviewers", Some(1)), 1, 0),
            (route("reviewers", Some(2)), 1, 1),
        ];
        want.sort();
        assert_eq!(got, want);
        assert_eq!(got[0].0, route("coordinators", None), "by name first");
        assert_eq!(
            got[1].0,
            route("reviewers", None),
            "the installation's own first"
        );
    }

    #[test]
    fn a_rate_with_no_first_try_says_nothing_and_a_long_ladder_may_pass_a_thousand() {
        let none = Rate {
            route: route("nightly", None),
            tried: 0,
            escalated: 2,
        };
        assert_eq!(none.per_mille(), None);
        let twice = Rate {
            route: route("nightly", None),
            tried: 1,
            escalated: 2,
        };
        assert_eq!(twice.per_mille(), Some(2000));
        let third = Rate {
            route: route("nightly", None),
            tried: 3,
            escalated: 1,
        };
        assert_eq!(third.per_mille(), Some(333), "rounded down");
    }
}
