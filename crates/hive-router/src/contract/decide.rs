//! The router, its decision, and why no placement was found.

use core::fmt;

use hive_adapter::Capability;
use hive_core::event::placement::{Chosen, Decided, Level};
use hive_core::id::ProjectId;
use hive_core::name::RuleName;
use hive_core::placement::{Placement, PlacementFields, Tier};
use hive_core::spine::SpineError;
use hive_core::time::Timestamp;

use super::policy::Policy;
use super::request::{For, Request};
use super::state::State;

/// The router: a pure function of a request, its policy and the state it is handed.
///
/// It reads no clock, no file and no store, and calls no model: the time is [`State::now`], and
/// every time of the state is read against it. The same request, policy and state give the same
/// decision. The first route that matches gives the tier, and the constraints then pick the
/// harness, the account, the node and the workspace. No route overrides a constraint.
///
/// **A route** is named by its name and the project that declares it
/// ([`Route::project`](super::Route::project)), or none for a route of the installation's own,
/// wherever a source or a refusal names it, and found by both: two routes of one name in two
/// projects are two routes. The project named is the route's own, which may be an ancestor of the
/// request's project or none, and never the request's project in its place.
///
/// **The tier**, for every request:
///
/// - A retry ([`Request::retry`]) takes the next tier of the ladder of the route of the name and
///   the project that it names ([`Policy::route`]), whose own tier comes first: the tier after the
///   one that failed. The source is [`TierSource::Escalation`](hive_core::placement::TierSource)
///   with the route's name and project. Where the policy has no route of that name and that
///   project, the tier that failed is not on its ladder, or it is the last, there is no placement:
///   [`NoPlacement::LadderDone`].
/// - Otherwise the first route whose `When` matches ([`Policy::first_match`]) gives its tier, with
///   the source `Rule` and the route's name and project, and where none matches the policy's
///   default gives it, with the source `Default`.
///
/// **The harness** fits where the state holds a declaration of it that declares every capability
/// that the request needs, and the policy has a dial of the tier on it ([`Policy::dial`]). Where it
/// does not fit there is no placement: [`NoPlacement::NoHarness`].
///
/// - For a launch it is the harness that the route of the tier names (the route that matched, or
///   the route of a retry), with the source `Rule` and the route's name and project; else the
///   policy's default harness, with the source `Default`; else the first declaration of the state
///   that fits, with the source `Fit`. A named harness that does not fit is passed over.
/// - A worker's is its parent's (`Parent`), a rotation's is the one before (`Kept`), and an
///   observed session's is the one it was found with, with no source. An observed session needs
///   only the dial: Hive did not place it, so neither a declaration nor what the request needs is
///   asked.
///
/// **The budget**: where the dial of the tier costs more than [`State::budget`], the tier is
/// downgraded on the same harness to the tier whose dial costs most among those that cost less
/// than it and no more than the budget, never to `max`; of two that cost the same, the first in
/// the order `deep`, `standard`, `fast`, `bulk`. The reason names the tier it came from. Where no
/// tier fits, and wherever a retry is beyond the budget, since a lower tier would only fail again,
/// there is no placement: [`NoPlacement::OverBudget`]. The model and the effort are those of the
/// dial of the tier, unless a rotation keeps them.
///
/// **The account, the node and the workspace.** An account has headroom where
/// [`Headroom::left_at`](super::Headroom::left_at) says so at [`State::now`]: an account with
/// nothing left of its window has none.
///
/// - A launch goes to a node that is up, has the harness installed and has a workspace of the
///   request, in the first such workspace of the request (`Project`); the router chooses among
///   such nodes (`Fit`). Where the state lists accounts, the account is the first in their order
///   that has headroom and a profile for the harness on such a node, with the source `Priority`,
///   and the node is one where it has the profile. Of the nodes left, the router takes the one that
///   runs the fewest sessions ([`NodeState::load`](super::NodeState::load)), and of two with the
///   same load the one whose id comes first in the order of [`NodeId`](hive_core::id::NodeId),
///   which is the order of their text. So the decision does not depend on the order in which the
///   state lists its nodes. Where no node fits, or no listed account has a
///   profile on one, there is no placement: [`NoPlacement::NoNode`]. Where every account that has
///   such a profile is used up, there is none either: [`NoPlacement::UsedUp`], with the first time
///   that one of them resets, of those whose reset is known, or no time where none is known.
/// - A rotation keeps the node and the workspace (`Kept`), which must be up and have the harness
///   and the workspace, or there is no placement: [`NoPlacement::NoNode`]. Where the cache of the
///   session before is warm at [`State::now`] ([`State::warm`]), its placement was chosen at the
///   tier now decided, and its account is not one of the order that is used up, the rotation keeps
///   its model, its effort and its account (`Kept`), the account as the session before knew it:
///   cache affinity. Otherwise the account is chosen as for a launch, on the kept node.
/// - A worker takes its parent's node, workspace and account (`Parent`), as its parent's session
///   knows them. Where that session knows no account, the worker shares the account all the same,
///   and its placement names the source `Parent` and no account.
/// - An observed session keeps the node, the workspace and the account it runs on, and the router
///   chooses none of them.
///
/// **What the reason names.** A source names what chose a part, and is absent where the router
/// did not choose the part and took it as the session was found. Where no order of accounts is
/// known, the router chooses no account. The one rule that ties the account to its source is the
/// rule of a chosen [`Placement`]: a reason that names no source of the account names no account.
/// So where the router did not choose the account, the placement leaves it out. The converse does
/// not hold. A worker shares its parent's account, and a rotation that keeps its account keeps the
/// one before, whether that account is known or not, so the source `Parent` or `Kept` stands with
/// the account as it is known, which may be none
/// ([`AccountSource::chooses_listed`](hive_core::placement::AccountSource::chooses_listed)):
///
/// | For | harness | tier | account | node | workspace |
/// |---|---|---|---|---|---|
/// | launch | `Rule`, `Default` or `Fit` | `Rule`, `Default` or `Escalation` | `Priority`, or absent where no order is known | `Fit` | `Project` |
/// | worker | `Parent` | as for a launch | `Parent`, with the parent's account or none where its session knows none | `Parent` | `Parent` |
/// | rotation | `Kept` | as for a launch | `Kept`, with the account before or none where it had none, where the cache holds; else as for a launch | `Kept` | `Kept` |
/// | observed | absent | as for a launch | absent | absent | absent |
///
/// A launch, a worker and a rotation are recorded at the level `advise` or `enforce`, and an
/// observed session at `shadow` alone ([`Decision::record`]). Where more than one thing stands in
/// the way, the first in the order of these paragraphs is what [`NoPlacement`] says.
///
/// **What the contract does not decide yet.** The person's rules for using accounts, the budget
/// policy that refuses, and the pins are no input of the contract yet: the strategy
/// `most-headroom`, the thresholds of an account's window, the question before a move between two
/// subscriptions, a budget that refuses a placement where `docs/concepts/router.md` says it is
/// refused or downgraded according to policy, and the pins of a role, a template, a workflow and
/// the person. So the router takes the first account of the order that has headroom, asks nothing
/// before a move, meets the budget as **the budget** above says and never refuses for a policy, and
/// names no pin, where the pages say more. It is one question, with a ticket of its own.
/// [`Request`], [`Policy`] and [`State`] are non-exhaustive, so their fields can come with the
/// blocks that bring those features.
pub trait Router: Sized {
    /// The router of a policy.
    fn new(policy: Policy) -> Self;

