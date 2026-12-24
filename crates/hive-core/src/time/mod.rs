//! Time as a value: a timestamp and a duration, both in whole milliseconds.
//!
//! Nothing here reads a clock. A time comes in as a value from whoever observed it: a harness's
//! report, a node's clock, or the simulated clock of a test. Order is kept per session, and across
//! sessions there is only time, because clocks on different nodes differ (`docs/concepts/event.md`).
//!
//! Neither value knows a zone. A day of cost and of a budget is a calendar day in the zone of the
//! installation, and that zone is a name of the zone database that the build carries, and of no
//! other: neither the environment nor the zone files of a system are read. So a fact counts on the
//! same day on every node.

use core::fmt;
use core::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const MILLIS_PER_DAY: i64 = 86_400_000;
const LAST_MILLI: i64 = 253_402_300_799_999;

/// A point in time, in whole milliseconds since 1970-01-01T00:00:00.000Z, in UTC.
///
/// The range is 1970-01-01T00:00:00.000Z to 9999-12-31T23:59:59.999Z. The serialised form is
/// RFC 3339 in one fixed spelling, `2026-12-06T15:25:00.123Z`: always UTC, always three digits of
/// the second's fraction, so that one instant has one spelling and the text sorts as time does.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "timestamp_schema")]
pub struct Timestamp(i64);

impl Timestamp {
    /// The earliest timestamp: 1970-01-01T00:00:00.000Z.
    pub const MIN: Self = Self(0);
    /// The latest timestamp: 9999-12-31T23:59:59.999Z.
    pub const MAX: Self = Self(LAST_MILLI);

    /// The timestamp `millis` milliseconds after 1970-01-01T00:00:00.000Z.
    pub fn from_unix_millis(millis: i64) -> Result<Self, TimeError> {
        if (0..=LAST_MILLI).contains(&millis) {
            Ok(Self(millis))
        } else {
            Err(TimeError::OutOfRange)
        }
    }

    /// The milliseconds since 1970-01-01T00:00:00.000Z.
    pub const fn unix_millis(self) -> i64 {
        self.0
    }

    /// The timestamp a duration later, or `None` past [`Timestamp::MAX`].
    pub fn checked_add(self, duration: Duration) -> Option<Self> {
        let millis = i64::try_from(duration.0).ok()?;
        Self::from_unix_millis(self.0.checked_add(millis)?).ok()
    }

    /// The duration from `earlier` to this timestamp, or `None` when `earlier` is later.
    pub fn since(self, earlier: Self) -> Option<Duration> {
        let millis = self.0.checked_sub(earlier.0)?;
        u64::try_from(millis).ok().map(Duration)
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = self.0.div_euclid(MILLIS_PER_DAY);
        let in_day = self.0.rem_euclid(MILLIS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        let (hour, minute) = (in_day / 3_600_000, in_day / 60_000 % 60);
        let (second, milli) = (in_day / 1000 % 60, in_day % 1000);
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{milli:03}Z"
        )
    }
}

impl fmt::Debug for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Timestamp({self})")
    }
}

impl FromStr for Timestamp {
    type Err = TimeError;

    /// Reads the one spelling that [`Timestamp`] writes, and refuses every other.
    fn from_str(text: &str) -> Result<Self, TimeError> {
        let bytes = text.as_bytes();
        let shape = b"0000-00-00T00:00:00.000Z";
        let fits = bytes.len() == shape.len()
            && bytes.iter().zip(shape).all(|(b, s)| {
                if *s == b'0' {
                    b.is_ascii_digit()
                } else {
                    b == s
                }
            });
        if !fits {
            return Err(TimeError::NotRfc3339);
        }
        let number = |from: usize, to: usize| -> i64 {
            bytes[from..to]
                .iter()
                .fold(0, |n, b| n * 10 + i64::from(b - b'0'))
        };
        let (month, day) = (number(5, 7), number(8, 10));
        let (hour, minute, second) = (number(11, 13), number(14, 16), number(17, 19));
        if !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
            return Err(TimeError::NotRfc3339);
        }
        let days = days_from_civil(number(0, 4), month, day);
        let millis =
            days * MILLIS_PER_DAY + ((hour * 60 + minute) * 60 + second) * 1000 + number(20, 23);
        let stamp = Self::from_unix_millis(millis)?;
        // A day that the month does not have, such as 02-30, comes back as another date.
        if stamp.to_string() == text {
            Ok(stamp)
        } else {
            Err(TimeError::NotRfc3339)
        }
    }
}

impl TryFrom<String> for Timestamp {
    type Error = TimeError;

    fn try_from(text: String) -> Result<Self, TimeError> {
        text.parse()
    }
}

impl From<Timestamp> for String {
    fn from(stamp: Timestamp) -> Self {
        stamp.to_string()
    }
}

/// The schema of a timestamp: the one spelling that [`Timestamp`] writes, of a date that the
/// calendar has, from 1970 to 9999, with the 29th of February in a leap year only.
fn timestamp_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    const YEAR: &str = "(?:19[7-9][0-9]|[2-9][0-9]{3})";
    const LEAP: &str = "(?:19(?:7[26]|8[048]|9[26])|[2-9][0-9](?:0[48]|[2468][048]|[13579][26])|(?:[2468][048]|[3579][26])00)";
    const DAY: &str = "(?:(?:0[13578]|1[02])-(?:0[1-9]|[12][0-9]|3[01])|(?:0[469]|11)-(?:0[1-9]|[12][0-9]|30)|02-(?:0[1-9]|1[0-9]|2[0-8]))";
    const TIME: &str = "T(?:[01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]\\.[0-9]{3}Z";
    crate::schema::text(&format!("^(?:{YEAR}-{DAY}|{LEAP}-02-29){TIME}$"), 24, 24)
}

