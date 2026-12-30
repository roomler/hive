//! What becomes of a worker that a session is about to spawn: the router's decision, held to the
//! limits that no route overrides (`hive_router::enforce`), as an answer to the spawn and as what
//! the log records of it.
//!
//! The answer and the record are made together, so that the log never says one thing and the
//! coordinator another. Nothing here reads a clock, a file or a store: the daemon hands in what it
//! knows ([`Known`]) and writes the record in the batch of the hook that asked.
//!
//! - **At `enforce`** the worker gets the routed tier. Where Hive wrote the definition of its type
//!   with the model and the effort of that tier, the call names neither and the definition's stand.
//!   Else the call names both as the harness takes them there: the model by a short name
//!   ([`NAMES`]) and the effort by its own ([`EFFORTS`]). Which model a short name gives is a fact of
//!   the harness, its version and the model of the agent that spawns ([`Known::gives`]), so a call names
//!   the model of the tier only by a name that gives that one. A dial that a call cannot name is
//!   advised, and recorded so: the record says `enforce` only of what the call gives. The coordinator
//!   reads why it is not applied.
//! - **At `advise`** the coordinator reads the placement and its reason, and applies it or not. A
//!   reached budget refuses the worker all the same, whatever else holds, since it is a cap of the
//!   person and no choice of the router, and the log records it with the tier of the work. Where the
//!   budget is not reached and the routed tier alone does not fit what is left, the coordinator reads
//!   that and the worker starts, for the tier is not applied.
//! - **In shadow** nothing becomes of a spawn, and so in a session that the person started by hand.
//! - **A refusal** says which budget refused the work, what was spent of it and what is held of it
//!   for other work, and the pin where a pin held the tier. What was spent is said as "at least" so
//!   much where the cost of a request is not known, and where those requests are estimated the
//!   estimate stands beside the money, named as one, with the models and what a price for them
//!   would do. The log gets the event of the reached budget where none stands yet for it, then the
//!   refused work, which names that event. Where the model of the tier has no price no cap lets the
//!   work through, so the words ask for the price, and the refused work names a reached budget only
//!   where its cap is spent as well.
//! - **Money held for work that was placed and has not spent yet** refuses the worker at `enforce`
//!   where the tier would fit without it. The coordinator reads that it may ask again, and the log
//!   gets no event of a budget, since none is reached.
//! - **An account that the project may not use.** A worker runs on the account of the session that
//!   spawns it. Where a list or a seal of the project rules that account out, the worker is refused
//!   at `enforce`. At `advise` the coordinator reads that and the worker starts, for the list says
//!   where work is placed, and nothing is placed there. The log has no kind for such a refusal. A
//!   reached budget is said before the list, at both, so that no list hides one.
//! - **A worker that starts as it was asked for** runs on a model that no rule chose: at `advise`, and
//!   at `enforce` where a call cannot name the dial of its tier. A **fork** is such a worker at each
//!   level, since it goes on with the conversation of its agent on the model of that agent, whatever
//!   its call names: its placement is advised and never applied. So is the one of a call whose **type
//!   does not read**: nobody can say which worker that call starts, and the coordinator reads it. At
//!   `enforce` the model that such a worker starts on is weighed as the one of a tier is, and refuses
//!   the worker where a budget leaves too little for it, holds too much for other work, or lets no
//!   model of unknown price through. A short name is weighed as the model that it gives. Where nobody
//!   can say which that is, as for a name of the family of an agent that is known by a short name
//!   alone, it is weighed at the price of another of its family, and the words say whose that is. What
//!   the worker then spends is counted by the model that its requests name, and estimated where that
//!   one has no price (`hive_router::budget::weigh`). A model by its id that has no price is weighed by
//!   its family too, and that is said. So a missing price refuses a worker only where nobody knows even
//!   the family, or no model of it has a price. The log has no kind yet for such a refusal: what it
//!   says of a price is of the model of the tier, and this one is not. The coordinator reads the model
//!   and what lets the worker through.
//! - **In a version of the harness that Hive was not tested with** nothing is asked at all today: the
//!   adapter observes such a session and steers nothing in it (`hive_claude::hooks`). So no rule and
//!   no budget holds a worker there, a reached one no more than another.
//! - **Where the router finds no tier for the work**, as where no harness has a dial of it, the worker
//!   starts as it was asked for, and the coordinator reads why. The log has no kind for that: the
//!   record says it to the caller ([`Record::NotPlaced`]). A reached budget refuses such a worker all
//!   the same.
//! - **Where nobody knows the routes of the project**, since a file of them does not read or its project
//!   files disagree, nobody can say which tier the work gets, and the worker starts as it was asked for in
//!   the same way ([`Record::NoRoutes`]). Each budget holds it all the same, and so do the lists and the
//!   seals of the accounts, which stand in another file: no file of routes that does not read is a way past
//!   a cap or a list. The log records no refusal of such a worker, since a refusal names the tier of the
//!   work. It says that the budget is reached ([`Outcome::reached`]).
//! - **Where the files of the project make its launches wait** (`hive_router::rules::ways::Why`), as a file
//!   of routes that never loaded does, the worker is refused at `enforce` until the files change
//!   ([`waits`]). A session can write such a file, so a worker that started as it was asked for would be
//!   free of each pin. The coordinator reads the reason, which names the file. At `advise` it reads the
//!   same and the worker starts. So does one whose placement is only advised, as a fork, since no route
//!   was held against it either. A reached budget and the accounts of the project are said before that.
//!   The log has no kind for the refusal ([`Record::NoRoutes`]).
//! - **What nobody could ask is said.** A worker starts also where a project file that holds it does not
//!   read, or where nobody knows the account of its session or a run above it. The decision records it,
//!   and the coordinator reads what the worker was not held to: in the words of an advice, and beside a
//!   call that is rewritten, which has no room for words, by a rule of its own ([`Outcome::unasked`]). A
//!   project file that reads and disagrees with another one is named with what it says, and never as one
//!   that does not read. Of one that does not load it reads the first problem too, as `hive check` says it,
//!   and how many more there are. Where a worker is refused for want of a tier, since nobody knows its
//!   model then, the refusal names that file as well.
//! - **A call that runs a script** starts workers that make no call of their own, so nothing places them
//!   and nothing is held for them. A reached budget refuses the call at both levels, with the tier that a
//!   worker of no type gets here. An account that the project may not use refuses it at `enforce` and is
//!   said at `advise`, as for a worker. In every other case the call goes on as it is.
//! - **A worker that runs in the cloud** is counted by no budget, since its requests stand in no
//!   transcript of this machine. Where a budget holds the work, its call is refused at `enforce`,
//!   whatever is left: a reached budget and the accounts of the project are said before that. At
//!   `advise` the coordinator reads the same and the worker starts. Where no budget holds the work
//!   nothing is said of it. Its tier is only advised at each level, since nobody can say that the call
//!   sets the model and the effort there, and nothing is held for it, since no request would end that.
//!   The log has no kind for the refusal.
//! - **What is held for the worker** goes with the answer ([`Outcome::hold`]): the caller takes it in
//!   the step that asked, in each budget that holds the work ([`Outcome::holding`]).
//! - **Which worker a decision is of** is known once the call of the spawn has its result, which names
//!   the call and the worker, and the model that ran. The start of a worker names the session and the
//!   type alone, and workers of one type start side by side, so the caller keeps the record by the id
//!   of the call and pairs no start with it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use hive_adapter::Declaration;
use hive_api::contract::views::CostSum;
use hive_claude::versions::worker::NAMES;
use hive_core::cost::Money;
use hive_core::event::budget::BudgetWork;
use hive_core::event::placement::{Chosen, Decided, Level};
use hive_core::id::ProjectId;
use hive_core::placement::{AccountRef, DialSetting, Tier, TierSource};
use hive_core::time::Timestamp;
use hive_registry::problem::{Code, Problem, Severity, printable};
use hive_router::budget::{
    Budget, HELD_FOR, Held, Holding, OfAccount, OfRuns, Place, Standing, Unpriced, Work,
};
use hive_router::contract::{For, NoPlacement, Request, Router, State};
use hive_router::enforce::accounts::Line;
use hive_router::enforce::files::{Limited, of_cap, of_list};
use hive_router::enforce::{
    Bound, Cure, LeftOut, Limits, OfLists, Placed, Refused, account_of, of_worker, over, place,
    tier_of,
};
use hive_router::rules::Rules;
use hive_router::rules::ways::Why;
use hive_router::tiers::UNPRICED;
use hive_store::projections::cost::day::Zone;
use hive_tui::page::words;

