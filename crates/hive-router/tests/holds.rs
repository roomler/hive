//! The two reads of a budget, what its place spent and what it holds, beside work that spends in
//! between.
//!
//! The test stands outside the crate since its place changes from one read to the next, and no
//! source file of the router keeps state between two calls (`tests/pure.rs`).

use std::cell::Cell;

use hive_core::cost::Money;
use hive_core::id::{AccountId, ProjectId, RANDOM_BYTES, RunId};
use hive_core::time::Timestamp;
use hive_router::budget::{Budget, Held, Place, Spending, Spent, Unpriced, Work, holding};
use hive_store::projections::cost::day::{Day, Zone};

fn at() -> Timestamp {
    Timestamp::from_unix_millis(1_797_895_800_000).expect("a time")
}

fn dollars(amount: u64) -> Money {
    Money::from_micros(amount * 1_000_000).expect("an amount")
}

/// A place whose one hold of 25 dollars turns into spend after the first read of either.
#[derive(Default)]
struct Turning(Cell<bool>);

impl Turning {
    fn spent(&self) -> Spent {
        let turned = self.0.replace(true);
        Spent {
            money: if turned { dollars(25) } else { Money::ZERO },
            ..Spent::NONE
        }
    }
}

impl Spending for Turning {
    fn run(&self, _: RunId) -> Spent {
        self.spent()
    }

    fn project(&self, _: ProjectId, _: Day) -> Spent {
        self.spent()
    }

    fn account(&self, _: AccountId, _: Day) -> Spent {
        self.spent()
    }

    fn held(&self, _: Place, at: Timestamp) -> Option<Held> {
        let turned = self.0.replace(true);
        (!turned).then_some(Held {
            money: dollars(25),
            since: at,
        })
    }

    fn unpriced(&self, _: Place, _: Option<Day>) -> Vec<Unpriced> {
        Vec::new()
    }
}

#[test]
fn a_request_counted_between_the_two_reads_is_in_both_and_never_in_neither() {
    let run = RunId::new(at(), [1; RANDOM_BYTES]);
    let project = ProjectId::new(at(), [2; RANDOM_BYTES]);
    let account = AccountId::new(at(), [3; RANDOM_BYTES]);
    let work = Work {
        runs: &[run],
        runs_whole: true,
        projects: &[project],
        accounts: &[account],
        at: at(),
    };
    for (named, place) in [
        ("a run", Place::Run(run)),
        ("a project", Place::Project(project)),
        ("an account", Place::Account(account)),
    ] {
        let cap = dollars(30);
        let budgets = [Budget { place, cap }];
        let holding = holding(&budgets, &work, &Zone::utc(), &Turning::default());
        let [standing] = &holding.standing[..] else {
            panic!("one budget of {named} and not {}", holding.standing.len());
        };
        // The 25 dollars are counted twice for a moment, and so the work asks again.
        assert_eq!(standing.spent.money, dollars(25), "{named}");
        assert_eq!(standing.left(), 0, "{named}");
    }
}
