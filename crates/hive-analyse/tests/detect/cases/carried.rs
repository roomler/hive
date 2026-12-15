//! The cases of the detector of what was carried (`detectors/carried.rs`).
//!
//! The table has no row. What a session was given has no kind yet, so the seam `Facts::given` is
//! empty on every log, and `given-unused` stays silent on all of them, as its doc says. A double of
//! the seam holds it to what it finds: `detectors::carried::tests` of the crate.

use super::Cases;

/// One row for each detector of the module whose facts a log can hold: none yet.
pub const CASES: &[Cases] = &[];
