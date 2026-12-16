//! JSON as the command line prints it: one line, the names of each object in the order of their
//! letters, and ASCII alone, every character past `~` written as `\uXXXX`, a pair of them past
//! the first plane. A reader of JSON reads it back to the same value.

use serde_json::Value;

/// `value` as one line of ASCII JSON, without its line feed.
pub fn ascii(value: &Value) -> String {
    let text = value.to_string();
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        // serde_json writes every character below a space as its escape already.
        if character <= '~' {
            out.push(character);
        } else {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_ascii_and_reads_back_to_its_value() {
        let value = serde_json::json!({"path": "media/ærø", "name": "会議 \u{200e}\u{1f41d}"});
        let line = ascii(&value);
        assert!(line.is_ascii(), "{line}");
        assert_eq!(
            serde_json::from_str::<Value>(&line).expect("it reads back"),
            value
        );
    }
}
