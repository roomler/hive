//! The seams of `docs/later.md` that the domain types can hold, as tests: an actor on every
//! command and every answer, a word on who the actor is for every kind that admits one, no counter
//! as an id, and no machine path in a brief, with the folders of a machine in the record of a
//! workspace alone.
//!
//! Each seam is cheap to keep now and expensive to add later, and each is easy to break with a
//! change that looks harmless. So each is held by a test that fails where a new kind, a new id
//! type or a new field breaks it, and every check names every breach it finds, not only the first.
//! What a seam cannot hold is said where it is held: whether a new kind is a command is its
//! author's choice, where the random bytes of a made id come from is its maker's, and a path
//! written into the words of a body is not seen.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::TestRunner;
use regex::Regex;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::event::artifact::WorkspacePath;
use crate::event::tests::{By, CASES, TABLE};
use crate::event::{
    Data, Depth, EventError, EventFields, EventId, EventKey, KindName, ReadEvent, ReportKey,
    Source, Who,
};
use crate::finding::{FindingId, ProposalId};
use crate::id::{
    AccountId, AgentId, ExternalId, LoopId, NodeId, PersonId, ProjectId, RunId, SessionId, StepId,
    TimerId, TurnId, WorkspaceId,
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
const COMMANDS_AND_ANSWERS: [&str; 29] = [
    "run.started",
    "schedule.fired",
    "needs_you.answered",
    "needs_you.deferred",
    "plan.question_answered",
    "plan.approved",
    "plan.rejected",
    "analysis.proposal_decided",
    "loop.iteration",
    "session.interrupted",
    "secret.stored",
    "secret.rotated",
    "secret.scoped",
    "secret.removed",
    "budget.set",
    "needs_you.rules_confirmed",
    "secret.allowed",
    "task.retitled",
    "task.item_unchecked",
    "steer.switched",
    "account.skip_set",
    "account.reordered",
    "template.confirmed",
    "secret.file_allowed",
    "log.loss_accepted",
    "run.bounded",
    "run.paused",
    "run.resumed",
    "run.stopping",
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

/// The doc comments of a kind, by the file they are in and their words: each block of `///` lines
/// whose first line opens with the kind's stored name in backticks and a colon, at the start of a
/// line, as the doc comment of the type of a kind's data or of its `impl Kind` opens.
fn kind_docs(files: &[(PathBuf, String)], name: &str) -> Vec<(PathBuf, String)> {
    let opening = format!("/// `{name}`:");
    let mut docs = Vec::new();
    for (path, text) in files {
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            if !line.starts_with(&opening) {
                continue;
            }
            let mut words = vec![line.trim_start_matches("///").trim()];
            words.extend(
                lines
                    .by_ref()
                    .map_while(|line| line.strip_prefix("///"))
                    .map(str::trim),
            );
            docs.push((path.clone(), words.join(" ")));
        }
    }
    docs
}

/// The kinds of actor that a list of a sentence on the actor names, or the word it does not know.
/// The words are `none`, `a person`, `an agent`, `its own agent`, `another agent`, `a schedule`
/// and `a rule`, joined by commas and a last `or`. `An agent` is the envelope's own agent and
/// another, or another alone where the kind sits above an agent, so that it never names an agent
/// that no envelope of the kind can name as its own.
fn kinds_of_actor(list: &str, most: Depth) -> Result<BTreeSet<By>, String> {
    let mut kinds = BTreeSet::new();
    for word in list.split(", ").flat_map(|part| part.split(" or ")) {
        match word.trim() {
            "none" => kinds.insert(By::Nobody),
            "a person" => kinds.insert(By::Person),
            "an agent" => {
                if most >= Depth::Agent {
                    kinds.insert(By::OwnAgent);
                }
                kinds.insert(By::OtherAgent)
            }
            "its own agent" => kinds.insert(By::OwnAgent),
            "another agent" => kinds.insert(By::OtherAgent),
            "a schedule" => kinds.insert(By::Schedule),
            "a rule" => kinds.insert(By::Rule),
            other => return Err(other.to_owned()),
        };
    }
    Ok(kinds)
}

/// What a kind's doc comment says of its actor, in the sentences of the form that
/// [`every_kind_that_admits_an_actor_says_who_it_is`] reads: the list of the sentence on every
/// event of the kind, and the field, the values and the list of each sentence on a case. A list
/// ends where its sentence ends, or at a colon or a semicolon, after which the sentence may say
/// why.
struct SaidOfActor<'a> {
    /// The lists of the sentences that open with "The actor is".
    every: Vec<&'a str>,
    /// The field, the values and the list of each sentence that opens with "Where its".
    cases: Vec<(&'a str, Vec<&'a str>, &'a str)>,
}

/// The list of a sentence on the actor: its words up to the end of the sentence, a colon or a
/// semicolon.
fn list_of(rest: &str) -> &str {
    let end = rest.find([':', ';']).unwrap_or(rest.len());
    rest[..end].trim_end_matches('.')
}

/// The sentences on the actor of a doc comment.
fn said_of_actor(doc: &str) -> Result<SaidOfActor<'_>, String> {
    let mut said = SaidOfActor {
        every: Vec::new(),
        cases: Vec::new(),
    };
    for sentence in doc.split(". ").map(str::trim_start) {
        if let Some(rest) = sentence.strip_prefix("The actor is ") {
            said.every.push(list_of(rest));
        } else if let Some(rest) = sentence.strip_prefix("Where its `") {
            let malformed = || format!("the sentence \"{sentence}\" has no form that is read");
            let (field, rest) = rest.split_once("` is ").ok_or_else(malformed)?;
            let (values, rest) = rest.split_once(", the actor is ").ok_or_else(malformed)?;
            let values = values
                .split(", ")
                .flat_map(|part| part.split(" or "))
                .map(|value| value.trim().trim_matches('`'))
                .collect();
            said.cases.push((field, values, list_of(rest)));
        }
    }
    Ok(said)
}

