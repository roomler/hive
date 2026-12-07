//! Domain types: ids, entities, events. No I/O.
//!
//! Every type is written as JSON, and a test fixes its text. A field that may be empty is written
//! as `null`, and the same field left out reads as `null` as well. That is the rule for every
//! optional field, so data written before such a field was added stays readable.
//!
//! Reading is strict: a field that a type does not have is refused, in every struct and in every
//! kind of an enum. One kind in one version has exactly one shape, so an unknown field inside a
//! known kind and version is a mistake of the writer. Tolerance for data that a newer program
//! wrote lives in one place, the version of an event's kind: the event envelope keeps what it
//! cannot read. A kind without fields is written as an empty struct variant, `Stopped {}`, because
//! serde reads a unit variant of a tagged enum without refusing an unknown field.
//!
//! The records of the spine (a run, an agent, a session, a turn and a step) are projections: the
//! state of a thing as the events so far leave it. The store hands them to the cockpit, and crates
//! pass them to each other. An event never carries one of them whole. The facts of each kind of
//! event are built from the leaf types (the placement, the trigger, the shape, an end and its
//! cause, the generation, the role, the hosting, the prompter, the kind of a step, the ids and the
//! names), without the fields that the envelope owns, such as the run, the agent, the time and the
//! actor (`docs/concepts/event.md`). So a record may hold its own end and may be filled in later.
//! A changed shape of a record is repaired by building it again from the events, while a changed
//! leaf type needs a new version of every kind of event that carries it. Reading is strict for
//! both.
//!
//! A task, a needs-you item, a plan and a proposal are records in the same way, each built from
//! a leaf that one event carries and a part that a later event fills in, and each module says
//! which of its types is which. Events can come late, twice or out of order, so a record refuses
//! only what no single event may say, and lists in its `contradictions` what its events say
//! against each other. The checks before a decision, such as `Checker::admits`, stay strict: the
//! daemon calls them before it writes the event, and refuses what they refuse.
//!
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.

pub mod account;
pub mod actor;
pub mod body;
mod check;
pub mod clock;
pub mod cost;
pub mod decider;
pub mod event;
pub mod finding;
pub mod handle;
pub mod id;
pub mod name;
pub mod needs;
pub mod place;
pub mod placement;
pub mod plan;
pub mod schema;
#[cfg(test)]
mod seams;
pub mod spine;
#[cfg(any(test, feature = "testing"))]
pub mod strategy;
pub mod task;
pub mod time;
