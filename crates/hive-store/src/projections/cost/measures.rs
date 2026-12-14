//! The measures of the cost page (`docs/concepts/cost.md`, "What to measure") that this block
//! gives: the cache hit ratio, cold starts and what each cost, the effort and tier mix, the
//! coordinator's share of a run, generations per agent, and idle time waiting for the person.
//!
//! Each is read from lines, sums or the tree, and none keeps a state of its own. A ratio is given
//! in parts per million, rounded down, and is `None` where its whole is nothing. The context size
//! distribution per role is a reading of the cache folder ([`crate::projections::cache::context`]).
//! Cost per completed task waits for the tasks (B42), the escalation rate per route for the
//! router (B19), the share of template uses that needed a model for the templates, and the
//! estimate against the outcome for the planner.
//!
//! [`per_million`] and [`waited_for_person`] are pure cores of the nightly mutation lane (B23).

use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::{AgentId, RunId};
use hive_core::placement::Tier;
use hive_core::time::{Duration, Timestamp};

use super::amounts::{Amounts, Tokens};
use super::lines::Line;
use super::spine::Spine;

/// The parts of a whole.
const MILLION: u32 = 1_000_000;

/// A part of a whole in parts per million, rounded down and at most the whole, or `None` where
/// the whole is nothing.
///
/// The six digits are taken by long division, so that no step passes 128 bits: the remainder
/// stays below the whole, and ten times it is taken by adding it ten times, a whole at a time.
pub fn per_million(part: u128, whole: u128) -> Option<u32> {
    if whole == 0 {
        return None;
    }
    if part >= whole {
        return Some(MILLION);
    }
    let mut remainder = part;
    let mut parts = 0;
    for _ in 0..6 {
        // What ten times the remainder holds of the whole, and what is left of it.
        let (mut digit, mut left) = (0, 0_u128);
        for _ in 0..10 {
            if left >= whole - remainder {
                left -= whole - remainder;
                digit += 1;
            } else {
                left += remainder;
            }
        }
        parts = parts * 10 + digit;
        remainder = left;
    }
    Some(parts)
}

/// The cache hit ratio of a group of requests: the tokens read from the cache against the prompt,
/// the input of every class. The first screen's `cache hit 97%` is this ratio of the day.
pub fn hit_ratio(tokens: &Tokens) -> Option<u32> {
    per_million(tokens.cache_read, tokens.prompt())
}

/// The cold starts of a group of requests, and what they cost: the count, the money of those
/// whose cost is known, and those whose cost is not.
pub fn cold_starts(amounts: &Amounts) -> (u64, u128, u64) {
    (
        amounts.cold_starts,
        amounts.cold_money,
        amounts.cold_unpriced,
    )
}

/// The amounts of a set of lines by their tier: the tier mix, `None` for an observed placement.
/// The tiers stand in the order in which `hive-core` names them, from `deep` to `max`, and no
/// tier last; a tier that no line has is left out.
pub fn tier_mix(lines: &[Line]) -> Vec<(Option<Tier>, Amounts)> {
    let mut mix: BTreeMap<u8, (Option<Tier>, Amounts)> = BTreeMap::new();
    for line in lines {
        let (_, sum) = mix
            .entry(tier_rank(line.tier))
            .or_insert_with(|| (line.tier, Amounts::default()));
        sum.add(&line.amounts);
    }
    mix.into_values().collect()
}

/// The place of a tier in the tier mix.
fn tier_rank(tier: Option<Tier>) -> u8 {
    match tier {
        Some(Tier::Deep) => 0,
        Some(Tier::Standard) => 1,
        Some(Tier::Fast) => 2,
        Some(Tier::Bulk) => 3,
        Some(Tier::Max) => 4,
        None => 5,
    }
}

/// The amounts of a set of lines by the effort of their placement: the effort mix, as the stored
/// text of the effort, `None` where no effort is known.
pub fn effort_mix(lines: &[Line]) -> BTreeMap<Option<String>, Amounts> {
    let mut mix: BTreeMap<Option<String>, Amounts> = BTreeMap::new();
    for line in lines {
        let effort = line
            .effort
            .as_ref()
            .map(|effort| effort.as_str().to_owned());
        mix.entry(effort).or_default().add(&line.amounts);
    }
    mix
}

