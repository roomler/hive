//! The cases of the schema lane of the night: the exported schema of an event held against its
//! reader by a validator from outside (the note of block B03).
//!
//! A case is the text of an event and what the reader of this build says of it, its [`Verdict`].
//! The cases are the golden events of every kind, the events that the generator of each kind
//! draws, and each of those with one value changed at a time, in each way of [`CHANGES`]: left
//! out, added, of another type, at a bound and beyond it. The test of the night writes them as
//! JSON lines to the file that [`OUT_VAR`] names, and `tools/nightly/schema/` checks each text
//! against `crates/hive-core/schema/event.schema.json` and holds the two answers together.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use hive_core::event::{Data, Depth, EventError, ReadEvent, Unread, Who};
use hive_core::strategy::{event_of, generators, runner_of};
use proptest::strategy::{Strategy, ValueTree};
use serde::Serialize;
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// The variable that names the file into which the test of the night writes the cases.
pub const OUT_VAR: &str = "HIVE_SCHEMA_CASES";

/// The events that the generator of each kind draws for the night, which with the golden events
/// and their changes make about 206,000 cases.
pub const PER_KIND: usize = 32;

/// The ways in which a value of an event is changed, one value at a time.
pub const CHANGES: &[&str] = &["left_out", "added", "retyped", "at_bound", "beyond_bound"];

/// The name of the member that a change of the way `added` adds to an object.
pub const ADDED: &str = "added_by_the_schema_lane";

/// What the reader of this build says of the text of an event.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    /// Read in full.
    Read,
    /// Kept whole and unread, with the class of the error and what it says, as `Class: words`.
    Unread {
        /// The class of the error, the name of its variant, then what it says.
        error: String,
    },
    /// No event at all: not an object, or no id of an event.
    NotAnEvent,
}

/// One case of the lane.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct SchemaCase {
    /// Where the event came from: `golden` or `generated`.
    pub source: &'static str,
    /// The kind of the event, as its envelope names it.
    pub kind: Option<String>,
    /// The place of the changed value, as a JSON pointer; none for an event as it came.
    pub path: Option<String>,
    /// The way of the change, one of [`CHANGES`]; none for an event as it came.
    pub change: Option<&'static str>,
    /// The text of the event.
    pub text: String,
    /// What the reader says of it.
    #[serde(flatten)]
    pub verdict: Verdict,
}

/// The class under which the lane names a depth that breaks the kind's own [`Data::depth`]: a rule
/// that every event of the kind keeps, whatever its data, and that the exported schema states.
pub const KIND_DEPTH: &str = "KindDepth";

/// The class under which the lane names an actor that breaks the kind's own [`Data::who`]: a rule
/// that every event of the kind keeps, whatever its data, and that the exported schema states.
pub const KIND_ACTOR: &str = "KindActor";

/// What every kind declares, by its name: its least and its most depth, and whether it names its
/// actor.
type Declared = BTreeMap<&'static str, ((Depth, Depth), Who)>;

/// What every kind declares, read from one event that the generator of the kind draws.
fn declared() -> &'static Declared {
    static DECLARED: OnceLock<Declared> = OnceLock::new();
    DECLARED.get_or_init(|| {
        generators()
            .into_iter()
            .map(|generator| {
                let data: Data = generator
                    .data
                    .new_tree(&mut runner_of(generator.name))
                    .expect("every kind has data")
                    .current();
                (generator.name, (data.depth(), data.who()))
            })
            .collect()
    })
}

/// The name of the variant of an error of the reader.
fn variant(error: &EventError) -> String {
    format!("{error:?}")
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect()
}

