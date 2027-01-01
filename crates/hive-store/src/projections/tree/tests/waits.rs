//! The states of a session that waits for more than one thing: the projection against the reading of the kit.

use std::collections::BTreeSet;

use hive_core::body::BodyRef;
use hive_core::clock::Draw;
use hive_core::event::permission::PermissionVerdict;
use hive_core::event::template::Point;
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, KindName, ReadEvent, Source, agent, needs,
    permission, rule, session, tool, turn,
};
use hive_core::id::{AgentId, ExternalId, RANDOM_BYTES, SessionId};
use hive_core::needs::{NeedsYouId, NeedsYouKind, RaisedItem, RaisedItemFields};
use hive_core::spine::{EndCause, TurnEndCause};
use hive_core::time::{Duration, Timestamp};
use hive_testkit::golden::format::GoldenLog;
use hive_testkit::golden::standing::{Standing, seed_world};
use serde_json::Value;

use crate::contract::{MemoryStore, Store, StoreId, Writer, catch_up};
use crate::projections::tree::Tree;
use crate::projections::tree::activity::{Activity, Idle, Online, State};

/// Where a difference between a state and the views is mended.
const STATES: &str = "Tree::states in crates/hive-store/src/projections/tree/mod.rs, and the fold of crates/hive-store/src/projections/tree/activity.rs";

/// How long a node counts as online after its last report: the hour that the bench of the kit
/// states, which the kit keeps to itself.
const ONLINE_MS: u64 = 3_600_000;

/// When a node counts as online in a replay: for the hour after its last report, and no node is
/// the daemon's, as the reference reading of the kit has it.
fn online() -> Online {
    Online {
        after_report: Duration::from_millis(ONLINE_MS).expect("a duration"),
        here: None,
    }
}

/// What the views show of a state: the state and what an idle session waits for, by the names of
/// the contract.
fn shown(state: State) -> (&'static str, Option<&'static str>) {
    match state {
        State::Starting => ("starting", None),
        State::Running => ("running", None),
        State::Idle(Idle::Person) => ("idle", Some("person")),
        State::Idle(Idle::Unknown) => ("idle", Some("unknown")),
        State::Waiting => ("waiting", None),
        State::Compacting => ("compacting", None),
        State::Ended => ("ended", None),
        State::Lost => ("lost", None),
    }
}

fn time(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let since = Duration::from_millis(second * 1000).expect("a duration");
    start.checked_add(since).expect("a time")
}

fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

/// The harness's id of the worker.
pub(super) fn worker() -> ExternalId {
    ExternalId::from_reported("a worker").expect("an id of a worker")
}

fn item_id(number: u8) -> NeedsYouId {
    NeedsYouId::new(time(0), random(12, number))
}

fn body() -> BodyRef {
    BodyRef::try_from(format!("sha256:{}", "ef".repeat(32))).expect("a body")
}

pub(super) fn turn_started() -> Data {
    turn::Started { harness_id: None }.into()
}

pub(super) fn turn_finished() -> Data {
    turn::Ended::of(TurnEndCause::Finished {}).into()
}

fn requested() -> Data {
    permission::Requested {
        harness_id: None,
        tool: ExternalId::from_reported("Bash").expect("an id"),
        class: None,
    }
    .into()
}

fn question(item: u8) -> Data {
    RaisedItem::new(RaisedItemFields {
        id: item_id(item),
        kind: NeedsYouKind::Question {},
        question: body(),
        options: Vec::new(),
        recommended: None,
        deadline: None,
    })
    .expect("an item of the test")
    .into()
}

fn ended() -> Data {
    session::Ended {
        cause: EndCause::Closed {},
        harness_id: None,
    }
    .into()
}

pub(super) fn resumed() -> Data {
    session::Resumed {
        rotation: None,
        placement: None,
    }
    .into()
}

/// The refusal of a permission by a rule, which the shim takes back where nothing was `done`.
pub(super) fn refused(done: rule::Done, by_shim: bool) -> Data {
    let point = Point::try_from("permission.before_ask".to_owned()).expect("a point");
    let took = Duration::from_millis(3).expect("a duration");
    let name = "made-up".parse().expect("a name");
    let asked = rule::Asked::Deny;
    let decided = rule::Decided::by_the_daemon(name, None, point, None, asked, done, took);
    if by_shim {
        decided.made_by_the_shim().into()
    } else {
        decided.into()
    }
}

