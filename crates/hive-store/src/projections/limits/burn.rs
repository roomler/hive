//! The burn rate of a window, and when it would be used up.
//!
//! The rate is read from the samples of one source, the source of the latest reading, so that two
//! sources that round a share apart make no rate between them, and of the period of the latest
//! ([`latest_period`]), by the one walk of the periods ([`periods`]) that the shares of a
//! window read as well. The rules, each held here and nowhere else, so that the mutation lane
//! (B23) holds every one of them:
//!
//! - **One period.** A sample that names no reset time is of the period of the sample before it,
//!   and the reset in force at it is the one that the last sample before it in its period named.
//!   Two samples of the source in turn are of one period where they name one reset time, or where
//!   the reset in force at the earlier had not come at the time of the later, or where no reset is
//!   in force at the earlier at all. So a reset time that moves before it has come starts no
//!   period ([`periods`]).
//! - **Recent readings.** There is a rate only where the latest reading is at most [`SPAN_MS`] old
//!   at the time of the answer: a rate of readings hours old is no current rate.
//! - **The samples of a rate** are those of the period of the latest that lie in the hour before
//!   it, the reading an hour before the latest among them. Where the earliest of them is
//!   [`LEAST_MS`] or more before the latest, the rate is what was used between the two, per hour:
//!   rounded down, nothing where the share fell, and at most the whole window. With fewer of them
//!   there is no rate, as the API says of `burn_per_hour`.
//! - **A time ahead.** The window would be used up at the time of the latest reading plus the share
//!   left at that rate, rounded up to the millisecond. That time is given only where it is not
//!   before the time of the answer and comes before the reset, and never where the rate is nothing.
//! - **A fact.** A window whose latest reading reads the whole is used up, whatever the rate and
//!   however old the reading: it was used up at the first of the readings of its period that read
//!   it whole without a break up to the latest.
//! - **Past the reset** in force at the latest there is neither a rate nor a time, and the share
//!   used now is nothing ([`used_now`]), also where the latest names no reset of its own.
//! - **Past one length.** A window whose length is known counts as reset once the time of the
//!   answer is more than one length after the latest reading, whatever its source says or leaves
//!   unsaid: a period lasts at most one length, so its reset has come by then ([`reset_by`]). The
//!   rate already has none by then, as its latest reading is no longer recent.
//!
//! This is a pure core of the nightly mutation lane (B23).

use hive_core::account::Share;
use hive_core::time::{Duration, Timestamp};

/// The span of readings that a rate reads, in milliseconds: the hour before the latest. The latest
/// reading is recent for as long as it is at most this old.
pub const SPAN_MS: u64 = 3_600_000;

/// The least time between the earliest and the latest reading that gives a rate, in milliseconds.
pub const LEAST_MS: u64 = 600_000;

/// The milliseconds of an hour, the time of a rate.
const HOUR_MS: u128 = 3_600_000;

/// One sample of a window: its time, its share used and its reset time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Sample {
    /// When it was read.
    pub at: Timestamp,
    /// The share used.
    pub used: Share,
    /// When the window resets, where the source said.
    pub resets_at: Option<Timestamp>,
}

/// Where a sample stands among the samples of its source.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Standing {
    /// Whether it is the first of its period.
    pub first: bool,
    /// The reset in force at it: the one that it names, or where it names none, the one in force
    /// at the sample before it in its period.
    pub in_force: Option<Timestamp>,
    /// The reset in force at the sample before it, none for the first sample of the source.
    pub before: Option<Timestamp>,
}

/// Whether a sample is of the period of the sample before it, at which a reset is in force: where
/// it names no reset time, where it names the reset in force, where that reset had not come at its
/// time, or where no reset is in force at the one before at all.
fn same_period(in_force: Option<Timestamp>, later: &Sample) -> bool {
    later.resets_at.is_none()
        || later.resets_at == in_force
        || in_force.is_none_or(|reset| later.at < reset)
}

