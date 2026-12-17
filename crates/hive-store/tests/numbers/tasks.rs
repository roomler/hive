//! The counts of the tasks of each run and each agent, against the golden logs.

use std::path::Path;

use hive_api::contract::views::Progress;
use hive_store::projections::tasks::{self, Tasks};
use hive_testkit::golden::format::GoldenLog;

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
