//! Escalation: a step whose check failed at a tier is tried again one tier up, by the ladder of the
//! route that gave its tier, and how often the work of each route escalates is measured
//! (`docs/concepts/router.md`, Escalation, and `docs/concepts/cost.md`, What to measure).
//!
//! Cheaper first is safe only with a check behind it. A step runs at its routed tier and is
//! checked, by tests, a script or a reviewer. Where the check fails, [`after`] asks the router for
//! the same request again with a [`Retry`] that names the tier that failed and the route whose
//! ladder it climbs, and the router places it one rung up ([`Router`]). Where no rung is left, or
//! the router places the retry nowhere, a needs-you item is raised, and [`Raise`] says why.
//!
//! The route of a retry is the route of the placement that failed, as the source of its tier names
//! it, and never a route that the request matches now: a route of the same name that another
//! project declares has a ladder of its own (the note of B04 on ticket #36). The tier that failed
//! is the tier that ran. Where the budget lowered a step off the ladder of its route, the route
//! gave it a dearer tier than the one that failed, and no rung was climbed: the step is not tried
//! again, and [`Raise::Lowered`] names both tiers, so that the person looks at the budget and not at
//! the ladder.
//!
//! The router gives the placement of a retry alone. What failed is no part of a request: whoever
//! starts the retry, the coordinator or the step of a workflow, attaches it to the brief.
//!
//! - [`rate`]: how often the work of each route escalated, from the decisions that the router
//!   recorded.
//!
//! Nothing here reads a clock, a file or a store: the request, the placement that failed and the
//! state are handed in, and the router decides.

pub mod rate;

use hive_core::event::placement::Chosen;
use hive_core::placement::{Tier, TierSource};

use crate::contract::{Decision, NoPlacement, Request, Retry, Router, State};

/// Why a step whose check failed is not tried again, which the needs-you item raised for it says.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Raise {
    /// No route gave the tier that failed, so no ladder climbs from it: a role, a template, a
    /// step of a workflow, the default or a person named it.
    NoLadder {
        /// The source of the tier that failed.
        source: TierSource,
    },
    /// The budget lowered the step to a tier that no ladder climbs from, and it failed there. The
    /// tier that the rules gave it was never tried, so what holds the work back is the budget.
    /// A route that is gone since is told so too: the router says of it what it says of a ladder
    /// that is climbed.
    Lowered {
        /// The tier that the source gave, which the budget did not leave it.
        from: Tier,
        /// The tier that ran and failed.
        to: Tier,
        /// The source of the tier that the budget lowered.
        source: TierSource,
    },
    /// The router placed the retry nowhere: the ladder of its route is climbed, the route is gone,
    /// the tier that failed is not on its ladder, the retry is beyond the budget, or nothing else
    /// that a placement needs fits.
    NotPlaced {
        /// The retry asked for.
        retry: Retry,
        /// Why the router placed it nowhere.
        why: NoPlacement,
    },
}

/// The retry of a step whose check failed at this placement: the tier that ran, and the route
/// that gave it, by the name and the project that the source of its tier names. That source is
/// `Rule` for a first try and `Escalation` for a retry before it. `None` where no route gave the
/// tier.
pub fn retry(failed: &Chosen) -> Option<Retry> {
    match &failed.reason.tier {
        TierSource::Rule { rule, project } | TierSource::Escalation { rule, project } => {
            Some(Retry {
                failed: failed.tier,
                rule: rule.clone(),
                project: *project,
            })
        }
        TierSource::Role { .. }
        | TierSource::Template { .. }
        | TierSource::Workflow { .. }
        | TierSource::Default {}
        | TierSource::Person { .. } => None,
    }
}

