//! The cases of the detectors of time (`detectors/time.rs`).
//!
//! - `time-person`: the person is away twice, 20 minutes in two stretches, and a worker polls the
//!   build twelve times while its task stands blocked and another worker builds.
//! - `time-poll`: a worker polls the checks fifteen times, and two tasks stand blocked while a
//!   third worker writes what they wait for. The coordinator works the whole time.
//! - `time-near`: the near miss of the module: the person is away for 9 minutes and 30 seconds,
//!   a worker polls nine times in a row twice, and a task waits on another worker for 9 minutes.
//!
//! The sample ep-7 is the second log on which `tree-idle` fires: the coordinator waits for the
//! person between its seven prompts, 91 minutes in all in which no worker runs.

use hive_analyse::detectors::all;
use hive_analyse::findings::Measure;
use hive_core::cost::Money;
use hive_core::time::Duration;
use hive_testkit::golden::samples::Sample;

use super::Cases;
use crate::world::{Log, found_by};

/// One row for each detector of the module.
pub const CASES: &[Cases] = &[
    Cases {
        detector: "tree-idle",
        fires: [Log::Case("time-person"), Log::Sample(Sample::Ep7)],
        silent: Log::Case("time-near"),
    },
    Cases {
        detector: "kept-awake",
        fires: [Log::Case("time-person"), Log::Case("time-poll")],
        silent: Log::Case("time-near"),
    },
    Cases {
        detector: "workers-wait",
        fires: [Log::Case("time-person"), Log::Case("time-poll")],
        silent: Log::Case("time-near"),
    },
];

/// Each row of the table: the detector fires on its two logs and is silent on its near miss,
/// and every finding keeps the rules of a finding. The replay of every module takes its place.
#[test]
fn the_detectors_of_time_fire_on_their_cases_and_not_on_their_near_miss() {
    for row in CASES {
        let detector = all()
            .into_iter()
            .find(|detector| detector.name() == row.detector)
            .unwrap_or_else(|| panic!("{} is a detector", row.detector));
        for log in row.fires.iter().chain([&row.silent]) {
            let found = found_by(detector, *log);
            for finding in &found {
                finding
                    .check()
                    .unwrap_or_else(|why| panic!("{} on {}: {why:?}", row.detector, log.name()));
            }
            if *log == row.silent {
                assert_eq!(found, [], "{} is silent on {}", row.detector, log.name());
            } else {
                assert!(
                    !found.is_empty(),
                    "{} fires on {}",
                    row.detector,
                    log.name()
                );
            }
        }
    }
}

/// The numbers of the findings of time on a log, by detector, in the order of the detectors.
fn numbers(log: Log, of: &[&str]) -> Vec<(&'static str, Vec<(&'static str, Measure)>)> {
    all()
        .into_iter()
        .filter(|detector| of.contains(&detector.name()))
        .flat_map(|detector| found_by(detector, log))
        .map(|found| {
            let numbers = found
                .numbers
                .iter()
                .map(|number| match number.name {
                    std::borrow::Cow::Borrowed(name) => (name, number.value),
                    std::borrow::Cow::Owned(ref name) => {
                        panic!("{name} is no name of a measure of this build")
                    }
                })
                .collect();
            (found.detector, numbers)
        })
        .collect()
}

/// A span of minutes and seconds.
fn minutes(minutes: u64, seconds: u64) -> Measure {
    Measure::Duration(Duration::from_millis((minutes * 60 + seconds) * 1000).expect("a span"))
}

/// The detectors of time, by name.
const TIME: &[&str] = &["tree-idle", "kept-awake", "workers-wait"];

#[test]
fn the_cases_of_time_give_the_numbers_that_their_files_state() {
    let money = |micros| Measure::Money(Money::from_micros(micros).expect("money"));
    assert_eq!(
        numbers(Log::Case("time-person"), TIME),
        [
            (
                "kept-awake",
                vec![
                    ("polls", Measure::Count(12)),
                    ("span", minutes(8, 24)),
                    ("cost", money(43_200)),
                ]
            ),
            (
                "tree-idle",
                vec![
                    ("idle", minutes(20, 0)),
                    ("stretches", Measure::Count(2)),
                    ("longest", minutes(14, 0)),
                ]
            ),
            (
                "workers-wait",
                vec![("blocked", minutes(12, 0)), ("tasks", Measure::Count(1))]
            ),
        ]
    );
    assert_eq!(
        numbers(Log::Case("time-poll"), TIME),
        [
            (
                "kept-awake",
                vec![
                    ("polls", Measure::Count(15)),
                    ("span", minutes(10, 30)),
                    ("cost", money(45_000)),
                ]
            ),
            (
                "workers-wait",
                vec![("blocked", minutes(23, 0)), ("tasks", Measure::Count(2))]
            ),
        ]
    );
    assert_eq!(numbers(Log::Case("time-near"), TIME), []);
    // The coordinator of ep-7 waits for the person in four stretches of 30, 20, 40 and 1
    // minutes: workers run through its three pauses of 10 minutes, but for the last minute of the
    // last. 91 minutes.
    assert_eq!(
        numbers(Log::Sample(Sample::Ep7), TIME),
        [(
            "tree-idle",
            vec![
                ("idle", minutes(91, 0)),
                ("stretches", Measure::Count(4)),
                ("longest", minutes(40, 0)),
            ]
        )]
    );
}
