//! The golden views of the test kit as the server reads its views (`server::read::Whole`): a golden
//! log in a store of its own, and the views of one of its checkpoints, so that the server answers
//! from what the mock of the kit answers from.
//!
//! The test of the server (`tests/server`) and the test of the examples (`tests/daemon`) share it.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use hive_api::contract::cost::CostLine;
use hive_api::contract::error::Problem;
use hive_api::contract::findings::FindingView;
use hive_api::contract::query::Day;
use hive_api::contract::router::{RouterDecision, RouterSessionView, WorkerDecision};
use hive_api::contract::tasks::TaskView;
use hive_api::contract::views::{
    AccountView, AgentView, NodeView, PlacementView, ProjectView, RunTree, RunView, SessionView,
    Uses,
};
use hive_api::server::InstallationFacts;
use hive_api::server::read::Whole;
use hive_core::actor::Actor;
use hive_core::event::{Data, ReadEvent};
use hive_core::id::{AgentId, ProjectId, RunId};
use hive_core::spine::Project;
use hive_store::contract::{Appended, MemoryStore, Position, StoreId, Writer};
use hive_testkit::mock_api::golden::{Checkpoint, GoldenLog};

/// The golden logs of the kit: the seed log of the mock, and every log of the kit's own folder.
pub fn logs() -> Vec<(PathBuf, GoldenLog)> {
    let seed = hive_testkit::mock_api::seed::folder();
    let mut folders = vec![seed];
    if let Ok(entries) = std::fs::read_dir(hive_testkit::golden::logs()) {
        let mut more: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.join(hive_testkit::golden::format::EVENTS).is_file())
            .collect();
        more.sort();
        folders.extend(more);
    }
    folders
        .into_iter()
        .map(|folder| {
            let log = GoldenLog::read(&folder)
                .unwrap_or_else(|why| panic!("the golden log {} reads: {why}", folder.display()));
            (folder, log)
        })
        .collect()
}

/// A golden log in a store, and the position that each of its lines took.
pub struct Logged {
    /// The log.
    pub log: Arc<GoldenLog>,
    /// The store, which holds the first `appended` lines.
    pub store: MemoryStore,
    /// The position of each line appended, by its number from 1, or `None` for a line that the
    /// store kept out.
    pub positions: Vec<Option<Position>>,
}

impl Logged {
    /// A store of the id `store` with the first `lines` lines of `log`, each appended alone.
    pub fn new(log: Arc<GoldenLog>, store: StoreId, lines: u32) -> Self {
        let mut logged = Self {
            log,
            store: MemoryStore::new(store),
            positions: Vec::new(),
        };
        logged.append_to(lines);
        logged
    }

    /// Appends the lines of the log up to `lines`.
    pub fn append_to(&mut self, lines: u32) {
        let from = self.positions.len();
        let to = usize::try_from(lines).unwrap_or(usize::MAX);
        for text in &self.log.texts[from..to] {
            let appended = self
                .store
                .append(vec![text.clone()])
                .unwrap_or_else(|why| panic!("the store takes the line {text}: {why}"));
            let position = match appended.as_slice() {
                [Appended::New(position) | Appended::Replaced { position, .. }] => Some(*position),
                _ => None,
            };
            self.positions.push(position);
        }
    }

    /// The newest position of the store.
    pub fn newest(&self) -> Option<Position> {
        self.positions.iter().rev().find_map(|position| *position)
    }

    /// The views of the checkpoint that a server answers from with what the store holds.
    pub fn views(&self) -> Golden {
        let released = u32::try_from(self.positions.len()).unwrap_or(u32::MAX);
        Golden::new(
            Arc::clone(&self.log),
            self.log.checkpoint(released).after,
            self.positions.clone(),
        )
    }
}

/// The views of one checkpoint of a golden log.
#[derive(Clone)]
pub struct Golden {
    log: Arc<GoldenLog>,
    /// The checkpoint, by its index.
    at: usize,
    /// The project tree of each checkpoint.
    trees: Vec<Vec<Project>>,
    positions: Vec<Option<Position>>,
    /// The findings that stand in for those of the log, where a test gives them.
    findings: Option<Vec<FindingView>>,
}

impl Golden {
    /// The views of the checkpoint whose `after` is `after`, with the positions of the lines.
    pub fn new(log: Arc<GoldenLog>, after: u32, positions: Vec<Option<Position>>) -> Self {
        let at = log
            .views
            .checkpoints
            .iter()
            .position(|checkpoint| checkpoint.after == after)
            .unwrap_or_else(|| panic!("the log has a checkpoint after {after} events"));
        let trees = log
            .views
            .checkpoints
            .iter()
            .map(|checkpoint| {
                checkpoint
                    .views
                    .projects
                    .iter()
                    .map(|view| view.project.clone())
                    .collect()
            })
            .collect();
        Self {
            log,
            at,
            trees,
            positions,
            findings: None,
        }
    }

