//! The points of the interceptor by their stored names, and what may stand on each.
//!
//! A definition file and the record of a decision name a point in Hive's grammar of a stored
//! name, `<what it is about>.<the moment>`, such as `tool.before_call`
//! ([`hive_core::event::template::Point`]). Each point of [`Point::ALL`] has one name, and no name
//! of a point is the name of a kind of event, so that a reader never takes one for the other.
//!
//! What may stand on a point is the table of the page of the interceptor, held by
//! [`Point::wait`] and [`Wait::may_run`](crate::contract::Wait::may_run): code only where every
//! request passes, code or a script where seconds are available, an agent only where nothing
//! waits. [`stands`] is the one check of it, and every list and every loading of a definition
//! goes through it, so that a refusal names the rule in the words of
//! [`ListError`].

use hive_core::event::template::Point as StoredPoint;

use crate::contract::{ListError, Point, Rule, Unreachable, Wait};

/// Every point with its stored name, in the order of [`Point::ALL`].
pub const NAMES: &[(Point, &str)] = &[
    (Point::PromptSubmitted, "prompt.before_send"),
    (Point::ToolAboutToRun, "tool.before_call"),
    (Point::ToolResultBack, "tool.after_call"),
    (Point::PermissionRequested, "permission.before_ask"),
    (Point::WorkerAboutToStart, "worker.before_start"),
    (Point::WorkerStopped, "worker.after_stop"),
    (Point::Idle, "session.waits"),
    (Point::Compacting, "session.before_compact"),
    (Point::SessionAboutToRotate, "session.before_rotate"),
    (Point::SessionAboutToClose, "session.before_close"),
    (Point::AgentSaysDone, "agent.says_done"),
    (Point::RunAboutToStart, "run.before_start"),
    (Point::RunEnded, "run.after_end"),
];

/// The stored name of a point.
pub fn name(point: Point) -> &'static str {
    NAMES
        .iter()
        .find(|(named, _)| *named == point)
        .map_or("", |(_, name)| name)
}

/// The point of a stored name, or `None` where the name is no point's.
pub fn named(text: &str) -> Option<Point> {
    NAMES
        .iter()
        .find(|(_, name)| *name == text)
        .map(|(point, _)| *point)
}

/// The point as the core stores it, in a definition and in a record.
pub fn stored(point: Point) -> StoredPoint {
    StoredPoint::try_from(name(point).to_owned())
        .unwrap_or_else(|error| unreachable!("the name of {point:?} is a stored name: {error:?}"))
}

/// The point of a name as the core stores it, or `None` where it is no point's.
pub fn of_stored(stored: &StoredPoint) -> Option<Point> {
    named(stored.as_str())
}

/// Whether every request of every session passes the point: a point of milliseconds, on which
/// code alone stands.
pub fn hot(point: Point) -> bool {
    point.wait() == Wait::Milliseconds
}

/// Whether a rule may stand where it stands: on one point at least, failing open where it only
/// reports, and running on each of its points only what that point may run. The first breach,
/// in that order, with the rule's name.
pub fn stands(rule: &dyn Rule) -> Result<(), ListError> {
    let name = rule.name();
    if rule.points().is_empty() {
        return Err(ListError::NoPoint(name.clone()));
    }
    if rule.reports_only() && rule.unreachable() == Unreachable::Closed {
        return Err(ListError::ReportsClosed(name.clone()));
    }
    let runs = rule.runs();
    match rule
        .points()
        .iter()
        .find(|point| !point.wait().may_run(runs))
    {
        Some(&point) => Err(ListError::MayNotRun {
            rule: name.clone(),
            point,
            runs,
        }),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
