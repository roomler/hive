//! A small world of the tests of shadow mode: ids by number, the texts of the events that the
//! ledger reads, a store in memory, and policies of one harness.
//!
//! Every id is made at one time from two numbers, the type and the number, so two ids of one type
//! compare as their numbers do. Every time is a number of seconds after one start.

use hive_core::actor::Actor;
use hive_core::clock::Draw;
use hive_core::cost::{Billing, TokenCounts};
use hive_core::event::placement::{Chosen, Decided, Level};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, Kind, KindName, Source, agent, model_request, run,
    session,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::name::{HarnessName, RoleName};
use hive_core::placement::{DialSetting, Reason, Tier, TierSource};
use hive_core::spine::{AgentRole, EndCause, Hosting, RunOutcome, Trigger};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};

use super::decide::ShadowEvent;
use super::ledger::Ledger;
use crate::contract::{Dial, Policy, Route, TaskKind};

/// The time `second` seconds after the start of the world.
pub(crate) fn time(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let since = Duration::from_millis(second * 1000).expect("a duration");
    start.checked_add(since).expect("a time")
}

/// The random bytes of the id `number` of the type `of`.
fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

/// The run `number`.
pub(crate) fn run_id(number: u8) -> RunId {
    RunId::new(time(0), random(1, number))
}

/// The agent `number`.
pub(crate) fn agent_id(number: u8) -> AgentId {
    AgentId::new(time(0), random(2, number))
}

/// The session `number`.
pub(crate) fn session_id(number: u8) -> SessionId {
    SessionId::new(time(0), random(3, number))
}

/// The project `number`.
pub(crate) fn project_id(number: u8) -> ProjectId {
    ProjectId::new(time(0), random(4, number))
}

/// The node `number`.
pub(crate) fn node_id(number: u8) -> NodeId {
    NodeId::new(time(0), random(5, number))
}

/// The workspace `number`.
pub(crate) fn workspace_id(number: u8) -> WorkspaceId {
    WorkspaceId::new(time(0), random(6, number))
}

/// The event `number`.
pub(crate) fn event_id(number: u8) -> EventId {
    EventId::new(time(0), random(7, number))
}

/// The person of the world.
fn person() -> PersonId {
    PersonId::new(time(0), random(8, 1))
}

/// A harness by its name.
pub(crate) fn harness(name: &str) -> HarnessName {
    name.parse().expect("a harness of the tests")
}

/// A model by its name.
pub(crate) fn model(name: &str) -> DialSetting {
    DialSetting::from_reported(name).expect("a model of the tests")
}

/// A role of Hive by its name.
pub(crate) fn role(name: &str) -> RoleName {
    name.parse().expect("a role of the tests")
}

/// A kind by its name.
pub(crate) fn kind(name: &str) -> TaskKind {
    TaskKind::new(name).expect("a kind of the tests")
}

/// The text of an event that keeps every rule of its kind.
pub(crate) fn text(fields: EventFields) -> String {
    let event = Event::new(fields).expect("an event of the tests keeps the rules of its kind");
    serde_json::to_string(&event).expect("an event is written as JSON")
}

/// The fields of an event of the world: made by Hive on the node 1, with no turn and no actor.
fn fields(id: u8, second: u64, data: Data) -> EventFields {
    EventFields {
        id: event_id(id),
        at: time(second),
        node: node_id(1),
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data,
    }
}

/// The start of the run `run` in the project `project`, by the event `id` at `second`.
pub(crate) fn run_started(id: u8, second: u64, run: u8, project: u8) -> String {
    text(EventFields {
        run: Some(run_id(run)),
        actor: Some(Actor::Person { person: person() }),
        ..fields(
            id,
            second,
            Data::RunStarted(run::Started {
                project: project_id(project),
                name: format!("run-{run}").parse().expect("a name of a run"),
                trigger: Trigger::Person,
                parent: None,
                step: None,
                r#loop: None,
                shape: None,
                ticket: None,
                owner: person(),
            }),
        )
    })
}

