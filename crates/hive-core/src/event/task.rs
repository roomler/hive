//! The task family: a task was created, updated or given another title, an item of its checklist
//! was checked, a person took the tick of an item back, or a script that checks an item failed
//! (`docs/concepts/task-and-checklist.md`).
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
//! source for each occurrence, the one that the adapter of the harness names. Such a task is a
//! mirror: it names the harness's id of the task in its own list, its id is derived from the
//! envelope's session and that id ([`TaskId::derived`]), and its title may be missing, since a
//! title is a body and the store keeps no body before the sanitizer's gate opens.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::kind::{read_kind, sealed};
use super::{Depth, EventError, EventFields, EventId, Keying, Kind, Version, Who};
use crate::actor::Actor;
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
/// coordinator or a person, and none where Hive mirrored the task from a ticket or from a
/// harness's own list. A task that Hive keeps has a title. A task mirrored from a harness's own
/// list names the harness's id of the task, sits in the envelope's session, has the id derived from
/// that session and that id, and has a title only where the store could keep it.
///
/// The second version adds the harness's id and lets the title be missing. A task is written in
/// the lowest version that holds it: a task that Hive keeps in the first, byte for byte as before
/// the second version, and a mirrored task in the second. The reader reads both, the first as a
/// task that Hive keeps, and refuses a text of the second version that the first holds. Serialised
/// as `{"id":"<id>","title":"sha256:...","description":null,"owner":null,"checklist":[...],"ticket":"214"}`,
/// and in the second version as
/// `{"id":"<id>","title":null,"description":null,"owner":"<id>","checklist":[],"ticket":null,"harness_id":"3"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(transform = harness_id_required)]
pub struct Created {
    /// The task's id.
    pub id: TaskId,
    /// What to do, in a few words, as a body, or `None` for a task of a harness's own list whose
    /// title the store could not keep. A task that Hive keeps has a title.
    pub title: Option<BodyRef>,
    /// What to do, at length, as a body, or `None`.
    pub description: Option<BodyRef>,
    /// The agent that works on it, or `None` while nobody does.
    pub owner: Option<AgentId>,
    /// The definition of done, item by item, in order, without checks.
    pub checklist: Vec<ChecklistItemSpec>,
    /// The ticket the task mirrors, by its id in the tracker of the run's project.
    pub ticket: Option<ExternalId>,
    /// The harness's id of the task in its own list, such as `"3"`, for a task mirrored from it, or
    /// `None` for a task that Hive keeps. It stands only in the second version, which this build
    /// writes for a mirrored task alone, so the schema of that version asks for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "ExternalId")]
    pub harness_id: Option<ExternalId>,
}

/// The second version of `task.created`, which names the harness's id of a mirrored task and in
/// which the title may be missing.
const SECOND: Version = match Version::new(2) {
    Some(version) => version,
    None => Version::FIRST,
};

impl Kind for Created {
    const NAME: &'static str = "task.created";
    const VERSION: Version = SECOND;
    const OLDEST: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    /// Each item of the checklist once. A mirrored task sits in a session, and a task that Hive
    /// keeps has a title.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        once(&self.checklist)?;
        match &self.harness_id {
            Some(_) if event.session.is_none() => Err(EventError::TooShallow),
            None if self.title.is_none() => Err(EventError::Task(TaskError::NoTitle)),
            _ => Ok(()),
        }
    }

    /// A mirrored task has the id derived from the envelope's session and the harness's id of the
    /// task, so that the task that two hooks report is one task, and the lists of two sessions
    /// never meet.
    fn check_making(&self, event: &EventFields) -> Result<(), EventError> {
        match (&self.harness_id, event.session) {
            (Some(harness_id), Some(session))
                if self.id != TaskId::derived(session, harness_id) =>
            {
                Err(EventError::Mirror)
            }
            _ => Ok(()),
        }
    }

    /// The first version for a task that Hive keeps, and the second for a mirrored task or one
    /// without a title, which the first cannot hold.
    fn version(&self) -> Version {
        if self.harness_id.is_none() && self.title.is_some() {
            Version::FIRST
        } else {
            SECOND
        }
    }

    /// The first version, which this build writes for every task that Hive keeps.
    fn older_schemas(
        generator: &mut schemars::SchemaGenerator,
    ) -> Vec<(Version, schemars::Schema)> {
        vec![(Version::FIRST, CreatedV1::json_schema(generator))]
    }

    /// The first version: a task that Hive keeps, with its title and no harness's id.
    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: CreatedV1 = read_kind(version, data)?;
        Ok(Self {
            id: old.id,
            title: Some(old.title),
            description: old.description,
            owner: old.owner,
            checklist: old.checklist,
            ticket: old.ticket,
            harness_id: None,
        })
    }
}

/// The schema of the second version asks for the harness's id, as this build writes that version
/// for a mirrored task alone.
fn harness_id_required(schema: &mut schemars::Schema) {
    if let Some(required) = schema
        .get_mut("required")
        .and_then(serde_json::Value::as_array_mut)
    {
        required.push("harness_id".into());
    }
}

