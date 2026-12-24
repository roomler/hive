//! The part of the check that holds the items of the list of the router, `router.sessions`, to the
//! seed log and to what every item holds. The narrowing and the walk hold which sessions a list
//! gives and in what order; this part holds what each item says.
//!
//! # What the seed log says of an item
//!
//! At the last checkpoint, with no narrowing, the list holds every session of the seed log once,
//! in the order of `sessions.list`. Of each it holds its agent, its run, its project, its start,
//! its requests and its measured cost as the view of the session gives them, its role as the view
//! of its agent gives it, and its decision:
//!
//! - where the log holds a `placement.decided` of the session whose agent is the agent of the
//!   session, `decided` with the first of them, the earliest by `at` and of those at the same `at`
//!   the one with the least event id, its id and its record as `placements.list` shows them;
//! - where it holds none, `undecided`, or `refused`: a refusal reflects the policy that the server
//!   holds when it answers and is no fact of the log (`RouterDecision::Refused`), so the check
//!   takes either. What a refusal says of the session is a fact of the log, though: the harness
//!   of `no_dial` is the harness of the session, as its placement gives it. A kind, or a reason of
//!   a refusal, of a later revision is none that a server of this one gives.
//!
//! and the decisions of the workers hosted in it, `workers`: for each other agent that a
//! `placement.decided` of the session is for, the first of its decisions as above, with its agent,
//! its id and its record, in the order of the ids of the agents. A session whose log decided no
//! worker has none.
//!
//! # What every item holds
//!
//! Whatever the server knows of the requests of a session, every item holds five rules: no
//! `prediction` where the decision is not `decided`; the three counts of `drift` add up to
//! `requests`; `compared.requests` and `cost.unpriced` of a prediction are each at most
//! `requests`; and the agents of `workers` are in order, each once, and none is the agent of the
//! session. The mock gives no prediction and no drift, since a golden log holds no request one
//! by one, so the tests of this module hold the rules on items made by hand.
//!
//! # The example
//!
//! A prediction and a drift are what a server makes of the requests, and no fact of a golden log.
//! The example of the route holds the mock's, `null`, and the check takes a server's own in their
//! place there ([`made`]): the rules above hold them, and the example holds the rest. A refusal is
//! no fact of the log either: where the example's item is `undecided` and the server's is
//! `refused`, the check takes the server's decision there as well, and holds it against the log
//! as above. So a server whose policy refuses a session that the log decided nothing for passes
//! both parts, as the part above says.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value;

use hive_api::contract::router::{
    RouterDecision, RouterRefusal, RouterSessionPage, RouterSessionView, WorkerDecision,
};
use hive_api::contract::views::PlacementView;
use hive_core::cost::Count;
use hive_core::id::AgentId;

use super::super::golden::Views;
use super::narrowing::last_views;
use super::{Check, Whole};

impl Check {
    /// The list of the router at the last checkpoint with no narrowing, each item held to the seed
    /// log and to the rules of every item (the module doc of `check/router.rs`). A server that does
    /// not serve the router is held to `501 not_built` by the refusals in its place.
    pub(super) fn router(&mut self, whole: &Whole) {
        if !self.serves("router.sessions") {
            return;
        }
        let place = "the items of router.sessions, GET /v1/router/sessions";
        let views = match last_views(whole) {
            Ok((views, _)) => views,
            Err(why) => {
                self.fail(place, why);
                return;
            }
        };
        let Some((page, _)) =
            self.get::<RouterSessionPage>(place, "/v1/router/sessions?limit=1000")
        else {
            return;
        };
        for why in held(&page.items, views) {
            self.fail(place, why);
        }
    }
}

/// What is wrong with the items of the list of the router against the views of the seed log at
/// its last checkpoint, each in a sentence: the sessions, each with what the log says of it, and
/// the rules of every item (the module doc of `check/router.rs`).
pub(super) fn held(items: &[RouterSessionView], views: &Views) -> Vec<String> {
    let mut wrong = Vec::new();
    let got: Vec<String> = items.iter().map(|item| item.session.to_string()).collect();
    let want: Vec<String> = views
        .sessions
        .iter()
        .map(|view| view.session.id.to_string())
        .collect();
    if got != want {
        wrong.push(format!(
            "the list gives the sessions {got:?}, where the seed log holds {want:?}: one item for each session that the server knows, newest first, as sessions.list orders them"
        ));
    }
    for item in items {
        let mut said = rules(item);
        said.extend(logged(item, views));
        wrong.extend(
            said.into_iter()
                .map(|why| format!("the session {}: {why}", item.session)),
        );
    }
    wrong
}