/// The class of the error that keeps a text unread: the name of its variant, but [`KIND_DEPTH`]
/// and [`KIND_ACTOR`] for a depth or an actor that breaks what the kind itself declares. The
/// reader gives both the same error as a depth or an actor that the data of a kind asks for, so
/// the classes `TooShallow`, `TooDeep`, `NoActor` and `Actor` keep only the rules across the
/// envelope and the data.
fn class_of(unread: &Unread) -> String {
    let error = unread.error();
    let class = variant(error);
    if !matches!(
        error,
        EventError::TooShallow | EventError::TooDeep | EventError::NoActor | EventError::Actor
    ) {
        return class;
    }
    let kind = unread.kind().expect("a rule of a kind names the kind");
    let &((least, most), who) = declared()
        .get(kind.as_str())
        .expect("every kind that this build reads has a generator");
    let depth = [
        unread.run().is_some(),
        unread.agent().is_some(),
        unread.session().is_some(),
        unread.turn().is_some(),
    ]
    .iter()
    .take_while(|present| **present)
    .count();
    let depth = [
        Depth::Installation,
        Depth::Run,
        Depth::Agent,
        Depth::Session,
        Depth::Turn,
    ][depth];
    let actor = serde_json::from_str::<Value>(unread.text())
        .ok()
        .and_then(|event| event.get("actor").cloned())
        .is_some_and(|actor| !actor.is_null());
    if depth < least || depth > most {
        KIND_DEPTH.to_owned()
    } else if matches!((who, actor), (Who::Needed, false) | (Who::Absent, true)) {
        KIND_ACTOR.to_owned()
    } else {
        class
    }
}

/// What the reader of this build says of a text.
pub fn verdict(text: &str) -> Verdict {
    let Ok(raw) = RawValue::from_string(text.to_owned()) else {
        return Verdict::NotAnEvent;
    };
    match ReadEvent::from_text(raw) {
        Ok(ReadEvent::Read(_)) => Verdict::Read,
        Ok(ReadEvent::Unread(unread)) => Verdict::Unread {
            error: format!("{}: {}", class_of(&unread), unread.error()),
        },
        Err(_) => Verdict::NotAnEvent,
    }
}

/// The folder of the golden events of `hive-core`.
fn golden_folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hive-core/golden")
}

/// The golden events of the current version of every kind, as their texts, in the order of the
/// names of the kinds.
pub fn golden() -> Vec<String> {
    let mut kinds: Vec<_> = fs::read_dir(golden_folder())
        .expect("the golden events of hive-core are there")
        .map(|entry| entry.expect("a folder of a kind").path())
        .filter(|path| path.is_dir())
        .collect();
    kinds.sort();
    let mut texts = Vec::new();
    for kind in kinds {
        let current = fs::read_dir(&kind)
            .expect("the golden files of a kind")
            .filter_map(|entry| {
                let name = entry.ok()?.file_name().into_string().ok()?;
                let version: u32 = name
                    .strip_prefix('v')?
                    .strip_suffix(".jsonl")?
                    .parse()
                    .ok()?;
                Some(version)
            })
            .max()
            .expect("a kind has a golden file");
        let text = fs::read_to_string(kind.join(format!("v{current}.jsonl")))
            .expect("a golden file reads");
        texts.extend(
            text.lines()
                .filter(|l| !l.trim().is_empty())
                .map(str::to_owned),
        );
    }
    texts
}

/// `count` events of every kind, drawn by the generator of the kind from a runner seeded by its
/// name, as their texts.
pub fn generated(count: usize) -> Vec<String> {
    let mut texts = Vec::new();
    for generator in generators() {
        let strategy = event_of(generator.data);
        let mut runner = runner_of(generator.name);
        for _ in 0..count {
            let event = strategy
                .new_tree(&mut runner)
                .expect("every kind has an event that keeps every rule")
                .current();
            texts.push(serde_json::to_string(&event).expect("an event is written"));
        }
    }
    texts
}

/// A value of another JSON type than the one given.
fn retyped(value: &Value) -> Value {
    match value {
        Value::Number(_) => Value::String("0".into()),
        Value::String(_) => Value::from(0),
        Value::Bool(b) => Value::String(b.to_string()),
        Value::Null => Value::from(0),
        Value::Array(_) => Value::Object(Map::new()),
        Value::Object(_) => Value::Array(Vec::new()),
    }
}

/// The tops that a whole number is tried at, each as the value at it and the value beyond it: the
/// top of a 32-bit number, 2^32 - 1, and the top of a whole number that JSON keeps exact, 2^53 - 1.
/// The maxima of the exported schema are these and smaller ones of a field's own, such as 599.
pub const TOPS: &[(u64, u64)] = &[
    (4_294_967_295, 4_294_967_296),
    (9_007_199_254_740_991, 9_007_199_254_740_992),
];

