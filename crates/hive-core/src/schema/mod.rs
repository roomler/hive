//! The JSON Schema of an event, for readers that are not written in Rust (`docs/concepts/event.md`).
//!
//! Every type that is written as JSON derives its schema beside its serde, so that the schema
//! follows the same attributes. Where a type keeps a rule of its own, such as an id, a time or a
//! name, the derive takes a schema written by hand with the functions of this module: a text that
//! matches a pattern within bounds of length, or a whole number within bounds. A pattern is ASCII
//! text with no class that needs a table of Unicode properties (`\d`, `\w`, `\s`, `\p`): a type that
//! takes characters beyond ASCII names them by ranges of code points. A test holds each of them to
//! its type both ways: every text that the pattern makes is taken by the type, and every value that
//! the type's generator makes matches the schema, at its edges as well.
//!
//! Every whole number of the schema has a lowest and a highest value, none above 2^53 - 1, and a
//! list that the types never leave empty or that holds a plain value once says so. A test holds
//! the schema to the reader at every whole number and every list of the generated events of every
//! kind, through a small validator of the schema that notes the part of it that took each value.
//! A whole number carries no `format`: the formats of its width, such as `uint32`, are not formats
//! of JSON Schema, and a strict validator refuses them. Its bounds say what the width said.
//!
//! [`event`] is the schema of the whole event: the envelope, and the data of every kind with the
//! depth and the actor that the kind asks of the envelope. The file
//! `crates/hive-core/schema/event.schema.json` holds it, and a test holds the file equal to the
//! types.
//!
//! The same rules hold for every schema of the contract, the exported schema of an event and a
//! schema of another crate that holds the records of this one beside its own. [`settings`] makes a
//! schema as [`event`] is made, [`text`], [`text_except`] and [`whole`] write the schema of a type
//! that keeps a rule of its own, and [`faults`] names every place of a schema that breaks a rule:
//! a whole number without both bounds within 2^53 - 1, a `format` that JSON Schema does not
//! define, and a pattern that is not ASCII or needs a table of Unicode properties.

use std::borrow::Cow;

use schemars::generate::SchemaSettings;
use schemars::transform::RecursiveTransform;
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde_json::{Map, Value, json};

use crate::actor::Actor;
use crate::event::{Data, Depth, Event, EventId, KindName, Source, Version, Who};
use crate::id::{AgentId, NodeId, RunId, SessionId, TurnId};
use crate::time::Timestamp;

#[cfg(test)]
mod reader;
#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) mod validate;

/// The schema of an event, in JSON Schema draft 2020-12: the envelope, and the data of every kind
/// of this build with the depth and the actor that the kind asks of the envelope.
pub fn event() -> Schema {
    settings().into_generator().into_root_schema_for::<Event>()
}

/// The settings of every schema of the contract: JSON Schema draft 2020-12, a whole number of a
/// width up to 32 bits bounded by the greatest number of its width, and no `format` that JSON
/// Schema does not define. [`event`] is made with them, and so is a schema of another crate that
/// holds the records of this one beside its own, which sets its own `definitions_path` on them.
/// What they make keeps the rules of [`faults`] where every type of 64 bits states its bounds.
pub fn settings() -> SchemaSettings {
    SchemaSettings::draft2020_12()
        .with_transform(RecursiveTransform(bound_by_width))
        .with_transform(RecursiveTransform(defined_formats_only))
}

/// Every place of a schema that breaks a rule of the schemas of the contract, each as its JSON
/// pointer with the rule and the next step: a whole number without a lowest or a highest value, or
/// with one past 2^53 - 1 either way, which not every reader holds exactly; a `format` that JSON
/// Schema 2020-12 does not define, which a strict validator refuses; and a pattern that is not
/// ASCII or has a class that needs a table of Unicode properties (`\d`, `\w`, `\s`, `\p` and their
/// capitals), which readers of other languages read otherwise. A constant is a whole number with
/// both bounds. An empty list means the schema keeps them all.
pub fn faults(schema: &Value) -> Vec<String> {
    let exact = i128::from(crate::cost::MAX_EXACT);
    let bound = |value: Option<&Value>| {
        value
            .and_then(|n| n.as_i64().map(i128::from).or(n.as_u64().map(i128::from)))
            .filter(|n| (-exact..=exact).contains(n))
    };
    let mut found = Vec::new();
    for (path, schema) in every_schema(schema) {
        let whole = is_of_type(schema, "integer");
        if whole
            && bound(schema.get("const")).is_none()
            && (bound(schema.get("minimum")).is_none() || bound(schema.get("maximum")).is_none())
        {
            found.push(format!(
                "{path}: a whole number without a lowest and a highest value within 2^53 - 1 either way. Give it a type that states its bounds, or a schema with both bounds, such as schema::whole"
            ));
        }
        if let Some(format) = schema.get("format")
            && !format
                .as_str()
                .is_some_and(|format| DEFINED_FORMATS.contains(&format))
        {
            found.push(format!(
                "{path}: the format {format}, which JSON Schema 2020-12 does not define. Make the schema with schema::settings(), which takes such a format out, or say the rule by bounds or a pattern"
            ));
        }
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str)
            && let Some(why) = pattern_fault(pattern)
        {
            found.push(format!(
                "{path}: the pattern {pattern:?} {why}. Name the characters by ranges of code points, as \\u{{...}}"
            ));
        }
    }
    found
}

