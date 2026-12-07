//! The template family: a template acted (`docs/concepts/template.md`). Only Hive writes the
//! kind, which has no key.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, KindName, Version, Who};
use crate::id::AgentId;
use crate::name::TemplateName;
use crate::plan::DefinitionVersion;
use crate::time::Duration;

/// `template.ran`: a template acted, at a point of a run, as a workflow step, or on an interceptor
/// point.
///
/// Every use of a template is an event. It records which template in which version, where, which
/// rung of the ladder answered and how long it took, so that the share of its uses that needed a
/// model is one count. What it cost is the cost of the model requests of its agent rung, which
/// carry their own events under the agent it names, so no cost is stored here. A template is code,
/// a script or an agent of its own, and names no actor. Serialised as
/// `{"template":"second-opinion","version":"14","point":"agent.says_done","rung":"agent","agent":"<id>","took":1200}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ran {
    /// The template.
    pub template: TemplateName,
    /// Its version.
    pub version: DefinitionVersion,
    /// The point it acted on, as the definition names it, such as `run.before_start`.
    pub point: Point,
    /// The rung of the ladder that answered.
    pub rung: Rung,
    /// The agent that carried out the agent rung, where it had one, so that its model requests
    /// can be found and priced. Only the agent rung names one.
    pub agent: Option<AgentId>,
    /// How long it took.
    pub took: Duration,
}

impl Kind for Ran {
    const NAME: &'static str = "template.ran";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only the agent rung names an agent.
    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        if self.agent.is_some() && self.rung != Rung::Agent {
            return Err(EventError::Rung);
        }
        Ok(())
    }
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

    fn ran(rung: &str, point: &str, agent: &str) -> String {
        format!(
            r#"{{"template":"second-opinion","version":"14","point":"{point}","rung":"{rung}","agent":{agent},"took":1200}}"#
        )
    }

    #[test]
    fn a_template_records_the_rung_that_answered_its_agent_and_no_cost() {
        let agent = format!(r#""{AGENT}""#);
        for rung in ["code", "script", "agent"] {
            round_trip(&text(
                EVENT,
                "template.ran",
                &ran(rung, "agent.says_done", "null"),
                "null",
                Depth::Agent,
            ));
        }
        round_trip(&text(
            EVENT,
            "template.ran",
            &ran("agent", "run.before_start", &agent),
            "null",
            Depth::Run,
        ));
        let read_ran =
            |data: &str, actor| read(&text(EVENT, "template.ran", data, actor, Depth::Run));
        let script_agent = ran("script", "run.before_start", &agent);
        assert_eq!(
            read_ran(&script_agent, "null").unwrap_err(),
            EventError::Rung
        );
        let by_person = ran("code", "run.before_start", "null");
        assert_eq!(read_ran(&by_person, PERSON).unwrap_err(), EventError::Actor);
        let prose = ran("code", "before the run starts", "null");
        assert!(matches!(
            read_ran(&prose, "null"),
            Err(EventError::Data { .. })
        ));
        let cost = ran("agent", "run.before_start", "null")
            .replace(r#""took":1200"#, r#""took":1200,"cost":250000"#);
        assert!(matches!(
            read_ran(&cost, "null"),
            Err(EventError::Data { .. })
        ));
    }
}
