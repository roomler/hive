//! The line in which a test says what it measured, for the lanes of the night to read.
//!
//! A test prints one line for each measure: [`MARK`] and the measure as one JSON object,
//! `hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"ms","value":157.3}`. The
//! runner keeps what a test printed in its report (`store-success-output` of the profile `nightly`
//! of `.config/nextest.toml`), and the lane reads the lines from there
//! (`tools/budgets/judge.mjs`). A line is text and names no type of Rust, so a test of the web UI
//! prints the same line. Its object leaves out what is the default, and only ever gains keys that
//! a reader may leave out.
//!
//! Every measure is judged against the trend of the nights on the system where it was taken:
//! lower is better unless the measure says [`Better::Higher`], and a measure that only explains
//! another one, as the floor of the machine explains the time of an answer, says that it is not
//! judged ([`Measure::context`]). A bound that holds on every machine is no measure: the test
//! asserts it.
//!
//! [`Spread`] takes the percentiles of a set of times by the nearest rank: the 99th percentile of
//! 10,000 times is the 9,900th of them.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The start of every line of a measure. The lane reads no other line.
pub const MARK: &str = "hive-budget ";

/// The variable of the environment that names how many seconds a load test runs: the lane of the
/// budgets sets a minute, where a change runs the few seconds that the test states.
pub const SECONDS_VAR: &str = "HIVE_LOAD_SECONDS";

/// The seconds that a load test runs: what [`SECONDS_VAR`] names, where it names more than
/// `change`, and `change` otherwise.
pub fn seconds(change: u64) -> u64 {
    seconds_of(change, std::env::var(SECONDS_VAR).ok().as_deref())
}

/// The seconds of a load test, from the value of [`SECONDS_VAR`]. A value that is no whole
/// number, or that is fewer seconds than the change runs, leaves the seconds of the change.
fn seconds_of(change: u64, named: Option<&str>) -> u64 {
    named
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map_or(change, |night| night.max(change))
}

/// The unit of a measure.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    /// Milliseconds.
    Ms,
    /// Seconds.
    Seconds,
    /// A count.
    Count,
    /// Bytes.
    Bytes,
    /// Things a second, such as hooks a second.
    PerSecond,
    /// A share, from 0 to 1, such as the growth of a memory over a week.
    Share,
}

/// Which way a measure is better.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Better {
    /// A lower value is better: a time, a size.
    #[default]
    Lower,
    /// A higher value is better: a rate.
    Higher,
}

/// One measure of one test, as one line.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Measure {
    /// What the measure is of, as `hook.load`, `hook.shim` or `soak.week`: the name of a budget,
    /// the same in every test that measures it.
    pub budget: String,
    /// The measure, as `answers.p99`.
    pub measure: String,
    /// Its unit.
    pub unit: Unit,
    /// Its value, in its unit.
    pub value: f64,
    /// Which way it is better.
    #[serde(default, skip_serializing_if = "is_lower")]
    pub better: Better,
    /// Whether the lane judges it. A measure that only explains another is recorded and not
    /// judged.
    #[serde(default = "judged", skip_serializing_if = "Clone::clone")]
    pub judged: bool,
}

fn is_lower(better: &Better) -> bool {
    *better == Better::Lower
}

fn judged() -> bool {
    true
}

