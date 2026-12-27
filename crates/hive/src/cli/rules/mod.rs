//! `hive rules`: the list of rules, in the order in which it is asked.
//!
//! The command makes the list from the build and the installation's file of rules, as the daemon
//! makes it (`crate::rules::file` and `crate::rules::making`), and prints it: one line for each
//! rule, in order, with where it comes from, its points, what it runs, what it does when it cannot
//! be asked and where it is answered, and whether it only reports; then each point that fails
//! closed, with the rule that makes it. The line of the router's rule says its level too, and for
//! which sessions it holds. The command needs no daemon. It then reads the table that the daemon published
//! (`crate::rules::table`) and says whether the daemon holds this list, another, or none.
//!
//! Whether the daemon takes the person's answers to the items of the inbox is a setting of the
//! daemon and no line of the file, and it switches on the rule that keeps those answers with the
//! person. The command knows it from the same table: the rule is in the list that it makes where
//! it is in the list that the daemon published. So are the rules of the sanitizer, which a daemon that
//! has none of what they ask does not hold.
//!
//! A file that makes no list is said on the standard error, with the line of each problem of the
//! file or with the rule that the list refused, and then the list in force: the version of the
//! list that the daemon holds, which stays in force, or that no daemon has published one. Nothing
//! is printed on the standard output, and the command ends with the code 1. It takes no words.

use std::io::{self, Write};
use std::path::Path;
use std::sync::Arc;

use hive_core::event::placement::Level;
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_registry::file::{Disk, Files};
use hive_rules::contract::{Ask, SanitizerRules};
use hive_rules::guard::{CacheClocks, CacheNow, answers};
use hive_rules::list::Origin;
use hive_rules::points;
use hive_rules::sanitizer::denied::Judged;
use hive_rules::sanitizer::rules::{Guards, Look, Seen};

use super::code::Code;
use super::words::{Call, Command, Kind, Run};
use crate::enforce::{self, NoSpawns};
use crate::rules::order::Handles;
use crate::rules::table::{self, Row, Table};
use crate::rules::{file, making};

/// The command.
pub const COMMAND: Command = Command {
    name: "rules",
    phase: 1,
    block: "B28",
    kind: Kind::Local,
    about: "The interceptor's rules, in the order in which they are asked.",
    words: &[],
    clashes: &[],
    subcommands: &[],
    run: Run::Parsed(parsed),
};

/// What the command printed of the daemon's list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum InForce {
    /// The daemon holds the list that the files make.
    Same,
    /// The daemon holds another list, of this version.
    Other(String),
    /// No daemon has published a list that reads.
    None,
}

/// The caches of no session. The command asks no rule, so the guard reads none.
struct NoCaches;

impl CacheClocks for NoCaches {
    fn at(&self, _: SessionId, _: Timestamp) -> Option<CacheNow> {
        None
    }
}

/// The rules of the sanitizer ask it nothing, since the command asks no rule.
struct NoGuards;

impl Guards for NoGuards {
    fn look(&self, ask: &Ask) -> Look {
        Look {
            seen: Arc::new(Seen::nobody(&ask.subject)),
            open: false,
            shows: Judged::Nobody,
        }
    }
}

/// `hive rules` from the parser.
fn parsed(call: &mut Call<'_, '_>) -> Code {
    let mut text = Vec::new();
    let code = run(call.home, &Disk, &mut text, call.errors);
    match call.out.text(&String::from_utf8_lossy(&text)) {
        Ok(()) => code,
        Err(gone) if code == Code::Done => gone.code(),
        Err(_) => code,
    }
}

