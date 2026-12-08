//! The tool family: a tool was called, a tool call finished, and what a source reports of the end
//! (`docs/concepts/tool.md`).
//!
//! A tool call is an act of the envelope's agent, so the event names no actor: the tree says who.
//! What the tool was given and what it returned are bodies, stored apart, and never in the event.
//! The bodies of a prompt, of a model's output and of a tool's input and output are named by a
//! kind that the adapter's block adds: the kinds of the families turn, model request and tool name
//! none.
//! A call and its end are keyed by the harness's id of the call, and carry what every source of
//! them reports alike. What only some sources know of an end, its size and its duration, is each
//! source's report, `tool.reported`.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventId, Keying, Kind, Version, Who};
use crate::id::ExternalId;
use crate::plan::ConnectorName;

/// The class of a tool, against which policies are written so that they hold on every harness.
///
/// Serialised as the text a role lists: `"read"`, `"write"`, `"execute"`, `"network"`,
/// `"browser"`, `"delegate"`, or `"connector:<name>"` for the tools of one connector.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "tool_class_schema")]
pub enum ToolClass {
    /// Reading and searching files.
    Read,
    /// Creating and changing files.
    Write,
    /// Running commands.
    Execute,
    /// Fetching pages, calling APIs.
    Network,
    /// Driving a browser.
    Browser,
    /// Starting other agents.
    Delegate,
    /// The tools of one connector.
    Connector(ConnectorName),
}

impl fmt::Display for ToolClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read => f.write_str("read"),
            Self::Write => f.write_str("write"),
            Self::Execute => f.write_str("execute"),
            Self::Network => f.write_str("network"),
            Self::Browser => f.write_str("browser"),
            Self::Delegate => f.write_str("delegate"),
            Self::Connector(name) => write!(f, "connector:{name}"),
        }
    }
}

impl TryFrom<String> for ToolClass {
    type Error = NotToolClass;

    fn try_from(text: String) -> Result<Self, NotToolClass> {
        Ok(match text.as_str() {
            "read" => Self::Read,
            "write" => Self::Write,
            "execute" => Self::Execute,
            "network" => Self::Network,
            "browser" => Self::Browser,
            "delegate" => Self::Delegate,
            other => {
                let name = other.strip_prefix("connector:").ok_or(NotToolClass)?;
                Self::Connector(name.parse().map_err(|_| NotToolClass)?)
            }
        })
    }
}

impl From<ToolClass> for String {
    fn from(class: ToolClass) -> Self {
        class.to_string()
    }
}

/// The schema of a tool class: one of the six words, or `connector:` and a name.
fn tool_class_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    use crate::name::{MAX_LEN, NAME_PATTERN, RESERVED_PATTERN};
    crate::schema::text_except(
        &format!("^(?:read|write|execute|network|browser|delegate|connector:{NAME_PATTERN})$"),
        &format!("^connector:{RESERVED_PATTERN}$"),
        4,
        "connector:".len() + MAX_LEN,
    )
}

/// Why a text is not a tool class.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NotToolClass;

impl fmt::Display for NotToolClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a tool class is read, write, execute, network, browser, delegate or connector:<name>",
        )
    }
}

impl std::error::Error for NotToolClass {}

/// `tool.called`: the agent called a tool.
///
/// Where the harness gives its own id of the call, the event's id is derived from it. The class is
/// what the adapter of the harness makes of the tool's name, alike for every source of one build.
/// Serialised as `{"harness_id":"toolu_01","tool":"Bash","class":"execute"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Called {
    /// The harness's own id of the call.
    pub harness_id: Option<ExternalId>,
    /// The tool as the harness names it, such as `Bash` or the name of a tool of an MCP server.
    pub tool: ExternalId,
    /// The class of the tool, or `None` where the adapter does not know the tool.
    pub class: Option<ToolClass>,
}

impl Kind for Called {
    const NAME: &'static str = "tool.called";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// `tool.finished`: a tool call ended, with its result or without one.
///
/// It names the tool again, so that a call is paired with its end where the harness gives no id of
/// the call. Serialised as `{"harness_id":"toolu_01","tool":"Bash","outcome":"failed"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finished {
    /// The harness's own id of the call.
    pub harness_id: Option<ExternalId>,
    /// The tool as the harness names it.
    pub tool: ExternalId,
    /// How the call ended.
    pub outcome: ToolOutcome,
}

impl Kind for Finished {
    const NAME: &'static str = "tool.finished";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Occurrence;

    fn key(&self) -> Option<&ExternalId> {
        self.harness_id.as_ref()
    }
}

