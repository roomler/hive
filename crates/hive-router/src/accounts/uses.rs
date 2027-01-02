//! What the order makes of each account at a time, for the surfaces that show the list of the accounts
//! ([`uses`]).
//!
//! This is a pure core of the nightly mutation lane (B23).

use hive_core::id::AccountId;
use hive_core::time::Timestamp;

use super::{Choice, Judged, Order, Question, UsedUp, Why, choose, past};

/// What the order makes of an account at a time.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Use {
    /// A new session starts on it now.
    Takes,
    /// It has room, and stands behind the account on which new sessions start.
    Behind,
    /// It has room, and no new session starts on it: the step to it is held by `never`, by the answer to
    /// wait or, to an API account, by a question that nobody answered, also while an account before it takes
    /// the new sessions. Where none takes them, an account behind such a step or behind a question is held as
    /// well.
    Held,
    /// It has room, and the step to it waits for the answer to this question.
    Asked(Question),
    /// The person leaves it out, until this time or until they take it back.
    Skipped {
        /// Until when.
        until: Option<Timestamp>,
    },
    /// It is past the threshold for new sessions.
    UsedUp(UsedUp),
}

/// What the order makes of each of its accounts, in the person's order. The skip of an account is told
/// before its windows, since it is the person's own word and holds whatever the windows say.
pub fn uses(order: &Order<'_>, now: Timestamp) -> Vec<(AccountId, Use)> {
    let (on, asks) = match choose(order, now) {
        Choice::Use(chosen) => (Some(chosen.account), None),
        Choice::Ask {
            question,
            meanwhile,
            ..
        } => (meanwhile.map(|chosen| chosen.account), Some(question)),
        Choice::Hold { .. } | Choice::Stop { .. } | Choice::Nowhere { .. } => (None, None),
    };
    let one = |at: usize| {
        let one = &order.accounts[at];
        let account = one.account.id;
        if let Some(skip) = one.skip.filter(|_| one.skipped(now)) {
            return (account, Use::Skipped { until: skip.until });
        }
        if on == Some(account) {
            return (account, Use::Takes);
        }
        if let Some(past) = past(one.windows, order.threshold(), now) {
            return (account, Use::UsedUp(past));
        }
        let to_it = |question: &Question| question.move_to == Some(account);
        if let Some(question) = asks.clone().filter(to_it) {
            return (account, Use::Asked(question));
        }
        let held = matches!(
            order.judge(at, None, now),
            Judged::Passed(Why::Never { .. }) | Judged::Waits { .. } | Judged::Unanswered { .. }
        );
        if held || on.is_none() {
            (account, Use::Held)
        } else {
            (account, Use::Behind)
        }
    };
    (0..order.accounts.len()).map(one).collect()
}
