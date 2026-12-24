//! Budgets: a cap that the person sets on the money that work may spend, per run, per project and
//! day, and per API account and day (`docs/concepts/cost.md`, What it is, and ticket #36, step 4).
//!
//! A budget holds a piece of work where its place is the work's: the run of the work or a run above
//! it, the project of the work or a project above it on the day of the decision, or an API account
//! of the work on that day. A run started inside another, by an agent or by a step, spends of the
//! budget of the run above it, so work does not leave a budget by a run of its own. A day is a
//! calendar day in the zone of the installation, as a day of cost is
//! (`hive_store::projections::cost::day`).
//!
//! What a place spent is the API-equivalent money of its requests of known cost, and beside it the
//! count of its requests of unknown cost and an estimate of what they cost ([`Spent`]). An unknown
//! cost is never counted as nothing: where the count is not 0 the money is the least that was spent,
//! and whoever shows it says so, with the estimate beside it and named as one. A cap is compared with
//! the two together ([`Spent::weighs`]), so a model that no price table names yet passes no cap. How
//! those requests are weighed is said in [`weigh`]. A request whose tokens nobody knows weighs nothing
//! and stands in the count alone. The enforcement raises one item for the person per place and day, or
//! per run, that names their models and their count.
//!
//! What is left of a budget is its cap less what its place spent, the estimate with it, and less what
//! is held of it, and nothing once these have reached the cap ([`Standing::left`]). The least that is
//! left of the budgets that hold a piece of work is what the router weighs as the budget of its state
//! ([`left`], `State::budget`). A dial costs what one million output tokens of its model cost, in
//! the same micro-dollars, so a tier fits where that much is left, the router lowers a tier that
//! does not fit, and where no tier fits it places nothing (`NoPlacement::OverBudget`). Which budget
//! is named as the one that refused the work is for `crate::enforce::Bound` to say, and the event
//! of a reached budget names its place, its cap and what was spent.
//!
//! A budget refuses new work only. A session that runs is never stopped by it, so a worker in the
//! middle of a step finishes the step, and work that asks once the budget is reached is refused.
//!
//! **What is held.** Work that was placed and of which no request is counted yet has spent nothing
//! and is about to, so the price of its model is held for it in each budget that it stands in
//! ([`Hold`], [`Spending::held`]). Of ten pieces of work that start at the same time with money for
//! one, the first starts at its tier, and each of the others is lowered to what is left then or
//! asked again later. What is held is no spend: a budget is not reached by it. A hold ends with the
//! first of these:
//!
//! - the first request of the work is counted, also one of unknown cost: from then on the budgets
//!   count what the work spends;
//! - the agent that does the work ended, or its session did, with no request counted;
//! - the work did not start, since the launch failed, or the harness or the person refused it;
//! - [`HELD_FOR`] has passed since the work was placed, by the time of the decision that asks. No
//!   end that nobody saw stops other work for longer than that.
//!
//! Both times are of the clock of the node, which may be set while a hold stands. A clock that is
//! set back keeps the hold for as much longer. A jump that leaves the hold [`HELD_FOR`] or more away,
//! on either side, as a sleep of the machine does, ends it at once, and what it held may then go to
//! other work, though its own has not spent yet. Work that waits for a person's yes may wait for
//! longer than its hold counts, so it is asked for again once the yes is there.
//!
//! What is held is read before what is spent. A request that is counted between the two is in both
//! for that one decision, which may then refuse for a moment, and is never in neither, which would
//! let work pass the cap.
//!
//! What is held is on no record. A daemon that starts again holds nothing, and counts what was spent
//! from the log as before.
//!
//! A place may still spend more than its cap, by at most what the work that runs already and the
//! work that was placed before the cap was reached may still spend, and what its requests of unknown
//! cost cost more than they were weighed at. One start alone can pass the cap too, since a dial is the
//! price of one million output tokens and no cap on what the work spends.
//!
//! **The account comes last.** The router chooses the account of a launch, and may choose another
//! for a rotation, so its budget cannot be weighed before the router is asked. The caller, which is
//! the enforcement (`crate::enforce`), weighs an account once a decision names it, and for a
//! placement on that account alone:
//!
//! 1. it asks for the account, with no budget, since no budget changes which one is asked first;
//! 2. it weighs the budgets of that account beside those of the runs and the projects, and asks
//!    again on the same account with what is left then;
//! 3. where those budgets refuse the work, it leaves the account out and asks from the start
//!    without it, one account fewer each time, so the asking ends.
//!
//! So what one account has left never lowers the tier of a placement on another. A rotation whose
//! tier is lowered for the budget of the account that it kept loses its cache, and lands on the
//! first account of the order at the tier that the budgets of that one leave. [`Holding::account`]
//! says where no account's budget was weighed though one stands.
//!
//! Nothing here reads a clock, a file or a store: the time of the decision, the zone and what each
//! place spent are handed in.

