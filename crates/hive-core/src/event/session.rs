//! The session family: a session started, was launched, ended, was compacted, was resumed, and
//! what a source reports of its start.
//!
//! The envelope's session is the session the event is about, and the envelope's agent is the agent
//! it belongs to. The time is the envelope's time.
//!
//! The start of a session says only what every source of it reports alike: the harness, the
//! workspace and the harness's own id of the session, with the node in the envelope. What only
//! some sources saw, the model, the effort, the account and the harness's lineage of the session,
//! is each source's report, `session.reported`. What only Hive knows, because Hive did it, is
//! `session.launched`: that Hive launched the session, who asked, and for a later generation the
//! cause of the rotation, how the state was carried and the session it continues. The number of a
//! generation is in no event: the projection of the tree numbers the sessions of an agent from the
//! sessions they continue and from the lineage that sources report.
//!
//! A rotation is said where it happens: the old session ends as `rotated`, and the new generation's
//! `session.launched` carries the cause, how the state was carried and the session it continues. A
//! session that comes back does so in one of two ways: a resume in place is `session.resumed`, as
//! where the context is small or the cache warm, and a fresh context is a new generation, as with
//! the cause `cache` and a pack (`docs/concepts/rotation.md`). A harness that continues a
//! conversation under a new id of its own gives a new session, linked to the one it continues by
//! the lineage of the sources that see both ids.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::body::BodyRef;
use crate::cost::Count;
use crate::id::{ExternalId, SessionId, WorkspaceId};
use crate::name::HarnessName;
use crate::placement::{AccountRef, DialSetting, Placement};
use crate::spine::{EndCause, RotationCause};

/// `session.started`: a session of an agent began.
///
/// It says what every source of a start reports alike: the harness, the workspace, and the
/// harness's own id of the session where the harness gives one. The node is the envelope's. It
/// names no actor: who asked Hive to launch the session is in `session.launched`.
///
/// Where the harness gives its own id of the session, the start is written once that id is known.
/// The session's id is then derived from it ([`SessionId::derived`]), and the event's id from the
/// key, so that the start seen through a hook and through the launch stream is one event. A writer
/// refuses a start whose session is not the one derived from the harness's id, with or without the
/// node, which the adapter of the harness chooses. A session of a harness that gives no id keeps the
/// id that Hive made, and one source writes its start: a writer refuses a start without the
/// harness's id under a derived session, which would be a second start of a session that the
/// harness named. A reader keeps either, as the rules are a writer's.
///
/// A session starts once. A harness reports a start again for a session that it takes up again,
/// as Claude Code does for a resume and for a compaction, and the folder may have moved in
/// between. The workspace of a session is that of the first start of it that Hive takes, and no
/// writer writes a start of a session whose start Hive holds, so a later start is no difference.
/// Serialised as `{"harness":"claude-code","workspace":"<id>","harness_id":"..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Started {
    /// The harness the session runs in.
    pub harness: HarnessName,
    /// The workspace the session runs in, as the first start of it that Hive takes says it.
    pub workspace: WorkspaceId,
    /// The harness's own id of the session, where the harness gives one.
    pub harness_id: Option<ExternalId>,
}

impl Kind for Started {
    const NAME: &'static str = "session.started";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }

    /// A session that the harness named has the id derived from the harness's name and id, and a
    /// session that it did not name has the id that Hive made.
    fn check_making(&self, event: &EventFields) -> Result<(), EventError> {
        let Some(harness_id) = &self.harness_id else {
            return match event.session {
                Some(session) if session.is_derived() => Err(EventError::SessionId),
                _ => Ok(()),
            };
        };
        let derived = |node| SessionId::derived(&self.harness, node, harness_id);
        match event.session {
            Some(session) if session == derived(None) || session == derived(Some(event.node)) => {
                Ok(())
            }
            _ => Err(EventError::SessionId),
        }
    }
}