/// What follows a failed check of a step that ran at `failed`, the placement of `request`: the
/// router's decision for the same request one rung up the ladder of the route that gave the tier
/// that failed, or why a needs-you item is raised instead.
///
/// The request is asked again as it was, with the retry in place of any retry it named before, so
/// a second failure climbs from the rung of the first retry. The state is the state of the decision
/// of the retry: its time, and what is left of the budget then.
///
/// `failed` is a placement that was applied, so that the tier it names is the tier that ran: one
/// decided at `enforce`, or one decided at `advise` that the person or the coordinator applied. At
/// `advise` a choice may be passed over, which the decision does not say, and in shadow none is
/// applied. After a step that ran at another tier than the one decided, no retry is asked here.
///
/// # Errors
///
/// [`Raise::Lowered`] where the budget lowered the step to a tier that no ladder climbs from,
/// [`Raise::NoLadder`] where no route gave the tier that failed, and [`Raise::NotPlaced`] where the
/// router places the retry nowhere.
pub fn after<R: Router>(
    router: &R,
    request: &Request,
    failed: &Chosen,
    state: &State<'_>,
) -> Result<Decision, Raise> {
    let source = || failed.reason.tier.clone();
    let lowered = failed.reason.downgraded_from.map(|from| Raise::Lowered {
        from,
        to: failed.tier,
        source: source(),
    });
    let Some(retry) = retry(failed) else {
        return Err(lowered.unwrap_or_else(|| Raise::NoLadder { source: source() }));
    };
    let mut again = request.clone();
    again.retry = Some(retry.clone());
    router
        .route(&again, state)
        .map_err(|why| match (why, lowered) {
            (NoPlacement::LadderDone { .. }, Some(lowered)) => lowered,
            (why, _) => Raise::NotPlaced { retry, why },
        })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeSet;

    use hive_adapter::{AdapterLevel, Declaration, IdScope};
    use hive_core::id::{AgentId, NodeId, PersonId, ProjectId, RANDOM_BYTES, WorkspaceId};
    use hive_core::name::{HarnessName, RuleName};
    use hive_core::placement::{DialSetting, Placement, PlacementFields, Reason, Tier, TierSource};
    use hive_core::time::Timestamp;

    use super::*;
    use crate::contract::{Dial, For, Policy, Route};
    use crate::rules::Rules;

    pub(crate) const NOW: i64 = 1_700_000_000_000;

    pub(crate) fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).unwrap_or_else(|error| panic!("{millis}: {error}"))
    }

    pub(crate) fn rule(text: &str) -> RuleName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a name: {error:?}"))
    }

    pub(crate) fn project(seed: u8) -> ProjectId {
        ProjectId::new(at(NOW), [seed; RANDOM_BYTES])
    }

    pub(crate) fn harness() -> HarnessName {
        "claude-code"
            .parse()
            .unwrap_or_else(|error| panic!("a harness: {error:?}"))
    }

    fn model(text: &str) -> DialSetting {
        DialSetting::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    /// A placement chosen at a tier, whose tier came from a source.
    pub(crate) fn chosen(tier: Tier, source: TierSource) -> Chosen {
        Chosen {
            harness: harness(),
            node: NodeId::new(at(NOW), [3; RANDOM_BYTES]),
            workspace: WorkspaceId::new(at(NOW), [4; RANDOM_BYTES]),
            tier,
            model: model(&format!("model-{tier:?}")),
            effort: None,
            account: None,
            reason: Reason {
                harness: None,
                tier: source,
                downgraded_from: None,
                account: None,
                node: None,
                workspace: None,
            },
        }
    }

    /// The route `reviewers` of the project 1: `deep` for the role `reviewer`, with the ladder
    /// `max`.
    pub(crate) fn reviewers() -> Route {
        let mut route = Route::new(rule("reviewers"), Some(project(1)), Tier::Deep);
        route.when.role = Some(
            "reviewer"
                .parse()
                .unwrap_or_else(|error| panic!("a role: {error:?}")),
        );
        route.ladder = vec![Tier::Max];
        route
    }

    /// A policy of these routes, with a dial of every tier on the harness, each costing its place
    /// in the order `bulk`, `fast`, `standard`, `deep`, `max`.
    pub(crate) fn policy(routes: Vec<Route>) -> Policy {
        let dials = [
            Tier::Bulk,
            Tier::Fast,
            Tier::Standard,
            Tier::Deep,
            Tier::Max,
        ]
        .into_iter()
        .zip(1..)
        .map(|(tier, cost)| {
            Dial::new(
                harness(),
                tier,
                model(&format!("model-{tier:?}")),
                None,
                cost,
            )
        })
        .collect();
        let mut policy = Policy::new(Tier::Standard, dials);
        policy.routes = routes;
        policy
    }

    /// A worker of the role `reviewer` in the project 1, inside a session of the harness.
    pub(crate) fn reviewer() -> Request {
        let parent = Placement::new(PlacementFields::Observed {
            harness: harness(),
            node: NodeId::new(at(NOW), [3; RANDOM_BYTES]),
            workspace: WorkspaceId::new(at(NOW), [4; RANDOM_BYTES]),
            model: None,
            effort: None,
            account: None,
        })
        .unwrap_or_else(|error| panic!("a placement: {error}"));
        let mut request = Request::new(
            For::Worker {
                parent: AgentId::new(at(NOW), [5; RANDOM_BYTES]),
                placement: parent,
            },
            project(1),
        );
        request.role = Some(
            "reviewer"
                .parse()
                .unwrap_or_else(|error| panic!("a role: {error:?}")),
        );
        request
    }

    /// The declaration of the harness, which a worker's placement asks for.
    pub(crate) fn declared() -> Vec<Declaration> {
        let levels = BTreeSet::from([AdapterLevel::Exec]);
        vec![Declaration::new(harness(), levels, IdScope::Node)]
    }

    #[test]
    fn a_failure_at_the_tier_of_a_route_is_tried_one_rung_up_its_ladder() {
        let router = Rules::new(policy(vec![reviewers()]));
        let harnesses = declared();
        let state = State::new(at(NOW), &harnesses, &[], &[]);
        let first = router
            .route(&reviewer(), &state)
            .unwrap_or_else(|why| panic!("the first try is placed: {why}"));
        assert_eq!(first.chosen().tier, Tier::Deep);
        let again = after(&router, &reviewer(), first.chosen(), &state)
            .unwrap_or_else(|raise| panic!("the retry is placed: {raise:?}"));
        assert_eq!(again.chosen().tier, Tier::Max, "one rung up the ladder");
        assert_eq!(
            again.chosen().reason.tier,
            TierSource::Escalation {
                rule: rule("reviewers"),
                project: Some(project(1)),
            },
            "the retry names the ladder of the route that gave the tier"
        );
    }

    #[test]
    fn a_failure_at_the_last_rung_raises_an_item() {
        let router = Rules::new(policy(vec![reviewers()]));
        let harnesses = declared();
        let state = State::new(at(NOW), &harnesses, &[], &[]);
        let first = router
            .route(&reviewer(), &state)
            .unwrap_or_else(|why| panic!("the first try is placed: {why}"));
        let second = after(&router, &reviewer(), first.chosen(), &state)
            .unwrap_or_else(|raise| panic!("the retry is placed: {raise:?}"));
        let mut retried = reviewer();
        retried.retry = retry(first.chosen());
        let raised = after(&router, &retried, second.chosen(), &state);
        assert_eq!(
            raised,
            Err(Raise::NotPlaced {
                retry: Retry {
                    failed: Tier::Max,
                    rule: rule("reviewers"),
                    project: Some(project(1)),
                },
                why: NoPlacement::LadderDone {
                    rule: rule("reviewers"),
                    project: Some(project(1)),
                },
            }),
            "the ladder ends at its last rung"
        );
    }

    #[test]
    fn a_tier_that_no_route_gave_raises_an_item_at_once() {
        let router = Rules::new(policy(vec![reviewers()]));
        let harnesses = declared();
        let state = State::new(at(NOW), &harnesses, &[], &[]);
        let mut writer = reviewer();
        writer.role = Some(
            "writer"
                .parse()
                .unwrap_or_else(|error| panic!("a role: {error:?}")),
        );
        let first = router
            .route(&writer, &state)
            .unwrap_or_else(|why| panic!("the default places it: {why}"));
        assert_eq!(first.chosen().reason.tier, TierSource::Default {});
        assert_eq!(
            after(&router, &writer, first.chosen(), &state),
            Err(Raise::NoLadder {
                source: TierSource::Default {},
            })
        );
    }

    #[test]
    fn the_retry_climbs_the_route_of_the_placement_and_not_the_route_the_request_matches() {
        // Two routes of one name: the project 1's, with the ladder `max`, and the project 2's,
        // which matches the request first and has no ladder. The placement that failed names the
        // project 1's route, so the retry climbs that ladder.
        let mut other = reviewers();
        other.project = Some(project(2));
        other.ladder = Vec::new();
        let router = Rules::new(policy(vec![other, reviewers()]));
        let harnesses = declared();
        let state = State::new(at(NOW), &harnesses, &[], &[]);
        let failed = chosen(
            Tier::Deep,
            TierSource::Rule {
                rule: rule("reviewers"),
                project: Some(project(1)),
            },
        );
        let again = after(&router, &reviewer(), &failed, &state)
            .unwrap_or_else(|raise| panic!("the retry is placed: {raise:?}"));
        assert_eq!(again.chosen().tier, Tier::Max);
    }

    #[test]
    fn a_route_of_the_installation_or_of_a_project_above_climbs_its_own_ladder() {
        // The request is of the project 1, and the route that gives its tier is declared by the
        // installation or by the project 9 above it: the retry names that project and never the
        // request's, for which the policy has a route of the same name with no ladder.
        for declared_by in [None, Some(project(9))] {
            let mut above = reviewers();
            above.project = declared_by;
            let mut own = reviewers();
            own.ladder = Vec::new();
            let router = Rules::new(policy(vec![above, own]));
            let harnesses = declared();
            let state = State::new(at(NOW), &harnesses, &[], &[]);
            let first = router
                .route(&reviewer(), &state)
                .unwrap_or_else(|why| panic!("the first try is placed: {why}"));
            let again = after(&router, &reviewer(), first.chosen(), &state)
                .unwrap_or_else(|raise| panic!("{declared_by:?}: the retry is placed: {raise:?}"));
            assert_eq!(again.chosen().tier, Tier::Max, "{declared_by:?}");
            assert_eq!(
                again.chosen().reason.tier,
                TierSource::Escalation {
                    rule: rule("reviewers"),
                    project: declared_by,
                }
            );
        }
    }

    #[test]
    fn a_retry_beyond_the_budget_raises_an_item() {
        let router = Rules::new(policy(vec![reviewers()]));
        let harnesses = declared();
        let mut state = State::new(at(NOW), &harnesses, &[], &[]);
        // `deep` costs 4 and `max` 5: the first try fits, its retry does not.
        state.budget = Some(4);
        let first = router
            .route(&reviewer(), &state)
            .unwrap_or_else(|why| panic!("the first try is placed: {why}"));
        assert_eq!(first.chosen().tier, Tier::Deep);
        assert!(
            matches!(
                after(&router, &reviewer(), first.chosen(), &state),
                Err(Raise::NotPlaced {
                    why: NoPlacement::OverBudget,
                    ..
                })
            ),
            "a retry is never lowered, since a lower tier would only fail again"
        );
    }

    #[test]
    fn a_step_that_the_budget_lowered_off_the_ladder_names_both_tiers_and_no_climbed_ladder() {
        let router = Rules::new(policy(vec![reviewers()]));
        let harnesses = declared();
        let mut state = State::new(at(NOW), &harnesses, &[], &[]);
        // `deep` costs 4: a budget of 3 lowers it to `standard`, which is not on the ladder.
        state.budget = Some(3);
        let first = router
            .route(&reviewer(), &state)
            .unwrap_or_else(|why| panic!("the first try is placed: {why}"));
        assert_eq!(first.chosen().tier, Tier::Standard);
        assert_eq!(first.chosen().reason.downgraded_from, Some(Tier::Deep));
        state.budget = None;
        assert_eq!(
            after(&router, &reviewer(), first.chosen(), &state),
            Err(Raise::Lowered {
                from: Tier::Deep,
                to: Tier::Standard,
                source: TierSource::Rule {
                    rule: rule("reviewers"),
                    project: Some(project(1)),
                },
            }),
            "no rung was climbed: the budget took the tier of the route away"
        );
    }

    #[test]
    fn a_step_of_no_route_that_the_budget_lowered_names_the_budget_as_well() {
        let router = Rules::new(policy(Vec::new()));
        let harnesses = declared();
        let mut state = State::new(at(NOW), &harnesses, &[], &[]);
        // The default `standard` costs 3: a budget of 2 lowers it to `fast`.
        state.budget = Some(2);
        let first = router
            .route(&reviewer(), &state)
            .unwrap_or_else(|why| panic!("the default places it: {why}"));
        assert_eq!(
            after(&router, &reviewer(), first.chosen(), &state),
            Err(Raise::Lowered {
                from: Tier::Standard,
                to: Tier::Fast,
                source: TierSource::Default {},
            })
        );
    }

    #[test]
    fn a_step_lowered_to_a_tier_of_its_ladder_climbs_from_there() {
        // The ladder of `deep` names `standard` and then `max`, so a step that the budget lowered to
        // `standard` failed on a rung, and the next one is `max`.
        let mut route = reviewers();
        route.ladder = vec![Tier::Standard, Tier::Max];
        let router = Rules::new(policy(vec![route]));
        let harnesses = declared();
        let mut state = State::new(at(NOW), &harnesses, &[], &[]);
        state.budget = Some(3);
        let first = router
            .route(&reviewer(), &state)
            .unwrap_or_else(|why| panic!("the first try is placed: {why}"));
        assert_eq!(first.chosen().reason.downgraded_from, Some(Tier::Deep));
        assert!(
            matches!(
                after(&router, &reviewer(), first.chosen(), &state),
                Err(Raise::NotPlaced {
                    why: NoPlacement::OverBudget,
                    ..
                })
            ),
            "a rung beyond the budget says so"
        );
        state.budget = None;
        let again = after(&router, &reviewer(), first.chosen(), &state)
            .unwrap_or_else(|raise| panic!("the retry is placed: {raise:?}"));
        assert_eq!(again.chosen().tier, Tier::Max);
    }

    #[test]
    fn only_a_route_gives_a_retry() {
        let route = || rule("reviewers");
        let person = PersonId::new(at(NOW), [6; RANDOM_BYTES]);
        // Each source, with the project that its retry names, or `None` where it gives no retry.
        let sources = [
            (
                TierSource::Rule {
                    rule: route(),
                    project: None,
                },
                Some(None),
            ),
            (
                TierSource::Escalation {
                    rule: route(),
                    project: Some(project(9)),
                },
                Some(Some(project(9))),
            ),
            (
                TierSource::Template {
                    template: "second-opinion"
                        .parse()
                        .unwrap_or_else(|error| panic!("a template: {error:?}")),
                },
                None,
            ),
            (
                TierSource::Workflow {
                    workflow: "release"
                        .parse()
                        .unwrap_or_else(|error| panic!("a workflow: {error:?}")),
                    step: "verify"
                        .parse()
                        .unwrap_or_else(|error| panic!("a step: {error:?}")),
                },
                None,
            ),
            (
                TierSource::Role {
                    role: "reviewer"
                        .parse()
                        .unwrap_or_else(|error| panic!("a role: {error:?}")),
                },
                None,
            ),
            (TierSource::Default {}, None),
            (TierSource::Person { person }, None),
        ];
        for (source, of) in sources {
            let failed = chosen(Tier::Fast, source.clone());
            let want = of.map(|project| Retry {
                failed: Tier::Fast,
                rule: route(),
                project,
            });
            assert_eq!(retry(&failed), want, "{source:?}");
        }
    }
}
