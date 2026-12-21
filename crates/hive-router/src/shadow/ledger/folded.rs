//! The ledger under the fold (the module doc of the ledger, The fold): a group that folds leaves
//! nothing of itself in the ledger, what stays is what the events of the groups that stand give,
//! the subjects decided twice are counted once however often their group comes back, and a
//! restart over the log gives the ledger that was kept up.

use core::num::NonZeroUsize;
use std::collections::BTreeSet;

use hive_core::clock::{Clock as _, SimulatedClock};
use hive_core::event::placement::Level;
use hive_core::id::{AgentId, SessionId};
use hive_core::placement::Tier;
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::{Store as _, Writer as _, catch_up};
use hive_store::log::fold::{
    EVERY_MS, FoldedWrite, Folding, Group, Key, Mark, MemoryFolds, Parted,
};
use hive_store::log::follow::{Followers, Refolding, refolded_as_followed};
use hive_store::projections::tree::Tree;

use super::{Ledger, Owner};
use crate::shadow::world::{
    agent_id, agent_started, decided, ledger_of, run_ended, run_id, run_started, session_ended,
    session_id, session_started, store, time, worker_decided, worker_of, worker_started,
};

/// Where the rules of the fold of the ledger are stated.
const FOLD: &str = "the module doc of crates/hive-router/src/shadow/ledger.rs, The fold";

/// A day, in seconds.
const DAY: u64 = 24 * 3600;

/// The run, the agent and the session of the number `n`.
fn of(n: u8) -> (u8, u8, u8) {
    (n, n, n)
}

/// The first day: the runs 1 to 3 end, each with its agent and session, and the run 4 stands.
/// The session 1 is decided in shadow once and the session 2 twice, a fault; the run 3 has a
/// worker hosted in its session, decided in shadow, and the session's own subject waits; the
/// session 4 waits. Each text is given with what its event is of.
fn first_day() -> Vec<(Owner, String)> {
    let worker = worker_of(3, "worker-3");
    vec![
        (Owner::Run(run_id(1)), run_started(1, 0, 1, 1)),
        (Owner::Agent(agent_id(1)), agent_started(2, 1, 1, 1, None)),
        (
            Owner::Session(session_id(1)),
            session_started(3, 2, of(1), "cli", 1),
        ),
        (
            Owner::Session(session_id(1)),
            decided(4, 3, of(1), Level::Shadow, Tier::Fast),
        ),
        (Owner::Run(run_id(2)), run_started(5, 0, 2, 1)),
        (Owner::Agent(agent_id(2)), agent_started(6, 1, 2, 2, None)),
        (
            Owner::Session(session_id(2)),
            session_started(7, 2, of(2), "cli", 1),
        ),
        (
            Owner::Session(session_id(2)),
            decided(8, 3, of(2), Level::Shadow, Tier::Fast),
        ),
        (
            Owner::Session(session_id(2)),
            decided(9, 4, of(2), Level::Shadow, Tier::Deep),
        ),
        (Owner::Run(run_id(3)), run_started(10, 0, 3, 1)),
        (Owner::Agent(agent_id(3)), agent_started(11, 1, 3, 3, None)),
        (
            Owner::Session(session_id(3)),
            session_started(12, 2, of(3), "cli", 1),
        ),
        (
            Owner::Agent(worker),
            worker_started(5, of(3), "worker-3", "Explore"),
        ),
        (
            Owner::Session(session_id(3)),
            worker_decided(13, 6, (3, 3), "worker-3", Tier::Fast),
        ),
        (Owner::Run(run_id(4)), run_started(14, 0, 4, 2)),
        (Owner::Agent(agent_id(4)), agent_started(15, 1, 4, 4, None)),
        (
            Owner::Session(session_id(4)),
            session_started(16, 2, of(4), "cli", 1),
        ),
        (Owner::Session(session_id(1)), session_ended(17, 100, of(1))),
        (Owner::Run(run_id(1)), run_ended(18, 101, 1)),
        (Owner::Session(session_id(2)), session_ended(19, 100, of(2))),
        (Owner::Run(run_id(2)), run_ended(20, 101, 2)),
        (Owner::Session(session_id(3)), session_ended(21, 100, of(3))),
        (Owner::Run(run_id(3)), run_ended(22, 101, 3)),
    ]
}

