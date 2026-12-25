//! The rule that picks the one event an id holds, and the parts in which two events of an id
//! differ.
//!
//! Every store calls [`held_first`], so that two stores given the same events in any order hold
//! the same event for each id. The rule is a total order on the texts of one id, so the event
//! held is the first of all the events of the id that came, whatever their order. What a text
//! states of its envelope is read by `hive-core` alone ([`Stated`]), for a read event and an
//! unread one alike, so the rule and the reader of events cannot drift apart.

use core::cmp::Ordering;
use std::collections::BTreeSet;

use hive_core::event::{ReadEvent, Source, Stated};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

use super::events::{Part, Stored};

/// One event of an id, as a store compares it: what this build read, what the text states of its
/// envelope, and the text that came. The three are of one text: a store takes them from
/// `ReadEvent::from_text_stated`, or from a [`Stored`].
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// The event, read or unread.
    pub event: &'a ReadEvent,
    /// What its text states of its envelope.
    pub stated: &'a Stated,
    /// Its text.
    pub text: &'a RawValue,
}

impl<'a> Candidate<'a> {
    /// The event a store holds, as a candidate.
    pub fn of(stored: &'a Stored) -> Self {
        Self {
            event: &stored.event,
            stated: &stored.stated,
            text: &stored.text,
        }
    }
}

/// Which of two events of one id comes first, and is held. `Less` means that `a` comes first.
///
/// In this order, each step deciding only where the one before is equal:
///
/// 1. the later version of its kind, as the text states it, before the earlier;
/// 2. the source, in the order `hive`, `launch_stream`, `hook`, `telemetry`, `status_line`,
///    `transcript_import`, and then every other source of the grammar of a source by its name;
/// 3. the earlier time, as the text states it;
/// 4. the text, byte by byte.
///
/// Every step reads what the text states of its envelope ([`Stated`]) and nothing else, so every
/// build orders two texts alike. No step reads whether this build reads the event: a version names
/// the data of a kind and not the envelope, so two builds that know the version can differ in what
/// they read. A text whose actor is of a kind that an older build does not have is unread there and
/// read by the later build, so a step that put a read event first would hold another event in each
/// of the two, and an older build would keep out a text that a later build holds, which no upgrade
/// brings back. The event an id holds would then depend on whether its texts came before or after
/// an upgrade, which is the order of arrival in another form.
///
/// What this costs: a text that this build cannot read holds the place of one that it reads, where
/// it comes first by its source, its time and its text. The store counts and records the
/// difference, as for every two texts of one id that differ ([`differs`]), and a build after an
/// upgrade reads the same event.
///
/// The order of the sources is fixed for the same reason: the six named sources in their order,
/// and every other source of the grammar after them by its name alone. A source that a later build
/// names takes no place among the six, because an older build, which does not know it, orders it
/// by its name.
///
/// Where a text does not state its version, its source or its time in a form this build reads, so
/// that `Stated` gives `None` for it (a version that is no whole number from 1, a source of
/// another grammar such as `"API"`, a time that is no time of Hive, or the part left out), the
/// event stands after every event that states that part in a form this build reads, and two such
/// events go on to the next step. Every build reads that grammar alike, since `Stated` reads it.
/// The last step makes the order total: two texts are equal only where they are one text, and one
/// text is one event.
pub fn held_first(a: Candidate<'_>, b: Candidate<'_>) -> Ordering {
    later_first(a.stated.version, b.stated.version)
        .then_with(|| {
            source_rank(a.stated.source.as_ref()).cmp(&source_rank(b.stated.source.as_ref()))
        })
        .then_with(|| stated_first(a.stated.at, b.stated.at))
        .then_with(|| a.text.get().as_bytes().cmp(b.text.get().as_bytes()))
}

/// The later of two stated values first, and a value not stated after every stated one.
fn later_first<T: Ord>(a: Option<T>, b: Option<T>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => b.cmp(&a),
        (a, b) => a.is_none().cmp(&b.is_none()),
    }
}

/// The earlier of two stated values first, and a value not stated after every stated one.
fn stated_first<T: Ord>(a: Option<T>, b: Option<T>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(&b),
        (a, b) => a.is_none().cmp(&b.is_none()),
    }
}

/// Where a source stands in the order of the held event: its place among the six named sources,
/// then a source of the same grammar by its name alone, then a source not stated in a form this
/// build reads. A source that a later build names goes to the arm of the names, never to a place
/// of its own.
fn source_rank(source: Option<&Source>) -> (u8, &str) {
    match source {
        Some(Source::Hive) => (0, ""),
        Some(Source::LaunchStream) => (1, ""),
        Some(Source::Hook) => (2, ""),
        Some(Source::Telemetry) => (3, ""),
        Some(Source::StatusLine) => (4, ""),
        Some(Source::TranscriptImport) => (5, ""),
        Some(other) => (6, other.as_str()),
        None => (7, ""),
    }
}

