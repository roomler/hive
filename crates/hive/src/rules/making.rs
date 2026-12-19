//! The list in force, made from the build and the installation's file of rules.
//!
//! The registry reads `rules.toml` of the installation through its kind `rules`
//! (`crates/hive-registry/src/kinds/rules/`), and gives one definition for the file: the
//! settings of the built-in rules and the `[[rule]]` tables in the order of the file, which
//! [`super::file`] makes into [`Definitions`].
//!
//! The daemon makes the list at its start and after each scan of the registry that changed the
//! file ([`put_in_force`]). A list that is refused leaves the list before it in force, and the
//! refusal is said with the name of the rule: by `hive rules`, and in the problems of the daemon.
//! At the start there is no list before it, and the list in force fails closed instead: what the
//! rules of the refused file would decide is held and asked of the person, until a file makes a
//! list (`super::start`).
//! With no file, the list holds the sanitizer's rules of the build alone, and every point fails
//! open.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use hive_rules::contract::{ListError, Rule, SanitizerRules};
use hive_rules::list::Ordered;
use hive_rules::list::asker::Asker;
use hive_rules::list::defined::{Defined, DefinedError, Definition};

use super::order::{self, Handles, Settings};
use super::table::{self, Table};

/// What the registry gives of the installation's file of rules. No file gives the default: no
/// settings and no rule.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Definitions {
    /// The settings of the rules built into Hive.
    pub settings: Settings,
    /// The rules of the file, in its order.
    pub rules: Vec<Definition>,
}

/// Why a list was not made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Refused {
    /// A definition makes no rule.
    Definition(DefinedError),
    /// The list refused a rule.
    List(ListError),
}

impl fmt::Display for Refused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Definition(DefinedError::EmptyPattern(rule)) => write!(
                formatter,
                "the rule {} names an empty pattern of a tool: a pattern holds one character at least",
                rule.as_str()
            ),
            Self::Definition(DefinedError::EmptyText(rule)) => write!(
                formatter,
                "the rule {} names an empty text of the input: a text holds one character at least",
                rule.as_str()
            ),
            Self::Definition(DefinedError::TemplateAsCode(rule)) => write!(
                formatter,
                "the rule {} runs a template as code: a template runs a script or an agent",
                rule.as_str()
            ),
            Self::List(error) => write!(formatter, "{error}"),
        }
    }
}

/// The list in force of `definitions`, or why there is none.
pub fn make(
    sanitizer: SanitizerRules,
    definitions: &Definitions,
    handles: &Handles,
) -> Result<Ordered, Refused> {
    let built_in = order::built_in(&definitions.settings, handles);
    let mut file: Vec<Arc<dyn Rule>> = Vec::with_capacity(definitions.rules.len());
    for definition in &definitions.rules {
        let rule = Defined::new(definition.clone()).map_err(Refused::Definition)?;
        file.push(Arc::new(rule));
    }
    Ordered::of(sanitizer, built_in, file).map_err(Refused::List)
}

/// What [`put_in_force`] did with a list that it made.
#[derive(Debug)]
pub struct InForce {
    /// The table of the list now in force.
    pub table: Table,
    /// Whether its table was published in the home ([`table::publish`]). An error is a problem
    /// of the daemon to report: the file is then gone, and every point fails open for the shim.
    pub published: std::io::Result<()>,
}

/// Makes the list of `definitions` and puts it in force in `asker`, then publishes its table in
/// `home`. A list that is refused changes nothing: the list before it stays in force, and so does
/// its table.
pub fn put_in_force(
    asker: &Asker,
    home: &Path,
    sanitizer: SanitizerRules,
    definitions: &Definitions,
    handles: &Handles,
) -> Result<InForce, Refused> {
    let list = make(sanitizer, definitions, handles)?;
    let table = Table::of(&list, definitions);
    asker.replace(list);
    let published = table::publish(home, &table);
    Ok(InForce { table, published })
}

#[cfg(test)]
pub(in crate::rules) mod tests;
