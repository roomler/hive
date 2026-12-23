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
//!   ([`OfLists::Unread`]). The lists and the seals of the projects below that file hold it all the
//!   same, and no list above it does: that file may seal its project, and nobody can read whether it
//!   does.
//! - **A seal** lets nothing of an account through from above: what a sealed project may use stands
//!   in its own file.
//! - **The budgets** of the runs, the projects and the account of the work ([`crate::budget`]).
//!   Where one is reached the work is refused, whatever its tier costs, and also where the router
//!   has no tier for it: that budget is named, and what the router said beside it. A worker is refused
//!   so also where its project may not use the account that it would run on. Else the least
//!   that is left is the budget of the router's state, and the router lowers the tier, or refuses
//!   where none fits. An account is weighed once a decision names it, and never for a placement on another, so
//!   the tier of a placement is the one that the budgets of its own account leave it.
//! - **An account whose budget takes the work no more** is left out, and the next one that the
//!   project may use is asked, in the person's order. So the budget of one account refuses a
//!   launch or a rotation only where no other account is left to take it. A worker runs on the
//!   account of its parent's session and on no other.
//! - **What is held** for work that was placed and has not spent yet (`crate::budget`, what is held)
//!   counts as what is spent where a tier is lowered and where a launch goes on to the next account,
//!   and the answer says so of each ([`Cure::Wait`]). By itself it refuses nothing for good. Where
//!   the work would be placed were nothing held the refusal is [`Refused::Held`], and the same work
//!   may be asked for again. Else the refusal is the one that the work gets with nothing held, and
//!   its budgets say what is held of them all the same ([`Standing::held`]).
//! - **The cache of a rotation** keeps its account where the router keeps it within the budgets of
//!   the runs and the projects, and the budget of that account leaves the same tier. Where it does
//!   not, the cache is lost, and the accounts are asked in the person's order as for a launch, the
//!   one of the session before in its place among them. What is held is gone in a while and moves no
//!   session off a warm cache: a rotation that would keep its cache were nothing held is asked
//!   again. It goes on with the model of the session before, so it is weighed at the price of that
//!   model, which is what it holds, and not at the one that the dial of its tier has: no work is
//!   placed with less left than it holds.
//!
//! No account is passed over in silence: the answer names each that was left out and why, one that
//! is used up with the time of its reset ([`LeftOut`]), and the budget that lowered a tier
//! ([`Placed::lowered`]). An account with no profile where the work can run is not one of the order
//! there, and is not named. A refusal names the budget that binds: with that one out of the way the
//! work is placed, or that one refuses it with no other beside it. The event `placement.decided` has a
//! place for both in its second version ([`hive_core::event::placement::Decided::limits`]), so the
//! caller records them with the decision, and `hive why` shows them.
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
use hive_core::cost::{MAX_EXACT, Money};
use hive_core::id::{AccountId, ProjectId};
use hive_core::name::RuleName;
use hive_core::placement::{
    AccountRef, AccountSource, DialSetting, Placement, PlacementFields, Tier, TierSource,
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
pub mod files;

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
    /// What the files of the project of the work and of the projects above it say ([`files::limited`]).
    pub line: Line<'a>,
    /// The person's accounts, with their tags, in any order.
    pub accounts: &'a [Account],
    /// The budgets that the person set.
    pub budgets: &'a [Budget],
    /// The zone of the installation, whose days the budgets count by.
    pub zone: &'a Zone,
    /// What each place has spent, and what is held of it.
    pub spending: &'a dyn Spending,
    /// What a model costs, as [`crate::tiers::cost_of`] says at the time of the decision and as the
    /// dials of the router's policy have it. A model with no price costs what the dearest of its family
    /// does ([`crate::budget::weigh::price_of`]), and so does a short name of which nobody can say what
    /// model it gives. It is [`UNPRICED`] where nobody knows the family or no model of it has a price.
    pub price: &'a dyn Fn(&DialSetting) -> u64,
}

