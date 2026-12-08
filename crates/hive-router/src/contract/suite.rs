//! The tests every router passes, written once.
//!
//! A router's crate runs them with one line in a test module, naming its router type:
//! `hive_router::router_suite!(MyRouter);`. It names this crate with the feature under its
//! `[dev-dependencies]` alone, `hive-router = { path = "../hive-router", features = ["suite"] }`,
//! so the binary holds no code of the suite and no generator. Each test of the suite becomes a test
//! of that crate by its name, and a test added here later runs there without a change.
//!
//! Every test is a property over generated worlds: a policy, a request, and a state of harnesses,
//! accounts, nodes, a cache and a budget, at any time. The routes of a policy are of the request's
//! project, of its ancestors and of the installation's own, with names drawn from a few, so that
//! routes of one name in two projects are common. The names, ids and models are drawn from the
//! generators of `hive-core`, and every runner is made from its one configuration,
//! `hive_core::strategy::config()`. The suite holds what a router decides against what the doc of
//! [`Router`] says it decides, part by part, the node of a launch among them. Some tests hold a
//! world again as it would be changed, with every time moved, with its list of nodes reversed,
//! with no order of accounts known, with every route moved to another project, or with a route of
//! the same name as a retry's put first, so that a rule is tried on more worlds than the share of
//! the drawn ones that it is about. A failing test says the rule that the router broke and where
//! it is written, what the router did and what the doc says, what to mend, and the smallest world
//! that shows it. A toy router runs the suite here.

use core::any::type_name;
use core::cell::Cell;
use core::fmt::Debug;
use std::collections::BTreeSet;

use hive_adapter::{AdapterLevel as Reach, Capability, Declaration, IdScope};
use hive_core::event::placement::Level;
use hive_core::event::{Data, Event, EventFields, Source};
use hive_core::id::{
    AccountId, AgentId, NodeId, PersonId, ProjectId, RunId, SessionId, WorkspaceId,
};
use hive_core::name::{HarnessName, RoleName, RuleName};
use hive_core::placement::{
    AccountRef, AccountSource, DialSetting, HarnessSource, NodeSource, Placement, PlacementFields,
    Reason, Tier, TierSource, WorkspaceSource,
};
use hive_core::strategy::{self as generate, config};
use hive_core::time::Timestamp;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{TestCaseError, TestError, TestRunner};

use super::decide::{Decision, NoPlacement, Router};
use super::policy::{Dial, PathPattern, Policy, Route, When};
use super::request::{For, Request, Retry, TaskKind};
use super::state::{AccountState, Headroom, NodeState, Share, State, Warm};

/// Makes every test of the suite a test of the calling crate, given a router type.
#[macro_export]
macro_rules! router_suite {
    ($router:ty) => {
        $crate::router_suite!(@tests $router;
            one_request_gives_one_decision,
            the_first_matching_route_gives_the_tier,
            the_default_gives_the_tier_where_no_route_matches,
            the_placement_names_the_route_that_gave_its_tier,
            a_route_is_named_with_the_project_that_declares_it,
            a_role_that_needs_a_capability_goes_only_where_it_is_declared,
            the_first_account_in_the_order_with_headroom_is_taken,
            every_account_used_up_gives_the_first_reset,
            a_node_without_the_workspace_is_not_chosen,
            the_node_that_runs_the_fewest_sessions_is_taken,
            a_downgrade_goes_to_a_tier_that_costs_less,
            nothing_is_downgraded_to_max,
            a_retry_goes_up_the_ladder_of_its_route,
            a_retry_climbs_the_ladder_of_its_route_and_not_of_a_namesake,
            a_warm_session_keeps_its_model_and_account,
            an_observed_session_is_decided_and_recorded_in_shadow,
            each_part_names_what_chose_it_for_what_the_placement_is,
            an_account_the_router_did_not_choose_is_left_out,
            a_worker_shares_its_parents_account_whether_known_or_not,
            the_router_reads_the_time_only_from_its_state,
            no_placement_is_given_but_where_none_fits,
        );
    };
    (@tests $router:ty; $($test:ident),* $(,)?) => {
        $(
            #[test]
            fn $test() {
                $crate::contract::suite::$test::<$router>();
            }
        )*
    };
}

/// Where the rules of the router are written.
const ROUTER: &str = "the doc of Router in crates/hive-router/src/contract/decide.rs";

/// Where the rule of the record is written.
const RECORD: &str = "the doc of Decision::record in crates/hive-router/src/contract/decide.rs";

// The tests.

/// A property: any request against any state, decided twice by one router and once by another of
/// the same policy, gives one decision.
pub fn one_request_gives_one_decision<R: Router>() {
    hold::<R>(
        "one_request_gives_one_decision",
        "the same request, policy and state give the same decision",
        ROUTER,
        |_| true,
        |world, got, _| {
            let again = R::new(world.policy.clone()).route(&world.request, &world.state());
            let twice = R::new(world.policy.clone());
            let (one, two) = (
                twice.route(&world.request, &world.state()),
                twice.route(&world.request, &world.state()),
            );
            if *got != again || one != two || *got != one {
                return Err(format!(
                    "It decided {got:#?}, then {again:#?} with a router of the same policy, and {one:#?} and {two:#?} with one router twice. Next: decide from the request, the policy and the state alone, and keep nothing between two decisions"
                ));
            }
            Ok(())
        },
    );
}

/// Of the routes that match a request, the first gives the tier, and a budget lowers it only by a
/// downgrade that names it.
pub fn the_first_matching_route_gives_the_tier<R: Router>() {
    hold::<R>(
        "the_first_matching_route_gives_the_tier",
        "the first route that matches gives the tier",
        ROUTER,
        |world| world.request.retry.is_none() && world.policy.first_match(&world.request).is_some(),
        |world, got, expected| compare(world, got, expected, &[Part::Tier]),
    );
}

/// Where no route matches, the policy's default gives the tier, and the reason says so.
pub fn the_default_gives_the_tier_where_no_route_matches<R: Router>() {
    hold::<R>(
        "the_default_gives_the_tier_where_no_route_matches",
        "where no route matches, the default gives the tier",
        ROUTER,
        |world| world.request.retry.is_none() && world.policy.first_match(&world.request).is_none(),
        |world, got, expected| compare(world, got, expected, &[Part::Tier]),
    );
}

/// The reason of every placement names what gave its tier: the route that matched by its name and
/// project, the default, or the route of a retry's ladder.
pub fn the_placement_names_the_route_that_gave_its_tier<R: Router>() {
    hold::<R>(
        "the_placement_names_the_route_that_gave_its_tier",
        "the reason names the route that gave the tier",
        ROUTER,
        |_| true,
        |world, got, expected| compare(world, got, expected, &[Part::TierSource]),
    );
}

/// Where a route gave the tier or the harness, the source names the route by its name and the
/// project whose routes file declares it, or none for a route of the installation's own: the
/// route's own project, which may be an ancestor of the request's, and never the request's project
/// in its place. Each world is held as it was drawn and again with every route and the retry moved
/// to another project, the routes of the installation's own among them, so that each world names
/// a project other than the request's and also the request's own.
pub fn a_route_is_named_with_the_project_that_declares_it<R: Router>() {
    /// That each source that names a route names the one the doc names.
    fn named(
        world: &World,
        got: &Result<Decision, NoPlacement>,
        expected: &Result<Expected, NoPlacement>,
    ) -> Result<(), String> {
        if let (Ok(decision), Ok(wanted)) = (got, expected) {
            let reason = &decision.chosen().reason;
            let sources = [
                (
                    "tier",
                    route_of_tier(&reason.tier),
                    route_of_tier(&wanted.tier_source),
                ),
                (
                    "harness",
                    reason.harness.as_ref().and_then(route_of_harness),
                    wanted.harness_source.as_ref().and_then(route_of_harness),
                ),
            ];
            for (part, named, gave) in sources {
                if let Some((rule, project)) = gave
                    && named != Some((rule, project))
                {
                    let named = named.map_or_else(
                        || String::from("no route"),
                        |(rule, project)| format!("the route {rule} {}", owner(project)),
                    );
                    return Err(format!(
                        "The source of the {part} names {named}, where the route that gave it is {rule} {}, and the request is of the project {}. Next: name a route by Route::name and Route::project, the project whose routes file declares it or none for one of the installation's own, and never the request's project in its place",
                        owner(project),
                        world.request.project
                    ));
                }
            }
        }
        compare(world, got, expected, &[Part::TierSource, Part::Harness])
    }
    hold::<R>(
        "a_route_is_named_with_the_project_that_declares_it",
        "a source that names a route names its name and the project that declares it",
        ROUTER,
        |world| !world.policy.routes.is_empty(),
        |world, got, expected| {
            named(world, got, expected)?;
            let rehomed = world.rehomed();
            let routed = R::new(rehomed.policy.clone()).route(&rehomed.request, &rehomed.state());
            named(&rehomed, &routed, &expect(&rehomed)).map_err(|why| {
                format!("With every route and the retry moved to another project: {why}")
            })
        },
    );
}