    /// The placement for a request, with its reason, or why there is none.
    fn route(&self, request: &Request, state: &State<'_>) -> Result<Decision, NoPlacement>;
}

/// A placement that the router chose, with its reason. It keeps the rules of a chosen
/// [`Placement`]: an account that the strategy `priority` chose is one that the person listed, a
/// reason that names no source of the account names no account, and no tier is lowered to itself
/// or to `max`. A source of the account with no account, as a worker's `Parent` where the parent's
/// account is not known, keeps them, and the decision takes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Decision {
    chosen: Chosen,
    observed: bool,
}

impl Decision {
    /// The decision for a request, or the rule of a chosen placement that the choice breaks.
    pub fn new(request: &Request, chosen: Chosen) -> Result<Self, SpineError> {
        Placement::new(PlacementFields::Chosen {
            harness: chosen.harness.clone(),
            node: chosen.node,
            workspace: chosen.workspace,
            tier: chosen.tier,
            model: chosen.model.clone(),
            effort: chosen.effort.clone(),
            account: chosen.account.clone(),
            reason: chosen.reason.clone(),
        })?;
        Ok(Self {
            chosen,
            observed: matches!(request.for_, For::Observed { .. }),
        })
    }

    /// The placement and its reason.
    pub fn chosen(&self) -> &Chosen {
        &self.chosen
    }

