//! The case table: for each detector, two logs on which it fires and one on which it stays
//! silent, which `replay` plays.
//!
//! A log is a sample of the kit or a case of this crate ([`Log`]). The silent log of a detector is
//! a near miss where its module has one: a case that stops just short of what the detector looks
//! for. The case `quiet` is a short run in which no detector finds anything.
//!
//! Each module of detectors has a table of its own, in a file of its own, which the change that
//! builds the bodies of those detectors fills. A detector stands in one table, once.

mod carried;
mod cost;
mod reliability;
mod time;

use hive_analyse::detectors::all;
use hive_testkit::golden::build;
use hive_testkit::golden::format::EVENTS;
use hive_testkit::golden::hold;

use super::world::{Log, cases, every_case, play};

/// The cases of one detector.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cases {
    /// The detector, by its name.
    pub detector: &'static str,
    /// Two logs on which it fires: one finding of it at least in each.
    pub fires: [Log; 2],
    /// A log on which it stays silent.
    pub silent: Log,
}

/// Every row of the tables, in the order of the modules of the detectors.
pub fn all_cases() -> Vec<Cases> {
    [cost::CASES, time::CASES, reliability::CASES, carried::CASES].concat()
}

/// Each case plays on the bench to the log that its golden file holds. This test alone holds
/// them, and adds one that is missing with `HIVE_GOLDEN=add`: run it alone, as
/// `HIVE_GOLDEN=add cargo test -p hive-analyse --test detect cases::every_case_plays`.
#[test]
fn every_case_plays_to_its_golden_log() {
    let names = every_case();
    assert!(
        names.iter().any(|name| name == "quiet"),
        "the case quiet is among {names:?}"
    );
    for name in &names {
        let log = play(name);
        let file = cases().join(name).join(EVENTS);
        hold::golden(&file, build::events_text(&log).as_bytes())
            .unwrap_or_else(|why| panic!("{why}"));
    }
}

#[test]
fn the_case_table_names_each_detector_once_with_logs_that_are_there() {
    let detectors: Vec<&str> = all().iter().map(|detector| detector.name()).collect();
    let rows = all_cases();
    let mut named: Vec<&str> = rows.iter().map(|row| row.detector).collect();
    named.sort_unstable();
    let rows_of = named.len();
    named.dedup();
    assert_eq!(named.len(), rows_of, "a detector stands in the tables once");
    let names = every_case();
    for row in &rows {
        assert!(
            detectors.contains(&row.detector),
            "{} is no detector",
            row.detector
        );
        assert_ne!(
            row.fires[0], row.fires[1],
            "{} fires on two logs",
            row.detector
        );
        assert!(
            !row.fires.contains(&row.silent),
            "{} stays silent on a log on which it does not fire",
            row.detector
        );
        for log in row.fires.iter().chain([&row.silent]) {
            if let Log::Case(case) = log {
                assert!(
                    names.iter().any(|name| name == case),
                    "the case {case} of {} has no scenario among {names:?}",
                    row.detector
                );
            }
        }
    }
}