/// The names of the envelope that the parts of a difference other than [`Part::Text`] cover, and
/// the source, the time and the version, which are no part of one.
const ENVELOPE: [&str; 12] = [
    "id", "at", "node", "source", "run", "agent", "session", "turn", "actor", "kind", "version",
    "data",
];

/// The parts in which two events of one id differ, beyond their source, their time and the version
/// each was written in, or `None` where they differ in nothing else.
///
/// The kind, the ids of the tree and the node are compared as each text states them ([`Stated`]),
/// read or unread. The actor, the data and the fields of the envelope that this build does not
/// know are compared where this build can bring the two to one version: where both are read, as
/// this build writes them, and otherwise where both texts state the same version, as each text
/// says them. A value that a reader takes as left out (a null, an empty list or an empty object)
/// is the same as no value. Where an unread event is of another version than the other event, those
/// parts are not compared, since this build cannot say what either version carries.
pub fn differs(a: Candidate<'_>, b: Candidate<'_>) -> Option<BTreeSet<Part>> {
    let mut parts = BTreeSet::new();
    let (x, y) = (a.stated, b.stated);
    if x.kind != y.kind {
        parts.insert(Part::Kind);
    }
    if (x.run, x.agent, x.session, x.turn) != (y.run, y.agent, y.session, y.turn) {
        parts.insert(Part::Tree);
    }
    if x.node != y.node {
        parts.insert(Part::Node);
    }
    let both_read = matches!((a.event, b.event), (ReadEvent::Read(_), ReadEvent::Read(_)));
    if both_read || x.version == y.version {
        let (said_a, said_b) = (said(a), said(b));
        let field = |said: &Map<String, Value>, name: &str| {
            said.get(name)
                .map_or(Value::Null, |value| bare(value.clone()))
        };
        if field(&said_a, "actor") != field(&said_b, "actor") {
            parts.insert(Part::Actor);
        }
        if field(&said_a, "data") != field(&said_b, "data") {
            parts.insert(Part::Data);
        }
        let rest = |said: &Map<String, Value>| -> Vec<(String, Value)> {
            let mut rest: Vec<(String, Value)> = said
                .iter()
                .filter(|(name, _)| !ENVELOPE.contains(&name.as_str()))
                .map(|(name, value)| (name.clone(), bare(value.clone())))
                .filter(|(_, value)| !value.is_null())
                .collect();
            rest.sort_by(|(a, _), (b, _)| a.cmp(b));
            rest
        };
        if rest(&said_a) != rest(&said_b) {
            parts.insert(Part::Text);
        }
    }
    (!parts.is_empty()).then_some(parts)
}

/// The fields of an event as JSON: a read event as this build writes it, and an unread one as its
/// text says it.
fn said(candidate: Candidate<'_>) -> Map<String, Value> {
    let value = match candidate.event {
        ReadEvent::Read(event) => serde_json::to_value(event).ok(),
        ReadEvent::Unread(_) => serde_json::from_str(candidate.text.get()).ok(),
    };
    match value {
        Some(Value::Object(fields)) => fields,
        _ => Map::new(),
    }
}