/// The first version of `task.created`, which this build writes for a task that Hive keeps and
/// reads through the upcast of the second: the task with its title, and no harness's id.
/// Serialised as
/// `{"id":"<id>","title":"sha256:...","description":null,"owner":null,"checklist":[...],"ticket":"214"}`.
#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CreatedV1 {
    id: TaskId,
    title: BodyRef,
    description: Option<BodyRef>,
    owner: Option<AgentId>,
    checklist: Vec<ChecklistItemSpec>,
    ticket: Option<ExternalId>,
}

// The list names the second version alone, so the first says by hand that it is of the list.
impl sealed::Listed for CreatedV1 {}

impl Kind for CreatedV1 {
    const NAME: &'static str = "task.created";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;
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

/// `task.retitled`: a task that Hive keeps was given another title, a kind that only Hive writes.
///
/// The title of a task is that of its latest such event, by the time and then the id of the event,
/// or that of its creation where none came. The actor is a person, an agent, a schedule or a rule:
/// who changed it. Serialised as `{"task":"<id>","title":"sha256:..."}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Retitled {
    /// The task.
    pub task: TaskId,
    /// What to do, in a few words, as it is said now, as a body.
    pub title: BodyRef,
}

impl Kind for Retitled {
    const NAME: &'static str = "task.retitled";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;
}

/// `task.item_unchecked`: a person took the tick of an item of a checklist back, a kind that only
/// Hive writes.
///
/// The actor is a person. The event names the tick that it takes back by the id of that event
/// (`task.item_checked`), so that a tick given later stands whatever the order in which the two
/// come. It takes back that tick and no other: one that names a tick of another task or of
/// another item takes nothing back, which only a reader of both events can see. It moves no
/// status, so a task that was done with that item is done with an item open, which the record
/// lists ([`Task::contradictions`](crate::task::Task::contradictions)) until a `task.updated`
/// moves it. Serialised as `{"task":"<id>","item":"<id>","tick":"<id>"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ItemUnchecked {
    /// The task.
    pub task: TaskId,
    /// The item.
    pub item: ChecklistItemId,
    /// The tick that is taken back: the id of the event `task.item_checked`.
    pub tick: EventId,
}

