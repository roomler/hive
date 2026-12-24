//! The rule that holds for the person a call that no rule could read whole.
//!
//! Half of a character, as a cut text ends with ([`halves`](super::halves)), is read as U+FFFD, and
//! the rules judge the rest of the call. What the half stood for is lost to them, while the
//! harness runs the call as it wrote it. So a call that no rule refused is no call that the rules
//! let go: this rule holds it, and the person looks at it.
//!
//! It is asked after every other rule of the list, so that a refusal stands and is not turned into
//! a question by half of a character. A rule that lets a call go ends no answer, so it does not
//! pass by this one, and no standing rule answers a request that the interceptor holds.
//!
//! It looks for a half in the input of the call, and for U+FFFD in the name of the tool, which the
//! adapter gives with each half made whole. An input that holds U+FFFD itself is whole.
//!
//! The list has 10 ms for a call, and a scan of the escapes of some MiB takes longer. So a quick
//! look comes first: an input without `\ud` or `\uD` holds no half and is not scanned. The harness
//! writes a whole character beyond the first plane as it is and escapes a half alone, so an ordinary
//! call ends there. An input with one that is longer than [`SCANNED_MOST`] is not scanned either: it
//! counts as one that could not be read whole, with a reason of its own ([`TOO_LONG`]). So no call
//! gets past the list by its size.
//!
//! The rule is code whose time is linear in the size of the input, and it fails open: where the
//! daemon is not reached, what the other rules of its point do there is done.

use std::borrow::Cow;

use hive_core::name::RuleName;

use super::halves::made_whole;
use crate::contract::{Action, Answered, Ask, Point, Rule, Runner, Subject, Unreachable, Verdict};

/// The name of the rule in the list.
pub const NAME: &str = "unread-part";

/// The reason of its hold, which the person reads.
pub const REASON: &str = "A part of this call could not be read: it holds half of a character, as a text that was cut ends with. No rule of Hive refused the rest of it, and none could judge that part, so Hive asks you";

/// The reason of its hold of an input that is too long to be checked, which the person reads.
pub const TOO_LONG: &str = "This call is too long to be checked: its input is over 1 MiB, and it holds what may be half of a character, as a text that was cut ends with. No rule of Hive refused what it read of the call, and none could judge such a part, so Hive asks you";

/// The most bytes of an input that are scanned for a half: 1 MiB, whose scan fits into the time of
/// the list also on a machine at full load.
pub const SCANNED_MOST: usize = 1024 * 1024;

/// The points at which a call is judged, which are those at which the rule may stand.
pub const POINTS: [Point; 2] = [Point::ToolAboutToRun, Point::PermissionRequested];

/// The rule.
pub struct UnreadPart {
    name: RuleName,
    points: Vec<Point>,
}

impl UnreadPart {
    /// The rule at each of [`POINTS`] at which `judged` says that a call is judged, or `None` where
    /// it is at neither.
    pub fn at(judged: impl Fn(Point) -> bool) -> Option<Self> {
        let points: Vec<Point> = POINTS.into_iter().filter(|point| judged(*point)).collect();
        let name = NAME
            .parse()
            .unwrap_or_else(|error| unreachable!("{NAME} is a name of a rule: {error:?}"));
        (!points.is_empty()).then_some(Self { name, points })
    }
}

/// Whether `json` holds the beginning of an escape of a half, `\ud` or `\uD`. Where it does not,
/// there is no half. It looks at every byte in the same way, so its time does not depend on what
/// they are.
fn may_hold_a_half(json: &str) -> bool {
    let bytes = json.as_bytes();
    let (Some(second), Some(third)) = (bytes.get(1..), bytes.get(2..)) else {
        return false;
    };
    (bytes.iter().zip(second).zip(third)).fold(false, |found, ((first, second), third)| {
        found | ((*first == b'\\') & (*second == b'u') & (*third | 0x20 == b'd'))
    })
}

/// Whether `json` holds a half that stands alone, by a scan of its escapes.
fn holds_a_half(json: &str) -> bool {
    matches!(made_whole(json), Cow::Owned(_))
}

/// Why the input `json` of a call could not be read whole, or `None` where it could. `scan` says
/// whether a text holds a half ([`holds_a_half`]).
fn unread(json: &str, scan: impl FnOnce(&str) -> bool) -> Option<&'static str> {
    if !may_hold_a_half(json) {
        return None;
    }
    if json.len() > SCANNED_MOST {
        return Some(TOO_LONG);
    }
    scan(json).then_some(REASON)
}

impl Rule for UnreadPart {
    fn name(&self) -> &RuleName {
        &self.name
    }

    fn points(&self) -> &[Point] {
        &self.points
    }

    fn runs(&self) -> Runner {
        Runner::Code
    }

    fn reports_only(&self) -> bool {
        false
    }

    fn unreachable(&self) -> Unreachable {
        Unreachable::Open
    }

    fn answered(&self) -> Answered {
        Answered::Home
    }

