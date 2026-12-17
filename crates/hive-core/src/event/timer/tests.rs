//! The tests of the family of a timer.

use super::*;
use crate::event::tests::{EVENT, PERSON, made, read, round_trip, text};
use crate::event::{Data, Event};

/// The id of the timer of every test.
const TIMER: &str = "019af463-8f9b-7010-8203-040506070809";

/// The time of the event of [`text`].
const AT: &str = "2026-12-06T15:25:00.000Z";

/// The text of an event of a timer of this kind and data, written by Hive with this actor at this
/// depth.
fn by_hive(kind: &str, data: &str, actor: &str, depth: Depth) -> String {
    text(EVENT, kind, data, actor, depth).replace(r#""source":"hook""#, r#""source":"hive""#)
}

/// The text of an event of a timer of this kind and data, as Hive writes it at this depth.
fn written(kind: &str, data: &str, depth: Depth) -> String {
    by_hive(kind, data, "null", depth)
}

/// The data of a set of the job `retention`, due at this instant, with this key.
fn set(key: &str, due: &str) -> String {
    format!(r#"{{"timer":"{TIMER}","job":"retention","key":{key},"due":"{due}"}}"#)
}

/// The data of a firing of the job `limits`, due and begun at these instants, late as given.
fn fired(due: &str, began: &str, late: &str) -> String {
    format!(
        r#"{{"timer":"{TIMER}","job":"limits","due":"{due}","began":"{began}","late":{late},"outcome":"ran"}}"#
    )
}

/// The data of a cancelling of the job `handoff`.
fn cancelled(why: &str) -> String {
    format!(r#"{{"timer":"{TIMER}","job":"handoff","why":"{why}"}}"#)
}

/// A timer is set, fired and cancelled by Hive with no actor, at the installation or at a session,
/// with a made id and no key, and each event is written back as it was read.
#[test]
fn a_timer_is_set_fired_and_cancelled_by_hive_with_no_actor() {
    let events = [
        (
            "timer.set",
            set(r#""0193f4a2""#, "2026-12-06T03:30:00.000Z"),
        ),
        ("timer.set", set("null", "2026-12-07T03:30:00.000Z")),
        (
            "timer.fired",
            fired(
                "2026-12-06T03:30:00.000Z",
                "2026-12-06T07:02:11.250Z",
                r#"{"by":12731250,"cause":"down"}"#,
            ),
        ),
        ("timer.fired", fired(AT, AT, "null")),
        ("timer.cancelled", cancelled("replaced")),
        ("timer.cancelled", cancelled("unwanted")),
        ("timer.cancelled", cancelled("off")),
    ];
    for (kind, data) in &events {
        for depth in [
            Depth::Installation,
            Depth::Run,
            Depth::Agent,
            Depth::Session,
        ] {
            let event = round_trip(&written(kind, data, depth));
            assert_eq!(event.data.name(), *kind);
            assert_eq!(event.data.keying(), Keying::Unkeyed);
            assert_eq!(event.data.key(), None);
            assert!(made(&written(kind, data, depth)).is_ok(), "{kind} {data}");
        }
        let in_turn = written(kind, data, Depth::Turn);
        assert_eq!(read(&in_turn).unwrap_err(), EventError::TooDeep, "{kind}");
        let by_person = by_hive(kind, data, PERSON, Depth::Installation);
        assert_eq!(read(&by_person).unwrap_err(), EventError::Actor, "{kind}");
    }
    let event = read(&written(
        "timer.fired",
        &fired(
            "2026-12-06T03:30:00.000Z",
            "2026-12-06T07:02:11.250Z",
            r#"{"by":12731250,"cause":"down"}"#,
        ),
        Depth::Installation,
    ))
    .unwrap();
    let Data::TimerFired(firing) = &event.data else {
        panic!("a firing of a timer: {event:?}");
    };
    assert_eq!(firing.job.as_str(), "limits");
    assert_eq!(firing.outcome, TimerOutcome::Ran);
    let late = firing.late.expect("a late firing");
    assert_eq!(
        (late.by.as_millis(), late.cause),
        (12_731_250, LateCause::Down)
    );
}

/// Refusal: an event of a timer that a source other than Hive wrote, on reading it and on making
/// it.
#[test]
fn an_event_of_a_timer_that_hive_did_not_write_is_refused() {
    let events = [
        ("timer.set", set("null", AT)),
        ("timer.fired", fired(AT, AT, "null")),
        ("timer.cancelled", cancelled("off")),
    ];
    for (kind, data) in &events {
        let good = written(kind, data, Depth::Installation);
        for source in [
            "hook",
            "launch_stream",
            "telemetry",
            "transcript_import",
            "api",
        ] {
            let elsewhere = good.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
            assert_eq!(
                read(&elsewhere).unwrap_err(),
                EventError::Timer,
                "an event of a timer of the kind {kind} from the source {source} is read. Only Hive sets, fires and cancels a timer: hold that in the checks of src/event/timer.rs and refuse a breach with EventError::Timer"
            );
        }
        let mut fields = read(&good).unwrap().into_fields();
        fields.source = Source::Hook;
        assert_eq!(Event::new(fields).unwrap_err(), EventError::Timer);
    }
}

/// Refusal: a firing whose job began before its timer was due or after the time of its event. A
/// firing that began when it was due and was written at once keeps the rule.
#[test]
fn a_firing_begins_no_earlier_than_its_due_and_no_later_than_its_event() {
    let refused = [
        fired(
            "2026-12-06T15:00:00.001Z",
            "2026-12-06T15:00:00.000Z",
            "null",
        ),
        fired(AT, "2026-12-06T15:25:00.001Z", "null"),
        fired(
            "2026-12-06T15:30:00.000Z",
            "2026-12-06T15:30:00.000Z",
            "null",
        ),
    ];
    for data in &refused {
        let event = written("timer.fired", data, Depth::Session);
        assert_eq!(
            read(&event).unwrap_err(),
            EventError::Timer,
            "a firing {data} is read. A job begins no earlier than its timer was due and no later than the event of its firing: hold that in the check of timer.fired in src/event/timer.rs"
        );
    }
    for data in [
        fired(AT, AT, "null"),
        fired(
            "2026-12-06T15:00:00.000Z",
            "2026-12-06T15:00:00.000Z",
            "null",
        ),
        fired("2026-12-06T15:00:00.000Z", AT, "null"),
    ] {
        assert!(
            made(&written("timer.fired", &data, Depth::Session)).is_ok(),
            "{data}"
        );
    }
}

/// Refusal: a firing that was late by other than the time from when its timer was due to when its
/// job began. A firing late by exactly that time keeps the rule, with either cause.
#[test]
fn a_late_firing_is_late_by_the_time_from_its_due_to_its_beginning() {
    let (due, began) = ("2026-12-06T15:00:00.000Z", "2026-12-06T15:00:01.500Z");
    for by in [0, 1_499, 1_501, 1_500_000] {
        let late = format!(r#"{{"by":{by},"cause":"away"}}"#);
        let event = written(
            "timer.fired",
            &fired(due, began, &late),
            Depth::Installation,
        );
        assert_eq!(
            read(&event).unwrap_err(),
            EventError::Timer,
            "a firing late by {by} ms where it began 1500 ms after it was due is read. Hold late.by to began less due in the check of timer.fired in src/event/timer.rs"
        );
    }
    for cause in ["down", "away"] {
        let late = format!(r#"{{"by":1500,"cause":"{cause}"}}"#);
        let event = written(
            "timer.fired",
            &fired(due, began, &late),
            Depth::Installation,
        );
        assert!(made(&event).is_ok(), "{cause}");
    }
}

/// Refusal: an event of a timer without one of the facts that it always holds, with a field that
/// its kind does not hold, or with a value that its type does not admit. A key and a lateness of
/// `null` may be left out, as in the data of every kind.
#[test]
fn an_event_of_a_timer_holds_its_facts_and_nothing_else() {
    let good_set = set("null", AT);
    let left_out = good_set.replace(r#""key":null,"#, "");
    assert_eq!(
        read(&written("timer.set", &left_out, Depth::Installation)).unwrap(),
        read(&written("timer.set", &good_set, Depth::Installation)).unwrap()
    );
    let good_fired = fired(AT, AT, "null");
    let left_out = good_fired.replace(r#""late":null,"#, "");
    assert_eq!(
        read(&written("timer.fired", &left_out, Depth::Installation)).unwrap(),
        read(&written("timer.fired", &good_fired, Depth::Installation)).unwrap()
    );
    let broken = [
        ("timer.set", good_set.replace(r#""job":"retention","#, "")),
        ("timer.set", good_set.replace(r#","due":"#, r#","at":"#)),
        ("timer.set", good_set.replace("retention", "Retention")),
        (
            "timer.set",
            good_set.replace(r#""key":null"#, r#""key":"a key""#),
        ),
        ("timer.set", good_set.replace(TIMER, "a timer")),
        (
            "timer.fired",
            good_fired.replace(r#""outcome":"ran""#, r#""outcome":"late""#),
        ),
        (
            "timer.fired",
            good_fired.replace(r#","began":"#, r#","begun":"#),
        ),
        (
            "timer.fired",
            good_fired.replace(r#""late":null"#, r#""late":{"by":0}"#),
        ),
        ("timer.fired", good_fired.replace(r#"}"#, r#","took":0}"#)),
        ("timer.cancelled", cancelled("expired")),
        (
            "timer.cancelled",
            cancelled("off").replace(r#""job":"handoff","#, ""),
        ),
    ];
    for (kind, data) in &broken {
        let event = written(kind, data, Depth::Installation);
        assert!(read(&event).is_err(), "{kind} {data} is read");
    }
}
