//! The tests of the envelope, and the helpers that the tests of every family use.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use serde::Deserialize;
use serde_json::Value;

use super::*;
use crate::strategy::{
    Generator, HARNESS_SOURCES, HIVE_KEYED, ONLY_HIVE, Writer, any_event_fields, config, data,
    event_of, examples, generators, runner_of,
};

mod errors;
mod pages;
pub(in crate::event) mod places;
mod stated;

pub const RUN: &str = "019af463-8f9b-7001-8203-040506070809";
pub const AGENT: &str = "019af463-8f9b-7002-8203-040506070809";
pub const SESSION: &str = "019af463-8f9b-7003-8203-040506070809";
pub const TURN: &str = "019af463-8f9b-7004-8203-040506070809";
pub const NODE: &str = "019af463-8f9b-7005-8203-040506070809";
pub const OTHER: &str = "019af463-8f9b-7006-8203-040506070809";
pub const EVENT: &str = "019af463-8f9b-7007-8203-040506070809";
/// The id of another event, written beside [`EVENT`] in one text.
const SECOND_ID: &str = "019af463-8f9b-7009-8203-040506070809";
pub const PERSON: &str = r#"{"kind":"person","person":"019af463-8f9b-7006-8203-040506070809"}"#;

/// The text of an event of this kind, data and actor (`null` for none), in version 1, with its id
/// and the ids of the tree down to the depth.
pub fn text(id: &str, kind: &str, data: &str, actor: &str, depth: Depth) -> String {
    let at = |level: Depth, value: &str| {
        if depth >= level {
            format!(r#""{value}""#)
        } else {
            "null".to_owned()
        }
    };
    format!(
        r#"{{"id":"{id}","at":"2026-12-06T15:25:00.000Z","node":"{NODE}","source":"hook","run":{},"agent":{},"session":{},"turn":{},"actor":{actor},"kind":"{kind}","version":1,"data":{data}}}"#,
        at(Depth::Run, RUN),
        at(Depth::Agent, AGENT),
        at(Depth::Session, SESSION),
        at(Depth::Turn, TURN),
    )
}

/// Reads an event, with the rule that kept it unread as the error.
pub fn read(text: &str) -> Result<Event, EventError> {
    match text.parse::<ReadEvent>().expect("the text of an event") {
        ReadEvent::Read(event) => Ok(*event),
        ReadEvent::Unread(unread) => Err(unread.error().clone()),
    }
}

/// Reads an event and makes it again, as a node that writes it would: every rule, and the id.
pub fn made(text: &str) -> Result<Event, EventError> {
    Event::new(read(text)?.into_fields())
}

/// Reads an event, and holds that it is written back as the same text.
pub fn round_trip(text: &str) -> Event {
    let event = read(text).unwrap();
    assert_eq!(serde_json::to_string(&event).unwrap(), text);
    let again = text.parse::<ReadEvent>().unwrap();
    assert_eq!(again, ReadEvent::Read(Box::new(event.clone())));
    event
}

const ENDED: &str = r#"{"outcome":"stopped"}"#;

#[test]
fn an_event_is_written_flat_with_its_envelope() {
    let text = text(EVENT, "run.ended", ENDED, PERSON, Depth::Run);
    let event = round_trip(&text);
    assert_eq!(event.depth(), Ok(Depth::Run));
    let stopped = crate::spine::RunOutcome::Stopped;
    assert_eq!(event.data, Data::from(run::Ended { outcome: stopped }));
    let short = text.replace(r#""agent":null,"session":null,"turn":null,"#, "");
    assert_eq!(read(&short).unwrap(), event);
    let sources = [
        Source::LaunchStream,
        Source::Hook,
        Source::Telemetry,
        Source::StatusLine,
        Source::TranscriptImport,
        Source::Hive,
    ];
    assert_eq!(
        serde_json::to_string(&sources).unwrap(),
        r#"["launch_stream","hook","telemetry","status_line","transcript_import","hive"]"#
    );
}

/// The text of an event with these fields added at its end.
fn with_fields(event: &str, fields: &str) -> String {
    format!("{},{fields}}}", &event[..event.len() - 1])
}

/// The rule that ends a loop, as the actor of its iterations.
const LOOP: &str = r#"{"kind":"rule","rule":"until-green","project":null}"#;

/// The data of an iteration of a loop whose condition is a script with this exit, as this build
/// writes it.
fn iteration_data(exit: &str) -> String {
    format!(
        r#"{{"loop":"{OTHER}","number":3,"condition":"not_held","checked":{{"kind":"script","exit":{exit},"took":1200,"output":null}},"diff":null,"stopped":"no_progress"}}"#
    )
}

/// What a text says is read where it is in what this build writes for the event again: names in
/// another order, and a name whose value the reader fills in left out, in the data and in the
/// actor.
#[test]
fn a_text_in_another_order_or_with_a_null_left_out_reads_as_the_event() {
    let written = text(
        EVENT,
        "loop.iteration",
        &iteration_data(r#"{"kind":"code","code":1}"#),
        LOOP,
        Depth::Run,
    );
    let event = round_trip(&written);
    let reordered = text(
        EVENT,
        "loop.iteration",
        &format!(
            r#"{{"stopped":"no_progress","diff":null,"checked":{{"output":null,"took":1200,"exit":{{"code":1,"kind":"code"}},"kind":"script"}},"condition":"not_held","number":3,"loop":"{OTHER}"}}"#
        ),
        r#"{"rule":"until-green","kind":"rule"}"#,
        Depth::Run,
    );
    let left_out = written.replace(r#","output":null"#, "");
    let no_actor_named = text(
        EVENT,
        "run.ended",
        r#"{"outcome":"closed"}"#,
        "null",
        Depth::Run,
    );
    for text in [reordered, left_out] {
        assert_eq!(read(&text).unwrap(), event, "{text}");
    }
    let closed = read(&no_actor_named).unwrap();
    assert_eq!(
        read(&no_actor_named.replace(r#","actor":null"#, "")).unwrap(),
        closed
    );
}

/// The text of an event of a kind that this build does not know, with this data.
fn later(data: &str) -> String {
    text(EVENT, "project.created", data, PERSON, Depth::Installation)
}

/// Each line: a text that a later build or another node may write, and the part of it that this
/// build cannot read, or `None` where it reads the event in full.
fn written_elsewhere() -> Vec<(String, Option<Why>)> {
    let ended = text(EVENT, "run.ended", ENDED, PERSON, Depth::Run);
    let closed = r#"{"outcome":"closed"}"#;
    let gap = text(EVENT, "project.created", "{}", "null", Depth::Agent)
        .replace(&format!(r#""run":"{RUN}""#), r#""run":null"#);
    let iteration = |exit: &str| {
        text(
            EVENT,
            "loop.iteration",
            &iteration_data(exit),
            LOOP,
            Depth::Run,
        )
    };
    let person_id = PERSON.rsplit_once(':').unwrap().1.trim_end_matches('}');
    // The exit of a script under the evidence of a tick: an enum with a tag inside another.
    let checked = |exit: &str| {
        let data = format!(
            r#"{{"task":"{OTHER}","item":"{SECOND_ID}","evidence":{{"kind":"script","exit":{exit},"took":1200,"output":null}}}}"#
        );
        text(EVENT, "task.item_checked", &data, "null", Depth::Agent)
    };
    vec![
        // What serde's derive reads and no writer writes: a list for the data, a list for a
        // nested object, a number for the tag of a variant inside another, and a list for the
        // actor. Each is read without the rule of `read_as_written`.
        (ended.replace(ENDED, r#"["stopped"]"#), Some(Why::Data)),
        (iteration(r#"["code",1]"#), Some(Why::Data)),
        (checked(r#"{"kind":"code","code":0}"#), None),
        (checked(r#"{"kind":0,"code":0}"#), Some(Why::Data)),
        (
            ended.replace(PERSON, &format!(r#"["person",{person_id}]"#)),
            Some(Why::Envelope),
        ),
        (later(r#"{"b":1,"a":2}"#), Some(Why::Kind)),
        (later(r#"{"n":18446744073709551616}"#), Some(Why::Kind)),
        (later(r#"{"n":-9223372036854775809}"#), Some(Why::Kind)),
        (later(r#"{"x":0.10000000000000000001}"#), Some(Why::Kind)),
        (later(r#"{"x":1e2}"#), Some(Why::Kind)),
        (later(r#"{"a":1,"a":2}"#), Some(Why::Kind)),
        (later("{ \"x\" : [ 1 , 2 ] }"), Some(Why::Kind)),
        (with_fields(&ended, r#""seq":7"#), None),
        (
            ended.replace(r#""source":"hook""#, r#""source":"api""#),
            None,
        ),
        (
            ended.replace(PERSON, r#"{"kind":"team","team":"reviewers"}"#),
            Some(Why::Envelope),
        ),
        (
            ended.replace(ENDED, r#"{"outcome":"stopped","outcome":"closed"}"#),
            Some(Why::Data),
        ),
        (
            ended.replace(ENDED, r#"{"outcome":"met","x":1}"#),
            Some(Why::Data),
        ),
        (
            ended.replace(r#""version":1"#, r#""version":4294967296"#),
            Some(Why::Version),
        ),
        (
            ended.replace(r#""version":1"#, r#""version":2"#),
            Some(Why::Version),
        ),
        (
            ended.replace("run.ended", "project.re-named"),
            Some(Why::Kind),
        ),
        (
            ended.replace("run.ended", "project.created.v2"),
            Some(Why::Kind),
        ),
        (ended.replace(ENDED, closed), Some(Why::Rule)),
        (
            text(EVENT, "run.ended", ENDED, PERSON, Depth::Installation),
            Some(Why::Rule),
        ),
        (gap, Some(Why::Envelope)),
        (
            ended.replace(r#","source":"hook""#, ""),
            Some(Why::Envelope),
        ),
        (
            ended.replace(r#""node":"#, &format!(r#""node":"{NODE}","node":"#)),
            Some(Why::Envelope),
        ),
        // An event with two ids is kept under the first, which a store files it under.
        (
            ended.replace(
                &format!(r#""id":"{EVENT}""#),
                &format!(r#""id":"{EVENT}","id":"{SECOND_ID}""#),
            ),
            Some(Why::Envelope),
        ),
        (
            with_fields(&ended, r#""seq":7,"seq":8"#),
            Some(Why::Envelope),
        ),
        (
            ended.replace(r#""source":"hook","#, r#""source":"hook","\ud800":1,"#),
            Some(Why::Envelope),
        ),
        (with_fields(&ended, r#""\udc00x":1"#), Some(Why::Envelope)),
    ]
}

#[test]
fn an_event_this_build_cannot_read_in_full_is_kept_whole_and_written_back_unchanged() {
    for (text, why) in written_elsewhere() {
        let read: ReadEvent = text.parse().expect(&text);
        assert_eq!(serde_json::to_string(&read).unwrap(), text, "{text}");
        assert_eq!(read.id().to_string(), EVENT, "{text}");
        match (&read, why) {
            (ReadEvent::Read(_), None) => {}
            (ReadEvent::Unread(unread), Some(why)) => {
                assert_eq!(unread.why(), why, "{text}");
                assert_eq!(unread.text(), text);
                assert_eq!(
                    unread.at(),
                    Some("2026-12-06T15:25:00.000Z".parse().unwrap())
                );
            }
            _ => panic!("{text} {read:?}"),
        }
    }
}

/// The reason of an unread event names the part it is about once, as `the envelope: source: ...`.
#[test]
fn the_reason_of_an_unread_event_names_its_part_once() {
    let ended = text(EVENT, "run.ended", ENDED, PERSON, Depth::Run);
    for source in ["API", "launch-stream", &"a".repeat(65)] {
        let error = read(&ended.replace(r#""source":"hook""#, &format!(r#""source":"{source}""#)))
            .unwrap_err()
            .to_string();
        let start = format!(r#"the envelope: source: "{source}" is no name of a source"#);
        assert!(error.starts_with(&start), "{error}");
        assert_eq!(error.matches("the envelope:").count(), 1, "{error}");
        assert_eq!(error.matches("source: \"").count(), 1, "{error}");
    }
    let no_text = ended.replace(r#""source":"hook","#, r#""source":"hook","\ud800":1,"#);
    assert_eq!(
        read(&no_text).unwrap_err().to_string(),
        "the envelope: a name is no text"
    );
}

#[test]
fn a_field_that_a_later_version_adds_to_the_envelope_is_kept_after_the_others() {
    let ended = text(EVENT, "run.ended", ENDED, PERSON, Depth::Run);
    let noted = ended.replace(
        r#""source":"hook","#,
        r#""source":"hook","seq":7,"origin":{"a":[1,2]},"#,
    );
    let event = read(&noted).unwrap();
    let fields: Vec<(&str, &str)> = event.unknown_fields().collect();
    assert_eq!(fields, [("seq", "7"), ("origin", r#"{"a":[1,2]}"#)]);
    let expected = with_fields(&ended, r#""seq":7,"origin":{"a":[1,2]}"#);
    assert_eq!(serde_json::to_string(&event).unwrap(), expected);
    let api = read(&ended.replace(r#""source":"hook""#, r#""source":"api""#)).unwrap();
    assert_eq!(api.source, Source::try_from("api".to_owned()).unwrap());
}

#[test]
fn only_a_json_object_with_a_uuid_as_its_id_is_an_event() {
    let ended = text(EVENT, "run.ended", ENDED, PERSON, Depth::Run);
    for text in [
        "[]".to_owned(),
        "1".to_owned(),
        "{}".to_owned(),
        r#"{"id":7}"#.to_owned(),
        ended.replace(EVENT, "event-1"),
    ] {
        assert!(text.parse::<ReadEvent>().is_err(), "{text}");
    }
    let other = ended.replace(EVENT, "6ba7b810-9dad-41d1-80b4-00c04fd430c8");
    let read: ReadEvent = other.parse().unwrap();
    assert!(matches!(&read, ReadEvent::Unread(unread) if unread.why() == Why::Envelope));
}

#[test]
fn a_gap_in_the_tree_keeps_an_event_unread() {
    for depth in [Depth::Agent, Depth::Session, Depth::Turn] {
        let gap = text(EVENT, "x.y", "{}", "null", depth)
            .replace(&format!(r#""run":"{RUN}""#), r#""run":null"#);
        assert_eq!(read(&gap).unwrap_err(), EventError::TreeGap, "{depth:?}");
    }
    let skipped = text(EVENT, "x.y", "{}", "null", Depth::Turn)
        .replace(&format!(r#""session":"{SESSION}""#), r#""session":null"#);
    assert_eq!(read(&skipped).unwrap_err(), EventError::TreeGap);
}

#[test]
fn a_kind_sits_at_its_depth_and_says_who_caused_it() {
    let ended = |actor, depth| read(&text(EVENT, "run.ended", ENDED, actor, depth));
    assert!(ended(PERSON, Depth::Run).is_ok());
    assert_eq!(ended("null", Depth::Run).unwrap_err(), EventError::NoActor);
    assert_eq!(
        ended(PERSON, Depth::Installation).unwrap_err(),
        EventError::TooShallow
    );
    assert_eq!(
        ended(PERSON, Depth::Agent).unwrap_err(),
        EventError::TooDeep
    );
    let closed = r#"{"outcome":"closed"}"#;
    let closed = |actor| read(&text(EVENT, "run.ended", closed, actor, Depth::Run));
    assert!(closed("null").is_ok());
    assert_eq!(closed(PERSON).unwrap_err(), EventError::Actor);
}

#[test]
fn a_known_kind_whose_data_does_not_fit_is_kept_unread_by_its_data() {
    let extra = r#"{"outcome":"met","reason":"x"}"#;
    let wrong = r#"{"outcome":"done"}"#;
    let twice = r#"{"outcome":"met","outcome":"met"}"#;
    for data in [extra, wrong, twice, "{}", "null", "[]"] {
        let event = text(EVENT, "run.ended", data, PERSON, Depth::Run);
        let error = read(&event).unwrap_err();
        let read_as_its_kind = matches!(
            error,
            EventError::Data {
                kind: "run.ended",
                ..
            }
        );
        assert!(read_as_its_kind, "{data} {error:?}");
    }
}

#[test]
fn every_kind_is_named_by_the_rule_and_once() {
    let names: BTreeSet<&str> = Data::KINDS.iter().copied().collect();
    assert_eq!(names.len(), Data::KINDS.len());
    for name in Data::KINDS {
        assert_eq!(
            KindName::try_from((*name).to_owned()),
            Ok(KindName::known(name))
        );
        assert!(Data::current(name).is_some());
    }
    let mut runner = TestRunner::new(config());
    // The draws grow with the kinds, so that a kind added to the list does not leave another
    // undrawn: 64 draws a kind leave a given kind undrawn about once in e^64.
    let made: BTreeSet<&str> = (0..64 * Data::KINDS.len())
        .map(|_| data().new_tree(&mut runner).unwrap().current().name())
        .collect();
    let undrawn: Vec<&str> = names.difference(&made).copied().collect();
    assert!(
        undrawn.is_empty(),
        "the generator never drew these kinds in its draws: {undrawn:?}"
    );
    assert_eq!(made, names);
}

#[test]
fn making_holds_the_id_and_reading_takes_it_as_written() {
    let key = EventKey {
        session: SESSION.parse().unwrap(),
        kind: KindName::known("run.ended"),
        harness_id: ExternalId::try_from("sess-9f86d081".to_owned()).unwrap(),
    };
    let derived = EventId::derived(&key).to_string();
    let ended = r#"{"outcome":"met"}"#;
    let event = text(&derived, "run.ended", ended, "null", Depth::Run);
    assert!(read(&event).is_ok());
    assert_eq!(made(&event).unwrap_err(), EventError::Id);
}

/// The first version of a kind made for the test.
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ProbeV1 {
    size: u64,
}

// The list names the second version alone, so the older one says by hand that it is of the list.
impl super::kind::sealed::Listed for ProbeV1 {}

impl Kind for ProbeV1 {
    const NAME: &'static str = "probe.made";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;
}

/// The second version: the size is split into what was read and what was written. It is a kind of
/// the list of this build in the tests alone, so that the reader reads its first version by the
/// upcast as it would read an older version of any kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Probe {
    pub(crate) read: u64,
    pub(crate) written: Option<u64>,
}

impl Kind for Probe {
    const NAME: &'static str = "probe.made";
    const VERSION: Version = match Version::new(2) {
        Some(version) => version,
        None => Version::FIRST,
    };
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    fn upcast(version: Version, data: &RawValue) -> Result<Self, EventError> {
        let old: ProbeV1 = read_kind(version, data)?;
        Ok(Self {
            read: old.size,
            written: None,
        })
    }
}

/// The text as the data of an event.
fn raw(text: &str) -> Box<RawValue> {
    RawValue::from_string(text.to_owned()).unwrap()
}

#[test]
fn an_older_version_is_brought_up_by_its_upcast() {
    let (v1, v2) = (Version::FIRST, Version::new(2).unwrap());
    let old: Probe = read_kind(v1, &raw(r#"{"size":7}"#)).unwrap();
    assert_eq!(
        old,
        Probe {
            read: 7,
            written: None
        }
    );
    let new: Probe = read_kind(v2, &raw(r#"{"read":7,"written":3}"#)).unwrap();
    assert_eq!(new.written, Some(3));
    assert!(read_kind::<Probe>(v1, &raw(r#"{"read":7}"#)).is_err());
    assert!(read_kind::<Probe>(v1, &raw(r#"{"size":7,"x":1}"#)).is_err());
    assert!(read_kind::<Probe>(v2, &raw(r#"{"size":7}"#)).is_err());
    let v3 = Version::new(3).unwrap();
    assert_eq!(
        read_kind::<Probe>(v3, &raw("{}")).unwrap_err(),
        EventError::LaterVersion
    );
    assert!(read_kind::<ProbeV1>(v1, &raw(r#"{"size":7,"size":8}"#)).is_err());
}

/// The examples name every kind once, in the order of the list of kinds, so that a kind added
/// without a generator fails here. Each is read back from its text as it was, twice the same.
#[test]
fn every_kind_has_one_example_that_is_written_back_as_it_was_read() {
    let examples = examples();
    let names: Vec<&str> = examples.iter().map(|event| event.data.name()).collect();
    assert_eq!(names, Data::KINDS);
    for event in &examples {
        let text = serde_json::to_string(event).unwrap();
        assert_eq!(round_trip(&text), *event);
    }
    assert_eq!(examples, crate::strategy::examples());
}

/// A row of the table of kinds.
pub(crate) type Row = (&'static str, Depth, Depth, Who, Keying, &'static [By]);

/// Every kind in one table, in the order of the list of kinds: the least and the most depth at
/// which it sits, whether its envelope names who caused it, how the id of its event is given, and
/// the kinds of actor it admits. Each is part of the stored form, so a change to one shows here as
/// a changed row.
pub(crate) const TABLE: &[Row] = &[
    (
        "run.started",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::OtherAgent, By::Schedule, By::Rule],
    ),
    (
        "run.ended",
        Depth::Run,
        Depth::Run,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "agent.started",
        Depth::Agent,
        Depth::Agent,
        Who::Either,
        Keying::Occurrence,
        &[
            By::Nobody,
            By::Person,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "agent.finished",
        Depth::Agent,
        Depth::Agent,
        Who::Either,
        Keying::Occurrence,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "session.started",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "session.launched",
        Depth::Session,
        Depth::Session,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "session.reported",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Report,
        &[By::Nobody],
    ),
    (
        "session.ended",
        Depth::Session,
        Depth::Session,
        Who::Either,
        Keying::Occurrence,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "session.compacted",
        Depth::Session,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "session.resumed",
        Depth::Session,
        Depth::Session,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "turn.started",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "turn.ended",
        Depth::Turn,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "turn.reported",
        Depth::Turn,
        Depth::Turn,
        Who::Needed,
        Keying::Report,
        &[By::Person, By::OtherAgent],
    ),
    (
        "tool.called",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "tool.finished",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "tool.reported",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Report,
        &[By::Nobody],
    ),
    (
        "permission.requested",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "permission.decided",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "permission.reported",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Report,
        &[By::Nobody],
    ),
    (
        "permission.mode_set",
        Depth::Session,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "placement.decided",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "schedule.fired",
        Depth::Installation,
        Depth::Agent,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Schedule],
    ),
    (
        "workflow.step_started",
        Depth::Run,
        Depth::Run,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "route.checked",
        Depth::Installation,
        Depth::Run,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "model_request.completed",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "model_request.failed",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "model_request.retried",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "model_request.refused",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "model_request.fell_back",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "model_request.reported",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Report,
        &[By::Nobody],
    ),
    (
        "account.limit_observed",
        Depth::Installation,
        Depth::Installation,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "account.profile_changed",
        Depth::Installation,
        Depth::Installation,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Person],
    ),
    (
        "secret.used",
        Depth::Installation,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Person, By::Schedule, By::Rule],
    ),
    (
        "secret.denied",
        Depth::Installation,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Person, By::Schedule, By::Rule],
    ),
    (
        "secret.caught",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "secret.exposed",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "rule.decided",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "secret.stored",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::OtherAgent, By::Schedule, By::Rule],
    ),
    (
        "secret.rotated",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::OtherAgent, By::Schedule, By::Rule],
    ),
    (
        "secret.scoped",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::OtherAgent, By::Schedule, By::Rule],
    ),
    (
        "secret.removed",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::OtherAgent, By::Schedule, By::Rule],
    ),
    (
        "needs_you.raised",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "needs_you.answered",
        Depth::Installation,
        Depth::Turn,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Rule],
    ),
    (
        "needs_you.expired",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "needs_you.withdrawn",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "needs_you.deferred",
        Depth::Installation,
        Depth::Turn,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "task.created",
        Depth::Run,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "task.updated",
        Depth::Run,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "task.item_checked",
        Depth::Run,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Person, By::OwnAgent, By::OtherAgent],
    ),
    (
        "task.check_failed",
        Depth::Run,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "plan.matched",
        Depth::Run,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "plan.checked",
        Depth::Run,
        Depth::Run,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "plan.question_asked",
        Depth::Run,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "plan.question_answered",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Rule],
    ),
    (
        "plan.approved",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Rule],
    ),
    (
        "plan.rejected",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Rule],
    ),
    (
        "analysis.finding_recorded",
        Depth::Installation,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Rule],
    ),
    (
        "analysis.proposal_made",
        Depth::Installation,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Rule],
    ),
    (
        "analysis.proposal_decided",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "loop.iteration",
        Depth::Run,
        Depth::Agent,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Rule],
    ),
    (
        "workflow.step_finished",
        Depth::Run,
        Depth::Run,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Person, By::Rule],
    ),
    (
        "template.ran",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "agent.message_sent",
        Depth::Agent,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "artifact.produced",
        Depth::Run,
        Depth::Turn,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Person, By::Schedule, By::Rule],
    ),
    (
        "workspace.recorded",
        Depth::Installation,
        Depth::Installation,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "session.status_read",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "skill.loaded",
        Depth::Turn,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "import.progressed",
        Depth::Installation,
        Depth::Installation,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "timer.set",
        Depth::Installation,
        Depth::Session,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "timer.fired",
        Depth::Installation,
        Depth::Session,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "timer.cancelled",
        Depth::Installation,
        Depth::Session,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "session.prompted",
        Depth::Session,
        Depth::Session,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "session.interrupted",
        Depth::Session,
        Depth::Turn,
        Who::Needed,
        Keying::Unkeyed,
        &[
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "session.given",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Report,
        &[By::Nobody],
    ),
    (
        "session.instructed",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Report,
        &[By::Nobody],
    ),
    (
        "run.defined",
        Depth::Run,
        Depth::Run,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "session.met",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "session.handed_off",
        Depth::Session,
        Depth::Session,
        Who::Either,
        Keying::Unkeyed,
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "budget.set",
        Depth::Installation,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "budget.reached",
        Depth::Installation,
        Depth::Run,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "budget.refused",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "needs_you.rules_confirmed",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "needs_you.rules_lapsed",
        Depth::Installation,
        Depth::Installation,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "secret.passed",
        Depth::Installation,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "secret.allowed",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "task.retitled",
        Depth::Run,
        Depth::Turn,
        Who::Needed,
        Keying::Unkeyed,
        &[
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "task.item_unchecked",
        Depth::Run,
        Depth::Turn,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "steer.switched",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "account.skip_set",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "account.reordered",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "session.prompt_reached",
        Depth::Session,
        Depth::Session,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "template.confirmed",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "secret.searched",
        Depth::Installation,
        Depth::Installation,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "secret.allowance_ended",
        Depth::Installation,
        Depth::Installation,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "secret.file_allowed",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "log.loss_accepted",
        Depth::Installation,
        Depth::Installation,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person],
    ),
    (
        "run.bounded",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Schedule, By::Rule],
    ),
    (
        "run.paused",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Rule],
    ),
    (
        "run.resumed",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Rule],
    ),
    (
        "run.stopping",
        Depth::Run,
        Depth::Run,
        Who::Needed,
        Keying::Unkeyed,
        &[By::Person, By::Rule],
    ),
    (
        "agent.worker_allowed",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "agent.worker_refused",
        Depth::Agent,
        Depth::Turn,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
    (
        "agent.worker_messaged",
        Depth::Session,
        Depth::Turn,
        Who::Absent,
        Keying::Occurrence,
        &[By::Nobody],
    ),
    (
        "agent.review_started",
        Depth::Agent,
        Depth::Agent,
        Who::Either,
        Keying::Unkeyed,
        &[By::Nobody, By::Person],
    ),
    (
        "agent.review_finished",
        Depth::Agent,
        Depth::Agent,
        Who::Absent,
        Keying::Unkeyed,
        &[By::Nobody],
    ),
];

/// A case where a field of a kind's data narrows its actor: the kind, the field, the values it
/// holds in the case, and the kinds of actor that the kind admits there. A field that holds a
/// tagged object is named by its tag, its `kind`.
pub(crate) type Case = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [By],
);

/// Every case in which the value of a field of the data narrows the actor of a kind, in the order
/// of the table of kinds. The cases of a kind name every value that its field holds, so each draw
/// of the kind falls in exactly one case, and the row of the kind in [`TABLE`] is what its cases
/// admit together. A field of the data that narrows the actor without its cases here fails
/// [`every_case_of_an_actor_is_held_and_no_field_narrows_it_beside_them`].
pub(crate) const CASES: &[Case] = &[
    ("run.started", "trigger", &["person"], &[By::Person]),
    ("run.started", "trigger", &["schedule"], &[By::Schedule]),
    ("run.started", "trigger", &["loop"], &[By::Rule]),
    (
        "run.started",
        "trigger",
        &["ticket"],
        &[By::Person, By::Rule],
    ),
    (
        "run.started",
        "trigger",
        &["run"],
        &[By::OtherAgent, By::Rule],
    ),
    (
        "run.ended",
        "outcome",
        &["met", "given_up", "failed"],
        &[
            By::Nobody,
            By::Person,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "run.ended",
        "outcome",
        &["stopped"],
        &[By::Person, By::Rule],
    ),
    ("run.ended", "outcome", &["closed"], &[By::Nobody]),
    (
        "run.ended",
        "outcome",
        &["not_started"],
        &[By::Nobody, By::Person, By::Rule],
    ),
    (
        "agent.finished",
        "outcome",
        &["done"],
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "agent.finished",
        "outcome",
        &["stopped"],
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    ("agent.finished", "outcome", &["closed"], &[By::Nobody]),
    ("agent.finished", "stopped_by", &["unknown"], &[By::Nobody]),
    (
        "session.ended",
        "cause",
        &["rotated", "stopped"],
        &[
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "session.ended",
        "cause",
        &["closed", "crashed", "killed", "lost"],
        &[By::Nobody],
    ),
    (
        "turn.ended",
        "cause",
        &["finished", "session_ended"],
        &[By::Nobody],
    ),
    (
        "turn.ended",
        "cause",
        &["interrupted"],
        &[
            By::Nobody,
            By::Person,
            By::OwnAgent,
            By::OtherAgent,
            By::Schedule,
            By::Rule,
        ],
    ),
    (
        "workflow.step_finished",
        "outcome",
        &["passed", "failed"],
        &[By::Nobody],
    ),
    (
        "workflow.step_finished",
        "outcome",
        &["stopped"],
        &[By::Person, By::Rule],
    ),
    (
        "task.item_checked",
        "evidence",
        &["agent", "verifier"],
        &[By::OwnAgent, By::OtherAgent],
    ),
    ("task.item_checked", "evidence", &["person"], &[By::Person]),
    ("task.item_checked", "evidence", &["script"], &[By::Nobody]),
];

/// Who caused an event, by the kinds of actor that the table of kinds names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum By {
    /// No actor.
    Nobody,
    /// A person.
    Person,
    /// The envelope's own agent.
    OwnAgent,
    /// An agent other than the envelope's, such as the parent that started an agent.
    OtherAgent,
    /// A schedule.
    Schedule,
    /// A rule.
    Rule,
}

/// Every kind of actor of the table.
const EVERY_BY: [By; 6] = [
    By::Nobody,
    By::Person,
    By::OwnAgent,
    By::OtherAgent,
    By::Schedule,
    By::Rule,
];

/// The actor of this kind for this event, or `None` where the event cannot have it, as its own
/// agent where its envelope names none.
fn actor_by(by: By, event: &EventFields) -> Option<Option<Actor>> {
    let named = |text: &str| Some(Some(serde_json::from_str::<Actor>(text).unwrap()));
    match by {
        By::Nobody => Some(None),
        By::Person => named(PERSON),
        By::Schedule => named(r#"{"kind":"schedule","schedule":"nightly-import","project":null}"#),
        By::Rule => named(r#"{"kind":"rule","rule":"until-green","project":null}"#),
        By::OwnAgent => event.agent.map(|agent| Some(Actor::Agent { agent })),
        By::OtherAgent => {
            let parent = match &event.data {
                Data::AgentStarted(started) => started.parent,
                _ => None,
            };
            let agent = parent.unwrap_or_else(|| OTHER.parse().unwrap());
            (event.agent != Some(agent)).then_some(Some(Actor::Agent { agent }))
        }
    }
}

/// 64 events of a kind's generator that keep every rule, drawn by a runner seeded by its name.
fn draws(generator: &Generator) -> Vec<EventFields> {
    draws_of(generator, 64)
}

/// So many events of a kind's generator that keep every rule, drawn by a runner seeded by its
/// name.
fn draws_of(generator: &Generator, count: usize) -> Vec<EventFields> {
    let mut runner = runner_of(generator.name);
    let events = event_of(generator.data.clone());
    (0..count)
        .map(|_| {
            events
                .new_tree(&mut runner)
                .expect("a draw of the generator")
                .current()
                .into_fields()
        })
        .collect()
}

/// The kinds of actor that a kind admits, as its draws show: each draw is made again with each
/// kind of actor in its place.
fn admitted(draws: &[EventFields]) -> BTreeSet<By> {
    let mut admitted = BTreeSet::new();
    for fields in draws {
        for by in EVERY_BY {
            if let Some(actor) = actor_by(by, fields)
                && Event::new(EventFields {
                    actor,
                    ..fields.clone()
                })
                .is_ok()
            {
                admitted.insert(by);
            }
        }
    }
    admitted
}

/// The value of a field of an event's data as a word: the text of a field that holds a word, or
/// the tag of a field that holds a tagged object. `None` for a field that holds anything else.
fn word_of(fields: &EventFields, field: &str) -> Option<String> {
    let event = Event::new(fields.clone()).expect("a draw keeps every rule");
    let value = serde_json::to_value(&event).expect("an event is written");
    let value = &value["data"][field];
    let word = value.as_str().or_else(|| value["kind"].as_str())?;
    let is_word = !word.is_empty()
        && word
            .chars()
            .all(|letter| letter.is_ascii_lowercase() || letter == '_');
    is_word.then(|| word.to_owned())
}

/// 256 draws of each kind, by its name: enough that a group of them by the word of a field holds
/// every envelope that the kind admits.
fn draws_by_kind() -> BTreeMap<&'static str, Vec<EventFields>> {
    generators()
        .into_iter()
        .map(|generator| (generator.name, draws_of(&generator, 256)))
        .collect()
}

/// Each case of [`CASES`] is held to the kind's check: the draws of the kind whose field holds a
/// value of the case are there, and with each kind of actor in their place they admit exactly the
/// actors of the case. The cases of a kind take every draw of it. And no other field of the data
/// narrows the actor: the draws of a kind, grouped by the word that a field holds, admit the same
/// actors in every group, unless the field has its cases. The doc sentences on the actor are held
/// to the same rows in `src/seams.rs`.
#[test]
fn every_case_of_an_actor_is_held_and_no_field_narrows_it_beside_them() {
    let draws = draws_by_kind();
    let mut breaches = Vec::new();
    for &(name, field, values, by) in CASES {
        let of_case: Vec<EventFields> = draws[name]
            .iter()
            .filter(|fields| word_of(fields, field).is_some_and(|word| values.contains(&&*word)))
            .cloned()
            .collect();
        let admits = admitted(&of_case);
        if of_case.is_empty() || admits != by.iter().copied().collect() {
            breaches.push(format!(
                "{name} where its `{field}` is {values:?}: {} draws admit {admits:?}, and CASES says {by:?}. Make the kind's check admit what the case says, or correct the case in CASES in src/event/tests.rs and the sentence on the actor in the kind's doc comment; where no draw holds the values, make the kind's generator in crate::strategy draw them",
                of_case.len()
            ));
        }
    }
    for (name, draws) in &draws {
        let cases: Vec<&Case> = CASES.iter().filter(|case| case.0 == *name).collect();
        let outside = draws
            .iter()
            .filter(|fields| {
                !cases.iter().any(|case| {
                    word_of(fields, case.1).is_some_and(|word| case.2.contains(&&*word))
                })
            })
            .count();
        if !cases.is_empty() && outside > 0 {
            breaches.push(format!(
                "{name}: {outside} draws fall in no case of CASES. Name every value of the field in the kind's cases in src/event/tests.rs"
            ));
        }
        let Some(event) = draws.first() else { continue };
        let value =
            serde_json::to_value(Event::new(event.clone()).expect("a draw keeps every rule"))
                .expect("an event is written");
        let fields: Vec<String> = value["data"]
            .as_object()
            .map(|data| data.keys().cloned().collect())
            .unwrap_or_default();
        // The draws of one case, or all of them where the kind has none, so that a field that
        // follows the cased one is not taken for one that narrows the actor by itself.
        let strata: Vec<Vec<&EventFields>> = if cases.is_empty() {
            vec![draws.iter().collect()]
        } else {
            cases
                .iter()
                .map(|case| {
                    draws
                        .iter()
                        .filter(|fields| {
                            word_of(fields, case.1).is_some_and(|word| case.2.contains(&&*word))
                        })
                        .collect()
                })
                .collect()
        };
        for field in fields {
            if cases.iter().any(|case| case.1 == field) {
                continue;
            }
            let mut admits: BTreeMap<String, BTreeSet<By>> = BTreeMap::new();
            let mut differs = false;
            for stratum in &strata {
                let mut groups: BTreeMap<String, Vec<EventFields>> = BTreeMap::new();
                for fields in stratum {
                    if let Some(word) = word_of(fields, &field) {
                        groups.entry(word).or_default().push((*fields).clone());
                    }
                }
                // A group of a few draws admits fewer actors by chance, as where each of them
                // names an agent in its envelope, so only groups of 32 draws or more compare.
                let sets: BTreeMap<String, BTreeSet<By>> = groups
                    .into_iter()
                    .filter(|(_, group)| group.len() >= 32)
                    .map(|(word, group)| (word, admitted(&group)))
                    .collect();
                let mut distinct: Vec<&BTreeSet<By>> = sets.values().collect();
                distinct.sort();
                distinct.dedup();
                differs |= distinct.len() > 1;
                admits.extend(sets);
            }
            if differs {
                breaches.push(format!(
                    "{name}: its `{field}` narrows the actor, {admits:?}, and CASES names no case of it. Add its cases to CASES in src/event/tests.rs and say them in the kind's doc comment, \"Where its `{field}` is `<value>`, the actor is ...\", or make the kind's check admit the same actors whatever the field holds"
                ));
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Every kind declares what its row of the table says, its draws agree with how its id is given,
/// and the data of each refuses a field it does not know, with each of [`unknown_values`]: the
/// envelope keeps an unknown field of its own, and the data of a kind never.
#[test]
fn every_kind_declares_what_the_table_says_and_refuses_an_unknown_field() {
    let names: Vec<&str> = TABLE.iter().map(|row| row.0).collect();
    assert_eq!(names, Data::KINDS);
    let mut generators: BTreeMap<&str, Generator> = generators()
        .into_iter()
        .map(|generator| (generator.name, generator))
        .collect();
    for (example, &(name, least, most, who, keying, by)) in examples().iter().zip(TABLE) {
        assert_eq!(example.data.name(), name);
        assert_eq!(example.data.depth(), (least, most), "{name}");
        assert_eq!(example.data.who(), who, "{name}");
        assert_eq!(example.data.keying(), keying, "{name}");
        let generator = generators.remove(name).expect("one generator of the kind");
        let draws = draws(&generator);
        let keys = draws.iter().filter(|d| d.data.key().is_some()).count();
        let abouts = draws.iter().filter(|d| d.data.about().is_some()).count();
        let (keys_fit, abouts_fit) = match keying {
            Keying::Unkeyed => (keys == 0, abouts == 0),
            Keying::Occurrence => (keys > 0, abouts == 0),
            Keying::Report => (keys == 0, abouts == draws.len()),
        };
        assert!(
            keys_fit && abouts_fit,
            "{name}: {keys} keys, {abouts} abouts"
        );
        assert_eq!(admitted(&draws), by.iter().copied().collect(), "{name}");
        for unknown in unknown_values() {
            let mut text = serde_json::to_value(example).unwrap();
            text["data"]
                .as_object_mut()
                .expect("the data of a kind is an object")
                .insert("no_such_field".to_owned(), unknown.clone());
            let read_back = read(&text.to_string());
            assert!(
                matches!(read_back, Err(EventError::Data { kind, .. }) if kind == name),
                "{name}: an unknown field that holds {unknown} is read. Give the data of the kind #[serde(deny_unknown_fields)], so that its reader refuses the field"
            );
        }
    }
    assert!(
        generators.is_empty(),
        "a generator of a kind outside the list"
    );
}

/// Every example and every generated event names a source that may write its kind: Hive for a
/// kind that only Hive writes, a source of a harness for a kind keyed by its occurrence and for a
/// report, and any source for the rest. A kind that only Hive writes has no key, but for those of
/// [`HIVE_KEYED`] and for Hive's own report on an event.
#[test]
fn every_event_names_a_source_that_may_write_its_kind() {
    let only_hive: BTreeSet<&str> = ONLY_HIVE.iter().copied().collect();
    assert_eq!(only_hive.len(), ONLY_HIVE.len());
    let examples = examples();
    for name in &only_hive {
        let example = examples.iter().find(|event| event.data.name() == *name);
        let example = example.unwrap_or_else(|| panic!("{name} is no kind"));
        let keying = match *name {
            name if HIVE_KEYED.contains(&name) => Keying::Occurrence,
            "session.instructed" => Keying::Report,
            _ => Keying::Unkeyed,
        };
        assert_eq!(example.data.keying(), keying, "{name}");
    }
    assert!(HIVE_KEYED.iter().all(|name| only_hive.contains(name)));
    for example in &examples {
        let writer = Writer::of(&example.data);
        assert!(writer.admits(&example.source), "{}", example.data.name());
    }
    let mut harness = BTreeSet::new();
    for generator in generators() {
        for fields in draws(&generator) {
            let writer = Writer::of(&fields.data);
            assert!(writer.admits(&fields.source), "{}", generator.name);
            if writer == Writer::Harness {
                harness.insert(fields.source.as_str().to_owned());
            }
        }
    }
    for source in HARNESS_SOURCES {
        assert!(harness.contains(source.as_str()), "{}", source.as_str());
    }
    let mut runner = TestRunner::new(config());
    for _ in 0..256 {
        let fields = any_event_fields().new_tree(&mut runner).unwrap().current();
        assert!(Writer::of(&fields.data).admits(&fields.source));
    }
}

/// The fields of every kind keyed by its occurrence, which every source that can form the key
/// writes alike. A field added to one of these kinds shows here, and must be a fact that every
/// such source reports alike; a fact that only some sources know goes to the family's report.
const KEYED_FIELDS: &[(&str, &[&str])] = &[
    (
        "agent.started",
        &[
            "parent", "step", "template", "name", "role", "hosting", "brief", "worker",
        ],
    ),
    ("agent.finished", &["outcome", "worker"]),
    ("session.started", &["harness", "workspace", "harness_id"]),
    ("session.ended", &["cause", "harness_id"]),
    ("turn.started", &["harness_id"]),
    ("tool.called", &["harness_id", "tool", "class"]),
    ("tool.finished", &["harness_id", "tool", "outcome"]),
    ("permission.requested", &["harness_id", "tool", "class"]),
    ("permission.decided", &["harness_id", "tool", "verdict"]),
    (
        "model_request.completed",
        &["harness_id", "model", "tokens", "billing"],
    ),
    ("model_request.failed", &["harness_id", "error"]),
    ("model_request.retried", &["harness_id", "attempt"]),
    ("model_request.refused", &["harness_id"]),
    ("model_request.fell_back", &["harness_id", "from", "to"]),
    ("skill.loaded", &["harness_id", "skill"]),
    ("session.prompt_reached", &["harness_id"]),
    ("agent.worker_allowed", &["harness_id", "role"]),
    ("agent.worker_messaged", &["harness_id", "worker"]),
];

#[test]
fn a_kind_keyed_by_its_occurrence_carries_the_fields_of_the_walk() {
    let examples = examples();
    let keyed: Vec<&Event> = examples
        .iter()
        .filter(|event| event.data.keying() == Keying::Occurrence)
        .collect();
    let names: Vec<&str> = keyed.iter().map(|event| event.data.name()).collect();
    let listed: Vec<&str> = KEYED_FIELDS.iter().map(|row| row.0).collect();
    assert_eq!(names, listed);
    for (event, &(name, fields)) in keyed.iter().zip(KEYED_FIELDS) {
        let data = serde_json::to_value(&event.data).unwrap();
        let written: Vec<&str> = data
            .as_object()
            .expect("the data of a kind is an object")
            .keys()
            .map(String::as_str)
            .collect();
        let mut expected = fields.to_vec();
        expected.sort_unstable();
        let mut written = written;
        written.sort_unstable();
        assert_eq!(written, expected, "{name}");
    }
}

/// The paths of every object in a value of JSON, the value itself first where it is one.
fn objects_of(value: &Value, path: &mut Vec<Step>, objects: &mut Vec<Vec<Step>>) {
    match value {
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                path.push(Step::Place(at));
                objects_of(item, path, objects);
                path.pop();
            }
        }
        Value::Object(fields) => {
            objects.push(path.clone());
            for (name, field) in fields {
                path.push(Step::Field(name.clone()));
                objects_of(field, path, objects);
                path.pop();
            }
        }
        _ => {}
    }
}

/// The values that an unknown field is given: the three that the rule of reading lets stand for a
/// name that this build leaves out, a null, an empty list and an empty object, and one that is not
/// empty. The rule of reading refuses the last by itself, so only the first three hold the type's
/// own reader to refusing a field it does not know.
fn unknown_values() -> [Value; 4] {
    [
        Value::Null,
        Value::Array(Vec::new()),
        Value::Object(serde_json::Map::new()),
        Value::from(1),
    ]
}

/// Every object in the data of every kind refuses a field it does not know, below the top as well
/// as at it: 16 draws of each kind, each object of each draw given an unknown field in turn, with
/// each of [`unknown_values`]. The check names every place where such a field is read.
#[test]
fn every_object_of_the_data_refuses_an_unknown_field() {
    let mut breaches = BTreeSet::new();
    for generator in generators() {
        let mut runner = runner_of(generator.name);
        for _ in 0..16 {
            let data = generator
                .data
                .new_tree(&mut runner)
                .expect("a draw of the generator")
                .current();
            let value = serde_json::to_value(&data).unwrap();
            let mut objects = Vec::new();
            objects_of(&value, &mut Vec::new(), &mut objects);
            for path in objects {
                for unknown in unknown_values() {
                    let mut more = value.clone();
                    place(&mut more, &path)
                        .as_object_mut()
                        .expect("an object")
                        .insert("no_such_field".to_owned(), unknown.clone());
                    let read = Data::read(data.name(), data.version(), &raw(&more.to_string()));
                    if read.is_ok() {
                        breaches.insert(format!(
                            "{} {path:?}: an unknown field that holds {unknown} is read. Give the type of the object #[serde(deny_unknown_fields)], and a variant without fields its braces ({{}}), so that its reader refuses the field",
                            data.name()
                        ));
                    }
                }
            }
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
}

/// Writes a value of JSON with the names of every object sorted the other way.
fn write_backwards(value: &Value, out: &mut String) {
    match value {
        Value::Array(items) => {
            out.push('[');
            for (at, item) in items.iter().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                write_backwards(item, out);
            }
            out.push(']');
        }
        Value::Object(fields) => {
            out.push('{');
            for (at, (name, field)) in fields.iter().rev().enumerate() {
                if at > 0 {
                    out.push(',');
                }
                out.push_str(&Value::from(name.as_str()).to_string());
                out.push(':');
                write_backwards(field, out);
            }
            out.push('}');
        }
        _ => out.push_str(&value.to_string()),
    }
}

/// The paths of every number in a value of JSON.
fn numbers_of(value: &Value, path: &mut Vec<Step>, numbers: &mut Vec<Vec<Step>>) {
    match value {
        Value::Number(_) => numbers.push(path.clone()),
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                path.push(Step::Place(at));
                numbers_of(item, path, numbers);
                path.pop();
            }
        }
        Value::Object(fields) => {
            for (name, field) in fields {
                path.push(Step::Field(name.clone()));
                numbers_of(field, path, numbers);
                path.pop();
            }
        }
        _ => {}
    }
}

/// Every whole number that an event carries is one that a JSON reader holds exactly, whatever its
/// type: 16 events of each kind, each number of each event, the version among them, set in turn to
/// 2^53 and to the largest whole number of 64 bits, and each such event is kept unread.
#[test]
fn no_whole_number_of_an_event_reads_past_what_a_json_reader_holds_exactly() {
    let past = [crate::cost::MAX_EXACT + 1, u64::MAX];
    for generator in generators() {
        let mut runner = runner_of(generator.name);
        let events = event_of(generator.data.clone());
        let mut seen = 0;
        for _ in 0..16 {
            let event = events.new_tree(&mut runner).expect("a draw").current();
            let value = serde_json::to_value(&event).unwrap();
            let mut numbers = Vec::new();
            numbers_of(&value, &mut Vec::new(), &mut numbers);
            for path in numbers {
                for number in past {
                    let mut more = value.clone();
                    *place(&mut more, &path) = Value::from(number);
                    let read: ReadEvent = more.to_string().parse().unwrap();
                    assert!(
                        matches!(read, ReadEvent::Unread(_)),
                        "{} {path:?} {number}",
                        generator.name
                    );
                    seen += 1;
                }
            }
        }
        assert!(seen > 0, "{}: the version at least", generator.name);
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn reading_an_event_keeps_its_rules(fields in any_event_fields()) {
        let text = serde_json::to_string(&fields).unwrap();
        match fields.rules() {
            Ok(()) => prop_assert_eq!(read(&text).unwrap().into_fields(), fields),
            Err(error) => prop_assert_eq!(read(&text).unwrap_err(), error),
        }
    }

    #[test]
    fn every_event_survives_its_text(event in event_of(data())) {
        let text = serde_json::to_string(&event).unwrap();
        prop_assert_eq!(text.parse::<ReadEvent>().unwrap(), ReadEvent::Read(Box::new(event)));
    }

    /// The order of the names of an object is no part of what a text says: every event, with the
    /// names of every object of its text sorted and sorted the other way, reads as the same event.
    #[test]
    fn every_event_reads_as_itself_with_its_names_in_another_order(event in event_of(data())) {
        let value = serde_json::to_value(&event).unwrap();
        let read = ReadEvent::Read(Box::new(event));
        let mut backwards = String::new();
        write_backwards(&value, &mut backwards);
        for text in [value.to_string(), backwards] {
            prop_assert_eq!(&text.parse::<ReadEvent>().unwrap(), &read, "{}", text);
        }
    }

    /// No kind has a field for prose. Every text in the data of an event is one of the bounded
    /// types (a checked name, an id, a label, a reported name, a reference to a body or a folder
    /// of a node), and a body is the only door for words. This holds it by putting a sentence of
    /// two lines in the place of each text, which every one of those types refuses but a folder. A
    /// folder is the text of a machine, which takes any character but the zero byte, so the fields
    /// that hold one are passed over here ([`folder_fields`]): the record of a workspace alone has
    /// such fields, and `a_folder_of_a_node_is_carried_by_the_record_of_a_workspace_alone` in
    /// `src/seams.rs` holds that no other kind carries one. A single line of words does fit into a
    /// reported name, so it does not hold that no words get in: the bound of every text by a
    /// length, a pattern or a list is held from the schema.
    #[test]
    fn no_kind_has_a_field_for_prose(data in data()) {
        let value = serde_json::to_value(&data).unwrap();
        let mut texts = Vec::new();
        texts_of(&value, &mut Vec::new(), &mut texts);
        for path in texts {
            if let [Step::Field(field)] = path.as_slice()
                && folder_fields().contains(&(data.name(), field.clone()))
            {
                continue;
            }
            let mut said = value.clone();
            *place(&mut said, &path) = Value::from(SENTENCE);
            let read = Data::read(data.name(), data.version(), &raw(&said.to_string()));
            prop_assert!(read.is_err(), "{} {:?}", data.name(), path);
        }
    }
}

/// What an agent or a person might write, which no field of an event may hold.
const SENTENCE: &str = "Please review the change to the parser.\nIt fixes the bug we saw.";

/// The fields of the data of the kinds that hold a folder of a node, by the stored name of the kind
/// and the name of the field, as the exported schema gives them: a field of the type `Folder`, or
/// of `Folder` or null. A folder deeper in the data of a kind is not found here, so a sentence put
/// in its place fails the test of prose.
fn folder_fields() -> &'static BTreeSet<(&'static str, String)> {
    static FIELDS: std::sync::LazyLock<BTreeSet<(&'static str, String)>> =
        std::sync::LazyLock::new(|| {
            let schema = crate::schema::event().to_value();
            let folder = Value::from("#/$defs/Folder");
            let mut fields = BTreeSet::new();
            for kind in Data::KINDS {
                let properties = schema["$defs"][*kind]["properties"].as_object();
                for (field, place) in properties.into_iter().flatten() {
                    let branches = place["anyOf"]
                        .as_array()
                        .map_or_else(|| vec![place.clone()], |branches| branches.clone());
                    if branches.iter().any(|branch| branch["$ref"] == folder) {
                        fields.insert((*kind, field.clone()));
                    }
                }
            }
            fields
        });
    &FIELDS
}

/// One step into a value of JSON: a field of an object or a place in an array.
#[derive(Clone, Debug)]
enum Step {
    Field(String),
    Place(usize),
}

/// The paths of every text in a value of JSON.
fn texts_of(value: &Value, path: &mut Vec<Step>, texts: &mut Vec<Vec<Step>>) {
    match value {
        Value::String(_) => texts.push(path.clone()),
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                path.push(Step::Place(at));
                texts_of(item, path, texts);
                path.pop();
            }
        }
        Value::Object(fields) => {
            for (name, field) in fields {
                path.push(Step::Field(name.clone()));
                texts_of(field, path, texts);
                path.pop();
            }
        }
        _ => {}
    }
}

/// The value at a path.
fn place<'a>(value: &'a mut Value, path: &[Step]) -> &'a mut Value {
    path.iter().fold(value, |value, step| match step {
        Step::Field(name) => &mut value[name.as_str()],
        Step::Place(at) => &mut value[*at],
    })
}
