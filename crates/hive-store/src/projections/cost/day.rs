//! The days and the weeks of cost, in the zone of the installation.
//!
//! A day of cost is a calendar day in the zone of the installation (`Installation::zone`, an IANA
//! name such as `Europe/Vienna`). A week is the week of ISO 8601 that holds the day: Monday to
//! Sunday, numbered within the year of its Thursday. A request counts on the day of its time.
//!
//! The days of the zone `UTC` are worked out here, from the days since 1970. Every other zone is
//! read by the zone crate `jiff` from the database of zones that the build carries, the copy that
//! the crate bundles, and from no other: neither the environment (`TZDIR`) nor the zone files of
//! the system are read. So the same events give the same days on every node and after every
//! rebuild, and a name is a zone, or is refused, on every node alike. The rules of the zones are
//! as new as the build: a change of a zone's rules reaches Hive with a release. The zone is a name
//! that the installation gives: nothing here reads the zone of the system or the real clock. A
//! zone compares by its name, as the database spells it.
//!
//! A day of a named zone is the day of the time at the offset of the zone at that time, so that a
//! day where the zone moves its clock lasts 23 or 25 hours, and its span runs from its first
//! moment to the first moment of the day after it. The database of zones names no offset past the
//! last time that the zone crate holds, two hours before the end of 9999, so a later time takes
//! the offset of that time.
//!
//! This is a pure core of the nightly mutation lane (B23).

use core::fmt;
use std::sync::OnceLock;

use hive_core::time::Timestamp;

/// The milliseconds of one day.
const DAY_MS: i64 = 86_400_000;

/// The days from 1970-01-01 to 9999-12-31, the day of the last time there is.
const LAST_DAY: i64 = Timestamp::MAX.unix_millis().div_euclid(DAY_MS);

/// The days of a week.
const WEEK_DAYS: i64 = 7;

/// The zone in which the days of cost are counted. Its default is `UTC`. Two zones are equal where
/// their names are, and a name gives the same rules on every node: those of the database of zones
/// that the build carries, so a change of a zone's rules reaches Hive with a release.
#[derive(Clone, Debug, Default)]
pub struct Zone {
    /// The zone, as the installation names it.
    kind: ZoneKind,
}

/// The zones that this build reads.
#[derive(Clone, Debug, Default)]
enum ZoneKind {
    /// Coordinated universal time.
    #[default]
    Utc,
    /// A zone of the database of zones: its name as the database spells it, and its rules.
    Named(String, jiff::tz::TimeZone),
}

impl PartialEq for Zone {
    fn eq(&self, other: &Self) -> bool {
        self.name() == other.name()
    }
}

impl Eq for Zone {}

/// A name that is no zone that this build reads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ZoneError(pub String);

impl fmt::Display for ZoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is no zone that this build reads", self.0)
    }
}

impl std::error::Error for ZoneError {}

impl Zone {
    /// Coordinated universal time.
    pub fn utc() -> Self {
        Self::default()
    }

    /// The zone of an IANA name, such as `Europe/Vienna`, or `UTC`, looked up in the database of
    /// zones that the build carries, the copy that the zone crate bundles, and in no other. The
    /// database reads a name in any case, and the zone takes the name as the database spells it.
    /// A name that the database does not hold is refused on every system, such as `localtime` or
    /// `posixrules`, which a folder of zone files of a system may hold.
    pub fn named(name: &str) -> Result<Self, ZoneError> {
        if name == "UTC" {
            return Ok(Self::utc());
        }
        // The zone crate gives its zone of no rules for `Etc/Unknown`, a name that the database
        // does not hold.
        let zone = bundled()
            .get(name)
            .ok()
            .filter(|zone| !zone.is_unknown())
            .ok_or_else(|| ZoneError(name.to_owned()))?;
        let spelt = zone.iana_name().unwrap_or(name).to_owned();
        Ok(Self {
            kind: ZoneKind::Named(spelt, zone),
        })
    }

