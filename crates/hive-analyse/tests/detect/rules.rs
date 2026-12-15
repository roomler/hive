//! The names of the detectors, the rules of a finding, the facts that a detector is given, the
//! marker of a pass and the ratings.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use hive_analyse::detectors::index::Point;
use hive_analyse::detectors::{Detector, Facts, all};
use hive_analyse::findings::rated::{self, Rating, Verdict};
use hive_analyse::findings::write::{ANALYSER, AT_THE_END, DETECTORS_VERSION};
use hive_analyse::findings::{EVIDENCE_MOST, Found, Measure, NUMBERS_MOST, NotFound, Number};
use hive_core::cost::{MAX_EXACT, Money};
use hive_core::finding::{MeasureName, Topic};
use hive_core::id::ExternalId;
use hive_core::name::{RuleName, TemplateName};
use hive_core::strategy::config;
use hive_core::time::{Duration, Timestamp};
use hive_testkit::golden::samples::Sample;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;
use uuid::Uuid;

use super::world::{Log, found_by};

#[test]
fn every_detector_has_a_name_of_a_rule_once() {
    let names: Vec<&str> = all().iter().map(|detector| detector.name()).collect();
    for name in &names {
        assert!(
            name.parse::<RuleName>().is_ok(),
            "{name} is no name of a rule"
        );
    }
    let mut sorted = names.clone();
    sorted.dedup();
    assert_eq!(sorted, names, "the detectors are listed by name, each once");
}

#[test]
fn the_marker_names_a_template_a_version_and_a_point() {
    assert!(ANALYSER.parse::<TemplateName>().is_ok());
    assert!(ExternalId::from_reported(DETECTORS_VERSION).is_ok());
    assert_eq!(AT_THE_END, "run.ended");
}

#[test]
fn four_right_in_five_over_five_ratings_puts_a_detector_on() {
    assert!(!rated::on(4, 0), "four ratings are too few");
    assert!(rated::on(4, 1));
    assert!(!rated::on(3, 2));
    assert!(rated::on(8, 2));
    assert!(!rated::on(7, 3));
    let ratings = [
        Rating {
            finding: "a".into(),
            detector: "retries".parse().expect("a name of a rule"),
            run: "r".into(),
            verdict: Verdict::Right,
        },
        Rating {
            finding: "b".into(),
            detector: "retries".parse().expect("a name of a rule"),
            run: "r".into(),
            verdict: Verdict::Wrong,
        },
    ];
    assert_eq!(rated::tally(&ratings).get("retries"), Some(&(1, 1)));
}

#[test]
fn every_detector_on_by_default_is_a_detector() {
    let names: Vec<&str> = all().iter().map(|detector| detector.name()).collect();
    for name in rated::ON_BY_DEFAULT {
        assert!(
            names.contains(name),
            "{name} is on by default and no detector"
        );
    }
}

/// The names of measures that the strategy of a finding draws from: few, so that a name comes
/// twice, and one that is no name of a measure.
const NAMES: &[&str] = &[
    "share", "cost", "requests", "sessions", "idle", "polls", "Polls",
];

/// A double of a detector, which finds what the test gives it.
struct Double;

impl Detector for Double {
    fn name(&self) -> &'static str {
        "double"
    }
    fn about(&self) -> Topic {
        Topic::Reliability
    }
    fn detect(&self, _: &Facts<'_>) -> Vec<Found> {
        Vec::new()
    }
}

/// Any measure, of every unit, and now and then one past what its unit holds.
fn measure() -> impl Strategy<Value = Measure> {
    prop_oneof![
        (0..1_000_000_000u64).prop_map(|micros| Measure::Money(
            Money::from_micros(micros).expect("an amount of money")
        )),
        (0..86_400_000u64)
            .prop_map(|ms| Measure::Duration(Duration::from_millis(ms).expect("a span of time"))),
        any::<u32>().prop_map(|tokens| Measure::Tokens(u64::from(tokens))),
        any::<u32>().prop_map(|count| Measure::Count(u64::from(count))),
        (0..=1_000_000u32).prop_map(Measure::Share),
        prop_oneof![
            Just(Measure::Share(1_000_001)),
            Just(Measure::Count(MAX_EXACT + 1)),
            Just(Measure::Tokens(MAX_EXACT + 1)),
        ],
    ]
}

/// Any point among few, so that a point comes twice: one of four times and one of 48 ids.
fn point() -> impl Strategy<Value = Point> {
    (0..4i64, 0..48u8).prop_map(|(second, id)| {
        let at = Timestamp::from_unix_millis(1_900_000_000_000 + second * 1000).expect("a time");
        (at, Uuid::from_bytes([id; 16]))
    })
}

/// Whether the record of a finding of the second version holds a number, as the core says: its
/// name a name of a measure, and its value within its unit, a share at most the whole and a count
/// at most the most that a count holds exactly.
fn holds(number: &Number) -> bool {
    let within = match number.value {
        Measure::Share(share) => share <= 1_000_000,
        Measure::Count(n) | Measure::Tokens(n) => n <= MAX_EXACT,
        Measure::Money(_) | Measure::Duration(_) => true,
    };
    within && number.name.parse::<MeasureName>().is_ok()
}

