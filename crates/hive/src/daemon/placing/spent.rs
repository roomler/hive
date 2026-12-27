//! What each place of a budget has spent, from the lines of cost of the daemon ([`Spends`]), and
//! what is held of it for the work that was placed and has not spent yet ([`Holds`]). Together they
//! are the [`Spending`] that the enforcement weighs a budget by ([`Weighed`]).
//!
//! - **A line** of cost holds what one session spent on one day in a run of a project on an account
//!   (`hive_api::contract::cost::CostLine`), at the price of the model that answered, whatever model
//!   was asked for. The daemon reads the lines of memory and of the rows of what folded as every
//!   view of cost does (`Views::cost_lines`), each request once.
//! - **A run** spends what its own lines say and what those of each run below it say, over their
//!   lives; **a project** what the lines say whose work it holds (`super::line`), its own and those of
//!   each project below it, on each day; **an account** what its lines say on each day. A line of a run whose parents name each other in a
//!   ring counts once in each run of the ring.
//! - **A request that no line holds yet**, since the start of its run did not come, is in no run, no
//!   project and no account, and so in no budget, until that start comes.
//! - **A request of unknown cost** is estimated by its tokens and the prices in force at the spawn
//!   (`hive_router::budget::weigh`), whoever made it, a coordinator or a worker. A line holds the tokens
//!   of all of its requests together, so what those with a price cost is taken off. A line with no
//!   tokens is estimated at nothing, and its requests stand in the count alone.
//! - **A sum past the largest amount** is that amount, which leaves nothing of any budget.
//!
//! **A hold** is taken when a worker is called, in the step that reads what is held, and is known by the
//! id of the call. It has no agent until the result of the call names the worker: of a worker that its
//! caller waits for that is at its end, so what it holds stands beside what it spends until then, which
//! is on the safe side. It ends as the page of the budgets says (`hive_router::budget`, What is
//! held): the worker's first request is counted, it ended, it never started, or its time is over.
//! The daemon keeps no list of the ends to come. It asks of each hold, over the projections by which
//! it reads the spend, whether one of the first two is so ([`Holds::settle`]), so that a request
//! ends the hold of its worker in the reading that counts it and in no other. A run that took in the one of a hold
//! since counts what is spent there, so what is held stands in its budgets as well ([`Holds::follow`]).

use std::collections::BTreeMap;

use hive_api::contract::cost::CostLine;
use hive_core::cost::{Count, MAX_EXACT, Money};
use hive_core::id::{AccountId, AgentId, ExternalId, ProjectId, RunId, SessionId};
use hive_core::placement::{AccountRef, DialSetting};
use hive_core::time::Timestamp;
use hive_router::budget::weigh::Rates;
use hive_router::budget::{
    Above, HELD_FOR, Held, Hold, Place, Spending, Spent, Unpriced, held, line,
};
use hive_store::projections::cost::day::{Day, Zone};

use super::line::Lines;
use super::prices::Prices;

/// What the lines of cost sum to for each place.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Spends {
    runs: BTreeMap<RunId, Sum>,
    projects: BTreeMap<(ProjectId, Day), Sum>,
    accounts: BTreeMap<(AccountId, Day), Sum>,
}

/// What a place has spent, with each model of its requests of unknown cost that has no price now and
/// the one by whose prices those are estimated.
#[derive(Clone, PartialEq, Debug)]
struct Sum {
    spent: Spent,
    unpriced: BTreeMap<Option<String>, Option<DialSetting>>,
}

impl Spends {
    /// The sums of `lines`. `above` says what stands above a run, `held` which projects hold the work of
    /// a run of a project, `zone` is the one of the installation, in which a day is counted, and
    /// `prices` what a request of unknown cost is estimated by.
    pub fn of(
        lines: &[CostLine],
        above: &dyn Fn(RunId) -> Above,
        held: &Lines,
        zone: &Zone,
        prices: Prices<'_>,
    ) -> Self {
        let mut spends = Self::default();
        let mut runs: BTreeMap<RunId, Vec<RunId>> = BTreeMap::new();
        let mut up: BTreeMap<(RunId, ProjectId), Vec<ProjectId>> = BTreeMap::new();
        let mut rates = BTreeMap::new();
        for one in lines {
            let sum = sum_of(one, prices, &mut rates);
            let day = zone.day(one.last_at);
            for run in runs
                .entry(one.run)
                .or_insert_with(|| line(one.run, above).0)
            {
                add(&mut spends.runs, *run, &sum);
            }
            for project in up
                .entry((one.run, one.project))
                .or_insert_with(|| held.of(one.run, one.project))
            {
                add(&mut spends.projects, (*project, day), &sum);
            }
            if let Some(AccountRef::Listed { account }) = &one.account {
                add(&mut spends.accounts, (*account, day), &sum);
            }
        }
        spends
    }