impl Kind for ItemUnchecked {
    const NAME: &'static str = "task.item_unchecked";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Needed;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only a person takes a tick back.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match event.actor {
            Some(Actor::Person { .. }) => Ok(()),
            _ => Err(EventError::Actor),
        }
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
    use crate::event::tests::{AGENT, EVENT, OTHER, PERSON, SESSION, made, read, round_trip, text};
    use crate::event::{Data, Event};
    use crate::id::SessionId;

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

    /// The data of a task created, with this title, owner and harness's id, each a JSON value, and
    /// the harness's id written only where it is given.
    fn created(id: &str, title: &str, owner: &str, harness_id: Option<&str>) -> String {
        let mirror = harness_id.map_or(String::new(), |harness_id| {
            format!(r#","harness_id":{harness_id}"#)
        });
        format!(
            r#"{{"id":"{id}","title":{title},"description":null,"owner":{owner},"checklist":[],"ticket":null{mirror}}}"#
        )
    }

    /// The text of a task created at the depth of a session, in this version.
    fn in_session(data: &str, version: u32) -> String {
        text(EVENT, Created::NAME, data, "null", Depth::Session)
            .replace(r#""version":1,"#, &format!(r#""version":{version},"#))
    }

    /// The id that a task of the harness's list "3" in the session of the tests has.
    fn mirrored() -> TaskId {
        let session: SessionId = SESSION.parse().unwrap();
        TaskId::derived(session, &ExternalId::try_from("3".to_owned()).unwrap())
    }

    /// A task that Hive keeps is written in the first version, byte for byte as before the second
    /// came, and a task mirrored from a harness's own list in the second, with the harness's id,
    /// with a title or without one. Both read back, the first through the upcast as a task with
    /// no harness's id. A text of the second version that the first holds, a text of the first
    /// with a harness's id, a text of the first without a title and a harness's id written `null`
    /// are refused, so that a task has one stored form.
    #[test]
    fn a_task_is_written_in_the_lowest_version_that_holds_it() {
        let title = format!(r#""{BODY}""#);
        let kept = created(OTHER, &title, "null", None);
        let first = in_session(&kept, 1);
        let event = round_trip(&first);
        assert_eq!(event.data.version(), Version::FIRST);
        let Data::TaskCreated(read_back) = &event.data else {
            panic!("a task created: {event:?}");
        };
        assert_eq!(read_back.title.as_ref().map(BodyRef::as_str), Some(BODY));
        assert_eq!(read_back.harness_id, None);
        let id = mirrored().to_string();
        let owner = format!(r#""{AGENT}""#);
        for title in ["null", title.as_str()] {
            let mirror = created(&id, title, &owner, Some(r#""3""#));
            let event = round_trip(&in_session(&mirror, 2));
            assert_eq!(event.data.version(), SECOND);
            let Data::TaskCreated(read_back) = &event.data else {
                panic!("a task created: {event:?}");
            };
            assert_eq!(read_back.id, mirrored());
            assert_eq!(
                read_back.harness_id.as_ref().map(ExternalId::as_str),
                Some("3")
            );
            assert!(made(&in_session(&mirror, 2)).is_ok());
        }
        // Made by a node, a mirrored task that becomes one that Hive keeps is the first version
        // again.
        let titled = created(&id, &title, &owner, Some(r#""3""#));
        let mut fields = round_trip(&in_session(&titled, 2)).into_fields();
        if let Data::TaskCreated(task) = &mut fields.data {
            task.harness_id = None;
            task.owner = None;
            task.id = OTHER.parse().unwrap();
        }
        let made_again = Event::new(fields).unwrap();
        assert_eq!(serde_json::to_string(&made_again).unwrap(), first);
        for refused in [
            in_session(&kept, 2),
            in_session(&created(&id, &title, &owner, Some(r#""3""#)), 1),
            in_session(&created(&id, &title, &owner, Some("null")), 2),
            in_session(&created(OTHER, "null", "null", None), 1),
        ] {
            assert!(
                matches!(read(&refused), Err(EventError::Data { .. })),
                "{refused} is read. A task is written in the lowest version that holds it, and read only there: Created::version and read_kind in src/event/kind.rs"
            );
        }
        let third = in_session(&created(&id, "null", &owner, Some(r#""3""#)), 3);
        assert!(matches!(read(&third), Err(EventError::LaterVersion)));
    }

    /// A task that Hive keeps has a title, a mirrored task sits in a session, and a node makes a
    /// mirrored task only under the id derived from its session and the harness's id of it. A
    /// reader derives no id again, so it reads a mirrored task under another id.
    #[test]
    fn a_mirror_sits_in_its_session_under_the_derived_id_and_a_task_of_hive_has_a_title() {
        let untitled = in_session(&created(OTHER, "null", "null", None), 2);
        assert_eq!(
            read(&untitled).unwrap_err(),
            EventError::Task(TaskError::NoTitle),
            "a task that Hive keeps is read without a title: hold it in Created::check"
        );
        let id = mirrored().to_string();
        let mirror = created(&id, "null", "null", Some(r#""3""#));
        let at_the_run = text(EVENT, Created::NAME, &mirror, "null", Depth::Run)
            .replace(r#""version":1,"#, r#""version":2,"#);
        assert_eq!(
            read(&at_the_run).unwrap_err(),
            EventError::TooShallow,
            "a mirrored task is read outside a session: hold it in Created::check"
        );
        let other = created(OTHER, "null", "null", Some(r#""3""#));
        assert!(read(&in_session(&other, 2)).is_ok());
        assert_eq!(
            made(&in_session(&other, 2)).unwrap_err(),
            EventError::Mirror,
            "a mirrored task is made under an id that its session and the harness's id do not derive: hold it in Created::check_making"
        );
        let another_list = created(&id, "null", "null", Some(r#""4""#));
        assert_eq!(
            made(&in_session(&another_list, 2)).unwrap_err(),
            EventError::Mirror
        );
    }

    /// Only a person takes a tick back, and says which one. Anybody that acts gives a task another
    /// title, and never none.
    #[test]
    fn a_person_alone_takes_a_tick_back_and_a_title_has_words() {
        let tick = format!(r#"{{"task":"{OTHER}","item":"{ITEM}","tick":"{EVENT}"}}"#);
        let unchecked = |actor: &str| {
            let kind = "task.item_unchecked";
            read(&text(EVENT, kind, &tick, actor, Depth::Run))
        };
        round_trip(&serde_json::to_string(&unchecked(PERSON).unwrap()).unwrap());
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        let rule = r#"{"kind":"rule","rule":"tidy","project":null}"#;
        for other in [agent.as_str(), rule] {
            assert_eq!(
                unchecked(other).unwrap_err(),
                EventError::Actor,
                "a tick is taken back by {other}: only a person does that, hold it in ItemUnchecked::check"
            );
        }
        assert_eq!(unchecked("null").unwrap_err(), EventError::NoActor);
        let retitled = |title: &str, actor: &str| {
            let data = format!(r#"{{"task":"{OTHER}","title":{title}}}"#);
            read(&text(EVENT, "task.retitled", &data, actor, Depth::Run))
        };
        let title = format!(r#""{BODY}""#);
        for actor in [PERSON, agent.as_str(), rule] {
            round_trip(&serde_json::to_string(&retitled(&title, actor).unwrap()).unwrap());
        }
        assert_eq!(retitled(&title, "null").unwrap_err(), EventError::NoActor);
        assert!(matches!(
            retitled("null", PERSON),
            Err(EventError::Data { .. })
        ));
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
