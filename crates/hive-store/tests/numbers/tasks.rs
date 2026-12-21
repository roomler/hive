//! The counts of the tasks of each run and each agent, against the golden logs, and the list of the
//! tasks of a recorded session that kept the harness's own list.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use hive_adapter::{Adapter, Cx, Input, Known, Tree as AdapterTree};
use hive_api::contract::views::Progress;
use hive_claude::adapter::ClaudeCode;
use hive_core::clock::{SeededEntropy, SimulatedClock};
use hive_core::event::{Data, Event, Source};
use hive_core::id::{ExternalId, NodeId, RANDOM_BYTES, SessionId};
use hive_core::spine::EndCause;
use hive_core::task::{TaskId, TaskStatus};
use hive_core::time::{Duration, Timestamp};
use hive_store::projections::tasks::{self, Narrowed, Tasks};
use hive_testkit::golden::format::GoldenLog;
use hive_testkit::scrub::BASE_MS;
use serde_json::Value;

use super::world;

/// The name of the folder of a golden log.
fn name_of(folder: &Path) -> String {
    folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The counts of the projection as the API writes them.
fn progress(counted: Option<tasks::Progress>) -> Option<Progress> {
    counted.map(|counted| Progress {
        done: counted.done,
        of: counted.of,
    })
}

/// Every golden log gives, at every checkpoint, the counts of the tasks that its views hold for
/// each run and each agent, from the projection of the events before the checkpoint. Three of the
/// logs hold tasks, so that a count of some tasks is held as well as a count of none.
#[test]
fn every_golden_log_gives_its_counts_of_tasks_at_every_checkpoint() {
    let mut counted = 0;
    for folder in world::folders() {
        let log = GoldenLog::read(&folder).expect("a golden log of the kit reads");
        for checkpoint in &log.views.checkpoints {
            let at = format!("{} after {}", name_of(&folder), checkpoint.after);
            let tasks = world::rebuilt(Tasks::default(), &world::store(&log, checkpoint.after));
            for view in &checkpoint.views.runs {
                assert_eq!(
                    progress(tasks.progress(view.run.id)),
                    view.tasks,
                    "the tasks of the run {} of {at}",
                    view.run.name.as_str()
                );
                counted += usize::from(view.tasks.is_some());
            }
            for view in &checkpoint.views.agents {
                assert_eq!(
                    progress(tasks.progress_of(view.agent.id)),
                    view.tasks,
                    "the tasks of the agent {} of {at}",
                    view.agent.name.as_str()
                );
                counted += usize::from(view.tasks.is_some());
            }
        }
    }
    assert!(counted > 0, "some views of the golden logs hold tasks");
}

/// The hooks of the recorded run of Claude Code 2.1.347 whose agent kept the harness's own list of
/// tasks: it made three tasks, moved them, deleted one, and started a worker that made a task of
/// its own and completed it. The recording is the adapter's fixture (block B12).
fn recorded_task_list() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../hive-claude/fixtures/hooks/release-2.1.347/h3-tasks/hooks.jsonl")
}

/// What Hive holds before each hook of a recording that the person started: no session that Hive
/// launched or ended, and the sessions whose start it took.
#[derive(Default)]
struct Taken {
    started: Mutex<BTreeSet<SessionId>>,
}

impl Known for Taken {
    fn session(&self, _: &ExternalId) -> Option<AdapterTree> {
        None
    }

    fn ended(&self, _: SessionId) -> Option<EndCause> {
        None
    }

    fn started(&self, session: SessionId) -> bool {
        self.started
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&session)
    }
}