/// `session.launched`: Hive launched a session, a kind that only Hive writes.
///
/// Hive writes it for every session that it launches, the first generation included, beside the
/// session's start. The actor is none, a person, an agent, a schedule or a rule: who asked for the
/// launch or for the rotation, as a coordinator may send `rotate`, and none where a step of a
/// workflow or the run itself launched the first generation. A later generation names the cause of
/// the rotation that started it, how the state was carried into it, a handoff or a pack, with that
/// body, and the session it continues: the three are there exactly when the generation is not the
/// first, and then the actor is there. A session continues another, never itself. The end `rotated`
/// of the session before names the same actor, since one command writes both.
///
/// What the router chose is `placement.decided`'s, at the same session, and is not repeated here.
/// That the first generation did not keep the account of a generation before it, and that a
/// generation after one that crashed, was killed or was lost names the cause `loss`, are rules
/// between records, which the projection reports and this event does not check. The kind has no
/// key and a made id. Serialised as
/// `{"rotation":"context","carry":{"how":"handoff","body":"sha256:..."},"continues":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Launched {
    /// What made the rotation that started this session necessary, or `None` for a first
    /// generation.
    pub rotation: Option<RotationCause>,
    /// How the state of the generation before was carried into this one, or `None` for a first
    /// generation.
    pub carry: Option<Carry>,
    /// The session of the same agent that this one continues, or `None` for a first generation.
    pub continues: Option<SessionId>,
}

impl Kind for Launched {
    const NAME: &'static str = "session.launched";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// The cause, the carry and the session continued come together, a session continues another,
    /// and a rotation names who asked for it.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let later = [
            self.rotation.is_some(),
            self.carry.is_some(),
            self.continues.is_some(),
        ];
        if later.iter().any(|&one| one != later[0]) {
            return Err(EventError::Launch);
        }
        if self.continues.is_some() && self.continues == event.session {
            return Err(EventError::Launch);
        }
        if later[0] && event.actor.is_none() {
            return Err(EventError::NoActor);
        }
        Ok(())
    }
}

/// How the state of one generation was carried into the next, with that body.
///
/// The events stand. The front matter of a handoff (`docs/concepts/rotation.md`, one handoff
/// format), which names the agent, the run, the generation, where it ran and the cause, is a copy
/// that Hive writes from them, and is never read back. Serialised as
/// `{"how":"handoff","body":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Carry {
    /// A handoff or a pack.
    pub how: CarryHow,
    /// The handoff or the pack, as a body.
    pub body: BodyRef,
}

/// The two ways to carry state into a new generation. Serialised as `"handoff"` or `"pack"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CarryHow {
    /// A document the agent wrote itself.
    Handoff,
    /// A digest built from the transcript, with no model call, as after a loss.
    Pack,
}

/// `session.reported`: what a source saw of a session's start that the start does not say, a
/// source's report.
///
/// It names the event that it adds to by that event's id, and the kind of that event, a start,
/// under which its facts sit. Every fact is optional, and an absent fact means that this source
/// does not say. A report whose kind differs from the kind of its event is a difference that a
/// projection counts; no rule between two events is checked here. A projection that needs one
/// value of a fact that several sources report picks it by a precedence that the projection states.
/// Serialised as
/// `{"about":"<id>","on":{"kind":"started","model":"claude-opus-4-5","effort":"high","account":null,"derived_from":[]}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    /// The id of the event that this report adds to.
    pub about: EventId,
    /// The kind of that event, with the facts that the source adds to it.
    pub on: ReportOn,
}

/// The kind of the event of the session family that a report is about, by the second word of its
/// name, with the facts that fit it. A session's start is the one kind reported on. Serialised as
/// `{"kind":"started","model":null,"effort":null,"account":null,"derived_from":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "SessionReportOn")]
pub enum ReportOn {
    /// A `session.started`.
    Started {
        /// The model that the source saw the session start with.
        model: Option<DialSetting>,
        /// The effort that the source saw the session start with.
        effort: Option<DialSetting>,
        /// The account that the source saw the session run on.
        account: Option<AccountRef>,
        /// The earlier conversations of the harness that this session came from, by the harness's
        /// own ids, nearest first (`docs/concepts/session.md`). `None` where the source does not
        /// say, and an empty list where the harness started the session afresh. They are the
        /// harness's lineage as reported: the projection of the tree reads them to link sessions
        /// and to number generations.
        derived_from: Option<Vec<Derivation>>,
    },
}

impl Kind for Reported {
    const NAME: &'static str = "session.reported";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Report;

