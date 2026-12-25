//! The template file as it is written.

use std::fmt;

use hive_core::event::schedule::OutputName;
use hive_core::event::template::Point;
use hive_core::name::{HarnessName, RoleName, TemplateName};
use hive_core::placement::Tier;
use schemars::JsonSchema;
use serde::de::{SeqAccess, Visitor, value};
use serde::{Deserialize, Deserializer, Serialize};

use super::{Amount, POINTS, PlainName};

/// The template file as it is written.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TemplateFile {
    /// The template's name, which equals the file's stem.
    pub name: Option<TemplateName>,
    /// One line on what it does.
    pub description: Option<String>,
    /// Whether a nearer file of its name may replace it.
    #[serde(default)]
    pub setting: Setting,
    /// The points it stands on, one or a list. Left out, it is used by its name alone.
    #[serde(default)]
    #[schemars(schema_with = "points_schema")]
    pub at: OneOrMore,
    /// For which agent and which paths it acts at its points.
    #[serde(default)]
    pub when: WhenEntry,
    /// What it takes in, by name.
    #[serde(default)]
    #[schemars(length(max = 64))]
    pub takes: Vec<OutputName>,
    /// What it gives back, by name.
    #[serde(default)]
    #[schemars(length(max = 64))]
    pub gives: Vec<OutputName>,
    /// What carries it out, cheapest first.
    #[schemars(length(min = 1, max = 64))]
    pub ladder: Vec<RungEntry>,
    /// Its limits.
    #[serde(default)]
    pub limits: LimitsEntry,
}

/// Whether a nearer file may replace a definition (`docs/concepts/project.md`, the two kinds of
/// setting).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Setting {
    /// The nearest definition wins.
    #[default]
    Default,
    /// No nearer definition replaces it.
    Limit,
}

/// The points of `at`: one, or a list of them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize)]
#[serde(transparent)]
pub struct OneOrMore(pub Vec<Point>);

impl<'de> Deserialize<'de> for OneOrMore {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Points;

        impl<'de> Visitor<'de> for Points {
            type Value = OneOrMore;

            fn expecting(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                to.write_str("a point, as `run.before_start`, or a list of points")
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<OneOrMore, E> {
                Point::try_from(text.to_owned())
                    .map(|point| OneOrMore(vec![point]))
                    .map_err(|_| E::invalid_value(serde::de::Unexpected::Str(text), &self))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, items: A) -> Result<OneOrMore, A::Error> {
                Vec::deserialize(value::SeqAccessDeserializer::new(items)).map(OneOrMore)
            }
        }

        deserializer.deserialize_any(Points)
    }
}

/// The schema of `at`: one point by its name, or a list of them. An empty list is no point, as `at`
/// left out is.
fn points_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let names: Vec<&str> = POINTS.iter().map(|(name, _)| *name).collect();
    schemars::json_schema!({
        "anyOf": [
            { "type": "string", "enum": names },
            {
                "type": "array",
                "maxItems": super::MOST,
                "uniqueItems": true,
                "items": { "type": "string", "enum": names },
            },
        ],
    })
}

/// For which agent and which paths a template acts, as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WhenEntry {
    /// The role of the agent.
    pub role: Option<RoleName>,
    /// The kind of its task, a name.
    pub kind: Option<PlainName>,
    /// Patterns of the paths that it touched.
    #[serde(default)]
    #[schemars(length(max = 64))]
    pub paths: Vec<String>,
}

/// One rung as it is written: `code`, `script` or `agent`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RungEntry {
    /// A function built into Hive, such as `plan.match`.
    #[schemars(regex(pattern = r"^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$"))]
    pub code: Option<String>,
    /// A program and its arguments, or the text of `shell`.
    #[schemars(length(min = 1))]
    pub script: Option<String>,
    /// The shell that is given `script`. Left out, the program is started without one.
    pub shell: Option<Shell>,
    /// An agent, which the router places.
    pub agent: Option<AgentEntry>,
}

/// A shell that a script asks for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Shell {
    /// `sh`.
    Sh,
    /// `bash`.
    Bash,
    /// PowerShell 7, `pwsh`.
    Pwsh,
    /// The command interpreter of Windows, `cmd`. Its text has one line.
    Cmd,
}

/// The agent of a rung as it is written.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AgentEntry {
    /// Its role.
    pub role: RoleName,
    /// The harness that the router is asked for.
    pub harness: Option<HarnessName>,
    /// The tier. Read as text, so that a tier that is none is `unknown_tier`.
    #[schemars(with = "Option<Tier>")]
    pub tier: Option<String>,
    /// What it may use: classes of tools, and tools of Hive's toolbelt by their names.
    #[schemars(length(max = 64))]
    pub tools: Option<Vec<String>>,
    /// The skills it is given.
    #[serde(default)]
    #[schemars(length(max = 64))]
    pub skills: Vec<PlainName>,
}

/// The limits as they are written.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LimitsEntry {
    /// The most that the agent of a use may cost, in US dollars.
    pub budget_usd: Option<Amount>,
    /// The most that a use may take: a whole number above 0 and `s`, `m` or `h`. At a point of seconds no
    /// use takes more than 60 seconds.
    #[schemars(regex(pattern = r"^[0-9]*[1-9][0-9]*[smh]$"))]
    pub timeout: Option<String>,
    /// The most questions that the agent may ask the person.
    pub questions: Option<u32>,
    /// What happens when no rung answered. Left out, a use refuses, and goes on at `worker.after_stop`,
    /// `session.waits` and `run.after_end`.
    pub on_fail: Option<OnFail>,
}

/// What happens when a use ended without an answer. A use that was stopped is no failure, and none
/// of these applies to it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum OnFail {
    /// The person is asked, by an item that names the use, and what waits at the point waits on.
    NeedsYou,
    /// What waits at the point is refused. Not at `worker.after_stop`, `session.waits` and
    /// `run.after_end`, after which nothing is left to refuse.
    Refuse,
    /// It goes on. The use is recorded all the same.
    GoOn,
}
