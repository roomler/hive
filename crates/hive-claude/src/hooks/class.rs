//! The class of a tool, from the name that Claude Code gives it.
//!
//! The names are those of the page "Tools reference" of the documentation of Claude Code
//! (<https://code.claude.com/docs/en/tools-reference>), read on 2026-12-13. A tool of an MCP server
//! is named `mcp__<server>__<tool>`, and `PreToolUse` and `PermissionRequest` also name its server
//! in `mcp_server.name`: its class is the connector of that server, where the name of the server
//! is the name of a connector. A name that the table does not hold has no class, and the event
//! says so with `class: null`. Nothing is guessed.
//!
//! | Class | Tools |
//! |---|---|
//! | `read` | `Read`, `Glob`, `Grep`, `LSP`, `ListMcpResourcesTool`, `ReadMcpResourceTool` |
//! | `write` | `Edit`, `Write`, `NotebookEdit` |
//! | `execute` | `Bash`, `PowerShell`, `Monitor`, `REPL`, `TaskStop` |
//! | `network` | `WebFetch`, `WebSearch` |
//! | `delegate` | `Agent`, `Task`, `SendMessage`, `Workflow` |
//! | `connector:<server>` | `mcp__<server>__<tool>` |
//!
//! `Task` is the name that releases before `Agent` gave the tool that starts a sub-agent. The tools
//! that only talk to the person or keep the harness's own lists, such as `AskUserQuestion`,
//! `TodoWrite`, `TaskCreate` and `TaskUpdate`, have no class, on purpose: they reach nothing
//! outside the session that a policy guards. A class such as `write` would let a role that lacks
//! it, a reviewer's, take away its agent's own task list once roles are compiled into the
//! harness's deny rules, and a class of their own would be a new value of the class that
//! `tool.called` carries, for no policy that needs it. Their effect shows as the tasks that they
//! keep ([The task list](super#the-task-list)). Nor have `Skill`, which loads instructions, and
//! `ToolSearch`, which loads the schemas of tools.

use hive_core::event::tool::ToolClass;
use hive_core::plan::ConnectorName;

/// The tools of each class, by the harness's names.
pub const TABLE: &[(&str, ToolClassName)] = &[
    ("Read", ToolClassName::Read),
    ("Glob", ToolClassName::Read),
    ("Grep", ToolClassName::Read),
    ("LSP", ToolClassName::Read),
    ("ListMcpResourcesTool", ToolClassName::Read),
    ("ReadMcpResourceTool", ToolClassName::Read),
    ("Edit", ToolClassName::Write),
    ("Write", ToolClassName::Write),
    ("NotebookEdit", ToolClassName::Write),
    ("Bash", ToolClassName::Execute),
    ("PowerShell", ToolClassName::Execute),
    ("Monitor", ToolClassName::Execute),
    ("REPL", ToolClassName::Execute),
    ("TaskStop", ToolClassName::Execute),
    ("WebFetch", ToolClassName::Network),
    ("WebSearch", ToolClassName::Network),
    ("Agent", ToolClassName::Delegate),
    ("Task", ToolClassName::Delegate),
    ("SendMessage", ToolClassName::Delegate),
    ("Workflow", ToolClassName::Delegate),
];

/// A class with no data, so that the table is a constant.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolClassName {
    /// `read`.
    Read,
    /// `write`.
    Write,
    /// `execute`.
    Execute,
    /// `network`.
    Network,
    /// `delegate`.
    Delegate,
}

impl From<ToolClassName> for ToolClass {
    fn from(name: ToolClassName) -> Self {
        match name {
            ToolClassName::Read => Self::Read,
            ToolClassName::Write => Self::Write,
            ToolClassName::Execute => Self::Execute,
            ToolClassName::Network => Self::Network,
            ToolClassName::Delegate => Self::Delegate,
        }
    }
}

/// The class of a tool, by its name and the MCP server that the input names, or `None`.
///
/// A name of the table has its class whatever server the input names. Any other name is of the
/// connector of its server: the server that the input names where it names one, else the server
/// that the name `mcp__<server>__<tool>` holds. A server whose name is no name of a connector gives
/// no class, and so does a name of neither form.
pub fn class_of(tool: &str, server: Option<&str>) -> Option<ToolClass> {
    if let Some((_, class)) = TABLE.iter().find(|(name, _)| *name == tool) {
        return Some((*class).into());
    }
    let server = server.or_else(|| server_of(tool))?;
    server
        .parse::<ConnectorName>()
        .ok()
        .map(ToolClass::Connector)
}