    /// The name of the zone, as `Installation::zone` gives it.
    pub fn name(&self) -> &str {
        match &self.kind {
            ZoneKind::Utc => "UTC",
            ZoneKind::Named(name, _) => name,
        }
    }

    /// The day of a time in the zone.
    pub fn day(&self, at: Timestamp) -> Day {
        let millis = at.unix_millis();
        match &self.kind {
            ZoneKind::Utc => Day::from_unix_days(millis.div_euclid(DAY_MS)),
            ZoneKind::Named(_, zone) => {
                let offset = i64::from(zone.to_offset(instant(millis)).seconds()) * 1_000;
                Day::from_unix_days((millis + offset).div_euclid(DAY_MS))
            }
        }
    }

    /// The first moment of a day in the zone, and the first moment of the day after it: the span
    /// that a day of cost covers, of 23, 24 or 25 hours where the zone changes its offset. The day
    /// after 9999-12-31 has no first moment that a time holds, so the span of that day ends at the
    /// last time there is.
    ///
    /// In a zone behind UTC, the first moments of 1970 fall on a day before 1970-01-01, which no
    /// day holds. They are held to 1970-01-01, as the day of a time is, so its span starts at the
    /// first time there is.
    pub fn span(&self, day: Day) -> (Timestamp, Timestamp) {
        match &self.kind {
            ZoneKind::Utc => {
                let first = day.unix_days().saturating_mul(DAY_MS);
                (time(first), time(first.saturating_add(DAY_MS)))
            }
            ZoneKind::Named(_, zone) => {
                let days = day.unix_days();
                let first = if days <= 0 {
                    Timestamp::MIN
                } else {
                    start(zone, days)
                };
                let next = if days >= LAST_DAY {
                    Timestamp::MAX
                } else {
                    start(zone, days + 1)
                };
                (first, next)
            }
        }
    }
}

/// The database of zones that the build carries, made once and kept: the copy that the zone crate
/// bundles (`tzdb-bundle-always`). It reads neither the environment nor a file of the system,
/// both of which the global database of the crate reads.
fn bundled() -> &'static jiff::tz::TimeZoneDatabase {
    static DATABASE: OnceLock<jiff::tz::TimeZoneDatabase> = OnceLock::new();
    DATABASE.get_or_init(jiff::tz::TimeZoneDatabase::bundled)
}

/// The instant of the zone crate at a count of milliseconds since 1970, held to the last that it
/// holds.
fn instant(millis: i64) -> jiff::Timestamp {
    jiff::Timestamp::from_millisecond(millis).unwrap_or(jiff::Timestamp::MAX)
}

/// The first moment of a day of a named zone, a count of days since 1970: midnight, or where the
/// zone moves its clock past midnight, the moment that it moves it. A day past the last that the
/// zone crate holds starts at its midnight at the offset of that last time.
fn start(zone: &jiff::tz::TimeZone, days: i64) -> Timestamp {
    let (year, month, day) = civil_from_days(days);
    let first = i16::try_from(year)
        .ok()
        .zip(i8::try_from(month).ok())
        .zip(i8::try_from(day).ok())
        .and_then(|((year, month), day)| jiff::civil::Date::new(year, month, day).ok())
        .and_then(|date| date.to_zoned_datetime(zone.clone()).ok())
        .map(|zoned| zoned.timestamp().as_millisecond());
    time(first.unwrap_or_else(|| {
        let offset = i64::from(zone.to_offset(jiff::Timestamp::MAX).seconds()) * 1_000;
        days.saturating_mul(DAY_MS).saturating_sub(offset)
    }))
}

/// The time of a count of milliseconds since 1970, held within the times there are.
fn time(millis: i64) -> Timestamp {
    Timestamp::from_unix_millis(millis.clamp(0, Timestamp::MAX.unix_millis()))
        .unwrap_or(Timestamp::MAX)
}

