//! The zone of the installation: which day is today, and the time in the head.
//!
//! The zone is the one that the installation names (`Installation::zone`), never the zone of the
//! system, which clippy refuses (`jiff::tz::TimeZone::system`). B16 reads it with `jiff` from the
//! database of zones that `jiff` bundles (`jiff::tz::TimeZoneDatabase::bundled`), and never from
//! the global one, which reads the environment and the files of the system. So a node without a
//! database of zones, as Windows, reads a zone alike, and a test names its zone.

use hive_api::contract::query::Day;
use hive_core::time::Timestamp;
use jiff::tz::{TimeZone, TimeZoneDatabase};

/// A minute, in milliseconds.
pub const MINUTE_MS: i64 = 60_000;

/// The zone of the installation, read once from its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Zone {
    name: String,
    zone: TimeZone,
}

/// A name that is no zone of the database: the cockpit then writes times in UTC and says so in
/// its head.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownZone(pub String);

impl Zone {
    /// UTC, the zone of the head until the installation has answered, and of every golden log.
    pub fn utc() -> Self {
        Self {
            name: "UTC".to_owned(),
            zone: TimeZone::UTC,
        }
    }

    /// The zone of this name, as the bundled database of zones knows it.
    pub fn named(name: &str) -> Result<Self, UnknownZone> {
        match TimeZoneDatabase::bundled().get(name) {
            Ok(zone) => Ok(Self {
                name: name.to_owned(),
                zone,
            }),
            Err(_) => Err(UnknownZone(name.to_owned())),
        }
    }

    /// The zone of this name, or UTC where it names no zone. The head of a page whose zone is not
    /// the one the installation names says so ([`crate::page::Head::zone`]).
    pub fn or_utc(name: &str) -> Self {
        Self::named(name).unwrap_or_else(|_| Self::utc())
    }

    /// The name of the zone, as the installation gave it.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The civil time of `at` in the zone.
    fn civil(&self, at: Timestamp) -> jiff::ZonedDateTime {
        let at = jiff::Timestamp::from_millisecond(at.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        at.to_zoned_datetime(self.zone.clone())
    }

    /// The day that holds `at` in the zone: the day of `cost.get?from=<day>&to=<day>`.
    pub fn day(&self, at: Timestamp) -> Day {
        let date = self.civil(at).date();
        let text = format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day());
        // Every time of a `Timestamp` lies in a year from 1970 to 9999 in every zone of the
        // database but for its first and its last hours, which a day of the API does not hold.
        text.parse().unwrap_or_else(|_| {
            "1970-01-01"
                .parse()
                .unwrap_or_else(|_| unreachable!("1970-01-01 is a day"))
        })
    }

    /// The first moment of the day that holds `at` in the zone: its midnight, or the first time of
    /// that day where the zone passes over midnight. The list of the runs that ended today asks
    /// for the runs that ended from it on (`runs.list?ended_since=`).
    pub fn start_of_day(&self, at: Timestamp) -> Timestamp {
        self.civil(at)
            .start_of_day()
            .ok()
            .and_then(|start| Timestamp::from_unix_millis(start.timestamp().as_millisecond()).ok())
            // Every day that a `Timestamp` holds starts within the range of `jiff`.
            .unwrap_or(at)
    }

    /// The day of the week, the day, the month and the time to the minute in the zone, as the head
    /// writes them: `Sun 6 Dec  10:00`.
    pub fn head(&self, at: Timestamp) -> String {
        const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
        const MONTHS: [&str; 12] = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let civil = self.civil(at);
        let weekday = usize::try_from(civil.weekday().to_monday_zero_offset()).unwrap_or(0);
        let month = usize::try_from(civil.month() - 1).unwrap_or(0);
        format!(
            "{} {} {}  {:02}:{:02}",
            WEEKDAYS[weekday % 7],
            civil.day(),
            MONTHS[month % 12],
            civil.hour(),
            civil.minute()
        )
    }

    /// The time of day of `at` in the zone, to the minute, as `reset at 12:00` writes it.
    pub fn clock(&self, at: Timestamp) -> String {
        let civil = self.civil(at);
        format!("{:02}:{:02}", civil.hour(), civil.minute())
    }
}

