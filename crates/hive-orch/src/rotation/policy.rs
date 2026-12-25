//! When a session rotates by policy, and when it is asked for a handoff while it stands idle
//! (`docs/concepts/rotation.md`, when it fires).
//!
//! **A session that the person started by hand is the person's.** No policy rotates it, packs it, ends
//! it or sends it anything, whatever its context, its account or its node: there only the person's
//! own word acts ([`by_hand`](super::decide::by_hand), [`come_back`](super::decide::come_back)). A
//! session is Hive's where Hive launched it ([`Launcher`]), and each function here that lets policy
//! act takes that first.
//!
//! **A rotation by policy ends nothing that works.** It takes no session whose turn runs or that waits for
//! the person: a turn that is cut loses its work, and an answer has to reach the session that asked. It
//! takes none in which anything runs on after its turn, a worker or a command in the background, since
//! that ends with the session ([`Beside`]). What nobody knows counts as running. What is due then is due
//! once the session rests as well.
//!
//! **And none rotates without need.** [`due`] says whether a session is to rotate now, and what for. A
//! context is due once it takes the share of its window that the person set, and never before it is large:
//! a session starts with some tens of thousands of tokens, which on a small window are a share of it from
//! the first turn on. An account comes before a context, since a limit takes the turn that a handoff
//! needs, and what is due names the pair of accounts that the person said yes to, so that whoever carries
//! the rotation out can go to no other. A planned restart launches nothing: the next session would end
//! with the restart as well. The agent is asked for a handoff that is kept ([`before_a_restart`]), and
//! whoever comes back after the restart goes on from it.
//!
//! [`wait_or_move`] weighs a rotation for an account that is close to its limit against the wait for
//! its reset: a reset that comes before the cache goes cold is waited for, since the session then
//! goes on for the price of a read.
//!
//! [`idle_handoff`] says whether an idle session is worth a handoff. No session rotates because it
//! is idle: the handoff is kept, and whoever comes back to the session, or a prompt that nobody
//! typed, starts the next generation from it. An agent that was asked and wrote none is asked once more at
//! the earliest after the next prompt of the person, however much time goes by.

use hive_core::account::Share;
use hive_core::id::AccountId;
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
    /// Its turn ended.
    Idle,
    /// A turn runs.
    Working,
    /// It waits for a permission or for the answer to a question.
    Waiting,
}

/// Whether anything runs in a session beside its turn: a worker that it hosts, or a command or a worker in
/// its background. All of it ends with the session.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Beside {
    /// Nothing does.
    Nothing,
    /// Something does.
    Something,
    /// Nobody looked, or nobody can say. It counts as something that runs.
    Unknown,
}

/// A step from one account to another. The person says yes to a step, and to no other.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Pair {
    /// The account that the session leaves.
    pub from: AccountId,
    /// The account that it goes to.
    pub to: AccountId,
}

/// How the account of a session stands to the threshold at which the person's order moves its
/// running sessions.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Account {
    /// The session stays on it: the account is below the threshold, or nothing says where the
    /// session could go.
    Stays,
    /// The session is to move to another account of the order.
    Passed {
        /// The step that the person's order or their yes allows.
        step: Pair,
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
    /// What runs in it beside its turn.
    pub beside: Beside,
    /// The share of the window of its model that its context takes, where the window is known.
    pub share: Option<Share>,
    /// When its cache goes cold or went cold, where it has one.
    pub cold_at: Option<Timestamp>,
    /// How its account stands.
    pub account: Account,
    /// Whether the node is about to restart, or Hive is to stop on it with its sessions.
    pub restart: bool,
}

impl Seen {
    /// Whether policy may touch the session at all: Hive launched it, its turn is over, nobody is waited
    /// for, and nothing runs in it.
    pub fn is_free(&self) -> bool {
        self.launcher == Launcher::Hive
            && self.doing == Doing::Idle
            && self.beside == Beside::Nothing
    }
}

/// What a session is to rotate for by policy.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Due {
    /// Its context takes too much of its window.
    Context,
    /// Its account is close to its limit. The next session runs on the account to which this step leads,
    /// or the rotation is not carried out.
    Account(Pair),
}

impl Due {
    /// The cause that the next generation names.
    pub const fn cause(self) -> RotationCause {
        match self {
            Self::Context => RotationCause::Context,
            Self::Account(_) => RotationCause::Account,
        }
    }
}

/// What a session that lives is to rotate for at `now`, or `None` where it goes on.
pub fn due(settings: &Settings, seen: &Seen, standing: &Standing, now: Timestamp) -> Option<Due> {
    if !settings.on || !seen.is_free() || seen.restart || standing.end.is_some() {
        return None;
    }
    if let Account::Passed { step, resets_at } = seen.account
        && wait_or_move(resets_at, seen.cold_at, now) == WaitOrMove::Move
    {
        return Some(Due::Account(step));
    }
    let full = seen.share.is_some_and(|share| share >= settings.context);
    (full && standing.is_large(settings.large)).then_some(Due::Context)
}

/// Whether the agent of a session is asked for a handoff that is kept, since its node is about to restart.
/// Nothing else is begun before the restart is over.
pub fn before_a_restart(settings: &Settings, seen: &Seen, standing: &Standing) -> bool {
    settings.on && seen.restart && idle_handoff(seen, standing, settings.large)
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

/// Whether an idle session is asked for a handoff now, while that costs little: Hive launched it and
/// nothing runs in it, it can answer, its cache is warm, and its handoff is not current. A small context is
/// resumed in place whenever somebody comes back to it, so a handoff of it would be paid for and never
/// read. An agent that wrote none when it was asked is asked again once the person prompted it, and not
/// because time went by.
pub fn idle_handoff(seen: &Seen, standing: &Standing, large: u64) -> bool {
    seen.is_free()
        && standing.can_answer()
        && standing.warm
        && standing.is_large(large)
        && standing.handoff != Kept::Current
        && !standing.refused
}

#[cfg(test)]
mod tests;
