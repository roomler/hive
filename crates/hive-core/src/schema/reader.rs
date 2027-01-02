//! The exported schema held to the reader at every whole number and every list of every kind,
//! with no entry per field: the generated events of every kind, the part of the schema that
//! governs each value in them, as the validator of the tests notes it, and the values at the edges
//! of that part put in its place.

use std::collections::{BTreeMap, BTreeSet};

use proptest::strategy::{Strategy, ValueTree};
use serde_json::Value;

use super::event;
use super::validate::{KEYWORDS, Notes, Validator, general, of_type};
use crate::event::ReadEvent;
use crate::strategy::{event_of, generators, runner_of};

/// An edge of a value that the schema takes, which the reader reads unless another field decides.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Edge {
    /// The lowest whole number of the schema.
    Lowest,
    /// The highest whole number of the schema.
    Highest,
    /// An empty list, where the schema has no `minItems`.
    Empty,
    /// No value at all: a whole number of the schema of a kind that no event of the kind fills.
    Unfilled,
}

/// Every place where the schema takes a value at its edge that the reader refuses, or a whole
/// number that no event of the kind fills, because another field of the event decides: the kind,
/// the place in the event with `#` for the index of a list, the edge, and the rule in a few words.
/// These are the rules across fields that decide at the places that the tests of this module try,
/// the edges of a whole number and a list. Each kind states its rules in the doc comments of its
/// type and of its check, and
/// `docs/concepts/event.md` says their classes, under what the exported schema cannot say. A place
/// that is listed and never refused, or listed unfilled and filled, fails the test as well, so
/// that the list stays exact.
const ACROSS: &[(&str, &str, Edge, &str)] = &[
    (
        "agent.worker_refused",
        "/data/now",
        Edge::Lowest,
        "what is unknown of a bound that refused, and what waits for the person, are parts of how many there are",
    ),
    (
        "agent.worker_refused",
        "/data/for_person",
        Edge::Highest,
        "what waits for the person is a part of how many there are",
    ),
    (
        "agent.worker_refused",
        "/data/unknown",
        Edge::Highest,
        "what is unknown of a bound that refused is a part of how many there are",
    ),
    (
        "analysis.finding_recorded",
        "/data/events",
        Edge::Empty,
        "a finding names every event it rests on up to 32",
    ),
    (
        "analysis.finding_recorded",
        "/data/numbers",
        Edge::Empty,
        "a finding holds a number or a statement at least",
    ),
    (
        "analysis.finding_recorded",
        "/data/rests_on",
        Edge::Lowest,
        "a finding names every event it rests on up to 32",
    ),
    (
        "analysis.finding_recorded",
        "/data/rests_on",
        Edge::Highest,
        "a finding names every event it rests on up to 32",
    ),
    (
        "budget.refused",
        "/data/bound/cap",
        Edge::Lowest,
        "a refusal for a price names a reached budget exactly where the cap is spent",
    ),
    (
        "budget.refused",
        "/data/bound/cap",
        Edge::Highest,
        "a refusal for a price names a reached budget exactly where the cap is spent",
    ),
    (
        "budget.refused",
        "/data/bound/spent",
        Edge::Lowest,
        "a refusal for a price names a reached budget exactly where the cap is spent",
    ),
    (
        "budget.refused",
        "/data/bound/spent",
        Edge::Highest,
        "a refusal for a price names a reached budget exactly where the cap is spent",
    ),
    (
        "placement.decided",
        "/data/limits/lowered",
        Edge::Empty,
        "a budget that lowered the tier is named exactly where the reason says that it was lowered",
    ),
    (
        "import.progressed",
        "/data/lines",
        Edge::Lowest,
        "a progress counts bytes and a head exactly where it counts a whole line",
    ),
    (
        "import.progressed",
        "/data/lines",
        Edge::Highest,
        "a progress counts no more whole lines than bytes",
    ),
    (
        "import.progressed",
        "/data/read",
        Edge::Lowest,
        "a progress counts no more whole lines than bytes",
    ),
    (
        "import.progressed",
        "/data/read",
        Edge::Highest,
        "a progress counts bytes only where it counts a whole line",
    ),
    (
        "timer.fired",
        "/data/late/by",
        Edge::Lowest,
        "a late firing is late by the time from its due to its beginning",
    ),
    (
        "timer.fired",
        "/data/late/by",
        Edge::Highest,
        "a late firing is late by the time from its due to its beginning",
    ),
    (
        "log.loss_accepted",
        "/data/rows",
        Edge::Empty,
        "a yes to lost events names a row or an index at least",
    ),
    (
        "log.loss_accepted",
        "/data/rows/#/change",
        Edge::Lowest,
        "a yes to lost events names their rows in the order of the log",
    ),
    (
        "log.loss_accepted",
        "/data/rows/#/change",
        Edge::Highest,
        "a yes to lost events names their rows in the order of the log",
    ),
    (
        "loop.iteration",
        "/data/checked/exit/code",
        Edge::Lowest,
        "the exit code says whether the condition held",
    ),
    (
        "loop.iteration",
        "/data/checked/exit/code",
        Edge::Highest,
        "the exit code says whether the condition held",
    ),
    (
        "model_request.completed",
        "/data/tokens/cache_write/#/lifetime",
        Edge::Lowest,
        "the writes to the cache in ascending order of their lifetimes",
    ),
    (
        "model_request.completed",
        "/data/tokens/cache_write/#/lifetime",
        Edge::Highest,
        "the writes to the cache in ascending order of their lifetimes",
    ),
    (
        "needs_you.raised",
        "/data/options",
        Edge::Empty,
        "the recommended option is one of the options",
    ),
    (
        "needs_you.raised",
        "/data/recommended",
        Edge::Highest,
        "the recommended option is one of the options",
    ),
    (
        "plan.checked",
        "/data/estimate/cost/#",
        Edge::Lowest,
        "the low end of a range is not above its high end",
    ),
    (
        "plan.checked",
        "/data/estimate/cost/#",
        Edge::Highest,
        "the low end of a range is not above its high end",
    ),
    (
        "plan.checked",
        "/data/estimate/time/#",
        Edge::Lowest,
        "the low end of a range is not above its high end",
    ),
    (
        "plan.checked",
        "/data/estimate/time/#",
        Edge::Highest,
        "the low end of a range is not above its high end",
    ),
    (
        "plan.question_asked",
        "/data/recommended",
        Edge::Highest,
        "the recommended option is one of the options",
    ),
    (
        "schedule.fired",
        "/data/unmet",
        Edge::Empty,
        "a firing that was deferred or held names a condition that did not hold",
    ),
    (
        "task.check_failed",
        "/data/exit/code",
        Edge::Lowest,
        "a check that failed names no exit code 0",
    ),
    (
        "task.item_checked",
        "/data/evidence/exit/code",
        Edge::Highest,
        "a script ticks an item with the exit code 0",
    ),
    (
        "task.item_checked",
        "/data/evidence/exit/signal",
        Edge::Unfilled,
        "a script ticks an item with the exit code 0, never a signal",
    ),
    (
        "workflow.step_finished",
        "/data/exit/code",
        Edge::Lowest,
        "the exit code of a script step says whether it passed",
    ),
    (
        "workflow.step_finished",
        "/data/exit/code",
        Edge::Highest,
        "the exit code of a script step says whether it passed",
    ),
];

