//! Tasks and checklists (`docs/concepts/task-and-checklist.md`).
//!
//! A task is a unit of work inside a run, with an owner and a status. Its checklist is the
//! ordered, individually checkable items that define when it is done. Each item records who may
//! check it and, once checked, the evidence. Tasks belong to the run, so they survive rotation.
//!
//! The leaf types, which the events of the family task carry as facts: [`TaskStatus`], the
//! definition of an item without its check ([`ChecklistItemSpec`]), [`Checker`], the [`Evidence`]
//! of a tick, and [`ExitStatus`], which a run of a script that failed uses as well. The event of an
//! item checked carries the task, the item and the evidence, and who ticked is its envelope's
//! actor, said there and nowhere else.
//!
//! The record: [`Task`], with its [`ChecklistItem`]s, is the task as the events so far leave it,
//! built from the definitions of its items and their checks. The check of an item ([`Check`]) is
//! a part of the record, made from the evidence of the event and the time and the actor of its
//! envelope. An event never carries the task, an item of it or a check whole. The task refuses
//! only what no single event may say, and lists what two events say against each other through
//! [`Task::contradictions`]. The same rules are checked before a command is written, by
//! [`Checker::admits`] and [`Task::admits_status`].

use core::fmt;
use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::body::BodyRef;
use crate::check::checked_by;
use crate::id::{AgentId, ExternalId, RunId, define_id};

mod check;

pub use check::{Check, CheckFields, Checker, Evidence, ExitStatus};

define_id! {
    /// The id of a task.
    TaskId
}

define_id! {
    /// The id of an item of a checklist. An item is named by its id and not by its place in the
    /// list, so that an item added or moved leaves the others named as they were.
    ChecklistItemId
}

impl TaskId {
    /// Derives the id of a task that a harness's own tool reported, from its session and the
    /// harness's id of the task. Type `task`, belonging to the session, the text the harness's id,
    /// as `crate::id` lays the bytes out.
    pub fn derived(session: crate::id::SessionId, harness_id: &ExternalId) -> Self {
        Self(crate::id::derive_uuid(
            "task",
            session.as_bytes(),
            &[harness_id.as_str()],
        ))
    }
}

impl ChecklistItemId {
    /// Derives the id of an item that a harness's own tool reported on a task, from the task and
    /// the harness's id of the item. Type `checklist_item`, belonging to the task, the text the
    /// harness's id.
    pub fn derived(task: TaskId, harness_id: &ExternalId) -> Self {
        Self(crate::id::derive_uuid(
            "checklist_item",
            task.as_bytes(),
            &[harness_id.as_str()],
        ))
    }
}

checked_by! {
    /// A unit of work inside a run, with an owner and a status. The record, as the module says.
    ///
    /// An item is listed once, and a task that Hive keeps has a title. A task mirrored from a
    /// harness's own list names the harness's id of it, has no checklist of Hive's, and has a
    /// title only where the store could keep it. Every other rule of a task spans two events, a
    /// status and the owner or the checks, and is listed by [`Task::contradictions`]. Serialised
    /// as its fields,
    /// `{"id":"<id>","run":"<id>","title":"sha256:...","description":null,"owner":"<id>","status":"in_review","checklist":[...],"ticket":"214","harness_id":null}`.
    Task(TaskFields) = "TaskFields", TaskError
}

/// The fields of a task, as they are written. [`Task::new`] checks them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TaskFields {
    /// The task's id.
    pub id: TaskId,
    /// The run the task belongs to.
    pub run: RunId,
    /// What to do, in a few words, as a body, or `None` for a task of a harness's own list whose
    /// title the store could not keep.
    pub title: Option<BodyRef>,
    /// What to do, at length, as a body, or `None`.
    pub description: Option<BodyRef>,
    /// The agent working on it, or `None` while nobody is.
    pub owner: Option<AgentId>,
    /// Where it stands.
    pub status: TaskStatus,
    /// The definition of done, item by item, in order.
    pub checklist: Vec<ChecklistItem>,
    /// The ticket the task mirrors, by its id in the tracker of the run's project.
    pub ticket: Option<ExternalId>,
    /// The harness's id of the task in its own list, such as `"3"`, for a task mirrored from it,
    /// or `None` for a task that Hive keeps.
    pub harness_id: Option<ExternalId>,
}

