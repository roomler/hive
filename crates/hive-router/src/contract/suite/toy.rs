//! A toy router, which exists for tests only, so that the suite has a router to run against. It
//! runs the suite by the one line that every router's crate writes.
//!
//! It keeps the doc of [`Router`] in the plainest way: the tier, then the harness, then the
//! budget, then the account, the node and the workspace, and among the nodes that fit, the one
//! that runs the fewest sessions, and of two with the same load the one whose id comes first.

use hive_core::event::placement::Chosen;
use hive_core::name::HarnessName;
use hive_core::placement::{
    AccountRef, AccountSource, HarnessSource, NodeSource, Reason, Tier, TierSource, WorkspaceSource,
};

use crate::contract::decide::{Decision, NoPlacement, Router};
use crate::contract::policy::{Dial, Policy, Route};
use crate::contract::request::{For, Request};
use crate::contract::state::{AccountState, NodeState, State};

/// The tiers that a downgrade may go to, in the order that settles a tie of cost.
const LOWER: [Tier; 4] = [Tier::Deep, Tier::Standard, Tier::Fast, Tier::Bulk];

/// The toy router: its policy.
pub(crate) struct Toy(Policy);

/// The tier, what gave it, the route of the tier where there is one, and whether it is a retry.
type Tiered<'a> = (Tier, TierSource, Option<&'a Route>, bool);

impl Toy {
    /// The tier of a request.
    fn tier(&self, request: &Request) -> Result<Tiered<'_>, NoPlacement> {
        let policy = &self.0;
        if let Some(retry) = &request.retry {
            let done = || NoPlacement::LadderDone {
                rule: retry.rule.clone(),
                project: retry.project,
            };
            let route = policy.route(&retry.rule, retry.project).ok_or_else(done)?;
            let rungs: Vec<Tier> = core::iter::once(route.tier)
                .chain(route.ladder.iter().copied())
                .collect();
            let at = rungs
                .iter()
                .position(|tier| *tier == retry.failed)
                .ok_or_else(done)?;
            let next = *rungs.get(at + 1).ok_or_else(done)?;
            let source = TierSource::Escalation {
                rule: route.name.clone(),
                project: route.project,
            };
            return Ok((next, source, Some(route), true));
        }
        Ok(match policy.first_match(request) {
            Some(route) => {
                let source = TierSource::Rule {
                    rule: route.name.clone(),
                    project: route.project,
                };
                (route.tier, source, Some(route), false)
            }
            None => (policy.default, TierSource::Default {}, None, false),
        })
    }

    /// Whether a harness can take the request at a tier: it is declared, it declares every need,
    /// and the policy has a dial of the tier on it.
    fn fits(
        &self,
        harness: &HarnessName,
        tier: Tier,
        request: &Request,
        state: &State<'_>,
    ) -> bool {
        let declared = state
            .harnesses
            .iter()
            .find(|declaration| &declaration.harness == harness);
        self.0.dial(harness, tier).is_some()
            && declared
                .is_some_and(|declaration| request.needs.iter().all(|need| declaration.can(*need)))
    }

    /// The harness of a request at a tier, and what chose it.
    fn harness(
        &self,
        request: &Request,
        state: &State<'_>,
        tier: Tier,
        route: Option<&Route>,
    ) -> Result<(HarnessName, Option<HarnessSource>), NoPlacement> {
        let fits = |harness: &HarnessName| self.fits(harness, tier, request, state);
        let found = match &request.for_ {
            For::Launch => {
                let by_route = route.and_then(|route| {
                    route
                        .harness
                        .clone()
                        .filter(|harness| fits(harness))
                        .map(|harness| {
                            let source = HarnessSource::Rule {
                                rule: route.name.clone(),
                                project: route.project,
                            };
                            (harness, Some(source))
                        })
                });
                let by_default = || {
                    self.0
                        .harness
                        .clone()
                        .filter(|harness| fits(harness))
                        .map(|harness| (harness, Some(HarnessSource::Default {})))
                };
                let by_fit = || {
                    state
                        .harnesses
                        .iter()
                        .find(|declaration| fits(&declaration.harness))
                        .map(|declaration| {
                            (declaration.harness.clone(), Some(HarnessSource::Fit {}))
                        })
                };
                by_route.or_else(by_default).or_else(by_fit)
            }
            For::Worker { placement, .. } => fits(placement.harness())
                .then(|| (placement.harness().clone(), Some(HarnessSource::Parent {}))),
            For::Rotation { placement, .. } => fits(placement.harness())
                .then(|| (placement.harness().clone(), Some(HarnessSource::Kept {}))),
            For::Observed { placement } => self
                .0
                .dial(placement.harness(), tier)
                .map(|_| (placement.harness().clone(), None)),
        };
        found.ok_or_else(|| NoPlacement::NoHarness {
            needs: request.needs.iter().copied().collect(),
            tier,
        })
    }

    /// The tier within the budget, and the tier it was lowered from.
    fn budget(
        &self,
        state: &State<'_>,
        harness: &HarnessName,
        tier: Tier,
        retry: bool,
    ) -> Result<(Tier, Option<Tier>), NoPlacement> {
        let cost = |tier: Tier| self.0.dial(harness, tier).map(|dial| dial.cost);
        let (Some(budget), Some(routed)) = (state.budget, cost(tier)) else {
            return Ok((tier, None));
        };
        if routed <= budget {
            return Ok((tier, None));
        }
        if retry {
            return Err(NoPlacement::OverBudget);
        }
        let mut best: Option<(Tier, u64)> = None;
        for lower in LOWER {
            let Some(price) = cost(lower) else { continue };
            let better = best.is_none_or(|(_, most)| price > most);
            if lower != tier && price < routed && price <= budget && better {
                best = Some((lower, price));
            }
        }
        best.map(|(lower, _)| (lower, Some(tier)))
            .ok_or(NoPlacement::OverBudget)
    }
}

