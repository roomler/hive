//! What the daemon knows for the router's enforcement (`crate::enforce`, `hive_router::enforce`):
//! the budgets that the person set by a command and those that were reached ([`budgets`]), those of the
//! accounts file ([`listed`]), what each place has spent and what is held of it ([`spent`]), the sums of
//! that from one ask to the next ([`kept`]), the prices that it is weighed by ([`prices`]), the definition files that stand for a piece of work
//! ([`files`]), by its folder as it came and not as the log shows it ([`came`]), the runs and the projects
//! that hold it ([`runs`], [`line`]), the one way to its routes ([`door`]), and the types of workers that a
//! session can call ([`types`]). Whether Hive counts what is spent on an account that pays by a key says [`uncounted`]. The files are read before the hub takes a hook ([`laid`]). The words of the
//! item that a reached budget raises stand in [`item`], and the command that sets a budget in [`setting`].
//! A worker ([`worker`]) and a launch ([`launch`]) are asked about with all of that.
//!
//! While events of the log are lost, both are the person's to decide ([`lost`]).
//!
//! Nothing here decides: the router does, and `crate::enforce` says what becomes of each.

pub mod accepted;
pub mod budgets;
pub mod came;
pub mod desk;
pub mod door;
pub mod files;
pub mod item;
pub mod kept;
pub mod laid;
pub mod launch;
pub mod learning;
pub mod line;
pub mod listed;
pub mod lost;
pub mod near;
pub mod prices;
pub mod runs;
pub mod setting;
pub mod spent;
pub mod step;
pub mod types;
pub mod uncounted;
pub mod worker;
#[cfg(test)]
pub(super) mod world;