/// Whether a name is one that the lane reads: words of small letters, digits and `_`, joined by
/// dots.
fn named(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

impl Measure {
    /// A measure that is lower when better and that the lane judges.
    ///
    /// # Panics
    ///
    /// Where the budget or the measure is no name that the lane reads (small letters, digits and
    /// `_`, in words joined by dots), or where the value is not finite: a line that the lane
    /// would not read is a fault of the test that prints it.
    pub fn new(budget: &str, measure: &str, unit: Unit, value: f64) -> Self {
        assert!(
            named(budget) && named(measure),
            "the lane reads no measure named {budget:?} {measure:?}: a name is words of small letters, digits and `_`, joined by dots"
        );
        assert!(
            value.is_finite(),
            "the measure {budget} {measure} has no finite value: {value}"
        );
        Self {
            budget: budget.to_owned(),
            measure: measure.to_owned(),
            unit,
            value,
            better: Better::Lower,
            judged: true,
        }
    }

    /// The same measure, higher when better.
    #[must_use]
    pub fn higher(self) -> Self {
        Self {
            better: Better::Higher,
            ..self
        }
    }

    /// The same measure, recorded and not judged.
    #[must_use]
    pub fn context(self) -> Self {
        Self {
            judged: false,
            ..self
        }
    }

    /// Its line: [`MARK`] and the JSON object, with no line end.
    ///
    /// # Panics
    ///
    /// Never: a measure always has a form in JSON.
    pub fn line(&self) -> String {
        let object = serde_json::to_string(self).expect("a measure has a form in JSON");
        format!("{MARK}{object}")
    }

    /// The measure of a line, or `None` for a line that is no line of a measure: one without
    /// [`MARK`], or whose object has no budget, measure, unit and finite value of the forms that
    /// the lane reads. Keys that it does not know are left out, so that a line may gain them.
    pub fn read(line: &str) -> Option<Self> {
        let object = line.strip_prefix(MARK)?;
        // A struct of serde also reads from a list, which is no line of a measure.
        let object: serde_json::Value = serde_json::from_str(object).ok()?;
        if !object.is_object() {
            return None;
        }
        let measure: Self = serde_json::from_value(object).ok()?;
        let known = named(&measure.budget) && named(&measure.measure) && measure.value.is_finite();
        known.then_some(measure)
    }

    /// Prints its line to the standard output of the test, where the report of the runner keeps
    /// it.
    pub fn print(&self) {
        println!("{}", self.line());
    }
}

/// The 50th, 90th and 99th percentiles and the largest of a set of times, by the nearest rank.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spread {
    /// How many times.
    pub count: usize,
    /// The 50th percentile.
    pub median: Duration,
    /// The 90th percentile.
    pub p90: Duration,
    /// The 99th percentile.
    pub p99: Duration,
    /// The largest time.
    pub largest: Duration,
}

impl Spread {
    /// The spread of `times`. The spread of no time is all zero.
    pub fn of(mut times: Vec<Duration>) -> Self {
        times.sort_unstable();
        let count = times.len();
        // The nearest rank of the percentile p is the ceiling of p * count / 100, counted from one.
        let rank = |percent: usize| -> Duration {
            if count == 0 {
                return Duration::ZERO;
            }
            let rank = (percent * count).div_ceil(100).max(1);
            times[rank - 1]
        };
        Self {
            count,
            median: rank(50),
            p90: rank(90),
            p99: rank(99),
            largest: times.last().copied().unwrap_or(Duration::ZERO),
        }
    }