use hive_core::cost::{Count, MAX_EXACT, Money};
use hive_core::id::{AccountId, ProjectId, RunId};
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_store::projections::cost::day::{Day, Zone};

pub mod weigh;

/// Where a budget stands.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Place {
    /// A run and every run below it, over its whole life.
    Run(RunId),
    /// A project and every project below it, each day.
    Project(ProjectId),
    /// An API account, each day.
    Account(AccountId),
}

/// A budget that the person set: its place and its cap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Budget {
    /// Where it stands.
    pub place: Place,
    /// The most that its place may spend: over the run, or on each day.
    pub cap: Money,
}

/// What a piece of work counts against.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Work<'a> {
    /// Its run, then each run above it up to the first, nearest first, as [`line`] gives them: the
    /// run that an agent or a step of another started, and that one. Empty where it has no run.
    pub runs: &'a [RunId],
    /// Whether `runs` holds every run above. It is `false` where a run above is not known, and the
    /// budget of a run that is missing then does not hold the work ([`Holding::runs`]).
    pub runs_whole: bool,
    /// Its project, then each project above it up to the root, nearest first.
    pub projects: &'a [ProjectId],
    /// The API accounts to weigh for it: the one that a decision names, once one does (the module
    /// doc, the account comes last). Empty where none is known. The enforcement fills it, and reads
    /// none that its caller gives.
    pub accounts: &'a [AccountId],
    /// The time of the decision, whose day in the zone is the day that it counts on.
    pub at: Timestamp,
}

/// What the start of a run says of the run above it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Above {
    /// The run that started it.
    Run(RunId),
    /// No run started it: it is a first run.
    First,
    /// Its start is not known, so nobody knows what stands above it.
    Unknown,
}

/// The run `run` and each run above it, nearest first, for [`Work::runs`], and whether they are
/// all of them, for [`Work::runs_whole`]. `above` says what the start of a run says.
///
/// Each run stands in the line once. Where runs name each other as parents in a ring, which no check
/// of one start refuses, the walk ends at the run that it would meet again. The line is whole then,
/// since each run above is in it.
pub fn line(run: RunId, above: &dyn Fn(RunId) -> Above) -> (Vec<RunId>, bool) {
    let mut runs = vec![run];
    let mut at = run;
    loop {
        match above(at) {
            Above::Run(next) if !runs.contains(&next) => {
                runs.push(next);
                at = next;
            }
            Above::Run(_) | Above::First => return (runs, true),
            Above::Unknown => return (runs, false),
        }
    }
}

/// What a place has spent: the money of its requests of known cost, how many of its requests have
/// none, and what those are taken to have cost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spent {
    /// The sum of the requests whose cost is known.
    pub money: Money,
    /// The requests whose cost is not known, 0 where each has a price.
    pub unpriced: Count,
    /// What those requests are taken to have cost where a cap is compared, by their tokens
    /// ([`weigh::Rates`]): nothing where the tokens of none are known. It is no cost, and never stands
    /// in one sum with [`Self::money`] in what is shown or recorded.
    pub estimate: Money,
}

impl Spent {
    /// Nothing spent, and no request of unknown cost.
    pub const NONE: Self = Self {
        money: Money::ZERO,
        unpriced: Count::ZERO,
        estimate: Money::ZERO,
    };

    /// Whether the money is all that was spent. Where it is not, it is the least that was.
    pub fn is_whole(&self) -> bool {
        self.unpriced == Count::ZERO
    }

    /// What a cap is compared with, in micro-dollars: the money, and the estimate of the requests of
    /// unknown cost.
    pub fn weighs(&self) -> u64 {
        self.money.micros().saturating_add(self.estimate.micros())
    }
}

/// The most milliseconds for which a hold counts, ten minutes: the first request of a piece of work
/// is long counted then, or the work has ended or never started and nobody said so.
pub const HELD_FOR: u64 = 600_000;

/// What a budget holds for one piece of work that was placed and has not spent yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hold {
    /// The price of the model that it starts on ([`crate::enforce::Placed::hold`]).
    pub price: Money,
    /// When it was placed.
    pub since: Timestamp,
}

/// What is held of a place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Held {
    /// The sum of the holds.
    pub money: Money,
    /// When the oldest of them was taken, of those with a price above nothing.
    pub since: Timestamp,
}

