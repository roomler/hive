//! `hive`: one program with modes. Each mode arrives with the block that builds it.

use std::process::ExitCode;

fn main() -> ExitCode {
    hive::cli::run(std::env::args_os().skip(1).collect())
}
