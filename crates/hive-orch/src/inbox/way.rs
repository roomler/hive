//! How an answer goes back to whoever asked, as the log tells it (`docs/concepts/needs-you.md`,
//! "Where items come from, and how answers go back").
//!
//! The answer goes straight back, and never through the conversation of the coordinator above
//! the asker. Into a session that Hive launched, through the steer commands of its adapter. To
//! Hive's own part, for an item that no agent asked. And nowhere for a session that the person
//! started by hand, which no steer reaches: the person attaches to its terminal. A standing rule
//! answers no item of that last way ([`super::rules::Guard::NoWay`]), as nothing would carry its
//! answer.

use super::item::Entry;
use super::record::Inbox;

/// How an answer to an item goes back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Straight into the session that asked, which Hive launched, so that the steer commands of
    /// its adapter reach it.
    Session,
    /// To Hive's own part that raised it: an item that no agent asked.
    Hive,
    /// Nowhere: the person attaches to the terminal of the session, which Hive did not launch.
    Attach,
}

impl Way {
    /// Whether a way other than attaching reaches whoever asked.
    pub fn reaches(self) -> bool {
        !matches!(self, Self::Attach)
    }
}

/// How an answer to the item goes back: to Hive where no agent asked it, into its session where
/// Hive launched that session, and otherwise by attaching. An item of an agent with no session
/// known is attached to, as no steer reaches it.
pub fn way(inbox: &Inbox, entry: &Entry) -> Way {
    if entry.agent.is_none() {
        return Way::Hive;
    }
    match entry.session {
        Some(session) if inbox.launched(session) => Way::Session,
        _ => Way::Attach,
    }
}