/// The account of the order for a harness on these nodes: the first with headroom and a profile
/// on one of them, or why there is none.
fn account<'a>(
    state: &State<'a>,
    harness: &HarnessName,
    nodes: &[&NodeState],
) -> Result<&'a AccountState, NoPlacement> {
    let profiled = |account: &AccountState| {
        nodes.iter().any(|node| {
            account
                .profiles
                .iter()
                .any(|(on, name)| *on == node.node && name == harness)
        })
    };
    let candidates: Vec<&AccountState> = state.accounts.iter().filter(|a| profiled(a)).collect();
    if candidates.is_empty() {
        return Err(NoPlacement::NoNode);
    }
    if let Some(account) = candidates
        .iter()
        .find(|account| account.headroom.left_at(state.now))
    {
        return Ok(account);
    }
    let until = candidates
        .iter()
        .filter_map(|account| match account.headroom {
            crate::contract::state::Headroom::UsedUp { until } => Some(until),
            crate::contract::state::Headroom::Left(_) => None,
        })
        .min();
    Err(NoPlacement::UsedUp { until })
}

/// The node that runs the fewest sessions, and of two with the same load the one whose id comes
/// first.
fn least<'a>(nodes: impl IntoIterator<Item = &'a NodeState>) -> Option<&'a NodeState> {
    nodes.into_iter().min_by_key(|node| (node.load, node.node))
}

impl Router for Toy {
    fn new(policy: Policy) -> Self {
        Self(policy)
    }

