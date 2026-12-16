//! The context of a session: its size over time, each compaction, and the distribution per role.
//!
//! The context of a session after a request is the prompt of that request: its input of every
//! class, fresh, read from the cache and written to it. A compaction that comes after the last
//! request sets the context, until the next request, to what it states it left
//! (`context_after`); the latest such compaction decides, and where it states nothing the context
//! stays the prompt of the last request, as the reading of the test kit has it. The share of the
//! window is the context against the window of the model of the last request, rounded down, and
//! at most the whole window. A request that this build does not read has no tokens and no model,
//! and moves no context: the context is read from the requests that it reads.
//!
//! The window of a model is no event: the reading is given the windows it knows, from the
//! registry of models where it has one (B11) and from the harness where it reports one.
//!
//! A session that has no requests of its own has the context of the latest reading of its status
//! that states one ([`crate::projections::cost::status`]), against the window that the latest
//! reading that states one reports, else the window that the reading knows of the model of the
//! latest reading that states one.

use core::ops::Bound;
use std::collections::BTreeMap;

use hive_core::account::Share;
use hive_core::cost::{Count, MAX_EXACT};
use hive_core::id::SessionId;
use hive_core::name::RoleName;
use hive_core::placement::DialSetting;
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;

use crate::projections::cost::spine::Spine;
use crate::projections::cost::{Chain, Cost, Point, Request};

/// The windows of the models that a reading knows: the tokens that each model's context holds.
pub type Windows<'w> = &'w dyn Fn(&DialSetting) -> Option<Count>;

/// The context of a session at the time of a reading (`ContextView` of the API).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContextState {
    /// The tokens of the context.
    pub tokens: Count,
    /// The window of the model of the last request, where the reading knows it.
    pub window: Option<Count>,
    /// The share of the window that the context fills, rounded down, at most the whole.
    pub share: Option<Share>,
}

/// One point of the context of a session over time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContextPoint {
    /// Its time.
    pub at: Timestamp,
    /// The tokens of the context after it.
    pub tokens: Count,
    /// Whether a compaction set it, and not a request.
    pub compacted: bool,
}

/// A spread of sizes by nearest rank: the least, the median, the ninetieth percentile, the
/// greatest, and how many.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Spread {
    /// How many sizes.
    pub count: u64,
    /// The least.
    pub least: u64,
    /// The median.
    pub median: u64,
    /// The ninetieth percentile.
    pub p90: u64,
    /// The greatest.
    pub greatest: u64,
}

impl Spread {
    /// The spread of some sizes, `None` where there are none. A percentile `p` of `n` sizes is the
    /// size of rank `ceil(p * n)` in the order of size, counted from 1, and at least the first.
    pub fn of(sizes: &mut [u64]) -> Option<Self> {
        sizes.sort_unstable();
        let (&least, &greatest) = (sizes.first()?, sizes.last()?);
        let rank = |percent: usize| sizes[(percent * sizes.len()).div_ceil(100).max(1) - 1];
        Some(Self {
            count: u64::try_from(sizes.len()).unwrap_or(u64::MAX),
            least,
            median: rank(50),
            p90: rank(90),
            greatest,
        })
    }
}

/// A number of tokens as a count: the greatest count where it passes what a JSON reader holds.
fn tokens(count: u128) -> Count {
    let within = u64::try_from(count).unwrap_or(MAX_EXACT).min(MAX_EXACT);
    Count::new(within).expect("a number up to the greatest exact one is a count")
}

/// The share of a window that a context fills, in parts per million rounded down, at most the
/// whole; `None` for a window of nothing.
pub(crate) fn share(context: Count, window: Count) -> Option<Share> {
    if window.get() == 0 {
        return None;
    }
    let parts = (u128::from(context.get()) * 1_000_000 / u128::from(window.get())).min(1_000_000);
    let parts = u32::try_from(parts).expect("a share is at most a million parts");
    Some(Share::per_million(parts).expect("a share is at most a million parts"))
}

