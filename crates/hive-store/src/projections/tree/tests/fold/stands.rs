//! An agent is listed in the run that its run stands as, also where its parent was absorbed into the
//! agent itself: no run that another took in lists it alone, and its sessions and their cost are in
//! what the runs say.

use hive_core::cost::Billing;
use hive_core::event::model_request;
use proptest::prelude::*;

use super::share::{Both, Shape};
use super::*;
use crate::projections::cost::Cost;
use crate::projections::cost::amounts::Amounts;
use crate::projections::cost::day::Zone;
use crate::projections::cost::sample::{dial, prices, tokens};

/// Where the record of an agent is made.
const RECORD: &str = "Tree::agent_record in crates/hive-store/src/projections/tree/mod.rs: the run that its run stands as";

/// The shape that the answers of these logs are read in, with the time of each agent or, in a drawn
/// log, without it: the sessions of an agent that has several do not all fold together there.
const fn shape(drawn: bool) -> Shape {
    Shape {
        sessions: if drawn { 0 } else { 1 },
        own: true,
        child: true,
        run_alone: false,
    }
}

/// A session that a person started by hand, with the earlier of them that it continues.
type ByHand = Option<usize>;

/// The session that the session of a worker continues, where that one started before.
#[derive(Clone, Copy, Debug)]
enum Goes {
    /// That of the first worker that it started, which then takes it in and has itself as its parent.
    Child,
    /// That of a worker.
    Worker(usize),
    /// One by hand.
    Hand(usize),
}

/// A worker with a session of its own: the session by hand in whose run it is, the earlier worker that
/// started it where that is of the same run, the session that its own continues, and by which its
/// session stands among those of the workers.
type Worker = (usize, Option<usize>, Option<Goes>, u8);

/// The log of these sessions by hand and workers, each session with one request of a model, and the
/// runs, the agents and the sessions of it.
fn played(by_hand: &[ByHand], workers: &[Worker]) -> (Log, Vec<Ids>, Vec<Ids>) {
    let mut log = Log::new();
    let mut roots = Vec::new();
    for (at, continues) in by_hand.iter().enumerate() {
        let second = 10 * u64::try_from(at).expect("a few");
        let ids = log.by_hand(second, &format!("hand-{at}"));
        if let Some(before) = continues.filter(|before| *before < at) {
            continues_one(&mut log, second + 1, ids, &format!("hand-{before}"));
        }
        roots.push(ids);
    }
    let mut agents: Vec<(RunId, AgentId)> = Vec::new();
    for (number, (of, parent, ..)) in (0_u32..).zip(workers) {
        let (run, root, _) = roots[*of % roots.len()];
        let agent = AgentId::new(time(0), wide(22, number));
        let parent = parent
            .and_then(|at| agents.get(at))
            .filter(|(of, _)| *of == run);
        let parent = parent.map_or(root, |(_, parent)| *parent);
        let second = 100 + u64::from(number);
        log.agent(
            second,
            (run, agent),
            Some(parent),
            "worker",
            Hosting::OwnSession,
        );
        agents.push((run, agent));
    }
    let mut order: Vec<usize> = (0..workers.len()).collect();
    order.sort_by_key(|at| (workers[*at].3, *at));
    let mut sessions = Vec::new();
    for (second, at) in (200_u64..).step_by(10).zip(order) {
        let (run, agent) = agents[at];
        let session = log.named(second, (run, agent), &format!("worker-{at}"), false);
        let child = || (workers.iter()).position(|(_, parent, ..)| *parent == Some(at));
        let before = workers[at].2.and_then(|goes| match goes {
            Goes::Child => child().map(|child| format!("worker-{child}")),
            Goes::Worker(before) => (before != at).then(|| format!("worker-{before}")),
            Goes::Hand(before) => Some(format!("hand-{}", before % roots.len())),
        });
        if let Some(before) = before {
            continues_one(&mut log, second + 1, (run, agent, session), &before);
        }
        sessions.push((run, agent, session));
    }
    for (second, (run, agent, session)) in (500_u64..).zip(roots.iter().chain(&sessions)) {
        let data = model_request::Completed {
            harness_id: None,
            model: dial("model-a"),
            tokens: tokens(second, 1, 0, &[]),
            billing: Billing::NONE,
        };
        let place = (*run, Some(*agent), Some(*session));
        log.push_from(Source::Hook, second, place, None, data.into());
    }
    (log, roots, sessions)
}

