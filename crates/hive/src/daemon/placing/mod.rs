//! What the daemon knows for the router's enforcement (`crate::enforce`, `hive_router::enforce`):
//! the budgets that the person set and those that were reached ([`budgets`]), what each place has
//! spent and what is held of it ([`spent`]), the prices that it is weighed by ([`prices`]), the
//! definition files that stand for a piece of work ([`files`]), the projects that hold it ([`line`]), and
//! the types of workers that a
//! session can call ([`types`]).
//!
//! Nothing here decides: the router does, and `crate::enforce` says what becomes of a worker.

pub mod budgets;
pub mod desk;
pub mod files;
pub mod line;
pub mod prices;
pub mod spent;
pub mod types;
pub mod worker;
#[cfg(test)]
mod world;