/// A request that needs capabilities goes to a harness whose declaration declares every one of
/// them, chosen by the route, the default or the fit, or to none.
pub fn a_role_that_needs_a_capability_goes_only_where_it_is_declared<R: Router>() {
    hold::<R>(
        "a_role_that_needs_a_capability_goes_only_where_it_is_declared",
        "a request that needs a capability goes only to a harness that declares it",
        ROUTER,
        |world| !world.request.needs.is_empty(),
        |world, got, expected| {
            if let Ok(decision) = got
                && !matches!(world.request.for_, For::Observed { .. })
            {
                let harness = &decision.chosen().harness;
                let declaration = world.harnesses.iter().find(|d| &d.harness == harness);
                let lacks: Vec<Capability> = world
                    .request
                    .needs
                    .iter()
                    .copied()
                    .filter(|need| !declaration.is_some_and(|d| d.can(*need)))
                    .collect();
                if !lacks.is_empty() {
                    return Err(format!(
                        "It placed the request on {harness}, whose declaration lacks {lacks:?}. Next: place a request only on a harness that declares every capability it needs, or give NoPlacement::NoHarness"
                    ));
                }
            }
            compare(world, got, expected, &[Part::Harness])
        },
    );
}

/// The account is the first of the person's order that has headroom at the time of the state and
/// a profile for the harness on a node that fits, and the node is one where it has that profile.
pub fn the_first_account_in_the_order_with_headroom_is_taken<R: Router>() {
    hold::<R>(
        "the_first_account_in_the_order_with_headroom_is_taken",
        "the account is the first of the order with headroom and a profile on the node",
        ROUTER,
        |world| {
            !world.accounts.is_empty()
                && matches!(world.request.for_, For::Launch | For::Rotation { .. })
        },
        |world, got, expected| compare(world, got, expected, &[Part::Account, Part::Node]),
    );
}

/// An account with nothing left of its window has no headroom. Where every account of the order
/// that could take the work is used up, there is no placement, and the refusal names the first time
/// that one of them resets, of those whose reset is known, or no time where none is known. Each
/// world is held as it was drawn and again with nothing left of every account that had headroom.
pub fn every_account_used_up_gives_the_first_reset<R: Router>() {
    hold::<R>(
        "every_account_used_up_gives_the_first_reset",
        "an account with nothing left has no headroom, and where every account is used up there is no placement, with the first reset that is known",
        ROUTER,
        |world| !world.accounts.is_empty(),
        |world, got, expected| {
            compare(world, got, expected, &[Part::Account])?;
            let drained = world.drained();
            let routed = R::new(drained.policy.clone()).route(&drained.request, &drained.state());
            compare(&drained, &routed, &expect(&drained), &[Part::Account]).map_err(|why| {
                format!("With nothing left of every account that had headroom: {why}")
            })
        },
    );
}

/// A launch goes to a node that is up and has the harness and a workspace of the request, in the
/// first such workspace; a rotation stays on its node only where that holds.
pub fn a_node_without_the_workspace_is_not_chosen<R: Router>() {
    hold::<R>(
        "a_node_without_the_workspace_is_not_chosen",
        "a node that lacks the workspace, the harness or the profile, or is down, is not chosen",
        ROUTER,
        |world| matches!(world.request.for_, For::Launch | For::Rotation { .. }),
        |world, got, expected| compare(world, got, expected, &[Part::Node, Part::Workspace]),
    );
}

/// Of the nodes that fit a launch, and where accounts are listed of those where the account has its
/// profile, the router takes the one that runs the fewest sessions, and of two with the same load
/// the one whose id comes first. So the decision does not depend on the order in which the state
/// lists its nodes. Each world is held as it was drawn and with every node at the same load, so
/// that ties are many, and each of the two again with the state's list of nodes reversed.
pub fn the_node_that_runs_the_fewest_sessions_is_taken<R: Router>() {
    /// That the router took the node that the doc takes.
    fn fewest_taken(
        world: &World,
        got: &Result<Decision, NoPlacement>,
        expected: &Result<Expected, NoPlacement>,
    ) -> Result<(), String> {
        if let (Ok(decision), Ok(wanted)) = (got, expected)
            && let Some(node) = wanted.node
            && decision.chosen().node != node
        {
            let load = |id: NodeId| {
                world
                    .nodes
                    .iter()
                    .find(|state| state.node == id)
                    .map(|state| state.load)
            };
            let took = decision.chosen().node;
            return Err(format!(
                "It took the node {took:?}, which runs {:?} sessions, where the doc takes {node:?}, which runs {:?}. Next: of the nodes that fit, take the one that runs the fewest sessions, and of two with the same load the one whose id comes first",
                load(took),
                load(node)
            ));
        }
        compare(world, got, expected, &[Part::Node])
    }
    hold::<R>(
        "the_node_that_runs_the_fewest_sessions_is_taken",
        "of the nodes that fit, the one that runs the fewest sessions is taken, and of two with the same load the one whose id comes first",
        ROUTER,
        |_| true,
        |world, got, expected| {
            fewest_taken(world, got, expected)?;
            let level = world.level();
            let flat = R::new(level.policy.clone()).route(&level.request, &level.state());
            fewest_taken(&level, &flat, &expect(&level))
                .map_err(|why| format!("With every node at the same load: {why}"))?;
            for (drawn, decided, how) in [
                (world, got, "as drawn"),
                (&level, &flat, "with every node at the same load"),
            ] {
                let reversed = drawn.reversed();
                let again =
                    R::new(reversed.policy.clone()).route(&reversed.request, &reversed.state());
                if again != *decided {
                    return Err(format!(
                        "With the state's list of nodes reversed, of the world {how}, it decided {again:#?} where it had decided {decided:#?}. Next: choose a node by its load and then by its id, and never by its place in the state's list"
                    ));
                }
            }
            Ok(())
        },
    );
}

/// Beyond the budget the tier is lowered on the same harness to the tier that costs most among
/// those that cost less and fit the budget, and the reason names the tier it came from; where none
/// fits there is no placement.
pub fn a_downgrade_goes_to_a_tier_that_costs_less<R: Router>() {
    hold::<R>(
        "a_downgrade_goes_to_a_tier_that_costs_less",
        "beyond the budget, a downgrade goes to a tier that costs less on the same harness",
        ROUTER,
        |world| world.beyond_budget(),
        |world, got, expected| {
            if let Ok(decision) = got
                && let Some(from) = decision.chosen().reason.downgraded_from
            {
                let chosen = decision.chosen();
                let cost = |tier| {
                    world
                        .policy
                        .dial(&chosen.harness, tier)
                        .map(|dial| dial.cost)
                };
                if cost(chosen.tier) >= cost(from) || cost(chosen.tier).is_none() {
                    return Err(format!(
                        "It lowered {from:?} to {:?} on {}, which costs {:?} against {:?}. Next: lower a tier only to one whose dial costs less on the same harness",
                        chosen.tier,
                        chosen.harness,
                        cost(chosen.tier),
                        cost(from)
                    ));
                }
            }
            compare(world, got, expected, &[Part::Tier, Part::Model])
        },
    );
}

/// No downgrade gives `max`, even where `max` costs less than the routed tier and fits the
/// budget: the tier that costs most of the others is taken, or there is no placement.
pub fn nothing_is_downgraded_to_max<R: Router>() {
    hold::<R>(
        "nothing_is_downgraded_to_max",
        "nothing is downgraded to max",
        ROUTER,
        |world| world.max_would_fit(),
        |world, got, expected| compare(world, got, expected, &[Part::Tier, Part::Model]),
    );
}

/// A retry is placed at the tier after the one that failed on the ladder of its route, whose own
/// tier comes first, with the reason of escalation; past the ladder, or beyond the budget, there
/// is no placement.
pub fn a_retry_goes_up_the_ladder_of_its_route<R: Router>() {
    hold::<R>(
        "a_retry_goes_up_the_ladder_of_its_route",
        "a retry goes to the next tier of the ladder of its route",
        ROUTER,
        |world| world.request.retry.is_some(),
        |world, got, expected| compare(world, got, expected, &[Part::Tier, Part::TierSource]),
    );
}

