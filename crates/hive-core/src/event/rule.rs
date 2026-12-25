//! The rule family: a rule of the interceptor decided at a point (`docs/concepts/interceptor.md`).
//!
//! Every decision of a rule of the interceptor's list is a fact of the log, written in the batch
//! of the input that asked, or after the drain where the shim answered while the daemon was down.
//! The record names the rule, the point, the call where the point is a call, what the rule asked
//! for and what was done, and how long the whole ask took. It holds no reason and no text of what
//! passed: a reason is the rule's own words, which a reader finds in its definition, and the text
//! that passed may hold a secret. Only Hive writes it, and it has no key.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::kind::{read_kind, sealed};
use super::template::Point;
use super::{Depth, EventError, Keying, Kind, Version, Who};
use crate::id::{ExternalId, ProjectId};
use crate::name::RuleName;
use crate::time::Duration;

/// `rule.decided`: a rule of the interceptor's list decided at a point.
///
/// One event for each rule whose answer counted in the answer of the list, in the order of the
/// list. A call that a rule refused names the call, by the harness's id of it where it has one
/// and by the tool as the harness names it, so that it joins its `tool.called` and its
/// `tool.finished`, whose outcome `refused` is the fact while this event says which rule refused
/// it. A refusal for a match of the sanitizer is `secret.caught`, which says which secret. The rule
/// is in the data, so the event names no actor, as `secret.caught` has it. The agent and the run
/// are the envelope's.
///
/// The second version adds who gave the answer where it was not the daemon. A decision is written
/// in the lowest version that holds it: one of the daemon in the first, byte for byte as before the
/// second version, and one of the shim in the second. The reader reads both, the first as a
/// decision of the daemon, and refuses a text of the second version that the first holds. A daemon
/// that answered a hook too late decided on it as well, so the log may hold a decision of each for
/// one input, and the one of the shim is the one that was applied. Serialised as
/// `{"rule":"no-force-push","project":null,"point":"tool.before_call",
/// "call":{"harness_id":"toolu_01","tool":"Bash"},"asked":"deny","done":"applied","took":3}`, and in
/// the second version with `"by":"shim"` at its end.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = by_required)]
pub struct Decided {
    /// The rule, by its name in the project that declares it.
    pub rule: RuleName,
    /// The project whose files declare the rule, or `None` for a rule of the installation's own,
    /// as the sanitizer's, the rules built into Hive and those of the installation's file are. It
    /// scopes the rule's name.
    pub project: Option<ProjectId>,
    /// The point of the interceptor where it decided, by its stored name.
    pub point: Point,
    /// The call, where the point is one of a call, or `None`.
    pub call: Option<Call>,
    /// What the rule asked for.
    pub asked: Asked,
    /// What was done with what it asked for.
    pub done: Done,
    /// How long the whole ask of the list took, as the asker measured it. A rule reads no clock,
    /// so the time is that of the ask and not of the rule alone. In a decision of the shim it is the
    /// time that the shim waited for the daemon before it answered, or `0` where the frame of the
    /// hook in the spool holds no such time, as one that an older shim wrote. An average leaves
    /// those out.
    pub took: Duration,
    /// Who gave the answer, or `None` for the daemon. It stands only in the second version, which
    /// this build writes for a decision of another alone, so the schema of that version asks for
    /// it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "By")]
    pub by: Option<By>,
}

/// Who gave the answer of a decision, where it was not the daemon.
///
/// Serialised as `"shim"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// The hook handler, by the table of the list in force, since no daemon answered it in time.
    /// The drain recorded the decision afterwards.
    Shim,
}

/// The second version of `rule.decided`, which names who gave the answer.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

impl Decided {
    /// A decision of the daemon: what its list answered, or what it gave for a list that it could
    /// not reach in time.
    ///
    /// Who makes a decision makes it here and not by its fields, so that a later version of the
    /// kind adds a field without a change to them.
    pub fn by_the_daemon(
        rule: RuleName,
        project: Option<ProjectId>,
        point: Point,
        call: Option<Call>,
        asked: Asked,
        done: Done,
        took: Duration,
    ) -> Self {
        Self {
            rule,
            project,
            point,
            call,
            asked,
            done,
            took,
            by: None,
        }
    }

    /// The same decision as one that the shim made, `took` the time of its wait.
    #[must_use]
    pub fn made_by_the_shim(self) -> Self {
        Self {
            by: Some(By::Shim),
            ..self
        }
    }
}

