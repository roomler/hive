//! The program `hive-fake-carrier`: the fake carrier of `nodes::carrier::fake`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let code = hive_testkit::nodes::carrier::fake::main(&words);
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
