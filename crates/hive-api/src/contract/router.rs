//! What the route of the router gives: for each session, what the router decided, what the session
//! cost, and what it would have cost at the model decided (`docs/concepts/router.md`, "Three levels
//! of control").
//!
//! One route, `router.sessions`, serves every level of control. The level is a fact of the
//! decision ([`Decided::level`]): `shadow` where the router reports and changes nothing, `advise`
//! where it shows its placement, `enforce` where the session runs with it. In phase 1 every
//! decision is of the level `shadow`.
//!
//! The decision is the record of `hive-core`, embedded whole, as a placement is in
//! `placements.list` ([`crate::contract::views::PlacementView`]): its tier, its model, its effort
//! and its reason, which names the rule that gave the tier with the project that declares it. What
//! the server adds beside it are counts and sums. Every amount is a whole number of micro-dollars
//! and every count a whole number. The answer holds no quotient and no number below zero: a reader
//! makes a rate or a saving from the counts and the sums.
//!
//! A worker that a harness started inside a session, as Claude Code starts its native workers, has
//! no session of its own. The router decides it once all the same, and its decision is a
//! `placement.decided` of the session whose agent is the worker. The item gives it under
//! [`RouterSessionView::workers`], beside the session's own decision, which is the one whose agent
//! is the agent of the session.
//!
//! # What a reader makes of a session
//!
//! | Figure | From |
//! |---|---|
//! | the requests of the session | [`RouterSessionView::requests`] |
//! | the measured cost | the money of [`RouterSessionView::measured`] |
//! | the requests that could not be priced as they ran | the `unpriced` of [`RouterSessionView::measured`] |
//! | the predicted cost | the money of [`CostPrediction::cost`] |
//! | the requests that cannot be priced at the model decided | the `unpriced` of [`CostPrediction::cost`] |
//! | the predicted saving | [`ComparedCost::measured`] less [`ComparedCost::predicted`], over the requests priced on both sides alone. Where the second is the greater, the decision would have cost that much more |
//! | the requests that the saving leaves out | [`RouterSessionView::requests`] less [`ComparedCost::requests`] |
//! | the tier, the model and the effort decided | the placement of [`RouterDecision::Decided`] |
//! | the rule that gave the tier, with its project | the tier of the reason of that placement |
//! | the level of the decision | the level of [`RouterDecision::Decided`] |
//! | the decisions of the workers hosted in the session, each with its agent | [`RouterSessionView::workers`] |
//! | the requests that drifted, and those that could not be judged | [`DriftCounts`] |
//!
//! A sum over several sessions is made by the reader, who adds each part by itself: the money to
//! the money, each count to its count. A session whose [`RouterSessionView::prediction`] is `null`
//! adds to no predicted cost and to no saving, and it is counted as a session that was not
//! compared, never as a saving of nothing.
//!
//! # A prediction is no promise
//!
//! A prediction prices each request of the session again at the model decided, and changes nothing
//! else of the request: its tokens by class, what it was billed under and its cache stay as they
//! were. So it says what those requests would have cost, and not what the work would have cost:
//! another model may need more turns or fewer, a model of another family counts tokens otherwise,
//! and the effort decided is not priced. The answer carries no mark of that beside the name of the
//! field. A surface that shows a predicted cost says so in its own words.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::cost::{Count, Money};
use hive_core::event::EventId;
use hive_core::event::placement::Decided;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::placement::Tier;
use hive_core::spine::AgentRole;
use hive_core::time::Timestamp;

use super::views::{CostSum, Page};

