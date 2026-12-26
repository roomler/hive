//! The answers that go into the sessions that asked (`docs/concepts/needs-you.md`, "Where items come
//! from, and how answers go back"): each answer to a permission that the log holds, while its request
//! waits still ([`Outcome::Pending`]): the harness has not decided it and nothing ended it. A worker
//! that goes on after the turn which launched it is given its answers as any other.
//!
//! This says what to give, from the log alone, and the daemon gives it, keeps what became of it and
//! gives again what did not arrive. So one path carries the answer of the person, the answer of a
//! standing rule, and an answer whose daemon was killed before it gave it.
//!
//! - An answer goes to the request that it answered and to no other: by the id of that request's own
//!   call, in that request's own session. A request that names no call is given nothing, and no call
//!   is guessed for it.
//! - Only a session that Hive launched is given one ([`Way::Session`]), and only to a request that its
//!   stream asked: what its hooks say may be of another call than their id names. For any other session the
//!   person attaches to its terminal.
//! - A permission is raised with its refusal last, and before it the option that lets the call run, or
//!   nothing where the item cannot show the call ([`PERMISSION_OPTIONS`]). So the last option refuses,
//!   the first of two allows, and an answer in words alone, or an item with other options, gives
//!   nothing.
//! - A question of a session is a permission whose first option takes the words of the person
//!   ([`is_question`](super::source::is_question)). That option gives the session those words and nothing
//!   without them, so no standing rule, which writes none, answers a question.
//! - What was granted is what the item showed. A yes carries the question of the item and the words of
//!   the option, from which the daemon takes the call that the person read, so that the session is given
//!   the yes only where it still asks for exactly that call.
//! - A yes stands on Hive's own word for it, and so does the answer to a question. An answer names its
//!   option by the place alone, so each raise of the item has to hold that word at that place. Where one
//!   holds another there, as a raise with the refusal alone does, the answer may have chosen that one, and
//!   nothing is given.

use hive_core::body::BodyRef;
use hive_core::event::EventId;
use hive_core::event::permission::PermissionVerdict;
use hive_core::id::{ExternalId, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind};

use super::item::{Entry, Outcome};
use super::record::Inbox;
use super::source::{PERMISSION_OPTIONS, QUESTION_OPTIONS, reads};
use super::way::{Way, way};

/// An answer to a permission, or to a question of a session, that goes into the session that asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Give {
    /// The item.
    pub item: NeedsYouId,
    /// The event that records the answer in force, by which the session is given it once.
    pub record: EventId,
    /// The session that asked.
    pub session: SessionId,
    /// The harness's id of the call that waits.
    pub call: ExternalId,
    /// The tool of the call.
    pub tool: ExternalId,
    /// What the answer says of the call. The words of the person to a question let the call run that asks it,
    /// and stand in the answer that `record` records.
    pub verdict: PermissionVerdict,
    /// The question that the item asked, as a body.
    pub question: BodyRef,
    /// The words of the option that was chosen, as a body.
    pub chosen: BodyRef,
}

/// The answers that go into the sessions that asked, in the order of the numbers of their items.
pub fn gives(inbox: &Inbox) -> Vec<Give> {
    (inbox.answered().iter())
        .filter_map(|entry| give(inbox, entry))
        .collect()
}

/// Whether the answer in force of an item goes into its session: its request waits still, and [`gives`] holds
/// it. Whether the session has it already the log does not say.
pub fn to_be_given(inbox: &Inbox, entry: &Entry) -> bool {
    give(inbox, entry).is_some()
}

/// What goes into the session of one answered item, as the module says.
fn give(inbox: &Inbox, entry: &Entry) -> Option<Give> {
    let NeedsYouKind::Permission { request } = &entry.raised.kind else {
        return None;
    };
    if way(inbox, entry) != Way::Session || inbox.outcome(*request) != Outcome::Pending {
        return None;
    }
    let asked = inbox.request(*request)?;
    if entry.session != Some(asked.session) || !inbox.on_stream(*request) {
        return None;
    }
    let given = entry.answer()?;
    let place = usize::try_from(given.answer.choice?).ok()?;
    let options = &entry.raised.options;
    let verdict = verdict(place, options.len())?;
    let says = |own: &str| {
        let mut raises = inbox.raises(entry.raised.id);
        raises.all(|raised| (raised.options.get(place)).is_some_and(|said| reads(&said.text, own)))
    };
    let [(allow, _), _] = PERMISSION_OPTIONS;
    let [(answer, _), _] = QUESTION_OPTIONS;
    let lets_run = || says(allow) || (says(answer) && given.answer.text.is_some());
    if verdict == PermissionVerdict::Allow && !lets_run() {
        return None;
    }
    Some(Give {
        item: entry.raised.id,
        record: given.event,
        session: asked.session,
        call: asked.harness_id.clone()?,
        tool: asked.tool.clone(),
        verdict,
        question: entry.raised.question.clone(),
        chosen: options.get(place)?.text.clone(),
    })
}

/// What the option at `place` of `options` says of the call, as the module says.
fn verdict(place: usize, options: usize) -> Option<PermissionVerdict> {
    if options > PERMISSION_OPTIONS.len() || place >= options {
        None
    } else if place + 1 == options {
        Some(PermissionVerdict::Deny)
    } else {
        Some(PermissionVerdict::Allow)
    }
}
