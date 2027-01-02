//! How an answer goes back to whoever asked, as the log tells it (`docs/concepts/needs-you.md`,
//! "Where items come from, and how answers go back").
//!
//! The answer goes straight back, and never through the conversation of the coordinator above the asker. Into a
//! session whose process Hive holds, which it launched or goes on with at the person's word, through the steer
//! commands of its adapter. To Hive's own part, for an item that no agent asked. And nowhere for a session that the
//! person runs by hand, which no steer reaches: the person attaches to its terminal. A standing rule answers no item
//! of that last way ([`super::rules::Guard::NoWay`]), as nothing would carry its answer.
//!
//! A permission of a session that Hive holds is answered by the id of the call that waits. A request that
//! names none is given no answer, and none is guessed for it, so nothing carries one there either ([`carries`]).

use hive_core::needs::NeedsYouKind;

use super::item::Entry;
use super::record::Inbox;

/// How an answer to an item goes back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    /// Straight into the session that asked, whose last process is one of Hive, so that the steer commands of
    /// its adapter reach it.
    Session,
    /// To Hive's own part that raised it: an item that no agent asked.
    Hive,
    /// Nowhere: the person attaches to the terminal of the session, whose process Hive does not hold.
    Attach,
}

/// How an answer to the item goes back: to Hive where no agent asked it, into its session where
/// Hive holds the process of that session, and otherwise by attaching. An item of an agent with no session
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

/// Whether an answer to the item reaches whoever asked, as the module says: a way other than attaching leads
/// there, and a request that a session of Hive waits on names its call.
pub fn carries(inbox: &Inbox, entry: &Entry) -> bool {
    match way(inbox, entry) {
        Way::Attach => false,
        Way::Hive => true,
        Way::Session => names_its_call(inbox, entry),
    }
}

/// Whether the request of a permission names the call that waits. An item of another kind asks of no call, and
/// of a request that the inbox does not hold nothing is known.
fn names_its_call(inbox: &Inbox, entry: &Entry) -> bool {
    let NeedsYouKind::Permission { request } = &entry.raised.kind else {
        return true;
    };
    (inbox.request(*request)).is_none_or(|asked| asked.harness_id.is_some())
}
