//! The turn and the step: the two levels inside a session.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::id::{AgentId, ExternalId, PersonId, ProjectId, SessionId, StepId, TurnId};
use crate::name::{RuleName, ScheduleName};
use crate::time::{Duration, Timestamp};

/// One prompt to an agent and everything it does until it stops.
///
/// Serialised as
/// `{"id":"<id>","session":"<id>","prompted_by":{"kind":"person","person":"<id>"},"harness_id":null,"started_at":"...","end":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    /// The turn's id.
    pub id: TurnId,
    /// The session the turn is in.
    pub session: SessionId,
    /// Where the prompt came from, as the log was told. It is no ground for a right, which follows from the
    /// credential of a request.
    pub prompted_by: Prompter,
    /// The harness's own id of the turn's prompt, where the harness gives one, so that one turn
    /// seen through two sources is one turn.
    pub harness_id: Option<ExternalId>,
    /// When the prompt went in.
    pub started_at: Timestamp,
    /// How and when the turn ended, or `None` while it goes on.
    pub end: Option<TurnEnd>,
}

impl Turn {
    /// Whether the turn's end comes before its start: a finding about the clocks, and no broken
    /// rule.
    pub fn ends_before_start(&self) -> bool {
        self.end
            .as_ref()
            .is_some_and(|end| end.at < self.started_at)
    }
}

/// How a turn ended: when, and why.
///
/// Serialised as `{"at":"...","cause":{"kind":"finished"}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TurnEnd {
    /// When the turn ended.
    pub at: Timestamp,
    /// Why it ended.
    pub cause: TurnEndCause,
}

/// Why a turn ended (`docs/later.md`: "a turn in progress finishes, or is interrupted first").
///
/// Serialised with its kind: `{"kind":"finished"}`, `{"kind":"interrupted"}` or
/// `{"kind":"session_ended"}`. Each kind is an empty struct variant, so that it refuses an unknown
/// field, and a kind can gain a field in a later version.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TurnEndCause {
    /// The agent stopped of its own accord.
    Finished {},
    /// A person, an agent or a rule interrupted it, a steering command of the harness.
    Interrupted {},
    /// The session ended under it, as by a crash, a kill or a stop.
    SessionEnded {},
}

/// Where the prompt of a turn came from: a person, another agent, a schedule, a rule or the system.
///
/// Serialised with its kind: `{"kind":"person","person":"<id>"}`,
/// `{"kind":"agent","agent":"<id>"}`,
/// `{"kind":"schedule","schedule":"<name>","project":"<id>"}`,
/// `{"kind":"rule","rule":"<name>","project":null}` or
/// `{"kind":"system"}`. A kind without fields is an empty struct variant, so that it refuses an
/// unknown field as the others do.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Prompter {
    /// A person typed it.
    Person {
        /// The person.
        person: PersonId,
    },
    /// Another agent sent it, such as a coordinator to its worker.
    Agent {
        /// The agent that sent it.
        agent: AgentId,
    },
    /// A schedule fired it.
    Schedule {
        /// The schedule.
        schedule: ScheduleName,
        /// The project that declares the schedule, or `None` for one of the installation's own,
        /// as the actor names it.
        project: Option<ProjectId>,
    },
    /// A rule sent it, such as a loop that prompts its agent again until a check holds.
    Rule {
        /// The rule.
        rule: RuleName,
        /// The project that declares the rule, or `None` for one of the installation's own, as
        /// the actor names it.
        project: Option<ProjectId>,
    },
    /// The harness or Hive sent it, such as the note that a background worker finished.
    System {},
}

/// One thing that happens inside a turn: a model request, a tool call, a permission decision, a
/// message or a compaction.
///
/// A step belongs to a session, and to a turn where it sits inside one: a model request, a
/// compaction or a message may come outside any turn. An event that names no session is no step.
/// A step carries facts
/// about what happened and never what was said: its text and output are bodies, stored apart.
/// Serialised as
/// `{"id":"<id>","session":"<id>","turn":"<id>","kind":"tool_call","harness_id":"toolu_01","at":"...","duration":1500}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The step's id.
    pub id: StepId,
    /// The session the step is in.
    pub session: SessionId,
    /// The turn the step is in, or `None` for a step outside any turn.
    pub turn: Option<TurnId>,
    /// What kind of step it is.
    pub kind: StepKind,
    /// The harness's own id of the step, such as the id of a model request or of a tool use, so
    /// that one step seen through a hook, telemetry and a transcript is one step.
    pub harness_id: Option<ExternalId>,
    /// When the step started.
    pub at: Timestamp,
    /// How long the step took, or `None` while it goes on.
    pub duration: Option<Duration>,
}