/// What is wrong with an item by the rules that every item holds, whatever the server knows of the
/// requests of its session, each in a sentence.
pub(super) fn rules(item: &RouterSessionView) -> Vec<String> {
    let mut wrong = Vec::new();
    let requests = item.requests;
    if let Some(prediction) = &item.prediction {
        if !matches!(item.decision, RouterDecision::Decided { .. }) {
            wrong.push(format!(
                "prediction is {prediction:?} where the decision is {:?}: a session that the router decided nothing for has no prediction (RouterSessionView::prediction)",
                item.decision
            ));
        }
        if prediction.compared.requests > requests {
            wrong.push(format!(
                "prediction.compared.requests is {:?}, more than the requests of the session, {requests:?}: the requests priced on both sides are some of them (ComparedCost::requests)",
                prediction.compared.requests
            ));
        }
        if prediction.cost.unpriced > requests {
            wrong.push(format!(
                "prediction.cost.unpriced is {:?}, more than the requests of the session, {requests:?}: the requests that cannot be priced at the model decided are some of them (CostPrediction::cost)",
                prediction.cost.unpriced
            ));
        }
    }
    if let Some(drift) = &item.drift {
        let counted = [drift.same, drift.drifted, drift.unjudged]
            .into_iter()
            .try_fold(Count::ZERO, Count::checked_add);
        if counted.as_ref().ok() != Some(&requests) {
            wrong.push(format!(
                "drift is {drift:?}, whose counts add up to {counted:?}, where they add up to the requests of the session, {requests:?}: every request is counted in exactly one of the three (DriftCounts)"
            ));
        }
    }
    let agents: Vec<_> = item.workers.iter().map(|worker| worker.agent).collect();
    if agents.windows(2).any(|pair| pair[0] >= pair[1]) || agents.contains(&item.agent) {
        wrong.push(format!(
            "workers name the agents {agents:?}, where they are in the order of their ids, each once, and none is the agent of the session, {}: the decisions of the workers hosted in the session (RouterSessionView::workers)",
            item.agent
        ));
    }
    wrong
}

