//! The two commands of the mock on the order of the person's accounts, where it was started to take
//! them ([`super::Options::account_order`]), and what its list says of each account then.
//!
//! The mock writes no event, as with the commands of the inbox: it answers a command `202`, and its
//! accounts stand after it as before. It refuses each command that the contract refuses, but for what an
//! accounts file alone gives cause to, since it has none (`hive_api::contract::account_order`).

use hive_api::contract::account_order::{OrderBody, SkipBody};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::views::{AccountState, AccountView, LastPlacement};
use hive_core::actor::Actor;
use hive_core::id::AccountId;
use hive_core::placement::AccountRef;
use hive_core::time::Timestamp;

use super::super::golden::Views;

/// The accounts of the person's list, in their order.
pub(in crate::mock_api) fn listed(views: &Views) -> Vec<AccountId> {
    let accounts = views.accounts.iter();
    accounts
        .filter_map(|view| Some(view.account.as_ref()?.id))
        .collect()
}

/// The refusal of a skip of an account of the list at `now`, or `None` where the mock takes it.
pub(super) fn not_skipped(
    body: &SkipBody,
    actor: Option<&Actor>,
    now: Timestamp,
) -> Option<Problem> {
    if let Some(problem) = not_the_persons(actor) {
        return Some(problem);
    }
    if !body.skipped && body.until.is_some() {
        return Some(refused(
            "A skip that is taken back has no end: send until as null.",
        ));
    }
    body.until
        .is_some_and(|until| until <= now)
        .then(|| refused("The end of the skip has passed: name a later one, or null."))
}

/// The refusal of a new order where the accounts stand in the order `listed`, or `None` where the mock
/// takes it. The order that was seen is judged first.
pub(super) fn not_ordered(
    body: &OrderBody,
    actor: Option<&Actor>,
    listed: &[AccountId],
) -> Option<Problem> {
    if let Some(problem) = not_the_persons(actor) {
        return Some(problem);
    }
    if body.seen != listed {
        return Some(Problem::new(
            ErrorCode::CommandConflict,
            "The accounts have another order than the one that you saw: read them again.",
        ));
    }
    let named = |account: &AccountId| body.order.contains(account);
    if body.order.len() != listed.len() || !listed.iter().all(named) {
        return Some(refused(
            "A new order names each account of the list once, and no other.",
        ));
    }
    (body.order == listed).then(|| refused("The accounts stand in this order already."))
}

fn refused(message: &str) -> Problem {
    Problem::new(ErrorCode::CommandRefused, message)
}

fn not_the_persons(actor: Option<&Actor>) -> Option<Problem> {
    (!matches!(actor, Some(Actor::Person { .. }))).then(|| {
        refused(
            "The order of the accounts is the person's: the processes of a session change none of it.",
        )
    })
}

/// Says of each account of the list what the order makes of it: the first takes the new sessions and the
/// others stand behind it, as no window of a golden log is used up that a list of the mock shows. Beside
/// it stands the newest decision that chose the account.
pub(super) fn say(items: &mut [AccountView], views: &Views) {
    let mut taken = false;
    for item in items {
        let Some(account) = item.account.as_ref().map(|account| account.id) else {
            continue;
        };
        item.state = Some(if taken {
            AccountState::Fallback {}
        } else {
            AccountState::InUse {}
        });
        taken = true;
        item.last = last(views, account);
    }
}

/// The newest decision of the router that chose an account.
pub(in crate::mock_api) fn last(views: &Views, account: AccountId) -> Option<LastPlacement> {
    let chose = Some(AccountRef::Listed { account });
    let mut newest_first = views.placements.iter();
    newest_first
        .find(|view| view.decided.placement.account == chose)
        .map(|view| LastPlacement {
            event: view.event,
            at: view.at,
            session: view.session,
            decided: view.decided.clone(),
        })
}
