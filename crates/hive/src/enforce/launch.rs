//! What becomes of a session that the person launches from Hive: the router's decision, held to the
//! limits that no route overrides (`hive_router::enforce`), as a placement to start the session with, or
//! as a refusal in words for the person, each with what the log records of it.
//!
//! A worker goes on as it was asked for where the router does not place it ([`super::worker`]). A launch
//! names no model, so there is nothing to go on with: it is placed or it is refused. Nothing here reads a
//! clock, a file or a store.
//!
//! - **At `enforce`** the launch gets the routed tier, and a budget lowers it or refuses it.
//! - **At `advise`** it gets that tier too, since nobody else names one, and a budget lowers it as well.
//!   Only a budget that is reached refuses it, or passes over the account that it is of. Where one that is
//!   not has too little left for any tier, or too much of it is held for other work, the launch gets the
//!   tier that the rules give it all the same. Where the rest of it is all held for other work the launch
//!   waits, as at `enforce`, since its session could spend nothing.
//! - **In shadow** it gets the tier that the rules give it, and nothing is held. No budget is asked there, of
//!   no launch and of no worker, so a budget that holds the work would be without effect and nobody would say
//!   so. Such a launch is refused, with what to write into the file of rules, and nothing is recorded of it.
//!   The words name `advise` and not `enforce`, which is not ready for a home with several projects yet
//!   (`docs/concepts/router.md`). The log takes its decision as it takes that of every session that
//!   Hive sees, once it has started (the same page, Shadow mode), so none is recorded here.
//! - **A tier that the person names** stands above every route and every pin ([`Known::named`]): the route
//!   that matches gives the harness alone. A budget lowers it as it lowers one of a route, and the decision
//!   names both tiers.
//! - **At every level** a launch is refused that nobody can judge: where the files of the project make it
//!   wait ([`Why`]), or do not read, or where the project may use no account that is known. The words name
//!   the file that is to be mended, with its first problem as `hive check` says it and how many more there
//!   are, and are said before any budget, since a file that does not read may hold one more. So is a launch
//!   that the router places nowhere.
//! - **On an account without a profile on this node** Hive starts no session ([`Known::own`]), so a
//!   placement there is refused, and says so.
//! - **A budget that nobody could weigh**, as one of an account while nobody knows which one the session
//!   starts on, refuses a launch at `enforce`, with what helps, since the session could pass it and nobody
//!   would hold it. So does a run above the launch of whose project Hive could read no file, since that file
//!   may give the run a cap ([`Known::uncapped`]). Where nobody knows the folder of that run for a value of the
//!   vault in its path, no wait mends that, and the launch goes and says so. Nothing is recorded of any of
//!   these. At `advise` the launch goes: the decision names the kind of the budget, and the words say it
//!   ([`Launch::unasked`]).
//! - **What the session is not held to** is never left unsaid ([`Launch::unasked`]): that no budget holds it,
//!   and at `advise` that a budget which is not reached stops none of its workers.
//! - **What the session may spend** goes with it ([`Left`]), so that its harness stops it there. What nobody
//!   knows is said to be not known, with the budget and what helps, and never taken for nothing or for all of
//!   the cap. A budget that nobody could weigh makes no difference to it, since the words say that one
//!   ([`Launch::unasked`]).
//! - **A budget that refuses a launch** is recorded as for a worker ([`Refusal`]). That of a run which the
//!   launch would have opened is not: the log holds no such run, and the refusal opens none.
//! - **A launch that only waits** for money held for other work is no refusal of a budget, and nothing is
//!   recorded of it.
//! - **While what some events of the log said is lost**, one of them may have been a stop or a limit of the
//!   person. So a launch is refused that does not carry the person's yes to that ([`not_known`]), at every level
//!   and before anything else is asked of it. No yes is kept, and nothing is recorded of the refusal.

use std::collections::BTreeSet;

