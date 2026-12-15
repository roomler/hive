//! Generations across the ids of a harness, resumes, and the ends that they take back.
//!
//! Each test writes a log as `hive-core` writes its events, gives it to a store in several orders
//! of arrival, and reads the tree that follows the store, which is one tree in every order. A test
//! that holds a store is a function of the store that it is given, `case`, which its `#[test]`
//! calls once for each store: the store in memory, and the store of block B08 once it joins.

use std::collections::BTreeMap;

use hive_core::actor::Actor;
use hive_core::clock::Draw;
use hive_core::event::session::{Derivation, DerivedHow, ReportOn};
use hive_core::event::{
    Data, Event, EventFields, EventId, EventKey, KindName, ReportKey, Source, agent, run, session,
    tool, turn,
};
use hive_core::id::{
    AgentId, ExternalId, NodeId, PersonId, ProjectId, RANDOM_BYTES, RunId, SessionId, TurnId,
    WorkspaceId,
};
use hive_core::name::HarnessName;
use hive_core::spine::{
    AgentOutcome, EndCause, Hosting, RunEnd, RunOutcome, SessionEnd, Shape, Trigger,
};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{MemoryStore, Store, StoreId, catch_up, rebuild};
use hive_store::projections::tree::Tree;

/// Where the joins, the absorptions and the ends that stand are made.
const TREE: &str = "the tree in crates/hive-store/src/projections/tree/mod.rs";

/// A time of the tests: a second after their start.
fn time(second: u64) -> Timestamp {
    let start = Timestamp::from_unix_millis(1_893_484_800_000).expect("a time");
    let since = Duration::from_millis(second * 1000).expect("a duration");
    start.checked_add(since).expect("a time")
}

/// The random bytes of a made id: a kind of id, then a number.
fn random(of: u8, number: u8) -> [u8; RANDOM_BYTES] {
    let mut random = [0; RANDOM_BYTES];
    random[0] = of;
    random[1] = number;
    random
}

/// A new store in memory.
fn memory() -> MemoryStore {
    MemoryStore::new(StoreId::new(Draw::given(time(0), [7; RANDOM_BYTES])))
}

/// A node of the tests other than the one that most events come from.
fn node(number: u8) -> NodeId {
    NodeId::new(time(0), random(1, number))
}

/// The run, the agent, the session and the node of a session of a log.
#[derive(Clone, Copy)]
struct Ids {
    run: RunId,
    agent: AgentId,
    session: SessionId,
    node: NodeId,
}

/// The texts of a log, as `hive-core` writes its events.
struct Log {
    /// The node that most events come from.
    here: NodeId,
    person: PersonId,
    project: ProjectId,
    harness: HarnessName,
    made: u8,
    /// The id of the start of each session, which a report names.
    starts: BTreeMap<SessionId, EventId>,
    texts: Vec<String>,
}

impl Log {
    fn new() -> Self {
        Self {
            here: node(1),
            person: PersonId::new(time(0), random(5, 1)),
            project: ProjectId::new(time(0), random(6, 1)),
            harness: "claude-code".parse().expect("a name"),
            made: 0,
            starts: BTreeMap::new(),
            texts: Vec::new(),
        }
    }