/// What is wrong with an item against what the seed log says of its session, each in a sentence.
/// A session that the log does not hold is named by [`held`], and gives nothing here.
fn logged(item: &RouterSessionView, views: &Views) -> Vec<String> {
    let mut wrong = Vec::new();
    let Some(session) = views
        .sessions
        .iter()
        .find(|view| view.session.id == item.session)
    else {
        return wrong;
    };
    let role = views
        .agents
        .iter()
        .find(|agent| agent.agent.id == session.session.agent)
        .and_then(|agent| agent.agent.role.clone());
    differ(&mut wrong, "agent", &item.agent, &session.session.agent);
    differ(&mut wrong, "run", &item.run, &session.run);
    differ(&mut wrong, "project", &item.project, &session.project);
    differ(
        &mut wrong,
        "started_at",
        &item.started_at,
        &session.session.started_at,
    );
    differ(&mut wrong, "requests", &item.requests, &session.requests);
    differ(&mut wrong, "measured", &item.measured, &session.cost);
    differ(&mut wrong, "role", &item.role, &role);
    let mut firsts: BTreeMap<AgentId, &PlacementView> = BTreeMap::new();
    for placement in views
        .placements
        .iter()
        .filter(|placement| placement.session == item.session)
    {
        let held = firsts.entry(placement.agent).or_insert(placement);
        if (placement.at, placement.event) < (held.at, held.event) {
            *held = placement;
        }
    }
    let first = firsts.remove(&session.session.agent);
    let workers: Vec<WorkerDecision> = firsts
        .into_values()
        .map(|placement| {
            WorkerDecision::new(placement.agent, placement.event, placement.decided.clone())
        })
        .collect();
    if item.workers != workers {
        let want: Vec<String> = workers
            .iter()
            .map(|worker| format!("{} in {}", worker.agent, worker.event))
            .collect();
        wrong.push(format!(
            "workers are {:?}, where the seed log decided the workers hosted in the session {want:?}: for each agent other than the agent of the session that a placement.decided of the session is for, the first of them, the earliest by at and then the least event id, in the order of the ids of the agents (RouterSessionView::workers)",
            item.workers
        ));
    }
    match (first, &item.decision) {
        (Some(first), decision) => {
            let want = RouterDecision::Decided {
                event: first.event,
                decided: Box::new(first.decided.clone()),
            };
            if *decision != want {
                wrong.push(format!(
                    "the decision is {decision:?}, where the seed log decided for the session in the event {}, the first of its placement.decided whose agent is the agent of the session, the earliest by at and then the least event id: decided, with that event and its record as placements.list shows them (RouterDecision::Decided)",
                    first.event
                ));
            }
        }
        (
            None,
            decision @ RouterDecision::Refused {
                why: RouterRefusal::NoDial { harness, .. },
            },
        ) => {
            let want = session.session.placement.harness();
            if harness != want {
                wrong.push(format!(
                    "the decision is {decision:?}, where the seed log gives the session the harness {want:?}: the harness of no_dial is the harness of the session, as its placement in sessions.list gives it (RouterRefusal::NoDial)"
                ));
            }
        }
        (
            None,
            decision @ RouterDecision::Refused {
                why: RouterRefusal::Waits { file, said },
            },
        ) => {
            let blank = |text: &str| text.trim().is_empty();
            if blank(said) || file.as_deref().is_some_and(blank) {
                wrong.push(format!(
                    "the decision is {decision:?}: waits says why in words and names the file to mend, or null where no single file is at fault (RouterRefusal::Waits)"
                ));
            }
        }
        (
            None,
            decision @ RouterDecision::Refused {
                why: RouterRefusal::Other,
            },
        ) => wrong.push(format!(
            "the decision is {decision:?}: a reason of a later revision is no reason that a server of this one gives (RouterRefusal)"
        )),
        (None, RouterDecision::Undecided) => {}
        (None, decision) => wrong.push(format!(
            "the decision is {decision:?}, where the seed log holds no placement.decided of the session for its agent: undecided, or refused where the policy of the server refuses it (RouterDecision)"
        )),
    }
    wrong
}

/// Adds a sentence to `wrong` where a field of an item is not what the seed log gives.
fn differ<T: PartialEq + fmt::Debug>(wrong: &mut Vec<String>, name: &str, got: &T, want: &T) {
    if got != want {
        wrong.push(format!(
            "{name} is {got:?}, where the seed log gives {want:?}, as sessions.list and agents.list show it"
        ));
    }
}

