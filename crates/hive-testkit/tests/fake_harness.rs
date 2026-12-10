//! The program of the fake harness as cargo builds it for the tests of this crate.
//!
//! This file is also why cargo builds it then: cargo builds the programs of a crate with its
//! tests only where the crate has a test of this kind. The tests of the library start the
//! program, and `hive_testkit::fake::args::program` finds this build beside them, so that none of
//! them builds the program while the build that runs them holds its target folder.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use hive_testkit::fake::args::{PROGRAM_VAR, VARIABLES, program};

/// How long the test waits for the program to answer. It bounds the wait and sets no pace.
const WAIT: Duration = Duration::from_secs(60);

/// The program that cargo builds for the tests answers its version, the name alone where no
/// harness is installed, and it is the program that a test finds where no variable names
/// another.
#[test]
fn the_program_that_cargo_builds_answers_its_version_and_is_found() {
    let built = env!("CARGO_BIN_EXE_hive-fake-harness");
    let mut command = Command::new(built);
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for name in VARIABLES {
        command.env_remove(name);
    }
    let mut child = command
        .spawn()
        .unwrap_or_else(|error| panic!("the program {built} did not start: {error}"));
    let stdout = child.stdout.take();
    let (sender, printed) = mpsc::channel();
    thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stdout) = stdout {
            let _ = stdout.read_to_string(&mut text);
        }
        let _ = sender.send(text);
    });
    let Ok(text) = printed.recv_timeout(WAIT) else {
        let _ = child.kill();
        let _ = child.wait();
        panic!("the program {built} did not end its output within {WAIT:?}");
    };
    let status = child
        .wait()
        .unwrap_or_else(|error| panic!("the end of the program {built} was not seen: {error}"));
    assert_eq!(
        (text.as_str(), status.code()),
        ("hive-fake\n", Some(0)),
        "the program that cargo builds did not answer its version: look at session in crates/hive-testkit/src/fake/program.rs"
    );
    if std::env::var_os(PROGRAM_VAR).is_none() {
        let found = program().unwrap_or_else(|error| panic!("no program was found: {}", error.0));
        assert_eq!(
            std::fs::canonicalize(&found).ok(),
            std::fs::canonicalize(built).ok(),
            "the program that a test finds, {}, is not the one that cargo built: look at find in crates/hive-testkit/src/fake/args.rs",
            found.display()
        );
    }
}