/// What the holds of a place come to at the time of a decision, or `None` where none counts. A hold
/// that is [`HELD_FOR`] or more away from that time counts no more, on either side of it. Whoever
/// keeps the holds lets go of such a one, so that it does not count again where the clock was set
/// back and comes near it once more. A hold of a price of nothing holds nothing, and does not say
/// since when.
pub fn held(holds: impl IntoIterator<Item = Hold>, at: Timestamp) -> Option<Held> {
    let now = at.unix_millis();
    holds
        .into_iter()
        .filter(|hold| hold.price > Money::ZERO)
        .filter(|hold| now.abs_diff(hold.since.unix_millis()) < HELD_FOR)
        .map(|hold| Held {
            money: hold.price,
            since: hold.since,
        })
        .reduce(|all, next| {
            let sum = all.money.micros().saturating_add(next.money.micros());
            Held {
                // A sum past the largest amount is that amount, which leaves nothing of any budget.
                money: Money::from_micros(sum.min(MAX_EXACT)).unwrap_or(all.money),
                since: all.since.min(next.since),
            }
        })
}

/// What each place has spent. A place counts each of its requests once, by whatever way the run or
/// the project of the request stands below it.
///
/// Where the two may change between two reads, whoever counts the first request of a piece of work
/// adds it to the spend before it ends the hold. [`holding`] reads what is held first.
pub trait Spending {
    /// What a run and every run below it have spent over their lives, each request counted once.
    fn run(&self, run: RunId) -> Spent;
    /// What a project and every project below it spent on a day.
    fn project(&self, project: ProjectId, day: Day) -> Spent;
    /// What an account spent on a day.
    fn account(&self, account: AccountId, day: Day) -> Spent;
    /// What is held of a place at the time of a decision, as [`held`] sums it: a hold for each
    /// piece of work at or below the place that was placed and whose hold has not ended (the module
    /// doc, what is held), each piece once. It is held of the budget of whatever day asks, since
    /// that work spends once it starts.
    fn held(&self, place: Place, at: Timestamp) -> Option<Held>;
    /// The models of the requests of unknown cost of a place, over a run or on a day, that the price
    /// table has no price for now, each once and in their order.
    fn unpriced(&self, place: Place, day: Option<Day>) -> Vec<Unpriced>;
}

/// A model whose requests stand in a budget and have no price: a price for it takes the place of their
/// estimate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unpriced {
    /// The model, or `None` where the requests name none.
    pub model: Option<DialSetting>,
    /// The model by whose prices they are estimated ([`weigh::Rates::by`]), or `None` where nobody knows
    /// any price.
    pub by: Option<DialSetting>,
}

/// A budget that holds a piece of work, with the day that the work counts on where it is a budget
/// of a day, and what its place has spent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Standing {
    /// The budget.
    pub budget: Budget,
    /// The day of the work, for a budget of a project or an account, and `None` for a run's.
    pub day: Option<Day>,
    /// What its place has spent, over the run or on the day, with its requests of unknown cost.
    pub spent: Spent,
    /// What is held of it for work that was placed and has not spent yet.
    pub held: Option<Held>,
}

impl Standing {
    /// What is left of the budget, in micro-dollars: its cap less what its place spent, as a cap is
    /// compared with it ([`Spent::weighs`]), and less what is held, and nothing once the two have
    /// reached the cap.
    pub fn left(&self) -> u64 {
        let held = self.held.map_or(0, |held| held.money.micros());
        self.unspent().saturating_sub(held)
    }

    /// What would be left were nothing held, in micro-dollars.
    pub fn unspent(&self) -> u64 {
        self.budget.cap.micros().saturating_sub(self.spent.weighs())
    }

    /// Whether what was spent has reached the cap, by the money that is known and the estimate of the
    /// rest. What is held never reaches it.
    pub fn reached(&self) -> bool {
        self.spent.weighs() >= self.budget.cap.micros()
    }
}

/// Whether a budget of an account holds a piece of work.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OfAccount {
    /// At least one does.
    Held,
    /// None does: no budget stands on an account of the work, or on any account at all.
    Free,
    /// Nobody knows: a budget stands on an account, and the work names none, as for a worker whose
    /// parent's session knows none. The budgets of the accounts do not hold the work then, and the
    /// caller says so.
    Unknown,
}

/// Whether every budget of a run that may hold a piece of work was weighed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OfRuns {
    /// Each was: every run above the work is known.
    Weighed,
    /// Nobody knows: a run above the work is not known. It may have a budget that the person set, or the
    /// cap of a run by a file of its project, which nobody can look for. None of these holds the work,
    /// and the caller says so.
    Unknown,
}

/// What holds a piece of work.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Holding {
    /// The budgets that hold it, in the order of [`holding`].
    pub standing: Vec<Standing>,
    /// Whether the budget of a run above it may be missing among them.
    pub runs: OfRuns,
    /// Whether a budget of an account is among them.
    pub account: OfAccount,
}

