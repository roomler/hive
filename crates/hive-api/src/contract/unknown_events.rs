//! The events that the log holds and that are not known any more, and the person's word that they looked at
//! them (`docs/concepts/storage.md`).
//!
//! A disk can lose the content of a row of the log. The log holds the place of such an event then, and what it
//! said may have been a stop or a limit of the person. So the server asks the person before a worker and a
//! launch while it holds one, and no standing rule answers for them. The row stays in the log for ever, and
//! this word ends those questions for the rows that it covers.
//!
//! An index of the store can be the last that names an event which the log lost whole. So the server does not make
//! one anew by itself where it cannot tell whether an event is missing, or while a lost event waits for the word: it asks
//! the person about that index too, and makes it anew once they accepted all of it.
//!
//! - `GET /v1/unknown-events`: `unknown-events.list`, the rows and the indexes that wait for the word.
//! - `POST /v1/unknown-events/accept`: `unknown-events.accept`, a command of [`crate::contract::command`]
//!   recorded as `log.loss_accepted` ([`hive_core::event::log::LossAccepted`]).
//!
//! **What is accepted is what was shown.** The list has a hash, [`UnknownEvents::shown`], and the command
//! names it. It is made of the mark of each row, and so of what the row still holds, of its change and of the id
//! of the store, and of the mark of each index, and so of how that differs from the log. Where a further row or index
//! is damaged by then, or one of the list lost more, the list is another one:
//! the answer is `409 command_conflict` and nothing is recorded. A client reads the list again then, shows the
//! person what is new in it, and asks again.
//!
//! **It is the person's alone, at a terminal.** The command takes the token of the installation, and the
//! credential of a page is `403 token_needed`. One that a process of a session sends is `422 command_refused`,
//! and so is one while a session runs of which the server knows no process, since that session may have sent it.
//! A client asks the person before it sends it, and gives no way to say yes beforehand. It does not need the setting
//! [`steer`](crate::contract::launch::SETTING), and it turns nothing on: a steering that is off since a turn
//! of it is not known stays off until the person turns it on.
//!
//! **A yes covers the rows and the indexes of the list and no other.** One that is damaged later is asked about anew,
//! and so is one of the list that loses more.
//!
//! **A yes gives no item of the inbox to a standing rule.** The answer of the person to an item may be among what is
//! lost, and the item is open again then. So one that was raised before the yes waits for the person alone, over
//! every later start: [`InboxItemView::rule_takes`](crate::contract::inbox::InboxItemView::rule_takes) of it is `null`.
//!
//! The resource is of phase 2. A server that does not serve it answers both routes `501 not_built`, and
//! `GET /v1/installation` does not name it under `serves`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::cost::Count;
use hive_core::event::log::{LogIndex, LossMark};
use hive_core::event::{EventId, KindName};
use hive_core::id::{RunId, SessionId};
use hive_core::time::Timestamp;

/// The events of the log that are not known, as they stand now.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct UnknownEvents {
    /// How many wait for the person's word. Hive starts nothing by itself while it is more than none. An event
    /// that said no more than what an agent did, as the call of a tool, is not counted: nothing waits for it. An
    /// index of `indexes` counts as one, since nobody can tell how many events it stands for.
    pub held: Count,
    /// How many the person accepted before, whose rows are still as they were shown then.
    pub accepted: Count,
    /// How many of `held` neither `rows` nor `indexes` names, since the server lists no more than 1,000 rows, since
    /// nothing says where in the log they stood, or since a damaged index hides them from a read. Nobody can accept
    /// these.
    pub unlisted: Count,
    /// How many of `unlisted` are whole in the log and only hidden from a read by a damaged index. The start of the
    /// server found the row of each to say the same in its text and in its columns, and to be the one that was
    /// written, so nothing of them is lost. A start makes the index anew by itself where it can and nothing
    /// else waits, and beside what waits the server does once the person accepted that. For the rest of `unlisted` a
    /// start looks at each row once more, and what it does not find only a backup brings back.
    pub hidden: Count,
    /// The others, in the order of the log.
    pub rows: Vec<UnknownEvent>,
    /// The indexes of the store that do not agree with the log and that Hive does not make anew by itself, since an
    /// event may be missing that nothing else names. Each stands in it once at the most. Once the person accepted
    /// one, it counts no more, and the server makes it anew where it can. The list is left out where there is none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub indexes: Vec<UnknownIndex>,
    /// The hash of `rows` and `indexes`, which `unknown-events.accept` takes. It is left out where both are empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<LossMark>,
}

/// An index of the store that does not agree with the log, where nothing says by itself whether an event is missing.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct UnknownIndex {
    /// Which one, by what it finds the events by.
    pub index: StoreIndex,
    /// How it differs, in words that name it: it holds what the log does not, a stop that was not clean left it so, or a
    /// part of it does not read. No event is known to be missing with it, and Hive cannot rule it out.
    pub why: String,
}

/// An index of the store, by what it finds the events by. Serialised as its name.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StoreIndex {
    /// That of the ids of the events.
    Ids,
    /// That of their kinds.
    Kinds,
    /// That of their runs.
    Runs,
    /// That of their sessions.
    Sessions,
    /// An index that this build does not know, from a later revision. `why` names it in words, and `shown` covers it as
    /// it covers the others.
    #[serde(other)]
    Other,
}

