//! The share of a window that each request used, where the harness reports its limits.
//!
//! A provider says how much of a window is used, and never what one request took of it. So the
//! share of a request is read from two readings of a window in turn: what the window rose by
//! between them is split over the requests on that account between the two, by the money that
//! each request is worth at list prices, since that is what a provider meters. Where no request
//! between them has a known cost, the rise is split evenly. The parts are whole parts per
//! million, split by the largest remainder, the earlier request first of two equal remainders, so
//! that they add up to the rise exactly.
//!
//! The shares read the readings of one source, the source of the latest reading of the window, as
//! the burn rate does: two sources that read one window would count one rise twice, and two that
//! round a share apart would make a rise between them. The periods of that source are those of the
//! one walk that the burn rate reads ([`super::burn::periods`]). A reading that names no reset time
//! is of the period of the reading before it, and the reset in force at it is the one that the
//! last reading before it in its period named. Two readings of the source in turn are of one
//! period where they name one reset time, or where the reset in force at the earlier had not come
//! at the time of the later, or where no reset is in force at the earlier at all. So a reset time
//! that moves or jitters before it has come starts no period. Within a period the rise is taken
//! against the reading before, and a share that fell, as after a reset that the source did not
//! state, is no rise.
//!
//! The first reading of a period has its whole share as its rise: it covers the requests from the
//! start of its period, after the reading before it. The start is the later of the reset in force
//! at the reading before it and its own reset time less the length of the window, five hours or a
//! week, of those that Hive knows. A window that a harness named has no length that Hive knows, so
//! its first reading covers the requests from the reset in force at the reading before it, and a
//! first reading with neither has no first period. What no request between two readings took is
//! counted as not attributed. The requests after the latest reading are in no rise yet.
//!
//! The requests on the account are those whose placement names the account, as the lines of cost
//! read it: the placement in force at the point of the request, the first placement of its session
//! for a request stamped before it, of a session that counts, its account as listed. A request
//! whose session does not count yet is on no account that a reading knows, so what it took is not
//! attributed until its session counts.
//!
//! The shares are read on demand, for one window of one account, and kept nowhere. [`split`] is a
//! pure core of the nightly mutation lane (B23).

use std::collections::BTreeMap;

use hive_core::account::{Account, LimitWindow, Share};
use hive_core::id::SessionId;
use hive_core::placement::{AccountRef, Placement, PlacementFields};
use hive_core::time::Timestamp;
use uuid::Uuid;

use super::burn::periods;
use super::{Limits, Reading, length, sample};
use crate::projections::cost::Cost;
use crate::projections::cost::Point;
use crate::projections::cost::lines::{in_force, listed};
use crate::projections::cost::spine::Spine;

/// One request on the account of a window: where it stands, its id, and its weight, the
/// micro-dollars that it is worth at list prices, nothing where its cost is unknown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Weighed {
    /// Its point.
    pub point: Point,
    /// The id of its event.
    pub id: Uuid,
    /// Its weight.
    pub weight: u128,
}

/// The shares of a window that its requests used.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shares {
    /// The parts per million of the window that each request used, by the id of its event: each
    /// request that a rise covered, a part of nothing among them.
    pub by_request: BTreeMap<Uuid, u32>,
    /// The rise that no request between two readings took: parts per million.
    pub unattributed: u64,
}

/// Splits a rise over the requests between two readings: by weight, evenly where every weight is
/// nothing, by the largest remainder, the earlier request first of two equal remainders. The parts
/// add up to the rise, in the order of the requests given. Where there is no request, the whole
/// rise is returned as not attributed.
///
/// A weight is held below 2^64 by dropping the same low bits of every weight, so that no product
/// passes 128 bits: the micro-dollars of a request stay below 2^53, so a weight of money keeps all
/// of its bits.
pub fn split(rise: u32, requests: &[Weighed]) -> (Vec<(Uuid, u32)>, u32) {
    if requests.is_empty() {
        return (Vec::new(), rise);
    }
    let most = requests
        .iter()
        .map(|request| request.weight)
        .max()
        .unwrap_or(0);
    let shift = (u128::BITS - most.leading_zeros()).saturating_sub(u64::BITS);
    let mut weights: Vec<u128> = requests
        .iter()
        .map(|request| request.weight >> shift)
        .collect();
    if weights.iter().all(|weight| *weight == 0) {
        weights.fill(1);
    }
    let total: u128 = weights.iter().sum();
    let rise = u128::from(rise);
    let mut parts: Vec<(u128, u128)> = weights
        .iter()
        .map(|weight| (rise * weight / total, rise * weight % total))
        .collect();
    let given: u128 = parts.iter().map(|(part, _)| part).sum();
    let left = usize::try_from(rise - given).unwrap_or(usize::MAX);
    let mut order: Vec<usize> = (0..requests.len()).collect();
    order.sort_by(|one, other| {
        parts[*other]
            .1
            .cmp(&parts[*one].1)
            .then_with(|| requests[*one].point.cmp(&requests[*other].point))
    });
    for place in order.into_iter().take(left) {
        parts[place].0 += 1;
    }
    let split = requests
        .iter()
        .zip(parts)
        .map(|(request, (part, _))| (request.id, u32::try_from(part).unwrap_or(u32::MAX)))
        .collect();
    (split, 0)
}

