//! The rules: the router of the contract (`crate::contract::Router`), and the policy that it is
//! made with.
//!
//! [`Rules`] keeps the doc of `Router` part by part, each part a small pure function of its own
//! module, so that a test can reach each and a mutant of each is seen:
//!
//! - [`matcher`]: the tier, from a retry's ladder, the first route that matches, or the default.
//! - [`constraints`]: the harness, the budget, and the account, the node and the workspace of each
//!   kind of request.
//! - [`reason`]: the reason of the placement, part by part, for what the placement is for.
//! - [`order`]: the policy of a request, made from the router's files along the project tree:
//!   the pins from the top down, then the other rules from the nearest up, then the dials.
//! - [`files`]: those files as a snapshot of the registry holds them, and the spellings of the
//!   models of the price table.
//! - [`ways`]: which of them place a request while the files of the projects disagree.
//! - [`stood`]: where the files place a project, held against the place that it had.
//!
//! Nothing here reads a clock, a file, the environment or a store, and nothing here holds a hash
//! map or a floating point number: every input is a value handed in, every list is a `Vec` in the
//! order given or a `BTreeMap`/`BTreeSet` in the order of its keys, and nothing keeps a value from one
//! call to the next. The test `the_router_reads_nothing_but_its_input` holds every source of the
//! router but its contract to that word by word.

pub mod constraints;
#[cfg(test)]
pub(crate) mod draw;
pub mod files;
pub mod matcher;
pub mod order;
pub mod reason;
pub mod stood;
pub mod ways;

use crate::contract::{Decision, NoPlacement, Policy, Request, Router, State};

/// The router of phase 1: the first route that matches gives the tier, and the constraints that
/// the contract names pick the rest.
#[derive(Clone, Debug)]
pub struct Rules {
    policy: Policy,
}

impl Rules {
    /// The policy it routes by.
    pub fn policy(&self) -> &Policy {
        &self.policy
    }
}

impl Router for Rules {
    fn new(policy: Policy) -> Self {
        Self { policy }
    }

    /// The tier ([`matcher::tier`]), then the harness ([`constraints::harness`]), then the budget
    /// ([`constraints::budget`]), then the place ([`constraints::place`]), then the reason
    /// ([`reason::of`]), each in turn, the first that refuses giving the [`NoPlacement`].
    fn route(&self, request: &Request, state: &State<'_>) -> Result<Decision, NoPlacement> {
        let tiered = matcher::tier(&self.policy, request)?;
        let harness = constraints::harness(&self.policy, request, state, &tiered)?;
        let budgeted = constraints::budget(&self.policy, state, &harness.name, &tiered)?;
        let place = constraints::place(request, state, &harness.name, budgeted.tier)?;
        let dial = constraints::dial(&self.policy, &harness.name, budgeted.tier, &place)?;
        let chosen = reason::of(&tiered, &harness, &budgeted, &place, dial);
        // The steps keep the rules of a chosen placement by construction: a downgrade goes to a
        // tier that costs less, never `max`, and an account comes with its source. The suite holds
        // it over every drawn world, so this refusal is never given.
        Decision::new(request, chosen).map_err(|_| NoPlacement::NoNode)
    }
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::matcher::{escalated, matched, next_rung, rule_source, tier};
    use super::{Rules, constraints, draw, reason};
    use crate::contract::{NoPlacement, Router};

