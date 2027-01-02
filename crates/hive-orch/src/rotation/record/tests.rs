use std::collections::BTreeSet;

use hive_core::clock::Draw;
use hive_core::event::{agent, run, session};
use hive_core::id::{ExternalId, PersonId, ProjectId, RANDOM_BYTES, WorkspaceId};
use hive_core::placement::PlacementFields;
use hive_core::spine::{Hosting, Shape, Trigger};
use hive_core::strategy::config;
use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _};
use hive_store::log::follow::Followers;
use hive_store::projections::tree::Tree;
use proptest::prelude::*;

use super::*;
use crate::rotation::decide::{Kept, LARGE, Standing, Way, come_back, rotate};

/// The instant `second` seconds after the start of every test.
fn at(second: i64) -> Timestamp {
    Timestamp::from_unix_millis(1_765_000_000_000 + second * 1_000)
        .unwrap_or_else(|error| panic!("{error:?}"))
}

/// Ten bytes that no other call with other numbers gives.
fn random(sort: u8, number: u32) -> [u8; RANDOM_BYTES] {
    let mut bytes = [sort; RANDOM_BYTES];
    bytes[1..5].copy_from_slice(&number.to_be_bytes());
    bytes
}

fn body(number: u32) -> BodyRef {
    BodyRef::try_from(format!("sha256:{number:064x}")).unwrap_or_else(|error| panic!("{error:?}"))
}

fn person() -> Actor {
    Actor::Person {
        person: PersonId::new(at(0), random(1, 0)),
    }
}

fn node(number: u32) -> NodeId {
    NodeId::new(at(0), random(2, number))
}

/// The log of one run: its agent, a worker of that agent, and the sessions of both as they go.
struct Log {
    events: Vec<Event>,
    run: RunId,
    agent: AgentId,
    worker: AgentId,
    second: i64,
}

impl Log {
    /// The first generation of the agent lives, and its worker has a session of its own.
    fn new() -> (Self, Before) {
        let mut log = Self {
            events: Vec::new(),
            run: RunId::new(at(0), random(3, 0)),
            agent: AgentId::new(at(0), random(4, 0)),
            worker: AgentId::new(at(0), random(4, 1)),
            second: 0,
        };
        let run = run::Started {
            project: ProjectId::new(at(0), random(5, 0)),
            name: "ep-26".parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: PersonId::new(at(0), random(1, 0)),
        };
        log.push((None, None), Some(person()), run.into());
        for (agent, parent, name) in [
            (log.agent, None, "finish-1"),
            (log.worker, Some(log.agent), "mixer"),
        ] {
            let started = agent::Started {
                parent,
                step: None,
                template: None,
                name: name.parse().expect("a name"),
                role: None,
                hosting: Hosting::OwnSession,
                brief: None,
                worker: None,
            };
            log.push((Some(agent), None), None, started.into());
        }
        let first = log.start(log.agent, 1);
        log.start(log.worker, 1_000);
        (log, first)
    }

    fn id(&self) -> EventId {
        let number = u32::try_from(self.events.len()).expect("a short log");
        EventId::new(at(self.second), random(6, number))
    }

    fn push(
        &mut self,
        (agent, session): (Option<AgentId>, Option<SessionId>),
        actor: Option<Actor>,
        data: Data,
    ) {
        self.second += 1;
        let mut fields = EventFields {
            id: self.id(),
            at: at(self.second),
            node: node(0),
            source: Source::Hive,
            run: Some(self.run),
            agent,
            session,
            turn: None,
            actor,
            data,
        };
        // A start that names the harness's id of its session has the id that is derived from it.
        if let Some(key) = fields.key() {
            fields.id = EventId::derived(&key);
        }
        let event = Event::new(fields);
        self.events
            .push(event.unwrap_or_else(|error| panic!("{error:?}")));
    }

    /// The session of an agent under the id of the harness with this number, not started yet.
    fn session(number: u32) -> (SessionId, ExternalId) {
        let id = ExternalId::from_reported(&format!("conversation-{number}")).expect("an id");
        let harness = "claude-code".parse().expect("a harness");
        (SessionId::derived(&harness, None, &id), id)
    }

    /// The start of a session, as the harness reports it.
    fn start(&mut self, agent: AgentId, number: u32) -> Before {
        let (session, id) = Self::session(number);
        let started = session::Started {
            harness: "claude-code".parse().expect("a harness"),
            workspace: WorkspaceId::new(at(0), random(7, 0)),
            harness_id: Some(id),
        };
        self.push((Some(agent), Some(session)), None, started.into());
        Before {
            run: self.run,
            agent,
            session,
            node: node(0),
            end: None,
        }
    }

    /// The tree after these events.
    fn tree(&self) -> Followers {
        let texts = self
            .events
            .iter()
            .map(|event| serde_json::to_string(event).expect("an event is JSON"));
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at(0), random(9, 0))));
        store
            .append(texts.collect())
            .expect("the store in memory appends");
        let mut seen = Followers::new();
        seen.add(Tree::default()).expect("one tree");
        seen.rebuild(&store.reader())
            .expect("the store in memory reads");
        seen
    }
}