use hive_core::cost::Money;
use hive_core::event::budget::{BudgetWork, Reached};
use hive_core::event::placement::{Decided, Level};
use hive_core::id::{AccountId, PersonId, ProjectId};
use hive_core::placement::{AccountRef, DialSetting, Placement, Tier, TierSource};
use hive_core::time::Timestamp;
use hive_registry::problem::Problem;
use hive_router::budget::{
    Budget, Holding, OfAccount, OfRuns, Place, Standing, Work, binding, left,
};
use hive_router::contract::{AccountState, Decision, Headroom, Request, Router, Share, State};
use hive_router::enforce::accounts::Line;
use hive_router::enforce::files::{Limited, of_cap, of_list};
use hive_router::enforce::{
    self as router, Bound, Cure, LeftOut, Limits, Placed, Refused, account_of, of_worker, place,
};
use hive_router::rules::Rules;
use hive_router::rules::ways::Why;
use hive_tui::actions::budget::SWITCH_ON;

use super::lost::Unknown;
use super::record::{self, Refusal, limits_of};
use super::worker::{
    About, Apart, Reader, amounts, apart, check, not_loaded, not_named, nowhere, of,
    out_of_the_tree, since_when, stands, unpriced, weighed_tier, why, why_it_waits,
};
use crate::rules::file::FILE;

/// What the daemon knows of a launch before there is a session.
pub struct Known<'a> {
    /// The level that the person switched the router on to.
    pub level: Level,
    /// The request: `For::Launch`, with the run, the role and the folder of the session.
    pub request: &'a Request,
    /// Whether the launch opens its run, so that the log holds nothing of that run yet.
    pub opens: bool,
    /// The budget that the launch gives its run, where it gives one. It is one of [`Limits::budgets`], and the
    /// log does not hold it yet.
    pub gives: Option<Budget>,
    /// The tier that the person named for the launch, and who that is.
    pub named: Option<(Tier, PersonId)>,
    /// The router of the project's policy, or why its files make a launch wait.
    pub router: Result<&'a Rules, &'a Why>,
    /// The nodes, the harnesses and the accounts of the person's order. With no account the decision
    /// names none, and the session starts on the person's default profile.
    pub state: &'a State<'a>,
    /// What the work counts against.
    pub work: &'a Work<'a>,
    /// What the placement is held to.
    pub limits: &'a Limits<'a>,
    /// What the project files say, so that a refusal names the file that refuses.
    pub files: &'a [Limited],
    /// The projects of runs above the launch of which Hive could read no file. The words with a launch that goes
    /// all the same say them beside [`Launch::unasked`].
    pub uncapped: &'a [Uncapped],
    /// Whether a profile of this node is signed in to an account, as the accounts file says.
    pub own: &'a dyn Fn(&AccountRef) -> bool,
    /// The model whose price [`Limits::price`] says for one that has none of its own.
    pub price_by: &'a dyn Fn(&DialSetting) -> Option<DialSetting>,
}

/// A project of runs above a launch of which Hive could read no file, so that nobody knows whether one gives each
/// of its runs a cap.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Uncapped {
    /// The project.
    pub project: ProjectId,
    /// The folders of this node in which those runs work. Hive looked for a file of the project from there.
    pub looked: BTreeSet<String>,
    /// Whether one of the runs works in a folder that nobody knows, since its path holds a value of the vault. A
    /// file may stand there, and the launch is not refused for it.
    pub hidden: bool,
    /// Whether one of the runs works on another node.
    pub elsewhere: bool,
}

impl Uncapped {
    /// The project, of whose runs above a launch nobody knows yet where they work.
    pub fn of(project: ProjectId) -> Self {
        Self {
            project,
            looked: BTreeSet::new(),
            hidden: false,
            elsewhere: false,
        }
    }

    /// Why nobody knows whether such a run has a cap, and what helps.
    fn why(&self) -> String {
        let mut said = vec![format!(
            "a run above this one is of the project {}, of which Hive could read no file, so nobody knows whether that run has a cap.",
            self.project
        )];
        if !self.looked.is_empty() {
            said.push(format!(
                "Hive looked in {}, where it works, and above. Once a file .hive/project.toml there declares the project you can launch this again.",
                folders(&self.looked)
            ));
        }
        if self.elsewhere {
            said.push(
                "It works on another machine, whose files Hive does not read here.".to_owned(),
            );
        }
        if said.len() == 1 {
            said.push("Hive does not know in which folder it works.".to_owned());
        }
        said.push("You can launch this into a run of its own.".to_owned());
        said.join(" ")
    }
}

