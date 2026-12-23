//! How often no rule answered an ask in time, by the day.
//!
//! A busy daemon has no time left to ask, and a rule may give no answer in time (`ruled.rs`, The
//! time of an answer). At a point that a rule closes the call is then refused, by the daemon or by
//! its shim, but for the end of a turn or of a sub-agent that comes after a refused one, which goes
//! on. At any other point what passes goes on, and the log holds no decision of it. The hub counts
//! both, each by itself, so that a person sees that rules are passed over, and that calls are
//! refused which no rule judged. An ask at a point where no rule stands would have asked nobody,
//! and is not counted.
//!
//! The count is kept in one small file of the home beside the table of the rules, `rules/late.json`:
//! `{"version":1,"days":{"2030-01-02":{"tool.before_call":{"passed":17,"refused":2}}}}`, by the day
//! of UTC and the stored name of the point, for the last [`DAYS`] days. It holds nothing of what
//! passed.
//!
//! The hub counts in memory alone ([`Late::count`]), as the answer of a hook waits for no file.
//! [`Late::write`] adds what was counted since to the file, never under the lock of the hub: on the
//! tick of the ends, which comes about once a minute, and at the stop of the daemon. Where nothing
//! was counted it touches no file. So a daemon that the system ends at once loses what it counted
//! since the last tick, and the count is a guard and no account. A file that holds no count of this
//! form is said and begun anew.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::time::Timestamp;
use hive_rules::contract::Point;
use hive_rules::points;
use serde::{Deserialize, Serialize};

use crate::daemon::home::{make_own_folder, read_own, write_own};
use crate::rules::table::FOLDER;

/// The name of the file in the folder of the interceptor.
pub const FILE: &str = "late.json";

/// The days that the file names: today and the six before it.
pub const DAYS: i64 = 7;

/// The version of the form of the file.
const VERSION: u32 = 1;

/// The most bytes of the file: more than [`DAYS`] days of every point need.
const MOST: usize = 16 * 1024;

const DAY_MS: i64 = 86_400_000;

/// What became of what passed a point where no rule answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    /// It went on.
    On,
    /// It was refused, by the daemon or by its shim, since a rule closes the point.
    Refused,
}

/// The asks at one point that no rule answered.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub struct Asks {
    /// Those after which what passed went on.
    pub passed: u64,
    /// Those after which it was refused.
    pub refused: u64,
}

impl Asks {
    /// Adds `more` to them.
    pub fn add(&mut self, more: Self) {
        self.passed = self.passed.saturating_add(more.passed);
        self.refused = self.refused.saturating_add(more.refused);
    }
}

/// The count by the day, `2030-01-02`, and by the stored name of the point.
pub type Days = BTreeMap<String, BTreeMap<String, Asks>>;

/// The file.
#[derive(Serialize, Deserialize)]
struct Kept {
    version: u32,
    days: Days,
}

/// The path of the file in a home.
pub fn path(home: &Path) -> PathBuf {
    home.join(FOLDER).join(FILE)
}

/// The day of `at` in UTC, as the file names it.
pub fn day(at: Timestamp) -> String {
    at.to_string().chars().take("2030-01-02".len()).collect()
}

/// The first of the [`DAYS`] days that end with the day of `now`.
pub fn first_day(now: Timestamp) -> String {
    day(Timestamp::from_unix_millis(now.unix_millis() - (DAYS - 1) * DAY_MS).unwrap_or(now))
}

/// The count that the home holds, and none where it holds no file.
///
/// # Errors
///
/// Where the file does not read, or is none of this form.
pub fn read(home: &Path) -> io::Result<Days> {
    let text = match read_own(&path(home), MOST) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Days::new()),
        Err(error) => return Err(error),
    };
    let of_no_form = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
    let kept: Kept = serde_json::from_slice(&text).map_err(|why| of_no_form(why.to_string()))?;
    if kept.version != VERSION {
        return Err(of_no_form("the file is of another version".to_owned()));
    }
    Ok(kept.days)
}

/// Whether `why`, for which [`read`] gave no count, is of what stands there, which reads no better
/// the next time, and not of the system, which may let it be read then.
fn is_no_count(why: &io::Error) -> bool {
    why.kind() == io::ErrorKind::InvalidData
}

/// Adds `more` to `days`.
fn add(days: &mut Days, more: Days) {
    for (day, points) in more {
        let held = days.entry(day).or_default();
        for (point, asks) in points {
            held.entry(point).or_default().add(asks);
        }
    }
}

