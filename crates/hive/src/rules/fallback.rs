//! The shim's answer where the daemon did not answer in time: from the table of the list in force
//! that the daemon published (`table.rs`), read only after the shim's own wait has passed.
//!
//! The handler holds no state and makes no decision of its own (`docs/concepts/interceptor.md`):
//! what a point does when the list cannot be asked is what the rules on it declared, as the daemon
//! wrote it into `<home>/rules/list.json` at the last change of the list in force.
//!
//! - A point that no rule closes is [`Fallback::Open`]: the shim writes nothing and the harness goes
//!   on, as it does where nothing of Hive answers.
//! - A point that a rule closes is [`Fallback::Closed`] with the first rule that closes it. The
//!   shim waits on until [`CLOSED_WAIT`] has passed in all, and where the daemon has still not
//!   answered, it writes the refusal of [`Fallback::answer`] through the adapter's reply, and keeps
//!   the input in the spool with the rule's name in its frame, from which the drain records the
//!   decision as unreached.
//! - At a call that starts workers, whose point no rule closes, the router at `enforce` closes the call alone
//!   ([`fallback_of_workers`]): a worker that starts though nobody asked its budgets may spend for hours.
//! - A rule of the sanitizer that searches a prompt or a result closes no point, since a person types and a tool
//!   has run while no daemon is there. But a daemon that took the hook and gave no answer in time leaves a text that
//!   nobody searched. The table names that rule ([`searched`]), and the shim holds the prompt in its name, or puts
//!   words in the place of the result (`crate::sanitizer::guards::unsearched`).
//! - A missing table, one that does not read (`table::read`) and a point that the shim cannot name
//!   are `Open`: a table is the daemon's word, and without it there is none.
//!
//! When the daemon cannot be reached, every rule is lost with it, those answered at the home as
//! well, so the table's points that fail closed when the node is lost are the ones that count
//! (`Unreachables`, `Answered::Node`), as the asker's are where the list does not answer in time.

use std::path::Path;
use std::time::Duration;

use hive_core::name::RuleName;
use hive_rules::contract::{Answer, Answered, Can, Point};
use hive_rules::list::Unreachables;

use super::table::{self, Table};

/// How long in all the shim waits for the daemon at a point that a rule closes, its own wait
/// included, before it answers by the table (B28 D3).
///
/// An answer is given once the log holds it, and a disk that other programs keep busy takes its time over
/// that: with every processor and the disk busy, the log kept the answer to a call up to 1.73 seconds after the
/// rules were asked. With a quarter of a second about one call in a hundred was refused there that the rules let
/// go on. The wait costs a call nothing whose answer comes sooner. A daemon that hangs costs each call all of it.
///
/// The harness goes on with a call whose hook it cancels, after five seconds in the file of an earlier build
/// (`cli/hook`, `budget`). So the wait has to fit in them behind a slow start, which took up to 2.49 seconds
/// there, and before the keep in the spool. A slower start cuts it.
pub const CLOSED_WAIT: Duration = Duration::from_secs(2);

/// What a point does where the daemon did not answer in time.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Fallback {
    /// No rule closes it: the harness goes on.
    Open,
    /// This rule, the first on the point that fails closed, closes it.
    Closed(RuleName),
}

impl Fallback {
    /// What a point does by a table, or `Open` where there is no table.
    pub fn of(table: Option<&Table>, point: Point) -> Self {
        table
            .and_then(|table| table.closed_by(point, Answered::Node))
            .map_or(Self::Open, |rule| Self::Closed(rule.clone()))
    }

    /// The answer of the shim at `point`, where the harness lets an answer there do what `can`
    /// says: the refusal of the rule that closes it, with the reason that says it could not be
    /// asked, where the point can refuse, and otherwise the answer that goes on. It is the answer
    /// that the daemon's asker gives for a list that it cannot reach, so the harness reads the same
    /// from either.
    pub fn answer(&self, point: Point, can: Can) -> Answer {
        let Self::Closed(rule) = self else {
            return Answer::go_on();
        };
        let mut unreachables = Unreachables::default();
        unreachables.node.insert(point, rule.clone());
        unreachables.answer(point, Answered::Node, can.and(point.most()).refuse)
    }
}

/// What `point` does in the home `home` where the daemon did not answer in time, by the table
/// that the daemon published there.
pub fn fallback(home: &Path, point: Point) -> Fallback {
    Fallback::of(table::read(home).as_ref(), point)
}

/// What a call that starts workers does at `point` in the home `home` where the daemon did not answer in time:
/// what the point does, and where no rule closes that, the router may close the call (the module doc).
pub fn fallback_of_workers(home: &Path, point: Point) -> Fallback {
    let table = table::read(home);
    let router = || table.as_ref()?.closes_workers().cloned();
    match Fallback::of(table.as_ref(), point) {
        Fallback::Open => router().map_or(Fallback::Open, Fallback::Closed),
        closed => closed,
    }
}

/// The rule of the sanitizer that searches what passes at `point` in the home `home` and does not close it, by the
/// table that the daemon published there (the module doc).
pub fn searched(home: &Path, point: Point) -> Option<RuleName> {
    table::read(home)?.searched_at(point).cloned()
}

#[cfg(test)]
mod tests;
