//! The list in force at the start of the daemon, where the installation's file of rules may be
//! refused (B28, T74).
//!
//! The daemon makes the list of the file at its start, as after each scan that changed the file
//! ([`put_in_force`]). After a scan, a refused file leaves the list before it in force. At the
//! start there is no list before it, and a list that failed open would let pass what the rules of
//! the file decide. So a start whose file is refused fails closed:
//!
//! - The list in force holds the sanitizer's rules of the build and one rule built into Hive,
//!   [`HELD`], which holds every ask at the points where the rules of the file stand, with a reason
//!   that says why. A hold asks the person: at the call of a tool the harness asks the person, at a
//!   permission it asks as it would without Hive, and a prompt is held. Where the file does not
//!   load, or names a point that the rules do not know, its points are not known, and the rule
//!   stands on every point.
//! - It never stands at the end of a turn or of a worker ([`Point::AgentSaysDone`],
//!   [`Point::WorkerStopped`]). A refusal is all that Claude Code lets such a point take, and there
//!   it makes the agent work on, at every end until the file is mended, rather than ask anyone.
//! - It fails closed where it cannot be asked, so the table that the daemon publishes closes its
//!   points for the shim as well ([`super::fallback`]).
//! - The rules built into Hive whose settings are in the refused file stay off. Those that are on
//!   whatever the file says ([`order::whatever_the_file_says`]) stand before the rule [`HELD`], so
//!   what they refuse is refused, and not asked of the person.
//! - The daemon says so: [`Started::said`] is the problem that it reports, and `hive rules` prints
//!   the rule in the list in force.
//!
//! The first scan after it whose file makes a list puts that list in force, and the rule is gone
//! with the list that held it. A scan whose file is refused again leaves it in force.

use std::fmt;
use std::io;
use std::path::Path;
use std::sync::Arc;

use hive_core::name::RuleName;
use hive_rules::contract::{
    Action, Answered, Ask, Point, Rule, Runner, SanitizerRules, Unreachable, Verdict,
};
use hive_rules::list::Ordered;
use hive_rules::list::asker::Asker;

use super::making::{Definitions, InForce, put_in_force};
use super::order::{self, Handles};
use super::table::{self, Table};

/// The name of the rule that holds what a refused file would decide, at a start with no list
/// before it.
pub const HELD: &str = "refused-file";

/// The reason that the rule [`HELD`] gives with each hold, which the person is shown.
pub const HELD_REASON: &str = "Hive's file of rules is refused, and no list of rules was in force before it, so what its rules would decide is asked of you until the file makes a list: hive rules says why";

/// The points at which the rule [`HELD`] never stands: a refusal there makes the agent work on.
pub const ENDS: [Point; 2] = [Point::AgentSaysDone, Point::WorkerStopped];

/// What the start put in force.
#[derive(Debug)]
pub enum Started {
    /// The file made a list, which is in force.
    Made(InForce),
    /// The file was refused, and the list that holds what it would decide is in force.
    Held {
        /// Why the file was refused, as the making or the reading of the file says it.
        why: String,
        /// The points at which the rule [`HELD`] stands, in the order of the points.
        points: Vec<Point>,
        /// The table of the list in force.
        table: Table,
        /// Whether its table was published in the home.
        published: io::Result<()>,
    },
}

