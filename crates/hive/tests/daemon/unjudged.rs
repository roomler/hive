//! What the log says of a secret in a hook that nobody judged, over the program as a person runs it: a daemon over a
//! home with a vault, and the hook program with the words of a launch, as the harness runs it. A hook is judged by
//! nobody where the daemon does not read it, and where no launch of the home has its session, as after a `/clear`.
//!
//! The harness then reads what the hook program says by itself, or nothing. The log has to say the same: that the secret
//! was kept back, or that it went on, by an event or, where none can tell it, by a line of the daemon.

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use hive::daemon::home::HOME_VAR;
use hive::daemon::launched::part::{KEPT, SESSIONS};
use hive_claude::setup::{LAUNCHED_VERSION, LAUNCHED_WORD};
use hive_claude::versions::TESTED;
use hive_testkit::canary::Canary;
use hive_testkit::runner::home::Home;
use hive_testkit::runner::process::Ended;
use hive_testkit::runner::server::{Daemon, Server as _};
use serde_json::{Value, json};

use super::commands::until;
use super::live::ask;

/// The wait of the start and the stop of a daemon.
const WAIT: Duration = Duration::from_secs(30);

/// The handle of the value of the vault.
const HANDLE: &str = "vault:shop/planted";

/// A release of the harness that nobody tested.
const UNTESTED: &str = "9.9.9";

/// A session that the home launched, one that it launched with the harness in [`UNTESTED`], and one that no launch has.
const KNOWN: &str = "5b1e9c2d-7a40-4f3e-9d61-000000000001";
const OF_UNTESTED: &str = "5b1e9c2d-7a40-4f3e-9d61-000000000002";
const CLEARED: &str = "7c1e9c2d-7a40-4f3e-9d61-000000000003";

/// The program with `words` over the home `home`, with `user` in the place of the folder of the person.
fn hive(words: &[&str], (home, user): (&Path, &Path)) -> Command {
    let mut command = Command::new(Path::new(env!("CARGO_BIN_EXE_hive")));
    command
        .args(words)
        .env(HOME_VAR, home)
        .env("HOME", user)
        .env("USERPROFILE", user)
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CLAUDE_PID")
        .env_remove("HIVE_LAUNCHED_SESSION")
        .env_remove(LAUNCHED_VERSION);
    command
}

/// What `command` writes, which is given `input`.
fn given(command: &mut Command, input: &str) -> String {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap_or_else(|why| panic!("the binary runs: {why}"));
    let mut writes = child.stdin.take().expect("its input");
    writes.write_all(input.as_bytes()).expect("it reads");
    drop(writes);
    let mut said = String::new();
    let mut reads = child.stdout.take().expect("its output");
    reads.read_to_string(&mut said).expect("a text");
    assert!(child.wait().expect("it ends").success(), "{said}");
    said
}

/// Has `home` hold a vault that names no store of the system, and the records of the sessions that it launched.
fn made(home: &Path) {
    let write = |path: &Path, text: &str| {
        fs::write(path, text).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    };
    let id = "019af463-8f9b-7001-8203-04050607080a";
    let reach = json!({ "session": OF_UNTESTED, "version": UNTESTED, "process": "one" });
    let record = json!({ "session": id, "run": id, "agent": id, "reach": reach.to_string() });
    // The other record is cut, so its session is judged by the newest release that Hive was tested with.
    for (session, text) in [(KNOWN, "{"), (OF_UNTESTED, &record.to_string())] {
        let folder = home.join(SESSIONS).join(session);
        fs::create_dir_all(&folder).unwrap_or_else(|why| panic!("a folder: {why}"));
        write(&folder.join(KEPT), text);
    }
    write(&home.join("vault.toml"), "system = \"none\"\n");
}

/// How many events of these kinds the log of `daemon` holds.
fn told(daemon: &Daemon, kinds: &str) -> usize {
    let (status, body) = ask(daemon, "GET", &format!("/v1/events?kind={kinds}"), "");
    assert_eq!(status, 200, "the events of {kinds}");
    let page: Value = serde_json::from_slice(&body).expect("a page");
    page["items"].as_array().expect("the items").len()
}