use super::record::{ReachedBudget, Refusal, limits_of};
use super::{Becomes, WorkerType};

/// The efforts that Claude Code takes where a call names a worker's effort.
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Why no budget counts a worker that runs in the cloud.
const CLOUDED: &str = "its call runs it in the cloud, where nobody can count what it spends";

/// What the coordinator does in its place.
const HERE: &str =
    "The same call without the isolation remote asks for a worker here, which each budget counts.";

/// Who reads the words about a budget, and so how they name the person.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Reader {
    /// The coordinator, whose worker does not start.
    Coordinator,
    /// The person, whose launch does not.
    Person,
}

impl Reader {
    /// The person at the start of a sentence and inside one, and what the person does: changes a budget,
    /// and gives a price.
    fn person(self) -> [&'static str; 4] {
        match self {
            Self::Coordinator => ["The person", "the person", "changes", "gives"],
            Self::Person => ["You can", "you can", "change", "give"],
        }
    }
}

/// What the words about a budget are made of, for a worker and for a launch (`super::launch`) alike.
#[derive(Clone, Copy)]
pub(super) struct About<'a> {
    pub(super) reader: Reader,
    /// The time of the decision.
    pub(super) at: Timestamp,
    /// The project of the work.
    pub(super) project: ProjectId,
    /// What its files say ([`Known::files`]).
    pub(super) files: &'a [Limited],
    pub(super) limits: &'a Limits<'a>,
    /// Whose price is taken for a model ([`Known::price_by`]).
    pub(super) price_by: &'a dyn Fn(&DialSetting) -> Option<DialSetting>,
    /// The budget that the launch itself gives its run, where it gives one. A worker gives none.
    pub(super) gives: Option<Budget>,
}

/// The model and the effort that Hive wrote in the definition of a worker's type.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Defined<'a> {
    /// The model.
    pub model: &'a DialSetting,
    /// The effort, or `None` where the definition sets none.
    pub effort: Option<&'a DialSetting>,
}

/// What the daemon knows of a spawn.
pub struct Known<'a> {
    /// The level that the person switched the router on to.
    pub level: Level,
    /// Whether Hive launched the session that spawns the worker.
    pub launched: bool,
    /// The time of the spawn.
    pub at: Timestamp,
    /// The request of the worker: `For::Worker`, with the parent's placement and the worker's role.
    pub request: &'a Request,
    /// The router of the project's policy, or `None` where a file of routes in reach of the project
    /// never read, so that nobody knows its routes.
    pub router: Option<&'a Rules>,
    /// The model that a short name of [`NAMES`] gives in this call, by its id, as
    /// `hive_claude::versions::worker::given` says it for the model of the agent that spawns and the
    /// version of its session. `None` where nobody can say it, as for a name of the family of an agent
    /// whose model says no version, or in a version that Hive was not tested with.
    pub gives: &'a dyn Fn(&str) -> Option<DialSetting>,
    /// What each harness declares.
    pub harnesses: &'a [Declaration],
    /// What the work counts against.
    pub work: &'a Work<'a>,
    /// What the placement is held to.
    pub limits: &'a Limits<'a>,
    /// What the project files say, of which `limits` has the steps and the caps
    /// (`hive_router::enforce::files`), so that a refusal names the file that refuses.
    pub files: &'a [Limited],
    /// What the definition of the worker's type holds, or `None` where the type is none of Hive's.
    pub defined: Option<Defined<'a>>,
    /// The type of the worker, as its call names it.
    pub of: &'a WorkerType,
    /// Whether the worker runs in the cloud ([`super::Spawn::cloud`]).
    pub cloud: bool,
    /// Whether the call runs a script that starts workers ([`super::SCRIPT`]).
    pub script: bool,
    /// The model that the worker starts on where the call stays as it is: the one that the call
    /// names, or else the one of its definition or of its parent, and of a fork always the one of its
    /// parent. Of a type that does not read it is the one that the call names, where it names one. A
    /// short name stands as it is written, and is taken for the model that it gives ([`Self::gives`]).
    /// `None` where nobody knows it.
    pub asked: Option<&'a DialSetting>,
    /// The model whose price [`Limits::price`] says for one that has none of its own, or `None` where it
    /// has one or nobody knows any (`hive_router::budget::weigh::taken`).
    pub price_by: &'a dyn Fn(&DialSetting) -> Option<DialSetting>,
}

impl Known<'_> {
    /// What the words about its budgets are made of.
    fn about(&self) -> About<'_> {
        About {
            reader: Reader::Coordinator,
            at: self.at,
            project: self.request.project,
            files: self.files,
            limits: self.limits,
            price_by: self.price_by,
            gives: None,
        }
    }

    /// Why the placement of the worker is advised at each level and never applied, in words that follow
    /// the advice, or `None` where the call can be the one of its tier.
    fn only_advised(&self) -> Option<&'static str> {
        match self.of {
            WorkerType::Unread => Some(
                " The type that its call names does not read, so nobody can say which worker it starts, and the call stays as it is.",
            ),
            of if of.is_fork() => {
                Some(" A fork runs on the model of its session, whatever its call names.")
            }
            WorkerType::Plain | WorkerType::Named(_) => None,
        }
    }
}

/// What became of a spawn, for the coordinator and for the log.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Outcome {
    /// The answer to the spawn.
    pub becomes: Becomes,
    /// What the log records, or `None` where the outcome is no decision and no refusal, and where the
    /// log has no kind for the refusal (the module doc says of which).
    pub record: Option<Record>,
    /// The reached budget that refuses work of which nobody knows the tier. The log says of it that the
    /// budget is reached, as before a refusal, and holds no refusal, which would name the tier. `None` where
    /// [`Self::record`] has the refusal, and where no reached budget refuses the work.
    pub reached: Option<Box<ReachedBudget>>,
    /// What each budget that holds the work holds for the worker until it spends: the price of the
    /// model that it starts on, or `None` where it does not start, or where that price is not known.
    pub hold: Option<Money>,
    /// The budgets that hold the worker, each as it stood. The person is told where one of an account
    /// or of a run above could not be weighed ([`Holding::account`], [`Holding::runs`]).
    pub holding: Holding,
    /// Since when the money is held that alone refuses the worker, so that the person can be told of
    /// one that waits long. `None` where no such money refuses it.
    pub since: Option<Timestamp>,
    /// Whether the account of the worker could be held to the lists and the seals of its project.
    /// Where it could not, the person is told ([`OfLists`]).
    pub lists: OfLists,
    /// What nobody could hold the worker to, in words for the coordinator, where the call is rewritten
    /// and so has no room for them ([`super::NoteRule`]). An advice holds these words itself.
    pub unasked: Option<String>,
}

