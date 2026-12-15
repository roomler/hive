//! What the tests of the rules draw: policies and requests over a few names, so that routes match,
//! namesakes of two projects meet, and a retry names a route of the policy most of the time.
//!
//! Every runner that draws from here is made from `hive_core::strategy::config()`, and the names,
//! ids and models come from the generators of `hive-core`.

use std::collections::BTreeSet;

use hive_adapter::{AdapterLevel as Reach, Capability, Declaration, IdScope};
use hive_core::event::artifact::WorkspacePath;
use hive_core::id::{AccountId, AgentId, NodeId, ProjectId, RANDOM_BYTES, SessionId, WorkspaceId};
use hive_core::name::{HarnessName, RoleName, RuleName};
use hive_core::placement::{
    AccountRef, AccountSource, DialSetting, Placement, PlacementFields, Reason, Tier, TierSource,
};
use hive_core::strategy as generate;
use hive_core::time::Timestamp;
use proptest::prelude::*;
use proptest::sample::select;

use crate::contract::{
    AccountState, Dial, For, Headroom, NodeState, PathPattern, Policy, Request, Retry, Route,
    Share, State, TaskKind, Warm, When,
};

/// Every tier.
pub(crate) const TIERS: [Tier; 5] = [
    Tier::Deep,
    Tier::Standard,
    Tier::Fast,
    Tier::Bulk,
    Tier::Max,
];

/// The roles a request and a route may name.
const ROLES: [&str; 3] = ["coordinator", "reviewer", "researcher"];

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

/// The names that a world is drawn over: its harnesses, the names of its routes, and the request's
/// project with its ancestors, nearest first.
#[derive(Clone, Debug)]
pub(crate) struct Pools {
    /// The harnesses, each once.
    pub(crate) harnesses: Vec<HarnessName>,
    /// The names of routes, each once.
    pub(crate) rules: Vec<RuleName>,
    /// The request's project.
    pub(crate) project: ProjectId,
    /// Its ancestors, nearest first.
    pub(crate) ancestors: Vec<ProjectId>,
}

impl Pools {
    /// The owners a route may have: the installation's own, the request's project, then its
    /// ancestors.
    pub(crate) fn owners(&self) -> Vec<Option<ProjectId>> {
        core::iter::once(None)
            .chain(core::iter::once(Some(self.project)))
            .chain(self.ancestors.iter().copied().map(Some))
            .collect()
    }
}

/// Any pools: one to three harnesses and names of routes, and one or two ancestors.
pub(crate) fn pools() -> impl Strategy<Value = Pools> {
    (
        proptest::collection::btree_set(generate::name::<HarnessName>(), 1..=3),
        proptest::collection::btree_set(generate::name::<RuleName>(), 1..=3),
        generate::id(ProjectId::new),
        proptest::collection::vec(generate::id(ProjectId::new), 1..=2),
    )
        .prop_map(|(harnesses, rules, project, ancestors)| Pools {
            harnesses: harnesses.into_iter().collect(),
            rules: rules.into_iter().collect(),
            project,
            ancestors,
        })
}

/// Any tier.
pub(crate) fn tier() -> impl Strategy<Value = Tier> {
    select(TIERS.to_vec())
}

/// The items of a list whose flags are set.
pub(crate) fn picked<T: Clone>(items: &[T], flags: &[bool]) -> Vec<T> {
    items
        .iter()
        .zip(flags)
        .filter(|(_, flag)| **flag)
        .map(|(item, _)| item.clone())
        .collect()
}

/// A role of the few that the worlds name.
pub(crate) fn role() -> impl Strategy<Value = RoleName> {
    select(ROLES.to_vec()).prop_map(|text| {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a role: {error:?}"))
    })
}

/// A kind of a task of the few that the worlds name.
pub(crate) fn kind() -> impl Strategy<Value = TaskKind> {
    select(KINDS.to_vec())
        .prop_map(|text| TaskKind::new(text).unwrap_or_else(|| panic!("{text} is a kind")))
}

/// Some patterns of the few that the worlds name, each drawn one time in five.
fn patterns() -> impl Strategy<Value = Vec<PathPattern>> {
    proptest::collection::vec(proptest::bool::weighted(0.2), PATTERNS.len()).prop_map(|flags| {
        picked(&PATTERNS, &flags)
            .into_iter()
            .map(|text| PathPattern::new(text).unwrap_or_else(|| panic!("{text} is a pattern")))
            .collect()
    })
}

