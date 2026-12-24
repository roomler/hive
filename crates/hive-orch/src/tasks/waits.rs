//! What a task in review waits for.

use hive_core::body::BodyRef;
use hive_core::name::RoleName;
use hive_core::task::{Checker, ChecklistItemId, TaskStatus};

use super::Held;

/// The open lines of a task in review, by who ticks them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Waits {
    /// The lines that a script ticks, each with its command. That a line stands here is no yes to
    /// its command: the daemon starts none before the rules or the person allowed it as a call of
    /// the agent that wrote the line.
    pub scripts: Vec<(ChecklistItemId, BodyRef)>,
    /// The lines that a verifier ticks, each with its role: an agent of that role is started, or
    /// told, in a session of its own.
    pub verifiers: Vec<(ChecklistItemId, RoleName)>,
    /// The lines of the owner, which it forgot or cannot tick yet.
    pub owner: Vec<ChecklistItemId>,
    /// The lines of the person, each for a needs-you item of the kind review. They are named only
    /// once no other line is open, so that the person looks once, at work that passed the rest.
    pub person: Vec<ChecklistItemId>,
}

/// What a task waits for. Only a task in review waits for anything: before that its owner works on
/// it, and what a script or a reviewer finds would be about half of the work.
pub fn waits(held: &Held) -> Waits {
    let mut waits = Waits::default();
    if held.task.status != TaskStatus::InReview || held.task.harness_id.is_some() {
        return waits;
    }
    for line in held.open() {
        match &line.by {
            Checker::Script { command } => waits.scripts.push((line.id, command.clone())),
            Checker::Verifier { role } => waits.verifiers.push((line.id, role.clone())),
            Checker::Agent {} => waits.owner.push(line.id),
            Checker::Person {} => {}
        }
    }
    if waits == Waits::default() {
        waits.person = held.open_of_person();
    }
    waits
}