/// What the log records of a spawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Record {
    /// The decision, for the worker that the call started, once the result of the call names it:
    /// `placement.decided`.
    Decided(Box<Decided>),
    /// The refusal: `budget.reached` where one is reached and no event stands for it yet, then
    /// `budget.refused`.
    Refused(Box<Refusal>),
    /// The router has no tier for the worker, for this reason. The log has no kind for it, and holds
    /// the decision of the rule on the call: the caller says the reason in the log of the daemon.
    NotPlaced(NoPlacement),
    /// Nobody knows the routes of the project ([`Known::router`]). The caller says so as it says why the
    /// router has no tier.
    NoRoutes,
}

/// What becomes of a spawn, or `None` where Hive leaves it as it is.
pub fn outcome(known: &Known<'_>) -> Option<Outcome> {
    let (asked, parent) = asks(known)?;
    let Some(router) = known.router else {
        let held = asked.held(parent, None).or_else(|| asked.uncounted());
        return held.or_else(|| (!known.script).then(|| asked.no_routes()));
    };
    // A worker takes its parent's account and node, so the state holds neither.
    let state = State::new(known.at, known.harnesses, &[], &[]);
    let placed = place(router, known.request, &state, known.work, known.limits);
    let uncounted = asked.uncounted();
    if known.script || uncounted.is_some() {
        let held = asked.held(parent, tier_given(known.request, &placed));
        return held.or(uncounted);
    }
    // With no budget the router says the model of the tier that the rules give.
    let of_rules = router.route(known.request, &state).ok();
    let asked = Asks {
        of_tier: of_rules.map(|decision| decision.chosen().model.clone()),
        ..asked
    };
    match placed {
        Ok(placed) => asked.placed(&placed),
        Err(Refused::Budget {
            bound,
            tier,
            left_out,
            ..
        }) => Some(asked.over_budget(&bound, tier, &left_out)),
        Err(Refused::Held { bound, tier, .. }) => Some(asked.waits(&bound, tier)),
        Err(Refused::NoAccount {
            parent: Some(parent),
        }) => Some(asked.not_allowed(&parent, None)),
        Err(Refused::NotPlaced { why, .. }) => Some(asked.not_placed(why)),
        // A worker is refused by no file that does not read, and names the account of its parent
        // where one is known.
        Err(Refused::NoAccount { parent: None } | Refused::Unread { .. } | Refused::ByHand) => None,
    }
}

/// What becomes of the spawn while the files of the project make its launches wait, for the reason `why`
/// (the module doc). It is asked in the place of [`outcome`], with no router in `known`. `None` where
/// nothing does, as there, and for a call that runs a script where nothing else holds it.
pub fn waits(known: &Known<'_>, why: &Why) -> Option<Outcome> {
    let (asked, parent) = asks(known)?;
    let held = asked.held(parent, None).or_else(|| asked.uncounted());
    held.or_else(|| (!known.script).then(|| asked.waits_for_files(why)))
}

/// What a spawn is asked with, and the account of its session. `None` where nothing becomes of it: in a
/// session that the person started, in shadow, and for a request that is no worker's.
fn asks<'a>(known: &'a Known<'a>) -> Option<(Asks<'a>, Option<&'a AccountRef>)> {
    if !known.launched || known.level == Level::Shadow {
        return None;
    }
    let For::Worker { placement, .. } = &known.request.for_ else {
        return None;
    };
    let parent = account_of(placement);
    let asked = Asks {
        known,
        starts: Starts::of(known),
        holding: of_worker(known.work, known.limits, parent),
        lists: known.limits.lists(parent),
        of_tier: None,
    };
    Some((asked, parent))
}

/// The tier that the rules gave the work, before a budget lowered it, where they gave it one.
fn tier_given(request: &Request, placed: &Result<Placed, Refused>) -> Option<Tier> {
    match placed {
        Ok(placed) => {
            let chosen = placed.decision.chosen();
            Some(chosen.reason.downgraded_from.unwrap_or(chosen.tier))
        }
        Err(Refused::Budget { tier, .. } | Refused::Held { tier, .. }) => Some(*tier),
        Err(Refused::NotPlaced { why, .. }) => tier_of(request, why),
        Err(Refused::NoAccount { .. } | Refused::Unread { .. } | Refused::ByHand) => None,
    }
}

/// A worker whose spawn asks, with what holds it.
struct Asks<'a> {
    known: &'a Known<'a>,
    starts: Starts,
    holding: Holding,
    lists: OfLists,
    /// The model of the tier that the rules give the worker, before a budget lowers it, or `None` where
    /// they give none.
    of_tier: Option<DialSetting>,
}

/// The model that a worker starts on where its call stays as it is ([`Known::asked`]).
enum Starts {
    /// This one, by its id where the call names it by a short name that gives one.
    On(DialSetting),
    /// The one that this short name gives, and nobody can say which that is.
    Named(DialSetting),
    /// Nobody knows it.
    Unknown,
}

impl Starts {
    fn of(known: &Known<'_>) -> Self {
        // The workers of a script start on models that it names itself.
        let Some(asked) = known.asked.filter(|_| !known.script) else {
            return Self::Unknown;
        };
        if !NAMES.contains(&asked.as_str()) {
            return Self::On(asked.clone());
        }
        (known.gives)(asked.as_str()).map_or_else(|| Self::Named(asked.clone()), Self::On)
    }
}

impl Outcome {
    /// The same outcome with one sentence more in the words that the coordinator reads.
    fn saying(mut self, more: &str) -> Self {
        if let Becomes::Advised(text) | Becomes::Refused(text) = &mut self.becomes {
            text.push_str(more);
        }
        self
    }

    /// Whether the words that the coordinator reads hold these.
    fn says(&self, words: &str) -> bool {
        match &self.becomes {
            Becomes::Advised(text) | Becomes::Refused(text) => text.contains(words),
            Becomes::Defined | Becomes::Dial { .. } => false,
        }
    }
}

