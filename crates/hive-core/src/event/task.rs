//! The task family: a task was created, updated, an item of its checklist was checked, or a
//! script that checks an item failed (`docs/concepts/task-and-checklist.md`).
//!
//! A task belongs to the envelope's run. Who made or changed it is the envelope's actor, where
//! someone did: the coordinator that made it, a person who changed it, or none where Hive mirrored
//! a ticket. Rules between two events, such as a task that is done with an item open, or a tick by
//! an agent that does not own the task, are the record's contradictions, listed by
//! [`Task::contradictions`](crate::task::Task::contradictions), and are checked before a command
//! by [`Checker::admits`](crate::task::Checker::admits) and
//! [`Task::admits_status`](crate::task::Task::admits_status).
//!
//! The kinds have no key. Hive writes what happens to a task that it keeps. What a harness reports
//! of a task of its own, such as a list that an agent keeps inside the harness, is written by one
//! source for each occurrence, the one that the adapter of the harness names.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::body::BodyRef;
use crate::id::{AgentId, ExternalId};
use crate::task::{
    Check, CheckFields, ChecklistItemId, ChecklistItemSpec, Evidence, ExitStatus, TaskError,
    TaskId, TaskStatus,
};
use crate::time::Duration;

/// `task.created`: a task was made, with its checklist.
///
/// The actor is none, a person, an agent, a schedule or a rule: who made it, such as the
/// coordinator or a person, and none where Hive mirrored the task from a ticket. Serialised as
/// `{"id":"<id>","title":"sha256:...","description":null,"owner":null,"checklist":[...],"ticket":"214"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Created {
    /// The task's id.
    pub id: TaskId,
    /// What to do, in a few words, as a body.
    pub title: BodyRef,
    /// What to do, at length, as a body, or `None`.
    pub description: Option<BodyRef>,
    /// The agent that works on it, or `None` while nobody does.
    pub owner: Option<AgentId>,
    /// The definition of done, item by item, in order, without checks.
    pub checklist: Vec<ChecklistItemSpec>,
    /// The ticket the task mirrors, by its id in the tracker of the run's project.
    pub ticket: Option<ExternalId>,
}

impl Kind for Created {
    const NAME: &'static str = "task.created";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        once(&self.checklist)
    }
}

/// `task.updated`: a task's status, owner or checklist changed.
///
/// It carries the status and the owner as they are now, and the checklist where it changed. A
/// changed checklist keeps the ids of the items that stay, and the checks of those items stand. The
/// actor is none, a person, an agent, a schedule or a rule: who changed it, and none where Hive
/// mirrored the change from a ticket. Serialised as
/// `{"task":"<id>","status":"in_review","owner":"<id>","checklist":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Updated {
    /// The task.
    pub task: TaskId,
    /// Where it stands now.
    pub status: TaskStatus,
    /// The agent that works on it now, or `None`.
    pub owner: Option<AgentId>,
    /// The checklist as it is now, or `None` where it did not change.
    pub checklist: Option<Vec<ChecklistItemSpec>>,
}

impl Kind for Updated {
    const NAME: &'static str = "task.updated";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        self.checklist.as_deref().map_or(Ok(()), once)
    }
}

/// `task.item_checked`: an item of a task's checklist was ticked, with its evidence.
///
/// Who checked is the envelope's actor, and when is the envelope's time. The actor is none, a
/// person or an agent. Where its `evidence` is `agent` or `verifier`, the actor is an agent: the
/// agent that owns the task, or a verifier agent. Where its `evidence` is `person`, the actor is a
/// person. Where its `evidence` is `script`, the actor is none: a script's tick is an observation
/// of the node that ran it. The event is checked by making the check it carries, so who checked
/// fits the evidence, a script's tick shows the exit code 0, and the agent's evidence names a
/// workspace only with its commit. A person's tick is the effect of the answer to a needs-you item
/// of the kind review, which is the decision: the same task, item and person. Serialised as
/// `{"task":"<id>","item":"<id>","evidence":{"kind":"script","exit":{"kind":"code","code":0},"took":1200,"output":null}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemChecked {
    /// The task.
    pub task: TaskId,
    /// The item.
    pub item: ChecklistItemId,
    /// What shows that the item holds.
    pub evidence: Evidence,
}

impl ItemChecked {
    /// The check that this event fills into the item, from the envelope's actor and time.
    pub fn check_of(&self, event: &EventFields) -> Result<Check, EventError> {
        Check::new(CheckFields {
            at: event.at,
            by: event.actor.clone(),
            evidence: self.evidence.clone(),
        })
        .map_err(EventError::Task)
    }
}

impl Kind for ItemChecked {
    const NAME: &'static str = "task.item_checked";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        self.check_of(event).map(|_| ())
    }
}

