//! The policy of a request, made from the router's files along the project tree.
//!
//! The router takes the routes in the order given and does not read the tree (B04's note on
//! ticket #19). This module is whoever puts them in order, and the order is (D3 of B19):
//!
//! 1. the pins of the installation's own file;
//! 2. the pins of the projects, from the farthest ancestor of the request's project down to the
//!    project itself: a pin set above holds all the way down, so no pin below and no rule comes
//!    before it;
//! 3. the other rules of the projects, from the request's project up to the farthest ancestor: of
//!    two plain rules the nearer wins;
//! 4. the other rules of the installation's own file;
//! 5. the rules of the file that Hive ships, last.
//!
//! The ladder of a route holds each tier once, at its first place on the rungs of its rule, whose
//! own tier is the first rung ([`route_of`]). The contract climbs from the first place of the
//! tier that failed, so a ladder that named a tier again would lead a climb back down to it, and
//! the climb would never end.
//!
//! Each file keeps its own order. A rule is named by its name and the project that declares it,
//! and of two of one name and one project the first in this order stands. Where several checkouts
//! of one project hold its file, [`super::files`] makes one level of them that holds each name
//! once, the first checkout's, whether it or a later one is a pin, so that a later checkout's pin
//! never stands over the first checkout's rule of its name.
//!
//! Every ancestor of the request's project is in reach, whether it is sealed or not (D2 of B19). A
//! seal stops content, and the accounts, landscapes and secret handles from above, and not a rule:
//! a rule is the person's own policy, and a requirement that ended at a seal unseen would be lost
//! where it matters most. So a seal is no input here, and nothing can stop at one.
//!
//! The default tier and the default harness are each of the nearest file that names one, then the
//! installation's, then the shipped one. The dials are the installation's first, then the request's
//! project's, then those of each ancestor upward, then the shipped ones, so that the first dial of
//! a harness and a tier holds whole: the installation's dial of a tier stands over every project's
//! (D13 of B19), so that no file of a repository changes what a pin or a tier of the person's own
//! file places, and of two projects' the nearer one's replaces the farther (B11's D30). Each dial
//! costs what [`crate::tiers::cost_of`] gives its model.

use hive_core::id::ProjectId;
use hive_core::name::{HarnessName, RuleName};
use hive_core::placement::{DialSetting, Tier};

use crate::contract::{Policy, Route, When};

/// One router file at one level of the tree, as the registry read it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Level {
    /// The project whose file it is, or `None` for the installation's own and the shipped one.
    pub project: Option<ProjectId>,
    /// Its rules, in the order of the file.
    pub rules: Vec<RuleDef>,
    /// The default tier it names.
    pub default: Option<Tier>,
    /// The default harness it names.
    pub harness: Option<HarnessName>,
    /// What each tier is on each harness, in the order of the file.
    pub dials: Vec<DialDef>,
}

/// One rule of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleDef {
    /// Its name, unique in its file.
    pub name: RuleName,
    /// Whether it is a pin.
    pub pin: bool,
    /// When it matches.
    pub when: When,
    /// The tier it gives.
    pub tier: Tier,
    /// The harness it asks for.
    pub harness: Option<HarnessName>,
    /// The tiers of its ladder.
    pub ladder: Vec<Tier>,
}

/// What one tier is on one harness, in one file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialDef {
    /// The harness.
    pub harness: HarnessName,
    /// The tier.
    pub tier: Tier,
    /// The model.
    pub model: DialSetting,
    /// The effort, or `None` where the file sets none.
    pub effort: Option<DialSetting>,
}

/// The files that a request of a project is placed by, from the nearest.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Levels {
    /// The request's project's file first, then the file of each project above it up to the root,
    /// one level each, sealed or not. A project with no file is a level with nothing in it, and
    /// the files of several checkouts of one project are one level ([`super::files`]).
    pub projects: Vec<Level>,
    /// The installation's own file.
    pub installation: Level,
    /// The file that Hive ships.
    pub shipped: Level,
}

impl Levels {
    /// The levels of projects in reach of the request: its project and every ancestor, nearest
    /// first, since a seal stops no rule (D2 of B19).
    pub fn in_reach(&self) -> &[Level] {
        &self.projects
    }

