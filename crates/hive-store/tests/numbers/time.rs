//! Time and what each agent used, against the golden logs.

use std::path::Path;

use hive_api::contract::views::{AgentTime, ToolUse, Uses};
use hive_core::cost::Count;
use hive_core::id::AgentId;
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::cost::spine::Spine;
use hive_store::projections::time::Time;
use hive_store::projections::time::split::Split;
use hive_store::projections::time::uses::ToolUsed;
use hive_store::projections::tree::Tree;
use hive_testkit::golden::format::{AgentUses, GoldenLog};

use super::world;

/// The name of the folder of a golden log.
fn name_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A count of a golden log, which lies within the bounds of the API.
fn count(number: u64) -> Count {
    Count::new(number).expect("the counts of a golden log lie within the bounds of the API")
}

/// An agent's time as the projection gives it. A source that sees the calls of tools watched every
/// agent of the golden logs, so the tool time of each is known.
fn split_of(time: &AgentTime) -> Split {
    Split {
        total: time.total,
        model: time.model,
        tools: time.tools,
        tools_unknown: false,
        waiting: time.waiting,
    }
}

/// What an agent used of a tool as the API writes it.
fn tool_use(used: ToolUsed) -> ToolUse {
    ToolUse {
        tool: used.tool,
        class: used.class,
        calls: count(used.calls),
        failures: count(used.failures),
        time: used.time,
    }
}

/// The uses of each agent of a list as the views give them: an agent that called no tool has no
/// entry.
fn uses_of(time: &Time, spine: &Spine<'_>, agents: &[AgentId], at: Timestamp) -> Vec<AgentUses> {
    agents
        .iter()
        .filter_map(|agent| {
            let tools: Vec<ToolUse> = time
                .uses(spine, *agent, at)
                .into_iter()
                .map(tool_use)
                .collect();
            (!tools.is_empty()).then_some(AgentUses {
                agent: *agent,
                uses: Uses { tools },
            })
        })
        .collect()
}

/// The tree and the time of the first `after` events of a log.
fn tree_and_time(log: &GoldenLog, after: u32) -> (Tree, Time) {
    let store = world::store(log, after);
    (
        world::rebuilt(Tree::default(), &store),
        world::rebuilt(Time::default(), &store),
    )
}

/// The replay layer: at every checkpoint, each agent's total, model, tools and waiting, each run's
/// duration and agent time, and each agent's uses are those of the views, the checkpoints after
/// an end written early among them (the note of B06).
#[test]
fn every_golden_log_gives_its_times_and_uses_at_every_checkpoint() {
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        for checkpoint in &log.views.checkpoints {
            let at = format!("{} after {}", name_of(&folder), checkpoint.after);
            let (tree, time) = tree_and_time(&log, checkpoint.after);
            let spine = Spine::of(&tree);
            let views = &checkpoint.views;
            for view in &views.agents {
                assert_eq!(
                    time.agent(&spine, view.agent.id, checkpoint.at),
                    Some(split_of(&view.time)),
                    "the time of the agent {} of {at}",
                    view.agent.name.as_str()
                );
                let calls: u64 = views
                    .uses
                    .iter()
                    .filter(|uses| uses.agent == view.agent.id)
                    .flat_map(|uses| &uses.uses.tools)
                    .map(|tool| tool.calls.get())
                    .sum();
                assert_eq!(
                    time.calls(&spine, view.agent.id),
                    calls,
                    "the tool calls of the agent {} of {at}",
                    view.agent.name.as_str()
                );
            }
            for view in &views.runs {
                let run = time
                    .run(&spine, view.run.id, checkpoint.at)
                    .map(|run| (run.duration, run.agent_time));
                assert_eq!(
                    run,
                    Some((view.duration, view.agent_time)),
                    "the duration and the agent time of the run {} of {at}",
                    view.run.name.as_str()
                );
            }
            let agents: Vec<AgentId> = views.agents.iter().map(|view| view.agent.id).collect();
            assert_eq!(
                uses_of(&time, &spine, &agents, checkpoint.at),
                views.uses,
                "the uses of the agents of {at}"
            );
        }
    }
}

/// A duration as the run page writes it: whole minutes as `47m` or `2h31m`, and milliseconds
/// where it is no whole minute.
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

/// The time of `developer-2` of `export-214` and the tool calls of its developers, as the run page
/// gives them.
#[test]
fn export_214_gives_the_time_and_the_calls_of_its_developers() {
    let folder = world::folders()
        .into_iter()
        .find(|folder| name_of(folder) == "export-214")
        .expect("the kit holds the golden log export-214");
    let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
    let end = log
        .views
        .checkpoints
        .iter()
        .max_by_key(|checkpoint| checkpoint.after)
        .expect("a log has a checkpoint");
    let (tree, time) = tree_and_time(&log, end.after);
    let spine = Spine::of(&tree);
    let agent = |name: &str| -> AgentId {
        spine
            .runs()
            .into_iter()
            .flat_map(|run| spine.agents_of(run.id))
            .find(|agent| agent.name.as_str() == name)
            .map(|agent| agent.id)
            .unwrap_or_else(|| panic!("export-214 has an agent named {name}"))
    };
    let split = |name: &str| {
        let id = agent(name);
        let split = time
            .agent(&spine, id, end.at)
            .expect("the agent's run started");
        format!(
            "{name} · g{} · {}: model {} · tools {} · waiting {}",
            spine.sessions_of(id).len(),
            span(split.total),
            span(split.model),
            span(split.tools),
            span(split.waiting)
        )
    };
    let tools = |name: &str| {
        let used = time.uses(&spine, agent(name), end.at);
        let calls: u64 = used.iter().map(|tool| tool.calls).sum();
        let failed: u64 = used.iter().map(|tool| tool.failures).sum();
        format!("{name}: {calls} tool calls, {failed} failed")
    };
    // `hive tree export-214 --uses developer-2` (docs/concepts/run.md). The page counts the calls
    // of each developer by class, and the native adapter of the log knows no class of a tool, so
    // the log keeps their totals: 61 writes and 40 executions of developer-1, and 153 reads, 48
    // writes and 37 executions of developer-2, of which 3 failed.
    assert_eq!(
        [
            split("developer-2"),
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
}