impl Limits {
    /// The shares of one window of an account that the requests on that account used, at the
    /// time of the reading: each request whose placement names the account, by the lines' rule.
    pub fn shares(
        &self,
        account: &AccountRef,
        window: &LimitWindow,
        cost: &Cost,
        spine: &Spine<'_>,
        accounts: &[Account],
    ) -> Shares {
        self.shares_with(account, window, cost, accounts, |session| {
            spine.placements(session)
        })
    }

    /// The shares, with the placements that each session ran with as `placements` gives them,
    /// none for a session that does not count.
    fn shares_with(
        &self,
        account: &AccountRef,
        window: &LimitWindow,
        cost: &Cost,
        accounts: &[Account],
        placements: impl Fn(SessionId) -> Vec<(Option<Point>, Placement)>,
    ) -> Shares {
        let owned = self.readings(account, accounts, window);
        let readings: Vec<(Point, &Reading)> = owned
            .iter()
            .map(|(point, reading)| (*point, reading))
            .collect();
        let account = listed(accounts, account);
        let mut requests = Vec::new();
        for (session, chain) in cost.chains() {
            let placements = placements(*session);
            for (point, request) in &chain.requests {
                let on = in_force(&placements, *point)
                    .and_then(account_of)
                    .is_some_and(|named| listed(accounts, named) == account);
                if on {
                    requests.push(Weighed {
                        point: *point,
                        id: point.1,
                        weight: request
                            .cost
                            .as_ref()
                            .map_or(0, |money| u128::from(money.micros())),
                    });
                }
            }
        }
        requests.sort_by_key(|request| request.point);
        spread(window, &readings, &requests)
    }
}

/// The account of a placement, chosen or observed, where it names one.
fn account_of(placement: &Placement) -> Option<&AccountRef> {
    match &**placement {
        PlacementFields::Chosen { account, .. } | PlacementFields::Observed { account, .. } => {
            account.as_ref()
        }
    }
}

/// The shares of one window from its readings and the requests on its account, both by point.
fn spread(window: &LimitWindow, readings: &[(Point, &Reading)], requests: &[Weighed]) -> Shares {
    let mut shares = Shares::default();
    let Some((_, latest)) = readings.last() else {
        return shares;
    };
    let read: Vec<(Point, &Reading)> = readings
        .iter()
        .filter(|(_, reading)| reading.source == latest.source)
        .copied()
        .collect();
    let samples: Vec<_> = read
        .iter()
        .map(|(point, reading)| sample(*point, reading))
        .collect();
    // The index of the first request at or after a point, and of the first after it.
    let from = |point: Point| requests.partition_point(|request| request.point < point);
    let after = |point: Point| requests.partition_point(|request| request.point <= point);
    let mut before: Option<(Point, &Reading)> = None;
    for (&(point, reading), standing) in read.iter().zip(periods(&samples)) {
        let used = reading.limit.used.parts();
        let (rise, start) = match before {
            Some((earlier, read)) if !standing.first => {
                (used.saturating_sub(read.limit.used.parts()), after(earlier))
            }
            _ => {
                let start = period(window, standing.before, reading)
                    .map_or(requests.len(), |start| from((start, Uuid::nil())));
                let start = before.map_or(start, |(earlier, _)| start.max(after(earlier)));
                (used, start)
            }
        };
        let end = from(point);
        let (parts, left) = split(rise, &requests[start.min(end)..end]);
        for (id, part) in parts {
            let had = shares.by_request.entry(id).or_default();
            *had = had.saturating_add(part);
        }
        shares.unattributed = shares.unattributed.saturating_add(u64::from(left));
        before = Some((point, reading));
    }
    shares
}

/// The start of the period of a reading that is the first of its period: the later of the reset
/// in force at the reading before it and its own reset time less the length of the window, of
/// those that are known. Where neither is known it has no first period. The caller holds the
/// start to after the reading before it.
fn period(window: &LimitWindow, before: Option<Timestamp>, reading: &Reading) -> Option<Timestamp> {
    let own = reading.limit.resets_at.and_then(|reset| {
        let length = i64::try_from(length(window)?.as_millis()).ok()?;
        Some(Timestamp::from_unix_millis(reset.unix_millis() - length).unwrap_or(Timestamp::MIN))
    });
    match (before, own) {
        (Some(before), Some(own)) => Some(before.max(own)),
        (before, own) => before.or(own),
    }
}

/// A share as `Share`, which holds at most the whole window.
pub fn share(parts: u32) -> Option<Share> {
    Share::per_million(parts).ok()
}

#[cfg(test)]
mod tests {
    use hive_core::account::Limit;
    use hive_core::cost::MAX_EXACT;
    use hive_core::event::Source;
    use hive_core::id::WorkspaceId;
    use hive_core::strategy::config;
    use hive_core::time::Duration;
    use proptest::prelude::*;

    use super::*;
    use crate::projections::cost::report::rank;
    use crate::projections::cost::sample;
    use crate::projections::limits::tests::{
        HOUR, Log, MINUTE, account, at, by_print, limit, listed_as, print, reported, share as part,
    };

    /// A request at a number of milliseconds after the start, numbered, of a weight.
    fn weighed(millis: u64, number: u128, weight: u128) -> Weighed {
        let id = Uuid::from_u128(number);
        Weighed {
            point: (at(millis), id),
            id,
            weight,
        }
    }

    /// A reading of a source at a number of milliseconds after the start, numbered.
    fn read(millis: u64, number: u128, source: &str, limit: Limit) -> (Point, Reading) {
        (
            (at(millis), Uuid::from_u128(number)),
            Reading {
                limit,
                source: rank(&Source::try_from(source.to_owned()).expect("a source")),
                of_status: false,
            },
        )
    }

