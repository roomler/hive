//! Enforcement: a placement that Hive applies, held to what no route overrides
//! (`docs/concepts/router.md`, Constraints the rules cannot override, and Three levels of control).
//!
//! [`place`] asks the router of the contract and holds its decision to what the contract does not
//! know:
//!
//! - **A pin** is never lowered by a budget. Where the budget would lower the tier that a pin gave,
//!   the work is refused, and the refusal names the pin and the budget, since the person has to
//!   change one of the two. A retry on the ladder of a pin is refused by the budget alone, as every
//!   retry is, since a lower tier would only fail again.
//! - **An allow list** of a project and of each project above it, up to the nearest seal, says which
//!   of the person's accounts the project may use ([`accounts`]). No other account is chosen, and a
//!   rotation does not keep one. Where a list or a seal restricts the accounts, no launch and no
//!   rotation is placed on an account that is not known, since nobody could hold it to the list. A
//!   worker is, since its session may not have reported its account yet, and the answer says so
//!   ([`OfLists::Unknown`]).
//! - **A file that does not read** has lost its list and its seal, and is never taken for one that
//!   lets every account through ([`Line::Unread`]). A launch and a rotation are refused with the
//!   problems of the file, also where it stands above a seal, since the budgets there are not known.
//!   A worker is placed, on the account that its session runs on already, and the answer says so
//!   ([`OfLists::Unread`]). The lists and the seals that read hold it all the same.
//! - **A seal** lets nothing of an account through from above: what a sealed project may use stands
//!   in its own file.
//! - **The budgets** of the runs, the projects and the account of the work ([`crate::budget`]).
//!   Where one is reached the work is refused, whatever its tier costs. Else the least that is left
//!   is the budget of the router's state, and the router lowers the tier, or refuses where none
//!   fits. An account is weighed once a decision names it, and never for a placement on another, so
//!   the tier of a placement is the one that the budgets of its own account leave it.
//! - **An account whose budget takes the work no more** is left out, and the next one that the
//!   project may use is asked, in the person's order. So the budget of one account refuses a
//!   launch or a rotation only where no other account is left to take it. A worker runs on the
//!   account of its parent's session and on no other.
//! - **The cache of a rotation** keeps its account where the router keeps it within the budgets of
//!   the runs and the projects, and the budget of that account leaves the same tier. Where it does
//!   not, the cache is lost, and the accounts are asked in the person's order as for a launch, the
//!   one of the session before in its place among them.
//!
//! No account is passed over in silence: the answer names each that was left out and why, one that
//! is used up with the time of its reset ([`LeftOut`]), and the budget that lowered a tier
//! ([`Placed::lowered`]). An account with no profile where the work can run is not one of the order
//! there, and is not named. A refusal names the budget that binds: with that one out of the way the
//! work is placed, or that one refuses it with no other beside it. The record of a decision
//! has no place for either yet, and its source of the account says no more than that the order gave
//! it, so until the event `placement.decided` gains them the caller tells the person of both.
//!
//! A session that the person started by hand is not placed ([`Refused::ByHand`]): it is recorded in
//! shadow and stays as it is.
//!
//! **What this does not hold.** A move from a subscription that is used up to another of the same
//! provider is asked of the person first, unless they set otherwise (`docs/concepts/account.md`,
//! Between subscriptions). Nothing here knows the provider's kind of an account or that setting, and
//! the router moves to the next account of the order without a question. So a caller that launches at
//! `enforce` asks that question itself, before it applies a placement on another account than the
//! work had, and the level `enforce` is not to be offered before one does.
//!
//! Nothing here reads a clock, a file or a store, and nothing is applied here: whoever launches the
//! session or rewrites the spawn applies the decision and records it at its level.

use hive_core::account::Account;
use hive_core::id::{AccountId, ProjectId};
use hive_core::name::RuleName;
use hive_core::placement::{
    AccountRef, AccountSource, Placement, PlacementFields, Tier, TierSource,
};
use hive_core::time::Timestamp;
use hive_registry::problem::Problem;
use hive_store::projections::cost::day::Zone;

