//! The detectors: rules over the events of one run, which Hive runs when the run ends.
//!
//! A detector reads what the projections of the daemon hold of a run, the norms of its project and
//! the events of the run ([`Facts`]), and gives what it found ([`Found`]), each with the numbers
//! and the events that it rests on. It reads no prompt text, calls no model, reads no clock and
//! does no input or output, so the same log gives the same findings wherever it is read.
//!
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.
//! Each module of a detector gives its detectors as one list, and [`all`] joins the lists, one
//! line for each module.

pub mod carried;
pub mod cost;
pub mod facts;
pub mod given;
pub mod index;
pub mod launch;
pub mod reliability;
pub mod shadow;
pub mod time;

use hive_core::finding::Topic;

pub use facts::Facts;

use crate::findings::Found;

/// A detector: a rule over the events of one run.
///
/// A detector of the installation's own, which ships with Hive, is a value of this crate. Its
/// [`name`](Detector::name) is the name of the rule in the envelope of each of its findings
/// (`Actor::Rule`), with no project.
pub trait Detector: Sync {
    /// Its name, a name of a rule: 1 to 64 of `a` to `z`, `0` to `9`, `-` and `_`.
    fn name(&self) -> &'static str;

    /// What its findings are about.
    fn about(&self) -> Topic;

    /// What it finds in the run that the facts are of. Nothing where it finds nothing, and
    /// nothing where the facts it needs are not there: a detector says nothing it cannot show.
    fn detect(&self, facts: &Facts<'_>) -> Vec<Found>;

    /// One of its findings in words, from the record alone. A detector without words of its own
    /// reads as its name and its numbers.
    fn statement(&self, found: &Found) -> String {
        crate::findings::words::plain(found)
    }
}

/// Every detector of the installation's own, in the order of their names.
pub fn all() -> Vec<&'static dyn Detector> {
    let mut all: Vec<&'static dyn Detector> = Vec::new();
    all.extend_from_slice(cost::ALL);
    all.extend_from_slice(time::ALL);
    all.extend_from_slice(reliability::ALL);
    all.extend_from_slice(carried::ALL);
    all.sort_by_key(|detector| detector.name());
    all
}