/// The listed rule across fields at this place of an event of this kind, for this edge.
fn across(
    kind: &str,
    place: &str,
    edge: Edge,
) -> Option<&'static (&'static str, &'static str, Edge, &'static str)> {
    let place = general(place);
    ACROSS
        .iter()
        .find(|(name, at, listed, _)| *name == kind && *at == place && *listed == edge)
}

/// The number of events drawn of every kind.
const DRAWS: usize = 48;

/// The generated events of every kind, each as the value of its text, with the kind.
fn drawn() -> Vec<(&'static str, Value)> {
    let mut events = Vec::new();
    for generator in generators() {
        let mut runner = runner_of(generator.name);
        let made = event_of(generator.data);
        for _ in 0..DRAWS {
            let event = made.new_tree(&mut runner).expect("a draw").current();
            events.push((generator.name, serde_json::to_value(&event).unwrap()));
        }
    }
    events
}

/// Whether the reader reads a text in full.
fn reads(value: &Value) -> bool {
    matches!(
        value.to_string().parse::<ReadEvent>(),
        Ok(ReadEvent::Read(_))
    )
}

/// Every place of a value, by its JSON pointer, and the value there.
fn places<'a>(value: &'a Value, place: String, all: &mut Vec<(String, &'a Value)>) {
    match value {
        Value::Object(fields) => {
            for (name, field) in fields {
                places(
                    field,
                    format!("{place}/{}", super::validate::escape(name)),
                    all,
                );
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                places(item, format!("{place}/{index}"), all);
            }
        }
        _ => {}
    }
    all.push((place, value));
}