    /// The lineage names no earlier session twice.
    fn check(&self, _event: &EventFields) -> Result<(), EventError> {
        let ReportOn::Started {
            derived_from: Some(derived_from),
            ..
        } = &self.on
        else {
            return Ok(());
        };
        let mut earlier: Vec<&ExternalId> = derived_from.iter().map(|d| &d.session).collect();
        earlier.sort();
        if earlier.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(EventError::Duplicate);
        }
        Ok(())
    }

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// An earlier session of the harness that a session was derived from, and how.
///
/// Serialised as `{"how":"resumed","session":"<the harness's id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Derivation {
    /// How the session was derived from the earlier one.
    pub how: DerivedHow,
    /// The harness's own id of the earlier session. It may be a session that Hive never saw, such
    /// as one that ran before Hive was installed.
    pub session: ExternalId,
}

/// How a session of the harness was derived from an earlier one.
///
/// Serialised as `"resumed"` or `"forked"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DerivedHow {
    /// The harness continued the earlier conversation under a new id of its own. It is a new
    /// session, and this link is how the projection of the tree makes it the next generation of
    /// the earlier one. A resume under the same id is `session.resumed`, never a new session.
    Resumed,
    /// The harness forked the earlier session: both may go on.
    Forked,
}

/// `session.ended`: a session ended, and why.
///
/// The actor is none, a person, an agent, a schedule or a rule. Where its `cause` is `rotated` or
/// `stopped`, the actor is a person, an agent, a schedule or a rule: an end that Hive caused names
/// who caused it, and a budget that stopped it is named as a rule. A session that was rotated names
/// who asked for the rotation, the actor of the `session.launched` of the next generation, since
/// one command writes both. Where its `cause` is `closed`, `crashed`, `killed` or `lost`, the actor
/// is none. An end that Hive caused is written as what Hive meant, `rotated` or `stopped`, whatever
/// a watcher of the process saw. A terminal that the person closed ends the session as `closed`
/// where the harness shut down in order, and as `killed` where its process was killed. The end is
/// what the record says until a session of the agent goes on.
///
/// The kind is keyed by its occurrence, which is the session: an end that a harness reported names
/// the harness's own id of the session (`harness_id`), and its id is derived from the session, the
/// kind and that id, so that every source that sees the end writes one event, and a hook sent
/// again writes nothing new. Hive writes an end that it caused with no id of the harness and a
/// made id. A session that is resumed after its end and ends again reports the same key, so the
/// store holds the first end and keeps out the later one, or counts a difference: block B12, which
/// reads the resume, decides the key of such a later end. Serialised as
/// `{"cause":{"kind":"rotated"},"harness_id":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ended {
    /// Why the session ended.
    pub cause: EndCause,
    /// The harness's own id of the session, the key of an end that the harness reported, or `None`
    /// for an end that Hive caused.
    pub harness_id: Option<ExternalId>,
}

impl Kind for Ended {
    const NAME: &'static str = "session.ended";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let caused = matches!(self.cause, EndCause::Rotated {} | EndCause::Stopped {});
        match (caused, &event.actor) {
            (true, None) => Err(EventError::NoActor),
            (false, Some(_)) => Err(EventError::Actor),
            _ => Ok(()),
        }
    }
}

/// `session.compacted`: the harness compacted the session's context.
///
/// The actor is none, a person, an agent, a schedule or a rule: who asked for the compaction, and
/// none where the harness began it by itself. What the compaction cost is the model request that
/// made it, an event of its own. The kind has no key: one source writes it for its occurrence, the
/// one that the adapter of the harness names. Serialised as
/// `{"context_before":171000,"context_after":21000}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Compacted {
    /// The tokens in the context before the compaction, as the harness reported them, from 0 to
    /// 2^53 - 1.
    pub context_before: Option<Count>,
    /// The tokens in the context after the compaction, as the harness reported them, from 0 to
    /// 2^53 - 1.
    pub context_after: Option<Count>,
}