use crate::budget::{Budget, Holding, Place, Spending, Standing, Work, binding, holding, left};
use crate::contract::{
    AccountState, Decision, For, Headroom, NoPlacement, Request, Router, State, Warm,
};
use crate::rules::order::Levels;
use crate::tiers::UNPRICED;

pub mod accounts;

use accounts::{Line, through};

/// A pin in force: a rule by its name and the project whose router's file declares it, or `None`
/// for a pin of the installation's own.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pin {
    /// The rule.
    pub rule: RuleName,
    /// The project that declares it.
    pub project: Option<ProjectId>,
}

/// The pins in force for a request, from the levels that its policy was made of.
pub fn pins(levels: &Levels) -> Vec<Pin> {
    core::iter::once(&levels.installation)
        .chain(levels.in_reach())
        .flat_map(|level| {
            level.rules.iter().filter(|rule| rule.pin).map(|rule| Pin {
                rule: rule.name.clone(),
                project: level.project,
            })
        })
        .collect()
}

/// What a placement is held to beside the constraints of the router.
#[derive(Clone, Copy)]
pub struct Limits<'a> {
    /// The pins in force ([`pins`]).
    pub pins: &'a [Pin],
    /// What the files of the project of the work and of the projects above it say.
    pub line: Line<'a>,
    /// The person's accounts, with their tags, in any order.
    pub accounts: &'a [Account],
    /// The budgets that the person set.
    pub budgets: &'a [Budget],
    /// The zone of the installation, whose days the budgets count by.
    pub zone: &'a Zone,
    /// What each place has spent.
    pub spending: &'a dyn Spending,
}

impl Limits<'_> {
    /// The account of the person's list that a placement names, or `None` where no list holds it.
    fn listed(&self, named: &AccountRef) -> Option<&Account> {
        self.accounts.iter().find(|listed| match named {
            AccountRef::Listed { account } => listed.id == *account,
            AccountRef::Fingerprint { fingerprint } => {
                listed.fingerprint.as_ref() == Some(fingerprint)
            }
        })
    }

    /// The id of an account that a placement names, whose budget is weighed: its own where it names
    /// one, whether the person's list still holds it or not, and the list's for a fingerprint.
    fn id(&self, named: &AccountRef) -> Option<AccountId> {
        match named {
            AccountRef::Listed { account } => Some(*account),
            AccountRef::Fingerprint { .. } => self.listed(named).map(|listed| listed.id),
        }
    }

    /// Whether the files that read let the project use an account that a placement names, or one that
    /// is not known, which they do where no list and no seal of theirs restricts its accounts.
    fn lets(&self, named: Option<&AccountRef>) -> bool {
        let account = named.and_then(|named| self.listed(named));
        through(account, self.line.steps())
    }

    /// The pin that gave a tier. A tier of a ladder has none: it is a retry's, which no budget
    /// lowers.
    fn pin(&self, source: &TierSource) -> Option<Pin> {
        let TierSource::Rule { rule, project } = source else {
            return None;
        };
        self.pins
            .iter()
            .find(|pin| &pin.rule == rule && pin.project == *project)
            .cloned()
    }
}

/// How a budget binds a piece of work: it lowers its tier, it refuses the work, or it leaves an
/// account out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bound {
    /// The budget, with what was spent. Of several it is the first that is reached, or else the one
    /// that leaves the least.
    pub standing: Standing,
    /// The pin that gave the tier, where a lower tier would have fitted what is left.
    pub pin: Option<Pin>,
    /// What would let the work through.
    pub cure: Cure,
}

/// What would let work through that a budget lowers, refuses or leaves an account out for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cure {
    /// More money in the budget: a higher cap, or the next day of a budget of a day.
    Cap,
    /// A price: the table has none for the model of the tier, so the tier costs more than every
    /// budget and no cap lets it through. The person gives the model a price.
    Price,
}

/// An account that a placement passed over: the one of the session before a rotation, whose cache
/// would have kept it, or one that stands before the account of the placement in the person's
/// order.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LeftOut {
    /// The account, or `None` for the one of a session before that is not known.
    pub account: Option<AccountRef>,
    /// Why.
    pub why: Why,
}