    /// An event at a second after the start of the tests, from a source on a node, with a made id
    /// and, where its kind is in a turn, a turn of its own. The start of a session that states the
    /// id of its harness comes from the hook under the id derived from its key, and a report has
    /// the id derived from the start that it is about.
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
        let in_turn = matches!(data, Data::TurnStarted(_) | Data::ToolCalled(_));
        let mut fields = EventFields {
            id: EventId::new(at, random(7, self.made)),
            at,
            node,
            source,
            run: Some(tree.0),
            agent: tree.1,
            session: tree.2,
            turn: in_turn.then(|| TurnId::new(at, random(9, self.made))),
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

    /// The start of a run that a person started.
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

    /// The start of an agent, for a template where one is named.
    fn agent(
        &mut self,
        second: u64,
        (run, agent): (RunId, AgentId),
        (parent, hosting): (Option<AgentId>, Hosting),
        template: Option<&str>,
    ) {
        let data = agent::Started {
            parent,
            step: None,
            template: template.map(|template| template.parse().expect("a name")),
            name: "root".parse().expect("a name"),
            role: None,
            hosting,
            brief: None,
            worker: None,
        };
        let from = (Source::Hive, self.here);
        self.push(from, second, (run, Some(agent), None), None, data.into());
    }

    /// The start of a session: from the hook under the id that its harness gave it, or from Hive.
    fn start(&mut self, second: u64, ids: Ids, harness_id: Option<ExternalId>) {
        let data = session::Started {
            harness: self.harness.clone(),
            workspace: WorkspaceId::new(time(0), random(8, 1)),
            harness_id,
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((Source::Hive, ids.node), second, tree, None, data.into());
    }

    /// A session started by hand under the id that its harness gave it, on this node, in the run
    /// and under the root agent that the ingest opens around it, all three at one second.
    fn by_hand(&mut self, second: u64, harness_id: &str) -> Ids {
        self.by_hand_on(second, harness_id, None)
    }

    /// [`Log::by_hand`] for a harness whose ids are unique on a node alone, where a node is given:
    /// the session's id is derived with that node, and its events come from it.
    fn by_hand_on(&mut self, second: u64, harness_id: &str, on: Option<NodeId>) -> Ids {
        let id = ExternalId::from_reported(harness_id).expect("an id");
        let session = SessionId::derived(&self.harness, on, &id);
        let ids = Ids {
            run: RunId::derived(session),
            agent: AgentId::derived(session),
            session,
            node: on.unwrap_or(self.here),
        };
        self.run(second, ids.run, &format!("session-{harness_id}"));
        self.agent(
            second,
            (ids.run, ids.agent),
            (None, Hosting::OwnSession),
            None,
        );
        self.start(second, ids, Some(id));
        ids
    }

    /// A report of a source on the start of a session.
    fn report(&mut self, second: u64, ids: Ids, source: Source, on: ReportOn) {
        let about = *self
            .starts
            .get(&ids.session)
            .expect("the start comes first in the log");
        let data = session::Reported { about, on };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((source, ids.node), second, tree, None, data.into());
    }

    /// An end of a session from a source, of a cause that names no actor.
    fn end(&mut self, second: u64, ids: Ids, cause: EndCause, source: Source) {
        let data = session::Ended {
            cause,
            harness_id: None,
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((source, ids.node), second, tree, None, data.into());
    }

    /// The start of a turn of a session, from a source.
    fn turn(&mut self, second: u64, ids: Ids, source: Source) {
        let data = turn::Started { harness_id: None };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((source, ids.node), second, tree, None, data.into());
    }

    /// A call of a tool in a turn of a session, from the hook.
    fn call(&mut self, second: u64, ids: Ids) {
        let data = tool::Called {
            harness_id: None,
            tool: ExternalId::from_reported("Bash").expect("an id"),
            class: None,
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((Source::Hook, ids.node), second, tree, None, data.into());
    }

    /// A resume of a session from the hook, which names no placement.
    fn resumed(&mut self, second: u64, ids: Ids) {
        let data = session::Resumed {
            rotation: None,
            placement: None,
        };
        let tree = (ids.run, Some(ids.agent), Some(ids.session));
        self.push((Source::Hook, ids.node), second, tree, None, data.into());
    }

    /// The end of the agent of a session.
    fn finished(&mut self, second: u64, ids: Ids) {
        let data = agent::Finished {
            outcome: AgentOutcome::Done,
            worker: None,
        };
        let tree = (ids.run, Some(ids.agent), None);
        self.push((Source::Hive, ids.node), second, tree, None, data.into());
    }

    /// The end of a run, of an outcome that names no actor.
    fn run_ended(&mut self, second: u64, run: RunId, outcome: RunOutcome) {
        let data = run::Ended { outcome };
        let from = (Source::Hive, self.here);
        self.push(from, second, (run, None, None), None, data.into());
    }

    /// Makes the last event of the log one of a kind that this build does not read.
    fn unread_last(&mut self) {
        let text = self.texts.pop().expect("an event");
        let kind = format!("\"kind\":\"{}\"", KindName::of::<turn::Started>().as_str());
        assert!(
            text.contains(&kind),
            "the last event is the start of a turn"
        );
        self.texts
            .push(text.replacen(&kind, "\"kind\":\"later.mark\"", 1));
    }
}

/// What a source reports of the start of a session: a lineage of `(how, id of the harness)`,
/// nearest first, or none.
fn lineage(entries: Option<&[(DerivedHow, &str)]>) -> ReportOn {
    ReportOn::Started {
        model: None,
        effort: None,
        account: None,
        derived_from: entries.map(|entries| {
            entries
                .iter()
                .map(|(how, id)| Derivation {
                    how: *how,
                    session: ExternalId::from_reported(id).expect("an id"),
                })
                .collect()
        }),
    }
}

/// The tree that follows a store given the texts of a log, in several orders of arrival: all in
/// one batch, one by one from the last, the even places after the odd, and all of them twice. A
/// tree rebuilt from each store is the tree that followed it, and the trees of every order are one.
fn follow<S: Store>(make: &impl Fn() -> S, texts: &[String]) -> Tree {
    let one =
        |place: usize| -> Vec<String> { texts.iter().skip(place).step_by(2).cloned().collect() };
    let orders: Vec<Vec<Vec<String>>> = vec![
        vec![texts.to_vec()],
        texts.iter().rev().map(|text| vec![text.clone()]).collect(),
        vec![one(1), one(0)],
        vec![texts.to_vec(), texts.to_vec()],
    ];
    let mut trees = orders.into_iter().map(|batches| {
        let mut store = make();
        let mut tree = Tree::default();
        let mut reached = None;
        for batch in batches {
            store.append(batch).expect("the store appends");
            reached =
                catch_up(&mut tree, &store.reader(), reached.as_ref()).expect("the store reads");
        }
        let mut rebuilt = Tree::default();
        rebuild(&mut rebuilt, &store.reader()).expect("the store reads");
        assert!(
            rebuilt == tree,
            "a rebuilt tree is the tree that followed: {TREE}"
        );
        tree
    });
    let first = trees.next().expect("a tree");
    for tree in trees {
        assert!(
            tree == first,
            "the tree does not depend on the order of arrival: {TREE}"
        );
    }
    first
}

/// The sessions of an agent, each with its generation.
fn generations(tree: &Tree, agent: AgentId) -> Vec<(SessionId, u32)> {
    tree.sessions(agent)
        .iter()
        .map(|session| (session.id, session.generation.get()))
        .collect()
}

/// The end of a session that stands, as the record of its agent's sessions shows it.
fn session_end(tree: &Tree, ids: Ids) -> Option<SessionEnd> {
    tree.sessions(ids.agent)
        .into_iter()
        .find(|session| session.id == ids.session)
        .expect("the tree holds the session")
        .end
        .clone()
}

/// The end of a session at a second, of the cause `closed` or `lost`.
fn ended(second: u64, lost: bool) -> Option<SessionEnd> {
    let cause = if lost {
        EndCause::Lost {}
    } else {
        EndCause::Closed {}
    };
    Some(SessionEnd {
        at: time(second),
        cause,
    })
}

/// A session that the harness continued under a new id of its own is the next generation of the
/// agent of the session it continues, in the run of that session.
#[test]
fn a_session_continued_under_a_new_id_is_the_next_generation_of_its_agent() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let resumed = DerivedHow::Resumed;
        let first = log.by_hand(0, "first");
        log.report(1, first, Source::Hook, lineage(Some(&[])));
        log.end(5, first, EndCause::Closed {}, Source::Hook);
        let second = log.by_hand(10, "second");
        log.report(
            11,
            second,
            Source::Hook,
            lineage(Some(&[(resumed, "first")])),
        );
        let third = log.by_hand(20, "third");
        let entries = [(resumed, "second"), (resumed, "first")];
        log.report(21, third, Source::Hook, lineage(Some(&entries)));
        let tree = follow(&make, &log.texts);

        assert_eq!(tree.continues(second.session), Some(first.session));
        assert_eq!(tree.continues(third.session), Some(second.session));
        let all = vec![(first.session, 1), (second.session, 2), (third.session, 3)];
        assert_eq!(generations(&tree, first.agent), all, "{TREE}");
        for later in [second, third] {
            assert_eq!(
                tree.run_and_agent(later.session),
                Some((first.run, first.agent)),
                "a continued session stands in the run and under the agent it continues: {TREE}"
            );
            assert_eq!(tree.joined(later.agent), first.agent);
            assert_eq!(generations(&tree, later.agent), all);
        }
        let third_id = ExternalId::from_reported("third").expect("an id");
        assert_eq!(
            tree.session_of(&log.harness, &third_id),
            Some((first.run, first.agent, third.session))
        );
        let runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        assert_eq!(runs, [first.run]);
        let agents: Vec<AgentId> = tree
            .agents(first.run)
            .iter()
            .map(|node| node.agent.id)
            .collect();
        assert_eq!(agents, [first.agent]);
    }
    case(memory);
}

/// A fork is a session of the agent that its own start names, and the tree moves nothing for it.
#[test]
fn a_fork_is_a_session_of_its_own_agent_and_moves_nothing() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let first = log.by_hand(0, "first");
        let second = log.by_hand(5, "second");
        let continues = [(DerivedHow::Resumed, "first")];
        log.report(6, second, Source::Hook, lineage(Some(&continues)));
        let fork = log.by_hand(10, "fork");
        let forks = [
            (DerivedHow::Forked, "second"),
            (DerivedHow::Resumed, "first"),
        ];
        log.report(11, fork, Source::Hook, lineage(Some(&forks)));
        let tree = follow(&make, &log.texts);

        assert_eq!(
            tree.continues(fork.session),
            None,
            "a fork continues nothing: {TREE}"
        );
        assert_eq!(
            tree.run_and_agent(fork.session),
            Some((fork.run, fork.agent))
        );
        assert_eq!(tree.joined(fork.agent), fork.agent);
        assert_eq!(generations(&tree, fork.agent), [(fork.session, 1)]);
        assert_eq!(
            generations(&tree, first.agent),
            [(first.session, 1), (second.session, 2)],
            "the fork takes no session from the agent of the sessions it forks"
        );
        let runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        assert_eq!(runs, [fork.run, first.run]);
    }
    case(memory);
}

