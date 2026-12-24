//! The person's list of the tools that Hive replaces on their node: the file [`FILE`] in the home.
//!
//! ```toml
//! [handoff_guard]
//! programs = ["example-guard.mjs"]
//!
//! [status_line]
//! programs = ["example/status.py"]
//! plugins = ["example-status@example-market"]
//! ```
//!
//! Each table is a tool of [`Tool`], by its key. `programs` names the programs and scripts that its
//! hooks run: a file name, or the end of a path, whole folders and with `/` or `\`. `plugins` names
//! its plugins as `enabledPlugins` of the settings does, with the market after the `@`. A name that would tell more than one tool,
//! such as that of an interpreter or of Hive, is refused, and so is a table without a name: a list
//! that is refused tells nothing.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;

use serde::Deserialize;

use super::runs::tells_nothing;
use super::tools::Tool;

/// The name of the file in the home.
pub const FILE: &str = "old-tools.toml";

/// The most bytes of the file.
pub const MOST: u64 = 64 * 1024;

/// Why the file gives no list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unread(pub String);

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The tables of the file.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Tables {
    status_line: Option<Names>,
    handoff_guard: Option<Names>,
    idle_handoff: Option<Names>,
    account_switch: Option<Names>,
    session_restore: Option<Names>,
    relay: Option<Names>,
    coordinator: Option<Names>,
}

/// One table.
#[derive(Clone, PartialEq, Eq, Default, Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Names {
    programs: Vec<String>,
    plugins: Vec<String>,
}

/// The list: the names of each tool that it holds, in the order of [`Tool::ALL`].
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct List(Vec<(Tool, Names)>);

impl List {
    /// The tools that the list names.
    pub fn tools(&self) -> impl Iterator<Item = Tool> + '_ {
        self.0.iter().map(|(tool, _)| *tool)
    }

    /// Each program with its tool.
    pub fn programs(&self) -> impl Iterator<Item = (Tool, &str)> {
        self.0.iter().flat_map(|(tool, names)| {
            names
                .programs
                .iter()
                .map(move |name| (*tool, name.as_str()))
        })
    }

    /// Each plugin with its tool.
    pub fn plugins(&self) -> impl Iterator<Item = (Tool, &str)> {
        self.0
            .iter()
            .flat_map(|(tool, names)| names.plugins.iter().map(move |name| (*tool, name.as_str())))
    }

    /// Reads the text of the file.
    pub fn of(text: &str) -> Result<Self, Unread> {
        let tables: Tables = toml::from_str(text).map_err(|error| {
            let at = error.span().map_or(1, |span| {
                1 + text[..span.start.min(text.len())].matches('\n').count()
            });
            Unread(format!("line {at}: {}", error.message().replace('\n', " ")))
        })?;
        let mut list = Vec::new();
        for tool in Tool::ALL {
            let names = match tool {
                Tool::StatusLine => &tables.status_line,
                Tool::HandoffGuard => &tables.handoff_guard,
                Tool::IdleHandoff => &tables.idle_handoff,
                Tool::AccountSwitch => &tables.account_switch,
                Tool::SessionRestore => &tables.session_restore,
                Tool::Relay => &tables.relay,
                Tool::Coordinator => &tables.coordinator,
            };
            let Some(names) = names.clone() else { continue };
            let key = tool.key();
            if names.programs.is_empty() && names.plugins.is_empty() {
                return Err(Unread(format!("[{key}] names no program and no plugin")));
            }
            for name in &names.programs {
                if let Some(why) = tells_nothing(name) {
                    return Err(Unread(format!("[{key}] names the program {name:?}, {why}")));
                }
            }
            let is_whole = |name: &str| {
                name.split_once('@')
                    .is_some_and(|(plugin, market)| !plugin.is_empty() && !market.is_empty())
            };
            if let Some(name) = names.plugins.iter().find(|name| !is_whole(name)) {
                return Err(Unread(format!(
                    "[{key}] names the plugin {name:?}, which is no <plugin>@<market>, as enabledPlugins has it"
                )));
            }
            list.push((tool, names));
        }
        Ok(Self(list))
    }
}

/// Reads the list: `None` where the file is not there.
pub fn read(file: &Path) -> Result<Option<List>, Unread> {
    match fs::metadata(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Unread(error.to_string())),
        Ok(metadata) if metadata.len() > MOST => {
            return Err(Unread(format!("it holds more than {MOST} bytes")));
        }
        Ok(_) => {}
    }
    let text = fs::read_to_string(file).map_err(|error| Unread(error.to_string()))?;
    List::of(&text).map(Some)
}