/// The most folders that are named in one sentence.
const MOST_NAMED: usize = 3;

/// Folders in words.
fn folders(of: &BTreeSet<String>) -> String {
    let named: Vec<&str> = of.iter().take(MOST_NAMED).map(String::as_str).collect();
    let more = match of.len().saturating_sub(MOST_NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let word = if of.len() == 1 { "folder" } else { "folders" };
    format!("the {word} {}{more}", named.join(" and "))
}

/// A launch to make.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Launch {
    /// The placement that the session starts with.
    pub placement: Placement,
    /// The decision for the log (`placement.decided`), or `None` in shadow.
    pub decided: Option<Decided>,
    /// What each budget that holds the work holds for the session until it spends: the price of its
    /// model, or `None` in shadow and where that price is not known.
    pub hold: Option<Money>,
    /// The reached budgets of the accounts that were passed over for the one of the placement. The log
    /// says of each that it is reached.
    pub reached: Vec<Reached>,
    /// What the session is not held to, which starts all the same, in whole sentences for whoever launches, or
    /// `None` where a budget holds it in full.
    pub unasked: Option<String>,
    /// What the budgets leave the session to spend.
    pub left: Left,
    /// The accounts of the list that their own budget leaves out of this work, in the place in which they stand there.
    pub by_budget: Vec<ByBudget>,
}

/// An account of the list whose own budget alone leaves too little for the work of a launch. Each one is named,
/// also where the launch never came to its budget: where it stands behind the account of the placement, or is used up as
/// well. What the person wrote about a step from one subscription to another holds for a step away from it, and who knows
/// that rule asks it with these. In shadow no budget is asked, and none is named.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ByBudget {
    /// The account.
    pub account: AccountId,
    /// The end of the day of its budget, where the next day is what helps. `None` where it is not: money that is held
    /// for other work is free again in a while, and a model without a price costs more than every budget on each day.
    pub until: Option<Timestamp>,
    /// Whether the budget is reached. One that is not and leaves too little takes the work all the same at `advise`,
    /// where no other account does.
    pub reached: bool,
}

/// What the budgets leave a launch to spend, as they stood when it was placed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Left {
    /// No budget holds it that anybody could weigh.
    Unheld,
    /// The tightest of the budgets that hold it has this left. What is held for other work is taken off, and what
    /// is held for the launch itself is not. It is never nothing: such a launch waits.
    Within(Money),
    /// A budget holds it, and nobody knows what that has left. The words for the person say why, and what helps.
    /// They may name a project file.
    Unknown(String),
}

/// What helps where money is held for other work.
const FREE_AGAIN: &str = " That money is free again as that work spends it or ends, so you can launch this again in a while, or change the budget.";

/// Why nothing is launched.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoLaunch {
    /// The words for the person, who asked for the launch.
    pub words: String,
    /// The refusal of a budget for the log: `budget.reached` where one is reached and no event stands
    /// for it yet, then `budget.refused`.
    pub record: Option<Box<Refusal>>,
    /// Since when the money is held that alone refuses the launch.
    pub since: Option<Timestamp>,
    /// The accounts of the list that their own budget leaves out of this work, as in [`Launch::by_budget`].
    pub by_budget: Vec<ByBudget>,
}