impl LeftOut {
    /// The budget that left it out, where one did.
    fn bound(&self) -> Option<&Bound> {
        match &self.why {
            Why::Budget(bound) => Some(bound),
            Why::NotAllowed | Why::UsedUp { .. } => None,
        }
    }

    /// Whether it was left out for itself, and not for the budget of a run or a project, which holds
    /// the work on every account.
    fn by_itself(&self) -> bool {
        self.bound()
            .is_none_or(|bound| matches!(bound.standing.budget.place, Place::Account(_)))
    }
}

/// Why an account was left out.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Why {
    /// The project may not use it, or nobody knows whether it may, since the account is not known.
    NotAllowed,
    /// Its budget takes the work no more, or, for the session before a rotation, not at the tier
    /// that the cache holds.
    Budget(Box<Bound>),
    /// It has no headroom left.
    UsedUp {
        /// When its window resets, or `None` where no reset is known.
        resets: Option<Timestamp>,
    },
}

/// Whether the lists and the seals of the line could be asked about the account of a placement.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OfLists {
    /// They were: they let the account through, or none of them restricts the accounts.
    Asked,
    /// Nobody knows: a list or a seal restricts the accounts, and the account of the session that
    /// hosts the worker is not known. The worker is placed all the same, since a refusal would stop
    /// work before its session has reported its account, and the caller tells the person.
    Unknown,
    /// Nobody knows: the file of the project, or of one above it, does not read. The worker is
    /// placed on the account that the session that hosts it runs on already, held to the lists that
    /// read and to the budgets that are known, and the caller tells the person which file it is.
    Unread,
}

/// A placement to apply, with what it was held to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Placed {
    /// The decision, which records itself at `advise` or `enforce`.
    pub decision: Decision,
    /// The budgets that were weighed: those of the runs and the projects, and those of the account
    /// that the decision names. One whose spend is not whole ([`crate::budget::Spent::is_whole`])
    /// is told to the person, and [`Holding::account`] and [`Holding::runs`] say where the budget of
    /// an account, or of a run above, could not be weighed.
    pub holding: Holding,
    /// The budget that lowered the tier, where one did.
    pub lowered: Option<Bound>,
    /// Each account that was passed over for the one that the decision names: the one of the session
    /// before, then those of the order that a budget left out, as they were asked, then those before
    /// it in the order that the project may not use or that are used up. A budget among them that is
    /// reached is one that the caller records and tells the person of, as it does for a refusal: the
    /// work goes on, on another account of theirs.
    pub left_out: Vec<LeftOut>,
    /// Whether the account could be held to the lists and the seals.
    pub lists: OfLists,
}

/// Why a piece of work is not placed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// A budget refuses it.
    Budget {
        /// The budget. Where it is an account's, no other account is left to take the work, and
        /// this is the budget of the first that was left out. Where it is a run's or a project's it
        /// takes the work on no account, or the cache of the session before is lost for it alone and
        /// no other account is left.
        bound: Box<Bound>,
        /// The tier that the rules gave the work.
        tier: Tier,
        /// What the router said of the accounts that no budget left out, where some are left and it
        /// placed the work on none of them. [`NoPlacement::UsedUp`] says when one of them resets.
        /// Where the budget is an account's, the work may be asked for again then as it stands.
        router: Option<NoPlacement>,
        /// Each account that was left out, in the order of [`Placed::left_out`], and none where the
        /// budget lost the cache of the session before, since no other account is asked then.
        left_out: Vec<LeftOut>,
    },
    /// No account that the project may use can take it: the person has listed accounts and the
    /// project may use none of them, no account is known and a list or a seal restricts what the
    /// project may use, or the session that hosts the worker runs on one that the project may not
    /// use.
    NoAccount {
        /// The account of the session that hosts the worker.
        parent: Option<AccountRef>,
    },
    /// The file of the project, or of one above it, does not read, so nobody knows which accounts
    /// the project may use. The person mends the file, and the work may be asked for again then.
    Unread {
        /// The problems of the file, which name it.
        problems: Vec<Problem>,
    },
    /// The person started the session by hand, so Hive does not place it.
    ByHand,
    /// The router places it nowhere, budget or none.
    NotPlaced {
        /// What the router said of the accounts that the project may use.
        why: NoPlacement,
        /// Each account that was left out, none of them for a budget, or none where what stands in
        /// the way stands there on every account.
        left_out: Vec<LeftOut>,
    },
}

