//! The matcher: which tier a request gets, and what gave it.
//!
//! A retry climbs the ladder of the route that it names by its name and its project. Any other
//! request takes the tier of the first route of the policy whose `When` matches it
//! ([`Policy::first_match`]), and the policy's default where none matches. Each step is a function
//! of its own with one rule, so that a mutant of any line changes what one unit test sees.

use hive_core::placement::{Tier, TierSource};

use crate::contract::{NoPlacement, Policy, Request, Retry, Route};

/// The tier of a request, what gave it, the route of the tier where a route gave it, and whether
/// the request is a retry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tiered<'a> {
    /// The tier.
    pub tier: Tier,
    /// What gave it: `Rule`, `Default` or `Escalation`, the only sources of a tier that the
    /// contract fills.
    pub source: TierSource,
    /// The route that gave it: the route that matched, or the route whose ladder a retry climbed.
    pub route: Option<&'a Route>,
    /// Whether the request retries after a failed check.
    pub retry: bool,
}

/// The tier of a request: a retry's next rung ([`escalated`]), or the first match or the default
/// ([`matched`]).
pub fn tier<'a>(policy: &'a Policy, request: &Request) -> Result<Tiered<'a>, NoPlacement> {
    match &request.retry {
        Some(retry) => escalated(policy, retry),
        None => Ok(matched(policy, request)),
    }
}

/// The tier of the first route that matches the request, with the source `Rule` and its name and
/// project, or the policy's default with the source `Default`. Total: every request gets one.
pub fn matched<'a>(policy: &'a Policy, request: &Request) -> Tiered<'a> {
    match policy.first_match(request) {
        Some(route) => Tiered {
            tier: route.tier,
            source: rule_source(route),
            route: Some(route),
            retry: false,
        },
        None => Tiered {
            tier: policy.default,
            source: TierSource::Default {},
            route: None,
            retry: false,
        },
    }
}

/// The next rung of the ladder of the route that a retry names, with the source `Escalation`, or
/// [`NoPlacement::LadderDone`] where the policy has no route of that name and project, the tier
/// that failed is not on its ladder, or it is the last.
pub fn escalated<'a>(policy: &'a Policy, retry: &Retry) -> Result<Tiered<'a>, NoPlacement> {
    let done = || NoPlacement::LadderDone {
        rule: retry.rule.clone(),
        project: retry.project,
    };
    let route = policy.route(&retry.rule, retry.project).ok_or_else(done)?;
    let tier = next_rung(route, retry.failed).ok_or_else(done)?;
    Ok(Tiered {
        tier,
        source: TierSource::Escalation {
            rule: route.name.clone(),
            project: route.project,
        },
        route: Some(route),
        retry: true,
    })
}

/// The rung after a tier on a route's ladder, whose own tier is the first rung: `None` where the
/// tier is not on it or is the last. Where a tier stands on it twice, its first place counts.
pub fn next_rung(route: &Route, failed: Tier) -> Option<Tier> {
    let mut rungs = core::iter::once(route.tier).chain(route.ladder.iter().copied());
    rungs.position(|tier| tier == failed)?;
    rungs.next()
}