/// Why a pattern is not one that every reader reads alike, or `None`: a character beyond ASCII, or
/// a class that needs a table of Unicode properties.
fn pattern_fault(pattern: &str) -> Option<&'static str> {
    if !pattern.is_ascii() {
        return Some("holds a character beyond ASCII");
    }
    let mut escaped = false;
    for c in pattern.chars() {
        if escaped && matches!(c, 'd' | 'D' | 'w' | 'W' | 's' | 'S' | 'p' | 'P') {
            return Some("has a class that needs a table of Unicode properties");
        }
        escaped = !escaped && c == '\\';
    }
    None
}

/// Every schema in a value of JSON, with its path as a JSON pointer, the value itself first. A
/// schema is an object, and the schemas in it are those under the keywords that hold schemas.
fn schemas_of<'a>(schema: &'a Value, path: String, schemas: &mut Vec<(String, &'a Value)>) {
    let Value::Object(fields) = schema else {
        return;
    };
    schemas.push((path.clone(), schema));
    for (keyword, value) in fields {
        let at = format!("{path}/{keyword}");
        match (keyword.as_str(), value) {
            (
                "properties" | "$defs" | "definitions" | "patternProperties" | "dependentSchemas",
                Value::Object(map),
            ) => {
                for (name, inner) in map {
                    let name = name.replace('~', "~0").replace('/', "~1");
                    schemas_of(inner, format!("{at}/{name}"), schemas);
                }
            }
            ("allOf" | "anyOf" | "oneOf" | "prefixItems", Value::Array(items)) => {
                for (place, inner) in items.iter().enumerate() {
                    schemas_of(inner, format!("{at}/{place}"), schemas);
                }
            }
            (
                "items"
                | "additionalProperties"
                | "not"
                | "if"
                | "then"
                | "else"
                | "contains"
                | "propertyNames"
                | "unevaluatedProperties"
                | "unevaluatedItems",
                inner,
            ) => schemas_of(inner, at, schemas),
            _ => {}
        }
    }
}

/// Every schema of a schema, its root first, with its path.
pub(crate) fn every_schema(root: &Value) -> Vec<(String, &Value)> {
    let mut schemas = Vec::new();
    schemas_of(root, String::new(), &mut schemas);
    schemas
}

/// Whether a schema says that its value is of this type.
pub(crate) fn is_of_type(schema: &Value, name: &str) -> bool {
    match &schema["type"] {
        Value::String(one) => one == name,
        Value::Array(several) => several.iter().any(|one| one == name),
        _ => false,
    }
}

