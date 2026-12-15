//! The measured and the predicted cost of a session, request by request.
//!
//! **What the prediction is.** The predicted cost of a session is the cost of its own requests,
//! each with its own token counts by class, its cache reads and its cache writes by lifetime, its
//! billing and its time, priced at the model of the tier that the shadow decision chose instead of
//! the model that answered. It is priced by `PriceTable::cost` of `hive-core`, the one function
//! that prices, with the price table that prices the measured cost: so the measured and the
//! predicted cost of a request differ in the model alone. The cache is taken as it was: the
//! decision binds at the start of the session, so the whole session would have run on that model,
//! reading and writing its cache as it did.
//!
//! **What it leaves out.** A cheaper tier may need more turns, and a failed check one more
//! attempt; a model of another family counts the same text in other tokens; another effort writes
//! more or less output and thinking. None of these is in the counts of the session, so none is in
//! the prediction, and the report prints so beside it. Phase 2 checks the prediction against the
//! measured cost of the sessions that the router placed (the open point of ticket #19).
//!
//! **A worker hosted in the session.** A worker that the harness started in the session of another
//! agent, as the native workers of Claude Code are, is decided once at its own start (D17 of B19),
//! under its own agent in the session that hosts it. Its requests stand in the chain of the session
//! under its own agent. [`of_session`] prices the requests of the session's own agent at the
//! session's decision and the requests of each decided worker at the worker's own, and counts the
//! requests of a worker that has no decision as not priced at a decided model, so that the saving
//! leaves them out.
//!
//! **Where a cost is unknown.** A request whose measured cost is unknown, or whose cost at the
//! decided model is unknown (no row of that model, a condition that no row names, a text this
//! build does not read), is counted apart on that side and never as nothing. The saving is stated
//! over the requests priced on both sides alone, `compared`, with the two sums of those requests,
//! and the requests left out are counted. Sums are exact whole micro-dollars in `u128`, and nothing
//! is rounded but each request once, by the one function.

use std::collections::BTreeMap;

use hive_core::cost::{Billing, Money, PriceTable, TokenCounts};
use hive_core::id::AgentId;
use hive_core::placement::DialSetting;
use hive_core::time::Timestamp;
use hive_store::projections::cost::{Chain, Request};

/// One request of a session as the projection of cost (B10) keeps it.
#[derive(Clone, Copy, Debug)]
pub struct RequestFacts<'a> {
    /// Its time.
    pub at: Timestamp,
    /// The agent of its envelope, which may be a worker hosted in the session; `None` where the
    /// envelope names none.
    pub agent: Option<AgentId>,
    /// The model that answered, `None` for a request whose text this build does not read.
    pub model: Option<&'a DialSetting>,
    /// Its tokens by class.
    pub tokens: &'a TokenCounts,
    /// What it was billed under.
    pub billing: &'a Billing,
    /// Its measured cost as the projection of cost priced it, or `None` where it is unknown.
    pub measured: Option<Money>,
}

impl<'a> RequestFacts<'a> {
    /// A request as the projection of cost keeps it, at its time: its model, its tokens, its
    /// billing, and its cost as that projection priced it, unknown where it was not priced.
    pub fn of(at: Timestamp, request: &'a Request) -> Self {
        Self {
            at,
            agent: request.agent,
            model: request.model.as_ref(),
            tokens: &request.tokens,
            billing: &request.billing,
            measured: request.cost.as_ref().ok().copied(),
        }
    }

    /// The requests of a session as the projection of cost keeps them, in the order of their
    /// time and then of their ids.
    pub fn of_chain(chain: &'a Chain) -> impl Iterator<Item = Self> + 'a {
        chain
            .requests
            .iter()
            .map(|((at, _), request)| Self::of(*at, request))
    }
}

/// The sums of a session, or of many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Prediction {
    /// Its requests.
    pub requests: u64,
    /// The measured cost of the requests whose measured cost is known, in micro-dollars.
    pub measured: u128,
    /// The requests whose measured cost is unknown.
    pub measured_unpriced: u64,
    /// The cost at the decided model of the requests whose cost there is known, in micro-dollars.
    pub predicted: u128,
    /// The requests whose cost at the decided model is unknown.
    pub predicted_unpriced: u64,
    /// The requests priced on both sides.
    pub compared: u64,
    /// The measured cost of the requests priced on both sides.
    pub compared_measured: u128,
    /// The cost at the decided model of the requests priced on both sides.
    pub compared_predicted: u128,
}