/// What happens next in a session that asks for the permission of five calls, one of them of a worker, and asks
/// five questions, as the number `draw` says: the events, each with whether the worker is their agent.
pub(super) fn happens(draw: u8, session: SessionId) -> Vec<(Data, bool)> {
    let calls = ["call-a", "call-b", "call-c", "call-d", "call-e"];
    let (what, which) = (draw / 5, usize::from(draw % 5));
    let call = ExternalId::from_reported(calls[which]).expect("an id of a call");
    let tool = ExternalId::from_reported("Bash").expect("a tool");
    let number = draw % 5;
    let of_worker = which == 2;
    let decided = |harness_id| -> Data {
        permission::Decided {
            harness_id,
            tool: tool.clone(),
            verdict: PermissionVerdict::Allow,
        }
        .into()
    };
    let own = |data: Data| vec![(data, false)];
    let asks_for = |which: usize| -> Vec<(Data, bool)> {
        let call = ExternalId::from_reported(calls[which]).expect("an id of a call");
        let request = EventId::derived(&EventKey {
            session,
            kind: KindName::of::<permission::Requested>(),
            harness_id: call.clone(),
        });
        let item = RaisedItem::new(RaisedItemFields {
            id: item_id(u8::try_from(which).expect("a small number")),
            kind: NeedsYouKind::Permission { request },
            question: body(),
            options: Vec::new(),
            recommended: None,
            deadline: None,
        });
        let asked = permission::Requested {
            harness_id: Some(call),
            tool: tool.clone(),
            class: None,
        };
        vec![
            (asked.into(), of_worker),
            (item.expect("an item").into(), of_worker),
        ]
    };
    let asks = asks_for(which);
    let refusal = |done, by_shim| (refused(done, by_shim), of_worker);
    match what {
        0 | 1 => asks,
        2 | 3 => own(decided(Some(call))),
        4 => own(tool::Finished {
            harness_id: Some(call),
            tool,
            outcome: tool::ToolOutcome::Ok,
        }
        .into()),
        5 => own(needs::Expired {
            item: item_id(number),
        }
        .into()),
        6 => own(question(10 + number)),
        7 => own(needs::Expired {
            item: item_id(10 + number),
        }
        .into()),
        8 => {
            let cause = EventId::new(time(0), random(7, 200));
            let item = item_id(if which == 0 { 1 } else { 10 + number });
            own(needs::Withdrawn { item, cause }.into())
        }
        9 => match which {
            0 => own(requested()),
            _ => own(decided(None)),
        },
        // A request that a rule refused: that alone, taken back, refused by the shim then, or with its item.
        12 => vec![asks[0].clone(), refusal(rule::Done::Applied, false)],
        13 => vec![
            asks[0].clone(),
            refusal(rule::Done::Applied, false),
            refusal(rule::Done::Unable, true),
        ],
        14 if which == 0 => vec![
            asks[0].clone(),
            refusal(rule::Done::Applied, false),
            refusal(rule::Done::Unable, true),
            refusal(rule::Done::Unreached, true),
        ],
        14 => vec![
            asks[0].clone(),
            refusal(rule::Done::Unreached, false),
            asks[1].clone(),
        ],
        // Of two requests of one agent at one time a rule refuses the first, and the person is asked for the other.
        15 => {
            let other = asks_for((which + 1) % 5);
            vec![
                asks[0].clone(),
                refusal(rule::Done::Applied, false),
                other[0].clone(),
                other[1].clone(),
            ]
        }
        10 | 11 => {
            let worker = agent::Worker {
                session,
                harness_id: worker(),
            };
            let done = agent::Finished::of(hive_core::spine::AgentOutcome::Done, Some(worker));
            vec![(done.into(), true)]
        }
        _ => match which {
            0 => own(turn_started()),
            1 => own(turn_finished()),
            _ => vec![(ended(), false), (resumed(), false)],
        },
    }
}