/// A session as the router sees it: what the router decided for it, what its requests cost, and
/// what they would have cost at the model decided. The list holds every session that the server
/// knows, one item each, newest first: by `started_at`, then by the id of the session, both
/// descending, as `sessions.list` orders them.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct RouterSessionView {
    /// The session.
    pub session: SessionId,
    /// The agent of that session.
    pub agent: AgentId,
    /// The run of that agent.
    pub run: RunId,
    /// The project of that run.
    pub project: ProjectId,
    /// The role that the agent was started in, as its record holds it: a role of Hive, or what the
    /// harness reported for a worker. `null` where nothing gave the agent a role.
    pub role: Option<AgentRole>,
    /// When the session started.
    pub started_at: Timestamp,
    /// What the router did for the session: its own decision, a `placement.decided` whose agent is
    /// the agent of the session, and never one of a worker hosted in it.
    pub decision: RouterDecision,
    /// The model requests of the session, as `sessions.list` counts them.
    pub requests: Count,
    /// The measured cost: what those requests cost as they ran, as `sessions.list` gives the cost
    /// of the session.
    pub measured: CostSum,
    /// What those requests would have cost at the model decided: each at the decision of its own
    /// agent, the session's, or that of a worker hosted in the session in `workers`, and a request
    /// of a worker that the router did not decide at none, counted among those that cannot be
    /// priced. `null` where the router decided nothing for the session, and where the server cannot
    /// price its requests again because it does not hold them one by one. A session without one is
    /// not compared: it adds to no predicted cost and to no saving.
    pub prediction: Option<CostPrediction>,
    /// The model that answered each request against the model that the request asked for. `null`
    /// where the server does not hold the requests of the session one by one.
    pub drift: Option<DriftCounts>,
    /// The decisions of the workers hosted in the session, each with its agent and its decision:
    /// for each agent other than the agent of the session that a `placement.decided` of the
    /// session is for, a worker that a harness started inside the session, the first such decision,
    /// in the order of the ids of the agents. Empty where the router decided no worker of the
    /// session. A server of this revision always gives it; an answer without it reads as empty.
    /// The requests of a decided worker are priced at its own decision in `prediction`.
    #[serde(default)]
    pub workers: Vec<WorkerDecision>,
}

/// The decision of a worker hosted in a session: the agent of the worker, which is the agent of
/// the `placement.decided` that holds it, and the decision as that event holds it. Serialised as
/// `{"agent":"<id>","event":"<id>","decided":{...}}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct WorkerDecision {
    /// The worker: the agent that the decision is for, hosted in the session.
    pub agent: AgentId,
    /// The event `placement.decided` that holds the decision, which `placements.list` shows under
    /// the same id. Where the log holds more than one for the worker, it is the first: the one
    /// whose `at` in `placements.list` is the earliest, and of those at the same `at` the one whose
    /// id is the least, as the texts of two ids compare.
    pub event: EventId,
    /// What the router decided for the worker, as that event holds it: the placement with its
    /// reason, and the level.
    pub decided: Box<Decided>,
}

impl WorkerDecision {
    /// The decision of the worker `agent` that the event `event` holds. A server makes it with
    /// this and never by its fields, so that its code builds unchanged as the type grows.
    pub fn new(agent: AgentId, event: EventId, decided: Decided) -> Self {
        Self {
            agent,
            event,
            decided: Box::new(decided),
        }
    }
}

impl RouterSessionView {
    /// The item of a session from each of its members, in the order of the view.
    ///
    /// A server makes an item with this, and never by its fields: a member that a later revision
    /// adds comes empty from here and is filled by a method of its own, as [`Self::workers`] is by
    /// [`Self::with_workers`], so that the code of another block that makes an item builds
    /// unchanged as the view grows. Each member is of a type of its own, so no two can be given in
    /// each other's place.
    #[allow(
        clippy::too_many_arguments,
        reason = "each member of the view is of its own type, so no two can be swapped"
    )]
    pub fn new(
        session: SessionId,
        agent: AgentId,
        run: RunId,
        project: ProjectId,
        role: Option<AgentRole>,
        started_at: Timestamp,
        decision: RouterDecision,
        requests: Count,
        measured: CostSum,
        prediction: Option<CostPrediction>,
        drift: Option<DriftCounts>,
    ) -> Self {
        Self {
            session,
            agent,
            run,
            project,
            role,
            started_at,
            decision,
            requests,
            measured,
            prediction,
            drift,
            workers: Vec::new(),
        }
    }

    /// The item with the decisions of the workers hosted in its session ([`Self::workers`]), in
    /// the order of the ids of their agents.
    #[must_use]
    pub fn with_workers(mut self, mut workers: Vec<WorkerDecision>) -> Self {
        workers.sort_by_key(|worker| worker.agent);
        self.workers = workers;
        self
    }
}

