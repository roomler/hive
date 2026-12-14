//! The door `stored`: each text is checked before the ingest appends it.
//!
//! The store takes texts as they are given and checks no secret, so the check of what Hive stores
//! is the ingest's (L9 of the interfaces, and `docs/concepts/sanitizer.md`, the door of what Hive
//! stores and publishes). The sanitizer of block B30 stands at this door and implements [`Door`].
//! Until then the door is [`Open`].

use hive_core::event::Event;

/// What passed the door: the text to append, and the events that the check itself writes, such
/// as a match of the sanitizer, to append right after it in the same batch.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Passed {
    /// The text to append in place of the one given: the same text where nothing matched.
    pub text: String,
    /// What the check writes of itself. It never holds the value that matched.
    pub also: Vec<Event>,
}

/// The check of each text before it is appended. It is code and answers in the time of a hook.
pub trait Door: Send + Sync {
    /// The text to append in place of this one, with what the check writes of itself.
    fn stored(&self, text: String) -> Passed;
}

/// The door before block B30: every text passes as it came.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Open;

impl Door for Open {
    fn stored(&self, text: String) -> Passed {
        Passed {
            text,
            also: Vec::new(),
        }
    }
}
