//! The commands of a task that Hive keeps, and its words (`docs/concepts/task-and-checklist.md`).
//!
//! `GET /v1/tasks` lists every task, those mirrored from a harness's own list as well
//! ([`crate::contract::tasks`]). These routes are of the tasks that Hive keeps alone: a mirrored one
//! is moved by its harness, so each command of it is `422 command_refused`.
//!
//! - `POST /v1/kept-tasks`: `kept-tasks.create`, recorded as `task.created`. A new task is `todo`. The
//!   server makes the id of the task and of each line. The answer names the task beside the event
//!   ([`TaskAccepted`]), and the event holds the lines.
//! - `POST /v1/kept-tasks/{task}/change`: `kept-tasks.change`, recorded as `task.updated`, and as
//!   `task.retitled` where it gives another title. One that does both writes both events together, and
//!   the answer names the later one.
//! - `POST /v1/kept-tasks/{task}/lines/{line}/tick`: `kept-tasks.tick`, recorded as `task.item_checked`.
//! - `POST /v1/kept-tasks/{task}/lines/{line}/untick`: `kept-tasks.untick`, recorded as
//!   `task.item_unchecked`.
//! - `GET /v1/kept-tasks/{task}/words`: `kept-tasks.words`, the texts of the task ([`TaskWords`]), also
//!   of a mirrored one.
//!
//! # Who may do what
//!
//! - A process of a session acts as the agent of that session and never as the person, whatever
//!   credential it holds. It reads and changes the tasks of its own run alone. Where a server cannot
//!   tell which session a process is of, it refuses the command.
//! - The person, and the head of the run, make, give, change and close a task. Any other agent makes
//!   tasks for itself, moves its own until it is closed, and only adds lines. It gives no task another
//!   title, and over a title that the person gave only the person gives another.
//! - An agent of the run also takes a free task of it: with `kept-tasks.change` it gives itself, and nobody
//!   else, a task that is `todo` and has no owner, or that is `todo` or `doing` and whose owner ended. The
//!   task is `doing` from then on, and such a change says nothing else. Where two agents take one task, the
//!   first command that the server writes stands, and the other is `409 command_conflict`, as its `seen` is
//!   no longer the latest event. An agent whose role a line of the checklist names as its verifier does not
//!   take the task, since a verifier never owned it: `422 command_refused`.
//! - A line is ticked by the one that it names, and by nobody else: one of an agent by the owner of the
//!   task, one of a verifier by an agent in the role that the line names, which never owned the task. No
//!   agent ticks a line of the person, closes a task over one that is open, or takes one away. A line
//!   that the person wrote for somebody else to tick is the person's as well: no agent closes the task
//!   over it while it is open, or takes it away.
//! - A line of the person is ticked by their answer to its review in the inbox, and refused here, so
//!   that there is one place where the person says yes. A line of a script is ticked by the end of its
//!   script, which the server observes: there is no command that says so.
//! - A line that names a script starts nothing by being written. Its script runs after a yes of the
//!   person to that very command, given for the line, or by a standing rule that the person confirmed
//!   and that names the command. Another command needs a yes of its own.
//! - A tick is taken back by the person alone, while the task is not closed.
//!
//! # What is refused, and how
//!
//! - What these rules refuse is `422 command_refused` with the reason. So is a change that would change
//!   nothing, since a command that is taken names the event that records it.
//! - A task that a path names and nobody has is `404 not_found`, and so is a task of another run for a
//!   process of a session. A line that the checklist does not have is `404 not_found` too, in the path as
//!   among those that stay. A run or an owner that a body names and nobody has is `422 command_refused`.
//! - A `seen` of a change that is not the latest event of the task, a `seen` of a tick that is no event of
//!   the task, and a `tick` that no longer counts are `409 command_conflict`.
//! - A tick of a line that was ticked after `seen` is `409 command_conflict`: another one came before it.
//!   One of a line that was ticked as of `seen` is `422 command_refused`: the client knew it.
//! - A checklist has [`LINES_MOST`] lines at the most, those that stay among them. A longer one does not
//!   read, `400 bad_body`.
//! - `kept-tasks.words` writes nothing, so it has no `422`: of a task of another run a process of a session
//!   gets `404 not_found`, and one whose session the server cannot tell `403 origin_refused`.
//!
//! # The words
//!
//! Every text comes as plain text and is kept as a body, by whose reference the events and
//! `GET /v1/tasks` name it. A text in which the sanitizer finds a secret is not masked: the whole command
//! is `422 command_refused`, its message names the field and never the text, and nothing is kept, since a
//! command of a script with a part masked would be another command. A text has no bound of its own, a title
//! neither, and may have line breaks: on purpose the one bound is that of the whole body,
//! [`BODY_MOST`](super::door::BODY_MOST) bytes.
//!
//! Every text passes the sanitizer again on the way out, and
//! `kept-tasks.words` gives each up to [`WHOLE_MOST`](super::inbox::WHOLE_MOST) bytes. The words may be
//! an agent's: a client draws them as text and acts on nothing in them, as with the words of an item
//! ([`crate::contract::inbox`]).
//!
//! The resource is of phase 2. A server that does not serve it answers its routes `501 not_built`, and
//! `GET /v1/installation` does not name it under `serves`.