/// `task.check_failed`: the script that checks an item ran and did not pass. It ticks nothing.
///
/// It is an observation of the node that ran the script and names no actor. How the script ended
/// is the leaf type of a process's end, beside how long it took and what it printed, whose tail
/// is the last lines that a page shows. Serialised as
/// `{"task":"<id>","item":"<id>","exit":{"kind":"code","code":1},"took":1200,"output":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckFailed {
    /// The task.
    pub task: TaskId,
    /// The item whose script failed.
    pub item: ChecklistItemId,
    /// How the script ended: an exit code other than 0, or a signal.
    pub exit: ExitStatus,
    /// How long it took.
    pub took: Duration,
    /// What it printed, as a body, or `None` where nothing was kept.
    pub output: Option<BodyRef>,
}

impl Kind for CheckFailed {
    const NAME: &'static str = "task.check_failed";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// A script that passed did not fail.
    fn check(&self, _: &EventFields) -> Result<(), EventError> {
        if self.exit.passed() {
            return Err(EventError::Passed);
        }
        Ok(())
    }
}

/// Each item of a checklist listed once.
fn once(checklist: &[ChecklistItemSpec]) -> Result<(), EventError> {
    let mut ids = BTreeSet::new();
    if checklist.iter().all(|item| ids.insert(item.id)) {
        Ok(())
    } else {
        Err(EventError::Task(TaskError::DuplicateItem))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, read, round_trip, text};

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const ITEM: &str = "019af463-8f9b-7008-8203-040506070809";

    fn item(id: &str) -> String {
        format!(r#"{{"id":"{id}","text":"{BODY}","by":{{"kind":"script","command":"{BODY}"}}}}"#)
    }

    #[test]
    fn a_checklist_names_each_item_once() {
        let created = |list: &str| {
            let data = format!(
                r#"{{"id":"{OTHER}","title":"{BODY}","description":null,"owner":null,"checklist":[{list}],"ticket":"214"}}"#
            );
            read(&text(EVENT, "task.created", &data, "null", Depth::Run))
        };
        round_trip(&serde_json::to_string(&created(&item(ITEM)).unwrap()).unwrap());
        let twice = format!("{},{}", item(ITEM), item(ITEM));
        let duplicate = EventError::Task(TaskError::DuplicateItem);
        assert_eq!(created(&twice).unwrap_err(), duplicate);
        let updated = |list: &str| {
            let data = format!(
                r#"{{"task":"{OTHER}","status":"doing","owner":"{AGENT}","checklist":{list}}}"#
            );
            read(&text(EVENT, "task.updated", &data, PERSON, Depth::Run))
        };
        round_trip(&serde_json::to_string(&updated("null").unwrap()).unwrap());
        assert_eq!(updated(&format!("[{twice}]")).unwrap_err(), duplicate);
    }

    #[test]
    fn a_tick_is_made_from_the_envelope_and_a_failed_script_ticks_nothing() {
        let checked = |evidence: &str, actor: &str| {
            let data = format!(r#"{{"task":"{OTHER}","item":"{ITEM}","evidence":{evidence}}}"#);
            read(&text(
                EVENT,
                "task.item_checked",
                &data,
                actor,
                Depth::Agent,
            ))
        };
        let script = |code: u32| {
            format!(
                r#"{{"kind":"script","exit":{{"kind":"code","code":{code}}},"took":1200,"output":null}}"#
            )
        };
        round_trip(&serde_json::to_string(&checked(&script(0), "null").unwrap()).unwrap());
        let failed = checked(&script(1), "null").unwrap_err();
        assert_eq!(failed, EventError::Task(TaskError::ScriptFailed));
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let by_agent = checked(&script(0), &agent).unwrap_err();
        assert_eq!(by_agent, EventError::Task(TaskError::Actor));
        assert!(checked(r#"{"kind":"person"}"#, PERSON).is_ok());
        let in_workspace =
            format!(r#"{{"kind":"agent","commit":"4f2a9c1","workspace":"{OTHER}"}}"#);
        round_trip(&serde_json::to_string(&checked(&in_workspace, &agent).unwrap()).unwrap());
        let alone = format!(r#"{{"kind":"agent","commit":null,"workspace":"{OTHER}"}}"#);
        assert_eq!(
            checked(&alone, &agent).err(),
            Some(EventError::Task(TaskError::Workspace)),
            "task.item_checked whose agent's evidence names a workspace and no commit is read. Only a commit names the workspace of its repository: hold that in CheckFields::check in src/task/check.rs and refuse a breach with TaskError::Workspace"
        );
        let check_failed = |exit: &str| {
            let data = format!(
                r#"{{"task":"{OTHER}","item":"{ITEM}","exit":{exit},"took":1200,"output":"{BODY}"}}"#
            );
            read(&text(
                EVENT,
                "task.check_failed",
                &data,
                "null",
                Depth::Agent,
            ))
        };
        let signal = r#"{"kind":"signal","signal":9}"#;
        round_trip(&serde_json::to_string(&check_failed(signal).unwrap()).unwrap());
        assert!(check_failed(r#"{"kind":"code","code":1}"#).is_ok());
        let passed = check_failed(r#"{"kind":"code","code":0}"#).unwrap_err();
        assert_eq!(passed, EventError::Passed);
    }
}
