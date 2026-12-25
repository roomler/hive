//! What the log says of a budget that bound a piece of work (`hive_core::event::budget`), from what
//! the enforcement answered (`hive_router::enforce`).
//!
//! Every refusal of a budget is one `budget.refused`, for the work that it names. Where the budget
//! is reached it names the `budget.reached` of it, which the caller writes first where none stands yet
//! for the same place, day and cap. That is so wherever a higher cap would have let the work through,
//! and where only a price would and the cap is spent as well. A missing price alone reaches no budget,
//! so such a refusal names none.
//!
//! `budget.refused` names the tier that the rules gave the work. So where nobody knows the tier, as where a
//! file of the routes does not read, the log says that the budget is reached and no more
//! ([`ReachedBudget`]).

use hive_core::cost::Money;
use hive_core::event::EventId;
use hive_core::event::budget::{
    self as core, BoundPlace, BudgetBound, BudgetCure, BudgetDay, BudgetPin, BudgetPlace,
    BudgetUnit, BudgetWork, LeftOutWhy, Reached,
};
use hive_core::event::placement::{DecidedLimits, ListsAsked, Unweighed};
use hive_core::id::RunId;
use hive_core::placement::{AccountRef, Tier};
use hive_router::budget::{OfAccount, OfRuns, Place, Standing};
use hive_router::enforce::{Bound, Cure, LeftOut, OfLists, Pin, Placed, Why};
use hive_store::projections::cost::day::Zone;

/// Work that a budget refused, as the log says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Refusal {
    /// The reached budget, or `None` where only a price is missing and the cap is not spent. An event
    /// with the same place, day and cap is the same fact, whatever was spent since.
    pub reached: Option<Reached>,
    /// The run in which that event stands: the run of a budget of a run, which may be one above the
    /// run of the work, and `None` for the budget of a day.
    pub run: Option<RunId>,
    /// What was refused.
    pub work: BudgetWork,
    /// The tier that the rules gave the work.
    pub tier: Tier,
    /// The budget as it stood.
    pub bound: BudgetBound,
    /// The accounts that were left out before.
    pub left_out: Vec<core::LeftOut>,
}

/// A reached budget that refused work of which nobody knows the tier, as the log says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReachedBudget {
    /// The reached budget. An event with the same place, day and cap is the same fact, whatever was spent
    /// since.
    pub reached: Reached,
    /// The run in which that event stands, as [`Refusal::run`].
    pub run: Option<RunId>,
}

impl ReachedBudget {
    /// The budget `bound` that refused the work, which a higher cap would have let through.
    pub fn of(bound: &Bound, zone: &Zone) -> Self {
        Self {
            reached: reached(&bound.standing, zone),
            run: run_of(&bound.standing),
        }
    }
}

impl Refusal {
    /// The refusal of `work` by a budget, with the accounts that the enforcement left out. It is
    /// for a budget that refuses for good: work that only waits is no refusal.
    pub fn new(
        work: BudgetWork,
        tier: Tier,
        bound: &Bound,
        left_out: &[LeftOut],
        zone: &Zone,
    ) -> Self {
        let standing = &bound.standing;
        Self {
            // Where the price of the tier's model is missing, the log names a reached budget only
            // where the money that is known spent the cap, and never by an estimate.
            reached: (bound.cure == Cure::Cap || standing.spent.money >= standing.budget.cap)
                .then(|| reached(standing, zone)),
            run: run_of(standing),
            work,
            tier,
            bound: bound_of(bound, zone),
            left_out: left_out.iter().map(|one| left_out_of(one, zone)).collect(),
        }
    }

    /// The refused work, naming the event of the reached budget where one is reached.
    pub fn refused(&self, reached: Option<EventId>) -> core::Refused {
        core::Refused {
            reached,
            work: self.work,
            tier: self.tier,
            bound: self.bound.clone(),
            left_out: self.left_out.clone(),
        }
    }
}

