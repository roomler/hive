//! The permission family: the agent asked for a permission, the permission was decided, what a
//! source reports of either, the permission mode of a session was set.
//!
//! The ask is an act of the envelope's agent and names no actor. A permission is answered once:
//! where it went through Hive, the answer is `needs_you.answered` of the needs-you item raised for
//! the request, which names who answered, a person or a rule that answers for the person
//! (`docs/concepts/needs-you.md`). The item names the event of the request it is about.
//! `permission.decided` is what the harness then did, alike for
//! every source of it: it names no actor and no item, so that a source that never saw Hive's item
//! writes the same event. That the decision went through Hive is said by Hive's own kinds, and the
//! absence of an item means nothing by itself. So no decision is said in two places.
//!
//! A request and a decision are keyed by the harness's id of the call. What only some sources know,
//! what was asked and how far a decision reaches as the harness words them, is each source's
//! report, `permission.reported`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventId, Keying, Kind, Version, Who};
use crate::body::BodyRef;
use crate::event::tool::ToolClass;
use crate::id::ExternalId;

/// `permission.requested`: the agent asked to use a tool, and the harness held the call for a
/// decision.
///
/// Where the harness gives its own id of the call, the event's id is derived from it. The class is
/// what the adapter of the harness makes of the tool's name, alike for every source of one build.
/// Serialised as `{"harness_id":"toolu_01","tool":"Bash","class":"execute"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Requested {
    /// The harness's own id of the call that waits.
    pub harness_id: Option<ExternalId>,
    /// The tool as the harness names it.
    pub tool: ExternalId,
    /// The class of the tool, or `None` where the adapter does not know the tool.
    pub class: Option<ToolClass>,
}

impl Kind for Requested {
    const NAME: &'static str = "permission.requested";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// `permission.decided`: the harness gave or denied the permission.
///
/// It names no actor: where the decision went through Hive, who answered is the actor of
/// `needs_you.answered` of the item raised for the request. Otherwise the harness decided by its
/// own setting, such as its permission mode or its list of allowed commands, or by its own prompt.
/// It names the tool as its request does, a fact that every source of it reports alike, so that a
/// decision without the harness's id is paired with its request as `tool.finished` is with its
/// call. Serialised as `{"harness_id":"toolu_01","tool":"Bash","verdict":"allow"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Decided {
    /// The harness's own id of the call that waited.
    pub harness_id: Option<ExternalId>,
    /// The tool as the harness names it, the tool of the request.
    pub tool: ExternalId,
    /// What was decided.
    pub verdict: PermissionVerdict,
}

impl Kind for Decided {
    const NAME: &'static str = "permission.decided";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// `permission.reported`: what a source saw of a permission's request or decision that the event
/// does not say, a source's report.
///
/// It names the event that it adds to by that event's id, and the kind of that event, a request
/// or a decision, under which its facts sit: a source learns what was asked when the call waits,
/// and how far a decision reaches when it is decided, so each is a report on its own event. Every
/// fact is optional, and an absent fact means that this source does not say. A report whose kind
/// differs from the kind of its event is a difference that a projection counts; no rule between
/// two events is checked here. Serialised as
/// `{"about":"<id>","on":{"kind":"requested","asked":"sha256:..."}}` or
/// `{"about":"<id>","on":{"kind":"decided","scope":"session"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    /// The id of the event that this report adds to.
    pub about: EventId,
    /// The kind of that event, with the facts that the source adds to it.
    pub on: ReportOn,
}

/// The kind of the event of the permission family that a report is about, by the second word of
/// its name, with the facts that fit it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "PermissionReportOn")]
pub enum ReportOn {
    /// A `permission.requested`.
    Requested {
        /// What the call would do, such as the command it would run, as a body. It is what the
        /// agent wrote, so it is never in the event itself.
        asked: Option<BodyRef>,
    },
    /// A `permission.decided`.
    Decided {
        /// How far the harness says the decision reaches, such as once, the session or always, as
        /// the harness's own word.
        scope: Option<ExternalId>,
    },
}