use core::fmt;
use core::marker::PhantomData;

use schemars::JsonSchema;
use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use hive_core::event::EventId;
use hive_core::id::{AgentId, ExternalId, RunId};
use hive_core::name::RoleName;
use hive_core::task::{ChecklistItemId, TaskId, TaskStatus};

use super::command::Accepted;
use super::inbox::Words;
use super::launch::filled;

/// The most lines that a checklist has.
pub const LINES_MOST: usize = 50;

/// `POST /v1/kept-tasks`: make a task. The command that records it as `task.created`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateTask {
    /// The run of the task.
    pub run: RunId,
    /// What to do, in short. It has no bound but that of the whole body.
    #[schemars(length(min = 1))]
    #[serde(deserialize_with = "filled")]
    pub title: String,
    /// What to do, in full, or `null`.
    #[serde(default)]
    pub description: Option<String>,
    /// The agent that owns it, or `null` for nobody yet.
    #[serde(default)]
    pub owner: Option<AgentId>,
    /// What says that it is done, line by line.
    #[serde(default, deserialize_with = "bounded")]
    #[schemars(length(max = LINES_MOST))]
    pub checklist: Vec<NewLine>,
    /// The ticket that it mirrors, or `null`.
    #[serde(default)]
    pub ticket: Option<ExternalId>,
}

/// The answer to `kept-tasks.create`: what every command is answered with, and the task that it made.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TaskAccepted {
    /// What every command is answered with.
    #[serde(flatten)]
    pub accepted: Accepted,
    /// The id that the server gave the task.
    pub task: TaskId,
}

/// A new line of a checklist.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewLine {
    /// What has to hold. It has no bound but that of the whole body.
    #[schemars(length(min = 1))]
    pub text: String,
    /// Who ticks it.
    pub by: LineBy,
}

/// Who ticks a line. Serialised with its kind: `{"kind":"agent"}`,
/// `{"kind":"script","command":"cargo test"}`, `{"kind":"verifier","role":"reviewer"}` or
/// `{"kind":"person"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum LineBy {
    /// The agent that owns the task.
    Agent {},
    /// The end of a script with the exit code 0.
    Script {
        /// The command, as a shell takes it.
        #[schemars(length(min = 1))]
        #[serde(deserialize_with = "filled")]
        command: String,
    },
    /// An agent of a role that never owned the task.
    Verifier {
        /// The role.
        role: RoleName,
    },
    /// The person.
    Person {},
}