/// A run 5 whose agent has two sessions, 5 and 6, and a worker hosted in the session 5 and
/// decided there: the session 5 can fold as a part while its agent, its run and the worker stand.
fn with_a_part() -> Vec<(Owner, String)> {
    let worker = worker_of(5, "worker-5");
    vec![
        (Owner::Run(run_id(5)), run_started(30, 0, 5, 1)),
        (Owner::Agent(agent_id(5)), agent_started(31, 1, 5, 5, None)),
        (
            Owner::Session(session_id(5)),
            session_started(32, 2, of(5), "cli", 1),
        ),
        (
            Owner::Agent(worker),
            worker_started(3, of(5), "worker-5", "Explore"),
        ),
        (
            Owner::Session(session_id(5)),
            worker_decided(33, 4, (5, 5), "worker-5", Tier::Fast),
        ),
        (
            Owner::Session(session_id(6)),
            session_started(34, 5, (5, 5, 6), "cli", 1),
        ),
    ]
}

/// The group of the runs, agents and sessions given.
fn group(runs: &[u8], agents: &[AgentId], sessions: &[u8]) -> Group {
    let mut group = Group::of(run_id(runs.first().copied().unwrap_or(5)));
    group.runs = runs.iter().map(|run| run_id(*run)).collect();
    group.agents = agents.iter().copied().collect();
    group.sessions = sessions
        .iter()
        .map(|session| session_id(*session))
        .collect();
    group
}

/// What a group is the owner of.
fn owners(group: &Group) -> BTreeSet<Owner> {
    let runs = group.runs.iter().map(|run| Owner::Run(*run));
    let agents = group.agents.iter().map(|agent| Owner::Agent(*agent));
    let sessions = group
        .sessions
        .iter()
        .map(|session| Owner::Session(*session));
    runs.chain(agents).chain(sessions).collect()
}

/// A ledger with the subjects that it counted twice taken out, to be compared with a ledger of
/// fewer events: a fold keeps them.
fn but_twice(ledger: &Ledger) -> Ledger {
    Ledger {
        twice: BTreeSet::new(),
        ..ledger.clone()
    }
}

/// Forgetting groups leaves the ledger that the events of what stands give, whatever folded: a
/// session's own subject goes with its start, a worker hosted in a session that folds as a part
/// waits again while its agent stands, and the ids taken of each go with it. A writer is given
/// nothing of a forgotten group. The subjects counted twice stay.
#[test]
fn forgetting_a_group_leaves_what_the_events_that_stand_give() {
    let log: Vec<(Owner, String)> = first_day().into_iter().chain(with_a_part()).collect();
    let texts: Vec<String> = log.iter().map(|(_, text)| text.clone()).collect();
    let whole = ledger_of(&texts);
    assert_eq!(whole.twice(), 1, "the session 2 is decided twice: {FOLD}");
    let (worker_3, worker_5) = (worker_of(3, "worker-3"), worker_of(5, "worker-5"));
    let part = group(&[], &[], &[5]);
    let rest = group(&[5], &[agent_id(5), worker_5], &[6]);
    let folds: Vec<(&str, Vec<Group>)> = vec![
        ("the run 1", vec![group(&[1], &[agent_id(1)], &[1])]),
        ("the run 2", vec![group(&[2], &[agent_id(2)], &[2])]),
        (
            "the run 3",
            vec![group(&[3], &[agent_id(3), worker_3], &[3])],
        ),
        ("the part of the session 5", vec![part.clone()]),
        (
            "the part, then the rest of the run 5",
            vec![part.clone(), rest.clone()],
        ),
        (
            "every group",
            vec![
                group(&[1], &[agent_id(1)], &[1]),
                group(&[2], &[agent_id(2)], &[2]),
                group(&[3], &[agent_id(3), worker_3], &[3]),
                part,
                rest,
            ],
        ),
    ];
    for (name, groups) in folds {
        let mut ledger = whole.clone();
        for group in &groups {
            Parted::forget(&mut ledger, group);
        }
        let gone: BTreeSet<Owner> = groups.iter().flat_map(owners).collect();
        let standing: Vec<String> = log
            .iter()
            .filter(|(owner, _)| !gone.contains(owner))
            .map(|(_, text)| text.clone())
            .collect();
        assert_eq!(
            but_twice(&ledger),
            but_twice(&ledger_of(&standing)),
            "after the fold of {name}, the ledger is that of the events that stand: {FOLD}"
        );
        assert_eq!(
            ledger.twice(),
            1,
            "a fold keeps the count, after {name}: {FOLD}"
        );
        for group in &groups {
            for key in group.keys() {
                assert!(
                    !Parted::holds(&ledger, &key),
                    "after {name}, the ledger holds nothing of {key:?}: {FOLD}"
                );
            }
        }
    }

    // A writer that took from the ledger before the fold, and not since, is given nothing of a
    // folded group.
    let (before, after) = texts.split_at(16);
    let mut writers = store();
    writers
        .append(before.to_vec())
        .expect("the store takes the texts");
    let mut ledger = Ledger::new();
    let at = catch_up(&mut ledger, &writers.reader(), None).expect("the store reads");
    let _first = ledger.take_fresh();
    writers
        .append(after.to_vec())
        .expect("the store takes the texts");
    catch_up(&mut ledger, &writers.reader(), at.as_ref()).expect("the store reads");
    assert!(
        !ledger
            .marks
            .as_ref()
            .is_some_and(|marks| marks.fresh.is_empty()),
        "the writer has subjects of the run 5 to take"
    );
    Parted::forget(&mut ledger, &group(&[5], &[agent_id(5), worker_5], &[5, 6]));
    Parted::forget(&mut ledger, &group(&[4], &[agent_id(4)], &[4]));
    let named = |session: SessionId, agent: AgentId| {
        [session_id(4), session_id(5), session_id(6)].contains(&session)
            || [agent_id(4), agent_id(5), worker_5].contains(&agent)
    };
    let marks = ledger.marks.as_ref().expect("the writer took once");
    let kept: Vec<_> = marks
        .fresh
        .iter()
        .chain(&marks.decided)
        .chain(marks.lacking.values().flatten())
        .filter(|(session, agent)| named(*session, *agent))
        .collect();
    assert_eq!(
        kept,
        Vec::<&(SessionId, AgentId)>::new(),
        "what a writer has not taken yet holds nothing of a folded group: {FOLD}"
    );
    let taken = ledger.take_fresh();
    assert!(
        taken
            .pending
            .iter()
            .all(|facts| !named(facts.session, facts.agent))
            && taken
                .decided
                .iter()
                .all(|(session, agent)| !named(*session, *agent)),
        "a writer is given nothing of a folded group: {taken:?}: {FOLD}"
    );
}

