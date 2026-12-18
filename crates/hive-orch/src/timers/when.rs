//! When a job that comes again is due next: after a length of time, or at a time of day in a zone.
//!
//! A rule gives an instant, and the timer it sets holds that instant. A time of day is read in the
//! zone of the installation, which the person sets, and never in the zone of the system: the
//! names of zones and their rules come from the database of zones that the build carries, the one
//! that the days of the cost read (`hive_store::projections::cost::day::Zone`), so a test holds
//! that both take the same names. A time of day that a change to summer time skips falls on the
//! first instant after the gap, and a time of day that a change back repeats falls on its first
//! instant alone, so a job of each day runs once on each day.
//!
//! The rules of a schedule that a person writes, with its calendar and its catch-up, are of block
//! B47, which gives its own [`Rule`].

use hive_core::time::{Duration, Timestamp};
use jiff::tz::AmbiguousOffset;

/// A rule of when a job that comes again is due.
pub trait Rule {
    /// The first instant after `after` at which the job is due, or `None` where there is none
    /// before the last instant there is.
    fn next_after(&self, after: Timestamp) -> Option<Timestamp>;

    /// Whether a timer not yet due at `now`, due at `due`, still keeps the rule: it does unless
    /// the rule now has an earlier time, as after the clock of the system was moved back, or the
    /// zone or the rule was changed.
    fn keeps(&self, due: Timestamp, now: Timestamp) -> bool {
        self.next_after(now).is_none_or(|next| next >= due)
    }
}

/// The rules of Hive's own jobs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum When {
    /// A length of time after the last firing.
    Every(Duration),
    /// A time of day in a zone.
    Daily(Daily),
}

impl Rule for When {
    fn next_after(&self, after: Timestamp) -> Option<Timestamp> {
        match self {
            Self::Every(length) => after.checked_add(*length),
            Self::Daily(daily) => daily.next_after(after),
        }
    }

    fn keeps(&self, due: Timestamp, now: Timestamp) -> bool {
        match self {
            // A timer of a length of time waits no longer than the length from now.
            Self::Every(length) => now.checked_add(*length).is_none_or(|last| due <= last),
            // A timer of a time of day is at the next such time from now, and nowhere else.
            Self::Daily(daily) => daily.next_after(now) == Some(due),
        }
    }
}

/// A time of day in a zone.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Daily {
    /// The hour, 0 to 23.
    pub hour: u8,
    /// The minute, 0 to 59.
    pub minute: u8,
    /// The zone.
    pub zone: JobZone,
}

impl Daily {
    /// The first instant after `after` that the clocks of the zone show at the time of day, or
    /// `None` where the hour or the minute is out of its range or the instant is past the last.
    pub fn next_after(&self, after: Timestamp) -> Option<Timestamp> {
        let instant = jiff::Timestamp::from_millisecond(after.unix_millis()).ok()?;
        let time = jiff::civil::Time::new(
            i8::try_from(self.hour).ok()?,
            i8::try_from(self.minute).ok()?,
            0,
            0,
        )
        .ok()?;
        let mut date = instant.to_zoned_datetime(self.zone.zone.clone()).date();
        // The day of `after` and the day after it hold the next time between them; a third day
        // stands for a zone that skips a whole day.
        for _ in 0..3 {
            let at = self.instant(date.to_datetime(time))?;
            let at = Timestamp::from_unix_millis(at.as_millisecond()).ok()?;
            if at > after {
                return Some(at);
            }
            date = date.tomorrow().ok()?;
        }
        None
    }

    /// The instant of a time of a day in the zone: the first instant after the gap where a
    /// change to summer time skips it, and its first instant where a change back repeats it.
    fn instant(&self, civil: jiff::civil::DateTime) -> Option<jiff::Timestamp> {
        let zone = &self.zone.zone;
        let ambiguous = zone.to_ambiguous_timestamp(civil);
        match ambiguous.offset() {
            AmbiguousOffset::Gap { .. } => {
                // The reading by the offset after the gap is an instant before it, and the first
                // change of the zone after that instant is the end of the gap.
                let before = ambiguous.earlier().ok()?;
                zone.following(before)
                    .next()
                    .map(|change| change.timestamp())
            }
            AmbiguousOffset::Unambiguous { .. } | AmbiguousOffset::Fold { .. } => {
                ambiguous.earlier().ok()
            }
        }
    }
}

/// A zone of the database that the build carries.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct JobZone {
    name: String,
    zone: jiff::tz::TimeZone,
}

/// A name that is no zone of the database.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoZone(pub String);

impl JobZone {
    /// The zone of no offset, `UTC`.
    pub fn utc() -> Self {
        Self {
            name: "UTC".to_owned(),
            zone: jiff::tz::TimeZone::UTC,
        }
    }

    /// The zone of a name of the database, which reads the name in any case and spells it as
    /// the database does, as the days of the cost read it. A name that the database does not
    /// hold is refused on every system, such as `localtime`.
    pub fn named(name: &str) -> Result<Self, NoZone> {
        if name == "UTC" {
            return Ok(Self::utc());
        }
        let zone = bundled()
            .get(name)
            .ok()
            .filter(|zone| !zone.is_unknown())
            .ok_or_else(|| NoZone(name.to_owned()))?;
        let name = zone.iana_name().unwrap_or(name).to_owned();
        Ok(Self { name, zone })
    }

    /// The name of the zone.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// The database of zones that the build carries, made once and kept. It reads neither the
/// environment nor a file of the system, as the days of the cost do.
fn bundled() -> &'static jiff::tz::TimeZoneDatabase {
    static DATABASE: std::sync::OnceLock<jiff::tz::TimeZoneDatabase> = std::sync::OnceLock::new();
    DATABASE.get_or_init(jiff::tz::TimeZoneDatabase::bundled)
}

#[cfg(test)]
mod tests;
