//! What the router knows when it decides: handed to it, and never read by it from anywhere else.

use hive_adapter::Declaration;
use hive_core::id::{AccountId, NodeId, SessionId, WorkspaceId};
use hive_core::name::HarnessName;
use hive_core::time::Timestamp;

/// What the router knows when it decides.
///
/// The router reads the time from here and from nowhere else: [`State::now`] is the time of the
/// decision, and every time of the state, of a reset and of a cache, is read against it.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct State<'a> {
    /// The time of the decision.
    pub now: Timestamp,
    /// What each harness declares, in the order in which the router looks at them where it
    /// chooses a harness.
    pub harnesses: &'a [Declaration],
    /// The person's accounts, in the person's order, as far as the project may use them. Empty
    /// where no order of accounts is known, as before the person has listed one.
    pub accounts: &'a [AccountState],
    /// The nodes, in any order: the router chooses a node by its load and its id, and never by its
    /// place in this list.
    pub nodes: &'a [NodeState],
    /// The cache of the session that a rotation follows, where it is known.
    pub warm: Option<&'a Warm>,
    /// What is left of the run's budget, in the unit of the costs of the policy's dials, where the
    /// run has a budget.
    pub budget: Option<u64>,
}

impl<'a> State<'a> {
    /// The state at a time, with these harnesses, accounts and nodes, no cache known and no
    /// budget.
    pub fn new(
        now: Timestamp,
        harnesses: &'a [Declaration],
        accounts: &'a [AccountState],
        nodes: &'a [NodeState],
    ) -> Self {
        Self {
            now,
            harnesses,
            accounts,
            nodes,
            warm: None,
            budget: None,
        }
    }
}

/// One of the person's accounts, as the router sees it.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct AccountState {
    /// The account.
    pub account: AccountId,
    /// Its headroom.
    pub headroom: Headroom,
    /// The nodes and harnesses it has a profile for. A session runs on the account only through
    /// such a profile.
    pub profiles: Vec<(NodeId, HarnessName)>,
}

impl AccountState {
    /// An account with this headroom and no profile yet.
    pub fn new(account: AccountId, headroom: Headroom) -> Self {
        Self {
            account,
            headroom,
            profiles: Vec::new(),
        }
    }
}

/// An account's headroom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Headroom {
    /// The share of its window that is left, as the harness reported it, with no reset known. It
    /// has headroom where some is left, and none where nothing is: an account with a share of 0 is
    /// used up, and no time is known at which it has headroom again.
    Left(Share),
    /// It is used up until its window resets, and has headroom again from that time on.
    UsedUp {
        /// When its window resets.
        until: Timestamp,
    },
}

impl Headroom {
    /// Whether the account has headroom at a time: where some of its window is left, and from its
    /// reset on where it was used up. An account with nothing left has none at any time. The router
    /// asks it at [`State::now`].
    pub fn left_at(self, now: Timestamp) -> bool {
        match self {
            Self::Left(share) => share.percent() > 0,
            Self::UsedUp { until } => until <= now,
        }
    }
}

/// The share of an account's window that is left, as a whole percentage from 0 to 100. Only
/// [`Share::new`] makes one, and it refuses a value over 100, so no share is more than the whole
/// window.
///
/// ```
/// use hive_router::contract::Share;
///
/// assert_eq!(Share::new(100).map(Share::percent), Some(100));
/// assert_eq!(Share::new(101), None);
/// ```
///
/// A share is made from a number by [`Share::new`]:
///
/// ```
/// use hive_router::contract::Share;
///
/// let share = Share::new(101);
/// ```
///
/// and by nothing else outside this crate (E0423, a tuple struct with a private field):
///
/// ```compile_fail
/// use hive_router::contract::Share;
///
/// let share = Share(101);
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Share(u8);

impl Share {
    /// The share of this percentage, or `None` where it is over 100.
    pub fn new(percent: u8) -> Option<Self> {
        (percent <= 100).then_some(Self(percent))
    }

    /// The percentage, from 0 to 100.
    pub fn percent(self) -> u8 {
        self.0
    }
}

/// A node, as the router sees it.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct NodeState {
    /// The node.
    pub node: NodeId,
    /// The harnesses installed on it.
    pub harnesses: Vec<HarnessName>,
    /// The workspaces it has.
    pub workspaces: Vec<WorkspaceId>,
    /// The sessions it runs now. Of the nodes that fit a launch, the router takes the one that runs
    /// the fewest, and of two with the same load the one whose id comes first.
    pub load: u32,
    /// Whether it can be reached now.
    pub up: bool,
}

impl NodeState {
    /// A node that is up, with no harness, no workspace and no load.
    pub fn new(node: NodeId) -> Self {
        Self {
            node,
            harnesses: Vec::new(),
            workspaces: Vec::new(),
            load: 0,
            up: true,
        }
    }
}

/// The cache of a session: warm until a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Warm {
    /// The session.
    pub session: SessionId,
    /// The time until which its cache is warm. At that time it is cold.
    pub until: Timestamp,
}

impl Warm {
    /// The cache of a session, warm until a time.
    pub fn new(session: SessionId, until: Timestamp) -> Self {
        Self { session, until }
    }

    /// Whether the cache of a session is warm at a time. The router asks it at [`State::now`].
    pub fn of_at(&self, session: SessionId, now: Timestamp) -> bool {
        self.session == session && now < self.until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).unwrap_or_else(|error| panic!("{millis}: {error}"))
    }

    /// A share over the whole window is made only inside this crate, as here, where the line that
    /// the doc of [`Share`] shows refused outside it compiles, so that a rename of what it names
    /// stops this build as well. `Share::new` makes none.
    #[test]
    fn a_share_over_the_whole_is_made_only_inside_this_crate() {
        let share = Share(101);
        assert_eq!(share.percent(), 101);
        assert_eq!(
            Share::new(share.percent()),
            None,
            "Share::new(101) made a share. Next: refuse a value over 100 in Share::new in crates/hive-router/src/contract/state.rs"
        );
    }

    #[test]
    fn a_share_is_from_0_to_100() {
        for percent in 0..=u8::MAX {
            let share = Share::new(percent);
            assert_eq!(
                share.map(Share::percent),
                (percent <= 100).then_some(percent),
                "Share::new({percent}) gave {share:?}. Next: make a share of every percentage from 0 to 100 and of no other, in crates/hive-router/src/contract/state.rs"
            );
        }
    }

    #[test]
    fn an_account_with_nothing_left_has_no_headroom() {
        let now = at(1_000_000);
        for (headroom, has) in [
            (Headroom::Left(Share(0)), false),
            (Headroom::Left(Share(1)), true),
            (Headroom::Left(Share(100)), true),
            (
                Headroom::UsedUp {
                    until: at(1_000_001),
                },
                false,
            ),
            (Headroom::UsedUp { until: now }, true),
            (Headroom::UsedUp { until: at(999_999) }, true),
        ] {
            assert_eq!(
                headroom.left_at(now),
                has,
                "{headroom:?} at {now}: the doc of Headroom::left_at in crates/hive-router/src/contract/state.rs says {has}. Next: give headroom where some of the window is left or its reset has come, and none where nothing is left"
            );
        }
    }
}
