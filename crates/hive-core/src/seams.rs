//! The seams of `docs/later.md` that the domain types can hold, as tests: an actor on every
//! command and every answer, no counter as an id, and no machine path in a brief.
//!
//! Each seam is cheap to keep now and expensive to add later, and each is easy to break with a
//! change that looks harmless. So each is held by a test that fails where a new kind, a new id
//! type or a new field breaks it, and every check names every breach it finds, not only the first.
//! What a seam cannot hold is said where it is held: whether a new kind is a command is its
//! author's choice, where the random bytes of a made id come from is its maker's, and a path
//! written into the words of a body is not seen.

use std::path::{Path, PathBuf};

use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::TestRunner;
use regex::Regex;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::event::artifact::WorkspacePath;
use crate::event::{
    Data, EventError, EventFields, EventId, EventKey, KindName, ReadEvent, ReportKey, Source, Who,
};
use crate::finding::{FindingId, ProposalId};
use crate::id::{
    AccountId, AgentId, ExternalId, NodeId, PersonId, ProjectId, RunId, SessionId, StepId, TurnId,
    WorkspaceId,
};
use crate::name::HarnessName;
use crate::needs::NeedsYouId;
use crate::strategy::{config, examples, id};
use crate::task::{ChecklistItemId, TaskId};

/// The kinds that are a command or an answer every time: someone gave each of them, and its
/// envelope names who. This is the one place that names them, beside [`REPORTS_OF_WHO`]. Each
/// declares that it needs its actor ([`Who::Needed`]), and every kind that declares so is named
/// here or there.
///
/// A kind of [`Who::Either`] is a command or an answer where its data says so, such as a session
/// that a person stopped, and an observation otherwise. Its own check holds each case, and the
/// table of kinds holds which kinds of actor it admits.
///
/// The list keeps a kind from losing its actor unnoticed: a kind named here that stops declaring
/// that it needs one fails the test. Whether a new kind is a command is its author's choice of
/// `WHO`, which no test can make: a command declared [`Who::Either`] is not named here, and is
/// not seen.
const COMMANDS_AND_ANSWERS: [&str; 8] = [
    "run.started",
    "schedule.fired",
    "needs_you.answered",
    "plan.question_answered",
    "plan.approved",
    "plan.rejected",
    "analysis.proposal_decided",
    "loop.iteration",
];

/// The kinds that declare that they need their actor and are no command or answer: a source's
/// report that names who did something, such as who prompted a turn. Named apart, in the same
/// place, so that [`COMMANDS_AND_ANSWERS`] says what it is.
const REPORTS_OF_WHO: [&str; 1] = ["turn.reported"];

