//! The part of the daemon that holds the sessions Hive launched (block B32, step 6), driven without
//! the hub, over the fake harness of the test kit.
//!
//! - [`tree`]: a stop leaves no process of a session's tree, on the three systems.

#[path = "launched/tree.rs"]
mod tree;