/// The budgets that hold a piece of work, each with what its place has spent: the runs' from the
/// work's own up, then the projects' from the work's own up, then the accounts' in the order of the
/// work. Where `budgets` holds more than one of a place, each holds the work, in its order there.
pub fn holding(
    budgets: &[Budget],
    work: &Work<'_>,
    zone: &Zone,
    spending: &dyn Spending,
) -> Holding {
    let today = zone.day(work.at);
    let mut standing = Vec::new();
    let mut hold = |place: Place, day: Option<Day>, spent: &dyn Fn() -> Spent| {
        let before = standing.len();
        for budget in budgets.iter().filter(|budget| budget.place == place) {
            // What is held is read before the spend (the module doc).
            let held = spending.held(place, work.at);
            standing.push(Standing {
                budget: *budget,
                day,
                spent: spent(),
                held,
            });
        }
        standing.len() > before
    };
    for run in work.runs {
        hold(Place::Run(*run), None, &|| spending.run(*run));
    }
    for project in work.projects {
        hold(Place::Project(*project), Some(today), &|| {
            spending.project(*project, today)
        });
    }
    let mut held = false;
    for account in work.accounts {
        held |= hold(Place::Account(*account), Some(today), &|| {
            spending.account(*account, today)
        });
    }
    let runs = if work.runs_whole {
        OfRuns::Weighed
    } else {
        OfRuns::Unknown
    };
    let stands = budgets
        .iter()
        .any(|budget| matches!(budget.place, Place::Account(_)));
    let account = if held {
        OfAccount::Held
    } else if stands && work.accounts.is_empty() {
        OfAccount::Unknown
    } else {
        OfAccount::Free
    };
    Holding {
        standing,
        runs,
        account,
    }
}

/// The least that is left of the budgets that hold a piece of work, in micro-dollars: the budget
/// of the router's state. `None` where no budget holds it.
///
/// It does not refuse by itself where nothing is left: a dial that costs nothing still fits the
/// router's budget of 0. So the enforcement asks [`Standing::reached`] of each budget before it
/// asks the router, and refuses the work where one says so.
pub fn left(standing: &[Standing]) -> Option<u64> {
    standing.iter().map(Standing::left).min()
}

