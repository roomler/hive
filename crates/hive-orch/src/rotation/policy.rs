//! When a session rotates by policy, and when it is asked for a handoff while it stands idle
//! (`docs/concepts/rotation.md`, when it fires).
//!
//! **A session that the person started by hand is the person's.** No policy rotates it, packs it, ends
//! it or sends it anything, whatever its context, its account or its node: there only the person's
//! own word acts ([`by_hand`](super::decide::by_hand), [`come_back`](super::decide::come_back)). A
//! session is Hive's where Hive launched it ([`Launcher`]), and each function here that lets policy
//! act takes that first.
//!
//! [`due`] says whether a session is to rotate now, and for which cause. It rotates no session
//! whose turn runs or that waits for the person: a turn that is cut loses its work, and an answer
//! has to reach the session that asked. What is due then is due at the end of that turn as well.
//! Where several causes hold at once, the one that leaves the least time comes first: a restart
//! ends the session whatever else holds, a limit takes the turn that a handoff needs, and a full
//! context only makes each request dearer.
//!
//! [`wait_or_move`] weighs a rotation for an account that is close to its limit against the wait for
//! its reset: a reset that comes before the cache goes cold is waited for, since the session then
//! goes on for the price of a read.
//!
//! [`idle_handoff`] says whether an idle session is worth a handoff. No session rotates because it
//! is idle: the handoff is kept, and whoever comes back to the session, or a prompt that nobody
//! typed, starts the next generation from it.

use hive_core::account::Share;
use hive_core::spine::RotationCause;
use hive_core::time::Timestamp;

use super::decide::{Kept, Standing};
use super::settings::Settings;

/// Who launched a session, as its `session.launched` says: the log holds one for each session that
/// Hive launched, and for no other.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Launcher {
    /// Somebody started it by hand, in a terminal or an editor, and Hive only sees it.
    Person,
    /// Hive launched it.
    Hive,
}

/// What a session does at the time of the look.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Doing {
    /// Its turn ended, and nothing runs.
    Idle,
    /// A turn runs.
    Working,
    /// It waits for a permission or for the answer to a question.
    Waiting,
}

/// How the account of a session stands to the threshold at which the person's order moves its
/// running sessions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Account {
    /// The session stays on it: the account is below the threshold, or nothing says where the
    /// session could go.
    Stays,
    /// The session is to move to the next account of the order.
    Passed {
        /// When the window that passed the threshold resets, where a reading says it.
        resets_at: Option<Timestamp>,
    },
}

/// What policy reads of a session that lives.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    /// Who launched it.
    pub launcher: Launcher,
    /// What it does.
    pub doing: Doing,
    /// The share of the window of its model that its context takes, where the window is known.
    pub share: Option<Share>,
    /// When its cache goes cold or went cold, where it has one.
    pub cold_at: Option<Timestamp>,
    /// How its account stands.
    pub account: Account,
    /// Whether the node is about to restart, or Hive is to stop on it with its sessions.
    pub restart: bool,
}

/// The cause for which a session is to rotate at `now`, or `None` where it goes on.
pub fn due(settings: &Settings, seen: &Seen, now: Timestamp) -> Option<RotationCause> {
    if !settings.on || seen.launcher != Launcher::Hive || seen.doing != Doing::Idle {
        return None;
    }
    if seen.restart {
        return Some(RotationCause::Loss);
    }
    if let Account::Passed { resets_at } = seen.account
        && wait_or_move(resets_at, seen.cold_at, now) == WaitOrMove::Move
    {
        return Some(RotationCause::Account);
    }
    seen.share
        .is_some_and(|share| share >= settings.context)
        .then_some(RotationCause::Context)
}

/// What a session does whose account is close to its limit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WaitOrMove {
    /// It stays, and gets no prompt that nobody typed until the reset.
    Wait {
        /// The reset.
        until: Timestamp,
    },
    /// It rotates to the next account.
    Move,
}

/// Whether a session waits for the reset of its account or moves: it waits where the reset comes no
/// later than its cache goes cold. A cache that is cold at `now` holds nobody back, and neither does
/// a reset that no reading names.
pub fn wait_or_move(
    resets_at: Option<Timestamp>,
    cold_at: Option<Timestamp>,
    now: Timestamp,
) -> WaitOrMove {
    match (resets_at, cold_at) {
        (Some(until), Some(cold_at)) if now < cold_at && until <= cold_at => {
            WaitOrMove::Wait { until }
        }
        _ => WaitOrMove::Move,
    }
}

/// Whether an idle session is asked for a handoff now, while that costs little: Hive launched it, it
/// can answer, its cache is warm, and its handoff is not current. A small context is resumed in place whenever
/// somebody comes back to it, so a handoff of it would be paid for and never read.
pub fn idle_handoff(launcher: Launcher, standing: &Standing, large: u64) -> bool {
    launcher == Launcher::Hive
        && standing.can_answer()
        && standing.warm
        && standing.context >= large
        && standing.handoff != Kept::Current
}

#[cfg(test)]
mod tests;