    /// The shares of a window from readings and requests.
    fn shares_of(
        window: &LimitWindow,
        readings: &[(Point, Reading)],
        requests: &[Weighed],
    ) -> Shares {
        let readings: Vec<(Point, &Reading)> = readings
            .iter()
            .map(|(point, reading)| (*point, reading))
            .collect();
        spread(window, &readings, requests)
    }

    /// The parts of the requests of the given numbers, in that order: `None` for one that no rise
    /// covered.
    fn parts(shares: &Shares, numbers: &[u128]) -> Vec<Option<u32>> {
        numbers
            .iter()
            .map(|number| shares.by_request.get(&Uuid::from_u128(*number)).copied())
            .collect()
    }

    proptest! {
        #![proptest_config(config())]

        /// Drawn weights, a nothing and a weight past 64 bits among them, and drawn rises: the
        /// parts add up to the rise, each is the part of its weight rounded down or one more, and
        /// one more goes to a larger remainder first, then to the earlier request.
        #[test]
        fn the_parts_of_a_rise_add_up_to_the_rise(
            rise in prop_oneof![Just(0_u32), Just(1_000_000), 0..=1_000_000_u32, any::<u32>()],
            weights in proptest::collection::vec(
                prop_oneof![
                    Just(0_u128),
                    0..=1_000_u128,
                    0..=u128::from(MAX_EXACT),
                    any::<u128>(),
                ],
                0..12,
            ),
            order in any::<u64>(),
        ) {
            // The requests stand at points in a drawn order, so that the earlier is not always the
            // first given.
            let requests: Vec<Weighed> = weights
                .iter()
                .enumerate()
                .map(|(place, weight)| {
                    let number = (place as u128).wrapping_mul(u128::from(order) | 1) % 1_000;
                    weighed(1_000 + number as u64, place as u128, *weight)
                })
                .collect();
            let (split, left) = split(rise, &requests);
            if requests.is_empty() {
                prop_assert!(split.is_empty());
                prop_assert_eq!(left, rise);
                return Ok(());
            }
            prop_assert_eq!(left, 0);
            let ids: Vec<Uuid> = split.iter().map(|(id, _)| *id).collect();
            let given: Vec<Uuid> = requests.iter().map(|request| request.id).collect();
            prop_assert_eq!(ids, given);
            let sum: u64 = split.iter().map(|(_, part)| u64::from(*part)).sum();
            prop_assert_eq!(sum, u64::from(rise));
            // Below 64 bits each weight is kept whole, and the parts can be held to it exactly.
            if requests.iter().all(|request| request.weight < 1 << 64) {
                let even = requests.iter().all(|request| request.weight == 0);
                let weight = |request: &Weighed| if even { 1 } else { request.weight };
                let total: u128 = requests.iter().map(weight).sum();
                let exact: Vec<(u128, u128)> = requests
                    .iter()
                    .map(|request| {
                        let product = u128::from(rise) * weight(request);
                        (product / total, product % total)
                    })
                    .collect();
                let more: Vec<bool> = split
                    .iter()
                    .zip(&exact)
                    .map(|((_, part), (floor, _))| u128::from(*part) == floor + 1)
                    .collect();
                for ((_, part), (floor, remainder)) in split.iter().zip(&exact) {
                    let part = u128::from(*part);
                    prop_assert!(part == *floor || (part == floor + 1 && *remainder > 0));
                }
                for (one, more_one) in more.iter().enumerate() {
                    for (other, more_other) in more.iter().enumerate() {
                        if *more_one && !*more_other {
                            let first = (core::cmp::Reverse(exact[one].1), requests[one].point);
                            let second = (core::cmp::Reverse(exact[other].1), requests[other].point);
                            prop_assert!(first < second, "one more went to {} before {}", one, other);
                        }
                    }
                }
            }
        }
        /// Periods of one window, drawn by a plain model of their own: each has a reset time,
        /// readings before it that name it, name it a minute later or name none, the first of
        /// them naming it, and readings after it that name none, which are of that period still.
        /// The shares never fall inside a period, and the next period starts after them. With
        /// requests at drawn times, what the requests took and what no request took add up to the
        /// highest share of each period, summed over the periods, which is what the window rose by.
        #[test]
        fn the_shares_add_up_to_the_highest_share_of_each_period(
            drawn in proptest::collection::vec(
                (
                    0..=60_u64,
                    20..=300_u64,
                    proptest::collection::vec((0..4_u8, 0..=1_000_000_u32), 1..5),
                    proptest::collection::vec(0..=1_000_000_u32, 0..3),
                ),
                1..5,
            ),
            asked in proptest::collection::vec((0..=2_000_u64, 0..=1_000_u128), 0..16),
            named in any::<bool>(),
        ) {
            let one = by_print('a');
            let window = if named { reported("seven_day_opus") } else { LimitWindow::FiveHour {} };
            let mut readings = Vec::new();
            let mut expected = 0_u64;
            let mut start = 0;
            for (gap, span, before, after) in drawn {
                start += gap;
                let reset = start + span;
                let step = span / (before.len() as u64 + 1);
                let mut most = 0;
                let mut times = Vec::new();
                for (place, (name, used)) in before.into_iter().enumerate() {
                    let named_reset = match (place, name) {
                        (0, _) | (_, 0) => Some(reset),
                        (_, 1) => Some(reset + 1),
                        _ => None,
                    };
                    times.push((start + step * place as u64, named_reset, used));
                }
                for (place, used) in after.into_iter().enumerate() {
                    times.push((reset + 3 + place as u64, None, used));
                }
                for (minute, named_reset, used) in times {
                    most = most.max(used);
                    readings.push(read(
                        minute * MINUTE,
                        1_000 + readings.len() as u128,
                        "status_line",
                        limit(&one, &window, most, named_reset.map(|reset| reset * MINUTE)),
                    ));
                }
                expected += u64::from(most);
                start = reset + 6;
            }
            let mut requests: Vec<Weighed> = asked
                .iter()
                .enumerate()
                .map(|(number, (minute, weight))| weighed(minute * MINUTE + 1, number as u128, *weight))
                .collect();
            requests.sort_by_key(|request| request.point);
            let shares = shares_of(&window, &readings, &requests);
            prop_assert_eq!(total(&shares), expected);
        }
    }