/// `POST /v1/kept-tasks/{task}/change`: change a task. The command that records it as `task.updated`
/// and `task.retitled`. What is left out stays as it is.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeTask {
    /// The latest event of the task that the client read ([`TaskWords::last`]). Where another one was
    /// written since, the change is `409 command_conflict`: nobody changes what they did not see.
    pub seen: EventId,
    /// Another title.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "said_text"
    )]
    #[schemars(with = "String", length(min = 1))]
    pub title: Option<String>,
    /// Another status.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "said"
    )]
    #[schemars(with = "TaskStatus")]
    pub status: Option<TaskStatus>,
    /// Another owner, or `null` for nobody.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "said"
    )]
    #[schemars(with = "Option<AgentId>")]
    pub owner: Option<Option<AgentId>>,
    /// The whole checklist, in its order: the lines that stay and the new ones. A line that it leaves
    /// out goes, with its tick.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "said_lines"
    )]
    #[schemars(with = "Vec<ChangedLine>", length(max = LINES_MOST))]
    pub checklist: Option<Vec<ChangedLine>>,
}

/// A line of a changed checklist: `{"line":"<id>"}` for one that stays as it is, with its tick, or a
/// new one, `{"text":"...","by":{...}}`. A line is never rewritten: another text is a new line.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum ChangedLine {
    /// A line that stays.
    Stays(StayingLine),
    /// A new line.
    New(NewLine),
}

/// A line that stays as it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StayingLine {
    /// The line.
    pub line: ChecklistItemId,
}

/// `POST /v1/kept-tasks/{task}/lines/{line}/tick`: tick a line. The command that records it as
/// `task.item_checked`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TickLine {
    /// The latest event of the task that the client had read when it judged the line
    /// ([`TaskWords::last`]). Events that came since take nothing from the tick, but where the task was
    /// taken back from `done` or the line was ticked since, it is `409 command_conflict`: the work of before
    /// was judged, or another tick came before it. So is one that is no event of the task.
    pub seen: EventId,
    /// What shows that it holds.
    #[serde(deserialize_with = "object")]
    pub evidence: TickEvidence,
}

/// The evidence that a command gives. Serialised with its kind: `{"kind":"agent","commit":"<sha>"}` or
/// `{"kind":"verifier","review":"..."}`. That of a script and that of the person come by no command.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TickEvidence {
    /// The owner says that it holds.
    Agent {
        /// The commit that did the work, by its hash, or `null`.
        #[serde(default)]
        commit: Option<ExternalId>,
    },
    /// A verifier found that it holds.
    Verifier {
        /// Its review.
        #[schemars(length(min = 1))]
        #[serde(deserialize_with = "filled")]
        review: String,
    },
}

/// `POST /v1/kept-tasks/{task}/lines/{line}/untick`: take the tick of a line back. The command that
/// records it as `task.item_unchecked`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UntickLine {
    /// The tick, by its event ([`LineWords::tick`]). One that no longer counts is
    /// `409 command_conflict`.
    pub tick: EventId,
}

/// The texts of a task: `GET /v1/kept-tasks/{task}/words`. A text that the server does not hold, or
/// cannot sanitise, is `null`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct TaskWords {
    /// The task.
    pub task: TaskId,
    /// Its latest event, which [`ChangeTask::seen`] and [`TickLine::seen`] take.
    pub last: EventId,
    /// Its title.
    pub title: Option<Words>,
    /// Its description.
    pub description: Option<Words>,
    /// Its lines, in their order.
    pub lines: Vec<LineWords>,
}

/// The texts of a line.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct LineWords {
    /// The line.
    pub line: ChecklistItemId,
    /// What has to hold.
    pub text: Option<Words>,
    /// The command of its script. It is `null` for a line that no script ticks, and also for one of a script
    /// whose command the server does not hold or cannot sanitise: which of the two it is says the `by` of the
    /// line in `GET /v1/tasks`.
    pub command: Option<Words>,
    /// The event that ticked it, or `null` for an open line.
    pub tick: Option<EventId>,
    /// What the tick gives to read: what the script printed or what the verifier wrote, or `null`.
    pub evidence: Option<Words>,
}

