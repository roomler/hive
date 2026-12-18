//! `hive doctor`: what is wrong with this install, each finding with what to do about it.
//!
//! Not built yet. The command comes with the module `command`, which puts its line into
//! `cli::COMMANDS` and sets its row in the table of the architecture.
//!
//! ```text
//! hive doctor [--json] [--config-dir <folder>]... [--only <check>]...
//! ```
//!
//! The doctor reads and asks: it writes no file of its own, no key of the registry and no entry,
//! and it starts no daemon. Only the roundtrip leaves a trace, as any hook does: the daemon adds
//! the probe to its record of the hooks that it took, and where it answers late the shim keeps the
//! probe in the spool, as it keeps any hook that the daemon did not answer within its wait. The
//! quick check of the database makes the files of a read of SQLite beside it where none are there,
//! and removes them, so it changes nothing on the whole.
//!
//! The doctor runs the checks of [`checks`] in their order, each giving one [`report::Check`]:
//! its state, `pass`, `warn`, `fail` or `skip`, what it says it found, and for each finding that
//! is not `pass` what the person does about it. It ends with 0 where no check fails and with 1
//! where one does. A `warn` is a finding that leaves Hive working: a report is green where no
//! check fails.
//!
//! Everything that a check learns of the machine comes through [`machine::Machine`]: the
//! environment, the user's folder, this program, the children that it starts, the clock and the
//! registry. The program's own is [`machine::Real`]; a test gives one with the faults that it
//! seeds, and reads and writes real files in a folder of its own.
//!
//! `--json` prints the report in the format of [`report::FORMAT`], which the selftest of block
//! B25 reads on each node, with `--config-dir` naming the profile of the harness that its setup
//! wrote. The text form is for the person and may change.
//!
//! The modules named below are folders that `plan/owners.toml` gives to blocks. Their lines stay.
//! The module `leftover` is block B39's, whose check takes its line in the table of [`checks`].

pub mod leftover;

pub mod checks;
pub mod machine;
pub mod report;

#[cfg(test)]
mod testing;