#[test]
fn the_log_says_of_a_hook_that_nobody_judged_what_the_harness_was_told() {
    let canary = Canary::new(311, 1);
    let value = String::from_utf8(canary.values()[0].clone()).expect("a value of text");
    let user = Home::new("daemon-unjudged-user").unwrap_or_else(|why| panic!("a folder: {why}"));
    let mut daemon = Daemon::start_with(WAIT, |home| {
        made(home);
        hive(&["daemon", "--until-stdin-ends"], (home, user.folder()))
    })
    .unwrap_or_else(|why| panic!("the daemon does not start: {why}"));
    assert!(
        until(|| ask(&daemon, "GET", "/v1/installation", "").0 == 200),
        "the daemon serves"
    );
    let home = daemon.home().to_owned();
    let place = (home.as_path(), user.folder());
    given(
        &mut hive(&["secrets", "add", HANDLE, "--everywhere"], place),
        &value,
    );

    // A prompt that is no text.
    let blocks = |session: &str| {
        let text = json!([{ "type": "text", "text": value }]);
        json!({
            "hook_event_name": "UserPromptSubmit", "session_id": session, "prompt_id": "p1",
            "cwd": "/srv/shop", "prompt": text,
        })
        .to_string()
    };
    // A result of a tool that nobody names, of which no event tells.
    let result = |session: &str| {
        json!({
            "hook_event_name": "PostToolUse", "session_id": session, "prompt_id": "p1",
            "cwd": "/srv/shop", "tool_use_id": "toolu_1", "tool_response": { "stdout": value },
        })
        .to_string()
    };
    // One that names a member twice, which the hook program does not read either.
    let twice = |session: &str| {
        let head = r#""hook_event_name":"UserPromptSubmit","cwd":"/srv/shop","prompt":"a""#;
        format!(r#"{{"session_id":"{session}",{head},"prompt":"{value}"}}"#)
    };
    // The words of a call that failed, twice: no rule is asked there, so the hook program holds nothing.
    let failure = |session: &str| {
        let head = r#""hook_event_name":"PostToolUseFailure","cwd":"/srv/shop","tool_name":"Bash""#;
        format!(r#"{{"session_id":"{session}",{head},"error":"a","error":"{value}"}}"#)
    };
    // A prompt under another name than the one that Hive knows.
    let renamed = |session: &str| {
        json!({
            "hook_event_name": "UserPromptSubmit", "session_id": session, "prompt_id": "p1",
            "cwd": "/srv/shop", "user_prompt": value,
        })
        .to_string()
    };
    let (_, tested) = TESTED.last().expect("a release that was tested");
    let mut lines = 0;
    for (what, version, input, is_held) in [
        ("blocks", *tested, blocks(KNOWN), true),
        ("blocks, untested", UNTESTED, blocks(OF_UNTESTED), false),
        ("blocks after a clear", *tested, blocks(CLEARED), true),
        (
            "blocks after a clear, untested",
            UNTESTED,
            blocks(CLEARED),
            false,
        ),
        ("a result", *tested, result(KNOWN), true),
        ("a result, untested", UNTESTED, result(OF_UNTESTED), false),
        ("twice", *tested, twice(KNOWN), false),
        ("twice, untested", UNTESTED, twice(OF_UNTESTED), false),
        ("a failure, twice", *tested, failure(KNOWN), false),
        ("renamed", *tested, renamed(KNOWN), true),
        ("renamed, untested", UNTESTED, renamed(OF_UNTESTED), false),
    ] {
        let of = || {
            let went = told(&daemon, "secret.passed,secret.exposed");
            (told(&daemon, "secret.caught"), went)
        };
        let (caught, went) = of();
        let mut hook = hive(&["hook", "claude-code", LAUNCHED_WORD], place);
        let said = given(hook.env(LAUNCHED_VERSION, version), &input);
        assert!(!said.contains(&value), "{what}: {said}");
        assert_eq!(!said.is_empty(), is_held, "{what}: {said}");
        let has_event = what.starts_with("blocks");
        let is = (
            caught + usize::from(has_event && is_held),
            went + usize::from(has_event && !is_held),
        );
        assert_eq!(of(), is, "{what}");
        lines += usize::from(!has_event && !is_held);
    }

    let stopped = (daemon.stop(WAIT)).unwrap_or_else(|why| panic!("no stop: {why}"));
    assert_eq!(stopped.ended, Ended::Exit(0));
    let said = stopped.errors;
    assert!(!said.contains(&value), "the daemon says the value");
    let words = "of the secrets that the vault or a pattern knows stood in";
    assert_eq!((said.matches(words).count(), lines), (5, 5), "{said}");
}
