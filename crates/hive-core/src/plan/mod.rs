//! The plan that a run starts from (`docs/concepts/planner.md`).
//!
//! The planner prepares a plan between the trigger and the first placement: the brief, the shape,
//! the inputs, what the run will need and an estimate. The leaf types here, which a proposed plan
//! carries: the [`Need`]s with their [`NeedKind`], and the [`Estimate`] with its
//! [`EstimateRange`]s.

mod estimate;
mod need;

pub use estimate::{Estimate, EstimateRange, RangeError};
pub use need::{ConnectorName, Need, NeedKind};
