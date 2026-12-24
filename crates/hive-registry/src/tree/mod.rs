//! The project tree: what a project takes from the projects above it, and where a seal stops it
//! (`docs/concepts/project.md`, The project tree).
//!
//! [`crate::kinds::project`] reads the project files and finds the parent of each project. This
//! module says what follows from the tree for one of them:
//!
//! - [`line`](mod@line): the project and the projects above it, each with every loaded file that
//!   declares it, and whether the home keeps it;
//! - [`seal`]: which handles and landscapes the work of a project may use, where the nearest seal
//!   stands, and the projects whose content it may find;
//! - [`settings`]: every value that holds for a project, each with the file and the line it comes from;
//! - [`wider`]: the values of the project files that are wider than a project above allows.
//!
//! Everything here is a function of a snapshot, which never changes, and asks nothing of the file
//! system. A caller that places work or hands out a value asks with the snapshot in which the
//! checkouts of that work are loaded.

pub mod line;
pub mod seal;
pub mod settings;
pub mod wider;

#[cfg(test)]
mod tests;
