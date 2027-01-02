//! What Hive raises, in phase 2: an item for each request for a permission that a session waits
//! on, one for each launched session that is done and waits for the person, and one for each secret
//! that reached a model in a session ([`secrets`]). The items of a
//! budget, a plan, a gate, a firing, a handle and a choice of account are raised by the
//! blocks that write their causes, with the same [`Raise`].
//!
//! A raise is written once: the daemon asks the inbox as the writer sees the log, in the job that
//! writes it. An item about a request whose harness gave its own id of the call takes the id
//! derived from it, so that the adapter and Hive raise one item.
//!
//! The agent of a session asks the person a question by calling a tool that does nothing else, and its
//! harness asks for the permission of that call. So such a question is an item of the kind `permission` as
//! well. A yes would let the call run with no answer in it, so its first option is another one
//! ([`QUESTION_OPTIONS`]), which takes the words of the person, and by that option every reader knows it
//! ([`is_question`]). Which tools ask so the adapter of the harness knows, so the daemon says it
//! ([`Raise::as_question`]).

use std::fmt::Write as _;

use hive_core::body::BodyRef;
use hive_core::event::EventId;
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, TurnId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, NeedsYouOption};
use hive_core::time::Timestamp;
use sha2::{Digest as _, Sha256};

use super::exposed::Exposure;
use super::record::Inbox;

/// The id of an item to raise.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    /// Derived from the session and the harness's id of what asked.
    Derived(NeedsYouId),
    /// Made by the daemon as it writes.
    Made,
}

/// The words of an item's question, before the daemon writes them as a body.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Question {
    /// A session asks for a permission: the tool and what it asks.
    Permission {
        /// The tool.
        tool: ExternalId,
        /// What it asks, as a body, where a report of the request gave it.
        asked: Option<BodyRef>,
    },
    /// A session is done and waits for the person.
    Done,
}

/// The options of a permission: the words and what follows each, before they are bodies. The
/// first lets the call run, the last refuses it. The order stays: where the store does not hold the
/// words of an item, a surface that refuses the call finds the refusal by its place.
pub const PERMISSION_OPTIONS: [(&str, &str); 2] = [
    ("allow", "The call runs."),
    ("deny", "The call does not run, and the session is told so."),
];

/// The options of an item about a secret: the words and what follows each. Whatever the person chooses,
/// Hive changes nothing: only they can take a key back where it was given out.
pub const SECRET_OPTIONS: [(&str, &str); 2] = [
    (
        "rotated",
        "The secret that a model read opens nothing any more. This item closes.",
    ),
    (
        "leave it",
        "The secret stays valid, and whoever has read it can use it. This item closes, and the same \
         secret raises no other in this session.",
    ),
];

/// The options of a question of a session, as [`PERMISSION_OPTIONS`] has those of a permission. The first
/// takes the words of the person beside it, the last refuses the question. An item that could not show the
/// question to its end has the last one alone.
pub const QUESTION_OPTIONS: [(&str, &str); 2] = [
    (
        "answer",
        "The words of the person go to the session as the answer to its question.",
    ),
    (
        "deny",
        "The question goes unanswered, and the session is told so.",
    ),
];

/// Whether an item with `options` is a question of a session, which the words of the person answer.
pub fn is_question(options: &[NeedsYouOption]) -> bool {
    let [(answer, _), _] = QUESTION_OPTIONS;
    (options.first()).is_some_and(|first| reads(&first.text, answer))
}

/// Whether the body `text` holds `own`, words of Hive's own. The store names a body by its hash.
pub(super) fn reads(text: &BodyRef, own: &str) -> bool {
    let mut name = String::from("sha256:");
    for byte in Sha256::digest(own) {
        let _ = write!(name, "{byte:02x}");
    }
    text.as_str() == name
}