impl Asks<'_> {
    fn becomes(&self, becomes: Becomes, record: Option<Record>, hold: Option<Money>) -> Outcome {
        Outcome {
            becomes,
            record,
            reached: None,
            hold,
            holding: self.holding.clone(),
            since: None,
            lists: self.lists,
            unasked: None,
        }
    }

    /// The refusal of a worker that runs in the cloud, where a budget holds the work, or `None` where
    /// none does, for a worker that runs here, and at `advise`.
    fn uncounted(&self) -> Option<Outcome> {
        let standing = self.in_the_cloud()?;
        let text = format!(
            "Hive starts no worker here: {CLOUDED}, and {} holds this work. {HERE}",
            of(&self.known.about(), standing)
        );
        (self.known.level == Level::Enforce).then(|| self.stops(text, None))
    }

    /// The budget that holds the work of a worker that runs in the cloud, of several the one nearest to it:
    /// that of its run, else of its project, else of its account.
    fn in_the_cloud(&self) -> Option<&Standing> {
        self.holding.standing.first().filter(|_| self.known.cloud)
    }

    /// The problems of the project files where the limits are not known ([`apart`]).
    fn problems(&self) -> Apart<'_> {
        match self.known.limits.line {
            Line::Unread { problems, .. } => apart(problems),
            Line::Read(_) => Apart::default(),
        }
    }

    /// Why nobody knows the routes of the project ([`Known::router`]).
    fn why_no_routes(&self) -> &'static str {
        if self.problems().left_out.is_empty() {
            "nobody knows the routes of its project, since a file of them does not read, or the checkout of its session is of another project now"
        } else {
            "nobody knows the routes of its project, since its project files disagree"
        }
    }

    /// What of the limits nobody could ask for this worker, which starts all the same, in whole
    /// sentences, or `None` where each was asked.
    fn unasked(&self) -> Option<String> {
        let mut said = Vec::new();
        let mut of_account = Vec::new();
        match self.lists {
            OfLists::Asked => {}
            OfLists::Unknown => of_account.push("the accounts that its project allows"),
            OfLists::Unread => {
                let Apart {
                    left_out,
                    unread,
                    more,
                } = self.problems();
                said.extend(left_out.iter().map(|one| {
                    format!(
                        "{} So the worker was held to what each project file says that reads, and nobody knows whether more holds it. Who changed the file corrects it.",
                        out_of_the_tree(one)
                    )
                }));
                let files = by_file(&unread);
                // Nobody knows the budgets of that file either, nor whether a list above it holds.
                let one = files.len() < 2;
                let (says, above, each) = match one {
                    true => ("it says", "it", "the file"),
                    false => ("they say", "them", "each"),
                };
                let held = format!(
                    "the worker was held to no account and no budget that {says}, to no list of accounts above {above}, and maybe to no budget above {above} either. The person corrects {each}"
                );
                if unread.iter().any(|one| one.code != Code::Unreadable) {
                    let each = not_loaded(&unread).join(" ");
                    said.push(format!("{each} So {held}: {CHECK}."));
                } else if !files.is_empty() || left_out.is_empty() {
                    // Nothing in these files is wrong as far as anybody knows: they were not read at all.
                    let of_files = files.keys().all(|file| is_file(file));
                    let (many, reads) = match (one, of_files) {
                        (true, true) => (None, "does"),
                        (false, true) => (Some("The project files "), "do"),
                        (_, false) => (None, "do"),
                    };
                    // The first name begins the sentence. No name is changed once it is made: a folder may have
                    // such a word in its own name.
                    let names: Vec<String> = (files.keys().enumerate())
                        .map(|(n, file)| match many {
                            Some(_) => printable(file),
                            None => named(file, n == 0),
                        })
                        .collect();
                    let names = names.join(" and ");
                    let whys = files.iter().filter_map(|(file, of)| {
                        let why = printable(&of.first()?.message);
                        Some(format!(" {}: {why}.", printable(file)))
                    });
                    said.push(format!(
                        "{}{names} {reads} not read, so {held}.{}",
                        many.unwrap_or_default(),
                        whys.collect::<String>()
                    ));
                }
                said.extend(not_named(more));
            }
        }
        if self.holding.account == OfAccount::Unknown {
            of_account.push("the budgets of the accounts");
        }
        if !of_account.is_empty() {
            let to = of_account.join(" and to ");
            said.push(format!(
                "The account of this session is not known, so the worker was not held to {to}."
            ));
        }
        if self.holding.runs == OfRuns::Unknown {
            said.push(
                "A run above this one is not known, so the worker was not held to a budget that it may have."
                    .to_owned(),
            );
        }
        (!said.is_empty()).then(|| said.join(" "))
    }

    /// The worker does not start.
    fn stops(&self, reason: String, record: Option<Record>) -> Outcome {
        self.becomes(Becomes::Refused(reason), record, None)
    }

    /// The worker starts as it was asked for, and the coordinator reads what the router says. At
    /// `enforce` the model that it starts on has to fit in each budget. `tier` is the one that the
    /// rules gave it, where they gave one, and `refused` is why a budget refuses that tier, where one
    /// does and the placement is only advised, so that the worker goes on all the same.
    fn goes_on(
        &self,
        text: String,
        record: Option<Record>,
        tier: Option<Tier>,
        refused: Option<&str>,
    ) -> Outcome {
        let known = self.known;
        let price = match &self.starts {
            Starts::On(model) | Starts::Named(model) => (known.limits.price)(model),
            Starts::Unknown => UNPRICED,
        };
        let over = over(&self.holding.standing, price).filter(|_| known.level == Level::Enforce);
        let outcome = match over {
            None => {
                let hold = Money::from_micros(price).ok().filter(|_| !known.cloud);
                self.becomes(Becomes::Advised(text), record, hold)
            }
            Some(bound) => match bound.cure {
                Cure::Wait => self.stops_for_now(&bound),
                Cure::Price => {
                    let refusal = self.has_no_price(&bound.standing, tier.zip(refused));
                    if record != Some(Record::NoRoutes) {
                        return refusal;
                    }
                    // A tier would have given it a model.
                    let why = format!(" The router has no tier for it: {}.", self.why_no_routes());
                    let unasked = self.unasked().map(|more| format!(" {more}"));
                    return refusal.saying(&(why + &unasked.unwrap_or_default()));
                }
                Cure::Cap => self.refuses(&bound, tier, &[]),
            },
        };
        // Where another model's price was taken, the coordinator reads whose, and why, and once where the
        // tier has the same model.
        let weighed = match &self.starts {
            Starts::On(model) | Starts::Named(model) => self.weighed_by(model),
            Starts::Unknown => None,
        };
        let mut outcome = match weighed {
            Some(weighed) if !self.holding.standing.is_empty() && !outcome.says(&weighed) => {
                outcome.saying(&weighed)
            }
            _ => outcome,
        };
        if let Becomes::Advised(text) = &mut outcome.becomes {
            let clouded = self.in_the_cloud().map(|standing| {
                format!(
                    "But {CLOUDED}, and {} holds this work. {HERE}",
                    of(&self.known.about(), standing)
                )
            });
            for more in [clouded, self.unasked()].into_iter().flatten() {
                text.push(' ');
                text.push_str(&more);
            }
        }
        outcome
    }

    /// [`weighed_by`] of a model.
    fn weighed_by(&self, model: &DialSetting) -> Option<String> {
        weighed_by(&self.known.about(), model)
    }

    /// [`weighed_tier`] of the tier that the rules gave.
    fn weighed_tier(&self, bound: &Bound) -> String {
        weighed_tier(&self.known.about(), self.of_tier.as_ref(), bound)
    }

    /// The outcome of a worker that the router placed.
    fn placed(&self, placed: &Placed) -> Option<Outcome> {
        let known = self.known;
        let chosen = placed.decision.chosen();
        let mut text = advice(known, chosen, &placed.lowered);
        if let Some(bound) = placed.lowered.first() {
            text.push_str(&self.weighed_tier(bound));
        }
        match self.named(chosen) {
            Ok(becomes) if known.level == Level::Enforce => {
                let record = decided(placed, Level::Enforce, known.limits.zone)?;
                return Some(Outcome {
                    unasked: self.unasked(),
                    ..self.becomes(becomes, Some(record), placed.hold)
                });
            }
            Err(why) if known.level == Level::Enforce || known.only_advised().is_some() => {
                text.push_str(&why);
            }
            Ok(_) | Err(_) => {}
        }
        let record = decided(placed, Level::Advise, known.limits.zone)?;
        let tier = chosen.reason.downgraded_from.unwrap_or(chosen.tier);
        Some(self.goes_on(text, Some(record), Some(tier), None))
    }

    /// What the call becomes so that the worker runs at a placement, or why no call says it.
    fn named(&self, chosen: &Chosen) -> Result<Becomes, String> {
        if let Some(why) = self.known.only_advised() {
            return Err(why.to_owned());
        }
        let of_tier = Defined {
            model: &chosen.model,
            effort: chosen.effort.as_ref(),
        };
        let why = |no: &str| format!(" {no}, so the worker starts as it was asked for.");
        if self.known.cloud {
            return Err(why(
                "Nobody can say that the call sets this tier for a worker in the cloud",
            ));
        }
        // An effort that the harness does not know sets none, in a definition as little as in a call. A
        // definition may also say it as a whole number, which no call can name: that is advised on as
        // well, on purpose, since the tiers and what the harness declares know an effort by its name.
        let effort = match &chosen.effort {
            Some(effort) => {
                let effort = effort.as_str();
                let named = EFFORTS.iter().find(|one| **one == effort);
                let named = named
                    .ok_or_else(|| why(&format!("The harness has no effort of the name {effort}")));
                Some((*named?).to_owned())
            }
            None => None,
        };
        // A definition by a short name says no more than a call by it does.
        let model = chosen.model.as_str();
        let says = !NAMES.contains(&model) || (self.known.gives)(model).is_some();
        if self.known.defined == Some(of_tier) && says {
            return Ok(Becomes::Defined);
        }
        let name = self.short_name(&chosen.model);
        let model = name
            .ok_or_else(|| why("No name that a call can give is sure to start that model here"));
        Ok(Becomes::Dial {
            model: model?.to_owned(),
            effort,
        })
    }

    /// The short name by which the call names a model: the one that gives that model here, or the
    /// model itself where the tier has it by a short name. A name of which nobody can say what it gives
    /// names none, also where the tier has it: nobody knows then what the call sets.
    fn short_name(&self, model: &DialSetting) -> Option<&'static str> {
        NAMES.into_iter().find(|name| {
            let gives = (self.known.gives)(name);
            gives.is_some_and(|given| given == *model || model.as_str() == *name)
        })
    }

    /// The outcome of a worker whose tier a budget refused (the module doc says how the levels
    /// differ). Work that goes on is no refusal, so the log records none.
    fn over_budget(&self, bound: &Bound, tier: Tier, left_out: &[LeftOut]) -> Outcome {
        let applies = self.known.level == Level::Enforce && self.known.only_advised().is_none();
        let weighed = self.weighed_tier(bound);
        if applies || bound.standing.reached() {
            let outcome = self.refuses(bound, Some(tier), left_out);
            return outcome.saying(&weighed);
        }
        let why = why(&self.known.about(), bound, Some(tier)) + &weighed;
        let text = format!("The router would start no worker here: {why}");
        self.goes_on(text, None, Some(tier), Some(&why))
    }

    /// The worker is refused by a budget for good. `tier` is the one that the rules gave it, where they
    /// gave one, and the log names it. Without one it says that the budget is reached, and no more.
    fn refuses(&self, bound: &Bound, tier: Option<Tier>, left_out: &[LeftOut]) -> Outcome {
        let zone = self.known.limits.zone;
        let refusal =
            tier.map(|tier| Refusal::new(BudgetWork::Worker, tier, bound, left_out, zone));
        let alone = refusal.is_none().then(|| ReachedBudget::of(bound, zone));
        Outcome {
            reached: alone.map(Box::new),
            ..self.stops(
                format!(
                    "Hive starts no worker here: {}",
                    why(&self.known.about(), bound, tier)
                ),
                refusal.map(|refusal| Record::Refused(Box::new(refusal))),
            )
        }
    }

    /// The model that a call by a short name is weighed as here.
    fn of_name(&self, name: &str) -> Option<DialSetting> {
        (self.known.gives)(name).or_else(|| DialSetting::try_from(name.to_owned()).ok())
    }

    /// The price at which a call by a short name is weighed here.
    fn price_of(&self, name: &str) -> u64 {
        let model = self.of_name(name);
        model.map_or(UNPRICED, |model| (self.known.limits.price)(&model))
    }

    /// The worker is refused since nobody knows a price of the model that it starts on as it was asked
    /// for, and a budget holds it. The person gives a price to that model, or to one of the family of a
    /// short name. A call by another name helps where the price of that one fits in each budget, and is
    /// named where it does. `refused` is the tier that the rules gave the worker, with why a budget refuses
    /// it, where one does.
    fn has_no_price(&self, standing: &Standing, refused: Option<(Tier, &str)>) -> Outcome {
        let (leaves, price) = match &self.starts {
            Starts::On(model) => (
                format!(
                    "the model {} that it would start on has no price",
                    model.as_str()
                ),
                Some("The person gives that model a price"),
            ),
            Starts::Named(name) => (
                format!(
                    "nobody can say which model {} gives here, and none of that family has a price",
                    name.as_str()
                ),
                Some("The person gives a model of that family a price"),
            ),
            Starts::Unknown => (
                "nobody knows the model that it would start on".to_owned(),
                None,
            ),
        };
        let cure = match (price, self.other(refused)) {
            (Some(price), Ok(other)) => format!("{price}, or a {other}."),
            (Some(price), Err(_)) => format!("{price}."),
            (None, Ok(other)) => format!("A {other}."),
            (None, Err(why)) => why,
        };
        let (of, spent) = (
            of(&self.known.about(), standing),
            spent(&self.known.about(), standing),
        );
        let text = format!(
            "Hive starts no worker here: {leaves}, so {of} does not let it through, {spent}. {cure}"
        );
        self.stops(text, None)
    }

    /// The worker that starts here in the place of one whose model has no price, by the names of which
    /// its call has to have one. Else why none does.
    fn other(&self, refused: Option<(Tier, &str)>) -> Result<String, String> {
        if let Some((tier, why)) = refused {
            let tier = tier_name(tier);
            return Err(format!(
                "A worker of the tier {tier} does not start here either: {why}"
            ));
        }
        let over = |name: &str| over(&self.holding.standing, self.price_of(name));
        // Where the cheapest does not fit, none does.
        let cheapest = NAMES.into_iter().min_by_key(|name| self.price_of(name));
        let Some(bound) = cheapest.and_then(over) else {
            let fits = NAMES.into_iter().filter(|name| over(name).is_none());
            let names = one_of(&fits.collect::<Vec<_>>());
            let is = match self.known.of {
                WorkerType::Unread => " of a type that reads",
                of if of.is_fork() => " that is no fork",
                WorkerType::Plain | WorkerType::Named(_) => "",
            };
            return Ok(format!("worker{is} starts where its call names {names}"));
        };
        let why = match bound.cure {
            Cure::Price => return Err("The person gives the models a price.".to_owned()),
            Cure::Wait => why_it_waits(&self.known.about(), &bound),
            Cure::Cap => why(&self.known.about(), &bound, None),
        };
        let model = cheapest.and_then(|name| self.of_name(name));
        let weighed = model.and_then(|model| self.weighed_by(&model));
        Err(format!(
            "No model that its call can name fits either: {why}{}",
            weighed.unwrap_or_default()
        ))
    }

    /// The outcome of a worker whose tier only the money held for other work refuses.
    fn waits(&self, bound: &Bound, tier: Tier) -> Outcome {
        if self.known.level == Level::Enforce && self.known.only_advised().is_none() {
            return self.stops_for_now(bound).saying(&self.weighed_tier(bound));
        }
        let why = why_it_waits(&self.known.about(), bound) + &self.weighed_tier(bound);
        let text = format!("The router would start no worker here yet: {why}");
        self.goes_on(text, None, Some(tier), Some(&why))
    }

    /// The worker is refused for as long as the money is held. It is no refusal of the budget, so the
    /// log records none.
    fn stops_for_now(&self, bound: &Bound) -> Outcome {
        let reason = format!(
            "Hive starts no worker here yet: {} That money is free again as that work spends it or ends, so ask again when a worker has finished or that time is over, and not at once, or the person changes the budget.",
            why_it_waits(&self.known.about(), bound)
        );
        Outcome {
            since: bound.standing.held.map(|held| held.since),
            ..self.stops(reason, None)
        }
    }

    /// The outcome of a worker whose session runs on an account that the project may not use. `record`
    /// is what the caller hears where the worker goes on.
    fn not_allowed(&self, parent: &AccountRef, record: Option<Record>) -> Outcome {
        let known = self.known;
        let of = of_list(known.files, known.limits.listed(parent));
        let why = format!(
            "this session runs on an account that its project does not allow, and a worker runs on the account of its session. The person changes the accounts of the project, or the work goes on in a session on another account.{}",
            stands("The accounts of the project stand in", &of)
        );
        if known.level == Level::Enforce {
            self.stops(format!("Hive starts no worker here: {why}"), None)
        } else {
            let text = format!("The router would start no worker here: {why}");
            self.goes_on(text, record, None, None)
        }
    }

    /// The refusal of work that a reached budget holds, whatever it costs, or `None` where no budget is
    /// reached. `tier` is the one that the rules gave it: without one no record says that the budget
    /// refused it.
    fn reached(&self, tier: Option<Tier>) -> Option<Outcome> {
        let mut standing = self.holding.standing.iter();
        let bound = Bound {
            standing: *standing.find(|one| one.reached())?,
            pin: None,
            cure: Cure::Cap,
        };
        Some(self.refuses(&bound, tier, &[]))
    }

    /// What holds work that no router places, for the same reasons and in the same order as work that
    /// one does: a reached budget, then the lists and the seals of the accounts. `None` where neither
    /// does.
    fn held(&self, parent: Option<&AccountRef>, tier: Option<Tier>) -> Option<Outcome> {
        self.reached(tier).or_else(|| {
            let known = self.known;
            let parent = parent.filter(|one| known.limits.rules_out(Some(one)))?;
            let record = known.router.is_none().then_some(Record::NoRoutes);
            Some(self.not_allowed(parent, record))
        })
    }

    /// The outcome of a worker of whose project nobody knows the routes, where nothing else holds it.
    fn no_routes(&self) -> Outcome {
        let text = format!(
            "The router places this worker nowhere, so it starts as it was asked for: {}.",
            self.why_no_routes()
        );
        self.goes_on(text, Some(Record::NoRoutes), None, None)
    }

    /// The outcome of a worker while the files of the project make its launches wait. A pin may stand in the file that
    /// is to be mended, so the words leave that to the person. A run stays in the project of its start, so where the
    /// file reads and declares another project, only a new session there is of that one. Where the files disagree, the
    /// words name each file that is left out with the other one and what the two say otherwise. A session that began
    /// while the files left its project open is of no project, or of another one, so mended files help a new one alone.
    /// The words say so for each reason but a router file that never loaded, which says nothing of a project. Where the
    /// file is gone for good, as one that the person moved into the home, it does not come back, and the daemon waits for
    /// it by the checkouts that the home keeps.
    fn waits_for_files(&self, why: &Why) -> Outcome {
        let said = format!("{why}, so nobody knows which rule holds this work.");
        if self.known.level == Level::Enforce && self.known.only_advised().is_none() {
            let mut words = vec![format!("Hive starts no worker here yet: {said}")];
            let Apart {
                left_out,
                unread,
                more,
            } = self.problems();
            words.extend(left_out.iter().copied().map(out_of_the_tree));
            words.extend(not_loaded(&unread));
            words.extend(not_named(more));
            let check = check(&unread);
            words.extend((!check.is_empty()).then(|| check.trim_start().to_owned()));
            let leaves_its_project_open = match why {
                Why::NeverLoaded { .. } => !left_out.is_empty(),
                Why::Unknown { .. }
                | Why::Undeclared { .. }
                | Why::Disagree
                | Why::Moved { .. }
                | Why::Forgotten { .. } => true,
            };
            let then = if leaves_its_project_open {
                "Tell the person, who mends it. The same call starts the worker then where this session is filed under the project of its folder. One that began while the files stood so may not be, and a new session there is needed for it."
            } else {
                "Tell the person, who mends it: the same call starts the worker then."
            };
            words.push(then.to_owned());
            if left_out.is_empty() && matches!(why, Why::Unknown { .. }) {
                words.push("Where that file reads and declares another project now, a new session there is placed by it. Where the person took it away for good, the person takes the entry of its checkout out of checkouts.json in the home while the daemon is stopped, and starts a new session there.".to_owned());
            }
            return self.stops(words.join(" "), Some(Record::NoRoutes));
        }
        let text = format!("The router would start no worker here yet: {said}");
        self.goes_on(text, Some(Record::NoRoutes), None, None)
    }

    /// The outcome of a worker that the router has no tier for.
    fn not_placed(&self, why: NoPlacement) -> Outcome {
        let text = format!(
            "The router places this worker nowhere, so it starts as it was asked for: {}.",
            nowhere(&why)
        );
        let tier = tier_of(self.known.request, &why);
        self.goes_on(text, Some(Record::NotPlaced(why)), tier, None)
    }
}

