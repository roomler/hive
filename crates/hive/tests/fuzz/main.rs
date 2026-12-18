//! The fuzz targets of block B23, one module a target, so that each compiles and plays its seeds
//! on every change (`hive_testkit::nightly::seeds`). The lane `fuzz` of the night builds each file
//! `fuzz_<name>.rs` on its own into a package of libFuzzer (`tools/nightly/fuzz.mjs`), so a target
//! uses only its crate, the dependencies of its crate and std, names no other file, and keeps
//! everything else under `#[cfg(test)]`.
//!
//! - `fuzz_event`: the text of an event, as the store reads it.
//! - `fuzz_definitions`: a definition file in each format, and each kind of file read from it.
//! - `fuzz_mounts`: a table of mount points, as a node of Linux gives it.

mod fuzz_definitions;
mod fuzz_event;
mod fuzz_mounts;