/// The start of the agent `agent` of the run `run`, in a role, by the event `id` at `second`.
pub(crate) fn agent_started(
    id: u8,
    second: u64,
    run: u8,
    agent: u8,
    role: Option<AgentRole>,
) -> String {
    text(EventFields {
        run: Some(run_id(run)),
        agent: Some(agent_id(agent)),
        ..fields(
            id,
            second,
            Data::AgentStarted(agent::Started {
                parent: None,
                step: None,
                template: None,
                name: format!("agent-{agent}")
                    .parse()
                    .expect("a name of an agent"),
                role,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            }),
        )
    })
}

/// The worker that a harness started natively in the session `session`, by its own id
/// `harness_id`: an agent of its own, as the hooks of Claude Code make it.
pub(crate) fn worker_of(session: u8, harness_id: &str) -> AgentId {
    AgentId::worker(session_id(session), &external(harness_id))
}

/// The start of the worker `harness_id` that a harness started natively in the session `session`
/// of the agent `host` of the run `run`, at `second`, as the hooks of Claude Code write it: hosted
/// in that session, with no session of its own, under the name that the harness reported.
pub(crate) fn worker_started(
    second: u64,
    (run, host, session): (u8, u8, u8),
    harness_id: &str,
    reported: &str,
) -> String {
    let key = EventKey {
        session: session_id(session),
        kind: KindName::of::<agent::Started>(),
        harness_id: external(harness_id),
    };
    text(EventFields {
        id: EventId::derived(&key),
        source: Source::Hook,
        run: Some(run_id(run)),
        agent: Some(worker_of(session, harness_id)),
        ..fields(
            0,
            second,
            Data::AgentStarted(agent::Started {
                parent: Some(agent_id(host)),
                step: None,
                template: None,
                name: harness_id.parse().expect("a name of an agent"),
                role: Some(AgentRole::Reported {
                    name: hive_core::id::ReportedName::from_reported(reported)
                        .expect("a reported name"),
                }),
                hosting: Hosting::InSession,
                brief: None,
                worker: Some(agent::Worker {
                    session: session_id(session),
                    harness_id: external(harness_id),
                }),
            }),
        )
    })
}

/// The start of the session `session` of the agent `agent` of the run `run`, in a harness and
/// the workspace `workspace`, by the event `id` at `second`, from a hook.
pub(crate) fn session_started(
    id: u8,
    second: u64,
    (run, agent, session): (u8, u8, u8),
    harness_name: &str,
    workspace: u8,
) -> String {
    text(EventFields {
        source: Source::Hook,
        run: Some(run_id(run)),
        agent: Some(agent_id(agent)),
        session: Some(session_id(session)),
        ..fields(
            id,
            second,
            Data::SessionStarted(session::Started {
                harness: harness(harness_name),
                workspace: workspace_id(workspace),
                harness_id: None,
            }),
        )
    })
}

/// The end of the session `session` of the agent `agent` of the run `run`, closed, by the event
/// `id` at `second`, from Hive.
pub(crate) fn session_ended(id: u8, second: u64, (run, agent, session): (u8, u8, u8)) -> String {
    text(EventFields {
        run: Some(run_id(run)),
        agent: Some(agent_id(agent)),
        session: Some(session_id(session)),
        ..fields(
            id,
            second,
            Data::SessionEnded(session::Ended {
                cause: EndCause::Closed {},
                harness_id: None,
            }),
        )
    })
}

/// The end of the run `run`, its goal met, by the event `id` at `second`, from Hive.
pub(crate) fn run_ended(id: u8, second: u64, run: u8) -> String {
    text(EventFields {
        run: Some(run_id(run)),
        ..fields(
            id,
            second,
            Data::RunEnded(run::Ended {
                outcome: RunOutcome::Met,
            }),
        )
    })
}

/// A resume in place of the session `session`, by the event `id` at `second`, from a hook.
pub(crate) fn session_resumed(id: u8, second: u64, (run, agent, session): (u8, u8, u8)) -> String {
    text(EventFields {
        source: Source::Hook,
        run: Some(run_id(run)),
        agent: Some(agent_id(agent)),
        session: Some(session_id(session)),
        ..fields(
            id,
            second,
            Data::SessionResumed(session::Resumed {
                rotation: None,
                placement: None,
            }),
        )
    })
}