/// The requests of a chain that this build reads, by their point: a request that it does not read
/// has no model and no tokens, and moves no context.
pub(crate) fn read_requests(chain: &Chain) -> impl DoubleEndedIterator<Item = (&Point, &Request)> {
    chain
        .requests
        .iter()
        .filter(|(_, request)| request.model.is_some())
}

/// The last request of a chain that this build reads and the context after it, in tokens: its
/// prompt, or what the latest compaction after it states it left.
pub(crate) fn last_context(chain: &Chain) -> Option<(&Request, u128)> {
    let (point, request) = read_requests(chain).next_back()?;
    Some((request, context_after(chain, *point, request)))
}

/// The context after a request of a chain at its point, in tokens: its prompt, or what the latest
/// compaction after it states it left.
pub(crate) fn context_after(chain: &Chain, point: Point, request: &Request) -> u128 {
    chain
        .compactions
        .range((Bound::Excluded(point), Bound::Unbounded))
        .next_back()
        .and_then(|(_, compacted)| compacted.context_after)
        .map_or_else(|| request.tokens.prompt(), |after| u128::from(after.get()))
}

impl Cost {
    /// The context of a session, `None` before its first request; for a session with no requests
    /// of its own, that of its readings, `None` where none states it.
    pub fn context(&self, session: SessionId, windows: Windows<'_>) -> Option<ContextState> {
        if !self.has_requests(session) {
            let (_, context) = self.latest_stated(session, |read| read.context)?;
            let window = self
                .latest_stated(session, |read| read.context_window)
                .and_then(|(_, window)| Count::new(window.get()).ok())
                .or_else(|| {
                    self.latest_stated(session, |read| read.model.as_ref())
                        .and_then(|(_, model)| windows(model))
                });
            return Some(ContextState {
                tokens: context,
                window,
                share: window.and_then(|window| share(context, window)),
            });
        }
        let (request, context) = last_context(self.chain(session)?)?;
        let context = tokens(context);
        let window = request.model.as_ref().and_then(windows);
        Some(ContextState {
            tokens: context,
            window,
            share: window.and_then(|window| share(context, window)),
        })
    }

    /// The context of a session over time: a point for each request and each compaction that
    /// states what it left, in the order of their points.
    pub fn context_over_time(&self, session: SessionId) -> Vec<ContextPoint> {
        let Some(chain) = self.chain(session) else {
            return Vec::new();
        };
        let requests = read_requests(chain).map(|(point, request)| {
            (
                *point,
                ContextPoint {
                    at: point.0,
                    tokens: tokens(request.tokens.prompt()),
                    compacted: false,
                },
            )
        });
        let compactions = chain.compactions.iter().filter_map(|(point, compacted)| {
            compacted.context_after.map(|after| {
                (
                    *point,
                    ContextPoint {
                        at: point.0,
                        tokens: after,
                        compacted: true,
                    },
                )
            })
        });
        let points: BTreeMap<_, _> = requests.chain(compactions).collect();
        points.into_values().collect()
    }

    /// The compactions of a session.
    pub fn compactions(&self, session: SessionId) -> u64 {
        self.chain(session)
            .map_or(0, |chain| chain.compactions.len() as u64)
    }

    /// The greatest context of a session: the greatest prompt of its requests, which is the peak
    /// context of the measured day's table. `None` before its first request that this build reads.
    pub fn peak(&self, session: SessionId) -> Option<Count> {
        read_requests(self.chain(session)?)
            .map(|(_, request)| request.tokens.prompt())
            .max()
            .map(tokens)
    }

