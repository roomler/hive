//! The program `hive-nodes-check`: the check across the test landscape, `nodes::cli`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let code = hive_testkit::nodes::cli::main(&words);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