/// What the router did for a session. Serialised with its kind: `{"kind":"undecided"}`,
/// `{"kind":"decided","event":"<id>","decided":{...}}` or
/// `{"kind":"refused","why":{"kind":"no_dial","tier":"deep","harness":"codex"}}`. A kind that a
/// later revision adds is read as `{"kind":"other"}`, and a reader counts such a session as
/// neither decided nor undecided.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouterDecision {
    /// The router decided nothing for the session: it has not come to it yet, or the session
    /// started where no router ran.
    Undecided,
    /// The router decided. The level of the decision says what became of it: at `shadow` it is
    /// reported and the session runs as the person started it, at `advise` it is shown to who
    /// applies it, and at `enforce` the session runs with it, placed by the router itself.
    Decided {
        /// The event `placement.decided` that holds the decision, which `placements.list` shows
        /// under the same id. Where the log holds more than one for the session, it is the first:
        /// the one whose `at` in `placements.list` is the earliest, and of those at the same `at`
        /// the one whose id is the least, as the texts of two ids compare.
        event: EventId,
        /// What the router decided, as that event holds it: the placement with its reason, and
        /// the level.
        decided: Box<Decided>,
    },
    /// The router found no placement for the session and decided nothing. A refusal reflects the
    /// policy that the server holds when it answers, and it is no fact of the log: no event
    /// records it, and the cursor of the page does not cover it. So the same session may read as
    /// `undecided` from another server of the same log, or from this one after it starts again.
    Refused {
        /// Why.
        why: RouterRefusal,
    },
    /// A kind that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// Why the router found no placement for a session. Serialised with its kind:
/// `{"kind":"no_dial","tier":"deep","harness":"codex"}`. A reason that a later revision adds is
/// read as `{"kind":"other"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RouterRefusal {
    /// The rules gave the session a tier, and the policy has no dial of that tier on the harness of
    /// the session: no model stands for the tier there. A dial of the tier on that harness lets
    /// the router decide.
    NoDial {
        /// The tier that the rules gave.
        tier: Tier,
        /// The harness of the session.
        harness: HarnessName,
    },
    /// The launch of the session waits, because nobody knows which rules hold for it: a router file in
    /// reach never loaded, no project file declares the project or one above it, or the project files
    /// disagree. No dial helps. Serialised as
    /// `{"kind":"waits","file":"<path>","said":"the router file <path> never loaded"}`.
    Waits {
        /// The file to mend, as the problems of the registry name it, or `null` where no single file is
        /// at fault.
        file: Option<String>,
        /// Why, in words, never empty.
        said: String,
    },
    /// A reason that this build does not know, from a later revision.
    #[serde(other)]
    Other,
}

/// What the requests of a session would have cost at the model decided. Each request is priced
/// again at that model, and nothing else of it changes: its tokens by class, what it was billed
/// under and its cache stay as they were. It is no promise of what the work would have cost
/// there: another model may need more turns or fewer, a model of another family counts tokens
/// otherwise, and the effort decided is not priced.
///
/// Serialised as
/// `{"cost":{"money":120000,"unpriced":1},"compared":{"requests":11,"measured":400000,"predicted":110000}}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct CostPrediction {
    /// The predicted cost: the sum over the requests that can be priced at the model decided, with
    /// the count of those that cannot beside it.
    pub cost: CostSum,
    /// The requests priced on both sides, which alone give a saving.
    pub compared: ComparedCost,
}

/// The requests of a session that are priced on both sides, as they ran and at the model decided,
/// with what they cost on each. A request whose cost is unknown on either side is left out of all
/// three, so that an unknown cost never counts as a saving. The saving is `measured` less
/// `predicted`, and where `predicted` is the greater the decision would have cost that much more.
///
/// Serialised as `{"requests":11,"measured":400000,"predicted":110000}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct ComparedCost {
    /// How many requests are priced on both sides.
    pub requests: Count,
    /// What those requests cost as they ran, in micro-dollars.
    pub measured: Money,
    /// What those requests would have cost at the model decided, in micro-dollars.
    pub predicted: Money,
}

/// The requests of a session by whether the model that answered is the one that the request asked
/// for (`docs/concepts/model-and-effort.md`). Every request of the session is counted in exactly
/// one of the three, so that they add up to the requests of the session.
///
/// Serialised as `{"same":10,"drifted":1,"unjudged":1}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize, JsonSchema)]
pub struct DriftCounts {
    /// The requests that the model asked for answered.
    pub same: Count,
    /// The requests that another model answered than the one asked for: a fallback, or a silent
    /// reroute.
    pub drifted: Count,
    /// The requests that cannot be judged: nothing says which model was asked for, or which one
    /// answered.
    pub unjudged: Count,
}