impl Kind for Compacted {
    const NAME: &'static str = "session.compacted";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `session.resumed`: a session that had ended goes on under the same id of the harness, with its
/// whole context.
///
/// What the harness reports under the id of a session belongs to that session, whenever it comes.
/// So a resume is never a new generation, for every generation of the agent and every kind of end,
/// a presumed loss included (`docs/concepts/rotation.md`, on coming back). The projection takes
/// the session's end back to `None` when it sees this event, and the end of its agent with it, and
/// the end of its run unless a template started the agent. A conversation that the harness continues under a new id of its own is a new session
/// (see [`DerivedHow::Resumed`]). A session that is packed and continued instead starts a new
/// generation with the cause `cache`, which is `session.launched`. That the agent then has two
/// live sessions, as when a node that was presumed lost comes back after a later generation
/// started, is a finding of the projection and never a reason to refuse this event.
///
/// The actor is none, a person, an agent, a schedule or a rule: who asked for the resume, where
/// someone did. The kind has no key: Hive writes a resume that it made, and one source writes any
/// other for its occurrence, the one that the adapter of the harness names. Serialised as
/// `{"rotation":"context","placement":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Resumed {
    /// The cause that led to the resume, where one did, as the chart of a rotation ends in a resume
    /// in place for a small context.
    pub rotation: Option<RotationCause>,
    /// The placement the session runs with from now on, where the resume changed it, as after a
    /// change of account.
    pub placement: Option<Placement>,
}

impl Kind for Resumed {
    const NAME: &'static str = "session.resumed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Session);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, NODE, PERSON, SESSION, made, read, round_trip, text};
    use crate::event::{EventKey, KindName, ReportKey, Source};
    use crate::id::NodeId;

    const OBSERVED: &str = r#"{"kind":"observed","harness":"claude-code","node":"019af463-8f9b-7005-8203-040506070809","workspace":"019af463-8f9b-7006-8203-040506070809","model":null,"effort":null,"account":null}"#;
    const HANDOFF: &str = r#"{"how":"handoff","body":"sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"}"#;
    const WORKSPACE: &str = "019af463-8f9b-7006-8203-040506070809";
    const CONTINUED: &str = "019af463-8f9b-7008-8203-040506070809";

    fn started(harness_id: &str) -> String {
        format!(
            r#"{{"harness":"claude-code","workspace":"{WORKSPACE}","harness_id":{harness_id}}}"#
        )
    }

