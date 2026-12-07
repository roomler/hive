//! A small validator of the exported schema, for the tests: it knows the keywords that the schema
//! uses and no others, and for a value that the schema takes it notes, for each place in the
//! value, the parts of the schema that took it. So a test finds the part of the schema that
//! governs a value of a generated event, without an entry per field.
//!
//! A test holds that the schema uses no keyword that this validator does not know
//! ([`KEYWORDS`]). `format` is an annotation, as JSON Schema 2020-12 has it: the pattern beside it
//! says what a text may be.

use core::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{Mutex, PoisonError};

use regex::Regex;
use serde_json::{Number, Value};

/// The keywords that the validator knows: those that it checks, and those that only describe or
/// hold the definitions.
pub(crate) const KEYWORDS: &[&str] = &[
    "$schema",
    "$defs",
    "$ref",
    "title",
    "description",
    "format",
    "type",
    "const",
    "enum",
    "properties",
    "required",
    "additionalProperties",
    "anyOf",
    "oneOf",
    "allOf",
    "not",
    "pattern",
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "items",
    "minItems",
    "maxItems",
    "uniqueItems",
];

/// For each place in a value, by its JSON pointer, the places of the schemas that took it, by
/// their JSON pointers in the root schema.
pub(crate) type Notes = BTreeMap<String, BTreeSet<String>>;

/// The validator of one root schema.
pub(crate) struct Validator<'a> {
    root: &'a Value,
}

/// The patterns of the schema, each compiled once for every validator of the tests.
static PATTERNS: Mutex<Option<HashMap<String, Regex>>> = Mutex::new(None);

impl<'a> Validator<'a> {
    pub(crate) fn new(root: &'a Value) -> Self {
        Self { root }
    }

    /// The notes of a value that the root schema takes, or where the first refusal was: the place
    /// in the value and the keyword of the schema that refused it.
    pub(crate) fn validate(&self, value: &Value) -> Result<Notes, String> {
        let mut notes = Notes::new();
        self.check(self.root, "", value, "", &mut notes)?;
        Ok(notes)
    }