/// Some paths of the few that the worlds name, each drawn one time in two.
fn paths() -> impl Strategy<Value = Vec<WorkspacePath>> {
    proptest::collection::vec(any::<bool>(), PATHS.len()).prop_map(|flags| {
        picked(&PATHS, &flags)
            .into_iter()
            .map(|text| {
                WorkspacePath::try_from(text.to_owned())
                    .unwrap_or_else(|error| panic!("{text}: {error}"))
            })
            .collect()
    })
}

/// Any route over the pools: a name and an owner of theirs, a `When` over the few roles, kinds and
/// patterns, a tier, a harness of theirs or one that no world declares, and a ladder.
pub(crate) fn route(pools: &Pools) -> impl Strategy<Value = Route> + use<> {
    let (rules, owners) = (pools.rules.clone(), pools.owners());
    let stranger: HarnessName = "no-such-harness"
        .parse()
        .unwrap_or_else(|error| panic!("a harness name: {error:?}"));
    let harnesses: Vec<HarnessName> = pools
        .harnesses
        .iter()
        .cloned()
        .chain(core::iter::once(stranger))
        .collect();
    (
        select(rules),
        select(owners),
        proptest::option::weighted(0.5, role()),
        proptest::option::weighted(0.4, kind()),
        patterns(),
        tier(),
        proptest::option::weighted(0.4, select(harnesses)),
        proptest::collection::vec(tier(), 0..4),
    )
        .prop_map(
            |(name, project, role, kind, paths, tier, harness, ladder)| {
                let mut route = Route::new(name, project, tier);
                route.when = When::default();
                route.when.role = role;
                route.when.kind = kind;
                route.when.paths = paths;
                route.harness = harness;
                route.ladder = ladder;
                route
            },
        )
}

/// Any dials over the harnesses of the pools: each tier of each harness nine times in ten, at a
/// cost of up to 100, in the order of the harnesses and the tiers.
pub(crate) fn dials(pools: &Pools) -> impl Strategy<Value = Vec<Dial>> + use<> {
    let harnesses = pools.harnesses.clone();
    proptest::collection::vec(
        (
            proptest::bool::weighted(0.9),
            0_u64..=100,
            generate::dial(),
            proptest::option::of(generate::dial()),
        ),
        harnesses.len() * TIERS.len(),
    )
    .prop_map(move |drawn| {
        drawn
            .into_iter()
            .enumerate()
            .filter(|(_, (present, ..))| *present)
            .map(|(at, (_, cost, model, effort))| {
                let harness = harnesses[at / TIERS.len()].clone();
                Dial::new(harness, TIERS[at % TIERS.len()], model, effort, cost)
            })
            .collect()
    })
}

/// Any policy over the pools: up to six routes, a default tier, a default harness half the time,
/// and dials.
pub(crate) fn policy(pools: &Pools) -> impl Strategy<Value = Policy> + use<> {
    let harnesses = pools.harnesses.clone();
    (
        proptest::collection::vec(route(pools), 0..=6),
        tier(),
        proptest::option::weighted(0.5, select(harnesses)),
        dials(pools),
    )
        .prop_map(|(routes, default, harness, dials)| {
            let mut policy = Policy::new(default, dials);
            policy.routes = routes;
            policy.harness = harness;
            policy
        })
}

/// Any retry against a policy: most often of a route of the policy, at a tier of its ladder, and
/// else of a name the policy does not have, of a namesake's project, or at a tier off the ladder.
fn retry(pools: &Pools, policy: &Policy) -> impl Strategy<Value = Retry> + use<> {
    let (routes, owners) = (policy.routes.clone(), pools.owners());
    (
        tier(),
        proptest::option::weighted(0.85, (any::<usize>(), 0_u8..5)),
        proptest::option::weighted(0.7, any::<usize>()),
    )
        .prop_map(move |(failed, named, step)| {
            let named = named.and_then(|(at, how)| {
                let route = routes.get(at % routes.len().max(1))?;
                let project = if how == 4 {
                    let at = owners.iter().position(|owner| *owner == route.project);
                    owners[at.map_or(0, |at| (at + 1) % owners.len())]
                } else {
                    route.project
                };
                Some((route, project))
            });
            match named {
                Some((route, project)) => {
                    let rungs: Vec<Tier> = core::iter::once(route.tier)
                        .chain(route.ladder.iter().copied())
                        .collect();
                    Retry {
                        failed: step.map_or(failed, |step| rungs[step % rungs.len()]),
                        rule: route.name.clone(),
                        project,
                    }
                }
                None => Retry {
                    failed,
                    rule: "no-such-route"
                        .parse()
                        .unwrap_or_else(|error| panic!("a rule name: {error:?}")),
                    project: None,
                },
            }
        })
}

