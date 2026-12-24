//! The empty runs of a golden log (`RunsQuery::empty` of the contract), read from its views and
//! its events, and the pages of the lists that leave out what belongs to them.

use std::collections::{BTreeMap, BTreeSet};

use hive_api::contract::error::Problem;
use hive_api::contract::query::Paging;
use hive_api::contract::views::SiftedPage;
use hive_core::cost::{Count, Money};
use hive_core::event::{Data, Event};
use hive_core::id::{ProjectId, RunId, SessionId};

use super::{Place, Shared, standing};
use crate::mock_api::golden::{Checkpoint, Views};

/// The empty runs of the first `after` texts of a log, whose views are `views`: each run that Hive
/// opened around a session started by hand and that is quiet, every session of it ended, with one
/// agent, no request and no task, of which no event says more than that it, its agent and its
/// sessions started and ended. Of the texts of an id the one that a store holds stands, as for the
/// findings.
pub(crate) fn empty_runs(
    texts: &[String],
    taken: &[bool],
    after: u32,
    views: &Views,
) -> BTreeSet<RunId> {
    let of: BTreeMap<SessionId, RunId> = (views.sessions.iter())
        .map(|view| (view.session.id, view.run))
        .collect();
    let mut empty: BTreeSet<RunId> = (views.runs.iter())
        .filter(|view| {
            view.quiet_since.is_some()
                && view.agents == 1
                && view.requests == Count::ZERO
                && view.tasks.is_none()
        })
        .map(|view| view.run.id)
        .collect();
    for event in standing(texts, taken, after) {
        if !only_says_that_it_ran(&event) {
            let shown = event.session.and_then(|session| of.get(&session).copied());
            for run in event.run.into_iter().chain(shown) {
                empty.remove(&run);
            }
        }
    }
    empty
}

/// Whether an event says no more of a run than that it, its agent or its session started, was seen
/// or ended, or that a reading of its status stated no cost and no context.
fn only_says_that_it_ran(event: &Event) -> bool {
    matches!(
        &event.data,
        Data::RunStarted(_)
            | Data::RunEnded(_)
            | Data::AgentStarted(_)
            | Data::AgentFinished(_)
            | Data::SessionStarted(_)
            | Data::SessionMet(_)
            | Data::SessionReported(_)
            | Data::SessionEnded(_)
            | Data::WorkspaceRecorded(_)
    ) || matches!(&event.data, Data::SessionStatusRead(read)
        if read.harness_cost.is_none_or(|cost| cost == Money::ZERO)
            && read.context.is_none_or(|context| context == Count::ZERO))
}

impl Shared {
    /// The empty runs of the log at a checkpoint.
    pub(super) fn empty_runs(&self, checkpoint: &Checkpoint) -> BTreeSet<RunId> {
        let (texts, views) = (&self.log.texts, &checkpoint.views);
        empty_runs(texts, &self.taken, checkpoint.after, views)
    }