/// A calendar day from 1970-01-01 to 9999-12-31, the days of `Timestamp`. Days sort as their
/// texts do. Written as `2026-12-06`, the text of the day of the API (`hive_api` `Day`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Day {
    year: u16,
    month: u8,
    day: u8,
}

impl Day {
    /// The day that is `days` days after 1970-01-01, by the civil calendar. A count before the
    /// first day or past the last is held to that day, since a day of cost is the day of a time.
    pub fn from_unix_days(days: i64) -> Self {
        let (year, month, day) = civil_from_days(days.clamp(0, LAST_DAY));
        // Within those days a year has four digits, and a month and a day two.
        Self {
            year: u16::try_from(year).unwrap_or(u16::MAX),
            month: u8::try_from(month).unwrap_or(u8::MAX),
            day: u8::try_from(day).unwrap_or(u8::MAX),
        }
    }

    /// The days from 1970-01-01 to this day.
    pub fn unix_days(self) -> i64 {
        days_from_civil(
            i64::from(self.year),
            i64::from(self.month),
            i64::from(self.day),
        )
    }

    /// The year.
    pub fn year(self) -> u16 {
        self.year
    }

    /// The month, from 1.
    pub fn month(self) -> u8 {
        self.month
    }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 {
        self.day
    }

    /// The week of ISO 8601 that holds the day: the week of its Thursday, numbered within the year
    /// of that Thursday.
    pub fn week(self) -> Week {
        let thursday = thursday_of(self.unix_days());
        let year = Self::from_unix_days(thursday).year;
        let first = days_from_civil(i64::from(year), 1, 1);
        let number = (thursday - first).div_euclid(WEEK_DAYS) + 1;
        Week {
            year,
            // A year holds at most 53 Thursdays.
            number: u8::try_from(number).unwrap_or(u8::MAX),
        }
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// A week of ISO 8601: Monday to Sunday, in the year of its Thursday. Written as `2026-W49`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Week {
    year: u16,
    number: u8,
}

impl Week {
    /// Its Monday and its Sunday, the days that a request for its cost asks `from` and `to`. The
    /// first week of 1970 starts on 1970-01-01 and the week of 9999-12-31 ends on it, the days
    /// that a time has.
    pub fn days(self) -> (Day, Day) {
        let first = days_from_civil(i64::from(self.year), 1, 1);
        // The first Thursday of the year is in its first week.
        let first_thursday = first + (3 - weekday(first)).rem_euclid(WEEK_DAYS);
        let thursday = first_thursday + (i64::from(self.number) - 1) * WEEK_DAYS;
        (
            Day::from_unix_days(thursday - 3),
            Day::from_unix_days(thursday + 3),
        )
    }
}

impl fmt::Display for Week {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-W{:02}", self.year, self.number)
    }
}

/// The day of the week of a count of days since 1970, from Monday as 0 to Sunday as 6. The first
/// day, 1970-01-01, was a Thursday.
fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(WEEK_DAYS)
}

/// The Thursday of the week of ISO 8601 that holds a day, as a count of days since 1970.
fn thursday_of(days: i64) -> i64 {
    days - weekday(days) + 3
}