impl TaskFields {
    /// The rules of a task: each item listed once, and a title for a task that Hive keeps.
    fn check(&self) -> Result<(), TaskError> {
        let mut ids = BTreeSet::new();
        if !self.checklist.iter().all(|item| ids.insert(item.id)) {
            return Err(TaskError::DuplicateItem);
        }
        if self.harness_id.is_none() && self.title.is_none() {
            return Err(TaskError::NoTitle);
        }
        Ok(())
    }
}

impl Task {
    /// The progress shown on a card: the items checked, and all items. An item counts as checked
    /// only where its tick is of the kind that the item names, as [`Task::admits_status`] counts
    /// it: an item of the person's that holds an agent's tick is still open. So a card shows every
    /// item checked exactly when the task may be set to done.
    pub fn progress(&self) -> (usize, usize) {
        let checked = self.checklist.iter().filter(|i| i.is_checked()).count();
        (checked, self.checklist.len())
    }

    /// What the events of the task say against each other, in the order of the checklist: a
    /// task in work without an owner, a task that is done with an item open, and a tick whose
    /// evidence is of another kind than the item names. Empty where they agree.
    ///
    /// Whether a tick came from the owner is not listed, because the record holds the owner of
    /// now, and a tick that an earlier owner gave is no contradiction. [`Checker::admits`] checks
    /// it when the tick is given.
    pub fn contradictions(&self) -> Vec<TaskContradiction> {
        let mut found = Vec::new();
        if self.status == TaskStatus::Doing && self.owner.is_none() {
            found.push(TaskContradiction::NoOwner);
        }
        for item in &self.checklist {
            match &item.check {
                None if self.status == TaskStatus::Done => {
                    found.push(TaskContradiction::OpenItem { item: item.id });
                }
                Some(check) if !item.by.gives(&check.evidence) => {
                    found.push(TaskContradiction::WrongEvidence { item: item.id });
                }
                _ => {}
            }
        }
        found
    }

    /// The check before the decision: whether the task may be set to `status` with `owner`. A
    /// task in work has an owner, and a task is done only when every item is checked, so that an
    /// item only the person may tick keeps it in review. An item counts as checked only where its
    /// tick is of the kind that the item names: an item of the person's that holds an agent's
    /// tick is still open. The daemon calls it before it writes the event of a task updated, and
    /// refuses the command where it fails.
    pub fn admits_status(
        &self,
        status: TaskStatus,
        owner: Option<AgentId>,
    ) -> Result<(), TaskError> {
        if status == TaskStatus::Doing && owner.is_none() {
            return Err(TaskError::NoOwner);
        }
        if status == TaskStatus::Done && !self.checklist.iter().all(ChecklistItem::is_checked) {
            return Err(TaskError::OpenItems);
        }
        Ok(())
    }
}

/// What two events of a task say against each other. [`Task::contradictions`] lists them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskContradiction {
    /// The task is in work, and nobody owns it.
    NoOwner,
    /// The task is done, and this item is open.
    OpenItem {
        /// The item.
        item: ChecklistItemId,
    },
    /// This item was ticked with evidence of another kind than the item names.
    WrongEvidence {
        /// The item.
        item: ChecklistItemId,
    },
}

/// Where a task stands. A leaf type.
///
/// Serialised as `"todo"`, `"doing"`, `"blocked"`, `"in_review"`, `"done"` or `"dropped"`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Not started.
    Todo,
    /// Its owner is working on it.
    Doing,
    /// It cannot go on until something else happens.
    Blocked,
    /// The work is done and items of its checklist wait to be checked.
    InReview,
    /// Every item of its checklist is checked.
    Done,
    /// It will not be done.
    Dropped,
}