/// Of the lineage, nearest first, the first entry that resumed a session that the tree holds
/// decides, and a fork before it ends the walk.
#[test]
fn the_nearest_continued_session_that_the_tree_holds_decides() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let (resumed, forked) = (DerivedHow::Resumed, DerivedHow::Forked);
        log.by_hand(0, "old");
        let near = log.by_hand(5, "near");
        // The nearest entry names a conversation that the tree does not hold.
        let skips = log.by_hand(10, "skips");
        let entries = [(resumed, "gone"), (resumed, "near"), (resumed, "old")];
        log.report(11, skips, Source::Hook, lineage(Some(&entries)));
        // A fork before an entry that the tree holds ends the walk.
        let stops = log.by_hand(20, "stops");
        let entries = [(resumed, "gone"), (forked, "near"), (resumed, "old")];
        log.report(21, stops, Source::Hook, lineage(Some(&entries)));
        // A session that starts after the one that names it is not continued by it, so that no
        // chain of joins comes back to where it began.
        let early = log.by_hand(30, "early");
        log.report(31, early, Source::Hook, lineage(Some(&[(resumed, "late")])));
        let late = log.by_hand(40, "late");
        log.report(41, late, Source::Hook, lineage(Some(&[(resumed, "early")])));
        // Two sessions state one id of a harness whose ids are unique on a node alone: the one on
        // the node of the session that names it is meant, and on another node the first to start.
        let there = log.by_hand_on(50, "twin", Some(node(2)));
        let here = log.by_hand_on(55, "twin", Some(log.here));
        let follows = log.by_hand_on(60, "follows", Some(log.here));
        log.report(
            61,
            follows,
            Source::Hook,
            lineage(Some(&[(resumed, "twin")])),
        );
        let far = log.by_hand_on(65, "far", Some(node(3)));
        log.report(66, far, Source::Hook, lineage(Some(&[(resumed, "twin")])));
        let tree = follow(&make, &log.texts);

        let continued: Vec<Option<SessionId>> = [skips, stops, early, late, follows, far]
            .map(|ids| tree.continues(ids.session))
            .into();
        let expected = [
            Some(near.session),
            None,
            None,
            Some(early.session),
            Some(here.session),
            Some(there.session),
        ];
        assert_eq!(continued, expected, "{TREE}");
        assert_eq!(
            tree.run_and_agent(skips.session),
            Some((near.run, near.agent))
        );
        assert_eq!(
            tree.run_and_agent(stops.session),
            Some((stops.run, stops.agent))
        );
    }
    case(memory);
}

