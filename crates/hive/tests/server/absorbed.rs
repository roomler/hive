//! A log in which runs and agents are absorbed, as `hive-store`'s `tests/lineage.rs` writes them:
//! a chain of three sessions continued by hand, the second with a worker of its own session that
//! the third continues, a run alone, and a run around a continued session with a worker hosted in
//! its session, absorbed and then ended. Played cut after each of its events, the ids of the runs
//! and agents that a later event absorbs name, before it, runs and agents of their own, and the
//! cursors of the lists, gathered at every cut, name places of runs that a later cut absorbed.

use std::collections::BTreeMap;

use hive_api::server::read::World;
use hive_core::actor::Actor;
use hive_core::event::session::{Derivation, DerivedHow, ReportOn};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, KindName, ReportKey, Source, agent, run, session,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::spine::{EndCause, Hosting, Project, ProjectFields, RunOutcome, Shape, Trigger};
use hive_core::time::{Duration, Timestamp};
use hive_testkit::mock_api::golden::{Checkpoint, GoldenLog, GoldenViews, InstallationFacts};

fn time(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    start
        .checked_add(Duration::from_millis(second * 1000).expect("a duration"))
        .expect("a time")
}

fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

#[derive(Clone, Copy)]
struct Ids {
    run: RunId,
    agent: AgentId,
    session: SessionId,
    node: NodeId,
}

struct Log {
    here: NodeId,
    person: PersonId,
    project: ProjectId,
    harness: HarnessName,
    made: u8,
    starts: BTreeMap<SessionId, EventId>,
    texts: Vec<String>,
}

impl Log {
    fn new() -> Self {
        Self {
            here: NodeId::new(time(0), random(1, 1)),
            person: PersonId::new(time(0), random(5, 1)),
            project: ProjectId::new(time(0), random(6, 1)),
            harness: "claude-code".parse().expect("a name"),
            made: 0,
            starts: BTreeMap::new(),
            texts: Vec::new(),
        }
    }

    fn push(
        &mut self,
        (source, node): (Source, NodeId),
        second: u64,
        tree: (RunId, Option<AgentId>, Option<SessionId>),
        actor: Option<Actor>,
        data: Data,
    ) {
        self.made += 1;
        let at = time(second);
        let mut fields = EventFields {
            id: EventId::new(at, random(7, self.made)),
            at,
            node,
            source,
            run: Some(tree.0),
            agent: tree.1,
            session: tree.2,
            turn: None,
            actor,
            data,
        };
        if let Data::SessionStarted(start) = &fields.data
            && let (Some(harness_id), Some(session)) = (&start.harness_id, fields.session)
        {
            fields.source = Source::Hook;
            fields.id = EventId::derived(&EventKey {
                session,
                kind: KindName::of::<session::Started>(),
                harness_id: harness_id.clone(),
            });
        }
        if let Data::SessionReported(report) = &fields.data {
            fields.id = EventId::reported(&ReportKey {
                about: report.about,
                kind: KindName::of::<session::Reported>(),
                source: fields.source.clone(),
            });
        }
        if let (Data::SessionStarted(_), Some(session)) = (&fields.data, fields.session) {
            self.starts.insert(session, fields.id);
        }
        let event = Event::new(fields).expect("the event keeps the rules of its kind");
        self.texts
            .push(serde_json::to_string(&event).expect("an event is written as JSON"));
    }

    fn run(&mut self, second: u64, run: RunId, name: &str) {
        let data = run::Started {
            project: self.project,
            name: name.parse().expect("a name"),
            trigger: Trigger::Person,
            parent: None,
            step: None,
            r#loop: None,
            shape: Some(Shape::OneAgent {}),
            ticket: None,
            owner: self.person,
        };
        let person = Actor::Person {
            person: self.person,
        };
        let from = (Source::Hive, self.here);
        self.push(from, second, (run, None, None), Some(person), data.into());
    }

    fn agent(
        &mut self,
        second: u64,
        (run, agent): (RunId, AgentId),
        (parent, hosting): (Option<AgentId>, Hosting),
    ) {
        let data = agent::Started {
            parent,
            step: None,
            template: None,
            name: "root".parse().expect("a name"),
            role: None,
            hosting,
            brief: None,
            worker: None,
        };
        let from = (Source::Hive, self.here);
        self.push(from, second, (run, Some(agent), None), None, data.into());
    }

