//! The conversation of a session, read live (block B69): what both surfaces of the terminal share,
//! the view of `hive tui` and the command `hive transcript`.
//!
//! - [`pages`]: the pages of a conversation, joined to one piece of it.
//! - [`stream`]: the frames of the live stream of a conversation, for the reader of a connection.
//! - [`view`]: the view of `hive tui`, and [`hand`]: what goes between it and the threads that read
//!   for it.
//! - [`field`]: the place under the view for the field of another block, in which the person writes.
//! - [`fields`]: what a tool was given, as its fields.
//! - [`running`]: the tool that runs in a session, from the event log.
//! - [`words`]: what Hive says of an item, in words that hold nothing of the conversation, and the
//!   text of the item apart from them.

pub mod field;
pub mod fields;
pub mod hand;
pub mod pages;
pub mod running;
pub mod stream;
pub mod view;
pub mod words;