/// Reads a value from an object alone: a reader of Rust takes the list of its values as well, as
/// [`read_body`](super::door::read_body) says of a whole body.
fn object<'de, D: Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<T, D::Error> {
    struct Object<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for Object<T> {
        type Value = T;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an object")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
            T::deserialize(MapAccessDeserializer::new(map))
        }
    }

    deserializer.deserialize_map(Object(PhantomData))
}

/// Reads a value that stands in the body. Where a field is left out no reader runs, so a `null` is read
/// as the type of the value reads it: as nobody for the owner, and refused for every other one.
fn said<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Reads the lines of a checklist, of which there are not more than [`LINES_MOST`].
fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Vec<T>, D::Error> {
    let lines = Vec::deserialize(deserializer)?;
    if lines.len() > LINES_MOST {
        let most = format!("{LINES_MOST} lines or fewer");
        return Err(serde::de::Error::invalid_length(
            lines.len(),
            &most.as_str(),
        ));
    }
    Ok(lines)
}

/// Reads the lines of a checklist that stands in the body.
fn said_lines<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<ChangedLine>>, D::Error> {
    bounded(deserializer).map(Some)
}

/// Reads a text that stands in the body and is not empty.
fn said_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    filled(deserializer).map(Some)
}

/// The fields of both forms of a line, from which the reader makes the one that they give.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LineFields {
    #[serde(default, deserialize_with = "said")]
    line: Option<ChecklistItemId>,
    #[serde(default, deserialize_with = "said_text")]
    text: Option<String>,
    #[serde(default, deserialize_with = "said_by")]
    by: Option<LineBy>,
}

/// Reads who ticks a line, from an object alone.
fn said_by<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<LineBy>, D::Error> {
    object(deserializer).map(Some)
}

impl<'de> Deserialize<'de> for ChangedLine {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match object::<D, LineFields>(deserializer)? {
            LineFields {
                line: Some(line),
                text: None,
                by: None,
            } => Ok(Self::Stays(StayingLine { line })),
            LineFields {
                line: None,
                text: Some(text),
                by: Some(by),
            } => Ok(Self::New(NewLine { text, by })),
            _ => Err(serde::de::Error::custom(
                "a line has its id alone, or its text and who ticks it",
            )),
        }
    }
}