    proptest! {
        #![proptest_config(config())]

        /// Every request gets a tier: of the first route that matches it, named by the route,
        /// and else of the default.
        #[test]
        fn matched_is_total((_, policy, request) in draw::asked()) {
            let got = matched(&policy, &request);
            let first = policy.routes.iter().position(|route| route.when.matches(&request));
            prop_assert!(!got.retry);
            match (first, got.route) {
                (Some(at), Some(route)) => {
                    prop_assert_eq!(route, &policy.routes[at]);
                    prop_assert_eq!(got.tier, route.tier);
                    prop_assert_eq!(got.source, rule_source(route));
                }
                (None, None) => {
                    prop_assert_eq!(got.tier, policy.default);
                    prop_assert_eq!(got.source, hive_core::placement::TierSource::Default {});
                }
                (first, route) => {
                    prop_assert!(false, "the first match is {:?}, and the matcher gave {:?}", first, route);
                }
            }
        }

        /// The tier of a request is the same twice, and the same from a copy of the policy and the
        /// request.
        #[test]
        fn tier_is_the_same_twice((_, policy, request) in draw::asked()) {
            let (policy_again, request_again) = (policy.clone(), request.clone());
            let once = tier(&policy, &request);
            let twice = tier(&policy, &request);
            let copied = tier(&policy_again, &request_again);
            prop_assert_eq!(&once, &twice);
            prop_assert_eq!(&once, &copied);
        }

        /// The first match of a request is the same twice, and the same from a copy.
        #[test]
        fn matched_is_the_same_twice((_, policy, request) in draw::asked()) {
            let (policy_again, request_again) = (policy.clone(), request.clone());
            let once = matched(&policy, &request);
            let twice = matched(&policy, &request);
            let copied = matched(&policy_again, &request_again);
            prop_assert_eq!(&once, &twice);
            prop_assert_eq!(&once, &copied);
        }

        /// The rung of a retry is the same twice, and the same from a copy.
        #[test]
        fn escalated_is_the_same_twice((_, policy, request) in draw::asked()) {
            prop_assume!(request.retry.is_some());
            let policy_again = policy.clone();
            if let Some(retry) = &request.retry {
                let retry_again = retry.clone();
                let once = escalated(&policy, retry);
                let twice = escalated(&policy, retry);
                let copied = escalated(&policy_again, &retry_again);
                prop_assert_eq!(&once, &twice);
                prop_assert_eq!(&once, &copied);
            }
        }

        /// The next rung of each tier on every route is the same twice, and so is the source that
        /// each route gives.
        #[test]
        fn next_rung_and_rule_source_are_the_same_twice((_, policy, _) in draw::asked()) {
            for route in &policy.routes {
                let copy = route.clone();
                for failed in draw::TIERS {
                    let once = next_rung(route, failed);
                    let twice = next_rung(route, failed);
                    prop_assert_eq!(once, twice);
                    prop_assert_eq!(once, next_rung(&copy, failed));
                }
                let once = rule_source(route);
                let twice = rule_source(route);
                prop_assert_eq!(&once, &twice);
                prop_assert_eq!(&once, &rule_source(&copy));
            }
        }

        /// A route that does not match a request, put anywhere up to the first route that matches
        /// it, changes nothing of the first match.
        #[test]
        fn a_rule_placed_before_the_first_match_that_does_not_match_changes_nothing(
            ((_, policy, request), extra, at) in draw::asked().prop_flat_map(|(pools, policy, request)| {
                let extra = draw::route(&pools);
                (Just((pools, policy, request)), extra, any::<usize>())
            })
        ) {
            prop_assume!(!extra.when.matches(&request));
            let first = policy
                .routes
                .iter()
                .position(|route| route.when.matches(&request))
                .unwrap_or(policy.routes.len());
            let mut placed = policy.clone();
            placed.routes.insert(at % (first + 1), extra);
            prop_assert_eq!(matched(&placed, &request), matched(&policy, &request));
        }
    }

    crate::router_suite!(Rules);

