//! The writers of the three formats, for the round trip of the property tests (the module doc of
//! `format`).
//!
//! A text is written in double quotes with a backslash before `"` and `\`, the short escapes of
//! JSON for a line feed, a tab, a carriage return, a backspace and a form feed, and `\uXXXX` for
//! every other character that TOML or YAML does not take as it is: the other controls, delete,
//! the controls of Latin-1, the byte order mark and the two characters that are no character.
//! TOML 1.0 and YAML 1.2 read every such escape the same way.

use serde_json::Value;

/// An object as TOML: one line `"key" = <value>` for each key of the object, a value as an inline
/// value: a string in basic quotes, an integer as JSON writes it, a float by its shortest spelling
/// with a point or an exponent, an array in brackets, an object as an inline table on one line,
/// and a key whose value is null left out. A value that is no object is written as the value of
/// the key `value`.
pub(super) fn toml(value: &Value) -> String {
    let mut text = String::new();
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                if value.is_null() {
                    continue;
                }
                quote(&mut text, key);
                text.push_str(" = ");
                toml_value(&mut text, value);
                text.push('\n');
            }
        }
        other => {
            text.push_str("value = ");
            toml_value(&mut text, other);
            text.push('\n');
        }
    }
    text
}

/// A value of TOML inline.
fn toml_value(text: &mut String, value: &Value) {
    match value {
        Value::Null => text.push_str("\"\""),
        Value::Bool(yes) => text.push_str(if *yes { "true" } else { "false" }),
        Value::Number(number) => number_value(text, number),
        Value::String(string) => quote(text, string),
        Value::Array(items) => {
            text.push('[');
            for (index, item) in items.iter().filter(|item| !item.is_null()).enumerate() {
                if index > 0 {
                    text.push_str(", ");
                }
                toml_value(text, item);
            }
            text.push(']');
        }
        Value::Object(object) => {
            text.push('{');
            let entries = object.iter().filter(|(_, value)| !value.is_null());
            for (index, (key, value)) in entries.enumerate() {
                text.push_str(if index > 0 { ", " } else { " " });
                quote(text, key);
                text.push_str(" = ");
                toml_value(text, value);
            }
            text.push_str(if object.is_empty() { "}" } else { " }" });
        }
    }
}

/// A number: an integer as it is, and a float by the shortest spelling that reads back to it,
/// which has a point or an exponent, as both TOML and YAML ask of a float.
fn number_value(text: &mut String, number: &serde_json::Number) {
    if number.is_f64() {
        let float = number.as_f64().unwrap_or_default();
        text.push_str(&format!("{float:?}"));
    } else {
        text.push_str(&number.to_string());
    }
}

/// A value as YAML: the JSON of the value, with its texts written as the module doc says, which
/// YAML 1.2 reads.
pub(super) fn yaml(value: &Value) -> String {
    let mut text = String::new();
    json_value(&mut text, value);
    text.push('\n');
    text
}

/// A front matter and a body as Markdown: `---`, the JSON of the value, `---`, the body.
pub(super) fn markdown(value: &Value, body: &str) -> String {
    let mut text = String::from("---\n");
    json_value(&mut text, value);
    text.push_str("\n---\n");
    text.push_str(body);
    text
}

/// A value as JSON on one line, with a space after each `:` and `,`.
fn json_value(text: &mut String, value: &Value) {
    match value {
        Value::Null => text.push_str("null"),
        Value::Bool(yes) => text.push_str(if *yes { "true" } else { "false" }),
        Value::Number(number) => number_value(text, number),
        Value::String(string) => quote(text, string),
        Value::Array(items) => {
            text.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    text.push_str(", ");
                }
                json_value(text, item);
            }
            text.push(']');
        }
        Value::Object(object) => {
            text.push('{');
            for (index, (key, value)) in object.iter().enumerate() {
                if index > 0 {
                    text.push_str(", ");
                }
                quote(text, key);
                text.push_str(": ");
                json_value(text, value);
            }
            text.push('}');
        }
    }
}

/// A text in double quotes, as the module doc says.
fn quote(text: &mut String, string: &str) {
    text.push('"');
    for character in string.chars() {
        match character {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\t' => text.push_str("\\t"),
            '\r' => text.push_str("\\r"),
            '\u{8}' => text.push_str("\\b"),
            '\u{c}' => text.push_str("\\f"),
            '\u{0}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}' => {
                text.push_str(&format!("\\u{:04X}", u32::from(character)));
            }
            other => text.push(other),
        }
    }
    text.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_quoted_with_the_escapes_both_formats_read() {
        let mut text = String::new();
        quote(&mut text, "a\"b\\c\nd\u{1}\u{7f}\u{85}\u{feff}é");
        assert_eq!(text, "\"a\\\"b\\\\c\\nd\\u0001\\u007F\\u0085\\uFEFFé\"");
    }

    #[test]
    fn toml_is_one_line_a_key_and_drops_null() {
        let value = serde_json::json!({
            "name": "x",
            "count": 2,
            "share": 0.5,
            "big": 1e300,
            "skip": null,
            "list": [1, null, 2],
            "table": {"5m": true, "none": null},
            "empty": {}
        });
        assert_eq!(
            toml(&value),
            "\"big\" = 1e300\n\"count\" = 2\n\"empty\" = {}\n\"list\" = [1, 2]\n\
             \"name\" = \"x\"\n\"share\" = 0.5\n\"table\" = { \"5m\" = true }\n"
        );
        assert_eq!(
            yaml(&value),
            "{\"big\": 1e300, \"count\": 2, \"empty\": {}, \"list\": [1, null, 2], \"name\": \"x\", \
             \"share\": 0.5, \"skip\": null, \"table\": {\"5m\": true, \"none\": null}}\n"
        );
        assert_eq!(
            markdown(&serde_json::json!({"a": 1}), "body\n"),
            "---\n{\"a\": 1}\n---\nbody\n"
        );
    }
}