fn next(number: u32, cause: RotationCause) -> Next {
    Next {
        session: Log::session(number).0,
        node: node(1),
        cause,
        how: CarryHow::Pack,
        body: body(number),
    }
}

const IDS: [u32; 2] = [100, 101];

fn ids() -> [EventId; 2] {
    IDS.map(|number| EventId::new(at(9), random(8, number)))
}

/// A session that lives ends as rotated, and one that ended keeps its end. Both events name who
/// asked, each at the node of its session.
#[test]
fn a_rotation_writes_one_end_and_one_launch() {
    let (_, first) = Log::new();
    for (end, cause, how, written) in [
        (
            None,
            RotationCause::Context,
            CarryHow::Handoff,
            RotationCause::Context,
        ),
        (
            Some(EndCause::Closed {}),
            RotationCause::Cache,
            CarryHow::Pack,
            RotationCause::Cache,
        ),
        (
            Some(EndCause::Rotated {}),
            RotationCause::Context,
            CarryHow::Handoff,
            RotationCause::Context,
        ),
        (
            Some(EndCause::Lost {}),
            RotationCause::Cache,
            CarryHow::Pack,
            RotationCause::Loss,
        ),
    ] {
        let before = Before { end, ..first };
        let next = Next {
            how,
            ..next(2, cause)
        };
        let events = rotated(&before, next, &person(), at(9), ids())
            .unwrap_or_else(|error| panic!("{error:?}"));
        let launched = events.last().expect("a launch");
        assert_eq!(launched.session, Some(Log::session(2).0));
        assert_eq!(launched.node, node(1));
        assert_eq!(
            launched.data,
            Data::from(Launched {
                rotation: Some(written),
                carry: Some(Carry { how, body: body(2) }),
                continues: Some(first.session),
            })
        );
        let ends = &events[..events.len() - 1];
        assert_eq!(ends.len(), usize::from(end.is_none()), "{end:?}");
        for ended in ends {
            assert_eq!((ended.session, ended.node), (Some(first.session), node(0)));
            assert_eq!(
                ended.data,
                Data::from(Ended {
                    cause: EndCause::Rotated {},
                    harness_id: None,
                })
            );
        }
        for event in &events {
            assert_eq!(event.actor, Some(person()));
            assert_eq!(
                (event.run, event.agent),
                (Some(first.run), Some(first.agent))
            );
        }
    }
}

/// The end of a session that waits for a word is the end that a rotation writes, and nothing beside it.
#[test]
fn a_session_that_rests_ends_as_rotated_and_starts_nothing() {
    let (_, first) = Log::new();
    let events = rotated(
        &first,
        next(2, RotationCause::Context),
        &person(),
        at(9),
        ids(),
    )
    .unwrap_or_else(|error| panic!("{error:?}"));
    let end = rests(&first, &person(), at(9), ids()[0]);
    assert_eq!(end.unwrap_or_else(|error| panic!("{error:?}")), events[0]);
}

/// A session is no generation after itself.
/// A resume in place is one event of the same session, which says what led to it, where the session runs
/// from then on, and who asked.
#[test]
fn a_resume_in_place_says_why_where_and_who() {
    let (_, before) = Log::new();
    let placement = Placement::new(PlacementFields::Observed {
        harness: "claude-code".parse().expect("a harness"),
        node: before.node,
        workspace: WorkspaceId::new(at(0), random(7, 0)),
        model: None,
        effort: None,
        account: None,
    })
    .unwrap_or_else(|error| panic!("{error:?}"));
    let [id, _] = ids();
    for cause in [None, Some(RotationCause::Cache)] {
        for placement in [None, Some(placement.clone())] {
            for actor in [None, Some(person())] {
                let event = resumed(
                    &before,
                    cause,
                    placement.clone(),
                    actor.as_ref(),
                    at(100),
                    id,
                )
                .expect("an event");
                assert_eq!((event.id, event.at, event.node), (id, at(100), before.node));
                assert_eq!(event.session, Some(before.session));
                assert_eq!(
                    (event.run, event.agent),
                    (Some(before.run), Some(before.agent))
                );
                assert_eq!(event.actor, actor);
                let expected = Resumed {
                    rotation: cause,
                    placement: placement.clone(),
                };
                assert_eq!(event.data, expected.into());
            }
        }
    }
}

#[test]
fn a_session_never_continues_itself() {
    let (_, first) = Log::new();
    let same = Next {
        session: first.session,
        ..next(2, RotationCause::Context)
    };
    assert!(rotated(&first, same, &person(), at(9), ids()).is_err());
}