/// What becomes of a launch.
///
/// The caller asks, takes the hold of what is placed ([`Launch::hold`]) and has the launch written in one
/// step, before the next work is asked for (`hive_router::enforce::place`).
///
/// # Errors
///
/// [`NoLaunch`] says what stands in the way, and what the person can do.
pub fn outcome(known: &Known<'_>) -> Result<Launch, NoLaunch> {
    let asked = Asks { known };
    let router = known.router.map_err(|why| asked.waits_for_files(why))?;
    let on_the_named = known.named.map(|(tier, _)| at_tier(router, tier));
    let router = on_the_named.as_ref().unwrap_or(router);
    let held = Limits {
        // A pin holds what a route gives, and no route gives a tier that the person names.
        pins: if known.named.is_some() {
            &[]
        } else {
            known.limits.pins
        },
        ..*known.limits
    };
    let unheld = Limits {
        budgets: &[],
        ..held
    };
    let ask = |limits: &Limits<'_>| {
        let placed = place(router, known.request, known.state, known.work, limits);
        placed.map(|placed| asked.as_named(placed))
    };
    // The budgets that hold the work beside those that were asked, and which of them nobody could weigh.
    let whole = |placed: Placed| {
        let chosen = placed.decision.chosen();
        let holding = of_worker(known.work, known.limits, chosen.account.as_ref());
        Placed { holding, ..placed }
    };
    let placed = match known.level {
        Level::Shadow => ask(&unheld).map(whole),
        Level::Advise => ask(&held).or_else(|refused| {
            if !matches!(refused, Refused::Budget { .. } | Refused::Held { .. }) {
                return Err(refused);
            }
            let reached = reached(known.limits, known.work);
            let by_the_reached = Limits {
                budgets: &reached,
                ..held
            };
            ask(&by_the_reached).map(whole)
        }),
        Level::Enforce => ask(&held),
    };
    let became = match placed {
        Ok(placed) => asked.launch(&placed),
        Err(refused) => Err(asked.refused(router, refused)),
    };
    if known.level == Level::Shadow {
        return became;
    }
    let by_budget = by_budget(known, router, &held);
    match became {
        Ok(launch) => Ok(Launch {
            by_budget,
            ..launch
        }),
        Err(no) => Err(NoLaunch { by_budget, ..no }),
    }
}

/// The accounts of the list of `known` that their own budget leaves out of its work. Each is asked alone, as one with
/// headroom and under no budget but its own, so no answer hangs on how far a placement came along the list. One
/// that the project may not use takes no work whatever its budget says, and is not named.
fn by_budget(known: &Known<'_>, router: &Rules, limits: &Limits<'_>) -> Vec<ByBudget> {
    let asked = |one: &AccountState| {
        let of_it = |budget: &&Budget| budget.place == Place::Account(one.account);
        let budgets: Vec<Budget> = limits.budgets.iter().filter(of_it).copied().collect();
        if budgets.is_empty() {
            return None;
        }
        let whole = Share::new(100).map_or(one.headroom, Headroom::Left);
        let mut alone = AccountState::new(one.account, whole);
        alone.profiles.clone_from(&one.profiles);
        let alone = [alone];
        let mut state = *known.state;
        state.accounts = &alone;
        let limits = Limits {
            budgets: &budgets,
            ..*limits
        };
        let placed = place(router, known.request, &state, known.work, &limits);
        let Err(Refused::Budget { bound, .. } | Refused::Held { bound, .. }) = placed else {
            return None;
        };
        let reached = bound.standing.reached();
        let helps = reached || bound.cure == Cure::Cap;
        let day = bound.standing.day.filter(|_| helps);
        Some(ByBudget {
            account: one.account,
            until: day.map(|day| limits.zone.span(day).1),
            reached,
        })
    };
    known.state.accounts.iter().filter_map(asked).collect()
}

/// The rules of `router` with `tier` in the place of the one that any of them gives.
fn at_tier(router: &Rules, tier: Tier) -> Rules {
    let mut policy = router.policy().clone();
    policy.default = tier;
    for route in &mut policy.routes {
        route.tier = tier;
    }
    Rules::new(policy)
}

/// The budgets of `limits` that are reached at the time of `work`, by what was spent and by nothing that is held.
fn reached(limits: &Limits<'_>, work: &Work<'_>) -> Vec<Budget> {
    let today = limits.zone.day(work.at);
    let is_reached = |budget: &&Budget| {
        let (spent, day) = match budget.place {
            Place::Run(run) => (limits.spending.run(run), None),
            Place::Project(project) => (limits.spending.project(project, today), Some(today)),
            Place::Account(account) => (limits.spending.account(account, today), Some(today)),
        };
        let standing = Standing {
            budget: **budget,
            day,
            spent,
            held: None,
        };
        standing.reached()
    };
    limits.budgets.iter().filter(is_reached).copied().collect()
}

