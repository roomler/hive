//! What the tests of every crate need for the lanes of the night (block B23): the line in which a
//! test says what it measured ([`budget`]), the seeds of a fuzz target, played on every change
//! ([`seeds`]), and for a soak the usage of a process ([`usage`]) and a busy simulated week of
//! hooks ([`week`]).
//!
//! # The rule of folders
//!
//! A lane runs what it finds by its place, so that a block adds a file of its own and no line of
//! the workflow (`tools/nightly/lane.mjs`):
//!
//! - **soak**: every test whose path holds a module named `soak`, or that lies in a test binary
//!   named `soak`. It runs once a night on each system, built for release, one test at a time.
//! - **budgets**: every test of a test target (`tests/`) whose path starts with a module named
//!   `load`, or that lies in a test binary named `load`. It runs five times a night on each system,
//!   built for release, one test at a time, for the seconds that [`budget::seconds`] gives. A
//!   module named `load` under `src/` is no budget: the loader of the registry is one.
//! - **fuzz**: every file `fuzz_<name>.rs` under the tests of a crate that holds
//!   `pub fn fuzz(data: &[u8])`. Its seeds lie beside it in the folder `fuzz_<name>/`, which
//!   [`seeds`] plays on every change, on every system. The lane runs each under libFuzzer on Linux
//!   x86_64 (`tools/nightly/fuzz.mjs`), with the dictionary `fuzz/dict/<crate>-<name>.dict` where
//!   there is one.
//! - **mutants**: every pure core, a file or a function under the source of a crate whose doc names
//!   it so, in the words that `tools/nightly/mutants.mjs` reads. The lane mutates it on Linux
//!   x86_64 and runs the unit tests of its crate against each mutant.
//!
//! A test of a lane is ignored on a change where it is slow, with a reason that begins with
//! `every night:`. It asserts what holds on every machine: every hook answered, no event lost, a
//! memory that stays level over the days of a week. What depends on the machine it measures and
//! prints as a line of [`budget`], and the lane judges that against the trend of the nights. A
//! measure of time is taken with the kit's deadline
//! ([`crate::runner::process::Deadline`]), the one reader of the real clock that a test has, or
//! from outside, by the lane, as the time that the runner gives the whole test.

pub mod budget;
pub mod schema;
pub mod seeds;
pub mod usage;
pub mod week;