/// The projection and the reading of the kit, each written by itself, say the same state and since when after
/// each of many drawn runs of requests, decisions, ends, questions and turns of one session.
#[test]
fn the_tree_and_the_reading_of_the_kit_agree_on_what_a_session_waits_for() {
    let log = GoldenLog::read(&hive_testkit::mock_api::seed::folder())
        .unwrap_or_else(|why| panic!("{why}"));
    let events: Vec<Event> = (log.texts.iter())
        .filter_map(|text| match text.parse().ok()? {
            ReadEvent::Read(event) => Some(*event),
            ReadEvent::Unread(_) => None,
        })
        .collect();
    let asked = (events.iter())
        .find(|event| matches!(event.data, Data::PermissionRequested(_)))
        .expect("the seed log holds a request");
    let session = asked.session.expect("a request is in a session");
    let from = log.views.checkpoints.last().expect("a checkpoint").at;
    let (mut waited, mut refusals) = (0, 0);
    // The kinds of the events that ended a wait and let the session run.
    let mut closers = BTreeSet::new();
    for seed in 0..200_u64 {
        let mut store = MemoryStore::new(StoreId::new(Draw::given(from, [7; RANDOM_BYTES])));
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        let (mut tree, mut activity) = (Tree::default(), Activity::default());
        let mut reached = [None, None];
        let mut standing = Standing::new(seed_world());
        for text in &log.texts {
            standing.take(text).expect("the kit takes its log");
        }
        // A plain generator of numbers, so that a seed gives the same run on every machine.
        let mut drawn = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut said = Vec::new();
        let mut waits = false;
        // The items of the permissions that were raised: Hive closes none before it raises it.
        let mut raised = BTreeSet::new();
        let mut asked_for = BTreeSet::new();
        let mut made = 0_u8;
        let mut at = from;
        for _ in 0..12 {
            drawn ^= drawn << 13;
            drawn ^= drawn >> 7;
            drawn ^= drawn << 17;
            let draw = u8::try_from((drawn >> 24) % 85).expect("a small number");
            let mut is_ruled = false;
            let group = happens(draw, session);
            // A call asks once, and its item comes right behind that.
            let calls = group.iter().filter_map(|(data, _)| match data {
                Data::PermissionRequested(requested) => requested.harness_id.clone(),
                _ => None,
            });
            let calls: BTreeSet<ExternalId> = calls.collect();
            if !asked_for.is_disjoint(&calls) {
                continue;
            }
            asked_for.extend(calls);
            for (data, is_of_worker) in group {
                match &data {
                    Data::NeedsYouRaised(item) => {
                        raised.insert(item.id);
                    }
                    Data::NeedsYouExpired(needs::Expired { item })
                    | Data::NeedsYouWithdrawn(needs::Withdrawn { item, .. })
                        if !raised.contains(item) =>
                    {
                        continue;
                    }
                    _ => {}
                }
                made += 1;
                // A rule decides at the time of the request, and another request can have that time too.
                let was_ruled = is_ruled;
                is_ruled = matches!(data, Data::RuleDecided(_));
                let is_beside = was_ruled && matches!(data, Data::PermissionRequested(_));
                if !is_ruled && !is_beside {
                    at = at
                        .checked_add(Duration::from_millis(1000).expect("a duration"))
                        .expect("a time");
                }
                let mut fields = EventFields {
                    id: EventId::new(at, random(11, made)),
                    at,
                    node: asked.node,
                    source: if is_ruled {
                        Source::Hive
                    } else {
                        asked.source.clone()
                    },
                    run: asked.run,
                    agent: if is_of_worker {
                        Some(AgentId::worker(session, &worker()))
                    } else {
                        asked.agent
                    },
                    session: (data.name() != "agent.finished").then_some(session),
                    turn: None,
                    actor: None,
                    data,
                };
                let name = fields.data.name();
                let name_of_kind = name.to_string();
                if ["turn.", "permission.", "tool.", "rule."]
                    .iter()
                    .any(|family| name.starts_with(family))
                {
                    fields.turn = asked.turn;
                }
                if let Some(key) = fields.key() {
                    fields.id = EventId::derived(&key);
                }
                let event = Event::new(fields).unwrap_or_else(|why| panic!("{why}"));
                said.push(serde_json::to_string(&event.data).expect("JSON"));
                let text = serde_json::to_string(&event).expect("an event is written as JSON");
                standing.take(&text).expect("the kit takes the event");
                store
                    .append(vec![text])
                    .expect("the store in memory appends");
                let reader = store.reader();
                reached[0] = catch_up(&mut tree, &reader, reached[0].as_ref()).expect("it reads");
                reached[1] =
                    catch_up(&mut activity, &reader, reached[1].as_ref()).expect("it reads");
                let state = tree
                    .state(session, &activity, at, online())
                    .expect("the session has a state");
                let views = standing.views(at);
                let view = (views.sessions.iter())
                    .find(|view| view.session.id == session)
                    .expect("the session is in the views");
                let (name, idle_for) = shown(state.state);
                let json = |value: Result<Value, serde_json::Error>| value.expect("JSON");
                assert_eq!(
                    (Value::from(name), idle_for.map(Value::from), state.since),
                    (
                        json(serde_json::to_value(view.state)),
                        view.idle_for.map(|idle| json(serde_json::to_value(idle))),
                        view.since
                    ),
                    "the seed {seed} after {said:#?}: {STATES}, and crates/hive-testkit/src/golden/standing.rs"
                );
                refusals += u32::from(waits && is_ruled && state.state != State::Waiting);
                if waits && state.state == State::Running {
                    closers.insert(name_of_kind);
                }
                waits = state.state == State::Waiting;
                waited += u32::from(waits);
            }
        }
    }
    assert!(waited > 500, "the drawn runs wait often: {waited}");
    assert!(
        refusals > 20,
        "the drawn runs refuse a request often: {refusals}"
    );
    for kind in [
        "agent.finished",
        "needs_you.expired",
        "needs_you.withdrawn",
        "permission.decided",
        "tool.finished",
    ] {
        assert!(
            closers.contains(kind),
            "no drawn run ends a wait by {kind}: {closers:?}"
        );
    }
}