/// The definition of one item of a checklist: its id, what has to hold, and who may check it. A
/// leaf type, which the events that make or change a checklist carry. It has no check: a tick is
/// an event of its own.
///
/// Serialised as `{"id":"<id>","text":"sha256:...","by":{"kind":"script","command":"sha256:..."}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChecklistItemSpec {
    /// The item's id.
    pub id: ChecklistItemId,
    /// What has to hold, as a body, such as "unit tests pass".
    pub text: BodyRef,
    /// Who may check it.
    pub by: Checker,
}

/// One item of the checklist of the record [`Task`]: its definition and, once checked, the check.
///
/// Serialised as `{"id":"<id>","text":"sha256:...","by":{"kind":"script","command":"sha256:..."},"check":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChecklistItem {
    /// The item's id.
    pub id: ChecklistItemId,
    /// What has to hold, as a body.
    pub text: BodyRef,
    /// Who may check it.
    pub by: Checker,
    /// The check, or `None` while nobody has ticked the item. A tick of another kind than the
    /// item names leaves it open as well, as [`Task::progress`] and [`Task::admits_status`] count
    /// it.
    pub check: Option<Check>,
}

impl ChecklistItem {
    /// The item as it is defined, with its check where it has one.
    pub fn new(spec: ChecklistItemSpec, check: Option<Check>) -> Self {
        let ChecklistItemSpec { id, text, by } = spec;
        Self {
            id,
            text,
            by,
            check,
        }
    }

    /// The definition of the item, without its check.
    pub fn spec(&self) -> ChecklistItemSpec {
        ChecklistItemSpec {
            id: self.id,
            text: self.text.clone(),
            by: self.by.clone(),
        }
    }

    /// Whether the item is checked: it holds a tick, and the tick is of the kind that the item
    /// names. The one rule by which [`Task::progress`] and [`Task::admits_status`] count an item.
    fn is_checked(&self) -> bool {
        self.check
            .as_ref()
            .is_some_and(|check| self.by.gives(&check.evidence))
    }
}

/// A rule of a task that a value breaks, or a decision that the check before it refuses.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskError {
    /// One item twice in a checklist.
    DuplicateItem,
    /// A check whose actor does not fit its evidence: a script's with an actor, the agent's or a
    /// verifier's from another than an agent, the person's from another than a person.
    Actor,
    /// A script's check with another end than the exit code 0.
    ScriptFailed,
    /// Evidence of another kind than the item names.
    Evidence,
    /// The agent's own tick from an agent that does not own the task.
    NotOwner,
    /// A verifier's tick from the agent that owns the task.
    ByOwner,
    /// A task in work with no owner.
    NoOwner,
    /// A task done with an item still open: an item with no tick, or with a tick of another kind
    /// than the item names.
    OpenItems,
    /// The agent's evidence that names a workspace and no commit, whose repository it would say.
    Workspace,
    /// A task that Hive keeps, with no title. Only a task of a harness's own list may lack one.
    NoTitle,
}

impl fmt::Display for TaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::DuplicateItem => "an item is listed once",
            Self::Actor => "a script ticks with no actor, an agent for an agent, a person for one",
            Self::ScriptFailed => "a script checks an item by exiting with 0",
            Self::Evidence => "the evidence is of the kind the item names",
            Self::NotOwner => "the agent's own tick comes from the agent that owns the task",
            Self::ByOwner => "a verifier's tick comes from another agent than the owner",
            Self::NoOwner => "a task that is doing has an owner",
            Self::OpenItems => "a task is done when every item is checked",
            Self::Workspace => "the agent's evidence names a workspace only with its commit",
            Self::NoTitle => "a task that Hive keeps has a title",
        })
    }
}