    /// Adds to what `place` spent on `day`, or over its life where it is a run: `money`, in micro-dollars,
    /// and what the lines of each model of `open` spent, which hold a request of unknown cost.
    pub fn put(
        &mut self,
        (place, day): (Place, Day),
        money: u128,
        open: impl Iterator<Item = (Option<DialSetting>, Weight)>,
        prices: Prices<'_>,
    ) {
        let whole = Sum {
            spent: Spent {
                money: exact(money),
                ..Spent::NONE
            },
            unpriced: BTreeMap::new(),
        };
        let open = open.map(|(model, weight)| Sum {
            spent: weight.spent(),
            unpriced: unpriced(model.as_ref(), &weight.rates, prices),
        });
        for sum in core::iter::once(whole).chain(open) {
            match place {
                Place::Run(run) => add(&mut self.runs, run, &sum),
                Place::Project(project) => add(&mut self.projects, (project, day), &sum),
                Place::Account(account) => add(&mut self.accounts, (account, day), &sum),
            }
        }
    }
}

/// What one line spent, with the estimate of its requests of unknown cost. `rates` keeps the rates of
/// each model that a line before it named.
fn sum_of(line: &CostLine, prices: Prices<'_>, rates: &mut BTreeMap<Option<String>, Rates>) -> Sum {
    if line.amounts.cost.unpriced == Count::ZERO {
        return Sum {
            spent: weighed(line, &Rates::default()),
            unpriced: BTreeMap::new(),
        };
    }
    let model = line.model.as_ref();
    let rates = rates
        .entry(name_of(model))
        .or_insert_with(|| prices.rates(model));
    Sum {
        spent: weighed(line, rates),
        unpriced: unpriced(model, rates, prices),
    }
}

/// What one line spent, its requests of unknown cost at `rates`, those of its model.
fn weighed(line: &CostLine, rates: &Rates) -> Spent {
    let amounts = &line.amounts;
    let known = Spent {
        money: amounts.cost.money,
        unpriced: amounts.cost.unpriced,
        estimate: Money::ZERO,
    };
    Spent {
        estimate: rates.estimate(&amounts.tokens, amounts.requests, &known),
        ..known
    }
}

/// A model with no price now, by its name, with the one by whose prices its requests are estimated.
fn unpriced(
    model: Option<&DialSetting>,
    rates: &Rates,
    prices: Prices<'_>,
) -> BTreeMap<Option<String>, Option<DialSetting>> {
    let is_priced = model.is_some_and(|model| prices.has(model));
    let named = (!is_priced).then(|| (name_of(model), rates.by().cloned()));
    named.into_iter().collect()
}

/// The name of a model.
pub fn name_of(model: Option<&DialSetting>) -> Option<String> {
    model.map(|model| model.as_str().to_owned())
}

/// An amount as a sum of the API holds it, where one past the largest is that one.
fn exact(micros: u128) -> Money {
    let micros = u64::try_from(micros).map_or(MAX_EXACT, |micros| micros.min(MAX_EXACT));
    Money::from_micros(micros).unwrap_or(Money::ZERO)
}

/// What lines of one model with a request of unknown cost spent at the rates of that model, in amounts
/// that are never cut, so that a line that goes takes out what it gave.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Weight {
    /// The rates of the model.
    pub rates: Rates,
    money: u128,
    unpriced: u128,
    estimate: u128,
}

