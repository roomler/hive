//! Generators of events: the data of every kind, and envelopes that fit a kind or break its rules.

use proptest::prelude::*;

use super::body_ref;
use super::{actor, agent_role, every, external_id, id, name, random_bytes, shape, timestamp};
use crate::actor::Actor;
use crate::event::{
    Data, Depth, Event, EventFields, EventId, EventKey, Keying, KindName, ReportKey, Source, Who,
    agent, run, turn,
};
use crate::id::{AgentId, NodeId, PersonId, ProjectId, RunId, SessionId, TurnId};
use crate::spine::Trigger;

/// The data of any `run.started`, which may name a parent and a ticket that its trigger does not
/// fit.
pub fn run_started() -> impl Strategy<Value = run::Started> {
    let who = (
        id(ProjectId::new),
        name(),
        every::<Trigger>(),
        id(PersonId::new),
    );
    let rest = (
        proptest::option::of(id(RunId::new)),
        shape(),
        proptest::option::of(external_id()),
    );
    (who, rest).prop_map(
        |((project, name, trigger, owner), (parent, shape, ticket))| run::Started {
            project,
            name,
            trigger,
            parent,
            shape,
            ticket,
            owner,
        },
    )
}

/// The data of any `run.ended`.
pub fn run_ended() -> impl Strategy<Value = run::Ended> {
    every().prop_map(|outcome| run::Ended { outcome })
}

/// The data of any `agent.started`, which may break the rules of an agent.
pub fn agent_started() -> impl Strategy<Value = agent::Started> {
    let parent = proptest::option::of(id(AgentId::new));
    let step = proptest::option::of(name());
    let role = proptest::option::of(agent_role());
    let brief = proptest::option::of(body_ref());
    (parent, step, name(), role, every(), brief).prop_map(
        |(parent, step, name, role, hosting, brief)| agent::Started {
            parent,
            step,
            name,
            role,
            hosting,
            brief,
        },
    )
}

/// One generator of the data of a kind, boxed, so that a union of fifty stays small on the stack.
fn kind<K: Into<Data> + core::fmt::Debug + 'static>(
    strategy: impl Strategy<Value = K> + 'static,
) -> BoxedStrategy<Data> {
    strategy.prop_map(Into::into).boxed()
}

/// Any id of an event, made or derived, as a report names the event it is about.
pub fn event_id() -> impl Strategy<Value = EventId> {
    prop_oneof![
        (timestamp(), random_bytes()).prop_map(|(at, random)| EventId::new(at, random)),
        (id(SessionId::new), external_id()).prop_map(|(session, harness_id)| {
            EventId::derived(&EventKey {
                session,
                kind: KindName::known("turn.started"),
                harness_id,
            })
        }),
    ]
}

/// The generators of the data of the families of the spine: agent and turn.
fn spine_kinds() -> Vec<BoxedStrategy<Data>> {
    vec![
        kind(agent_started()),
        kind(every().prop_map(|outcome| agent::Finished { outcome })),
        kind(
            proptest::option::of(external_id()).prop_map(|harness_id| turn::Started { harness_id }),
        ),
        kind(every().prop_map(|cause| turn::Ended { cause })),
        kind(event_id().prop_map(|about| turn::Reported {
            about,
            on: turn::ReportOn::Started {},
        })),
    ]
}

/// The data of any kind, each kind as likely as the next.
pub fn data() -> BoxedStrategy<Data> {
    let mut kinds = vec![kind(run_started()), kind(run_ended())];
    kinds.extend(spine_kinds());
    proptest::strategy::Union::new(kinds).boxed()
}

/// Any source: one that this build names, or now and then one that a later build may name.
pub fn source() -> impl Strategy<Value = Source> {
    let named = [
        "launch_stream",
        "hook",
        "telemetry",
        "status_line",
        "transcript_import",
        "hive",
    ];
    prop_oneof![
        8 => proptest::sample::select(named.to_vec()).prop_map(str::to_owned),
        1 => "[a-z][a-z0-9_]{0,20}",
    ]
    .prop_map(|name| Source::try_from(name).unwrap())
}

/// The ids of the tree, the actor and the rest of an envelope, from which [`fields`] picks.
type Parts = (
    (RunId, AgentId, SessionId, TurnId),
    (crate::time::Timestamp, NodeId, [u8; 10]),
    Option<Actor>,
    usize,
);

fn parts() -> impl Strategy<Value = Parts> {
    let ids = (
        id(RunId::new),
        id(AgentId::new),
        id(SessionId::new),
        id(TurnId::new),
    );
    (
        ids,
        (timestamp(), id(NodeId::new), random_bytes()),
        proptest::option::of(actor()),
        0..5_usize,
    )
}

/// The fields of an event of this data. Where `fit` holds, the ids reach the kind's depth, the
/// actor is there exactly when the kind admits one, and the id is derived as the kind's keying
/// says: from the key where the data names one, and from the event a report is about. Otherwise
/// each of them is left as drawn, so the fields often break a rule.
fn fields(data: Data, source: Source, parts: Parts, fit: bool) -> EventFields {
    let ((run, agent, session, turn), (at, node, random), mut actor, drawn) = parts;
    let depth = if fit {
        let (least, most) = data.depth();
        let span = most as usize - least as usize + 1;
        least as usize + drawn % span
    } else {
        drawn
    };
    if fit {
        match data.who() {
            Who::Needed if actor.is_none() => actor = Some(Actor::Agent { agent }),
            Who::Absent => actor = None,
            _ => {}
        }
    }
    let mut event = EventFields {
        id: EventId::new(at, random),
        at,
        node,
        source,
        run: (depth >= Depth::Run as usize).then_some(run),
        agent: (depth >= Depth::Agent as usize).then_some(agent),
        session: (depth >= Depth::Session as usize).then_some(session),
        turn: (depth >= Depth::Turn as usize).then_some(turn),
        actor,
        data,
    };
    if fit || random[0] % 2 == 0 {
        derive_id(&mut event);
    }
    event
}

/// Gives the event the id that its kind's keying derives, where it derives one.
fn derive_id(event: &mut EventFields) {
    let kind = KindName::known(event.data.name());
    match event.data.keying() {
        Keying::Unkeyed => {}
        Keying::Occurrence => {
            if let (Some(session), Some(harness_id)) = (event.session, event.data.key()) {
                event.id = EventId::derived(&EventKey {
                    session,
                    kind,
                    harness_id: harness_id.clone(),
                });
            }
        }
        Keying::Report => {
            if let Some(about) = event.data.about() {
                event.id = EventId::reported(&ReportKey {
                    about,
                    kind,
                    source: event.source.clone(),
                });
            }
        }
    }
}

/// The fields of an event of any kind, which often break a rule of the envelope or of the kind.
pub fn any_event_fields() -> impl Strategy<Value = EventFields> {
    (data(), source(), parts()).prop_map(|(data, source, parts)| fields(data, source, parts, false))
}

/// Any event of the kinds of this generator of data, which keeps every rule.
pub fn event_of(data: impl Strategy<Value = Data>) -> impl Strategy<Value = Event> {
    (data, source(), parts()).prop_filter_map("a rule of the kind", |(data, source, parts)| {
        Event::new(fields(data, source, parts, true)).ok()
    })
}