impl Kind for Decided {
    const NAME: &'static str = "rule.decided";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// The first version for a decision of the daemon, and the second for one of the shim.
    fn version(&self) -> Version {
        if self.by.is_none() {
            Version::FIRST
        } else {
            SECOND
        }
    }

    /// The first version, which this build writes for every decision of the daemon.
    fn older_schemas(
        generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        vec![(Version::FIRST, DecidedV1::json_schema(generator))]
    }

    /// The first version: a decision of the daemon.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: DecidedV1 = read_kind(version, data)?;
        Ok(Self::by_the_daemon(
            old.rule,
            old.project,
            old.point,
            old.call,
            old.asked,
            old.done,
            old.took,
        ))
    }
}

/// The schema of the second version asks for who gave the answer, as this build writes that version
/// for a decision of the shim alone.
fn by_required(schema: &mut schemars::Schema) {
    if let Some(required) = schema
        .get_mut("required")
        .and_then(serde_json::Value::as_array_mut)
    {
        required.push("by".into());
    }
}

/// The first version of `rule.decided`, which this build writes for a decision of the daemon and
/// reads through the upcast of the second: the decision, and nobody named. Serialised as
/// `{"rule":"no-force-push","project":null,"point":"tool.before_call",
/// "call":{"harness_id":"toolu_01","tool":"Bash"},"asked":"deny","done":"applied","took":3}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct DecidedV1 {
    /// The rule, by its name in the project that declares it.
    rule: RuleName,
    /// The project whose files declare the rule, or `None` for a rule of the installation's own,
    /// as the sanitizer's, the rules built into Hive and those of the installation's file are. It
    /// scopes the rule's name.
    project: Option<ProjectId>,
    /// The point of the interceptor where it decided, by its stored name.
    point: Point,
    /// The call, where the point is one of a call, or `None`.
    call: Option<Call>,
    /// What the rule asked for.
    asked: Asked,
    /// What was done with what it asked for.
    done: Done,
    /// How long the whole ask of the list took, as the asker measured it. A rule reads no clock,
    /// so the time is that of the ask and not of the rule alone.
    took: Duration,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for DecidedV1 {}

impl Kind for DecidedV1 {
    const NAME: &'static str = Decided::NAME;
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = Decided::DEPTH;
    const WHO: Who = Decided::WHO;
    const KEYING: Keying = Decided::KEYING;
}

/// The call that a point of a call is about, as `tool.called` names it. Serialised as
/// `{"harness_id":"toolu_01","tool":"Bash"}`.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Call {
    /// The harness's own id of the call, where it has one.
    pub harness_id: Option<ExternalId>,
    /// The tool, as the harness names it.
    pub tool: ExternalId,
}

/// What a rule asked for at a point.
///
/// Serialised as `"allow"`, `"deny"`, `"hold"`, `"rewrite"`, `"raise"`, `"add_context"` or
/// `"template"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Asked {
    /// Let it go on, as the rule decided.
    Allow,
    /// Refuse it.
    Deny,
    /// Hold it for the person.
    Hold,
    /// Rewrite what passes.
    Rewrite,
    /// Raise a needs-you item and let it go on.
    Raise,
    /// Add context to what passes.
    AddContext,
    /// Run a template.
    Template,
}