impl Weight {
    /// What `lines` spent.
    pub fn of<'l>(rates: Rates, lines: impl Iterator<Item = &'l CostLine>) -> Self {
        let mut weight = Self {
            rates,
            ..Self::default()
        };
        lines.for_each(|line| weight.put(line));
        weight
    }

    /// Adds what a line spent.
    pub fn put(&mut self, line: &CostLine) {
        let spent = weighed(line, &self.rates);
        self.money += u128::from(spent.money.micros());
        self.unpriced += u128::from(spent.unpriced.get());
        self.estimate += u128::from(spent.estimate.micros());
    }

    /// Takes out what a line that was put in spent.
    pub fn take_out(&mut self, line: &CostLine) {
        let spent = weighed(line, &self.rates);
        let less = |sum: &mut u128, one: u64| *sum = sum.saturating_sub(u128::from(one));
        less(&mut self.money, spent.money.micros());
        less(&mut self.unpriced, spent.unpriced.get());
        less(&mut self.estimate, spent.estimate.micros());
    }

    fn spent(&self) -> Spent {
        let unpriced = u64::try_from(self.unpriced).map_or(MAX_EXACT, |one| one.min(MAX_EXACT));
        Spent {
            money: exact(self.money),
            unpriced: Count::new(unpriced).unwrap_or(Count::ZERO),
            estimate: exact(self.estimate),
        }
    }
}

/// Adds what a line says to the sum of a place.
fn add<K: Ord>(sums: &mut BTreeMap<K, Sum>, key: K, line: &Sum) {
    let sum = sums.entry(key).or_insert(Sum {
        spent: Spent::NONE,
        unpriced: BTreeMap::new(),
    });
    let most = |one: u64, other: u64| one.saturating_add(other).min(MAX_EXACT);
    let money = |one: Money, other: Money| {
        Money::from_micros(most(one.micros(), other.micros())).unwrap_or(one)
    };
    let unpriced = most(sum.spent.unpriced.get(), line.spent.unpriced.get());
    sum.spent = Spent {
        money: money(sum.spent.money, line.spent.money),
        unpriced: Count::new(unpriced).unwrap_or(sum.spent.unpriced),
        estimate: money(sum.spent.estimate, line.spent.estimate),
    };
    let models = line.unpriced.iter();
    sum.unpriced
        .extend(models.map(|(model, by)| (model.clone(), by.clone())));
}

/// What is held for one worker.
#[derive(Clone, PartialEq, Debug)]
pub struct Holder {
    /// The session that called the worker.
    session: SessionId,
    /// The call, as the harness names it.
    call: ExternalId,
    /// The agent of the worker, once the result of the call named it.
    agent: Option<AgentId>,
    /// The places whose budgets hold it.
    places: Vec<Place>,
    hold: Hold,
}

/// What is held for the workers that were placed and have not spent yet.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Holds(Vec<Holder>);

impl Holds {
    /// Holds `price` for the worker of the call `call` that `session` made at `at`, in the budgets of
    /// `places`.
    pub fn take(
        &mut self,
        (session, call): (SessionId, &ExternalId),
        price: Money,
        places: Vec<Place>,
        at: Timestamp,
    ) {
        self.0.push(Holder {
            session,
            call: call.clone(),
            agent: None,
            places,
            hold: Hold { price, since: at },
        });
    }

    /// What is held for every other work than the call `call` of `session`.
    #[must_use]
    pub fn without(&self, session: SessionId, call: &ExternalId) -> Self {
        let mut others = self.clone();
        others.given_back(session, call);
        others
    }

    /// Whether anything is held for the call `call` of `session`.
    pub fn has(&self, session: SessionId, call: &ExternalId) -> bool {
        (self.0.iter()).any(|one| one.session == session && one.call == *call)
    }

    /// The worker of the call `call` of `session` is `agent`, or nobody knows it again, where the
    /// result that named it was not written.
    pub fn ran(&mut self, session: SessionId, call: &ExternalId, agent: Option<AgentId>) {
        for one in &mut self.0 {
            if one.session == session && one.call == *call {
                one.agent = agent;
            }
        }
    }

    /// The call `call` of `session` starts no worker: what is held for it is given back.
    pub fn given_back(&mut self, session: SessionId, call: &ExternalId) {
        self.0
            .retain(|one| one.session != session || one.call != *call);
    }

    /// What is held for the call `call` of `session` holds no more. It is given to the caller, who may have it hold
    /// again ([`Self::again`]).
    pub fn let_go(&mut self, session: SessionId, call: &ExternalId) -> Option<Holder> {
        let of = |one: &Holder| one.session == session && one.call == *call;
        let at = self.0.iter().position(of)?;
        Some(self.0.remove(at))
    }

    /// What [`Self::let_go`] gave holds again, from the time on at which it was taken.
    pub fn again(&mut self, held: Holder) {
        self.0.push(held);
    }