/// The share of a run's cost that its coordinator spent: the money of the root agents of the run
/// (those with no parent) against the money of the run, in parts per million. `None` where the
/// run spent nothing that is priced.
pub fn coordinator_share(lines: &[Line], spine: &Spine<'_>, run: RunId) -> Option<u32> {
    let roots: BTreeSet<AgentId> = spine
        .agents_of(run)
        .into_iter()
        .filter(|agent| agent.parent.is_none())
        .map(|agent| agent.id)
        .collect();
    let (mut part, mut whole) = (0_u128, 0_u128);
    for line in lines.iter().filter(|line| line.run == run) {
        whole = whole.saturating_add(line.amounts.money);
        if roots.contains(&line.agent) {
            part = part.saturating_add(line.amounts.money);
        }
    }
    per_million(part, whole)
}

/// The generations of each agent of a run: the sessions that continue it, one after another.
/// An agent whose first session has not started has none.
pub fn generations(spine: &Spine<'_>, run: RunId) -> BTreeMap<AgentId, u32> {
    spine
        .agents_of(run)
        .into_iter()
        .map(|agent| {
            let sessions = spine.sessions_of(agent.id).len();
            (agent.id, u32::try_from(sessions).unwrap_or(u32::MAX))
        })
        .collect()
}

/// One stretch of the states of a session: from when, and whether the session waited for the
/// person in it. It waited where it was idle for the person or waiting on a question or a
/// permission, by the fold of B09's `Activity` and the rule of `Tree::state` that a worker idle
/// for the person is idle for nothing known. B09 gives the current state alone; the stretches
/// come from the fold as a list, which B09 adds where the person takes open point 3 of the design.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stretch {
    /// The start of the stretch.
    pub since: Timestamp,
    /// Whether the session waited for the person in it.
    pub for_person: bool,
}

