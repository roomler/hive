//! Rendering Hive's definitions into what Claude Code reads: a role into an agent definition.
//!
//! What is rendered for a session reaches it by a flag of the launch: a role as the JSON text of
//! `--agents` (T38). Nothing is written into the person's profile or workspace, so a session that
//! the person starts by hand sees nothing of it.

use hive_core::name::RoleName;
use hive_core::placement::DialSetting;
use serde_json::{Map, Value, json};

/// A role as a launch renders it: what the registry holds of it (B11), with the model and the effort
/// that its tier resolved to on this harness.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RoleDefinition {
    /// The name of the role, which is the name of the agent definition.
    pub name: RoleName,
    /// What the role is for, in one line.
    pub description: String,
    /// The body of the role: its prompt, which has passed the door `composed`.
    pub body: String,
    /// The model that the role's tier resolved to, where it names one.
    pub model: Option<DialSetting>,
    /// The effort that the role's tier resolved to, where the model has one.
    pub effort: Option<DialSetting>,
    /// The tools of the role, by the harness's names of the tool classes it lists, or `None` for
    /// the harness's own set. A list narrows.
    pub tools: Option<Vec<String>>,
}

/// The agent definitions of a launch, as `--agents` reads them: the JSON text of an object that
/// holds the role of the launch under its name, and nothing else.
pub fn agents(role: &RoleDefinition) -> String {
    let mut definition = json!({
        "description": role.description,
        "prompt": role.body,
    });
    if let Some(model) = &role.model {
        definition["model"] = json!(model.reported());
    }
    if let Some(effort) = &role.effort {
        definition["effort"] = json!(effort.reported());
    }
    if let Some(tools) = &role.tools {
        definition["tools"] = json!(tools);
    }
    let mut agents = Map::new();
    agents.insert(role.name.as_str().to_owned(), definition);
    Value::Object(agents).to_string()
}
