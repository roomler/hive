//! The sanitizer: what keeps the values of secrets out of what a model reads and out of what Hive
//! stores (`docs/concepts/sanitizer.md`).
//!
//! [`mask()`] is the one function that masks a text, whatever the door at which it stands: the
//! daemon, the gate of the store and the keeper of a launched session are to call it, and none has
//! another. It is code, reads no file and no clock, and holds no value: it asks a [`Finder`], behind
//! which the matcher of the vault stands, and the [`patterns`] beside it. [`event()`] masks the text of
//! an event with it, which has
//! to read as its kind afterwards, and [`input()`] a line that a harness gave, of which as much as can
//! be read has to be. Whoever writes a handle into a text by itself asks [`handle_between()`] how it
//! stands there.

pub mod denied;
pub mod event;
pub mod input;
pub mod mask;
pub mod patterns;
pub mod rules;

mod ends;
mod images;
mod margin;
mod places;
#[cfg(test)]
mod steps;
mod strings;
mod views;

#[cfg(test)]
mod tests;

pub use denied::Denied;
pub use ends::handle_between;
pub use event::{EventText, MaskedEvent, Stay, event};
pub use input::{Input, Stood, VALUE_LEAST, Withheld, input};
pub use mask::{Finder, Held, Hit, Masked, Place, Rewritten, Why, mask};
pub use patterns::{Patterns, Together};