impl Kind for Reported {
    const NAME: &'static str = "permission.reported";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Report;

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// What a decision on a permission said.
///
/// Serialised as `"allow"` or `"deny"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionVerdict {
    /// The call may run.
    Allow,
    /// The call may not run.
    Deny,
}

/// `permission.mode_set`: the permission mode of a session was set or changed.
///
/// The mode is the harness's own, such as the mode in which file edits need no ask, and is written
/// as the harness names it. The actor is none, a person, an agent, a schedule or a rule: a mode set
/// at the start of a session names none, and one that a person changed names the person. The kind
/// has no key: Hive writes a mode that it set, and one source writes any other for its occurrence,
/// the one that the adapter of the harness names. Serialised as `{"mode":"acceptEdits"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModeSet {
    /// The mode, as the harness names it.
    pub mode: ExternalId,
}

impl Kind for ModeSet {
    const NAME: &'static str = "permission.mode_set";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Session, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::EventError;
    use crate::event::tests::{AGENT, EVENT, PERSON, read, round_trip, text};

    const ASKED: &str =
        r#""sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08""#;

    #[test]
    fn a_permission_is_asked_by_the_agent_and_decided_by_the_harness_with_no_actor() {
        let asked = r#"{"harness_id":null,"tool":"Bash","class":"execute"}"#;
        round_trip(&text(
            EVENT,
            "permission.requested",
            asked,
            "null",
            Depth::Turn,
        ));
        let rule = r#"{"kind":"rule","rule":"always-test","project":null}"#;
        let decided = |verdict: &str, actor| {
            let data = format!(r#"{{"harness_id":null,"tool":"Bash","verdict":"{verdict}"}}"#);
            read(&text(
                EVENT,
                "permission.decided",
                &data,
                actor,
                Depth::Turn,
            ))
        };
        let allowed = decided("allow", "null").unwrap();
        round_trip(&serde_json::to_string(&allowed).unwrap());
        assert!(decided("deny", "null").is_ok());
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        for actor in [PERSON, rule, agent.as_str()] {
            assert_eq!(decided("allow", actor).unwrap_err(), EventError::Actor);
        }
        let with_item =
            format!(r#"{{"harness_id":null,"tool":"Bash","verdict":"allow","item":"{EVENT}"}}"#);
        for data in [
            with_item,
            r#"{"harness_id":null,"verdict":"allow"}"#.to_owned(),
            r#"{"harness_id":null,"tool":"","verdict":"allow"}"#.to_owned(),
        ] {
            assert!(
                matches!(
                    read(&text(
                        EVENT,
                        "permission.decided",
                        &data,
                        "null",
                        Depth::Turn
                    )),
                    Err(EventError::Data { .. })
                ),
                "{data}"
            );
        }
        for data in [
            format!(r#"{{"about":"{EVENT}","on":{{"kind":"requested","asked":{ASKED}}}}}"#),
            format!(r#"{{"about":"{EVENT}","on":{{"kind":"requested","asked":null}}}}"#),
            format!(r#"{{"about":"{EVENT}","on":{{"kind":"decided","scope":"session"}}}}"#),
        ] {
            round_trip(&text(
                EVENT,
                "permission.reported",
                &data,
                "null",
                Depth::Turn,
            ));
        }
        let scope_of_a_request =
            format!(r#"{{"about":"{EVENT}","on":{{"kind":"requested","scope":"session"}}}}"#);
        assert!(matches!(
            read(&text(
                EVENT,
                "permission.reported",
                &scope_of_a_request,
                "null",
                Depth::Turn
            )),
            Err(EventError::Data { .. })
        ));
        let mode = r#"{"mode":"acceptEdits"}"#;
        round_trip(&text(
            EVENT,
            "permission.mode_set",
            mode,
            PERSON,
            Depth::Session,
        ));
        round_trip(&text(
            EVENT,
            "permission.mode_set",
            mode,
            "null",
            Depth::Turn,
        ));
    }
}