    /// Its measures in milliseconds, named `<of>.p50`, `<of>.p90`, `<of>.p99` and
    /// `<of>.largest`, of which the largest is context: one time of many says more of the machine
    /// than of the code.
    pub fn measures(&self, budget: &str, of: &str) -> [Measure; 4] {
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        let measure = |name: &str, time: Duration| {
            Measure::new(budget, &format!("{of}.{name}"), Unit::Ms, ms(time))
        };
        [
            measure("p50", self.median),
            measure("p90", self.p90),
            measure("p99", self.p99),
            measure("largest", self.largest).context(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_measure_reads_back_from_its_line() {
        let measures = [
            Measure::new("hook.load", "answers.p99", Unit::Ms, 157.3),
            Measure::new("hook.load", "hooks", Unit::PerSecond, 912.0).higher(),
            Measure::new("hook.load", "floor.p50", Unit::Ms, 0.25).context(),
            Measure::new("soak.week", "memory.growth", Unit::Share, 0.03)
                .higher()
                .context(),
        ];
        for measure in measures {
            assert_eq!(Measure::read(&measure.line()), Some(measure));
        }
        let gained = r#"hive-budget {"budget":"hook.shim","measure":"up.p90","unit":"ms","value":2.5,"node":"later"}"#;
        assert_eq!(
            Measure::read(gained),
            Some(Measure::new("hook.shim", "up.p90", Unit::Ms, 2.5)),
            "a key that the reader does not know is left out"
        );
    }

    #[test]
    fn a_line_without_the_mark_or_with_another_object_is_no_measure() {
        let lines = [
            r#"{"budget":"hook.load","measure":"answers.p99","unit":"ms","value":1}"#,
            r#"hive-budget{"budget":"hook.load","measure":"answers.p99","unit":"ms","value":1}"#,
            r#"  hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"ms","value":1}"#,
            r#"hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"ms"}"#,
            r#"hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"hours","value":1}"#,
            r#"hive-budget {"budget":"Hook Load","measure":"answers.p99","unit":"ms","value":1}"#,
            r#"hive-budget {"budget":"hook.load","measure":"answers..p99","unit":"ms","value":1}"#,
            r#"hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"ms","value":"1"}"#,
            r#"hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"ms","value":1,"better":"sideways"}"#,
            r#"hive-budget ["hook.load","answers.p99","ms",1]"#,
            "hive-budget not json",
            "",
        ];
        for line in lines {
            assert_eq!(Measure::read(line), None, "{line:?} is no measure");
        }
    }

    #[test]
    fn the_line_leaves_out_what_is_the_default() {
        assert_eq!(
            Measure::new("hook.load", "answers.p99", Unit::Ms, 157.3).line(),
            r#"hive-budget {"budget":"hook.load","measure":"answers.p99","unit":"ms","value":157.3}"#
        );
        assert_eq!(
            Measure::new("hook.load", "hooks", Unit::PerSecond, 900.0)
                .higher()
                .line(),
            r#"hive-budget {"budget":"hook.load","measure":"hooks","unit":"per_second","value":900.0,"better":"higher"}"#
        );
        assert_eq!(
            Measure::new("hook.load", "floor.p50", Unit::Ms, 0.5)
                .context()
                .line(),
            r#"hive-budget {"budget":"hook.load","measure":"floor.p50","unit":"ms","value":0.5,"judged":false}"#
        );
    }

    #[test]
    fn the_99th_percentile_of_ten_thousand_times_is_the_9900th() {
        // The times 1 to 10,000 milliseconds, in an order that is not theirs.
        let times = (1..=10_000u64)
            .map(|n| Duration::from_millis((n * 7_919) % 10_000 + 1))
            .collect();
        let spread = Spread::of(times);
        assert_eq!(spread.count, 10_000);
        assert_eq!(spread.median, Duration::from_millis(5_000));
        assert_eq!(spread.p90, Duration::from_millis(9_000));
        assert_eq!(spread.p99, Duration::from_millis(9_900));
        assert_eq!(spread.largest, Duration::from_millis(10_000));
        let [p50, p90, p99, largest] = spread.measures("hook.load", "answers");
        assert_eq!(
            (p50.measure.as_str(), p50.value, p50.judged),
            ("answers.p50", 5_000.0, true)
        );
        assert_eq!((p90.measure.as_str(), p90.value), ("answers.p90", 9_000.0));
        assert_eq!((p99.measure.as_str(), p99.value), ("answers.p99", 9_900.0));
        assert_eq!(
            (largest.measure.as_str(), largest.judged),
            ("answers.largest", false)
        );
        // The rank is rounded up: the 99th percentile of ten times is the tenth, not the ninth.
        let ten = Spread::of((1..=10).map(Duration::from_millis).collect());
        assert_eq!(
            (ten.median, ten.p90, ten.p99),
            (
                Duration::from_millis(5),
                Duration::from_millis(9),
                Duration::from_millis(10)
            )
        );
        let one = Spread::of(vec![Duration::from_millis(3)]);
        assert_eq!(
            (one.median, one.p99),
            (Duration::from_millis(3), Duration::from_millis(3))
        );
    }

    #[test]
    fn the_spread_of_no_time_is_zero() {
        assert_eq!(
            Spread::of(Vec::new()),
            Spread {
                count: 0,
                median: Duration::ZERO,
                p90: Duration::ZERO,
                p99: Duration::ZERO,
                largest: Duration::ZERO,
            }
        );
    }

    #[test]
    fn a_load_test_runs_its_own_seconds_unless_the_lane_names_more() {
        assert_eq!(seconds_of(10, None), 10);
        assert_eq!(seconds_of(10, Some("60")), 60);
        assert_eq!(seconds_of(10, Some(" 60\n")), 60);
        assert_eq!(
            seconds_of(10, Some("5")),
            10,
            "the lane never runs a test for less than a change does"
        );
        assert_eq!(seconds_of(10, Some("a minute")), 10);
        assert_eq!(seconds_of(10, Some("")), 10);
    }
}
