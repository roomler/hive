//! The tree of every golden log of the kit, held to the views of its last checkpoint.
//!
//! A golden log states what every view shows, by the kit's own reading of its events (the
//! standing of `hive-testkit`). The tree projection reads the same events through a store, so the
//! runs, the agents and the sessions that it holds are those of the views, with their ids, their
//! parents, their names, how each agent is hosted, the order of the tree and the generation of
//! each session.

use std::path::{Path, PathBuf};

use hive_core::clock::Draw;
use hive_core::id::{AgentId, ProjectId, RunId, SessionId};
use hive_core::spine::Hosting;
use hive_core::time::Timestamp;
use hive_store::contract::{MemoryStore, Store, StoreId, Writer, rebuild};
use hive_store::projections::tree::Tree;
use hive_testkit::golden::format::{GoldenLog, Views};

/// Where a difference between the tree and the views is mended.
const TREE: &str = "crates/hive-store/src/projections/tree/mod.rs";

/// The folders of the golden logs of the kit, the seed log of its mock server among them.
fn folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs of the kit reads")
        .map(|entry| entry.expect("an entry of the folder of the logs").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders.push(hive_testkit::mock_api::seed::folder());
    folders
}

/// The tree of the first `after` events of a log, appended to a store in the order of the log.
fn tree_of(log: &GoldenLog, after: u32) -> Tree {
    let at = Timestamp::from_unix_millis(0).expect("a time");
    let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [7; 10])));
    let texts = log.texts[..after as usize].to_vec();
    store.append(texts).expect("the store in memory appends");
    let mut tree = Tree::default();
    rebuild(&mut tree, &store.reader()).expect("the store in memory reads");
    tree
}

/// What the tree and the views say of an agent.
type AgentRow = (AgentId, Option<AgentId>, String, Hosting);

/// The agents of a run in the order of the tree as the API gives it: each parent before its
/// children, and siblings in the order of the list of agents.
fn agents_of(views: &Views, run: RunId) -> Vec<AgentRow> {
    let of_run: Vec<_> = views
        .agents
        .iter()
        .filter(|view| view.agent.run == run)
        .collect();
    let mut rows = Vec::new();
    let mut stack: Vec<_> = of_run
        .iter()
        .rev()
        .filter(|view| view.agent.parent.is_none())
        .collect();
    while let Some(view) = stack.pop() {
        let agent = &view.agent;
        rows.push((
            agent.id,
            agent.parent,
            agent.name.to_string(),
            agent.hosting,
        ));
        stack.extend(
            of_run
                .iter()
                .rev()
                .filter(|child| child.agent.parent == Some(agent.id)),
        );
    }
    rows
}

fn check(folder: &Path) {
    let log = GoldenLog::read(folder).unwrap_or_else(|why| panic!("{why}"));
    let last = log
        .views
        .checkpoints
        .last()
        .unwrap_or_else(|| panic!("the log {} has no checkpoint", folder.display()));
    let tree = tree_of(&log, last.after);
    let views = &last.views;
    let name = folder.display();

    let mut runs: Vec<(RunId, String, ProjectId)> = tree
        .runs()
        .iter()
        .map(|run| (run.id, run.name.to_string(), run.project))
        .collect();
    let mut shown: Vec<(RunId, String, ProjectId)> = views
        .runs
        .iter()
        .map(|view| (view.run.id, view.run.name.to_string(), view.run.project))
        .collect();
    runs.sort();
    shown.sort();
    assert_eq!(
        runs, shown,
        "the runs of the tree of {name} at its last checkpoint are not those of its views: {TREE}"
    );

    for view in &views.runs {
        let run = view.run.id;
        let agents: Vec<AgentRow> = tree
            .agents(run)
            .iter()
            .map(|node| {
                let agent = &node.agent;
                (
                    agent.id,
                    agent.parent,
                    agent.name.to_string(),
                    agent.hosting,
                )
            })
            .collect();
        assert_eq!(
            agents,
            agents_of(views, run),
            "the agents of the run {run} in the tree of {name} are not those of its views, in their order: {TREE}"
        );
    }

    for view in &views.agents {
        let agent = view.agent.id;
        let sessions: Vec<(SessionId, u32)> = tree
            .sessions(agent)
            .iter()
            .map(|session| (session.id, session.generation.get()))
            .collect();
        let mut shown: Vec<(SessionId, u32)> = views
            .sessions
            .iter()
            .filter(|session| session.session.agent == agent)
            .map(|session| (session.session.id, session.session.generation.get()))
            .collect();
        shown.sort_by_key(|(_, generation)| *generation);
        assert_eq!(
            sessions, shown,
            "the sessions of the agent {agent} in the tree of {name} are not those of its views, by generation: {TREE}"
        );
    }
}

#[test]
fn the_tree_of_each_golden_log_holds_its_runs_agents_and_sessions() {
    let folders = folders();
    assert!(
        folders.len() > 1,
        "the kit holds golden logs: {}",
        hive_testkit::golden::logs().display()
    );
    for folder in &folders {
        check(folder);
    }
}
