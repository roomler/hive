//! The constraints that no rule overrides, as far as phase 1 knows them: what the harness can do
//! and whether the policy has a dial of the tier there, the budget, and the account, the node and
//! the workspace of each kind of request, as the doc of `Router` states them.
//!
//! Where the doc of `Router` says the first thing that stands in the way decides the
//! [`NoPlacement`], the order of the calls in the `route` of [`super::Rules`] is that order: the
//! tier, the harness, the budget, the place.
//!
//! Where the contract says that an order plays no part, none can: a declaration of a harness is
//! looked for by `any`, a node is chosen by the least of one key that holds all of the node, and an
//! account that is used up is found by `any` and its reset by the least. The person's order of
//! accounts and the order of the declarations where the router chooses a harness that fits are
//! the two orders that the contract gives a part.

use std::collections::BTreeSet;

use hive_core::id::{NodeId, SessionId, WorkspaceId};
use hive_core::name::HarnessName;
use hive_core::placement::{
    AccountRef, AccountSource, DialSetting, HarnessSource, NodeSource, Placement, PlacementFields,
    Tier, WorkspaceSource,
};

use super::matcher::Tiered;
use crate::contract::{
    AccountState, For, Headroom, NoPlacement, NodeState, Policy, Request, Route, State,
};

/// The harness of a request and what chose it, `None` where the router took it as it found the
/// session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Harness {
    /// The harness.
    pub name: HarnessName,
    /// What chose it.
    pub source: Option<HarnessSource>,
}

/// The tier within the budget, and the tier it was lowered from where the budget lowered it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budgeted {
    /// The tier the placement runs at.
    pub tier: Tier,
    /// The tier that the budget lowered, where it lowered one.
    pub downgraded_from: Option<Tier>,
}

/// Where a placement runs, on which account, and what chose each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    /// The node.
    pub node: NodeId,
    /// The workspace.
    pub workspace: WorkspaceId,
    /// The account, as it is known, or `None`.
    pub account: Option<AccountRef>,
    /// What chose the account.
    pub account_source: Option<AccountSource>,
    /// What chose the node.
    pub node_source: Option<NodeSource>,
    /// What chose the workspace.
    pub workspace_source: Option<WorkspaceSource>,
    /// The model and the effort that a rotation keeps where the cache of the session before is
    /// warm (cache affinity), and `None` where the dial of the tier gives them.
    pub kept: Option<(DialSetting, Option<DialSetting>)>,
}

/// Whether a harness can take a request at a tier: the state holds a declaration of it that
/// declares every need of the request, and the policy has a dial of the tier on it.
pub fn fits(
    policy: &Policy,
    state: &State<'_>,
    request: &Request,
    harness: &HarnessName,
    tier: Tier,
) -> bool {
    policy.dial(harness, tier).is_some()
        && state.harnesses.iter().any(|declaration| {
            &declaration.harness == harness
                && request.needs.iter().all(|need| declaration.can(*need))
        })
}

/// The harness of a request at its tier: for a launch the route's harness, else the policy's
/// default, else the first declaration that fits, each passed over where it does not fit; a
/// worker's parent's, a rotation's kept one, and an observed session's own, which needs only the
/// dial. [`NoPlacement::NoHarness`] where none fits.
pub fn harness(
    policy: &Policy,
    request: &Request,
    state: &State<'_>,
    tiered: &Tiered<'_>,
) -> Result<Harness, NoPlacement> {
    let tier = tiered.tier;
    let fit = |name: &HarnessName| fits(policy, state, request, name, tier);
    let kept = |placement: &Placement, source: HarnessSource| {
        fit(placement.harness()).then(|| Harness {
            name: placement.harness().clone(),
            source: Some(source),
        })
    };
    let found = match &request.for_ {
        For::Launch => launched(policy, state, tiered.route, &fit),
        For::Worker { placement, .. } => kept(placement, HarnessSource::Parent {}),
        For::Rotation { placement, .. } => kept(placement, HarnessSource::Kept {}),
        For::Observed { placement } => policy.dial(placement.harness(), tier).map(|_| Harness {
            name: placement.harness().clone(),
            source: None,
        }),
    };
    found.ok_or_else(|| NoPlacement::NoHarness {
        needs: request.needs.iter().copied().collect(),
        tier,
    })
}