impl Limits<'_> {
    /// The account of the person's list that a placement names, or `None` where no list holds it.
    pub fn listed(&self, named: &AccountRef) -> Option<&Account> {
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

    /// Whether the account of a worker, which its session runs on, could be held to the lists and the
    /// seals.
    pub fn lists(&self, parent: Option<&AccountRef>) -> OfLists {
        match self.line {
            Line::Unread { .. } => OfLists::Unread,
            Line::Read(_) if parent.is_some() || self.lets(None) => OfLists::Asked,
            Line::Read(_) => OfLists::Unknown,
        }
    }

    /// Whether the files that read let the project use an account that a placement names, or one that
    /// is not known, which they do where no list and no seal of theirs restricts its accounts.
    fn lets(&self, named: Option<&AccountRef>) -> bool {
        let account = named.and_then(|named| self.listed(named));
        through(account, self.line.steps())
    }

    /// Whether a list or a seal of the files that read rules out the account of a worker, which its
    /// session runs on. One that is not known is ruled out by none, and [`Self::lists`] says that nobody
    /// could ask. A caller asks it itself for a worker whose routes nobody knows, since [`place`] is
    /// not asked without a router.
    pub fn rules_out(&self, parent: Option<&AccountRef>) -> bool {
        parent.is_some() && !self.lets(parent)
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
    /// The budget, with what was spent and what is held. Of several it is the first that is reached,
    /// or else the one of which the least is unspent. Where what is held decides it is the one that
    /// leaves the least.
    pub standing: Standing,
    /// The pin that gave the tier, where a lower tier would have fitted what is left.
    pub pin: Option<Pin>,
    /// What would let the work through.
    pub cure: Cure,
}

impl Bound {
    /// Since when the budget holds what binds the work, where it binds it by what is held alone.
    fn waits(&self) -> Option<Timestamp> {
        let held = self.standing.held.filter(|_| self.cure == Cure::Wait);
        held.map(|held| held.since)
    }
}

/// What would let work through that a budget lowers, refuses or leaves an account out for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cure {
    /// More money in the budget: a higher cap, or the next day of a budget of a day. Of a budget that
    /// lost a warm cache it is what would have kept the session there.
    Cap,
    /// A price: the table has none for the model of the tier, so the tier costs more than every
    /// budget and no cap lets it through. The person gives the model a price.
    Price,
    /// Time: what is spent would let the work through, and what is held for other work does not.
    /// The person changes nothing.
    Wait,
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
    /// placed on the account that the session that hosts it runs on already, held to the lists of the
    /// projects below that file, to none above it, and to the budgets that are known. The caller tells
    /// the person which file it is.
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
    /// The budgets that lowered the tier, none where none did: the one that lowers it by what is
    /// spent, then the one that lowers it, or lowers it further, by what is held alone
    /// ([`Cure::Wait`]).
    pub lowered: Vec<Bound>,
    /// Each account that was passed over for the one that the decision names: the one of the session
    /// before, then those of the order that a budget left out, as they were asked, then those before
    /// it in the order that the project may not use or that are used up. A budget among them that is
    /// reached is one that the caller records and tells the person of, as it does for a refusal: the
    /// work goes on, on another account of theirs.
    pub left_out: Vec<LeftOut>,
    /// The budget that lost the cache of the session before a rotation, where one did: that of its
    /// account, of a run or of a project. The work starts anew then, and it need not leave the
    /// account or the tier for that, since the model that the cache keeps may cost more than the one
    /// that the dial of its tier has. So it is told where neither of the two above names it.
    pub lost: Option<Bound>,
    /// Whether the account could be held to the lists and the seals.
    pub lists: OfLists,
    /// What each budget that holds the work holds for it until it spends: the price of the model
    /// that the decision names, which is the model of the session before where a rotation keeps it.
    /// `None` where the price table has none for that model: no amount is known to be held then, so
    /// the caller holds nothing, and the requests of the work count as ones of unknown cost.
    ///
    /// It is what the caller holds at `enforce`. Work at `advise` may start on another model than
    /// the decided one, and the caller holds the price of the model that it really starts on
    /// ([`Limits::price`]).
    pub hold: Option<Money>,
}