/// The parts of the schema noted at a place that say what a value of a type may be.
fn governing<'a>(
    validator: &Validator<'a>,
    notes: &Notes,
    place: &str,
    of: &str,
) -> Vec<(String, &'a Value)> {
    notes
        .get(place)
        .into_iter()
        .flatten()
        .map(|at| (at.clone(), validator.at(at)))
        .filter(|(_, schema)| match &schema["type"] {
            Value::String(one) => one == of,
            Value::Array(several) => several.iter().any(|one| one == of),
            _ => of == "integer" && schema["const"].is_u64(),
        })
        .collect()
}

/// The bounds of a whole number that the parts of the schema give together, or `None` where one
/// of them has no lower or no upper bound.
fn bounds(schemas: &[(String, &Value)]) -> Option<(u64, u64)> {
    let mut least = 0;
    let mut most = u64::MAX;
    for (_, schema) in schemas {
        let (low, high) = match schema.get("const") {
            Some(constant) => (constant.as_u64()?, constant.as_u64()?),
            None => (schema["minimum"].as_u64()?, schema["maximum"].as_u64()?),
        };
        least = least.max(low);
        most = most.min(high);
    }
    Some((least, most))
}

/// The value with the place set to another value.
fn with(value: &Value, place: &str, other: Value) -> Value {
    let mut changed = value.clone();
    *changed.pointer_mut(place).expect("a place of the value") = other;
    changed
}

/// The places inside an event of a kind that hold a whole number by the exported schema, each with
/// `#` for the index of a list: the envelope and the branch of the kind, with every type that they
/// refer to written in place. A place that a whole number of every variant of an enum takes is one
/// place, and a place of each variant is its own.
fn whole_number_places(root: &Value, kind: &str) -> BTreeSet<String> {
    fn walk(root: &Value, schema: &Value, place: &str, depth: usize, out: &mut BTreeSet<String>) {
        assert!(depth < 64, "a type that holds itself");
        let Value::Object(fields) = schema else {
            return;
        };
        if super::is_of_type(schema, "integer") || schema["const"].is_u64() {
            out.insert(place.to_owned());
        }
        for (keyword, value) in fields {
            match (keyword.as_str(), value) {
                ("$ref", Value::String(reference)) => {
                    let target = reference
                        .strip_prefix('#')
                        .and_then(|target| root.pointer(target))
                        .expect("a reference inside the root");
                    walk(root, target, place, depth + 1, out);
                }
                ("properties", Value::Object(names)) => {
                    for (name, inner) in names {
                        let at = format!("{place}/{}", super::validate::escape(name));
                        walk(root, inner, &at, depth + 1, out);
                    }
                }
                ("items", inner) => walk(root, inner, &format!("{place}/#"), depth + 1, out),
                ("anyOf" | "oneOf" | "allOf", Value::Array(branches)) => {
                    for branch in branches {
                        walk(root, branch, place, depth + 1, out);
                    }
                }
                ("additionalProperties", Value::Object(_)) => {
                    panic!("a map at {place}, which this walk does not know");
                }
                _ => {}
            }
        }
    }
    let mut out = BTreeSet::new();
    let mut envelope = root.clone();
    let branches = envelope
        .as_object_mut()
        .expect("the root is an object")
        .remove("oneOf")
        .expect("a branch of every kind");
    walk(root, &envelope, "", 0, &mut out);
    // The latest version of a kind holds every place that an older one that this build still
    // writes holds.
    let branch = branches
        .as_array()
        .expect("the branches of the kinds")
        .iter()
        .filter(|branch| branch["properties"]["kind"]["const"] == kind)
        .max_by_key(|branch| branch["properties"]["version"]["const"].as_u64())
        .expect("a branch of every kind");
    walk(root, branch, "", 0, &mut out);
    out
}