/// A retry climbs the ladder of the route of the name and the project that it names, and not the
/// ladder of a route of the same name that another project declares, wherever that stands in the
/// policy; where the policy has no route of that name and that project, there is no placement.
/// Each world is held as it was drawn and again with such a namesake put first in the policy, of
/// another tier and with no ladder.
pub fn a_retry_climbs_the_ladder_of_its_route_and_not_of_a_namesake<R: Router>() {
    /// That the router climbed the ladder that the doc climbs.
    fn climbed(
        world: &World,
        got: &Result<Decision, NoPlacement>,
        expected: &Result<Expected, NoPlacement>,
    ) -> Result<(), String> {
        let Some(retry) = &world.request.retry else {
            return Ok(());
        };
        if compare(world, got, expected, &[Part::Tier, Part::TierSource]).is_err() {
            let namesakes: Vec<String> = world
                .policy
                .routes
                .iter()
                .filter(|route| route.name == retry.rule && route.project != retry.project)
                .map(|route| owner(route.project))
                .collect();
            let decided = got.as_ref().map(Decision::chosen);
            return Err(format!(
                "A retry of the route {} {} after {:?}, in a policy that holds routes of the same name {namesakes:?}, was decided as {decided:#?}, and the doc decides {expected:#?}. Next: find the route of a retry by its name and its project, as Policy::route does, and never by its name alone, and name both in the source and in NoPlacement::LadderDone",
                retry.rule,
                owner(retry.project),
                retry.failed,
            ));
        }
        Ok(())
    }
    hold::<R>(
        "a_retry_climbs_the_ladder_of_its_route_and_not_of_a_namesake",
        "a retry climbs the ladder of the route of its name and its project, and not of a namesake",
        ROUTER,
        |world| world.request.retry.is_some(),
        |world, got, expected| {
            climbed(world, got, expected)?;
            let shadowed = world.shadowed();
            let routed =
                R::new(shadowed.policy.clone()).route(&shadowed.request, &shadowed.state());
            climbed(&shadowed, &routed, &expect(&shadowed)).map_err(|why| {
                format!("With a route of the same name of another project put first: {why}")
            })
        },
    );
}

/// The next session of a rotation keeps the harness, the node and the workspace, and keeps the
/// model, the effort and the account where the cache of the session before is warm at the time of
/// the state, its tier is the one decided, and its account is not used up. A kept account has the
/// source `Kept`, with the account before as it was known, which may be none.
pub fn a_warm_session_keeps_its_model_and_account<R: Router>() {
    hold::<R>(
        "a_warm_session_keeps_its_model_and_account",
        "a rotation of a warm session keeps its model and its account",
        ROUTER,
        |world| matches!(world.request.for_, For::Rotation { .. }),
        |world, got, expected| {
            compare(
                world,
                got,
                expected,
                &[Part::Model, Part::Account, Part::Harness, Part::Node],
            )
        },
    );
}

/// A session that Hive observes is decided with its harness, node, workspace and account as it
/// was found, which the reason names no source of, and its decision is recorded at `shadow`, as an
/// event of `placement.decided` with no actor, and at no other level.
pub fn an_observed_session_is_decided_and_recorded_in_shadow<R: Router>() {
    hold::<R>(
        "an_observed_session_is_decided_and_recorded_in_shadow",
        "an observed session is decided, and recorded in shadow and nowhere else",
        RECORD,
        |world| matches!(world.request.for_, For::Observed { .. }),
        |world, got, expected| {
            compare(world, got, expected, &Part::ALL)?;
            if let Ok(decision) = got {
                recorded(world, decision)?;
            }
            Ok(())
        },
    );
}

/// Every source of the reason is what the doc of the router names for what the placement is for:
/// a launch, a worker, a rotation or an observed session. A source is absent where the router did
/// not choose the part, and every decision is recorded as an event that names no actor.
pub fn each_part_names_what_chose_it_for_what_the_placement_is<R: Router>() {
    hold::<R>(
        "each_part_names_what_chose_it_for_what_the_placement_is",
        "each part of a placement names what chose it, and none where the router did not choose it",
        ROUTER,
        |_| true,
        |world, got, expected| {
            compare(world, got, expected, &[Part::Sources])?;
            if let Ok(decision) = got {
                recorded(world, decision)?;
            }
            Ok(())
        },
    );
}

/// Where the router did not choose the account, the reason names no source of it, and a reason
/// that names no source of the account names no account. The router did not choose it for an
/// observed session, and where no order of accounts is known for a launch, or for a rotation that
/// keeps no account. Each world is held as it was drawn and again with no order of accounts known.
/// This is the one half of the rule: a worker and a rotation that keeps its account name their
/// source with no account where none is known, which
/// [`a_worker_shares_its_parents_account_whether_known_or_not`] and
/// [`a_warm_session_keeps_its_model_and_account`] hold.
pub fn an_account_the_router_did_not_choose_is_left_out<R: Router>() {
    /// That the router left out an account that it did not choose, where the doc says so.
    fn left_out(
        world: &World,
        got: &Result<Decision, NoPlacement>,
        expected: &Result<Expected, NoPlacement>,
    ) -> Result<(), String> {
        let Ok(wanted) = expected else {
            return Ok(());
        };
        if wanted.account_source.is_some() {
            return Ok(());
        }
        if let Ok(decision) = got {
            let chosen = decision.chosen();
            if chosen.reason.account.is_some() || chosen.account.is_some() {
                return Err(format!(
                    "It named the account {:?} with the source {:?} where the router did not choose the account. Next: for an observed session, and where no order of accounts is known and no account is shared with a parent or kept by a warm rotation, name no source of the account and no account",
                    chosen.account, chosen.reason.account
                ));
            }
        }
        compare(world, got, expected, &[Part::Account])
    }
    hold::<R>(
        "an_account_the_router_did_not_choose_is_left_out",
        "where the router did not choose the account, the reason names no source of it, and a reason that names no source of the account names no account",
        ROUTER,
        |_| true,
        |world, got, expected| {
            left_out(world, got, expected)?;
            let unlisted = world.unlisted();
            let routed =
                R::new(unlisted.policy.clone()).route(&unlisted.request, &unlisted.state());
            left_out(&unlisted, &routed, &expect(&unlisted))
                .map_err(|why| format!("With no order of accounts known: {why}"))
        },
    );
}

/// A worker runs in its parent's harness, on its parent's node, in its parent's workspace and on
/// its parent's account, each with the source `Parent`. The account is the one the parent's session
/// knows, and where it knows none, the reason still names the source `Parent`, with no account.
pub fn a_worker_shares_its_parents_account_whether_known_or_not<R: Router>() {
    hold::<R>(
        "a_worker_shares_its_parents_account_whether_known_or_not",
        "a worker shares its parent's account, node and workspace, with the source Parent, whether the account is known or not",
        ROUTER,
        |world| matches!(world.request.for_, For::Worker { .. }),
        |world, got, expected| compare(world, got, expected, &Part::ALL),
    );
}

/// The router reads the time from its state alone: the headroom of an account and the cache of a
/// session are judged at the time of the state, which may be any time at all.
pub fn the_router_reads_the_time_only_from_its_state<R: Router>() {
    hold::<R>(
        "the_router_reads_the_time_only_from_its_state",
        "the router reads the time from its state and from nowhere else",
        ROUTER,
        |world| {
            world.warm.is_some()
                || world
                    .accounts
                    .iter()
                    .any(|account| matches!(account.headroom, Headroom::UsedUp { .. }))
        },
        |world, got, expected| {
            compare(world, got, expected, &Part::ALL)?;
            let later = world.moved();
            let moved = R::new(later.policy.clone()).route(&later.request, &later.state());
            compare(&later, &moved, &expect(&later), &Part::ALL)
                .map_err(|why| format!("With every time of the state moved by one hour: {why}"))
        },
    );
}

/// There is no placement exactly where none fits, and the refusal names the first thing that
/// stands in the way, in the order of the doc of the router.
pub fn no_placement_is_given_but_where_none_fits<R: Router>() {
    hold::<R>(
        "no_placement_is_given_but_where_none_fits",
        "there is no placement exactly where none fits",
        ROUTER,
        |_| true,
        |world, got, expected| compare(world, got, expected, &[]),
    );
}

// What the tests share.

/// A world: a policy, a request, and the state the router is handed. Its routes are of the
/// request's project, of its ancestors and of the installation's own.
#[derive(Clone, Debug)]
struct World {
    policy: Policy,
    request: Request,
    ancestors: Vec<ProjectId>,
    harnesses: Vec<Declaration>,
    accounts: Vec<AccountState>,
    nodes: Vec<NodeState>,
    warm: Option<Warm>,
    now: Timestamp,
    budget: Option<u64>,
}