    /// The worlds that the properties above draw reach every kind of decision and refusal, so that
    /// none of them holds over a share of the worlds that misses what it is about.
    #[test]
    fn the_worlds_reach_every_kind_of_decision() {
        use proptest::strategy::ValueTree;
        use proptest::test_runner::TestRunner;

        use crate::contract::For;
        use hive_core::placement::{AccountSource, HarnessSource};

        const WHAT: [&str; 13] = [
            "a launch placed",
            "a worker placed",
            "a rotation placed",
            "an observed session placed",
            "a harness that fits",
            "a downgrade",
            "a rotation that keeps its account",
            "a launch among two entries of one node",
            "no node",
            "every account used up",
            "no harness",
            "over the budget",
            "the ladder climbed",
        ];
        let mut reached = [0_u32; WHAT.len()];
        let mut runner = TestRunner::new(config());
        let worlds = draw::world();
        for _ in 0..config().cases {
            let world = worlds
                .new_tree(&mut runner)
                .unwrap_or_else(|error| panic!("a world: {error}"))
                .current();
            let mut seen = Vec::new();
            match decided(&world) {
                Ok(decision) => {
                    let chosen = decision.chosen();
                    seen.push(match world.request.for_ {
                        For::Launch => 0,
                        For::Worker { .. } => 1,
                        For::Rotation { .. } => 2,
                        For::Observed { .. } => 3,
                    });
                    if chosen.reason.harness == Some(HarnessSource::Fit {}) {
                        seen.push(4);
                    }
                    if chosen.reason.downgraded_from.is_some() {
                        seen.push(5);
                    }
                    let rotation = matches!(world.request.for_, For::Rotation { .. });
                    if rotation && chosen.reason.account == Some(AccountSource::Kept {}) {
                        seen.push(6);
                    }
                    let twice = world
                        .nodes
                        .iter()
                        .filter(|node| node.node == chosen.node)
                        .count()
                        > 1;
                    if matches!(world.request.for_, For::Launch) && twice {
                        seen.push(7);
                    }
                }
                Err(NoPlacement::NoNode) => seen.push(8),
                Err(NoPlacement::UsedUp { .. }) => seen.push(9),
                Err(NoPlacement::NoHarness { .. }) => seen.push(10),
                Err(NoPlacement::OverBudget) => seen.push(11),
                Err(NoPlacement::LadderDone { .. }) => seen.push(12),
            }
            for at in seen {
                reached[at] += 1;
            }
        }
        for (at, count) in reached.iter().enumerate() {
            assert!(
                *count > 0,
                "No drawn world gives {}. Next: mend the worlds of crates/hive-router/src/rules/draw.rs",
                WHAT[at]
            );
        }
    }

    /// What one router decides for a world.
    fn decided(world: &draw::World) -> Result<crate::contract::Decision, NoPlacement> {
        Rules::new(world.policy.clone()).route(&world.request, &world.state())
    }

    /// A world with its nodes in another order.
    fn shuffled_nodes(world: &draw::World, by: usize) -> draw::World {
        let mut other = world.clone();
        other.nodes.reverse();
        let len = other.nodes.len();
        other.nodes.rotate_left(by % len.max(1));
        for node in &mut other.nodes {
            node.harnesses.reverse();
            node.workspaces.reverse();
        }
        other
    }