/// The values at the bounds of the type of the value given and beyond them, as (way, value): for
/// a number 0 and -1 (or 2^64 for a negative number), and for a whole number from 0 also each of
/// [`TOPS`]; for a text the empty text and a text of 4,097 letters; for a list the empty list and
/// a list of 1,025 copies of its first item. Other types have no bound.
fn bounds(value: &Value) -> Vec<(&'static str, Value)> {
    match value {
        Value::Number(n) => {
            let beyond = if n.as_f64().is_some_and(|f| f < 0.0) {
                serde_json::from_str("18446744073709551616").expect("a number")
            } else {
                Value::from(-1)
            };
            let mut out = vec![("at_bound", Value::from(0)), ("beyond_bound", beyond)];
            if n.is_u64() {
                for &(at, beyond) in TOPS {
                    out.push(("at_bound", Value::from(at)));
                    out.push(("beyond_bound", Value::from(beyond)));
                }
            }
            out
        }
        Value::String(_) => vec![
            ("at_bound", Value::String(String::new())),
            ("beyond_bound", Value::String("x".repeat(4097))),
        ],
        Value::Array(items) => vec![
            ("at_bound", Value::Array(Vec::new())),
            (
                "beyond_bound",
                Value::Array(vec![items.first().cloned().unwrap_or(Value::Null); 1025]),
            ),
        ],
        Value::Bool(_) | Value::Null | Value::Object(_) => Vec::new(),
    }
}