impl std::error::Error for TaskError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{any_task_fields, config};
    use proptest::prelude::*;

    const RUN: &str = "019af463-8f9b-7001-8203-040506070809";
    const AGENT: &str = "019af463-8f9b-7002-8203-040506070809";
    const ITEM: &str = "019af463-8f9b-7003-8203-04050607080";
    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a0";

    fn item(n: u8, checker: &str, check: Option<(&str, &str)>) -> String {
        let check = check.map_or("null".to_owned(), |(by, evidence)| {
            format!(r#"{{"at":"2026-12-06T15:25:00.000Z","by":{by},"evidence":{evidence}}}"#)
        });
        format!(r#"{{"id":"{ITEM}{n}","text":"{BODY}{n}","by":{checker},"check":{check}}}"#)
    }

    fn task(owner: &str, status: &str, items: &[String]) -> String {
        format!(
            r#"{{"id":"{RUN}","run":"{RUN}","title":"{BODY}0","description":null,"owner":{owner},"status":"{status}","checklist":[{}],"ticket":"214","harness_id":null}}"#,
            items.join(",")
        )
    }

    fn read(json: &str) -> Result<Task, serde_json::Error> {
        serde_json::from_str(json)
    }

    fn item_id(n: u8) -> ChecklistItemId {
        format!("{ITEM}{n}").parse().unwrap()
    }

    const SCRIPT: &str = r#"{"kind":"script","command":"sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a09"}"#;
    const PASSED: &str =
        r#"{"kind":"script","exit":{"kind":"code","code":0},"took":1200,"output":null}"#;
    const PERSON: &str = r#"{"kind":"person"}"#;
    const BY_PERSON: &str = r#"{"kind":"person","person":"019af463-8f9b-7002-8203-040506070809"}"#;
    const BY_AGENT: &str = r#"{"kind":"agent","agent":"019af463-8f9b-7002-8203-040506070809"}"#;
    const BY_OTHER: &str = r#"{"kind":"agent","agent":"019af463-8f9b-7004-8203-040506070809"}"#;

    #[test]
    fn a_task_is_written_with_its_checklist() {
        let verifier = r#"{"kind":"verifier","role":"reviewer"}"#;
        let review = format!(r#"{{"kind":"verifier","review":"{BODY}1"}}"#);
        let commit = r#"{"kind":"agent","commit":"3f9a0c1","workspace":null}"#;
        let items = [
            item(1, SCRIPT, Some(("null", PASSED))),
            item(2, verifier, Some((BY_OTHER, &review))),
            item(3, PERSON, None),
            item(4, r#"{"kind":"agent"}"#, Some((BY_AGENT, commit))),
        ];
        let json = task(&format!(r#""{AGENT}""#), "in_review", &items);
        let task = read(&json).unwrap();
        assert_eq!(serde_json::to_string(&task).unwrap(), json);
        assert_eq!(task.progress(), (3, 4));
        assert_eq!(task.contradictions(), []);
        let statuses = r#"["todo","doing","blocked","in_review","done","dropped"]"#;
        let read_back: Vec<TaskStatus> = serde_json::from_str(statuses).unwrap();
        assert_eq!(serde_json::to_string(&read_back).unwrap(), statuses);
    }

    #[test]
    fn an_item_is_its_definition_and_its_check() {
        let json = format!(r#"{{"id":"{ITEM}1","text":"{BODY}1","by":{SCRIPT}}}"#);
        let spec: ChecklistItemSpec = serde_json::from_str(&json).unwrap();
        assert_eq!(serde_json::to_string(&spec).unwrap(), json);
        // The definition holds no check, so an event that defines an item cannot tick it.
        let ticked = item(1, SCRIPT, Some(("null", PASSED)));
        assert!(serde_json::from_str::<ChecklistItemSpec>(&ticked).is_err());
        let item: ChecklistItem = serde_json::from_str(&ticked).unwrap();
        assert_eq!(item.spec(), spec);
        assert_eq!(ChecklistItem::new(spec, item.check.clone()), item);
    }

    #[test]
    fn an_item_is_listed_once() {
        let ticked = item(1, PERSON, Some((BY_PERSON, PERSON)));
        assert!(read(&task("null", "done", core::slice::from_ref(&ticked))).is_ok());
        let fields = read(&task("null", "done", &[ticked]))
            .unwrap()
            .into_fields();
        let twice = TaskFields {
            checklist: [fields.checklist.clone(), fields.checklist.clone()].concat(),
            ..fields
        };
        assert_eq!(Task::new(twice), Err(TaskError::DuplicateItem));
    }

    /// A task that Hive keeps has a title. A task mirrored from a harness's own list names the
    /// harness's id of it, and may lack a title while the store keeps none.
    #[test]
    fn a_task_of_hive_has_a_title_and_a_mirror_may_lack_one() {
        let kept = task("null", "todo", &[]);
        let untitled = kept.replace(&format!(r#""title":"{BODY}0""#), r#""title":null"#);
        assert_ne!(untitled, kept);
        let fields = read(&kept).unwrap().into_fields();
        assert_eq!(
            Task::new(TaskFields {
                title: None,
                ..fields.clone()
            }),
            Err(TaskError::NoTitle),
            "a task that Hive keeps is made without a title: hold it in TaskFields::check"
        );
        assert!(read(&untitled).is_err());
        let mirror = untitled.replace(r#""harness_id":null"#, r#""harness_id":"3""#);
        let task = read(&mirror).unwrap();
        assert_eq!(serde_json::to_string(&task).unwrap(), mirror);
        assert_eq!(task.title, None);
        assert_eq!(task.harness_id.as_ref().map(ExternalId::as_str), Some("3"));
    }

    #[test]
    fn a_task_done_with_an_item_open_is_held_and_listed() {
        let owner = format!(r#""{AGENT}""#);
        let open = item(1, PERSON, None);
        let ticked = item(2, PERSON, Some((BY_PERSON, PERSON)));
        let both = [open.clone(), ticked.clone()];
        // A late tick: the status done came before the person's tick did.
        let done = read(&task(&owner, "done", &both)).unwrap();
        assert_eq!(
            done.contradictions(),
            [TaskContradiction::OpenItem { item: item_id(1) }]
        );
        assert_eq!(
            done.admits_status(TaskStatus::Done, done.owner),
            Err(TaskError::OpenItems)
        );
        let in_review = read(&task(&owner, "in_review", &both)).unwrap();
        assert_eq!(in_review.contradictions(), []);
        let all = read(&task(&owner, "in_review", &[ticked])).unwrap();
        assert_eq!(all.admits_status(TaskStatus::Done, all.owner), Ok(()));
        let none = read(&task(&owner, "done", &[])).unwrap();
        assert_eq!(none.contradictions(), []);
    }

    #[test]
    fn a_task_in_work_without_an_owner_is_held_and_listed() {
        let doing = read(&task("null", "doing", &[])).unwrap();
        assert_eq!(doing.contradictions(), [TaskContradiction::NoOwner]);
        assert_eq!(
            doing.admits_status(TaskStatus::Doing, None),
            Err(TaskError::NoOwner)
        );
        let owner = Some(AGENT.parse().unwrap());
        assert_eq!(doing.admits_status(TaskStatus::Doing, owner), Ok(()));
        let todo = read(&task("null", "todo", &[])).unwrap();
        assert_eq!(todo.contradictions(), []);
        assert_eq!(todo.admits_status(TaskStatus::Blocked, None), Ok(()));
    }

    #[test]
    fn a_tick_of_another_kind_than_the_item_names_is_held_and_listed() {
        let owner = format!(r#""{AGENT}""#);
        let items = [
            item(1, SCRIPT, Some((BY_PERSON, PERSON))),
            item(2, r#"{"kind":"agent"}"#, Some(("null", PASSED))),
            item(3, PERSON, Some((BY_PERSON, PERSON))),
        ];
        let task = read(&task(&owner, "in_review", &items)).unwrap();
        assert_eq!(
            task.contradictions(),
            [
                TaskContradiction::WrongEvidence { item: item_id(1) },
                TaskContradiction::WrongEvidence { item: item_id(2) },
            ]
        );
        assert_eq!(task.progress(), (1, 3));
        let first = &task.checklist[0];
        let check = first.check.as_ref().unwrap();
        assert_eq!(first.by.admits(task.owner, check), Err(TaskError::Evidence));
    }

    #[test]
    fn an_item_of_the_person_with_an_agents_tick_keeps_the_task_from_done() {
        let owner = format!(r#""{AGENT}""#);
        let agents_tick = Some((
            BY_AGENT,
            r#"{"kind":"agent","commit":null,"workspace":null}"#,
        ));
        let wrong = read(&task(&owner, "in_review", &[item(1, PERSON, agents_tick)])).unwrap();
        assert_eq!(
            wrong.contradictions(),
            [TaskContradiction::WrongEvidence { item: item_id(1) }]
        );
        assert_eq!(
            wrong.admits_status(TaskStatus::Done, wrong.owner),
            Err(TaskError::OpenItems)
        );
        let persons_tick = Some((BY_PERSON, PERSON));
        let ticked = read(&task(&owner, "in_review", &[item(1, PERSON, persons_tick)])).unwrap();
        assert_eq!(ticked.admits_status(TaskStatus::Done, ticked.owner), Ok(()));
    }

    #[test]
    fn an_item_of_the_person_with_an_agents_tick_is_not_counted_as_checked() {
        let owner = format!(r#""{AGENT}""#);
        let agents_tick = Some((
            BY_AGENT,
            r#"{"kind":"agent","commit":null,"workspace":null}"#,
        ));
        let persons_tick = Some((BY_PERSON, PERSON));
        let wrong = read(&task(&owner, "in_review", &[item(1, PERSON, agents_tick)])).unwrap();
        assert_eq!(wrong.progress(), (0, 1));
        let ticked = read(&task(&owner, "in_review", &[item(1, PERSON, persons_tick)])).unwrap();
        assert_eq!(ticked.progress(), (1, 1));
        let both = [item(1, PERSON, agents_tick), item(2, PERSON, persons_tick)];
        let half = read(&task(&owner, "in_review", &both)).unwrap();
        assert_eq!(half.progress(), (1, 2));
    }

    #[test]
    fn every_contradiction_is_listed_together() {
        let items = [
            item(1, PERSON, None),
            item(
                2,
                SCRIPT,
                Some((
                    BY_AGENT,
                    r#"{"kind":"agent","commit":null,"workspace":null}"#,
                )),
            ),
        ];
        let fields = read(&task("null", "todo", &items)).unwrap().into_fields();
        let done = Task::new(TaskFields {
            status: TaskStatus::Done,
            ..fields.clone()
        })
        .unwrap();
        assert_eq!(
            done.contradictions(),
            [
                TaskContradiction::OpenItem { item: item_id(1) },
                TaskContradiction::WrongEvidence { item: item_id(2) },
            ]
        );
        let doing = Task::new(TaskFields {
            status: TaskStatus::Doing,
            ..fields
        })
        .unwrap();
        assert_eq!(
            doing.contradictions(),
            [
                TaskContradiction::NoOwner,
                TaskContradiction::WrongEvidence { item: item_id(2) },
            ]
        );
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn reading_a_task_keeps_its_rules(fields in any_task_fields()) {
            let read = read(&serde_json::to_string(&fields).unwrap());
            match Task::new(fields) {
                Ok(task) => prop_assert_eq!(read.unwrap(), task),
                Err(_) => prop_assert!(read.is_err()),
            }
        }

        /// The card and the check before done count alike: every item is checked exactly when the
        /// task may be set to done, and an item with a tick is either counted or listed as a tick
        /// of another kind.
        #[test]
        fn the_progress_counts_as_the_check_before_done(fields in any_task_fields()) {
            let Ok(task) = Task::new(fields) else {
                return Ok(());
            };
            let (checked, all) = task.progress();
            prop_assert_eq!(all, task.checklist.len());
            let done = task.admits_status(TaskStatus::Done, task.owner);
            prop_assert_eq!(checked == all, done.is_ok(), "{:?}", done);
            let ticked = task.checklist.iter().filter(|i| i.check.is_some()).count();
            let wrong = task
                .contradictions()
                .into_iter()
                .filter(|found| matches!(found, TaskContradiction::WrongEvidence { .. }))
                .count();
            prop_assert_eq!(checked + wrong, ticked);
        }
    }
}