/// A value with every name of an object left out whose value a reader takes as left out: a null,
/// an empty list or an empty object, at any depth. What is left out is `null`.
fn bare(value: Value) -> Value {
    match value {
        Value::Object(fields) => {
            let fields: Map<String, Value> = fields
                .into_iter()
                .map(|(name, value)| (name, bare(value)))
                .filter(|(_, value)| !value.is_null())
                .collect();
            if fields.is_empty() {
                Value::Null
            } else {
                Value::Object(fields)
            }
        }
        Value::Array(values) if values.is_empty() => Value::Null,
        Value::Array(values) => Value::Array(values.into_iter().map(bare).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hive_core::event::ReadEvent;
    use serde_json::json;

    /// An event of every part this build reads, as a text, changed by `change`.
    fn text(change: impl FnOnce(&mut Value)) -> String {
        let mut event = json!({
            "id": "019af81b-6c00-7707-8707-070707070707",
            "at": "2026-12-07T10:00:00.000Z",
            "node": "019af81b-6c00-7707-8707-070707070708",
            "source": "hook",
            "run": "019af81b-6c00-7707-8707-070707070709",
            "agent": null,
            "session": null,
            "turn": null,
            "actor": null,
            "kind": "run.ended",
            "version": 1,
            "data": {"outcome": "closed"},
        });
        change(&mut event);
        event.to_string()
    }

    /// The order of two texts by the rule.
    fn order(a: &str, b: &str) -> Ordering {
        let read =
            |text: &str| ReadEvent::from_text_stated(serde_json::from_str(text).unwrap()).unwrap();
        let ((ea, sa), (eb, sb)) = (read(a), read(b));
        let raw = |text: &str| -> Box<RawValue> { serde_json::from_str(text).unwrap() };
        let (ra, rb) = (raw(a), raw(b));
        held_first(
            Candidate {
                event: &ea,
                stated: &sa,
                text: &ra,
            },
            Candidate {
                event: &eb,
                stated: &sb,
                text: &rb,
            },
        )
    }

    /// Each step of the order decides where the steps before it are equal, and a part not stated
    /// in a form this build reads stands after every part that is.
    #[test]
    fn each_step_of_the_order_decides_in_turn() {
        let base = text(|_| {});
        assert!(
            matches!(
                ReadEvent::from_text(serde_json::from_str(&base).unwrap()).unwrap(),
                ReadEvent::Read(_)
            ),
            "the text of the test is read in full"
        );
        let unread = text(|e| e["data"]["later"] = json!(1));
        let unread_from = |source: &str| {
            text(|e| {
                e["data"]["later"] = json!(1);
                e["source"] = json!(source);
            })
        };
        let later = text(|e| e["version"] = json!(2));
        let hive = text(|e| e["source"] = json!("hive"));
        let other = text(|e| e["source"] = json!("zz_later"));
        let api = text(|e| e["source"] = json!("API"));
        let earlier = text(|e| e["at"] = json!("2026-12-07T09:00:00.000Z"));
        let no_time = text(|e| e["at"] = json!("yesterday"));
        for (what, text) in [
            ("a later version of the text of the test", &later),
            ("the text of the test with data of a later build", &unread),
        ] {
            assert!(
                matches!(
                    ReadEvent::from_text(serde_json::from_str(text).unwrap()).unwrap(),
                    ReadEvent::Unread(_)
                ),
                "{what} is kept unread"
            );
        }
        let (unread_hive, unread_telemetry) = (unread_from("hive"), unread_from("telemetry"));
        let steps = [
            (
                "the later stated version first, though this build reads only the earlier",
                &later,
                &base,
            ),
            ("the later stated version first", &later, &unread),
            ("hive before hook", &hive, &base),
            (
                "of one version, a text this build cannot read before one it reads, where its source comes first",
                &unread_hive,
                &base,
            ),
            (
                "of one version, a text this build reads before one it cannot read, where its source comes first",
                &base,
                &unread_telemetry,
            ),
            ("the earlier time first", &earlier, &base),
        ];
        for (step, first, second) in steps {
            assert_eq!(order(first, second), Ordering::Less, "{step}");
            assert_eq!(order(second, first), Ordering::Greater, "{step}");
        }
        // Each of these is unread: it is ordered by the steps after the first.
        let unread_with = |change: fn(&mut Value)| {
            text(|e| {
                e["version"] = json!(9);
                change(e);
            })
        };
        let pairs = [
            (
                "a named source before a source of the grammar this build does not know",
                unread_with(|_| {}),
                unread_with(|e| e["source"] = json!("zz_later")),
            ),
            (
                "a source of the grammar before one of another grammar",
                unread_with(|e| e["source"] = json!("zz_later")),
                unread_with(|e| e["source"] = json!("API")),
            ),
            (
                "a source before none",
                unread_with(|e| e["source"] = json!("API")),
                unread_with(|e| {
                    e.as_object_mut().unwrap().remove("source");
                }),
            ),
            (
                "a time before one that is no time of Hive",
                unread_with(|_| {}),
                unread_with(|e| e["at"] = json!("yesterday")),
            ),
            (
                "a stated version before one that is no version",
                unread_with(|_| {}),
                unread_with(|e| e["version"] = json!("9")),
            ),
        ];
        for (step, first, second) in &pairs {
            assert_eq!(order(first, second), Ordering::Less, "{step}");
            assert_eq!(order(second, first), Ordering::Greater, "{step}");
        }
        assert_eq!(order(&base, &base), Ordering::Equal);
        assert_ne!(order(&api, &other), Ordering::Equal);
        assert_ne!(order(&no_time, &base), Ordering::Equal);
    }

    /// The stop of a worker by nobody known, in the second version of `agent.finished`, is held before
    /// every end of the worker in the first, whoever wrote it and whenever. So one that Hive wrote, and
    /// that named who stopped the worker, would be lost to it, and the kind lets no writer make one.
    #[test]
    fn a_stop_by_nobody_known_is_held_before_every_earlier_version_of_the_end() {
        let end = |source: &str, at: &str, version: u32, actor: Value, data: Value| {
            let worker =
                json!({"session": "019af81b-6c00-7707-8707-070707070710", "harness_id": "a11"});
            let text = text(|e| {
                e["kind"] = json!("agent.finished");
                e["agent"] = json!("019af81b-6c00-7707-8707-070707070711");
                e["source"] = json!(source);
                e["at"] = json!(at);
                e["version"] = json!(version);
                e["actor"] = actor;
                e["data"] = data;
                e["data"]["worker"] = worker;
            });
            let read = ReadEvent::from_text(serde_json::from_str(&text).unwrap()).unwrap();
            assert!(matches!(read, ReadEvent::Read(_)), "{text}");
            text
        };
        let (before, after) = ("2026-12-07T09:00:00.000Z", "2026-12-07T11:00:00.000Z");
        let rule = json!({"kind": "rule", "rule": "budget", "project": null});
        for source in ["launch_stream", "transcript_import"] {
            let unknown = json!({"outcome": "stopped", "stopped_by": "unknown"});
            let unknown = end(source, after, 2, Value::Null, unknown);
            for (from, actor, outcome) in [
                ("hook", Value::Null, "done"),
                ("launch_stream", Value::Null, "done"),
                ("hive", rule.clone(), "stopped"),
            ] {
                let first = end(from, before, 1, actor, json!({"outcome": outcome}));
                assert_eq!(order(&unknown, &first), Ordering::Less, "{source}, {from}");
                assert_eq!(
                    order(&first, &unknown),
                    Ordering::Greater,
                    "{source}, {from}"
                );
            }
        }
    }

    /// The six named sources come first, in their order, and every other source of the grammar
    /// after them by its name alone, a name that a later build may give a place of its own among
    /// them, such as `relay`, too. Whether this build reads a text changes nothing of it.
    #[test]
    fn a_source_is_one_of_the_six_or_placed_by_its_name() {
        let sources = [
            "hive",
            "launch_stream",
            "hook",
            "telemetry",
            "status_line",
            "transcript_import",
            "a",
            "a0",
            "a_",
            "aa",
            "relay",
            "z",
            "zz_later",
        ];
        let from = |source: &str, unread: bool| {
            text(|e| {
                e["source"] = json!(source);
                if unread {
                    e["data"]["later"] = json!(1);
                }
            })
        };
        for (at, first) in sources.iter().enumerate() {
            for second in &sources[at + 1..] {
                for (unread_first, unread_second) in
                    [(false, false), (true, false), (false, true), (true, true)]
                {
                    let (one, two) = (from(first, unread_first), from(second, unread_second));
                    assert_eq!(
                        (order(&one, &two), order(&two, &one)),
                        (Ordering::Less, Ordering::Greater),
                        "{first} comes before {second}, unread {unread_first} and {unread_second}: the six named sources in their order and every other one by its name, as the doc of held_first says. Next: mend source_rank in crates/hive-store/src/contract/held.rs"
                    );
                }
            }
        }
    }

    /// Two events that differ in their source, their time and their version differ in nothing,
    /// and each other part is named.
    #[test]
    fn a_difference_names_its_parts() {
        let parts = |a: &str, b: &str| {
            let read = |text: &str| {
                ReadEvent::from_text_stated(serde_json::from_str(text).unwrap()).unwrap()
            };
            let ((ea, sa), (eb, sb)) = (read(a), read(b));
            let raw = |text: &str| -> Box<RawValue> { serde_json::from_str(text).unwrap() };
            let (ra, rb) = (raw(a), raw(b));
            differs(
                Candidate {
                    event: &ea,
                    stated: &sa,
                    text: &ra,
                },
                Candidate {
                    event: &eb,
                    stated: &sb,
                    text: &rb,
                },
            )
        };
        let base = text(|_| {});
        let same = [
            text(|e| e["source"] = json!("telemetry")),
            text(|e| e["at"] = json!("2026-12-08T10:00:00.000Z")),
            text(|e| e["version"] = json!(3)),
            text(|e| {
                e.as_object_mut().unwrap().remove("agent");
            }),
            base.replace(',', " , "),
        ];
        for other in &same {
            assert_eq!(parts(&base, other), None, "{other}");
        }
        let cases = [
            (text(|e| e["kind"] = json!("run.later")), Part::Kind),
            (text(|e| e["data"]["outcome"] = json!("met")), Part::Data),
            (
                text(|e| e["run"] = json!("019af81b-6c00-7707-8707-07070707070a")),
                Part::Tree,
            ),
            (
                text(|e| e["node"] = json!("019af81b-6c00-7707-8707-07070707070a")),
                Part::Node,
            ),
            (
                text(|e| e["actor"] = json!({"kind": "rule", "rule": "idle"})),
                Part::Actor,
            ),
            (text(|e| e["later"] = json!(true)), Part::Text),
            (text(|e| e["data"]["later"] = json!(1)), Part::Data),
        ];
        for (other, part) in &cases {
            assert_eq!(
                parts(&base, other),
                Some(BTreeSet::from([*part])),
                "{other}"
            );
            assert_eq!(
                parts(other, &base),
                Some(BTreeSet::from([*part])),
                "{other}"
            );
        }
    }
}
