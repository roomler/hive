//! The router's interface: a request in, a placement and its reason out, and the record of a
//! decision at the level it was made.
//!
//! The router is a pure function of the request, its policy and the state it is handed: it reads
//! no clock (the state carries the time), no file and no store, and calls no model. The same input
//! gives the same decision, so that decisions can be compared. The first matching route gives the
//! tier; the constraints then pick the harness, the account, the node and the workspace, and no
//! route overrides a constraint. The reason names what chose each part, and no source where the
//! router did not choose a part. The doc of [`Router`] states every rule, and the suite holds a
//! router to it.
//!
//! - [`request`]: what a placement is asked for.
//! - [`policy`]: the routes, the default tier and harness, and what each tier is on each harness.
//! - [`state`]: what the router knows of harnesses, accounts, nodes, the cache and the budget.
//! - [`decide`]: the router, its decision and its record, and why no placement was found.
//! - `suite`: the tests every router passes, under the feature `suite`, which a crate names under
//!   its `[dev-dependencies]` alone.

pub mod decide;
pub mod policy;
pub mod request;
pub mod state;
#[cfg(any(test, feature = "suite"))]
pub mod suite;

pub use decide::{Decision, NoPlacement, NotPlaced, Router};
pub use policy::{Dial, PathPattern, Policy, Route, When};
pub use request::{For, Request, Retry, TaskKind};
pub use state::{AccountState, Headroom, NodeState, Share, State, Warm};
