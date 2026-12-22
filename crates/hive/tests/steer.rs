//! `hive steer` as a person runs it: the binary of this build, against `hive daemon` of this build
//! over a home of the test (`hive_testkit::runner::server::Daemon`), and against a home where no
//! daemon runs.
//!
//! The daemon of this build holds the installation's setting steer off, so it refuses a stop and a
//! pause `422 command_refused` at its door, with a message that names the setting: the command
//! says that refusal and ends with 1. A stop asks once more before it sends anything, and an
//! answer that is not yes sends nothing. Without a daemon, each ends with 3 and asks nothing.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive_testkit::runner::server::{Daemon, Server as _};

/// The most that a test waits for the daemon to serve: a bound far past what a start of a debug
/// build takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// An invented session: the door refuses a command before it reads the path.
const SESSION: &str = "019af463-8f9b-7101-8203-040506070809";

/// `hive steer <words>` in `home`, with `input` on its standard input.
fn steer(home: &Path, words: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hive"))
        .arg("steer")
        .args(words)
        .env(HOME_VAR, home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    let mut stdin = child.stdin.take().expect("the input is piped");
    // A command that ends before it reads closes the pipe, and the write then fails.
    let _ = stdin.write_all(input);
    drop(stdin);
    child.wait_with_output().expect("the binary ends")
}

/// The text of the standard error.
fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn the_daemon_of_this_build_refuses_a_stop_and_a_pause_while_steer_is_off() {
    let mut daemon = Daemon::start_with(WAIT, |home| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .expect("the daemon of the test serves");
    let home = daemon.home().to_path_buf();
    for words in [&["stop", SESSION, "--yes"][..], &["pause", SESSION]] {
        let output = steer(&home, words, b"");
        let said = errors(&output);
        assert_eq!(
            output.status.code(),
            Some(1),
            "hive steer {words:?}: {said}"
        );
        assert!(output.stdout.is_empty(), "{words:?}");
        assert!(
            said.contains("422 command_refused") && said.contains("setting steer"),
            "the refusal names the setting: {said}"
        );
    }
    let output = steer(&home, &["stop", SESSION], b"no\n");
    let said = errors(&output);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("Type yes to stop it"), "{said}");
    assert!(
        !said.contains("command_refused"),
        "an answer that is not yes sends nothing: {said}"
    );
    daemon.stop(WAIT).expect("the daemon stops");
}

#[test]
fn without_a_daemon_each_action_ends_with_three_and_asks_nothing() {
    let home = tempfile_home();
    for words in [&["stop", SESSION][..], &["pause", SESSION]] {
        let output = steer(home.folder(), words, b"yes\n");
        let said = errors(&output);
        assert_eq!(output.status.code(), Some(3), "{words:?}: {said}");
        assert!(!said.contains("Type yes"), "{said}");
    }
}

/// An empty home of the test, removed when it drops.
fn tempfile_home() -> hive_testkit::runner::home::Home {
    hive_testkit::runner::home::Home::new("steer").expect("a home of the test")
}
