//! `hive-pty`: a pseudo-terminal that a script drives, the same on the three systems.
//!
//! ```text
//! hive-pty [--columns N] [--rows N] [--cwd DIR] -- <program> [args]
//! ```
//!
//! What it does, how it ends a tree of processes on each system and its exit codes are in the
//! module doc of `hive_testkit::pty`.

fn main() {
    std::process::exit(hive_testkit::pty::binary(std::env::args_os().skip(1), None));
}
