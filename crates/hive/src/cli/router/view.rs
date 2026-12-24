//! A session as the route of the router shows it (`hive_api::contract::router`): its facts and its
//! decision from the ledger of shadow mode, and its two costs and its drift from its requests as
//! the projection of cost (B10) keeps them. The daemon makes each item of `router.sessions` with
//! [`view_of`], from the ledger and the projection of cost; nothing here reads a store or a clock.
//! The item is made by its constructor, `RouterSessionView::new`, and never by its fields, so that
//! this code builds unchanged as the view gains a member.
//!
//! - **The decision** is the first that the ledger holds for the session's own agent, the agent of
//!   its start, by its time and then its id, as its event holds it, with its level, and never one
//!   of a worker hosted in the session. Where it holds none and the writer of shadow mode
//!   refused the session, because the policy has no dial of the
//!   tier on the harness of the session, the item says `refused` with `no_dial`, that tier and the
//!   harness of the session. Where the writer keeps that a launch of the session would wait, since nobody
//!   knows its routes, the item says `refused` with `waits`, the reason and the file to mend. Every other
//!   session reads as `undecided`.
//! - **The measured cost** sums each request at the cost that the projection of cost priced it at,
//!   with the requests whose cost is unknown counted beside it, as `sessions.list` sums them.
//! - **The workers** are the decisions of the workers hosted in the session that the ledger holds,
//!   each the first of its worker, in the order of their agents (D17 of B19).
//! - **The prediction** prices each request of the session's own agent again at the model
//!   decided, and each request of a worker hosted in the session at the model of the worker's own
//!   decision, by the one function that prices ([`hive_router::shadow::predict`]) and with the
//!   table that the projection of cost priced the measured cost with, so that the two sides differ
//!   in the model alone (D8 and D18 of B19). It is `null` where the session's own agent has no
//!   decision. A request of a worker that has no decision is counted as not priced at the model
//!   decided, and the saving leaves it out (D17 of B19).
//! - **The drift** judges each request: the model that it asked for, as `Cost::asked` gives it,
//!   against the one that answered. A request whose text the build does not read names no model
//!   that answered, and is not judged.

use std::collections::BTreeMap;

use hive_api::contract::router::{
    ComparedCost, CostPrediction, DriftCounts, RouterDecision, RouterRefusal, RouterSessionView,
    WorkerDecision,
};
use hive_api::contract::views::CostSum;
use hive_core::cost::{CostError, Count, Money, PriceTable};
use hive_core::id::SessionId;
use hive_core::placement::{DialSetting, PlacementFields};
use hive_router::contract::NoPlacement;
use hive_router::rules::ways::Why;
use hive_router::shadow::drift::{Drift, Judged, Spellings};
use hive_router::shadow::ledger::Ledger;
use hive_router::shadow::predict::{self, RequestFacts};
use hive_store::projections::cost::Cost;

/// Why the writer of shadow mode took no decision for a session, where it keeps why.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotDecided<'a> {
    /// Why it refused the session, where it did.
    pub refused: Option<&'a NoPlacement>,
    /// Why a launch of the session would wait, where it would.
    pub waits: Option<&'a Why>,
}

impl<'a> From<Option<&'a NoPlacement>> for NotDecided<'a> {
    fn from(refused: Option<&'a NoPlacement>) -> Self {
        Self {
            refused,
            waits: None,
        }
    }
}

/// One request of a session: its facts, and the model it asked for where that is known
/// (`Cost::asked` of B10: the fallback's `from`, else the report that stands).
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// The request as the projection of cost keeps it.
    pub request: RequestFacts<'a>,
    /// The model it asked for.
    pub asked: Option<&'a DialSetting>,
}

/// The requests of a session as the projection of cost keeps them, in the order of their time
/// and then of their ids, each with the model that it asked for: none where the projection holds
/// no request of the session.
pub fn requests_of(cost: &Cost, session: SessionId) -> Vec<Asked<'_>> {
    let Some(chain) = cost.chain(session) else {
        return Vec::new();
    };
    chain
        .requests
        .iter()
        .map(|((at, id), request)| Asked {
            request: RequestFacts::of(*at, request),
            asked: cost.asked(*id),
        })
        .collect()
}