/// The fold of the test: a hold of a day.
fn folding() -> Folding {
    Folding::new(
        Duration::from_millis(DAY * 1000).expect("a day"),
        Duration::from_millis(EVERY_MS).expect("the step of a batch"),
    )
}

fn mark() -> Mark {
    Mark::of("build-1", "prices", "utc", &[], &[0; 32])
}

/// The tree, which names the groups, and the ledger, each parted.
fn followers() -> Followers {
    let mut followers = Followers::new();
    followers.add_parted(Tree::default()).expect("one tree");
    followers.add_parted(Ledger::new()).expect("one ledger");
    followers
}

/// The log in the stages after which the test folds: the first day; a decision of the session 4
/// a day later, by when the runs 1 to 3 fold; a third decision of the session 2, which brings its
/// group back to fold again; and a decision of the session 4 a day after that.
fn stages() -> Vec<Vec<String>> {
    let first = first_day().into_iter().map(|(_, text)| text).collect();
    vec![
        first,
        vec![decided(23, DAY + 200, of(4), Level::Shadow, Tier::Standard)],
        vec![decided(24, DAY + 300, of(2), Level::Shadow, Tier::Standard)],
        vec![decided(
            25,
            2 * DAY + 400,
            of(4),
            Level::Enforce,
            Tier::Fast,
        )],
    ]
}

/// What the ledger holds of a run, an agent and a session of one number: its start of the run,
/// of the agent and of the session, its decisions, its subjects that wait and the ids that it
/// took of each.
fn held(ledger: &Ledger, n: u8) -> Vec<&'static str> {
    let (run, agent, session) = (run_id(n), agent_id(n), session_id(n));
    let mut held = Vec::new();
    let owners = [
        Owner::Run(run),
        Owner::Agent(agent),
        Owner::Session(session),
    ];
    for (holds, what) in [
        (ledger.runs.contains_key(&run), "run"),
        (ledger.agents.contains_key(&agent), "agent"),
        (ledger.starts.contains_key(&session), "start"),
        (ledger.decisions.contains_key(&session), "decisions"),
        (ledger.undecided.contains_key(&session), "waiting"),
        (
            owners.iter().any(|owner| ledger.owned.contains_key(owner)),
            "ids",
        ),
    ] {
        if holds {
            held.push(what);
        }
    }
    held
}

