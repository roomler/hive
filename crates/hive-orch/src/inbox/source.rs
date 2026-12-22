//! What Hive raises, in phase 2: an item for each request for a permission that a session waits
//! on, and one for each launched session that is done and waits for the person. The items of a
//! budget, a secret, a plan, a gate, a firing, a handle and a choice of account are raised by the
//! blocks that write their causes, with the same [`Raise`].
//!
//! A raise is written once: the daemon asks the inbox as the writer sees the log, in the job that
//! writes it. An item about a request whose harness gave its own id of the call takes the id
//! derived from it, so that the adapter and Hive raise one item.

use hive_core::body::BodyRef;
use hive_core::event::EventId;
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, TurnId};
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::time::Timestamp;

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

/// An item for each request that waits and has none, in the order of the requests.
pub fn permissions(inbox: &Inbox) -> Vec<Raise> {
    inbox
        .unasked()
        .into_iter()
        .map(|request| Raise {
            id: request.harness_id.as_ref().map_or(Id::Made, |call| {
                Id::Derived(NeedsYouId::derived(request.session, call))
            }),
            kind: NeedsYouKind::Permission {
                request: request.event,
            },
            question: Question::Permission {
                tool: request.tool.clone(),
                asked: inbox.asked(request.event),
            },
            options: PERMISSION_OPTIONS
                .iter()
                .map(|(text, then)| ((*text).to_owned(), (*then).to_owned()))
                .collect(),
            recommended: None,
            deadline: None,
            run: request.run,
            agent: request.agent,
            session: Some(request.session),
            turn: Some(request.turn),
        })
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
