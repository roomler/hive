//! The order of the accounts as the router of the contract takes it
//! ([`State::accounts`](crate::contract::State::accounts)).
//!
//! The router takes the first account that has headroom and a profile, and enforcement
//! ([`crate::enforce`]) goes on to the next one where a budget leaves an account out. Neither knows
//! the person's rules for using the accounts, so the list that they get holds them already: an
//! account has headroom in it where a new session may start there now, and stands in the place in
//! which the rules ask it.
//!
//! This is a pure core of the nightly mutation lane (B23).

use hive_core::id::{AccountId, NodeId};
use hive_core::name::HarnessName;
use hive_core::time::Timestamp;

use super::{Held, Judged, Order, Step, UsedUp, Why};
use crate::contract::{AccountState, Headroom, Share};

/// The accounts for a launch at a time, each with its profiles.
///
/// - An account that is past `new_sessions_until` is used up until its reset, so that a placement
///   that passes it by names it with that time.
/// - One that the project may not use is as any other here: enforcement leaves it out and names it.
/// - One that the person skips, one without a profile, one that a step between two subscriptions may not
///   reach, an API account for which nobody gave the word, and every account from a step on that waits for
///   the person have nothing left. The router tells them as used up with no reset known, so the caller takes
///   the words from the answer of [`choose`](super::choose).
/// - While such a step waits, each account on which a new session may start all the same has headroom
///   here, after every account that takes the work without a question.
///
/// Each account of the order stands in the list once, so the list is empty only where the person lists
/// no account. To the router and to enforcement an empty list says that no order is known, and they
/// would place the work on whatever login the harness has.
///
/// A budget is none of the rules here, and an account that its budget leaves out keeps its headroom, so that
/// enforcement leaves it out by the budget and says so. Where the step to it is not free it has nothing left all the
/// same, since a budget that is not reached may let the work go on there. The caller names each account that its budget
/// leaves out ([`Candidate::spent`](super::Candidate::spent)), so the accounts behind a step that waits for the person
/// have nothing left, whatever moved the work.
///
/// The router records [`AccountSource::Priority`](hive_core::placement::AccountSource::Priority) for
/// any account of a list. The caller takes the source of the placement from
/// [`choose`](super::choose), which knows the strategy.
pub fn states(
    order: &Order<'_>,
    profiles: &dyn Fn(AccountId) -> Vec<(NodeId, HarnessName)>,
    now: Timestamp,
) -> Vec<AccountState> {
    let mut held = None;
    let mut unpaid = None;
    let mut listed: Vec<(usize, Headroom)> = Vec::new();
    let nothing = || Headroom::Left(share(0));
    for at in order.ranked(now) {
        if held.is_some() {
            listed.push((at, nothing()));
            continue;
        }
        let step = |left, waits| Held {
            to: at,
            left,
            waits,
        };
        match order.judge(at, None, now) {
            Judged::Takes => listed.push((at, room(order, at, now))),
            // Enforcement leaves it out by its budget, and says so.
            Judged::Passed(Why::UsedUp(past)) if past.window.is_none() => {
                let is_free = matches!(order.step(at, None, now), Step::Free);
                let left = if is_free {
                    room(order, at, now)
                } else {
                    nothing()
                };
                listed.push((at, left));
            }
            Judged::Passed(Why::UsedUp(past)) => listed.push((at, used_up(&past))),
            Judged::Passed(Why::NotAllowed) => listed.push((at, room(order, at, now))),
            Judged::Passed(_) => listed.push((at, nothing())),
            Judged::Asks { left, .. } => {
                held = Some(step(left, false));
                listed.push((at, nothing()));
            }
            Judged::Waits { left } => {
                held = Some(step(left, true));
                listed.push((at, nothing()));
            }
            Judged::Unanswered { left } => {
                unpaid.get_or_insert(step(left, false));
                listed.push((at, nothing()));
            }
        }
    }
    if let Some(held) = held.or(unpaid) {
        let mut rooms = order.ranked(now);
        rooms.retain(|on| {
            // One that takes the work without a question stands in its place already.
            let mut all = listed.iter();
            let takes = all.any(|(at, headroom)| at == on && headroom.left_at(now));
            !takes && order.rooms(*on, held, now)
        });
        listed.retain(|(at, _)| !rooms.contains(at));
        listed.extend(rooms.into_iter().map(|on| (on, room(order, on, now))));
    }
    let state = |(at, headroom): (usize, Headroom)| {
        let account = order.accounts[at].account.id;
        let mut state = AccountState::new(account, headroom);
        state.profiles = profiles(account);
        state
    };
    listed.into_iter().map(state).collect()
}

/// The headroom of an account that may take work: what is left of its fullest window, and never
/// nothing, since the share is rounded and the rules let the work start there.
fn room(order: &Order<'_>, at: usize, now: Timestamp) -> Headroom {
    let windows = order.accounts[at].windows.iter();
    let used = windows
        .map(|window| super::used_at(window, now).parts())
        .max();
    let left = 100 - used.unwrap_or(0).div_ceil(10_000).min(99);
    Headroom::Left(share(left))
}

/// The headroom of an account that is past the threshold.
fn used_up(past: &UsedUp) -> Headroom {
    match past.resets {
        Some(until) => Headroom::UsedUp { until },
        None => Headroom::Left(share(0)),
    }
}

/// A share of the contract from a percentage of 100 at most.
fn share(percent: u32) -> Share {
    let percent = u8::try_from(percent.min(100)).unwrap_or(100);
    Share::new(percent).unwrap_or_else(|| unreachable!("a percentage of 100 at most"))
}