/// The placement of a piece of work, held to `limits`, or why it is refused.
///
/// `state` is what the router knows, with every account of the person's order: the allow list is
/// applied here, and a budget of the state is not read, since the budgets of `limits` give it.
/// `work` names the runs and the projects of the request. Its accounts are not read, since an account
/// is weighed once a decision names it.
///
/// # Errors
///
/// [`Refused`] says what stands in the way. Where an account was left out for its budget and the
/// router places the work on none of those that are left, that budget is what stands in the way.
pub fn place<R: Router>(
    router: &R,
    request: &Request,
    state: &State<'_>,
    work: &Work<'_>,
    limits: &Limits<'_>,
) -> Result<Placed, Refused> {
    let question = Question {
        router,
        request,
        state,
        work,
        limits,
    };
    match (&request.for_, limits.line) {
        (For::Observed { .. }, _) => Err(Refused::ByHand),
        (For::Worker { placement, .. }, _) => question.worker(account_of(placement)),
        (For::Rotation { .. } | For::Launch, Line::Unread { problems, .. }) => {
            Err(Refused::Unread {
                problems: problems.to_vec(),
            })
        }
        (For::Rotation { placement, .. }, _) => question.rotation(account_of(placement)),
        (For::Launch, _) => question.in_order(question.tier()?, None, None),
    }
}

/// A request with all that its answer is held to.
struct Question<'a, R> {
    router: &'a R,
    request: &'a Request,
    state: &'a State<'a>,
    work: &'a Work<'a>,
    limits: &'a Limits<'a>,
}

/// What lost the cache that would have kept a rotation on the account of the session before.
struct Lost {
    /// That account, and what did it: the lists, the budget of that account, the budget of a run or
    /// a project, or that it is used up.
    left_out: LeftOut,
    /// Whether the cache would keep the session with that budget alone out of the way.
    alone: bool,
}

/// What the budgets leave of the tier that the rules gave.
enum Fit {
    /// All of it.
    Whole,
    /// A lower tier.
    Lowered(Bound),
    /// Nothing.
    Refused(Bound),
}

impl Fit {
    /// The budget that binds, where one does.
    fn bound(self) -> Option<Bound> {
        match self {
            Self::Whole => None,
            Self::Lowered(bound) | Self::Refused(bound) => Some(bound),
        }
    }
}

/// What one budget of the router's state makes of the tier that the rules gave.
enum Within {
    /// It fits.
    Whole,
    /// It is lowered.
    Lowered,
    /// It would be lowered, and a pin gave it.
    Pinned(Pin),
    /// Neither it nor a lower one fits.
    Over,
}

impl Within {
    /// Whether the work is placed within it.
    fn places(&self) -> bool {
        matches!(self, Self::Whole | Self::Lowered)
    }
}