/// The walk of the periods of the samples of one source, in the order of their time: where each
/// stands. A sample is the first of a period where no sample of its source is before it, or where
/// it names a reset time other than the one in force at the sample before it, and that reset had
/// come by its own time. The shares of a window ([`super::share`]) and the burn rate read
/// this one walk, so the two cannot differ on where a period ends, nor on the reset in force.
pub fn periods(samples: &[Sample]) -> Vec<Standing> {
    let mut walked: Vec<Standing> = Vec::with_capacity(samples.len());
    for sample in samples {
        let standing = match walked.last() {
            Some(last) if same_period(last.in_force, sample) => Standing {
                first: false,
                in_force: sample.resets_at.or(last.in_force),
                before: last.in_force,
            },
            last => Standing {
                first: true,
                in_force: sample.resets_at,
                before: last.and_then(|last| last.in_force),
            },
        };
        walked.push(standing);
    }
    walked
}

/// The samples of the period of the latest, of the samples of one source in the order of their
/// time: the latest and the samples before it, back to the first of its period; and the reset in
/// force at the latest.
pub fn latest_period(samples: &[Sample]) -> (&[Sample], Option<Timestamp>) {
    let walked = periods(samples);
    let first = walked
        .iter()
        .rposition(|standing| standing.first)
        .unwrap_or(0);
    let in_force = walked.last().and_then(|standing| standing.in_force);
    (&samples[first..], in_force)
}

/// Whether a window counts as reset at the time `now`: the reset in force at the latest reading has
/// come, or the window has a known `length` and `now` is more than one length after the latest.
fn reset_by(
    in_force: Option<Timestamp>,
    latest: &Sample,
    length: Option<Duration>,
    now: Timestamp,
) -> bool {
    in_force.is_some_and(|reset| reset <= now)
        || length.is_some_and(|length| {
            now.since(latest.at)
                .is_some_and(|age| age.as_millis() > length.as_millis())
        })
}

/// The share of a window used now, from the samples of one source, the latest last, at the time of
/// the answer `now`, of a window of the `length` given where it is known: the share of the latest,
/// and nothing once the window counts as reset ([`reset_by`]). A reading by itself counts as fresh
/// only after the reset that it names (`hive_core::account::Limit::used_at`); the walk carries the
/// reset in force to a reading that names none.
pub fn used_now(samples: &[Sample], length: Option<Duration>, now: Timestamp) -> Option<Share> {
    let (period, in_force) = latest_period(samples);
    let latest = period.last()?;
    Some(if reset_by(in_force, latest, length, now) {
        Share::ZERO
    } else {
        latest.used
    })
}

/// The rate of a window per hour from the samples of one source, the latest last, at the time of
/// the answer `now`.
pub fn per_hour(samples: &[Sample], now: Timestamp) -> Option<Share> {
    let (period, in_force) = latest_period(samples);
    let latest = period.last()?;
    let recent = now
        .since(latest.at)
        .is_none_or(|age| age.as_millis() <= SPAN_MS);
    if in_force.is_some_and(|reset| reset <= now) || !recent {
        return None;
    }
    let earliest = period
        .iter()
        .filter(|sample| {
            latest
                .at
                .since(sample.at)
                .is_some_and(|before| before.as_millis() <= SPAN_MS)
        })
        .min_by_key(|sample| sample.at)?;
    let elapsed = latest.at.since(earliest.at)?.as_millis();
    if elapsed < LEAST_MS {
        return None;
    }
    let rise = latest.used.parts().saturating_sub(earliest.used.parts());
    let rate = u128::from(rise) * HOUR_MS / u128::from(elapsed);
    let whole = Share::WHOLE.parts();
    Share::per_million(u32::try_from(rate).map_or(whole, |rate| rate.min(whole))).ok()
}