    #[test]
    fn a_rise_with_no_priced_request_is_split_evenly() {
        // Three requests of unknown cost, given out of the order of their points: the earlier
        // request takes one more first.
        let unpriced = [
            weighed(3_000, 3, 0),
            weighed(1_000, 1, 0),
            weighed(2_000, 2, 0),
        ];
        let ids =
            |split: Vec<(Uuid, u32)>| split.into_iter().map(|(_, part)| part).collect::<Vec<_>>();
        assert_eq!(ids(split(10, &unpriced).0), [3, 4, 3]);
        assert_eq!(ids(split(2, &unpriced).0), [0, 1, 1]);
        assert_eq!(ids(split(0, &unpriced).0), [0, 0, 0]);
        // One priced request among them takes the whole rise.
        let one_priced = [weighed(1_000, 1, 0), weighed(2_000, 2, 5)];
        assert_eq!(ids(split(10, &one_priced).0), [0, 10]);
        // By money: a third and two thirds, the remainder to the larger.
        let priced = [weighed(1_000, 1, 100), weighed(2_000, 2, 200)];
        assert_eq!(ids(split(10, &priced).0), [3, 7]);
        // No request: the whole rise is not attributed.
        assert_eq!(split(10, &[]), (Vec::new(), 10));
        // Readings twelve minutes apart, with the three unpriced requests between them.
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let readings = [
            read(
                0,
                11,
                "status_line",
                limit(&one, &five, 100_000, Some(5 * HOUR)),
            ),
            read(
                12 * MINUTE,
                12,
                "status_line",
                limit(&one, &five, 100_010, Some(5 * HOUR)),
            ),
        ];
        let mut requests = unpriced.to_vec();
        requests.sort_by_key(|request| request.point);
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(parts(&shares, &[1, 2, 3]), [Some(4), Some(3), Some(3)]);
        // The first reading covers the window from its start, and no request was in it.
        assert_eq!(shares.unattributed, 100_000);
    }

    #[test]
    fn a_share_that_fell_is_no_rise() {
        // A reading after a reset that the source did not state: the same reset time, a smaller
        // share. The requests before it took nothing of it, and nothing is left unattributed.
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let reset = Some(5 * HOUR);
        let readings = [
            read(HOUR, 11, "status_line", limit(&one, &five, 600_000, reset)),
            read(
                2 * HOUR,
                12,
                "status_line",
                limit(&one, &five, 100_000, reset),
            ),
            read(
                3 * HOUR,
                13,
                "status_line",
                limit(&one, &five, 150_000, reset),
            ),
        ];
        let requests = [
            weighed(90 * MINUTE, 1, 40),
            weighed(100 * MINUTE, 2, 60),
            weighed(150 * MINUTE, 3, 10),
            weighed(170 * MINUTE, 4, 40),
        ];
        let shares = shares_of(&five, &readings, &requests);
        // The first reading covers its period, in which no request was: its share is not
        // attributed. The fall is no rise, and the next rise is split by money.
        assert_eq!(
            parts(&shares, &[1, 2, 3, 4]),
            [Some(0), Some(0), Some(10_000), Some(40_000)]
        );
        assert_eq!(shares.unattributed, 600_000);
    }