/// The rule of a finding that it breaks first, as the rules read in words: its detector a name of
/// a rule, a number, an event, each measure once, no more numbers than the most and each one that
/// the record holds, the events ascending and each once, by point and by id, and no more than the
/// most, and exactly as many as it rests on, up to the most.
fn broken(found: &Found) -> Option<NotFound> {
    let names: BTreeSet<&str> = found
        .numbers
        .iter()
        .map(|number| number.name.as_ref())
        .collect();
    let once: BTreeSet<&Point> = found.events.iter().collect();
    let ids: BTreeSet<Uuid> = found.events.iter().map(|point| point.1).collect();
    let ascending = found
        .events
        .iter()
        .zip(found.events.iter().skip(1))
        .all(|(a, b)| a < b);
    let named = found.events.len() as u64;
    if found.detector.parse::<RuleName>().is_err() {
        Some(NotFound::Detector)
    } else if found.numbers.is_empty() {
        Some(NotFound::NoNumber)
    } else if found.events.is_empty() {
        Some(NotFound::NoEvent)
    } else if names.len() < found.numbers.len() {
        Some(NotFound::NameTwice)
    } else if found.numbers.len() > NUMBERS_MOST || !found.numbers.iter().all(holds) {
        Some(NotFound::Numbers)
    } else if !ascending
        || once.len() < found.events.len()
        || ids.len() < found.events.len()
        || found.events.len() > EVIDENCE_MOST
    {
        Some(NotFound::Events)
    } else if named != found.rests_on.min(EVIDENCE_MOST as u64) {
        Some(NotFound::RestsOn)
    } else {
        None
    }
}

/// One finding as a detector might write it by hand, near the rules of a finding as often as on
/// them: its detector by a name of a rule or not, its names of measures each once or one twice,
/// and its points as drawn, or ascending and each id once at its first point, with one point
/// twice, or descending, or with an id again at a later point, often cut to none or to about the
/// most that a finding names, with a count of all its events as many as it names, or about as
/// many. A point is one of few ids at one of few times, so an id comes at two points.
fn by_hand() -> impl Strategy<Value = (Vec<Number>, Vec<Point>, Found)> {
    (
        prop_oneof![9 => Just("double"), 1 => Just("Double")],
        proptest::sample::subsequence(NAMES, 0..=4),
        any::<bool>(),
        vec(measure(), 5),
        vec(point(), 0..80),
        0..5u8,
        proptest::option::of(prop_oneof![Just(0), EVIDENCE_MOST - 2..EVIDENCE_MOST + 3]),
        prop_oneof![2 => Just(0i64), 3 => -2i64..=2],
    )
        .prop_map(
            |(detector, names, twice, values, points, order, cut, off)| {
                let mut numbers: Vec<Number> = names
                    .iter()
                    .zip(values)
                    .map(|(name, value)| Number::new(name, value))
                    .collect();
                if twice && let Some(first) = numbers.first().cloned() {
                    numbers.push(first);
                }
                let mut events = points.clone();
                if order > 0 {
                    events.sort_unstable();
                    let mut ids = BTreeSet::new();
                    events.retain(|point| ids.insert(point.1));
                    if let Some(cut) = cut {
                        events.truncate(cut);
                    }
                }
                if order == 2
                    && let Some(first) = events.first().copied()
                {
                    events.insert(0, first);
                }
                if order == 3 {
                    events.reverse();
                }
                if order == 4
                    && let (Some(first), Some(last)) =
                        (events.first().copied(), events.last().copied())
                {
                    let later =
                        Timestamp::from_unix_millis(last.0.unix_millis() + 1_000).expect("a time");
                    events.push((later, first.1));
                }
                let len = i64::try_from(events.len()).expect("a short list");
                let rests_on = u64::try_from((len + off).max(0)).expect("not below nothing");
                let found = Found {
                    detector,
                    events,
                    rests_on,
                    ..Found::new(&Double, numbers.clone(), [])
                };
                (numbers, points, found)
            },
        )
}