    /// The schema at a JSON pointer of the root.
    pub(crate) fn at(&self, pointer: &str) -> &'a Value {
        self.root
            .pointer(pointer)
            .unwrap_or_else(|| panic!("no schema at {pointer}"))
    }

    fn check(
        &self,
        schema: &'a Value,
        at: &str,
        value: &Value,
        place: &str,
        notes: &mut Notes,
    ) -> Result<(), String> {
        let refused = |keyword: &str| Err(format!("{place:?} refused by {at}/{keyword}"));
        let fields = match schema {
            Value::Bool(true) => return Ok(()),
            Value::Object(fields) => fields,
            _ => return refused(""),
        };
        let mut mine = Notes::new();
        for (keyword, rule) in fields {
            let keyword = keyword.as_str();
            let inner = format!("{at}/{keyword}");
            match keyword {
                "$ref" => {
                    let target = rule
                        .as_str()
                        .and_then(|text| text.strip_prefix('#'))
                        .expect("a reference inside the root");
                    self.check(self.at(target), target, value, place, &mut mine)?;
                }
                "type" => {
                    let types: Vec<&str> = match rule {
                        Value::String(one) => vec![one.as_str()],
                        Value::Array(several) => several.iter().filter_map(Value::as_str).collect(),
                        _ => panic!("a type at {at}"),
                    };
                    if !types.iter().any(|name| of_type(value, name)) {
                        return refused(keyword);
                    }
                }
                "const" if !same(value, rule) => return refused(keyword),
                "enum" if !rule.as_array().unwrap().iter().any(|one| same(value, one)) => {
                    return refused(keyword);
                }
                "properties" => {
                    if let Value::Object(object) = value {
                        // A field held to a constant first, so that a branch of another kind
                        // fails at its name before its data is walked.
                        let mut named: Vec<_> = rule.as_object().unwrap().iter().collect();
                        named.sort_by_key(|(_, inner_schema)| inner_schema.get("const").is_none());
                        for (name, inner_schema) in named {
                            if let Some(field) = object.get(name) {
                                self.check(
                                    inner_schema,
                                    &format!("{inner}/{}", escape(name)),
                                    field,
                                    &format!("{place}/{}", escape(name)),
                                    &mut mine,
                                )?;
                            }
                        }
                    }
                }
                "required" => {
                    if let Value::Object(object) = value {
                        for name in rule.as_array().unwrap() {
                            if !object.contains_key(name.as_str().unwrap()) {
                                return refused(keyword);
                            }
                        }
                    }
                }
                "additionalProperties" => {
                    if let Value::Object(object) = value {
                        let known = fields.get("properties").and_then(Value::as_object);
                        for (name, field) in object {
                            if !known.is_some_and(|known| known.contains_key(name)) {
                                self.check(
                                    rule,
                                    &inner,
                                    field,
                                    &format!("{place}/{}", escape(name)),
                                    &mut mine,
                                )?;
                            }
                        }
                    }
                }
                "anyOf" | "oneOf" | "allOf" => {
                    let mut taken = Vec::new();
                    for (index, branch) in rule.as_array().unwrap().iter().enumerate() {
                        let mut theirs = Notes::new();
                        let result = self.check(
                            branch,
                            &format!("{inner}/{index}"),
                            value,
                            place,
                            &mut theirs,
                        );
                        match result {
                            Ok(()) => taken.push(theirs),
                            Err(error) if keyword == "allOf" => return Err(error),
                            Err(_) => {}
                        }
                    }
                    let fits = match keyword {
                        "anyOf" => !taken.is_empty(),
                        "oneOf" => taken.len() == 1,
                        _ => true,
                    };
                    if !fits {
                        return refused(keyword);
                    }
                    taken
                        .into_iter()
                        .for_each(|theirs| merge(&mut mine, theirs));
                }
                "not" => {
                    if self
                        .check(rule, &inner, value, place, &mut Notes::new())
                        .is_ok()
                    {
                        return refused(keyword);
                    }
                }
                "pattern" => {
                    if let Value::String(text) = value
                        && !self.pattern(rule.as_str().unwrap()).is_match(text)
                    {
                        return refused(keyword);
                    }
                }
                "minLength" | "maxLength" => {
                    if let Value::String(text) = value {
                        let length = text.chars().count() as u64;
                        let bound = rule.as_u64().unwrap();
                        if (keyword == "minLength" && length < bound)
                            || (keyword == "maxLength" && length > bound)
                        {
                            return refused(keyword);
                        }
                    }
                }
                "minimum" | "maximum" => {
                    if let (Value::Number(n), Value::Number(bound)) = (value, rule) {
                        let order = compare(n, bound);
                        if (keyword == "minimum" && order == Ordering::Less)
                            || (keyword == "maximum" && order == Ordering::Greater)
                        {
                            return refused(keyword);
                        }
                    }
                }
                "items" => {
                    if let Value::Array(items) = value {
                        for (index, item) in items.iter().enumerate() {
                            self.check(rule, &inner, item, &format!("{place}/{index}"), &mut mine)?;
                        }
                    }
                }
                "minItems" | "maxItems" => {
                    if let Value::Array(items) = value {
                        let bound = rule.as_u64().unwrap();
                        let length = items.len() as u64;
                        if (keyword == "minItems" && length < bound)
                            || (keyword == "maxItems" && length > bound)
                        {
                            return refused(keyword);
                        }
                    }
                }
                "uniqueItems" => {
                    if let Value::Array(items) = value
                        && rule == &Value::Bool(true)
                    {
                        for (index, item) in items.iter().enumerate() {
                            if items[..index].iter().any(|before| same(before, item)) {
                                return refused(keyword);
                            }
                        }
                    }
                }
                "const" | "enum" | "$schema" | "$defs" | "title" | "description" | "format" => {}
                _ => panic!("a keyword that the validator does not know: {at}/{keyword}"),
            }
        }
        mine.entry(place.to_owned())
            .or_default()
            .insert(at.to_owned());
        merge(notes, mine);
        Ok(())
    }

    fn pattern(&self, pattern: &str) -> Regex {
        PATTERNS
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .entry(pattern.to_owned())
            .or_insert_with(|| Regex::new(pattern).expect("a pattern that compiles"))
            .clone()
    }
}

/// A name as a step of a JSON pointer.
pub(crate) fn escape(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

/// A place with the index of every list written `#`, to name it in a message once.
pub(crate) fn general(place: &str) -> String {
    place
        .split('/')
        .map(|step| {
            if !step.is_empty() && step.bytes().all(|b| b.is_ascii_digit()) {
                "#"
            } else {
                step
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn merge(notes: &mut Notes, more: Notes) {
    for (place, schemas) in more {
        notes.entry(place).or_default().extend(schemas);
    }
}

/// Whether a value is of a type of JSON Schema. A number with no fraction is an integer, as JSON
/// Schema has it, also where it is written `1.0` or `1e3`.
pub(crate) fn of_type(value: &Value, name: &str) -> bool {
    match (name, value) {
        ("null", Value::Null)
        | ("boolean", Value::Bool(_))
        | ("object", Value::Object(_))
        | ("array", Value::Array(_))
        | ("string", Value::String(_))
        | ("number", Value::Number(_)) => true,
        ("integer", Value::Number(n)) => {
            n.is_u64() || n.is_i64() || n.as_f64().is_some_and(|f| f.fract() == 0.0)
        }
        _ => false,
    }
}

/// Two values that JSON Schema takes for the same: numbers by their value, the rest as they are.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => compare(a, b) == Ordering::Equal,
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(name, a)| b.get(name).is_some_and(|b| same(a, b)))
        }
        _ => a == b,
    }
}

/// Two numbers by their value, exactly where both are whole numbers of 64 bits.
fn compare(a: &Number, b: &Number) -> Ordering {
    let whole = |n: &Number| {
        n.as_u64()
            .map(i128::from)
            .or_else(|| n.as_i64().map(i128::from))
    };
    match (whole(a), whole(b)) {
        (Some(a), Some(b)) => a.cmp(&b),
        _ => a
            .as_f64()
            .unwrap()
            .partial_cmp(&b.as_f64().unwrap())
            .unwrap_or(Ordering::Equal),
    }
}