    fn evaluate(&self, ask: &Ask) -> Option<Verdict> {
        let Subject::ToolCall { tool, input, .. } = &ask.subject else {
            return None;
        };
        let reason = if tool.reported().contains(char::REPLACEMENT_CHARACTER) {
            REASON
        } else {
            unread(input.get(), holds_a_half)?
        };
        Some(Verdict::Act(Action::Hold {
            reason: reason.to_owned(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES};
    use hive_core::time::Timestamp;
    use serde_json::value::RawValue;

    use super::*;
    use crate::contract::Through;

    fn ask(tool: &str, input: &str) -> Ask {
        let at = Timestamp::from_unix_millis(1_700_000_000_000).expect("a time");
        Ask::new(
            Point::ToolAboutToRun,
            Through::Hook,
            at,
            NodeId::new(at, [3; RANDOM_BYTES]),
            Subject::ToolCall {
                tool: ExternalId::from_reported(tool).expect("a name of a tool"),
                class: None,
                input: RawValue::from_string(input.to_owned()).expect("a value of JSON"),
            },
        )
    }

    #[test]
    fn a_call_that_holds_half_a_character_is_held_and_a_whole_one_is_left() {
        let rule = UnreadPart::at(|_| true).expect("a rule");
        for (tool, input, held) in [
            ("Bash", r#"{"command":"ls"}"#, false),
            ("Bash", r#"{"command":"ls \ud83d"}"#, true),
            ("Read", r#"{"file_path":"/work/\ude00.txt"}"#, true),
            ("Bash", r#"{"a\ud83d":{"b":[1]}}"#, true),
            ("Bash", r#"{"command":"echo \ud83d\ude00"}"#, false),
            ("Bash", r#"{"command":"echo \\ud83d"}"#, false),
            // The sign itself, which the agent wrote, is a character like any other.
            ("Write", "{\"content\":\"\u{fffd}\"}", false),
            ("mcp__one__\u{fffd}", "{}", true),
            ("mcp__one__\u{e9}", "{}", false),
        ] {
            let expected = held.then(|| {
                Verdict::Act(Action::Hold {
                    reason: REASON.to_owned(),
                })
            });
            assert_eq!(rule.evaluate(&ask(tool, input)), expected, "{tool} {input}");
        }
        // What is no call holds nothing for the person to look at.
        let mut other = ask("Bash", "{}");
        other.subject = Subject::Lifecycle;
        assert_eq!(rule.evaluate(&other), None);
    }

    /// An input is scanned only where it may hold a half and is not too long. The scans are counted.
    #[test]
    fn a_large_input_is_not_scanned_and_is_held_where_it_may_hold_a_half() {
        let of = |text: &str, len: usize| {
            let filled = len - text.len() - 2;
            format!("\"{}{text}\"", "x".repeat(filled))
        };
        let large = 8 * SCANNED_MOST;
        for (text, len, scans, reason) in [
            ("ls", 64, 0, None),
            (r"\u00e9 \n \\", 64, 0, None),
            (r"\ud83d", 64, 1, Some(REASON)),
            (r"\uD83D", 64, 1, Some(REASON)),
            (r"\ud83d\ude00", 64, 1, None),
            (r"\\ud83d", 64, 1, None),
            (r"\ud83d", SCANNED_MOST, 1, Some(REASON)),
            (r"\ud83d", SCANNED_MOST + 1, 0, Some(TOO_LONG)),
            (r"\uD83D", large, 0, Some(TOO_LONG)),
            (r"\u00e9", large, 0, None),
            ("\u{1f600}\u{fffd}", large, 0, None),
        ] {
            let input = of(text, len);
            assert_eq!(input.len(), len, "{text}");
            let scanned = Cell::new(0);
            let found = unread(&input, |json| {
                scanned.set(scanned.get() + 1);
                holds_a_half(json)
            });
            assert_eq!((scanned.get(), found), (scans, reason), "{text} of {len}");
        }
        for short in ["", "1", "{}"] {
            assert!(!may_hold_a_half(short), "{short}");
        }
        // The rule gives the reason to the person.
        let rule = UnreadPart::at(|_| true).expect("a rule");
        let held = rule.evaluate(&ask("Write", &of(r"\ud83d", large)));
        let reason = TOO_LONG.to_owned();
        assert_eq!(held, Some(Verdict::Act(Action::Hold { reason })));
    }

    #[test]
    fn the_rule_stands_where_a_call_is_judged_and_nowhere_else() {
        let points = |judged: &[Point]| {
            UnreadPart::at(|point| judged.contains(&point)).map(|rule| rule.points().to_vec())
        };
        assert_eq!(points(Point::ALL), Some(POINTS.to_vec()));
        assert_eq!(
            points(&[Point::PermissionRequested, Point::PromptSubmitted]),
            Some(vec![Point::PermissionRequested])
        );
        assert_eq!(
            points(&[Point::PromptSubmitted, Point::ToolResultBack]),
            None
        );
    }
}