/// `tool.reported`: what a source saw of a tool call's end that the end does not say, a source's
/// report.
///
/// It names the event that it adds to by that event's id, and the kind of that event, an end,
/// under which its facts sit. Every fact is optional, and an absent fact means that this source
/// does not say. A report whose kind differs from the kind of its event is a difference that a
/// projection counts; no rule between two events is checked here. Serialised as
/// `{"about":"<id>","on":{"kind":"finished","result_size":2048,"duration":1500}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    /// The id of the event that this report adds to.
    pub about: EventId,
    /// The kind of that event, with the facts that the source adds to it.
    pub on: ReportOn,
}

/// The kind of the event of the tool family that a report is about, by the second word of its
/// name, with the facts that fit it. A call's end is the one kind reported on. Serialised as
/// `{"kind":"finished","result_size":null,"duration":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "ToolReportOn")]
pub enum ReportOn {
    /// A `tool.finished`.
    Finished {
        /// The size of the result in bytes, as it went into the context, from 0 to 2^53 - 1.
        result_size: Option<crate::cost::Count>,
        /// How long the call took.
        duration: Option<crate::time::Duration>,
    },
}

impl Kind for Reported {
    const NAME: &'static str = "tool.reported";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Turn, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Report;

    fn about(&self) -> Option<EventId> {
        Some(self.about)
    }
}

/// How a tool call ended.
///
/// Serialised as `"ok"`, `"failed"`, `"refused"` or `"interrupted"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolOutcome {
    /// The tool ran and returned its result.
    Ok,
    /// The tool ran and reported a failure.
    Failed,
    /// The call never ran: a permission was denied, or a rule of the interceptor, the sanitizer or
    /// the gateway refused it.
    Refused,
    /// The call was cut off, as when its turn was interrupted.
    Interrupted,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::EventError;
    use crate::event::tests::{EVENT, PERSON, read, round_trip, text};

    #[test]
    fn a_tool_class_is_written_as_a_role_lists_it() {
        for class in ["read", "write", "execute", "network", "browser", "delegate"] {
            let read: ToolClass = serde_json::from_str(&format!(r#""{class}""#)).unwrap();
            assert_eq!(read.to_string(), class);
        }
        let youtube: ToolClass = serde_json::from_str(r#""connector:youtube""#).unwrap();
        assert_eq!(youtube, ToolClass::Connector("youtube".parse().unwrap()));
        for wrong in [
            "Read",
            "connector:",
            "connector:You Tube",
            "connector",
            "shell",
        ] {
            assert!(ToolClass::try_from(wrong.to_owned()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_tool_call_is_written_with_its_tool_and_how_it_ended() {
        let called = r#"{"harness_id":null,"tool":"mcp__tracker__create_issue","class":"connector:tracker"}"#;
        round_trip(&text(EVENT, "tool.called", called, "null", Depth::Turn));
        for outcome in ["ok", "failed", "refused", "interrupted"] {
            let finished = format!(r#"{{"harness_id":null,"tool":"Bash","outcome":"{outcome}"}}"#);
            round_trip(&text(
                EVENT,
                "tool.finished",
                &finished,
                "null",
                Depth::Turn,
            ));
        }
        let by_someone = read(&text(EVENT, "tool.called", called, PERSON, Depth::Turn));
        assert_eq!(by_someone.unwrap_err(), EventError::Actor);
    }

    #[test]
    fn a_source_reports_the_size_and_the_duration_of_a_tool_call() {
        for data in [
            format!(
                r#"{{"about":"{EVENT}","on":{{"kind":"finished","result_size":2048,"duration":1500}}}}"#
            ),
            format!(
                r#"{{"about":"{EVENT}","on":{{"kind":"finished","result_size":null,"duration":null}}}}"#
            ),
        ] {
            round_trip(&text(EVENT, "tool.reported", &data, "null", Depth::Turn));
        }
        for data in [
            format!(
                r#"{{"about":"{EVENT}","on":{{"kind":"called","result_size":2048,"duration":null}}}}"#
            ),
            format!(r#"{{"about":"{EVENT}","result_size":2048,"duration":null}}"#),
        ] {
            assert!(matches!(
                read(&text(EVENT, "tool.reported", &data, "null", Depth::Turn)),
                Err(EventError::Data { .. })
            ));
        }
        let on_the_end = r#"{"harness_id":null,"tool":"Bash","outcome":"ok","result_size":2048}"#;
        assert!(matches!(
            read(&text(
                EVENT,
                "tool.finished",
                on_the_end,
                "null",
                Depth::Turn
            )),
            Err(EventError::Data { .. })
        ));
    }
}
