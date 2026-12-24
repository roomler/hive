//! The installation's file of rules, `rules.toml` in the home, as the registry reads it through
//! its kind `rules`, made into the [`Definitions`] of the list.
//!
//! The registry holds what one file can hold, each problem at its line, with its own copy of the
//! names of the points and of how long each waits. Here each point is taken by the rules' own name
//! of it ([`points::of_stored`]), and a test holds the two copies equal
//! (`the_registry_knows_the_points_as_the_rules_do`).
//!
//! The reading fails closed: a file that is there and does not load, a home whose folder could not
//! be listed, and a point that the rules do not know each give no definitions, and so no list. The
//! list before it then stays in force (`super::making::put_in_force`), and `hive rules` says why.
//! Only a home without the file gives the default: no setting and no rule.

use std::fmt;
use std::path::Path;

use hive_core::name::RuleName;
use hive_registry::file::{FilePath, Files, Root};
use hive_registry::kinds::rules::{self as kind, RuleDefinition, RulesDefinition, RulesKind};
use hive_registry::problem::{Code, Problem};
use hive_registry::registry::{Origin, Snapshot, load};
use hive_rules::contract::{Typed, Unreachable};
use hive_rules::guard::GuardSettings;
use hive_rules::list::defined::{Act, Definition, When};
use hive_rules::points;

use super::making::Definitions;
use super::order::Settings;

/// The name of the file in the home.
pub const FILE: &str = "rules.toml";

/// Why the file of rules gives no definitions.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unread {
    /// The file does not load: its problems, as `hive check` says them.
    Problems(Vec<Problem>),
    /// A rule names a point that the registry knows and the rules do not.
    UnknownPoint(RuleName),
}

impl fmt::Display for Unread {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Problems(problems) => {
                write!(formatter, "the file of rules does not load")?;
                for problem in problems {
                    write!(formatter, "\n{problem}")?;
                }
                Ok(())
            }
            Self::UnknownPoint(rule) => write!(
                formatter,
                "the rule {} names a point that the rules of this build do not know",
                rule.as_str()
            ),
        }
    }
}

/// The definitions of the file of the home `home`, read through `files`.
pub fn read(home: &Path, files: &dyn Files) -> Result<Definitions, Unread> {
    let snapshot = load(
        &hive_registry::kinds::every(),
        &[Root::Home(home.to_owned())],
        files,
    );
    of_snapshot(&snapshot, home)
}

/// The definitions of the file of the home `home` in a snapshot of the registry. A file that
/// loaded once and no longer loads keeps its last definition in the daemon's snapshot, and so its
/// last list: this then gives those definitions and says nothing of the refusal, which the daemon
/// takes from the problems of the snapshot ([`Snapshot::problems`]) to say it.
pub fn of_snapshot(snapshot: &Snapshot, home: &Path) -> Result<Definitions, Unread> {
    let origin = Origin::Root(Root::Home(home.to_owned()));
    let path = FilePath::new(FILE).unwrap_or_else(|| unreachable!("{FILE} is a path"));
    if let Some(loaded) = snapshot.find::<RulesKind>(&origin, &path) {
        return definitions(&loaded.definition);
    }
    let shown = snapshot.shown(&origin, &path);
    let folder = home.display().to_string();
    let against: Vec<Problem> = snapshot
        .problems()
        .iter()
        .filter(|problem| {
            Some(problem.file.as_str()) == shown
                || (problem.file == folder && problem.code == Code::Unreadable)
        })
        .cloned()
        .collect();
    if shown.is_some() || !against.is_empty() {
        return Err(Unread::Problems(against));
    }
    Ok(Definitions::default())
}

/// The definitions of what the registry made of the file.
pub fn definitions(definition: &RulesDefinition) -> Result<Definitions, Unread> {
    let rules = definition
        .rules
        .iter()
        .map(definition_of)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Definitions {
        settings: Settings {
            cache_guard: definition
                .cache_guard
                .map(|guard| GuardSettings { large: guard.large }),
            router: definition.router.map(|router| router.level),
        },
        rules,
    })
}

/// The definition of one rule.
fn definition_of(rule: &RuleDefinition) -> Result<Definition, Unread> {
    let at = rule
        .at
        .iter()
        .map(points::of_stored)
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| Unread::UnknownPoint(rule.name.clone()))?;
    let act = match &rule.act {
        kind::Act::Allow => Act::Allow,
        kind::Act::Deny { reason } => Act::Deny {
            reason: reason.clone(),
        },
        kind::Act::Hold { reason } => Act::Hold {
            reason: reason.clone(),
        },
        kind::Act::AddContext { text } => Act::AddContext { text: text.clone() },
        kind::Act::Template {
            template,
            runs,
            limit,
        } => Act::Template {
            template: template.clone(),
            runs: match runs {
                kind::Runs::Script => hive_rules::contract::Runner::Script,
                kind::Runs::Agent => hive_rules::contract::Runner::Agent,
            },
            limit: *limit,
        },
    };
    Ok(Definition {
        name: rule.name.clone(),
        at,
        when: When {
            harness: rule.when.harness.clone(),
            typed: rule.when.typed.map(|typed| match typed {
                kind::Typed::Person => Typed::Person,
                kind::Typed::Nobody => Typed::Nobody,
            }),
            tool: rule.when.tool.clone(),
            class: rule.when.class.clone(),
            input: rule.when.input.clone(),
        },
        act,
        unreachable: match rule.unreachable {
            kind::Unreachable::Open => Unreachable::Open,
            kind::Unreachable::Closed => Unreachable::Closed,
        },
        reports: rule.reports,
    })
}

#[cfg(test)]
mod tests;