/// A request of the session `session` that the model `answered` answered, by the event `id` at
/// `second`, from a hook.
pub(crate) fn completed(
    id: u8,
    second: u64,
    (run, agent, session): (u8, u8, u8),
    answered: &str,
    tokens: TokenCounts,
    billing: Billing,
) -> String {
    text(EventFields {
        source: Source::Hook,
        run: Some(run_id(run)),
        agent: Some(agent_id(agent)),
        session: Some(session_id(session)),
        ..fields(
            id,
            second,
            Data::ModelRequestCompleted(model_request::Completed {
                harness_id: None,
                model: model(answered),
                tokens,
                billing,
            }),
        )
    })
}

/// An event of the session `session` that a harness keyed by its own id `harness_id`, at
/// `second`, from a hook, under the id derived from its key.
fn keyed<K: Kind>(
    second: u64,
    (run, agent, session): (u8, u8, u8),
    harness_id: &str,
    data: Data,
) -> String {
    let key = EventKey {
        session: session_id(session),
        kind: KindName::of::<K>(),
        harness_id: external(harness_id),
    };
    text(EventFields {
        id: EventId::derived(&key),
        source: Source::Hook,
        run: Some(run_id(run)),
        agent: Some(agent_id(agent)),
        session: Some(session_id(session)),
        ..fields(0, second, data)
    })
}

/// An id that a harness gave.
pub(crate) fn external(text: &str) -> ExternalId {
    ExternalId::try_from(text.to_owned()).expect("an id of a harness")
}

/// A request that the harness named `harness_id`, answered by the model `answered`, with a
/// thousand tokens of input.
pub(crate) fn named_request(
    second: u64,
    ids: (u8, u8, u8),
    harness_id: &str,
    answered: &str,
) -> String {
    let tokens = TokenCounts::new(hive_core::cost::TokenCountFields {
        input: hive_core::cost::Count::new(1000).expect("a count"),
        ..hive_core::cost::TokenCountFields::default()
    })
    .expect("counts");
    keyed::<model_request::Completed>(
        second,
        ids,
        harness_id,
        Data::ModelRequestCompleted(model_request::Completed {
            harness_id: Some(external(harness_id)),
            model: model(answered),
            tokens,
            billing: Billing::NONE,
        }),
    )
}

/// The fallback of the request that the harness named `harness_id` from the model `from` to the
/// model `to`.
pub(crate) fn fell_back(
    second: u64,
    ids: (u8, u8, u8),
    harness_id: &str,
    (from, to): (&str, &str),
) -> String {
    keyed::<model_request::FellBack>(
        second,
        ids,
        harness_id,
        Data::ModelRequestFellBack(model_request::FellBack {
            harness_id: Some(external(harness_id)),
            from: model(from),
            to: model(to),
        }),
    )
}

/// A request of the session `session` in a later version of its kind, by the event `id` at
/// `second`: version 9, which no build writes, so that this build keeps it unread for its version
/// and not for its data.
pub(crate) fn unread_completed(id: u8, second: u64, (run, agent, session): (u8, u8, u8)) -> String {
    let at = serde_json::to_value(time(second)).expect("a time is written");
    format!(
        r#"{{"id":"{}","at":{at},"node":"{}","source":"hook","run":"{}","agent":"{}","session":"{}","turn":null,"actor":null,"kind":"model_request.completed","version":9,"data":{{"later":1}}}}"#,
        event_id(id),
        node_id(1),
        run_id(run),
        agent_id(agent),
        session_id(session),
    )
}

/// A choice of a tier by the default, on the harness `cli` and a model of the tests, for a
/// session found on the node 1 in the workspace 1.
pub(crate) fn chosen(tier: Tier) -> Chosen {
    Chosen {
        harness: harness("cli"),
        node: node_id(1),
        workspace: workspace_id(1),
        tier,
        model: model("model-of-the-tests"),
        effort: None,
        account: None,
        reason: Reason {
            harness: None,
            tier: TierSource::Default {},
            downgraded_from: None,
            account: None,
            node: None,
            workspace: None,
        },
    }
}

/// A decision of the session `session` at a level, by the event `id` at `second`.
pub(crate) fn decided(
    id: u8,
    second: u64,
    (run, agent, session): (u8, u8, u8),
    level: Level,
    tier: Tier,
) -> String {
    text(EventFields {
        run: Some(run_id(run)),
        agent: Some(agent_id(agent)),
        session: Some(session_id(session)),
        ..fields(
            id,
            second,
            Data::PlacementDecided(Decided {
                placement: chosen(tier),
                level,
            }),
        )
    })
}