impl Prediction {
    /// Adds one request priced at the decided model: to the measured side by its measured cost,
    /// to the predicted side by [`at_decided`], each counted apart where it is unknown, and to the
    /// requests compared where both are known.
    pub fn add(&mut self, prices: &PriceTable, decided: &DialSetting, request: &RequestFacts<'_>) {
        self.add_priced(request, at_decided(prices, decided, request));
    }

    /// Adds one request that no decided model prices, as one of a worker hosted in the session that
    /// has no decision ([`of_session`]): to the measured side by its measured cost, and counted apart
    /// on the predicted side, so that it is never compared.
    pub fn add_undecided(&mut self, request: &RequestFacts<'_>) {
        self.add_priced(request, None);
    }

    /// Adds one request with its cost at the decided model, `None` where it is unknown.
    fn add_priced(&mut self, request: &RequestFacts<'_>, predicted: Option<u128>) {
        let measured = request.measured.map(|money| u128::from(money.micros()));
        self.requests += 1;
        match measured {
            Some(micros) => self.measured += micros,
            None => self.measured_unpriced += 1,
        }
        match predicted {
            Some(micros) => self.predicted += micros,
            None => self.predicted_unpriced += 1,
        }
        if let (Some(measured), Some(predicted)) = (measured, predicted) {
            self.compared += 1;
            self.compared_measured += measured;
            self.compared_predicted += predicted;
        }
    }

    /// The sum of two, part by part.
    pub fn plus(&self, other: &Self) -> Self {
        Self {
            requests: self.requests + other.requests,
            measured: self.measured + other.measured,
            measured_unpriced: self.measured_unpriced + other.measured_unpriced,
            predicted: self.predicted + other.predicted,
            predicted_unpriced: self.predicted_unpriced + other.predicted_unpriced,
            compared: self.compared + other.compared,
            compared_measured: self.compared_measured + other.compared_measured,
            compared_predicted: self.compared_predicted + other.compared_predicted,
        }
    }
}

/// The cost of one request at the decided model in micro-dollars, by `PriceTable::cost` with the
/// request's own time, tokens and billing, or `None` where it is unknown: where the table does not
/// price it, and for a request whose text this build does not read, which carries no model and no
/// tokens, and whose cost at any model is unknown and never the price of no tokens.
pub fn at_decided(
    prices: &PriceTable,
    decided: &DialSetting,
    request: &RequestFacts<'_>,
) -> Option<u128> {
    request.model?;
    let cost = prices.cost(decided, request.at, request.tokens, request.billing);
    cost.ok().map(|money| u128::from(money.micros()))
}

/// The sums of a session's requests at the decided model.
pub fn of<'a>(
    prices: &PriceTable,
    decided: &DialSetting,
    requests: impl IntoIterator<Item = RequestFacts<'a>>,
) -> Prediction {
    let mut sums = Prediction::default();
    for request in requests {
        sums.add(prices, decided, &request);
    }
    sums
}

/// The sums of a session's requests at the decisions of their agents: a request of the session's
/// own agent `agent`, or of no agent, is priced at the model that the session's decision chose,
/// `decided`; a request of a worker hosted in the session at the model that the worker's decision
/// chose, as `workers` gives it; and a request of another agent, a worker with no decision, at
/// none, counted apart on the predicted side.
pub fn of_session<'a>(
    prices: &PriceTable,
    decided: &DialSetting,
    agent: AgentId,
    workers: &BTreeMap<AgentId, &DialSetting>,
    requests: impl IntoIterator<Item = RequestFacts<'a>>,
) -> Prediction {
    let mut sums = Prediction::default();
    for request in requests {
        match request.agent {
            Some(other) if other != agent => match workers.get(&other) {
                Some(model) => sums.add(prices, model, &request),
                None => sums.add_undecided(&request),
            },
            _ => sums.add(prices, decided, &request),
        }
    }
    sums
}