/// How many files of each kind the words name. The person may have many old clones of a project.
const MOST_NAMED: usize = 5;

/// The problems of project files that the words say ([`apart`]).
#[derive(Default)]
pub(super) struct Apart<'a> {
    /// Those of the files that the tree of the projects leaves out.
    pub left_out: Vec<&'a Problem>,
    /// Those of the files that do not load.
    pub unread: Vec<&'a Problem>,
    /// How many files more there are, of which the words say nothing else.
    pub more: usize,
}

/// The problems of project files: of the files that the tree of the projects leaves out, since they
/// disagree with another one or name a parent that none declares, one of each code for a file, and of
/// those that do not load, each once.
///
/// A tag that is written twice has the code of two projects at one path. The tree knows only files that load,
/// so where a file has an error of another kind as well, that code is of a file that does not.
///
/// Of each of the two it gives the files that come first, at most [`MOST_NAMED`]: those of the checkout of the work do.
pub(super) fn apart(problems: &[Problem]) -> Apart<'_> {
    let (mut left_out, mut unread): (Vec<&Problem>, Vec<&Problem>) = Default::default();
    let is_of_the_tree = |one: &Problem| {
        matches!(
            one.code,
            Code::DuplicateId | Code::DuplicateName | Code::UnknownParent
        )
    };
    let wrong = |one: &&Problem| one.severity == Severity::Error && !is_of_the_tree(one);
    let wrong: Vec<&str> = (problems.iter().filter(wrong))
        .map(|one| one.file.as_str())
        .collect();
    for one in problems {
        let is_a_tag = one.code == Code::DuplicateName && wrong.contains(&one.file.as_str());
        if is_of_the_tree(one) && !is_a_tag {
            let of = |known: &&Problem| (&known.file, known.code) == (&one.file, one.code);
            if !left_out.iter().any(of) {
                left_out.push(one);
            }
        } else if !unread.contains(&one) {
            unread.push(one);
        }
    }
    let files = |of: &[&Problem]| {
        let files: BTreeSet<String> = of.iter().map(|one| one.file.clone()).collect();
        files
    };
    let all = &files(&left_out) | &files(&unread);
    for of in [&mut left_out, &mut unread] {
        let mut said: Vec<&str> = Vec::new();
        of.retain(|one| {
            let is_new = !said.contains(&one.file.as_str());
            if is_new && said.len() < MOST_NAMED {
                said.push(&one.file);
            }
            said.contains(&one.file.as_str())
        });
    }
    let said = &files(&left_out) | &files(&unread);
    Apart {
        left_out,
        unread,
        more: all.len() - said.len(),
    }
}