impl Started {
    /// What the daemon says of its start, as a problem: `None` where the file made a list.
    pub fn said(&self) -> Option<String> {
        let Self::Held { why, points, .. } = self else {
            return None;
        };
        let at = if points.is_empty() {
            "no point".to_owned()
        } else {
            points
                .iter()
                .map(|point| hive_rules::points::name(*point))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let ends = ENDS
            .iter()
            .map(|point| hive_rules::points::name(*point))
            .collect::<Vec<_>>()
            .join(" and ");
        Some(format!(
            "the file of rules is refused at the start of the daemon, and no list of rules was in force before it, so what its rules would decide is held and asked of the person until a good list is in force, at {at}; at {ends}, where a hook can only refuse, its rules pass: {why}"
        ))
    }
}

/// Makes the list in force at the start of the daemon from the file as the registry read it,
/// `read`, starts the asker with it and publishes its table in `home` (the module doc).
///
/// # Errors
///
/// Where the thread of the asker does not start.
pub fn start<E: fmt::Display>(
    home: &Path,
    sanitizer: SanitizerRules,
    read: Result<Definitions, E>,
    handles: &Handles,
) -> io::Result<(Asker, Started)> {
    let points = match &read {
        Ok(definitions) => points_of(definitions, handles),
        Err(_) => every(),
    };
    let asker = Asker::start(held(sanitizer.clone(), &points, handles)?)?;
    let why = match read {
        Ok(definitions) => match put_in_force(&asker, home, sanitizer, &definitions, handles) {
            Ok(in_force) => return Ok((asker, Started::Made(in_force))),
            Err(refused) => refused.to_string(),
        },
        Err(unread) => unread.to_string(),
    };
    let table = Table::of(&asker.in_force(), &Definitions::default());
    let published = table::publish(home, &table);
    Ok((
        asker,
        Started::Held {
            why,
            points,
            table,
            published,
        },
    ))
}

/// The list that holds what a refused file would decide at `points`: the sanitizer's rules, the
/// rules built into Hive that are on whatever the file says, where there is a point the rule
/// [`HELD`], and the rule at the end of every list ([`order::at_the_end`]).
///
/// # Errors
///
/// Where the list refuses the rule, which this build never does.
pub fn held(sanitizer: SanitizerRules, points: &[Point], handles: &Handles) -> io::Result<Ordered> {
    let mut built_in = order::whatever_the_file_says(handles);
    if !points.is_empty() {
        built_in.push(Arc::new(Held::at(points)));
    }
    let last = order::at_the_end(&[&built_in], handles);
    Ordered::ending(sanitizer, built_in, Vec::new(), last)
        .map_err(|error| io::Error::other(error.to_string()))
}

/// The points at which the rules of `definitions` would decide, the rules built into Hive that its
/// settings switch on among them, but the ends, in the order of the points. A rule that is on
/// whatever the file says decides for itself, so its points are none of these.
fn points_of(definitions: &Definitions, handles: &Handles) -> Vec<Point> {
    let built_in = order::by_the_file(&definitions.settings, handles);
    let stood: Vec<Point> = built_in
        .iter()
        .flat_map(|rule| rule.points().iter().copied())
        .chain(
            definitions
                .rules
                .iter()
                .flat_map(|rule| rule.at.iter().copied()),
        )
        .collect();
    Point::ALL
        .iter()
        .copied()
        .filter(|point| stood.contains(point) && !ENDS.contains(point))
        .collect()
}

/// Every point but the ends.
fn every() -> Vec<Point> {
    Point::ALL
        .iter()
        .copied()
        .filter(|point| !ENDS.contains(point))
        .collect()
}

/// The rule [`HELD`]: code that holds every ask at its points, and fails closed.
struct Held {
    name: RuleName,
    points: Vec<Point>,
}

impl Held {
    fn at(points: &[Point]) -> Self {
        Self {
            name: HELD
                .parse()
                .unwrap_or_else(|error| unreachable!("{HELD} is a name of a rule: {error:?}")),
            points: points.to_vec(),
        }
    }
}

impl Rule for Held {
    fn name(&self) -> &RuleName {
        &self.name
    }
    fn points(&self) -> &[Point] {
        &self.points
    }
    fn runs(&self) -> Runner {
        Runner::Code
    }
    fn reports_only(&self) -> bool {
        false
    }
    fn unreachable(&self) -> Unreachable {
        Unreachable::Closed
    }
    fn answered(&self) -> Answered {
        Answered::Home
    }
    fn evaluate(&self, _: &Ask) -> Option<Verdict> {
        Some(Verdict::Act(Action::Hold {
            reason: HELD_REASON.to_owned(),
        }))
    }
}

#[cfg(test)]
mod tests;