/// The days from 1970-01-01 to a date of the civil calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of the civil calendar of a count of days since 1970-01-01, the inverse of
/// [`days_from_civil`].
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
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().expect("a time")
    }

    fn day(text: &str) -> Day {
        Zone::utc().day(at(&format!("{text}T12:00:00.000Z")))
    }

    proptest! {
        #![proptest_config(config())]

        /// Every millisecond within two of midnight, of days drawn from the first to the last
        /// that a time has, 2000-02-29 among them (the leap day of a year that four hundred
        /// divides): the day of the time in `UTC` is the date that its text begins with,
        /// the span of that day holds the time, and the count of days comes back.
        #[test]
        fn a_day_of_utc_is_the_day_of_the_text_of_its_time(
            days in prop_oneof![0..=LAST_DAY, Just(0), Just(11_016), Just(LAST_DAY)],
            off in -2_i64..=2,
        ) {
            let millis = days * DAY_MS + off;
            prop_assume!((0..=Timestamp::MAX.unix_millis()).contains(&millis));
            let time = Timestamp::from_unix_millis(millis).expect("a time");
            let zone = Zone::utc();
            let of = zone.day(time);
            let text = time.to_string();
            prop_assert_eq!(of.to_string(), &text[..10], "the day of {}", text);
            let (first, next) = zone.span(of);
            prop_assert!(first <= time, "{} starts after {}", of, text);
            prop_assert!(time < next || next == Timestamp::MAX, "{} ends before {}", of, text);
            prop_assert_eq!(zone.day(first), of);
            prop_assert_eq!(Day::from_unix_days(of.unix_days()), of);
            prop_assert_eq!(of.unix_days(), millis.div_euclid(DAY_MS));
        }
    }

    #[test]
    fn a_day_of_utc_starts_at_midnight_and_the_last_ends_at_the_last_time() {
        let zone = Zone::utc();
        let december = day("2026-12-06");
        assert_eq!(
            zone.span(december),
            (
                at("2026-12-06T00:00:00.000Z"),
                at("2026-12-07T00:00:00.000Z")
            )
        );
        assert_eq!(zone.day(at("2026-12-06T23:59:59.999Z")), december);
        assert_eq!(
            zone.day(at("2026-12-07T00:00:00.000Z")).to_string(),
            "2026-12-07"
        );
        let first = Day::from_unix_days(0);
        assert_eq!(first.to_string(), "1970-01-01");
        assert_eq!(zone.span(first).0, Timestamp::MIN);
        let last = Day::from_unix_days(LAST_DAY);
        assert_eq!(last.to_string(), "9999-12-31");
        assert_eq!(zone.span(last).1, Timestamp::MAX);
        // A count of days outside the days of a time is held to the first or the last.
        assert_eq!(Day::from_unix_days(-1), first);
        assert_eq!(Day::from_unix_days(LAST_DAY + 1), last);
        assert_eq!(
            (december.year(), december.month(), december.day()),
            (2026, 12, 6)
        );
        assert!(day("2026-11-30") < december && december < day("2027-01-01"));
    }

    #[test]
    fn a_week_is_the_week_of_its_thursday() {
        // The turns of 2020, 2021 and 2026, and the 53rd weeks of 2020 and 2026: 2020 is a leap
        // year that starts on a Wednesday, and 2026 starts on a Thursday.
        let weeks = [
            ("2019-12-29", "2019-W52"),
            ("2019-12-30", "2020-W01"),
            ("2020-01-01", "2020-W01"),
            ("2020-01-05", "2020-W01"),
            ("2020-01-06", "2020-W02"),
            ("2020-12-27", "2020-W52"),
            ("2020-12-28", "2020-W53"),
            ("2020-12-31", "2020-W53"),
            ("2021-01-03", "2020-W53"),
            ("2021-01-04", "2021-W01"),
            ("2025-12-28", "2025-W52"),
            ("2025-12-29", "2026-W01"),
            ("2026-01-01", "2026-W01"),
            ("2026-01-04", "2026-W01"),
            ("2026-01-05", "2026-W02"),
            ("2026-12-06", "2026-W49"),
            ("2026-12-28", "2026-W53"),
            ("2027-01-03", "2026-W53"),
            ("2027-01-04", "2027-W01"),
            ("1970-01-01", "1970-W01"),
            ("9999-12-31", "9999-W52"),
        ];
        for (text, week) in weeks {
            assert_eq!(day(text).week().to_string(), week, "the week of {text}");
        }
        let days = |text: &str| {
            let (monday, sunday) = day(text).week().days();
            (monday.to_string(), sunday.to_string())
        };
        let pair = |monday: &str, sunday: &str| (monday.to_owned(), sunday.to_owned());
        assert_eq!(days("2026-12-06"), pair("2026-11-30", "2026-12-06"));
        assert_eq!(days("2021-01-01"), pair("2020-12-28", "2021-01-03"));
        assert_eq!(days("2026-01-01"), pair("2025-12-29", "2026-01-04"));
        assert_eq!(days("2026-12-31"), pair("2026-12-28", "2027-01-03"));
        // The first and the last week are held to the days that a time has.
        assert_eq!(days("1970-01-02"), pair("1970-01-01", "1970-01-04"));
        assert_eq!(days("9999-12-30"), pair("9999-12-27", "9999-12-31"));
        // Every day of a week is in it, and the weeks sort as their texts do.
        for offset in 0..7 {
            let monday = day("2026-11-30").unix_days();
            assert_eq!(
                Day::from_unix_days(monday + offset).week(),
                day("2026-12-06").week()
            );
        }
        assert!(day("2020-12-31").week() < day("2021-01-04").week());
    }

    /// A named zone, which this build reads on every system.
    fn zone(name: &str) -> Zone {
        Zone::named(name).unwrap_or_else(|why| panic!("{why}"))
    }

    /// The length of a day of a zone in hours, and its first moment.
    fn hours(zone: &Zone, text: &str) -> (i64, Timestamp) {
        let (first, next) = zone.span(day(text));
        (
            (next.unix_millis() - first.unix_millis()) / 3_600_000,
            first,
        )
    }

    #[test]
    fn a_day_in_a_zone_that_moves_its_clock_spans_23_or_25_hours() {
        let vienna = zone("Europe/Vienna");
        // Vienna moves its clock from 02:00 to 03:00 on the last Sunday of March, and back from
        // 03:00 to 02:00 on the last Sunday of October.
        assert_eq!(
            hours(&vienna, "2024-03-31"),
            (23, at("2024-03-30T23:00:00.000Z"))
        );
        assert_eq!(
            hours(&vienna, "2024-10-27"),
            (25, at("2024-10-26T22:00:00.000Z"))
        );
        assert_eq!(
            hours(&vienna, "2024-07-01"),
            (24, at("2024-06-30T22:00:00.000Z"))
        );
        // The hour before midnight in UTC is the next day in Vienna, and the last millisecond of a
        // long day is still that day.
        assert_eq!(
            vienna.day(at("2024-03-30T23:00:00.000Z")).to_string(),
            "2024-03-31"
        );
        assert_eq!(
            vienna.day(at("2024-03-30T22:59:59.999Z")).to_string(),
            "2024-03-30"
        );
        assert_eq!(
            vienna.day(at("2024-10-27T22:59:59.999Z")).to_string(),
            "2024-10-27"
        );
        assert_eq!(
            vienna.day(at("2024-10-27T23:00:00.000Z")).to_string(),
            "2024-10-28"
        );
        let new_york = zone("America/New_York");
        assert_eq!(
            hours(&new_york, "2024-03-10"),
            (23, at("2024-03-10T05:00:00.000Z"))
        );
        assert_eq!(
            hours(&new_york, "2024-11-03"),
            (25, at("2024-11-03T04:00:00.000Z"))
        );
        // Sao Paulo moved its clock at midnight, so that the day started at 01:00.
        let sao_paulo = zone("America/Sao_Paulo");
        assert_eq!(
            hours(&sao_paulo, "2015-10-18"),
            (23, at("2015-10-18T03:00:00.000Z"))
        );
        // Lord Howe Island moves its clock by half an hour: a day of 23.5 hours.
        let (first, next) = zone("Australia/Lord_Howe").span(day("2024-10-06"));
        assert_eq!(next.unix_millis() - first.unix_millis(), 84_600_000);
        // Samoa left out 2011-12-30 when it crossed the date line: that day spans nothing, and
        // the day before it ends where 2011-12-31 starts.
        let apia = zone("Pacific/Apia");
        let (first, next) = apia.span(day("2011-12-30"));
        assert_eq!((first, next), (next, at("2011-12-30T10:00:00.000Z")));
        assert_eq!(apia.span(day("2011-12-29")).1, first);
        assert_eq!(apia.span(day("2011-12-31")).0, first);
        assert_eq!(
            apia.day(at("2011-12-30T09:59:59.999Z")).to_string(),
            "2011-12-29"
        );
        assert_eq!(apia.day(first).to_string(), "2011-12-31");
    }

    #[test]
    fn a_named_zone_gives_the_same_days_on_every_system() {
        // Zones and dates whose rules are long settled, read from the database that the build
        // carries on every system: whole, half and quarter hours, ahead of UTC and behind it.
        let days = [
            ("Asia/Tokyo", "2024-06-15T14:59:59.999Z", "2024-06-15"),
            ("Asia/Tokyo", "2024-06-15T15:00:00.000Z", "2024-06-16"),
            ("Asia/Kolkata", "2024-06-15T18:29:59.999Z", "2024-06-15"),
            ("Asia/Kolkata", "2024-06-15T18:30:00.000Z", "2024-06-16"),
            ("Asia/Kathmandu", "2024-06-15T18:14:59.999Z", "2024-06-15"),
            ("Asia/Kathmandu", "2024-06-15T18:15:00.000Z", "2024-06-16"),
            ("Australia/Sydney", "2024-06-14T14:00:00.000Z", "2024-06-15"),
            ("Australia/Sydney", "2024-12-14T13:00:00.000Z", "2024-12-15"),
            ("America/New_York", "2024-06-15T03:59:59.999Z", "2024-06-14"),
            ("America/New_York", "2024-06-15T04:00:00.000Z", "2024-06-15"),
            ("America/New_York", "2024-12-15T05:00:00.000Z", "2024-12-15"),
            (
                "Pacific/Kiritimati",
                "2024-06-15T10:00:00.000Z",
                "2024-06-16",
            ),
            (
                "Pacific/Pago_Pago",
                "2024-06-15T10:59:59.999Z",
                "2024-06-14",
            ),
            (
                "Pacific/Pago_Pago",
                "2024-06-15T11:00:00.000Z",
                "2024-06-15",
            ),
            ("Europe/Vienna", "2026-12-06T23:00:00.000Z", "2026-12-07"),
        ];
        for (name, time, expected) in days {
            let zone = zone(name);
            let of = zone.day(at(time));
            assert_eq!(of.to_string(), expected, "the day of {time} in {name}");
            let (first, next) = zone.span(of);
            assert!(first <= at(time) && at(time) < next, "{time} in {name}");
        }
        // The week of a day in a zone is the week of that day: a Sunday night in New York is a
        // Monday in Tokyo.
        let sunday = at("2024-06-16T20:00:00.000Z");
        assert_eq!(
            zone("America/New_York").day(sunday).week().to_string(),
            "2024-W24"
        );
        assert_eq!(
            zone("Asia/Tokyo").day(sunday).week().to_string(),
            "2024-W25"
        );
        // The first and the last time there is are held to the days that a time has.
        let (ahead, behind) = (zone("Pacific/Kiritimati"), zone("Pacific/Pago_Pago"));
        assert_eq!(ahead.day(Timestamp::MAX).to_string(), "9999-12-31");
        assert_eq!(behind.day(Timestamp::MAX).to_string(), "9999-12-31");
        assert_eq!(behind.day(Timestamp::MIN).to_string(), "1970-01-01");
        let last = Day::from_unix_days(LAST_DAY);
        assert_eq!(ahead.span(last).1, Timestamp::MAX);
        assert_eq!(behind.span(last).1, Timestamp::MAX);
        assert_eq!(
            behind.span(last).0,
            at("9999-12-31T11:00:00.000Z"),
            "past the last time of the zone crate, at its offset"
        );
        assert_eq!(behind.span(Day::from_unix_days(0)).0, Timestamp::MIN);
        assert_eq!(ahead.span(Day::from_unix_days(0)).0, Timestamp::MIN);
        // A zone compares by its name, as the database spells it.
        assert_eq!(zone("europe/vienna").name(), "Europe/Vienna");
        assert_eq!(zone("europe/vienna"), zone("Europe/Vienna"));
        assert_ne!(zone("Europe/Vienna"), zone("Europe/Berlin"));
        assert_ne!(zone("Europe/Vienna"), Zone::utc());
    }

    proptest! {
        #![proptest_config(config())]

        /// Times drawn from 1970 to 2100 in zones that move their clock, by an hour or by half
        /// of one, or that left out a day: the span of the day of a time holds it, and the day of
        /// its first moment is that day. A zone that moves its clock back across midnight gives a
        /// day twice, and is not drawn.
        #[test]
        fn the_span_of_the_day_of_a_time_holds_it_in_a_named_zone(
            name in prop_oneof![
                Just("Europe/Vienna"),
                Just("America/New_York"),
                Just("Australia/Lord_Howe"),
                Just("Asia/Kathmandu"),
                Just("Pacific/Apia"),
            ],
            millis in 0..4_102_444_800_000_i64,
        ) {
            let zone = zone(name);
            let time = Timestamp::from_unix_millis(millis).expect("a time");
            let of = zone.day(time);
            let (first, next) = zone.span(of);
            prop_assert!(first <= time && time < next, "{} of {} in {}", of, time, name);
            prop_assert_eq!(zone.day(first), of);
        }
    }

    /// The variable of the environment that the global database of the zone crate reads a folder
    /// of zone files from.
    const TZDIR: &str = "TZDIR";

    /// The variable that marks the run of [`the_days_come_from_the_database_that_the_build_carries`]
    /// in a child process that [`the_environment_does_not_change_the_days`] starts, with `TZDIR`
    /// at a folder of wrong rules.
    const PROBE: &str = "HIVE_STORE_ZONE_PROBE";

    /// The name of the test that the child process runs.
    const PROBED: &str =
        "projections::cost::day::tests::the_days_come_from_the_database_that_the_build_carries";

    /// The cases of the review: with `TZDIR` at a folder whose `Europe/Vienna`, `localtime` and
    /// `posixrules` hold the rules of a zone nine hours ahead of UTC, and which holds no
    /// `Asia/Tokyo`, the days are those of the database that the build carries all the same. It
    /// runs alone in every check, and in a child process with that folder.
    #[test]
    fn the_days_come_from_the_database_that_the_build_carries() {
        let afternoon = at("2024-06-15T15:30:00.000Z");
        assert_eq!(
            zone("Europe/Vienna").day(afternoon).to_string(),
            "2024-06-15",
            "Vienna is two hours ahead of UTC in June, whatever the environment: Zone::named in crates/hive-store/src/projections/cost/day.rs"
        );
        for name in ["localtime", "posixrules"] {
            assert_eq!(
                Zone::named(name),
                Err(ZoneError(name.to_owned())),
                "a name that the build's database does not hold is refused, whatever the folder of zone files holds"
            );
        }
        assert_eq!(
            zone("Asia/Tokyo").day(afternoon).to_string(),
            "2024-06-16",
            "a zone of the build's database is read where a folder of zone files lacks it"
        );
        if std::env::var_os(PROBE).is_some() {
            // The control: the global database of the zone crate reads the folder of wrong rules,
            // so the case above would fail where the projection read it.
            #[allow(
                clippy::disallowed_methods,
                reason = "the test shows that the global database reads the environment, which the projection must not read"
            )]
            let global = jiff::tz::TimeZone::get("Europe/Vienna").expect("the folder holds it");
            let offset = global.to_offset(instant(afternoon.unix_millis())).seconds();
            assert_eq!(offset, 9 * 3_600, "the global database reads TZDIR");
        }
    }

    /// The bytes of a file of zone rules (TZif, version 2) of a zone at a fixed offset from UTC,
    /// with no change of offset: a header and a block of data for each version, and a footer.
    fn fixed_rules(offset: i32, abbreviation: &str, footer: &str) -> Vec<u8> {
        let mut letters = abbreviation.as_bytes().to_vec();
        letters.push(0);
        let mut block = b"TZif2".to_vec();
        block.extend([0; 15]);
        // The counts of the UT and standard indicators, the leap seconds, the transitions, the
        // types of local time and the bytes of the abbreviations.
        for count in [
            0,
            0,
            0,
            0,
            1,
            u32::try_from(letters.len()).expect("a short name"),
        ] {
            block.extend(count.to_be_bytes());
        }
        block.extend(offset.to_be_bytes());
        block.extend([0, 0]);
        block.extend(&letters);
        let mut bytes = block.clone();
        bytes.extend(block);
        bytes.extend(format!("\n{footer}\n").as_bytes());
        bytes
    }

    /// The child process that runs [`the_days_come_from_the_database_that_the_build_carries`] with
    /// `TZDIR` at a folder of wrong rules: only the child's environment holds the variable, so no
    /// test that runs beside this one sees it.
    #[test]
    fn the_environment_does_not_change_the_days() {
        let folder = std::env::temp_dir().join(format!("hive-store-zones-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("Europe")).expect("a folder of zone files");
        let rules = fixed_rules(9 * 3_600, "JST", "JST-9");
        for name in ["localtime", "posixrules", "Europe/Vienna"] {
            std::fs::write(folder.join(name), &rules).expect("a file of zone rules");
        }
        let executable = std::env::current_exe().expect("the path of the test executable");
        let ran = std::process::Command::new(&executable)
            .args([PROBED, "--exact", "--test-threads", "1"])
            .env(TZDIR, &folder)
            .env(PROBE, "1")
            .output()
            .expect("the test executable runs");
        let _ = std::fs::remove_dir_all(&folder);
        let out = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && out.contains("1 passed"),
            "with TZDIR at a folder of wrong rules: {}\n{out}\n{}",
            ran.status,
            String::from_utf8_lossy(&ran.stderr)
        );
    }

    /// Every name that the database of the build holds is a zone, on every system: on Windows,
    /// which keeps no zone files, as on Linux and macOS, which keep their own.
    #[test]
    fn every_zone_of_the_database_that_the_build_carries_is_read_on_every_system() {
        let names: Vec<String> = jiff::tz::TimeZoneDatabase::bundled()
            .available()
            .map(|name| name.as_str().to_owned())
            .collect();
        assert!(names.len() > 400, "the bundle holds {} names", names.len());
        for name in &names {
            let zone = zone(name);
            assert!(
                zone.name().eq_ignore_ascii_case(name),
                "{name} is read as {}",
                zone.name()
            );
        }
    }

    #[test]
    fn a_name_that_is_no_zone_is_refused() {
        for name in [
            "Mars/Olympus",
            "",
            "Europe",
            "Europe/",
            "/Europe/Vienna",
            "../zoneinfo/Europe/Vienna",
            "Europe/Vienna ",
            "localtime",
            "posixrules",
            "Etc/Unknown",
        ] {
            assert_eq!(
                Zone::named(name),
                Err(ZoneError(name.to_owned())),
                "the zone {name:?}"
            );
        }
        let utc = Zone::named("UTC").expect("UTC is a zone");
        assert_eq!(utc, Zone::utc());
        assert_eq!(utc.name(), "UTC");
        assert_eq!(zone("Europe/Vienna").name(), "Europe/Vienna");
        assert_eq!(
            ZoneError("Mars/Olympus".to_owned()).to_string(),
            "\"Mars/Olympus\" is no zone that this build reads"
        );
    }
}
