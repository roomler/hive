//! Generators of the data of the budget family.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, event_id, kind};
use super::{account_ref, any_count, every, id, money, name, timestamp};
use crate::event::budget::{
    BoundPlace, BudgetBound, BudgetCure, BudgetDay, BudgetPin, BudgetPlace, LeftOut, LeftOutWhy,
    Reached, Refused, Set,
};
use crate::id::{ProjectId, RunId};

/// Any place of a budget.
pub fn budget_place() -> impl Strategy<Value = BudgetPlace> {
    prop_oneof![
        Just(BudgetPlace::Run {}),
        id(ProjectId::new).prop_map(|project| BudgetPlace::Project { project }),
        account_ref().prop_map(|account| BudgetPlace::Account { account }),
    ]
}

/// Any day of a budget: a time and a later one.
fn budget_day() -> impl Strategy<Value = BudgetDay> {
    (timestamp(), timestamp())
        .prop_filter("a day that starts when it ends", |(one, other)| {
            one != other
        })
        .prop_map(|(one, other)| BudgetDay {
            from: one.min(other),
            until: one.max(other),
        })
}

/// Any place of a budget that bound a piece of work.
pub fn bound_place() -> impl Strategy<Value = BoundPlace> {
    prop_oneof![
        id(RunId::new).prop_map(|run| BoundPlace::Run { run }),
        id(ProjectId::new).prop_map(|project| BoundPlace::Project { project }),
        account_ref().prop_map(|account| BoundPlace::Account { account }),
    ]
}

/// Any budget that bound a piece of work, with a day exactly where its place has one.
pub fn budget_bound() -> impl Strategy<Value = BudgetBound> {
    let pin =
        (name(), of(id(ProjectId::new))).prop_map(|(rule, project)| BudgetPin { rule, project });
    let spend = (money(), any_count(), money());
    (
        bound_place(),
        budget_day(),
        money(),
        every(),
        spend,
        of(pin),
        every(),
    )
        .prop_map(
            |(place, day, cap, unit, (spent, unpriced, held), pin, cure)| BudgetBound {
                day: (!matches!(place, BoundPlace::Run { .. })).then_some(day),
                place,
                cap,
                unit,
                spent,
                unpriced,
                held,
                pin,
                cure,
            },
        )
}

/// Any reason to pass an account over.
pub fn left_out_why() -> impl Strategy<Value = LeftOutWhy> {
    prop_oneof![
        Just(LeftOutWhy::NotAllowed {}),
        of(timestamp()).prop_map(|resets| LeftOutWhy::UsedUp { resets }),
        budget_bound().prop_map(|bound| LeftOutWhy::Budget { bound }),
    ]
}

/// Any account that a placement passed over.
pub fn left_out() -> impl Strategy<Value = LeftOut> {
    (of(account_ref()), left_out_why()).prop_map(|(account, why)| LeftOut { account, why })
}

/// The generators of the kinds of the budget family. A budget that is reached names a day exactly
/// where its place has one. A budget of a run outside a run, or any other inside one, breaks a rule
/// of the kind, which [`event_of`](super::event_of) keeps.
pub(super) fn budget_kinds() -> Vec<Generator> {
    let set = (budget_place(), of(money()), every()).prop_map(|(budget, cap, unit)| Set {
        budget,
        cap,
        unit,
    });
    let spend = (money(), any_count());
    let reached = (budget_place(), budget_day(), money(), every(), spend).prop_map(
        |(budget, day, cap, unit, (spent, unpriced))| Reached {
            day: (!budget.is_run()).then_some(day),
            budget,
            cap,
            unit,
            spent,
            unpriced,
        },
    );
    // A refusal names a reached budget where a higher cap would let the work through, and where only
    // a price would, exactly if the cap is spent. Work that only waits is not refused.
    let left_out = proptest::collection::vec(left_out(), 0..=2);
    let cures = (event_id(), any::<bool>());
    let refused = (cures, every(), every(), budget_bound(), left_out).prop_map(
        |((event, by_price), work, tier, bound, left_out)| {
            let reached = (!by_price || bound.spent >= bound.cap).then_some(event);
            let cure = if by_price {
                BudgetCure::Price
            } else {
                BudgetCure::Cap
            };
            Refused {
                bound: BudgetBound { cure, ..bound },
                reached,
                work,
                tier,
                left_out,
            }
        },
    );
    vec![kind(set), kind(reached), kind(refused)]
}