/// Any request of a launch in the pools' project against a policy: a role, a kind and paths of the
/// few, and a retry one time in four.
pub(crate) fn request(pools: &Pools, policy: &Policy) -> impl Strategy<Value = Request> + use<> {
    let project = pools.project;
    (
        proptest::option::weighted(0.6, role()),
        proptest::option::weighted(0.5, kind()),
        paths(),
        proptest::option::weighted(0.25, retry(pools, policy)),
    )
        .prop_map(move |(role, kind, paths, retry)| {
            let mut request = Request::new(For::Launch, project);
            request.role = role;
            request.kind = kind;
            request.paths = paths;
            request.retry = retry;
            request
        })
}

/// Any policy with a request against it.
pub(crate) fn asked() -> BoxedStrategy<(Pools, Policy, Request)> {
    pools()
        .prop_flat_map(|pools| (Just(pools.clone()), policy(&pools)))
        .prop_flat_map(|(pools, policy)| {
            let request = request(&pools, &policy);
            (Just(pools), Just(policy), request)
        })
        .boxed()
}

/// A world: a policy, a request, and the state that the router is handed.
#[derive(Clone, Debug)]
pub(crate) struct World {
    /// The policy.
    pub(crate) policy: Policy,
    /// The request.
    pub(crate) request: Request,
    /// What each harness declares.
    pub(crate) harnesses: Vec<Declaration>,
    /// The person's accounts, in the person's order.
    pub(crate) accounts: Vec<AccountState>,
    /// The nodes, an id at times twice.
    pub(crate) nodes: Vec<NodeState>,
    /// The cache of a session.
    pub(crate) warm: Option<Warm>,
    /// The time of the decision.
    pub(crate) now: Timestamp,
    /// What is left of the budget.
    pub(crate) budget: Option<u64>,
}

impl World {
    /// The state of the world.
    pub(crate) fn state(&self) -> State<'_> {
        let mut state = State::new(self.now, &self.harnesses, &self.accounts, &self.nodes);
        state.warm = self.warm.as_ref();
        state.budget = self.budget;
        state
    }
}

/// The capabilities that a request may need and a harness may declare.
const CAPABILITIES: [Capability; 4] = [
    Capability::BlockingHooks,
    Capability::AnswerPermission,
    Capability::RewriteOwnToolResult,
    Capability::SubAgentModel,
];

/// The ids of a world's nodes, workspaces and accounts, and its time.
#[derive(Clone, Debug)]
struct Places {
    nodes: Vec<NodeId>,
    workspaces: Vec<WorkspaceId>,
    accounts: Vec<AccountId>,
    now: Timestamp,
}

/// Any places: one to three nodes and workspaces, up to three accounts, and any time.
fn places() -> impl Strategy<Value = Places> {
    (
        proptest::collection::btree_set(generate::id(NodeId::new), 1..=3),
        proptest::collection::btree_set(generate::id(WorkspaceId::new), 1..=3),
        proptest::collection::btree_set(generate::id(AccountId::new), 0..=3),
        generate::timestamp(),
    )
        .prop_map(|(nodes, workspaces, accounts, now)| Places {
            nodes: nodes.into_iter().collect(),
            workspaces: workspaces.into_iter().collect(),
            accounts: accounts.into_iter().collect(),
            now,
        })
}

/// A time moved by some milliseconds, kept within the range of times.
fn moved(at: Timestamp, by: i64) -> Timestamp {
    let millis = at
        .unix_millis()
        .saturating_add(by)
        .clamp(Timestamp::MIN.unix_millis(), Timestamp::MAX.unix_millis());
    Timestamp::from_unix_millis(millis).unwrap_or(at)
}