/// The hook says that a session continues another under a new id of the harness.
fn continues_one(log: &mut Log, second: u64, ids: Ids, before: &str) {
    let lineage = [(DerivedHow::Resumed, before)];
    log.report(second, ids, Source::Hook, on(None, None, Some(&lineage)));
}

/// Holds that each agent that has a record is listed by one run, once, the one that its record names,
/// and which stands, and that what the sessions of the runs used is all that the log says was used.
fn listed(followers: &Followers, all: &[Ids], note: &str) {
    let tree = followers.get::<Tree>().expect("the tree");
    let mut lists: BTreeMap<AgentId, Vec<RunId>> = BTreeMap::new();
    for run in tree.runs() {
        for node in tree.agents(run.id) {
            lists.entry(node.agent.id).or_default().push(run.id);
        }
    }
    let records: BTreeMap<AgentId, Vec<RunId>> = (all.iter())
        .filter_map(|(_, agent, _)| tree.agents.get(agent))
        .map(|node| (node.agent.id, vec![node.agent.run]))
        .collect();
    assert_eq!(lists, records, "{note}: {RECORD}");

    let cost = followers.get::<Cost>().expect("the costs");
    let lines = cost.lines(&Spine::of(tree), &[]);
    assert_eq!(lines.waiting, Amounts::default(), "{note}: {RECORD}");
    let mut of_runs = Amounts::default();
    for line in &lines.lines {
        of_runs.add(&line.amounts);
    }
    let mut of_sessions = Amounts::default();
    for (_, _, session) in all {
        for request in cost.chain(*session).expect("a request").requests.values() {
            of_sessions.add(&Amounts::of(&request.cost, &request.tokens, request.cold));
        }
    }
    assert_eq!(of_runs, of_sessions, "{note}: {RECORD}");
}

/// The tree and the costs of a log, which comes in this order.
fn of_log<'t>(texts: impl IntoIterator<Item = &'t String>) -> Followers {
    let mut followers = Followers::new();
    (followers.add(Tree::default()))
        .and_then(|()| followers.add(Cost::new(prices(), Zone::utc())))
        .expect("each projection is added once");
    let mut store = store();
    for text in texts {
        store
            .append(vec![text.clone()])
            .expect("the store in memory appends");
    }
    (followers.catch_up(&store.reader())).expect("the store in memory reads");
    followers
}

/// A run that another took in, with a worker whose session goes on with the session of a worker that it
/// started itself: the first is absorbed into the second, which then has itself as its parent.
const OWN_PARENT: (&[ByHand], &[Worker]) = (
    &[None, Some(0)],
    &[(1, None, Some(Goes::Child), 1), (1, Some(0), None, 0)],
);

#[test]
fn an_agent_whose_parent_was_absorbed_into_it_is_in_the_run_that_took_its_own_in() {
    let (mut log, roots, workers) = played(OWN_PARENT.0, OWN_PARENT.1);
    log.finished(600, (workers[0].0, workers[0].1));
    let followers = of_log(&log.texts);
    let tree = followers.get::<Tree>().expect("the tree");
    let (stands, taken_in) = (roots[0], roots[1]);
    // The session of the started one came first.
    let (agent, parent) = (workers[0], workers[1]);
    assert_eq!(tree.run(taken_in.0).map(|run| run.id), Some(stands.0));
    assert_eq!(tree.joined(parent.1), agent.1, "the parent is absorbed");

    for run in [stands.0, taken_in.0] {
        let agents: Vec<AgentId> = (tree.agents(run).iter())
            .map(|node| node.agent.id)
            .collect();
        assert_eq!(agents, [stands.1, agent.1], "{RECORD}");
    }
    let record = &tree.agent(agent.1).expect("a record").agent;
    assert_eq!(record.run, stands.0, "{RECORD}");
    assert_eq!(
        record.parent,
        Some(parent.1),
        "the parent that its start names"
    );
    assert_eq!(
        record.end.as_ref().map(|end| end.at),
        Some(time(600)),
        "its end"
    );
    let sessions: Vec<SessionId> = (tree.sessions(agent.1).iter()).map(|one| one.id).collect();
    assert_eq!(sessions, [agent.2, parent.2]);
    for session in sessions {
        assert_eq!(tree.run_and_agent(session), Some((stands.0, agent.1)));
    }
    listed(&followers, &[roots, workers].concat(), "by hand");
}