/// A length of time in whole milliseconds, such as the duration of a tool call or a session.
///
/// Serialised as a whole number of milliseconds. The longest duration is the span from
/// [`Timestamp::MIN`] to [`Timestamp::MAX`], which a JSON reader holds exactly.
#[derive(
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Debug,
    Default,
    Serialize,
    Deserialize,
    JsonSchema,
)]
#[serde(try_from = "u64", into = "u64")]
#[schemars(schema_with = "duration_schema")]
pub struct Duration(u64);

impl Duration {
    /// No time at all.
    pub const ZERO: Self = Self(0);

    /// A duration of `millis` milliseconds.
    pub fn from_millis(millis: u64) -> Result<Self, TimeError> {
        if millis <= LAST_MILLI.unsigned_abs() {
            Ok(Self(millis))
        } else {
            Err(TimeError::OutOfRange)
        }
    }

    /// The whole milliseconds of the duration.
    pub const fn as_millis(self) -> u64 {
        self.0
    }

    /// The sum of two durations, or `None` past the longest duration.
    pub fn checked_add(self, other: Self) -> Option<Self> {
        Self::from_millis(self.0.checked_add(other.0)?).ok()
    }
}

impl TryFrom<u64> for Duration {
    type Error = TimeError;

    fn try_from(millis: u64) -> Result<Self, TimeError> {
        Self::from_millis(millis)
    }
}

impl From<Duration> for u64 {
    fn from(duration: Duration) -> Self {
        duration.0
    }
}

/// The schema of a duration: a whole number of milliseconds, up to the longest duration.
fn duration_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::whole(0, LAST_MILLI.unsigned_abs())
}

/// Why a time could not be made from a value.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimeError {
    /// The value lies outside the range of a timestamp or a duration.
    OutOfRange,
    /// The text is not the one RFC 3339 spelling that a timestamp is written in.
    NotRfc3339,
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OutOfRange => "the time lies outside 1970-01-01 to 9999-12-31",
            Self::NotRfc3339 => "a timestamp is written as 2026-12-06T15:25:00.123Z",
        })
    }
}

impl std::error::Error for TimeError {}

/// Days since 1970-01-01 of a date in the proleptic Gregorian calendar, counted in eras of 400
/// years.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of a day since 1970-01-01, the inverse of [`days_from_civil`].
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strategy::{config, timestamp};
    use proptest::prelude::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn a_timestamp_is_written_in_one_spelling() {
        let stamp = Timestamp::from_unix_millis(1_796_570_700_123).unwrap();
        assert_eq!(
            serde_json::to_string(&stamp).unwrap(),
            r#""2026-12-06T15:25:00.123Z""#
        );
        assert_eq!(Timestamp::MIN.to_string(), "1970-01-01T00:00:00.000Z");
        assert_eq!(Timestamp::MAX.to_string(), "9999-12-31T23:59:59.999Z");
        assert_eq!(
            at("2024-02-29T23:59:59.999Z").unix_millis(),
            1_709_251_199_999
        );
    }

    #[test]
    fn other_spellings_and_impossible_dates_are_refused() {
        for text in [
            "2026-12-06T15:25:00Z",
            "2026-12-06T15:25:00.123+00:00",
            "2026-12-06t15:25:00.123z",
            "2026-12-06 15:25:00.123Z",
            "2026-02-30T00:00:00.000Z",
            "2025-02-29T00:00:00.000Z",
            "2026-13-01T00:00:00.000Z",
            "2026-12-06T24:00:00.000Z",
            "2026-12-06T23:59:60.000Z",
            "1969-12-31T23:59:59.999Z",
        ] {
            assert!(text.parse::<Timestamp>().is_err(), "{text}");
        }
        assert!(Timestamp::from_unix_millis(-1).is_err());
        assert!(Timestamp::from_unix_millis(LAST_MILLI + 1).is_err());
    }

    #[test]
    fn a_duration_is_whole_milliseconds() {
        let duration = Duration::from_millis(1500).unwrap();
        assert_eq!(serde_json::to_string(&duration).unwrap(), "1500");
        assert_eq!(serde_json::from_str::<Duration>("1500").unwrap(), duration);
        assert!(serde_json::from_str::<Duration>("1.5").is_err());
        assert!(serde_json::from_str::<Duration>("-1").is_err());
        let longest = Timestamp::MAX.since(Timestamp::MIN).unwrap();
        assert_eq!(longest.as_millis(), 253_402_300_799_999);
        assert_eq!(
            serde_json::from_str::<Duration>("253402300799999").unwrap(),
            longest
        );
        assert!(serde_json::from_str::<Duration>("253402300800000").is_err());
        assert!(Duration::from_millis(u64::MAX).is_err());
        let start = at("2026-12-06T15:25:00.000Z");
        let end = start.checked_add(duration).unwrap();
        assert_eq!(end.since(start), Some(duration));
        assert_eq!(start.since(end), None);
        assert_eq!(
            Timestamp::MAX.checked_add(Duration::from_millis(1).unwrap()),
            None
        );
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_timestamp_survives_its_text(stamp in timestamp()) {
            let text = serde_json::to_string(&stamp).unwrap();
            prop_assert_eq!(serde_json::from_str::<Timestamp>(&text).unwrap(), stamp);
        }

        #[test]
        fn the_text_of_timestamps_sorts_as_time_does(a in timestamp(), b in timestamp()) {
            prop_assert_eq!(a.cmp(&b), a.to_string().cmp(&b.to_string()));
        }
    }
}