/// The harness of a launch: the one that the route of the tier names, with the source `Rule` and
/// the route's name and project, else the policy's default (`Default`), else the first declaration
/// of the state that fits (`Fit`), each passed over where it does not fit.
fn launched(
    policy: &Policy,
    state: &State<'_>,
    route: Option<&Route>,
    fit: &dyn Fn(&HarnessName) -> bool,
) -> Option<Harness> {
    let named = route.and_then(|route| {
        let name = route.harness.as_ref().filter(|name| fit(name))?;
        let source = HarnessSource::Rule {
            rule: route.name.clone(),
            project: route.project,
        };
        Some((name, source))
    });
    let default = || {
        let name = policy.harness.as_ref().filter(|name| fit(name))?;
        Some((name, HarnessSource::Default {}))
    };
    let first = || {
        let declaration = state.harnesses.iter().find(|d| fit(&d.harness))?;
        Some((&declaration.harness, HarnessSource::Fit {}))
    };
    let (name, source) = named.or_else(default).or_else(first)?;
    Some(Harness {
        name: name.clone(),
        source: Some(source),
    })
}

/// The tier within the budget: the tier itself where no budget is known, the tier has no dial on
/// the harness, or its dial costs no more than the budget; else the tier that
/// [`crate::tiers::downgrade`] gives, named with the tier it came from;
/// [`NoPlacement::OverBudget`] where none fits or the request is a retry.
pub fn budget(
    policy: &Policy,
    state: &State<'_>,
    harness: &HarnessName,
    tiered: &Tiered<'_>,
) -> Result<Budgeted, NoPlacement> {
    let routed = Budgeted {
        tier: tiered.tier,
        downgraded_from: None,
    };
    let (Some(budget), Some(dial)) = (state.budget, policy.dial(harness, tiered.tier)) else {
        return Ok(routed);
    };
    if dial.cost <= budget {
        return Ok(routed);
    }
    if tiered.retry {
        return Err(NoPlacement::OverBudget);
    }
    crate::tiers::downgrade(policy, harness, tiered.tier, budget)
        .map(|tier| Budgeted {
            tier,
            downgraded_from: Some(tiered.tier),
        })
        .ok_or(NoPlacement::OverBudget)
}

/// The place of a request: [`launch`], [`worker`], [`rotation`] or [`observed`], by what the
/// placement is for, at the tier within the budget.
pub fn place(
    request: &Request,
    state: &State<'_>,
    harness: &HarnessName,
    tier: Tier,
) -> Result<Place, NoPlacement> {
    match &request.for_ {
        For::Launch => launch(request, state, harness),
        For::Worker { placement, .. } => Ok(worker(placement)),
        For::Rotation { of, placement } => rotation(*of, placement, state, harness, tier),
        For::Observed { placement } => Ok(observed(placement)),
    }
}

/// The place of a launch: of the nodes that are up and have the harness and a workspace of the
/// request, where accounts are listed, the first account with headroom and a profile on one of them
/// ([`first_account`]) and the nodes where it has the profile; of the nodes left the least loaded
/// ([`least_loaded`]), in its first workspace of the request.
pub fn launch(
    request: &Request,
    state: &State<'_>,
    harness: &HarnessName,
) -> Result<Place, NoPlacement> {
    let fitting: Vec<(&NodeState, WorkspaceId)> = state
        .nodes
        .iter()
        .filter(|node| node.up && node.harnesses.contains(harness))
        .filter_map(|node| {
            let workspace = request
                .workspaces
                .iter()
                .find(|workspace| node.workspaces.contains(workspace))?;
            Some((node, *workspace))
        })
        .collect();
    let account = match state.accounts {
        [] => None,
        _ => {
            let nodes: Vec<NodeId> = fitting.iter().map(|(node, _)| node.node).collect();
            Some(first_account(state, harness, &nodes)?)
        }
    };
    let profiled = fitting
        .into_iter()
        .filter(|(node, _)| account.is_none_or(|account| profile(account, node.node, harness)));
    let (node, workspace) = least_loaded(profiled).ok_or(NoPlacement::NoNode)?;
    Ok(Place {
        node: node.node,
        workspace,
        account: account.map(|account| AccountRef::Listed {
            account: account.account,
        }),
        account_source: account.map(|_| AccountSource::Priority {}),
        node_source: Some(NodeSource::Fit {}),
        workspace_source: Some(WorkspaceSource::Project {}),
        kept: None,
    })
}

/// The place of a worker: its parent's node, workspace and account as the parent's session knows
/// them, each with the source `Parent`.
pub fn worker(parent: &Placement) -> Place {
    Place {
        node: parent.node(),
        workspace: parent.workspace(),
        account: account_of(parent),
        account_source: Some(AccountSource::Parent {}),
        node_source: Some(NodeSource::Parent {}),
        workspace_source: Some(WorkspaceSource::Parent {}),
        kept: None,
    }
}