/// The first whole minute after `at`. Every zone of today is a whole number of minutes away from
/// UTC, so a minute of UTC is a minute in the zone.
pub fn next_minute(at: Timestamp) -> Timestamp {
    let next = (at.unix_millis().div_euclid(MINUTE_MS) + 1) * MINUTE_MS;
    Timestamp::from_unix_millis(next).unwrap_or(at)
}

/// When the clock of the node reaches the next whole minute of the time of a page, where the page
/// stands for `page` while the clock reads `now`. The time of a page is the time of the answers
/// and the time since they came, so the two move alike, and the head that the cockpit draws at that
/// time names the minute of the daemon's time that has just begun.
pub fn next_tick(page: Timestamp, now: Timestamp) -> Timestamp {
    next_minute(page)
        .since(page)
        .and_then(|wait| now.checked_add(wait))
        .unwrap_or(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hive_core::time::Duration;

    fn at(text: &str) -> Timestamp {
        text.parse().expect("a time of the test")
    }

    #[test]
    fn the_day_of_a_time_is_the_day_in_the_zone_of_the_installation() {
        let utc = Zone::utc();
        let vienna = Zone::named("Europe/Vienna").expect("a zone of the database");
        let auckland = Zone::named("Pacific/Auckland").expect("a zone of the database");
        let honolulu = Zone::named("Pacific/Honolulu").expect("a zone of the database");
        let late = at("2030-01-04T23:30:00.000Z");
        assert_eq!(utc.day(late).as_str(), "2030-01-04");
        assert_eq!(
            vienna.day(late).as_str(),
            "2030-01-05",
            "half past midnight in Vienna"
        );
        assert_eq!(
            auckland.day(at("2030-01-04T10:59:59.999Z")).as_str(),
            "2030-01-04"
        );
        assert_eq!(
            auckland.day(at("2030-01-04T11:00:00.000Z")).as_str(),
            "2030-01-05"
        );
        assert_eq!(
            honolulu.day(at("2030-01-04T09:59:00.000Z")).as_str(),
            "2030-01-03"
        );
        // Summer time: Vienna is two hours ahead of UTC in July.
        assert_eq!(
            vienna.day(at("2030-07-01T21:59:00.000Z")).as_str(),
            "2030-07-01"
        );
        assert_eq!(
            vienna.day(at("2030-07-01T22:00:00.000Z")).as_str(),
            "2030-07-02"
        );
        assert_eq!(vienna.name(), "Europe/Vienna");
    }

    /// The cases of the kind `start` of the table of the words of the web shell (B17's
    /// `ui/tests/shell/words.cases.json`): a day, a zone, and the start of that day in the zone,
    /// since which the runs that ended today are asked.
    const STARTS: [(&str, &str, &str); 10] = [
        ("2030-01-08", "UTC", "2030-01-08T00:00:00.000Z"),
        (
            "2030-01-08",
            "Pacific/Kiritimati",
            "2030-01-07T10:00:00.000Z",
        ),
        (
            "2030-01-08",
            "Pacific/Pago_Pago",
            "2030-01-08T11:00:00.000Z",
        ),
        ("2030-01-08", "Asia/Kathmandu", "2030-01-07T18:15:00.000Z"),
        (
            "2030-01-08",
            "Pacific/Marquesas",
            "2030-01-08T09:30:00.000Z",
        ),
        ("2030-01-08", "America/New_York", "2030-01-08T05:00:00.000Z"),
        ("2030-07-08", "America/New_York", "2030-07-08T04:00:00.000Z"),
        // The clock goes from midnight to one, so the day starts at one.
        ("2030-03-10", "America/Havana", "2030-03-10T05:00:00.000Z"),
        // The clock goes back an hour at midnight, and the day starts when midnight comes again.
        ("2030-04-07", "America/Santiago", "2030-04-07T04:00:00.000Z"),
        // A zone that is not known is read as UTC.
        ("2030-01-08", "Nowhere/Atlantis", "2030-01-08T00:00:00.000Z"),
    ];

    #[test]
    fn the_start_of_the_day_is_its_first_moment_in_the_zone_as_the_web_shell_says() {
        let before = |time: Timestamp| {
            Timestamp::from_unix_millis(time.unix_millis() - 1).expect("a time before")
        };
        for (day, name, start) in STARTS {
            let zone = Zone::or_utc(name);
            let start = at(start);
            assert_eq!(
                zone.day(start).as_str(),
                day,
                "{start} in {name} is of {day}"
            );
            assert_ne!(
                zone.day(before(start)).as_str(),
                day,
                "the moment before {start} in {name} is of the day before"
            );
            for hours in [0u64, 1, 6, 12, 23] {
                let within = start
                    .checked_add(Duration::from_millis(hours * 3_600_000).expect("hours"))
                    .expect("a time of the day");
                if zone.day(within).as_str() == day {
                    assert_eq!(
                        zone.start_of_day(within),
                        start,
                        "{within} in {name}: the day of {day} began at {start}"
                    );
                }
            }
        }
        // The last moment of a day began with it.
        let vienna = Zone::named("Europe/Vienna").expect("a zone of the database");
        assert_eq!(
            vienna.start_of_day(at("2030-01-04T22:59:59.999Z")),
            at("2030-01-03T23:00:00.000Z"),
            "the last moment of the 4th in Vienna"
        );
    }

    #[test]
    fn the_head_writes_the_weekday_and_the_minute() {
        let utc = Zone::utc();
        assert_eq!(utc.head(at("2030-01-04T10:00:59.999Z")), "Fri 4 Jan  10:00");
        assert_eq!(utc.head(at("2026-12-06T09:05:00.000Z")), "Sun 6 Dec  09:05");
        let vienna = Zone::named("Europe/Vienna").expect("a zone of the database");
        assert_eq!(
            vienna.head(at("2030-01-04T23:30:00.000Z")),
            "Sat 5 Jan  00:30"
        );
        let kolkata = Zone::named("Asia/Kolkata").expect("a zone of the database");
        assert_eq!(
            kolkata.head(at("2030-01-04T10:00:00.000Z")),
            "Fri 4 Jan  15:30"
        );
        assert_eq!(kolkata.clock(at("2030-01-04T10:00:59.999Z")), "15:30");
        assert_eq!(utc.clock(at("2030-01-04T09:05:00.000Z")), "09:05");
    }

    #[test]
    fn an_unknown_zone_is_utc_and_the_head_says_so() {
        assert_eq!(
            Zone::named("Mars/Base"),
            Err(UnknownZone("Mars/Base".to_owned()))
        );
        assert_eq!(Zone::or_utc("Mars/Base"), Zone::utc());
        let mut loaded = crate::page::sample::loaded();
        loaded.installation.zone = "Mars/Base".to_owned();
        let page = crate::page::Page::of(&loaded, loaded.at, &Zone::or_utc("Mars/Base"));
        assert_eq!(page.head.zone.as_deref(), Some("Mars/Base"));
        assert_eq!(page.head.time, "Fri 4 Jan  10:00");
        let view = crate::view::View::new();
        let shown = crate::draw::Shown {
            page: Some(&page),
            view: &view,
            trouble: None,
            outcome: None,
            extensions: &[],
        };
        let text = crate::draw::text(&shown, 120, 30);
        assert!(
            text.lines()
                .next()
                .is_some_and(|head| head.contains("no zone Mars/Base: times in UTC")),
            "{text}"
        );
    }

    #[test]
    fn the_tick_falls_at_the_next_whole_minute_of_the_page() {
        // A daemon half a minute behind the clock of the node.
        assert_eq!(
            next_tick(
                at("2030-01-04T10:00:00.000Z"),
                at("2030-01-04T10:00:30.000Z")
            ),
            at("2030-01-04T10:01:30.000Z")
        );
        assert_eq!(
            next_tick(
                at("2030-01-04T10:00:30.000Z"),
                at("2030-01-04T10:00:30.000Z")
            ),
            at("2030-01-04T10:01:00.000Z")
        );
        assert_eq!(
            next_tick(
                at("2030-01-04T10:01:00.000Z"),
                at("2030-01-04T10:01:30.000Z")
            ),
            at("2030-01-04T10:02:30.000Z"),
            "a page at a whole minute waits for the next"
        );
    }

    #[test]
    fn the_next_minute_is_the_first_whole_minute_after() {
        assert_eq!(
            next_minute(at("2030-01-04T10:00:00.000Z")),
            at("2030-01-04T10:01:00.000Z")
        );
        assert_eq!(
            next_minute(at("2030-01-04T10:00:59.999Z")),
            at("2030-01-04T10:01:00.000Z")
        );
    }
}