/// Every place of the schema that says what a whole number may be.
fn whole_numbers(root: &Value) -> BTreeSet<String> {
    super::every_schema(root)
        .into_iter()
        .filter(|(_, schema)| super::is_of_type(schema, "integer") || schema["const"].is_u64())
        .map(|(path, _)| path)
        .collect()
}

/// The whole numbers of a kind are those of the envelope and of the branch of its latest version,
/// which holds every place that an older version that this build still writes holds, wherever
/// that branch stands among the branches of the kind. A schema made for the test, whose second
/// version adds a whole number to the first, has its branches in either order.
#[test]
fn the_whole_numbers_of_a_kind_are_those_of_its_latest_version() {
    let branch = |definition: &str, version: u64| {
        serde_json::json!({ "properties": {
            "kind": { "const": "probe.made" },
            "version": { "const": version },
            "data": { "$ref": format!("#/$defs/{definition}") },
        } })
    };
    let whole = serde_json::json!({ "type": "integer", "minimum": 0, "maximum": 9 });
    let (first, second) = (branch("probe.made.v1", 1), branch("probe.made", 2));
    for branches in [[first.clone(), second.clone()], [second, first]] {
        let root = serde_json::json!({
            "type": "object",
            "properties": { "kind": { "type": "string" }, "seq": whole },
            "$defs": {
                "probe.made.v1": { "type": "object", "properties": { "size": whole } },
                "probe.made": {
                    "type": "object",
                    "properties": { "size": whole, "later": whole },
                },
            },
            "oneOf": branches,
        });
        let places: Vec<String> = whole_number_places(&root, "probe.made")
            .into_iter()
            .collect();
        assert_eq!(
            places,
            ["/data/later", "/data/size", "/seq", "/version"],
            "the whole numbers of the kind are not those of its latest version, so whole_number_places in schema/reader.rs walks another branch of the kind: {root}"
        );
    }
}