    #[test]
    fn the_first_reading_of_a_window_covers_its_period() {
        let one = by_print('a');
        let reset = 200 * HOUR;
        let reading = |window: &LimitWindow, reset| {
            [read(
                199 * HOUR,
                11,
                "status_line",
                limit(&one, window, 500_000, reset),
            )]
        };
        // A five-hour window started five hours before its reset: a request a millisecond before
        // that is in the window before.
        let five = LimitWindow::FiveHour {};
        let start = 195 * HOUR;
        let requests = [
            weighed(start - 1, 1, 10),
            weighed(start, 2, 10),
            weighed(198 * HOUR, 3, 30),
        ];
        let shares = shares_of(&five, &reading(&five, Some(reset)), &requests);
        assert_eq!(
            parts(&shares, &[1, 2, 3]),
            [None, Some(125_000), Some(375_000)]
        );
        assert_eq!(shares.unattributed, 0);
        // A weekly window started a week before its reset.
        let week = LimitWindow::Weekly {};
        let start = 32 * HOUR;
        let requests = [
            weighed(start - 1, 1, 10),
            weighed(start, 2, 10),
            weighed(198 * HOUR, 3, 10),
        ];
        let shares = shares_of(&week, &reading(&week, Some(reset)), &requests);
        assert_eq!(
            parts(&shares, &[1, 2, 3]),
            [None, Some(250_000), Some(250_000)]
        );
        // A window that a harness named has no first period: its share is not attributed.
        let opus = reported("seven_day_opus");
        let shares = shares_of(&opus, &reading(&opus, Some(reset)), &requests);
        assert_eq!(parts(&shares, &[1, 2, 3]), [None, None, None]);
        assert_eq!(shares.unattributed, 500_000);
        // Nor has a reading that names no reset.
        let shares = shares_of(&five, &reading(&five, None), &requests);
        assert_eq!(parts(&shares, &[1, 2, 3]), [None, None, None]);
        assert_eq!(shares.unattributed, 500_000);
        // The next period of a named window starts at the reset that the reading before it named,
        // and covers no request before that reading.
        let readings = [
            read(
                100 * HOUR,
                11,
                "status_line",
                limit(&one, &opus, 900_000, Some(150 * HOUR)),
            ),
            read(
                160 * HOUR,
                12,
                "status_line",
                limit(&one, &opus, 30_000, Some(reset)),
            ),
        ];
        let requests = [
            weighed(99 * HOUR, 1, 10),
            weighed(120 * HOUR, 2, 10),
            weighed(150 * HOUR, 3, 10),
            weighed(155 * HOUR, 4, 20),
        ];
        let shares = shares_of(&opus, &readings, &requests);
        assert_eq!(
            parts(&shares, &[1, 2, 3, 4]),
            [None, None, Some(10_000), Some(20_000)]
        );
        assert_eq!(shares.unattributed, 900_000);
        // A five-hour window whose reset lies less than five hours after the first time there is
        // starts at that time.
        let unix = |millis: i64| Timestamp::from_unix_millis(millis).expect("a time");
        let early = [(
            (unix(3_600_000), Uuid::from_u128(11)),
            Reading {
                limit: Limit {
                    resets_at: Some(unix(7_200_000)),
                    ..limit(&one, &five, 1_000, None)
                },
                source: rank(&Source::StatusLine),
                of_status: false,
            },
        )];
        let first = Weighed {
            point: (Timestamp::MIN, Uuid::from_u128(1)),
            id: Uuid::from_u128(1),
            weight: 0,
        };
        let shares = shares_of(&five, &early, &[first]);
        assert_eq!(parts(&shares, &[1]), [Some(1_000)]);
        assert_eq!(length(&five).map(Duration::as_millis), Some(5 * HOUR));
    }

    #[test]
    fn a_rise_is_read_from_the_source_of_the_latest_reading() {
        // Two sources read one window. Were each read, the requests between would take two rises.
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let reset = Some(5 * HOUR);
        let readings = [
            read(0, 11, "telemetry", limit(&one, &five, 100_000, reset)),
            read(
                MINUTE,
                12,
                "status_line",
                limit(&one, &five, 100_500, reset),
            ),
            read(
                20 * MINUTE,
                13,
                "telemetry",
                limit(&one, &five, 200_000, reset),
            ),
            read(
                21 * MINUTE,
                14,
                "status_line",
                limit(&one, &five, 200_500, reset),
            ),
        ];
        let requests = [weighed(10 * MINUTE, 1, 1), weighed(15 * MINUTE, 2, 1)];
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(parts(&shares, &[1, 2]), [Some(50_000), Some(50_000)]);
        // The first reading of the status line covers the window from its start, before any
        // request.
        assert_eq!(shares.unattributed, 100_500);
        // No reading, no share.
        assert_eq!(shares_of(&five, &[], &requests), Shares::default());
        assert_eq!(share(1_000_001), None);
        assert_eq!(share(1_000_000), Some(Share::WHOLE));
    }

    /// The sum of the shares that the requests took and of what no request took.
    fn total(shares: &Shares) -> u64 {
        let taken: u64 = shares.by_request.values().copied().map(u64::from).sum();
        taken + shares.unattributed
    }