    fn start(&mut self, second: u64, ids: Ids, harness_id: Option<ExternalId>) {
        let data = session::Started {
            harness: self.harness.clone(),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            harness_id,
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((Source::Hive, ids.node), second, tree, None, data.into());
    }

    fn by_hand(&mut self, second: u64, harness_id: &str) -> Ids {
        let id = ExternalId::from_reported(harness_id).expect("an id");
        let session = SessionId::derived(&self.harness, None, &id);
        let ids = Ids {
            run: RunId::derived(session),
            agent: AgentId::derived(session),
            session,
            node: self.here,
        };
        self.run(second, ids.run, &format!("session-{harness_id}"));
        self.agent(second, (ids.run, ids.agent), (None, Hosting::OwnSession));
        self.start(second, ids, Some(id));
        ids
    }

    fn report(&mut self, second: u64, ids: Ids, on: ReportOn) {
        let about = *self
            .starts
            .get(&ids.session)
            .expect("the start comes first");
        let data = session::Reported { about, on };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((Source::Hook, ids.node), second, tree, None, data.into());
    }

    fn end(&mut self, second: u64, ids: Ids) {
        let data = session::Ended {
            cause: EndCause::Closed {},
            harness_id: None,
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((Source::Hook, ids.node), second, tree, None, data.into());
    }

    fn run_ended(&mut self, second: u64, run: RunId) {
        let data = run::Ended {
            outcome: RunOutcome::Closed,
        };
        let from = (Source::Hive, self.here);
        self.push(from, second, (run, None, None), None, data.into());
    }
}

fn lineage(from: &str) -> ReportOn {
    ReportOn::Started {
        model: None,
        effort: None,
        account: None,
        derived_from: Some(vec![Derivation {
            how: DerivedHow::Resumed,
            session: ExternalId::from_reported(from).expect("an id"),
        }]),
    }
}

/// The log, with a checkpoint after each of its events and nothing stated of its views, and the
/// world that it plays in.
pub fn log() -> (GoldenLog, World) {
    let mut log = Log::new();
    let first = log.by_hand(0, "first");
    log.end(5, first);
    let second = log.by_hand(10, "second");
    log.report(11, second, lineage("first"));
    let reported = ExternalId::from_reported("helper").expect("an id");
    let helper = Ids {
        run: second.run,
        agent: AgentId::worker(second.session, &reported),
        session: SessionId::derived(&log.harness, None, &reported),
        node: second.node,
    };
    log.agent(
        12,
        (second.run, helper.agent),
        (Some(second.agent), Hosting::OwnSession),
    );
    log.start(12, helper, Some(reported));
    log.end(15, helper);
    log.end(16, second);
    let third = log.by_hand(20, "third");
    log.report(21, third, lineage("helper"));
    let alone = log.by_hand(30, "alone");
    let fourth = log.by_hand(40, "fourth");
    log.end(45, fourth);
    let fifth = log.by_hand(50, "fifth");
    log.report(51, fifth, lineage("fourth"));
    let hosted = AgentId::worker(
        fifth.session,
        &ExternalId::from_reported("hosted").expect("an id"),
    );
    log.agent(
        52,
        (fifth.run, hosted),
        (Some(fifth.agent), Hosting::InSession),
    );
    log.end(60, fifth);
    log.run_ended(60 + 3600, fifth.run);
    log.end(3700, alone);
    log.run_ended(3701, alone.run);
    let project = Project::new(ProjectFields {
        id: log.project,
        name: "lineage".parse().expect("a name"),
        parent: None,
        sealed: false,
    })
    .expect("a project");
    let world = World {
        projects: vec![(None, vec![project])],
        nodes: vec![(log.here, Some("here".to_owned()))],
        ..World::default()
    };
    let checkpoints = (1..=log.texts.len())
        .map(|after| Checkpoint {
            after: u32::try_from(after).expect("a count of lines"),
            at: time(7200),
            today: "2030-01-01".parse().expect("a day"),
            views: hive_testkit::mock_api::golden::Views::default(),
        })
        .collect();
    let views = GoldenViews {
        format: hive_testkit::mock_api::golden::FORMAT,
        installation: InstallationFacts {
            node: log.here,
            person: log.person,
            zone: "UTC".to_owned(),
        },
        checkpoints,
    };
    (
        GoldenLog {
            texts: log.texts,
            views,
        },
        world,
    )
}