/// An actor on every command and every answer: every kind named a command or an answer, or a
/// report of who, needs its actor, every kind that needs its actor is named in one of the two
/// lists and in no more than one, and an event of each without an actor is refused when it is
/// made and kept unread, by its rule, when it is read.
#[test]
fn every_command_and_every_answer_names_its_actor() {
    let mut breaches = Vec::new();
    let examples = examples();
    for event in &examples {
        let name = event.data.name();
        let needed = event.data.who() == Who::Needed;
        let command = COMMANDS_AND_ANSWERS.contains(&name);
        let report = REPORTS_OF_WHO.contains(&name);
        let named = command || report;
        if command && report {
            breaches.push(format!(
                "{name}: named both a command or an answer and a report of who"
            ));
        }
        if needed != named {
            breaches.push(format!(
                "{name}: named a command, an answer or a report of who {named}, needs its actor {needed}"
            ));
        }
        if !named {
            continue;
        }
        let fields = EventFields {
            actor: None,
            ..event.clone().into_fields()
        };
        if crate::event::Event::new(fields.clone()) != Err(EventError::NoActor) {
            breaches.push(format!("{name}: made without an actor"));
        }
        let text = serde_json::to_string(&fields).unwrap();
        match text.parse::<ReadEvent>() {
            Ok(ReadEvent::Unread(unread)) if *unread.error() == EventError::NoActor => {}
            _ => breaches.push(format!("{name}: read without an actor")),
        }
    }
    for name in COMMANDS_AND_ANSWERS.iter().chain(&REPORTS_OF_WHO) {
        if !Data::KINDS.contains(name) {
            breaches.push(format!("{name}: no kind of this build"));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// The made ids of a type and its derived ids, each as the UUID's text.
type Ids = (Vec<String>, Vec<String>);

/// Whether an id type reads a value.
type Reader = fn(Value) -> bool;

/// Every id type of the crate, by its name, with 64 of its made ids and, where it has them, its
/// derived ids, each as the UUID's text.
fn every_id() -> Vec<(&'static str, Ids)> {
    let made = |ids: &dyn Fn(&mut TestRunner) -> String| -> Vec<String> {
        let mut runner = TestRunner::new(config());
        (0..64).map(|_| ids(&mut runner)).collect()
    };
    macro_rules! made {
        ($name:ident) => {
            made(&|runner: &mut TestRunner| {
                id($name::new)
                    .new_tree(runner)
                    .unwrap()
                    .current()
                    .to_string()
            })
        };
    }
    let session = SessionId::new(crate::time::Timestamp::MIN, [7; 10]);
    let task = TaskId::new(crate::time::Timestamp::MIN, [8; 10]);
    let node = NodeId::new(crate::time::Timestamp::MIN, [9; 10]);
    let harness_id = ExternalId::try_from("toolu_01".to_owned()).unwrap();
    let harness: HarnessName = "claude-code".parse().unwrap();
    let event = EventId::derived(&EventKey {
        session,
        kind: KindName::known("tool.called"),
        harness_id: harness_id.clone(),
    });
    let report = EventId::reported(&ReportKey {
        about: event,
        kind: KindName::known("tool.reported"),
        source: Source::Hook,
    });
    let with = |made: Vec<String>, derived: &[String]| (made, derived.to_vec());
    vec![
        ("ProjectId", (made!(ProjectId), Vec::new())),
        (
            "RunId",
            with(made!(RunId), &[RunId::derived(session).to_string()]),
        ),
        (
            "AgentId",
            with(
                made!(AgentId),
                &[
                    AgentId::derived(session).to_string(),
                    AgentId::worker(session, &harness_id).to_string(),
                ],
            ),
        ),
        (
            "SessionId",
            with(
                made!(SessionId),
                &[
                    SessionId::derived(&harness, None, &harness_id).to_string(),
                    SessionId::derived(&harness, Some(node), &harness_id).to_string(),
                ],
            ),
        ),
        (
            "TurnId",
            with(
                made!(TurnId),
                &[TurnId::derived(session, &harness_id).to_string()],
            ),
        ),
        (
            "StepId",
            with(
                made!(StepId),
                &[StepId::derived(session, &harness_id).to_string()],
            ),
        ),
        (
            "WorkspaceId",
            with(
                made!(WorkspaceId),
                &[WorkspaceId::derived(node, &harness_id).to_string()],
            ),
        ),
        ("NodeId", (made!(NodeId), Vec::new())),
        ("AccountId", (made!(AccountId), Vec::new())),
        ("PersonId", (made!(PersonId), Vec::new())),
        (
            "EventId",
            with(made!(EventId), &[event.to_string(), report.to_string()]),
        ),
        ("FindingId", (made!(FindingId), Vec::new())),
        ("ProposalId", (made!(ProposalId), Vec::new())),
        (
            "NeedsYouId",
            with(
                made!(NeedsYouId),
                &[NeedsYouId::derived(session, &harness_id).to_string()],
            ),
        ),
        (
            "TaskId",
            with(
                made!(TaskId),
                &[TaskId::derived(session, &harness_id).to_string()],
            ),
        ),
        (
            "ChecklistItemId",
            with(
                made!(ChecklistItemId),
                &[ChecklistItemId::derived(task, &harness_id).to_string()],
            ),
        ),
    ]
}

/// Whether an id type reads a value.
fn reads<T: DeserializeOwned>(value: Value) -> bool {
    serde_json::from_value::<T>(value).is_ok()
}

/// The names of the id types that the source of the crate defines with `define_id!`, called with a
/// brace, a bracket or a parenthesis, and every call of it that names no type that the scan can
/// read. A listing of a folder is put in order before it is used.
fn defined_ids() -> (Vec<String>, Vec<String>) {
    fn walk(dir: &Path, names: &mut Vec<String>, unread: &mut Vec<String>, by: &[Regex; 2]) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, names, unread, by);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                let read: Vec<String> = by[0]
                    .captures_iter(&text)
                    .map(|found| found[1].to_owned())
                    .collect();
                let calls = by[1].find_iter(&text).count();
                if calls != read.len() {
                    unread.push(format!(
                        "{}: {calls} calls of define_id!, {} read",
                        path.display(),
                        read.len()
                    ));
                }
                names.extend(read);
            }
        }
    }
    let by = [
        Regex::new(
            r"(?m)^[ \t]*define_id![ \t]*[\{\(\[][ \t]*\n?(?:[ \t]*///[^\n]*\n)*[ \t]*([A-Za-z_][A-Za-z0-9_]*)",
        )
        .unwrap(),
        Regex::new(r"(?m)^[ \t]*define_id!").unwrap(),
    ];
    let mut names = Vec::new();
    let mut unread = Vec::new();
    walk(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut names,
        &mut unread,
        &by,
    );
    names.sort();
    (names, unread)
}