/// A page of the sessions as the router sees them.
pub type RouterSessionPage = Page<RouterSessionView>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const SESSION: &str = "019af463-8f9b-7008-8203-040506070809";
    const AGENT: &str = "019af463-8f9b-7007-8203-040506070809";
    const RUN: &str = "019af463-8f9b-7006-8203-040506070809";
    const PROJECT: &str = "019af463-8f9b-7003-8203-040506070809";
    const EVENT: &str = "019af463-8f9b-700e-8203-040506070809";
    const WORKER: &str = "019af463-8f9b-7010-8203-040506070809";
    const OTHER_WORKER: &str = "019af463-8f9b-7011-8203-040506070809";
    const WORKER_EVENT: &str = "019af463-8f9b-7012-8203-040506070809";
    const OTHER_WORKER_EVENT: &str = "019af463-8f9b-7013-8203-040506070809";

    /// A decision at the level `shadow` as the event `placement.decided` holds it: the tier from
    /// a rule of a project, and no source of what the router did not choose.
    fn decided() -> Value {
        json!({
            "level": "shadow",
            "placement": {
                "harness": "claude-code",
                "node": "019af463-8f9b-7002-8203-040506070809",
                "workspace": "019af463-8f9b-7005-8203-040506070809",
                "tier": "standard",
                "model": "model-standard-1",
                "effort": null,
                "account": null,
                "reason": {
                    "harness": null,
                    "tier": { "kind": "rule", "rule": "clip-reviews", "project": PROJECT },
                    "downgraded_from": null,
                    "account": null,
                    "node": null,
                    "workspace": null
                }
            }
        })
    }

    /// A view of a session with the decision, the prediction and the drift given.
    fn view(decision: Value, prediction: Value, drift: Value) -> Value {
        json!({
            "session": SESSION,
            "agent": AGENT,
            "run": RUN,
            "project": PROJECT,
            "role": { "kind": "role", "role": "reviewer" },
            "started_at": "2026-12-06T09:12:00.000Z",
            "decision": decision,
            "requests": 12,
            "measured": { "money": 420_000, "unpriced": 0 },
            "prediction": prediction,
            "drift": drift,
            "workers": []
        })
    }

    fn read(value: &Value) -> RouterSessionView {
        serde_json::from_value(value.clone()).expect("a view of the test reads as its type")
    }

    fn written(view: &RouterSessionView) -> Value {
        serde_json::to_value(view).expect("a view is written")
    }

    /// A view made by its constructor from the members of an item is that item, member for member,
    /// and is written as the route gives it: a server that makes its items with the constructor
    /// writes the answer that the document describes.
    #[test]
    fn a_view_made_from_its_members_is_the_item_of_the_route() {
        let value = view(
            json!({ "kind": "decided", "event": EVENT, "decided": decided() }),
            json!({
                "cost": { "money": 120_000, "unpriced": 1 },
                "compared": { "requests": 11, "measured": 400_000, "predicted": 110_000 }
            }),
            json!({ "same": 10, "drifted": 1, "unjudged": 1 }),
        );
        let item = read(&value);
        let made = RouterSessionView::new(
            item.session,
            item.agent,
            item.run,
            item.project,
            item.role.clone(),
            item.started_at,
            item.decision.clone(),
            item.requests,
            item.measured,
            item.prediction,
            item.drift,
        );
        assert_eq!(
            made, item,
            "the constructor gives each member as it was given: RouterSessionView::new in crates/hive-api/src/contract/router.rs"
        );
        assert_eq!(
            written(&made),
            value,
            "a made view is written as the route gives it"
        );
    }

    /// The decisions of the workers hosted in a session travel under `workers`, each with its
    /// agent, its event and its record, beside the session's own decision. An item made by its
    /// constructor holds none until `with_workers` gives them, which it keeps in the order of their
    /// agents, and an answer of an earlier revision, without the member, reads as an item with none.
    #[test]
    fn the_decisions_of_the_workers_hosted_in_a_session_travel_beside_its_own() {
        let worker = |agent: &str, event: &str| json!({ "agent": agent, "event": event, "decided": decided() });
        let mut value = view(
            json!({ "kind": "decided", "event": EVENT, "decided": decided() }),
            Value::Null,
            Value::Null,
        );
        value["workers"] = json!([
            worker(WORKER, WORKER_EVENT),
            worker(OTHER_WORKER, OTHER_WORKER_EVENT)
        ]);
        let item = read(&value);
        assert_eq!(
            written(&item),
            value,
            "a view with workers is written as it was read"
        );
        let agents: Vec<String> = item
            .workers
            .iter()
            .map(|worker| worker.agent.to_string())
            .collect();
        assert_eq!(agents, [WORKER, OTHER_WORKER]);
        let alone = RouterSessionView::new(
            item.session,
            item.agent,
            item.run,
            item.project,
            item.role.clone(),
            item.started_at,
            item.decision.clone(),
            item.requests,
            item.measured,
            item.prediction,
            item.drift,
        );
        assert_eq!(alone.workers, Vec::new(), "the constructor gives no worker");
        let mut turned = item.workers.clone();
        turned.reverse();
        let made = alone.with_workers(
            turned
                .into_iter()
                .map(|worker| WorkerDecision::new(worker.agent, worker.event, *worker.decided))
                .collect(),
        );
        assert_eq!(
            made, item,
            "with_workers keeps the workers in the order of their agents: RouterSessionView::with_workers"
        );
        let mut earlier = value.clone();
        earlier
            .as_object_mut()
            .expect("a view is an object")
            .remove("workers");
        assert_eq!(
            read(&earlier).workers,
            Vec::new(),
            "an answer without the member reads as a session with no worker decided"
        );
    }

    #[test]
    fn a_decided_session_travels_with_its_record_its_prediction_and_its_drift() {
        let value = view(
            json!({ "kind": "decided", "event": EVENT, "decided": decided() }),
            json!({
                "cost": { "money": 120_000, "unpriced": 1 },
                "compared": { "requests": 11, "measured": 400_000, "predicted": 110_000 }
            }),
            json!({ "same": 10, "drifted": 1, "unjudged": 1 }),
        );
        let view = read(&value);
        assert_eq!(
            written(&view),
            value,
            "a view is written as it was read, name for name"
        );
        let RouterDecision::Decided { decided, .. } = &view.decision else {
            panic!(
                "the decision reads as {:?}, where it is decided",
                view.decision
            );
        };
        assert_eq!(
            serde_json::to_value(decided).expect("a decision is written")["placement"]["reason"]["tier"],
            json!({ "kind": "rule", "rule": "clip-reviews", "project": PROJECT }),
            "the reason of the decision names the rule with the project that declares it"
        );
        let prediction = view
            .prediction
            .expect("the view of the test has a prediction");
        assert!(
            prediction.compared.measured > prediction.compared.predicted,
            "the saving is the measured less the predicted cost of the requests compared, which a reader makes"
        );
        let drift = view.drift.expect("the view of the test has its drift");
        let judged = [drift.same, drift.drifted, drift.unjudged]
            .into_iter()
            .try_fold(Count::ZERO, Count::checked_add)
            .expect("three counts of the test add up");
        assert_eq!(
            judged, view.requests,
            "every request is counted in exactly one of the three counts of the drift"
        );
    }

    #[test]
    fn the_three_ways_of_a_session_with_no_decision_read_apart() {
        let undecided = read(&view(
            json!({ "kind": "undecided" }),
            Value::Null,
            Value::Null,
        ));
        assert_eq!(undecided.decision, RouterDecision::Undecided);
        assert_eq!(
            undecided.prediction, None,
            "a session with no decision has no prediction, which is not a prediction of nothing"
        );
        let refused = read(&view(
            json!({ "kind": "refused", "why": { "kind": "no_dial", "tier": "deep", "harness": "codex" } }),
            Value::Null,
            json!({ "same": 12, "drifted": 0, "unjudged": 0 }),
        ));
        assert_eq!(
            refused.decision,
            RouterDecision::Refused {
                why: RouterRefusal::NoDial {
                    tier: Tier::Deep,
                    harness: "codex"
                        .parse()
                        .expect("a text of the test reads as its type"),
                },
            }
        );
        for file in [Some(".hive/router.toml"), None] {
            let waits = read(&view(
                json!({ "kind": "refused", "why": { "kind": "waits", "file": file, "said": "why it waits" } }),
                Value::Null,
                Value::Null,
            ));
            assert_eq!(
                waits.decision,
                RouterDecision::Refused {
                    why: RouterRefusal::Waits {
                        file: file.map(str::to_owned),
                        said: "why it waits".to_owned(),
                    },
                }
            );
        }
        let mut placed = decided();
        placed["level"] = json!("enforce");
        let placed = read(&view(
            json!({ "kind": "decided", "event": EVENT, "decided": placed }),
            Value::Null,
            Value::Null,
        ));
        let RouterDecision::Decided { decided, .. } = placed.decision else {
            panic!("a session that the router placed itself reads as decided");
        };
        assert_eq!(
            serde_json::to_value(decided.level).expect("a level is written"),
            json!("enforce"),
            "a session that the router placed itself is told by the level of its decision"
        );
    }

    #[test]
    fn a_kind_and_a_name_of_a_later_revision_are_read() {
        let later = read(&view(
            json!({ "kind": "held", "until": "2026-12-07T00:00:00.000Z" }),
            Value::Null,
            Value::Null,
        ));
        assert_eq!(
            later.decision,
            RouterDecision::Other,
            "a kind of a later revision is read as other"
        );
        let refused = read(&view(
            json!({ "kind": "refused", "why": { "kind": "over_budget", "budget": 5 }, "later": true }),
            Value::Null,
            Value::Null,
        ));
        assert_eq!(
            refused.decision,
            RouterDecision::Refused {
                why: RouterRefusal::Other
            },
            "a reason of a later revision is read as other, and the session still reads as refused"
        );
        let mut value = view(
            json!({ "kind": "undecided", "later": 1 }),
            json!({
                "cost": { "money": 1, "unpriced": 0, "later": 1 },
                "compared": { "requests": 1, "measured": 2, "predicted": 1, "later": 1 },
                "later": 1
            }),
            json!({ "same": 1, "drifted": 0, "unjudged": 0, "later": 1 }),
        );
        value["later"] = json!({ "a": [1, 2] });
        let view = read(&value);
        assert_eq!(view.decision, RouterDecision::Undecided);
        assert_eq!(
            view.drift,
            Some(DriftCounts {
                same: Count::new(1).expect("a count of the test"),
                ..DriftCounts::default()
            }),
            "every type of the answer takes a name that it does not know"
        );
    }

    #[test]
    fn a_kind_is_written_as_the_document_says_it() {
        for (decision, text) in [
            (RouterDecision::Undecided, r#"{"kind":"undecided"}"#),
            (
                RouterDecision::Refused {
                    why: RouterRefusal::NoDial {
                        tier: Tier::Deep,
                        harness: "codex"
                            .parse()
                            .expect("a text of the test reads as its type"),
                    },
                },
                r#"{"kind":"refused","why":{"kind":"no_dial","tier":"deep","harness":"codex"}}"#,
            ),
            (
                RouterDecision::Refused {
                    why: RouterRefusal::Waits {
                        file: Some("router.toml".to_owned()),
                        said: "the router file router.toml never loaded".to_owned(),
                    },
                },
                r#"{"kind":"refused","why":{"kind":"waits","file":"router.toml","said":"the router file router.toml never loaded"}}"#,
            ),
            (
                RouterDecision::Refused {
                    why: RouterRefusal::Waits {
                        file: None,
                        said: "the project files disagree".to_owned(),
                    },
                },
                r#"{"kind":"refused","why":{"kind":"waits","file":null,"said":"the project files disagree"}}"#,
            ),
        ] {
            assert_eq!(
                serde_json::to_string(&decision).expect("a decision is written"),
                text
            );
        }
        let prediction = CostPrediction {
            cost: CostSum {
                money: Money::from_micros(120_000).expect("an amount of the test"),
                unpriced: Count::new(1).expect("a count of the test"),
            },
            compared: ComparedCost {
                requests: Count::new(11).expect("a count of the test"),
                measured: Money::from_micros(400_000).expect("an amount of the test"),
                predicted: Money::from_micros(110_000).expect("an amount of the test"),
            },
        };
        assert_eq!(
            serde_json::to_string(&prediction).expect("a prediction is written"),
            r#"{"cost":{"money":120000,"unpriced":1},"compared":{"requests":11,"measured":400000,"predicted":110000}}"#
        );
        assert_eq!(
            serde_json::to_string(&DriftCounts {
                same: Count::new(10).expect("a count of the test"),
                drifted: Count::new(1).expect("a count of the test"),
                unjudged: Count::new(1).expect("a count of the test"),
            })
            .expect("a drift is written"),
            r#"{"same":10,"drifted":1,"unjudged":1}"#
        );
    }
}