/// The guard of a lock that a panic under it left poisoned as of one that was let go.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The count of a daemon, which the hub adds to and the tick and the stop write.
#[derive(Default, Debug)]
pub struct Late {
    /// What was counted since the last write. It is held for no longer than an addition.
    counted: Mutex<Days>,
    /// Held across a write, so that the stop waits for the write of a tick, and each write adds to
    /// the file of the one before it.
    writes: Mutex<()>,
}

impl Late {
    /// Counts one ask at `point` at `now`, after which what passed `went` on or was refused.
    pub fn count(&self, point: Point, went: Went, now: Timestamp) {
        let one = match went {
            Went::On => Asks {
                passed: 1,
                refused: 0,
            },
            Went::Refused => Asks {
                passed: 0,
                refused: 1,
            },
        };
        lock(&self.counted)
            .entry(day(now))
            .or_default()
            .entry(points::name(point).to_owned())
            .or_default()
            .add(one);
    }

    /// Holds each write up until what it gives is dropped, as a slow disk does.
    #[cfg(test)]
    pub fn hold_writes(&self) -> MutexGuard<'_, ()> {
        lock(&self.writes)
    }

    /// Whether an ask was counted that no write took.
    #[cfg(test)]
    pub fn waits(&self) -> bool {
        !lock(&self.counted).is_empty()
    }

    /// Adds what was counted since the last write to the file of the home `home` at `now`. It gives
    /// the lines to say: that the file held no count, and that it was not written, where the count
    /// waits for the next write.
    pub fn write(&self, home: &Path, now: Timestamp) -> Vec<String> {
        let _one_at_a_time = lock(&self.writes);
        let counted = std::mem::take(&mut *lock(&self.counted));
        let mut said = Vec::new();
        if counted.is_empty() {
            return said;
        }
        if let Err(why) = written(home, now, &counted, &mut said) {
            said.push(format!(
                "hive daemon: the count of the asks that no rule answered was not written: {why}"
            ));
            let first = first_day(now);
            let mut waits = lock(&self.counted);
            add(&mut waits, counted);
            waits.retain(|day, _| *day >= first);
        }
        said
    }
}

