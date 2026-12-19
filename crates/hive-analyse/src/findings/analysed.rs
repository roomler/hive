//! The projection of the runs that the analyser has run on: each `template.ran` of the analyser at
//! the end of a run. The daemon follows it beside its other projections, and [`super::pass::due`]
//! reads it, so a pass that was written is never run again, after a restart as well.
//!
//! It folds with the group of its runs (`hive_store::log::fold`): it is a [`Parted`] projection,
//! which forgets the runs of a group that folds and holds a run while it marks it, so the daemon's
//! memory of the runs analysed grows with the groups that stand and not with the log. A group that
//! comes back brings its markers back with it, since a marker stands at its run.

use std::collections::BTreeSet;

use hive_core::event::template::{Position, Ran};
use hive_core::event::{Data, ReadEvent};
use hive_core::id::RunId;
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::fold::{Group, Key, Parted};

use super::write::{ANALYSER, AT_THE_END};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &["template.ran"];

/// The runs that the analyser has run on.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Analysed {
    /// Each run with a marker.
    runs: BTreeSet<RunId>,
}

impl Analysed {
    /// Whether the analyser has run on a run.
    pub fn has(&self, run: RunId) -> bool {
        self.runs.contains(&run)
    }

    /// How many runs it marks.
    pub fn len(&self) -> usize {
        self.runs.len()
    }

    /// Whether it marks no run.
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }
}

impl Projection for Analysed {
    fn name(&self) -> &'static str {
        "analysed"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    /// A read `template.ran` of the analyser at the end of a run marks the run of its envelope.
    /// A run stays marked: the analyser writes each marker once and never takes one back.
    fn apply(&mut self, event: &Stored) {
        if let ReadEvent::Read(event) = &event.event
            && let Some(run) = event.run
            && marks(&event.data)
        {
            self.runs.insert(run);
        }
    }

    fn reset(&mut self) {
        self.runs.clear();
    }
}

/// The runs analysed part their markers by the group of their run. They name no group.
impl Parted for Analysed {
    /// Forgets the markers of the runs of the group.
    fn forget(&mut self, group: &Group) {
        for run in &group.runs {
            self.runs.remove(run);
        }
    }

    /// Whether it marks the run. It holds no agent, no session and no harness id.
    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Run(run) if self.runs.contains(run))
    }
}

/// Whether the data of an event is the marker of the analyser: `template.ran` of [`ANALYSER`] at
/// the point [`AT_THE_END`].
pub fn marks(data: &Data) -> bool {
    matches!(
        data,
        Data::TemplateRan(Ran {
            template,
            at: Position::Point { point },
            ..
        }) if template.as_str() == ANALYSER && point.as_str() == AT_THE_END
    )
}

#[cfg(test)]
mod tests;
