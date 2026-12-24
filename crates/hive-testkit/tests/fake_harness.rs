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

use hive_testkit::fake::args::{DIALECT, HOME, PROGRAM_VAR, VARIABLES, program, put_beside};
use hive_testkit::fake::install::{Folder, waiting_script};
use hive_testkit::fake::script::{Script, Step, Timed};
use hive_testkit::runner::home::Home;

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

/// What the program in this folder says to these flags, in the environment of the test with none of the
/// variables of the fake harness, and its exit code.
fn says(program: &std::path::Path, flags: &[&str]) -> (String, String, Option<i32>) {
    let mut command = Command::new(program);
    command.args(flags).stdin(Stdio::null());
    for name in VARIABLES {
        command.env_remove(name);
    }
    let output = command.output().expect("the program runs");
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
        output.status.code(),
    )
}

/// A program that a test puts under the name of the harness into a folder of its own reads its variables
/// from the file beside it, and plays the script of any session under the id that its flags name. Without
/// that script such a session ends with 3, and a file that names another variable ends the program with 2.
#[test]
fn a_program_that_another_starts_reads_its_variables_beside_it_and_plays_the_script_of_any_session()
{
    let home = Home::new("fake-beside").expect("a folder");
    let built = env!("CARGO_BIN_EXE_hive-fake-harness");
    let bin = home.folder().join("bin");
    std::fs::create_dir_all(&bin).expect("the folder of the program");
    let program = bin.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
    if std::fs::hard_link(built, &program).is_err() {
        std::fs::copy(built, &program).expect("a copy of the program");
    }
    let folder = Folder::new(home.folder().join("kit"), program.clone()).expect("the harness");
    let installed = folder.installed();
    installed.install(Some("1.0.0")).expect("a version");
    let kit = installed
        .folder()
        .to_str()
        .expect("a path of text")
        .to_owned();

    assert_eq!(
        says(&program, &["--version"]).0,
        "hive-fake\n",
        "it has no folder yet"
    );
    put_beside(&program, &[(HOME, &kit), (DIALECT, "native")]).expect("its variables");
    assert_eq!(says(&program, &["--version"]).0, "hive-fake 1.0.0\n");

    let flags = ["--session-id", "drawn-by-another"];
    assert_eq!(says(&program, &flags).2, Some(3), "it has no script yet");
    let script = Script {
        steps: vec![
            Timed {
                at_ms: 0,
                turn_of: 1,
                step: Step::Start { resumed_from: None },
            },
            Timed {
                at_ms: 0,
                turn_of: 2,
                step: Step::End { exit: 7 },
            },
        ],
        ..waiting_script("any", None)
    };
    installed
        .put_for_any(&script)
        .expect("the script of any session");
    let (stream, errors, code) = says(&program, &flags);
    assert_eq!(code, Some(7), "{errors}");
    assert!(stream.contains("drawn-by-another"), "{stream}");

    // A session whose own script does not read, here a folder of its name, plays no other one.
    std::fs::create_dir(installed.folder().join("scripts").join("own.json")).expect("a folder");
    let (_, errors, code) = says(&program, &["--session-id", "own"]);
    assert_eq!(code, Some(3), "{errors}");

    put_beside(&program, &[("HIVE_HOME", &kit)]).expect("a file");
    let (_, errors, code) = says(&program, &["--version"]);
    assert_eq!(code, Some(2), "{errors}");
    assert!(errors.contains("HIVE_HOME"), "{errors}");
}
