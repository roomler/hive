//! The tests of the rules of when a job is due.

use hive_store::projections::cost::day::Zone;

use super::*;

/// The instant of a text in the one spelling of a timestamp.
fn at(text: &str) -> Timestamp {
    text.parse().unwrap()
}

/// The length of `minutes` minutes.
fn minutes(minutes: u64) -> Duration {
    Duration::from_millis(minutes * 60_000).unwrap()
}

/// The time of day 02:30 in a zone with summer time, whose changes in 2026 come on 29 March, when
/// 02:00 to 03:00 is skipped, and on 25 October, when 02:00 to 03:00 comes twice.
fn half_past_two() -> Daily {
    Daily {
        hour: 2,
        minute: 30,
        zone: JobZone::named("Europe/Vienna").unwrap(),
    }
}

/// A job zone takes the names that the days of the cost take, spelt as they spell them, and
/// refuses those that they refuse.
#[test]
fn the_zones_of_the_jobs_are_those_of_the_days_of_the_cost() {
    let names = [
        "UTC",
        "utc",
        "Europe/Vienna",
        "europe/vienna",
        "America/New_York",
        "Asia/Kolkata",
        "Pacific/Apia",
        "Etc/GMT+5",
        "Etc/Unknown",
        "localtime",
        "posixrules",
        "Nowhere/Land",
        "",
    ];
    for name in names {
        let job = JobZone::named(name).map(|zone| zone.name().to_owned()).ok();
        let cost = Zone::named(name).map(|zone| zone.name().to_owned()).ok();
        assert_eq!(job, cost, "the name {name:?}");
    }
    assert_eq!(
        JobZone::named("Nowhere/Land"),
        Err(NoZone("Nowhere/Land".to_owned()))
    );
}

/// A length of time comes that length after, and a timer of it keeps the rule while it is due no
/// later than that length from now.
#[test]
fn a_length_of_time_comes_that_length_after_and_keeps_no_timer_further_away() {
    let every = When::Every(minutes(5));
    let now = at("2026-06-01T10:00:00.000Z");
    assert_eq!(every.next_after(now), Some(at("2026-06-01T10:05:00.000Z")));
    assert!(every.keeps(at("2026-06-01T10:05:00.000Z"), now));
    assert!(every.keeps(at("2026-06-01T10:01:00.000Z"), now));
    // The clock moved back by an hour: the timer set before it waits too long.
    assert!(!every.keeps(at("2026-06-01T11:05:00.000Z"), now));
    assert_eq!(When::Every(minutes(5)).next_after(Timestamp::MAX), None);
}

/// A time of day comes on the day of the instant where it is still to come, and on the next day
/// where it has passed; a timer of it keeps the rule only at that next time.
#[test]
fn a_time_of_day_comes_once_a_day_and_keeps_only_its_next_time() {
    let daily = When::Daily(half_past_two());
    // 02:30 in Vienna in June is 00:30 in UTC.
    let before = at("2026-06-01T00:00:00.000Z");
    let after = at("2026-06-01T00:30:00.000Z");
    assert_eq!(daily.next_after(before), Some(after));
    assert_eq!(
        daily.next_after(after),
        Some(at("2026-06-02T00:30:00.000Z"))
    );
    assert!(daily.keeps(after, before));
    assert!(!daily.keeps(at("2026-06-02T00:30:00.000Z"), before));
    // The zone changed: the time set in the old zone no longer keeps the rule.
    let utc = When::Daily(Daily {
        zone: JobZone::utc(),
        ..half_past_two()
    });
    assert!(!utc.keeps(after, before));
    assert_eq!(utc.next_after(before), Some(at("2026-06-01T02:30:00.000Z")));
    let wrong = Daily {
        hour: 24,
        ..half_past_two()
    };
    assert_eq!(wrong.next_after(before), None);
}

/// A time of day that the change to summer time skips falls on the first instant after the gap,
/// 03:00 of the new offset, and the next day comes at its time again.
#[test]
fn a_time_of_day_in_the_skipped_hour_falls_on_the_end_of_the_gap() {
    let daily = half_past_two();
    let end_of_gap = at("2026-03-29T01:00:00.000Z");
    assert_eq!(
        daily.next_after(at("2026-03-28T12:00:00.000Z")),
        Some(end_of_gap)
    );
    assert_eq!(
        daily.next_after(end_of_gap),
        Some(at("2026-03-30T00:30:00.000Z"))
    );
}

/// A time of day that the change back repeats comes on its first instant alone: after it, the
/// next time is on the next day, from the first instant and from the second alike.
#[test]
fn a_time_of_day_in_the_repeated_hour_comes_once() {
    let daily = half_past_two();
    let first = at("2026-10-25T00:30:00.000Z");
    let second = at("2026-10-25T01:30:00.000Z");
    let next_day = at("2026-10-26T01:30:00.000Z");
    assert_eq!(
        daily.next_after(at("2026-10-24T12:00:00.000Z")),
        Some(first)
    );
    assert_eq!(daily.next_after(first), Some(next_day));
    assert_eq!(daily.next_after(second), Some(next_day));
}
