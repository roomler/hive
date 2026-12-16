//! What the route of the tasks gives: each task of a run, with the session whose list holds it
//! and the times of its creation and of its latest change (`docs/concepts/task-and-checklist.md`).
//!
//! A task is the record of the core whole ([`hive_core::task::Task`]), as every view embeds its
//! record: its run, its owner, its status, its checklist and, for a task mirrored from a harness's
//! own list, the harness's id of it. A mirrored task has no title until the store may keep a body,
//! so a reader shows it by the harness's id, as `#3`. The counts of a card, `RunView::tasks` and
//! `AgentView::tasks`, count the tasks that the list holds, and in three cases a task that it does
//! not list: a task whose changes the log holds and not its creation, which the count of a run
//! takes in the run of its earliest change; a task whose creation names no run in its envelope, or
//! a run that is not among the views, which the count of its owner takes; and a task whose record
//! the core refuses ([`Task::new`]), such as one whose checklist names an item twice.
//!
//! The list holds the tasks of the chosen projects, by the project of the run of each, in the
//! order in which they were made: by `created_at`, then by the id of the task, both ascending, the
//! order in which a harness numbered them.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::id::SessionId;
use hive_core::task::Task;
use hive_core::time::Timestamp;

use super::views::Page;

/// A task, as a reader is shown it.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TaskView {
    /// The task, as its events make it.
    pub task: Task,
    /// The session whose harness's own list holds the task, or `null` for a task that Hive keeps.
    pub session: Option<SessionId>,
    /// The time of its creation, the earliest where the log holds more than one.
    pub created_at: Timestamp,
    /// The time of its latest change, or of its creation where none came after it.
    pub changed_at: Timestamp,
}

/// A page of tasks.
pub type TaskPage = Page<TaskView>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const TASK: &str = "019af463-8f9b-7019-8203-040506070809";
    const RUN: &str = "019af463-8f9b-7006-8203-040506070809";
    const AGENT: &str = "019af463-8f9b-7007-8203-040506070809";
    const SESSION: &str = "019af463-8f9b-7008-8203-040506070809";

    /// A view of a task mirrored from a harness's own list, which a worker moved.
    fn view() -> Value {
        json!({
            "task": {
                "id": TASK,
                "run": RUN,
                "title": null,
                "description": null,
                "owner": AGENT,
                "status": "doing",
                "checklist": [],
                "ticket": null,
                "harness_id": "3"
            },
            "session": SESSION,
            "created_at": "2026-12-06T10:00:00.000Z",
            "changed_at": "2026-12-06T10:02:00.000Z"
        })
    }

    fn read(value: &Value) -> TaskView {
        serde_json::from_value(value.clone()).expect("a view of the test reads as its type")
    }

    #[test]
    fn a_mirrored_task_travels_with_its_harness_id_and_no_title() {
        let value = view();
        let view = read(&value);
        assert_eq!(
            serde_json::to_value(&view).expect("a view is written"),
            value,
            "a view is written as it was read, name for name"
        );
        assert_eq!(
            (
                view.task.harness_id.as_ref().map(|id| id.as_str()),
                view.task.title.is_none(),
                view.session.is_some()
            ),
            (Some("3"), true, true),
            "a mirrored task with the harness's id of it, no title, and the session whose list holds it"
        );
    }

    #[test]
    fn a_task_of_hive_has_a_title_and_no_session() {
        let mut value = view();
        value["task"]["harness_id"] = Value::Null;
        value["session"] = Value::Null;
        assert!(
            serde_json::from_value::<TaskView>(value.clone()).is_err(),
            "a task that Hive keeps has a title: the record of hive-core refuses one without"
        );
        value["task"]["title"] = json!(format!("sha256:{}", "a".repeat(64)));
        let view = read(&value);
        assert!(
            view.task.title.is_some() && view.session.is_none(),
            "a task that Hive keeps, with its title and in no session's list"
        );
    }

    #[test]
    fn a_name_of_a_later_revision_is_read() {
        let mut value = view();
        value["later"] = json!({ "a": [1, 2] });
        assert_eq!(
            serde_json::to_value(read(&value)).expect("a view is written"),
            view(),
            "a view takes a name that it does not know and drops it"
        );
        let mut value = view();
        value["task"]["later"] = json!(1);
        assert!(
            serde_json::from_value::<TaskView>(value).is_err(),
            "the task is the record of hive-core, which is closed: a client reads the answers of its own revision (the module doc of contract)"
        );
    }
}
