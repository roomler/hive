//! Terminal UI: the first screen of the cockpit, in a terminal beside the editor (`hive tui`).
//!
//! The crate does no input or output of its own but the terminal's ([`term`]). The binary
//! (`crates/hive/src/cli/tui`) asks the API, reads the live stream and reads the keys, each on a
//! thread of its own, and hands what came to [`cockpit::Cockpit`], which says what to do next. So
//! everything the person sees is made from the answers of the API by pure code ([`load`],
//! [`page`], [`draw`]), which a test drives without a socket, a terminal or the real clock.
//!
//! The modules `actions` and `launch` are folders that `plan/owners.toml` gives to blocks B38 and
//! B50. Their lines stay. Such a block reaches the cockpit through [`EXTENSIONS`].

pub mod actions;
pub mod cockpit;
pub mod converse;
pub mod draw;
pub mod extend;
pub mod launch;
pub mod live;
pub mod load;
pub mod narrow;
pub mod page;
pub mod term;
pub mod transcript;
pub mod view;

/// The parts of other blocks that the cockpit asks for keys and panels ([`extend::Extension`]),
/// in the order they are asked. Each block adds its own line, as `&crate::actions::Steer,` (B38)
/// or `&crate::launch::Launch,` (B50), and changes no other.
pub static EXTENSIONS: &[&dyn extend::Extension] = &[
    // One line for each block, below this one.
    &crate::actions::Steer,
];