impl<'de> Deserialize<'de> for NewLine {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match ChangedLine::deserialize(deserializer)? {
            ChangedLine::New(line) => Ok(line),
            ChangedLine::Stays(_) => Err(serde::de::Error::custom(
                "a new line has a text and who ticks it, and no id",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    const TASK: &str = "019af463-8f9b-7019-8203-040506070809";
    const RUN: &str = "019af463-8f9b-7006-8203-040506070809";
    const AGENT: &str = "019af463-8f9b-7007-8203-040506070809";
    const LINE: &str = "019af463-8f9b-7020-8203-040506070809";
    const EVENT: &str = "019af463-8f9b-7021-8203-040506070809";

    /// Reads a value from its text, as a server reads a body.
    fn read<T: DeserializeOwned>(value: &Value) -> Result<T, serde_json::Error> {
        serde_json::from_str(&value.to_string())
    }

    /// The value reads, and is written as it was read.
    fn round_trip<T: DeserializeOwned + Serialize>(value: &Value) -> T {
        let read: T = read(value).unwrap_or_else(|why| panic!("{value}: {why}"));
        let written = serde_json::to_value(&read).expect("it is written");
        assert_eq!(&written, value, "it is written as it was read");
        read
    }

    fn lines() -> Value {
        json!([
            { "text": "The tests pass.", "by": { "kind": "script", "command": "cargo test" } },
            { "text": "Nothing severe is found.", "by": { "kind": "verifier", "role": "reviewer" } },
            { "text": "The changelog says it.", "by": { "kind": "agent" } },
            { "text": "It opens in a spreadsheet.", "by": { "kind": "person" } }
        ])
    }

    #[test]
    fn a_task_is_made_of_plain_texts() {
        let made: CreateTask = round_trip(&json!({
            "run": RUN,
            "title": "Write the export",
            "description": null,
            "owner": AGENT,
            "checklist": lines(),
            "ticket": "214"
        }));
        assert_eq!(made.checklist.len(), 4);
        let least: CreateTask = read(&json!({ "run": RUN, "title": "Write the docs" }))
            .expect("a run and a title make a task");
        assert!(
            least.checklist.is_empty() && least.owner.is_none() && least.ticket.is_none(),
            "a task without the optional fields is not read as one with none of them: {least:?}"
        );
    }

    /// A change says what changes. A field that is left out stays, and an owner of `null` is nobody.
    #[test]
    fn a_change_tells_what_is_left_out_from_nobody() {
        let whole: ChangeTask = round_trip(&json!({
            "seen": EVENT,
            "title": "Write the CSV export",
            "status": "in_review",
            "owner": null,
            "checklist": [
                { "line": LINE },
                { "text": "The docs name it.", "by": { "kind": "agent" } }
            ]
        }));
        assert_eq!(whole.owner, Some(None), "nobody owns it from now");
        let [ChangedLine::Stays(stays), ChangedLine::New(new)] =
            whole.checklist.as_deref().expect("a checklist")
        else {
            panic!("a line that stays and a new one: {whole:?}");
        };
        assert_eq!(
            (stays.line.to_string(), &new.by),
            (LINE.to_owned(), &LineBy::Agent {})
        );
        let nothing: ChangeTask = round_trip(&json!({ "seen": EVENT }));
        assert_eq!(
            (
                nothing.title,
                nothing.status,
                nothing.owner,
                nothing.checklist
            ),
            (None, None, None, None)
        );
        let given: ChangeTask = round_trip(&json!({ "seen": EVENT, "owner": AGENT }));
        assert!(
            matches!(given.owner, Some(Some(_))),
            "a change that names an owner is read without it: {given:?}"
        );
    }

    #[test]
    fn a_tick_gives_its_evidence_and_is_taken_back_by_its_event() {
        let tick = |evidence| json!({ "seen": EVENT, "evidence": evidence });
        round_trip::<TickLine>(&tick(json!({ "kind": "agent", "commit": "4f1c2e9" })));
        round_trip::<TickLine>(&tick(json!({ "kind": "verifier", "review": "Sound." })));
        assert!(
            read::<TickLine>(&json!({ "evidence": { "kind": "agent" } })).is_err(),
            "a tick names what it judged"
        );
        round_trip::<UntickLine>(&json!({ "tick": EVENT }));
        for kind in ["script", "person"] {
            assert!(
                read::<TickLine>(&tick(json!({ "kind": kind }))).is_err(),
                "no command says that a {kind} ticked a line"
            );
        }
    }

    /// What each body refuses: a field that it does not name, an empty text, a list of values in the
    /// place of an object, and a line that is neither of the two forms.
    #[test]
    fn a_body_is_read_strictly() {
        let create = |field: &str, value: Value| {
            let mut body = json!({ "run": RUN, "title": "Write the docs" });
            body[field] = value;
            read::<CreateTask>(&body).map(|_| ())
        };
        let change = |field: &str, value: Value| {
            let mut body = json!({ "seen": EVENT });
            body[field] = value;
            read::<ChangeTask>(&body).map(|_| ())
        };
        assert!(
            create("title", json!("Write")).is_ok() && change("title", json!("Write")).is_ok(),
            "a title that is a text is refused, so the cases below say nothing"
        );
        let script = json!({ "kind": "script", "command": "" });
        for (field, value) in [
            ("actor", json!({ "kind": "person" })),
            ("title", json!("")),
            ("title", Value::Null),
            ("checklist", json!([{ "line": LINE }])),
            ("checklist", json!([{ "text": "a" }])),
            (
                "checklist",
                json!([{ "text": "", "by": { "kind": "agent" } }]),
            ),
            ("checklist", json!([{ "text": "a", "by": script }])),
            ("checklist", json!([{ "text": "a", "by": ["agent"] }])),
            ("checklist", json!([["a", { "kind": "agent" }]])),
            ("checklist", Value::Null),
        ] {
            assert!(create(field, value.clone()).is_err(), "{field}: {value}");
        }
        for (field, value) in [
            ("actor", json!({ "kind": "person" })),
            ("seen", Value::Null),
            ("title", json!("")),
            ("title", Value::Null),
            ("status", Value::Null),
            ("status", json!("finished")),
            ("checklist", Value::Null),
            ("checklist", json!([[LINE]])),
            ("checklist", json!([{ "line": LINE, "text": "a" }])),
            (
                "checklist",
                json!([{ "line": LINE, "text": "a", "by": { "kind": "agent" } }]),
            ),
            ("checklist", json!([{}])),
        ] {
            assert!(change(field, value.clone()).is_err(), "{field}: {value}");
        }
        for evidence in [
            json!(["agent", null]),
            json!({ "kind": "verifier", "review": "" }),
        ] {
            let body = json!({ "seen": EVENT, "evidence": evidence });
            assert!(read::<TickLine>(&body).is_err(), "{body}");
        }
        let twice =
            format!(r#"{{"seen":"{EVENT}","checklist":[{{"line":"{LINE}","line":"{LINE}"}}]}}"#);
        assert!(
            serde_json::from_str::<ChangeTask>(&twice).is_err(),
            "a field stands once"
        );
    }

    /// A checklist has 50 lines at the most, in a new task as in a change, and the schema says it.
    #[test]
    fn a_checklist_has_a_bound() {
        let new = json!({ "text": "a", "by": { "kind": "agent" } });
        let made = |count| json!({ "run": RUN, "title": "a", "checklist": vec![&new; count] });
        let stays = json!({ "line": LINE });
        let changed = |count| json!({ "seen": EVENT, "checklist": vec![&stays; count] });
        for (count, reads) in [(LINES_MOST, true), (LINES_MOST + 1, false)] {
            let new = read::<CreateTask>(&made(count)).is_ok();
            let change = read::<ChangeTask>(&changed(count)).is_ok();
            assert_eq!(
                (new, change),
                (reads, reads),
                "{count} lines, in both bodies"
            );
        }
        for schema in [
            schemars::schema_for!(CreateTask),
            schemars::schema_for!(ChangeTask),
        ] {
            let most = schema.as_value().pointer("/properties/checklist/maxItems");
            assert_eq!(most, Some(&json!(50)), "{schema:?}");
        }
    }

    /// The answer to a new task holds that of every command whole, and names the task.
    #[test]
    fn the_answer_to_a_new_task_names_it() {
        let value = json!({ "command": EVENT, "event": EVENT, "cursor": "m1.ab.9", "task": TASK });
        let made: TaskAccepted = round_trip(&value);
        assert_eq!(made.task.to_string(), TASK);
        let every: Accepted = read(&value).expect("a client that knows no more reads it");
        assert_eq!(made.accepted, every);
        let mut unnamed = value;
        unnamed.as_object_mut().expect("an object").remove("task");
        assert!(read::<TaskAccepted>(&unnamed).is_err(), "it always says it");
    }

    #[test]
    fn the_words_say_what_a_command_names() {
        let words = json!({ "text": "Write the export", "cut": false });
        let value = json!({
            "task": TASK,
            "last": EVENT,
            "title": words,
            "description": null,
            "lines": [{
                "line": LINE,
                "text": words,
                "command": { "text": "cargo test", "cut": false },
                "tick": EVENT,
                "evidence": { "text": "ok", "cut": true }
            }]
        });
        round_trip::<TaskWords>(&value);
        let mut later = value.clone();
        later["later"] = json!(1);
        let read: TaskWords = read(&later).expect("a name of a later revision is read");
        assert_eq!(serde_json::to_value(read).expect("it is written"), value);
    }
}
