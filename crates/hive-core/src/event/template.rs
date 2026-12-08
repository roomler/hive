//! The template family: a template acted (`docs/concepts/template.md`). Only Hive writes the
//! kind, which has no key.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::schedule::Output;
use super::{Depth, EventError, EventFields, Keying, Kind, KindName, Version, Who};
use crate::id::AgentId;
use crate::name::TemplateName;
use crate::plan::DefinitionVersion;
use crate::spine::StepInstance;
use crate::time::Duration;

/// `template.ran`: a template was used once, at a point of a run, as a workflow step, or on an
/// interceptor point, and the use ended.
///
/// Every use of a template is one event, written when the use ends. It records which template in
/// which version, where it acted, how the use ended, which rung of the ladder answered, what it
/// gave back and how long it took, so that the share of its uses that needed a model is one count.
/// Where no rung answered, the rung is the one at which the use ended, also one that the budget
/// refused before it was tried. What it gave back is the outputs of its contract, by name, and
/// only an answered use gives any.
///
/// As a workflow step, the template's ladder is written out as the script and agent steps it
/// consists of, and their events carry the control flow, the exits and the outputs. This event is
/// then the summary written from them: it names the step instance of the rung that answered or
/// was tried last, in the run that its envelope names, and gives no outputs, which that step's end
/// carries.
///
/// What it cost is the cost of the model requests of its agent rung, which carry their own events
/// under the agent it names, so no cost is stored here. That agent names the template in its own
/// start, which is the source of the join, and this event names the agent to join the use to it
/// for pricing. A template is code, a script or an agent of its own, and the event names no actor.
/// Serialised as
/// `{"template":"second-opinion","version":"14","at":{"kind":"point","point":"agent.says_done"},"outcome":"answered","rung":"agent","agent":"<id>","outputs":[{"name":"verdict","body":"sha256:..."}],"took":1200}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ran {
    /// The template.
    pub template: TemplateName,
    /// Its version.
    pub version: DefinitionVersion,
    /// Where it acted: a point, or a step instance of the run's workflow.
    pub at: Position,
    /// How the use ended. At a workflow step the end of the step it names stands, and this
    /// outcome is written from it as [`UseOutcome`] maps the two; a reader of both events reports a
    /// difference.
    pub outcome: UseOutcome,
    /// The rung of the ladder that answered, or, where none did, the rung at which the use ended.
    pub rung: Rung,
    /// The agent that carried out the agent rung, where it had one, so that its model requests
    /// can be found and priced. Only the agent rung names one. The agent's start names the
    /// template, and that start stands; a reader of both events reports a difference.
    pub agent: Option<AgentId>,
    /// What the use gave back, by the names of the template's contract, each as a body, sorted by
    /// name and each name once. Empty unless the use was answered, and empty at a workflow step,
    /// whose end carries them.
    pub outputs: Vec<Output>,
    /// How long it took.
    pub took: Duration,
}

impl Kind for Ran {
    const NAME: &'static str = "template.ran";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only the agent rung names an agent, and only an answered use that is no workflow step gives
    /// outputs, sorted by name and each once ([`EventError::Rung`]). A use as a step sits in a run
    /// ([`EventError::TooShallow`]).
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if self.agent.is_some() && self.rung != Rung::Agent {
            return Err(EventError::Rung);
        }
        let at_step = matches!(self.at, Position::Step { .. });
        let gives = self.outcome == UseOutcome::Answered && !at_step;
        let in_order = self
            .outputs
            .windows(2)
            .all(|pair| pair[0].name < pair[1].name);
        if !in_order || (!gives && !self.outputs.is_empty()) {
            return Err(EventError::Rung);
        }
        if at_step && event.run.is_none() {
            return Err(EventError::TooShallow);
        }
        Ok(())
    }
}

/// Where a template acted (`docs/concepts/template.md`, its position): at a point, as the
/// definition names it, which is a point of a run or an interceptor point, or as a step of a
/// run's workflow, by the step instance of the rung that answered or was tried last.
///
/// Serialised with its kind: `{"kind":"point","point":"run.before_start"}` or
/// `{"kind":"step","step":{"step":"rig-check","visit":1,"item":[]}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Position {
    /// A point, such as `run.before_start` or `agent.says_done`.
    Point {
        /// The point.
        point: Point,
    },
    /// A step of the run's workflow.
    Step {
        /// The step instance.
        step: StepInstance,
    },
}

