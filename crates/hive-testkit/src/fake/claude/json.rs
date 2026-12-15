//! A JSON object whose keys stay in the order in which they were put in.
//!
//! Claude Code writes the keys of an input in an order of its own, which the recorded fixtures of
//! `hive-claude` hold, and a reading that leans on the keys it knows has to hold whatever stands
//! around them. The map of `serde_json` in the Cargo workspace sorts its keys, so the dialect
//! writes its objects itself, through this type: one line of JSON with no space, as the harness
//! writes an input.

use serde_json::Value;

/// One value of JSON whose objects keep their order.
#[derive(Clone, PartialEq, Debug)]
pub enum Json {
    /// A string, a number, a boolean or null, or any value whose objects need no order.
    Value(Value),
    /// An object.
    Object(Object),
    /// An array.
    Array(Vec<Json>),
    /// A value as the JSON text of an input holds it, with the keys of its objects in their
    /// order, written as it is.
    Raw(String),
}

/// An object of JSON whose keys stay in the order in which they were put in.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Object(Vec<(String, Json)>);

impl Object {
    /// An empty object.
    pub fn new() -> Self {
        Self::default()
    }

    /// The object with one more key at its end.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Json>) -> Self {
        self.0.push((key.to_owned(), value.into()));
        self
    }

    /// Puts one more key at its end.
    pub fn put(&mut self, key: &str, value: impl Into<Json>) {
        self.0.push((key.to_owned(), value.into()));
    }

    /// The keys, in their order.
    #[cfg(test)]
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(key, _)| key.as_str())
    }

    /// The object as one line of JSON, its keys in their order.
    pub fn text(&self) -> String {
        let mut out = String::new();
        write_object(self, &mut out);
        out
    }
}

/// Writes a value as JSON.
fn write(json: &Json, out: &mut String) {
    match json {
        Json::Value(value) => out.push_str(&value.to_string()),
        Json::Raw(text) => out.push_str(text),
        Json::Object(object) => write_object(object, out),
        Json::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write(item, out);
            }
            out.push(']');
        }
    }
}

/// Writes an object as JSON, its keys in their order.
fn write_object(object: &Object, out: &mut String) {
    out.push('{');
    for (index, (key, value)) in object.0.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&Value::String(key.clone()).to_string());
        out.push(':');
        write(value, out);
    }
    out.push('}');
}

/// The value null.
pub fn null() -> Json {
    Json::Value(Value::Null)
}

impl From<Value> for Json {
    fn from(value: Value) -> Self {
        Self::Value(value)
    }
}

impl From<Object> for Json {
    fn from(object: Object) -> Self {
        Self::Object(object)
    }
}

impl From<Vec<Json>> for Json {
    fn from(items: Vec<Json>) -> Self {
        Self::Array(items)
    }
}

impl From<&str> for Json {
    fn from(text: &str) -> Self {
        Self::Value(Value::from(text))
    }
}

impl From<String> for Json {
    fn from(text: String) -> Self {
        Self::Value(Value::from(text))
    }
}

impl From<&String> for Json {
    fn from(text: &String) -> Self {
        Self::Value(Value::from(text.as_str()))
    }
}

impl From<bool> for Json {
    fn from(flag: bool) -> Self {
        Self::Value(Value::from(flag))
    }
}

impl From<u64> for Json {
    fn from(number: u64) -> Self {
        Self::Value(Value::from(number))
    }
}

/// The largest whole number that a number of JavaScript holds exactly.
const WHOLE_MOST: f64 = 9_007_199_254_740_992.0;

impl From<f64> for Json {
    /// A number as the harness writes it, as JavaScript does: a whole number with no fraction,
    /// `30` and not `30.0`.
    fn from(number: f64) -> Self {
        if number.trunc().to_bits() == number.to_bits() && number.abs() < WHOLE_MOST {
            // Whole, and within what an i64 holds.
            return Self::Value(Value::from(number as i64));
        }
        Self::Value(Value::from(number))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_keeps_the_order_of_its_keys_at_every_depth() {
        let object = Object::new()
            .with("zeta", "z")
            .with("alpha", Object::new().with("b", 1_u64).with("a", true))
            .with(
                "mid",
                vec![Json::from(Object::new().with("y", null()).with("x", 0.5))],
            );
        let text = object.text();
        assert_eq!(
            text, r#"{"zeta":"z","alpha":{"b":1,"a":true},"mid":[{"y":null,"x":0.5}]}"#,
            "the ordered writer of the dialect sorted or spaced its keys: look at write_object in crates/hive-testkit/src/fake/claude/json.rs"
        );
        let read: Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("the ordered writer wrote no JSON: {error}: {text}"));
        assert_eq!(read["alpha"]["a"], true);
        assert_eq!(object.keys().collect::<Vec<_>>(), ["zeta", "alpha", "mid"]);
    }

    #[test]
    fn a_whole_number_is_written_with_no_fraction_as_the_harness_writes_it() {
        let text = Object::new()
            .with("used", 30.0)
            .with("cost", 0.0)
            .with("spend", 112.5)
            .with("small", 0.0124)
            .text();
        assert_eq!(
            text, r#"{"used":30,"cost":0,"spend":112.5,"small":0.0124}"#,
            "a whole number was written with a fraction: look at From<f64> for Json in crates/hive-testkit/src/fake/claude/json.rs"
        );
    }

    #[test]
    fn a_key_and_a_string_are_escaped_as_json_escapes_them() {
        let text = Object::new().with("a \"key\"", "a\nline\\with\u{1}").text();
        let read: Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("the escaped object is no JSON: {error}: {text}"));
        assert_eq!(read["a \"key\""], "a\nline\\with\u{1}");
    }
}
