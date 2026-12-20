//! `hive secrets` as a person runs it: the binary of this build, against `hive daemon` of this
//! build over a home of the test (`hive_testkit::runner::server::Daemon`).
//!
//! The daemon of this build names no part of the vault yet (`crate::vault::serve`), so it answers
//! every route of `secrets` `501 not_built`. These tests hold what the command does then, and
//! what it does without the daemon: wrong words end with 2 and the usage before anything is
//! asked, a change ends with 1 before any value is read and leaves the vault as it was, the list
//! reads the book of the home, and the helper outside a session that Hive started has no token.
//! Nothing that any command prints, and no file of the home, holds a planted value.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use hive_testkit::canary::Canary;
use hive_testkit::runner::server::{Daemon, Server as _};

/// The most that a test waits for the daemon to serve: a bound far past what a start of a debug
/// build takes, which only a failure reaches.
const WAIT: Duration = Duration::from_secs(90);

/// The binary under test.
fn hive() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
    command.env_remove("HIVE_VAULT_GRANT");
    command
}

/// `hive secrets <words>` in `home`, with `input` on its standard input.
fn secrets(home: &Path, words: &[&str], input: &[u8]) -> Output {
    let mut child = hive()
        .arg("secrets")
        .args(words)
        .env("HIVE_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    let mut stdin = child.stdin.take().expect("the input is piped");
    // A command that ends before it reads closes the pipe, and the write then fails: that is what
    // the tests hold.
    let _ = stdin.write_all(input);
    drop(stdin);
    child.wait_with_output().expect("the binary ends")
}

/// The text of the standard error.
fn errors(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_change_ends_before_any_value_is_read_where_the_daemon_does_not_serve_secrets() {
    let canary = Canary::new(29, 2);
    let mut daemon = Daemon::start(Path::new(env!("CARGO_BIN_EXE_hive")), WAIT)
        .expect("the daemon of the test serves");
    let home = daemon.home().to_path_buf();
    let home = home.as_path();
    let mut said = Vec::new();
    for words in [
        &["add", "vault:acme/early", "--everywhere"][..],
        &["rotated", "vault:acme/early"][..],
        &["scope", "vault:acme/early", "--everywhere"][..],
        &["remove", "vault:acme/early"][..],
    ] {
        let output = secrets(home, words, &canary.values()[0]);
        assert_eq!(
            output.status.code(),
            Some(1),
            "{words:?}: {}",
            errors(&output)
        );
        assert!(output.stdout.is_empty(), "{words:?}");
        assert!(
            errors(&output).contains("does not serve secrets"),
            "{words:?}: {}",
            errors(&output)
        );
        said.extend_from_slice(&output.stdout);
        said.extend_from_slice(&output.stderr);
    }
    assert!(
        !home.join("vault").join("handles.json").exists(),
        "no record was written"
    );
    let listed = secrets(home, &[], b"");
    assert_eq!(listed.status.code(), Some(0), "{}", errors(&listed));
    assert_eq!(
        String::from_utf8_lossy(&listed.stdout),
        "The vault of this node holds no handle.\n"
    );
    let found = canary.search("what the commands printed", &said);
    assert!(found.is_empty(), "{found:?}");
    // The daemon holds its store open while it runs, so the home is read once it stopped.
    let stopped = daemon.stop(WAIT).expect("the daemon stops");
    let found = canary.search("the errors of the daemon", stopped.errors.as_bytes());
    assert!(found.is_empty(), "{found:?}");
    let found = canary.search_tree(home, &[]).expect("the home reads");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn wrong_words_end_with_2_and_the_usage_and_never_repeat_a_word() {
    let canary = Canary::new(29, 1);
    let home = hive_testkit::runner::home::Home::new("secrets-words").expect("a home");
    let planted = String::from_utf8(canary.values()[0].clone()).expect("a canary value is text");
    for words in [
        vec!["add", "vault:acme/words"],
        vec!["add", planted.as_str(), "--everywhere"],
        vec!["add", "vault:acme/words", "--everywhere", planted.as_str()],
        vec![planted.as_str()],
    ] {
        let output = secrets(home.folder(), &words, b"");
        assert_eq!(output.status.code(), Some(2), "{}", errors(&output));
        assert!(
            errors(&output).contains("usage: hive secrets"),
            "{}",
            errors(&output)
        );
        let found = canary.search("the errors", &output.stderr);
        assert!(found.is_empty(), "{found:?}");
    }
}

#[test]
fn the_helper_outside_a_session_that_hive_started_reads_nothing() {
    let home = hive_testkit::runner::home::Home::new("secrets-helper").expect("a home");
    let output = secrets(home.folder(), &["helper", "vault:acme/key"], b"");
    assert_eq!(output.status.code(), Some(1), "{}", errors(&output));
    assert!(output.stdout.is_empty());
    assert!(
        errors(&output).contains("HIVE_VAULT_GRANT"),
        "{}",
        errors(&output)
    );
}