/// The source of a tier that a route gave: `Rule`, with the route's name and the project that
/// declares it.
pub fn rule_source(route: &Route) -> TierSource {
    TierSource::Rule {
        rule: route.name.clone(),
        project: route.project,
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::artifact::WorkspacePath;
    use hive_core::id::{ProjectId, RANDOM_BYTES};
    use hive_core::name::RuleName;
    use hive_core::time::Timestamp;

    use super::*;
    use crate::contract::{For, PathPattern, TaskKind};

    fn project(seed: u8) -> ProjectId {
        let at = Timestamp::from_unix_millis(1_700_000_000_000)
            .unwrap_or_else(|error| panic!("a time: {error}"));
        ProjectId::new(at, [seed; RANDOM_BYTES])
    }

    fn name(text: &str) -> RuleName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a rule name: {error:?}"))
    }

    /// A route of a name and a project that gives a tier wherever it is asked.
    fn route(text: &str, project: Option<ProjectId>, tier: Tier) -> Route {
        Route::new(name(text), project, tier)
    }

    fn of_role(mut route: Route, role: &str) -> Route {
        route.when.role = Some(role.parse().unwrap_or_else(|error| panic!("{error:?}")));
        route
    }

    fn of_kind(mut route: Route, kind: &str) -> Route {
        route.when.kind = Some(TaskKind::new(kind).unwrap_or_else(|| panic!("{kind}")));
        route
    }

    fn of_paths(mut route: Route, patterns: &[&str]) -> Route {
        route.when.paths = patterns
            .iter()
            .map(|text| PathPattern::new(text).unwrap_or_else(|| panic!("{text}")))
            .collect();
        route
    }

    fn with_ladder(mut route: Route, ladder: &[Tier]) -> Route {
        route.ladder = ladder.to_vec();
        route
    }

    fn policy(routes: Vec<Route>) -> Policy {
        let mut policy = Policy::new(Tier::Standard, Vec::new());
        policy.routes = routes;
        policy
    }

    /// A request of the project 1 with a role, a kind and paths, where they are given.
    fn request(role: Option<&str>, kind: Option<&str>, paths: &[&str]) -> Request {
        let mut request = Request::new(For::Launch, project(1));
        request.role = role.map(|role| role.parse().unwrap_or_else(|error| panic!("{error:?}")));
        request.kind = kind.map(|kind| TaskKind::new(kind).unwrap_or_else(|| panic!("{kind}")));
        request.paths = paths
            .iter()
            .map(|text| {
                WorkspacePath::try_from((*text).to_owned())
                    .unwrap_or_else(|error| panic!("{error}"))
            })
            .collect();
        request
    }

    fn retry(text: &str, project: Option<ProjectId>, failed: Tier) -> Request {
        let mut request = request(None, None, &[]);
        request.retry = Some(Retry {
            failed,
            rule: name(text),
            project,
        });
        request
    }

    /// The tier and its source that the matcher gives.
    fn tiered(policy: &Policy, request: &Request) -> Result<(Tier, TierSource), NoPlacement> {
        tier(policy, request).map(|tiered| (tiered.tier, tiered.source))
    }

    fn by_rule(text: &str, project: Option<ProjectId>, tier: Tier) -> (Tier, TierSource) {
        let source = TierSource::Rule {
            rule: name(text),
            project,
        };
        (tier, source)
    }

    fn by_default(tier: Tier) -> (Tier, TierSource) {
        (tier, TierSource::Default {})
    }

    fn escalation(text: &str, project: Option<ProjectId>, tier: Tier) -> (Tier, TierSource) {
        let source = TierSource::Escalation {
            rule: name(text),
            project,
        };
        (tier, source)
    }

    fn done(text: &str, project: Option<ProjectId>) -> NoPlacement {
        NoPlacement::LadderDone {
            rule: name(text),
            project,
        }
    }

    #[test]
    fn a_role_rule_gives_its_tier() {
        let up = Some(project(2));
        let policy = policy(vec![of_role(route("review", up, Tier::Deep), "reviewer")]);
        assert_eq!(
            tiered(&policy, &request(Some("reviewer"), None, &[])),
            Ok(by_rule("review", up, Tier::Deep))
        );
        assert_eq!(
            tiered(&policy, &request(Some("coordinator"), None, &[])),
            Ok(by_default(Tier::Standard))
        );
        assert_eq!(
            tiered(&policy, &request(None, None, &[])),
            Ok(by_default(Tier::Standard))
        );
    }

    #[test]
    fn a_kind_rule_gives_its_tier() {
        let policy = policy(vec![of_kind(
            route("chores", None, Tier::Fast),
            "mechanical",
        )]);
        assert_eq!(
            tiered(&policy, &request(None, Some("mechanical"), &[])),
            Ok(by_rule("chores", None, Tier::Fast))
        );
        assert_eq!(
            tiered(&policy, &request(None, Some("bulk-read"), &[])),
            Ok(by_default(Tier::Standard))
        );
        assert_eq!(
            tiered(&policy, &request(None, None, &[])),
            Ok(by_default(Tier::Standard))
        );
    }

    #[test]
    fn a_path_rule_matches_any_path_of_the_request() {
        let own = Some(project(1));
        let pinned = of_paths(
            route("media", own, Tier::Max),
            &["agents/**/net/**", "crates/media/**"],
        );
        let policy = policy(vec![pinned]);
        for paths in [
            &["docs/readme.md", "crates/media/src/lib.rs"][..],
            &["agents/a/net/x.rs"][..],
        ] {
            assert_eq!(
                tiered(&policy, &request(None, None, paths)),
                Ok(by_rule("media", own, Tier::Max)),
                "{paths:?}"
            );
        }
        for paths in [&["docs/readme.md"][..], &[][..]] {
            assert_eq!(
                tiered(&policy, &request(None, None, paths)),
                Ok(by_default(Tier::Standard)),
                "{paths:?}"
            );
        }
    }

    #[test]
    fn a_rule_of_two_conditions_needs_both() {
        let both = of_kind(
            of_role(route("quick-review", None, Tier::Fast), "reviewer"),
            "mechanical",
        );
        let policy = policy(vec![both]);
        assert_eq!(
            tiered(&policy, &request(Some("reviewer"), Some("mechanical"), &[])),
            Ok(by_rule("quick-review", None, Tier::Fast))
        );
        for (role, kind) in [
            (Some("reviewer"), None),
            (None, Some("mechanical")),
            (Some("reviewer"), Some("bulk-read")),
            (Some("coordinator"), Some("mechanical")),
        ] {
            assert_eq!(
                tiered(&policy, &request(role, kind, &[])),
                Ok(by_default(Tier::Standard)),
                "{role:?} {kind:?}"
            );
        }
    }

    #[test]
    fn the_first_rule_wins() {
        let review = of_role(route("review", None, Tier::Deep), "reviewer");
        let chores = of_kind(route("chores", None, Tier::Fast), "mechanical");
        let asked = request(Some("reviewer"), Some("mechanical"), &[]);
        assert_eq!(
            tiered(&policy(vec![review.clone(), chores.clone()]), &asked),
            Ok(by_rule("review", None, Tier::Deep))
        );
        assert_eq!(
            tiered(&policy(vec![chores, review]), &asked),
            Ok(by_rule("chores", None, Tier::Fast))
        );
    }

    #[test]
    fn no_rule_gives_the_default() {
        let asked = request(Some("coordinator"), Some("bulk-read"), &["src/main.rs"]);
        let empty = policy(Vec::new());
        assert_eq!(
            matched(&empty, &asked),
            Tiered {
                tier: Tier::Standard,
                source: TierSource::Default {},
                route: None,
                retry: false,
            }
        );
        let mut other = policy(vec![of_role(route("review", None, Tier::Deep), "reviewer")]);
        other.default = Tier::Bulk;
        assert_eq!(tiered(&other, &asked), Ok(by_default(Tier::Bulk)));
    }

    #[test]
    fn a_retry_climbs_the_ladder_of_its_rule() {
        let own = Some(project(1));
        let ladder = with_ladder(
            route("tests", own, Tier::Fast),
            &[Tier::Standard, Tier::Deep],
        );
        let policy = policy(vec![ladder.clone()]);
        assert_eq!(
            tiered(&policy, &retry("tests", own, Tier::Fast)),
            Ok(escalation("tests", own, Tier::Standard))
        );
        assert_eq!(
            tiered(&policy, &retry("tests", own, Tier::Standard)),
            Ok(escalation("tests", own, Tier::Deep))
        );
        let climbed = tier(&policy, &retry("tests", own, Tier::Fast));
        assert_eq!(climbed.as_ref().map(|tiered| tiered.retry), Ok(true));
        assert_eq!(climbed.map(|tiered| tiered.route), Ok(Some(&ladder)));
    }

    #[test]
    fn a_retry_climbs_its_ladder_whether_or_not_a_rule_matches() {
        let own = Some(project(1));
        let review = of_role(route("review", None, Tier::Max), "reviewer");
        let ladder = with_ladder(
            of_role(route("tests", own, Tier::Fast), "coordinator"),
            &[Tier::Deep],
        );
        let policy = policy(vec![review, ladder]);
        let mut asked = retry("tests", own, Tier::Fast);
        asked.role = Some(
            "reviewer"
                .parse()
                .unwrap_or_else(|error| panic!("{error:?}")),
        );
        assert_eq!(
            tiered(&policy, &asked),
            Ok(escalation("tests", own, Tier::Deep))
        );
    }

    #[test]
    fn a_retry_climbs_the_ladder_of_its_project_and_not_of_a_namesake() {
        let (own, up) = (Some(project(1)), Some(project(2)));
        let namesake = with_ladder(route("tests", up, Tier::Fast), &[Tier::Standard]);
        let its_own = with_ladder(route("tests", own, Tier::Fast), &[Tier::Deep]);
        let policy = policy(vec![namesake, its_own]);
        assert_eq!(
            tiered(&policy, &retry("tests", own, Tier::Fast)),
            Ok(escalation("tests", own, Tier::Deep))
        );
        assert_eq!(
            tiered(&policy, &retry("tests", up, Tier::Fast)),
            Ok(escalation("tests", up, Tier::Standard))
        );
        assert_eq!(
            tiered(&policy, &retry("tests", None, Tier::Fast)),
            Err(done("tests", None))
        );
    }

    #[test]
    fn the_last_rung_is_ladder_done() {
        let own = Some(project(1));
        let ladder = with_ladder(
            route("tests", own, Tier::Fast),
            &[Tier::Standard, Tier::Deep],
        );
        let bare = route("bare", own, Tier::Fast);
        let policy = policy(vec![ladder, bare]);
        assert_eq!(
            tiered(&policy, &retry("tests", own, Tier::Deep)),
            Err(done("tests", own))
        );
        assert_eq!(
            tiered(&policy, &retry("bare", own, Tier::Fast)),
            Err(done("bare", own))
        );
    }

    #[test]
    fn a_retry_of_a_tier_off_the_ladder_is_ladder_done() {
        let own = Some(project(1));
        let ladder = with_ladder(route("tests", own, Tier::Fast), &[Tier::Standard]);
        let policy = policy(vec![ladder]);
        assert_eq!(
            tiered(&policy, &retry("tests", own, Tier::Max)),
            Err(done("tests", own))
        );
    }

    #[test]
    fn a_retry_of_an_unknown_rule_is_ladder_done() {
        let own = Some(project(1));
        let policy = policy(vec![with_ladder(
            route("tests", own, Tier::Fast),
            &[Tier::Deep],
        )]);
        assert_eq!(
            tiered(&policy, &retry("lint", own, Tier::Fast)),
            Err(done("lint", own))
        );
        assert_eq!(
            tiered(&policy, &retry("tests", Some(project(3)), Tier::Fast)),
            Err(done("tests", Some(project(3))))
        );
    }

    #[test]
    fn a_tier_twice_on_a_ladder_counts_at_its_first_place() {
        let ladder = with_ladder(
            route("tests", None, Tier::Fast),
            &[Tier::Standard, Tier::Fast, Tier::Deep],
        );
        assert_eq!(next_rung(&ladder, Tier::Fast), Some(Tier::Standard));
        assert_eq!(next_rung(&ladder, Tier::Standard), Some(Tier::Fast));
        assert_eq!(next_rung(&ladder, Tier::Deep), None);
        assert_eq!(next_rung(&ladder, Tier::Bulk), None);
        let policy = policy(vec![ladder]);
        assert_eq!(
            tiered(&policy, &retry("tests", None, Tier::Fast)),
            Ok(escalation("tests", None, Tier::Standard))
        );
    }

    #[test]
    fn a_rule_is_named_with_the_project_that_declares_it() {
        let up = Some(project(2));
        assert_eq!(
            rule_source(&route("review", up, Tier::Deep)),
            by_rule("review", up, Tier::Deep).1
        );
        assert_eq!(
            rule_source(&route("review", None, Tier::Deep)),
            by_rule("review", None, Tier::Deep).1
        );
    }
}
