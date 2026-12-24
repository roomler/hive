//! The title of a session, which Claude Code keeps in the transcript as a record of its own.
//!
//! | The record | What it holds |
//! |---|---|
//! | `agent-name` | the name that the session was given, by the person or by who started it |
//! | `ai-title` | the title that the harness made of the words of the session |
//!
//! Both are written again as the session goes on, and the last of each counts. The view of the
//! conversation passes them over (`super::PASSED`).

use hive_adapter::Raw;
use serde::Deserialize;

/// The title that a line gives its session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Title {
    /// The title.
    pub text: Raw,
    /// Whether the session was given it. Else the harness made it.
    pub given: bool,
}

/// What this reads of a line.
#[derive(Deserialize)]
#[serde(tag = "type")]
enum Record {
    #[serde(rename = "agent-name")]
    Name {
        #[serde(rename = "agentName")]
        name: String,
    },
    #[serde(rename = "ai-title")]
    Made {
        #[serde(rename = "aiTitle")]
        title: String,
    },
    #[serde(other)]
    Other,
}

/// The title that the line `line` gives its session, or `None` where it is no such record or holds
/// no word.
pub fn title(line: &[u8]) -> Option<Title> {
    // Most lines are none, and some are long: they are not read as JSON.
    let line = std::str::from_utf8(line).ok()?;
    if !line.contains("\"agent-name\"") && !line.contains("\"ai-title\"") {
        return None;
    }
    let (text, given) = match serde_json::from_str(line).ok()? {
        Record::Name { name } => (name, true),
        Record::Made { title } => (title, false),
        Record::Other => return None,
    };
    (!text.trim().is_empty()).then(|| Title {
        text: Raw::new(text),
        given,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(line: &str) -> Option<(String, bool)> {
        title(line.as_bytes()).map(|title| (title.text.as_str().to_owned(), title.given))
    }

    #[test]
    fn a_record_of_a_name_or_a_title_gives_it_and_no_other_line_does() {
        assert_eq!(
            of(r#"{"type":"agent-name","agentName":"The barn","sessionId":"s"}"#),
            Some(("The barn".to_owned(), true))
        );
        assert_eq!(
            of(r#"{"sessionId":"s","aiTitle":"Count \"the\" tools","type":"ai-title"}"#),
            Some(("Count \"the\" tools".to_owned(), false))
        );
        for line in [
            "",
            "ai-title",
            r#"{"type":"ai-title"}"#,
            r#"{"type":"ai-title","aiTitle":" "}"#,
            r#"{"type":"ai-title","aiTitle":7}"#,
            r#"{"type":"user","message":{"content":"\"ai-title\""},"aiTitle":"no"}"#,
            r#"{"type":"user","kind":"ai-title","aiTitle":"no"}"#,
            r#"{"type":"ai-title","aiTitle":"a"#,
        ] {
            assert_eq!(of(line), None, "{line}");
        }
    }

    /// Every recording that holds a title or a name gives one, and near its end: at the end, and at
    /// each time while the session went on. The daemon looks through the last 192 KiB.
    #[test]
    fn a_title_of_the_recordings_stands_near_the_end_of_the_file_at_each_time() {
        let mut titled = 0;
        for (name, transcript) in &*super::super::tests::RECORDINGS {
            let name = name.display();
            // How many bytes stand from the start of the last title to the end of the line.
            let mut since = None;
            for line in transcript.split_inclusive(|byte| *byte == b'\n') {
                since = if title(line.strip_suffix(b"\n").unwrap_or(line)).is_some() {
                    Some(line.len())
                } else {
                    since.map(|since| since + line.len())
                };
                assert!(since <= Some(192 * 1024), "{name}: {since:?} bytes");
            }
            titled += usize::from(since.is_some());
            assert!(
                since <= Some(32 * 1024),
                "{name}: {since:?} bytes at its end"
            );
        }
        assert!(titled >= 9, "{titled} recordings hold a title");
    }
}