/// The events of the recorded hooks, as the adapter of Claude Code gives them one hook after the
/// other on a simulated clock that moves a second before each hook, with what Hive took before
/// each, written as the store takes them.
fn observed_hooks(path: &Path) -> Vec<Event> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|why| panic!("{} does not read: {why}", path.display()));
    let start = Timestamp::from_unix_millis(BASE_MS).expect("the base time of the kit is a time");
    let clock = SimulatedClock::new(start);
    let entropy = SeededEntropy::new(7);
    let node = NodeId::new(start, [7; RANDOM_BYTES]);
    let taken = Taken::default();
    let second = Duration::from_millis(1_000).expect("a second");
    let mut events = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let line: Value = serde_json::from_str(line).expect("a line of the recording is JSON");
        let input = serde_json::to_vec(&line["input"]).expect("an input is JSON");
        clock.advance(second);
        let cx = Cx::new(node, &clock, &entropy, &taken);
        let observed = ClaudeCode::observing()
            .observe(Input::new(&Source::Hook, &input), &cx)
            .unwrap_or_else(|error| panic!("the adapter reads no hook: {error:?}"));
        for event in observed.events {
            if let (Data::SessionStarted(_), Some(session)) = (&event.data, event.session) {
                taken
                    .started
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(session);
            }
            events.push(event);
        }
    }
    events
}

/// A recorded session that kept a task list has each of its tasks listed with the last status that
/// the harness reported of it: the list of the projection of tasks, which the API gives, holds the
/// four tasks of the list of the session and no other, the three of the session's own agent done,
/// done and dropped, and the task of its worker done and the worker's. Each is listed with its
/// record in the run of the session, and the counts of the run and of each agent count them as a
/// card does.
#[test]
fn a_recorded_task_list_lists_each_task_with_the_last_status_it_reported() {
    let events = observed_hooks(&recorded_task_list());
    let texts: Vec<String> = events
        .iter()
        .map(|event| serde_json::to_string(event).expect("an event is written as JSON"))
        .collect();
    let tasks = world::rebuilt(Tasks::default(), &world::stored(&texts));
    let (session, own, run) = events
        .iter()
        .find_map(|event| match event.data {
            Data::SessionStarted(_) => Some((event.session?, event.agent?, event.run?)),
            _ => None,
        })
        .expect("the recording starts its session in a run");
    let worker = events
        .iter()
        .find_map(|event| match event.data {
            Data::AgentStarted(_) => event.agent,
            _ => None,
        })
        .expect("the recording starts a worker");
    assert_ne!(worker, own, "the worker is an agent of its own");
    let listed = tasks.tasks(&Narrowed {
        session: Some(session),
        ..Narrowed::default()
    });
    assert_eq!(
        tasks.tasks(&Narrowed::default()),
        listed,
        "every task of the recording is of the list of its session"
    );
    let seen: BTreeMap<String, _> = listed
        .iter()
        .map(|task| {
            let harness_id = task.harness_id.as_ref().map_or("", ExternalId::as_str);
            let entry = (
                task.id,
                task.owner,
                task.status,
                task.run,
                task.record.is_some(),
            );
            (harness_id.to_owned(), entry)
        })
        .collect();
    assert_eq!(seen.len(), listed.len(), "each task is listed once");
    let task = |id: &str, owner, status| {
        let harness_id = ExternalId::from_reported(id).expect("an id of the harness");
        let entry = (
            TaskId::derived(session, &harness_id),
            Some(owner),
            status,
            Some(run),
            true,
        );
        (id.to_owned(), entry)
    };
    assert_eq!(
        seen,
        BTreeMap::from([
            task("1", own, TaskStatus::Done),
            task("2", own, TaskStatus::Done),
            task("3", own, TaskStatus::Dropped),
            task("4", worker, TaskStatus::Done),
        ]),
        "each task of the recorded list, as the harness last reported it"
    );
    let progress = |done, of| Some(tasks::Progress { done, of });
    assert_eq!(tasks.progress(run), progress(3, 3), "the run's card");
    assert_eq!(tasks.progress_of(own), progress(2, 2), "the agent's card");
    assert_eq!(
        tasks.progress_of(worker),
        progress(1, 1),
        "the worker's card"
    );
}