    fn route(&self, request: &Request, state: &State<'_>) -> Result<Decision, NoPlacement> {
        let (routed, tier_source, route, retry) = self.tier(request)?;
        let (harness, harness_source) = self.harness(request, state, routed, route)?;
        let (tier, downgraded_from) = self.budget(state, &harness, routed, retry)?;
        let dial: &Dial = self.0.dial(&harness, tier).ok_or(NoPlacement::OverBudget)?;
        let (mut model, mut effort) = (dial.model.clone(), dial.effort.clone());
        let listed = |account: &AccountState| {
            (
                Some(AccountRef::Listed {
                    account: account.account,
                }),
                Some(AccountSource::Priority {}),
            )
        };
        let (node, workspace, account, account_source, node_source, workspace_source) =
            match &request.for_ {
                For::Launch => {
                    let fitting: Vec<&NodeState> = state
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
                        .collect();
                    if fitting.is_empty() {
                        return Err(NoPlacement::NoNode);
                    }
                    let (node, account, source) = if state.accounts.is_empty() {
                        (least(fitting.iter().copied()), None, None)
                    } else {
                        let chosen = account(state, &harness, &fitting)?;
                        let profiled = fitting.iter().copied().filter(|node| {
                            chosen
                                .profiles
                                .iter()
                                .any(|(on, name)| *on == node.node && name == &harness)
                        });
                        let (account, source) = listed(chosen);
                        (least(profiled), account, source)
                    };
                    let node = node.ok_or(NoPlacement::NoNode)?;
                    let workspace = request
                        .workspaces
                        .iter()
                        .find(|workspace| node.workspaces.contains(workspace))
                        .copied()
                        .ok_or(NoPlacement::NoNode)?;
                    (
                        node.node,
                        workspace,
                        account,
                        source,
                        Some(NodeSource::Fit {}),
                        Some(WorkspaceSource::Project {}),
                    )
                }
                For::Worker { placement, .. } => {
                    let account = match &**placement {
                        hive_core::placement::PlacementFields::Chosen { account, .. }
                        | hive_core::placement::PlacementFields::Observed { account, .. } => {
                            account.clone()
                        }
                    };
                    (
                        placement.node(),
                        placement.workspace(),
                        account,
                        Some(AccountSource::Parent {}),
                        Some(NodeSource::Parent {}),
                        Some(WorkspaceSource::Parent {}),
                    )
                }
                For::Rotation { of, placement } => {
                    let kept = state.nodes.iter().find(|node| {
                        node.node == placement.node()
                            && node.up
                            && node.harnesses.contains(&harness)
                            && node.workspaces.contains(&placement.workspace())
                    });
                    let kept = kept.ok_or(NoPlacement::NoNode)?;
                    let warm = state.warm.is_some_and(|warm| warm.of_at(*of, state.now));
                    let before = match &**placement {
                        hive_core::placement::PlacementFields::Chosen {
                            tier: before,
                            model,
                            effort,
                            account,
                            ..
                        } => Some((*before, model.clone(), effort.clone(), account.clone())),
                        hive_core::placement::PlacementFields::Observed { .. } => None,
                    };
                    let used_up = |account: &Option<AccountRef>| match account {
                        Some(AccountRef::Listed { account }) => state
                            .accounts
                            .iter()
                            .any(|a| a.account == *account && !a.headroom.left_at(state.now)),
                        _ => false,
                    };
                    let kept_parts = before.filter(|(before, _, _, account)| {
                        warm && *before == tier && !used_up(account)
                    });
                    let (account, source) =
                        if let Some((_, kept_model, kept_effort, account)) = kept_parts {
                            model = kept_model;
                            effort = kept_effort;
                            (account, Some(AccountSource::Kept {}))
                        } else if state.accounts.is_empty() {
                            (None, None)
                        } else {
                            listed(account(state, &harness, &[kept])?)
                        };
                    (
                        kept.node,
                        placement.workspace(),
                        account,
                        source,
                        Some(NodeSource::Kept {}),
                        Some(WorkspaceSource::Kept {}),
                    )
                }
                For::Observed { placement } => (
                    placement.node(),
                    placement.workspace(),
                    None,
                    None,
                    None,
                    None,
                ),
            };
        let chosen = Chosen {
            harness,
            node,
            workspace,
            tier,
            model,
            effort,
            account,
            reason: Reason {
                harness: harness_source,
                tier: tier_source,
                downgraded_from,
                account: account_source,
                node: node_source,
                workspace: workspace_source,
            },
        };
        Ok(Decision::new(request, chosen)
            .unwrap_or_else(|error| panic!("the toy router broke a rule of a placement: {error}")))
    }
}

crate::router_suite!(Toy);