/// Where the reports on a start disagree, the first that states a lineage by the order of sources,
/// then by time, then by id, stands.
#[test]
fn the_lineage_is_that_of_the_first_report_that_states_one() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let resumed = DerivedHow::Resumed;
        let alpha = log.by_hand(0, "alpha");
        let beta = log.by_hand(5, "beta");
        // The hook stands over the import of a transcript, though its report is later.
        let gamma = log.by_hand(10, "gamma");
        let transcript = lineage(Some(&[(resumed, "alpha")]));
        log.report(11, gamma, Source::TranscriptImport, transcript);
        log.report(12, gamma, Source::Hook, lineage(Some(&[(resumed, "beta")])));
        // A report that states no lineage is passed over.
        let delta = log.by_hand(20, "delta");
        log.report(21, delta, Source::Hook, lineage(None));
        let transcript = lineage(Some(&[(resumed, "alpha")]));
        log.report(22, delta, Source::TranscriptImport, transcript);
        // A report that states an empty lineage states one: its session continues nothing.
        let epsilon = log.by_hand(30, "epsilon");
        log.report(31, epsilon, Source::Hook, lineage(Some(&[])));
        let status = lineage(Some(&[(resumed, "beta")]));
        log.report(32, epsilon, Source::StatusLine, status);
        // Sources that this build does not name stand after those it names, by their names.
        let zeta = log.by_hand(40, "zeta");
        let other = |name: &str| Source::try_from(name.to_owned()).expect("a source");
        let relay = lineage(Some(&[(resumed, "alpha")]));
        log.report(41, zeta, other("relay_b"), relay);
        log.report(
            42,
            zeta,
            other("relay_a"),
            lineage(Some(&[(resumed, "beta")])),
        );
        let tree = follow(&make, &log.texts);

        let continued: Vec<Option<SessionId>> = [gamma, delta, epsilon, zeta]
            .map(|ids| tree.continues(ids.session))
            .into();
        let expected = [
            Some(beta.session),
            Some(alpha.session),
            None,
            Some(beta.session),
        ];
        assert_eq!(continued, expected, "{TREE}");
        assert_eq!(
            generations(&tree, alpha.agent),
            [(alpha.session, 1), (delta.session, 2)]
        );
    }
    case(memory);
}

