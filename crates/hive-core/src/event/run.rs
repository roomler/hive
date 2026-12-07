//! The run family: a run started, a run ended.
//!
//! The envelope's run is the run the event is about. The time a run started or ended is the
//! envelope's time, and who started it is the envelope's actor. The goal, the inputs and the
//! estimate are the plan's, which the plan family carries: every run that Hive launches passes the
//! planner, a scheduled run and a run that another run started among them (`docs/concepts/
//! planner.md`). A run that Hive adopted from a session the person started by hand has no plan.

use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::spine::RunOutcome;

/// `run.ended`: a run reached its outcome.
///
/// A run that was closed because nothing happened on it for a set time was closed by nobody, and
/// names no actor. A run that was stopped names who stopped it, such as a person, or a rule for a
/// budget that ran out; any of the four kinds of actor may stop a run. The other outcomes name an
/// actor where one decided it.
///
/// The kind has no key. Hive writes the end of a run that it launched. The end of a run that Hive
/// made up around a session started by hand follows what a harness's source reported, and one
/// source writes it for its occurrence: the one that the adapter of the harness names.
///
/// The end is what the record says now. No event takes it back on its own: a run's end is taken
/// back when a session of one of its agents goes on, by `session.resumed` or by a later
/// generation, whatever the outcome was. Serialised as `{"outcome":"met"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ended {
    /// What became of the run's goal, or that the run was closed without a word on it.
    pub outcome: RunOutcome,
}

impl Kind for Ended {
    const NAME: &'static str = "run.ended";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Run);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        match (self.outcome, &event.actor) {
            (RunOutcome::Closed, Some(_)) => Err(EventError::Actor),
            (RunOutcome::Stopped, None) => Err(EventError::NoActor),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, PERSON, read, round_trip, text};

    #[test]
    fn a_run_ended_is_written_with_its_outcome() {
        for outcome in ["met", "given_up", "failed", "closed"] {
            let data = format!(r#"{{"outcome":"{outcome}"}}"#);
            round_trip(&text(EVENT, "run.ended", &data, "null", Depth::Run));
        }
    }

    #[test]
    fn a_run_that_closed_was_closed_by_nobody_and_one_stopped_names_who() {
        let ended = |outcome: &str, actor| {
            let data = format!(r#"{{"outcome":"{outcome}"}}"#);
            read(&text(EVENT, "run.ended", &data, actor, Depth::Run)).map(|_| ())
        };
        assert_eq!(ended("stopped", PERSON), Ok(()));
        assert_eq!(ended("stopped", "null"), Err(EventError::NoActor));
        assert_eq!(ended("closed", "null"), Ok(()));
        assert_eq!(ended("closed", PERSON), Err(EventError::Actor));
    }
}