/// Who the actor is, for every kind that admits one, and that what the doc says is what the
/// check holds. The doc comment of every kind whose envelope may name an actor, as it needs one
/// ([`Who::Needed`]) or as its data says ([`Who::Either`]), says who that actor is in one sentence
/// of the form "The actor is <list>.", and, for each case of [`CASES`] in which a field of its data
/// narrows the actor, "Where its `<field>` is `<value>`, the actor is <list>.", with the values
/// joined as a list is. A list names the kinds of actor in the words of [`kinds_of_actor`], such
/// as "a person or a rule", or "none" where the event names no actor, and it may go on after a
/// colon or a semicolon with why. The first sentence names what the kind's row of the table of
/// kinds admits, and each sentence on a case what its case admits, and every case has its
/// sentence. The table and the cases are held to the kind's check by its draws in
/// `src/event/tests.rs`, so what the sentence says is held to the check.
///
/// A kind's doc comment is the one that opens with its stored name in backticks and a colon, on
/// the type of its data or on its `impl Kind`, and every kind has exactly one.
#[test]
fn every_kind_that_admits_an_actor_says_who_it_is() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let files = source_files();
    let mut breaches = Vec::new();
    for &(name, _, most, who, _, row) in TABLE {
        let docs = kind_docs(&files, name);
        let [(path, doc)] = docs.as_slice() else {
            breaches.push(format!(
                "{name}: {} doc comments open with `{name}`:, where one does. Open the doc comment of the type of the kind's data, or of its impl Kind where that type lives in another module, with the stored name in backticks and a colon, once",
                docs.len()
            ));
            continue;
        };
        let place = path.strip_prefix(&root).unwrap_or(path).display();
        let said = match said_of_actor(doc) {
            Ok(said) => said,
            Err(why) => {
                breaches.push(format!("{name} ({place}): {why}. Write it as \"Where its `<field>` is `<value>`, the actor is <list>.\""));
                continue;
            }
        };
        if who == Who::Absent {
            if !said.every.is_empty() || !said.cases.is_empty() {
                breaches.push(format!("{name} ({place}): the kind names no actor (Who::Absent), and its doc comment says who the actor is. Say that it names none, in other words"));
            }
            continue;
        }
        let [every] = said.every.as_slice() else {
            breaches.push(format!(
                "{name} ({place}): the kind admits an actor (Who::{who:?}), and {} sentences of its doc comment open with \"The actor is\", where one does. Say in one sentence \"The actor is <list>.\" which kinds of actor its events name, as the row of the kind in TABLE in src/event/tests.rs says; where nobody ever causes an event of the kind, declare Who::Absent instead",
                said.every.len()
            ));
            continue;
        };
        let row: BTreeSet<By> = row.iter().copied().collect();
        match kinds_of_actor(every, most) {
            Ok(kinds) if kinds == row => {}
            Ok(kinds) => breaches.push(format!(
                "{name} ({place}): its doc comment says the actor is \"{every}\", {kinds:?}, and the kind's check admits {row:?}, as its row in TABLE in src/event/tests.rs says. Correct the sentence, or the check and its row"
            )),
            Err(word) => breaches.push(format!(
                "{name} ({place}): \"{word}\" in the sentence on the actor is no word that the test reads. Name the kinds of actor as none, a person, an agent, its own agent, another agent, a schedule or a rule"
            )),
        }
        let mut stated: BTreeSet<(&str, &str)> = BTreeSet::new();
        for (field, values, list) in &said.cases {
            let kinds = match kinds_of_actor(list, most) {
                Ok(kinds) => kinds,
                Err(word) => {
                    breaches.push(format!("{name} ({place}): \"{word}\" in the sentence on its `{field}` is no word that the test reads. Name the kinds of actor as none, a person, an agent, its own agent, another agent, a schedule or a rule"));
                    continue;
                }
            };
            for value in values {
                stated.insert((field, value));
                let case = CASES
                    .iter()
                    .find(|case| case.0 == name && case.1 == *field && case.2.contains(value));
                match case {
                    Some(case) if case.3.iter().copied().collect::<BTreeSet<By>>() == kinds => {}
                    Some(case) => breaches.push(format!(
                        "{name} ({place}): its doc comment says that where its `{field}` is `{value}` the actor is \"{list}\", {kinds:?}, and the check admits {:?}, as CASES in src/event/tests.rs says. Correct the sentence, or the check and its case",
                        case.3
                    )),
                    None => breaches.push(format!(
                        "{name} ({place}): its doc comment says who the actor is where its `{field}` is `{value}`, and CASES in src/event/tests.rs has no such case. Add the case, or take the sentence out"
                    )),
                }
            }
        }
        for case in CASES.iter().filter(|case| case.0 == name) {
            for value in case.2 {
                if !stated.contains(&(case.1, *value)) {
                    breaches.push(format!(
                        "{name} ({place}): where its `{}` is `{value}` the check admits {:?}, and its doc comment says nothing of it. Add the sentence \"Where its `{}` is `{value}`, the actor is <list>.\"",
                        case.1, case.3, case.1
                    ));
                }
            }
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
                &[WorkspaceId::derived(node, harness_id.as_str()).to_string()],
            ),
        ),
        ("NodeId", (made!(NodeId), Vec::new())),
        ("AccountId", (made!(AccountId), Vec::new())),
        ("PersonId", (made!(PersonId), Vec::new())),
        ("LoopId", (made!(LoopId), Vec::new())),
        ("TimerId", (made!(TimerId), Vec::new())),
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