/// What happens to the agent in the property.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// A cause fires.
    Fires(RotationCause),
    /// The session ends without Hive.
    Ends(EndCause),
    /// Somebody comes back to a generation of the agent, counted back from the latest.
    ComesBack(usize),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        proptest::sample::select(vec![
            RotationCause::Context,
            RotationCause::Cache,
            RotationCause::Account,
            RotationCause::Tier,
            RotationCause::Place,
            RotationCause::Loss,
        ])
        .prop_map(Step::Fires),
        proptest::sample::select(vec![
            EndCause::Closed {},
            EndCause::Crashed {},
            EndCause::Killed {},
            EndCause::Lost {},
        ])
        .prop_map(Step::Ends),
        (0_usize..4).prop_map(Step::ComesBack),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..config() })]

    /// The property of the ticket: an agent stays the same through any sequence of rotations. In the
    /// tree that the events give, it is one agent of one run, with its name, its parent and its
    /// worker, and its sessions are its generations in their order.
    #[test]
    fn the_agent_stays_the_same_through_any_sequence_of_rotations(
        steps in proptest::collection::vec((step(), any::<(bool, bool)>()), 1..24),
    ) {
        let (mut log, first) = Log::new();
        let mut sessions = vec![first];
        let mut causes = vec![None];
        // The generations with which Hive went on once they had ended.
        let mut went_on = BTreeSet::new();
        for (step, (warm, big)) in steps {
            let latest = sessions.len() - 1;
            let (at_session, decision) = match step {
                Step::Ends(cause) => {
                    if sessions[latest].end.is_none() {
                        let ended = Ended { cause, harness_id: None };
                        let tree = (Some(log.agent), Some(sessions[latest].session));
                        log.push(tree, None, ended.into());
                        sessions[latest].end = Some(cause);
                    }
                    continue;
                }
                Step::Fires(_) => (latest, None),
                Step::ComesBack(back) => (latest.saturating_sub(back), Some(())),
            };
            let before = sessions[at_session];
            let standing = Standing {
                end: before.end,
                turn_left: true,
                warm,
                context: Some(if big { LARGE } else { LARGE - 1 }),
                handoff: Kept::None,
                refused: false,
            };
            let decision = match (step, decision) {
                (Step::Fires(cause), _) => rotate(cause, &standing, LARGE),
                _ => come_back(&standing, LARGE),
            };
            log.second += 1;
            let now = at(log.second);
            if decision.way == Way::Resume {
                if before.end.is_some() {
                    // The later generation, where one lives, is another matter: nobody goes back
                    // to an older one while the agent works.
                    if sessions[latest].end.is_none() {
                        continue;
                    }
                    let event = resumed(&before, decision.cause, None, Some(&person()), now, log.id())
                        .unwrap_or_else(|error| panic!("{error:?}"));
                    log.events.push(event);
                    went_on.insert(at_session);
                    sessions[at_session].end = None;
                    if at_session != latest {
                        // It goes on as the generation that it was, and ends again.
                        let tree = (Some(log.agent), Some(before.session));
                        let closed = Ended { cause: EndCause::Closed {}, harness_id: None };
                        log.push(tree, None, closed.into());
                        sessions[at_session].end = Some(EndCause::Closed {});
                    }
                }
                continue;
            }
            if at_session != latest && sessions[latest].end.is_none() {
                continue;
            }
            let number = u32::try_from(sessions.len()).expect("few sessions") + 1;
            let cause = decision.cause.expect("a new generation names its cause");
            let ids = [
                EventId::new(now, random(8, number * 2)),
                EventId::new(now, random(8, number * 2 + 1)),
            ];
            let events = rotated(&before, next(number, cause), &person(), now, ids)
                .unwrap_or_else(|error| panic!("{error:?}"));
            log.events.extend(events);
            sessions[at_session].end = before.end.or(Some(EndCause::Rotated {}));
            sessions.push(log.start(log.agent, number));
            causes.push(Some(cause));
        }

        let seen = log.tree();
        let tree = seen.get::<Tree>().expect("the tree");
        prop_assert_eq!(tree.runs().len(), 1);
        let agents: Vec<AgentId> = tree.agents(log.run).iter().map(|node| node.agent.id).collect();
        prop_assert_eq!(agents, vec![log.agent, log.worker]);
        let agent = &tree.agent(log.agent).expect("the agent").agent;
        prop_assert_eq!(agent.name.as_str(), "finish-1");
        prop_assert_eq!(agent.parent, None);
        let worker = &tree.agent(log.worker).expect("its worker").agent;
        prop_assert_eq!(worker.parent, Some(log.agent));
        prop_assert_eq!(tree.sessions(log.worker).len(), 1);

        let generations = tree.sessions(log.agent);
        prop_assert_eq!(generations.len(), sessions.len());
        for ((at, session), cause) in generations.iter().enumerate().zip(&causes) {
            prop_assert_eq!(session.id, sessions[at].session);
            prop_assert_eq!(session.agent, log.agent);
            prop_assert_eq!(usize::try_from(session.generation.get()).ok(), Some(at + 1));
            prop_assert_eq!(session.rotation, *cause);
            prop_assert_eq!(session.end.as_ref().map(|end| end.cause), sessions[at].end);
            // Of a first session with which Hive went on at somebody's word this says nothing.
            if at > 0 || !went_on.contains(&at) {
                prop_assert_eq!(tree.launched(session.id), at > 0);
            }
        }
        let living = generations.iter().filter(|session| session.end.is_none());
        prop_assert!(living.count() <= 1);
    }
}