/// Lists every id type of the crate once, for the checks of the seam: their names, their readers,
/// and a check at compile time that no id type is made from a counter. None converts from a whole
/// number of any width, with `From` or `TryFrom`, and none has a default, such as an id of zero.
/// Where one did, the call of `check` would match two implementations and not compile.
macro_rules! id_types {
    ($($id:ident),* $(,)?) => {
        /// The names of the id types.
        const ID_TYPES: &[&str] = &[$(stringify!($id)),*];

        /// The readers of the id types, by name.
        fn id_readers() -> Vec<(&'static str, Reader)> {
            vec![$((stringify!($id), reads::<$id>)),*]
        }

        /// Compiles only where no id type is made from a counter.
        fn no_counter() {
            trait NoCounter<By> {
                fn check() {}
            }
            impl<T: ?Sized> NoCounter<()> for T {}
            struct ByDefault;
            impl<T: Default> NoCounter<ByDefault> for T {}
            id_types!(@from u8 U8 u16 U16 u32 U32 u64 U64 u128 U128 usize Usize i8 I8 i16 I16 i32 I32 i64 I64 i128 I128 isize Isize);
            $(<$id as NoCounter<_>>::check();)*
        }
    };
    (@from $($int:ident $by:ident)*) => {
        $(
            struct $by;
            impl<T: From<$int>> NoCounter<($by, [(); 0])> for T {}
            impl<T: TryFrom<$int>> NoCounter<($by, [(); 1])> for T {}
        )*
    };
}

id_types!(
    ProjectId,
    RunId,
    AgentId,
    SessionId,
    TurnId,
    StepId,
    WorkspaceId,
    NodeId,
    AccountId,
    PersonId,
    EventId,
    FindingId,
    ProposalId,
    NeedsYouId,
    TaskId,
    ChecklistItemId,
);