/// The budget that leaves the least, with what is held taken off, the first of those that leave the
/// same. `None` where no budget holds the work.
pub fn binding(standing: &[Standing]) -> Option<&Standing> {
    standing.iter().reduce(|least, next| {
        if next.left() < least.left() {
            next
        } else {
            least
        }
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use hive_core::id::RANDOM_BYTES;

    use super::*;

    /// 2026-12-21T23:30:00Z.
    const LATE: i64 = 1_797_895_800_000;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).unwrap_or_else(|error| panic!("{millis}: {error}"))
    }

    fn dollars(text: &str) -> Money {
        Money::from_dollars(text).unwrap_or_else(|error| panic!("{text}: {error:?}"))
    }

    fn run(seed: u8) -> RunId {
        RunId::new(at(LATE), [seed; RANDOM_BYTES])
    }

    fn project(seed: u8) -> ProjectId {
        ProjectId::new(at(LATE), [seed; RANDOM_BYTES])
    }

    fn account(seed: u8) -> AccountId {
        AccountId::new(at(LATE), [seed; RANDOM_BYTES])
    }

    fn zone(name: &str) -> Zone {
        Zone::named(name).unwrap_or_else(|error| panic!("{error}"))
    }

    /// What was spent, with no request of unknown cost.
    fn spent(text: &str) -> Spent {
        Spent {
            money: dollars(text),
            ..Spent::NONE
        }
    }

    /// What each place spent, by its place and its day; nothing where it is not written.
    #[derive(Default)]
    struct Book {
        runs: BTreeMap<RunId, Spent>,
        days: BTreeMap<(Place, Day), Spent>,
        held: BTreeMap<Place, Vec<Hold>>,
    }

    impl Spending for Book {
        fn run(&self, run: RunId) -> Spent {
            self.runs.get(&run).copied().unwrap_or(Spent::NONE)
        }

        fn project(&self, project: ProjectId, day: Day) -> Spent {
            let place = Place::Project(project);
            self.days.get(&(place, day)).copied().unwrap_or(Spent::NONE)
        }

        fn account(&self, account: AccountId, day: Day) -> Spent {
            let place = Place::Account(account);
            self.days.get(&(place, day)).copied().unwrap_or(Spent::NONE)
        }

        fn held(&self, place: Place, at: Timestamp) -> Option<Held> {
            held(self.held.get(&place)?.iter().copied(), at)
        }

        fn unpriced(&self, _: Place, _: Option<Day>) -> Vec<Unpriced> {
            Vec::new()
        }
    }

    fn budget(place: Place, cap: &str) -> Budget {
        Budget {
            place,
            cap: dollars(cap),
        }
    }

    #[test]
    fn a_hold_counts_for_a_run_above_and_for_the_day_after_it_was_taken() {
        let hold = |since: i64| Hold {
            price: dollars("25"),
            since: at(since),
        };
        let left = |place: Place, work: &Work<'_>, since: i64| {
            let mut book = Book::default();
            book.held.insert(place, vec![hold(since)]);
            let holding = holding(&[budget(place, "30")], work, &Zone::utc(), &book);
            let left = holding.standing.iter().map(Standing::left);
            left.collect::<Vec<_>>()
        };
        let mut work = Work {
            runs: &[run(1), run(2)],
            runs_whole: true,
            projects: &[project(1)],
            accounts: &[],
            at: at(LATE),
        };
        assert_eq!(left(Place::Run(run(2)), &work, LATE), [5_000_000]);
        // Asked two minutes after midnight, for what was placed four minutes before it.
        let minutes = |count: i64| LATE + count * 60_000;
        work.at = at(minutes(32));
        assert_ne!(Zone::utc().day(work.at), Zone::utc().day(at(minutes(26))));
        let of_project = left(Place::Project(project(1)), &work, minutes(26));
        assert_eq!(of_project, [5_000_000]);
    }

    #[test]
    fn a_budget_of_a_run_holds_the_work_of_that_run_over_its_life() {
        let mut book = Book::default();
        book.runs.insert(run(1), spent("229"));
        book.runs.insert(run(2), spent("1000"));
        let budgets = [budget(Place::Run(run(1)), "250")];
        let work = Work {
            runs: &[run(1)],
            runs_whole: true,
            projects: &[project(1)],
            accounts: &[],
            at: at(LATE),
        };
        let standing = holding(&budgets, &work, &Zone::utc(), &book).standing;
        assert_eq!(standing.len(), 1);
        assert_eq!(standing[0].day, None, "a run's budget has no day");
        assert_eq!(standing[0].spent, spent("229"));
        assert_eq!(
            standing[0].left(),
            21_000_000,
            "21 dollars in micro-dollars"
        );
        assert!(!standing[0].reached());
        assert_eq!(left(&standing), Some(21_000_000));
        let other = Work {
            runs: &[run(2)],
            ..work
        };
        assert!(
            holding(&budgets, &other, &Zone::utc(), &book)
                .standing
                .is_empty(),
            "the budget of one run holds no other"
        );
    }

    #[test]
    fn what_is_held_of_a_place_leaves_less_and_reaches_no_budget() {
        let places = [
            Place::Run(run(1)),
            Place::Project(project(1)),
            Place::Account(account(1)),
        ];
        let work = Work {
            runs: &[run(1)],
            runs_whole: true,
            projects: &[project(1)],
            accounts: &[account(1)],
            at: at(LATE),
        };
        let mut book = Book::default();
        book.runs.insert(run(1), spent("30"));
        for (place, price) in places.into_iter().zip(["25", "100", "5"]) {
            let hold = Hold {
                price: dollars(price),
                since: at(LATE - 1_000),
            };
            book.held.insert(place, vec![hold]);
        }
        let budgets = places.map(|place| budget(place, "100"));
        let standing = holding(&budgets, &work, &Zone::utc(), &book).standing;
        let read: Vec<(u64, u64, bool)> = standing
            .iter()
            .map(|one| (one.left(), one.unspent(), one.reached()))
            .collect();
        assert_eq!(
            read,
            [
                (45_000_000, 70_000_000, false),
                (0, 100_000_000, false),
                (95_000_000, 100_000_000, false),
            ]
        );
        assert_eq!(left(&standing), Some(0));
        assert_eq!(
            binding(&standing).map(|one| one.budget.place),
            Some(places[1])
        );
    }

    #[test]
    fn a_hold_counts_for_ten_minutes_by_the_time_of_the_decision() {
        let bound = i64::try_from(HELD_FOR).unwrap_or(i64::MAX);
        assert_eq!(bound, 600_000);
        let hold = |price: &str, since: i64| Hold {
            price: dollars(price),
            since: at(LATE + since),
        };
        let sum = |holds: &[Hold]| {
            held(holds.iter().copied(), at(LATE))
                .map(|held| (held.money, held.since.unix_millis() - LATE))
        };
        assert_eq!(sum(&[]), None);
        assert_eq!(
            sum(&[hold("5", -2_000), hold("25", -90_000), hold("15", 0)]),
            Some((dollars("45"), -90_000)),
            "the sum, since the oldest"
        );
        // One of a price of nothing holds nothing, and is not the oldest.
        assert_eq!(sum(&[hold("0", -90_000)]), None);
        assert_eq!(
            sum(&[hold("0", -90_000), hold("25", -2_000)]),
            Some((dollars("25"), -2_000))
        );
        // One placed ten minutes ago counts no more, and neither does one that a clock set back
        // since then left in the time to come.
        for (since, counts) in [
            (1 - bound, true),
            (-bound, false),
            (bound - 1, true),
            (bound, false),
        ] {
            assert_eq!(sum(&[hold("5", since)]).is_some(), counts, "{since} ms");
        }
        assert_eq!(
            sum(&[hold("5", -bound), hold("25", -1_000)]),
            Some((dollars("25"), -1_000)),
            "one that counts no more is not the oldest"
        );
        // A sum past the largest amount leaves nothing of any budget.
        let most = Hold {
            price: Money::from_micros(MAX_EXACT).unwrap_or(Money::ZERO),
            since: at(LATE),
        };
        assert_eq!(sum(&[most, most]), Some((most.price, 0)));
    }

    #[test]
    fn a_budget_of_a_project_holds_its_work_and_the_work_below_it_on_the_day_of_the_zone() {
        // 23:30 in UTC is already the next day in Vienna, an hour ahead in winter.
        let vienna = zone("Europe/Vienna");
        let today = vienna.day(at(LATE));
        assert_eq!(today.to_string(), "2026-12-22");
        let mut book = Book::default();
        let parent = Place::Project(project(1));
        book.days.insert((parent, today), spent("40"));
        book.days
            .insert((parent, Zone::utc().day(at(LATE))), spent("99"));
        let budgets = [budget(parent, "50")];
        let below = Work {
            runs: &[run(1)],
            runs_whole: true,
            projects: &[project(2), project(1)],
            accounts: &[],
            at: at(LATE),
        };
        let standing = holding(&budgets, &below, &vienna, &book).standing;
        assert_eq!(
            standing.len(),
            1,
            "a project's budget holds the work below it"
        );
        assert_eq!(standing[0].day, Some(today));
        assert_eq!(
            standing[0].spent,
            spent("40"),
            "the spend of the day of the zone"
        );
        assert_eq!(standing[0].left(), 10_000_000);
        let elsewhere = Work {
            projects: &[project(3)],
            ..below
        };
        assert!(
            holding(&budgets, &elsewhere, &vienna, &book)
                .standing
                .is_empty()
        );
    }

    #[test]
    fn a_budget_of_an_account_holds_the_work_on_that_account_each_day() {
        let mut book = Book::default();
        let place = Place::Account(account(1));
        let day = Zone::utc().day(at(LATE));
        book.days.insert((place, day), spent("12.5"));
        let budgets = [budget(place, "10")];
        let work = Work {
            runs: &[],
            runs_whole: true,
            projects: &[project(1)],
            accounts: &[account(1)],
            at: at(LATE),
        };
        let standing = holding(&budgets, &work, &Zone::utc(), &book).standing;
        assert_eq!(standing.len(), 1);
        assert!(standing[0].reached(), "12.50 spent of 10");
        assert_eq!(standing[0].left(), 0, "nothing is left past the cap");
        let unknown = Work {
            accounts: &[],
            ..work
        };
        assert!(
            holding(&budgets, &unknown, &Zone::utc(), &book)
                .standing
                .is_empty(),
            "work whose account is not known is held by no account's budget"
        );
        let next_day = Work {
            at: at(LATE + 86_400_000),
            ..work
        };
        let tomorrow = holding(&budgets, &next_day, &Zone::utc(), &book).standing;
        assert_eq!(
            tomorrow[0].spent,
            Spent::NONE,
            "a new day starts from nothing"
        );
        assert_eq!(tomorrow[0].left(), 10_000_000);
    }

    #[test]
    fn a_budget_is_reached_once_its_place_spent_the_whole_cap() {
        let budgets = [budget(Place::Run(run(1)), "250")];
        let work = Work {
            runs: &[run(1)],
            runs_whole: true,
            projects: &[],
            accounts: &[],
            at: at(LATE),
        };
        let standing = |spend: &str| {
            let mut book = Book::default();
            book.runs.insert(run(1), spent(spend));
            holding(&budgets, &work, &Zone::utc(), &book).standing
        };
        let below = standing("249.999999");
        assert_eq!((below[0].reached(), below[0].left()), (false, 1));
        let at_the_cap = standing("250");
        assert_eq!((at_the_cap[0].reached(), at_the_cap[0].left()), (true, 0));
        let past_it = standing("251");
        assert_eq!((past_it[0].reached(), past_it[0].left()), (true, 0));
    }

    #[test]
    fn the_least_that_is_left_binds_and_the_first_of_a_tie() {
        let mut book = Book::default();
        let day = Zone::utc().day(at(LATE));
        book.runs.insert(run(1), spent("229"));
        book.days
            .insert((Place::Project(project(1)), day), spent("95"));
        book.days
            .insert((Place::Account(account(1)), day), spent("80"));
        let budgets = [
            budget(Place::Account(account(1)), "101"),
            budget(Place::Project(project(1)), "116"),
            budget(Place::Run(run(1)), "250"),
        ];
        let work = Work {
            runs: &[run(1)],
            runs_whole: true,
            projects: &[project(1)],
            accounts: &[account(1)],
            at: at(LATE),
        };
        let standing = holding(&budgets, &work, &Zone::utc(), &book).standing;
        let places: Vec<Place> = standing.iter().map(|held| held.budget.place).collect();
        assert_eq!(
            places,
            vec![
                Place::Run(run(1)),
                Place::Project(project(1)),
                Place::Account(account(1)),
            ],
            "the run's, then the projects', then the account's"
        );
        // 21 dollars are left of each: the run's budget is the first of the tie.
        assert_eq!(left(&standing), Some(21_000_000));
        let bound = binding(&standing).unwrap_or_else(|| panic!("a budget binds"));
        assert_eq!(bound.budget.place, Place::Run(run(1)));
        book.days
            .insert((Place::Account(account(1)), day), spent("81"));
        let standing = holding(&budgets, &work, &Zone::utc(), &book).standing;
        assert_eq!(left(&standing), Some(20_000_000));
        let bound = binding(&standing).unwrap_or_else(|| panic!("a budget binds"));
        assert_eq!(bound.budget.place, Place::Account(account(1)), "the least");
    }

    #[test]
    fn work_that_no_budget_holds_has_no_budget() {
        let work = Work {
            runs: &[run(1)],
            runs_whole: true,
            projects: &[project(1)],
            accounts: &[account(1)],
            at: at(LATE),
        };
        let standing = holding(&[], &work, &Zone::utc(), &Book::default()).standing;
        assert!(standing.is_empty());
        assert_eq!(left(&standing), None);
        assert_eq!(binding(&standing), None);
    }

    #[test]
    fn work_in_a_run_below_spends_of_the_budget_of_the_run_above() {
        // Run 2 was started inside run 1, whose budget is spent, and run 3 inside run 2.
        let mut book = Book::default();
        book.runs.insert(run(1), spent("300"));
        book.runs.insert(run(2), spent("40"));
        let budgets = [
            budget(Place::Run(run(2)), "100"),
            budget(Place::Run(run(1)), "250"),
        ];
        let below = Work {
            runs: &[run(3), run(2), run(1)],
            runs_whole: true,
            projects: &[],
            accounts: &[],
            at: at(LATE),
        };
        let standing = holding(&budgets, &below, &Zone::utc(), &book).standing;
        let places: Vec<Place> = standing.iter().map(|held| held.budget.place).collect();
        assert_eq!(
            places,
            vec![Place::Run(run(2)), Place::Run(run(1))],
            "the nearest first"
        );
        assert_eq!(left(&standing), Some(0), "the run above has nothing left");
        let bound = binding(&standing).unwrap_or_else(|| panic!("a budget binds"));
        assert_eq!(bound.budget.place, Place::Run(run(1)));
        assert!(bound.reached());
    }

    #[test]
    fn a_budget_that_may_stand_on_an_unknown_run_above_is_said() {
        // Run 3 was started inside run 2, whose start is not known.
        let (runs, runs_whole) = line(run(3), &|at| {
            if at == run(3) {
                Above::Run(run(2))
            } else {
                Above::Unknown
            }
        });
        assert_eq!((&runs, runs_whole), (&vec![run(3), run(2)], false));
        let of = |place: Place, runs_whole: bool| {
            let work = Work {
                runs: &runs,
                runs_whole,
                projects: &[],
                accounts: &[],
                at: at(LATE),
            };
            let budgets = [budget(place, "10")];
            let holding = holding(&budgets, &work, &Zone::utc(), &Book::default());
            (holding.standing.len(), holding.runs)
        };
        let above = Place::Run(run(1));
        assert_eq!(of(above, false), (0, OfRuns::Unknown));
        assert_eq!(of(above, true), (0, OfRuns::Weighed), "another run's");
        assert_eq!(of(Place::Run(run(2)), false), (1, OfRuns::Unknown));
        assert_eq!(
            of(Place::Project(project(1)), false),
            (0, OfRuns::Unknown),
            "its cap may stand in a file of its project"
        );
        // The run that nobody knows may have a budget where nobody knows of any.
        let work = Work {
            runs: &runs,
            runs_whole,
            projects: &[],
            accounts: &[],
            at: at(LATE),
        };
        let none = holding(&[], &work, &Zone::utc(), &Book::default());
        assert_eq!(none.runs, OfRuns::Unknown);
    }

    #[test]
    fn the_line_of_a_run_ends_at_the_first_run_and_in_a_ring() {
        let of = |starts: &[(u8, u8)]| {
            line(run(3), &|at| {
                starts
                    .iter()
                    .find(|(below, _)| run(*below) == at)
                    .map_or(Above::First, |(_, above)| Above::Run(run(*above)))
            })
        };
        assert_eq!(of(&[]), (vec![run(3)], true));
        assert_eq!(
            of(&[(3, 2), (2, 1)]),
            (vec![run(3), run(2), run(1)], true),
            "the nearest first"
        );
        assert_eq!(
            of(&[(3, 2), (2, 1), (1, 2)]),
            (vec![run(3), run(2), run(1)], true),
            "each run of a ring once"
        );
        assert_eq!(of(&[(3, 3)]), (vec![run(3)], true), "a run above itself");
    }

    #[test]
    fn requests_of_unknown_cost_reach_a_cap_by_their_estimate_alone() {
        let of = |unpriced: u64, estimate: &str| {
            let mut book = Book::default();
            let count = Count::new(unpriced).unwrap_or_else(|error| panic!("{error:?}"));
            book.runs.insert(
                run(1),
                Spent {
                    money: dollars("10"),
                    unpriced: count,
                    estimate: dollars(estimate),
                },
            );
            let budgets = [budget(Place::Run(run(1)), "250")];
            let work = Work {
                runs: &[run(1)],
                runs_whole: true,
                projects: &[],
                accounts: &[],
                at: at(LATE),
            };
            holding(&budgets, &work, &Zone::utc(), &book).standing[0]
        };
        let (known, some) = (of(0, "0"), of(4_000, "0"));
        assert!(known.spent.is_whole());
        assert_eq!(some.spent.unpriced.get(), 4_000);
        assert!(!some.spent.is_whole(), "10 dollars are the least spent");
        assert_eq!((some.left(), some.reached()), (240_000_000, false));
        assert_eq!(some.left(), known.left(), "nobody knows their tokens");
        // The estimate stands beside the money and is taken off the cap with it.
        let weighed = of(4_000, "30");
        assert_eq!(weighed.spent.money, dollars("10"));
        assert_eq!((weighed.left(), weighed.reached()), (210_000_000, false));
        for (estimate, left, reached) in
            [("239.999999", 1, false), ("240", 0, true), ("900", 0, true)]
        {
            let standing = of(4_000, estimate);
            let got = (standing.left(), standing.reached());
            assert_eq!(got, (left, reached), "{estimate}");
        }
    }

    #[test]
    fn two_budgets_of_one_place_both_hold_and_the_least_binds() {
        let mut book = Book::default();
        let day = Zone::utc().day(at(LATE));
        book.runs.insert(run(1), spent("5"));
        for place in [Place::Project(project(1)), Place::Account(account(1))] {
            book.days.insert((place, day), spent("5"));
        }
        for (of, place) in [
            ("a run", Place::Run(run(1))),
            ("a project", Place::Project(project(1))),
            ("an account", Place::Account(account(1))),
        ] {
            let budgets = [budget(place, "50"), budget(place, "20")];
            let work = Work {
                runs: &[run(1)],
                runs_whole: true,
                projects: &[project(1)],
                accounts: &[account(1)],
                at: at(LATE),
            };
            let standing = holding(&budgets, &work, &Zone::utc(), &book).standing;
            let caps: Vec<Money> = standing.iter().map(|held| held.budget.cap).collect();
            assert_eq!(caps, vec![dollars("50"), dollars("20")], "{of}");
            assert_eq!(left(&standing), Some(15_000_000), "{of}");
        }
    }

    #[test]
    fn a_budget_of_an_account_that_no_account_was_weighed_for_is_said() {
        let of_account = [budget(Place::Account(account(1)), "10")];
        let of_run = [budget(Place::Run(run(1)), "10")];
        let held = |budgets: &[Budget], accounts: &[AccountId]| {
            let work = Work {
                runs: &[run(1)],
                runs_whole: true,
                projects: &[],
                accounts,
                at: at(LATE),
            };
            holding(budgets, &work, &Zone::utc(), &Book::default()).account
        };
        assert_eq!(held(&of_account, &[]), OfAccount::Unknown);
        assert_eq!(held(&of_account, &[account(1)]), OfAccount::Held);
        assert_eq!(held(&of_account, &[account(2)]), OfAccount::Free);
        assert_eq!(
            held(&of_run, &[]),
            OfAccount::Free,
            "no account has a budget"
        );
    }

    #[test]
    fn each_account_that_was_weighed_holds_the_work() {
        // A rotation that the budget of its account 1 lowered may land on account 2, whose budget
        // is weighed beside the first.
        let mut book = Book::default();
        let day = Zone::utc().day(at(LATE));
        book.days
            .insert((Place::Account(account(1)), day), spent("9"));
        book.days
            .insert((Place::Account(account(2)), day), spent("3"));
        let budgets = [
            budget(Place::Account(account(1)), "10"),
            budget(Place::Account(account(2)), "10"),
        ];
        let of = |accounts: &[AccountId]| {
            let work = Work {
                runs: &[],
                runs_whole: true,
                projects: &[],
                accounts,
                at: at(LATE),
            };
            left(&holding(&budgets, &work, &Zone::utc(), &book).standing)
        };
        assert_eq!(of(&[account(2)]), Some(7_000_000));
        assert_eq!(of(&[account(1), account(2)]), Some(1_000_000));
    }
}