/// The sentence of the files that the words do not name, or `None` where they name each.
pub(super) fn not_named(more: usize) -> Option<String> {
    match more {
        0 => None,
        1 => Some("1 more project file is not named here.".to_owned()),
        more => Some(format!("{more} more project files are not named here.")),
    }
}

/// Where a person reads every problem of a file that does not load, in whole words within a sentence. The file may lie
/// in another checkout than the work does, and in that of the work the command shows nothing of it. A file that the
/// tree of the projects leaves out may stand beside it, of which the sentence promises nothing.
const CHECK: &str = "`hive check`, run in the folder of the checkout that such a file lies in, shows every problem of it, with its line";

/// [`CHECK`] as a sentence behind others, where `unread` has a file in which something is wrong. That command
/// reads the home and one checkout. So it shows nothing of two checkouts that disagree, nor of a checkout that is
/// not loaded yet, and of a file that could not be opened the reason itself says all.
pub(super) fn check(unread: &[&Problem]) -> String {
    let is_shown = unread.iter().any(|one| one.code != Code::Unreadable);
    if is_shown {
        format!(" {CHECK}.")
    } else {
        String::new()
    }
}

/// The sentence about a file that the tree of the projects leaves out.
pub(super) fn out_of_the_tree(one: &Problem) -> String {
    let line = match (one.line, one.column) {
        (1, 1) => String::new(),
        (line, _) => format!(" (line {line})"),
    };
    format!(
        "The project file {} is left out of the tree of the projects: {}{line}.",
        printable(&one.file),
        printable(&one.message)
    )
}

