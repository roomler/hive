//! The tests of the command line that run the binary (block B15).
//!
//! - `snapshot`: every command of a look, in text at every checkpoint of every golden log of the
//!   test kit and in JSON at its last, through the mock of the API, held by
//!   `golden::hold::snapshot` against `crates/hive/fixtures/cli/`.
//! - `contract`: the JSON of every command reads as the types of the routes that it names.
//! - `docs`: the commands of the binary are the rows of the table of the commands in
//!   `docs/architecture.md`, section 7, that say they are in it, and its table of codes is
//!   `Code::ALL` and the table of the module doc of `cli/code.rs`, word for word.
//! - `daemon`: every look against the program of the daemon of this build on every golden log,
//!   and once it stopped (code 3), on the three systems; and the daemon in the process of the test
//!   that the totals play against.
//! - `console`: on a console of Windows of any code page a name beyond ASCII shows as it is; in a
//!   pipe nothing is coloured and nothing passes 80 columns.
//! - `follow`: `hive events --follow` through a restart of the daemon of this build, and into a
//!   pipe that closes.
//! - `client`: a server at the port of `api.json` that dribbles its answer or answers nothing
//!   holds a look no longer than the one wait of its request, which ends with 1.
//! - `totals`: a script reads `hive status --json` and `hive cost --json` during a play of each
//!   golden log against the daemon, and holds the totals.

mod client;
mod console;
mod contract;
mod daemon;
mod docs;
mod follow;
mod snapshot;
mod totals;

use std::process::Command;

use hive::cli::COMMANDS;
use hive::cli::words::Kind;
use hive_testkit::runner::home::Home;

/// The binary under test.
fn hive() -> Command {
    Command::new(env!("CARGO_BIN_EXE_hive"))
}

#[test]
fn hive_alone_shows_the_usage_and_ends_with_2() {
    let ran = hive()
        .env_remove("HIVE_HOME")
        .output()
        .expect("the binary runs");
    assert_eq!(ran.status.code(), Some(2));
    assert!(ran.stdout.is_empty());
    assert!(String::from_utf8_lossy(&ran.stderr).contains("usage: hive"));
}

#[test]
fn every_look_without_a_daemon_ends_with_3() {
    let home = Home::new("cli").expect("a home of the test, which holds no api.json");
    let looks: Vec<&str> = COMMANDS
        .iter()
        .filter(|command| command.kind == Kind::Look)
        .map(|command| command.name)
        .collect();
    assert!(!looks.is_empty(), "the table holds looks");
    for look in looks {
        for json in [false, true] {
            let mut command = hive();
            command.arg(look).env("HIVE_HOME", home.folder());
            if json {
                command.arg("--json");
            }
            let ran = command.output().expect("the binary runs");
            let errors = String::from_utf8_lossy(&ran.stderr);
            assert_eq!(
                ran.status.code(),
                Some(3),
                "hive {look} (--json {json}): {errors}"
            );
            assert!(ran.stdout.is_empty(), "hive {look}: nothing is printed");
            assert!(
                errors.starts_with(&format!("hive {look}: No daemon runs in the home ")),
                "hive {look}: {errors}"
            );
            assert_eq!(errors.lines().count(), 1, "hive {look}: one line: {errors}");
        }
    }
}

#[test]
fn a_value_that_does_not_read_ends_with_2_whether_or_not_a_daemon_runs() {
    // A home with no api.json: a look would end with 3, were the value asked of a daemon.
    let home = Home::new("cli").expect("a home of the test, which holds no api.json");
    for (words, said) in [
        (
            &["events", "--after", "no cursor"][..],
            "hive events: --after takes a cursor of the log, and \"no cursor\" is none.",
        ),
        (
            &["events", "--follow", "--after", "store/7"],
            "hive events: --after takes a cursor of the log, and \"store/7\" is none.",
        ),
        (
            &[
                "transcript",
                "019af463-8f9b-7004-8203-040506070809",
                "--agent",
                "019af463",
            ],
            "hive transcript: --agent takes the id of an agent, and \"019af463\" is none.",
        ),
        (
            &["cost", "--from", "2030-02-30"],
            "hive cost: --from takes a day, as 2026-12-06, and \"2030-02-30\" is none.",
        ),
        (
            &["sessions", "--next", "no token"],
            "hive sessions: --next takes the token of a next page, and \"no token\" is none.",
        ),
        (
            &["runs", "--next", ""],
            "hive runs: --next takes a value, and none was given.",
        ),
    ] {
        let ran = hive()
            .args(words)
            .env("HIVE_HOME", home.folder())
            .output()
            .expect("the binary runs");
        let errors = String::from_utf8_lossy(&ran.stderr);
        assert_eq!(
            ran.status.code(),
            Some(2),
            "hive {}: {errors}",
            words.join(" ")
        );
        assert!(ran.stdout.is_empty(), "hive {}", words.join(" "));
        assert_eq!(
            errors.lines().next(),
            Some(said),
            "hive {}: {errors}",
            words.join(" ")
        );
    }
}

#[test]
fn a_closed_pipe_ends_the_binary_with_0_and_says_nothing() {
    use std::process::Stdio;

    let home = Home::new("cli").expect("a home of the test");
    for words in [&["help"][..], &["help", "runs"], &["completions", "bash"]] {
        let mut child = hive()
            .args(words)
            .env("HIVE_HOME", home.folder())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the binary starts");
        // The reader goes before the binary writes, or while it writes: either way it ends well.
        drop(child.stdout.take());
        let ran = child.wait_with_output().expect("the binary ends");
        assert_eq!(ran.status.code(), Some(0), "hive {}", words.join(" "));
        assert!(
            ran.stderr.is_empty(),
            "hive {}: {}",
            words.join(" "),
            String::from_utf8_lossy(&ran.stderr)
        );
    }
}

#[test]
fn nothing_is_coloured_and_no_line_ends_with_a_carriage_return_in_a_pipe() {
    let home = Home::new("cli").expect("a home of the test");
    let mut lines: Vec<Vec<String>> = vec![vec!["help".to_owned()], vec!["--version".to_owned()]];
    lines.extend(
        COMMANDS
            .iter()
            .filter(|command| command.kind != Kind::Shim)
            .map(|command| vec!["help".to_owned(), command.name.to_owned()]),
    );
    for words in lines {
        let ran = hive()
            .args(&words)
            .env("HIVE_HOME", home.folder())
            .env_remove("NO_COLOR")
            .env("TERM", "xterm-256color")
            .output()
            .expect("the binary runs");
        assert_eq!(ran.status.code(), Some(0), "hive {}", words.join(" "));
        assert!(!ran.stdout.is_empty(), "hive {}", words.join(" "));
        assert!(
            !ran.stdout.contains(&0x1b) && !ran.stdout.contains(&b'\r'),
            "hive {}: {}",
            words.join(" "),
            String::from_utf8_lossy(&ran.stdout)
        );
        assert!(
            !ran.stdout.starts_with(&[0xef, 0xbb, 0xbf]),
            "no mark of byte order"
        );
    }
}
