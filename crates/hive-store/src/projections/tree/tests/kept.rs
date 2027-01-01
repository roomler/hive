//! The state of a session that is kept beside its moves: what a session reads as by it is what all its
//! moves give, in whatever order they came, late ones and ends that are taken back among them.

use hive_core::spine::Session;
use hive_testkit::golden::format::GoldenLog;

use super::waits::happens;
use super::*;
use crate::projections::tree::activity::{MADE, Online};

/// Where the state that is kept is dropped.
const KEPT: &str = "Kept in crates/hive-store/src/projections/tree/activity.rs";

/// The state of a session by what is kept, with its node online.
fn by_what_is_kept(tree: &Tree, activity: &Activity, session: &Session, at: Timestamp) -> StateAt {
    let online = Online {
        after_report: Duration::ZERO,
        here: Some(session.placement.node()),
    };
    (tree.state(session.id, activity, at, online)).expect("a session of the tree has a state")
}

/// Holds the state of every session of a tree, read by what is kept of its moves, to the last of the
/// states that all its moves give.
pub(super) fn as_all_moves_give(tree: &Tree, activity: &Activity, when: &dyn Fn() -> String) {
    for session in tree.sessions.values() {
        assert_eq!(
            Some(&by_what_is_kept(tree, activity, session, time(0))),
            tree.states(session.id, activity).last(),
            "{}: the state that is kept of a session: look at {KEPT}",
            when()
        );
    }
}

/// A turn, an end, a resume or a compaction by itself, or a call, which moves no state and takes an end
/// back, as the number `draw` says.
fn moves_on(draw: u8) -> Data {
    let ended = |cause| session::Ended {
        cause,
        harness_id: None,
    };
    match draw % 9 {
        0 | 1 => waits::turn_started(),
        2 | 3 => waits::turn_finished(),
        4 => ended(EndCause::Closed {}).into(),
        5 => ended(EndCause::Lost {}).into(),
        6 => waits::resumed(),
        7 => session::Compacted {
            context_before: None,
            context_after: None,
        }
        .into(),
        _ => tool::Called {
            harness_id: None,
            tool: ExternalId::from_reported("Bash").expect("an id"),
            class: None,
        }
        .into(),
    }
}

/// Requests, decisions, ends of calls, questions, turns, ends, resumes and compactions of one session come
/// in an order that has nothing to do with their times, some of them at one time. After each, or after a
/// few, the state by what is kept is the one that all the moves give, and often it outlasted what
/// came.
#[test]
fn the_state_that_is_kept_is_the_one_that_all_moves_give() {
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
    // How often what was kept outlasted the events that came.
    let mut by_kept = 0;
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for seed in 1..=600_u64 {
        // A plain generator of numbers, so that a seed gives the same run on every machine.
        let mut drawn = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut draw = |of: u64| {
            drawn ^= drawn << 13;
            drawn ^= drawn >> 7;
            drawn ^= drawn << 17;
            u8::try_from((drawn >> 24) % of).expect("a small number")
        };
        let mut store = store();
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        let (mut tree, mut activity) = (Tree::default(), Activity::default());
        let mut reached = [None, None];
        let mut said = Vec::new();
        let mut made = 0_u8;
        for _ in 0..14 {
            let group = match draw(125) {
                what @ 0..85 => happens(what, session),
                what => vec![(moves_on(what), false)],
            };
            // A few seconds for all of them, so that many come late and some share a time.
            let at = (from.checked_add(
                Duration::from_millis(1000 * u64::from(draw(25))).expect("a duration"),
            ))
            .expect("a time");
            for (data, is_of_worker) in group {
                made += 1;
                let name = data.name();
                let is_in_turn = ["turn.", "permission.", "tool.", "rule."]
                    .iter()
                    .any(|family| name.starts_with(family));
                let is_ruled = matches!(data, Data::RuleDecided(_));
                let worker = || AgentId::worker(session, &waits::worker());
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
                        Some(worker())
                    } else {
                        asked.agent
                    },
                    session: (name != "agent.finished").then_some(session),
                    turn: asked.turn.filter(|_| is_in_turn),
                    actor: None,
                    data,
                };
                if let Some(key) = fields.key() {
                    fields.id = EventId::derived(&key);
                }
                let event = Event::new(fields).unwrap_or_else(|why| panic!("{why}"));
                said.push(format!("{at} {}", event.data.name()));
                let text = serde_json::to_string(&event).expect("an event is written as JSON");
                store
                    .append(vec![text])
                    .expect("the store in memory appends");
            }
            let reader = store.reader();
            reached[0] = catch_up(&mut tree, &reader, reached[0].as_ref()).expect("it reads");
            reached[1] = catch_up(&mut activity, &reader, reached[1].as_ref()).expect("it reads");
            if draw(4) == 0 {
                continue;
            }
            let record = tree.sessions.get(&session).expect("the session");
            let before = MADE.with(core::cell::Cell::get);
            let state = by_what_is_kept(&tree, &activity, record, at).state;
            by_kept += usize::from(MADE.with(core::cell::Cell::get) == before);
            *seen.entry(format!("{state:?}")).or_default() += 1;
            let when = || format!("the seed {seed} after {said:#?}");
            as_all_moves_give(&tree, &activity, &when);
        }
    }
    assert!(
        by_kept > 200,
        "what is kept outlasts events often: {by_kept}"
    );
    // The session is one of a worker, whose finished turns wait for nothing known.
    for state in ["Running", "Waiting", "Ended", "Idle(Unknown)"] {
        let times = seen.get(state).copied().unwrap_or_default();
        assert!(times > 100, "the drawn runs are often {state}: {seen:?}");
    }
}