    /// The record of the decision at a level, which is the data of the event `placement.decided`.
    ///
    /// The level is `shadow` for a session that Hive observes and did not place, and `advise` or
    /// `enforce` for one that Hive places, as Hive applies it. Hive cannot advise or enforce a
    /// placement for a session it did not place, so an observed session is recorded at `shadow`
    /// and at no other level: [`NotPlaced`]. The event names no actor: the router decided, and who
    /// asked for the launch or the rotation is the actor of `session.launched`.
    pub fn record(self, level: Level) -> Result<Decided, NotPlaced> {
        if self.observed && level != Level::Shadow {
            return Err(NotPlaced { level });
        }
        Ok(Decided {
            placement: self.chosen,
            level,
        })
    }
}

/// A decision for an observed session asked to be recorded at a level other than `shadow`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotPlaced {
    /// The level asked for.
    pub level: Level,
}

impl fmt::Display for NotPlaced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Hive did not place an observed session, so its decision is recorded in shadow and not at {:?}",
            self.level
        )
    }
}

impl std::error::Error for NotPlaced {}

/// Why no placement was found.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum NoPlacement {
    /// A retry after the last tier of its route's ladder, or after a tier that is not on it, or of
    /// a route that the policy does not have by that name and that project. The next step is a
    /// needs-you item.
    LadderDone {
        /// The name of the route the retry named.
        rule: RuleName,
        /// The project of the route the retry named, or `None` for a route of the installation's
        /// own.
        project: Option<ProjectId>,
    },
    /// No harness that the request may run in declares what it needs and has a dial of its tier.
    NoHarness {
        /// What the request needs.
        needs: Vec<Capability>,
        /// The tier.
        tier: Tier,
    },
    /// Even the tier that costs least, short of `max`, is beyond the budget, or a retry is.
    OverBudget,
    /// No node that is up has the workspace, the harness and, where accounts are listed, a
    /// profile of one of them.
    NoNode,
    /// Every account that could take the work is used up: the run waits for the first reset, or
    /// raises a needs-you item.
    UsedUp {
        /// When the first of them resets, of those whose reset is known. `None` where no reset is
        /// known, as for accounts that have nothing left of their window and no reported reset.
        until: Option<Timestamp>,
    },
}

impl fmt::Display for NoPlacement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LadderDone {
                rule,
                project: Some(project),
            } => write!(
                f,
                "the ladder of the route {rule} of the project {project} is climbed"
            ),
            Self::LadderDone {
                rule,
                project: None,
            } => write!(
                f,
                "the ladder of the route {rule} of the installation's own is climbed"
            ),
            Self::NoHarness { needs, tier } => {
                write!(
                    f,
                    "no harness has {needs:?} and a dial of the tier {tier:?}"
                )
            }
            Self::OverBudget => f.write_str("every tier is beyond the budget"),
            Self::NoNode => f.write_str("no node has the workspace, the harness and the profile"),
            Self::UsedUp { until: Some(until) } => {
                write!(f, "every account is used up until {until}")
            }
            Self::UsedUp { until: None } => {
                f.write_str("every account is used up, and no reset is known")
            }
        }
    }
}

impl std::error::Error for NoPlacement {}