/// The server that the name of a tool of MCP holds: the text between `mcp__` and the next `__`.
fn server_of(tool: &str) -> Option<&str> {
    let rest = tool.strip_prefix("mcp__")?;
    rest.split_once("__").map(|(server, _)| server)
}

#[cfg(test)]
mod tests {
    use hive_core::strategy::{config, reported_text};
    use proptest::prelude::*;

    use super::*;

    fn connector(name: &str) -> Option<ToolClass> {
        Some(ToolClass::Connector(name.parse().unwrap()))
    }

    #[test]
    fn an_mcp_tool_is_of_the_connector_of_its_server() {
        // The server that the input names decides, as `PreToolUse` and `PermissionRequest` name
        // it in `mcp_server.name`.
        assert_eq!(
            class_of("mcp__ledger__add_entry", Some("ledger")),
            connector("ledger")
        );
        assert_eq!(
            class_of("mcp__plugin_wiki_wiki__search", Some("wiki")),
            connector("wiki")
        );
        // Without it, the name of the tool says it.
        assert_eq!(
            class_of("mcp__ledger__add_entry", None),
            connector("ledger")
        );
        assert_eq!(
            class_of("mcp__wiki-pages__read", None),
            connector("wiki-pages")
        );
        // A server whose name is no name of a connector gives no class: nothing is guessed, and
        // the name of the tool does not stand in for a server that the input named.
        assert_eq!(class_of("mcp__ledger__add_entry", Some("Ledger Two")), None);
        assert_eq!(class_of("mcp__Ledger.Two__add_entry", None), None);
        assert_eq!(class_of("mcp____add_entry", None), None);
        assert_eq!(
            class_of("mcp__ledger", None),
            None,
            "no tool after the server"
        );
        assert_eq!(class_of("ledger__add_entry", None), None);
        // A name of the table keeps its class whatever server the input names.
        assert_eq!(class_of("Read", Some("ledger")), Some(ToolClass::Read));
    }

    /// A name of the table, a name of a tool of MCP over a server that may or may not be the name
    /// of a connector, or any text.
    fn a_name() -> impl Strategy<Value = String> {
        let table =
            proptest::sample::select(TABLE.iter().map(|(name, _)| *name).collect::<Vec<_>>());
        prop_oneof![
            table.prop_map(str::to_owned),
            ("[a-z][a-z0-9_-]{0,70}|[A-Za-z .]{1,8}", "[a-z_]{0,12}")
                .prop_map(|(server, tool)| format!("mcp__{server}__{tool}")),
            reported_text(),
        ]
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn any_name_gives_a_class_or_none(
            tool in a_name(),
            server in proptest::option::of(prop_oneof!["[a-z][a-z0-9_-]{0,70}", reported_text()]),
        ) {
            let class = class_of(&tool, server.as_deref());
            prop_assert_eq!(&class, &class_of(&tool, server.as_deref()), "one name, one class");
            if let Some((_, named)) = TABLE.iter().find(|(name, _)| **name == tool) {
                prop_assert_eq!(class, Some(ToolClass::from(*named)));
            } else if let Some(ToolClass::Connector(name)) = &class {
                // A connector is named by the text of its server, never by a guess.
                let from = server.as_deref().or_else(|| server_of(&tool));
                prop_assert_eq!(Some(name.as_str()), from);
            } else {
                prop_assert_eq!(&class, &None, "only the table and the servers give a class");
                let from = server.as_deref().or_else(|| server_of(&tool));
                prop_assert!(from.is_none_or(|server| server.parse::<ConnectorName>().is_err()));
            }
        }
    }

    /// The tools that the recordings of releases 2.1.332 and 2.1.346 call, but for those of MCP.
    #[test]
    fn each_tool_of_the_recording_has_its_class() {
        assert_eq!(class_of("Read", None), Some(ToolClass::Read));
        assert_eq!(class_of("PowerShell", None), Some(ToolClass::Execute));
        assert_eq!(class_of("Agent", None), Some(ToolClass::Delegate));
        assert_eq!(class_of("Glob", None), Some(ToolClass::Read));
        assert_eq!(class_of("Bash", None), Some(ToolClass::Execute));
        assert_eq!(class_of("Write", None), Some(ToolClass::Write));
        assert_eq!(class_of("Grep", None), Some(ToolClass::Read));
    }

    #[test]
    fn a_tool_the_table_does_not_hold_has_no_class() {
        assert_eq!(class_of("AskUserQuestion", None), None);
        assert_eq!(class_of("SomethingNew", None), None);
        // `Skill` loads instructions and `ToolSearch` the schemas of tools: no class says either,
        // though both are in the recording.
        assert_eq!(class_of("Skill", None), None);
        assert_eq!(class_of("ToolSearch", None), None);
    }
}