    /// The routes in force, in the order of the module doc, each (name, project) once.
    pub fn routes(&self) -> Vec<Route> {
        let near = self.in_reach();
        let in_order = rules_of(&self.installation, true)
            .chain(near.iter().rev().flat_map(|level| rules_of(level, true)))
            .chain(near.iter().flat_map(|level| rules_of(level, false)))
            .chain(rules_of(&self.installation, false))
            .chain(
                self.shipped
                    .rules
                    .iter()
                    .map(|rule| (rule, self.shipped.project)),
            );
        let mut routes: Vec<Route> = Vec::new();
        for (rule, project) in in_order {
            let named = routes
                .iter()
                .any(|route| route.name == rule.name && route.project == project);
            if !named {
                routes.push(route_of(rule, project));
            }
        }
        routes
    }

    /// The files in the order that a default is looked for in: the nearest in reach first, then
    /// the installation's, then the shipped one.
    fn nearest_first(&self) -> impl Iterator<Item = &Level> {
        self.in_reach()
            .iter()
            .chain([&self.installation, &self.shipped])
    }

    /// The default tier: of the nearest file that names one, then the installation's, then the
    /// shipped one, and `standard` where none does.
    pub fn default_tier(&self) -> Tier {
        self.nearest_first()
            .find_map(|level| level.default)
            .unwrap_or(Tier::Standard)
    }

    /// The default harness, by the same order, or `None`.
    pub fn default_harness(&self) -> Option<HarnessName> {
        self.nearest_first().find_map(|level| level.harness.clone())
    }

    /// The policy: the routes, the defaults, and the dials of [`crate::tiers::dials`].
    pub fn policy(&self, cost: &dyn Fn(&DialSetting) -> u64) -> Policy {
        let mut policy = Policy::new(self.default_tier(), crate::tiers::dials(self, cost));
        policy.routes = self.routes();
        policy.harness = self.default_harness();
        policy
    }
}

/// The rules of a file that are pins, or that are not, in the order of the file, each with the
/// project of the file.
fn rules_of(level: &Level, pin: bool) -> impl Iterator<Item = (&RuleDef, Option<ProjectId>)> {
    level
        .rules
        .iter()
        .filter(move |rule| rule.pin == pin)
        .map(move |rule| (rule, level.project))
}

/// The route of a rule of a level. A tier that stands on the rungs of the rule before, its own
/// tier the first, is left out of the ladder of the route, so that every retry climbs and a climb
/// ends within the length of the ladder.
pub fn route_of(rule: &RuleDef, project: Option<ProjectId>) -> Route {
    let mut route = Route::new(rule.name.clone(), project, rule.tier);
    route.when = rule.when.clone();
    route.harness = rule.harness.clone();
    for tier in &rule.ladder {
        if *tier != rule.tier && !route.ladder.contains(tier) {
            route.ladder.push(*tier);
        }
    }
    route
}

#[cfg(test)]
mod tests {
    use hive_core::event::artifact::WorkspacePath;
    use hive_core::id::RANDOM_BYTES;
    use hive_core::placement::TierSource;
    use hive_core::strategy::config;
    use hive_core::time::Timestamp;
    use proptest::prelude::*;

    use super::*;
    use crate::contract::{For, NoPlacement, PathPattern, Request, Retry};
    use crate::rules::draw;
    use crate::rules::matcher::{matched, tier};

    fn project(seed: u8) -> ProjectId {
        let at = Timestamp::from_unix_millis(1_700_000_000_000)
            .unwrap_or_else(|error| panic!("a time: {error}"));
        ProjectId::new(at, [seed; RANDOM_BYTES])
    }