/// The schema uses no keyword that the validator of the tests does not know, so that what the
/// validator says of a value is what the schema says.
#[test]
fn the_schema_uses_no_keyword_that_the_validator_does_not_know() {
    let root = event().to_value();
    let unknown: Vec<String> = super::every_schema(&root)
        .into_iter()
        .flat_map(|(path, schema)| {
            schema
                .as_object()
                .into_iter()
                .flat_map(|fields| fields.keys())
                .filter(|keyword| !KEYWORDS.contains(&keyword.as_str()))
                .map(move |keyword| format!("{path}/{keyword}"))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        unknown.is_empty(),
        "keywords unknown to the validator: {unknown:#?}"
    );
}

/// The formats that the vocabulary of JSON Schema 2020-12 defines, written here from the
/// specification and not taken from the code that makes the schema.
const FORMATS_OF_JSON_SCHEMA: [&str; 19] = [
    "date-time",
    "date",
    "time",
    "duration",
    "email",
    "idn-email",
    "hostname",
    "idn-hostname",
    "ipv4",
    "ipv6",
    "uri",
    "uri-reference",
    "iri",
    "iri-reference",
    "uuid",
    "uri-template",
    "json-pointer",
    "relative-json-pointer",
    "regex",
];

/// The formats that [`super::faults`] takes are the vocabulary of JSON Schema 2020-12, as the
/// specification writes it, so that a schema that names no other format compiles in a strict
/// validator. [`super::faults`] names every place of another, such as the width of a whole number,
/// and the exported schema has none.
#[test]
fn the_schema_names_no_format_outside_the_vocabulary_of_json_schema() {
    assert_eq!(super::DEFINED_FORMATS, FORMATS_OF_JSON_SCHEMA);
    let root = event().to_value();
    let outside: Vec<String> = super::faults(&root)
        .into_iter()
        .filter(|fault| fault.contains(": the format "))
        .collect();
    assert!(
        outside.is_empty(),
        "formats outside JSON Schema: {outside:#?}"
    );
}

/// The schema refuses nothing that a writer writes: every generated event of every kind is valid,
/// for every keyword at once.
#[test]
fn every_generated_event_keeps_the_schema() {
    let root = event().to_value();
    let validator = Validator::new(&root);
    let refused: Vec<String> = drawn()
        .iter()
        .filter_map(|(kind, value)| {
            validator
                .validate(value)
                .err()
                .map(|error| format!("{kind}: {error}"))
        })
        .collect();
    assert!(
        refused.is_empty(),
        "events that the schema refuses: {refused:#?}"
    );
}

/// The bounds of every whole number of the schema are the reader's, at every whole number of every
/// kind, with no entry per field. For each whole number of a generated event, the parts of the
/// schema that govern it give its lowest and its highest value, which are read, and one below and
/// one above, which keep the event unread; the lowest written with a fraction is taken by the
/// schema and refused by the reader, as `docs/concepts/event.md` says. The version of the envelope
/// is held below where no version is below it, the first, and where the build writes the version
/// below as well, as `model_request.completed` writes its first beside its second, since a value
/// has one stored form. A version older than every one that the build writes is read through the
/// kind's upcast, and is not held there. A value at its edge that another field refuses is named
/// in [`ACROSS`]. Every
/// whole number of the schema of every kind is filled by a drawn event of that kind, counted by
/// the kind and the place inside its event, so that a check of one kind narrower than the schema
/// is tried even where another kind fills the same part of the schema; a place that another field
/// keeps every event of the kind from filling is named in [`ACROSS`]. The check names every breach
/// it finds.
#[test]
fn every_whole_number_of_the_schema_is_bounded_where_the_reader_bounds_it() {
    let root = event().to_value();
    let validator = Validator::new(&root);
    let mut breaches = BTreeSet::new();
    let mut reached = BTreeSet::new();
    let mut filled = BTreeSet::new();
    let mut refused_across = BTreeSet::new();
    for (kind, value) in drawn() {
        let notes = validator
            .validate(&value)
            .expect("a generated event keeps the schema");
        let mut all = Vec::new();
        places(&value, String::new(), &mut all);
        for (place, found) in all {
            if !of_type(found, "integer") {
                continue;
            }
            let schemas = governing(&validator, &notes, &place, "integer");
            reached.extend(schemas.iter().map(|(at, _)| at.clone()));
            filled.insert((kind, general(&place)));
            let Some((least, most)) = bounds(&schemas) else {
                breaches.insert(format!(
                    "{kind} {}: a whole number without both bounds. Give the field a number type of the crate that states its bounds, or a schema with both bounds",
                    general(&place)
                ));
                continue;
            };
            for (edge, n) in [(Edge::Lowest, least), (Edge::Highest, most)] {
                let changed = with(&value, &place, Value::from(n));
                if !reads(&changed) {
                    if let Some(entry) = across(kind, &place, edge) {
                        refused_across.insert(*entry);
                    } else {
                        breaches.insert(format!(
                            "{kind} {}: {n}, the {edge:?} of the schema, is not read, so the reader keeps a bound narrower than the schema states. State the bound in the type, so that the schema says it, or, where another field of the event decides, name the rule in ACROSS",
                            general(&place)
                        ));
                    }
                }
            }
            // The schema holds each kind in every version that this build writes, and a version
            // older than those is read through the kind's upcast. So the version below the one of
            // the branch of an event keeps it unread where there is none, and where this build
            // writes it as well, since a value has one stored form, but not where it is older than
            // every version that this build writes.
            let oldest = crate::event::Data::oldest(kind).expect("a kind of the list");
            let below = (place != "/version" || least == 1 || least > u64::from(oldest.get()))
                .then(|| least.checked_sub(1).map_or(Value::from(-1), Value::from));
            let beyond = below.into_iter().chain([Value::from(most + 1)]);
            for n in beyond {
                let changed = with(&value, &place, n.clone());
                if validator.validate(&changed).is_ok() || reads(&changed) {
                    breaches.insert(format!(
                        "{kind} {}: {n}, past the schema's bounds, is taken by the schema or read",
                        general(&place)
                    ));
                }
            }
            #[allow(clippy::cast_precision_loss)]
            let fraction = with(&value, &place, Value::from(least as f64));
            if validator.validate(&fraction).is_err() || reads(&fraction) {
                breaches.insert(format!(
                    "{kind} {}: {least} written with a fraction is refused by the schema or read",
                    general(&place)
                ));
            }
        }
    }
    let mut unreached: Vec<String> = whole_numbers(&root).difference(&reached).cloned().collect();
    for kind in crate::event::Data::KINDS {
        let of_kind = whole_number_places(&root, kind);
        for place in &of_kind {
            let is_filled = filled.contains(&(*kind, place.clone()));
            match (is_filled, across(kind, place, Edge::Unfilled)) {
                (false, Some(entry)) => {
                    refused_across.insert(*entry);
                }
                (false, None) => unreached.push(format!(
                    "{kind} {place}: a whole number that no drawn event of the kind fills. Make the generator of the kind fill it more often"
                )),
                (true, Some(_)) => unreached.push(format!(
                    "{kind} {place}: named in ACROSS as a whole number that no event of the kind fills, and a drawn event fills it"
                )),
                (true, None) => {}
            }
        }
    }
    let unused: Vec<_> = ACROSS
        .iter()
        .filter(|entry| matches!(entry.2, Edge::Lowest | Edge::Highest | Edge::Unfilled))
        .filter(|entry| !refused_across.contains(*entry))
        .collect();
    assert!(breaches.is_empty(), "{breaches:#?}");
    assert!(
        unreached.is_empty(),
        "whole numbers of the schema that no generated event reaches: {unreached:#?}"
    );
    assert!(
        unused.is_empty(),
        "rules across fields that refuse nothing: {unused:#?}"
    );
}

/// An empty list is read exactly where the schema has no `minItems`, at every list of every kind,
/// with the rules across fields of [`ACROSS`]. The check names every breach it finds.
#[test]
fn an_empty_list_is_read_exactly_where_the_schema_takes_one() {
    let root = event().to_value();
    let validator = Validator::new(&root);
    let mut breaches = BTreeSet::new();
    let mut refused_across = BTreeSet::new();
    let mut lists = BTreeMap::<String, usize>::new();
    for (kind, value) in drawn() {
        let notes = validator
            .validate(&value)
            .expect("a generated event keeps the schema");
        let mut all = Vec::new();
        places(&value, String::new(), &mut all);
        for (place, found) in all {
            if !found.is_array() {
                continue;
            }
            let schemas = governing(&validator, &notes, &place, "array");
            for (at, _) in &schemas {
                *lists.entry(at.clone()).or_default() += 1;
            }
            let empty = with(&value, &place, Value::Array(Vec::new()));
            let takes = validator.validate(&empty).is_ok();
            let read = reads(&empty);
            if takes && !read {
                if let Some(entry) = across(kind, &place, Edge::Empty) {
                    refused_across.insert(*entry);
                } else {
                    breaches.insert(format!(
                        "{kind} {}: an empty list is taken by the schema and not read",
                        general(&place)
                    ));
                }
            } else if read && !takes {
                breaches.insert(format!(
                    "{kind} {}: an empty list is read and refused by the schema",
                    general(&place)
                ));
            }
        }
    }
    let unused: Vec<_> = ACROSS
        .iter()
        .filter(|entry| entry.2 == Edge::Empty && !refused_across.contains(*entry))
        .collect();
    assert!(breaches.is_empty(), "{breaches:#?}");
    assert!(
        unused.is_empty(),
        "rules across fields that refuse nothing: {unused:#?}"
    );
    assert!(lists.len() > 10, "{lists:#?}");
}

/// Where the reader refuses a plain value twice in a list, the schema says `uniqueItems`, and
/// where the schema says it, the reader refuses it: at every list of plain values of every kind
/// that has room for one more. The check names every breach it finds.
#[test]
fn a_value_twice_in_a_list_is_read_exactly_where_the_schema_takes_it() {
    let root = event().to_value();
    let validator = Validator::new(&root);
    let mut breaches = BTreeSet::new();
    for (kind, value) in drawn() {
        let mut all = Vec::new();
        places(&value, String::new(), &mut all);
        for (place, found) in all {
            let Some(items) = found.as_array() else {
                continue;
            };
            let Some(first) = items.first() else {
                continue;
            };
            if first.is_object() || first.is_array() {
                continue;
            }
            let mut twice = items.clone();
            twice.push(first.clone());
            let changed = with(&value, &place, Value::Array(twice));
            let refusal = validator.validate(&changed).err();
            if refusal
                .as_ref()
                .is_some_and(|error| error.ends_with("/maxItems"))
            {
                continue;
            }
            let (takes, read) = (refusal.is_none(), reads(&changed));
            if takes != read {
                breaches.insert(format!(
                    "{kind} {}: a value twice, schema {takes}, reader {read}",
                    general(&place)
                ));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}