#[cfg(test)]
mod tests {
    use hive_core::cost::{
        Billing, CacheLifetime, CacheWrite, Money, PriceTable, TokenCountFields, TokenCounts,
    };
    use hive_core::id::ExternalId;
    use hive_core::strategy::{any_billing_fields, config, count, token_counts};
    use hive_core::time::{Duration, Timestamp};
    use hive_store::contract::{Store, rebuild};
    use hive_store::projections::cost::Cost;
    use hive_store::projections::cost::day::Zone;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::bench::prices;
    use proptest::prelude::*;

    use super::{Prediction, RequestFacts, of};
    use crate::shadow::ledger::Ledger;
    use crate::shadow::world::{completed, model, session_id, store_of, time, unread_completed};

    /// Where the rules of a prediction are stated.
    const PREDICT: &str = "the module doc of crates/hive-router/src/shadow/predict.rs";

    /// The models of the requests of the tests: the four that the kit prices, and one it does not.
    const MODELS: [&str; 5] = [
        "opus-5.5",
        "sonnet-5.5",
        "haiku-5.5",
        "fake-model",
        "model-without-a-price",
    ];

    /// The kit's price table, in force from the first time there is.
    fn kit() -> PriceTable {
        prices(Timestamp::MIN)
    }

    /// Tokens that the kit prices: input, output, cache reads, and writes of five minutes.
    fn priced_tokens() -> impl Strategy<Value = TokenCounts> {
        let n = || 0..1_000_000_000_u64;
        (n(), n(), n(), proptest::option::of(1..1_000_000_000_u64)).prop_map(
            |(input, output, cache_read, written)| {
                let lifetime = CacheLifetime::new(Duration::from_millis(300_000).expect("a span"))
                    .expect("five minutes");
                let cache_write = written
                    .map(|tokens| CacheWrite {
                        lifetime,
                        tokens: count(tokens),
                    })
                    .into_iter()
                    .collect();
                TokenCounts::new(TokenCountFields {
                    input: count(input),
                    output: count(output),
                    cache_read: count(cache_read),
                    cache_write,
                })
                .expect("counts that keep their rules")
            },
        )
    }

    /// Tokens, mostly of the classes that the kit prices, and at times of a lifetime it does not.
    fn tokens() -> impl Strategy<Value = TokenCounts> {
        prop_oneof![3 => priced_tokens(), 1 => token_counts()]
    }

    /// A billing, mostly of no condition and no use, and at times of some, which the kit does
    /// not price.
    fn billing() -> impl Strategy<Value = Billing> {
        prop_oneof![
            4 => Just(Billing::NONE),
            1 => any_billing_fields().prop_filter_map("a billing that breaks a rule", |fields| {
                Billing::new(fields).ok()
            }),
        ]
    }

    /// A request: the model that answered, its tokens and its billing.
    fn request() -> impl Strategy<Value = (&'static str, TokenCounts, Billing)> {
        (
            proptest::sample::select(MODELS.to_vec()),
            tokens(),
            billing(),
        )
    }

    /// The projection of cost of the session 1 that made these requests, one a second, and those
    /// whose text this build does not read, by their places.
    fn measured(requests: &[(&str, TokenCounts, Billing)], unread: &[usize]) -> Cost {
        let mut texts = Vec::new();
        for (at, (answered, tokens, billing)) in requests.iter().enumerate() {
            let id = u8::try_from(at).expect("few requests");
            let second = u64::from(id);
            texts.push(if unread.contains(&at) {
                unread_completed(id, second, (1, 1, 1))
            } else {
                completed(
                    id,
                    second,
                    (1, 1, 1),
                    answered,
                    tokens.clone(),
                    billing.clone(),
                )
            });
        }
        let mut cost = Cost::new(kit(), Zone::utc());
        rebuild(&mut cost, &store_of(&texts).reader()).expect("the store reads");
        cost
    }