/// The place of a rotation of a session: the node and the workspace kept, which must be up and
/// hold the harness and the workspace; the model, the effort and the account kept where the cache
/// of the session before is warm, it ran at the tier now decided and its account is not used up;
/// else the account chosen as for a launch on the kept node.
pub fn rotation(
    of: SessionId,
    before: &Placement,
    state: &State<'_>,
    harness: &HarnessName,
    tier: Tier,
) -> Result<Place, NoPlacement> {
    let (node, workspace) = (before.node(), before.workspace());
    let up = state.nodes.iter().any(|kept| {
        kept.node == node
            && kept.up
            && kept.harnesses.contains(harness)
            && kept.workspaces.contains(&workspace)
    });
    if !up {
        return Err(NoPlacement::NoNode);
    }
    let warm = state.warm.is_some_and(|warm| warm.of_at(of, state.now));
    let cached = match &**before {
        PlacementFields::Chosen {
            tier: ran,
            model,
            effort,
            account,
            ..
        } if warm && *ran == tier && !used_up(state, account.as_ref()) => {
            Some(((model.clone(), effort.clone()), account.clone()))
        }
        _ => None,
    };
    let (account, account_source, kept) = match (cached, state.accounts) {
        (Some((dial, account)), _) => (account, Some(AccountSource::Kept {}), Some(dial)),
        (None, []) => (None, None, None),
        (None, _) => {
            let chosen = first_account(state, harness, &[node])?;
            let account = AccountRef::Listed {
                account: chosen.account,
            };
            (Some(account), Some(AccountSource::Priority {}), None)
        }
    };
    Ok(Place {
        node,
        workspace,
        account,
        account_source,
        node_source: Some(NodeSource::Kept {}),
        workspace_source: Some(WorkspaceSource::Kept {}),
        kept,
    })
}

/// The place of an observed session: its node, its workspace, and no account, each with no
/// source, since the router took them as it found the session.
pub fn observed(found: &Placement) -> Place {
    Place {
        node: found.node(),
        workspace: found.workspace(),
        account: None,
        account_source: None,
        node_source: None,
        workspace_source: None,
        kept: None,
    }
}

/// The first account of the person's order that has headroom at `State::now` and a profile for
/// the harness on one of the nodes; [`NoPlacement::NoNode`] where no listed account has such a
/// profile, and [`NoPlacement::UsedUp`] with the first known reset where every one is used up.
pub fn first_account<'a>(
    state: &State<'a>,
    harness: &HarnessName,
    nodes: &[NodeId],
) -> Result<&'a AccountState, NoPlacement> {
    let candidates: Vec<&'a AccountState> = state
        .accounts
        .iter()
        .filter(|account| nodes.iter().any(|node| profile(account, *node, harness)))
        .collect();
    if let Some(account) = candidates
        .iter()
        .find(|account| account.headroom.left_at(state.now))
    {
        return Ok(account);
    }
    if candidates.is_empty() {
        return Err(NoPlacement::NoNode);
    }
    let until = candidates
        .iter()
        .filter_map(|account| match account.headroom {
            Headroom::UsedUp { until } => Some(until),
            Headroom::Left(_) => None,
        })
        .min();
    Err(NoPlacement::UsedUp { until })
}

/// Of some nodes, each with a value that the node decides, the one that runs the fewest sessions,
/// and of two with the same load the one whose id comes first. Of two entries of one id and one
/// load, the sets of their workspaces and harnesses decide, so that no order decides anything,
/// neither of the list nor of the lists of a node: two entries that tie on the whole key are the
/// same node to the router, and give the same value.
pub fn least_loaded<'a, T>(
    nodes: impl IntoIterator<Item = (&'a NodeState, T)>,
) -> Option<(&'a NodeState, T)> {
    nodes.into_iter().min_by_key(|(node, _)| {
        let node: &'a NodeState = node;
        let workspaces: BTreeSet<&'a WorkspaceId> = node.workspaces.iter().collect();
        let harnesses: BTreeSet<&'a HarnessName> = node.harnesses.iter().collect();
        (node.load, node.node, workspaces, harnesses, node.up)
    })
}

/// The model and the effort of the placement: those a rotation keeps, else the dial of the tier
/// on the harness; [`NoPlacement::OverBudget`] where the tier has no dial there.
pub fn dial(
    policy: &Policy,
    harness: &HarnessName,
    tier: Tier,
    place: &Place,
) -> Result<(DialSetting, Option<DialSetting>), NoPlacement> {
    if let Some(kept) = &place.kept {
        return Ok(kept.clone());
    }
    policy
        .dial(harness, tier)
        .map(|dial| (dial.model.clone(), dial.effort.clone()))
        .ok_or(NoPlacement::OverBudget)
}