/// Every source file of the crate, by its path and its text, in the order of their paths. A
/// listing of a folder is put in order before it is used.
pub(crate) fn source_files() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, files: &mut Vec<(PathBuf, String)>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                walk(&path, files);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                files.push((path, text));
            }
        }
    }
    let mut files = Vec::new();
    walk(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files
}

/// The names of the id types that the source of the crate defines with `define_id!`, called with a
/// brace, a bracket or a parenthesis, and every call of it that names no type that the scan can
/// read.
fn defined_ids() -> (Vec<String>, Vec<String>) {
    let by = [
        Regex::new(
            r"(?m)^[ \t]*define_id![ \t]*[\{\(\[][ \t]*\n?(?:[ \t]*///[^\n]*\n)*[ \t]*([A-Za-z_][A-Za-z0-9_]*)",
        )
        .unwrap(),
        Regex::new(r"(?m)^[ \t]*define_id!").unwrap(),
    ];
    let mut names = Vec::new();
    let mut unread = Vec::new();
    for (path, text) in source_files() {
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
    LoopId,
    TimerId,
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
/// a word of a list, so a brief has no field that a machine path could go into. The path of a file
/// that an event carries is a path inside a workspace, which names its workspace by id and refuses
/// every form of a path on a machine, as its exported schema does. The folders of a machine are
/// carried by the record of a workspace alone, which is no brief, as
/// [`a_folder_of_a_node_is_carried_by_the_record_of_a_workspace_alone`] holds.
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

/// Whether a schema reaches a type of `$defs` by its name, through every reference below it. A
/// type that the walk has met already is not followed again.
fn reaches(schema: &Value, defs: &Value, target: &str, seen: &mut BTreeSet<String>) -> bool {
    match schema {
        Value::Object(fields) => {
            fields.iter().any(
                |(keyword, value)| match (keyword.as_str(), value.as_str()) {
                    ("$ref", Some(reference)) => {
                        let name = reference.trim_start_matches("#/$defs/");
                        name == target
                            || (seen.insert(name.to_owned())
                                && reaches(&defs[name], defs, target, seen))
                    }
                    _ => reaches(value, defs, target, seen),
                },
            )
        }
        Value::Array(items) => items.iter().any(|item| reaches(item, defs, target, seen)),
        _ => false,
    }
}

/// A folder of a node in one kind alone. A folder is a place of a machine, spelled as its system
/// spells it, and takes any character but the zero byte. The record of a workspace carries it, so
/// that the tree places a workspace from the log alone, and no other kind does: no brief, no body
/// and no resume. The test follows the data of every kind of the exported schema through every type
/// that it refers to, and names every kind beside the record of a workspace that reaches the type
/// of a folder.
#[test]
fn a_folder_of_a_node_is_carried_by_the_record_of_a_workspace_alone() {
    let schema = crate::schema::event().to_value();
    let defs = &schema["$defs"];
    assert!(defs["Folder"].is_object(), "the schema defines no Folder");
    let carriers: Vec<&str> = Data::KINDS
        .iter()
        .copied()
        .filter(|kind| reaches(&defs[*kind], defs, "Folder", &mut BTreeSet::new()))
        .collect();
    assert_eq!(
        carriers,
        ["workspace.recorded"],
        "the kinds that carry a folder of a node. A folder goes into the record of a workspace alone: a file is named by a path inside a workspace, and words go into a body"
    );
}