/// When a window was or would be used up, from the samples of one source, the latest last, at a
/// rate, of a window of the `length` given where it is known, at the time of the answer `now`: the
/// time at which a window read whole was used up, or a time ahead at that rate; none once the
/// window counts as reset ([`reset_by`]).
pub fn used_up_at(
    samples: &[Sample],
    rate: Option<Share>,
    length: Option<Duration>,
    now: Timestamp,
) -> Option<Timestamp> {
    let (period, in_force) = latest_period(samples);
    let latest = period.last()?;
    if reset_by(in_force, latest, length, now) {
        return None;
    }
    if latest.used == Share::WHOLE {
        return period
            .iter()
            .rev()
            .take_while(|sample| sample.used == Share::WHOLE)
            .last()
            .map(|sample| sample.at);
    }
    let rate = u128::from(rate?.parts());
    if rate == 0 {
        return None;
    }
    let left = u128::from(Share::WHOLE.parts().saturating_sub(latest.used.parts()));
    let millis = u64::try_from((left * HOUR_MS).div_ceil(rate)).ok()?;
    let at = latest.at.checked_add(Duration::from_millis(millis).ok()?)?;
    let before_reset = in_force.is_none_or(|reset| at < reset);
    (at >= now && before_reset).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A time a number of milliseconds after a fixed start.
    fn at(millis: u64) -> Timestamp {
        let start: Timestamp = "2026-12-07T10:00:00.000Z".parse().expect("a time");
        start
            .checked_add(Duration::from_millis(millis).expect("a duration"))
            .expect("a time")
    }

    fn share(parts: u32) -> Share {
        Share::per_million(parts).expect("a share")
    }

    fn sample(millis: u64, used: u32, reset: u64) -> Sample {
        Sample {
            at: at(millis),
            used: share(used),
            resets_at: Some(at(reset)),
        }
    }

    /// When a window was or would be used up from one sample, at a rate, at the time of the sample.
    fn up(latest: &Sample, rate: Option<Share>) -> Option<Timestamp> {
        used_up_at(core::slice::from_ref(latest), rate, None, latest.at)
    }

    const MINUTE: u64 = 60_000;
    const HOUR: u64 = 3_600_000;

    #[test]
    fn two_samples_ten_minutes_apart_give_a_rate_and_nine_minutes_do_not() {
        let reset = 5 * HOUR;
        // Five hundredths of the window in ten minutes are three tenths an hour.
        let ten = [
            sample(0, 100_000, reset),
            sample(10 * MINUTE, 150_000, reset),
        ];
        assert_eq!(per_hour(&ten, at(10 * MINUTE)), Some(share(300_000)));
        let nine = [
            sample(0, 100_000, reset),
            sample(9 * MINUTE, 150_000, reset),
        ];
        assert_eq!(per_hour(&nine, at(9 * MINUTE)), None);
        let short = [
            sample(0, 100_000, reset),
            sample(10 * MINUTE - 1, 150_000, reset),
        ];
        assert_eq!(per_hour(&short, at(10 * MINUTE)), None);
        // One sample gives no rate, and none gives none.
        assert_eq!(per_hour(&ten[1..], at(10 * MINUTE)), None);
        assert_eq!(per_hour(&[], at(0)), None);
        // The rate is rounded down: seven parts in a millisecond past ten minutes are 41.99993 an
        // hour.
        let odd = [
            sample(0, 100_000, reset),
            sample(10 * MINUTE + 1, 100_007, reset),
        ];
        assert_eq!(per_hour(&odd, at(10 * MINUTE + 1)), Some(share(41)));
        // A rise faster than the whole window an hour is held to the whole window.
        let fast = [sample(0, 0, reset), sample(10 * MINUTE, 1_000_000, reset)];
        assert_eq!(per_hour(&fast, at(10 * MINUTE)), Some(Share::WHOLE));
        // The time it is used up is rounded up: one part left at seven an hour is 514,285.71
        // milliseconds away.
        let latest = sample(HOUR, 999_999, 5 * HOUR);
        assert_eq!(up(&latest, Some(share(7))), Some(at(HOUR + 514_286)));
        // Eighty-five hundredths left at three tenths an hour are two hours and fifty minutes.
        assert_eq!(up(&ten[1], Some(share(300_000))), Some(at(3 * HOUR)));
        // A window that is used up is used up at the time of its latest reading.
        let full = sample(HOUR, 1_000_000, 5 * HOUR);
        assert_eq!(up(&full, Some(share(1))), Some(at(HOUR)));
    }

    #[test]
    fn a_rate_is_of_readings_that_are_recent_at_the_time_of_the_answer() {
        let reset = 5 * HOUR;
        // Half the window at 10:00 and eight tenths at 10:30: sixty hundredths an hour.
        let read = [
            sample(0, 500_000, reset),
            sample(30 * MINUTE, 800_000, reset),
        ];
        let rate = |millis| per_hour(&read, at(millis));
        let sixty = Some(share(600_000));
        // Read at 10:40 there is a rate, and a time ahead: the fifth left at that rate, 10:50.
        assert_eq!(rate(40 * MINUTE), sixty);
        assert_eq!(
            used_up_at(&read, sixty, None, at(40 * MINUTE)),
            Some(at(50 * MINUTE))
        );
        // The forecast has passed with no reading since: the rate stands while its readings are
        // recent, and there is no time, since a time that has passed is no time ahead.
        assert_eq!(rate(HOUR), sixty);
        assert_eq!(used_up_at(&read, sixty, None, at(HOUR)), None);
        assert_eq!(
            used_up_at(&read, sixty, None, at(50 * MINUTE)),
            Some(at(50 * MINUTE)),
            "a time at the time of the answer is not before it"
        );
        assert_eq!(used_up_at(&read, sixty, None, at(50 * MINUTE + 1)), None);
        // A latest reading exactly an hour old gives a rate, and a millisecond older none.
        assert_eq!(rate(30 * MINUTE + SPAN_MS), sixty);
        assert_eq!(
            rate(30 * MINUTE + SPAN_MS + 1),
            None,
            "a rate of readings more than an hour old is no current rate: per_hour in crates/hive-store/src/projections/limits/burn.rs"
        );
        // Read at 13:00 there is neither a rate nor a time.
        assert_eq!(rate(3 * HOUR), None);
        assert_eq!(used_up_at(&read, rate(3 * HOUR), None, at(3 * HOUR)), None);
        // A reading after the time of the answer is recent.
        assert_eq!(rate(20 * MINUTE), sixty);
    }

    #[test]
    fn a_window_read_whole_is_used_up_at_the_first_reading_of_its_run() {
        let reset = 5 * HOUR;
        // Read whole at 10:00 and at 10:20: a rate of nothing, and used up since 10:00.
        let twice = [
            sample(0, 1_000_000, reset),
            sample(20 * MINUTE, 1_000_000, reset),
        ];
        let rate = per_hour(&twice, at(20 * MINUTE));
        assert_eq!(rate, Some(Share::ZERO));
        assert_eq!(
            used_up_at(&twice, rate, None, at(20 * MINUTE)),
            Some(at(0)),
            "a window read whole is used up, whatever the rate: used_up_at in crates/hive-store/src/projections/limits/burn.rs"
        );
        // That is a fact and no forecast: with no rate, and however old the reading.
        assert_eq!(used_up_at(&twice, None, None, at(4 * HOUR)), Some(at(0)));
        // Read at 99 % and then whole: used up at the second.
        let rose = [
            sample(0, 990_000, reset),
            sample(20 * MINUTE, 1_000_000, reset),
        ];
        let rate = per_hour(&rose, at(20 * MINUTE));
        assert_eq!(
            used_up_at(&rose, rate, None, at(20 * MINUTE)),
            Some(at(20 * MINUTE))
        );
        // Whole, then less, then whole again: the first reading of the last run.
        let again = [
            sample(0, 1_000_000, reset),
            sample(10 * MINUTE, 999_000, reset),
            sample(20 * MINUTE, 1_000_000, reset),
            sample(30 * MINUTE, 1_000_000, reset),
        ];
        assert_eq!(
            used_up_at(&again, None, None, at(30 * MINUTE)),
            Some(at(20 * MINUTE))
        );
        // A run of the period before is not of the latest's period.
        let periods = [
            sample(0, 1_000_000, HOUR),
            sample(2 * HOUR, 1_000_000, 6 * HOUR),
        ];
        assert_eq!(
            used_up_at(&periods, None, None, at(2 * HOUR)),
            Some(at(2 * HOUR))
        );
        // Past the reset there is no time.
        assert_eq!(used_up_at(&twice, None, None, at(reset)), None);
        assert_eq!(used_up_at(&twice, None, None, at(reset - 1)), Some(at(0)));
    }

    #[test]
    fn a_share_that_fell_gives_a_rate_of_nothing_and_no_time() {
        // The source states the same reset time, and the share fell: a reset that it did not state,
        // or a correction of the provider. The rise is nothing.
        let reset = 5 * HOUR;
        let fell = [
            sample(0, 600_000, reset),
            sample(20 * MINUTE, 100_000, reset),
        ];
        let rate = per_hour(&fell, at(20 * MINUTE));
        assert_eq!(rate, Some(Share::ZERO));
        assert_eq!(up(&fell[1], rate), None);
        // A share that stood still is a rate of nothing as well.
        let still = [
            sample(0, 600_000, reset),
            sample(20 * MINUTE, 600_000, reset),
        ];
        assert_eq!(per_hour(&still, at(20 * MINUTE)), Some(Share::ZERO));
        // No rate gives no time.
        assert_eq!(up(&fell[1], None), None);
    }

    #[test]
    fn a_time_past_the_reset_is_none() {
        // A slow rate, whose end lies past the reset: a tenth of the window an hour from half of
        // it is five hours away, and the window resets in two.
        let slow = sample(HOUR, 500_000, 3 * HOUR);
        assert_eq!(up(&slow, Some(share(100_000))), None);
        // At the reset itself it is no time before the reset either, and a millisecond before it
        // is.
        let exact = sample(HOUR, 500_000, 6 * HOUR);
        assert_eq!(up(&exact, Some(share(100_000))), None);
        let before = sample(HOUR, 500_000, 6 * HOUR + 1);
        assert_eq!(up(&before, Some(share(100_000))), Some(at(6 * HOUR)));
        // A window that names no reset is used up whenever the rate says.
        let open = Sample {
            resets_at: None,
            ..slow
        };
        assert_eq!(up(&open, Some(share(100_000))), Some(at(6 * HOUR)));
        // A time past the last time there is is none.
        let late = Sample {
            at: Timestamp::MAX,
            used: share(0),
            resets_at: None,
        };
        assert_eq!(up(&late, Some(share(1))), None);
        // Once the reset has passed there is no rate, at the reset and after it.
        let samples = [
            sample(0, 100_000, 2 * HOUR),
            sample(HOUR, 200_000, 2 * HOUR),
        ];
        assert_eq!(per_hour(&samples, at(2 * HOUR - 1)), Some(share(100_000)));
        assert_eq!(per_hour(&samples, at(2 * HOUR)), None);
        assert_eq!(per_hour(&samples, at(3 * HOUR)), None);
    }

    #[test]
    fn a_rate_reads_only_the_readings_of_the_latest_reset() {
        // The window before, with another reset time, was nearly used up. Were its sample read, the
        // share would have fallen, and the rate would be nothing.
        let before = sample(0, 900_000, 20 * MINUTE);
        let first = sample(30 * MINUTE, 50_000, 5 * HOUR + 20 * MINUTE);
        let latest = sample(45 * MINUTE, 100_000, 5 * HOUR + 20 * MINUTE);
        let samples = [before, first, latest];
        assert_eq!(per_hour(&samples, at(45 * MINUTE)), Some(share(200_000)));
        // Of the samples ten minutes or more before the latest, only the window before is left:
        // no rate.
        let close = sample(36 * MINUTE, 50_000, 5 * HOUR + 20 * MINUTE);
        assert_eq!(per_hour(&[before, close, latest], at(45 * MINUTE)), None);
        // A sample that names no reset is of the period of the sample before it (the decision D22):
        // with none before it, no reset is in force at it, and the latest is of its period.
        let unstated = Sample {
            resets_at: None,
            ..first
        };
        assert_eq!(
            per_hour(&[unstated, latest], at(45 * MINUTE)),
            Some(share(200_000))
        );
        // After the window before, the reset in force at it is the one of the window before, which
        // had come by the latest: the latest is the first of its period, and alone.
        assert_eq!(per_hour(&[before, unstated, latest], at(45 * MINUTE)), None);
    }

    #[test]
    fn a_rate_reads_only_the_hour_before_the_latest() {
        let reset = 5 * HOUR;
        // A sample an hour before the latest is read, and the rate is the rise over the hour.
        let hour = [sample(0, 100_000, reset), sample(HOUR, 400_000, reset)];
        assert_eq!(per_hour(&hour, at(HOUR)), Some(share(300_000)));
        // A millisecond earlier it lies outside the hour, and the next sample in it is the
        // earliest.
        let over = [
            sample(0, 100_000, reset),
            sample(1, 100_000, reset),
            sample(HOUR + 1, 400_000, reset),
        ];
        assert_eq!(per_hour(&over, at(HOUR + 1)), Some(share(300_000)));
        let alone = [sample(0, 100_000, reset), sample(HOUR + 1, 400_000, reset)];
        assert_eq!(per_hour(&alone, at(HOUR + 1)), None);
    }

    /// A window of a known length counts as reset once the answer is more than one length after
    /// its latest reading, whatever its source said of its reset: nothing is used now, and there
    /// is no time at which it was used up. A window whose length is not known keeps its share.
    #[test]
    fn a_window_of_a_known_length_counts_as_reset_one_length_after_its_latest_reading() {
        let five = Duration::from_millis(5 * HOUR).ok();
        let unstated = |millis, used| Sample {
            at: at(millis),
            used: share(used),
            resets_at: None,
        };
        let whole = [unstated(0, 1_000_000)];
        assert_eq!(used_now(&whole, five, at(5 * HOUR)), Some(Share::WHOLE));
        assert_eq!(
            used_now(&whole, five, at(5 * HOUR + 1)),
            Some(Share::ZERO),
            "past one length the window counts as reset: reset_by in crates/hive-store/src/projections/limits/burn.rs"
        );
        assert_eq!(used_now(&whole, None, at(500 * HOUR)), Some(Share::WHOLE));
        assert_eq!(used_up_at(&whole, None, five, at(5 * HOUR)), Some(at(0)));
        assert_eq!(used_up_at(&whole, None, five, at(5 * HOUR + 1)), None);
        assert_eq!(used_up_at(&whole, None, None, at(500 * HOUR)), Some(at(0)));
        // The length runs from the latest reading, not from the first of its period, and a
        // reset that the period named and that has not come yet does not hold the share.
        let two = [sample(0, 500_000, 100 * HOUR), unstated(2 * HOUR, 600_000)];
        assert_eq!(used_now(&two, five, at(7 * HOUR)), Some(share(600_000)));
        assert_eq!(used_now(&two, five, at(7 * HOUR + 1)), Some(Share::ZERO));
        // An answer before the latest reading reads its share.
        assert_eq!(used_now(&two, five, at(HOUR)), Some(share(600_000)));
    }
}