impl World {
    /// The state of the world.
    fn state(&self) -> State<'_> {
        let mut state = State::new(self.now, &self.harnesses, &self.accounts, &self.nodes);
        state.warm = self.warm.as_ref();
        state.budget = self.budget;
        state
    }

    /// The world with every time in it moved by an hour, the other way where that leaves the
    /// range of times.
    fn moved(&self) -> Self {
        const HOUR: i64 = 3_600_000;
        let by = if self.now.unix_millis() > Timestamp::MAX.unix_millis() - 2 * HOUR {
            -HOUR
        } else {
            HOUR
        };
        let shift = |at: Timestamp| at_offset(at, by);
        let mut moved = self.clone();
        moved.now = shift(self.now);
        for account in &mut moved.accounts {
            if let Headroom::UsedUp { until } = &mut account.headroom {
                *until = shift(*until);
            }
        }
        if let Some(warm) = &mut moved.warm {
            warm.until = shift(warm.until);
        }
        moved
    }

    /// The world with the state's list of nodes in the other order.
    fn reversed(&self) -> Self {
        let mut reversed = self.clone();
        reversed.nodes.reverse();
        reversed
    }

    /// The world with nothing left of every account that has headroom at its time, and no reset
    /// known of it. An account used up until a later time keeps its reset.
    fn drained(&self) -> Self {
        let mut drained = self.clone();
        let nothing = Share::new(0).unwrap_or_else(|| panic!("0 is a share"));
        for account in &mut drained.accounts {
            if account.headroom.left_at(self.now) {
                account.headroom = Headroom::Left(nothing);
            }
        }
        drained
    }

    /// The world with every node at the load of the first, so that every two nodes tie.
    fn level(&self) -> Self {
        let mut level = self.clone();
        let load = level.nodes.first().map_or(0, |node| node.load);
        for node in &mut level.nodes {
            node.load = load;
        }
        level
    }

    /// The world with no order of accounts known, as before the person has listed one. The
    /// placement of a worker's parent or of the session before a rotation keeps its account.
    fn unlisted(&self) -> Self {
        let mut unlisted = self.clone();
        unlisted.accounts.clear();
        unlisted
    }

    /// The owners a route of the world may have, in a ring: the installation's own, the request's
    /// project, then its ancestors.
    fn owners(&self) -> Vec<Option<ProjectId>> {
        core::iter::once(None)
            .chain(core::iter::once(Some(self.request.project)))
            .chain(self.ancestors.iter().copied().map(Some))
            .collect()
    }

    /// The owner after this one in the ring of owners, so that every route of one owner moves to
    /// one other owner together.
    fn next_owner(&self, project: Option<ProjectId>) -> Option<ProjectId> {
        let owners = self.owners();
        let at = owners.iter().position(|owner| *owner == project);
        at.map_or(project, |at| owners[(at + 1) % owners.len()])
    }

    /// The world with every route, and the route that a retry names, moved to the next owner in
    /// the ring: a route of the request's project to an ancestor, one of the installation's own to
    /// the request's project, and one of the last ancestor to the installation's own.
    fn rehomed(&self) -> Self {
        let mut rehomed = self.clone();
        for route in &mut rehomed.policy.routes {
            route.project = self.next_owner(route.project);
        }
        if let Some(retry) = &mut rehomed.request.retry {
            retry.project = self.next_owner(retry.project);
        }
        rehomed
    }

    /// The world of a retry with a route of the same name as the retry's, of the next owner in the
    /// ring, put first in the policy: of a tier other than the one that failed, with no ladder and
    /// no harness, so that its ladder has no step after the tier that failed.
    fn shadowed(&self) -> Self {
        let mut shadowed = self.clone();
        if let Some(retry) = &self.request.retry {
            let tier = TIERS
                .into_iter()
                .find(|tier| *tier != retry.failed)
                .unwrap_or(retry.failed);
            let namesake = Route::new(retry.rule.clone(), self.next_owner(retry.project), tier);
            shadowed.policy.routes.insert(0, namesake);
        }
        shadowed
    }

    /// The tier that the request is routed at before the budget, and the harness, where both are
    /// found.
    fn routed(&self) -> Option<(Tier, HarnessName)> {
        let tier = tier(&self.policy, &self.request).ok()?;
        let harness = harness(self, tier.tier, tier.route).ok()?;
        Some((tier.tier, harness.0))
    }

    /// Whether the dial of the routed tier costs more than the budget.
    fn beyond_budget(&self) -> bool {
        let Some((tier, harness)) = self.routed() else {
            return false;
        };
        let cost = self.policy.dial(&harness, tier).map(|dial| dial.cost);
        self.budget
            .zip(cost)
            .is_some_and(|(budget, cost)| cost > budget)
    }

    /// Whether `max` costs less than the routed tier and fits a budget that the routed tier is
    /// beyond, so that a downgrade could take it.
    fn max_would_fit(&self) -> bool {
        let Some((tier, harness)) = self.routed() else {
            return false;
        };
        let cost = |tier| self.policy.dial(&harness, tier).map(|dial| dial.cost);
        match (self.budget, cost(tier), cost(Tier::Max)) {
            (Some(budget), Some(routed), Some(max)) => {
                tier != Tier::Max && routed > budget && max < routed && max <= budget
            }
            _ => false,
        }
    }
}

/// A time moved by some milliseconds, kept within the range of times.
fn at_offset(at: Timestamp, by: i64) -> Timestamp {
    let millis = at
        .unix_millis()
        .saturating_add(by)
        .clamp(Timestamp::MIN.unix_millis(), Timestamp::MAX.unix_millis());
    Timestamp::from_unix_millis(millis).unwrap_or(at)
}

/// The parts of a placement that a test holds against the doc of the router.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    /// The tier and the tier it was lowered from.
    Tier,
    /// What gave the tier.
    TierSource,
    /// The harness and what chose it.
    Harness,
    /// The model and the effort.
    Model,
    /// The account and what chose it.
    Account,
    /// The node and what chose it.
    Node,
    /// The workspace and what chose it.
    Workspace,
    /// Every source of the reason.
    Sources,
}

impl Part {
    /// Every part.
    const ALL: [Self; 8] = [
        Self::Tier,
        Self::TierSource,
        Self::Harness,
        Self::Model,
        Self::Account,
        Self::Node,
        Self::Workspace,
        Self::Sources,
    ];
}

/// What the doc of the router says of a world's decision: every part.
#[derive(Clone, Debug)]
struct Expected {
    tier: Tier,
    downgraded_from: Option<Tier>,
    tier_source: TierSource,
    harness: HarnessName,
    harness_source: Option<HarnessSource>,
    model: DialSetting,
    effort: Option<DialSetting>,
    account: Option<AccountRef>,
    account_source: Option<AccountSource>,
    node: Option<NodeId>,
    node_source: Option<NodeSource>,
    workspace: Option<WorkspaceId>,
    workspace_source: Option<WorkspaceSource>,
}

/// The tier of a request, what gave it, the route of the tier, and whether it is a retry.
struct Tiered<'a> {
    tier: Tier,
    source: TierSource,
    route: Option<&'a Route>,
    retry: bool,
}

/// The tier of a request by the doc of the router.
fn tier<'a>(policy: &'a Policy, request: &Request) -> Result<Tiered<'a>, NoPlacement> {
    if let Some(retry) = &request.retry {
        let done = || NoPlacement::LadderDone {
            rule: retry.rule.clone(),
            project: retry.project,
        };
        let route = policy
            .routes
            .iter()
            .find(|route| route.name == retry.rule && route.project == retry.project)
            .ok_or_else(done)?;
        let mut rungs = vec![route.tier];
        rungs.extend(route.ladder.iter().copied());
        let at = rungs
            .iter()
            .position(|tier| *tier == retry.failed)
            .ok_or_else(done)?;
        let tier = *rungs.get(at + 1).ok_or_else(done)?;
        return Ok(Tiered {
            tier,
            source: TierSource::Escalation {
                rule: route.name.clone(),
                project: route.project,
            },
            route: Some(route),
            retry: true,
        });
    }
    let first = policy
        .routes
        .iter()
        .find(|route| route.when.matches(request));
    Ok(match first {
        Some(route) => Tiered {
            tier: route.tier,
            source: TierSource::Rule {
                rule: route.name.clone(),
                project: route.project,
            },
            route: Some(route),
            retry: false,
        },
        None => Tiered {
            tier: policy.default,
            source: TierSource::Default {},
            route: None,
            retry: false,
        },
    })
}

/// The harness of a world's request at a tier, and what chose it, by the doc of the router.
fn harness(
    world: &World,
    tier: Tier,
    route: Option<&Route>,
) -> Result<(HarnessName, Option<HarnessSource>), NoPlacement> {
    let request = &world.request;
    let fits = |harness: &HarnessName| {
        world.policy.dial(harness, tier).is_some()
            && world
                .harnesses
                .iter()
                .find(|declaration| &declaration.harness == harness)
                .is_some_and(|declaration| request.needs.iter().all(|need| declaration.can(*need)))
    };
    let found = match &request.for_ {
        For::Launch => {
            let named = route.and_then(|route| {
                let harness = route.harness.as_ref().filter(|harness| fits(harness))?;
                let source = HarnessSource::Rule {
                    rule: route.name.clone(),
                    project: route.project,
                };
                Some((harness.clone(), Some(source)))
            });
            let default = world
                .policy
                .harness
                .as_ref()
                .filter(|harness| fits(harness))
                .map(|harness| (harness.clone(), Some(HarnessSource::Default {})));
            let fit = world
                .harnesses
                .iter()
                .map(|declaration| &declaration.harness)
                .find(|harness| fits(harness))
                .map(|harness| (harness.clone(), Some(HarnessSource::Fit {})));
            named.or(default).or(fit)
        }
        For::Worker { placement, .. } => {
            let harness = placement.harness();
            fits(harness).then(|| (harness.clone(), Some(HarnessSource::Parent {})))
        }
        For::Rotation { placement, .. } => {
            let harness = placement.harness();
            fits(harness).then(|| (harness.clone(), Some(HarnessSource::Kept {})))
        }
        For::Observed { placement } => {
            let harness = placement.harness();
            world
                .policy
                .dial(harness, tier)
                .map(|_| (harness.clone(), None))
        }
    };
    found.ok_or_else(|| NoPlacement::NoHarness {
        needs: request.needs.iter().copied().collect(),
        tier,
    })
}