    /// The same views with `findings` in place of the findings of the log, which a test gives in
    /// the order of the list, newest first.
    pub fn with_findings(mut self, findings: Vec<FindingView>) -> Self {
        self.findings = Some(findings);
        self
    }

    /// The checkpoint.
    pub fn checkpoint(&self) -> &Checkpoint {
        &self.log.views.checkpoints[self.at]
    }

    /// What the log says of its installation.
    pub fn installation(&self) -> InstallationFacts {
        let facts = &self.log.views.installation;
        InstallationFacts {
            node: facts.node,
            person: facts.person,
            zone: facts.zone.clone(),
        }
    }

    fn views(&self) -> &hive_testkit::mock_api::golden::Views {
        &self.checkpoint().views
    }
}

impl Whole for Golden {
    fn projects(&self) -> &[Project] {
        &self.trees[self.at]
    }

    /// The tree of the first checkpoint at or past the line of the position, as the mock judges an
    /// event (`GoldenLog::standing`).
    fn projects_at(&self, position: &Position) -> &[Project] {
        let line = self
            .positions
            .iter()
            .position(|at| at.as_ref() == Some(position))
            .map_or(u32::MAX, |index| {
                u32::try_from(index + 1).unwrap_or(u32::MAX)
            });
        let standing = self.log.standing(line).after;
        let index = self
            .log
            .views
            .checkpoints
            .iter()
            .position(|checkpoint| checkpoint.after == standing)
            .unwrap_or(self.at);
        &self.trees[index]
    }

    fn project_of(&self, run: RunId) -> Option<ProjectId> {
        let last = self.log.views.checkpoints.last()?;
        [&self.views().runs, &last.views.runs]
            .into_iter()
            .flatten()
            .find(|view| view.run.id == run)
            .map(|view| view.run.project)
    }

    fn project_views(&self) -> Vec<ProjectView> {
        self.views().projects.clone()
    }

    fn runs(&self) -> Vec<RunView> {
        self.views().runs.clone()
    }

    /// A run with its agents, each parent before its children and siblings in the order of the
    /// list, and their sessions, by agent in that order and then by generation, as the mock makes
    /// it.
    fn run_tree(&self, run: RunId) -> Option<RunTree> {
        let views = self.views();
        let run = views.runs.iter().find(|view| view.run.id == run)?.clone();
        let of_run: Vec<&AgentView> = views
            .agents
            .iter()
            .filter(|view| view.agent.run == run.run.id)
            .collect();
        let mut agents = Vec::new();
        let mut stack: Vec<&AgentView> = of_run
            .iter()
            .rev()
            .filter(|view| view.agent.parent.is_none())
            .copied()
            .collect();
        while let Some(agent) = stack.pop() {
            agents.push(agent.clone());
            stack.extend(
                of_run
                    .iter()
                    .rev()
                    .filter(|view| view.agent.parent == Some(agent.agent.id))
                    .copied(),
            );
        }
        let mut sessions = Vec::new();
        for agent in &agents {
            let mut its: Vec<SessionView> = views
                .sessions
                .iter()
                .filter(|view| view.session.agent == agent.agent.id)
                .cloned()
                .collect();
            its.sort_by_key(|view| view.session.generation);
            sessions.extend(its);
        }
        Some(RunTree {
            run,
            agents,
            sessions,
        })
    }

    fn agents(&self) -> Vec<AgentView> {
        self.views().agents.clone()
    }

    fn uses(&self, agent: AgentId) -> Option<Uses> {
        self.views()
            .uses
            .iter()
            .find(|uses| uses.agent == agent)
            .map(|uses| uses.uses.clone())
    }

    fn sessions(&self) -> Vec<SessionView> {
        self.views().sessions.clone()
    }

    fn placements(&self) -> Vec<PlacementView> {
        self.views().placements.clone()
    }

    /// The tasks as the kit reads the route over the texts of the log up to the checkpoint
    /// (`hive_testkit::mock_api::tasks`), as the mock answers it: the golden views hold no list
    /// of tasks.
    fn tasks(&self) -> Vec<TaskView> {
        let texts = &self.log.texts;
        let taken = hive_testkit::mock_api::golden::taken(texts);
        hive_testkit::mock_api::tasks(texts, &taken, self.checkpoint().after, self.views())
            .into_iter()
            .map(|(_, view)| view)
            .collect()
    }