/// The kinds of step.
///
/// Serialised as `"model_request"`, `"tool_call"`, `"permission_decision"`, `"message"` or
/// `"compaction"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// A request to a model and its answer.
    ModelRequest,
    /// A call of a tool and its result.
    ToolCall,
    /// A decision on a permission the agent asked for.
    PermissionDecision,
    /// A typed message from one agent to another.
    Message,
    /// The harness compacted the session's context.
    Compaction,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::kinds_without_fields;

    const TURN: &str = "019af463-8f9b-7001-8203-040506070809";
    const SESSION: &str = "019af463-8f9b-7002-8203-040506070809";
    const WHO: &str = "019af463-8f9b-7003-8203-040506070809";

    fn turn(prompter: &str, harness_id: &str, end: &str) -> String {
        format!(
            r#"{{"id":"{TURN}","session":"{SESSION}","prompted_by":{prompter},"harness_id":{harness_id},"started_at":"2026-12-06T15:25:00.000Z","end":{end}}}"#
        )
    }

    fn end(at: &str, cause: &str) -> String {
        format!(r#"{{"at":"{at}","cause":{{"kind":"{cause}"}}}}"#)
    }

    #[test]
    fn a_turn_is_written_with_who_prompted_it() {
        let later = "2026-12-06T15:30:00.000Z";
        for (prompter, harness_id, end) in [
            (
                format!(r#"{{"kind":"person","person":"{WHO}"}}"#),
                r#""prompt-7""#,
                "null".to_owned(),
            ),
            (
                format!(r#"{{"kind":"agent","agent":"{WHO}"}}"#),
                "null",
                end(later, "finished"),
            ),
            (
                r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#.to_owned(),
                "null",
                end(later, "interrupted"),
            ),
            (
                r#"{"kind":"system"}"#.to_owned(),
                "null",
                end(later, "session_ended"),
            ),
        ] {
            let json = turn(&prompter, harness_id, &end);
            let read: Turn = serde_json::from_str(&json).unwrap();
            assert!(!read.ends_before_start());
            assert_eq!(serde_json::to_string(&read).unwrap(), json);
        }
        let early = turn(
            r#"{"kind":"system"}"#,
            "null",
            &end("2026-12-06T15:24:00.000Z", "finished"),
        );
        let read: Turn = serde_json::from_str(&early).unwrap();
        assert!(read.ends_before_start());
        assert_eq!(kinds_without_fields::<Prompter>(), ["system"].into());
        let absent = format!(
            r#"{{"id":"{TURN}","session":"{SESSION}","prompted_by":{{"kind":"system"}},"started_at":"2026-12-06T15:25:00.000Z"}}"#
        );
        let read: Turn = serde_json::from_str(&absent).unwrap();
        assert_eq!((read.harness_id, read.end), (None, None));
    }

    #[test]
    fn a_turn_ends_with_a_cause() {
        assert_eq!(
            kinds_without_fields::<TurnEndCause>(),
            ["finished", "interrupted", "session_ended"].into()
        );
        let bare = turn(
            r#"{"kind":"system"}"#,
            "null",
            r#""2026-12-06T15:30:00.000Z""#,
        );
        assert!(serde_json::from_str::<Turn>(&bare).is_err());
        let ended_at = bare.replace(r#""end""#, r#""ended_at""#);
        assert!(serde_json::from_str::<Turn>(&ended_at).is_err());
    }

    #[test]
    fn a_step_is_written_with_its_kind_and_duration() {
        let json = format!(
            r#"{{"id":"{WHO}","session":"{SESSION}","turn":"{TURN}","kind":"tool_call","harness_id":"toolu_01","at":"2026-12-06T15:25:01.000Z","duration":1500}}"#
        );
        let step: Step = serde_json::from_str(&json).unwrap();
        assert_eq!(step.kind, StepKind::ToolCall);
        assert_eq!(step.harness_id.as_ref().unwrap().as_str(), "toolu_01");
        assert_eq!(serde_json::to_string(&step).unwrap(), json);
        let kinds = [
            StepKind::ModelRequest,
            StepKind::ToolCall,
            StepKind::PermissionDecision,
            StepKind::Message,
            StepKind::Compaction,
        ];
        assert_eq!(
            serde_json::to_string(&kinds).unwrap(),
            r#"["model_request","tool_call","permission_decision","message","compaction"]"#
        );
        let with_output = json.replace("}", r#","output":"x"}"#);
        assert!(serde_json::from_str::<Step>(&with_output).is_err());
        let absent = format!(
            r#"{{"id":"{WHO}","session":"{SESSION}","turn":"{TURN}","kind":"compaction","at":"2026-12-06T15:25:01.000Z"}}"#
        );
        let step: Step = serde_json::from_str(&absent).unwrap();
        assert_eq!((step.harness_id, step.duration), (None, None));
        // A step outside any turn names none, and every step names its session.
        let outside = json.replace(&format!(r#""turn":"{TURN}""#), r#""turn":null"#);
        let step: Step = serde_json::from_str(&outside).unwrap();
        assert_eq!(step.turn, None);
        assert_eq!(serde_json::to_string(&step).unwrap(), outside);
        let sessionless = json.replace(&format!(r#""session":"{SESSION}","#), "");
        assert!(serde_json::from_str::<Step>(&sessionless).is_err());
    }
}