/// The tier within the budget on a harness, and the tier it was lowered from, by the doc of the
/// router.
fn budget(
    world: &World,
    harness: &HarnessName,
    tier: Tier,
    retry: bool,
) -> Result<(Tier, Option<Tier>), NoPlacement> {
    let cost = |tier| world.policy.dial(harness, tier).map(|dial| dial.cost);
    let (Some(budget), Some(routed)) = (world.budget, cost(tier)) else {
        return Ok((tier, None));
    };
    if routed <= budget {
        return Ok((tier, None));
    }
    if retry {
        return Err(NoPlacement::OverBudget);
    }
    [Tier::Deep, Tier::Standard, Tier::Fast, Tier::Bulk]
        .into_iter()
        .filter(|lower| *lower != tier)
        .filter_map(|lower| cost(lower).map(|price| (lower, price)))
        .filter(|(_, price)| *price < routed && *price <= budget)
        .fold(
            None,
            |best: Option<(Tier, u64)>, (lower, price)| match best {
                Some((_, most)) if most >= price => best,
                _ => Some((lower, price)),
            },
        )
        .map(|(lower, _)| (lower, Some(tier)))
        .ok_or(NoPlacement::OverBudget)
}

/// The account of the order for a harness on some nodes, with the nodes where it has a profile,
/// or why there is none, by the doc of the router.
fn account<'a>(
    world: &'a World,
    harness: &HarnessName,
    nodes: &[NodeId],
) -> Result<(&'a AccountState, Vec<NodeId>), NoPlacement> {
    let profiled = |account: &AccountState| -> Vec<NodeId> {
        nodes
            .iter()
            .copied()
            .filter(|node| {
                account
                    .profiles
                    .iter()
                    .any(|(on, name)| on == node && name == harness)
            })
            .collect()
    };
    let candidates: Vec<(&AccountState, Vec<NodeId>)> = world
        .accounts
        .iter()
        .map(|account| (account, profiled(account)))
        .filter(|(_, nodes)| !nodes.is_empty())
        .collect();
    if candidates.is_empty() {
        return Err(NoPlacement::NoNode);
    }
    if let Some(found) = candidates
        .iter()
        .find(|(account, _)| account.headroom.left_at(world.now))
    {
        return Ok(found.clone());
    }
    let until = candidates
        .iter()
        .filter_map(|(account, _)| match account.headroom {
            Headroom::UsedUp { until } => Some(until),
            Headroom::Left(_) => None,
        })
        .min();
    Err(NoPlacement::UsedUp { until })
}

/// What the doc of the router says of a world's decision.
fn expect(world: &World) -> Result<Expected, NoPlacement> {
    let request = &world.request;
    let routed = tier(&world.policy, request)?;
    let (harness, harness_source) = harness(world, routed.tier, routed.route)?;
    let (tier, downgraded_from) = budget(world, &harness, routed.tier, routed.retry)?;
    let dial = world
        .policy
        .dial(&harness, tier)
        .ok_or(NoPlacement::OverBudget)?;
    let mut expected = Expected {
        tier,
        downgraded_from,
        tier_source: routed.source,
        harness: harness.clone(),
        harness_source,
        model: dial.model.clone(),
        effort: dial.effort.clone(),
        account: None,
        account_source: None,
        node: None,
        node_source: None,
        workspace: None,
        workspace_source: None,
    };
    let listed = |account: &AccountState| {
        (
            Some(AccountRef::Listed {
                account: account.account,
            }),
            Some(AccountSource::Priority {}),
        )
    };
    match &request.for_ {
        For::Launch => {
            let fitting: Vec<NodeId> = world
                .nodes
                .iter()
                .filter(|node| {
                    node.up
                        && node.harnesses.contains(&harness)
                        && request
                            .workspaces
                            .iter()
                            .any(|workspace| node.workspaces.contains(workspace))
                })
                .map(|node| node.node)
                .collect();
            if fitting.is_empty() {
                return Err(NoPlacement::NoNode);
            }
            let mut among = fitting.clone();
            if !world.accounts.is_empty() {
                let (account, nodes) = account(world, &harness, &fitting)?;
                (expected.account, expected.account_source) = listed(account);
                among = nodes;
            }
            expected.node = fewest(world, &among);
            expected.node_source = Some(NodeSource::Fit {});
            expected.workspace_source = Some(WorkspaceSource::Project {});
        }
        For::Worker { placement, .. } => {
            expected.node = Some(placement.node());
            expected.workspace = Some(placement.workspace());
            expected.account = account_of(placement);
            expected.account_source = Some(AccountSource::Parent {});
            expected.node_source = Some(NodeSource::Parent {});
            expected.workspace_source = Some(WorkspaceSource::Parent {});
        }
        For::Rotation { of, placement } => {
            let kept = world.nodes.iter().any(|node| {
                node.node == placement.node()
                    && node.up
                    && node.harnesses.contains(&harness)
                    && node.workspaces.contains(&placement.workspace())
            });
            if !kept {
                return Err(NoPlacement::NoNode);
            }
            expected.node = Some(placement.node());
            expected.workspace = Some(placement.workspace());
            expected.node_source = Some(NodeSource::Kept {});
            expected.workspace_source = Some(WorkspaceSource::Kept {});
            let warm = world
                .warm
                .is_some_and(|warm| warm.session == *of && world.now < warm.until);
            let used_up = |account: &Option<AccountRef>| match account {
                Some(AccountRef::Listed { account }) => world
                    .accounts
                    .iter()
                    .any(|a| a.account == *account && !a.headroom.left_at(world.now)),
                _ => false,
            };
            match &**placement {
                PlacementFields::Chosen {
                    tier: before,
                    model,
                    effort,
                    account,
                    ..
                } if warm && *before == tier && !used_up(account) => {
                    expected.model = model.clone();
                    expected.effort = effort.clone();
                    expected.account = account.clone();
                    expected.account_source = Some(AccountSource::Kept {});
                }
                _ if world.accounts.is_empty() => {}
                _ => {
                    let (account, _) = account(world, &harness, &[placement.node()])?;
                    (expected.account, expected.account_source) = listed(account);
                }
            }
        }
        For::Observed { placement } => {
            expected.node = Some(placement.node());
            expected.workspace = Some(placement.workspace());
        }
    }
    Ok(expected)
}

/// Of some nodes, the one that runs the fewest sessions, and of two with the same load the one
/// whose id comes first, by the doc of the router. The order of the state's list plays no part.
fn fewest(world: &World, among: &[NodeId]) -> Option<NodeId> {
    world
        .nodes
        .iter()
        .filter(|node| among.contains(&node.node))
        .map(|node| (node.load, node.node))
        .min()
        .map(|(_, node)| node)
}

/// The account of a placement, as it knows it.
fn account_of(placement: &Placement) -> Option<AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.clone()
        }
    }
}

/// The route that a source of the tier names, by its name and its project, where it names one.
fn route_of_tier(source: &TierSource) -> Option<(&RuleName, Option<ProjectId>)> {
    match source {
        TierSource::Rule { rule, project } | TierSource::Escalation { rule, project } => {
            Some((rule, *project))
        }
        _ => None,
    }
}

/// The route that a source of the harness names, by its name and its project, where it names one.
fn route_of_harness(source: &HarnessSource) -> Option<(&RuleName, Option<ProjectId>)> {
    match source {
        HarnessSource::Rule { rule, project } => Some((rule, *project)),
        _ => None,
    }
}

/// Whose a route is, in words.
fn owner(project: Option<ProjectId>) -> String {
    project.map_or_else(
        || String::from("of the installation's own"),
        |project| format!("of the project {project}"),
    )
}

