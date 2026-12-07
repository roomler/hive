//! Events: the envelope that every event shares, and the kinds of event in their families.
//!
//! This part holds what names an event and its kind: the id of an event, made by Hive or derived
//! from what identifies a reported occurrence, the stored name of a kind and its version.

use core::fmt;

mod id;
mod kind;

pub use id::{EventId, EventKey};
pub use kind::{KindName, Version};

/// A rule of an event that its fields break.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EventError {
    /// A text that is not the stored name of a kind.
    KindName,
    /// A version of 0. The first version is 1.
    VersionZero,
}

impl fmt::Display for EventError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KindName => f.write_str("a kind is named family.kind, in a-z, 0-9 and _"),
            Self::VersionZero => f.write_str("a version is 1 or more"),
        }
    }
}

impl std::error::Error for EventError {}
