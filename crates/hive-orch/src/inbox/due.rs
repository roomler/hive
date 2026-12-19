//! What the tick of the daemon writes for the inbox: the expiry of an item whose deadline passed
//! with no answer, and the withdrawal of an item whose cause went away.
//!
//! The daemon asks [`due`] after each commit that the inbox reads and at [`next`], which its
//! timers hold. The time is the daemon's clock (`hive_core::clock::Clock`), and a test moves a
//! simulated one. Only an item that waits falls due, so what the daemon wrote closes the item and
//! is not due again.
//!
//! The cause of an item goes away with the earliest of these: the end of its session, for a
//! permission, a question or a session that was done, which wait on their session; the harness's
//! decision of the request, or the end of the request's turn, for a permission; a new turn of its
//! session after it was raised, for a session that was done. Any other kind outlives its session:
//! a failure of a crashed session sits at the session that its crash ended, and an exposed secret
//! is still live after the session that showed it. Where both the deadline and a cause have
//! passed, the earlier decides, and the cause where they fall at one time.
//!
//! A cause whose event is later than `now` is not due yet. The daemon asks again after the commit
//! of each event that the inbox reads, so the withdrawal falls due with the next commit at or
//! after that time, and [`next`] sets no timer for it.

use hive_core::event::EventId;
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::time::Timestamp;

use super::item::{Entry, State};
use super::record::{Inbox, Key};

/// One thing due.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Due {
    /// An item's deadline passed with no answer: the event `needs_you.expired`.
    Expire {
        /// The item.
        item: NeedsYouId,
    },
    /// What an item asked about went away: the event `needs_you.withdrawn`.
    Withdraw {
        /// The item.
        item: NeedsYouId,
        /// The event that took its cause away.
        cause: EventId,
    },
}

/// The event that took the cause of an item away, the earliest by time and then by id.
pub fn cause(inbox: &Inbox, entry: &Entry) -> Option<Key> {
    let waits_on_session = matches!(
        entry.raised.kind,
        NeedsYouKind::Permission { .. } | NeedsYouKind::Question {} | NeedsYouKind::Done {}
    );
    let session = entry
        .session
        .filter(|_| waits_on_session)
        .and_then(|session| inbox.session_ended(session));
    let own = match &entry.raised.kind {
        NeedsYouKind::Permission { request } => {
            let decided = inbox.decided(*request).map(|(key, _)| key);
            let turn = inbox
                .request(*request)
                .and_then(|asked| inbox.turn_ended(asked.turn));
            decided.into_iter().chain(turn).min()
        }
        NeedsYouKind::Done {} => entry
            .session
            .and_then(|session| inbox.prompted(session, entry.raised_at)),
        _ => None,
    };
    session.into_iter().chain(own).min()
}

/// What is due at `now`, in the order of the numbers of the items.
pub fn due(inbox: &Inbox, now: Timestamp) -> Vec<Due> {
    inbox
        .waiting()
        .iter()
        .filter_map(|entry| {
            let item = entry.raised.id;
            let cause = cause(inbox, entry).filter(|(at, _)| *at <= now);
            let deadline = entry
                .raised
                .deadline
                .filter(|deadline| *deadline <= now && entry.state() == State::Open);
            match (cause, deadline) {
                (Some((at, _)), Some(deadline)) if deadline < at => Some(Due::Expire { item }),
                (Some((_, cause)), _) => Some(Due::Withdraw { item, cause }),
                (None, Some(_)) => Some(Due::Expire { item }),
                (None, None) => None,
            }
        })
        .collect()
}

/// The next time an item expires after `now`, for the daemon's timers. A withdrawal falls due
/// with the event of its cause, which the daemon follows, and needs no timer.
pub fn next(inbox: &Inbox, now: Timestamp) -> Option<Timestamp> {
    inbox
        .waiting()
        .iter()
        .filter(|entry| entry.state() == State::Open)
        .filter_map(|entry| entry.raised.deadline)
        .filter(|deadline| *deadline > now)
        .min()
}