    fn accounts(&self) -> Vec<AccountView> {
        self.views().accounts.clone()
    }

    fn nodes(&self) -> Vec<NodeView> {
        self.views().nodes.clone()
    }

    fn cost_lines(&self) -> Vec<CostLine> {
        self.views().cost_lines.clone()
    }

    fn today(&self) -> Day {
        self.checkpoint().today.clone()
    }

    /// Each session of the checkpoint as the mock of the kit makes its item ([`router_items`]).
    fn router_sessions(&self) -> Result<Vec<RouterSessionView>, Problem> {
        Ok(router_items(self.views()))
    }

    /// The findings of the log as the mock of the kit makes them ([`finding_items`]), or those
    /// that the test gave.
    fn findings(&self) -> Result<Vec<FindingView>, Problem> {
        Ok(self.findings.clone().unwrap_or_else(|| {
            let after = usize::try_from(self.checkpoint().after).unwrap_or(usize::MAX);
            finding_items(&self.log.texts[..after], &self.positions, self.views())
        }))
    }
}

/// The list of the findings over the lines of a golden log, each with the position that the store
/// gave it or `None` where the store kept it out, as the mock of the kit makes it: each finding
/// of a detector that stands at the end of the lines, about a run of the views, in the words of
/// no build (the name of its detector) and not shown, newest first by its time and then by the id
/// of its event.
pub fn finding_items(
    texts: &[String],
    positions: &[Option<Position>],
    views: &hive_testkit::mock_api::golden::Views,
) -> Vec<FindingView> {
    let mut standing = BTreeMap::new();
    for (text, _) in texts
        .iter()
        .zip(positions)
        .filter(|(_, position)| position.is_some())
    {
        if let Ok(read) = text.parse::<ReadEvent>() {
            standing.insert(read.id(), read);
        }
    }
    let mut items: Vec<FindingView> =
        standing
            .into_values()
            .filter_map(|read| {
                let ReadEvent::Read(event) = read else {
                    return None;
                };
                let (
                    Data::AnalysisFindingRecorded(finding),
                    Some(Actor::Rule { rule, .. }),
                    Some(run),
                ) = (&event.data, &event.actor, event.run)
                else {
                    return None;
                };
                let project = views
                    .runs
                    .iter()
                    .find(|view| view.run.id == run)?
                    .run
                    .project;
                Some(FindingView {
                    event: event.id,
                    at: event.at,
                    run,
                    project,
                    detector: rule.clone(),
                    about: finding.about,
                    agent: finding.agent,
                    session: None,
                    subject: finding.subject.clone(),
                    numbers: finding.numbers.clone(),
                    rests_on: finding.rests_on,
                    statement: rule.as_str().to_owned(),
                    shown: false,
                })
            })
            .collect();
    items.sort_by_key(|item| core::cmp::Reverse((item.at, item.event)));
    items
}

/// The list of the router over golden views, as the mock of the kit makes it: each session in the
/// order of its list, with the role of its agent, the first decision of its agent and the first of
/// each worker hosted in it, by `at` and then by the id of the event, and no prediction and no
/// drift, which a golden log, holding no request one by one, does not give.
pub fn router_items(views: &hive_testkit::mock_api::golden::Views) -> Vec<RouterSessionView> {
    views
        .sessions
        .iter()
        .map(|view| {
            let role = views
                .agents
                .iter()
                .find(|agent| agent.agent.id == view.session.agent)
                .and_then(|agent| agent.agent.role.clone());
            let mut first: BTreeMap<_, &PlacementView> = BTreeMap::new();
            for placement in views
                .placements
                .iter()
                .filter(|placement| placement.session == view.session.id)
            {
                let held = first.entry(placement.agent).or_insert(placement);
                if (placement.at, placement.event) < (held.at, held.event) {
                    *held = placement;
                }
            }
            let own = first.remove(&view.session.agent);
            let workers = first
                .into_values()
                .map(|placement| {
                    WorkerDecision::new(placement.agent, placement.event, placement.decided.clone())
                })
                .collect();
            RouterSessionView::new(
                view.session.id,
                view.session.agent,
                view.run,
                view.project,
                role,
                view.session.started_at,
                own.map_or(RouterDecision::Undecided, |placement| {
                    RouterDecision::Decided {
                        event: placement.event,
                        decided: Box::new(placement.decided.clone()),
                    }
                }),
                view.requests,
                view.cost,
                None,
                None,
            )
            .with_workers(workers)
        })
        .collect()
}