/// The run and the agent that Hive opened around a session that turns out to continue another are
/// absorbed: no list shows them, and the session stands in the run it continues.
#[test]
fn the_run_around_a_continued_session_is_absorbed_into_the_run_it_continues() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let first = log.by_hand(0, "first");
        log.end(5, first, EndCause::Closed {}, Source::Hook);
        let second = log.by_hand(10, "second");
        let continues = [(DerivedHow::Resumed, "first")];
        log.report(11, second, Source::Hook, lineage(Some(&continues)));
        // A worker of the harness in the continued session, under the agent opened around it.
        let helper = AgentId::worker(
            second.session,
            &ExternalId::from_reported("helper").expect("an id"),
        );
        let hosted = (Some(second.agent), Hosting::InSession);
        log.agent(12, (second.run, helper), hosted, None);
        // The ingest closes the run that it opened around the continued session an hour after its
        // end, which is the end of the root agent that absorbed it.
        log.end(20, second, EndCause::Closed {}, Source::Hook);
        log.run_ended(20 + 3600, second.run, RunOutcome::Closed);
        let tree = follow(&make, &log.texts);

        let runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        assert_eq!(runs, [first.run], "no list shows an absorbed run: {TREE}");
        assert_eq!(tree.run(second.run).map(|run| run.id), Some(first.run));
        for run in [first.run, second.run] {
            let agents: Vec<AgentId> = tree.agents(run).iter().map(|node| node.agent.id).collect();
            assert_eq!(
                agents,
                [first.agent, helper],
                "the agents of the run that absorbed"
            );
        }
        assert_eq!(
            tree.agent(second.agent).map(|node| node.agent.id),
            Some(first.agent)
        );
        assert_eq!(
            tree.agent(helper)
                .map(|node| (node.agent.run, node.agent.parent)),
            Some((first.run, Some(first.agent))),
            "a worker of an absorbed agent stands under the agent that absorbed it: {TREE}"
        );
        assert_eq!(
            tree.host(helper).map(|session| session.id),
            Some(second.session)
        );
        assert_eq!(
            tree.run_and_agent(second.session),
            Some((first.run, first.agent))
        );
        assert_eq!(
            tree.run(first.run).and_then(|run| run.end.clone()),
            Some(RunEnd {
                at: time(20 + 3600),
                outcome: RunOutcome::Closed,
            }),
            "the end of an absorbed run counts for the run that absorbed it: {TREE}"
        );
    }
    case(memory);
}

