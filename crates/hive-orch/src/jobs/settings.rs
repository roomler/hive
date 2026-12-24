//! The settings of the jobs: the file `jobs.toml` in the home of the installation, which the person
//! writes. A job that the file does not switch on is off, so a home without the file runs no job.
//! A file that does not read keeps every job off and says why; it never stops the daemon.
//!
//! A length of time is a whole number and its unit, `s`, `m` or `h`, such as `30s`, `5m` or `1h`.
//! A time of day is `HH:MM`, in the zone of the installation, `UTC` where the file names none.
//!
//! ```toml
//! zone = "Europe/Vienna"
//!
//! [limits]
//! on = true
//! every = "5m"
//!
//! [handoff]
//! on = true
//! idle = "4m"
//!
//! [cache]
//! on = true
//! keep_warm = false
//!
//! [retention]
//! on = false
//! at = "03:30"
//! keep_days = 30
//!
//! [proposals]
//! on = true
//! every = "168h"
//! ```

use core::fmt;

use hive_core::time::Duration;
use serde::Deserialize;

use crate::timers::when::{Daily, JobZone, NoZone};

/// The name of the file in the home.
pub const FILE: &str = "jobs.toml";

/// The settings of the jobs, as the file holds them.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// The zone of the installation, in which a time of day is read.
    #[serde(default)]
    pub zone: Option<String>,
    /// The job that reads the limits of the accounts.
    #[serde(default)]
    pub limits: Every,
    /// The job that watches the caches of the sessions.
    #[serde(default)]
    pub cache: Watch,
    /// The job that hands off an idle session.
    #[serde(default)]
    pub handoff: Idle,
    /// The job that rolls up old turns.
    #[serde(default)]
    pub retention: Retention,
    /// The job that runs a pass of the analysis after a run.
    #[serde(default)]
    pub analysis: Switch,
    /// The job that runs the pass of the optimizer.
    #[serde(default)]
    pub proposals: Every,
}

/// A job that comes again after a length of time.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Every {
    /// Whether it is on.
    #[serde(default)]
    pub on: bool,
    /// The length of time between two firings, where it is not the job's own.
    #[serde(default)]
    pub every: Option<String>,
}

/// The job that watches the caches.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Watch {
    /// Whether it is on.
    #[serde(default)]
    pub on: bool,
    /// Whether it may keep a cache warm.
    #[serde(default)]
    pub keep_warm: bool,
}

/// A job that fires after a session was idle for a length of time.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Idle {
    /// Whether it is on.
    #[serde(default)]
    pub on: bool,
    /// The length of time idle, where it is not the job's own.
    #[serde(default)]
    pub idle: Option<String>,
}

/// The job of retention.
#[derive(Clone, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retention {
    /// Whether it is on.
    #[serde(default)]
    pub on: bool,
    /// The time of day it runs at, `HH:MM`.
    #[serde(default)]
    pub at: Option<String>,
    /// How many days a turn is kept whole, one at the least.
    #[serde(default)]
    pub keep_days: Option<u32>,
}

/// A job that is on or off and has nothing else to set.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switch {
    /// Whether it is on.
    #[serde(default)]
    pub on: bool,
}

/// Why the file does not read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unread {
    /// It is no TOML of these settings.
    Text(String),
    /// Its zone is no zone of the database.
    Zone(NoZone),
    /// A time of day that is no `HH:MM`.
    Time(String),
    /// A length of time that is no whole number above 0 with its unit.
    Length(String),
    /// A number of days to keep that is no whole number above 0.
    Days(u32),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(error) => write!(f, "{FILE} does not read, and every job is off: {error}"),
            Self::Zone(NoZone(name)) => write!(
                f,
                "{FILE} names the zone {name:?}, which is no zone of the database, and every job is off"
            ),
            Self::Time(text) => write!(
                f,
                "{FILE} gives the time of day {text:?}, which is no HH:MM, and every job is off"
            ),
            Self::Length(text) => write!(
                f,
                "{FILE} gives the length of time {text:?}, which is no whole number above 0 with s, m or h, and every job is off"
            ),
            Self::Days(days) => write!(
                f,
                "{FILE} keeps the steps of a turn for {days} days, where a turn is kept a day at the least, and every job is off"
            ),
        }
    }
}

impl Settings {
    /// The settings of a text of the file, where every zone, time of day and length reads.
    pub fn read(text: &str) -> Result<Self, Unread> {
        let settings: Self =
            toml::from_str(text).map_err(|error| Unread::Text(error.message().to_owned()))?;
        settings.zone()?;
        let lengths = [
            &settings.limits.every,
            &settings.handoff.idle,
            &settings.proposals.every,
        ];
        for length in lengths.into_iter().flatten() {
            self::length(length)?;
        }
        if let Some(at) = &settings.retention.at {
            time_of_day(at)?;
        }
        if settings.retention.keep_days == Some(0) {
            return Err(Unread::Days(0));
        }
        Ok(settings)
    }

    /// The settings of a home: none where it has no file, and the settings that keep every job
    /// off, with why, where its file does not read.
    pub fn of_home(text: Option<&str>) -> (Self, Option<Unread>) {
        match text.map(Self::read) {
            None => (Self::default(), None),
            Some(Ok(settings)) => (settings, None),
            Some(Err(unread)) => (Self::default(), Some(unread)),
        }
    }

    /// The zone of the installation, `UTC` where the file names none.
    pub fn zone(&self) -> Result<JobZone, Unread> {
        JobZone::named(self.zone.as_deref().unwrap_or("UTC")).map_err(Unread::Zone)
    }

    /// A time of day in the zone of the installation, or the given one where the file gives none.
    pub fn daily(&self, at: Option<&str>, otherwise: (u8, u8)) -> Result<Daily, Unread> {
        let (hour, minute) = match at {
            Some(text) => time_of_day(text)?,
            None => otherwise,
        };
        Ok(Daily {
            hour,
            minute,
            zone: self.zone()?,
        })
    }
}

/// A length of time with its unit, or the given one where the file gives none.
pub fn length_or(text: Option<&str>, otherwise: Duration) -> Result<Duration, Unread> {
    text.map_or(Ok(otherwise), length)
}

/// A length of time: a whole number above 0 and its unit, `s`, `m` or `h`.
pub fn length(text: &str) -> Result<Duration, Unread> {
    let wrong = || Unread::Length(text.to_owned());
    let split = text.len().checked_sub(1).ok_or_else(wrong)?;
    let (number, unit) = text.split_at_checked(split).ok_or_else(wrong)?;
    let unit_ms: u64 = match unit {
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        _ => return Err(wrong()),
    };
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err(wrong());
    }
    let count: u64 = number.parse().map_err(|_| wrong())?;
    if count == 0 {
        return Err(wrong());
    }
    let millis = count.checked_mul(unit_ms).ok_or_else(wrong)?;
    Duration::from_millis(millis).map_err(|_| wrong())
}

/// A time of day, `HH:MM`.
fn time_of_day(text: &str) -> Result<(u8, u8), Unread> {
    let wrong = || Unread::Time(text.to_owned());
    let bytes = text.as_bytes();
    let fits = bytes.len() == 5
        && bytes[2] == b':'
        && [0, 1, 3, 4].iter().all(|at| bytes[*at].is_ascii_digit());
    if !fits {
        return Err(wrong());
    }
    let hour: u8 = text[..2].parse().map_err(|_| wrong())?;
    let minute: u8 = text[3..].parse().map_err(|_| wrong())?;
    if hour > 23 || minute > 59 {
        return Err(wrong());
    }
    Ok((hour, minute))
}