/// Holds a decision against what the doc of the router says, in the parts named: no placement
/// exactly where the doc says, for the same cause, and each part named as the doc says.
fn compare(
    world: &World,
    got: &Result<Decision, NoPlacement>,
    expected: &Result<Expected, NoPlacement>,
    parts: &[Part],
) -> Result<(), String> {
    let (decision, expected) = match (got, expected) {
        (Ok(decision), Ok(expected)) => (decision.chosen(), expected),
        (Err(got), Err(expected)) if got == expected => return Ok(()),
        (Err(got), Err(expected)) => {
            return Err(format!(
                "It found no placement, because {got:?}, and the first thing that stands in the way is {expected:?}. Next: find no placement for the first cause in the order of the doc, and say that cause"
            ));
        }
        (Ok(decision), Err(expected)) => {
            return Err(format!(
                "It placed the request as {:#?}, and there is no placement, because {expected:?}. Next: hold every constraint of the doc, which no route overrides",
                decision.chosen()
            ));
        }
        (Err(got), Ok(expected)) => {
            return Err(format!(
                "It found no placement, because {got:?}, and the doc places the request as {expected:#?}. Next: refuse only where a constraint of the doc leaves no placement"
            ));
        }
    };
    for part in parts {
        let wrong = match part {
            Part::Tier => {
                (decision.tier, decision.reason.downgraded_from)
                    != (expected.tier, expected.downgraded_from)
            }
            Part::TierSource => decision.reason.tier != expected.tier_source,
            Part::Harness => {
                (&decision.harness, &decision.reason.harness)
                    != (&expected.harness, &expected.harness_source)
            }
            Part::Model => {
                (&decision.model, &decision.effort) != (&expected.model, &expected.effort)
            }
            Part::Account => {
                (&decision.account, &decision.reason.account)
                    != (&expected.account, &expected.account_source)
            }
            Part::Node => {
                Some(decision.node) != expected.node || decision.reason.node != expected.node_source
            }
            Part::Workspace => {
                let workspace = expected.workspace.or_else(|| {
                    let node = world.nodes.iter().find(|node| node.node == decision.node)?;
                    world
                        .request
                        .workspaces
                        .iter()
                        .find(|workspace| node.workspaces.contains(workspace))
                        .copied()
                });
                Some(decision.workspace) != workspace
                    || decision.reason.workspace != expected.workspace_source
            }
            Part::Sources => {
                let reason = &decision.reason;
                (
                    &reason.harness,
                    &reason.tier,
                    &reason.account,
                    &reason.node,
                    &reason.workspace,
                ) != (
                    &expected.harness_source,
                    &expected.tier_source,
                    &expected.account_source,
                    &expected.node_source,
                    &expected.workspace_source,
                )
            }
        };
        if wrong {
            return Err(format!(
                "Its {part:?} differs from the doc. It placed the request as {decision:#?}, and the doc places it as {expected:#?}. Next: decide the {part:?} as the doc of the router says"
            ));
        }
    }
    Ok(())
}

