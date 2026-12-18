//! The second part of setup: the folder of the binary on the user's path. This part holds its
//! two pure functions of text, which write no file:
//!
//! - [`block`]: the marked block that macOS and Linux put at the end of each start file of a
//!   shell, which puts the folder at the front of `PATH` where `PATH` does not hold it already.
//! - [`list`]: the list of folders of Windows' `Path` value, split at `;`, to which the folder is
//!   added at its end where no entry names it.

pub mod block;
pub mod list;
