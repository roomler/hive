//! The estimate of a run's cost and time.

use core::fmt;
use core::num::NonZeroU32;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::cost::Money;
use crate::time::Duration;

/// Cost and time, from earlier runs of the same definition, or no history. A leaf type.
///
/// Serialised as `{"kind":"no_history"}` or
/// `{"kind":"history","runs":6,"cost":[150000000,230000000],"time":[36000000,46800000]}`, each range low
/// then high, the cost in micro-dollars and the time in milliseconds.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Estimate {
    /// No earlier run to measure.
    NoHistory {},
    /// Measured on earlier runs.
    History {
        /// How many runs.
        runs: NonZeroU32,
        /// The cost, low and high.
        cost: EstimateRange<Money>,
        /// The time, low and high.
        time: EstimateRange<Duration>,
    },
}

/// A range from low to high, both ends included, the low end first. A leaf type.
///
/// Serialised as the two ends, `[150000000,230000000]`. A range whose high end is below its low
/// end is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(
    try_from = "[T; 2]",
    into = "[T; 2]",
    bound(
        serialize = "T: Copy + Serialize",
        deserialize = "T: Copy + Ord + Deserialize<'de>"
    )
)]
#[schemars(rename = "EstimateRange_of_{T}")]
pub struct EstimateRange<T>([T; 2]);

impl<T: Copy + Ord> EstimateRange<T> {
    /// The range from `low` to `high`, or [`RangeError`] where `high` is below `low`.
    pub fn new(low: T, high: T) -> Result<Self, RangeError> {
        if low <= high {
            Ok(Self([low, high]))
        } else {
            Err(RangeError)
        }
    }

    /// The low end.
    pub fn low(&self) -> T {
        self.0[0]
    }

    /// The high end.
    pub fn high(&self) -> T {
        self.0[1]
    }
}

impl<T: Copy + Ord> TryFrom<[T; 2]> for EstimateRange<T> {
    type Error = RangeError;

    fn try_from([low, high]: [T; 2]) -> Result<Self, RangeError> {
        Self::new(low, high)
    }
}

impl<T> From<EstimateRange<T>> for [T; 2] {
    fn from(range: EstimateRange<T>) -> Self {
        range.0
    }
}

/// Why two ends are not a range: the high end is below the low end.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RangeError;

impl fmt::Display for RangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a range is low then high")
    }
}

impl std::error::Error for RangeError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{assert_covers, config, kinds_without_fields};
    use proptest::prelude::*;

    const JSON: &str =
        r#"{"kind":"history","runs":6,"cost":[150000000,230000000],"time":[36000000,46800000]}"#;

    fn read(json: &str) -> Result<Estimate, serde_json::Error> {
        serde_json::from_str(json)
    }

    #[test]
    fn an_estimate_is_a_range_from_low_to_high() {
        let estimate = read(JSON).unwrap();
        assert_eq!(serde_json::to_string(&estimate).unwrap(), JSON);
        let Estimate::History { cost, time, .. } = estimate else {
            panic!("{estimate:?}")
        };
        assert_eq!(
            (cost.low().micros(), cost.high().micros()),
            (150_000_000, 230_000_000)
        );
        assert_eq!(time.high().as_millis(), 46_800_000);
        assert!(read(&JSON.replace("230000000", "150000000")).is_ok());
        assert!(read(&JSON.replace("\"runs\":6", "\"runs\":1")).is_ok());
        for broken in [
            JSON.replace("[36000000,46800000]", "[46800000,36000000]"),
            JSON.replace("150000000", "250000000"),
            JSON.replace("\"runs\":6", "\"runs\":0"),
            JSON.replace("[36000000,46800000]", "[36000000]"),
            JSON.replace("[36000000,46800000]", "[1,2,3]"),
        ] {
            assert!(read(&broken).is_err(), "{broken}");
        }
        assert_eq!(EstimateRange::new(2, 1), Err(RangeError));
        assert_eq!(kinds_without_fields::<Estimate>(), ["no_history"].into());
        assert_covers(crate::strategy::estimate());
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn an_estimate_survives_its_text(estimate in crate::strategy::estimate()) {
            let json = serde_json::to_string(&estimate).unwrap();
            prop_assert_eq!(read(&json).unwrap(), estimate);
        }

        #[test]
        fn reading_a_range_keeps_its_rule(low in 0..100_u64, high in 0..100_u64) {
            let read = serde_json::from_str::<EstimateRange<u64>>(&format!("[{low},{high}]"));
            prop_assert_eq!(read.is_ok(), low <= high);
        }
    }
}