    /// One page of a list that sifts, of `items` with the run of each: those of the empty runs, or
    /// the others, as `empty` wants them, or all. Where it leaves the empty ones out, the page says
    /// how many stand after the place where it starts and before the one where the next does.
    #[expect(clippy::too_many_arguments, reason = "the parts of one page")]
    pub(super) fn sifted<T>(
        &self,
        checkpoint: &Checkpoint,
        set: Option<BTreeSet<ProjectId>>,
        items: Vec<T>,
        empty: Option<bool>,
        paging: &Paging,
        run: impl Fn(&T) -> RunId,
        place: impl Fn(&T) -> Place,
    ) -> Result<SiftedPage<T>, Problem> {
        let runs = self.empty_runs(checkpoint);
        let is_empty = |item: &T| runs.contains(&run(item));
        let left: Vec<Place> = (items.iter())
            .filter(|item| is_empty(item))
            .map(&place)
            .collect();
        let kept = (items.into_iter())
            .filter(|item| empty.is_none_or(|empty| empty == is_empty(item)))
            .collect();
        let page = self.page(checkpoint, set, kept, paging, place)?;
        let left_out = (empty == Some(false)).then(|| {
            let named = |token: Option<&str>, newest| token.and_then(|t| Place::read(t, newest));
            let passed = left.iter().filter(|place| {
                let from = named(paging.next.as_ref().map(|t| t.as_str()), place.newest_first);
                let until = named(page.next.as_ref().map(|t| t.as_str()), place.newest_first);
                from.is_none_or(|from| place.after(&from))
                    && until.is_none_or(|until| !place.after(&until))
            });
            u64::try_from(passed.count())
                .ok()
                .and_then(|n| Count::new(n).ok())
                .unwrap_or(Count::ZERO)
        });
        Ok(SiftedPage::of(page, left_out))
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::ReadEvent;
    use serde_json::json;

    use super::*;
    use crate::mock_api::golden::{GoldenLog, taken};

    /// No run of the seed is one that Hive opened around a session started by hand. A run that is
    /// quiet as such a run is, with one agent and no request, is empty while its events say no
    /// more than that it ran, and none of the rest is.
    #[test]
    fn a_quiet_run_of_which_no_event_says_more_than_that_it_ran_is_empty() {
        let seed =
            GoldenLog::read(&crate::mock_api::seed::folder()).unwrap_or_else(|why| panic!("{why}"));
        let last = seed.views.checkpoints.last().expect("a checkpoint");
        let taken = taken(&seed.texts);
        let of = |texts: &[String], taken: &[bool], views: &Views| {
            empty_runs(texts, taken, u32::MAX, views)
        };
        assert_eq!(of(&seed.texts, &taken, &last.views), BTreeSet::new());
        let mut views = last.views.clone();
        for view in &mut views.runs {
            view.quiet_since = Some(last.at);
            view.agents = 1;
            view.requests = Count::ZERO;
        }
        let empty = of(&seed.texts, &taken, &views);
        let names = |runs: &BTreeSet<RunId>| -> Vec<&str> {
            let of_them = views.runs.iter().filter(|view| runs.contains(&view.run.id));
            of_them.map(|view| view.run.name.as_str()).collect()
        };
        assert_eq!(
            names(&empty),
            ["teaser-1"],
            "of the runs of the seed the one whose sessions did nothing"
        );
        let view = (views.runs.iter())
            .find(|view| view.run.name.as_str() == "teaser-1")
            .expect("the run");
        let mut turn: serde_json::Value = (seed.texts.iter())
            .filter_map(|text| serde_json::from_str(text).ok())
            .find(|event: &serde_json::Value| event["kind"] == "turn.started")
            .expect("a turn of the seed");
        turn["id"] = json!("01b8fb63-5000-7001-8000-000000000001");
        turn["run"] = json!(view.run.id);
        let mut taken = taken;
        taken.push(true);
        let with = |kind: &str, source: &str, turn_too: bool, data: serde_json::Value| {
            let mut event = turn.clone();
            event["kind"] = json!(kind);
            event["source"] = json!(source);
            event["version"] = json!(1);
            event["data"] = data;
            if !turn_too {
                event["turn"] = serde_json::Value::Null;
            }
            let text = event.to_string();
            let read: ReadEvent = text.parse().expect("an event");
            assert!(matches!(read, ReadEvent::Read(_)), "it reads: {text}");
            let mut texts = seed.texts.clone();
            texts.push(text);
            names(&of(&texts, &taken, &views)) == ["teaser-1"]
        };
        let shown = "the run is no empty one: only_says_that_it_ran";
        assert!(
            !with("turn.started", "hook", true, turn["data"].clone()),
            "a turn, {shown}"
        );
        let decided = json!({"harness_id": "c1", "tool": "Bash", "verdict": "allow"});
        assert!(
            !with("permission.decided", "telemetry", true, decided),
            "a decision, {shown}"
        );
        let failed = json!({"harness_id": "r1", "error": "overloaded_error"});
        assert!(
            !with("model_request.failed", "telemetry", true, failed),
            "a failed request, {shown}"
        );
        for (cost, context, empty) in [
            (None, None, true),
            (Some(0), Some(0), true),
            (Some(1), None, false),
            (None, Some(1), false),
        ] {
            let read = json!({"harness_version": null, "model": null, "effort": null, "harness_cost": cost, "context": context, "context_window": 200_000, "limits": [], "cache": null, "profile": null});
            assert_eq!(
                with("session.status_read", "status_line", false, read),
                empty,
                "a reading of the cost {cost:?} and the context {context:?}"
            );
        }
    }
}