/// Why a piece of work is not placed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// A budget refuses it.
    Budget {
        /// The budget. Where it is an account's, no other account is left to take the work, and
        /// this is the budget of the first that was left out. Where it is a run's or a project's it
        /// takes the work on no account, or the cache of the session before is lost for it alone and
        /// no other account is left. Where a project file gives it, [`files::of_cap`] names the file.
        bound: Box<Bound>,
        /// The tier that the rules gave the work, or the one that failed where a retry has no other.
        tier: Tier,
        /// What the router said of the accounts that no budget left out, where some are left and it
        /// placed the work on none of them, or why it has no tier for the work at all. [`NoPlacement::UsedUp`] says when one of them resets.
        /// Where the budget is an account's, the work may be asked for again then as it stands.
        router: Option<NoPlacement>,
        /// Each account that was left out, in the order of [`Placed::left_out`], and none where the
        /// budget lost the cache of the session before, since no other account is asked then.
        left_out: Vec<LeftOut>,
    },
    /// What is held for other work refuses it, and it would be placed were nothing held. No budget
    /// is reached and nobody has to change one, so nothing is recorded, and the same work is asked
    /// for again in a while.
    Held {
        /// The budget: the first that refuses the work, or an account, by what is held and whose hold
        /// binds: with that hold gone the work is placed. Where no single one is so, it is the first
        /// that holds the work back, by itself or together with others.
        bound: Box<Bound>,
        /// When the oldest of what it holds was taken. No hold counts for longer than
        /// [`crate::budget::HELD_FOR`], so a caller that still gets this answer for work that it
        /// first asked for longer ago than that tells the person that the budget is always taken.
        since: Timestamp,
        /// The tier that the rules gave the work.
        tier: Tier,
        /// Each account that was left out, in the order of [`Placed::left_out`].
        left_out: Vec<LeftOut>,
    },
    /// No account that the project may use can take it: the person has listed accounts and the
    /// project may use none of them, no account is known and a list or a seal restricts what the
    /// project may use, or the session that hosts the worker runs on one that the project may not
    /// use. [`files::of_list`] names the file that rules an account out. A worker that a reached budget
    /// holds is refused by that budget ([`Self::Budget`]), and never so.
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
    /// The router places it nowhere, budget or none. Where it has no tier for the work and a budget
    /// is reached that holds the work wherever it runs, the refusal is that budget's
    /// ([`Self::Budget`]), with the same words of the router.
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
/// **One after the other.** The caller asks and takes the hold of what is placed
/// ([`Placed::hold`]) in one step, under one lock, before the next piece of work is asked for. Two
/// that are asked for side by side are weighed against the same money, and both are placed where it
/// is enough for one.
///
/// A hold is not kept for work that waits for a person. Work that was placed and then waits for
/// their yes, for longer than [`crate::budget::HELD_FOR`] as it may, is asked for again once the yes
/// is there, and its hold is taken then.
///
/// # Errors
///
/// [`Refused`] says what stands in the way. Where an account was left out for its budget and the
/// router places the work on none of those that are left, that budget is what stands in the way. A
/// refusal beside what is held is the one that the work gets with nothing held, or
/// [`Refused::Held`] where it is placed then.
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
        holds: Holds::All,
    };
    let refused = match question.answer() {
        Err(refused) => refused,
        placed => return placed,
    };
    let alone = question.with(Holds::None);
    match alone.answer() {
        Err(refused) => Err(alone.mended(refused)),
        Ok(_) => Err(question.held(refused)),
    }
}

/// What holds a worker whose session runs on the account `parent`: the budgets of its runs, of its
/// projects and of that account, as [`place`] weighs them. A caller asks for it where a worker starts
/// on a model that no rule chose, so that it is weighed with [`over`].
pub fn of_worker(work: &Work<'_>, limits: &Limits<'_>, parent: Option<&AccountRef>) -> Holding {
    holds(work, limits, parent.and_then(|named| limits.id(named)))
}

/// The budgets that hold a piece of work, those of `account` among them where one is named.
fn holds(work: &Work<'_>, limits: &Limits<'_>, account: Option<AccountId>) -> Holding {
    let work = Work {
        accounts: account.as_slice(),
        ..*work
    };
    holding(limits.budgets, &work, limits.zone, limits.spending)
}