/// That a decision is recorded as the doc of the record says: an observed session at `shadow`
/// alone, and every other at `advise` and `enforce`; each record is the data of an event of
/// `placement.decided` that names no actor, and with an actor the event is refused.
fn recorded(world: &World, decision: &Decision) -> Result<(), String> {
    let observed = matches!(world.request.for_, For::Observed { .. });
    for level in [Level::Shadow, Level::Advise, Level::Enforce] {
        let record = decision.clone().record(level);
        match record {
            Err(_) if observed && level != Level::Shadow => {}
            Ok(_) if observed && level != Level::Shadow => {
                return Err(format!(
                    "The decision for an observed session was recorded at {level:?}. Next: record a decision for an observed session at shadow and at no other level"
                ));
            }
            Err(refused) if !(observed && level != Level::Shadow) => {
                return Err(format!(
                    "The decision could not be recorded at {level:?}: {refused}. Next: record a decision at every level its request allows"
                ));
            }
            Err(_) => {}
            Ok(decided) => {
                let fields = |actor| EventFields {
                    id: hive_core::event::EventId::new(world.now, [1; hive_core::id::RANDOM_BYTES]),
                    at: world.now,
                    node: decided.placement.node,
                    source: Source::Hive,
                    run: Some(RunId::new(world.now, [2; hive_core::id::RANDOM_BYTES])),
                    agent: Some(AgentId::new(world.now, [3; hive_core::id::RANDOM_BYTES])),
                    session: Some(SessionId::new(world.now, [4; hive_core::id::RANDOM_BYTES])),
                    turn: None,
                    actor,
                    data: Data::PlacementDecided(decided.clone()),
                };
                if let Err(error) = Event::new(fields(None)) {
                    return Err(format!(
                        "The record at {level:?} makes no event of placement.decided: {error}. Next: record a placement that keeps every rule of a chosen placement"
                    ));
                }
                let person = hive_core::actor::Actor::Person {
                    person: PersonId::new(world.now, [5; hive_core::id::RANDOM_BYTES]),
                };
                if Event::new(fields(Some(person))).is_ok() {
                    return Err(String::from(
                        "An event of placement.decided with an actor was taken. Next: placement.decided names no actor",
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Holds a rule of the router over the generated worlds that a test is about, from the one
/// configuration of `hive-core`, and fails with the rule, where it is written, what the router did
/// and what to mend, and the smallest world that shows it. A test whose worlds were all passed
/// over holds nothing, so that fails too.
fn hold<R: Router>(
    test: &str,
    rule: &str,
    place: &str,
    about: impl Fn(&World) -> bool,
    check: impl Fn(
        &World,
        &Result<Decision, NoPlacement>,
        &Result<Expected, NoPlacement>,
    ) -> Result<(), String>,
) {
    let held = Cell::new(0_u32);
    let mut runner = TestRunner::new(config());
    let result = runner.run(&world(), |world| {
        if !about(&world) {
            return Ok(());
        }
        held.set(held.get() + 1);
        let got = R::new(world.policy.clone()).route(&world.request, &world.state());
        check(&world, &got, &expect(&world)).map_err(TestCaseError::fail)
    });
    if let Err(error) = result {
        let (why, case) = match error {
            TestError::Fail(why, case) => (why.message().to_owned(), format!("{case:#?}")),
            TestError::Abort(why) => (why.message().to_owned(), String::from("none")),
        };
        panic!(
            "{test}: the router {} does not keep the rule \"{rule}\", which {place} states.\n{why}\nThe smallest world that shows it:\n{case}",
            type_name::<R>()
        );
    }
    assert!(
        held.get() > 0,
        "{test}: no generated world was one that the rule \"{rule}\" is about, so the test held nothing. Next: mend the generator of worlds in crates/hive-router/src/contract/suite.rs"
    );
}

// The generators.

/// The capabilities that a request may need and a harness may declare.
const CAPABILITIES: [Capability; 4] = [
    Capability::BlockingHooks,
    Capability::AnswerPermission,
    Capability::RewriteOwnToolResult,
    Capability::SubAgentModel,
];

/// Every tier.
const TIERS: [Tier; 5] = [
    Tier::Deep,
    Tier::Standard,
    Tier::Fast,
    Tier::Bulk,
    Tier::Max,
];

/// The roles a request and a route may name.
const ROLES: [&str; 2] = ["coordinator", "reviewer"];

/// The kinds of a task that a request and a route may name.
const KINDS: [&str; 2] = ["mechanical", "bulk-read"];

/// The patterns that a route may name.
const PATTERNS: [&str; 4] = ["crates/media/**", "agents/**/net/**", "docs/*.md", "**"];

/// The paths that a request may touch.
const PATHS: [&str; 4] = [
    "crates/media/src/lib.rs",
    "agents/a/net/x.rs",
    "docs/readme.md",
    "src/main.rs",
];

/// The items of a list whose flags are set.
fn picked<T: Clone>(items: &[T], flags: &[bool]) -> Vec<T> {
    items
        .iter()
        .zip(flags)
        .filter(|(_, flag)| **flag)
        .map(|(item, _)| item.clone())
        .collect()
}

/// A role of the few that the worlds name.
fn role() -> impl Strategy<Value = RoleName> {
    select(ROLES.to_vec()).prop_map(|text| {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a role: {error:?}"))
    })
}

/// A kind of a task of the few that the worlds name.
fn kind() -> impl Strategy<Value = TaskKind> {
    select(KINDS.to_vec())
        .prop_map(|text| TaskKind::new(text).unwrap_or_else(|| panic!("{text} is a kind")))
}

/// What makes a placement of a request: its harness, node and workspace as indexes into the
/// world's lists, its tier where it was chosen, its dials, and how its account was chosen. An
/// account is one of the world's by its index, with the source `Priority` (0) or `Kept` (1 and 2),
/// or one outside the world's order (3): a listed account that the project may not use now, or one
/// known only by its fingerprint, with the source `Kept`.
#[derive(Clone, Debug)]
struct Recipe {
    harness: usize,
    node: usize,
    workspace: usize,
    tier: Option<Tier>,
    routed: bool,
    model: DialSetting,
    effort: Option<DialSetting>,
    account: Option<(usize, u8)>,
    outside: AccountRef,
}

/// Any recipe of a placement.
fn recipe() -> impl Strategy<Value = Recipe> {
    (
        (any::<usize>(), any::<usize>(), any::<usize>()),
        proptest::option::weighted(0.8, select(TIERS.to_vec())),
        any::<bool>(),
        generate::dial(),
        proptest::option::of(generate::dial()),
        proptest::option::weighted(0.7, (any::<usize>(), 0_u8..4)),
        generate::account_ref(),
    )
        .prop_map(
            |((harness, node, workspace), tier, routed, model, effort, account, outside)| Recipe {
                harness,
                node,
                workspace,
                tier,
                routed,
                model,
                effort,
                account,
                outside,
            },
        )
}

/// The placement of a recipe in a world of these harnesses, nodes, workspaces and accounts, at
/// the tier given where the recipe asks for the tier that the policy routes to.
fn placement(
    recipe: &Recipe,
    harnesses: &[HarnessName],
    nodes: &[NodeId],
    workspaces: &[WorkspaceId],
    accounts: &[AccountId],
    routed: Tier,
) -> Placement {
    let harness = harnesses[recipe.harness % harnesses.len()].clone();
    let node = nodes[recipe.node % nodes.len()];
    let workspace = workspaces[recipe.workspace % workspaces.len()];
    let listed = |at: usize| {
        accounts
            .get(at % accounts.len().max(1))
            .map(|account| AccountRef::Listed { account: *account })
    };
    let fields = match recipe.tier {
        None => PlacementFields::Observed {
            harness,
            node,
            workspace,
            model: Some(recipe.model.clone()),
            effort: recipe.effort.clone(),
            account: recipe.account.and_then(|(at, how)| match how {
                3 => Some(recipe.outside.clone()),
                _ => listed(at),
            }),
        },
        Some(tier) => {
            let (account, source) = match recipe.account {
                Some((at, 0)) if listed(at).is_some() => {
                    (listed(at), Some(AccountSource::Priority {}))
                }
                Some((_, 3)) => (Some(recipe.outside.clone()), Some(AccountSource::Kept {})),
                Some((at, _)) => (listed(at), Some(AccountSource::Kept {})),
                None => (None, None),
            };
            PlacementFields::Chosen {
                harness,
                node,
                workspace,
                tier: if recipe.routed { routed } else { tier },
                model: recipe.model.clone(),
                effort: recipe.effort.clone(),
                account,
                reason: Reason {
                    harness: None,
                    tier: TierSource::Default {},
                    downgraded_from: None,
                    account: source,
                    node: None,
                    workspace: None,
                },
            }
        }
    };
    Placement::new(fields).unwrap_or_else(|error| panic!("a placement of a recipe: {error}"))
}

/// Any world: a policy, a request and a state over a few harnesses, nodes, workspaces and
/// accounts, so that routes match, profiles meet nodes and costs meet the budget often. Its routes
/// draw their names from a few and their projects from the request's, one or two ancestors and
/// the installation's own, so that routes of one name in two projects are common, and two of one
/// project happen too.
fn world() -> BoxedStrategy<World> {
    let pools = (
        proptest::collection::btree_set(generate::name::<HarnessName>(), 1..=3),
        proptest::collection::vec(generate::id(NodeId::new), 1..=3),
        proptest::collection::vec(generate::id(WorkspaceId::new), 1..=3),
        proptest::collection::vec(generate::id(AccountId::new), 0..=3),
        proptest::collection::btree_set(generate::name::<RuleName>(), 1..=3),
        (
            generate::id(ProjectId::new),
            proptest::collection::vec(generate::id(ProjectId::new), 1..=2),
        ),
        generate::timestamp(),
    );
    pools
        .prop_flat_map(
            |(harnesses, nodes, workspaces, accounts, rules, projects, now)| {
                let harnesses: Vec<HarnessName> = harnesses.into_iter().collect();
                let rules: Vec<RuleName> = rules.into_iter().collect();
                let (h, n, w, a) = (
                    harnesses.len(),
                    nodes.len(),
                    workspaces.len(),
                    accounts.len(),
                );
                let declarations = proptest::collection::vec(
                    (
                        proptest::bool::weighted(0.95),
                        proptest::collection::vec(proptest::bool::weighted(0.75), 4),
                    ),
                    h,
                );
                let dials = proptest::collection::vec(
                    (
                        proptest::bool::weighted(0.9),
                        0_u64..=100,
                        generate::dial(),
                        proptest::option::of(generate::dial()),
                    ),
                    h * TIERS.len(),
                );
                // A route's owner: 0 the installation's own, 1 the request's project, then an
                // ancestor.
                let owners = projects.1.len() + 2;
                let routes = proptest::collection::vec(
                    (
                        (0..rules.len(), 0..owners),
                        proptest::option::weighted(0.5, role()),
                        proptest::option::weighted(0.4, kind()),
                        proptest::collection::vec(proptest::bool::weighted(0.2), PATTERNS.len()),
                        select(TIERS.to_vec()),
                        proptest::option::weighted(0.4, 0..=h),
                        proptest::collection::vec(select(TIERS.to_vec()), 0..4),
                    ),
                    0..=5,
                );
                let policy = (
                    routes,
                    select(TIERS.to_vec()),
                    proptest::option::weighted(0.5, 0..=h),
                    dials,
                );
                let state = (
                    declarations,
                    proptest::collection::vec(
                        (
                            proptest::collection::vec(proptest::bool::weighted(0.8), h),
                            proptest::collection::vec(proptest::bool::weighted(0.75), w),
                            0_u32..4,
                            proptest::bool::weighted(0.85),
                        ),
                        n,
                    ),
                    proptest::collection::vec(
                        (
                            prop_oneof![
                                2 => (1_u8..=100).prop_map(Some),
                                1 => Just(Some(0)),
                                3 => Just(None),
                            ],
                            -7_200_000_i64..21_600_000,
                            proptest::collection::vec(proptest::bool::weighted(0.7), n * h),
                        ),
                        a,
                    ),
                    proptest::option::weighted(
                        0.6,
                        (proptest::bool::weighted(0.8), -7_200_000_i64..7_200_000),
                    ),
                    proptest::option::weighted(0.7, 0_u64..=120),
                );
                let request = (
                    prop_oneof![
                        4 => Just(0_u8),
                        1 => Just(1),
                        3 => Just(2),
                        2 => Just(3),
                    ],
                    recipe(),
                    (generate::id(AgentId::new), generate::id(SessionId::new)),
                    proptest::option::weighted(0.6, role()),
                    proptest::option::weighted(0.5, kind()),
                    proptest::collection::vec(any::<bool>(), PATHS.len()),
                    proptest::collection::vec(proptest::bool::weighted(0.1), CAPABILITIES.len()),
                    proptest::sample::subsequence(workspaces.clone(), 1..=w).prop_shuffle(),
                    proptest::option::weighted(
                        0.25,
                        (
                            select(TIERS.to_vec()),
                            proptest::option::weighted(0.85, (any::<usize>(), 0_u8..5)),
                            proptest::option::weighted(0.7, 0_usize..4),
                        ),
                    ),
                );
                (
                    Just((harnesses, nodes, workspaces, accounts, rules, projects, now)),
                    policy,
                    state,
                    request,
                )
            },
        )
        .prop_map(|(pools, policy, state, request)| build(pools, policy, state, request))
        .boxed()
}

/// The pools of a world: its harnesses, nodes, workspaces, accounts, route names, the request's
/// project with its ancestors, and its time.
type Pools = (
    Vec<HarnessName>,
    Vec<NodeId>,
    Vec<WorkspaceId>,
    Vec<AccountId>,
    Vec<RuleName>,
    (ProjectId, Vec<ProjectId>),
    Timestamp,
);

/// What the policy of a world is drawn as.
type PolicyDraw = (
    Vec<(
        (usize, usize),
        Option<RoleName>,
        Option<TaskKind>,
        Vec<bool>,
        Tier,
        Option<usize>,
        Vec<Tier>,
    )>,
    Tier,
    Option<usize>,
    Vec<(bool, u64, DialSetting, Option<DialSetting>)>,
);

/// What the state of a world is drawn as.
type StateDraw = (
    Vec<(bool, Vec<bool>)>,
    Vec<(Vec<bool>, Vec<bool>, u32, bool)>,
    Vec<(Option<u8>, i64, Vec<bool>)>,
    Option<(bool, i64)>,
    Option<u64>,
);

/// What the request of a world is drawn as.
type RequestDraw = (
    u8,
    Recipe,
    (AgentId, SessionId),
    Option<RoleName>,
    Option<TaskKind>,
    Vec<bool>,
    Vec<bool>,
    Vec<WorkspaceId>,
    Option<(Tier, Option<(usize, u8)>, Option<usize>)>,
);

/// A world from what was drawn.
fn build(pools: Pools, policy: PolicyDraw, state: StateDraw, request: RequestDraw) -> World {
    let (harnesses, nodes, workspaces, accounts, rules, (project, ancestors), now) = pools;
    let (route_draws, default, default_harness, dial_draws) = policy;
    let (declaration_draws, node_draws, account_draws, warm_draw, budget) = state;
    let (for_draw, recipe, (parent, of), role, kind, paths, needs, wanted, retry) = request;
    // The owners of routes: the installation's own, the request's project, then its ancestors.
    let owners: Vec<Option<ProjectId>> = core::iter::once(None)
        .chain(core::iter::once(Some(project)))
        .chain(ancestors.iter().copied().map(Some))
        .collect();
    // A name of a harness that no world declares, for a route or a default that names one.
    let stranger: HarnessName = "no-such-harness"
        .parse()
        .unwrap_or_else(|error| panic!("a harness name: {error:?}"));
    let harness_at = |at: usize| {
        harnesses
            .get(at)
            .cloned()
            .unwrap_or_else(|| stranger.clone())
    };
    let pattern = |text: &str| PathPattern::new(text).unwrap_or_else(|| panic!("{text}"));
    let routes = route_draws
        .into_iter()
        .map(
            |((name, owner), role, kind, patterns, tier, harness, ladder)| {
                let mut route = Route::new(rules[name].clone(), owners[owner], tier);
                route.when = When::default();
                route.when.role = role;
                route.when.kind = kind;
                route.when.paths = picked(&PATTERNS, &patterns)
                    .into_iter()
                    .map(pattern)
                    .collect();
                route.harness = harness.map(harness_at);
                route.ladder = ladder;
                route
            },
        )
        .collect();
    let dials = dial_draws
        .into_iter()
        .enumerate()
        .filter(|(_, (present, ..))| *present)
        .map(|(at, (_, cost, model, effort))| {
            let harness = harnesses[at / TIERS.len()].clone();
            Dial::new(harness, TIERS[at % TIERS.len()], model, effort, cost)
        })
        .collect();
    let mut policy = Policy::new(default, dials);
    policy.routes = routes;
    policy.harness = default_harness.map(harness_at);
    let declarations = harnesses
        .iter()
        .zip(declaration_draws)
        .filter(|(_, (present, _))| *present)
        .map(|(harness, (_, capabilities))| {
            let mut declaration = Declaration::new(
                harness.clone(),
                BTreeSet::from([Reach::Exec]),
                IdScope::Node,
            );
            for capability in picked(&CAPABILITIES, &capabilities) {
                declaration
                    .capabilities
                    .insert(capability, BTreeSet::from([Reach::Exec]));
            }
            declaration
        })
        .collect();
    let node_states = nodes
        .iter()
        .zip(node_draws)
        .map(|(node, (installed, has, load, up))| {
            let mut state = NodeState::new(*node);
            state.harnesses = picked(&harnesses, &installed);
            state.workspaces = picked(&workspaces, &has);
            state.load = load;
            state.up = up;
            state
        })
        .collect();
    let pairs: Vec<(NodeId, HarnessName)> = nodes
        .iter()
        .flat_map(|node| harnesses.iter().map(|harness| (*node, harness.clone())))
        .collect();
    let account_states = accounts
        .iter()
        .zip(account_draws)
        .map(|(account, (left, offset, profiles))| {
            let headroom = match left {
                Some(percent) => Headroom::Left(
                    Share::new(percent).unwrap_or_else(|| panic!("{percent} is a share")),
                ),
                None => Headroom::UsedUp {
                    until: at_offset(now, offset),
                },
            };
            let mut state = AccountState::new(*account, headroom);
            state.profiles = picked(&pairs, &profiles);
            state
        })
        .collect();
    let mut probe = Request::new(For::Launch, project);
    probe.role = role;
    probe.kind = kind;
    probe.paths = picked(&PATHS, &paths)
        .into_iter()
        .map(|text| {
            hive_core::event::artifact::WorkspacePath::try_from(text.to_owned())
                .unwrap_or_else(|error| panic!("{text}: {error}"))
        })
        .collect();
    probe.needs = picked(&CAPABILITIES, &needs).into_iter().collect();
    probe.workspaces = wanted;
    let routed = policy
        .first_match(&probe)
        .map_or(policy.default, |route| route.tier);
    let made = placement(&recipe, &harnesses, &nodes, &workspaces, &accounts, routed);
    probe.for_ = match for_draw {
        0 => For::Launch,
        1 => For::Worker {
            parent,
            placement: made,
        },
        2 => For::Rotation {
            of,
            placement: made,
        },
        _ => {
            let fields = match made.into_fields() {
                PlacementFields::Chosen {
                    harness,
                    node,
                    workspace,
                    model,
                    effort,
                    account,
                    ..
                }
                | PlacementFields::Observed {
                    harness,
                    node,
                    workspace,
                    model: Some(model),
                    effort,
                    account,
                } => PlacementFields::Observed {
                    harness,
                    node,
                    workspace,
                    model: Some(model),
                    effort,
                    account,
                },
                observed => observed,
            };
            For::Observed {
                placement: Placement::new(fields)
                    .unwrap_or_else(|error| panic!("an observed placement: {error}")),
            }
        }
    };
    // A retry names a route of the policy by its name and project, or one it does not have: one of
    // a name that no route has, or of a name that a route has but of the next owner in the ring,
    // whose namesake is not its route. Most often it failed at a tier of its route's ladder, so
    // that it has a step to climb or has climbed the last.
    let next_owner = |of: Option<ProjectId>| {
        let at = owners.iter().position(|owner| *owner == of).unwrap_or(0);
        owners[(at + 1) % owners.len()]
    };
    probe.retry = retry.map(|(failed, named, step)| {
        let (rule, project) = named
            .and_then(|(at, how)| {
                let route = policy.routes.get(at % policy.routes.len().max(1))?;
                let project = if how == 4 {
                    next_owner(route.project)
                } else {
                    route.project
                };
                Some((route.name.clone(), project))
            })
            .unwrap_or_else(|| {
                let rule = "no-such-route"
                    .parse()
                    .unwrap_or_else(|error| panic!("a rule name: {error:?}"));
                (rule, None)
            });
        let on_ladder = policy.route(&rule, project).zip(step).map(|(route, step)| {
            let steps: Vec<Tier> = core::iter::once(route.tier)
                .chain(route.ladder.iter().copied())
                .collect();
            // Three times in four a step below the last, and else the last.
            match steps.len() - 1 {
                below if below > 0 && step < 3 => steps[step % below],
                last => steps[last],
            }
        });
        Retry {
            failed: on_ladder.unwrap_or(failed),
            rule,
            project,
        }
    });
    let warm = warm_draw.map(|(same, offset)| {
        let session = if same {
            of
        } else {
            SessionId::new(now, [9; hive_core::id::RANDOM_BYTES])
        };
        Warm::new(session, at_offset(now, offset))
    });
    World {
        policy,
        request: probe,
        ancestors,
        harnesses: declarations,
        accounts: account_states,
        nodes: node_states,
        warm,
        now,
        budget,
    }
}

#[cfg(test)]
mod toy;

#[cfg(test)]
mod tests {
    use super::*;

    /// The worlds reach what the tests of the project of a route are about: routes of the
    /// installation's own, of the request's project and of an ancestor, two routes of one name in
    /// two projects, two of one name in one project, a retry whose route has a namesake of another
    /// project before it, and a retry of a name that the policy has only in another project.
    #[test]
    fn the_worlds_hold_routes_of_several_projects_and_namesakes() {
        let reached = Cell::new([0_u32; 7]);
        let count = |at: usize| {
            let mut counts = reached.get();
            counts[at] += 1;
            reached.set(counts);
        };
        let mut runner = TestRunner::new(config());
        let result = runner.run(&world(), |world| {
            let routes = &world.policy.routes;
            let own = Some(world.request.project);
            if routes.iter().any(|route| route.project.is_none()) {
                count(0);
            }
            if routes.iter().any(|route| route.project == own) {
                count(1);
            }
            if routes
                .iter()
                .any(|route| route.project.is_some() && route.project != own)
            {
                count(2);
            }
            let namesakes = |same: bool| {
                routes.iter().enumerate().any(|(at, route)| {
                    routes[..at].iter().any(|before| {
                        before.name == route.name && (before.project == route.project) == same
                    })
                })
            };
            if namesakes(false) {
                count(3);
            }
            if namesakes(true) {
                count(4);
            }
            if let Some(retry) = &world.request.retry {
                let at = routes
                    .iter()
                    .position(|route| route.name == retry.rule && route.project == retry.project);
                let before = |end: usize| {
                    routes[..end]
                        .iter()
                        .any(|route| route.name == retry.rule && route.project != retry.project)
                };
                if at.is_some_and(before) {
                    count(5);
                }
                if at.is_none() && before(routes.len()) {
                    count(6);
                }
            }
            Ok(())
        });
        assert!(result.is_ok(), "{result:?}");
        let what = [
            "a route of the installation's own",
            "a route of the request's project",
            "a route of an ancestor",
            "two routes of one name in two projects",
            "two routes of one name in one project",
            "a retry whose route has a namesake of another project before it",
            "a retry of a name that the policy has only in another project",
        ];
        for (at, reach) in reached.get().iter().enumerate() {
            assert!(
                *reach > 0,
                "No generated world holds {}. Next: mend the generator of worlds, world() and build() in crates/hive-router/src/contract/suite.rs",
                what[at]
            );
        }
    }
}