/// The idle time waiting for the person of one session: the stretches in which it waited for the
/// person, each until the next stretch or `until`, the end of the session or the time of the
/// reading, whichever is earlier. The stretches are read in the order of their starts, and a
/// stretch that starts at or after `until` counts nothing.
pub fn waited_for_person(stretches: &[Stretch], until: Timestamp) -> Duration {
    let mut ordered = stretches.to_vec();
    ordered.sort_by_key(|stretch| stretch.since);
    let mut waited: u64 = 0;
    for (place, stretch) in ordered.iter().enumerate() {
        if !stretch.for_person {
            continue;
        }
        let end = ordered
            .get(place + 1)
            .map_or(until, |next| next.since.min(until));
        let length = end.since(stretch.since).map_or(0, Duration::as_millis);
        waited = waited.saturating_add(length);
    }
    // The stretches lie one after another within the times there are, so their sum is a duration.
    Duration::from_millis(waited).unwrap_or(Duration::ZERO)
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{CacheLifetime, Money};
    use hive_core::id::{NodeId, ProjectId, SessionId};
    use hive_core::placement::DialSetting;
    use hive_core::spine::Hosting;
    use hive_core::strategy::config;
    use proptest::prelude::*;

    use super::*;
    use crate::projections::cost::day::Day;
    use crate::projections::cost::sample::{self, Log, Place};
    use crate::projections::tree::Tree;

    #[test]
    fn a_ratio_of_nothing_is_none_and_a_ratio_is_rounded_down() {
        assert_eq!(per_million(0, 0), None);
        assert_eq!(per_million(7, 0), None);
        assert_eq!(per_million(0, 5), Some(0));
        assert_eq!(per_million(1, 3), Some(333_333));
        assert_eq!(per_million(2, 3), Some(666_666));
        assert_eq!(per_million(1, 1_000_000), Some(1));
        assert_eq!(per_million(999_999, 1_000_000_000_000), Some(0));
        assert_eq!(per_million(7_042, 22_899), Some(307_524));
        // The whole is a million parts, and a part past the whole is held to it.
        assert_eq!(per_million(3, 3), Some(MILLION));
        assert_eq!(per_million(4, 3), Some(MILLION));
        // Sums past 64 bits are divided exactly, without passing 128 bits.
        assert_eq!(per_million(u128::MAX - 1, u128::MAX), Some(999_999));
        assert_eq!(per_million(u128::MAX / 2, u128::MAX), Some(499_999));
        assert_eq!(per_million(u128::MAX / 3, u128::MAX), Some(333_333));
        assert_eq!(per_million(1, u128::MAX), Some(0));
        assert_eq!(per_million(u128::MAX, u128::MAX), Some(MILLION));
        // The hit ratio reads the cache against the prompt: 97 of 100 tokens, a write among them.
        let lifetime = CacheLifetime::new(Duration::from_millis(300_000).expect("a duration"))
            .expect("a lifetime");
        let tokens = Tokens {
            input: 2,
            output: 500,
            cache_read: 97,
            cache_write: BTreeMap::from([(lifetime, 1)]),
        };
        assert_eq!(hit_ratio(&tokens), Some(970_000));
        assert_eq!(hit_ratio(&Tokens::default()), None);
        let amounts = Amounts {
            cold_starts: 2,
            cold_money: 4_500,
            cold_unpriced: 1,
            ..Amounts::default()
        };
        assert_eq!(cold_starts(&amounts), (2, 4_500, 1));
    }

    proptest! {
        #![proptest_config(config())]

        /// Drawn parts and wholes whose product with a million fits 128 bits: the ratio is the
        /// exact quotient, rounded down, at most a million.
        #[test]
        fn a_ratio_is_the_quotient_rounded_down(
            part in prop_oneof![0..=1_000_u128, 0..=u128::from(u64::MAX), 0..=u128::MAX / 1_000_000],
            whole in prop_oneof![1..=1_000_u128, 1..=u128::from(u64::MAX), 1..=u128::MAX / 1_000_000],
        ) {
            let exact = (part * 1_000_000 / whole).min(1_000_000);
            prop_assert_eq!(per_million(part, whole).map(u128::from), Some(exact));
        }
    }

    /// A time a number of seconds after the start of the tests.
    fn at(second: u64) -> Timestamp {
        sample::time(second)
    }

    fn stretch(second: u64, for_person: bool) -> Stretch {
        Stretch {
            since: at(second),
            for_person,
        }
    }

    fn seconds(duration: Duration) -> u64 {
        duration.as_millis() / 1_000
    }

    #[test]
    fn waiting_for_the_person_counts_only_the_stretches_that_waited() {
        // Running, idle for the person, running again, a question open, then running: given out
        // of the order of their starts.
        let stretches = [
            stretch(40, true),
            stretch(0, false),
            stretch(25, false),
            stretch(10, true),
            stretch(70, false),
        ];
        assert_eq!(seconds(waited_for_person(&stretches, at(100))), 15 + 30);
        // The reading, or the end of the session, cuts the stretch it falls in.
        assert_eq!(seconds(waited_for_person(&stretches, at(50))), 15 + 10);
        assert_eq!(seconds(waited_for_person(&stretches, at(30))), 15);
        assert_eq!(seconds(waited_for_person(&stretches, at(12))), 2);
        // A stretch that starts at or after the end counts nothing.
        assert_eq!(seconds(waited_for_person(&stretches, at(10))), 0);
        assert_eq!(seconds(waited_for_person(&stretches, at(5))), 0);
        // The last stretch that waited runs until the end.
        let last = [stretch(0, false), stretch(20, true)];
        assert_eq!(seconds(waited_for_person(&last, at(90))), 70);
        // No stretch, or none that waited, is no time.
        assert_eq!(waited_for_person(&[], at(90)), Duration::ZERO);
        assert_eq!(
            waited_for_person(&[stretch(0, false), stretch(5, false)], at(90)),
            Duration::ZERO
        );
        // Every stretch to the last time there is.
        let whole = [Stretch {
            since: Timestamp::MIN,
            for_person: true,
        }];
        assert_eq!(
            waited_for_person(&whole, Timestamp::MAX).as_millis(),
            Timestamp::MAX
                .since(Timestamp::MIN)
                .map_or(0, Duration::as_millis)
        );
    }

    /// A line of a tier and an effort, with drawn amounts.
    fn line(number: u16, tier: Option<Tier>, effort: Option<&str>, amounts: Amounts) -> Line {
        Line {
            project: ProjectId::new(at(0), sample::random(7, 1)),
            run: sample::run_id(1),
            agent: sample::agent_id(number),
            session: SessionId::new(at(0), sample::random(3, number)),
            tier,
            role: None,
            account: None,
            node: NodeId::new(at(0), sample::random(5, 1)),
            harness: "harness-a".parse().expect("a name"),
            model: Some(sample::dial("model-a")),
            effort: effort.map(|effort| DialSetting::from_reported(effort).expect("a setting")),
            day: Day::from_unix_days(i64::from(number)),
            last_at: at(u64::from(number)),
            amounts,
            beside: Default::default(),
        }
    }

    /// Amounts of drawn sizes, a request of unknown cost among them where `unpriced` says.
    fn amounts((money, tokens, unpriced, cold): (u64, u64, bool, bool)) -> Amounts {
        let cost = if unpriced {
            Err(hive_core::cost::CostError::NoPrice(
                hive_core::cost::TokenClass::Input {},
            ))
        } else {
            Ok(Money::from_micros(money).expect("an amount"))
        };
        Amounts::of(
            &cost,
            &sample::tokens(tokens, tokens / 2, tokens / 3, &[]),
            cold,
        )
    }

    proptest! {
        #![proptest_config(config())]

        /// Drawn lines of every tier and of no tier, of efforts and of none: each mix sums to the
        /// amounts of all the lines, each part to the lines of its key, and the tier mix stands in
        /// the order of the tiers.
        #[test]
        fn the_mixes_sum_to_the_whole(
            drawn in proptest::collection::vec(
                (
                    0..6_usize,
                    0..3_usize,
                    (0..=10_000_000_000_u64, 0..=1_000_000_u64, any::<bool>(), any::<bool>()),
                ),
                0..16,
            ),
        ) {
            let tiers = [
                None,
                Some(Tier::Deep),
                Some(Tier::Standard),
                Some(Tier::Fast),
                Some(Tier::Bulk),
                Some(Tier::Max),
            ];
            let efforts = [None, Some("low"), Some("high")];
            let lines: Vec<Line> = drawn
                .iter()
                .enumerate()
                .map(|(number, (tier, effort, sizes))| {
                    let number = u16::try_from(number).expect("a few lines");
                    line(number, tiers[*tier], efforts[*effort], amounts(*sizes))
                })
                .collect();
            let mut whole = Amounts::default();
            for line in &lines {
                whole.add(&line.amounts);
            }
            let by_tier = tier_mix(&lines);
            let mut sum = Amounts::default();
            for (tier, part) in &by_tier {
                sum.add(part);
                let mut own = Amounts::default();
                for line in lines.iter().filter(|line| line.tier == *tier) {
                    own.add(&line.amounts);
                }
                prop_assert_eq!(part, &own);
            }
            prop_assert_eq!(&sum, &whole);
            let ranks: Vec<u8> = by_tier.iter().map(|(tier, _)| tier_rank(*tier)).collect();
            prop_assert!(ranks.windows(2).all(|pair| pair[0] < pair[1]), "{:?}", ranks);
            let by_effort = effort_mix(&lines);
            let mut sum = Amounts::default();
            for (effort, part) in &by_effort {
                sum.add(part);
                let mut own = Amounts::default();
                for line in lines.iter().filter(|line| {
                    line.effort.as_ref().map(|effort| effort.as_str().to_owned()) == *effort
                }) {
                    own.add(&line.amounts);
                }
                prop_assert_eq!(part, &own);
            }
            prop_assert_eq!(&sum, &whole);
            prop_assert_eq!(by_tier.is_empty(), lines.is_empty());
            prop_assert_eq!(by_effort.is_empty(), lines.is_empty());
        }
    }

    /// The tier mix stands in the order in which `hive-core` declares the tiers, `deep`,
    /// `standard`, `fast`, `bulk` and `max`, with no tier last, whatever the order of the
    /// lines. `Tier` has no order of its own, so this list is the one place that holds it.
    #[test]
    fn the_tier_mix_stands_in_the_order_in_which_the_core_declares_the_tiers() {
        let tiers = [
            None,
            Some(Tier::Max),
            Some(Tier::Bulk),
            Some(Tier::Fast),
            Some(Tier::Standard),
            Some(Tier::Deep),
        ];
        let mut lines = Vec::new();
        for (number, tier) in (0_u16..).zip(tiers.iter().chain(tiers.iter())) {
            lines.push(line(
                number,
                *tier,
                None,
                amounts((u64::from(number) + 1, 10, false, false)),
            ));
        }
        let mix: Vec<(Option<Tier>, u64)> = tier_mix(&lines)
            .into_iter()
            .map(|(tier, sum)| (tier, sum.requests))
            .collect();
        assert_eq!(
            mix,
            [
                (Some(Tier::Deep), 2),
                (Some(Tier::Standard), 2),
                (Some(Tier::Fast), 2),
                (Some(Tier::Bulk), 2),
                (Some(Tier::Max), 2),
                (None, 2),
            ]
        );
    }

    /// Two runs: the first with a root agent, two workers it started, and a worker whose first
    /// session has not started; the second with a root agent of its own.
    fn two_runs() -> (Log, [Place; 4]) {
        let mut log = Log::new();
        log.run(0, 1);
        log.agent(0, (1, 1), None, None, Hosting::OwnSession);
        log.agent(1, (1, 2), Some(1), Some("builder"), Hosting::OwnSession);
        log.agent(1, (1, 3), Some(1), Some("builder"), Hosting::OwnSession);
        log.agent(1, (1, 4), Some(1), None, Hosting::OwnSession);
        log.run(0, 2);
        log.agent(0, (2, 5), None, None, Hosting::OwnSession);
        let places = [
            Place::of(1, 1, 1),
            Place::of(1, 2, 2),
            Place::of(1, 3, 3),
            Place::of(2, 5, 5),
        ];
        for place in places {
            log.session(2, place);
        }
        (log, places)
    }

    #[test]
    fn the_coordinators_share_is_the_money_of_the_root_agents_of_its_run() {
        let (mut log, [root, first, second, other]) = two_runs();
        // At the prices of the tests a token of input of `model-a` is 3 micro-dollars, and
        // `model-c` has no price.
        let input = |tokens| sample::tokens(tokens, 0, 0, &[]);
        log.request(10, root, "model-a", input(1_000), None);
        log.request(11, first, "model-a", input(2_000), None);
        log.request(12, second, "model-a", input(3_000), None);
        log.request(13, second, "model-c", input(9_000), None);
        log.request(14, other, "model-a", input(5_000), None);
        let tree: Tree = sample::projected(Tree::default(), &log.texts);
        let cost = sample::cost(&log.texts);
        let spine = Spine::of(&tree);
        let lines = cost.lines(&spine, &[]).lines;
        // 3,000 of 18,000 micro-dollars: the request of no price adds nothing, and the other run
        // is not of this one.
        assert_eq!(
            coordinator_share(&lines, &spine, sample::run_id(1)),
            Some(166_666)
        );
        assert_eq!(
            coordinator_share(&lines, &spine, sample::run_id(2)),
            Some(MILLION)
        );
        // A run that spent nothing priced has no share.
        assert_eq!(coordinator_share(&lines, &spine, sample::run_id(3)), None);
        assert_eq!(coordinator_share(&[], &spine, sample::run_id(1)), None);
    }

    #[test]
    fn the_generations_of_an_agent_are_its_sessions() {
        let (mut log, [root, first, ..]) = two_runs();
        // The root agent continues in two more sessions, the next generations.
        log.session(
            20,
            Place {
                session: sample::session_id(11),
                ..root
            },
        );
        log.session(
            30,
            Place {
                session: sample::session_id(12),
                ..root
            },
        );
        let tree: Tree = sample::projected(Tree::default(), &log.texts);
        let spine = Spine::of(&tree);
        let generations = generations(&spine, sample::run_id(1));
        assert_eq!(
            generations,
            BTreeMap::from([
                (root.agent, 3),
                (first.agent, 1),
                (sample::agent_id(3), 1),
                (sample::agent_id(4), 0),
            ])
        );
        assert_eq!(
            super::generations(&spine, sample::run_id(2)),
            BTreeMap::from([(sample::agent_id(5), 1)])
        );
        assert!(super::generations(&spine, sample::run_id(3)).is_empty());
    }
}
