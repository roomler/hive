//! A session with which Hive was to go on at the word of the person, and did not: what the inbox then says of it.
//!
//! The record that Hive goes on with a session, and the words of the person with it, stand in the log before anything is
//! done (`launched/commands/own.rs`). What comes after may fail. Somebody took the session up meanwhile, the harness does
//! not start, or the daemon ends before the process has the words. The command was answered by then, and the conversation
//! shows the words as said. So the part says it through [`Write::not_resumed`](crate::daemon::served::Write::not_resumed),
//! and the person has an item.
//!
//! **The item** is a question that recommends nothing, so no standing rule takes it, and it stands at the run, both as
//! that of a launch that was cut (`unbriefed.rs`). There is one of each record at the most, however often the part says it.
//! It says why, and the one thing to do next, and repeats the words that did not go in. Hive does not say them later by
//! itself: the person may have gone on in a terminal meanwhile.
//!
//! **It goes** as the person answers it, and by itself after [`STANDS`].
//!
//! With the setting steer off no item is raised, as no other is.

use hive_core::body::BodyRef;
use hive_core::event::{Data, Event, EventId};
use hive_core::id::{ExternalId, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::time::Duration;
use hive_orch::inbox::record::Inbox;
use hive_store::contract::Blobs;

use super::unbriefed::{STANDS, shown};
use super::{Around, Unwritten, Words, event};

/// Why Hive did not go on with a session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Why {
    /// The session did not stand any more as it was left. It holds what does, and what the person can do, in the words of
    /// the look that found it.
    Stood(String),
    /// No process of Hive began on it. The log of the daemon says why.
    NotStarted,
    /// The daemon ended before a process of Hive worked on the session. Nobody knows here whether one had started, or whether
    /// the person opened the session in a terminal since.
    Cut,
}

impl Why {
    /// What the item says of it, with the next step.
    fn says(&self, session: SessionId) -> String {
        match self {
            Self::Stood(why) => {
                format!("Hive did not go on with the session {session} after all. {why}")
            }
            Self::NotStarted => format!(
                "Hive could not start a process on the session {session}, and the log of the daemon says why. To try again, go on with the session once more."
            ),
            Self::Cut => format!(
                "The daemon ended while Hive went on with the session {session}, before a process of Hive worked on it. If you opened it in a terminal since, it goes on there. Otherwise go on with the session once more."
            ),
        }
    }
}

/// A session with which Hive did not go on, though the log holds the record that it does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotResumed {
    /// The session.
    pub session: SessionId,
    /// Its run.
    pub run: RunId,
    /// Its agent.
    pub agent: hive_core::id::AgentId,
    /// The event that records that Hive goes on with it.
    pub record: EventId,
    /// The words of the person that went with it, where there were any.
    pub words: Option<BodyRef>,
    /// Why it did not.
    pub why: Why,
}

/// The one option of the items, with what follows it.
const SEEN: (&str, &str) = (
    "I have seen it",
    "The point leaves the inbox. Hive does nothing more about it.",
);

/// The id of the item about the record `record`.
fn item_of(session: SessionId, record: EventId) -> Option<NeedsYouId> {
    let named = ExternalId::from_reported(&format!("hive:resume:{record}")).ok()?;
    Some(NeedsYouId::derived(session, &named))
}

/// The question of the item: why, and the `words` that did not go in, where the store still holds them.
fn question(session: SessionId, why: &Why, words: Option<&str>) -> String {
    let words = words.map(str::trim).filter(|words| !words.is_empty());
    let words = words.map_or_else(String::new, |words| {
        format!("\nYour words did not reach it:\n{}", shown(words))
    });
    format!("{}{words}", why.says(session))
}

/// The events of a session with which Hive did not go on, as `told` says it (the module doc), by the `inbox` as the writer
/// sees it.
///
/// # Errors
///
/// Where the store takes no body, or an event cannot be made.
pub fn told(
    told: NotResumed,
    inbox: &Inbox,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let item = item_of(told.session, told.record).filter(|item| inbox.entry(*item).is_none());
    let Some(item) = item else {
        return Ok(Vec::new());
    };
    let at = around.clock.now();
    let words = told.words.and_then(|words| blobs.get(&words).ok());
    let words = words.and_then(|words| String::from_utf8(words).ok());
    let mut body = |words: &str| Words::of(around.sanitizer, words).body(blobs, around.entropy);
    let raised = RaisedItem::new(RaisedItemFields {
        id: item,
        kind: NeedsYouKind::Question {},
        question: body(&question(told.session, &told.why, words.as_deref()))?,
        options: vec![NeedsYouOption {
            text: body(SEEN.0)?,
            then: body(SEEN.1)?,
        }],
        recommended: None,
        deadline: Duration::from_millis(STANDS)
            .ok()
            .and_then(|stands| at.checked_add(stands)),
    })
    .map_err(Unwritten::Item)?;
    let place = (Some(told.run), None, None, None);
    let raised = Data::NeedsYouRaised(raised);
    Ok(vec![event(around, at, place, None, raised)?])
}

#[cfg(test)]
mod tests {
    use hive_core::id::RANDOM_BYTES;
    use hive_core::time::Timestamp;

    use super::*;

    /// It says why in a sentence and one thing to do, and repeats the words where there are any.
    #[test]
    fn the_question_says_why_and_repeats_the_words() {
        let at = Timestamp::from_unix_millis(1_790_000_000_000).expect("a time");
        let session = SessionId::new(at, [1; RANDOM_BYTES]);
        let open = "It is open in a terminal. Type /exit there.";
        for (why, says) in [
            (Why::Stood(open.to_owned()), open),
            (Why::NotStarted, "go on with the session once more."),
            (Why::Cut, "Otherwise go on with the session once more."),
        ] {
            let with = question(session, &why, Some(" Count the jars.\n"));
            let end = format!("{says}\nYour words did not reach it:\nCount the jars.");
            assert!(with.ends_with(&end), "{with}");
            assert!(with.contains(&session.to_string()), "{with}");
            for none in [None, Some(" \n")] {
                let without = question(session, &why, none);
                assert!(without.ends_with(says), "{without}");
            }
        }
    }
}