/// Whether a problem stands at a project file, and not at a folder that may hold some, or at the registry as a
/// whole.
fn is_file(named: &str) -> bool {
    let ending = Path::new(named).extension();
    ending.is_some_and(|of| of.eq_ignore_ascii_case("toml"))
}

/// The project file or the folder of project files `file`, in the words of a sentence that may begin with it.
fn named(file: &str, begins: bool) -> String {
    let the = if begins { "The" } else { "the" };
    let what = if is_file(file) { "file" } else { "files in" };
    format!("{the} project {what} {}", printable(file))
}

/// A sentence for each file that does not load, in the order of their names: what is wrong with it, by
/// its first problem, as `hive check` says it, and how many more there are. A problem never repeats a
/// text of its file ([`hive_registry::problem`]), so no value of one stands here, and the name of a file
/// is written so that it can neither break the line nor turn it around.
pub(super) fn not_loaded(problems: &[&Problem]) -> Vec<String> {
    let sentence = |(file, of): (&str, Vec<&Problem>)| {
        // A warning keeps no file from loading, so it is the first only where nothing else is said.
        let errors = of.iter().find(|one| one.severity == Severity::Error);
        let first = errors.or(of.first())?;
        // What stands at a folder, or at the registry as a whole, says itself what it is about.
        let is_known = if is_file(file) {
            "does not load"
        } else {
            "are not known"
        };
        let what = format!("{} {is_known}", named(file, true));
        // A folder has no line that is wrong, nor has a file that was not opened, or not to its end.
        let is_whole = match first.code {
            Code::Unreadable | Code::TooLarge | Code::LeavesCheckout => {
                (first.line, first.column) == (1, 1)
            }
            _ => !is_file(file),
        };
        let line = match is_whole {
            true => String::new(),
            false => format!(" (line {})", first.line),
        };
        // The last problem of a file with very many counts those that are not said each.
        let is_cut = of.iter().any(|one| one.code == Code::LeftOut);
        let more = match (is_cut, of.len() - 1) {
            (_, 0) => String::new(),
            (false, 1) => ", and it has 1 more problem".to_owned(),
            (false, more) => format!(", and it has {more} more problems"),
            (true, more) => format!(", and it has more than {} more problems", more - 1),
        };
        Some(format!(
            "{what}: {}{line}{more}.",
            printable(&first.message)
        ))
    };
    by_file(problems).into_iter().filter_map(sentence).collect()
}

/// The problems of each file, the files in the order of their names.
fn by_file<'a>(problems: &[&'a Problem]) -> BTreeMap<&'a str, Vec<&'a Problem>> {
    let mut files: BTreeMap<&str, Vec<&Problem>> = BTreeMap::new();
    for one in problems {
        files.entry(&one.file).or_default().push(one);
    }
    files
}

/// The record of a decision at a level, with what it was held to.
fn decided(placed: &Placed, level: Level, zone: &Zone) -> Option<Record> {
    let decided = placed.decision.clone().record(level).ok()?;
    let decided = decided.within(limits_of(placed, zone));
    Some(Record::Decided(Box::new(decided)))
}

/// The sentence that says whose price was taken for a model, and why, or `None` where it has its own or
/// nobody knows any.
fn weighed_by(about: &About<'_>, model: &DialSetting) -> Option<String> {
    let by = (about.price_by)(model)?;
    let (model, by) = (model.as_str(), by.as_str());
    Some(if NAMES.contains(&model) {
        format!(
            " Nobody can say which model {model} gives here, so it is weighed at the price of {by}."
        )
    } else {
        format!(
            " The model {model} has no price, so it is weighed at the price of {by} until it has one."
        )
    })
}

/// The same of the model of the tier that the rules gave, where a budget holds the tier for what it
/// costs, or nothing. A budget that is reached holds it whatever it costs.
pub(super) fn weighed_tier(
    about: &About<'_>,
    of_tier: Option<&DialSetting>,
    bound: &Bound,
) -> String {
    let Some(model) = of_tier.filter(|_| !bound.standing.reached()) else {
        return String::new();
    };
    let name = model.as_str();
    // The router takes a short name for the family, also where the call would give one model of it.
    let of_name = NAMES.contains(&name).then(|| (about.price_by)(model));
    match of_name {
        Some(by) => by.map(|by| {
            format!(
                " The tier names its model as {name} alone, so it is weighed at the price of {}.",
                by.as_str()
            )
        }),
        None => weighed_by(about, model),
    }
    .unwrap_or_default()
}

/// Why the router places the work nowhere.
pub(super) fn nowhere(why: &NoPlacement) -> String {
    match why {
        NoPlacement::NoHarness { needs, tier } => {
            let needs = if needs.is_empty() {
                ""
            } else {
                "what it needs and "
            };
            format!(
                "its harness does not have {needs}a model of the tier {}",
                tier_name(*tier)
            )
        }
        other => other.to_string(),
    }
}

/// Why the work waits for money that is held for other work, since when it is held, and how long that may last.
pub(super) fn why_it_waits(about: &About<'_>, bound: &Bound) -> String {
    let standing = &bound.standing;
    format!(
        "{} holds {} for work that has started and has not spent yet, and leaves too little for it, {}.{}",
        of(about, standing),
        said(held(standing)),
        amounts(about, standing),
        since_when(standing.held, about.at),
    )
}

/// The sentence that says since when `held` is held at `at`, and how long it counts at the most ([`HELD_FOR`]): the
/// work that it is held for may never have started, and then nothing else ends it. Nothing where nothing is held.
pub(super) fn since_when(held: Option<Held>, at: Timestamp) -> String {
    const MINUTE: u64 = 60_000;
    let Some(held) = held else {
        return String::new();
    };
    // A clock that was set back since then says no time.
    let ago = match at
        .since(held.since)
        .map_or(0, |away| away.as_millis() / MINUTE)
    {
        0 => "less than a minute".to_owned(),
        1 => "1 minute".to_owned(),
        minutes => format!("{minutes} minutes"),
    };
    format!(
        " The oldest of what is held was taken {ago} ago, and none of it counts for longer than {} minutes.",
        HELD_FOR / MINUTE
    )
}

/// The sentence that names the files of a limit, or nothing where none is known.
pub(super) fn stands(what: &str, files: &[&str]) -> String {
    if files.is_empty() {
        String::new()
    } else {
        let files: Vec<String> = files.iter().copied().map(printable).collect();
        format!(" {what} {}.", files.join(" and "))
    }
}

/// Some names, of which one is to be taken.
fn one_of(names: &[&str]) -> String {
    match names {
        [first @ .., last] if !first.is_empty() => format!("{} or {last}", first.join(", ")),
        _ => names.concat(),
    }
}

/// The word of a tier.
fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
        Tier::Max => "max",
    }
}