/// How a use of a template ended (`docs/concepts/template.md`, its limits).
///
/// As a workflow step, the use is written from the step instance that it names, the one of the
/// rung that answered or was tried last (`docs/concepts/workflow.md`), and each ending of the
/// use is one ending of that step: `answered` where the step passed; `failed`, `timed_out` or
/// `out_of_budget` where it failed, since the rung tried last did not answer; and `stopped`
/// where it was stopped.
///
/// Serialised as `"answered"`, `"failed"`, `"timed_out"`, `"out_of_budget"` or `"stopped"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UseOutcome {
    /// A rung settled the matter and gave back what the contract names.
    Answered,
    /// The last rung that was tried failed, and the template's rule for a failure applies.
    Failed,
    /// The time limit of the template ran out.
    TimedOut,
    /// The budget of the template refused the next rung.
    OutOfBudget,
    /// The use was stopped before it ended, as when a person or a rule stopped it, or the run or
    /// the step it acted in. A stop is no failure, so the template's rule for a failure does not
    /// apply to it, and it gives no outputs.
    Stopped,
}

/// A point where a template acts, in Hive's own grammar of a stored name: what it is about and the
/// moment, joined by a dot, such as `run.before_start` or `agent.says_done`. A checked name, never
/// open text. Serialised as the text.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "super::kind::kind_name_schema")]
pub struct Point(KindName);