/// What a placement was held to beside the router, as its decision says it.
pub fn limits_of(placed: &Placed, zone: &Zone) -> DecidedLimits {
    let holding = &placed.holding;
    let account = (holding.account == OfAccount::Unknown).then_some(Unweighed::Account);
    let runs = (holding.runs == OfRuns::Unknown).then_some(Unweighed::Runs);
    DecidedLimits {
        lowered: placed
            .lowered
            .iter()
            .map(|one| bound_of(one, zone))
            .collect(),
        left_out: placed
            .left_out
            .iter()
            .map(|one| left_out_of(one, zone))
            .collect(),
        lost: placed.lost.as_ref().map(|one| bound_of(one, zone)),
        accounts: match placed.lists {
            OfLists::Asked => ListsAsked::Asked,
            OfLists::Unknown => ListsAsked::Unknown,
            OfLists::Unread => ListsAsked::Unread,
        },
        unweighed: account.into_iter().chain(runs).collect(),
    }
}

/// A budget as it stood when it bound a piece of work.
fn bound_of(bound: &Bound, zone: &Zone) -> BudgetBound {
    let standing = &bound.standing;
    BudgetBound {
        place: match standing.budget.place {
            Place::Run(run) => BoundPlace::Run { run },
            Place::Project(project) => BoundPlace::Project { project },
            Place::Account(account) => BoundPlace::Account {
                account: AccountRef::Listed { account },
            },
        },
        day: day(standing, zone),
        cap: standing.budget.cap,
        unit: BudgetUnit::Money,
        spent: standing.spent.money,
        unpriced: standing.spent.unpriced,
        held: standing.held.map_or(Money::ZERO, |held| held.money),
        pin: bound.pin.as_ref().map(pin),
        cure: match bound.cure {
            Cure::Cap => BudgetCure::Cap,
            Cure::Price => BudgetCure::Price,
            Cure::Wait => BudgetCure::Wait,
        },
    }
}

/// An account that a placement passed over.
fn left_out_of(one: &LeftOut, zone: &Zone) -> core::LeftOut {
    core::LeftOut {
        account: one.account.clone(),
        why: match &one.why {
            Why::NotAllowed => LeftOutWhy::NotAllowed {},
            Why::UsedUp { resets } => LeftOutWhy::UsedUp { resets: *resets },
            Why::Budget(bound) => LeftOutWhy::Budget {
                bound: bound_of(bound, zone),
            },
        },
    }
}

fn pin(pin: &Pin) -> BudgetPin {
    BudgetPin {
        rule: pin.rule.clone(),
        project: pin.project,
    }
}

/// The day of a budget of a day, from its first moment to the first of the next.
fn day(standing: &Standing, zone: &Zone) -> Option<BudgetDay> {
    let (from, until) = zone.span(standing.day?);
    Some(BudgetDay { from, until })
}

/// The run in which the event of a reached budget stands: none for the budget of a day.
fn run_of(standing: &Standing) -> Option<RunId> {
    match standing.budget.place {
        Place::Run(run) => Some(run),
        Place::Project(_) | Place::Account(_) => None,
    }
}

/// The event of a reached budget.
pub(super) fn reached(standing: &Standing, zone: &Zone) -> Reached {
    Reached {
        budget: match standing.budget.place {
            Place::Run(_) => BudgetPlace::Run {},
            Place::Project(project) => BudgetPlace::Project { project },
            Place::Account(account) => BudgetPlace::Account {
                account: AccountRef::Listed { account },
            },
        },
        day: day(standing, zone),
        cap: standing.budget.cap,
        unit: BudgetUnit::Money,
        spent: standing.spent.money,
        unpriced: standing.spent.unpriced,
    }
}

#[cfg(test)]
mod tests {
    use hive_core::cost::Count;
    use hive_core::id::{AccountId, ProjectId, RANDOM_BYTES};
    use hive_core::time::Timestamp;
    use hive_router::budget::{Budget, Held, Spent};

