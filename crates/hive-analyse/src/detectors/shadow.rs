//! The seam to the shadow rules of the router, filled: what a session would have cost at the tier
//! of its shadow decision, read from the ledger of shadow mode and the projection of cost
//! (`hive_router::shadow`, block B19).
//!
//! **The decision** of a session is the one that the route `router.sessions` shows: the first
//! `placement.decided` of the session's own agent, the agent of its start, by its time and then
//! its id (`Ledger::decision`). It gives a prediction only where it stands at the level `shadow`.
//! A session that Hive placed at `enforce` ran at the model decided, and one decided at `advise`
//! was shown to the person: neither is a shadow decision, and neither is priced. A decision of a
//! worker hosted in the session is the worker's and never the session's (D17 of B19): a session
//! whose own agent has no decision has no prediction, whatever its workers were decided.
//!
//! **The prediction** prices each request of the session's own agent at the model of its decision,
//! and each request of a worker hosted in it at the model of the worker's own decision, by the one
//! function that prices (`hive_router::shadow::predict::of_session`), with the table that priced
//! the measured cost, so that the two sides differ in the model alone (D8 and D18 of B19). A worker
//! placed at `enforce` asked for the model of its decision, so its requests cost the same on both
//! sides where that model answered. A request of a worker that has no decision is priced at no
//! model and left out. So [`Predicted`] is what `router.sessions` gives for the session:
//! `compared`, with its measured and its predicted sums, and the requests left out, those priced
//! on one side alone or on none.
//!
//! The daemon keeps the ledger and the projection of cost, and gives the seam to the pass
//! (`findings::pass::Followed::shadow`) once the change in the name of block B14 wires the pass
//! (D5 of B20).

use std::collections::BTreeMap;

use hive_core::cost::Money;
use hive_core::event::placement::Level;
use hive_core::id::SessionId;
use hive_router::shadow::ledger::Ledger;
use hive_router::shadow::predict::{self, RequestFacts};
use hive_store::projections::cost::Cost;

use super::facts::{Predicted, Shadow};

/// The seam to the shadow rules of the router, over the ledger of shadow mode and the projection
/// of cost of one log.
#[derive(Clone, Copy)]
pub struct ShadowMode<'a> {
    /// The ledger of shadow mode: the starts and the decisions.
    pub ledger: &'a Ledger,
    /// Cost: the requests of each session, and the table that priced them.
    pub cost: &'a Cost,
}

impl Shadow for ShadowMode<'_> {
    /// The prediction of a session whose own agent has a decision at the level `shadow`, `None`
    /// for any other session, and for one whose sums pass what an amount holds.
    fn predicted(&self, session: SessionId) -> Option<Predicted> {
        let facts = self.ledger.facts(session)?;
        let (_, decided) = self.ledger.decision(session)?;
        if decided.level != Level::Shadow {
            return None;
        }
        let workers = self.ledger.workers(session);
        let models: BTreeMap<_, _> = workers
            .iter()
            .map(|(agent, _, decided)| (*agent, &decided.placement.model))
            .collect();
        let sums = predict::of_session(
            self.cost.prices(),
            &decided.placement.model,
            facts.agent,
            &models,
            self.cost
                .chain(session)
                .into_iter()
                .flat_map(RequestFacts::of_chain),
        );
        Some(Predicted {
            compared: sums.compared,
            measured: money(sums.compared_measured)?,
            predicted: money(sums.compared_predicted)?,
            left_out: sums.requests - sums.compared,
        })
    }
}