/// What was done with what a rule asked for.
///
/// Serialised as `"applied"`, `"unable"` or `"unreached"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Done {
    /// It was applied: the answer of the list holds it, or the use of the template that it asked
    /// for began. What came of the use stands in `template.ran`.
    Applied,
    /// The point or the harness cannot do it, or no use of the template that it asked for began, so
    /// the answer does not hold it.
    Unable,
    /// The list was not reached in time, and the answer is the one that the rule declared for an
    /// unreachable list.
    Unreached,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Data;
    use crate::event::tests::{EVENT, PERSON, read, round_trip, text};

    /// A decision of the shim: the data of the second version.
    const BY_THE_SHIM: &str = r#"{"rule":"no-force-push","project":null,"point":"tool.before_call","call":{"harness_id":"toolu_01","tool":"Bash"},"asked":"deny","done":"unreached","took":250,"by":"shim"}"#;

    const DATA: &str = r#"{"rule":"no-force-push","project":null,"point":"tool.before_call","call":{"harness_id":"toolu_01","tool":"Bash"},"asked":"deny","done":"applied","took":3}"#;

    #[test]
    fn a_decision_names_its_rule_its_point_and_its_call() {
        round_trip(&text(EVENT, "rule.decided", DATA, "null", Depth::Turn));
        round_trip(&text(
            EVENT,
            "rule.decided",
            DATA,
            "null",
            Depth::Installation,
        ));
        let callless = r#"{"rule":"cache-guard","project":null,"point":"prompt.before_send","call":null,"asked":"hold","done":"unreached","took":0}"#;
        round_trip(&text(EVENT, "rule.decided", callless, "null", Depth::Turn));
        let by_person = read(&text(EVENT, "rule.decided", DATA, PERSON, Depth::Turn));
        assert_eq!(by_person.unwrap_err(), EventError::Actor);
    }

    #[test]
    fn a_decision_is_written_in_the_lowest_version_that_holds_it() {
        let in_version = |data: &str, version: u32| {
            text(EVENT, "rule.decided", data, "null", Depth::Turn)
                .replace(r#""version":1"#, &format!(r#""version":{version}"#))
        };
        round_trip(&in_version(BY_THE_SHIM, 2));
        let Data::RuleDecided(shim) = &read(&in_version(BY_THE_SHIM, 2)).unwrap().data else {
            panic!("a decision");
        };
        assert_eq!((shim.by, shim.version()), (Some(By::Shim), SECOND));
        let Data::RuleDecided(daemon) = &read(&in_version(DATA, 1)).unwrap().data else {
            panic!("a decision");
        };
        assert_eq!((daemon.by, daemon.version()), (None, Version::FIRST));
        assert_eq!(serde_json::to_string(daemon).unwrap(), DATA);
        let asked = daemon.clone().made_by_the_shim();
        assert_eq!(
            asked,
            Decided {
                by: Some(By::Shim),
                ..daemon.clone()
            }
        );

        let nobody = BY_THE_SHIM.replace(r#""by":"shim""#, r#""by":null"#);
        let daemon_named = BY_THE_SHIM.replace(r#""by":"shim""#, r#""by":"daemon""#);
        for (why, wrong) in [
            ("the first version names nobody", in_version(BY_THE_SHIM, 1)),
            ("the first version holds it", in_version(DATA, 2)),
            ("nobody is absent and not null", in_version(&nobody, 2)),
            ("the daemon is not named", in_version(&daemon_named, 2)),
        ] {
            assert!(read(&wrong).is_err(), "{why}: {wrong}");
        }
    }

    #[test]
    fn a_decision_holds_no_reason_and_no_text() {
        for extra in [r#","reason":"force push""#, r#","text":"git push -f""#] {
            let data = DATA.replace(r#","took":3"#, &format!(r#","took":3{extra}"#));
            assert!(
                serde_json::from_str::<Decided>(&data).is_err(),
                "Decided read {data}. The record holds no reason and no text of what passed: keep Decided in src/event/rule.rs deny_unknown_fields"
            );
            assert!(
                read(&text(EVENT, "rule.decided", &data, "null", Depth::Turn)).is_err(),
                "rule.decided read {data}. The record holds no reason and no text of what passed: keep Decided in src/event/rule.rs deny_unknown_fields"
            );
        }
        let toolless = DATA.replace(r#","tool":"Bash""#, "");
        assert!(read(&text(EVENT, "rule.decided", &toolless, "null", Depth::Turn)).is_err());
        let pointless = DATA.replace(r#""point":"tool.before_call","#, "");
        assert!(
            read(&text(
                EVENT,
                "rule.decided",
                &pointless,
                "null",
                Depth::Turn
            ))
            .is_err()
        );
    }

    #[test]
    fn what_was_asked_and_what_was_done_are_closed_lists() {
        for asked in [
            "allow",
            "deny",
            "hold",
            "rewrite",
            "raise",
            "add_context",
            "template",
        ] {
            let read: Asked = serde_json::from_str(&format!("\"{asked}\"")).unwrap();
            assert_eq!(
                serde_json::to_string(&read).unwrap(),
                format!("\"{asked}\"")
            );
        }
        for done in ["applied", "unable", "unreached"] {
            let read: Done = serde_json::from_str(&format!("\"{done}\"")).unwrap();
            assert_eq!(serde_json::to_string(&read).unwrap(), format!("\"{done}\""));
        }
        assert!(serde_json::from_str::<Asked>("\"ask\"").is_err());
        assert!(serde_json::from_str::<Done>("\"skipped\"").is_err());
    }
}