    /// The distribution of the peak contexts of the sessions that count, by the role of their
    /// agent, `None` for an agent without a role of Hive. A session without a request has no
    /// peak, and is in no spread.
    pub fn context_by_role(&self, spine: &Spine<'_>) -> BTreeMap<Option<RoleName>, Spread> {
        let mut peaks: BTreeMap<Option<RoleName>, Vec<u64>> = BTreeMap::new();
        for (session, counted) in spine.counted() {
            let Some(peak) = self.peak(*session) else {
                continue;
            };
            let role = match &counted.agent.role {
                Some(AgentRole::Role { role }) => Some(role.clone()),
                _ => None,
            };
            peaks.entry(role).or_default().push(peak.get());
        }
        peaks
            .into_iter()
            .filter_map(|(role, mut sizes)| Spread::of(&mut sizes).map(|spread| (role, spread)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use hive_core::spine::Hosting;

    use super::*;
    use crate::projections::cost::sample::{
        FIVE_MINUTES, Log, Place, cost, projected, session_id, time, tokens,
    };
    use crate::projections::tree::Tree;

    /// A count of the tests.
    fn count(number: u64) -> Count {
        Count::new(number).expect("a count")
    }

    /// The tokens of the context of a session, with no window known.
    fn context_tokens(cost: &Cost, session: SessionId) -> Option<u64> {
        cost.context(session, &|_| None)
            .map(|context| context.tokens.get())
    }

    #[test]
    fn a_compaction_after_the_last_request_sets_the_context() {
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        // A compaction before the request is no compaction after it.
        log.compacted(1, place, Some(100));
        log.request(
            2,
            place,
            "model-a",
            tokens(2_000, 800, 0, &[(FIVE_MINUTES, 40_000)]),
            None,
        );
        let one = cost(&log.texts);
        assert_eq!(
            context_tokens(&one, place.session),
            Some(42_000),
            "the context is the prompt of the last request: its fresh input, read and written"
        );
        log.compacted(3, place, Some(2_500));
        let two = cost(&log.texts);
        assert_eq!(
            context_tokens(&two, place.session),
            Some(2_500),
            "a compaction after the last request that states what it left sets the context: last_context in crates/hive-store/src/projections/cache/context.rs"
        );
        log.compacted(4, place, None);
        assert_eq!(
            context_tokens(&cost(&log.texts), place.session),
            Some(42_000),
            "where the latest compaction states nothing, the context is the prompt of the last request, as the reading of the kit has it"
        );
        log.request(5, place, "model-a", tokens(1_000, 600, 2_500, &[]), None);
        let three = cost(&log.texts);
        assert_eq!(
            context_tokens(&three, place.session),
            Some(3_500),
            "a request after the compactions makes its prompt the context again"
        );
        assert_eq!(
            three
                .context_over_time(place.session)
                .iter()
                .map(|point| (point.at, point.tokens.get(), point.compacted))
                .collect::<Vec<_>>(),
            [
                (time(1), 100, true),
                (time(2), 42_000, false),
                (time(3), 2_500, true),
                (time(5), 3_500, false),
            ],
            "the context over time: each request, and each compaction that states what it left"
        );
        assert_eq!(
            (
                three.compactions(place.session),
                three.peak(place.session).map(Count::get)
            ),
            (3, Some(42_000)),
            "three compactions, and the peak is the greatest prompt"
        );
        assert_eq!(
            (
                context_tokens(&three, session_id(9)),
                three.peak(session_id(9)),
                three.context_over_time(session_id(9)).len()
            ),
            (None, None, 0),
            "a session that the projection does not know has no context"
        );
        let mut compacted_only = Log::new();
        compacted_only.compacted(1, place, Some(100));
        assert_eq!(
            context_tokens(&cost(&compacted_only.texts), place.session),
            None,
            "a session before its first request has no context"
        );
    }

    #[test]
    fn a_share_of_the_window_is_rounded_down_and_at_most_the_whole() {
        let parts =
            |context: u64, window: u64| share(count(context), count(window)).map(Share::parts);
        assert_eq!(
            [
                parts(1, 3),
                parts(2, 3),
                parts(0, 7),
                parts(7, 7),
                parts(8, 7),
                parts(1, 0)
            ],
            [
                Some(333_333),
                Some(666_666),
                Some(0),
                Some(1_000_000),
                Some(1_000_000),
                None
            ],
            "a share is rounded down, at most the whole window, and none for a window of nothing: share in crates/hive-store/src/projections/cache/context.rs"
        );
        let mut log = Log::new();
        let place = Place::of(1, 1, 1);
        log.request(1, place, "model-a", tokens(30_000, 10, 0, &[]), None);
        let projection = cost(&log.texts);
        let windows = |model: &DialSetting| (model.as_str() == "model-a").then(|| count(200_000));
        assert_eq!(
            projection.context(place.session, &windows),
            Some(ContextState {
                tokens: count(30_000),
                window: Some(count(200_000)),
                share: Some(Share::per_million(150_000).expect("a share")),
            }),
            "the share of the window of the model of the last request"
        );
        assert_eq!(
            projection.context(place.session, &|_| None),
            Some(ContextState {
                tokens: count(30_000),
                window: None,
                share: None,
            }),
            "no share where the window is unknown"
        );
    }

    #[test]
    fn a_spread_is_taken_by_nearest_rank() {
        let spread = |sizes: &[u64]| Spread::of(&mut sizes.to_vec());
        assert_eq!(spread(&[]), None, "no sizes have no spread");
        assert_eq!(
            spread(&[5]),
            Some(Spread {
                count: 1,
                least: 5,
                median: 5,
                p90: 5,
                greatest: 5
            }),
            "one size is every rank"
        );
        assert_eq!(
            spread(&[3, 1]),
            Some(Spread {
                count: 2,
                least: 1,
                median: 1,
                p90: 3,
                greatest: 3
            }),
            "of two sizes the median is the first, at rank ceil(0.5 * 2) = 1, and the ninetieth percentile the second, at rank ceil(0.9 * 2) = 2"
        );
        assert_eq!(
            spread(&[70, 10, 100, 40, 20, 90, 30, 60, 50, 80]),
            Some(Spread {
                count: 10,
                least: 10,
                median: 50,
                p90: 90,
                greatest: 100
            }),
            "of ten sizes the median is the fifth and the ninetieth percentile the ninth: Spread::of in crates/hive-store/src/projections/cache/context.rs"
        );
        assert_eq!(
            spread(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]).map(|spread| (spread.median, spread.p90)),
            Some((6, 10)),
            "of eleven sizes the median is the sixth and the ninetieth percentile the tenth"
        );
    }

    #[test]
    fn the_spread_per_role_takes_the_peak_of_each_session_that_counts() {
        let mut log = Log::new();
        log.run(0, 1);
        log.agent(0, (1, 1), None, Some("developer"), Hosting::OwnSession);
        log.agent(0, (1, 2), Some(1), Some("developer"), Hosting::OwnSession);
        log.agent(0, (1, 3), Some(1), None, Hosting::OwnSession);
        for (agent, session, prompts) in [
            (1, 1, &[10_u64, 40, 20][..]),
            (2, 2, &[30][..]),
            (2, 3, &[50, 5][..]),
            (3, 4, &[7][..]),
        ] {
            let place = Place::of(1, agent, session);
            log.session(1, place);
            for (second, prompt) in (2..).zip(prompts) {
                log.request(second, place, "model-a", tokens(*prompt, 1, 0, &[]), None);
            }
        }
        // A session whose start has not come counts in no spread.
        log.request(
            3,
            Place::of(1, 1, 5),
            "model-a",
            tokens(1_000, 1, 0, &[]),
            None,
        );
        let projection = cost(&log.texts);
        let tree: Tree = projected(Tree::default(), &log.texts);
        let developer: RoleName = "developer".parse().expect("a role");
        assert_eq!(
            projection.context_by_role(&Spine::of(&tree)),
            BTreeMap::from([
                (
                    None,
                    Spread {
                        count: 1,
                        least: 7,
                        median: 7,
                        p90: 7,
                        greatest: 7
                    }
                ),
                (
                    Some(developer),
                    Spread {
                        count: 3,
                        least: 30,
                        median: 40,
                        p90: 50,
                        greatest: 50
                    }
                ),
            ]),
            "the peak of each session that counts, by the role of its agent, and none for an agent without a role of Hive: Cost::context_by_role in crates/hive-store/src/projections/cache/context.rs"
        );
    }
}
