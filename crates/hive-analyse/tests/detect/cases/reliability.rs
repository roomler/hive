//! The cases of the detectors of reliability (`detectors/reliability.rs`).
//!
//! - `unreliable-build`: a worker with three requests retried, one of them failed, half of its
//!   builds failing, rotated three times, its first generation taken up again beside the later
//!   ones, and its third placed on another account that it says it kept; and a worker presumed
//!   lost.
//! - `unreliable-deploy`: the same detectors on other shapes: four retries of three requests, a
//!   fetch that fails in half of its calls, rotations for the cache, the second generation taken up
//!   again, the second placed on another account, and two workers presumed lost.
//! - `reliable-near`: the near miss of the module: one request failed and retried, three failures
//!   in sixteen calls, a worker presumed lost that the harness says closed, two rotations, two
//!   generations live at once for 40 seconds, and an account kept that is the same.
//!
//! The sample ep-7 is the second log on which `rotations` fires: the worker that finishes the
//! film goes through ten generations, and the one that voices the lines through six.

use hive_analyse::detectors::all;
use hive_analyse::findings::Measure;
use hive_core::time::Duration;
use hive_testkit::golden::samples::Sample;

use super::Cases;
use crate::world::{Log, found_by};

/// One row for each detector of the module.
pub const CASES: &[Cases] = &[
    Cases {
        detector: "retries",
        fires: [
            Log::Case("unreliable-build"),
            Log::Case("unreliable-deploy"),
        ],
        silent: Log::Case("reliable-near"),
    },
    Cases {
        detector: "tool-failures",
        fires: [
            Log::Case("unreliable-build"),
            Log::Case("unreliable-deploy"),
        ],
        silent: Log::Case("reliable-near"),
    },
    Cases {
        detector: "lost-sessions",
        fires: [
            Log::Case("unreliable-build"),
            Log::Case("unreliable-deploy"),
        ],
        silent: Log::Case("reliable-near"),
    },
    Cases {
        detector: "rotations",
        fires: [Log::Case("unreliable-build"), Log::Sample(Sample::Ep7)],
        silent: Log::Case("reliable-near"),
    },
    Cases {
        detector: "two-live-sessions",
        fires: [
            Log::Case("unreliable-build"),
            Log::Case("unreliable-deploy"),
        ],
        silent: Log::Case("reliable-near"),
    },
    Cases {
        detector: "account-moved",
        fires: [
            Log::Case("unreliable-build"),
            Log::Case("unreliable-deploy"),
        ],
        silent: Log::Case("reliable-near"),
    },
];

/// Each row of the table: the detector fires on its two logs and is silent on its near miss,
/// and every finding keeps the rules of a finding. The replay of every module takes its place.
#[test]
fn the_detectors_of_reliability_fire_on_their_cases_and_not_on_their_near_miss() {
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

/// The numbers of the findings of reliability on a log, by detector, in the order of the detectors.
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

/// The detectors of reliability, by name.
const RELIABILITY: &[&str] = &[
    "retries",
    "tool-failures",
    "lost-sessions",
    "rotations",
    "two-live-sessions",
    "account-moved",
];

#[test]
fn the_cases_of_reliability_give_the_numbers_that_their_files_state() {
    let count = Measure::Count;
    assert_eq!(
        numbers(Log::Case("unreliable-build"), RELIABILITY),
        [
            ("account-moved", vec![("sessions", count(1))]),
            (
                "lost-sessions",
                vec![("lost", count(1)), ("sessions", count(6))]
            ),
            (
                "retries",
                vec![
                    ("requests", count(3)),
                    ("retried", count(3)),
                    ("failed", count(1)),
                    ("sessions", count(1))
                ]
            ),
            (
                "rotations",
                vec![
                    ("rotations", count(3)),
                    ("span", minutes(12, 0)),
                    ("context", count(2)),
                    ("account", count(1)),
                ]
            ),
            (
                "tool-failures",
                vec![
                    ("failures", count(5)),
                    ("calls", count(15)),
                    ("failure_share", Measure::Share(333_333)),
                ]
            ),
            (
                "two-live-sessions",
                vec![("overlap", minutes(9, 0)), ("sessions", count(4))]
            ),
        ]
    );
    assert_eq!(
        numbers(Log::Case("unreliable-deploy"), RELIABILITY),
        [
            ("account-moved", vec![("sessions", count(1))]),
            (
                "lost-sessions",
                vec![("lost", count(2)), ("sessions", count(7))]
            ),
            (
                "retries",
                vec![
                    ("requests", count(3)),
                    ("retried", count(4)),
                    ("failed", count(0)),
                    ("sessions", count(3))
                ]
            ),
            (
                "rotations",
                vec![
                    ("rotations", count(3)),
                    ("span", minutes(10, 0)),
                    ("context", count(1)),
                    ("cache", count(2)),
                ]
            ),
            (
                "tool-failures",
                vec![
                    ("failures", count(3)),
                    ("calls", count(6)),
                    ("failure_share", Measure::Share(500_000)),
                ]
            ),
            (
                "two-live-sessions",
                vec![("overlap", minutes(7, 30)), ("sessions", count(3))]
            ),
        ]
    );
    assert_eq!(numbers(Log::Case("reliable-near"), RELIABILITY), []);
    // The worker that finishes the film rotates nine times for its context, and the one that
    // voices the lines five times.
    assert_eq!(
        numbers(Log::Sample(Sample::Ep7), RELIABILITY),
        [
            (
                "rotations",
                vec![
                    ("rotations", count(9)),
                    ("span", minutes(144, 0)),
                    ("context", count(9)),
                ]
            ),
            (
                "rotations",
                vec![
                    ("rotations", count(5)),
                    ("span", minutes(119, 0)),
                    ("context", count(5)),
                ]
            ),
        ]
    );
}