impl From<LogIndex> for StoreIndex {
    fn from(index: LogIndex) -> Self {
        match index {
            LogIndex::Ids => Self::Ids,
            LogIndex::Kinds => Self::Kinds,
            LogIndex::Runs => Self::Runs,
            LogIndex::Sessions => Self::Sessions,
        }
    }
}

/// A row of the log whose event is not known, with what is still known of it. What it says of itself may be what was
/// altered.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct UnknownEvent {
    /// Its change, which is its place in the log.
    pub change: Count<1>,
    /// The id of its event, where something still says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<EventId>,
    /// Why its event is not known, in the words in which `hive db check` says it: its row does not read, or it reads
    /// and is not what was written, or nothing proves that it is.
    pub why: String,
    /// When it happened, where that is still known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Timestamp>,
    /// The kind of its event, where that is still known. It says what may be lost with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<KindName>,
    /// Its run, where that is still known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<RunId>,
    /// Its session, where that is still known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
}

/// `POST /v1/unknown-events/accept`: the person looked at the events and the indexes of the list and knows of them. The
/// command that records it as `log.loss_accepted`. An item of the inbox that was raised before it waits for the person
/// alone from then on, and no standing rule answers it, since their own answer may be among what is lost.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AcceptUnknownRequest {
    /// The hash of the list that the person was shown, as `unknown-events.list` gave it.
    pub shown: LossMark,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const ID: &str = "019af463-8f9b-7001-8203-040506070809";

    fn mark() -> String {
        format!("sha256:{}", "0".repeat(64))
    }

    #[test]
    fn a_row_says_what_is_known_of_it_and_leaves_out_the_rest() {
        let bare = json!({ "change": 4, "why": "its text is no JSON" });
        let whole = json!({
            "change": 17,
            "id": ID,
            "why": "its text is no JSON",
            "at": "2026-12-06T11:00:00.000Z",
            "kind": "budget.set",
            "run": ID,
            "session": ID,
        });
        let list = json!({
            "held": 5, "accepted": 1, "unlisted": 3, "hidden": 2, "rows": [bare, whole],
            "shown": mark(),
        });
        let read: UnknownEvents = serde_json::from_value(list.clone()).expect("a list reads");
        assert_eq!(read.rows[0].kind, None);
        assert_eq!(serde_json::to_value(&read).expect("a list writes"), list);
    }

    /// An index stands in a list of its own, by its name and with why it waits. Without one the list is left out.
    #[test]
    fn an_index_is_named_beside_the_rows() {
        let index = |name: &str| json!({ "index": name, "why": "it holds what the log does not" });
        let list = json!({
            "held": 2, "accepted": 0, "unlisted": 0, "hidden": 0, "rows": [],
            "indexes": [index("ids"), index("sessions")],
            "shown": mark(),
        });
        let read: UnknownEvents = serde_json::from_value(list.clone()).expect("a list reads");
        let names: Vec<_> = read.indexes.iter().map(|one| one.index).collect();
        assert_eq!(names, [StoreIndex::Ids, StoreIndex::Sessions]);
        assert_eq!(serde_json::to_value(&read).expect("a list writes"), list);
    }

    /// The answer has each name that the event has. One of a later server is read as another index, beside those that are
    /// known, with the words in which the server names it and the hash that covers it.
    #[test]
    fn an_index_of_a_later_revision_is_read() {
        for index in LogIndex::ALL {
            let name = serde_json::to_value(StoreIndex::from(index)).expect("a name writes");
            assert_eq!(name, index.as_str());
        }
        let why = "the index of the accounts holds what the log does not";
        let list = json!({
            "held": 2, "accepted": 0, "unlisted": 0, "hidden": 0, "rows": [],
            "indexes": [{ "index": "kinds", "why": why }, { "index": "accounts", "why": why }],
            "shown": mark(),
        });
        let read: UnknownEvents = serde_json::from_value(list).expect("a list reads");
        let names: Vec<_> = read.indexes.iter().map(|one| one.index).collect();
        assert_eq!(names, [StoreIndex::Kinds, StoreIndex::Other]);
        assert_eq!(read.indexes[1].why, why);
        assert!(read.shown.is_some(), "the hash covers it too");
    }

    #[test]
    fn an_empty_list_has_no_hash_that_a_command_could_name() {
        let none = json!({ "held": 0, "accepted": 0, "unlisted": 0, "hidden": 0, "rows": [] });
        let read: UnknownEvents = serde_json::from_value(none.clone()).expect("a list reads");
        assert_eq!(read.shown, None);
        assert_eq!(serde_json::to_value(&read).expect("a list writes"), none);
    }

    #[test]
    fn a_yes_names_the_list_and_nothing_else() {
        let body = json!({ "shown": mark() });
        let read: AcceptUnknownRequest = serde_json::from_value(body.clone()).expect("a yes reads");
        assert_eq!(serde_json::to_value(read).expect("a yes writes"), body);
        for wrong in [
            json!({}),
            json!({ "shown": null }),
            json!({ "shown": "all" }),
            json!({ "shown": mark(), "yes": true }),
            Value::Null,
        ] {
            serde_json::from_value::<AcceptUnknownRequest>(wrong.clone())
                .expect_err(&format!("{wrong} is no yes to a list"));
        }
    }
}