/// A finding as a detector writes it by hand passes its check exactly where it keeps the rules of
/// a finding, and the draws reach every rule. A finding made from its points ([`Found::new`])
/// keeps them wherever it has numbers that the record holds, each name once, and a point: its
/// events ascending, each id once at its first point, no more than the most, and every id counted.
#[test]
fn a_finding_breaks_no_rule_of_a_finding() {
    let seen = RefCell::new(BTreeSet::new());
    TestRunner::new(config())
        .run(&by_hand(), |(numbers, points, by_hand)| {
            let broke = by_hand.check().err();
            prop_assert_eq!(broke, broken(&by_hand), "{:?}", by_hand);
            seen.borrow_mut().insert(format!("{broke:?}"));

            let made = Found::new(&Double, numbers.clone(), points.clone());
            let mut first: BTreeMap<Uuid, Point> = BTreeMap::new();
            for point in &points {
                first
                    .entry(point.1)
                    .and_modify(|kept| *kept = (*kept).min(*point))
                    .or_insert(*point);
            }
            let distinct: BTreeSet<Point> = first.values().copied().collect();
            prop_assert_eq!(
                made.rests_on,
                distinct.len() as u64,
                "every id is counted once"
            );
            let named: Vec<Point> = distinct.iter().copied().take(EVIDENCE_MOST).collect();
            prop_assert_eq!(
                &made.events,
                &named,
                "the first points are named, ascending"
            );
            let names: BTreeSet<&str> = numbers.iter().map(|number| number.name.as_ref()).collect();
            let keeps = !numbers.is_empty()
                && names.len() == numbers.len()
                && numbers.iter().all(holds)
                && !points.is_empty();
            prop_assert_eq!(made.check().is_ok(), keeps);
            prop_assert_eq!(made.detector, "double");
            prop_assert_eq!(made.about, Topic::Reliability);
            Ok(())
        })
        .unwrap_or_else(|why| panic!("{why}"));
    let every: BTreeSet<String> = [
        None,
        Some(NotFound::Detector),
        Some(NotFound::NoNumber),
        Some(NotFound::NoEvent),
        Some(NotFound::NameTwice),
        Some(NotFound::Numbers),
        Some(NotFound::Events),
        Some(NotFound::RestsOn),
    ]
    .iter()
    .map(|broke| format!("{broke:?}"))
    .collect();
    assert_eq!(
        *seen.borrow(),
        every,
        "the draws reach every rule of a finding"
    );

    let most: Vec<Point> = (0..=EVIDENCE_MOST)
        .map(|n| {
            let at = Timestamp::from_unix_millis(1_900_000_000_000).expect("a time");
            (at, Uuid::from_u128(n as u128))
        })
        .collect();
    let numbers = vec![Number::new("share", Measure::Share(1))];
    let named = |events: &[Point]| Found {
        events: events.to_vec(),
        rests_on: 100,
        ..Found::new(&Double, numbers.clone(), [])
    };
    assert_eq!(
        named(&most[..EVIDENCE_MOST]).check(),
        Ok(()),
        "the most events"
    );
    assert_eq!(
        named(&most).check(),
        Err(NotFound::Events),
        "one more than the most"
    );
    let counted = |events: &[Point], rests_on: u64| Found {
        rests_on,
        ..named(events)
    };
    assert_eq!(
        counted(&most[..EVIDENCE_MOST], EVIDENCE_MOST as u64).check(),
        Ok(())
    );
    assert_eq!(
        counted(&most[..EVIDENCE_MOST - 1], 100).check(),
        Err(NotFound::RestsOn),
        "fewer than the most named where it rests on more"
    );
    assert_eq!(
        counted(&most[..3], 4).check(),
        Err(NotFound::RestsOn),
        "fewer named than it rests on"
    );
    assert_eq!(
        counted(&most[..3], 2).check(),
        Err(NotFound::RestsOn),
        "more named than it rests on"
    );
    let later = (
        Timestamp::from_unix_millis(most[0].0.unix_millis() + 1).expect("a time"),
        most[0].1,
    );
    assert_eq!(
        counted(&[most[0], later], 2).check(),
        Err(NotFound::Events),
        "one id at two points"
    );
}

/// A double of a detector that finds in each run how many of its turns ended, citing their ends,
/// and the time that its facts are taken at.
struct Turns;

impl Detector for Turns {
    fn name(&self) -> &'static str {
        "turns"
    }
    fn about(&self) -> Topic {
        Topic::Time
    }
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found> {
        let ends: Vec<Point> = facts
            .index
            .of_kind("turn.ended")
            .map(|seen| seen.point)
            .collect();
        let at = u64::try_from(facts.at.unix_millis()).expect("a time after 1970");
        let numbers = vec![
            Number::new("turns", Measure::Count(ends.len() as u64)),
            Number::new("at", Measure::Count(at)),
        ];
        vec![Found::new(self, numbers, ends)]
    }
}

/// The world gives a detector the facts of each run of a log, taken at the end of the run, with
/// the events of the run in its index: on a case of this crate and on a sample of the kit.
#[test]
fn a_detector_is_given_the_facts_of_each_run_at_its_end() {
    for (log, turns) in [
        (Log::Case("quiet"), 3),
        (Log::Sample(Sample::NightlyImport), 1),
    ] {
        let found = found_by(&Turns, log);
        assert_eq!(found.len(), 1, "{}: one run", log.name());
        let found = &found[0];
        found
            .check()
            .unwrap_or_else(|why| panic!("{}: {why:?}", log.name()));
        assert_eq!(
            found.number("turns"),
            Some(Measure::Count(turns)),
            "{}",
            log.name()
        );
        let folded = super::world::folded_log(&log.log());
        let runs = folded.runs();
        let end = runs[0].end.as_ref().expect("the run ends");
        let at = u64::try_from(end.at.unix_millis()).expect("a time after 1970");
        assert_eq!(
            found.number("at"),
            Some(Measure::Count(at)),
            "{}",
            log.name()
        );
    }
}