/// Writes the file of `home` with `counted` added to it, and without the days before the last week.
fn written(home: &Path, now: Timestamp, counted: &Days, said: &mut Vec<String>) -> io::Result<()> {
    let mut days = match read(home) {
        Ok(days) => days,
        Err(why) if is_no_count(&why) => {
            said.push(format!(
                "hive daemon: the count of the asks that no rule answered does not read and begins anew: {why}"
            ));
            Days::new()
        }
        Err(why) => return Err(why),
    };
    add(&mut days, counted.clone());
    let first = first_day(now);
    days.retain(|day, _| *day >= first);
    let kept = Kept {
        version: VERSION,
        days,
    };
    make_own_folder(&home.join(FOLDER))?;
    write_own(&path(home), &serde_json::to_vec(&kept)?)
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// The time `ms` after the start of the day 2030-01-02.
    fn at(ms: i64) -> Timestamp {
        let start: Timestamp = "2030-01-02T00:00:00.000Z".parse().expect("a time");
        Timestamp::from_unix_millis(start.unix_millis() + ms).expect("a time")
    }

    const CALL: Point = Point::ToolAboutToRun;

    /// The asks of `day` at the point of a call in the file of `home`, those that went on and those
    /// that were refused.
    fn held(home: &Home, day: &str) -> Option<(u64, u64)> {
        let days = read(home.folder()).expect("the file reads");
        let asks = days.get(day)?.get(points::name(CALL))?;
        Some((asks.passed, asks.refused))
    }

    /// Nothing is written but by a write, which adds what was counted since the last one to the
    /// file, also to that of a daemon before it. A write with nothing to add leaves the home as it is.
    #[test]
    fn asks_are_counted_in_memory_and_added_to_the_file_by_a_write() {
        let home = Home::new("late-counted").expect("a home of the test");
        let late = Late::default();
        assert!(!late.waits());
        assert_eq!(late.write(home.folder(), at(0)), Vec::<String>::new());
        assert!(!home.folder().join(FOLDER).exists(), "nothing was counted");
        late.count(CALL, Went::On, at(0));
        late.count(CALL, Went::On, at(1));
        late.count(CALL, Went::Refused, at(2));
        assert!(late.waits());
        assert!(
            !home.folder().join(FOLDER).exists(),
            "a count writes nothing"
        );
        assert_eq!(late.write(home.folder(), at(3)), Vec::<String>::new());
        assert!(!late.waits());
        assert_eq!(held(&home, "2030-01-02"), Some((2, 1)));
        std::fs::remove_file(path(home.folder())).expect("the file goes");
        late.write(home.folder(), at(4));
        assert!(!path(home.folder()).exists(), "nothing came since");

        late.count(CALL, Went::On, at(5));
        late.write(home.folder(), at(5));
        let again = Late::default();
        again.count(CALL, Went::On, at(6));
        again.count(Point::AgentSaysDone, Went::Refused, at(DAY_MS));
        again.write(home.folder(), at(DAY_MS));
        let days = read(home.folder()).expect("the file reads");
        assert_eq!(
            serde_json::to_string(&days).expect("a text"),
            r#"{"2030-01-02":{"tool.before_call":{"passed":2,"refused":0}},"2030-01-03":{"agent.says_done":{"passed":0,"refused":1}}}"#
        );
    }

    /// The file names the last seven days alone.
    #[test]
    fn the_days_before_the_last_week_are_let_go() {
        let home = Home::new("late-week").expect("a home of the test");
        let late = Late::default();
        for days in 0..=DAYS {
            late.count(CALL, Went::On, at(days * DAY_MS));
        }
        late.write(home.folder(), at((DAYS - 1) * DAY_MS));
        assert_eq!(held(&home, "2030-01-02"), Some((1, 0)), "the seventh day");
        late.count(CALL, Went::On, at(DAYS * DAY_MS));
        late.write(home.folder(), at(DAYS * DAY_MS));
        assert_eq!(held(&home, "2030-01-02"), None, "the eighth day");
        assert_eq!(held(&home, "2030-01-03"), Some((1, 0)));
    }

    /// A file that holds no count of this form is said, once, and begun anew.
    #[test]
    fn a_file_that_holds_no_count_is_said_and_begun_anew() {
        let large = " ".repeat(MOST + 1);
        for text in ["", "no json", r#"{"version":2,"days":{}}"#, &large] {
            let home = Home::new("late-broken").expect("a home of the test");
            make_own_folder(&home.folder().join(FOLDER)).expect("the folder is made");
            write_own(&path(home.folder()), text.as_bytes()).expect("the file is written");
            assert!(read(home.folder()).is_err());
            let late = Late::default();
            late.count(CALL, Went::On, at(0));
            let said = late.write(home.folder(), at(0));
            assert!(
                matches!(&said[..], [one] if one.contains("begins anew")),
                "{said:?}"
            );
            late.count(CALL, Went::On, at(1));
            assert_eq!(late.write(home.folder(), at(1)), Vec::<String>::new());
            assert_eq!(held(&home, "2030-01-02"), Some((2, 0)));
        }
    }

    /// Where the home does not take the file it is said, and the next write holds what was counted,
    /// but for the days before the last week.
    #[test]
    fn a_count_that_was_not_written_is_written_the_next_time() {
        let home = Home::new("late-unwritten").expect("a home of the test");
        let folder = home.folder().join(FOLDER);
        std::fs::write(&folder, b"in the way").expect("a file stands in the way");
        let late = Late::default();
        late.count(CALL, Went::On, at(-DAYS * DAY_MS));
        late.count(CALL, Went::On, at(0));
        let said = late.write(home.folder(), at(0));
        assert!(
            matches!(&said[..], [one] if one.contains("was not written")),
            "{said:?}"
        );
        assert!(late.waits());
        assert_eq!(lock(&late.counted).len(), 1, "the old day is let go");
        late.count(CALL, Went::Refused, at(1));
        std::fs::remove_file(&folder).expect("the file goes");
        assert_eq!(late.write(home.folder(), at(2)), Vec::<String>::new());
        assert_eq!(held(&home, "2030-01-02"), Some((1, 1)));
    }

    /// A file that the system does not let the daemon read now is no file without a count, which
    /// would begin anew.
    #[test]
    fn only_what_stands_in_the_file_begins_the_count_anew() {
        assert!(is_no_count(
            &crate::daemon::home::NotOwn::TooLarge(MOST).into()
        ));
        assert!(is_no_count(&io::ErrorKind::InvalidData.into()));
        for kind in [
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::Interrupted,
            io::ErrorKind::NotADirectory,
        ] {
            assert!(!is_no_count(&kind.into()), "{kind:?}");
        }
    }
}