/// The declarations of the pools' harnesses: each nineteen times in twenty, with each capability
/// three times in four.
fn declarations(pools: &Pools) -> impl Strategy<Value = Vec<Declaration>> + use<> {
    let harnesses = pools.harnesses.clone();
    proptest::collection::vec(
        (
            proptest::bool::weighted(0.95),
            proptest::collection::vec(proptest::bool::weighted(0.75), CAPABILITIES.len()),
        ),
        harnesses.len(),
    )
    .prop_map(move |drawn| {
        harnesses
            .iter()
            .zip(drawn)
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
            .collect()
    })
}

/// One to four nodes over the places' ids, so that an id stands twice at times, each with some of
/// the harnesses and workspaces, a load, and up nearly always.
fn nodes(pools: &Pools, places: &Places) -> impl Strategy<Value = Vec<NodeState>> + use<> {
    let (harnesses, ids, workspaces) = (
        pools.harnesses.clone(),
        places.nodes.clone(),
        places.workspaces.clone(),
    );
    proptest::collection::vec(
        (
            select(ids),
            proptest::collection::vec(proptest::bool::weighted(0.8), harnesses.len()),
            proptest::collection::vec(proptest::bool::weighted(0.75), workspaces.len()),
            0_u32..4,
            proptest::bool::weighted(0.85),
        ),
        1..=4,
    )
    .prop_map(move |drawn| {
        drawn
            .into_iter()
            .map(|(node, installed, has, load, up)| {
                let mut state = NodeState::new(node);
                state.harnesses = picked(&harnesses, &installed);
                state.workspaces = picked(&workspaces, &has);
                state.load = load;
                state.up = up;
                state
            })
            .collect()
    })
}

/// The places' accounts in their order, each with some headroom or used up until about now, and
/// profiles for some of the harnesses on some of the nodes.
fn accounts(pools: &Pools, places: &Places) -> impl Strategy<Value = Vec<AccountState>> + use<> {
    let pairs: Vec<(NodeId, HarnessName)> = places
        .nodes
        .iter()
        .flat_map(|node| {
            pools
                .harnesses
                .iter()
                .map(|harness| (*node, harness.clone()))
        })
        .collect();
    let (accounts, now) = (places.accounts.clone(), places.now);
    proptest::collection::vec(
        (
            prop_oneof![
                2 => (1_u8..=100).prop_map(Some),
                1 => Just(Some(0)),
                3 => Just(None),
            ],
            -7_200_000_i64..21_600_000,
            proptest::collection::vec(proptest::bool::weighted(0.7), pairs.len()),
        ),
        accounts.len(),
    )
    .prop_map(move |drawn| {
        accounts
            .iter()
            .zip(drawn)
            .map(|(account, (left, offset, profiles))| {
                let headroom = match left {
                    Some(percent) => Headroom::Left(
                        Share::new(percent).unwrap_or_else(|| panic!("{percent} is a share")),
                    ),
                    None => Headroom::UsedUp {
                        until: moved(now, offset),
                    },
                };
                let mut state = AccountState::new(*account, headroom);
                state.profiles = picked(&pairs, &profiles);
                state
            })
            .collect()
    })
}

/// What a request is for, and the placement it carries: a launch, a worker, a rotation or an
/// observed session, a harness, a node and a workspace of the world by index, the tier it ran at or
/// the tier the policy routes to, its dials, and its account: one of the world's with the source
/// `Priority` (0) or `Kept` (1 and 2), or one outside the order (3) with `Kept`.
#[derive(Clone, Debug)]
struct Recipe {
    for_: u8,
    at: (usize, usize, usize),
    tier: Option<Tier>,
    model: DialSetting,
    effort: Option<DialSetting>,
    account: Option<(usize, u8)>,
    outside: AccountRef,
    parent: AgentId,
    of: SessionId,
}