    /// A reading of 11:00 at 50 % names a reset at 15:00; one of 11:20 at 55 % names 15:05, before
    /// the reset of 15:00 has come. The two are of one period, so the request of 11:05 between them
    /// takes the 5 % that the window rose by, and the shares add up to the 55 % that it shows.
    #[test]
    fn a_reset_time_that_moves_before_it_comes_starts_no_period() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let readings = [
            read(
                HOUR,
                11,
                "status_line",
                limit(&one, &five, 500_000, Some(5 * HOUR)),
            ),
            read(
                HOUR + 20 * MINUTE,
                12,
                "status_line",
                limit(&one, &five, 550_000, Some(5 * HOUR + 5 * MINUTE)),
            ),
        ];
        let requests = [weighed(HOUR + 5 * MINUTE, 1, 10)];
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(
            (parts(&shares, &[1]), shares.unattributed),
            (vec![Some(50_000)], 500_000)
        );
        assert_eq!(
            total(&shares),
            550_000,
            "the shares of one period add up to its highest share: periods in crates/hive-store/src/projections/limits/burn.rs"
        );
        // The reset that the earlier named had come by the later: a period of its own.
        let after = [
            read(
                HOUR,
                11,
                "status_line",
                limit(&one, &five, 500_000, Some(2 * HOUR)),
            ),
            read(
                2 * HOUR,
                12,
                "status_line",
                limit(&one, &five, 100_000, Some(7 * HOUR)),
            ),
        ];
        // The later is read at the very time of that reset, and its period starts there.
        let requests = [weighed(2 * HOUR - 1, 2, 10), weighed(2 * HOUR, 1, 10)];
        let shares = shares_of(&five, &after, &requests);
        assert_eq!(
            (parts(&shares, &[1, 2]), shares.unattributed),
            (vec![Some(100_000), None], 500_000)
        );
    }

    /// A reading of 09:00 at 90 % names a reset at 10:00, and the next of the source is of 20:00 at
    /// 30 %, reset at 23:00. Its window began at 18:00, so the request of 19:00 took the 30 % and
    /// the request of 12:00, in a window that no reading saw, took nothing of it.
    #[test]
    fn a_first_reading_covers_only_its_own_window() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let readings = [
            read(
                9 * HOUR,
                11,
                "status_line",
                limit(&one, &five, 900_000, Some(10 * HOUR)),
            ),
            read(
                20 * HOUR,
                12,
                "status_line",
                limit(&one, &five, 300_000, Some(23 * HOUR)),
            ),
        ];
        let requests = [weighed(12 * HOUR, 1, 10), weighed(19 * HOUR, 2, 10)];
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(
            parts(&shares, &[1, 2]),
            [None, Some(300_000)],
            "a first reading covers the later of the reset before it and its own window: period in crates/hive-store/src/projections/limits/share.rs"
        );
        assert_eq!(shares.unattributed, 900_000);
        // Where the reset that the reading before named is the later, the period starts there.
        let readings = [
            read(
                0,
                11,
                "status_line",
                limit(&one, &five, 400_000, Some(4 * HOUR)),
            ),
            read(
                4 * HOUR + 30 * MINUTE,
                12,
                "status_line",
                limit(&one, &five, 200_000, Some(6 * HOUR)),
            ),
        ];
        let requests = [
            weighed(2 * HOUR, 1, 10),
            weighed(4 * HOUR + 10 * MINUTE, 2, 10),
        ];
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(parts(&shares, &[1, 2]), [None, Some(200_000)]);
        // A period never starts before the reading before it: a reset of the reading before that
        // lies before that reading, and an own window that began before it.
        let readings = [
            read(
                3 * HOUR,
                11,
                "status_line",
                limit(&one, &five, 400_000, Some(HOUR)),
            ),
            read(
                4 * HOUR,
                12,
                "status_line",
                limit(&one, &five, 200_000, Some(6 * HOUR)),
            ),
        ];
        let requests = [weighed(2 * HOUR, 1, 10), weighed(3 * HOUR + MINUTE, 2, 10)];
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(parts(&shares, &[1, 2]), [Some(400_000), Some(200_000)]);
    }

    /// A source whose reset time moves by a minute at each reading: every reading of the hour is
    /// of one period, the shares of the period add up to its latest share, and the burn rate reads
    /// every sample of the hour. A window that a harness named keeps one period too.
    #[test]
    fn a_reset_time_that_moves_at_each_reading_keeps_one_period() {
        let one = by_print('a');
        for window in [LimitWindow::FiveHour {}, reported("seven_day_opus")] {
            let mut log = Log::default();
            let mut readings = Vec::new();
            let mut requests = Vec::new();
            for step in 0..=6_u64 {
                let reset = 5 * HOUR + step * MINUTE;
                let used = 100_000 + 50_000 * u32::try_from(step).expect("a step");
                let reading = limit(&one, &window, used, Some(reset));
                log.reading(10 * MINUTE * step, "status_line", reading.clone());
                readings.push(read(
                    10 * MINUTE * step,
                    100 + u128::from(step),
                    "status_line",
                    reading,
                ));
                requests.push(weighed(
                    10 * MINUTE * step + MINUTE,
                    u128::from(step) + 1,
                    10,
                ));
            }
            let shares = shares_of(&window, &readings, &requests);
            assert_eq!(total(&shares), 400_000, "{window:?}");
            assert_eq!(
                parts(&shares, &[1, 6, 7]),
                [Some(50_000), Some(50_000), None],
                "{window:?}"
            );
            let state = log.limits().of(&one, &[], at(HOUR))[0].clone();
            assert_eq!(
                state.burn_per_hour,
                share(300_000),
                "the rate reads the samples of the hour: {window:?}"
            );
        }
    }

    /// Readings of 11:00 at 50 % and of 11:20 at 55 % name a reset at 15:00, and one of 11:10 at
    /// 52 % between them names none. The one that names none is of the period of the reading
    /// before it (the decision D22): the requests of 11:05 and 11:15 take the rises, the shares
    /// add up to the 55 % of the window, and the burn rate reads all three samples.
    #[test]
    fn a_reading_that_names_no_reset_is_of_the_period_before_it() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let mut log = Log::default();
        let mut readings = Vec::new();
        for (number, (minute, used, reset)) in [
            (60, 500_000, Some(5 * HOUR)),
            (70, 520_000, None),
            (80, 550_000, Some(5 * HOUR)),
        ]
        .into_iter()
        .enumerate()
        {
            let reading = limit(&one, &five, used, reset);
            log.reading(minute * MINUTE, "status_line", reading.clone());
            readings.push(read(
                minute * MINUTE,
                11 + number as u128,
                "status_line",
                reading,
            ));
        }
        let requests = [weighed(65 * MINUTE, 1, 10), weighed(75 * MINUTE, 2, 10)];
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(
            (parts(&shares, &[1, 2]), shares.unattributed, total(&shares)),
            (vec![Some(20_000), Some(30_000)], 500_000, 550_000),
            "a reading that names no reset ends no period: periods in crates/hive-store/src/projections/limits/burn.rs"
        );
        let state = log.limits().of(&one, &[], at(80 * MINUTE))[0].clone();
        assert_eq!(
            state.burn_per_hour,
            share(150_000),
            "the rate reads the samples of 11:00, 11:10 and 11:20"
        );
    }

    /// A reading of 14:50 at 90 % names a reset at 15:00, one of 14:55 at 92 % names none, and one
    /// of 15:20 at 3 % names a reset at 19:00. The reset in force at the reading of 14:55 is that of
    /// 15:00, which came before 15:20: the reading of 15:20 is the first of a new period, which
    /// starts at 15:00, the later of that reset and its own reset less five hours.
    #[test]
    fn a_reset_that_comes_after_a_reading_that_names_none_starts_a_period() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let mut log = Log::default();
        let mut readings = Vec::new();
        for (number, (minute, used, reset)) in [
            (290, 900_000, Some(5 * HOUR)),
            (295, 920_000, None),
            (320, 30_000, Some(9 * HOUR)),
        ]
        .into_iter()
        .enumerate()
        {
            let reading = limit(&one, &five, used, reset);
            log.reading(minute * MINUTE, "status_line", reading.clone());
            readings.push(read(
                minute * MINUTE,
                11 + number as u128,
                "status_line",
                reading,
            ));
        }
        let requests = [
            weighed(292 * MINUTE, 1, 10),
            weighed(297 * MINUTE, 2, 10),
            weighed(310 * MINUTE, 3, 10),
        ];
        let shares = shares_of(&five, &readings, &requests);
        assert_eq!(
            (
                parts(&shares, &[1, 2, 3]),
                shares.unattributed,
                total(&shares)
            ),
            (vec![Some(20_000), None, Some(30_000)], 900_000, 950_000),
            "the reset in force at a reading that names none is the one named before it: periods in crates/hive-store/src/projections/limits/burn.rs"
        );
        let state = log.limits().of(&one, &[], at(320 * MINUTE))[0].clone();
        assert_eq!(
            (state.burn_per_hour, state.used_now),
            (None, part(30_000)),
            "the latest is alone in its period, so there is no rate"
        );
    }

    /// A reading of 14:50 at 90 % names a reset at 15:00, and one of 15:10 at 3 % still names 15:00,
    /// after it came. The two name one reset time, so they are of one period: the fall is no rise,
    /// and the request of 15:05 takes nothing. So too through a reading of 14:55 that names none.
    #[test]
    fn a_reading_that_names_the_reset_in_force_after_it_came_is_of_its_period() {
        let one = by_print('a');
        let five = LimitWindow::FiveHour {};
        let reading = |minute: u64, number: u128, used: u32, reset: Option<u64>| {
            read(
                minute * MINUTE,
                number,
                "status_line",
                limit(&one, &five, used, reset.map(|reset| reset * MINUTE)),
            )
        };
        let requests = [weighed(305 * MINUTE, 1, 10)];
        let stale = [
            reading(290, 11, 900_000, Some(300)),
            reading(310, 12, 30_000, Some(300)),
        ];
        let shares = shares_of(&five, &stale, &requests);
        assert_eq!(
            (parts(&shares, &[1]), shares.unattributed, total(&shares)),
            (vec![Some(0)], 900_000, 900_000),
            "two readings that name one reset time are of one period: periods in crates/hive-store/src/projections/limits/burn.rs"
        );
        let through = [
            reading(290, 11, 900_000, Some(300)),
            reading(295, 12, 920_000, None),
            reading(310, 13, 30_000, Some(300)),
        ];
        let shares = shares_of(&five, &through, &requests);
        assert_eq!(
            (parts(&shares, &[1]), shares.unattributed, total(&shares)),
            (vec![Some(0)], 920_000, 920_000)
        );
    }

    /// A request of 1,000 tokens of input, or as many as given, of a session of the sample log.
    fn request(log: &mut sample::Log, second: u64, session: u16, model: &str, input: u64) -> Uuid {
        let place = sample::Place::of(1, 1, session);
        log.request(second, place, model, sample::tokens(input, 0, 0, &[]), None)
    }

    /// The requests on an account are those that a line of cost puts on it: each under the
    /// placement in force at its point, of a session that counts, its account as listed, and its
    /// weight its money at list prices. The placements are given by hand, as the record of B09
    /// gives them; the tree of B07 names no account.
    #[test]
    fn a_request_is_on_the_account_of_the_placement_in_force_at_its_point() {
        let mut log = sample::Log::new();
        for session in 1..=6 {
            log.session(0, sample::Place::of(1, 1, session));
        }
        // At the sample's prices a token of input of `model-a` is 3 micro-dollars, of `model-b`
        // one, and `model-c` has no price.
        let first = request(&mut log, 60, 1, "model-a", 1_000);
        let elsewhere = request(&mut log, 120, 3, "model-a", 1_000);
        let own = request(&mut log, 700, 1, "model-a", 1_000);
        let by_list = request(&mut log, 800, 2, "model-b", 1_000);
        let before_change = request(&mut log, 900, 5, "model-a", 1_000);
        let at_change = request(&mut log, 1_000, 5, "model-a", 1_000);
        let no_account = request(&mut log, 1_000, 4, "model-a", 1_000);
        let waits = request(&mut log, 1_100, 6, "model-a", 1_000);
        let unpriced = request(&mut log, 1_200, 1, "model-c", 1_000);
        let after_change = request(&mut log, 1_250, 5, "model-b", 2_000);
        let later = request(&mut log, 1_400, 1, "model-a", 1_000);
        // The status line reads the five-hour window of the listed account at 00:10 and 00:22; it
        // resets at 05:00.
        let listed_account = account(1, Some(print('a')));
        let accounts = [listed_account.clone()];
        let on_list = listed_as(&listed_account);
        let five = LimitWindow::FiveHour {};
        let reading = |used| Limit {
            resets_at: Some(sample::time(18_000)),
            ..limit(&on_list, &five, used, None)
        };
        let mut readings = Log::default();
        readings.reading_at(sample::time(600), "status_line", reading(100_000));
        readings.reading_at(sample::time(1_320), "status_line", reading(160_000));
        let texts = [log.texts.clone(), readings.texts].concat();
        let cost = sample::cost(&texts);
        let limits = sample::projected(Limits::default(), &texts);
        let observed = |account: Option<AccountRef>| {
            Placement::new(PlacementFields::Observed {
                harness: log.harness().clone(),
                node: log.node(),
                workspace: WorkspaceId::new(sample::time(0), sample::random(8, 1)),
                model: None,
                effort: None,
                account,
            })
            .expect("a placement")
        };
        // Session 1 on the listed account by its fingerprint, 2 by the list, 3 on another account,
        // 4 on none, 5 on another account until a request and on the listed account from it, and
        // 6 does not count.
        let ran = [
            (1, vec![(None, observed(Some(by_print('a'))))]),
            (2, vec![(None, observed(Some(on_list.clone())))]),
            (3, vec![(None, observed(Some(by_print('b'))))]),
            (4, vec![(None, observed(None))]),
            (
                5,
                vec![
                    (None, observed(Some(by_print('b')))),
                    (
                        Some((sample::time(1_000), at_change)),
                        observed(Some(by_print('a'))),
                    ),
                ],
            ),
        ];
        let placements = |session: SessionId| {
            ran.iter()
                .find(|(number, _)| sample::session_id(*number) == session)
                .map(|(_, placements)| placements.clone())
                .unwrap_or_default()
        };
        let shares = limits.shares_with(&on_list, &five, &cost, &accounts, placements);
        let part = |id: &Uuid| shares.by_request.get(id).copied();
        // The first reading covers the period from 00:00, with one request of the account in it.
        // The rise of six hundredths is split by money: 3,000, 1,000, 3,000, nothing and 2,000
        // micro-dollars; the one part left over goes to the largest remainder.
        let expected = [
            (first, Some(100_000)),
            (elsewhere, None),
            (own, Some(20_000)),
            (by_list, Some(6_667)),
            (before_change, None),
            (at_change, Some(20_000)),
            (no_account, None),
            (waits, None),
            (unpriced, Some(0)),
            (after_change, Some(13_333)),
            (later, None),
        ];
        for (place, (id, part_of)) in expected.iter().enumerate() {
            assert_eq!(part(id), *part_of, "request {place} of the list, from 0");
        }
        assert_eq!(shares.by_request.len(), 6);
        assert_eq!(shares.unattributed, 0);
        // The fingerprint of the listed account names the same window and the same requests.
        assert_eq!(
            limits.shares_with(&by_print('a'), &five, &cost, &accounts, placements),
            shares
        );
        // Without the list, the fingerprint is an account of its own, which no reading names.
        assert_eq!(
            limits.shares_with(&by_print('a'), &five, &cost, &[], placements),
            Shares::default()
        );
    }

    /// A request stamped before the first placement of its session is on the account of that
    /// placement, as the lines of cost count it.
    #[test]
    fn a_request_before_the_first_placement_of_its_session_is_on_its_account() {
        let mut log = sample::Log::new();
        log.session(0, sample::Place::of(1, 1, 1));
        let early = request(&mut log, 60, 1, "model-a", 1_000);
        let placed = request(&mut log, 120, 1, "model-a", 1_000);
        let listed_account = account(1, Some(print('a')));
        let accounts = [listed_account.clone()];
        let on_list = listed_as(&listed_account);
        let five = LimitWindow::FiveHour {};
        let mut readings = Log::default();
        let reading = Limit {
            resets_at: Some(sample::time(18_000)),
            ..limit(&on_list, &five, 100_000, None)
        };
        readings.reading_at(sample::time(600), "status_line", reading);
        let texts = [log.texts.clone(), readings.texts].concat();
        let cost = sample::cost(&texts);
        let limits = sample::projected(Limits::default(), &texts);
        let placement = Placement::new(PlacementFields::Observed {
            harness: log.harness().clone(),
            node: log.node(),
            workspace: WorkspaceId::new(sample::time(0), sample::random(8, 1)),
            model: None,
            effort: None,
            account: Some(on_list.clone()),
        })
        .expect("a placement");
        let ran = vec![(Some((sample::time(90), placed)), placement)];
        let shares = limits.shares_with(&on_list, &five, &cost, &accounts, |_| ran.clone());
        assert_eq!(
            (
                shares.by_request.get(&early).copied(),
                shares.by_request.get(&placed).copied(),
                shares.unattributed
            ),
            (Some(50_000), Some(50_000), 0),
            "the request at 60 seconds is on the account of the placement from 90 seconds"
        );
    }
}