impl Point {
    /// The point as text.
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl TryFrom<String> for Point {
    type Error = EventError;

    fn try_from(text: String) -> Result<Self, EventError> {
        KindName::try_from(text).map(Self)
    }
}

impl From<Point> for String {
    fn from(point: Point) -> Self {
        point.0.into()
    }
}

/// The rungs of the ladder, code before models. Serialised as `"code"`, `"script"` or `"agent"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Rung {
    /// Code in the daemon.
    Code,
    /// A script.
    Script,
    /// An agent.
    Agent,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, PERSON, read, round_trip, text};
    use crate::strategy::{assert_covers, template_position};

    #[test]
    fn the_generator_draws_every_place_where_a_template_acts() {
        assert_covers(template_position());
    }

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const AT_POINT: &str = r#"{"kind":"point","point":"run.before_start"}"#;
    const AT_STEP: &str = r#"{"kind":"step","step":{"step":"rig-check","visit":2,"item":[1]}}"#;

    /// The data of a use of a template.
    fn ran(at: &str, outcome: &str, rung: &str, agent: &str, outputs: &[&str]) -> String {
        let outputs: Vec<String> = outputs
            .iter()
            .map(|name| format!(r#"{{"name":"{name}","body":"{BODY}"}}"#))
            .collect();
        format!(
            r#"{{"template":"second-opinion","version":"14","at":{at},"outcome":"{outcome}","rung":"{rung}","agent":{agent},"outputs":[{}],"took":1200}}"#,
            outputs.join(",")
        )
    }

    fn read_ran(data: &str, actor: &str, depth: Depth) -> Result<(), EventError> {
        read(&text(EVENT, "template.ran", data, actor, depth)).map(|_| ())
    }

    #[test]
    fn a_template_records_how_its_use_ended_its_agent_and_no_cost() {
        let agent = format!(r#""{AGENT}""#);
        for rung in ["code", "script", "agent"] {
            for outcome in [
                "answered",
                "failed",
                "timed_out",
                "out_of_budget",
                "stopped",
            ] {
                round_trip(&text(
                    EVENT,
                    "template.ran",
                    &ran(AT_POINT, outcome, rung, "null", &[]),
                    "null",
                    Depth::Agent,
                ));
            }
        }
        let answered = ran(
            AT_POINT,
            "answered",
            "agent",
            &agent,
            &["summary", "verdict"],
        );
        round_trip(&text(EVENT, "template.ran", &answered, "null", Depth::Run));
        let on_the_installation = ran(AT_POINT, "answered", "code", "null", &["verdict"]);
        assert_eq!(
            read_ran(&on_the_installation, "null", Depth::Installation),
            Ok(())
        );
        let script_agent = ran(AT_POINT, "answered", "script", &agent, &[]);
        assert_eq!(
            read_ran(&script_agent, "null", Depth::Run),
            Err(EventError::Rung),
            "template.ran whose script rung names an agent is read. Only the agent rung names an agent: hold that in Ran::check in src/event/template.rs and refuse a breach with EventError::Rung"
        );
        let by_person = ran(AT_POINT, "answered", "code", "null", &[]);
        assert_eq!(
            read_ran(&by_person, PERSON, Depth::Run),
            Err(EventError::Actor)
        );
        let prose = ran(
            r#"{"kind":"point","point":"before the run starts"}"#,
            "answered",
            "code",
            "null",
            &[],
        );
        assert!(matches!(
            read_ran(&prose, "null", Depth::Run),
            Err(EventError::Data { .. })
        ));
        let cost = ran(AT_POINT, "answered", "agent", "null", &[])
            .replace(r#""took":1200"#, r#""took":1200,"cost":250000"#);
        assert!(matches!(
            read_ran(&cost, "null", Depth::Run),
            Err(EventError::Data { .. })
        ));
        let unknown = ran(AT_POINT, "skipped", "code", "null", &[]);
        assert!(matches!(
            read_ran(&unknown, "null", Depth::Run),
            Err(EventError::Data { .. })
        ));
    }

    #[test]
    fn only_an_answered_use_outside_a_workflow_gives_outputs_in_order() {
        for outcome in ["failed", "timed_out", "out_of_budget", "stopped"] {
            let gives = ran(AT_POINT, outcome, "script", "null", &["verdict"]);
            assert_eq!(
                read_ran(&gives, "null", Depth::Run),
                Err(EventError::Rung),
                "template.ran with the outcome {outcome} and an output is read. Only an answered use gives outputs: hold that in Ran::check in src/event/template.rs and refuse a breach with EventError::Rung"
            );
        }
        let at_step = ran(AT_STEP, "answered", "script", "null", &["verdict"]);
        assert_eq!(
            read_ran(&at_step, "null", Depth::Run),
            Err(EventError::Rung),
            "template.ran at a workflow step with an output is read. The step's end carries the outputs, and the use at a step gives none: hold that in Ran::check in src/event/template.rs and refuse a breach with EventError::Rung"
        );
        for outputs in [["verdict", "summary"], ["verdict", "verdict"]] {
            let out_of_order = ran(AT_POINT, "answered", "code", "null", &outputs);
            assert_eq!(
                read_ran(&out_of_order, "null", Depth::Run),
                Err(EventError::Rung),
                "template.ran with the outputs {outputs:?} is read. The outputs are sorted by name and each name once: hold that in Ran::check in src/event/template.rs and refuse a breach with EventError::Rung"
            );
        }
    }

    #[test]
    fn a_use_as_a_workflow_step_names_its_step_instance_in_its_run() {
        let agent = format!(r#""{AGENT}""#);
        for outcome in [
            "answered",
            "failed",
            "timed_out",
            "out_of_budget",
            "stopped",
        ] {
            let data = ran(AT_STEP, outcome, "agent", &agent, &[]);
            round_trip(&text(EVENT, "template.ran", &data, "null", Depth::Agent));
        }
        let outside = ran(AT_STEP, "answered", "script", "null", &[]);
        assert_eq!(
            read_ran(&outside, "null", Depth::Installation),
            Err(EventError::TooShallow),
            "template.ran at a workflow step without a run in its envelope is read. A step instance belongs to the run whose workflow it is: hold that in Ran::check in src/event/template.rs and refuse a breach with EventError::TooShallow"
        );
        let bare_step = ran(
            r#"{"kind":"step","step":"rig-check"}"#,
            "answered",
            "script",
            "null",
            &[],
        );
        assert!(matches!(
            read_ran(&bare_step, "null", Depth::Run),
            Err(EventError::Data { .. })
        ));
    }
}