/// An item to raise.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Raise {
    /// Its id.
    pub id: Id,
    /// Its kind.
    pub kind: NeedsYouKind,
    /// Its question.
    pub question: Question,
    /// Its options, as words and what follows each, before they are bodies.
    pub options: Vec<(String, String)>,
    /// The recommended option.
    pub recommended: Option<u32>,
    /// Its deadline.
    pub deadline: Option<Timestamp>,
    /// Its run.
    pub run: Option<RunId>,
    /// The agent that asks.
    pub agent: Option<AgentId>,
    /// Its session.
    pub session: Option<SessionId>,
    /// Its turn.
    pub turn: Option<TurnId>,
}

impl Raise {
    /// The item of a request for a permission as a question of the agent, where the tool of the request asks
    /// the person and does nothing else: with [`QUESTION_OPTIONS`].
    #[must_use]
    pub fn as_question(self) -> Self {
        let options = worded(&QUESTION_OPTIONS);
        Self { options, ..self }
    }
}

/// The words of options as a raise holds them.
fn worded(options: &[(&str, &str)]) -> Vec<(String, String)> {
    (options.iter())
        .map(|(text, then)| ((*text).to_owned(), (*then).to_owned()))
        .collect()
}

/// An item for each request that waits and has none, in the order of the requests. One that had an item, which went
/// with an end that Hive took back, gets another one: the first stays closed.
pub fn permissions(inbox: &Inbox) -> Vec<Raise> {
    inbox
        .unasked()
        .into_iter()
        .map(|request| Raise {
            id: (request.harness_id.as_ref())
                .filter(|_| inbox.items_about(request.event).is_empty())
                .map_or(Id::Made, |call| {
                    Id::Derived(NeedsYouId::derived(request.session, call))
                }),
            kind: NeedsYouKind::Permission {
                request: request.event,
            },
            question: Question::Permission {
                tool: request.tool.clone(),
                asked: inbox.asked(request.event),
            },
            options: worded(&PERMISSION_OPTIONS),
            recommended: None,
            deadline: None,
            run: request.run,
            agent: request.agent,
            session: Some(request.session),
            turn: Some(request.turn),
        })
        .collect()
}

/// What an item is raised for that asks the person to rotate a secret, with the id of the item: the first
/// time of each secret in each session that no item is about, in the order of those times. What is found
/// later is counted by the item ([`Entry::found`](super::item::Entry::found)).
pub fn secrets(inbox: &Inbox) -> Vec<(NeedsYouId, Exposure)> {
    (inbox.exposed().into_iter())
        .map(|(id, exposure)| (id, exposure.clone()))
        .collect()
}

/// A session that is done and waits for the person, as the facts of the activity tell it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Idle {
    /// Its run.
    pub run: Option<RunId>,
    /// Its agent.
    pub agent: Option<AgentId>,
    /// The session.
    pub session: SessionId,
    /// The event that ended its last turn.
    pub ended_by: EventId,
    /// The time of that event.
    pub ended_at: Timestamp,
}

/// What tells that a session is done and waits for the person: the facts of the activity, which
/// the daemon gives.
pub trait Waits {
    /// The sessions whose last turn ended and which wait for the person.
    fn idle(&self) -> Vec<Idle>;
}

/// An item for each launched session that is done and waits, where no item of a done session
/// was raised at it since its last turn ended.
pub fn done(inbox: &Inbox, waits: &dyn Waits) -> Vec<Raise> {
    waits
        .idle()
        .into_iter()
        .filter(|idle| inbox.launched(idle.session))
        .filter(|idle| {
            !inbox.entries_at(idle.session).iter().any(|entry| {
                matches!(entry.raised.kind, NeedsYouKind::Done {})
                    && entry.session == Some(idle.session)
                    && entry.raised_at >= idle.ended_at
            })
        })
        .map(|idle| Raise {
            id: Id::Made,
            kind: NeedsYouKind::Done {},
            question: Question::Done,
            options: Vec::new(),
            recommended: None,
            deadline: None,
            run: idle.run,
            agent: idle.agent,
            session: Some(idle.session),
            turn: None,
        })
        .collect()
}