/// The formats that the vocabulary of JSON Schema 2020-12 defines (section 7.3 of the part on
/// validation). The schema of this build uses `uuid` alone.
const DEFINED_FORMATS: [&str; 19] = [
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

/// Takes out every `format` that JSON Schema does not define, such as the width of a whole number
/// that the derive writes (`uint32`, `int64`), once [`bound_by_width`] has turned the width
/// into bounds.
fn defined_formats_only(schema: &mut Schema) {
    let defined = schema
        .get("format")
        .and_then(Value::as_str)
        .is_none_or(|format| DEFINED_FORMATS.contains(&format));
    if !defined {
        schema.remove("format");
    }
}

/// Gives a whole number of a fixed width up to 32 bits, which the derive writes with no upper
/// bound, the greatest number of its width, which is what its type reads. A whole number of 64
/// bits gets none: a JSON reader holds it exactly only up to 2^53 - 1, so its type states its
/// bounds by hand, and a test fails where one has no upper bound.
fn bound_by_width(schema: &mut Schema) {
    let most = match schema.get("format").and_then(Value::as_str) {
        Some("uint8") => u64::from(u8::MAX),
        Some("uint16") => u64::from(u16::MAX),
        Some("uint32") => u64::from(u32::MAX),
        _ => return,
    };
    if schema.get("maximum").is_none() {
        schema.insert("maximum".to_owned(), most.into());
    }
}

/// A text that matches `pattern` and is `min` to `max` characters long, for a type that writes its
/// schema by hand, in this crate or another. The pattern is anchored at both ends and keeps the
/// rule of [`faults`]: ASCII, with no class that needs a table of Unicode properties, so that a
/// character beyond ASCII is named by its code point. The lengths count characters, as JSON Schema
/// does, so the type bounds its text in characters too.
pub fn text(pattern: &str, min: usize, max: usize) -> Schema {
    json_schema!({
        "type": "string",
        "pattern": pattern,
        "minLength": min,
        "maxLength": max,
    })
}

/// A text as [`text`] says, which does not match `except`, for a type that writes its schema by
/// hand. A pattern has no look-around, which not every reader of a schema knows, so a rule such as
/// a name that Windows reserves is said this way, and `except` keeps the rule of [`faults`] too.
pub fn text_except(pattern: &str, except: &str, min: usize, max: usize) -> Schema {
    let mut schema = text(pattern, min, max);
    schema.insert("not".to_owned(), json!({ "pattern": except }));
    schema
}

/// A whole number from `min` to `max`, for a type that writes its schema by hand, such as one of 64
/// bits, which [`settings`] does not bound. It keeps the rule of [`faults`] where `max` is no more
/// than 2^53 - 1, the greatest whole number that every reader of JSON holds exactly, and the type
/// reads the same bounds.
pub fn whole(min: u64, max: u64) -> Schema {
    json_schema!({
        "type": "integer",
        "minimum": min,
        "maximum": max,
    })
}

/// The ids of the tree, by field and by the depth from which a kind has them.
const TREE: [(&str, Depth); 4] = [
    ("run", Depth::Run),
    ("agent", Depth::Agent),
    ("session", Depth::Session),
    ("turn", Depth::Turn),
];

/// A value of this schema, or `null`.
fn or_null(schema: &Schema) -> Value {
    json!({ "anyOf": [schema, { "type": "null" }] })
}

impl JsonSchema for Event {
    fn schema_name() -> Cow<'static, str> {
        "Event".into()
    }

    /// The envelope, and one branch of every version that this build writes of every kind: its
    /// stored name and version, the ids of the tree down to its depth and none below it, its actor
    /// where it needs one and none where it admits none, and its data, under `$defs` by the stored
    /// name of the kind for its latest version, and by the stored name with `.v` and the number for
    /// an older version that this build still writes, as `model_request.completed.v1`. A field of
    /// the envelope that a later build adds is kept by a reader, so the envelope admits one.
    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let tree = [
            generator.subschema_for::<RunId>(),
            generator.subschema_for::<AgentId>(),
            generator.subschema_for::<SessionId>(),
            generator.subschema_for::<TurnId>(),
        ];
        let actor = generator.subschema_for::<Actor>();
        let mut properties = Map::new();
        properties.insert("id".into(), generator.subschema_for::<EventId>().into());
        properties.insert("at".into(), generator.subschema_for::<Timestamp>().into());
        properties.insert("node".into(), generator.subschema_for::<NodeId>().into());
        properties.insert("source".into(), generator.subschema_for::<Source>().into());
        for ((field, _), id) in TREE.iter().zip(&tree) {
            properties.insert((*field).into(), or_null(id));
        }
        properties.insert("actor".into(), or_null(&actor));
        properties.insert("kind".into(), generator.subschema_for::<KindName>().into());
        properties.insert(
            "version".into(),
            generator.subschema_for::<Version>().into(),
        );
        properties.insert("data".into(), json!({ "type": "object" }));
        let mut kinds = Vec::new();
        for kind in Data::schemas(generator) {
            let definition = kind.definition();
            generator
                .definitions_mut()
                .insert(definition.clone(), kind.data.to_value());
            let mut fits = Map::new();
            let mut required = vec!["kind", "version", "data"];
            fits.insert("kind".into(), json!({ "const": kind.name }));
            fits.insert("version".into(), json!({ "const": kind.version.get() }));
            fits.insert(
                "data".into(),
                json!({ "$ref": format!("#/$defs/{definition}") }),
            );
            let (least, most) = kind.depth;
            for ((field, depth), id) in TREE.iter().zip(&tree) {
                if *depth <= least {
                    required.push(field);
                    fits.insert((*field).into(), id.clone().into());
                } else if *depth > most {
                    fits.insert((*field).into(), json!({ "type": "null" }));
                }
            }
            match kind.who {
                Who::Needed => {
                    required.push("actor");
                    fits.insert("actor".into(), actor.clone().into());
                }
                Who::Absent => {
                    fits.insert("actor".into(), json!({ "type": "null" }));
                }
                Who::Either => {}
            }
            kinds.push(json!({ "properties": fits, "required": required }));
        }
        json_schema!({
            "type": "object",
            "properties": properties,
            "required": ["id", "at", "node", "source", "kind", "version", "data"],
            "oneOf": kinds,
        })
    }
}
