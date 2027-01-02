//! A rotation that the person asked for and that was let go after its command was answered: what the inbox then says of it.
//!
//! A rotation that waits for the handoff of its agent is answered as the agent is asked (`rotation/carry.rs`). What comes
//! after may keep the next session from beginning. Somebody prompted the session meanwhile, its budget is used up, the
//! vault does not open, or the log holds an event that nobody knows and to which the person gave no yes. The session goes
//! on then, or ended by itself, and the words that the person gave for the next one stand in no session and no event. So
//! the carrying says it through [`Write::not_rotated`](crate::daemon::served::Write::not_rotated), and the person has an
//! item.
//!
//! **The item** is a question that recommends nothing, so no standing rule takes it, and it stands at the run, both as
//! that of a launch that was cut (`unbriefed.rs`). There is one of each rotation at the most, however often the carrying
//! says it. It says why, and gives the words back whole, since no surface shows them otherwise. Hive gives them to nobody
//! later by itself: what they ask for may be done by then.
//!
//! **No word of the person is dropped for the sanitizer.** The carrying holds them in a file until the item has them. Where
//! nobody can say now what they hold, as with a vault that is closed, no item is raised, and the carrying says it again
//! later. Where they hold something that no store may have and that cannot be masked, the item says why without them and
//! names the file, which stays ([`GivenBack::NoWords`]).
//!
//! **It goes** as the person answers it. One without words goes by itself after [`STANDS`] as well.
//!
//! With the setting steer off no item is raised, as no other is. The carrying is told so, and keeps the words until it is
//! on.

use hive_core::event::{Data, Event};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields};
use hive_core::time::Duration;
use hive_orch::inbox::record::Inbox;
use hive_store::contract::Blobs;
use serde::{Deserialize, Serialize};

use super::unbriefed::STANDS;
use super::{Around, Unwritten, Words, event};

/// A rotation of the person that was let go. The carrying keeps it in a file until the person has the item.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotRotated {
    /// The session that the work was to leave.
    pub session: SessionId,
    /// Its run.
    pub run: RunId,
    /// Its agent.
    pub agent: AgentId,
    /// The harness's id of the question by which the agent was asked for its handoff, which names the rotation.
    pub question: ExternalId,
    /// What the person said to the next session, where they said something.
    pub words: Option<String>,
    /// Why it was let go.
    pub why: String,
    /// The file that keeps the words where no item can hold them, as a path in the home of Hive.
    pub kept: String,
}

/// What the person has of a rotation that was let go, once the item about it is kept.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GivenBack {
    /// The item, and in it the words that they gave, where they gave some.
    Whole,
    /// The item without the words, which names the file that keeps them.
    NoWords,
}

/// What the item says of the words that the person gave for the next session.
#[derive(Clone, Copy)]
enum Given<'a> {
    /// The words.
    Back(&'a str),
    /// The file that keeps them.
    InFile(&'a str),
}

/// The one option of the items, with what follows it.
const SEEN: (&str, &str) = (
    "I have seen it",
    "The point leaves the inbox. Hive does nothing more about this rotation.",
);

/// The id of the item about the rotation that `question` names.
fn item_of(session: SessionId, question: &ExternalId) -> Option<NeedsYouId> {
    let named = ExternalId::from_reported(&format!("hive:rotation:{}", question.as_str())).ok()?;
    Some(NeedsYouId::derived(session, &named))
}

/// The question of the item: why, and the words that reached nobody, or where they stand.
fn question(session: SessionId, why: &str, given: Option<Given<'_>>) -> String {
    let words = match given {
        None => String::new(),
        Some(Given::Back(words)) => {
            format!("\nYour words for the new session reached nobody:\n{words}")
        }
        Some(Given::InFile(file)) => format!(
            "\nYour words for the new session reached nobody. Hive cannot show them here, since something in them may be stored in no event and cannot be masked. They stand in the file {file} in Hive's home. Hive does not remove it."
        ),
    };
    format!(
        "You asked Hive to go on with the work of the session {session} in a new one. No new session began: {}. Hive does not try it again by itself. Ask for it once more where you still want it.{words}",
        why.trim_end_matches('.')
    )
}

/// The events of a rotation that was let go, as `told` says it (the module doc), by the `inbox` as the writer sees it, and
/// what the person has once they are kept. Of an item that stands it says whether that one has the words.
///
/// # Errors
///
/// Where nobody can say now what the words hold, where the store takes no body, or an event cannot be made.
pub fn told(
    told: &NotRotated,
    inbox: &Inbox,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<(Vec<Event>, GivenBack), Unwritten> {
    let Some(item) = item_of(told.session, &told.question) else {
        return Ok((Vec::new(), GivenBack::NoWords));
    };
    let words = told.words.as_deref().map(str::trim);
    let words = words.filter(|words| !words.is_empty());
    let asks = |given| {
        let text = question(told.session, &told.why, given);
        Words::checked(around.sanitizer, &text)
    };
    let (mut asked, mut has) = (asks(words.map(Given::Back))?, GivenBack::Whole);
    if words.is_some() && matches!(asked, Words::Withheld) {
        (asked, has) = (asks(Some(Given::InFile(&told.kept)))?, GivenBack::NoWords);
    }
    let asked = asked.body(blobs, around.entropy)?;
    if let Some(stands) = inbox.entry(item) {
        // A daemon that was killed before the carrying heard of the item has it told again. The sanitizer may say something
        // else of the words by now, so what stands decides.
        let has_them =
            words.is_none() || (has == GivenBack::Whole && stands.raised.question == asked);
        let has = if has_them {
            GivenBack::Whole
        } else {
            GivenBack::NoWords
        };
        return Ok((Vec::new(), has));
    }
    let at = around.clock.now();
    let mut body = |words: &str| Words::of(around.sanitizer, words).body(blobs, around.entropy);
    let raised = RaisedItem::new(RaisedItemFields {
        id: item,
        kind: NeedsYouKind::Question {},
        question: asked,
        options: vec![NeedsYouOption {
            text: body(SEEN.0)?,
            then: body(SEEN.1)?,
        }],
        recommended: None,
        // Words that would go by themselves would be lost again.
        deadline: Duration::from_millis(STANDS)
            .ok()
            .filter(|_| words.is_none())
            .and_then(|stands| at.checked_add(stands)),
    })
    .map_err(Unwritten::Item)?;
    let place = (Some(told.run), None, None, None);
    let raised = Data::NeedsYouRaised(raised);
    Ok((vec![event(around, at, place, None, raised)?], has))
}
