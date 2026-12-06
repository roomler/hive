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
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.

pub mod actor;
pub mod clock;
pub mod id;
pub mod name;
pub mod place;
#[cfg(test)]
mod strategy;
pub mod time;
