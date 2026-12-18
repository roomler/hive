//! The sample runs: the four runs that the pages of the cockpit show, one run that holds a prompt
//! cache through its life, one live run of forty agents for the execution graph, and two runs with
//! the findings of the detectors, each as a scenario under `scenarios/` and the golden log under
//! `logs/` that the scenario plays to on the bench.
//!
//! | Sample | Shows | Size |
//! |---|---|---|
//! | `export-214` | a feature run three hours in: a coordinator in its second generation, two developers in workspaces of their own on the laptop, the second through three generations for its context and for the limit of its account, a researcher inside the coordinator's session, and a reviewer on a second harness that waits for the person, with one item in the inbox. The coordinator says each step on four surfaces, so a store holds one text of each step, that of the source that comes first by its rule | about 4,300 events, 2.3 MB |
//! | `ep-7` | twelve hours and 25 minutes of content production: a coordinator and 34 worker sessions of 15 agents, one of them through ten generations, each session on its HTTP hook alone, and seven of its eight tasks done | about 10,800 events, 5.6 MB |
//! | `nightly-import` | a run that a schedule started, planned by code and done by one agent in four minutes | about 130 events |
//! | `ep-8-plan` | the plan of a run that waits for the answer to one question, with no session | six events |
//! | `cache` | one session that writes its context to the cache, reads it back, lets it go cold while the person is away, writes it again and compacts: the only log of the kit whose requests write to the cache | about 20 events |
//! | `forty` | a live run of forty agents three levels deep: a coordinator, five leads and two workers of its own, and 32 workers of the leads. A lead and its five workers finished beside four leads that still work, and the worker `glyphs` goes through ten generations, rotated for its context, for a cache gone cold and for the limit of its account. The execution graph holds it on a screen 1440 pixels wide | about 2,500 events, 1.7 MB |
//! | `findings` | two runs of one project, one after the other, each with the findings that the detectors recorded at its end, each detector the actor of its finding: two in the first run and three in the second, two about an agent of the run, two about the run and one about an agent in no tree of the log | about 175 events |
//!
//! Of the pages that show them (`docs/concepts/cockpit.md`, `docs/concepts/run.md` and
//! `docs/examples/content-production.md`) a sample keeps the run names, the counts, the money and
//! the shape of the tree, and the tests below hold it to them. Every other name, every text and
//! every token count is invented: the tokens are set so that the kit's prices
//! ([`crate::runner::bench::MODELS`]) give each agent its money. The comment at the head of each
//! scenario names what of its page no event carries. No page shows `cache`: its test holds the
//! cache of its session at each checkpoint, and its cold starts, to the amounts that its scenario
//! works out. No page shows `forty` either, and every name and count of it is invented: its tests
//! hold the shape of its tree, its finished agents, its compactions and the rotations of `glyphs`.
//! No page shows `findings`, and every name and number of it is invented: its tests hold its
//! findings, the run of each, whom each is about, their order and what the mock serves of them.
//!
//! The command [`ADD`] runs the test that plays each scenario on the bench and adds the files of
//! its log that are missing ([`super::hold`]), and that test alone: a test that read a stored log
//! beside it would fail on a folder that is not there yet, or read a file half written. A log that
//! is wrong is taken away and added again: remove its folder, run the command, read what changed,
//! and commit both in one commit that says what moved the log. Every golden log of the repository,
//! the seed log of the mock among them, stays within [`MOST_BYTES`], and each sample within its
//! own bound.

use std::path::PathBuf;

use super::format::{GoldenLog, LogError};

/// The most bytes that the two files of any golden log of the repository hold together: 8 MB.
pub const MOST_BYTES: u64 = 8_000_000;

/// The command that adds the logs of the samples that are missing: the one test that adds them,
/// alone.
pub const ADD: &str = "HIVE_GOLDEN=add cargo test -p hive-testkit --lib \
                       golden::samples::tests::every_sample_plays_to_its_log -- --exact";

/// One sample run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sample {
    /// A feature run of a coordinator and four workers, with one question for the person.
    Export214,
    /// Twelve hours of content production.
    Ep7,
    /// A run that a schedule started.
    NightlyImport,
    /// A plan that waits for the person.
    Ep8Plan,
    /// The prompt cache of one session through its life.
    Cache,
    /// A live run of forty agents three levels deep.
    Forty,
    /// Two runs with the findings of the detectors.
    Findings,
}