    fn name(text: &str) -> RuleName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a rule name: {error:?}"))
    }

    fn harness(text: &str) -> HarnessName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a harness: {error:?}"))
    }

    /// A rule that matches every request, a pin or not.
    fn rule(text: &str, pin: bool, tier: Tier) -> RuleDef {
        RuleDef {
            name: name(text),
            pin,
            when: When::default(),
            tier,
            harness: None,
            ladder: Vec::new(),
        }
    }

    /// A rule that matches a request that touches a path of media.
    fn on_media(text: &str, pin: bool, tier: Tier) -> RuleDef {
        let mut rule = rule(text, pin, tier);
        rule.when.paths = vec![PathPattern::new("crates/media/**").unwrap_or_else(|| panic!())];
        rule
    }

    fn level(project: Option<ProjectId>, rules: Vec<RuleDef>) -> Level {
        Level {
            project,
            rules,
            ..Level::default()
        }
    }

    /// The names and projects of the routes, in their order.
    fn named(levels: &Levels) -> Vec<(String, Option<ProjectId>)> {
        levels
            .routes()
            .iter()
            .map(|route| (route.name.to_string(), route.project))
            .collect()
    }

    /// A request of the project 1 that touches a path of media.
    fn touching_media() -> Request {
        let mut request = Request::new(For::Launch, project(1));
        request.paths = vec![
            WorkspacePath::try_from("crates/media/src/lib.rs".to_owned())
                .unwrap_or_else(|error| panic!("{error}")),
        ];
        request
    }

    /// The tier and its source that the policy of the levels gives a request.
    fn routed(levels: &Levels, request: &Request) -> (Tier, TierSource) {
        let policy = levels.policy(&|_| 0);
        let tiered = matched(&policy, request);
        (tiered.tier, tiered.source)
    }

    fn by_rule(text: &str, project: Option<ProjectId>) -> TierSource {
        TierSource::Rule {
            rule: name(text),
            project,
        }
    }

    #[test]
    fn the_policy_is_ordered_pins_down_then_rules_up_then_the_installations() {
        let (own, parent, root) = (Some(project(1)), Some(project(2)), Some(project(3)));
        let levels = Levels {
            projects: vec![
                level(
                    own,
                    vec![
                        rule("own-rule", false, Tier::Fast),
                        rule("own-pin", true, Tier::Max),
                    ],
                ),
                level(
                    parent,
                    vec![
                        rule("parent-pin", true, Tier::Max),
                        rule("parent-rule", false, Tier::Deep),
                    ],
                ),
                level(
                    root,
                    vec![
                        rule("root-rule", false, Tier::Bulk),
                        rule("root-pin", true, Tier::Max),
                    ],
                ),
            ],
            installation: level(
                None,
                vec![
                    rule("home-rule", false, Tier::Standard),
                    rule("home-pin", true, Tier::Max),
                ],
            ),
            shipped: level(None, vec![rule("shipped-rule", false, Tier::Standard)]),
        };
        let expected: Vec<(String, Option<ProjectId>)> = [
            ("home-pin", None),
            ("root-pin", root),
            ("parent-pin", parent),
            ("own-pin", own),
            ("own-rule", own),
            ("parent-rule", parent),
            ("root-rule", root),
            ("home-rule", None),
            ("shipped-rule", None),
        ]
        .into_iter()
        .map(|(text, project)| (text.to_owned(), project))
        .collect();
        assert_eq!(named(&levels), expected);
    }

    #[test]
    fn a_pin_above_holds_before_every_rule_below() {
        let (own, parent) = (Some(project(1)), Some(project(2)));
        let levels = Levels {
            projects: vec![
                level(
                    own,
                    vec![
                        rule("own-pin", true, Tier::Fast),
                        on_media("media", false, Tier::Bulk),
                    ],
                ),
                level(parent, vec![on_media("media-pin", true, Tier::Max)]),
            ],
            installation: level(None, vec![rule("home-rule", false, Tier::Standard)]),
            ..Levels::default()
        };
        assert_eq!(
            routed(&levels, &touching_media()),
            (Tier::Max, by_rule("media-pin", parent))
        );
        let elsewhere = Request::new(For::Launch, project(1));
        assert_eq!(
            routed(&levels, &elsewhere),
            (Tier::Fast, by_rule("own-pin", own))
        );
    }

    #[test]
    fn the_installations_pin_holds_before_every_project_and_its_plain_rule_after() {
        let own = Some(project(1));
        let levels = Levels {
            projects: vec![level(
                own,
                vec![
                    on_media("own-pin", true, Tier::Fast),
                    rule("own-rule", false, Tier::Bulk),
                ],
            )],
            installation: level(
                None,
                vec![
                    rule("home-rule", false, Tier::Standard),
                    on_media("home-pin", true, Tier::Max),
                ],
            ),
            ..Levels::default()
        };
        assert_eq!(
            routed(&levels, &touching_media()),
            (Tier::Max, by_rule("home-pin", None))
        );
        let elsewhere = Request::new(For::Launch, project(1));
        assert_eq!(
            routed(&levels, &elsewhere),
            (Tier::Bulk, by_rule("own-rule", own))
        );
    }

    #[test]
    fn a_nearer_plain_rule_wins_over_a_farther_one() {
        let (own, parent) = (Some(project(1)), Some(project(2)));
        let levels = Levels {
            projects: vec![
                level(own, vec![on_media("media", false, Tier::Fast)]),
                level(parent, vec![on_media("media", false, Tier::Deep)]),
            ],
            installation: level(None, vec![on_media("home-media", false, Tier::Bulk)]),
            ..Levels::default()
        };
        assert_eq!(
            routed(&levels, &touching_media()),
            (Tier::Fast, by_rule("media", own))
        );
    }

    /// A seal is no input of the policy: the levels hold every ancestor of the request's project,
    /// sealed or not (D2 of B19), so a pin of a project above a sealed one holds inside it, before
    /// the sealed project's own rules.
    #[test]
    fn a_pin_above_a_sealed_project_holds_inside_it() {
        let (inside, sealed, above) = (Some(project(1)), Some(project(2)), Some(project(3)));
        let levels = Levels {
            projects: vec![
                level(inside, vec![on_media("media", false, Tier::Fast)]),
                level(sealed, vec![on_media("sealed-media", true, Tier::Bulk)]),
                level(above, vec![on_media("media-pin", true, Tier::Max)]),
            ],
            ..Levels::default()
        };
        assert_eq!(levels.in_reach().len(), 3);
        assert_eq!(
            routed(&levels, &touching_media()),
            (Tier::Max, by_rule("media-pin", above))
        );
    }

    #[test]
    fn the_default_is_of_the_nearest_file() {
        let with = |default: Option<Tier>, harness_name: Option<&str>| Level {
            default,
            harness: harness_name.map(harness),
            ..Level::default()
        };
        let mut levels = Levels {
            projects: vec![
                with(None, None),
                with(Some(Tier::Fast), Some("parent")),
                with(Some(Tier::Deep), Some("root")),
            ],
            installation: with(Some(Tier::Bulk), Some("home")),
            shipped: with(Some(Tier::Max), Some("shipped")),
        };
        assert_eq!(levels.default_tier(), Tier::Fast);
        assert_eq!(levels.default_harness(), Some(harness("parent")));
        levels.projects.clear();
        assert_eq!(levels.default_tier(), Tier::Bulk);
        assert_eq!(levels.default_harness(), Some(harness("home")));
        levels.installation = with(None, None);
        assert_eq!(levels.default_tier(), Tier::Max);
        assert_eq!(levels.default_harness(), Some(harness("shipped")));
        levels.shipped = with(None, None);
        assert_eq!(levels.default_tier(), Tier::Standard);
        assert_eq!(levels.default_harness(), None);
        let policy = Levels {
            projects: vec![with(Some(Tier::Deep), Some("own"))],
            ..Levels::default()
        }
        .policy(&|_| 0);
        assert_eq!(
            (policy.default, policy.harness),
            (Tier::Deep, Some(harness("own")))
        );
    }

    #[test]
    fn a_rule_of_one_name_in_two_projects_is_two_rules() {
        let (own, parent) = (Some(project(1)), Some(project(2)));
        let levels = Levels {
            projects: vec![
                level(own, vec![rule("review", false, Tier::Deep)]),
                level(parent, vec![rule("review", false, Tier::Fast)]),
            ],
            installation: level(None, vec![rule("review", false, Tier::Bulk)]),
            ..Levels::default()
        };
        let expected: Vec<(String, Option<ProjectId>)> = vec![
            ("review".to_owned(), own),
            ("review".to_owned(), parent),
            ("review".to_owned(), None),
        ];
        assert_eq!(named(&levels), expected);
    }

    #[test]
    fn a_rule_of_one_name_and_one_project_stands_once_the_first() {
        let own = Some(project(1));
        let levels = Levels {
            projects: vec![
                level(own, vec![rule("review", true, Tier::Deep)]),
                level(
                    own,
                    vec![
                        rule("review", false, Tier::Fast),
                        rule("other", false, Tier::Fast),
                    ],
                ),
            ],
            ..Levels::default()
        };
        let routes = levels.routes();
        let got: Vec<(String, Tier)> = routes
            .iter()
            .map(|route| (route.name.to_string(), route.tier))
            .collect();
        assert_eq!(
            got,
            vec![
                ("review".to_owned(), Tier::Deep),
                ("other".to_owned(), Tier::Fast)
            ]
        );
    }

    #[test]
    fn a_route_keeps_the_when_the_harness_and_the_ladder_of_its_rule() {
        let mut def = on_media("media", false, Tier::Fast);
        def.harness = Some(harness("other-family"));
        def.ladder = vec![Tier::Standard, Tier::Deep];
        let route = route_of(&def, Some(project(2)));
        assert_eq!(route.name, name("media"));
        assert_eq!(route.project, Some(project(2)));
        assert_eq!(route.tier, Tier::Fast);
        assert_eq!(route.when, def.when);
        assert_eq!(route.harness, Some(harness("other-family")));
        assert_eq!(route.ladder, vec![Tier::Standard, Tier::Deep]);
    }

    /// A rule whose ladder names a tier twice, its own tier among them, failed at each rung in
    /// turn, climbs each tier of its ladder once, to the last, and is done there, within the
    /// length of the ladder (`docs/concepts/router.md`: a ladder ends at its last rung). The
    /// contract climbs from the first place of the tier that failed, so the route holds each tier
    /// of the ladder once.
    #[test]
    fn successive_failures_climb_a_ladder_to_its_end() {
        for (ladder, climb) in [
            (
                vec![Tier::Standard, Tier::Fast, Tier::Deep],
                vec![Tier::Fast, Tier::Standard, Tier::Deep],
            ),
            (vec![Tier::Fast, Tier::Deep], vec![Tier::Fast, Tier::Deep]),
            (
                vec![Tier::Deep, Tier::Fast, Tier::Deep, Tier::Max],
                vec![Tier::Fast, Tier::Deep, Tier::Max],
            ),
        ] {
            let mut tests = rule("tests", false, Tier::Fast);
            tests.ladder = ladder.clone();
            let levels = Levels {
                projects: vec![level(Some(project(1)), vec![tests])],
                ..Levels::default()
            };
            let policy = levels.policy(&|_| 0);
            let mut failed = Tier::Fast;
            let mut climbed = vec![failed];
            let mut done = false;
            for _ in 0..=ladder.len() {
                let mut request = Request::new(For::Launch, project(1));
                request.retry = Some(Retry {
                    failed,
                    rule: name("tests"),
                    project: Some(project(1)),
                });
                match tier(&policy, &request) {
                    Ok(next) => {
                        failed = next.tier;
                        climbed.push(failed);
                    }
                    Err(NoPlacement::LadderDone { .. }) => {
                        done = true;
                        break;
                    }
                    Err(other) => panic!("{other}"),
                }
            }
            assert!(
                done,
                "the ladder {ladder:?} climbed {climbed:?} and was never done"
            );
            assert_eq!(climbed, climb, "the ladder {ladder:?}");
        }
    }

    /// Any levels over the pools: the request's project and its ancestors, each with a file of
    /// drawn rules, pins among them, and the installation's and the shipped files.
    fn levels() -> impl Strategy<Value = Levels> {
        draw::pools().prop_flat_map(|pools| {
            let rules = |pools: &draw::Pools| {
                proptest::collection::vec((draw::route(pools), any::<bool>()), 0..4).prop_map(
                    |drawn| {
                        drawn
                            .into_iter()
                            .map(|(route, pin)| RuleDef {
                                name: route.name,
                                pin,
                                when: route.when,
                                tier: route.tier,
                                harness: route.harness,
                                ladder: route.ladder,
                            })
                            .collect::<Vec<_>>()
                    },
                )
            };
            let projects: Vec<ProjectId> = core::iter::once(pools.project)
                .chain(pools.ancestors.iter().copied())
                .collect();
            let files = proptest::collection::vec(rules(&pools), projects.len());
            (Just(projects), files, rules(&pools), rules(&pools)).prop_map(
                |(projects, files, home, shipped)| Levels {
                    projects: projects
                        .into_iter()
                        .zip(files)
                        .map(|(project, rules)| level(Some(project), rules))
                        .collect(),
                    installation: level(None, home),
                    shipped: level(None, shipped),
                },
            )
        })
    }

    proptest! {
        #![proptest_config(config())]

        /// The routes of the same files are the same twice, each (name, project) once, every pin
        /// before every rule that is not one but the shipped file's, and the policy the same twice.
        #[test]
        fn the_routes_are_the_same_twice_and_each_rule_once(levels in levels()) {
            let once = levels.routes();
            let twice = levels.routes();
            prop_assert_eq!(&once, &twice);
            for (at, route) in once.iter().enumerate() {
                let again = once[..at].iter().any(|before| before.name == route.name && before.project == route.project);
                prop_assert!(!again, "{:?} stands twice", route.name);
            }
            let pinned = |route: &Route| {
                levels.in_reach().iter().chain([&levels.installation]).any(|level| {
                    level.project == route.project
                        && level.rules.iter().any(|rule| rule.name == route.name && rule.pin)
                })
            };
            let last_pin = once.iter().rposition(pinned);
            let first_plain = once.iter().position(|route| !pinned(route));
            if let (Some(pin), Some(plain)) = (last_pin, first_plain) {
                prop_assert!(pin < plain, "a pin at {} after a rule at {}", pin, plain);
            }
            let cost = |model: &DialSetting| u64::try_from(model.as_str().len()).unwrap_or(0);
            prop_assert_eq!(levels.policy(&cost), levels.policy(&cost));
        }
    }
}