/// The answer of the example of `router.sessions` as a server gives it that makes its own
/// predictions and drift and holds a policy of its own: the example's, with the `prediction` and
/// the `drift` of each item taken from the item of `got` in the same place, and its `decision`
/// where the example's is `undecided` and that of `got` is `refused`. What a server makes of the
/// requests and what its policy refuses are no facts of a golden log: the rules of every item hold
/// the first, and [`held`] holds a refusal against the log (the module doc of `check/router.rs`).
pub(super) fn made(example: &Value, got: &Value) -> Value {
    let mut want = example.clone();
    let made = got["items"].as_array();
    if let (Some(items), Some(made)) = (want.get_mut("items").and_then(Value::as_array_mut), made) {
        for (item, made) in items.iter_mut().zip(made) {
            for name in ["prediction", "drift"] {
                if let (Some(slot), Some(value)) = (item.get_mut(name), made.get(name)) {
                    slot.clone_from(value);
                }
            }
            if item["decision"]["kind"] == "undecided" && made["decision"]["kind"] == "refused" {
                item["decision"].clone_from(&made["decision"]);
            }
        }
    }
    want
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use hive_api::contract::router::{ComparedCost, CostPrediction, DriftCounts};
    use hive_api::contract::views::CostSum;
    use hive_core::cost::Money;
    use hive_core::event::placement::Level;
    use hive_core::name::HarnessName;

    use super::*;
    use crate::mock_api::check::{Example, examples, read_examples};
    use crate::mock_api::seed;
    use crate::mock_api::serve::tests::{decided_thrice, with_workers};

    /// A change to an item that breaks one of its facts or rules.
    type Change<'a> = Box<dyn Fn(&mut RouterSessionView) + 'a>;

    /// The views of the last checkpoint of the seed log.
    fn seed_views() -> Views {
        seed::views()
            .checkpoints
            .pop()
            .expect("the seed log has a checkpoint")
            .views
    }

    /// The items that a server of `views` gives, made here by hand: each session with its agent's
    /// role and the decision that `decide` gives it, and no prediction and no drift.
    fn made_by_hand(
        views: &Views,
        decide: impl Fn(&RouterSessionView) -> RouterDecision,
    ) -> Vec<RouterSessionView> {
        views
            .sessions
            .iter()
            .map(|view| {
                let mut item = RouterSessionView::new(
                    view.session.id,
                    view.session.agent,
                    view.run,
                    view.project,
                    views
                        .agents
                        .iter()
                        .find(|agent| agent.agent.id == view.session.agent)
                        .and_then(|agent| agent.agent.role.clone()),
                    view.session.started_at,
                    RouterDecision::Undecided,
                    view.requests,
                    view.cost,
                    None,
                    None,
                );
                item.decision = decide(&item);
                item
            })
            .collect()
    }

    /// The items of the seed log: the one decision that the log holds of a session for its agent,
    /// or none. The seed log decides no worker hosted in a session.
    fn seed_items(views: &Views) -> Vec<RouterSessionView> {
        made_by_hand(views, |item| of_the_log(views, item))
    }

    /// The decision that the log holds of the session of an item for its agent, or none.
    fn of_the_log(views: &Views, item: &RouterSessionView) -> RouterDecision {
        views
            .placements
            .iter()
            .find(|placement| placement.session == item.session && placement.agent == item.agent)
            .map_or(RouterDecision::Undecided, |placement| {
                RouterDecision::Decided {
                    event: placement.event,
                    decided: Box::new(placement.decided.clone()),
                }
            })
    }

    fn count(n: u64) -> Count {
        Count::new(n).expect("a count of the test")
    }

    fn money(n: u64) -> Money {
        Money::from_micros(n).expect("an amount of the test")
    }

    /// Whether one of `wrong` names `what`.
    fn names(wrong: &[String], what: &str) -> bool {
        wrong.iter().any(|why| why.contains(what))
    }

    #[test]
    fn the_items_of_the_seed_log_pass_and_each_fact_of_the_log_that_an_item_gets_wrong_is_named() {
        let views = seed_views();
        let right = seed_items(&views);
        assert!(
            right
                .iter()
                .any(|item| matches!(item.decision, RouterDecision::Decided { .. }))
                && right
                    .iter()
                    .any(|item| item.decision == RouterDecision::Undecided),
            "the seed log holds a session that the router decided for and one that it did not: {right:?}"
        );
        assert_eq!(held(&right, &views), Vec::<String>::new());
        // The item that the router decided for in shadow mode, whose session asked a model, each
        // fact changed to that of a session of another run.
        let at = right
            .iter()
            .position(|item| {
                matches!(&item.decision, RouterDecision::Decided { decided, .. }
                    if decided.level == Level::Shadow)
            })
            .expect("the seed log has a session that the router decided for in shadow mode");
        let other = right
            .iter()
            .find(|item| item.run != right[at].run)
            .expect("the seed log has sessions of two runs");
        let breaks: Vec<(&str, Change<'_>)> = vec![
            ("agent is", Box::new(|item| item.agent = other.agent)),
            ("run is", Box::new(|item| item.run = other.run)),
            ("project is", Box::new(|item| item.project = other.project)),
            (
                "started_at is",
                Box::new(|item| item.started_at = other.started_at),
            ),
            ("requests is", Box::new(|item| item.requests = Count::ZERO)),
            (
                "measured is",
                Box::new(|item| item.measured = CostSum::default()),
            ),
            ("role is", Box::new(|item| item.role = None)),
            (
                "the decision is",
                Box::new(|item| item.decision = RouterDecision::Undecided),
            ),
        ];
        for (what, change) in breaks {
            let mut items = right.clone();
            change(&mut items[at]);
            let wrong = held(&items, &views);
            assert!(
                names(&wrong, what),
                "an item that is not what the seed log gives there fails with a sentence that starts {what:?}, where held() in check/router.rs gives {wrong:?}"
            );
        }
        let hollow = made_by_hand(&views, |_| RouterDecision::Undecided)
            .into_iter()
            .map(|mut item| {
                item.role = None;
                item.requests = Count::ZERO;
                item.measured = CostSum::default();
                item
            })
            .collect::<Vec<_>>();
        let wrong = held(&hollow, &views);
        for what in ["the decision is", "requests is", "measured is", "role is"] {
            assert!(
                names(&wrong, what),
                "a server that gives every session as undecided, of no request, at no cost and of no role fails by {what}, where held() gives {wrong:?}"
            );
        }
        let undecided = right
            .iter()
            .position(|item| item.decision == RouterDecision::Undecided)
            .expect("the seed log has a session that the router did not decide for");
        let harness = views
            .sessions
            .iter()
            .find(|view| view.session.id == right[undecided].session)
            .map(|view| view.session.placement.harness().clone())
            .expect("the session that the router did not decide for is a session of the log");
        let no_dial = |harness| RouterDecision::Refused {
            why: RouterRefusal::NoDial {
                tier: hive_core::placement::Tier::Deep,
                harness,
            },
        };
        let mut refused = right.clone();
        refused[undecided].decision = no_dial(harness.clone());
        assert_eq!(
            held(&refused, &views),
            Vec::<String>::new(),
            "a refusal reflects the policy of the server and is no fact of the log, so a session that the log decided nothing for may read as refused"
        );
        let elsewhere: HarnessName = if harness.as_str() == "codex" {
            "claude-code"
        } else {
            "codex"
        }
        .parse()
        .expect("a text of the test reads as a harness");
        refused[undecided].decision = no_dial(elsewhere);
        let wrong = held(&refused, &views);
        assert!(
            names(&wrong, "the harness of no_dial"),
            "a refusal no_dial names the harness of the session, as its placement gives it, where held() in check/router.rs gives {wrong:?}"
        );
        let waits = |file: Option<&str>, said: &str| RouterDecision::Refused {
            why: RouterRefusal::Waits {
                file: file.map(str::to_owned),
                said: said.to_owned(),
            },
        };
        for (file, said, right) in [
            (Some("router.toml"), "it never loaded", true),
            (None, "the project files disagree", true),
            (None, "", false),
            (Some(" "), "it never loaded", false),
        ] {
            refused[undecided].decision = waits(file, said);
            let wrong = held(&refused, &views);
            assert_eq!(
                wrong.is_empty(),
                right,
                "a session that waits says why, and names a file or none, where held() in check/router.rs gives {wrong:?} for {file:?} and {said:?}"
            );
        }
        let mut later = right.clone();
        later[undecided].decision = RouterDecision::Other;
        assert!(
            names(&held(&later, &views), "the decision is"),
            "a kind of a later revision is no kind that a server of this one gives"
        );
        let mut later_why = right.clone();
        later_why[undecided].decision = RouterDecision::Refused {
            why: RouterRefusal::Other,
        };
        assert!(
            names(&held(&later_why, &views), "a reason of a later revision"),
            "a reason of a refusal of a later revision is no reason that a server of this one gives"
        );
        let mut turned = right.clone();
        turned.reverse();
        let mut short = right.clone();
        short.pop();
        for (items, how) in [(turned, "in another order"), (short, "with one left out")] {
            assert!(
                names(&held(&items, &views), "the list gives the sessions"),
                "a list that gives the sessions of the seed log {how} fails"
            );
        }
    }

    #[test]
    fn an_item_is_held_to_the_first_decision_of_its_session_where_the_log_holds_more() {
        let (views, session, first) = decided_thrice();
        let RouterDecision::Decided { decided, .. } = &first else {
            panic!("the first decision of the session decided three times is a decision");
        };
        let at = |event: &str| {
            let item = made_by_hand(&views, |item| {
                if item.session == session {
                    RouterDecision::Decided {
                        event: format!("01a24a9e-f0a0-700e-8009-0000000000{event}")
                            .parse()
                            .expect("an id of the test reads as an event id"),
                        decided: decided.clone(),
                    }
                } else {
                    of_the_log(&views, item)
                }
            });
            held(&item, &views)
        };
        assert_eq!(
            at("b0"),
            Vec::<String>::new(),
            "an item that names the first decision of its session, the earliest by at and then the least event id, passes"
        );
        for (event, which) in [
            ("a0", "the least event id alone, or the latest"),
            ("c0", "the earliest by at alone, in the order of the list"),
        ] {
            assert!(
                names(&at(event), "the decision is"),
                "an item that names the decision of {which} fails: held() in check/router.rs takes the earliest by at and then the least event id"
            );
        }
    }

    #[test]
    fn an_item_is_held_to_the_decisions_of_the_workers_hosted_in_its_session() {
        let (views, session, first, workers) = with_workers();
        let items = |decision: &RouterDecision, given: &[WorkerDecision]| {
            made_by_hand(&views, |item| {
                if item.session == session {
                    decision.clone()
                } else {
                    of_the_log(&views, item)
                }
            })
            .into_iter()
            .map(|item| {
                if item.session == session {
                    item.with_workers(given.to_vec())
                } else {
                    item
                }
            })
            .collect::<Vec<_>>()
        };
        assert_eq!(
            held(&items(&first, &workers), &views),
            Vec::<String>::new(),
            "an item with the session's own first decision and the first of each worker passes"
        );
        let Some(earliest) = views
            .placements
            .iter()
            .filter(|placement| placement.session == session)
            .min_by_key(|placement| (placement.at, placement.event))
        else {
            panic!("the session with workers has decisions");
        };
        let as_its_own = RouterDecision::Decided {
            event: earliest.event,
            decided: Box::new(earliest.decided.clone()),
        };
        assert!(
            names(
                &held(&items(&as_its_own, &workers), &views),
                "the decision is"
            ),
            "an item that gives the first decision of a worker as the session's fails"
        );
        let mut later = workers.clone();
        if let Some(worker) = later.first_mut() {
            let other = views
                .placements
                .iter()
                .filter(|placement| placement.agent == worker.agent)
                .find(|placement| placement.event != worker.event)
                .expect("the first worker is decided twice");
            worker.event = other.event;
        }
        let broken: Vec<(&str, Vec<WorkerDecision>)> = vec![
            ("workers are", Vec::new()),
            ("workers are", workers[..1].to_vec()),
            ("workers are", later),
        ];
        for (what, given) in broken {
            let wrong = held(&items(&first, &given), &views);
            assert!(
                names(&wrong, what),
                "an item whose workers are not the first decision of each worker of the log fails with {what:?}, where held() gives {wrong:?} for {given:?}"
            );
        }
        let Some(mut item) = items(&first, &workers)
            .into_iter()
            .find(|item| item.session == session)
        else {
            panic!("the session with workers has an item");
        };
        item.workers.reverse();
        assert!(
            names(&rules(&item), "workers name the agents"),
            "workers out of the order of their agents break a rule of every item"
        );
        item.workers.reverse();
        item.workers[0].agent = item.agent;
        assert!(
            names(&rules(&item), "workers name the agents"),
            "a worker that is the agent of the session breaks a rule of every item"
        );
    }

    #[test]
    fn every_item_holds_its_rules_whatever_the_server_knows_of_its_requests() {
        let views = seed_views();
        let mut item = seed_items(&views)
            .into_iter()
            .find(|item| matches!(item.decision, RouterDecision::Decided { .. }))
            .expect("the seed log has a session that the router decided for");
        item.requests = count(12);
        let prediction = CostPrediction {
            cost: CostSum {
                money: money(120_000),
                unpriced: count(1),
            },
            compared: ComparedCost {
                requests: count(11),
                measured: money(400_000),
                predicted: money(110_000),
            },
        };
        item.prediction = Some(prediction);
        item.drift = Some(DriftCounts {
            same: count(10),
            drifted: count(1),
            unjudged: count(1),
        });
        assert_eq!(
            rules(&item),
            Vec::<String>::new(),
            "an item decided, with a prediction and a drift that keep the rules, passes"
        );
        let breaks: Vec<(&str, Change<'_>)> = vec![
            (
                "prediction is",
                Box::new(|item| item.decision = RouterDecision::Undecided),
            ),
            (
                "prediction is",
                Box::new(|item| {
                    item.decision = RouterDecision::Refused {
                        why: RouterRefusal::Other,
                    };
                }),
            ),
            (
                "drift is",
                Box::new(|item| {
                    item.drift = Some(DriftCounts::default());
                }),
            ),
            (
                "drift is",
                Box::new(|item| {
                    item.drift = Some(DriftCounts {
                        same: count(12),
                        drifted: count(1),
                        unjudged: Count::ZERO,
                    });
                }),
            ),
            (
                "prediction.compared.requests is",
                Box::new(|item| {
                    if let Some(prediction) = &mut item.prediction {
                        prediction.compared.requests = count(13);
                    }
                }),
            ),
            (
                "prediction.cost.unpriced is",
                Box::new(|item| {
                    if let Some(prediction) = &mut item.prediction {
                        prediction.cost.unpriced = count(13);
                    }
                }),
            ),
        ];
        for (what, change) in breaks {
            let mut broken = item.clone();
            change(&mut broken);
            let wrong = rules(&broken);
            assert!(
                names(&wrong, what),
                "an item that breaks a rule of every item fails with a sentence that starts {what:?}, where rules() in check/router.rs gives {wrong:?} for {broken:?}"
            );
            assert!(
                names(&held(std::slice::from_ref(&broken), &views), what),
                "held() holds the rules of every item, and names {what:?} for this one"
            );
        }
    }

    #[test]
    fn the_example_of_the_route_holds_a_decided_session_and_an_undecided_one() {
        let examples = read_examples(&examples()).unwrap_or_else(|why| panic!("{why}"));
        let Some((_, example)) = examples
            .iter()
            .find(|(_, example)| example.route == "router.sessions")
        else {
            panic!("the route of the router has an example");
        };
        let Example { answer, .. } = example;
        let kinds: Vec<&str> = answer.body["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["decision"]["kind"].as_str())
                    .collect()
            })
            .unwrap_or_default();
        assert!(
            kinds.contains(&"decided") && kinds.contains(&"undecided"),
            "the example of router.sessions holds a session that the router decided for and one that it did not, so that every server is held to the facts of both, where its items have the decisions {kinds:?}: the request of the example in requests() of check.rs names a run of the seed log with both"
        );
    }

    #[test]
    fn the_example_takes_the_prediction_and_the_drift_that_a_server_makes_and_holds_the_rest() {
        let example = json!({
            "at": "2026-12-06T10:00:00.000Z",
            "items": [
                {
                    "session": "a",
                    "requests": 1,
                    "decision": { "kind": "decided", "event": "e" },
                    "prediction": null,
                    "drift": null
                },
                {
                    "session": "b",
                    "requests": 2,
                    "decision": { "kind": "undecided" },
                    "prediction": null,
                    "drift": null
                }
            ]
        });
        let drift = json!({ "same": 1, "drifted": 0, "unjudged": 0 });
        let mut got = example.clone();
        got["items"][0]["drift"] = drift.clone();
        got["items"][1]["prediction"] = json!({ "cost": { "money": 1, "unpriced": 0 } });
        assert_eq!(
            made(&example, &got),
            got,
            "a server that makes its own prediction and drift gives the example with them"
        );
        let mut other = got.clone();
        other["items"][1]["requests"] = json!(3);
        assert_ne!(
            made(&example, &other),
            other,
            "every name of an item but the prediction and the drift is still held to the example"
        );
        let refusal = json!({
            "kind": "refused",
            "why": { "kind": "no_dial", "tier": "deep", "harness": "codex" }
        });
        let mut refused = got.clone();
        refused["items"][1]["decision"] = refusal.clone();
        assert_eq!(
            made(&example, &refused),
            refused,
            "a server whose policy refuses a session that the example holds as undecided gives the example with its refusal: a refusal is no fact of the log, and held() holds it against the log (made() in check/router.rs)"
        );
        let mut refused_decided = got.clone();
        refused_decided["items"][0]["decision"] = refusal;
        let mut decided_undecided = got.clone();
        decided_undecided["items"][1]["decision"] = example["items"][0]["decision"].clone();
        for (answer, what) in [
            (
                refused_decided,
                "a refusal of a session that the log decided for",
            ),
            (
                decided_undecided,
                "a decision of a session that the log decided nothing for",
            ),
        ] {
            assert_ne!(
                made(&example, &answer),
                answer,
                "{what} is still held to the example: the example takes a refusal where it holds undecided, and no other decision"
            );
        }
    }
}