    use super::*;

    /// 2026-12-21T23:30:00Z, which is the next day in Vienna.
    const NOW: i64 = 1_797_895_800_000;

    fn at() -> Timestamp {
        Timestamp::from_unix_millis(NOW).unwrap_or_else(|error| panic!("a time: {error}"))
    }

    fn micros(amount: u64) -> Money {
        Money::from_micros(amount).unwrap_or_else(|error| panic!("{amount}: {error:?}"))
    }

    fn vienna() -> Zone {
        Zone::named("Europe/Vienna").unwrap_or_else(|error| panic!("{error}"))
    }

    fn account() -> AccountId {
        AccountId::new(at(), [8; RANDOM_BYTES])
    }

    fn bound(place: Place, cure: Cure) -> Bound {
        Bound {
            standing: Standing {
                budget: Budget {
                    place,
                    cap: micros(80),
                },
                day: match place {
                    Place::Run(_) => None,
                    Place::Project(_) | Place::Account(_) => Some(vienna().day(at())),
                },
                spent: Spent {
                    money: micros(60),
                    unpriced: Count::new(2).unwrap_or_else(|error| panic!("{error:?}")),
                    estimate: Money::ZERO,
                },
                held: Some(Held {
                    money: micros(15),
                    since: at(),
                }),
            },
            pin: None,
            cure,
        }
    }

    #[test]
    fn a_budget_of_a_day_is_said_with_the_day_of_the_persons_zone() {
        let project = ProjectId::new(at(), [1; RANDOM_BYTES]);
        let said = bound_of(&bound(Place::Project(project), Cure::Wait), &vienna());
        let day = said.day.unwrap_or_else(|| panic!("a day"));
        assert_eq!(day.from.to_string(), "2026-12-21T23:00:00.000Z");
        assert_eq!(day.until.to_string(), "2026-12-22T23:00:00.000Z");
        assert_eq!(
            (said.cap, said.spent, said.held),
            (micros(80), micros(60), micros(15))
        );
        assert_eq!((said.unpriced.get(), said.cure), (2, BudgetCure::Wait));
        let run = RunId::new(at(), [5; RANDOM_BYTES]);
        assert_eq!(
            bound_of(&bound(Place::Run(run), Cure::Cap), &vienna()).day,
            None
        );
    }

    #[test]
    fn a_refused_launch_says_each_account_that_was_left_out_and_why() {
        let of_account = bound(Place::Account(account()), Cure::Cap);
        let listed = Some(AccountRef::Listed { account: account() });
        let left_out = [
            LeftOut {
                account: None,
                why: Why::NotAllowed,
            },
            LeftOut {
                account: listed.clone(),
                why: Why::UsedUp { resets: Some(at()) },
            },
            LeftOut {
                account: listed.clone(),
                why: Why::Budget(Box::new(of_account.clone())),
            },
        ];
        let zone = vienna();
        let refusal = Refusal::new(
            BudgetWork::Launch,
            Tier::Deep,
            &of_account,
            &left_out,
            &zone,
        );
        let budget = bound_of(&of_account, &zone);
        let core = |account: Option<AccountRef>, why: LeftOutWhy| core::LeftOut { account, why };
        assert_eq!(
            refusal.refused(None).left_out,
            [
                core(None, LeftOutWhy::NotAllowed {}),
                core(listed.clone(), LeftOutWhy::UsedUp { resets: Some(at()) }),
                core(listed.clone(), LeftOutWhy::Budget { bound: budget }),
            ]
        );
        let reached = refusal
            .reached
            .unwrap_or_else(|| panic!("a reached budget"));
        let place = listed.map(|account| BudgetPlace::Account { account });
        assert_eq!(Some(reached.budget), place);
        assert_eq!(reached.day, refusal.bound.day);
        assert!(
            reached.day.is_some(),
            "the budget of an account is of a day"
        );
        assert_eq!(refusal.run, None, "a budget of a day stands in no run");
    }
}