    proptest! {
        #![proptest_config(config())]

        /// One router decides a world twice alike, and a router of a copy of the policy decides a
        /// copy of the world alike.
        #[test]
        fn route_is_the_same_twice(world in draw::world()) {
            let router = Rules::new(world.policy.clone());
            let once = router.route(&world.request, &world.state());
            let twice = router.route(&world.request, &world.state());
            let copy = world.clone();
            let copied = Rules::new(copy.policy.clone()).route(&copy.request, &copy.state());
            prop_assert_eq!(&once, &twice);
            prop_assert_eq!(&once, &copied);
        }

        /// The contract gives the order of the nodes, of the harnesses and workspaces of a node and
        /// of the profiles of an account no part, so another order decides alike. The order of the
        /// accounts is the person's and decides which one is taken, but not a refusal that names
        /// no node or every account used up. The order of the declarations decides only a harness
        /// that the router takes because it fits.
        #[test]
        fn route_ignores_the_order_of_nodes_accounts_and_harness_declarations_where_the_contract_says_so(
            world in draw::world(),
            by in any::<usize>(),
        ) {
            let got = decided(&world);
            prop_assert_eq!(&decided(&shuffled_nodes(&world, by)), &got, "the nodes in another order");
            let mut profiles = world.clone();
            for account in &mut profiles.accounts {
                account.profiles.reverse();
            }
            prop_assert_eq!(&decided(&profiles), &got, "the profiles in another order");
            if matches!(got, Err(NoPlacement::NoNode | NoPlacement::UsedUp { .. })) {
                let mut accounts = world.clone();
                accounts.accounts.reverse();
                prop_assert_eq!(&decided(&accounts), &got, "the accounts in another order");
            }
            let chose = tier(&world.policy, &world.request).and_then(|tiered| {
                constraints::harness(&world.policy, &world.request, &world.state(), &tiered)
            });
            let fit = Ok(Some(hive_core::placement::HarnessSource::Fit {}));
            if chose.map(|harness| harness.source) != fit {
                let mut declarations = world.clone();
                declarations.harnesses.reverse();
                prop_assert_eq!(&decided(&declarations), &got, "the declarations in another order");
            }
        }

        /// A route that does not match a request and is not the route its retry names, put
        /// anywhere up to the first route that matches it, changes nothing of the decision.
        #[test]
        fn a_rule_placed_before_the_first_match_that_does_not_match_changes_nothing_of_the_placement(
            (world, extra, at) in draw::world().prop_flat_map(|world| {
                let pools = draw::Pools {
                    harnesses: world.policy.dials.iter().map(|dial| dial.harness.clone()).chain(world.harnesses.iter().map(|d| d.harness.clone())).collect(),
                    rules: world.policy.routes.iter().map(|route| route.name.clone()).chain(core::iter::once("inserted".parse().unwrap_or_else(|error| panic!("{error:?}")))).collect(),
                    project: world.request.project,
                    ancestors: world.policy.routes.iter().filter_map(|route| route.project).collect(),
                };
                (Just(world), draw::route(&pools), any::<usize>())
            })
        ) {
            prop_assume!(!extra.when.matches(&world.request));
            let named = world
                .request
                .retry
                .as_ref()
                .is_some_and(|retry| retry.rule == extra.name && retry.project == extra.project);
            prop_assume!(!named);
            let first = world
                .policy
                .routes
                .iter()
                .position(|route| route.when.matches(&world.request))
                .unwrap_or(world.policy.routes.len());
            let mut placed = world.clone();
            placed.policy.routes.insert(at % (first + 1), extra);
            prop_assert_eq!(decided(&placed), decided(&world));
        }

        /// Each step of the router gives one answer twice, and the same from a copy of its input.
        #[test]
        fn every_step_of_the_router_gives_one_answer_twice(world in draw::world()) {
            let copy = world.clone();
            let (state, again) = (world.state(), copy.state());
            let (policy, request) = (&world.policy, &world.request);
            let tiered = tier(policy, request);
            prop_assert_eq!(&tiered, &tier(&copy.policy, &copy.request));
            let Ok(tiered) = tiered else { return Ok(()) };
            let harness = constraints::harness(policy, request, &state, &tiered);
            prop_assert_eq!(&harness, &constraints::harness(policy, request, &state, &tiered));
            prop_assert_eq!(&harness, &constraints::harness(&copy.policy, &copy.request, &again, &tiered));
            for name in world.harnesses.iter().map(|declaration| &declaration.harness) {
                let fits = constraints::fits(policy, &state, request, name, tiered.tier);
                prop_assert_eq!(fits, constraints::fits(&copy.policy, &again, &copy.request, name, tiered.tier));
            }
            let Ok(harness) = harness else { return Ok(()) };
            let budgeted = constraints::budget(policy, &state, &harness.name, &tiered);
            prop_assert_eq!(&budgeted, &constraints::budget(&copy.policy, &again, &harness.name, &tiered));
            let Ok(budgeted) = budgeted else { return Ok(()) };
            let place = constraints::place(request, &state, &harness.name, budgeted.tier);
            prop_assert_eq!(&place, &constraints::place(&copy.request, &again, &harness.name, budgeted.tier));
            let nodes: Vec<_> = world.nodes.iter().map(|node| node.node).collect();
            let account = constraints::first_account(&state, &harness.name, &nodes);
            prop_assert_eq!(account, constraints::first_account(&again, &harness.name, &nodes));
            let Ok(place) = place else { return Ok(()) };
            let dial = constraints::dial(policy, &harness.name, budgeted.tier, &place);
            prop_assert_eq!(&dial, &constraints::dial(&copy.policy, &harness.name, budgeted.tier, &place));
            let Ok(dial) = dial else { return Ok(()) };
            let chosen = reason::of(&tiered, &harness, &budgeted, &place, dial.clone());
            prop_assert_eq!(chosen, reason::of(&tiered, &harness, &budgeted, &place, dial));
        }
    }
}