/// The tier of work that the router places nowhere: the one that the rules gave it, or the one that
/// failed before a retry that has none left. `None` where no node takes the work, of which the
/// router does not say the tier: nothing of it starts anywhere, and a worker, which keeps the node of
/// its parent, is never told so.
pub fn tier_of(request: &Request, why: &NoPlacement) -> Option<Tier> {
    match why {
        NoPlacement::NoHarness { tier, .. } => Some(*tier),
        NoPlacement::LadderDone { .. } => request.retry.as_ref().map(|retry| retry.failed),
        NoPlacement::OverBudget | NoPlacement::NoNode | NoPlacement::UsedUp { .. } => None,
    }
}

/// The budget that leaves too little for a price: for work that starts on a model that no rule
/// chose, as a worker whose call cannot name the model of its tier, so that no tier can be lowered
/// for it. The one that leaves the least of what is spent comes first, then the one that leaves the
/// least beside what is held. `None` where each leaves enough, and where no budget holds the work.
pub fn over(standing: &[Standing], price: u64) -> Option<Bound> {
    let bound = |standing: &Standing, cure: Cure| Bound {
        standing: *standing,
        pin: None,
        cure,
    };
    let spent = standing.iter().min_by_key(|one| one.unspent())?;
    if spent.reached() || price > spent.unspent() {
        let cure = if price < UNPRICED {
            Cure::Cap
        } else {
            Cure::Price
        };
        return Some(bound(spent, cure));
    }
    let least = binding(standing)?;
    (price > least.left()).then(|| bound(least, Cure::Wait))
}

/// A request with all that its answer is held to.
struct Question<'a, R> {
    router: &'a R,
    request: &'a Request,
    state: &'a State<'a>,
    work: &'a Work<'a>,
    limits: &'a Limits<'a>,
    /// Whose holds count. The standings say what is held all the same, so an answer with nothing held
    /// tells it too.
    holds: Holds,
}

/// The places whose holds count in an answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
    /// Each.
    All,
    /// None, so what is spent alone decides.
    None,
    /// Each but this one.
    But(Place),
}

impl Holds {
    /// Whether the holds of a place count.
    fn count(self, of: Place) -> bool {
        match self {
            Self::All => true,
            Self::None => false,
            Self::But(place) => place != of,
        }
    }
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
    /// A lower tier, for these budgets ([`Placed::lowered`]).
    Lowered(Vec<Bound>),
    /// Nothing.
    Refused(Bound),
}

impl Fit {
    /// The budgets that bind.
    fn bounds(self) -> Vec<Bound> {
        match self {
            Self::Whole => Vec::new(),
            Self::Lowered(bounds) => bounds,
            Self::Refused(bound) => vec![bound],
        }
    }
}

/// What one budget of the router's state makes of the tier that the rules gave.
#[derive(PartialEq, Eq)]
enum Within {
    /// It fits.
    Whole,
    /// It is lowered to this one.
    Lowered(Tier),
    /// It would be lowered, and a pin gave it.
    Pinned(Pin),
    /// Neither it nor a lower one fits.
    Over,
}

impl Within {
    /// Whether the work is placed within it.
    fn places(&self) -> bool {
        matches!(self, Self::Whole | Self::Lowered(_))
    }
}