/// Any recipe.
fn recipe() -> impl Strategy<Value = Recipe> {
    (
        prop_oneof![4 => Just(0_u8), 1 => Just(1), 3 => Just(2), 2 => Just(3)],
        (any::<usize>(), any::<usize>(), any::<usize>()),
        proptest::option::weighted(0.3, tier()),
        generate::dial(),
        proptest::option::of(generate::dial()),
        proptest::option::weighted(0.7, (any::<usize>(), 0_u8..4)),
        generate::account_ref(),
        (generate::id(AgentId::new), generate::id(SessionId::new)),
    )
        .prop_map(
            |(for_, at, tier, model, effort, account, outside, (parent, of))| Recipe {
                for_,
                at,
                tier,
                model,
                effort,
                account,
                outside,
                parent,
                of,
            },
        )
}

/// What a recipe is for, in a world of these pools and places, where the policy routes to a tier.
fn made(recipe: &Recipe, pools: &Pools, places: &Places, routed: Tier) -> For {
    let harness = pools.harnesses[recipe.at.0 % pools.harnesses.len()].clone();
    let node = places.nodes[recipe.at.1 % places.nodes.len()];
    let workspace = places.workspaces[recipe.at.2 % places.workspaces.len()];
    let listed = |at: usize| {
        places
            .accounts
            .get(at % places.accounts.len().max(1))
            .map(|account| AccountRef::Listed { account: *account })
    };
    let fields = if recipe.for_ == 3 {
        PlacementFields::Observed {
            harness,
            node,
            workspace,
            model: Some(recipe.model.clone()),
            effort: recipe.effort.clone(),
            account: recipe.account.and_then(|(at, how)| match how {
                3 => Some(recipe.outside.clone()),
                _ => listed(at),
            }),
        }
    } else {
        let (account, source) = match recipe.account {
            Some((at, 0)) if listed(at).is_some() => (listed(at), Some(AccountSource::Priority {})),
            Some((_, 3)) => (Some(recipe.outside.clone()), Some(AccountSource::Kept {})),
            Some((at, _)) => (listed(at), Some(AccountSource::Kept {})),
            None => (None, None),
        };
        PlacementFields::Chosen {
            harness,
            node,
            workspace,
            tier: recipe.tier.unwrap_or(routed),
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
    };
    let placement =
        Placement::new(fields).unwrap_or_else(|error| panic!("a placement of a recipe: {error}"));
    match recipe.for_ {
        0 => For::Launch,
        1 => For::Worker {
            parent: recipe.parent,
            placement,
        },
        2 => For::Rotation {
            of: recipe.of,
            placement,
        },
        _ => For::Observed { placement },
    }
}

/// Any world: a policy and a request over the pools, and a state over the places, with the needs
/// and the workspaces of the request, what it is for, a cache and a budget.
pub(crate) fn world() -> BoxedStrategy<World> {
    (pools(), places())
        .prop_flat_map(|(pools, places)| {
            let policy = policy(&pools);
            (Just(pools), Just(places), policy)
        })
        .prop_flat_map(|(pools, places, policy)| {
            let state = (
                declarations(&pools),
                accounts(&pools, &places),
                nodes(&pools, &places),
                proptest::option::weighted(
                    0.8,
                    (proptest::bool::weighted(0.9), -7_200_000_i64..36_000_000),
                ),
                proptest::option::weighted(0.7, 0_u64..=120),
            );
            let asked = (
                request(&pools, &policy),
                proptest::collection::vec(proptest::bool::weighted(0.1), CAPABILITIES.len()),
                proptest::sample::subsequence(
                    places.workspaces.clone(),
                    1..=places.workspaces.len(),
                )
                .prop_shuffle(),
                recipe(),
            );
            (Just(pools), Just(places), Just(policy), state, asked)
        })
        .prop_map(|(pools, places, policy, state, asked)| {
            let (harnesses, accounts, nodes, warm, budget) = state;
            let (mut request, needs, workspaces, recipe) = asked;
            request.needs = picked(&CAPABILITIES, &needs).into_iter().collect();
            request.workspaces = workspaces;
            let routed = policy
                .first_match(&request)
                .map_or(policy.default, |route| route.tier);
            request.for_ = made(&recipe, &pools, &places, routed);
            let warm = warm.map(|(same, offset)| {
                let session = if same {
                    recipe.of
                } else {
                    SessionId::new(places.now, [9; RANDOM_BYTES])
                };
                Warm::new(session, moved(places.now, offset))
            });
            World {
                policy,
                request,
                harnesses,
                accounts,
                nodes,
                warm,
                now: places.now,
                budget,
            }
        })
        .boxed()
}