/// Drawn sessions by hand and workers. A quarter of the logs begins with [`OWN_PARENT`], since a draw
/// hardly ever makes that case by itself.
fn drawn() -> impl Strategy<Value = (Vec<ByHand>, Vec<Worker>)> {
    let by_hand = proptest::collection::vec(proptest::option::weighted(0.8, 0..3_usize), 1..5);
    let goes = prop_oneof![
        3 => Just(Goes::Child),
        2 => (0..6_usize).prop_map(Goes::Worker),
        1 => (0..4_usize).prop_map(Goes::Hand),
    ];
    let worker = (
        0..3_usize,
        proptest::option::weighted(0.7, 0..3_usize),
        proptest::option::weighted(0.7, goes),
        any::<u8>(),
    );
    let drawn = (
        by_hand,
        proptest::collection::vec(worker, 0..7),
        proptest::bool::weighted(0.25),
    );
    drawn.prop_map(|(mut by_hand, mut workers, own_parent)| {
        if own_parent {
            by_hand.splice(0..by_hand.len().min(2), OWN_PARENT.0.iter().copied());
            workers.splice(0..0, OWN_PARENT.1.iter().copied());
        }
        (by_hand, workers)
    })
}

proptest! {
    #![proptest_config(hive_core::strategy::config())]

    /// Sessions by hand that go on with one another, so that runs take in runs, and workers whose
    /// sessions go on with those of others, so that agents are absorbed, into one that they started
    /// among them, in any order of arrival.
    #[test]
    fn each_agent_is_listed_by_the_run_that_its_record_names_and_no_cost_is_lost(
        (by_hand, workers) in drawn(),
        by in proptest::collection::vec(any::<u16>(), 64),
    ) {
        let (log, roots, workers) = played(&by_hand, &workers);
        let all = [roots, workers].concat();
        let mut order: Vec<usize> = (0..log.texts.len()).collect();
        order.sort_by_key(|at| (by[*at % by.len()], *at));
        let shuffled = order.iter().map(|at| &log.texts[*at]);
        listed(&of_log(&log.texts), &all, "in the order of the log");
        listed(&of_log(shuffled), &all, "in another order");
    }

    /// The same where every group folds and an event brings each back: what the rows hold and what
    /// stands is what projections that never fold answer.
    #[test]
    fn a_fold_loses_no_agent_of_a_run_that_was_taken_in(
        (by_hand, workers) in drawn(),
        late in any::<prop::sample::Index>(),
        hub in any::<bool>(),
    ) {
        folds(&by_hand, &workers, |all| *late.get(all), (shape(true), hub));
    }
}

#[test]
fn an_agent_whose_parent_was_absorbed_into_it_folds_with_its_run_and_comes_back() {
    for hub in [true, false] {
        for late in 0..4 {
            folds(
                OWN_PARENT.0,
                OWN_PARENT.1,
                |all| all[late],
                (shape(false), hub),
            );
        }
    }
}

/// Folds the groups of a log that ended, brings one back by an event of one of its sessions and folds
/// it again once that session ended.
fn folds(
    by_hand: &[ByHand],
    workers: &[Worker],
    late: impl Fn(&[Ids]) -> Ids,
    (shape, hub): (Shape, bool),
) {
    let (mut log, roots, workers) = played(by_hand, workers);
    let all = [roots.clone(), workers.clone()].concat();
    for (run, agent, session) in &all {
        log.ended(1_000, (*run, *agent), *session);
    }
    for (run, agent, _) in &workers {
        log.finished(1_001, (*run, *agent));
    }
    for (run, ..) in &roots {
        log.run_ended(1_000 + 3_600, *run, RunOutcome::Closed);
    }
    let mut both = Both::new(shape);
    both.take(&log, hub, "all ended");
    assert!(both.fold(3, "the fold") > 0, "a group folds");
    log.turn(3 * DAY + 10, late(&all));
    both.take(&log, hub, "a late event");
    both.fold(5, "the fold after it");
    log.ended(5 * DAY, (late(&all).0, late(&all).1), late(&all).2);
    both.take(&log, hub, "its end");
    both.fold(8, "the last fold");
}