/// The runs absorbed into a run are listed through every chain of absorbed runs, and a run that
/// absorbed none lists none. Here a session resumed by hand continues a session of a worker of the
/// run that Hive opened around a session that itself continues another: the run around the last
/// is absorbed into the run of that worker, and that run into the first.
#[test]
fn the_runs_absorbed_into_a_run_are_listed_through_every_chain() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let first = log.by_hand(0, "first");
        log.end(5, first, EndCause::Closed {}, Source::Hook);
        let second = log.by_hand(10, "second");
        let continues = [(DerivedHow::Resumed, "first")];
        log.report(11, second, Source::Hook, lineage(Some(&continues)));
        let reported = ExternalId::from_reported("helper").expect("an id");
        let helper = Ids {
            run: second.run,
            agent: AgentId::worker(second.session, &reported),
            session: SessionId::derived(&log.harness, None, &reported),
            node: second.node,
        };
        let own = (Some(second.agent), Hosting::OwnSession);
        log.agent(12, (second.run, helper.agent), own, None);
        log.start(12, helper, Some(reported));
        log.end(15, helper, EndCause::Closed {}, Source::Hook);
        log.end(16, second, EndCause::Closed {}, Source::Hook);
        let third = log.by_hand(20, "third");
        let continues = [(DerivedHow::Resumed, "helper")];
        log.report(21, third, Source::Hook, lineage(Some(&continues)));
        let alone = log.by_hand(30, "alone");
        let tree = follow(&make, &log.texts);

        let runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        assert_eq!(
            runs,
            [alone.run, first.run],
            "no list shows an absorbed run: {TREE}"
        );
        assert_eq!(tree.run(third.run).map(|run| run.id), Some(first.run));
        let absorbed =
            |run: RunId| -> Vec<RunId> { tree.runs_absorbed_into(run).into_iter().collect() };
        let mut both = vec![second.run, third.run];
        both.sort_unstable();
        assert_eq!(
            absorbed(first.run),
            both,
            "the runs absorbed into the first, through the run of the worker: {TREE}"
        );
        assert_eq!(absorbed(second.run), [third.run], "{TREE}");
        for run in [third.run, alone.run] {
            assert_eq!(absorbed(run), [], "a run that absorbed none: {TREE}");
        }
    }
    case(memory);
}