/// Whether an account has a profile for a harness on a node.
fn profile(account: &AccountState, node: NodeId, harness: &HarnessName) -> bool {
    account
        .profiles
        .iter()
        .any(|(on, name)| *on == node && name == harness)
}

/// Whether an account is one of the person's order that is used up at `State::now`.
fn used_up(state: &State<'_>, account: Option<&AccountRef>) -> bool {
    match account {
        Some(AccountRef::Listed { account }) => state
            .accounts
            .iter()
            .any(|listed| listed.account == *account && !listed.headroom.left_at(state.now)),
        _ => false,
    }
}

/// The account of a placement, as it knows it.
fn account_of(placement: &Placement) -> Option<AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_adapter::{AdapterLevel, Capability, Declaration, IdScope};
    use hive_core::id::{AccountFingerprint, AccountId, AgentId, ProjectId, RANDOM_BYTES};
    use hive_core::placement::{Reason, TierSource};
    use hive_core::time::Timestamp;

    use super::*;
    use crate::contract::{Dial, Share, Warm};

    const NOW: i64 = 1_700_000_000_000;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).unwrap_or_else(|error| panic!("{millis}: {error}"))
    }

    fn named(text: &str) -> HarnessName {
        text.parse()
            .unwrap_or_else(|error| panic!("{text} is a harness: {error:?}"))
    }

    fn model(text: &str) -> DialSetting {
        DialSetting::from_reported(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn node(seed: u8) -> NodeId {
        NodeId::new(at(NOW), [seed; RANDOM_BYTES])
    }

    fn workspace(seed: u8) -> WorkspaceId {
        WorkspaceId::new(at(NOW), [seed; RANDOM_BYTES])
    }

    fn account(seed: u8) -> AccountId {
        AccountId::new(at(NOW), [seed; RANDOM_BYTES])
    }

    fn listed(seed: u8) -> Option<AccountRef> {
        Some(AccountRef::Listed {
            account: account(seed),
        })
    }

    /// A declaration of a harness with these capabilities.
    fn declared(name: &str, capabilities: &[Capability]) -> Declaration {
        let levels = BTreeSet::from([AdapterLevel::Exec]);
        let mut declaration = Declaration::new(named(name), levels.clone(), IdScope::Node);
        for capability in capabilities {
            declaration.capabilities.insert(*capability, levels.clone());
        }
        declaration
    }

    /// A policy of dials, each a harness and a tier at a cost, with a model named after both.
    fn policy(dials: &[(&str, Tier, u64)]) -> Policy {
        let dials = dials
            .iter()
            .map(|(name, tier, cost)| {
                let text = format!("{name}-{tier:?}");
                Dial::new(named(name), *tier, model(&text), None, *cost)
            })
            .collect();
        Policy::new(Tier::Standard, dials)
    }

    /// A node that is up, with these harnesses and workspaces and this load.
    fn up(seed: u8, harnesses: &[&str], workspaces: &[u8], load: u32) -> NodeState {
        let mut state = NodeState::new(node(seed));
        state.harnesses = harnesses.iter().map(|name| named(name)).collect();
        state.workspaces = workspaces.iter().map(|seed| workspace(*seed)).collect();
        state.load = load;
        state
    }

    /// An account with some headroom left or used up until a time, and profiles.
    fn person_account(seed: u8, headroom: Headroom, profiles: &[(u8, &str)]) -> AccountState {
        let mut state = AccountState::new(account(seed), headroom);
        state.profiles = profiles
            .iter()
            .map(|(on, name)| (node(*on), named(name)))
            .collect();
        state
    }

    fn left(percent: u8) -> Headroom {
        Headroom::Left(Share::new(percent).unwrap_or_else(|| panic!("{percent}")))
    }

    fn used_up_until(millis: i64) -> Headroom {
        Headroom::UsedUp { until: at(millis) }
    }

    fn request(for_: For, workspaces: &[u8]) -> Request {
        let mut request = Request::new(for_, ProjectId::new(at(NOW), [1; RANDOM_BYTES]));
        request.workspaces = workspaces.iter().map(|seed| workspace(*seed)).collect();
        request
    }

    /// A placement chosen at a tier on a harness, node and workspace, with an account and its
    /// source.
    fn chosen(
        name: &str,
        on: u8,
        tier: Tier,
        account: Option<AccountRef>,
        source: Option<AccountSource>,
    ) -> Placement {
        Placement::new(PlacementFields::Chosen {
            harness: named(name),
            node: node(on),
            workspace: workspace(on),
            tier,
            model: model("before"),
            effort: Some(model("high")),
            account,
            reason: Reason {
                harness: None,
                tier: TierSource::Default {},
                downgraded_from: None,
                account: source,
                node: None,
                workspace: None,
            },
        })
        .unwrap_or_else(|error| panic!("a placement: {error}"))
    }

    fn observed_on(name: &str, on: u8) -> Placement {
        Placement::new(PlacementFields::Observed {
            harness: named(name),
            node: node(on),
            workspace: workspace(on),
            model: Some(model("found")),
            effort: None,
            account: listed(9),
        })
        .unwrap_or_else(|error| panic!("a placement: {error}"))
    }

    fn tiered(tier: Tier, retry: bool) -> Tiered<'static> {
        Tiered {
            tier,
            source: TierSource::Default {},
            route: None,
            retry,
        }
    }

    #[test]
    fn a_harness_fits_with_every_need_declared_and_a_dial_of_the_tier() {
        let policy = policy(&[("cli", Tier::Fast, 1)]);
        let declarations = [
            declared("cli", &[]),
            declared("cli", &[Capability::BlockingHooks]),
        ];
        let state = State::new(at(NOW), &declarations, &[], &[]);
        let mut needs = request(For::Launch, &[1]);
        needs.needs = BTreeSet::from([Capability::BlockingHooks]);
        assert!(fits(&policy, &state, &needs, &named("cli"), Tier::Fast));
        assert!(!fits(&policy, &state, &needs, &named("cli"), Tier::Deep));
        assert!(!fits(&policy, &state, &needs, &named("gui"), Tier::Fast));
        needs.needs.insert(Capability::AnswerPermission);
        assert!(!fits(&policy, &state, &needs, &named("cli"), Tier::Fast));
    }

    #[test]
    fn a_launch_takes_the_routes_harness_then_the_default_then_the_first_that_fits() {
        let mut policy = policy(&[("cli", Tier::Fast, 1), ("gui", Tier::Fast, 1)]);
        let declarations = [declared("cli", &[]), declared("gui", &[])];
        let state = State::new(at(NOW), &declarations, &[], &[]);
        let asked = request(For::Launch, &[1]);
        let mut route = Route::new(
            "review".parse().unwrap_or_else(|_| panic!()),
            None,
            Tier::Fast,
        );
        route.harness = Some(named("gui"));
        let by_route = Tiered {
            route: Some(&route),
            ..tiered(Tier::Fast, false)
        };
        let source = HarnessSource::Rule {
            rule: route.name.clone(),
            project: None,
        };
        assert_eq!(
            harness_of(&policy, &asked, &state, &by_route),
            Ok((named("gui"), Some(source)))
        );
        route.harness = Some(named("other"));
        let passed_over = Tiered {
            route: Some(&route),
            ..tiered(Tier::Fast, false)
        };
        assert_eq!(
            harness_of(&policy, &asked, &state, &passed_over),
            Ok((named("cli"), Some(HarnessSource::Fit {})))
        );
        policy.harness = Some(named("gui"));
        assert_eq!(
            harness_of(&policy, &asked, &state, &passed_over),
            Ok((named("gui"), Some(HarnessSource::Default {})))
        );
        assert_eq!(
            harness_of(&policy, &asked, &state, &tiered(Tier::Deep, false)),
            Err(NoPlacement::NoHarness {
                needs: Vec::new(),
                tier: Tier::Deep,
            })
        );
    }

    fn harness_of(
        policy: &Policy,
        asked: &Request,
        state: &State<'_>,
        tiered: &Tiered<'_>,
    ) -> Result<(HarnessName, Option<HarnessSource>), NoPlacement> {
        harness(policy, asked, state, tiered).map(|harness| (harness.name, harness.source))
    }

    #[test]
    fn a_worker_rotation_and_observed_session_keep_their_harness() {
        let policy = policy(&[("cli", Tier::Fast, 1), ("gui", Tier::Fast, 1)]);
        let declarations = [declared("cli", &[])];
        let state = State::new(at(NOW), &declarations, &[], &[]);
        let parent = chosen("cli", 1, Tier::Deep, None, None);
        let worker = request(
            For::Worker {
                parent: AgentId::new(at(NOW), [2; RANDOM_BYTES]),
                placement: parent.clone(),
            },
            &[],
        );
        let fast = tiered(Tier::Fast, false);
        assert_eq!(
            harness_of(&policy, &worker, &state, &fast),
            Ok((named("cli"), Some(HarnessSource::Parent {})))
        );
        let rotation = request(
            For::Rotation {
                of: SessionId::new(at(NOW), [3; RANDOM_BYTES]),
                placement: parent,
            },
            &[],
        );
        assert_eq!(
            harness_of(&policy, &rotation, &state, &fast),
            Ok((named("cli"), Some(HarnessSource::Kept {})))
        );
        let undeclared = request(
            For::Observed {
                placement: observed_on("gui", 1),
            },
            &[],
        );
        assert_eq!(
            harness_of(&policy, &undeclared, &state, &fast),
            Ok((named("gui"), None))
        );
        assert!(harness_of(&policy, &undeclared, &state, &tiered(Tier::Deep, false)).is_err());
        let gui_parent = request(
            For::Worker {
                parent: AgentId::new(at(NOW), [2; RANDOM_BYTES]),
                placement: chosen("gui", 1, Tier::Deep, None, None),
            },
            &[],
        );
        assert!(harness_of(&policy, &gui_parent, &state, &fast).is_err());
    }

    #[test]
    fn the_budget_lowers_a_tier_beyond_it_and_refuses_a_retry() {
        let policy = policy(&[
            ("cli", Tier::Deep, 100),
            ("cli", Tier::Standard, 60),
            ("cli", Tier::Fast, 30),
        ]);
        let cli = named("cli");
        let mut state = State::new(at(NOW), &[], &[], &[]);
        let deep = tiered(Tier::Deep, false);
        let kept = Budgeted {
            tier: Tier::Deep,
            downgraded_from: None,
        };
        assert_eq!(budget(&policy, &state, &cli, &deep), Ok(kept));
        state.budget = Some(100);
        assert_eq!(budget(&policy, &state, &cli, &deep), Ok(kept));
        state.budget = Some(70);
        let lowered = Budgeted {
            tier: Tier::Standard,
            downgraded_from: Some(Tier::Deep),
        };
        assert_eq!(budget(&policy, &state, &cli, &deep), Ok(lowered));
        assert_eq!(
            budget(&policy, &state, &cli, &tiered(Tier::Deep, true)),
            Err(NoPlacement::OverBudget)
        );
        state.budget = Some(10);
        assert_eq!(
            budget(&policy, &state, &cli, &deep),
            Err(NoPlacement::OverBudget)
        );
        let undialled = tiered(Tier::Bulk, false);
        assert_eq!(
            budget(&policy, &state, &cli, &undialled),
            Ok(Budgeted {
                tier: Tier::Bulk,
                downgraded_from: None,
            })
        );
    }

    #[test]
    fn a_launch_takes_the_first_account_with_headroom_and_the_least_loaded_node() {
        let nodes = [
            up(1, &["cli"], &[1, 2], 2),
            up(2, &["cli"], &[2], 1),
            up(3, &["cli"], &[1], 0),
            up(4, &["gui"], &[1], 0),
        ];
        let asked = request(For::Launch, &[1, 2]);
        let cli = named("cli");
        let free = State::new(at(NOW), &[], &[], &nodes);
        let place = launch(&asked, &free, &cli).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((place.node, place.workspace), (node(3), workspace(1)));
        assert_eq!((place.account, place.account_source), (None, None));
        assert_eq!(place.node_source, Some(NodeSource::Fit {}));
        assert_eq!(place.workspace_source, Some(WorkspaceSource::Project {}));
        let accounts = [
            person_account(1, left(0), &[(3, "cli")]),
            person_account(2, left(50), &[(1, "cli"), (4, "gui")]),
            person_account(3, left(90), &[(3, "cli")]),
        ];
        let listed_state = State::new(at(NOW), &[], &accounts, &nodes);
        let place = launch(&asked, &listed_state, &cli).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((place.node, place.workspace), (node(1), workspace(1)));
        assert_eq!(
            (place.account, place.account_source),
            (listed(2), Some(AccountSource::Priority {}))
        );
        let other = request(For::Launch, &[2, 1]);
        let place = launch(&other, &listed_state, &cli).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((place.node, place.workspace), (node(1), workspace(2)));
        let nowhere = request(For::Launch, &[7]);
        assert_eq!(launch(&nowhere, &free, &cli), Err(NoPlacement::NoNode));
        assert_eq!(
            launch(&nowhere, &listed_state, &cli),
            Err(NoPlacement::NoNode)
        );
    }

    #[test]
    fn every_account_used_up_gives_the_first_known_reset() {
        let nodes = [up(1, &["cli"], &[1], 0)];
        let cli = named("cli");
        let accounts = [
            person_account(1, used_up_until(NOW + 5_000), &[(1, "cli")]),
            person_account(2, left(0), &[(1, "cli")]),
            person_account(3, used_up_until(NOW + 2_000), &[(1, "cli")]),
            person_account(4, used_up_until(NOW + 1_000), &[(1, "gui")]),
        ];
        let state = State::new(at(NOW), &[], &accounts, &nodes);
        assert_eq!(
            first_account(&state, &cli, &[node(1)]),
            Err(NoPlacement::UsedUp {
                until: Some(at(NOW + 2_000)),
            })
        );
        let later = State::new(at(NOW + 2_000), &[], &accounts, &nodes);
        assert_eq!(
            first_account(&later, &cli, &[node(1)]).map(|found| found.account),
            Ok(account(3))
        );
        let nothing = [person_account(2, left(0), &[(1, "cli")])];
        let unknown = State::new(at(NOW), &[], &nothing, &nodes);
        assert_eq!(
            first_account(&unknown, &cli, &[node(1)]),
            Err(NoPlacement::UsedUp { until: None })
        );
        assert_eq!(
            first_account(&state, &cli, &[node(2)]),
            Err(NoPlacement::NoNode)
        );
    }

    #[test]
    fn the_least_loaded_node_is_chosen_by_load_then_id_and_by_no_order() {
        let one = up(1, &["cli"], &[1], 1);
        let two = up(2, &["cli"], &[1], 1);
        let busy = up(0, &["cli"], &[1], 3);
        let pick = |nodes: &[&NodeState]| {
            least_loaded(nodes.iter().map(|node| (*node, node.node))).map(|(_, id)| id)
        };
        assert_eq!(pick(&[&busy, &two, &one]), Some(node(1)));
        assert_eq!(pick(&[&one, &two, &busy]), Some(node(1)));
        assert_eq!(pick(&[]), None);
        let twice_a = up(1, &["cli", "gui"], &[1, 2], 1);
        let twice_b = up(1, &["cli"], &[2, 1], 1);
        let with = |nodes: &[&NodeState]| {
            least_loaded(nodes.iter().map(|node| (*node, node.harnesses.len())))
                .map(|(_, count)| count)
        };
        assert_eq!(with(&[&twice_a, &twice_b]), with(&[&twice_b, &twice_a]));
        let mut reordered = twice_b.clone();
        reordered.workspaces.reverse();
        assert_eq!(with(&[&twice_a, &reordered]), with(&[&reordered, &twice_a]));
    }

    #[test]
    fn a_worker_takes_its_parents_place_and_account_known_or_not() {
        let parent = chosen(
            "cli",
            1,
            Tier::Deep,
            listed(2),
            Some(AccountSource::Priority {}),
        );
        let place = worker(&parent);
        assert_eq!((place.node, place.workspace), (node(1), workspace(1)));
        assert_eq!(
            (place.account, place.account_source),
            (listed(2), Some(AccountSource::Parent {}))
        );
        assert_eq!(place.node_source, Some(NodeSource::Parent {}));
        assert_eq!(place.workspace_source, Some(WorkspaceSource::Parent {}));
        assert_eq!(place.kept, None);
        let unknown = worker(&chosen("cli", 1, Tier::Deep, None, None));
        assert_eq!(
            (unknown.account, unknown.account_source),
            (None, Some(AccountSource::Parent {}))
        );
        assert_eq!(worker(&observed_on("cli", 1)).account, listed(9));
    }

    #[test]
    fn a_rotation_keeps_its_node_and_while_warm_its_model_and_account() {
        let of = SessionId::new(at(NOW), [3; RANDOM_BYTES]);
        let cli = named("cli");
        let nodes = [up(1, &["cli"], &[1], 0), up(2, &["cli"], &[1], 0)];
        let accounts = [
            person_account(1, left(50), &[(1, "cli")]),
            person_account(2, left(50), &[(1, "cli")]),
        ];
        let fingerprint = AccountRef::Fingerprint {
            fingerprint: AccountFingerprint::try_from("0123456789abcdef".to_owned())
                .unwrap_or_else(|error| panic!("{error:?}")),
        };
        let before = chosen(
            "cli",
            1,
            Tier::Fast,
            Some(fingerprint.clone()),
            Some(AccountSource::Kept {}),
        );
        let warm = Warm::new(of, at(NOW + 1));
        let mut state = State::new(at(NOW), &[], &accounts, &nodes);
        state.warm = Some(&warm);
        let place = rotation(of, &before, &state, &cli, Tier::Fast)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((place.node, place.workspace), (node(1), workspace(1)));
        assert_eq!(
            (place.account, place.account_source),
            (Some(fingerprint), Some(AccountSource::Kept {}))
        );
        assert_eq!(place.kept, Some((model("before"), Some(model("high")))));
        assert_eq!(place.node_source, Some(NodeSource::Kept {}));
        assert_eq!(place.workspace_source, Some(WorkspaceSource::Kept {}));
        for (state_now, tier) in [(NOW + 1, Tier::Fast), (NOW, Tier::Deep)] {
            let mut cold = State::new(at(state_now), &[], &accounts, &nodes);
            cold.warm = Some(&warm);
            let place =
                rotation(of, &before, &cold, &cli, tier).unwrap_or_else(|error| panic!("{error}"));
            assert_eq!(
                (place.account, place.account_source, place.kept),
                (listed(1), Some(AccountSource::Priority {}), None)
            );
        }
        let other = SessionId::new(at(NOW), [4; RANDOM_BYTES]);
        let unlisted = State::new(at(NOW), &[], &[], &nodes);
        let place = rotation(other, &before, &unlisted, &cli, Tier::Fast)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            (place.account, place.account_source, place.kept),
            (None, None, None)
        );
        let spent = [
            person_account(1, left(0), &[(1, "cli")]),
            person_account(2, left(50), &[(1, "cli")]),
        ];
        let on_spent = chosen(
            "cli",
            1,
            Tier::Fast,
            listed(1),
            Some(AccountSource::Priority {}),
        );
        let mut spent_state = State::new(at(NOW), &[], &spent, &nodes);
        spent_state.warm = Some(&warm);
        let place = rotation(of, &on_spent, &spent_state, &cli, Tier::Fast)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            (place.account, place.account_source, place.kept),
            (listed(2), Some(AccountSource::Priority {}), None)
        );
        let observed_before = observed_on("cli", 1);
        let place = rotation(of, &observed_before, &state, &cli, Tier::Fast)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(place.kept, None);
        let down = [up(2, &["cli"], &[2], 0)];
        let gone = State::new(at(NOW), &[], &accounts, &down);
        assert_eq!(
            rotation(of, &before, &gone, &cli, Tier::Fast),
            Err(NoPlacement::NoNode)
        );
    }

    #[test]
    fn an_observed_session_keeps_its_place_and_names_no_account() {
        let found = observed_on("cli", 1);
        let place = observed(&found);
        assert_eq!((place.node, place.workspace), (node(1), workspace(1)));
        assert_eq!(
            (
                place.account.clone(),
                place.account_source.clone(),
                place.node_source.clone(),
                place.workspace_source
            ),
            (None, None, None, None)
        );
        let state = State::new(at(NOW), &[], &[], &[]);
        let asked = request(For::Observed { placement: found }, &[]);
        assert_eq!(place_of(&asked, &state), Ok(place));
    }

    fn place_of(asked: &Request, state: &State<'_>) -> Result<Place, NoPlacement> {
        place(asked, state, &named("cli"), Tier::Fast)
    }

    #[test]
    fn the_place_of_each_kind_of_request_is_its_own() {
        let nodes = [up(1, &["cli"], &[1], 0)];
        let state = State::new(at(NOW), &[], &[], &nodes);
        let parent = chosen("cli", 1, Tier::Deep, None, None);
        let worker_asked = request(
            For::Worker {
                parent: AgentId::new(at(NOW), [2; RANDOM_BYTES]),
                placement: parent.clone(),
            },
            &[],
        );
        assert_eq!(place_of(&worker_asked, &state), Ok(worker(&parent)));
        let launch_asked = request(For::Launch, &[1]);
        assert_eq!(
            place_of(&launch_asked, &state),
            launch(&launch_asked, &state, &named("cli"))
        );
        let of = SessionId::new(at(NOW), [3; RANDOM_BYTES]);
        let rotation_asked = request(
            For::Rotation {
                of,
                placement: parent.clone(),
            },
            &[],
        );
        assert_eq!(
            place_of(&rotation_asked, &state),
            rotation(of, &parent, &state, &named("cli"), Tier::Fast)
        );
    }

    #[test]
    fn the_dial_is_the_kept_one_else_the_tiers_else_over_budget() {
        let policy = policy(&[("cli", Tier::Fast, 1)]);
        let cli = named("cli");
        let mut place = observed(&observed_on("cli", 1));
        assert_eq!(
            dial(&policy, &cli, Tier::Fast, &place),
            Ok((model("cli-Fast"), None))
        );
        assert_eq!(
            dial(&policy, &cli, Tier::Deep, &place),
            Err(NoPlacement::OverBudget)
        );
        place.kept = Some((model("kept"), Some(model("low"))));
        assert_eq!(
            dial(&policy, &cli, Tier::Deep, &place),
            Ok((model("kept"), Some(model("low"))))
        );
    }
}