/// Runs `hive rules` in the home `home`, reading its files through `files`.
pub fn run(home: &Path, files: &dyn Files, output: &mut dyn Write, errors: &mut dyn Write) -> Code {
    let published = table::read(home);
    let made = file::read(home, files)
        .map_err(|unread| unread.to_string())
        .and_then(|definitions| {
            let handles = Handles {
                caches: Arc::new(NoCaches),
                profiles: Arc::new(making::HomeProfiles(home.to_owned())),
                takes_answers: published.as_ref().is_some_and(takes_answers),
                spawns: Arc::new(NoSpawns),
                // The list is shown, and asked nothing.
                records: None,
            };
            let sanitizer = if published.as_ref().is_some_and(holds_the_sanitizer) {
                SanitizerRules::asking(&(Arc::new(NoGuards) as Arc<dyn Guards>))
            } else {
                SanitizerRules::of_this_build()
            };
            making::make(sanitizer, &definitions, &handles)
                .map(|list| (Table::of(&list, &definitions), definitions.settings.router))
                .map_err(|refused| refused.to_string())
        });
    let (table, router) = match made {
        Ok(made) => made,
        Err(said) => {
            let _ = writeln!(errors, "hive rules: no list: {said}");
            let _ = match published {
                Some(held) => writeln!(
                    errors,
                    "hive rules: the daemon holds the list of the version {}, which stays in force.",
                    held.version
                ),
                None => writeln!(
                    errors,
                    "hive rules: no daemon has published a list: where none answers, every point lets everything pass."
                ),
            };
            return Code::Failed;
        }
    };
    let in_force = match published {
        Some(held) if held.version == table.version => InForce::Same,
        Some(held) => InForce::Other(held.version),
        None => InForce::None,
    };
    match print(&table, router, &in_force, output) {
        Ok(()) => Code::Done,
        Err(_) => Code::Failed,
    }
}

/// Whether the daemon that published this table takes the person's answers to the items of the
/// inbox (the module doc).
fn takes_answers(published: &Table) -> bool {
    published
        .rules
        .iter()
        .any(|row| row.from == Origin::BuiltIn && row.name.as_str() == answers::NAME)
}

/// Whether the daemon that published this table holds the rules of the sanitizer.
fn holds_the_sanitizer(published: &Table) -> bool {
    (published.rules.iter()).any(|row| row.from == Origin::Sanitizer)
}

/// Writes the lines of a list, whose router works at the level `router` where the file says one.
pub fn print(
    table: &Table,
    router: Option<Level>,
    in_force: &InForce,
    output: &mut dyn Write,
) -> io::Result<()> {
    if table.rules.is_empty() {
        writeln!(output, "No rule: every point lets everything pass.")?;
    } else {
        writeln!(output, "The rules, in the order in which they are asked:")?;
        for (index, row) in table.rules.iter().enumerate() {
            let level = level_of(row, router);
            writeln!(output, "{:>4}. {}{level}", index + 1, line(row))?;
        }
    }
    for (closed, lost) in [(&table.closed_node, "node"), (&table.closed_home, "home")] {
        if closed.is_empty() {
            writeln!(
                output,
                "Where the {lost} cannot be reached, every point lets everything pass."
            )?;
        } else {
            writeln!(
                output,
                "Where the {lost} cannot be reached, these points refuse:"
            )?;
            for (point, rule) in closed {
                writeln!(
                    output,
                    "      {} by {}",
                    points::name(*point),
                    rule.as_str()
                )?;
            }
        }
    }
    match in_force {
        InForce::Same => writeln!(output, "The daemon holds this list."),
        InForce::Other(version) => writeln!(
            output,
            "The daemon holds another list, of the version {version}: it takes this one at its next scan of the file, or refuses it."
        ),
        InForce::None => writeln!(
            output,
            "No daemon has published a list: where none answers, every point lets everything pass."
        ),
    }
}

/// What the line of the router's rule says beside the rest: its level, and for which sessions it holds.
/// Nothing for every other rule.
fn level_of(row: &Row, router: Option<Level>) -> String {
    let level = match router {
        Some(level) if row.from == Origin::BuiltIn && row.name.as_str() == enforce::NAME => level,
        _ => return String::new(),
    };
    let level = match level {
        Level::Shadow => "shadow",
        Level::Advise => "advise",
        Level::Enforce => "enforce, which closes the calls that start workers and no other",
    };
    format!(
        "  level {level}, for the sessions that Hive launches and for their workers, and for no other"
    )
}

/// The line of one rule.
pub fn line(row: &Row) -> String {
    let at: Vec<&str> = row.at.iter().map(|point| points::name(*point)).collect();
    let mut line = format!(
        "{}  from {}  at {}  runs {}  fails {}  answered on the {}",
        row.name.as_str(),
        table::from_word(&row.from),
        at.join(","),
        table::runs_word(row.runs),
        table::unreachable_word(row.unreachable),
        table::answered_word(row.answered),
    );
    if row.reports {
        line.push_str("  reports only");
    }
    line
}

#[cfg(test)]
mod tests;
