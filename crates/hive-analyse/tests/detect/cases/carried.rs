//! The cases of the detector of what was carried (`detectors/carried.rs`).
//!
//! What a session was given comes through the seam `Facts::given`, which the world of the tests
//! fills from the log as the daemon is to fill it: the reports `session.given`
//! (`detectors::given`). The near miss of the module is the case `carried-near`.

use super::Cases;
use crate::world::Log;

/// One row for each detector of the module.
pub const CASES: &[Cases] = &[Cases {
    detector: "given-unused",
    fires: [Log::Case("carried-unused"), Log::Case("carried-server")],
    silent: Log::Case("carried-near"),
}];
