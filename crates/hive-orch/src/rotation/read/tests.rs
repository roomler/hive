use hive_core::clock::Draw;
use hive_core::cost::Count;
use hive_core::id::RANDOM_BYTES;
use hive_core::spine::{EndCause, RotationCause};
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::projections::cost::day::Zone;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::bench;
use serde_json::{Value, json};

use super::*;
use crate::rotation::decide::LARGE;
use crate::rotation::policy::{due, idle_handoff};
use crate::rotation::settings::Settings;

fn time(text: &str) -> Timestamp {
    format!("2030-01-09T{text}.000Z").parse().expect("a time")
}

/// The events of the sample `cache` up to `until`: one session that Hive launched, with a request
/// that reads 40,000 tokens from the cache and sends 1,000 more, whose turn ends at 10:02:30.
fn events(until: &str) -> Vec<Value> {
    let until = time(until);
    let texts = Sample::Cache.read().expect("the sample reads").texts;
    texts
        .iter()
        .map(|text| serde_json::from_str(text).expect("an event is JSON"))
        .filter(|event: &Value| {
            let at: Timestamp = serde_json::from_value(event["at"].clone()).expect("a time");
            at <= until
        })
        .collect()
}

/// The end of the session as closed, a minute after its turn.
fn closed(events: &[Value]) -> Value {
    let mut end = events.last().expect("an event").clone();
    end["id"] = json!("01b9061f-0000-7000-8000-000000000001");
    end["at"] = json!("2030-01-09T10:03:30.000Z");
    end["kind"] = json!("session.ended");
    end["version"] = json!(1);
    end["turn"] = Value::Null;
    end["data"] = json!({"cause": {"kind": "closed"}, "harness_id": null});
    end
}

/// What the log of these events says of its session at `now`, where the window of its model holds
/// 50,000 tokens.
fn reading(events: &[Value], held: bool, now: &str) -> Reading {
    let mut store = MemoryStore::new(StoreId::new(Draw::given(
        time("10:00:00"),
        [5; RANDOM_BYTES],
    )));
    store
        .append(events.iter().map(Value::to_string).collect())
        .expect("the store in memory appends");
    let mut seen = Followers::new();
    seen.add(Tree::default()).expect("one tree");
    seen.add(Activity::default()).expect("one activity");
    seen.add(Cost::new(bench::prices(Timestamp::MIN), Zone::utc()))
        .expect("one cost");
    seen.rebuild(&store.reader())
        .expect("the store in memory reads");
    let session = events
        .iter()
        .find_map(|event| serde_json::from_value(event["session"].clone()).ok())
        .expect("a session");
    let window = |_: &_| Count::new(50_000).ok();
    read(session, held, &seen, &window, time(now)).expect("the log holds the session")
}

#[test]
fn a_session_is_read_as_its_events_say_it() {
    let events = events("10:02:30");
    let warm = reading(&events, true, "10:03:00");
    assert_eq!(warm.before.end, None);
    assert_eq!((warm.launcher, warm.doing), (Launcher::Hive, Doing::Idle));
    assert_eq!(warm.context, 41_000);
    assert_eq!(warm.share.map(Share::parts), Some(820_000));
    assert!(warm.warm);
    let cold_at = warm.cold_at.expect("the session has a cache");
    assert!(
        cold_at > time("10:07:00") && cold_at <= time("10:07:30"),
        "{cold_at:?}"
    );
    let cold = reading(&events, true, "10:07:30");
    assert_eq!(
        cold,
        Reading {
            warm: false,
            ..warm
        }
    );

    // In its first turn it works, and before its first request it has no context and no cache.
    let first = reading(&self::events("10:00:00"), true, "10:00:10");
    assert_eq!(first.doing, Doing::Working);
    assert_eq!((first.context, first.cold_at, first.warm), (0, None, false));
}

/// The person's rule, from the log on: the same session at the same time is acted on where Hive
/// launched and holds it, and left alone where the log holds no launch, and where Hive launched it
/// and holds it no more, as where the person took it up again in a terminal.
#[test]
fn policy_acts_on_no_session_that_hive_did_not_launch_or_does_not_hold() {
    let settings = Settings {
        on: true,
        large: 40_000,
        ..Settings::default()
    };
    let now = time("10:03:00");
    let of_hive = events("10:02:30");
    let mut by_hand = of_hive.clone();
    by_hand.retain(|event| event["kind"] != "session.launched");
    assert_eq!(by_hand.len() + 1, of_hive.len());
    for (events, held, launcher) in [
        (&of_hive, true, Launcher::Hive),
        (&of_hive, false, Launcher::Person),
        (&by_hand, true, Launcher::Person),
        (&by_hand, false, Launcher::Person),
    ] {
        let read = reading(events, held, "10:03:00");
        assert_eq!(read.launcher, launcher);
        let acts = launcher == Launcher::Hive;
        for (restart, cause) in [(false, RotationCause::Context), (true, RotationCause::Loss)] {
            let seen = read.seen(Account::Stays, restart).expect("it lives");
            assert_eq!(due(&settings, &seen, now), acts.then_some(cause), "{held}");
        }
        let standing = read.standing(true, Kept::None);
        assert_eq!(
            idle_handoff(read.launcher, &standing, settings.large),
            acts,
            "{held}"
        );
    }
}

/// A session that ended is for whoever comes back to it, and policy is not asked about it.
#[test]
fn policy_is_not_asked_about_a_session_that_ended() {
    let mut events = events("10:02:30");
    events.push(closed(&events));
    let read = reading(&events, true, "10:04:00");
    assert_eq!(read.before.end, Some(EndCause::Closed {}));
    for restart in [false, true] {
        assert_eq!(
            read.seen(Account::Passed { resets_at: None }, restart),
            None
        );
    }
    let standing = read.standing(true, Kept::None);
    assert_eq!(standing.end, Some(EndCause::Closed {}));
    assert!(!idle_handoff(read.launcher, &standing, 0));
    assert!(standing.context < LARGE);
}
