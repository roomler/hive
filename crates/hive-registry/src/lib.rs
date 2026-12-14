//! Definition files: loading, the project tree, versions, checks.
//!
//! A definition is a file the person reviews: a project, the rules of the router, a role, the
//! price table, and the kinds that later blocks add. This crate finds the files, reads them in
//! their format (decision D4: TOML for configuration, YAML for swarms and workflows, Markdown with
//! front matter for roles), makes a definition of each, versions each by its content, watches
//! the files for a change, and checks them, for the daemon and for `hive check` alike. It is below
//! the router and the orchestrator, and depends on no crate of Hive but `hive-core`.
//!
//! The files come from roots ([`file::Root`]): the home, `~/.hive/`, for what is the
//! installation's own; the `.hive/` folder of a repository; and the folder of a project that the
//! person keeps in the home, `~/.hive/projects/<path>/`, which holds what a `.hive/` folder holds.
//! A kind ([`kind::Kind`]) names the files it reads below a root, the type that serde reads them
//! into, which is also its JSON Schema for editors, and its checks. Loading every root gives a
//! [`registry::Snapshot`]: immutable, shared, and kept whole by a run that started on it, so that
//! a file that changes while the run is in progress leaves the run on the versions it started
//! with.
//!
//! The registry reads files and writes none. A definition changes only when the person changes
//! its file (`docs/architecture.md`, what Hive never does).
//!
//! The modules `tree` and the folders under `kinds` that `plan/owners.toml` gives to other blocks
//! are theirs. Their lines stay.

pub mod check;
pub mod file;
pub mod format;
pub mod kind;
pub mod kinds;
pub mod place;
pub mod problem;
pub mod registry;
pub mod schema;
pub mod sketch;
pub mod tree;
pub mod value;
pub mod version;