impl<R: Router> Question<'_, R> {
    /// The same question where the holds of these places count.
    fn with(&self, holds: Holds) -> Self {
        Self { holds, ..*self }
    }

    /// The refusal of work that is placed with nothing held. It names the first budget with whose hold
    /// gone the work is placed, or the first that holds it back where no single one does: that is the
    /// one of a run or a project where one refuses the work, which its hold alone does.
    fn held(&self, refused: Refused) -> Refused {
        let Refused::Budget {
            bound,
            tier,
            left_out,
            router,
        } = refused
        else {
            return refused;
        };
        let bounds = core::iter::once(&*bound).chain(left_out.iter().filter_map(LeftOut::bound));
        let waits: Vec<(&Bound, Timestamp)> = bounds
            .filter_map(|bound| Some((bound, bound.waits()?)))
            .collect();
        let binds = waits.iter().find(|(bound, _)| {
            let gone = Holds::But(bound.standing.budget.place);
            self.with(gone).answer().is_ok()
        });
        match binds.or(waits.first()).copied() {
            Some((bound, since)) => Refused::Held {
                bound: Box::new(bound.clone()),
                since,
                tier,
                left_out,
            },
            None => Refused::Budget {
                bound,
                tier,
                left_out,
                router,
            },
        }
    }

    /// The answer, with what is held counted or not.
    fn answer(&self) -> Result<Placed, Refused> {
        match (&self.request.for_, self.limits.line) {
            (For::Observed { .. }, _) => Err(Refused::ByHand),
            (For::Worker { placement, .. }, _) => self.worker(account_of(placement)),
            (For::Rotation { .. } | For::Launch, Line::Unread { problems, .. }) => {
                Err(Refused::Unread {
                    problems: problems.to_vec(),
                })
            }
            (For::Rotation { placement, .. }, _) => self.rotation(account_of(placement)),
            (For::Launch, _) => self.in_order(self.tier(None)?, None, None),
        }
    }

    /// A placement, with what is held for it.
    fn placed(
        &self,
        decision: Decision,
        holding: Holding,
        lowered: Vec<Bound>,
        left_out: Vec<LeftOut>,
    ) -> Placed {
        let price = (self.limits.price)(&decision.chosen().model);
        Placed {
            decision,
            holding,
            lowered,
            left_out,
            lost: None,
            lists: OfLists::Asked,
            hold: Money::from_micros(price).ok(),
        }
    }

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
    /// the work on every account. A budget that is reached stands there before the router does: it
    /// refuses any work, and a caller that lets work go on where the router places it nowhere, as a
    /// worker's does, would pass it by. It is one of those that hold the work wherever it runs, or of
    /// `account`, where the work runs on that one alone.
    fn tier(&self, account: Option<AccountId>) -> Result<Tier, Refused> {
        let why = match self.ask(&[], None, None) {
            Ok(decision) => return Ok(decision.chosen().tier),
            Err(why) => why,
        };
        let mut standing = self.holding(account).standing.into_iter();
        Err(
            match (
                standing.find(Standing::reached),
                tier_of(self.request, &why),
            ) {
                (Some(standing), Some(tier)) => Refused::Budget {
                    bound: Box::new(Bound {
                        standing,
                        pin: None,
                        // More money mends the budget, and what the router said stands beside it.
                        cure: Cure::Cap,
                    }),
                    tier,
                    router: Some(why),
                    left_out: Vec::new(),
                },
                _ => Refused::NotPlaced {
                    why,
                    left_out: Vec::new(),
                },
            },
        )
    }

    /// What a budget makes of the tier, asked with no account, since none changes it.
    fn within(&self, budget: u64) -> Within {
        let Ok(decision) = self.ask(&[], None, Some(budget)) else {
            return Within::Over;
        };
        let reason = &decision.chosen().reason;
        match (reason.downgraded_from, self.limits.pin(&reason.tier)) {
            (None, _) => Within::Whole,
            (Some(_), None) => Within::Lowered(decision.chosen().tier),
            (Some(_), Some(pin)) => Within::Pinned(pin),
        }
    }

    /// The budgets that hold the work, those of `account` among them where one is named, and what
    /// they leave of the tier.
    fn weigh(&self, account: Option<AccountId>) -> (Holding, Fit) {
        let holding = self.holding(account);
        let fit = self.fit(&holding.standing);
        (holding, fit)
    }

    /// The budgets that hold the work, those of `account` among them where one is named.
    fn holding(&self, account: Option<AccountId>) -> Holding {
        holds(self.work, self.limits, account)
    }

    /// A refusal with what mends its budget. A budget says so of the tier that the rules give, as for a
    /// launch, and a session whose cache it lost may need a price all the same. So it is asked: where
    /// that budget refuses the work with the highest cap too, it is a price, and where it is placed
    /// then, it is a cap.
    fn mended(&self, mut refused: Refused) -> Refused {
        let Refused::Budget {
            bound, left_out, ..
        } = &mut refused
        else {
            return refused;
        };
        let of = bound.standing;
        let highest = Budget {
            cap: Money::from_micros(MAX_EXACT).unwrap_or(of.budget.cap),
            ..of.budget
        };
        // Two caps of one place are raised together, as two checkouts of a project give one each.
        let is_of_it = |one: &Budget| one.place == of.budget.place;
        let raise = |one: &Budget| if is_of_it(one) { highest } else { *one };
        let budgets: Vec<Budget> = self.limits.budgets.iter().map(raise).collect();
        let limits = Limits {
            budgets: &budgets,
            ..*self.limits
        };
        let raised = Question {
            limits: &limits,
            ..*self
        };
        let cure = match raised.answer() {
            Ok(_) => Cure::Cap,
            Err(Refused::Budget { bound, .. }) if bound.standing.budget == highest => Cure::Price,
            Err(_) => bound.cure,
        };
        bound.cure = cure;
        for one in left_out {
            if let Why::Budget(bound) = &mut one.why
                && bound.standing == of
            {
                bound.cure = cure;
            }
        }
        refused
    }

    /// Some budgets with the holds that count, and no other.
    fn counted(&self, standing: &[Standing]) -> Vec<Standing> {
        let counted = standing.iter().map(|one| Standing {
            held: one.held.filter(|_| self.holds.count(one.budget.place)),
            ..*one
        });
        counted.collect()
    }

    /// The least that some budgets leave.
    fn left(&self, standing: &[Standing]) -> Option<u64> {
        left(&self.counted(standing))
    }

    /// The budget that leaves the least beside the holds that count.
    fn least<'s>(&self, standing: &'s [Standing]) -> Option<&'s Standing> {
        let counted = self.counted(standing);
        let least = binding(&counted)?;
        standing.iter().find(|one| one.budget == least.budget)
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
        let unspent = standing.iter().min_by_key(|one| one.unspent());
        let (Some(unspent), Some(least)) = (unspent, self.least(standing)) else {
            return Fit::Whole;
        };
        let bound = |standing: &Standing, pin: Option<Pin>, cure: Cure| Bound {
            standing: *standing,
            pin,
            cure,
        };
        let spent = self.within(unspent.unspent());
        let mut lowered = match &spent {
            Within::Whole => Vec::new(),
            Within::Lowered(_) => vec![bound(unspent, None, cure(most() == Within::Whole))],
            Within::Pinned(pin) => {
                return Fit::Refused(bound(unspent, Some(pin.clone()), cure(most().places())));
            }
            Within::Over => return Fit::Refused(bound(unspent, None, cure(most().places()))),
        };
        // What is spent places the work, so what is held alone decides where the answer is another.
        match self
            .left(standing)
            .map_or(Within::Whole, |left| self.within(left))
        {
            Within::Pinned(pin) => return Fit::Refused(bound(least, Some(pin), Cure::Wait)),
            Within::Over => return Fit::Refused(bound(least, None, Cure::Wait)),
            left if left != spent => lowered.push(bound(least, None, Cure::Wait)),
            _ => {}
        }
        if lowered.is_empty() {
            Fit::Whole
        } else {
            Fit::Lowered(lowered)
        }
    }

    /// The accounts of the person's order that the project may use.
    fn allowed(&self) -> Vec<AccountState> {
        let accounts = self.state.accounts.iter();
        let lets = |one: &&AccountState| self.limits.lets(Some(&listed(one.account)));
        accounts.filter(lets).cloned().collect()
    }

    /// The placement of a worker, which runs on the account of its parent's session. A reached budget
    /// refuses it before the lists do: a caller that lets a worker go on where its project may not use
    /// that account, as one at `advise` does, would else pass the cap by.
    fn worker(&self, parent: Option<&AccountRef>) -> Result<Placed, Refused> {
        let answer = self.beside(parent);
        let is_reached =
            matches!(&answer, Err(Refused::Budget { bound, .. }) if bound.standing.reached());
        if self.limits.rules_out(parent) && !is_reached {
            return Err(Refused::NoAccount {
                parent: parent.cloned(),
            });
        }
        answer
    }

    /// The placement of a worker on the account of its parent's session, whether its project may use
    /// that account or not.
    fn beside(&self, parent: Option<&AccountRef>) -> Result<Placed, Refused> {
        let lists = self.limits.lists(parent);
        let account = parent.and_then(|named| self.limits.id(named));
        let tier = self.tier(account)?;
        let (holding, fit) = self.weigh(account);
        if let Fit::Refused(bound) = fit {
            return Err(Refused::Budget {
                bound: Box::new(bound),
                tier,
                router: None,
                left_out: Vec::new(),
            });
        }
        match self.ask(self.state.accounts, None, self.left(&holding.standing)) {
            Ok(decision) => Ok(Placed {
                lists,
                ..self.placed(decision, holding, fit.bounds(), Vec::new())
            }),
            Err(why) => Err(Refused::NotPlaced {
                why,
                left_out: Vec::new(),
            }),
        }
    }

    /// The placement of a rotation of a session that ran on `before`: on that account where the
    /// cache keeps it and its budgets leave the tier, and else as [`Self::in_order`] says. One that
    /// would keep its cache were nothing held is asked again.
    fn rotation(&self, before: Option<&AccountRef>) -> Result<Placed, Refused> {
        let tier = self.tier(None)?;
        let id = before.and_then(|named| self.limits.id(named));
        let mut lost = match self.kept(before, id) {
            Ok(placed) => return Ok(placed),
            Err(lost) => lost,
        };
        if self.holds != Holds::None {
            match self.with(Holds::None).kept(before, id) {
                Ok(_) => {
                    let held = self
                        .lost_to(&self.holding(id).standing)
                        .and_then(|bound| Some((bound.waits()?, bound)));
                    if let Some((since, bound)) = held {
                        return Err(Refused::Held {
                            bound: Box::new(bound),
                            since,
                            tier,
                            left_out: Vec::new(),
                        });
                    }
                }
                // With nothing held the cache is lost all the same, so that is what lost it, and no
                // wait brings it back.
                Err(by_spend) => lost = by_spend,
            }
        }
        self.in_order(tier, id, lost)
    }

    /// The placement of a rotation on the account of the session before, whose id is `id`, where the
    /// cache keeps it. Else what lost the cache, where there was one to lose: the lists, the end of
    /// what the account has left, its budget, or the budget of a run or a project.
    fn kept(
        &self,
        before: Option<&AccountRef>,
        id: Option<AccountId>,
    ) -> Result<Placed, Option<Lost>> {
        let open = self.allowed();
        // The budgets of the runs and the projects hold the work on every account, so the account of
        // the session before is weighed only where they leave the cache.
        let shared = self.holding(None);
        let within = self.stays(&open, &shared.standing).is_some();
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
                self.stays(&accounts, &shared.standing).is_some()
            });
            return Err(used_up.map(|(resets, _)| lost(Why::UsedUp { resets }, false)));
        }
        if !self.limits.lets(before) {
            return Err(Some(lost(Why::NotAllowed, false)));
        }
        let holding = self.holding(id);
        if within && let Some((decision, lowered)) = self.stays(&open, &holding.standing) {
            return Ok(self.placed(decision, holding, lowered, Vec::new()));
        }
        let weighed = if within { &holding } else { &shared };
        Err(self.lost_to(&weighed.standing).map(|mut bound| {
            let mut others = holding.standing;
            // What mends it is asked for this session: the tier that its cache is at need not be the
            // one that a launch would get. Two caps of one place are raised together.
            let mut elsewhere = others.clone();
            elsewhere.retain(|one| one.budget.place != bound.standing.budget.place);
            bound.cure = self.cure_of_lost(&open, &elsewhere);
            others.retain(|one| *one != bound.standing);
            let alone = self.stays(&open, &others).is_some();
            lost(Why::Budget(Box::new(bound)), alone)
        }))
    }

    /// What would have kept the cache of a rotation that a budget lost: a higher cap of its place,
    /// beside what the `others` leave, or of each of them. Else no cap does, and it is a price.
    fn cure_of_lost(&self, accounts: &[AccountState], others: &[Standing]) -> Cure {
        // Every price is less than this.
        let most = UNPRICED - 1;
        let beside = self.left(others).map_or(most, |left| left.min(most));
        let keeps = |left: u64| self.keeps_within(accounts, Some(left)).is_some();
        if keeps(beside) || keeps(most) {
            Cure::Cap
        } else {
            Cure::Price
        }
    }

    /// What the router says of a rotation on some accounts where the cache keeps it within some
    /// budgets, with the budgets that lowered its tier to the one that the cache is at.
    fn stays(
        &self,
        accounts: &[AccountState],
        standing: &[Standing],
    ) -> Option<(Decision, Vec<Bound>)> {
        if standing.iter().any(Standing::reached) {
            return None;
        }
        let decision = self.keeps(accounts, standing)?;
        if decision.chosen().reason.downgraded_from.is_none() {
            return Some((decision, Vec::new()));
        }
        match self.fit(standing) {
            Fit::Refused(_) => None,
            fit => Some((decision, fit.bounds())),
        }
    }

    /// The budget that lost the cache of a rotation, which some budget did. The model that the cache
    /// keeps is weighed at its own price, which need not be the one of the dial of its tier, and
    /// whichever of the two did not fit, it is the budget that leaves the least that did it.
    fn lost_to(&self, standing: &[Standing]) -> Option<Bound> {
        let least = *self.least(standing)?;
        // A pin that this budget would have to lower is named with it.
        let bounds = self.fit(standing).bounds();
        let mut of_it = bounds.into_iter().filter(|one| one.standing == least);
        Some(Bound {
            standing: least,
            pin: of_it.next().and_then(|one| one.pin),
            // Where something is held the spend alone keeps the cache, so the hold lost it
            // ([`Self::rotation`]).
            cure: match self.holds {
                Holds::None => Cure::Cap,
                Holds::All | Holds::But(_) => Cure::Wait,
            },
        })
    }

    /// What the router says of a rotation on some accounts, within what some budgets leave, where
    /// the cache keeps it on the account of the session before.
    fn keeps(&self, accounts: &[AccountState], standing: &[Standing]) -> Option<Decision> {
        self.keeps_within(accounts, self.left(standing))
    }

    /// The same within an amount, or with no budget. A rotation that the cache keeps goes on with the
    /// model of the session before, so what has to fit is the price of that model, which is what the
    /// placement holds ([`Placed::hold`]), and not the one that the dial of its tier has. The router
    /// knows the dials alone, so it is asked with no budget where the rules give the tier of the
    /// cache, and within the budget where that has to lower the tier to the one of the cache.
    fn keeps_within(&self, accounts: &[AccountState], left: Option<u64>) -> Option<Decision> {
        let kept = |left: Option<u64>| {
            let decision = self.ask(accounts, self.state.warm, left).ok()?;
            let source = &decision.chosen().reason.account;
            matches!(source, Some(AccountSource::Kept {})).then_some(decision)
        };
        let decision = kept(None).or_else(|| kept(left))?;
        let price = (self.limits.price)(&decision.chosen().model);
        left.is_none_or(|left| price <= left).then_some(decision)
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
            // Where another budget alone lost a cache that keeps the session within this one, as it does
            // where its model costs less than the one of the tier, that one stands in the way.
            let waits = bound.cure == Cure::Wait;
            let (bound, router, left_out) = match lost_to {
                Some((lost, true)) if !waits => (lost, None, left_out),
                Some(_) => (Box::new(bound), None, left_out),
                // With no cache lost the router would have been asked for an account.
                None => (
                    Box::new(bound),
                    self.ask(&open, None, None).err(),
                    self.passed(left_out, None),
                ),
            };
            return Err(Refused::Budget {
                bound,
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
                // The account of the session before is said to be left out for its cache already.
                // Where what is held keeps the work from starting anew there, that is what it waits
                // for, and the other is told as what lost the cache.
                match left_out.iter_mut().find(|one| self.is(one, weighed)) {
                    Some(one) if bound.cure == Cure::Wait => one.why = Why::Budget(bound),
                    Some(_) => {}
                    None => left_out.push(LeftOut {
                        account: weighed.map(listed),
                        why: Why::Budget(bound),
                    }),
                }
                let asked = open.len();
                open.retain(|one| Some(one.account) != named);
                if open.len() == asked {
                    break None;
                }
                continue;
            }
            match self.ask(&open, None, self.left(&holding.standing)) {
                Ok(decision) => {
                    let left_out = self.passed(left_out, weighed);
                    return Ok(Placed {
                        lost: lost_to.map(|(bound, _)| *bound),
                        ..self.placed(decision, holding, fit.bounds(), left_out)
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
pub fn account_of(placement: &Placement) -> Option<&AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.as_ref()
        }
    }
}

#[cfg(test)]
mod tests;