/// Every place of a value, as JSON pointers, each before its children.
fn places(value: &Value, at: &str, out: &mut Vec<String>) {
    out.push(at.to_owned());
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                let key = key.replace('~', "~0").replace('/', "~1");
                places(child, &format!("{at}/{key}"), out);
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                places(child, &format!("{at}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// The parent of a place and the last step to it.
fn split(place: &str) -> Option<(&str, String)> {
    let (parent, last) = place.rsplit_once('/')?;
    Some((parent, last.replace("~1", "/").replace("~0", "~")))
}

/// Each change of one value of an event, as (place, way, the changed event).
pub fn changes(event: &Value) -> Vec<(String, &'static str, Value)> {
    let mut all = Vec::new();
    places(event, "", &mut all);
    let mut out = Vec::new();
    for place in all {
        let value = event.pointer(&place).expect("a place of the event").clone();
        let mut with = |way: &'static str, change: &dyn Fn(&mut Value)| {
            let mut changed = event.clone();
            change(&mut changed);
            out.push((place.clone(), way, changed));
        };
        if let Some((parent, last)) = split(&place) {
            with("left_out", &|e| match e.pointer_mut(parent) {
                Some(Value::Object(map)) => {
                    map.remove(&last);
                }
                Some(Value::Array(items)) => {
                    items.remove(last.parse::<usize>().expect("an index"));
                }
                _ => unreachable!("the parent of a place holds it"),
            });
        }
        if value.is_object() {
            with("added", &|e| {
                if let Some(Value::Object(map)) = e.pointer_mut(&place) {
                    map.insert(ADDED.into(), Value::Null);
                }
            });
        }
        if !place.is_empty() {
            with("retyped", &|e| {
                *e.pointer_mut(&place).expect("the place") = retyped(&value)
            });
            for (way, bound) in bounds(&value) {
                with(way, &|e| {
                    *e.pointer_mut(&place).expect("the place") = bound.clone()
                });
            }
        }
    }
    out
}

/// The case of a text, as it came or changed.
fn case(
    source: &'static str,
    text: String,
    path: Option<String>,
    change: Option<&'static str>,
) -> SchemaCase {
    let kind = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v.get("kind").and_then(Value::as_str).map(str::to_owned));
    let verdict = verdict(&text);
    SchemaCase {
        source,
        kind,
        path,
        change,
        text,
        verdict,
    }
}

/// Every case of the lane: the golden events and `count` generated events of every kind, each as
/// it came and with each of its values changed once in each way.
pub fn cases(count: usize) -> Vec<SchemaCase> {
    let mut out = Vec::new();
    let sources = golden()
        .into_iter()
        .map(|t| ("golden", t))
        .chain(generated(count).into_iter().map(|t| ("generated", t)));
    for (source, text) in sources {
        let event: Value = serde_json::from_str(&text).expect("an event is JSON");
        for (place, way, changed) in changes(&event) {
            out.push(case(source, changed.to_string(), Some(place), Some(way)));
        }
        out.push(case(source, text, None, None));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_golden_event_is_read() {
        let golden = golden();
        assert!(
            golden.len() > 70,
            "the golden events are read: {}",
            golden.len()
        );
        for text in &golden {
            assert_eq!(
                verdict(text),
                Verdict::Read,
                "a golden event is read: {text}"
            );
        }
        assert_eq!(verdict("[1]"), Verdict::NotAnEvent);
        assert_eq!(verdict("{"), Verdict::NotAnEvent);
    }

    #[test]
    fn every_value_of_a_golden_event_is_changed_once_in_each_way() {
        let event = json!({ "a": 1, "b": { "c": "x" }, "d": [true], "e": -2, "f": 0.5 });
        let got: Vec<(String, &str)> = changes(&event)
            .into_iter()
            .map(|(place, way, _)| (place, way))
            .collect();
        let want: Vec<(String, &str)> = [
            ("", "added"),
            ("/a", "left_out"),
            ("/a", "retyped"),
            ("/a", "at_bound"),
            ("/a", "beyond_bound"),
            ("/a", "at_bound"),
            ("/a", "beyond_bound"),
            ("/a", "at_bound"),
            ("/a", "beyond_bound"),
            ("/b", "left_out"),
            ("/b", "added"),
            ("/b", "retyped"),
            ("/b/c", "left_out"),
            ("/b/c", "retyped"),
            ("/b/c", "at_bound"),
            ("/b/c", "beyond_bound"),
            ("/d", "left_out"),
            ("/d", "retyped"),
            ("/d", "at_bound"),
            ("/d", "beyond_bound"),
            ("/d/0", "left_out"),
            ("/d/0", "retyped"),
            ("/e", "left_out"),
            ("/e", "retyped"),
            ("/e", "at_bound"),
            ("/e", "beyond_bound"),
            ("/f", "left_out"),
            ("/f", "retyped"),
            ("/f", "at_bound"),
            ("/f", "beyond_bound"),
        ]
        .into_iter()
        .map(|(p, w)| (p.to_owned(), w))
        .collect();
        assert_eq!(got, want);
        // A whole number from 0 is tried at 0 and at each top, and beyond each; a negative number
        // and a fraction only at 0 and beyond.
        let tried = |at: &str| -> Vec<String> {
            changes(&event)
                .into_iter()
                .filter(|(place, way, _)| place == at && way.ends_with("_bound"))
                .map(|(_, _, changed)| changed.pointer(at).expect("the place").to_string())
                .collect()
        };
        assert_eq!(
            tried("/a"),
            [
                "0",
                "-1",
                "4294967295",
                "4294967296",
                "9007199254740991",
                "9007199254740992"
            ]
        );
        assert_eq!(tried("/e"), ["0", "1.8446744073709552e+19"]);
        assert_eq!(tried("/f"), ["0", "-1"]);
        // Each change changes the one value and no other.
        for (place, way, changed) in changes(&event) {
            match way {
                "left_out" => {
                    assert!(changed.pointer(&place).is_none() || place.starts_with("/d/"))
                }
                "added" => assert_eq!(
                    changed.pointer(&format!("{place}/{ADDED}")),
                    Some(&Value::Null)
                ),
                _ => assert_ne!(
                    changed.pointer(&place),
                    event.pointer(&place),
                    "{place} {way}"
                ),
            }
        }
        // A golden event gives a case for each change, and itself.
        let text = golden().into_iter().next().expect("a golden event");
        let event: Value = serde_json::from_str(&text).expect("JSON");
        let all = changes(&event);
        for way in CHANGES {
            assert!(
                all.iter().any(|(_, w, _)| w == way),
                "the way {way} is tried"
            );
        }
        assert!(
            all.iter()
                .any(|(_, _, changed)| verdict(&changed.to_string()) != Verdict::Read)
        );
    }

    #[test]
    fn a_case_is_one_line_of_json_with_its_verdict_beside_it() {
        let read = case("golden", golden().remove(0), None, None);
        let line = serde_json::to_string(&read).expect("a case is written");
        assert!(line.contains(r#""verdict":"read""#), "{line}");
        let unread = case(
            "golden",
            r#"{"id":1}"#.into(),
            Some("/id".into()),
            Some("retyped"),
        );
        let value = serde_json::to_value(&unread).expect("a case is written");
        assert_eq!(value["change"], "retyped");
        assert_ne!(value["verdict"], "read");
    }

    /// The class of a text that the reader keeps unread, or none.
    fn class(text: &str) -> Option<String> {
        match verdict(text) {
            Verdict::Unread { error } => error.split_once(':').map(|(c, _)| c.to_owned()),
            _ => None,
        }
    }

    #[test]
    fn a_depth_or_an_actor_that_the_kind_declares_is_named_apart_from_the_rules_across_fields() {
        let golden: Vec<Value> = golden()
            .iter()
            .map(|t| serde_json::from_str(t).expect("JSON"))
            .collect();
        let deepest = golden
            .iter()
            .find(|e| !e["turn"].is_null())
            .expect("a golden event in a turn");
        let someone = golden
            .iter()
            .find(|e| !e["actor"].is_null())
            .expect("a golden event with an actor");
        let mut seeded = [0; 3];
        for event in &golden {
            let kind = event["kind"].as_str().expect("a kind");
            let &((least, most), who) = declared().get(kind).expect("a declared kind");
            // No id of the tree, where the kind sits in a run or deeper.
            if least > Depth::Installation {
                let mut shallow = event.clone();
                for id in ["run", "agent", "session", "turn"] {
                    shallow[id] = Value::Null;
                }
                assert_eq!(
                    class(&shallow.to_string()).as_deref(),
                    Some(KIND_DEPTH),
                    "{kind}"
                );
                seeded[0] += 1;
            }
            // Every id of the tree, where the kind sits above a turn.
            if most < Depth::Turn {
                let mut deep = event.clone();
                for id in ["run", "agent", "session", "turn"] {
                    deep[id] = deepest[id].clone();
                }
                assert_eq!(
                    class(&deep.to_string()).as_deref(),
                    Some(KIND_DEPTH),
                    "{kind}"
                );
                seeded[1] += 1;
            }
            // No actor where the kind names one, an actor where it names none.
            let actor = match who {
                Who::Needed => Some(Value::Null),
                Who::Absent => Some(someone["actor"].clone()),
                Who::Either => None,
            };
            if let Some(actor) = actor {
                let mut other = event.clone();
                other["actor"] = actor;
                assert_eq!(
                    class(&other.to_string()).as_deref(),
                    Some(KIND_ACTOR),
                    "{kind}"
                );
                seeded[2] += 1;
            }
        }
        assert!(
            seeded.iter().all(|n| *n > 0),
            "each rule is seeded: {seeded:?}"
        );
        // The three faults of the review of the lane: each changed event breaks what its kind
        // declares, which the schema states, so the judge cannot explain it.
        for (kind, place) in [
            ("model_request.completed", "/session"),
            ("agent.finished", "/agent"),
            ("schedule.fired", "/actor"),
        ] {
            let event = golden
                .iter()
                .find(|e| e["kind"] == kind)
                .expect("a golden event of the kind");
            let mut changed = event.clone();
            *changed.pointer_mut(place).expect("the place") = Value::Null;
            if place != "/actor" {
                changed["turn"] = Value::Null;
                if place == "/agent" {
                    changed["session"] = Value::Null;
                }
            }
            let got = class(&changed.to_string());
            assert!(
                got.as_deref() == Some(KIND_DEPTH) || got.as_deref() == Some(KIND_ACTOR),
                "{kind} {place}: {got:?}"
            );
        }
    }

    /// Whether an error of the reader is one of form, which the exported schema states, or else a
    /// rule across fields, which it cannot state. A new error is sorted here before the kit builds.
    fn of_form(error: &EventError) -> bool {
        match error {
            EventError::KindName
            | EventError::VersionZero
            | EventError::NoUpcast(_)
            | EventError::Data { .. }
            | EventError::Envelope(_)
            | EventError::UnknownKind
            | EventError::NotVersion
            | EventError::LaterVersion
            | EventError::NoParts
            | EventError::Attempt
            | EventError::Status
            | EventError::Scope => true,
            EventError::TreeGap
            | EventError::TooShallow
            | EventError::TooDeep
            | EventError::NoActor
            | EventError::Actor
            | EventError::Id
            | EventError::Spine(_)
            | EventError::Duplicate
            | EventError::SessionId
            | EventError::Worker
            | EventError::Mirror
            | EventError::Launch
            | EventError::SameModel
            | EventError::Door
            | EventError::Match
            | EventError::Needs(_)
            | EventError::Task(_)
            | EventError::Passed
            | EventError::Plan(_)
            | EventError::Question
            | EventError::Finding(_)
            | EventError::Step
            | EventError::Iteration
            | EventError::Rung
            | EventError::Firing
            | EventError::Profile
            | EventError::Message
            | EventError::Artifact
            | EventError::Workspace
            | EventError::Import
            | EventError::Defined
            | EventError::Timer => false,
        }
    }

    /// The text of every source file of `hive-core`, where the reader writes its messages.
    fn sources_of_the_reader() -> String {
        fn walk(folder: &std::path::Path, text: &mut String) {
            for entry in fs::read_dir(folder).expect("a folder of the sources") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    walk(&path, text);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    text.push_str(&fs::read_to_string(&path).expect("a source reads"));
                }
            }
        }
        let mut text = String::new();
        walk(&golden_folder().join("../src"), &mut text);
        text
    }

    #[test]
    fn the_rules_across_fields_of_the_lane_explain_no_error_of_form() {
        let errors = [
            EventError::KindName,
            EventError::VersionZero,
            EventError::NoUpcast("a.kind"),
            EventError::Data {
                kind: "a.kind",
                reason: String::new(),
            },
            EventError::Envelope(String::new()),
            EventError::UnknownKind,
            EventError::NotVersion,
            EventError::LaterVersion,
            EventError::TreeGap,
            EventError::TooShallow,
            EventError::TooDeep,
            EventError::NoActor,
            EventError::Actor,
            EventError::Id,
            EventError::Duplicate,
            EventError::SessionId,
            EventError::Worker,
            EventError::Mirror,
            EventError::Launch,
            EventError::NoParts,
            EventError::Attempt,
            EventError::Status,
            EventError::SameModel,
            EventError::Door,
            EventError::Match,
            EventError::Passed,
            EventError::Question,
            EventError::Step,
            EventError::Iteration,
            EventError::Rung,
            EventError::Firing,
            EventError::Profile,
            EventError::Message,
            EventError::Artifact,
            EventError::Workspace,
            EventError::Import,
            EventError::Defined,
            EventError::Timer,
            EventError::Scope,
        ];
        let mut form: Vec<String> = errors.iter().filter(|e| of_form(e)).map(variant).collect();
        form.extend([KIND_DEPTH.to_owned(), KIND_ACTOR.to_owned()]);
        assert_eq!(
            form,
            [
                "KindName",
                "VersionZero",
                "NoUpcast",
                "Data",
                "Envelope",
                "UnknownKind",
                "NotVersion",
                "LaterVersion",
                "NoParts",
                "Attempt",
                "Status",
                "Scope",
                KIND_DEPTH,
                KIND_ACTOR,
            ]
        );
        let mut rules: Vec<String> = errors.iter().filter(|e| !of_form(e)).map(variant).collect();
        // The errors that hold an error of their own, each a rule across fields.
        rules.extend(["Spine", "Needs", "Task", "Plan", "Finding"].map(str::to_owned));
        let file = golden_folder().join("../../../tools/nightly/schema/rules.json");
        let lane: Value =
            serde_json::from_str(&fs::read_to_string(&file).expect("rules.json reads"))
                .expect("rules.json is JSON");
        let classes = lane["classes"].as_object().expect("the classes");
        for class in classes.keys() {
            assert!(
                !form.contains(class),
                "{class} is a class of form, which the schema states: rules.json explains it whole"
            );
            assert!(rules.contains(class), "{class} is no class of the reader");
        }
        let sources = sources_of_the_reader();
        let words = lane["words"].as_object().expect("the words");
        for (class, words) in words {
            assert!(
                form.contains(class),
                "{class} is explained by its words only where it also holds errors of form"
            );
            for word in words.as_object().expect("the words of a class").keys() {
                assert!(
                    sources.contains(&format!("\"{word}\"")),
                    "the words {word:?} of {class} are no message that the reader writes"
                );
            }
        }
    }

    /// The cases of the night, written as JSON lines to the file that [`OUT_VAR`] names.
    #[test]
    #[ignore = "every night: the schema lane writes about 206,000 cases for the validator"]
    fn the_cases_of_the_schema() {
        let out = std::env::var(OUT_VAR).expect("the lane names the file of the cases");
        let mut text = String::new();
        for case in cases(PER_KIND) {
            text.push_str(&serde_json::to_string(&case).expect("a case is written"));
            text.push('\n');
        }
        fs::write(out, text).expect("the cases are written");
    }
}