impl Sample {
    /// Every sample run.
    pub const ALL: &'static [Self] = &[
        Self::Export214,
        Self::Ep7,
        Self::NightlyImport,
        Self::Ep8Plan,
        Self::Cache,
        Self::Forty,
        Self::Findings,
    ];

    /// The name of the sample: the folder of its log and the file of its scenario.
    pub fn name(self) -> &'static str {
        match self {
            Self::Export214 => "export-214",
            Self::Ep7 => "ep-7",
            Self::NightlyImport => "nightly-import",
            Self::Ep8Plan => "ep-8-plan",
            Self::Cache => "cache",
            Self::Forty => "forty",
            Self::Findings => "findings",
        }
    }

    /// The folder of its golden log.
    pub fn folder(self) -> PathBuf {
        super::logs().join(self.name())
    }

    /// The file of its scenario.
    pub fn scenario(self) -> PathBuf {
        crate::scenario::read::scenarios().join(format!("{}.yaml", self.name()))
    }

    /// Its golden log, read from its folder.
    pub fn read(self) -> Result<GoldenLog, LogError> {
        GoldenLog::read(&self.folder())
    }

    /// The most bytes that the two files of its log may hold together, about a tenth above what
    /// they hold. A test holds each log to it, so that a log grows on purpose, and never past
    /// [`MOST_BYTES`].
    pub fn most_bytes(self) -> u64 {
        match self {
            Self::Export214 => 2_500_000,
            Self::Ep7 => 6_200_000,
            Self::NightlyImport => 75_000,
            Self::Ep8Plan => 6_500,
            Self::Cache => 33_000,
            Self::Forty => 1_900_000,
            Self::Findings => 110_000,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use hive_api::contract::cost::{CostKey, CostTable};
    use hive_api::contract::cursor::Cursor;
    use hive_api::contract::findings::FindingPage;
    use hive_api::contract::live::EventPage;
    use hive_api::contract::views::{
        AccountPage, AgentPage, AgentView, NodePage, One, PlacementPage, ProjectPage, RunPage,
        RunView, SessionPage, SessionState, SessionView, ToolUse, Uses,
    };
    use hive_core::cost::Money;
    use hive_core::id::{AccountId, AgentId, NodeId, WorkspaceId};
    use hive_core::placement::{AccountRef, PlacementFields};
    use hive_core::spine::{Hosting, RotationCause, Trigger};
    use hive_core::time::{Duration, Timestamp};
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::Value;

    use super::*;
    use crate::golden::format::{Checkpoint, EVENTS, VIEWS, Views};
    use crate::golden::{build, check, hold, logs};
    use crate::mock_api::client;
    use crate::runner::bench::{inbox, play};
    use crate::runner::process::Deadline;
    use crate::runner::server::{Mock, Server};
    use crate::scenario::Scenario;
    use crate::scenario::expand::expand;
    use crate::scenario::read::read_file;

    /// The scenario of a sample, read.
    fn scenario(sample: Sample) -> Scenario {
        read_file(&format!("{}.yaml", sample.name())).unwrap_or_else(|why| panic!("{why}"))
    }

    /// The scenario of a sample, played on the bench.
    fn played(sample: Sample) -> GoldenLog {
        let plan = expand(&scenario(sample)).unwrap_or_else(|why| panic!("{why}"));
        play(&plan).unwrap_or_else(|why| {
            panic!("the scenario {} plays on the bench: {why}", sample.name())
        })
    }

    /// The stored log of a sample.
    fn stored(sample: Sample) -> GoldenLog {
        sample.read().unwrap_or_else(|why| {
            panic!(
                "the log of the sample {} reads: {why}. {ADD} adds it",
                sample.name()
            )
        })
    }

    /// The last checkpoint of a log: what the cockpit shows at its end.
    fn end(log: &GoldenLog) -> &Checkpoint {
        log.views
            .checkpoints
            .iter()
            .max_by_key(|checkpoint| checkpoint.after)
            .expect("a log has a checkpoint")
    }

    /// The texts of a log as JSON.
    fn values(log: &GoldenLog) -> Vec<Value> {
        log.texts
            .iter()
            .map(|text| serde_json::from_str(text).expect("a text of the log is JSON"))
            .collect()
    }

    /// A value as its JSON text without quotes, as a row of a page writes it.
    fn word(value: &impl Serialize) -> String {
        match serde_json::to_value(value).expect("a value of the views writes as JSON") {
            Value::String(text) => text,
            other => other.to_string(),
        }
    }

    /// A duration as the pages write it: `47m`, `1h04m`, or its milliseconds where it is no whole
    /// minute, so that a test that fails shows it.
    fn span(duration: Duration) -> String {
        let millis = duration.as_millis();
        if !millis.is_multiple_of(60_000) {
            return format!("{millis}ms");
        }
        let minutes = millis / 60_000;
        if minutes < 60 {
            format!("{minutes}m")
        } else {
            format!("{}h{:02}m", minutes / 60, minutes % 60)
        }
    }

    /// The minutes of a number of milliseconds, or the milliseconds where they are no whole
    /// minute.
    fn minutes(millis: u64) -> String {
        if millis.is_multiple_of(60_000) {
            (millis / 60_000).to_string()
        } else {
            format!("{millis}ms")
        }
    }

    /// An amount in micro-dollars as the pages write it: rounded half up to the cent, once.
    fn dollars(micros: u64) -> String {
        let cents = (micros + 5_000) / 10_000;
        format!("${}.{:02}", cents / 100, cents % 100)
    }

    /// An amount of money as the pages write it.
    fn money(amount: Money) -> String {
        dollars(amount.micros())
    }

    /// The time between two moments.
    fn between(from: Timestamp, to: Timestamp) -> Duration {
        to.since(from).expect("a later moment")
    }

    fn agent<'v>(views: &'v Views, name: &str) -> &'v AgentView {
        views
            .agents
            .iter()
            .find(|view| view.agent.name.as_str() == name)
            .unwrap_or_else(|| panic!("the views hold the agent {name}"))
    }

    fn run<'v>(views: &'v Views, name: &str) -> &'v RunView {
        views
            .runs
            .iter()
            .find(|view| view.run.name.as_str() == name)
            .unwrap_or_else(|| panic!("the views hold the run {name}"))
    }

    /// The sessions of an agent, by their generation.
    fn sessions_of(views: &Views, agent: AgentId) -> Vec<&SessionView> {
        let mut sessions: Vec<&SessionView> = views
            .sessions
            .iter()
            .filter(|view| view.session.agent == agent)
            .collect();
        sessions.sort_by_key(|view| view.session.generation);
        sessions
    }

    /// The tool calls of an agent.
    fn tool_calls(views: &Views, agent: AgentId) -> u64 {
        views
            .uses
            .iter()
            .filter(|uses| uses.agent == agent)
            .flat_map(|uses| &uses.uses.tools)
            .map(|tool| tool.calls.get())
            .sum()
    }

    /// The share of a window that a session's context fills, in whole percent rounded half up.
    fn percent(session: &SessionView) -> Option<u32> {
        let share = session.context.as_ref()?.share?;
        Some((share.parts() + 5_000) / 10_000)
    }

    /// The name of an account of the views, or `-` for none.
    fn account_name(views: &Views, account: Option<&AccountRef>) -> String {
        let Some(AccountRef::Listed { account }) = account else {
            return "-".to_owned();
        };
        let id: AccountId = *account;
        views
            .accounts
            .iter()
            .filter_map(|view| view.account.as_ref())
            .find(|listed| listed.id == id)
            .map_or_else(|| id.to_string(), |listed| listed.name.as_str().to_owned())
    }

    /// The name of a node of the views.
    fn node_name(views: &Views, node: NodeId) -> String {
        views
            .nodes
            .iter()
            .find(|view| view.node == node)
            .and_then(|view| view.name.as_ref())
            .map_or_else(|| node.to_string(), |name| name.as_str().to_owned())
    }

    /// Where an event stands in a log, by its kind, from 0.
    fn first(texts: &[Value], kind: &str) -> usize {
        texts
            .iter()
            .position(|text| text["kind"] == kind)
            .unwrap_or_else(|| panic!("the log holds an event of the kind {kind}"))
    }

    #[test]
    fn every_sample_plays_to_its_log() {
        // The command that adds the logs names this test, and runs it alone.
        if let Some(name) = std::thread::current().name().filter(|name| *name != "main") {
            assert!(
                ADD.ends_with(&format!(" {name} -- --exact")),
                "{ADD} runs {name} alone"
            );
        }
        for sample in Sample::ALL.iter().copied() {
            let log = played(sample);
            let files = [
                (EVENTS, build::events_text(&log)),
                (VIEWS, build::views_text(&log)),
            ];
            for (file, text) in files {
                hold::golden(&sample.folder().join(file), text.as_bytes())
                    .unwrap_or_else(|why| panic!("{why}"));
            }
        }
    }

    #[test]
    fn every_sample_passes_the_check_of_the_kit() {
        for sample in Sample::ALL.iter().copied() {
            let scenario = scenario(sample);
            assert_eq!(
                scenario.expect.events.as_deref(),
                Some(sample.name()),
                "the scenario of a sample names the log of the sample"
            );
            let log = stored(sample);
            let findings = check::check(&log);
            assert!(
                findings.is_empty(),
                "the log of {} breaks the rules of a golden log:\n{}",
                sample.name(),
                findings.join("\n")
            );
            let expected = match scenario.expect.inbox.as_deref() {
                None | Some("empty") => 0,
                Some(count) => count.parse().expect("an inbox is `empty` or a count"),
            };
            assert_eq!(
                inbox(&log).len(),
                expected,
                "the inbox at the end of {}",
                sample.name()
            );
        }
    }

    /// A stage of the table of the content production page, as the log gives it: its sessions,
    /// requests, tool calls, agent-minutes and money, of the agents of that stage.
    fn stage(views: &Views, title: &str, agents: &[&str]) -> String {
        let ids: Vec<AgentId> = agents
            .iter()
            .map(|name| agent(views, name).agent.id)
            .collect();
        let mine = |id: &AgentId| ids.contains(id);
        let sessions = views
            .sessions
            .iter()
            .filter(|view| mine(&view.session.agent))
            .count();
        let of = |name: &&str| agent(views, name);
        let requests: u64 = agents.iter().map(|name| of(name).requests.get()).sum();
        let tools: u64 = ids.iter().map(|id| tool_calls(views, *id)).sum();
        let millis: u64 = agents
            .iter()
            .map(|name| of(name).time.total.as_millis())
            .sum();
        let micros: u64 = agents.iter().map(|name| of(name).cost.money.micros()).sum();
        format!(
            "{title}: {sessions} sessions, {requests} requests, {tools} tool calls, {} agent-minutes, {}",
            minutes(millis),
            dollars(micros)
        )
    }

    /// The workers of `ep-7` by the stages of the page, in its order.
    const STAGES: [(&str, &[&str]); 9] = [
        (
            "render on rented GPUs",
            &["render-1", "render-2", "render-3", "render-4"],
        ),
        ("review pilot clips", &["pilot-review"]),
        (
            "review rendered clips",
            &["reader-1", "reader-2", "reader-3", "reader-4"],
        ),
        ("finish the film", &["finish"]),
        ("texts for the video page", &["texts"]),
        ("thumbnail and dry run", &["thumbnail"]),
        ("second finishing pass", &["second-pass"]),
        ("voice fixes", &["voice"]),
        ("one shot redone", &["reshoot"]),
    ];

    #[test]
    fn ep_7_gives_the_totals_of_its_page() {
        let log = stored(Sample::Ep7);
        let end = end(&log);
        let views = &end.views;
        let mut rows: Vec<String> = STAGES
            .iter()
            .map(|(title, agents)| stage(views, title, agents))
            .collect();
        let workers: Vec<&str> = STAGES
            .iter()
            .flat_map(|(_, agents)| agents.iter().copied())
            .collect();
        rows.push(stage(views, "all workers", &workers));
        rows.push(stage(views, "coordinator", &["coordinator"]));
        let everyone: Vec<&str> = views
            .agents
            .iter()
            .map(|view| view.agent.name.as_str())
            .collect();
        rows.push(stage(views, "the run", &everyone));
        let ep7 = run(views, "ep-7");
        let tasks = ep7.tasks.as_ref().expect("the run records its tasks");
        rows.push(format!(
            "the run as its view says: {}, {} of agent time, {} requests, {}, {} agents, tasks {}/{}",
            span(ep7.duration),
            span(ep7.agent_time),
            ep7.requests.get(),
            money(ep7.cost.money),
            ep7.agents,
            tasks.done,
            tasks.of
        ));
        // The table of docs/examples/content-production.md, row by row. The coordinator's
        // agent-minutes are its 745 minutes of wall clock, and the page leaves out the agent-minutes
        // of the run, which its view gives as its agent time: 1449 minutes. The tasks are the 7 of
        // 8 of the cockpit (docs/concepts/cockpit.md).
        assert_eq!(
            rows,
            [
                "render on rented GPUs: 4 sessions, 473 requests, 688 tool calls, 164 agent-minutes, $39.47",
                "review pilot clips: 1 sessions, 119 requests, 130 tool calls, 16 agent-minutes, $8.42",
                "review rendered clips: 4 sessions, 215 requests, 390 tool calls, 85 agent-minutes, $19.59",
                "finish the film: 10 sessions, 626 requests, 734 tool calls, 161 agent-minutes, $28.14",
                "texts for the video page: 1 sessions, 47 requests, 72 tool calls, 14 agent-minutes, $2.99",
                "thumbnail and dry run: 2 sessions, 122 requests, 152 tool calls, 26 agent-minutes, $4.79",
                "second finishing pass: 3 sessions, 170 requests, 212 tool calls, 44 agent-minutes, $7.90",
                "voice fixes: 6 sessions, 393 requests, 454 tool calls, 142 agent-minutes, $32.54",
                "one shot redone: 3 sessions, 220 requests, 246 tool calls, 52 agent-minutes, $14.75",
                "all workers: 34 sessions, 2385 requests, 3078 tool calls, 704 agent-minutes, $158.57",
                "coordinator: 1 sessions, 664 requests, 664 tool calls, 745 agent-minutes, $70.42",
                "the run: 35 sessions, 3049 requests, 3742 tool calls, 1449 agent-minutes, $228.99",
                "the run as its view says: 12h25m, 24h09m of agent time, 3049 requests, $228.99, 16 agents, tasks 7/8",
            ],
            "the numbers of the content production page"
        );
    }

    #[test]
    fn ep_7_has_thirty_five_sessions_and_one_agent_through_ten_generations() {
        let log = stored(Sample::Ep7);
        let views = &end(&log).views;
        assert_eq!(
            (views.sessions.len(), views.agents.len()),
            (35, 16),
            "a coordinator and 34 worker sessions of 15 agents"
        );
        let mut through: Vec<(&str, u32)> = views
            .agents
            .iter()
            .filter(|view| view.generations > 1)
            .map(|view| (view.agent.name.as_str(), view.generations))
            .collect();
        through.sort_unstable();
        assert_eq!(
            through,
            [
                ("finish", 10),
                ("reshoot", 3),
                ("second-pass", 3),
                ("thumbnail", 2),
                ("voice", 6)
            ],
            "the agents that went through more than one generation, and one of them through ten"
        );
        let finish = sessions_of(views, agent(views, "finish").agent.id);
        let generations: Vec<u32> = finish
            .iter()
            .map(|view| view.session.generation.get())
            .collect();
        assert_eq!(generations, (1..=10).collect::<Vec<u32>>());
        for pair in finish.windows(2) {
            let (before, after) = (pair[0], pair[1]);
            assert!(
                after.session.rotation == Some(RotationCause::Context)
                    && before
                        .session
                        .end
                        .as_ref()
                        .is_some_and(|end| end.at <= after.session.started_at),
                "g{} of the finish follows g{} when its context is full",
                after.session.generation.get(),
                before.session.generation.get()
            );
        }
        let coordinator = sessions_of(views, agent(views, "coordinator").agent.id);
        assert!(
            coordinator.len() == 1 && coordinator[0].compactions.get() == 6,
            "the coordinator runs in one session for the whole day, compacted six times: {} sessions",
            coordinator.len()
        );
    }

    /// An agent of `export-214` as `hive tree` prints it (docs/concepts/run.md): its harness, or
    /// `in-session` for one inside its parent's session, the tier, the account and the node of
    /// its last session, its generation, how long it ran, its requests, its money and its state.
    fn tree_row(end: &Checkpoint, name: &str) -> String {
        let views = &end.views;
        let agent = agent(views, name);
        let sessions = sessions_of(views, agent.agent.id);
        let session = sessions.last().expect("an agent has a session");
        let placement = &*session.session.placement;
        let (tier, account) = match placement {
            PlacementFields::Chosen { tier, account, .. } => {
                (word(tier), account_name(views, account.as_ref()))
            }
            PlacementFields::Observed { account, .. } => {
                ("-".to_owned(), account_name(views, account.as_ref()))
            }
        };
        let harness = if agent.agent.hosting == Hosting::InSession {
            "in-session".to_owned()
        } else {
            placement.harness().as_str().to_owned()
        };
        let state = match (&agent.agent.end, session.state) {
            (Some(ended), _) => word(&ended.outcome),
            (None, SessionState::Waiting) => {
                format!("waiting {}", span(between(session.since, end.at)))
            }
            (None, state) => word(&state),
        };
        format!(
            "{name} {harness} {tier} {account} {} g{} {} {} req {} {state}",
            node_name(views, placement.node()),
            session.session.generation.get(),
            span(agent.time.total),
            agent.requests.get(),
            money(agent.cost.money)
        )
    }

    #[test]
    fn export_214_shows_what_the_cockpit_page_shows() {
        let log = stored(Sample::Export214);
        let end = end(&log);
        let views = &end.views;
        let export = run(views, "export-214");
        let tasks = export.tasks.as_ref().expect("the run records its tasks");
        let head = format!(
            "{} {} #{} {} {} of agent time {} needs you: {} tasks {}/{}",
            export.run.name.as_str(),
            export.project_path,
            export
                .run
                .ticket
                .as_ref()
                .map_or("-", |ticket| ticket.as_str()),
            span(export.duration),
            span(export.agent_time),
            money(export.cost.money),
            export.needs_you,
            tasks.done,
            tasks.of
        );
        let rows: Vec<String> = [
            "coordinator",
            "developer-1",
            "developer-2",
            "researcher",
            "reviewer",
        ]
        .iter()
        .map(|name| tree_row(end, name))
        .collect();
        // The sketch of `hive tree export-214` and the cockpit's lines of the run, with the kit's
        // names: the harness `hive-fake` and the second harness `hive-fake-two` for the page's
        // two, and the accounts a, b and c for A, B and C. The researcher's tier `fast` and its
        // account A are no part of the log: its harness started it inside the coordinator's
        // session, so no placement names them. Every session runs on the laptop, the developers
        // too: where the page names their workspaces `w1` and `w2`, the row names their node.
        assert_eq!(
            (head.as_str(), rows),
            (
                "export-214 shop-backend #214 3h12m 7h40m of agent time $18.40 needs you: 1 tasks 4/6",
                vec![
                    "coordinator hive-fake deep a laptop g2 3h12m 212 req $6.10 running".to_owned(),
                    "developer-1 hive-fake standard a laptop g1 47m 96 req $3.20 done".to_owned(),
                    "developer-2 hive-fake standard b laptop g3 2h31m 141 req $4.75 running"
                        .to_owned(),
                    "researcher in-session - - laptop g1 6m 11 req $0.35 done".to_owned(),
                    "reviewer hive-fake-two deep c laptop g1 1h04m 58 req $4.00 waiting 12m"
                        .to_owned(),
                ]
            ),
            "the run export-214 as the cockpit page and the run page show it"
        );
        // The page's `w1` and `w2`: each developer runs in a workspace that Hive made for it and
        // keeps it through its generations. The log knows a workspace by its id alone, since the
        // names come with the workspaces of the orchestrator (B43, phase 3).
        let workspaces = |name: &str| -> BTreeSet<WorkspaceId> {
            sessions_of(views, agent(views, name).agent.id)
                .iter()
                .map(|session| session.session.placement.workspace())
                .collect()
        };
        let (one, two) = (workspaces("developer-1"), workspaces("developer-2"));
        let coordinator = workspaces("coordinator");
        assert!(
            one.len() == 1
                && two.len() == 1
                && one.is_disjoint(&two)
                && one.is_disjoint(&coordinator)
                && two.is_disjoint(&coordinator),
            "each developer keeps one workspace of its own: {one:?} {two:?}, the coordinator {coordinator:?}"
        );
        // `hive tree export-214 --uses developer-2` (docs/concepts/run.md): its time, and the tool
        // calls of each developer with those that failed. The page counts the calls by class, 61
        // writes and 40 executions of developer-1, and 153 reads, 48 writes and 37 executions of
        // developer-2, and the native adapter knows no class of a tool, so the log keeps their
        // totals.
        let time = |name: &str| {
            let view = agent(views, name);
            format!(
                "{name} · g{} · {}: model {} · tools {} · waiting {}",
                view.generations,
                span(view.time.total),
                span(view.time.model),
                span(view.time.tools),
                span(view.time.waiting)
            )
        };
        let tools = |name: &str| {
            let id = agent(views, name).agent.id;
            let used: Vec<&ToolUse> = views
                .uses
                .iter()
                .filter(|uses| uses.agent == id)
                .flat_map(|uses| &uses.uses.tools)
                .collect();
            let calls: u64 = used.iter().map(|tool| tool.calls.get()).sum();
            let failed: u64 = used.iter().map(|tool| tool.failures.get()).sum();
            format!("{name}: {calls} tool calls, {failed} failed")
        };
        assert_eq!(
            [
                time("developer-2"),
                tools("developer-1"),
                tools("developer-2")
            ],
            [
                "developer-2 · g3 · 2h31m: model 1h12m · tools 22m · waiting 57m",
                "developer-1: 101 tool calls, 0 failed",
                "developer-2: 238 tool calls, 3 failed",
            ],
            "the time and the tool calls of the developers as the run page gives them"
        );
        // No request of the log writes to the cache, and its head says why the page's `warm 38m`
        // and `cold in 9m` cannot be played: the sample `cache` and its test hold a cache.
        let coordinator = sessions_of(views, agent(views, "coordinator").agent.id);
        assert_eq!(
            coordinator.last().and_then(|session| percent(session)),
            Some(41),
            "the coordinator's context fills 41 percent of its window"
        );
        let developer = sessions_of(views, agent(views, "developer-2").agent.id);
        let causes: Vec<Option<RotationCause>> = developer
            .iter()
            .map(|session| session.session.rotation)
            .collect();
        assert_eq!(
            causes,
            [
                None,
                Some(RotationCause::Context),
                Some(RotationCause::Account)
            ],
            "developer-2 goes on in g2 for its context and in g3 for the limit of its account"
        );
        let texts = values(&log);
        let start = first(&texts, "run.started");
        let matched = &texts[first(&texts, "plan.matched")];
        let checked = &texts[first(&texts, "plan.checked")];
        assert!(
            matched["data"]["shape"]["swarm"] == "feature-delivery"
                && matched["at"] == texts[start]["at"]
                && checked["at"] == texts[start]["at"]
                && checked["data"]["needs"]
                    .as_array()
                    .is_some_and(|needs| needs.iter().all(|need| need["ready"] == true)),
            "code matched the swarm feature-delivery and found every need ready as the run started: {matched} {checked}"
        );
        let open = inbox(&log);
        let reviewer = sessions_of(views, agent(views, "reviewer").agent.id);
        let raised: Vec<&Value> = texts
            .iter()
            .filter(|text| text["kind"] == "needs_you.raised")
            .collect();
        assert!(
            open.len() == 1
                && raised.len() == 1
                && raised[0]["data"]["id"] == open[0].to_string()
                && raised[0]["session"] == reviewer[0].session.id.to_string(),
            "the one item of the inbox is the reviewer's question: {raised:?}"
        );
    }

    #[test]
    fn the_scheduled_run_was_started_by_its_schedule() {
        let log = stored(Sample::NightlyImport);
        let texts = values(&log);
        let end = end(&log);
        let views = &end.views;
        let import = run(views, "nightly-import");
        let started_by = serde_json::to_value(&import.run.started_by).expect("an actor as JSON");
        assert!(
            import.run.trigger == Trigger::Schedule
                && started_by["kind"] == "schedule"
                && started_by["schedule"] == "nightly-import",
            "the run was started by its schedule: {started_by}"
        );
        let fired: Vec<&Value> = texts
            .iter()
            .filter(|text| text["kind"] == "schedule.fired")
            .collect();
        let at = serde_json::to_value(import.run.started_at).expect("a time as JSON");
        assert!(
            fired.len() == 1
                && fired[0]["run"] == import.run.id.to_string()
                && fired[0]["actor"] == started_by
                && fired[0]["at"] == at
                && fired[0]["data"]["due"] == at
                && fired[0]["data"]["outcome"] == "started",
            "the schedule fired once when it was due, and its firing started the run: {fired:?}"
        );
        assert!(
            first(&texts, "run.started") < first(&texts, "schedule.fired")
                && first(&texts, "schedule.fired") < first(&texts, "plan.matched")
                && first(&texts, "plan.checked") < first(&texts, "agent.started"),
            "the run, its firing and its plan come before its agent"
        );
        let importer = agent(views, "importer");
        let session = sessions_of(views, importer.agent.id);
        let tasks = import.tasks.as_ref().expect("the run records its task");
        let row = format!(
            "{} {} {} {} {}, {}/{} tasks, {} agent, {} requests; importer g{} {} {} tool calls ctx {}% {}",
            import.run.name.as_str(),
            import.project_path,
            span(import.duration),
            money(import.cost.money),
            import
                .run
                .end
                .as_ref()
                .map_or("running".to_owned(), |ended| word(&ended.outcome)),
            tasks.done,
            tasks.of,
            import.agents,
            import.requests.get(),
            importer.generations,
            span(importer.time.total),
            tool_calls(views, importer.agent.id),
            session.last().and_then(|view| percent(view)).unwrap_or(0),
            importer
                .agent
                .end
                .as_ref()
                .map_or("running".to_owned(), |ended| word(&ended.outcome)),
        );
        // The cockpit's row `nightly-import  books  00h04m  $0.60  done`, and what the cockpit's
        // mock shows of the run: one agent, one generation, 31 requests, 40 tool calls, its
        // context 22 percent full, 1 of 1 tasks. The run that is done met its goal.
        assert_eq!(
            row,
            "nightly-import books 4m $0.60 met, 1/1 tasks, 1 agent, 31 requests; importer g1 4m 40 tool calls ctx 22% done"
        );
    }

    #[test]
    fn the_plan_waits_with_one_question_and_no_agent() {
        let log = stored(Sample::Ep8Plan);
        let texts = values(&log);
        let kinds: Vec<&str> = texts
            .iter()
            .map(|text| text["kind"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            kinds,
            [
                "run.started",
                crate::runner::bench::LATER_KIND,
                "plan.matched",
                "plan.checked",
                "plan.question_asked",
                "needs_you.raised"
            ],
            "the run, its plan and its one question, and nothing that runs"
        );
        let end = end(&log);
        let views = &end.views;
        let ep8 = run(views, "ep-8");
        let open = inbox(&log);
        let question = &texts[first(&texts, "plan.question_asked")];
        let raised = &texts[first(&texts, "needs_you.raised")];
        assert!(
            question["run"] == ep8.run.id.to_string()
                && question["data"]["options"].as_array().map(Vec::len) == Some(2)
                && question["data"]["recommended"] == 0
                && raised["run"] == ep8.run.id.to_string()
                && raised["data"]["kind"]["kind"] == "plan"
                && open.len() == 1
                && raised["data"]["id"] == open[0].to_string(),
            "one question of two options, the first recommended, is the one item of the inbox, of the kind plan: {question} {raised}"
        );
        assert!(
            views.sessions.is_empty()
                && views.agents.is_empty()
                && ep8.agents == 0
                && ep8.requests.get() == 0
                && ep8.cost.money.micros() == 0
                && ep8.run.end.is_none()
                && span(ep8.duration) == "9m",
            "nine minutes on, the plan waits: no session, no agent, no request and no cost"
        );
    }

    /// The session of a log at each checkpoint after its start, in micro-dollars: its state, its
    /// requests and their cost, its cache with the request that it goes cold after, the cold
    /// start that the next message would pay for its context, and the cold starts of its cost
    /// lines with what they cost.
    fn cache_rows(log: &GoldenLog) -> Vec<String> {
        let texts = values(log);
        // A request that two sources say is one request, and the text that a store holds of its id
        // stands, which in this log is the first.
        let mut ids = BTreeSet::new();
        let requests: Vec<Timestamp> = texts
            .iter()
            .filter(|text| {
                text["kind"] == "model_request.completed" && ids.insert(text["id"].to_string())
            })
            .map(|text| {
                text["at"]
                    .as_str()
                    .and_then(|at| at.parse().ok())
                    .expect("a request has a time")
            })
            .collect();
        let mut rows = Vec::new();
        for checkpoint in &log.views.checkpoints {
            let Some(session) = checkpoint.views.sessions.first() else {
                continue;
            };
            let (cold_starts, cold_start_cost) = checkpoint
                .views
                .cost_lines
                .iter()
                .filter(|line| line.session == session.session.id)
                .fold((0, 0), |(starts, micros), line| {
                    (
                        starts + line.amounts.cold_starts.get(),
                        micros + line.amounts.cold_start_cost.money.micros(),
                    )
                });
            let last = usize::try_from(session.requests.get()).expect("a count of requests");
            let cache = match (&session.cache, last.checked_sub(1).map(|n| requests[n])) {
                (Some(cache), Some(set_at)) => format!(
                    "the cache {}, cold {} after request {last}, a cold start of {} for {} tokens",
                    if cache.warm { "warm" } else { "cold" },
                    span(between(set_at, cache.cold_at)),
                    cache.cold_start.money.micros(),
                    session
                        .context
                        .as_ref()
                        .map_or(0, |context| context.tokens.get())
                ),
                (cache, _) => format!("the cache {cache:?}"),
            };
            rows.push(format!(
                "{}: {last} requests of {}, {cache}; {cold_starts} cold starts of {cold_start_cost}; {} compactions",
                word(&session.state),
                session.cost.money.micros(),
                session.compactions.get()
            ));
        }
        rows
    }

    /// The only log of the kit whose requests write to the cache holds the cache of its session
    /// as the contract gives it, so that a view without the cache, without a cold start, or with
    /// another cost of one fails against it. Each request writes or reads the cache, which then
    /// lives five minutes; a write that finds no warm cache is a cold start; and the next message
    /// on a cold cache writes the context, the prompt of the last request, again. At the kit's
    /// prices a write costs 1.25 micro-dollars a token.
    #[test]
    fn the_cache_goes_cold_and_each_write_that_finds_it_cold_is_a_cold_start() {
        // The stored log, and the play of this build, so that a reading that loses the cache
        // fails here and not only as a byte that differs.
        for (log, what) in [
            (stored(Sample::Cache), "the stored log"),
            (played(Sample::Cache), "the play"),
        ] {
            assert_cache_rows(&log, what);
        }
    }

    fn assert_cache_rows(log: &GoldenLog, what: &str) {
        assert_eq!(
            cache_rows(log),
            [
                "running: 1 requests of 56000, the cache warm, cold 5m after request 1, a cold start of 52500 for 42000 tokens; 1 cold starts of 56000; 0 compactions",
                "running: 2 requests of 64000, the cache warm, cold 5m after request 2, a cold start of 51250 for 41000 tokens; 1 cold starts of 56000; 0 compactions",
                "idle: 2 requests of 64000, the cache cold, cold 5m after request 2, a cold start of 51250 for 41000 tokens; 1 cold starts of 56000; 0 compactions",
                "running: 3 requests of 120250, the cache warm, cold 5m after request 3, a cold start of 53125 for 42500 tokens; 2 cold starts of 112250; 0 compactions",
                "running: 3 requests of 120250, the cache warm, cold 5m after request 3, a cold start of 53125 for 42500 tokens; 2 cold starts of 112250; 1 compactions",
                "idle: 3 requests of 120250, the cache warm, cold 5m after request 3, a cold start of 53125 for 42500 tokens; 2 cold starts of 112250; 1 compactions",
            ],
            "{what}: after the first write, after the read, while the person is away, after the second write, after the compaction, and at the end"
        );
    }

    #[test]
    fn a_sample_stays_within_its_size() {
        for sample in Sample::ALL.iter().copied() {
            let bytes: u64 = [EVENTS, VIEWS]
                .iter()
                .map(|file| {
                    std::fs::metadata(sample.folder().join(file))
                        .unwrap_or_else(|why| panic!("the log {} has {file}: {why}", sample.name()))
                        .len()
                })
                .sum();
            assert!(
                bytes <= sample.most_bytes() && sample.most_bytes() <= MOST_BYTES,
                "the log {} holds {bytes} bytes, where its bound is {} and no log holds more than {MOST_BYTES}: a log that grows on purpose raises its bound in Sample::most_bytes",
                sample.name(),
                sample.most_bytes()
            );
        }
    }

    /// Every golden log of the repository: the kit's under `logs/`, and the mock's, the seed log
    /// among them, under `src/mock_api/logs/`.
    #[test]
    fn every_log_of_the_kit_stays_within_eight_megabytes() {
        let mut seen = Vec::new();
        for place in [logs(), crate::mock_api::logs()] {
            let folders = std::fs::read_dir(&place)
                .unwrap_or_else(|why| panic!("the folder {} reads: {why}", place.display()));
            for folder in folders {
                let folder = folder.expect("an entry of the folder").path();
                let bytes: u64 = [EVENTS, VIEWS]
                    .iter()
                    .filter_map(|file| std::fs::metadata(folder.join(file)).ok())
                    .map(|metadata| metadata.len())
                    .sum();
                assert!(
                    bytes <= MOST_BYTES,
                    "the log {} holds {bytes} bytes, more than the {MOST_BYTES} of any log in the repository",
                    folder.display()
                );
                seen.push(folder);
            }
        }
        let read = |folder: PathBuf| seen.contains(&folder);
        assert!(
            Sample::ALL.iter().all(|sample| read(sample.folder()))
                && read(crate::mock_api::seed::folder()),
            "the logs of the samples and the seed log of the mock are among the logs read: {seen:?}"
        );
    }

    /// Asks the mock for one page of the API through the mock's own client, and reads its JSON.
    fn get<T: DeserializeOwned>(mock: &Mock, target: &str) -> T {
        let address = mock.address().to_string();
        let headers = [
            ("Host", address.clone()),
            ("Authorization", format!("Bearer {}", mock.token())),
        ];
        let answer = client::ask(&address, "GET", target, &headers, b"")
            .unwrap_or_else(|why| panic!("GET {target} is answered: {why}"));
        assert_eq!(
            answer.status,
            200,
            "GET {target}: {}",
            String::from_utf8_lossy(&answer.body)
        );
        serde_json::from_slice(&answer.body)
            .unwrap_or_else(|why| panic!("the answer to GET {target} reads: {why}"))
    }

    /// The position in the log that a cursor of the mock names.
    fn position(cursor: &Cursor) -> u32 {
        cursor
            .parts()
            .and_then(|(_, position)| position.parse().ok())
            .expect("a cursor of the mock names a position")
    }

    #[test]
    fn the_mock_serves_every_sample() {
        for sample in Sample::ALL.iter().copied() {
            let log = stored(sample);
            let mock = Mock::start(sample.folder(), |_| {}).unwrap_or_else(|why| {
                panic!("the mock starts on the log {}: {why}", sample.name())
            });
            let end = end(&log);
            let runs: RunPage = get(&mock, "/v1/runs?limit=1000");
            let agents: AgentPage = get(&mock, "/v1/agents?limit=1000");
            let sessions: SessionPage = get(&mock, "/v1/sessions?limit=1000");
            assert!(
                position(&runs.cursor) == end.after
                    && runs.at == end.at
                    && runs.items == end.views.runs
                    && agents.items == end.views.agents
                    && sessions.items == end.views.sessions,
                "the mock answers the runs, the agents and the sessions of {} from its last checkpoint",
                sample.name()
            );
            let projects: ProjectPage = get(&mock, "/v1/projects");
            let placements: PlacementPage = get(&mock, "/v1/placements?limit=1000");
            let accounts: AccountPage = get(&mock, "/v1/accounts");
            let nodes: NodePage = get(&mock, "/v1/nodes");
            assert!(
                projects.items == end.views.projects
                    && placements.items == end.views.placements
                    && accounts.items == end.views.accounts
                    && nodes.items == end.views.nodes,
                "the mock answers the projects, the placements, the accounts and the nodes of {} from its last checkpoint",
                sample.name()
            );
            for view in &end.views.agents {
                let uses: One<Uses> = get(&mock, &format!("/v1/agents/{}/uses", view.agent.id));
                let kept = end
                    .views
                    .uses
                    .iter()
                    .find(|uses| uses.agent == view.agent.id)
                    .map_or_else(|| Uses { tools: Vec::new() }, |uses| uses.uses.clone());
                assert_eq!(
                    uses.item,
                    kept,
                    "the mock answers the uses of the agent {} of {} from its last checkpoint",
                    view.agent.name.as_str(),
                    sample.name()
                );
            }
            // The mock sums the cost lines of the views into the table; by agent, its rows are the
            // money and the requests of each agent's view that made a request.
            let table: CostTable = get(&mock, "/v1/cost?by=agent");
            let summed: BTreeMap<String, (u64, u64, u64)> = table
                .rows
                .iter()
                .map(|row| {
                    let key = match row.key.as_slice() {
                        [CostKey::Agent { agent }] => agent.to_string(),
                        other => format!("{other:?}"),
                    };
                    let (cost, requests) = (row.amounts.cost, row.amounts.requests);
                    let sums = (cost.money.micros(), cost.unpriced.get(), requests.get());
                    (key, sums)
                })
                .collect();
            let viewed: BTreeMap<String, (u64, u64, u64)> = end
                .views
                .agents
                .iter()
                .filter(|view| view.requests.get() > 0)
                .map(|view| {
                    let (cost, requests) = (view.cost, view.requests);
                    let sums = (cost.money.micros(), cost.unpriced.get(), requests.get());
                    (view.agent.id.to_string(), sums)
                })
                .collect();
            assert_eq!(
                summed,
                viewed,
                "the cost of {} by agent, as the mock sums its cost lines, is the cost and the requests of each agent",
                sample.name()
            );
            // Each id once, at its last change, in the order of the log, page after page: a change
            // is a line that a store takes, as the format says.
            let taken = crate::mock_api::golden::taken(&log.texts);
            let mut last: BTreeMap<String, u32> = BTreeMap::new();
            for ((at, text), _) in values(&log)
                .iter()
                .enumerate()
                .zip(&taken)
                .filter(|(_, taken)| **taken)
            {
                let place = u32::try_from(at + 1).expect("a short log");
                last.insert(text["id"].to_string(), place);
            }
            let expected: BTreeSet<u32> = last.into_values().collect();
            let mut given = Vec::new();
            let mut target = "/v1/events?limit=1000".to_owned();
            loop {
                let page: EventPage = get(&mock, &target);
                given.extend(page.items.iter().map(|item| position(item.cursor())));
                let Some(next) = page.next else { break };
                target = format!("/v1/events?limit=1000&after={}", next.as_str());
            }
            assert!(
                given.iter().copied().eq(expected.iter().copied()),
                "the mock gives each event of {} once, at the last change of its id, the last line of it that a store takes: {} items where the log has {} ids",
                sample.name(),
                given.len(),
                expected.len()
            );
        }
    }

    /// The depth of each agent of the views in the tree of its run, from 1 for an agent that no
    /// agent started.
    fn depths(views: &Views) -> BTreeMap<AgentId, u32> {
        let parents: BTreeMap<AgentId, Option<AgentId>> = views
            .agents
            .iter()
            .map(|view| (view.agent.id, view.agent.parent))
            .collect();
        parents
            .keys()
            .map(|id| {
                let (mut depth, mut at) = (1, *id);
                while let Some(Some(parent)) = parents.get(&at) {
                    depth += 1;
                    at = *parent;
                }
                (*id, depth)
            })
            .collect()
    }

    #[test]
    fn forty_is_a_live_run_of_forty_agents_three_levels_deep() {
        let log = stored(Sample::Forty);
        let views = &end(&log).views;
        assert_eq!(
            views.agents.len(),
            40,
            "forty agents, each a card of the graph"
        );
        assert!(
            run(views, "forty").run.end.is_none(),
            "the run is live: it has no end"
        );
        let depths = depths(views);
        let mut levels: BTreeMap<u32, usize> = BTreeMap::new();
        for depth in depths.values() {
            *levels.entry(*depth).or_default() += 1;
        }
        assert_eq!(
            levels.into_iter().collect::<Vec<_>>(),
            [(1, 1), (2, 7), (3, 32)],
            "a coordinator, five leads and two workers of its own, and 32 workers of the leads"
        );
        // The finished subtree beside the running ones: the lead of the legend and its five
        // workers ended, and so did the workers of the tiles under a lead that runs.
        let ended = |name: &str| agent(views, name).agent.end.is_some();
        let mut finished: Vec<&str> = views
            .agents
            .iter()
            .filter(|view| view.agent.end.is_some())
            .map(|view| view.agent.name.as_str())
            .collect();
        finished.sort_unstable();
        assert_eq!(
            finished,
            [
                "lead-legend",
                "legend-1",
                "legend-2",
                "legend-3",
                "legend-4",
                "legend-5",
                "survey",
                "tile-1",
                "tile-2",
                "tile-3",
                "tile-4",
                "tile-5",
                "tile-6",
                "tile-7",
                "tile-8"
            ],
            "the agents that finished"
        );
        let legend = agent(views, "lead-legend").agent.id;
        assert!(
            views
                .agents
                .iter()
                .filter(|view| view.agent.parent == Some(legend))
                .count()
                == 5
                && ![
                    "coordinator",
                    "lead-tiles",
                    "lead-fonts",
                    "lead-roads",
                    "lead-labels"
                ]
                .into_iter()
                .any(ended),
            "a finished subtree of a lead and five workers beside four leads that run"
        );
        let compactions = |name: &str| -> u64 {
            sessions_of(views, agent(views, name).agent.id)
                .iter()
                .map(|view| view.compactions.get())
                .sum()
        };
        assert_eq!(
            [
                "coordinator",
                "lead-tiles",
                "lead-fonts",
                "lead-roads",
                "lead-labels",
                "lead-legend",
                "review"
            ]
            .map(compactions),
            [2, 1, 1, 1, 1, 1, 1],
            "the compactions of the coordinator, the leads and the reviewer"
        );
    }

    #[test]
    fn the_worker_of_ten_generations_in_forty_is_rotated_for_its_three_causes() {
        use RotationCause::{Account, Cache, Context};

        let log = stored(Sample::Forty);
        let views = &end(&log).views;
        let glyphs = agent(views, "glyphs");
        assert_eq!(
            glyphs.generations, 10,
            "glyphs goes through ten generations"
        );
        assert_eq!(
            depths(views).get(&glyphs.agent.id),
            Some(&3),
            "glyphs is a worker of a lead"
        );
        let sessions = sessions_of(views, glyphs.agent.id);
        let causes: Vec<Option<RotationCause>> =
            sessions.iter().map(|view| view.session.rotation).collect();
        assert_eq!(
            causes,
            [
                None,
                Some(Context),
                Some(Context),
                Some(Cache),
                Some(Context),
                Some(Account),
                Some(Context),
                Some(Cache),
                Some(Context),
                Some(Context)
            ],
            "the cause of each rotation of glyphs"
        );
        for pair in sessions.windows(2) {
            assert!(
                pair[0]
                    .session
                    .end
                    .as_ref()
                    .is_some_and(|end| end.at <= pair[1].session.started_at),
                "g{} of glyphs starts after g{} ended",
                pair[1].session.generation.get(),
                pair[0].session.generation.get()
            );
        }
        assert!(
            sessions[9].session.end.is_none(),
            "the tenth generation of glyphs still runs"
        );
    }

    /// The findings of a log, in its order: the run of each, by its name in the views, the detector
    /// that found it, whom it is about by the name of an agent of the views, `run` for a finding
    /// about the run as a whole and `no tree` for an agent that no view holds, and its time.
    fn findings_of(log: &GoldenLog) -> Vec<(String, String, String, Timestamp)> {
        let views = &end(log).views;
        let name_of_run = |id: &Value| -> String {
            views
                .runs
                .iter()
                .find(|view| Some(view.run.id.to_string().as_str()) == id.as_str())
                .map_or_else(|| format!("{id}"), |view| view.run.name.as_str().to_owned())
        };
        let about = |id: &Value| -> String {
            if id.is_null() {
                return "run".to_owned();
            }
            views
                .agents
                .iter()
                .find(|view| Some(view.agent.id.to_string().as_str()) == id.as_str())
                .map_or_else(
                    || "no tree".to_owned(),
                    |view| view.agent.name.as_str().to_owned(),
                )
        };
        values(log)
            .iter()
            .filter(|text| text["kind"] == "analysis.finding_recorded")
            .map(|text| {
                assert!(
                    text["actor"]["kind"] == "rule"
                        && text["actor"]["project"].is_null()
                        && text["agent"].is_null()
                        && text["version"] == 2,
                    "a finding of a detector of the installation's own, in the run and no deeper, of the second version of its kind: {text}"
                );
                let at: Timestamp = serde_json::from_value(text["at"].clone()).expect("a time");
                (
                    name_of_run(&text["run"]),
                    word(&text["actor"]["rule"]),
                    about(&text["data"]["agent"]),
                    at,
                )
            })
            .collect()
    }

    #[test]
    fn findings_holds_the_findings_of_detectors_in_two_runs_about_an_agent_the_run_and_no_tree() {
        let log = stored(Sample::Findings);
        let views = &end(&log).views;
        let found = findings_of(&log);
        let said: Vec<[&str; 3]> = found
            .iter()
            .map(|(run, detector, about, _)| [run.as_str(), detector.as_str(), about.as_str()])
            .collect();
        assert_eq!(
            said,
            [
                ["harvest-3", "tree-idle", "sorter-3"],
                ["harvest-3", "opening-block", "run"],
                ["harvest-4", "coordinator-share", "sorter-4"],
                ["harvest-4", "retries", "no tree"],
                ["harvest-4", "unpriced", "run"],
            ],
            "two findings in the first run and three in the second: two about an agent of the run, two about the run and one about an agent in no tree"
        );
        // Each pass is at the end of its run, which has ended.
        for (name, detector, _, at) in &found {
            let end = run(views, name).run.end.as_ref();
            assert_eq!(
                end.map(|end| end.at),
                Some(*at),
                "the finding {detector} is at the end of {name}"
            );
        }
        assert!(
            views.runs.len() == 2 && views.agents.len() == 4,
            "two runs of two agents each"
        );
    }

    /// The mock lists the findings newest first, by their time and then by the id of their event,
    /// and narrows them to one run: the three of the second run share their time, so their order
    /// is that of the ids of their events, which is not the order of the log.
    #[test]
    fn the_mock_lists_the_findings_of_findings_newest_first_and_by_run() {
        let log = stored(Sample::Findings);
        let views = &end(&log).views;
        let mock = Mock::start(Sample::Findings.folder(), |_| {})
            .unwrap_or_else(|why| panic!("the mock starts on the log findings: {why}"));
        let listed = |target: &str| -> Vec<String> {
            let page: FindingPage = get(&mock, target);
            page.items
                .iter()
                .map(|item| item.detector.as_str().to_owned())
                .collect()
        };
        assert_eq!(
            listed("/v1/findings?limit=1000"),
            [
                "coordinator-share",
                "unpriced",
                "retries",
                "tree-idle",
                "opening-block"
            ],
            "every finding, newest first"
        );
        for (name, detectors) in [
            ("harvest-3", vec!["tree-idle", "opening-block"]),
            (
                "harvest-4",
                vec!["coordinator-share", "unpriced", "retries"],
            ),
        ] {
            let id = run(views, name).run.id;
            assert_eq!(
                listed(&format!("/v1/findings?limit=1000&run={id}")),
                detectors,
                "the findings of {name}, newest first"
            );
        }
        let by_log: Vec<String> = findings_of(&log)
            .into_iter()
            .filter(|(run, ..)| run == "harvest-4")
            .map(|(_, detector, ..)| detector)
            .collect();
        assert_eq!(
            by_log,
            ["coordinator-share", "retries", "unpriced"],
            "the log holds the second run's findings in another order than the list"
        );
    }

    /// The test holds the minute itself, by the one reading of the real clock that the kit allows,
    /// so that it holds under `cargo test` as under nextest, whose override stops it after the
    /// minute.
    #[test]
    fn twelve_hours_play_within_a_minute() {
        let minute = Deadline::after(std::time::Duration::from_secs(60));
        let log = played(Sample::Ep7);
        assert!(
            !minute.passed(),
            "the play of twelve hours and 25 minutes took more than a minute"
        );
        let start = log
            .views
            .checkpoints
            .iter()
            .map(|checkpoint| checkpoint.at)
            .min()
            .expect("a checkpoint at the start");
        assert!(
            span(between(start, end(&log).at)) == "12h25m" && log.texts.len() > 10_000,
            "the play gives twelve hours and 25 minutes of more than ten thousand events: {} events",
            log.texts.len()
        );
    }
}