impl<R: Router> Question<'_, R> {
    /// What the router says on some accounts, with a cache and within a budget.
    fn ask(
        &self,
        accounts: &[AccountState],
        warm: Option<&Warm>,
        budget: Option<u64>,
    ) -> Result<Decision, NoPlacement> {
        let mut state = *self.state;
        state.accounts = accounts;
        state.warm = warm;
        state.budget = budget;
        self.router.route(self.request, &state)
    }

    /// The tier that the rules give the work, asked with no account, or what stands in the way of
    /// the work on every account.
    fn tier(&self) -> Result<Tier, Refused> {
        match self.ask(&[], None, None) {
            Ok(decision) => Ok(decision.chosen().tier),
            Err(why) => Err(Refused::NotPlaced {
                why,
                left_out: Vec::new(),
            }),
        }
    }

    /// What a budget makes of the tier, asked with no account, since none changes it.
    fn within(&self, budget: u64) -> Within {
        let Ok(decision) = self.ask(&[], None, Some(budget)) else {
            return Within::Over;
        };
        let reason = &decision.chosen().reason;
        match (reason.downgraded_from, self.limits.pin(&reason.tier)) {
            (None, _) => Within::Whole,
            (Some(_), None) => Within::Lowered,
            (Some(_), Some(pin)) => Within::Pinned(pin),
        }
    }

    /// The budgets that hold the work, those of `account` among them where one is named, and what
    /// they leave of the tier.
    fn weigh(&self, account: Option<AccountId>) -> (Holding, Fit) {
        let (work, limits) = (self.work, self.limits);
        let work = Work {
            accounts: account.as_slice(),
            ..*work
        };
        let holding = holding(limits.budgets, &work, limits.zone, limits.spending);
        let fit = self.fit(&holding.standing);
        (holding, fit)
    }

    /// What some budgets leave of the tier.
    fn fit(&self, standing: &[Standing]) -> Fit {
        let cure = |cap_helps: bool| if cap_helps { Cure::Cap } else { Cure::Price };
        // Every price is less than this, so what it does not let through no cap does.
        let most = || self.within(UNPRICED - 1);
        if let Some(reached) = standing.iter().find(|one| one.reached()) {
            return Fit::Refused(Bound {
                standing: *reached,
                pin: None,
                cure: cure(most().places()),
            });
        }
        let Some(least) = binding(standing) else {
            return Fit::Whole;
        };
        let bound = |pin: Option<Pin>, cap_helps: bool| Bound {
            standing: *least,
            pin,
            cure: cure(cap_helps),
        };
        match self.within(least.left()) {
            Within::Whole => Fit::Whole,
            Within::Lowered => Fit::Lowered(bound(None, matches!(most(), Within::Whole))),
            Within::Pinned(pin) => Fit::Refused(bound(Some(pin), most().places())),
            Within::Over => Fit::Refused(bound(None, most().places())),
        }
    }

    /// The accounts of the person's order that the project may use.
    fn allowed(&self) -> Vec<AccountState> {
        let accounts = self.state.accounts.iter();
        let lets = |one: &&AccountState| self.limits.lets(Some(&listed(one.account)));
        accounts.filter(lets).cloned().collect()
    }

    /// The placement of a worker, which runs on the account of its parent's session.
    fn worker(&self, parent: Option<&AccountRef>) -> Result<Placed, Refused> {
        let lets = self.limits.lets(parent);
        if !lets && parent.is_some() {
            return Err(Refused::NoAccount {
                parent: parent.cloned(),
            });
        }
        let lists = match self.limits.line {
            Line::Unread { .. } => OfLists::Unread,
            Line::Read(_) if lets => OfLists::Asked,
            Line::Read(_) => OfLists::Unknown,
        };
        let tier = self.tier()?;
        let (holding, fit) = self.weigh(parent.and_then(|named| self.limits.id(named)));
        if let Fit::Refused(bound) = fit {
            return Err(Refused::Budget {
                bound: Box::new(bound),
                tier,
                router: None,
                left_out: Vec::new(),
            });
        }
        match self.ask(self.state.accounts, None, left(&holding.standing)) {
            Ok(decision) => Ok(Placed {
                decision,
                holding,
                lowered: fit.bound(),
                left_out: Vec::new(),
                lists,
            }),
            Err(why) => Err(Refused::NotPlaced {
                why,
                left_out: Vec::new(),
            }),
        }
    }

    /// The placement of a rotation of a session that ran on `before`: on that account where the
    /// cache keeps it and its budgets leave the tier, and else as [`Self::in_order`] says.
    fn rotation(&self, before: Option<&AccountRef>) -> Result<Placed, Refused> {
        let tier = self.tier()?;
        let id = before.and_then(|named| self.limits.id(named));
        match self.kept(before, id) {
            Ok(placed) => Ok(placed),
            Err(lost) => self.in_order(tier, id, lost),
        }
    }

    /// The placement of a rotation on the account of the session before, whose id is `id`, where the
    /// cache keeps it. Else what lost the cache, where there was one to lose.
    fn kept(
        &self,
        before: Option<&AccountRef>,
        id: Option<AccountId>,
    ) -> Result<Placed, Option<Lost>> {
        let open = self.allowed();
        // The budgets of the runs and the projects hold the work on every account, so the account of
        // the session before is weighed only where they leave the cache.
        let (shared, of_shared) = self.weigh(None);
        let takes = !matches!(of_shared, Fit::Refused(_));
        let within = takes && self.keeps(&open, &shared.standing).is_some();
        let lost = |why: Why, alone: bool| Lost {
            left_out: LeftOut {
                account: before.cloned(),
                why,
            },
            alone,
        };
        if !within && self.keeps(&open, &[]).is_none() {
            // A cache that would keep the session were its account not used up is lost for that.
            let one = open.iter().find(|one| Some(one.account) == id);
            let used_up = one.and_then(|one| self.reset(one)).filter(|(_, back)| {
                let is_back = |one: &AccountState| one.account == back.account;
                let accounts = open.iter().map(|one| if is_back(one) { back } else { one });
                let accounts: Vec<AccountState> = accounts.cloned().collect();
                takes && self.keeps(&accounts, &shared.standing).is_some()
            });
            return Err(used_up.map(|(resets, _)| lost(Why::UsedUp { resets }, false)));
        }
        if !self.limits.lets(before) {
            return Err(Some(lost(Why::NotAllowed, false)));
        }
        let (holding, fit) = self.weigh(id);
        let bound = if within {
            if !matches!(fit, Fit::Refused(_))
                && let Some(decision) = self.keeps(&open, &holding.standing)
            {
                return Ok(Placed {
                    decision,
                    holding,
                    lowered: fit.bound(),
                    left_out: Vec::new(),
                    lists: OfLists::Asked,
                });
            }
            fit.bound()
        } else {
            of_shared.bound()
        };
        Err(bound.map(|bound| {
            let mut others = holding.standing;
            others.retain(|one| *one != bound.standing);
            let alone = !matches!(self.fit(&others), Fit::Refused(_))
                && self.keeps(&open, &others).is_some();
            lost(Why::Budget(Box::new(bound)), alone)
        }))
    }

    /// What the router says of a rotation on some accounts, within what some budgets leave, where
    /// the cache keeps it on the account of the session before.
    fn keeps(&self, accounts: &[AccountState], standing: &[Standing]) -> Option<Decision> {
        let decision = self.ask(accounts, self.state.warm, left(standing)).ok()?;
        let source = &decision.chosen().reason.account;
        matches!(source, Some(AccountSource::Kept {})).then_some(decision)
    }

    /// An account that is used up now: when it resets, where that is known, and the account as it
    /// stands after its reset. `None` where it has headroom.
    fn reset(&self, one: &AccountState) -> Option<(Option<Timestamp>, AccountState)> {
        if one.headroom.left_at(self.state.now) {
            return None;
        }
        let resets = match one.headroom {
            Headroom::UsedUp { until } => Some(until),
            Headroom::Left(_) => None,
        };
        let mut back = one.clone();
        back.headroom = Headroom::UsedUp {
            until: self.state.now,
        };
        Some((resets, back))
    }

    /// The placement on the first account of the person's order whose budgets take the work. A
    /// rotation names the account of the session `before`, and what `lost` the cache that would have
    /// kept it there.
    fn in_order(
        &self,
        tier: Tier,
        before: Option<AccountId>,
        lost: Option<Lost>,
    ) -> Result<Placed, Refused> {
        let mut open = self.allowed();
        // A decision that names no account, as the router's is where no order is known, is none that
        // a list or a seal lets through.
        let known = !self.state.accounts.is_empty() || !self.limits.lets(None);
        // The budget that lost the cache, and whether it did so alone.
        let lost_to = lost.as_ref().and_then(|lost| {
            let bound = lost.left_out.bound()?.clone();
            Some((Box::new(bound), lost.alone))
        });
        let mut left_out: Vec<LeftOut> = lost
            .map(|lost| lost.left_out)
            .into_iter()
            .filter(LeftOut::by_itself)
            .collect();
        if let (_, Fit::Refused(bound)) = self.weigh(None)
            && !(known && open.is_empty() && lost_to.is_none())
        {
            // Within that budget the cache would have kept the session, where one was lost to it, and
            // else the router would have been asked for an account.
            let (router, left_out) = match lost_to {
                Some(_) => (None, left_out),
                None => (
                    self.ask(&open, None, None).err(),
                    self.passed(left_out, None),
                ),
            };
            return Err(Refused::Budget {
                bound: Box::new(bound),
                tier,
                router,
                left_out,
            });
        }
        // The budget of the first account that its own budget left out.
        let mut first: Option<Box<Bound>> = None;
        let why = loop {
            if known && open.is_empty() {
                break None;
            }
            let named = match self.ask(&open, None, None) {
                Ok(decision) => self.id_of(&decision),
                Err(why) => break Some(why),
            };
            // A rotation with no order goes on with the account of the session before, as far as
            // anyone knows, so that is the one whose budget is weighed.
            let weighed = named.or(before);
            let (holding, fit) = self.weigh(weighed);
            if let Fit::Refused(bound) = fit {
                let bound = Box::new(bound);
                first.get_or_insert(bound.clone());
                if !left_out.iter().any(|one| self.is(one, weighed)) {
                    left_out.push(LeftOut {
                        account: weighed.map(listed),
                        why: Why::Budget(bound),
                    });
                }
                let asked = open.len();
                open.retain(|one| Some(one.account) != named);
                if open.len() == asked {
                    break None;
                }
                continue;
            }
            match self.ask(&open, None, left(&holding.standing)) {
                Ok(decision) => {
                    return Ok(Placed {
                        decision,
                        holding,
                        lowered: fit.bound(),
                        left_out: self.passed(left_out, weighed),
                        lists: OfLists::Asked,
                    });
                }
                Err(why) => break Some(why),
            }
        };
        let left_out = self.passed(left_out, None);
        // The budget that lost the cache stands in the way where it did so alone, and where no other
        // budget does.
        let named = match lost_to {
            Some((bound, true)) => Some(bound),
            lost_to => first.or(lost_to.map(|(bound, _)| bound)),
        };
        Err(match (named, why) {
            (Some(bound), router) => Refused::Budget {
                bound,
                tier,
                router,
                left_out,
            },
            (None, Some(why)) => Refused::NotPlaced { why, left_out },
            (None, None) => Refused::NoAccount { parent: None },
        })
    }

    /// The accounts that were left out before `chosen` was taken, or before the work was refused
    /// where none was: those that were left out so far, then those of the order that the project may
    /// not use or that are used up. The account of the session before is no longer one of them where
    /// it is taken in its place in the order, with its cache lost.
    fn passed(&self, mut left_out: Vec<LeftOut>, chosen: Option<AccountId>) -> Vec<LeftOut> {
        left_out.retain(|one| chosen.is_none() || !self.is(one, chosen));
        let order = self.state.accounts.iter();
        for one in order.take_while(|one| Some(one.account) != chosen) {
            let account = listed(one.account);
            let why = if left_out.iter().any(|out| self.is(out, Some(one.account))) {
                None
            } else if !self.limits.lets(Some(&account)) {
                Some(Why::NotAllowed)
            } else {
                // One that the router would not take after its reset either has no profile there.
                self.reset(one).and_then(|(resets, back)| {
                    let takes = self.ask(&[back], None, None).is_ok();
                    takes.then_some(Why::UsedUp { resets })
                })
            };
            left_out.extend(why.map(|why| LeftOut {
                account: Some(account),
                why,
            }));
        }
        left_out
    }

    /// Whether an account that was left out is the one of an id.
    fn is(&self, one: &LeftOut, id: Option<AccountId>) -> bool {
        let named = one.account.as_ref();
        named.and_then(|named| self.limits.id(named)) == id
    }

    /// The id of the account that a decision names.
    fn id_of(&self, decision: &Decision) -> Option<AccountId> {
        let named = decision.chosen().account.as_ref();
        named.and_then(|named| self.limits.id(named))
    }
}

/// An account of the person's list, as a placement names it.
fn listed(account: AccountId) -> AccountRef {
    AccountRef::Listed { account }
}

/// The account that a placement names.
fn account_of(placement: &Placement) -> Option<&AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.as_ref()
        }
    }
}

#[cfg(test)]
mod tests;