/// A resume takes back the end of its session, of its agent and of its run, whatever came first.
#[test]
fn a_resume_takes_back_the_ends_before_it() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let resumed = log.by_hand(0, "resumed");
        log.end(10, resumed, EndCause::Closed {}, Source::Hook);
        log.finished(11, resumed);
        log.run_ended(12, resumed.run, RunOutcome::Closed);
        log.resumed(20, resumed);
        // A resume at the time of the end comes after it.
        let same = log.by_hand(30, "same-time");
        log.end(40, same, EndCause::Closed {}, Source::Hook);
        log.resumed(40, same);
        // A resume before the end takes nothing back.
        let before = log.by_hand(50, "before");
        log.resumed(55, before);
        log.end(60, before, EndCause::Closed {}, Source::Hook);
        let tree = follow(&make, &log.texts);

        let ends = [resumed, same, before].map(|ids| session_end(&tree, ids));
        assert_eq!(ends, [None, None, ended(60, false)], "{TREE}");
        assert_eq!(
            tree.agent(resumed.agent)
                .and_then(|node| node.agent.end.clone()),
            None,
            "the resume takes back the end of the agent: {TREE}"
        );
        assert_eq!(tree.end(resumed.agent), None);
        assert_eq!(
            tree.run(resumed.run).and_then(|run| run.end.clone()),
            None,
            "the resume takes back the end of the run: {TREE}"
        );
    }
    case(memory);
}

/// An event of a session from a harness's source after its end, a turn or a call, takes the end
/// back as a resume does: the session went on.
#[test]
fn an_event_of_a_session_after_its_end_takes_the_end_back() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let turned = log.by_hand(0, "turned");
        log.end(10, turned, EndCause::Closed {}, Source::Hook);
        log.finished(11, turned);
        log.run_ended(12, turned.run, RunOutcome::Closed);
        log.turn(15, turned, Source::Hook);
        let called = log.by_hand(20, "called");
        log.end(30, called, EndCause::Closed {}, Source::Hook);
        log.call(35, called);
        // An event at the time of the end is not after it.
        let same = log.by_hand(40, "same-time");
        log.end(50, same, EndCause::Closed {}, Source::Hook);
        log.turn(50, same, Source::Hook);
        // An event that Hive wrote, a report, and an event of a kind that this build does not read
        // say nothing of the harness going on.
        let hive = log.by_hand(60, "hive");
        log.end(70, hive, EndCause::Closed {}, Source::Hook);
        log.turn(75, hive, Source::Hive);
        let reported = log.by_hand(80, "reported");
        log.end(90, reported, EndCause::Closed {}, Source::Hook);
        log.report(95, reported, Source::TranscriptImport, lineage(None));
        let unread = log.by_hand(100, "unread");
        log.end(110, unread, EndCause::Closed {}, Source::Hook);
        log.turn(115, unread, Source::Hook);
        log.unread_last();
        let tree = follow(&make, &log.texts);

        let ends =
            [turned, called, same, hive, reported, unread].map(|ids| session_end(&tree, ids));
        let expected = [
            None,
            None,
            ended(50, false),
            ended(70, false),
            ended(90, false),
            ended(110, false),
        ];
        assert_eq!(ends, expected, "{TREE}");
        assert_eq!(
            tree.end(turned.agent),
            None,
            "the turn takes back the end of the agent"
        );
        assert_eq!(
            tree.run(turned.run).and_then(|run| run.end.clone()),
            None,
            "the turn takes back the end of the run"
        );
    }
    case(memory);
}