    /// Lets go of each hold whose worker is done, and of each whose time is over at `at`, on either
    /// side of it. `done` says of the session that called a worker and of its agent whether a request
    /// of it is counted or it ended.
    pub fn settle(&mut self, at: Timestamp, done: impl Fn(SessionId, AgentId) -> bool) {
        self.0.retain(|one| {
            let away = at.unix_millis().abs_diff(one.hold.since.unix_millis());
            away < HELD_FOR && !one.agent.is_some_and(|agent| done(one.session, agent))
        });
    }

    /// Has each hold stand in the budgets of the runs that its work counts in now as well. `line` says of a run the
    /// one that it counts as and each above it. A run of before stays, since no budget is weighed for one that is no
    /// more, and a join may be of a job that is not kept.
    pub fn follow(&mut self, line: impl Fn(RunId) -> Vec<RunId>) {
        for one in &mut self.0 {
            // The run of the work stands before each above it.
            let run = one.places.iter().find_map(|place| match place {
                Place::Run(run) => Some(*run),
                Place::Project(_) | Place::Account(_) => None,
            });
            let now = run.map(&line).unwrap_or_default();
            for place in now.into_iter().map(Place::Run) {
                if !one.places.contains(&place) {
                    one.places.push(place);
                }
            }
        }
    }

    /// How many stand.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether none stands.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What a budget is weighed by: what its place has spent and what is held of it.
#[derive(Clone, Copy, Debug)]
pub struct Weighed<'a> {
    /// What each place has spent.
    pub spends: &'a Spends,
    /// What is held.
    pub holds: &'a Holds,
}

impl Weighed<'_> {
    /// The sum of a place, over a run or on a day.
    fn sum(&self, place: Place, day: Option<Day>) -> Option<&Sum> {
        match place {
            Place::Run(run) => self.spends.runs.get(&run),
            Place::Project(project) => self.spends.projects.get(&(project, day?)),
            Place::Account(account) => self.spends.accounts.get(&(account, day?)),
        }
    }

    fn spent(&self, place: Place, day: Option<Day>) -> Spent {
        self.sum(place, day).map_or(Spent::NONE, |sum| sum.spent)
    }
}