/// No counter as an id: every id type of the crate is listed here, a made id is a UUID of version
/// 7 with its random bytes, a derived id one of version 8, and no id is read from a number, from
/// the text of a number, or from a UUID of another version, such as the nil UUID or a UUID of
/// version 1 or 4. No id type is made from a whole number or has a default (checked when the test
/// is compiled). The exported schema says every id is the text of a UUID.
///
/// A made id takes its random bytes from whoever makes it, since this crate has no source of
/// randomness: the test holds the version and the variant, and not where the bytes came from.
#[test]
fn no_id_is_a_counter() {
    no_counter();
    let mut breaches = Vec::new();
    let ids = every_id();
    let mut listed: Vec<String> = ID_TYPES.iter().map(|name| (*name).to_owned()).collect();
    listed.sort();
    let made: Vec<&str> = ids.iter().map(|(name, _)| *name).collect();
    if made != ID_TYPES {
        breaches.push(format!(
            "the ids made here {made:?} are not the id types {ID_TYPES:?}"
        ));
    }
    let (defined, unread) = defined_ids();
    if listed != defined {
        breaches.push(format!(
            "the id types listed here {listed:?} are not those the source defines {defined:?}"
        ));
    }
    breaches.extend(unread);
    for (name, (made, derived)) in &ids {
        let versions = made
            .iter()
            .map(|text| (text, 7))
            .chain(derived.iter().map(|text| (text, 8)));
        for (text, expected) in versions {
            let uuid = uuid::Uuid::parse_str(text).unwrap();
            let version = uuid.get_version_num();
            if version != expected || uuid.get_variant() != uuid::Variant::RFC4122 {
                breaches.push(format!(
                    "{name}: {text} is of version {version}, not {expected}"
                ));
            }
        }
    }
    let counters = [
        Value::from(7),
        Value::from("7"),
        Value::from("00000000-0000-0000-0000-000000000007"),
        Value::from("00000000-0000-0000-0000-000000000000"),
        Value::from("6ba7b810-9dad-11d1-80b4-00c04fd430c8"),
        Value::from("9f86d081-884c-4d65-9a2f-eaa0c55ad015"),
    ];
    for (name, reads) in id_readers() {
        for counter in &counters {
            if reads(counter.clone()) {
                breaches.push(format!("{name}: reads {counter}"));
            }
        }
    }
    let schema = crate::schema::event().to_value();
    for (name, _) in &ids {
        if let Some(def) = schema["$defs"].get(*name)
            && (def["type"] != "string" || def["format"] != "uuid")
        {
            breaches.push(format!("{name}: the schema says {def}"));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Paths on a machine, which a path inside a workspace refuses: a root, a drive, a share, a path
/// of the device namespace, a way out by `..`, and a backslash form.
const MACHINE_PATHS: [&str; 12] = [
    "/home/someone/work/report.pdf",
    "/",
    "C:\\Users\\someone\\report.pdf",
    "C:/Users/someone/report.pdf",
    "c:report.pdf",
    "\\\\server\\share\\report.pdf",
    "//server/share/report.pdf",
    "\\\\?\\C:\\work",
    "../outside/report.pdf",
    "out/../../etc/passwd",
    "out\\report.pdf",
    "file:///etc/passwd",
];

/// Every text that a schema may hold below this point, as the paths of those that are neither one
/// of a list nor a reference to a body. A reference is followed into `$defs`, and a reference to
/// a body ends the walk there.
fn texts_beside_bodies(schema: &Value, defs: &Value, path: &str, breaches: &mut Vec<String>) {
    let Value::Object(fields) = schema else {
        return;
    };
    if let Some(reference) = fields.get("$ref").and_then(Value::as_str) {
        let name = reference.trim_start_matches("#/$defs/");
        if name != "BodyRef" {
            texts_beside_bodies(&defs[name], defs, &format!("{path}/{name}"), breaches);
        }
    }
    let listed = fields.contains_key("const") || fields.contains_key("enum");
    let text = match &fields.get("type") {
        Some(Value::String(one)) => one == "string",
        Some(Value::Array(several)) => several.iter().any(|one| one == "string"),
        _ => false,
    };
    if text && !listed {
        breaches.push(path.to_owned());
    }
    for (keyword, value) in fields {
        match value {
            Value::Object(map) if matches!(keyword.as_str(), "properties") => {
                for (name, inner) in map {
                    texts_beside_bodies(inner, defs, &format!("{path}/{name}"), breaches);
                }
            }
            Value::Array(items) if matches!(keyword.as_str(), "anyOf" | "oneOf" | "allOf") => {
                for inner in items {
                    texts_beside_bodies(inner, defs, path, breaches);
                }
            }
            inner if matches!(keyword.as_str(), "items" | "additionalProperties") => {
                texts_beside_bodies(inner, defs, &format!("{path}/items"), breaches);
            }
            _ => {}
        }
    }
}

/// No machine path in a brief. A brief, the brief of an agent and the lines of the brief of a
/// plan, holds its words as bodies and nothing else: every text in it is a reference to a body or
/// a word of a list, so a brief has no field that a machine path could go into. The one path that
/// an event carries is a path inside a workspace, which names its workspace by id and refuses
/// every form of a path on a machine, as its exported schema does.
///
/// The test holds the fields that a brief has, not the words of a body: a path written into the
/// text of a body is not seen here.
#[test]
fn no_machine_path_in_a_brief() {
    let mut breaches = Vec::new();
    let schema = crate::schema::event().to_value();
    let defs = &schema["$defs"];
    let briefs = [
        (
            &defs["agent.started"]["properties"]["brief"],
            "agent.started/brief",
        ),
        (&defs["BriefLine"], "BriefLine"),
    ];
    for (brief, path) in briefs {
        if brief.is_null() {
            breaches.push(format!("{path}: no such schema"));
        }
        texts_beside_bodies(brief, defs, path, &mut breaches);
    }
    let pattern = Regex::new(defs["WorkspacePath"]["pattern"].as_str().unwrap()).unwrap();
    let except = Regex::new(defs["WorkspacePath"]["not"]["pattern"].as_str().unwrap()).unwrap();
    for path in MACHINE_PATHS {
        if WorkspacePath::try_from(path.to_owned()).is_ok() {
            breaches.push(format!("a path inside a workspace takes {path:?}"));
        }
        if pattern.is_match(path) && !except.is_match(path) {
            breaches.push(format!(
                "the schema of a path inside a workspace takes {path:?}"
            ));
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}