/// A decision in shadow of the worker `harness_id` that a harness started natively in the session
/// `session` of the run `run`, by the event `id` at `second`: a `placement.decided` of the session
/// whose agent is the worker.
pub(crate) fn worker_decided(
    id: u8,
    second: u64,
    (run, session): (u8, u8),
    harness_id: &str,
    tier: Tier,
) -> String {
    text(EventFields {
        run: Some(run_id(run)),
        agent: Some(worker_of(session, harness_id)),
        session: Some(session_id(session)),
        ..fields(
            id,
            second,
            Data::PlacementDecided(Decided {
                placement: chosen(tier),
                level: Level::Shadow,
            }),
        )
    })
}

/// The text of a shadow decision as the writer writes it, under the event `id`, on the node 2.
pub(crate) fn written(event: ShadowEvent, id: u8) -> String {
    text(event.fields(event_id(id), node_id(2)))
}

/// A new store in memory.
pub(crate) fn store() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(time(0), [7; RANDOM_BYTES])))
}

/// A store that took the texts, each alone, in their order.
pub(crate) fn store_of(texts: &[String]) -> MemoryStore {
    let mut store = store();
    for text in texts {
        store
            .append(vec![text.clone()])
            .expect("the store takes the text");
    }
    store
}

/// The ledger of a store that holds the texts.
pub(crate) fn ledger_of(texts: &[String]) -> Ledger {
    let mut ledger = Ledger::new();
    rebuild(&mut ledger, &store_of(texts).reader()).expect("the store reads");
    ledger
}

/// The model of a tier on the harness `cli` in the policies of the tests.
pub(crate) fn model_of(tier: Tier) -> DialSetting {
    model(&format!("model-{}", tier_name(tier)))
}

/// The stored name of a tier.
fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Max => "max",
        Tier::Deep => "deep",
        Tier::Standard => "standard",
        Tier::Fast => "fast",
        Tier::Bulk => "bulk",
    }
}

/// A policy whose default is `standard`, with a dial of each tier given on the harness `cli`,
/// dearer the higher the tier, and the routes given in their order.
pub(crate) fn policy(tiers: &[Tier], routes: Vec<Route>) -> Policy {
    let dials = tiers
        .iter()
        .map(|tier| {
            let cost = match tier {
                Tier::Max => 50,
                Tier::Deep => 25,
                Tier::Standard => 15,
                Tier::Fast => 5,
                Tier::Bulk => 1,
            };
            Dial::new(harness("cli"), *tier, model_of(*tier), None, cost)
        })
        .collect();
    let mut policy = Policy::new(Tier::Standard, dials);
    policy.routes = routes;
    policy
}

/// A route of the installation's own that gives a tier where the kind of the request is `kind`.
pub(crate) fn on_kind(name: &str, of: &str, tier: Tier) -> Route {
    let mut route = Route::new(name.parse().expect("a name of a rule"), None, tier);
    route.when.kind = Some(kind(of));
    route
}

/// A route of a project that gives a tier where the role of the request is `role`.
pub(crate) fn on_role(name: &str, project: u8, of: &str, tier: Tier) -> Route {
    let mut route = Route::new(
        name.parse().expect("a name of a rule"),
        Some(project_id(project)),
        tier,
    );
    route.when.role = Some(role(of));
    route
}

/// The tests of the world itself, which is a module of the tests.
mod tests {
    use hive_core::event::{ReadEvent, Why};

    use super::unread_completed;

    /// The request of [`unread_completed`] is kept unread for its version, which is later than
    /// every version of its kind that this build reads, and not for its data.
    #[test]
    fn an_unread_request_is_kept_unread_for_its_later_version() {
        let text = unread_completed(1, 0, (1, 1, 1));
        let read: ReadEvent = text.parse().expect("the text of an event");
        let ReadEvent::Unread(unread) = &read else {
            panic!(
                "the request of unread_completed is read, so it states a version that this build reads"
            );
        };
        assert_eq!(
            unread.why(),
            Why::Version,
            "the request of unread_completed is kept unread for another part than its version, so it states a version that this build reads"
        );
    }
}
