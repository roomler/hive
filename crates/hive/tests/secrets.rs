//! `hive secrets` as a person runs it: the binary of this build, against `hive daemon` of this
//! build over a home of the test (`hive_testkit::runner::server::Daemon`).
//!
//! The daemon of this build names the part of the vault and the routes of `secrets`
//! (`daemon/parts.rs`), so `GET /v1/installation` names `secrets`, and a handle is added,
//! marked as rotated, given a scope and removed through them, each change recorded as its event.
//! The home's `vault.toml` names no store of the system, so every value goes into the encrypted
//! file of the vault and no test touches a store of the system. These tests also hold what the
//! command does without the daemon: wrong words end with 2 and the usage before anything is
//! asked, and the helper outside a session that Hive started has no token. Nothing that any
//! command prints, and no file of the home, holds a planted value.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive_testkit::canary::Canary;
use hive_testkit::runner::server::{Daemon, Server};
use serde_json::Value;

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

/// The status and the body of the answer of `daemon` to `GET target`, with the token of its
/// `api.json`.
fn get(daemon: &impl Server, target: &str) -> (u16, Vec<u8>) {
    let address = daemon.address();
    let mut stream = TcpStream::connect_timeout(&address, WAIT).expect("a connection");
    stream
        .set_read_timeout(Some(WAIT))
        .expect("the timeout of a read");
    let head = format!(
        "GET {target} HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {}\r\nConnection: close\r\n\r\n",
        daemon.token()
    );
    stream
        .write_all(head.as_bytes())
        .expect("the request is sent");
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).expect("a whole answer");
    let split = answer
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("a head");
    let status = String::from_utf8_lossy(&answer[..split])
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("a status");
    (status, answer[split + 4..].to_vec())
}

/// The kinds of the events of the log of `daemon`, in their order.
fn kinds(daemon: &impl Server) -> Vec<String> {
    let (status, body) = get(daemon, "/v1/events?limit=1000");
    assert_eq!(status, 200);
    let page: Value = serde_json::from_slice(&body).expect("a page of events");
    page["items"]
        .as_array()
        .expect("the items of a page")
        .iter()
        .filter_map(|item| item["event"]["kind"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_handle_is_added_rotated_scoped_and_removed_through_the_daemon_of_this_build() {
    let canary = Canary::new(29, 2);
    let mut daemon = Daemon::start_with(WAIT, |home| {
        std::fs::write(home.join("vault.toml"), "system = \"none\"\n")
            .expect("vault.toml is written");
        let mut command = Command::new(env!("CARGO_BIN_EXE_hive"));
        command
            .args(["daemon", "--until-stdin-ends"])
            .env(HOME_VAR, home);
        command
    })
    .expect("the daemon of the test serves");
    let home = daemon.home().to_path_buf();
    let home = home.as_path();
    let (status, installation) = get(&daemon, "/v1/installation");
    assert_eq!(status, 200);
    let installation: Value = serde_json::from_slice(&installation).expect("the installation");
    assert!(
        installation["serves"]
            .as_array()
            .is_some_and(|serves| serves.iter().any(|resource| resource == "secrets")),
        "GET /v1/installation names secrets"
    );
    let mut said = Vec::new();
    for (words, input, kind) in [
        (
            &["add", "vault:acme/early", "--everywhere"][..],
            canary.values()[0].as_slice(),
            "secret.stored",
        ),
        (
            &["rotated", "vault:acme/early"][..],
            canary.values()[1].as_slice(),
            "secret.rotated",
        ),
        (
            &["scope", "vault:acme/early", "--role", "reviewer"][..],
            b"".as_slice(),
            "secret.scoped",
        ),
        (
            &["remove", "vault:acme/early"][..],
            b"".as_slice(),
            "secret.removed",
        ),
    ] {
        let output = secrets(home, words, input);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{words:?}: {}",
            errors(&output)
        );
        assert_eq!(
            kinds(&daemon)
                .iter()
                .filter(|logged| *logged == kind)
                .count(),
            1,
            "{words:?} is recorded as its event"
        );
        said.extend_from_slice(&output.stdout);
        said.extend_from_slice(&output.stderr);
    }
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