/// The end `lost` that Hive wrote gives way to an end that the harness reported, whichever came
/// first and whatever their times.
#[test]
fn a_presumed_loss_gives_way_to_the_end_that_the_harness_reported() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let later = log.by_hand(0, "later");
        log.end(10, later, EndCause::Lost {}, Source::Hive);
        log.end(20, later, EndCause::Closed {}, Source::Hook);
        let earlier = log.by_hand(30, "earlier");
        log.end(50, earlier, EndCause::Lost {}, Source::Hive);
        log.end(40, earlier, EndCause::Closed {}, Source::Hook);
        // With no other end, the loss stands.
        let lost = log.by_hand(60, "lost");
        log.end(70, lost, EndCause::Lost {}, Source::Hive);
        // Where the session went on after the end that the harness reported, a later loss stands.
        let went_on = log.by_hand(80, "went-on");
        log.end(90, went_on, EndCause::Closed {}, Source::Hook);
        log.turn(95, went_on, Source::Hook);
        log.end(100, went_on, EndCause::Lost {}, Source::Hive);
        let tree = follow(&make, &log.texts);

        let ends = [later, earlier, lost, went_on].map(|ids| session_end(&tree, ids));
        let expected = [
            ended(20, false),
            ended(40, false),
            ended(70, true),
            ended(100, true),
        ];
        assert_eq!(ends, expected, "{TREE}");
    }
    case(memory);
}

/// A resume of a session of an agent that a template started takes back no end of the run.
#[test]
fn a_resume_takes_back_no_end_of_a_run_of_a_template() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        let ids = Ids {
            run: RunId::new(time(0), random(2, 1)),
            agent: AgentId::new(time(0), random(3, 1)),
            session: SessionId::new(time(0), random(4, 1)),
            node: log.here,
        };
        log.run(0, ids.run, "second-opinion");
        let own = (None, Hosting::OwnSession);
        log.agent(0, (ids.run, ids.agent), own, Some("second-opinion"));
        log.start(1, ids, None);
        log.end(10, ids, EndCause::Closed {}, Source::Hook);
        log.finished(11, ids);
        log.run_ended(12, ids.run, RunOutcome::Met);
        log.resumed(20, ids);
        let tree = follow(&make, &log.texts);

        assert_eq!(
            session_end(&tree, ids),
            None,
            "the resume takes back the end of the session"
        );
        assert_eq!(tree.end(ids.agent), None, "and of the agent");
        assert_eq!(
            tree.run(ids.run).and_then(|run| run.end.clone()),
            Some(RunEnd {
                at: time(12),
                outcome: RunOutcome::Met,
            }),
            "the run of a template keeps its end: {TREE}"
        );
    }
    case(memory);
}

/// A run that Hive opened at a later event of a session starts at the start of that session.
#[test]
fn an_opened_run_starts_no_later_than_its_root_session() {
    fn case<S: Store>(make: impl Fn() -> S) {
        let mut log = Log::new();
        // The ingest opened the run at a turn, the first event of the session that reached it, and
        // the start of the session came later from the import of its transcript.
        let id = ExternalId::from_reported("late").expect("an id");
        let session = SessionId::derived(&log.harness, None, &id);
        let late = Ids {
            run: RunId::derived(session),
            agent: AgentId::derived(session),
            session,
            node: log.here,
        };
        log.run(30, late.run, "session-late");
        let own = (None, Hosting::OwnSession);
        log.agent(30, (late.run, late.agent), own, None);
        log.turn(30, late, Source::Hook);
        log.start(10, late, Some(id));
        let middle = log.by_hand(20, "middle");
        // A start of the session after the run takes nothing from the start of the run.
        let id = ExternalId::from_reported("early").expect("an id");
        let session = SessionId::derived(&log.harness, None, &id);
        let early = Ids {
            run: RunId::derived(session),
            agent: AgentId::derived(session),
            session,
            node: log.here,
        };
        log.run(50, early.run, "session-early");
        log.agent(50, (early.run, early.agent), own, None);
        log.start(60, early, Some(id));
        let tree = follow(&make, &log.texts);

        let starts = [late, middle, early].map(|ids| tree.run(ids.run).map(|run| run.started_at));
        assert_eq!(
            starts,
            [Some(time(10)), Some(time(20)), Some(time(50))],
            "{TREE}"
        );
        assert_eq!(tree.started_at(late.agent), Some(time(10)));
        let runs: Vec<RunId> = tree.runs().iter().map(|run| run.id).collect();
        assert_eq!(
            runs,
            [early.run, middle.run, late.run],
            "runs stand newest first"
        );
    }
    case(memory);
}