/// The item of `router.sessions` of a session whose start the ledger took: `Ok(None)` where the
/// ledger does not know the session, its agent or its run, and [`CostError::TooLarge`] where a sum
/// is past what the API holds. `not_decided` is why the writer of shadow mode took no decision for the
/// session, where it keeps why. Its requests are those that `cost` keeps, and its prediction is priced with the
/// table that `cost` was made with.
pub fn view_of<'a>(
    ledger: &Ledger,
    session: SessionId,
    not_decided: impl Into<NotDecided<'a>>,
    cost: &Cost,
    spellings: &Spellings,
) -> Result<Option<RouterSessionView>, CostError> {
    view_with(
        ledger,
        session,
        not_decided.into(),
        cost.prices(),
        &requests_of(cost, session),
        spellings,
    )
}

/// The item of a session from its requests, priced again with `prices`, which must be the table
/// that priced their measured cost.
fn view_with(
    ledger: &Ledger,
    session: SessionId,
    not_decided: NotDecided<'_>,
    prices: &PriceTable,
    requests: &[Asked<'_>],
    spellings: &Spellings,
) -> Result<Option<RouterSessionView>, CostError> {
    let Some(facts) = ledger.facts(session) else {
        return Ok(None);
    };
    let harness = match &*facts.found {
        PlacementFields::Observed { harness, .. } | PlacementFields::Chosen { harness, .. } => {
            harness.clone()
        }
    };
    let decided = ledger.decision(session);
    let workers = ledger.workers(session);
    let models: BTreeMap<_, _> = workers
        .iter()
        .map(|(agent, _, decided)| (*agent, &decided.placement.model))
        .collect();
    let decision = match (decided, not_decided.refused) {
        (Some((event, decided)), _) => RouterDecision::Decided {
            event,
            decided: Box::new(decided.clone()),
        },
        (None, Some(NoPlacement::NoHarness { needs, tier })) if needs.is_empty() => {
            RouterDecision::Refused {
                why: RouterRefusal::NoDial {
                    tier: *tier,
                    harness,
                },
            }
        }
        (None, _) => match not_decided.waits {
            Some(why) => RouterDecision::Refused {
                why: RouterRefusal::Waits {
                    file: why.file().map(str::to_owned),
                    said: why.to_string(),
                },
            },
            None => RouterDecision::Undecided,
        },
    };
    let prediction = decided
        .map(|(_, decided)| {
            let sums = predict::of_session(
                prices,
                &decided.placement.model,
                facts.agent,
                &models,
                requests.iter().map(|asked| asked.request),
            );
            Ok::<_, CostError>(CostPrediction {
                cost: CostSum {
                    money: money(sums.predicted)?,
                    unpriced: Count::try_from(sums.predicted_unpriced)?,
                },
                compared: ComparedCost {
                    requests: Count::try_from(sums.compared)?,
                    measured: money(sums.compared_measured)?,
                    predicted: money(sums.compared_predicted)?,
                },
            })
        })
        .transpose()?;
    Ok(Some(
        RouterSessionView::new(
            session,
            facts.agent,
            facts.run,
            facts.project,
            facts.role,
            facts.started_at,
            decision,
            count_of(requests.len())?,
            measured(requests)?,
            prediction,
            Some(drift_of(requests, spellings)?),
        )
        .with_workers(
            workers
                .into_iter()
                .map(|(agent, event, decided)| WorkerDecision::new(agent, event, decided.clone()))
                .collect(),
        ),
    ))
}

/// The measured cost of a session's requests: the sum of those whose cost is known, with the
/// count of the others beside it.
pub fn measured(requests: &[Asked<'_>]) -> Result<CostSum, CostError> {
    let mut sum: u128 = 0;
    let mut unpriced: u64 = 0;
    for asked in requests {
        match asked.request.measured {
            Some(cost) => sum = sum.saturating_add(u128::from(cost.micros())),
            None => unpriced = unpriced.saturating_add(1),
        }
    }
    Ok(CostSum {
        money: money(sum)?,
        unpriced: Count::try_from(unpriced)?,
    })
}

/// The drift of a session's requests, each counted in exactly one of the three counts.
pub fn drift_of(requests: &[Asked<'_>], spellings: &Spellings) -> Result<DriftCounts, CostError> {
    let mut drift = Drift::default();
    for asked in requests {
        drift.add(match asked.request.model {
            Some(answered) => spellings.judge(asked.asked, answered),
            None => Judged::Unjudged,
        });
    }
    let all = u64::try_from(requests.len()).map_err(|_| CostError::TooLarge)?;
    Ok(DriftCounts {
        same: Count::try_from(all.saturating_sub(drift.drifted + drift.unjudged))?,
        drifted: Count::try_from(drift.drifted)?,
        unjudged: Count::try_from(drift.unjudged)?,
    })
}

/// A sum of micro-dollars as money, or the error where it is more than money holds.
pub fn money(micros: u128) -> Result<Money, CostError> {
    Money::from_micros(u64::try_from(micros).map_err(|_| CostError::TooLarge)?)
}

/// A number of requests as a count, or the error where it is more than a count holds.
fn count_of(n: usize) -> Result<Count, CostError> {
    Count::try_from(u64::try_from(n).map_err(|_| CostError::TooLarge)?)
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::cost::{Billing, TokenCountFields, TokenCounts};
    use hive_core::event::placement::Level;
    use hive_core::event::{EventId, EventKey, KindName, agent};
    use hive_core::id::{AgentId, ExternalId};
    use hive_core::placement::Tier;
    use hive_core::time::Timestamp;
    use hive_registry::kinds::project::ProjectPath;
    use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
    use hive_store::projections::cost::day::Zone;
    use hive_testkit::runner::bench;
    use serde_json::{Value, json};

    use super::super::By;
    use super::super::report::{Tree, group, render};

    use super::*;

    fn id(n: u16) -> String {
        format!("019af463-8f9b-7{n:03x}-8203-040506070809")
    }

    fn at(minute: u64) -> String {
        format!("2030-01-07T10:{minute:02}:00.000Z")
    }

    fn time(minute: u64) -> Timestamp {
        at(minute).parse().expect("a time of the test reads")
    }

    fn model(name: &str) -> DialSetting {
        DialSetting::from_reported(name).expect("a model of the test")
    }

    /// The text of an event of the test.
    fn event(n: u16, minute: u64, source: &str, kind: &str, data: Value) -> String {
        json!({
            "id": id(n),
            "at": at(minute),
            "node": id(1),
            "source": source,
            "run": id(10),
            "agent": if kind == "run.started" { Value::Null } else { json!(id(20)) },
            "session": if kind.starts_with("session.") || kind == "placement.decided" { json!(id(30)) } else { Value::Null },
            "turn": null,
            "actor": if kind == "run.started" { json!({ "kind": "person", "person": id(2) }) } else { Value::Null },
            "kind": kind,
            "version": 1,
            "data": data
        })
        .to_string()
    }

    /// The start of a run of the project 3, of its agent `writer`, and of its session on the
    /// harness `hive-fake`, and a shadow decision of `haiku-5.5` for it where `decided`.
    fn log(decided: bool) -> Vec<String> {
        let mut texts = vec![
            event(
                100,
                0,
                "hive",
                "run.started",
                json!({
                    "project": id(3), "name": "ep-9", "trigger": "person", "parent": null, "step": null,
                    "loop": null, "shape": null, "ticket": null, "owner": id(2)
                }),
            ),
            event(
                101,
                0,
                "hive",
                "agent.started",
                json!({
                    "parent": null, "step": null, "template": null, "name": "writer",
                    "role": { "kind": "role", "role": "writer" }, "hosting": "own_session",
                    "brief": null, "worker": null
                }),
            ),
            event(
                102,
                1,
                "hook",
                "session.started",
                json!({
                    "harness": "hive-fake", "workspace": id(4), "harness_id": null
                }),
            ),
        ];
        if decided {
            texts.push(event(103, 1, "hive", "placement.decided", json!({
                "level": "shadow",
                "placement": {
                    "harness": "hive-fake", "node": id(1), "workspace": id(4), "tier": "fast",
                    "model": "haiku-5.5", "effort": null, "account": null,
                    "reason": {
                        "harness": null, "tier": { "kind": "rule", "rule": "texts", "project": id(3) },
                        "downgraded_from": null, "account": null, "node": null, "workspace": null
                    }
                }
            })));
        }
        texts
    }

    /// A request of the session by the agent `by`, answered by the model `answered`, with its
    /// tokens of input and of output.
    fn completed(
        n: u16,
        minute: u64,
        by: Value,
        answered: &str,
        (input, output): (u64, u64),
    ) -> String {
        json!({
            "id": id(n),
            "at": at(minute),
            "node": id(1),
            "source": "hook",
            "run": id(10),
            "agent": by,
            "session": id(30),
            "turn": null,
            "actor": null,
            "kind": "model_request.completed",
            "version": 1,
            "data": {
                "harness_id": null, "model": answered,
                "tokens": { "input": input, "output": output, "cache_read": 0, "cache_write": [] },
                "billing": { "conditions": [], "uses": [] }
            }
        })
        .to_string()
    }

    /// The worker `worker-1` that the harness started natively in the session, as the hooks of
    /// Claude Code write it: an agent of its own, hosted in the session of the agent `writer`,
    /// with no session of its own, under the name `Explore` that the harness reported.
    fn worker() -> (AgentId, String) {
        let harness_id = ExternalId::try_from("worker-1".to_owned()).expect("an id of a harness");
        let key = EventKey {
            session: session(),
            kind: KindName::of::<agent::Started>(),
            harness_id: harness_id.clone(),
        };
        let worker = AgentId::worker(session(), &harness_id);
        let started = json!({
            "id": EventId::derived(&key),
            "at": at(2),
            "node": id(1),
            "source": "hook",
            "run": id(10),
            "agent": worker,
            "session": null,
            "turn": null,
            "actor": null,
            "kind": "agent.started",
            "version": 1,
            "data": {
                "parent": id(20), "step": null, "template": null, "name": "explore",
                "role": { "kind": "reported", "name": "Explore" }, "hosting": "in_session",
                "brief": null, "worker": { "session": id(30), "harness_id": "worker-1" }
            }
        })
        .to_string();
        (worker, started)
    }

    /// The projection of cost of a log, made with a table of prices.
    fn cost_of(texts: &[String], prices: PriceTable) -> Cost {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(time(0), [7; 10])));
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let mut cost = Cost::new(prices, Zone::utc());
        rebuild(&mut cost, &store.reader()).expect("the store in memory reads");
        cost
    }

    fn ledger(texts: &[String]) -> Ledger {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(time(0), [7; 10])));
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let mut ledger = Ledger::new();
        rebuild(&mut ledger, &store.reader()).expect("the store in memory reads");
        ledger
    }

    fn tokens(input: u64, output: u64) -> TokenCounts {
        TokenCounts::new(TokenCountFields {
            input: Count::try_from(input).expect("a count of the test"),
            output: Count::try_from(output).expect("a count of the test"),
            cache_read: Count::ZERO,
            cache_write: Vec::new(),
        })
        .expect("tokens of the test")
    }

    fn session() -> SessionId {
        id(30).parse().expect("an id of the test")
    }

    #[test]
    fn measured_counts_an_unknown_cost_apart() {
        let (none, billing) = (tokens(0, 0), Billing::NONE);
        let request = |measured: Option<u64>| Asked {
            request: RequestFacts {
                at: time(2),
                agent: None,
                model: None,
                tokens: &none,
                billing: &billing,
                measured: measured.map(|micros| Money::from_micros(micros).expect("an amount")),
            },
            asked: None,
        };
        assert_eq!(
            measured(&[request(Some(250)), request(None), request(Some(0))]),
            Ok(CostSum {
                money: Money::from_micros(250).expect("an amount"),
                unpriced: Count::try_from(1).expect("a count"),
            }),
            "a request of unknown cost is counted beside the sum and never as nothing"
        );
        assert_eq!(money(u128::from(u64::MAX)), Err(CostError::TooLarge));
    }

    #[test]
    fn a_decided_session_shows_its_decision_its_prediction_and_its_drift() {
        let prices = bench::prices(Timestamp::MIN);
        let billing = Billing::NONE;
        let (opus, sonnet) = (model("opus-5.5"), model("sonnet-5.5"));
        let spellings = Spellings::of_models(&[vec![opus.clone()], vec![sonnet.clone()]]);
        let (big, small, none) = (tokens(100_000, 20_000), tokens(10_000, 2_000), tokens(0, 0));
        let priced = |model: &DialSetting, tokens: &TokenCounts| {
            prices
                .cost(model, time(2), tokens, &billing)
                .expect("the kit prices it")
        };
        let requests = [
            // Asked for opus, answered by opus.
            Asked {
                request: RequestFacts {
                    at: time(2),
                    agent: None,
                    model: Some(&opus),
                    tokens: &big,
                    billing: &billing,
                    measured: Some(priced(&opus, &big)),
                },
                asked: Some(&opus),
            },
            // Asked for sonnet, answered by opus: a fallback.
            Asked {
                request: RequestFacts {
                    at: time(2),
                    agent: None,
                    model: Some(&opus),
                    tokens: &small,
                    billing: &billing,
                    measured: Some(priced(&opus, &small)),
                },
                asked: Some(&sonnet),
            },
            // A request whose text this build does not read.
            Asked {
                request: RequestFacts {
                    at: time(2),
                    agent: None,
                    model: None,
                    tokens: &none,
                    billing: &billing,
                    measured: None,
                },
                asked: None,
            },
        ];
        let view = view_with(
            &ledger(&log(true)),
            session(),
            NotDecided::default(),
            &prices,
            &requests,
            &spellings,
        )
        .expect("the sums fit")
        .expect("the ledger knows the session");
        let haiku = model("haiku-5.5");
        let RouterDecision::Decided { event, decided } = &view.decision else {
            panic!("the session is decided: {:?}", view.decision);
        };
        assert_eq!(*event, id(103).parse().expect("an id"));
        assert_eq!(
            (decided.level, &decided.placement.model),
            (Level::Shadow, &haiku)
        );
        assert_eq!(
            (view.agent, view.run, view.project, view.started_at),
            (
                id(20).parse().expect("an id"),
                id(10).parse().expect("an id"),
                id(3).parse().expect("an id"),
                time(1)
            )
        );
        let measured_money = priced(&opus, &big).micros() + priced(&opus, &small).micros();
        let predicted_money = priced(&haiku, &big).micros() + priced(&haiku, &small).micros();
        assert_eq!(view.requests, Count::try_from(3).expect("a count"));
        assert_eq!(
            view.measured,
            CostSum {
                money: Money::from_micros(measured_money).expect("an amount"),
                unpriced: Count::try_from(1).expect("a count")
            }
        );
        assert_eq!(
            view.prediction,
            Some(CostPrediction {
                cost: CostSum {
                    money: Money::from_micros(predicted_money).expect("an amount"),
                    unpriced: Count::try_from(1).expect("a count")
                },
                compared: ComparedCost {
                    requests: Count::try_from(2).expect("a count"),
                    measured: Money::from_micros(measured_money).expect("an amount"),
                    predicted: Money::from_micros(predicted_money).expect("an amount"),
                },
            }),
            "each request priced again at the model decided by the one function, and the unread one counted apart on both sides"
        );
        assert_eq!(
            view.drift,
            Some(DriftCounts {
                same: Count::try_from(1).expect("a count"),
                drifted: Count::try_from(1).expect("a count"),
                unjudged: Count::try_from(1).expect("a count"),
            }),
            "each request is counted in exactly one of the three"
        );
    }

    #[test]
    fn a_refused_session_reads_as_no_dial_with_the_harness_of_the_session() {
        let prices = bench::prices(Timestamp::MIN);
        let ledger = ledger(&log(false));
        let spellings = Spellings::default();
        let view = |refused: Option<&NoPlacement>| {
            view_with(&ledger, session(), refused.into(), &prices, &[], &spellings)
                .expect("the sums fit")
                .expect("the ledger knows the session")
        };
        let no_dial = NoPlacement::NoHarness {
            needs: Vec::new(),
            tier: Tier::Deep,
        };
        let refused = view(Some(&no_dial));
        assert_eq!(
            refused.decision,
            RouterDecision::Refused {
                why: RouterRefusal::NoDial {
                    tier: Tier::Deep,
                    harness: "hive-fake".parse().expect("a harness")
                }
            }
        );
        assert_eq!(
            refused.prediction, None,
            "a refused session has no prediction"
        );
        // A harness that lacks what the request needs is no missing dial, though the refusal
        // has the same name.
        let lacks = NoPlacement::NoHarness {
            needs: vec![hive_adapter::Capability::Interrupt],
            tier: Tier::Deep,
        };
        for other in [
            None,
            Some(&lacks),
            Some(&NoPlacement::NoNode),
            Some(&NoPlacement::OverBudget),
        ] {
            assert_eq!(
                view(other).decision,
                RouterDecision::Undecided,
                "no refusal but no dial of the tier reads as no_dial: {other:?}"
            );
        }
        assert_eq!(
            view_with(
                &ledger,
                id(31).parse().expect("an id"),
                NotDecided::default(),
                &prices,
                &[],
                &spellings
            ),
            Ok(None),
            "a session that the ledger does not know has no item"
        );
    }

    /// A session whose launch would wait reads as refused with the words of the reason and the file to mend,
    /// or none where no single file is at fault. A decision that the log holds stands before it.
    #[test]
    fn a_session_whose_launch_would_wait_says_why() {
        let prices = bench::prices(Timestamp::MIN);
        let spellings = Spellings::default();
        let view = |decided: bool, why: &Why| {
            let waits = NotDecided {
                refused: None,
                waits: Some(why),
            };
            view_with(
                &ledger(&log(decided)),
                session(),
                waits,
                &prices,
                &[],
                &spellings,
            )
            .expect("the sums fit")
            .expect("the ledger knows the session")
            .decision
        };
        let parent = ProjectPath::new("clients").expect("a path");
        let gone = Why::Moved {
            project: parent.clone(),
            now: hive_router::rules::stood::Now::Gone,
        };
        for (why, file) in [
            (
                Why::NeverLoaded {
                    file: "router.toml".to_owned(),
                },
                Some("router.toml"),
            ),
            (
                Why::Unknown {
                    file: "project.toml".to_owned(),
                },
                Some("project.toml"),
            ),
            (Why::Undeclared { parent }, None),
            (Why::Disagree, None),
            (gone, None),
        ] {
            assert_eq!(
                view(false, &why),
                RouterDecision::Refused {
                    why: RouterRefusal::Waits {
                        file: file.map(str::to_owned),
                        said: why.to_string(),
                    }
                }
            );
            assert!(matches!(view(true, &why), RouterDecision::Decided { .. }));
        }
    }

    /// The shadow decision of the worker `worker` hosted in the session, to the model `model`,
    /// under the event `n`: a `placement.decided` of the session whose agent is the worker.
    fn worker_decided(n: u16, worker: AgentId, model: &str) -> String {
        let text = event(
            n,
            2,
            "hive",
            "placement.decided",
            json!({
                "level": "shadow",
                "placement": {
                    "harness": "hive-fake", "node": id(1), "workspace": id(4), "tier": "bulk",
                    "model": model, "effort": null, "account": null,
                    "reason": {
                        "harness": null, "tier": { "kind": "rule", "rule": "explorers", "project": null },
                        "downgraded_from": null, "account": null, "node": null, "workspace": null
                    }
                }
            }),
        );
        text.replace(
            &format!(r#""agent":"{}""#, id(20)),
            &format!(r#""agent":"{worker}""#),
        )
    }

    /// A worker that the harness started in the session, as Claude Code starts its native
    /// workers, has a decision of its own, and its requests stand in the session
    /// (`docs/concepts/router.md`, "Shadow mode"): the item gives the worker's decision beside the
    /// session's, and prices the worker's requests at the worker's own decision and the requests of
    /// the session's own agent at the session's. Before the worker is decided, its requests are
    /// priced at no decided model, so they count apart on the predicted side and the saving leaves
    /// them out.
    #[test]
    fn the_requests_of_a_worker_hosted_in_the_session_are_priced_at_its_own_decision() {
        let prices = bench::prices(Timestamp::MIN);
        let (worker, started) = worker();
        let mut texts = log(true);
        texts.push(started);
        texts.push(completed(
            110,
            3,
            json!(id(20)),
            "opus-5.5",
            (100_000, 20_000),
        ));
        texts.push(completed(
            111,
            4,
            json!(worker),
            "haiku-5.5",
            (100_000, 20_000),
        ));
        texts.push(completed(
            112,
            5,
            json!(worker),
            "haiku-5.5",
            (100_000, 20_000),
        ));
        let cost = cost_of(&texts, prices.clone());
        assert_eq!(
            requests_of(&cost, session()).len(),
            3,
            "the worker's requests stand in the session"
        );
        let view = view_of(
            &ledger(&texts),
            session(),
            None,
            &cost,
            &Spellings::default(),
        )
        .expect("the sums fit")
        .expect("the ledger knows the session");
        let big = tokens(100_000, 20_000);
        let at = |name: &str| {
            prices
                .cost(&model(name), time(3), &big, &Billing::NONE)
                .expect("the kit prices it")
                .micros()
        };
        let micros = |amount: u64| Money::from_micros(amount).expect("an amount");
        let count = |n: u64| Count::try_from(n).expect("a count");
        assert_eq!(view.requests, count(3));
        assert_eq!(
            view.measured,
            CostSum {
                money: micros(at("opus-5.5") + 2 * at("haiku-5.5")),
                unpriced: count(0)
            }
        );
        assert_eq!(
            view.prediction,
            Some(CostPrediction {
                cost: CostSum {
                    money: micros(at("haiku-5.5")),
                    unpriced: count(2)
                },
                compared: ComparedCost {
                    requests: count(1),
                    measured: micros(at("opus-5.5")),
                    predicted: micros(at("haiku-5.5")),
                },
            }),
            "the host's request at the host's decision, and the worker's two at none while it has none"
        );
        assert_eq!(view.workers, [], "no worker is decided yet");

        texts.push(worker_decided(113, worker, "sonnet-5.5"));
        let view = view_of(
            &ledger(&texts),
            session(),
            None,
            &cost,
            &Spellings::default(),
        )
        .expect("the sums fit")
        .expect("the ledger knows the session");
        let RouterDecision::Decided { event, .. } = &view.decision else {
            panic!("the session is decided: {:?}", view.decision);
        };
        assert_eq!(
            *event,
            id(103).parse::<EventId>().expect("an id"),
            "the session's own decision stays the host's"
        );
        assert_eq!(
            view.workers
                .iter()
                .map(|decision| (
                    decision.agent,
                    decision.event,
                    decision.decided.placement.model.clone()
                ))
                .collect::<Vec<_>>(),
            [(
                worker,
                id(113).parse::<EventId>().expect("an id"),
                model("sonnet-5.5")
            )],
            "the worker's decision stands beside the session's"
        );
        assert_eq!(
            view.prediction,
            Some(CostPrediction {
                cost: CostSum {
                    money: micros(at("haiku-5.5") + 2 * at("sonnet-5.5")),
                    unpriced: count(0)
                },
                compared: ComparedCost {
                    requests: count(3),
                    measured: micros(at("opus-5.5") + 2 * at("haiku-5.5")),
                    predicted: micros(at("haiku-5.5") + 2 * at("sonnet-5.5")),
                },
            }),
            "the host's request at the host's decision, and the worker's two at the worker's"
        );
    }

    /// A session decided to a dial whose model the table does not price, as the alias `haiku` of
    /// the sketch of the router page, has a prediction that compares no request: the report shows
    /// no predicted cost and no saving for it, and never a prediction of nothing.
    #[test]
    fn a_decided_model_that_the_table_does_not_price_shows_no_prediction() {
        let prices = bench::prices(Timestamp::MIN);
        let texts: Vec<String> = log(true)
            .into_iter()
            .map(|text| text.replace("\"model\":\"haiku-5.5\"", "\"model\":\"haiku\""))
            .chain([completed(
                110,
                3,
                json!(id(20)),
                "opus-5.5",
                (100_000, 20_000),
            )])
            .collect();
        assert!(
            texts
                .iter()
                .any(|text| text.contains("\"model\":\"haiku\""))
        );
        let cost = cost_of(&texts, prices);
        let view = view_of(
            &ledger(&texts),
            session(),
            None,
            &cost,
            &Spellings::default(),
        )
        .expect("the sums fit")
        .expect("the ledger knows the session");
        let prediction = view.prediction.expect("a decided session has a prediction");
        assert_eq!(
            (prediction.compared.requests, prediction.cost.unpriced),
            (Count::ZERO, Count::try_from(1).expect("a count"))
        );
        let tree = Tree::default();
        let mut shown = Vec::new();
        render(&group(&[view], By::Rule, &tree), &tree, &mut shown).expect("written");
        let shown = String::from_utf8(shown).expect("text");
        let row = shown.lines().nth(1).expect("the row of the rule");
        let cells: Vec<&str> = row.split_whitespace().collect();
        assert_eq!(cells[cells.len() - 2..], ["none", "none"], "{shown}");
    }

    /// The prediction is priced with the table that the projection of cost priced the measured
    /// cost with, so that the two sides differ in the model alone (D8 and D18 of B19): a table
    /// that prices no request of the session as it ran prices none of them at the model decided
    /// either.
    #[test]
    fn the_prediction_is_priced_with_the_table_of_the_projection_of_cost() {
        let texts: Vec<String> = log(true)
            .into_iter()
            .chain([completed(
                110,
                3,
                json!(id(20)),
                "opus-5.5",
                (100_000, 20_000),
            )])
            .collect();
        let count = |n: u64| Count::try_from(n).expect("a count");
        for (prices, priced) in [
            (bench::prices(Timestamp::MIN), true),
            (bench::prices(time(10)), false),
        ] {
            let cost = cost_of(&texts, prices.clone());
            let view = view_of(
                &ledger(&texts),
                session(),
                None,
                &cost,
                &Spellings::default(),
            )
            .expect("the sums fit")
            .expect("the ledger knows the session");
            let prediction = view.prediction.expect("a decided session has a prediction");
            let at_haiku = prices
                .cost(
                    &model("haiku-5.5"),
                    time(3),
                    &tokens(100_000, 20_000),
                    &Billing::NONE,
                )
                .ok();
            assert_eq!(at_haiku.is_some(), priced);
            assert_eq!(
                (
                    view.measured.unpriced,
                    prediction.cost.unpriced,
                    prediction.cost.money,
                    prediction.compared.requests
                ),
                if priced {
                    (count(0), count(0), at_haiku.expect("priced"), count(1))
                } else {
                    (count(1), count(1), Money::ZERO, count(0))
                },
                "both sides by the one table, which prices the request: {priced}"
            );
        }
    }
}
