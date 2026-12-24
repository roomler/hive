//! Rendering Hive's definitions into what Claude Code reads: a role into an agent definition, a
//! brief into the first prompt, and the connectors of a launch into its MCP configuration.
//!
//! What is rendered for a session reaches it by a flag of the launch or by its standard input:
//! a role as the JSON text of `--agents` (T38), the brief as the first prompt of the stream, and
//! the connectors as a file in the session's own folder under the home of the daemon, which
//! `--mcp-config` names. Nothing is written into the person's profile or workspace, so a session
//! that the person starts by hand sees nothing of it.
//!
//! The model and the effort of a session are set in one place, the flags `--model` and `--effort`
//! of the placement ([`crate::launch::dials`]). A role run with `--agent` would take the model and
//! the effort of its agent definition in place of them, as the vendor's page of subagents says:
//! the definition's `model` ranks above the session's, and its `effort` "overrides the session
//! effort level". So the definition that a launch renders names the model `inherit`, the
//! session's own, which also ranks above a model that the environment names for subagents, and no
//! effort, so that the session's applies. The role's tier is resolved into the placement before
//! the launch, and the rendered role carries no second copy of it.
//!
//! An agent definition can carry more than a role of Hive needs, and a session run as the agent
//! takes it: its own hooks, MCP servers, mode of permissions and first prompt. A launch renders
//! none of them. The connectors come by the launch's own flag, from the person's definitions, and
//! the brief by the stream, under the id that Hive gave it.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use hive_adapter::Launch;
use hive_core::name::RoleName;
use serde_json::{Map, Value, json};

use crate::launch::env::make_own_folder;

/// A role as a launch renders it: what the registry holds of it (B11). Its tier is the
/// placement's, which sets the model and the effort of the session in one place.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoleDefinition {
    /// The name of the role, which is the name of the agent definition.
    pub name: RoleName,
    /// What the role is for, in one line.
    pub description: String,
    /// The body of the role: its prompt, which has passed the door `composed`.
    pub body: String,
    /// The tools of the role, by the harness's names of the tool classes it lists, or `None` for
    /// the harness's own set. A list narrows.
    pub tools: Option<Vec<String>>,
}

/// The model that the agent definition of a launch names: the session's own, which `--model`
/// sets.
pub const INHERIT: &str = "inherit";

/// The agent definitions of a launch, as `--agents` reads them: the JSON text of an object that
/// holds the role of the launch under its name, and nothing else. The role's definition names its
/// description, its prompt, the model [`INHERIT`] and its tools where it lists them, and no
/// effort, no hook, no MCP server, no mode of permissions and no first prompt.
pub fn agents(role: &RoleDefinition) -> String {
    let mut definition = json!({
        "description": role.description,
        "prompt": role.body,
        "model": INHERIT,
    });
    if let Some(tools) = &role.tools {
        definition["tools"] = json!(tools);
    }
    let mut agents = Map::new();
    agents.insert(role.name.as_str().to_owned(), definition);
    Value::Object(agents).to_string()
}

/// The first prompt of a session: its brief, as one user message of the stream of input, under
/// the id that Hive gave the prompt where it gave one, or `None` where the brief is empty and the
/// session waits for its first prompt.
pub fn first_prompt(launch: &Launch) -> Option<String> {
    (!launch.brief.is_empty()).then(|| crate::steer::prompt(&launch.brief, launch.prompt.as_ref()))
}

/// The folder in the session's own folder that holds the MCP configuration of its connectors, for
/// its user alone.
pub fn connectors_folder(folder: &Path) -> PathBuf {
    folder.join("connectors")
}

/// The file of the MCP configuration of a session's connectors, which `--mcp-config` names.
pub fn connectors_file(folder: &Path) -> PathBuf {
    connectors_folder(folder).join("mcp.json")
}

/// Whether a text is the MCP configuration that `--mcp-config` reads: a JSON object whose
/// `mcpServers` is an object.
pub fn is_mcp_config(config: &str) -> bool {
    serde_json::from_str::<Value>(config)
        .ok()
        .and_then(|config| config.get("mcpServers").map(Value::is_object))
        .unwrap_or(false)
}

/// Writes the MCP configuration of a session's connectors into its file, in a folder made for its
/// user alone, and on the systems that have file modes as a file for its user alone. The
/// configuration of a session is written whole at each start, so that a resume runs with the one
/// that its definitions give now, and the tool set stays as it is within the process.
pub fn write_connectors(folder: &Path, config: &str) -> io::Result<PathBuf> {
    make_own_folder(&connectors_folder(folder))?;
    let file = connectors_file(folder);
    write_own(&file, config)?;
    Ok(file)
}

/// Writes a file of a session whole, on the systems that have file modes as a file for its user
/// alone. On Windows it has the rights that its folder hands down, which a folder of a session gives
/// its user alone ([`make_own_folder`]).
pub fn write_own(file: &Path, text: &str) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut written = options.open(file)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        written.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    written.write_all(text.as_bytes())?;
    written.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A role named `reviewer`, with or without a list of tools.
    fn reviewer(tools: Option<Vec<String>>) -> RoleDefinition {
        RoleDefinition {
            name: "reviewer".parse().unwrap(),
            description: "Reviews a change".into(),
            body: "Review the diff.".into(),
            tools,
        }
    }

    #[test]
    fn a_role_names_the_session_s_model_and_no_effort_hook_server_mode_or_prompt() {
        for tools in [None, Some(vec!["Read".to_owned(), "Grep".to_owned()])] {
            let rendered: Value = serde_json::from_str(&agents(&reviewer(tools.clone()))).unwrap();
            let object = rendered.as_object().unwrap();
            assert_eq!(object.keys().collect::<Vec<_>>(), ["reviewer"]);
            let definition = object["reviewer"].as_object().unwrap();
            let mut keys: Vec<&str> = definition.keys().map(String::as_str).collect();
            keys.sort_unstable();
            let mut expected = vec!["description", "model", "prompt"];
            if tools.is_some() {
                expected.push("tools");
            }
            assert_eq!(
                keys, expected,
                "the agent definition carries what the role does not: look at agents in crates/hive-claude/src/render/mod.rs"
            );
            assert_eq!(
                definition["model"], "inherit",
                "the model of the session is set in one place, by --model, and the role inherits it"
            );
            assert_eq!(definition["prompt"], "Review the diff.");
            if let Some(tools) = &tools {
                assert_eq!(definition["tools"], json!(tools));
            }
        }
    }

    #[test]
    fn an_mcp_configuration_is_an_object_of_servers() {
        assert!(is_mcp_config(r#"{"mcpServers":{}}"#));
        assert!(is_mcp_config(
            r#"{"mcpServers":{"tickets":{"command":"tickets-server"}}}"#
        ));
        for not in [
            "",
            "{}",
            "[]",
            "not json",
            r#"{"mcpServers":[]}"#,
            r#"{"mcpServers":"tickets"}"#,
        ] {
            assert!(!is_mcp_config(not), "{not:?}");
        }
    }
}
