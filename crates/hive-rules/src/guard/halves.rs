//! Halves of a surrogate pair in a text of JSON.
//!
//! JavaScript cuts a text between the two halves of a character beyond the first plane, and its
//! `JSON.stringify` then writes the half that is left as an escape, as `\ud83d`. That is JSON by its
//! grammar, but no text that Rust can hold, so `serde_json` refuses the whole value. A rule that
//! took such an input for unreadable would let go whatever stands beside the half.

use std::borrow::Cow;

/// The length of an escape by a number, `\ud83d`.
const ESCAPE: usize = 6;

/// Whether `json` holds the beginning of an escape of a half, `\ud` or `\uD`. Where it does not,
/// there is no half. It looks at every byte in the same way, so its time does not depend on what
/// they are.
pub(super) fn may_hold_a_half(json: &str) -> bool {
    let bytes = json.as_bytes();
    let (Some(second), Some(third)) = (bytes.get(1..), bytes.get(2..)) else {
        return false;
    };
    (bytes.iter().zip(second).zip(third)).fold(false, |found, ((first, second), third)| {
        found | ((*first == b'\\') & (*second == b'u') & (*third | 0x20 == b'd'))
    })
}

/// `json`, a value of JSON, with U+FFFD in place of each half of a surrogate pair that stands
/// alone, as JavaScript writes a text that must be whole. Every other byte stays. It takes time
/// linear in the text.
pub fn made_whole(json: &str) -> Cow<'_, str> {
    if !may_hold_a_half(json) {
        return Cow::Borrowed(json);
    }
    let mut whole = String::new();
    // Up to where `json` is in `whole`.
    let mut copied = 0;
    let mut at = 0;
    while let Some(next) = json[at..].find('\\') {
        at += next;
        let Some(unit) = unit(&json[at..]) else {
            // The backslash and the character that it escapes, which may be a backslash itself.
            let escaped = json[at + 1..].chars().next().map_or(0, char::len_utf8);
            at += 1 + escaped;
            continue;
        };
        let after = at + ESCAPE;
        at = match unit {
            0xd800..=0xdbff if matches!(self::unit(&json[after..]), Some(0xdc00..=0xdfff)) => {
                after + ESCAPE
            }
            0xd800..=0xdfff => {
                whole.push_str(&json[copied..at]);
                whole.push(char::REPLACEMENT_CHARACTER);
                copied = after;
                after
            }
            _ => after,
        };
    }
    if copied == 0 {
        return Cow::Borrowed(json);
    }
    whole.push_str(&json[copied..]);
    Cow::Owned(whole)
}

/// The number of the escape `\uXXXX` with which `text` begins, if it begins with one.
fn unit(text: &str) -> Option<u32> {
    let digits = text.strip_prefix("\\u")?.get(..4)?;
    digits
        .bytes()
        .all(|digit| digit.is_ascii_hexdigit())
        .then(|| u32::from_str_radix(digits, 16).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use serde_json::Value;

    use super::*;

    #[test]
    fn a_half_that_stands_alone_is_read_as_the_sign_of_a_lost_character() {
        for (json, reads) in [
            (r#""a\ud83d""#, "a\u{fffd}"),
            (r#""\ude00b""#, "\u{fffd}b"),
            (r#""\uD83D\uDE00""#, "\u{1f600}"),
            (r#""\ud83d\ud83d\ude00""#, "\u{fffd}\u{1f600}"),
            (r#""\ude00\ud83d""#, "\u{fffd}\u{fffd}"),
            (r#""\ud83d\n""#, "\u{fffd}\n"),
            (r#""\ud83dA""#, "\u{fffd}A"),
            // The text \ud83d as it stands, behind a backslash that is escaped.
            (r#""\\ud83d""#, r"\ud83d"),
            (r#""\\\ud83d""#, "\\\u{fffd}"),
            (r#""\u00e9é""#, "éé"),
        ] {
            let read: Value = serde_json::from_str(&made_whole(json)).expect("a value");
            assert_eq!(read, Value::from(reads), "{json}");
        }
    }

    #[test]
    fn what_is_no_escape_of_json_stays_as_it_is() {
        for text in ["", "\\", "\\u", "\\ud83", "\\ud83é", "\\é", "\\u+d83", "{}"] {
            assert!(matches!(made_whole(text), Cow::Borrowed(same) if same == text));
        }
    }

    proptest! {
        /// A value that reads keeps every byte.
        #[test]
        fn a_value_that_reads_stays_byte_for_byte(text in any::<String>(), units in any::<Vec<u16>>()) {
            let plain = serde_json::to_string(&text).expect("a text is JSON");
            prop_assert!(matches!(made_whole(&plain), Cow::Borrowed(same) if same == plain));

            // The units as JavaScript reads them, each written as an escape.
            let escaped: String = units.iter().map(|unit| format!("\\u{unit:04x}")).collect();
            let quoted = format!("\"{escaped}\"");
            let read: Value = serde_json::from_str(&made_whole(&quoted)).expect("a value");
            prop_assert_eq!(read, Value::from(String::from_utf16_lossy(&units)));
        }
    }
}