    fn launched(rotation: &str, carry: &str, continues: &str) -> String {
        format!(r#"{{"rotation":{rotation},"carry":{carry},"continues":{continues}}}"#)
    }

    fn reported(derived: &str) -> String {
        format!(
            r#"{{"about":"{EVENT}","on":{{"kind":"started","model":"claude-opus-4-5","effort":null,"account":null,"derived_from":{derived}}}}}"#
        )
    }

    #[test]
    fn a_session_is_written_with_its_start_its_launch_and_what_sources_report() {
        round_trip(&text(
            EVENT,
            "session.started",
            &started("null"),
            "null",
            Depth::Session,
        ));
        let later = launched(r#""cache""#, HANDOFF, &format!(r#""{CONTINUED}""#));
        let coordinator = r#"{"kind":"agent","agent":"019af463-8f9b-7009-8203-040506070809"}"#;
        for actor in [PERSON, coordinator] {
            round_trip(&text(
                EVENT,
                "session.launched",
                &later,
                actor,
                Depth::Session,
            ));
        }
        let first = launched("null", "null", "null");
        for actor in ["null", PERSON] {
            round_trip(&text(
                EVENT,
                "session.launched",
                &first,
                actor,
                Depth::Session,
            ));
        }
        for derived in ["null", "[]", r#"[{"how":"resumed","session":"sess-1"}]"#] {
            round_trip(&text(
                EVENT,
                "session.reported",
                &reported(derived),
                "null",
                Depth::Session,
            ));
        }
        for (kind, data) in [
            (
                "session.ended",
                r#"{"cause":{"kind":"rotated"},"harness_id":null}"#,
            ),
            (
                "session.resumed",
                r#"{"rotation":"context","placement":null}"#,
            ),
            (
                "session.resumed",
                &format!(r#"{{"rotation":null,"placement":{OBSERVED}}}"#),
            ),
        ] {
            round_trip(&text(EVENT, kind, data, PERSON, Depth::Session));
        }
        let compacted = r#"{"context_before":171000,"context_after":null}"#;
        round_trip(&text(
            EVENT,
            "session.compacted",
            compacted,
            "null",
            Depth::Turn,
        ));
        round_trip(&text(
            EVENT,
            "session.compacted",
            compacted,
            PERSON,
            Depth::Session,
        ));
    }

    #[test]
    fn a_session_start_names_no_actor_and_a_report_lists_each_earlier_session_once() {
        let start = read(&text(
            EVENT,
            "session.started",
            &started("null"),
            PERSON,
            Depth::Session,
        ));
        assert_eq!(start.unwrap_err(), EventError::Actor);
        let twice = r#"[{"how":"resumed","session":"s"},{"how":"forked","session":"s"}]"#;
        let report = |derived: &str, actor| {
            read(&text(
                EVENT,
                "session.reported",
                &reported(derived),
                actor,
                Depth::Session,
            ))
            .map(|_| ())
        };
        assert_eq!(report(twice, "null"), Err(EventError::Duplicate));
        assert_eq!(report("[]", PERSON), Err(EventError::Actor));
        let generation = reported("[]").replace(
            r#""kind":"started","#,
            r#""kind":"started","generation":2,"#,
        );
        let on_an_end = reported("[]").replace(r#""kind":"started""#, r#""kind":"ended""#);
        for data in [generation, on_an_end] {
            assert!(matches!(
                read(&text(
                    EVENT,
                    "session.reported",
                    &data,
                    "null",
                    Depth::Session
                )),
                Err(EventError::Data { .. })
            ));
        }
    }

    #[test]
    fn a_later_generation_names_its_cause_its_carry_and_the_session_it_continues_together() {
        let launch = |data: &str, actor| {
            read(&text(
                EVENT,
                "session.launched",
                data,
                actor,
                Depth::Session,
            ))
            .map(|_| ())
        };
        let continued = format!(r#""{CONTINUED}""#);
        let pack = HANDOFF.replace("handoff", "pack");
        assert_eq!(
            launch(&launched(r#""cache""#, &pack, &continued), PERSON),
            Ok(())
        );
        assert_eq!(
            launch(&launched(r#""loss""#, HANDOFF, &continued), PERSON),
            Ok(())
        );
        for data in [
            launched(r#""cache""#, "null", &continued),
            launched("null", HANDOFF, &continued),
            launched(r#""cache""#, HANDOFF, "null"),
            launched("null", "null", &continued),
            launched("null", HANDOFF, "null"),
            launched(r#""cache""#, HANDOFF, &format!(r#""{SESSION}""#)),
        ] {
            assert_eq!(launch(&data, PERSON), Err(EventError::Launch), "{data}");
        }
        assert_eq!(
            launch(&launched(r#""cache""#, HANDOFF, &continued), "null"),
            Err(EventError::NoActor)
        );
        let no_body = r#"{"how":"pack","body":null}"#;
        assert!(matches!(
            launch(&launched(r#""cache""#, no_body, &continued), PERSON),
            Err(EventError::Data { .. })
        ));
    }

    /// The text of a start named by the harness, under the session given, with the id derived
    /// from its key.
    fn named_start(session: SessionId) -> String {
        let harness_id = ExternalId::try_from("sess-9f86d081".to_owned()).unwrap();
        let id = EventId::derived(&EventKey {
            session,
            kind: KindName::known("session.started"),
            harness_id,
        });
        text(
            &id.to_string(),
            "session.started",
            &started(r#""sess-9f86d081""#),
            "null",
            Depth::Session,
        )
        .replace(SESSION, &session.to_string())
    }

    #[test]
    fn a_session_start_that_the_harness_named_has_the_ids_derived_from_it() {
        let data = started(r#""sess-9f86d081""#);
        let derived = "03fef864-0b70-88db-a27c-a26abdf7faf9";
        let key = EventKey {
            session: SESSION.parse().unwrap(),
            kind: KindName::known("session.started"),
            harness_id: ExternalId::try_from("sess-9f86d081".to_owned()).unwrap(),
        };
        assert_eq!(EventId::derived(&key).to_string(), derived);
        let event = text(derived, "session.started", &data, "null", Depth::Session);
        round_trip(&event);
        assert_eq!(made(&event).unwrap_err(), EventError::SessionId);
        let with_made_id = text(EVENT, "session.started", &data, "null", Depth::Session);
        assert!(read(&with_made_id).is_ok());
        assert_eq!(made(&with_made_id).unwrap_err(), EventError::Id);

        let harness = HarnessName::try_from("claude-code".to_owned()).unwrap();
        let harness_id = ExternalId::try_from("sess-9f86d081".to_owned()).unwrap();
        let node: NodeId = NODE.parse().unwrap();
        for session in [
            SessionId::derived(&harness, None, &harness_id),
            SessionId::derived(&harness, Some(node), &harness_id),
        ] {
            assert!(made(&named_start(session)).is_ok(), "{session}");
        }
        let other_node = SessionId::derived(&harness, Some(SESSION.parse().unwrap()), &harness_id);
        assert_eq!(
            made(&named_start(other_node)).unwrap_err(),
            EventError::SessionId
        );
        let unnamed = text(
            EVENT,
            "session.started",
            &started("null"),
            "null",
            Depth::Session,
        );
        assert!(made(&unnamed).is_ok());
        // A start that names no id of the harness, under a session derived from one: a second
        // start of a session that the harness named, under a made event id. A writer refuses it,
        // and a reader keeps it.
        for session in [
            SessionId::derived(&harness, None, &harness_id),
            SessionId::derived(&harness, Some(node), &harness_id),
            other_node,
        ] {
            let second = unnamed.replace(SESSION, &session.to_string());
            assert!(read(&second).is_ok(), "{session}");
            assert_eq!(
                made(&second).unwrap_err(),
                EventError::SessionId,
                "{session}"
            );
        }
    }

    #[test]
    fn a_report_on_a_session_start_has_the_id_derived_from_it() {
        let id = EventId::reported(&ReportKey {
            about: EVENT.parse().unwrap(),
            kind: KindName::known("session.reported"),
            source: Source::Hook,
        });
        let event = text(
            &id.to_string(),
            "session.reported",
            &reported("[]"),
            "null",
            Depth::Session,
        );
        assert!(made(&event).is_ok());
        let made_id = text(
            EVENT,
            "session.reported",
            &reported("[]"),
            "null",
            Depth::Session,
        );
        assert_eq!(made(&made_id).unwrap_err(), EventError::Id);
    }

    /// An end that a harness reported is keyed by its session: its id is derived from the session,
    /// the kind and the harness's id of the session, so that the end sent twice is one event. An
    /// end that Hive caused names no id of the harness and has a made id.
    #[test]
    fn an_end_that_the_harness_reported_is_keyed_by_its_session() {
        let data = r#"{"cause":{"kind":"closed"},"harness_id":"sess-9f86d081"}"#;
        let id = EventId::derived(&EventKey {
            session: SESSION.parse().unwrap(),
            kind: KindName::known("session.ended"),
            harness_id: ExternalId::try_from("sess-9f86d081".to_owned()).unwrap(),
        });
        let event = text(
            &id.to_string(),
            "session.ended",
            data,
            "null",
            Depth::Session,
        );
        round_trip(&event);
        assert!(made(&event).is_ok());
        let made_id = text(EVENT, "session.ended", data, "null", Depth::Session);
        assert!(read(&made_id).is_ok());
        assert_eq!(made(&made_id).unwrap_err(), EventError::Id);
        let caused = r#"{"cause":{"kind":"stopped"},"harness_id":null}"#;
        let by_hive = text(EVENT, "session.ended", caused, PERSON, Depth::Session);
        round_trip(&by_hive);
        assert!(made(&by_hive).is_ok());
    }

    #[test]
    fn an_end_that_hive_caused_names_who_and_any_other_end_names_nobody() {
        let ended = |cause: &str, actor| {
            let data = format!(r#"{{"cause":{{"kind":"{cause}"}}}}"#);
            read(&text(EVENT, "session.ended", &data, actor, Depth::Session)).map(|_| ())
        };
        let budget = r#"{"kind":"rule","rule":"daily-budget","project":null}"#;
        for cause in ["rotated", "stopped"] {
            assert_eq!(ended(cause, PERSON), Ok(()), "{cause}");
            assert_eq!(ended(cause, budget), Ok(()), "{cause}");
            assert_eq!(ended(cause, "null"), Err(EventError::NoActor), "{cause}");
        }
        for cause in ["closed", "crashed", "killed", "lost"] {
            assert_eq!(ended(cause, "null"), Ok(()), "{cause}");
            assert_eq!(ended(cause, PERSON), Err(EventError::Actor), "{cause}");
        }
    }
}