/// The advice for a placement: the tier with its model, what gave it, and what lowered it.
fn advice(known: &Known<'_>, chosen: &Chosen, lowered: &[Bound]) -> String {
    let source = match &chosen.reason.tier {
        TierSource::Rule { rule, .. } => format!("the rule {}", rule.as_str()),
        TierSource::Escalation { rule, .. } => format!("the ladder of the rule {}", rule.as_str()),
        _ => "the default of the routes".to_owned(),
    };
    let lowered = match chosen.reason.downgraded_from {
        Some(from) => {
            let each = lowered.iter().map(|bound| lowers(&known.about(), bound));
            let each = each.collect::<Vec<_>>().join(", and ");
            format!(", which gives {}. That is lowered: {each}", tier_name(from))
        }
        None => String::new(),
    };
    format!(
        "The router places this worker at the tier {}, the model {}, by {source}{lowered}.",
        tier_name(chosen.tier),
        chosen.model.as_str(),
    )
}

/// How a budget lowers a tier.
fn lowers(about: &About<'_>, bound: &Bound) -> String {
    let standing = &bound.standing;
    let of = of(about, standing);
    let why = match bound.cure {
        Cure::Cap => format!("{of} leaves too little for it"),
        Cure::Price => format!("its model has no price, and {of} lets no such model through"),
        Cure::Wait => format!(
            "{of} holds {} for work that has started and has not spent yet",
            said(held(standing))
        ),
    };
    match estimated(about, standing) {
        Some(estimated) => format!("{why}, with {estimated} counted in"),
        None => why,
    }
}

/// What a budget holds for other work.
fn held(standing: &Standing) -> Money {
    standing.held.map_or(Money::ZERO, |held| held.money)
}

/// The budget that a sentence is about. That of another project than the one of the work, as of one above
/// it, is named by a file of that project, or by its id where none is loaded. That which the launch gives its run
/// is named as such, unless a file gives each run the same cap.
pub(super) fn of(about: &About<'_>, standing: &Standing) -> String {
    let budget = &standing.budget;
    let project = match budget.place {
        Place::Run(_) if about.gives == Some(*budget) && of_cap(about.files, budget).is_empty() => {
            return "the budget that this launch gives its run".to_owned();
        }
        Place::Run(_) => return "the budget of the run".to_owned(),
        Place::Account(_) => return "the budget of the account's day".to_owned(),
        Place::Project(project) if project == about.project => {
            return "the budget of the project's day".to_owned();
        }
        Place::Project(project) => project,
    };
    let mut files = about.files.iter().filter(|one| one.project == project);
    let file = files.find_map(|one| one.files.first());
    let named = file.map_or_else(
        || project.to_string(),
        |one| format!("of {}", printable(&one.file)),
    );
    format!("the budget of the day of the project {named}")
}

/// A cent, in micro-dollars.
const CENT: u64 = 10_000;

/// An amount as every page of Hive says it, which cuts it to the cent. What is less than a cent and not
/// nothing is said as that, so that nobody reads of a small budget that it is nothing.
fn said(money: Money) -> String {
    if (1..CENT).contains(&money.micros()) {
        return "less than $0.01".to_owned();
    }
    words::money(&CostSum {
        money,
        ..CostSum::default()
    })
}

/// What of a budget is spent, and what is held of it for other work where any is.
fn spent(about: &About<'_>, standing: &Standing) -> String {
    let other = match held(standing) {
        Money::ZERO => String::new(),
        money => format!(", and {} held for other work", said(money)),
    };
    format!("{}{other}", amounts(about, standing))
}

/// What a budget has spent of its cap: the money that is known, and the estimate of the rest beside it
/// and named as one.
pub(super) fn amounts(about: &About<'_>, standing: &Standing) -> String {
    let (spent, cap) = (said(standing.spent.money), said(standing.budget.cap));
    if let Some(estimated) = estimated(about, standing) {
        return format!("{spent} of {cap} spent, and {estimated}");
    }
    let least = if standing.spent.is_whole() {
        String::new()
    } else {
        format!("at least, with {}, ", unknown(standing))
    };
    format!("{least}{spent} of {cap} spent")
}

/// The estimate of what the requests of unknown cost of a budget cost, with the models that have no
/// price and those whose price was taken, or `None` where nothing is estimated. The count is of all of those
/// requests, also of the ones whose tokens nobody knows, which weigh nothing.
fn estimated(about: &About<'_>, standing: &Standing) -> Option<String> {
    let estimate = standing.spent.estimate;
    (estimate > Money::ZERO).then(|| {
        let named = unpriced(about, standing).into_iter().map(|one| {
            let model = one.model.as_ref();
            let model = model.map_or("no model named", DialSetting::as_str);
            match &one.by {
                Some(by) => format!("{model} at the price of {}", by.as_str()),
                None => model.to_owned(),
            }
        });
        let models = match named.collect::<Vec<_>>().join(", ") {
            models if models.is_empty() => models,
            models => format!(" ({models})"),
        };
        format!(
            "an estimated {} by the tokens that are known of {}{models}",
            said(estimate),
            unknown(standing)
        )
    })
}

/// The requests of unknown cost of a budget.
fn unknown(standing: &Standing) -> String {
    match standing.spent.unpriced.get() {
        1 => "1 request of unknown cost".to_owned(),
        many => format!("{many} requests of unknown cost"),
    }
}

/// The models of the requests of a budget that have no price.
pub(super) fn unpriced(about: &About<'_>, standing: &Standing) -> Vec<Unpriced> {
    let (place, day) = (standing.budget.place, standing.day);
    about.limits.spending.unpriced(place, day)
}

/// Why a budget refuses the work. `tier` is the one that the rules gave it, where
/// they gave one, and only the model of a tier is refused here for its price.
pub(super) fn why(about: &About<'_>, bound: &Bound, tier: Option<Tier>) -> String {
    let standing = &bound.standing;
    let of_price = tier.filter(|_| bound.cure == Cure::Price);
    // Where the money that is known leaves something, a price that takes the place of the estimate may
    // let the work through too.
    let spent_by_estimate =
        standing.spent.estimate > Money::ZERO && standing.spent.money < standing.budget.cap;
    let unpriced = unpriced(about, standing).into_iter();
    let models = unpriced.filter_map(|one| one.model.filter(|_| spent_by_estimate));
    let models: Vec<String> = models.map(|model| model.as_str().to_owned()).collect();
    let [person, inside, changes, gives] = about.reader.person();
    let cap = if models.is_empty() {
        format!("{changes} the budget")
    } else {
        format!(
            "{changes} the budget, or {gives} {} a price in the place of the estimate",
            models.join(" and ")
        )
    };
    // A budget of a day begins again with the next one.
    let next_day = if standing.day.is_some() {
        ", or the work waits for the next day"
    } else {
        ""
    };
    let cap = format!("{cap}{next_day}");
    let cure = match of_price {
        Some(_) => format!("{gives} that model a price"),
        None => cap.clone(),
    };
    let person = match (&bound.pin, tier) {
        (Some(pin), Some(tier)) => format!(
            "The pin {} holds the tier {}: {inside} {changes} the pin or {cure}.",
            pin.rule.as_str(),
            tier_name(tier)
        ),
        _ => format!("{person} {cure}."),
    };
    let (of, spent) = (of(about, standing), spent(about, standing));
    let file = stands(
        "The budget stands in",
        &of_cap(about.files, &standing.budget),
    );
    if let Some(tier) = of_price {
        let tier = tier_name(tier);
        // A price alone lets nothing through a budget that is reached.
        let reached = if standing.reached() {
            format!(" The budget is reached as well, so {inside} also {cap}.{file}")
        } else {
            String::new()
        };
        return format!(
            "the model of the tier {tier} has no price, so {of} does not let it through, {spent}. {person}{reached}"
        );
    }
    format!("{of} leaves too little for it, {spent}. {person}{file}")
}

#[cfg(test)]
mod tests;
