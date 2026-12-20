//! The part of the daemon that holds the sessions Hive launched (block B32, step 6), driven without
//! the hub, over the fake harness of the test kit.
//!
//! - [`tree`]: a stop leaves no process of a session's tree, on the three systems.
//! - [`keeper`]: the keeper keeps the stream whole, a daemon that comes back loses no line of it,
//!   and an end leaves no process of the tree.
//! - [`spawn`]: the daemon's spawn over keepers takes a session up again after the daemon went,
//!   with no line lost, and an end leaves no process of the tree.
//! - [`part`]: the part `launched` and its commands: the daemon is killed while three launched
//!   sessions run, and after its restart all three are attached and none lost a turn; a launch
//!   names the seam that the daemon is not given.

#[path = "launched/tree.rs"]
mod tree;

#[path = "launched/keeper.rs"]
mod keeper;

#[path = "launched/spawn.rs"]
mod spawn;

#[path = "launched/part.rs"]
mod part;