    /// The requests of the session 1 as the projection of cost keeps them.
    fn requests_of(cost: &Cost) -> Vec<RequestFacts<'_>> {
        cost.chain(session_id(1))
            .map(|chain| RequestFacts::of_chain(chain).collect())
            .unwrap_or_default()
    }

    /// A request whose text this build does not read, as the projection of cost keeps it.
    fn unread() -> (TokenCounts, Billing) {
        (TokenCounts::ZERO, Billing::NONE)
    }

    /// The micro-dollars of an amount in dollars and cents.
    fn cents(text: &str) -> u128 {
        let money = Money::from_dollars(text).expect("an amount of the tests");
        u128::from(money.micros())
    }

    /// An amount of micro-dollars rounded to the cent, a half up.
    fn to_cents(micros: u128) -> u128 {
        (micros + 5_000) / 10_000
    }

    /// A request whose text this build does not read is unknown on both sides: its cost at the
    /// decided model is never the price of its no tokens.
    #[test]
    fn an_unread_request_is_unpriced_on_both_sides() {
        let (tokens, billing) = unread();
        let haiku = model("haiku-5.5");
        let request = RequestFacts {
            at: time(1),
            agent: None,
            model: None,
            tokens: &tokens,
            billing: &billing,
            measured: None,
        };
        let sums = of(&kit(), &haiku, [request]);
        assert_eq!(
            sums,
            Prediction {
                requests: 1,
                measured_unpriced: 1,
                predicted_unpriced: 1,
                ..Prediction::default()
            },
            "{PREDICT}"
        );
        let (tokens, billing) = unread();
        let cost = measured(&[("haiku-5.5", tokens, billing)], &[0]);
        assert_eq!(of(&kit(), &haiku, requests_of(&cost)), sums);
    }

    /// The clip reviews of the sample `ep-7`, the pilot's and the four readers', ran on Opus at
    /// $28.01. At Haiku, whose every price the kit sets at a fifth of Opus's, they cost a fifth:
    /// $5.60, each request within the rounding of its two costs.
    #[test]
    fn the_kit_prices_give_ep7_clip_reviews_one_fifth() {
        let log = Sample::Ep7.read().expect("the sample ep-7 reads");
        let store = store_of(&log.texts);
        let mut ledger = Ledger::new();
        rebuild(&mut ledger, &store.reader()).expect("the store reads");
        let mut cost = Cost::new(kit(), Zone::utc());
        rebuild(&mut cost, &store.reader()).expect("the store reads");

        let reviews = [
            "pilot-review",
            "reader-1",
            "reader-2",
            "reader-3",
            "reader-4",
        ];
        let haiku = model("haiku-5.5");
        let mut sums = Prediction::default();
        let mut sessions = 0;
        for session in ledger.sessions() {
            let named = ledger
                .start(session)
                .and_then(|start| ledger.agent(start.agent))
                .is_some_and(|agent| reviews.contains(&agent.name.as_str()));
            if let (true, Some(chain)) = (named, cost.chain(session)) {
                sessions += 1;
                sums = sums.plus(&of(&kit(), &haiku, RequestFacts::of_chain(chain)));
            }
        }
        assert_eq!(sessions, 5, "the pilot's review and the four readers'");
        assert_eq!(
            sums.requests, 334,
            "119 requests of the pilot's and 215 of the readers'"
        );
        assert_eq!(
            (
                sums.compared,
                sums.measured_unpriced,
                sums.predicted_unpriced
            ),
            (334, 0, 0)
        );
        assert_eq!(to_cents(sums.measured), to_cents(cents("28.01")));
        assert_eq!(to_cents(sums.predicted), to_cents(cents("5.60")));
        let fifth = sums.predicted * 5;
        assert!(
            fifth.abs_diff(sums.measured) <= 3 * u128::from(sums.requests),
            "a fifth within the rounding of each request: {} at Haiku, {} measured",
            sums.predicted,
            sums.measured
        );
    }

    proptest! {
        #![proptest_config(config())]

        /// Priced at the model that answered, a request costs what the projection of cost
        /// measured, by the same function, the same table and the same counts, and is unknown
        /// where that measure is.
        #[test]
        fn predicted_equals_measured_where_the_decided_model_is_the_answering_one(
            requests in proptest::collection::vec(request(), 0..12),
        ) {
            let cost = measured(&requests, &[]);
            let facts = requests_of(&cost);
            prop_assert_eq!(facts.len(), requests.len());
            for name in MODELS {
                let answered = model(name);
                let mine: Vec<RequestFacts<'_>> = facts
                    .iter()
                    .copied()
                    .filter(|request| request.model == Some(&answered))
                    .collect();
                let sums = of(&kit(), &answered, mine.iter().copied());
                prop_assert_eq!(sums.requests, u64::try_from(mine.len()).expect("few"));
                prop_assert_eq!(sums.predicted, sums.measured);
                prop_assert_eq!(sums.predicted_unpriced, sums.measured_unpriced);
                prop_assert_eq!(sums.compared, sums.requests - sums.measured_unpriced);
                prop_assert_eq!(sums.compared_measured, sums.measured);
                prop_assert_eq!(sums.compared_predicted, sums.predicted);
            }
        }


        /// A request whose cost is unknown on one side adds one to the unknown of that side and
        /// nothing to its sum or to the requests compared, whatever else the session holds: a
        /// request whose text this build does not read, one under a condition that the table
        /// does not price, one whose measure is unknown, and one priced at a model that the table
        /// does not price.
        #[test]
        fn unpriced_is_never_counted_as_zero(
            requests in proptest::collection::vec(request(), 0..10),
            decided in proptest::sample::select(MODELS[..4].to_vec()),
            (tokens, billing) in (priced_tokens(), billing()),
            way in 0..4_u8,
        ) {
            let kit = kit();
            let cost = measured(&requests, &[]);
            let facts = requests_of(&cost);
            let decided = model(decided);
            let conditioned = Billing::new(hive_core::cost::BillingFields {
                conditions: vec![hive_core::cost::Condition {
                    name: ExternalId::try_from("speed".to_owned()).expect("a name"),
                    setting: ExternalId::try_from("fast".to_owned()).expect("a setting"),
                }],
                uses: Vec::new(),
            })
            .expect("a billing");
            let one_token = TokenCounts::new(TokenCountFields {
                input: count(1),
                ..TokenCountFields::default()
            })
            .expect("counts");
            let (zero, none) = unread();
            let seven = Some(Money::from_micros(7).expect("an amount"));
            let at = time(99);
            let (target, extra) = match way {
                0 => (decided.clone(), RequestFacts { at, agent: None, model: None, tokens: &zero, billing: &none, measured: None }),
                1 => (decided.clone(), RequestFacts { at, agent: None, model: Some(&decided), tokens: &tokens, billing: &conditioned, measured: seven }),
                2 => (decided.clone(), RequestFacts { at, agent: None, model: Some(&decided), tokens: &tokens, billing: &billing, measured: None }),
                _ => (model("model-without-a-price"), RequestFacts { at, agent: None, model: Some(&decided), tokens: &one_token, billing: &Billing::NONE, measured: seven }),
            };
            let before = of(&kit, &target, facts.iter().copied());
            let after = of(&kit, &target, facts.iter().copied().chain([extra]));
            let alone = of(&kit, &target, [extra]);
            prop_assert_eq!(after, before.plus(&alone), "a sum is the sum of its parts");
            prop_assert_eq!(alone.requests, 1);
            prop_assert_eq!(
                (alone.compared, alone.compared_measured, alone.compared_predicted),
                (0, 0, 0),
                "a request unknown on a side is never compared"
            );
            if way != 2 {
                prop_assert_eq!((alone.predicted, alone.predicted_unpriced), (0, 1), "unknown at the decided model");
            }
            if way == 0 || way == 2 {
                prop_assert_eq!((alone.measured, alone.measured_unpriced), (0, 1), "unknown as it ran");
            } else {
                prop_assert_eq!((alone.measured, alone.measured_unpriced), (7, 0));
            }
        }
    }
}
