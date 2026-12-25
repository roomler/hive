//! The record of a rotation: the events that say that one session ended and the next generation of
//! the same agent began.
//!
//! [`rotated`] gives the events of a rotation, which the daemon appends together, so that a reader sees an
//! agent whose session was rotated and that has no next one only where that waits for somebody to speak.
//! Then [`rests`] gave the end alone, and the launch comes with the next word. The session that lives ends as
//! `rotated`, and the launch of the next names the cause, how the state was carried, and the
//! session that it continues. Both name who asked, since one command writes both. A session that
//! had ended keeps the end that it has.
//!
//! [`resumed`] gives the event of a session that goes on in place, which starts no generation.
//!
//! The run and the agent of the next session are those of the session before, and nothing here can
//! say otherwise: that is how an agent stays the same through every rotation.

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::event::session::{Carry, CarryHow, Ended, Launched, Resumed};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source};
use hive_core::id::{AgentId, NodeId, RunId, SessionId};
use hive_core::placement::Placement;
use hive_core::spine::{EndCause, RotationCause};
use hive_core::time::Timestamp;

use super::decide::named;

/// The session that the work leaves, or that goes on in place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Before {
    /// The run of its agent.
    pub run: RunId,
    /// Its agent.
    pub agent: AgentId,
    /// The session.
    pub session: SessionId,
    /// The node on which it ran.
    pub node: NodeId,
    /// How it ended, or `None` where it lives.
    pub end: Option<EndCause>,
}

/// The session that the work goes on in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Next {
    /// The session.
    pub session: SessionId,
    /// The node on which it runs.
    pub node: NodeId,
    /// Why the session before could not or should not go on.
    pub cause: RotationCause,
    /// How the state was carried into it.
    pub how: CarryHow,
    /// The handoff or the pack that it starts from, as it is stored.
    pub body: BodyRef,
}

/// The events of a rotation at `at`, in the order in which they are appended, under two fresh ids.
/// The next generation names the cause `loss` after a session that crashed, was killed or was lost,
/// whatever cause it is given.
///
/// # Errors
///
/// The rule of the core that an event breaks, as where the next session is the one before.
pub fn rotated(
    before: &Before,
    next: Next,
    actor: &Actor,
    at: Timestamp,
    [end, launch]: [EventId; 2],
) -> Result<Vec<Event>, EventError> {
    let ends = before
        .end
        .is_none()
        .then(|| rests(before, actor, at, end))
        .transpose()?;
    let launched = Launched {
        rotation: Some(named(next.cause, before.end)),
        carry: Some(Carry {
            how: next.how,
            body: next.body,
        }),
        continues: Some(before.session),
    };
    let place = Before {
        session: next.session,
        node: next.node,
        ..*before
    };
    let launched = event(&place, (launch, at), Some(actor), launched.into())?;
    Ok(ends.into_iter().chain([launched]).collect())
}

/// The end of a session that rested and was rotated at `at`, under a fresh id. Its next generation starts once
/// somebody speaks to the agent.
///
/// # Errors
///
/// The rule of the core that the event breaks.
pub fn rests(
    before: &Before,
    actor: &Actor,
    at: Timestamp,
    id: EventId,
) -> Result<Event, EventError> {
    let data = Ended {
        cause: EndCause::Rotated {},
        harness_id: None,
    };
    event(before, (id, at), Some(actor), data.into())
}

/// The event of a session that goes on in place at `at`, under a fresh id. `cause` is what led to it,
/// where a rotation did, and `placement` is where the session runs from now on, where that changed.
///
/// # Errors
///
/// The rule of the core that the event breaks.
pub fn resumed(
    before: &Before,
    cause: Option<RotationCause>,
    placement: Option<Placement>,
    actor: Option<&Actor>,
    at: Timestamp,
    id: EventId,
) -> Result<Event, EventError> {
    let data = Resumed {
        rotation: cause,
        placement,
    };
    event(before, (id, at), actor, data.into())
}

/// An event that Hive writes at a session.
fn event(
    place: &Before,
    (id, at): (EventId, Timestamp),
    actor: Option<&Actor>,
    data: Data,
) -> Result<Event, EventError> {
    Event::new(EventFields {
        id,
        at,
        node: place.node,
        source: Source::Hive,
        run: Some(place.run),
        agent: Some(place.agent),
        session: Some(place.session),
        turn: None,
        actor: actor.cloned(),
        data,
    })
}

#[cfg(test)]
mod tests;
