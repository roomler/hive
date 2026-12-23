//! The sanitizer: what keeps the values of secrets out of what a model reads and out of what Hive
//! stores (`docs/concepts/sanitizer.md`).
//!
//! [`mask()`] is the one function that masks a text, whatever the door at which it stands: the
//! daemon, the gate of the store and the keeper of a launched session are to call it, and none has
//! another. It is code, reads no file and no clock, and holds no value: it asks a [`Finder`], behind
//! which the matcher of the vault stands.

pub mod mask;

mod margin;
mod places;
#[cfg(test)]
mod steps;
mod views;

#[cfg(test)]
mod tests;

pub use mask::{Finder, Held, Hit, Masked, Place, Rewritten, Why, mask};