/// An amount of micro-dollars, `None` where it passes what an amount holds.
fn money(micros: u128) -> Option<Money> {
    Money::from_micros(u64::try_from(micros).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::time::Timestamp;
    use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _, rebuild};
    use hive_store::projections::cost::day::Zone;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::bench;
    use serde_json::{Value, json};

    use super::*;

    /// The ledger and the projection of cost of a log, in the world of the bench.
    fn folded(texts: &[String]) -> (Ledger, Cost) {
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [9; 10])));
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let mut ledger = Ledger::new();
        rebuild(&mut ledger, &store.reader()).expect("the store in memory reads");
        let mut cost = Cost::new(
            bench::prices(Timestamp::MIN),
            Zone::named("UTC").expect("a zone"),
        );
        rebuild(&mut cost, &store.reader()).expect("the store in memory reads");
        (ledger, cost)
    }

    /// The texts of the sample `ep-7`, which hold no `placement.decided`, as values.
    fn ep_7() -> Vec<Value> {
        Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .iter()
            .map(|text| serde_json::from_str(text).expect("a text of the sample is JSON"))
            .collect()
    }

    /// The first `session.started` of a log, as the session, its agent, its run and its node,
    /// with the time and the id of the event.
    fn first_start(log: &[Value]) -> &Value {
        log.iter()
            .find(|event| event["kind"] == "session.started")
            .expect("the log starts a session")
    }

    /// A `placement.decided` for the session of `start` and the agent `agent`, at the time of the
    /// start, at the level `level`, on haiku-5.5, the cheapest model of the bench.
    fn decision(start: &Value, agent: &Value, id: &str, level: &str) -> String {
        json!({
            "id": id,
            "at": start["at"],
            "node": start["node"],
            "source": "hive",
            "run": start["run"],
            "agent": agent,
            "session": start["session"],
            "turn": null,
            "actor": null,
            "kind": "placement.decided",
            "version": 1,
            "data": {
                "placement": {
                    "harness": start["data"]["harness"],
                    "node": start["node"],
                    "workspace": start["data"]["workspace"],
                    "tier": "fast",
                    "model": "haiku-5.5",
                    "effort": null,
                    "account": null,
                    "reason": {
                        "harness": null,
                        "tier": { "kind": "rule", "rule": "a-rule-of-the-test", "project": null },
                        "downgraded_from": null,
                        "account": { "kind": "kept" },
                        "node": null,
                        "workspace": null
                    }
                },
                "level": level
            }
        })
        .to_string()
    }

    /// The texts of a log, with more texts after them.
    fn with(log: &[Value], more: &[String]) -> Vec<String> {
        log.iter()
            .map(Value::to_string)
            .chain(more.iter().cloned())
            .collect()
    }

    #[test]
    fn a_session_decided_at_the_level_shadow_is_priced_at_its_decided_model() {
        let log = ep_7();
        let start = first_start(&log);
        let session: SessionId = serde_json::from_value(start["session"].clone()).expect("an id");
        let (ledger, cost) = folded(&with(&log, &[]));
        let mode = ShadowMode {
            ledger: &ledger,
            cost: &cost,
        };
        assert_eq!(mode.predicted(session), None, "no decision, no prediction");

        let shadow = decision(
            start,
            &start["agent"],
            "01b90620-0000-7000-8000-0000000c2001",
            "shadow",
        );
        let (ledger, cost) = folded(&with(&log, &[shadow]));
        let mode = ShadowMode {
            ledger: &ledger,
            cost: &cost,
        };
        let predicted = mode
            .predicted(session)
            .expect("a shadow decision is priced");
        let chain = cost.chain(session).expect("the session has requests");
        let requests = u64::try_from(chain.requests.len()).expect("a count");
        assert_eq!(predicted.compared + predicted.left_out, requests);
        assert!(predicted.compared > 0, "{predicted:?}");
        assert!(
            predicted.predicted < predicted.measured,
            "haiku-5.5 is cheaper than the model that answered: {predicted:?}"
        );
    }

    #[test]
    fn a_decision_at_another_level_is_no_shadow_decision() {
        let log = ep_7();
        let start = first_start(&log);
        let session: SessionId = serde_json::from_value(start["session"].clone()).expect("an id");
        for level in ["enforce", "advise"] {
            let decided = decision(
                start,
                &start["agent"],
                "01b90620-0000-7000-8000-0000000c2002",
                level,
            );
            let (ledger, cost) = folded(&with(&log, &[decided]));
            let mode = ShadowMode {
                ledger: &ledger,
                cost: &cost,
            };
            assert_eq!(
                mode.predicted(session),
                None,
                "a decision at {level} is not priced"
            );
        }
    }

    #[test]
    fn a_decision_of_a_worker_hosted_in_a_session_is_never_the_sessions() {
        let log = ep_7();
        let start = first_start(&log);
        let session: SessionId = serde_json::from_value(start["session"].clone()).expect("an id");
        // The ledger keeps a decision under the session and the agent of its envelope: an agent
        // other than the agent of the session's start is a worker hosted in the session.
        let worker = json!("01b90620-0000-7000-8000-0000000c20a1");
        let decided = decision(
            start,
            &worker,
            "01b90620-0000-7000-8000-0000000c2004",
            "shadow",
        );
        let (ledger, cost) = folded(&with(&log, &[decided]));
        assert_eq!(
            ledger.workers(session).len(),
            1,
            "the ledger holds the worker's decision in the session"
        );
        let mode = ShadowMode {
            ledger: &ledger,
            cost: &cost,
        };
        assert_eq!(
            mode.predicted(session),
            None,
            "the session's own agent has no decision"
        );
    }
}