impl Spending for Weighed<'_> {
    fn run(&self, run: RunId) -> Spent {
        self.spent(Place::Run(run), None)
    }

    fn project(&self, project: ProjectId, day: Day) -> Spent {
        self.spent(Place::Project(project), Some(day))
    }

    fn account(&self, account: AccountId, day: Day) -> Spent {
        self.spent(Place::Account(account), Some(day))
    }

    fn unpriced(&self, place: Place, day: Option<Day>) -> Vec<Unpriced> {
        let models = self.sum(place, day).map(|sum| &sum.unpriced);
        let of = |(model, by): (&Option<String>, &Option<DialSetting>)| Unpriced {
            model: model
                .as_ref()
                .and_then(|model| DialSetting::from_reported(model).ok()),
            by: by.clone(),
        };
        models.into_iter().flatten().map(of).collect()
    }

    fn held(&self, place: Place, at: Timestamp) -> Option<Held> {
        let of_place = (self.holds.0.iter()).filter(|one| one.places.contains(&place));
        held(of_place.map(|one| one.hold), at)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use hive_api::contract::cost::CostAmounts;
    use hive_api::contract::views::CostSum;
    use hive_core::spine::{Project, ProjectFields};

    use super::super::door::testing::by_the_files;
    use super::super::files::Stands;
    use super::*;

    /// Where the rules are stated.
    const RULES: &str = "the module doc of crates/hive/src/daemon/placing/spent.rs";

    fn id<T: core::str::FromStr>(n: u32) -> T {
        format!(
            "019af463-8f9b-7{:03x}-8203-0405060708{:02x}",
            n >> 8,
            n & 0xff
        )
        .parse()
        .unwrap_or_else(|_| panic!("an id of a test reads"))
    }

    fn at(text: &str) -> Timestamp {
        text.parse().expect("a time of a test")
    }

    fn money(micros: u64) -> Money {
        Money::from_micros(micros).expect("an amount of a test")
    }

    fn spent(micros: u64, unpriced: u64) -> Spent {
        Spent {
            money: money(micros),
            unpriced: Count::new(unpriced).expect("a count of a test"),
            estimate: Money::ZERO,
        }
    }

    /// No table, so nothing is estimated.
    fn none() -> Prices<'static> {
        Prices {
            table: None,
            at: at("2030-01-03T12:00:00.000Z"),
        }
    }

    /// A line of the run `run` in the project `project` at a time, on the account where one is
    /// named.
    fn cost(run: u32, project: u32, account: Option<u32>, when: &str, micros: u64) -> CostLine {
        CostLine {
            project: id(project),
            run: id(run),
            agent: id(0x300),
            session: id(0x400),
            tier: None,
            role: None,
            account: account.map(|account| AccountRef::Listed {
                account: id(account),
            }),
            node: id(0x500),
            harness: "claude-code".parse().expect("a harness of a test"),
            model: Some(DialSetting::from_reported("made-up-model").expect("a model of a test")),
            // The day of a line is the one of its last request.
            day: "2030-01-02".parse().expect("a day of a test"),
            last_at: at(when),
            amounts: CostAmounts {
                cost: CostSum {
                    money: money(micros),
                    unpriced: Count::new(1).expect("a count of a test"),
                },
                ..CostAmounts::default()
            },
        }
    }

    fn project(of: u32, parent: Option<u32>) -> Project {
        let project = Project::new(ProjectFields {
            id: id(of),
            name: format!("project-{of:x}").parse().expect("a name of a test"),
            parent: parent.map(id),
            sealed: false,
        });
        project.expect("a project of a test")
    }

    /// The line of each project by a tree.
    fn held_by(tree: &[Project]) -> Lines {
        let mut held = Lines::default();
        let stands = Stands {
            snapshot: Arc::default(),
            own: None,
            roots: Vec::new(),
            mains: Vec::new(),
            alone: true,
            is_nowhere: false,
            door: by_the_files(&Arc::default()),
        };
        held.learn([tree].into_iter(), &stands);
        held
    }

    /// The run 0x202 stands under 0x201, which stands under 0x200, and nobody knows what stands
    /// above 0x209.
    fn above(run: RunId) -> Above {
        [(0x202, 0x201), (0x201, 0x200)]
            .into_iter()
            .find(|(below, _)| id::<RunId>(*below) == run)
            .map_or(
                if run == id(0x209) {
                    Above::Unknown
                } else {
                    Above::First
                },
                |(_, parent)| Above::Run(id(parent)),
            )
    }

    fn day(text: &str) -> Day {
        Zone::utc().day(at(text))
    }

    #[test]
    fn a_run_spends_what_it_and_each_run_below_it_spent_over_their_lives() {
        let lines = [
            cost(0x200, 0x700, None, "2030-01-01T10:00:00.000Z", 1),
            cost(0x201, 0x700, None, "2030-01-02T10:00:00.000Z", 20),
            cost(0x202, 0x701, None, "2030-01-03T10:00:00.000Z", 300),
            cost(0x209, 0x700, None, "2030-01-03T10:00:00.000Z", 4_000),
        ];
        let spends = Spends::of(&lines, &above, &Lines::default(), &Zone::utc(), none());
        let holds = Holds::default();
        let weighed = Weighed {
            spends: &spends,
            holds: &holds,
        };
        let of = |run: u32| weighed.run(id(run));
        assert_eq!(of(0x200), spent(321, 3), "{RULES}");
        assert_eq!(of(0x201), spent(320, 2), "{RULES}");
        assert_eq!(of(0x202), spent(300, 1), "{RULES}");
        assert_eq!(of(0x209), spent(4_000, 1), "{RULES}");
        assert_eq!(of(0x203), Spent::NONE, "a run of no line");
    }

    #[test]
    fn runs_that_name_each_other_count_each_line_once() {
        let ring = |run: RunId| Above::Run(id(if run == id(0x200) { 0x201 } else { 0x200 }));
        let lines = [
            cost(0x200, 0x700, None, "2030-01-01T10:00:00.000Z", 1),
            cost(0x201, 0x700, None, "2030-01-01T10:00:00.000Z", 20),
        ];
        let spends = Spends::of(&lines, &ring, &Lines::default(), &Zone::utc(), none());
        assert_eq!(
            spends.runs.get(&id(0x200)).map(|sum| sum.spent),
            Some(spent(21, 2)),
            "{RULES}"
        );
        assert_eq!(
            spends.runs.get(&id(0x201)).map(|sum| sum.spent),
            Some(spent(21, 2)),
            "{RULES}"
        );
    }

    #[test]
    fn a_project_and_an_account_spend_by_the_day_in_the_zone_of_the_installation() {
        let tree = [
            project(0x700, None),
            project(0x701, Some(0x700)),
            project(0x702, Some(0x701)),
            project(0x703, Some(0x700)),
        ];
        let lines = [
            cost(0x200, 0x700, Some(0x800), "2030-01-02T10:00:00.000Z", 1),
            cost(0x200, 0x702, Some(0x800), "2030-01-02T22:59:59.000Z", 20),
            // Past midnight in the zone, and not yet in UTC.
            cost(0x200, 0x702, Some(0x800), "2030-01-02T23:00:00.000Z", 300),
            cost(0x200, 0x703, Some(0x801), "2030-01-02T10:00:00.000Z", 4_000),
            // A project that the tree holds no more, on no account.
            cost(0x200, 0x709, None, "2030-01-02T10:00:00.000Z", 50_000),
        ];
        let zone = Zone::named("Europe/Berlin").expect("a zone");
        let spends = Spends::of(&lines, &above, &held_by(&tree), &zone, none());
        let holds = Holds::default();
        let weighed = Weighed {
            spends: &spends,
            holds: &holds,
        };
        let (today, next) = (
            day("2030-01-02T10:00:00.000Z"),
            day("2030-01-03T10:00:00.000Z"),
        );
        assert_eq!(
            weighed.project(id(0x700), today),
            spent(4_021, 3),
            "{RULES}"
        );
        assert_eq!(weighed.project(id(0x701), today), spent(20, 1), "{RULES}");
        assert_eq!(weighed.project(id(0x702), today), spent(20, 1), "{RULES}");
        assert_eq!(weighed.project(id(0x701), next), spent(300, 1), "{RULES}");
        assert_eq!(
            weighed.project(id(0x709), today),
            spent(50_000, 1),
            "{RULES}"
        );
        assert_eq!(weighed.account(id(0x800), today), spent(21, 2), "{RULES}");
        assert_eq!(weighed.account(id(0x800), next), spent(300, 1), "{RULES}");
        assert_eq!(weighed.account(id(0x801), next), Spent::NONE, "{RULES}");
    }

    /// Another run of the project may stand in a checkout of its own.
    #[test]
    fn a_run_counts_in_the_projects_that_hold_it_and_not_in_those_of_another_run_of_its_project() {
        let mut held = held_by(&[project(0x700, None), project(0x701, None)]);
        held.beside(id(0x209), id(0x701));
        let now = "2030-01-02T10:00:00.000Z";
        let lines = [
            cost(0x200, 0x700, None, now, 1),
            cost(0x209, 0x700, None, now, 20),
        ];
        let spends = Spends::of(&lines, &above, &held, &Zone::utc(), none());
        let holds = Holds::default();
        let weighed = Weighed {
            spends: &spends,
            holds: &holds,
        };
        let today = day(now);
        assert_eq!(weighed.project(id(0x700), today), spent(21, 2), "{RULES}");
        assert_eq!(weighed.project(id(0x701), today), spent(20, 1), "{RULES}");
    }

    #[test]
    fn a_sum_past_the_largest_amount_is_that_amount() {
        let when = "2030-01-02T10:00:00.000Z";
        let lines = [
            cost(0x200, 0x700, None, when, MAX_EXACT),
            cost(0x200, 0x700, None, when, MAX_EXACT),
        ];
        let spends = Spends::of(&lines, &above, &Lines::default(), &Zone::utc(), none());
        assert_eq!(
            spends.runs.get(&id(0x200)).map(|sum| sum.spent),
            Some(spent(MAX_EXACT, 2)),
            "{RULES}"
        );
    }

    /// What is held of the project 0x700 and of the run 0x200 at a time.
    fn held_of(holds: &Holds, when: &str) -> (Option<u64>, Option<u64>) {
        let spends = Spends::default();
        let weighed = Weighed {
            spends: &spends,
            holds,
        };
        let of = |place| Some(weighed.held(place, at(when))?.money.micros());
        (of(Place::Project(id(0x700))), of(Place::Run(id(0x200))))
    }

    fn call(name: &str) -> ExternalId {
        ExternalId::from_reported(name).expect("the id of a call of a test")
    }

    #[test]
    fn a_hold_stands_in_each_of_its_places_until_its_worker_is_counted_or_ended_or_its_time_is_over()
     {
        let (one, two) = (id::<SessionId>(0x400), id::<SessionId>(0x401));
        let (project, run) = (Place::Project(id(0x700)), Place::Run(id(0x200)));
        let now = "2030-01-02T10:05:00.000Z";
        let [first, second] = ["first", "second"].map(call);
        let mut holds = Holds::default();
        let from = |minute: u8| at(&format!("2030-01-02T10:0{minute}:00.000Z"));
        holds.take((one, &first), money(5), vec![project, run], from(0));
        holds.take((one, &second), money(5), vec![project, run], from(1));
        // Another session names a call of its own by the same id.
        holds.take((two, &first), money(5), vec![project], from(2));
        assert_eq!(held_of(&holds, now), (Some(15), Some(10)), "{RULES}");

        // A call that starts no worker gives back its own, and one that is not known none.
        holds.given_back(one, &call("third"));
        assert_eq!(holds.len(), 3, "{RULES}");
        holds.given_back(one, &first);
        assert_eq!(held_of(&holds, now), (Some(10), Some(5)), "{RULES}");

        // One whose worker is known is held until that one is counted.
        let worker = id::<AgentId>(0x301);
        let is_counted = |session: SessionId, agent: AgentId| (session, agent) == (one, worker);
        holds.settle(at(now), is_counted);
        assert_eq!(holds.len(), 2, "nobody knows the worker yet: {RULES}");
        holds.ran(one, &second, Some(worker));
        holds.settle(at(now), |_, _| false);
        assert_eq!(held_of(&holds, now), (Some(10), Some(5)), "{RULES}");
        holds.ran(one, &second, None);
        holds.settle(at(now), is_counted);
        assert_eq!(holds.len(), 2, "it was taken back: {RULES}");
        holds.ran(one, &second, Some(worker));
        holds.settle(at(now), is_counted);
        assert_eq!(held_of(&holds, now), (Some(5), None), "{RULES}");

        // The time of the last one is over ten minutes after it was taken.
        let (last, over) = ("2030-01-02T10:11:59.999Z", "2030-01-02T10:12:00.000Z");
        holds.settle(at(last), |_, _| false);
        assert_eq!(held_of(&holds, last), (Some(5), None), "{RULES}");
        holds.settle(at(over), |_, _| false);
        assert!(holds.is_empty(), "{RULES}");
    }

    /// The run 0x210 took in the run 0x200 of a hold, and stands below the run 0x220.
    #[test]
    fn a_hold_counts_in_the_run_that_took_in_its_own_and_in_each_above_that() {
        let [own, now, over, other] = [0x200, 0x210, 0x220, 0x230].map(id::<RunId>);
        let line = |run: RunId| {
            if run == own {
                vec![now, over]
            } else {
                vec![run]
            }
        };
        let mut holds = Holds::default();
        let project = Place::Project(id(0x100));
        let taken = at("2030-01-03T12:00:00.000Z");
        for (call_of, run) in [("first", own), ("second", other)] {
            let places = vec![Place::Run(run), project];
            holds.take((id(0x500), &call(call_of)), money(5), places, taken);
        }
        let held = |holds: &Holds, place| {
            let spends = Spends::default();
            let weighed = Weighed {
                spends: &spends,
                holds,
            };
            weighed.held(place, taken).map(|held| held.money.micros())
        };
        assert_eq!(held(&holds, Place::Run(now)), None, "{RULES}");
        // It is asked before each piece of work, and counts a hold once all the same.
        for _ in 0..2 {
            holds.follow(line);
            for (run, sum) in [(own, 5), (now, 5), (over, 5), (other, 5)] {
                assert_eq!(held(&holds, Place::Run(run)), Some(sum), "{run}: {RULES}");
            }
            assert_eq!(held(&holds, project), Some(10), "{RULES}");
        }
    }

    #[test]
    fn a_hold_that_lies_as_far_ahead_of_a_clock_that_was_set_back_is_let_go() {
        let mut holds = Holds::default();
        let taken = at("2030-01-02T10:10:00.000Z");
        let one = (id(0x400), &call("first"));
        holds.take(one, money(5), vec![Place::Run(id(0x200))], taken);
        holds.settle(at("2030-01-02T10:00:00.001Z"), |_, _| false);
        assert_eq!(holds.len(), 1, "{RULES}");
        holds.settle(at("2030-01-02T10:00:00.000Z"), |_, _| false);
        assert!(holds.is_empty(), "{RULES}");
    }
}