/// The ledger after each fold holds nothing of a group that folded and all of a group that
/// stands, keeps the count of the subjects decided twice through a fold and a bring-back, and a
/// restart over the log, in batches of one and of more, gives the ledger that was kept up.
#[test]
fn a_folded_group_leaves_nothing_in_the_ledger_and_a_restart_gives_the_same() {
    let stages = stages();
    let mut log = store();
    let reader = log.reader();
    let (mut followed, mut rows, mut fold) = (followers(), MemoryFolds::default(), folding());
    let clock = SimulatedClock::new(time(0));
    let (mut seen, mut back) = (Vec::new(), Vec::new());
    for stage in &stages {
        log.append(stage.clone())
            .expect("the store takes the stage");
        let latest = stage
            .iter()
            .map(|text| {
                serde_json::from_str::<serde_json::Value>(text).expect("JSON")["at"].clone()
            })
            .map(|at| serde_json::from_value::<Timestamp>(at).expect("a time"))
            .max()
            .expect("a stage holds a text");
        if latest > clock.now() {
            clock.set(latest);
        }
        let caught = followed
            .catch_up_folded(&reader, &rows)
            .expect("the catch-up reads");
        rows.unfold(&caught.back)
            .expect("the rows of a group back go");
        let ledger = followed.get::<Ledger>().expect("the ledger is followed");
        back.push((held(ledger, 2), ledger.twice()));
        let folds = followed
            .fold(&clock, &mut fold, &mark(), &reader, &mut rows, |_, _| {
                Ok(Vec::new())
            })
            .expect("the fold reads");
        assert!(folds.failed.is_empty());
        let ledger = followed.get::<Ledger>().expect("the ledger is followed");
        let by_run: Vec<Vec<&str>> = (1..=4).map(|n| held(ledger, n)).collect();
        seen.push((folds.folded.len(), by_run, ledger.twice()));
    }
    let all = vec!["run", "agent", "start", "decisions", "ids"];
    let waits = vec!["run", "agent", "start", "waiting", "ids"];
    let both = vec!["run", "agent", "start", "decisions", "waiting", "ids"];
    assert_eq!(
        seen[0],
        (0, vec![all.clone(), all.clone(), both, waits], 1),
        "nothing folds on the first day: {FOLD}"
    );
    assert_eq!(
        seen[1],
        (3, vec![vec![], vec![], vec![], all.clone()], 1),
        "the runs 1 to 3 fold and leave nothing, and the count stays: {FOLD}"
    );
    assert_eq!(
        back[2],
        (all.clone(), 1),
        "the late decision brings the group of the run 2 back whole, counted once: {FOLD}"
    );
    assert_eq!(
        seen[2],
        (1, vec![vec![], vec![], vec![], all.clone()], 1),
        "the group of the run 2 folds again at once, as its sessions saw nothing new: {FOLD}"
    );
    assert_eq!(
        seen[3],
        (0, vec![vec![], vec![], vec![], all], 1),
        "nothing more folds: {FOLD}"
    );
    let ledger = followed.get::<Ledger>().expect("the ledger is followed");
    assert_eq!(
        ledger.taken.len(),
        5,
        "the ids of the five events of the run 4 alone stay: {FOLD}"
    );
    for n in 1..=3 {
        assert!(!followed.holds(&Key::Session(session_id(n))));
        assert!(!followed.holds(&Key::Run(run_id(n))));
    }
    assert!(Parted::holds(ledger, &Key::Session(session_id(4))));

    let whole: Vec<String> = stages.concat();
    for batch in [1, 3, 64] {
        let refolding = Refolding {
            folding: folding(),
            mark: mark(),
            families: &[],
            answers: &|_, _| Ok(Vec::new()),
        };
        let mut again = store();
        let rows: [&mut dyn FoldedWrite; 2] =
            [&mut MemoryFolds::default(), &mut MemoryFolds::default()];
        let batch = NonZeroUsize::new(batch).expect("a size of a batch");
        if let Err(unequal) =
            refolded_as_followed(&mut again, rows, followers, &whole, batch, &refolding)
        {
            panic!("batches of {batch}: {unequal}: {FOLD}");
        }
    }
}