impl NoLaunch {
    /// The refusal in these words, of which the log says nothing.
    pub fn saying(words: String) -> Self {
        Self {
            words,
            record: None,
            since: None,
            by_budget: Vec::new(),
        }
    }
}

/// The refusal of a launch that does not say that the person knows of what is lost of the log.
pub fn not_known(what: Unknown) -> NoLaunch {
    let lost = lost(what);
    NoLaunch::saying(format!(
        "{lost} Until then Hive launches nothing without your yes, for each launch anew. `hive steer launch` asks you for it at a terminal, and `--yes` does not give it."
    ))
}

/// What the person reads of the events of the log that are lost, before they say yes to a launch.
pub fn lost(what: Unknown) -> String {
    super::lost::not_known(what, "yours")
}

/// A launch that is asked for.
struct Asks<'a> {
    known: &'a Known<'a>,
}

impl Asks<'_> {
    /// What the words about its budgets are made of.
    fn about(&self) -> About<'_> {
        About {
            reader: Reader::Person,
            at: self.known.work.at,
            project: self.known.request.project,
            files: self.known.files,
            limits: self.known.limits,
            price_by: self.known.price_by,
            gives: self.known.gives,
        }
    }

    /// What the router placed, with the person as the source of the tier where they named it.
    fn as_named(&self, placed: Placed) -> Placed {
        let Some((_, person)) = self.known.named else {
            return placed;
        };
        let mut chosen = placed.decision.chosen().clone();
        chosen.reason.tier = TierSource::Person { person };
        // No rule of a placement asks what gave its tier, so the choice holds as before.
        match Decision::new(self.known.request, chosen) {
            Ok(decision) => Placed { decision, ..placed },
            Err(_) => placed,
        }
    }

    /// The launch that the router placed.
    fn launch(&self, placed: &Placed) -> Result<Launch, NoLaunch> {
        let known = self.known;
        let placement = placed.decision.chosen().placement();
        let placement = placement.map_err(|error| {
            NoLaunch::saying(format!(
                "Hive launches nothing here: the router's placement does not hold: {error}."
            ))
        })?;
        if let Some(account) = account_of(&placement).filter(|account| !(known.own)(account)) {
            return Err(NoLaunch::saying(format!(
                "Hive launches nothing here: the router places this session on {}, and that one has no profile of the harness on this node. You can give it one in the accounts file, or change the accounts of the project, or their order.",
                self.named(Some(account))
            )));
        }
        let decided = placed.decision.clone().record(known.level).ok();
        let decided = decided.map(|one| one.within(limits_of(placed, known.limits.zone)));
        let is_held = known.level != Level::Shadow;
        if !is_held && !placed.holding.standing.is_empty() {
            return Err(self.in_shadow(&placed.holding));
        }
        if known.level == Level::Enforce
            && let Some(no) = self.unweighed(&placed.holding)
        {
            return Err(no);
        }
        let tightest = binding(&placed.holding.standing).filter(|one| one.left() == 0);
        if let Some(standing) = tightest {
            return Err(self.all_held(standing));
        }
        let bounds = placed.left_out.iter().filter_map(bound_of);
        Ok(Launch {
            placement,
            decided: decided.filter(|_| is_held),
            hold: placed.hold.filter(|_| is_held),
            reached: bounds
                .filter(|bound| bound.standing.reached())
                .map(|bound| record::reached(&bound.standing, known.limits.zone))
                .collect(),
            unasked: self.unasked(&placed.holding),
            left: self.left(placed),
            by_budget: Vec::new(),
        })
    }

    /// The budgets that hold the launch, each by its name and once.
    fn budgets(&self, holding: &Holding) -> Vec<String> {
        let mut named = Vec::new();
        for standing in &holding.standing {
            let name = of(&self.about(), standing);
            if !named.contains(&name) {
                named.push(name);
            }
        }
        named
    }

    /// The refusal of a launch that a budget holds while the router asks none.
    ///
    /// It names the two lines for the file of rules in the words of every other surface ([`SWITCH_ON`]) and without a
    /// line break: each surface writes one in a refusal as its escape, and who copied that would have a file that does
    /// not read.
    fn in_shadow(&self, holding: &Holding) -> NoLaunch {
        let budgets = self.budgets(holding);
        let (hold, them) = if budgets.len() == 1 {
            ("holds", "it")
        } else {
            ("hold", "them")
        };
        let mut files: Vec<&str> = (holding.standing.iter())
            .flat_map(|one| of_cap(self.known.files, &one.budget))
            .collect();
        files.sort_unstable();
        files.dedup();
        NoLaunch::saying(format!(
            "Hive launches nothing here: {} {hold} this session, and nothing would keep it to {them}. The router of this home works in shadow, where no budget is asked, neither before a launch nor before a worker. You can {SWITCH_ON}, and launch this again. At that level a budget lowers the tier of a launch where a lower one fits, one that is reached refuses the start, and the session gets what is left as its cap. Or you take away what holds it.{}",
            budgets.join(" and "),
            stands("That stands in", &files),
        ))
    }

    /// The refusal of a launch that a budget may hold which nobody could weigh, or `None` where each was weighed.
    fn unweighed(&self, holding: &Holding) -> Option<NoLaunch> {
        let mut why = Vec::new();
        if holding.account == OfAccount::Unknown {
            why.push(
                "a budget stands on an account, and nobody knows on which account this session starts. You can take that budget away."
                    .to_owned(),
            );
        }
        if holding.runs == OfRuns::Unknown {
            why.push(
                "a run above this one is not known, so nobody knows whether it has a budget. You can launch this into a run of its own."
                    .to_owned(),
            );
        }
        let uncapped = self.known.uncapped.iter().filter(|one| !one.hidden);
        why.extend(uncapped.map(Uncapped::why));
        (!why.is_empty()).then(|| {
            NoLaunch::saying(format!(
                "Hive launches nothing here, since nobody could hold the session to each budget: {} Or you write the level advise into the file {FILE} in the home of Hive, where such a launch goes and says so.",
                why.join(" And ")
            ))
        })
    }

    /// What a launch that is held as `holding` says is not held to ([`Launch::unasked`]).
    fn unasked(&self, holding: &Holding) -> Option<String> {
        let mut said = Vec::new();
        if holding.account == OfAccount::Unknown {
            said.push(
                "Nobody knows on which account this session starts, so it was held to no budget of an account."
                    .to_owned(),
            );
        }
        if holding.runs == OfRuns::Unknown {
            said.push(
                "A run above this one is not known, so the session was not held to a budget that it may have."
                    .to_owned(),
            );
        }
        let budgets = self.budgets(holding);
        if budgets.is_empty() && said.is_empty() && self.known.uncapped.is_empty() {
            said.push("No budget holds this session, so nothing stops what it spends.".to_owned());
        }
        // A reached budget refuses a worker at `advise` too (`super::worker`).
        if self.known.level == Level::Advise && !budgets.is_empty() {
            said.push(format!(
                "The router only advises, so a worker of this session is stopped once a budget is reached and not before: one that needs more than is left of {} starts all the same.",
                budgets.join(" and ")
            ));
        }
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// What the budgets that hold the launch leave it to spend.
    fn left(&self, placed: &Placed) -> Left {
        let holding = &placed.holding;
        let Some(left) = left(&holding.standing) else {
            return Left::Unheld;
        };
        // Requests that nobody can estimate weigh nothing, so what is left is less than the sum says.
        let is_open = |one: &Standing| {
            let spending = self.known.limits.spending;
            let models = || spending.unpriced(one.budget.place, one.day);
            !one.spent.is_whole()
                && (one.spent.estimate == Money::ZERO
                    || models().iter().any(|one| one.by.is_none()))
        };
        Left::Unknown(
            if let Some(open) = holding.standing.iter().find(|one| is_open(one)) {
                self.open(open)
            } else if placed.hold.is_none() {
                format!(
                    "The model {} of this session has no price, so nobody knows what it spends of its budget. You can give that model a price, or name another tier for this launch.",
                    placed.decision.chosen().model.as_str()
                )
            } else if let Ok(left) = Money::from_micros(left) {
                return Left::Within(left);
            } else {
                "What is left of the budget of this session is no amount that Hive can write. You can lower that budget."
                    .to_owned()
            },
        )
    }

    /// Why nobody knows what is left of the budget of `standing`, in which requests stand that nobody can estimate,
    /// and what helps.
    fn open(&self, standing: &Standing) -> String {
        let about = self.about();
        let models = unpriced(&about, standing).into_iter();
        let models = models.filter_map(|one| one.model.filter(|_| one.by.is_none()));
        let models: BTreeSet<String> = models.map(|model| model.as_str().to_owned()).collect();
        let price = if models.is_empty() {
            String::new()
        } else {
            let models: Vec<String> = models.into_iter().collect();
            format!("give {} a price, or ", models.join(" and "))
        };
        // What another day or another run has spent is its own.
        let begins = if standing.day.is_some() {
            "launch this again the next day"
        } else {
            "launch this into a run of its own"
        };
        format!(
            "Requests stand in {} whose cost nobody knows or can estimate. You can {price}take that budget away, or {begins}.{}",
            of(&about, standing),
            stands(
                "The budget stands in",
                &of_cap(self.known.files, &standing.budget)
            ),
        )
    }

    /// Why the launch is refused.
    fn refused(&self, router: &Rules, refused: Refused) -> NoLaunch {
        match refused {
            Refused::Budget {
                bound,
                tier,
                left_out,
                ..
            } => self.over_budget(router, &bound, tier, &left_out),
            Refused::Held {
                bound,
                since,
                left_out,
                ..
            } => self.held(router, &bound, since, &left_out),
            Refused::NoAccount { .. } => self.none_to_use(),
            Refused::Unread { problems } => unread(&problems),
            Refused::NotPlaced { why, left_out } => NoLaunch::saying(format!(
                "Hive launches nothing here: the router places this session nowhere, since {}.{}",
                nowhere(&why),
                self.passed(&left_out)
            )),
            Refused::ByHand => NoLaunch::saying(
                "Hive launches nothing here: a session that was started by hand is not placed."
                    .to_owned(),
            ),
        }
    }

    /// The refusal of a launch that would go through, and whose session could spend nothing: what is left of
    /// one of its budgets is all held for other work.
    fn all_held(&self, standing: &Standing) -> NoLaunch {
        let about = self.about();
        NoLaunch {
            since: standing.held.map(|held| held.since),
            ..NoLaunch::saying(format!(
                "Hive launches nothing here yet: {} has nothing left for this session, {}, and the rest is held for other work.{}{FREE_AGAIN}",
                of(&about, standing),
                amounts(&about, standing),
                since_when(standing.held, about.at)
            ))
        }
    }

    /// The refusal of a launch that money which is held since `since` for other work leaves too little for.
    fn held(
        &self,
        router: &Rules,
        bound: &Bound,
        since: Timestamp,
        left_out: &[LeftOut],
    ) -> NoLaunch {
        NoLaunch {
            since: Some(since),
            ..NoLaunch::saying(format!(
                "Hive launches nothing here yet: {}{FREE_AGAIN}{}{}",
                why_it_waits(&self.about(), bound),
                self.weighed(router, bound),
                self.passed(left_out)
            ))
        }
    }

    /// The refusal of a budget.
    fn over_budget(
        &self,
        router: &Rules,
        bound: &Bound,
        tier: Tier,
        left_out: &[LeftOut],
    ) -> NoLaunch {
        let known = self.known;
        let of_run = known.request.run.map(Place::Run);
        let budget = bound.standing.budget;
        let is_written =
            !(known.opens && of_run == Some(budget.place)) && known.gives != Some(budget);
        let refusal = || Refusal::new(BudgetWork::Launch, tier, bound, left_out, known.limits.zone);
        NoLaunch {
            record: is_written.then(|| Box::new(refusal())),
            ..NoLaunch::saying(format!(
                "Hive launches nothing here: {}{}{}",
                why(&self.about(), bound, Some(tier)),
                self.weighed(router, bound),
                self.passed(left_out)
            ))
        }
    }

    /// Whose price the model of the tier was weighed at, where it is another one's.
    fn weighed(&self, router: &Rules, bound: &Bound) -> String {
        // With no budget the router says the model of the tier that the rules give.
        let of_rules = router.route(self.known.request, self.known.state).ok();
        let model = of_rules.as_ref().map(|decision| &decision.chosen().model);
        weighed_tier(&self.about(), model, bound)
    }

    /// The refusal of a launch for which the project may use no account that is known.
    fn none_to_use(&self) -> NoLaunch {
        let known = self.known;
        let why = if known.state.accounts.is_empty() {
            "the project may use some accounts alone, and Hive knows no account with a profile yet"
        } else {
            "the project may use none of your accounts that have a profile"
        };
        NoLaunch::saying(format!(
            "Hive launches nothing here: {why}. You can change the accounts of the project.{}",
            stands(
                "The accounts of the project stand in",
                &of_list(known.files, None)
            )
        ))
    }

    /// The refusal of a launch while the files of the project make it wait.
    fn waits_for_files(&self, why: &Why) -> NoLaunch {
        // The reason names a project file from which nothing was read, or says that files disagree, and the limits
        // say what is wrong with each.
        let each = match self.known.limits.line {
            Line::Unread { problems, .. } => of_files(problems),
            Line::Read(_) => String::new(),
        };
        NoLaunch::saying(format!(
            "Hive launches nothing here yet: {why}, so nobody knows which rule holds this work.{each} Once that is mended you can launch it again."
        ))
    }

    /// The accounts that were left out, each with why, or nothing where there is none.
    fn passed(&self, left_out: &[LeftOut]) -> String {
        let one = |one: &LeftOut| {
            let named = self.named(one.account.as_ref());
            match &one.why {
                router::Why::NotAllowed => format!("{named}, which the project may not use"),
                // A list tells so of an account on which the rules of the person let nothing start now, for whatever cause.
                router::Why::UsedUp { resets: None } => format!("{named}, which takes no work now"),
                router::Why::UsedUp {
                    resets: Some(resets),
                } => format!("{named}, which is used up until {resets}"),
                router::Why::Budget(_) => {
                    format!("{named}, whose budget leaves too little for this work")
                }
            }
        };
        match left_out.iter().map(one).collect::<Vec<_>>().join("; ") {
            each if each.is_empty() => each,
            each => format!(" Left out: {each}."),
        }
    }

    /// An account in words, by its name in the person's list.
    fn named(&self, account: Option<&AccountRef>) -> String {
        let listed = account.and_then(|named| self.known.limits.listed(named));
        listed.map_or_else(
            || "an account that you have not listed".to_owned(),
            |account| format!("the account {}", account.name),
        )
    }
}

/// The budget that left an account out, where one did.
fn bound_of(one: &LeftOut) -> Option<&Bound> {
    match &one.why {
        router::Why::Budget(bound) => Some(bound),
        router::Why::NotAllowed | router::Why::UsedUp { .. } => None,
    }
}

/// The refusal of a launch that a file which does not load may hold. It says what is wrong with each file,
/// so that the person can mend it without a second look elsewhere.
fn unread(problems: &[Problem]) -> NoLaunch {
    NoLaunch::saying(format!(
        "Hive launches nothing here yet: nobody knows which accounts and which budgets hold this work.{} Once that is mended you can launch it again.",
        of_files(problems)
    ))
}

/// A sentence for each file of `problems`, those that the tree of the projects leaves out first, and where a person
/// reads the rest, each behind a space.
fn of_files(problems: &[Problem]) -> String {
    let Apart {
        left_out,
        unread,
        more,
    } = apart(problems);
    let left_out = left_out.into_iter().map(out_of_the_tree);
    let each = left_out.chain(not_loaded(&unread)).chain(not_named(more));
    let each: String = each.map(|one| format!(" {one}")).collect();
    each + &check(&unread)
}

#[cfg(test)]
mod tests;
