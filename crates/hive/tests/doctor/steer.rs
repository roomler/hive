//! The setting steer, as the check of the daemon says it (`hive::daemon::steered`), and as the check of the hooks goes
//! by it where a launch alone is refused.

use std::time::Duration;

use hive::cli::client::{Client, WAIT};
use hive::daemon::hub::over::Listed;
use hive::daemon::paths::{OVER, STEER_OFF, STEER_ON};
use hive::doctor::report::{Check, Id, State};

use super::seeded::{Clean, Put};

/// The looks at a daemon that still learns which sessions run, [`PAUSE`] apart: far past what it takes.
const TRIES: u32 = 1_200;

/// The pause between two looks.
const PAUSE: Duration = Duration::from_millis(100);

/// Waits before the next look at the daemon.
#[allow(
    clippy::disallowed_methods,
    reason = "the daemon runs as a process of its own, whose clock no test moves"
)]
fn pause() {
    std::thread::sleep(PAUSE);
}

/// The check of the daemon in the report of the doctor.
fn daemon(clean: &Clean) -> Check {
    of(clean, Id::Daemon)
}

/// The check `id` in the report of the doctor.
fn of(clean: &Clean, id: Id) -> Check {
    let checks = clean.report().checks;
    let found = checks.into_iter().find(|check| check.id == id);
    found.expect("each check runs")
}

/// What refuses a launch alone breaks nothing for who only observes: it warns while steer is off and fails once it
/// is on, or will be from the next start of the daemon on, until the person turns it off, which holds at once. What
/// keeps Hive's hooks from running fails in each.
#[test]
fn what_refuses_a_launch_alone_fails_once_steer_is_on() {
    let clean = Clean::new(true, Put::Linked);
    let folder = clean.machine.here.join(".claude");
    std::fs::create_dir_all(&folder).expect("the folder of the project's settings");
    let states = || {
        [
            r#"{"env": {"ANTHROPIC_MODEL": "a model"}}"#,
            r#"{"disableAllHooks": true}"#,
        ]
        .map(|text| {
            std::fs::write(folder.join("settings.json"), text).expect("the project's settings");
            of(&clean, Id::Hooks).state
        })
    };
    assert_eq!(states(), [State::Warn, State::Fail], "steer is off");
    let turn = |path: &str| {
        let client = Client::find(&clean.home()).expect("the daemon of the home");
        let turned = client.ask("POST", path, b"", WAIT).expect("an answer");
        assert_eq!(turned.status, 200, "the person turns steer: {path}");
    };
    turn(STEER_ON);
    let on = [State::Fail, State::Fail];
    assert_eq!(states(), on, "steer is on from the next start on");
    turn(STEER_OFF);
    assert_eq!(states(), [State::Warn, State::Fail], "steer is off again");
}

/// A turn holds from the next start of the daemon on, and the check warns until then. It says
/// nothing of steer in a home where nobody ever turned it.
#[test]
fn a_turn_of_steer_warns_until_the_daemon_was_started_again() {
    let clean = Clean::new(true, Put::Linked);
    let never = daemon(&clean);
    assert_eq!(never.state, State::Pass, "{never:?}");
    assert!(!never.says.contains("steer"), "{never:?}");

    let client = Client::find(&clean.home()).expect("the daemon of the home");
    let turned = client.ask("POST", STEER_ON, b"", WAIT).expect("an answer");
    assert_eq!(turned.status, 200, "the person turns steer on");
    let waits = daemon(&clean);
    assert_eq!(waits.state, State::Warn, "{waits:?}");
    assert!(
        waits.says.contains("off in the daemon that runs"),
        "{waits:?}"
    );
    let advice = waits.advice.as_deref().unwrap_or_default();
    assert!(advice.contains("hive daemon restart"), "{waits:?}");

    clean.done(&clean.program, &["daemon", "restart"], None);
    let on = daemon(&clean);
    assert_eq!(on.state, State::Pass, "{on:?}");
    assert!(
        on.says.contains("steer is on, turned on by the person "),
        "{on:?}"
    );
}

/// A session of which the daemon knows no process holds up every launch and the turn of steer on: the check of the daemon
/// warns and names it, with its folder, how long it is silent and the command that says that it is over. Once it
/// ended, nothing holds and the check says nothing of it.
#[test]
fn a_session_that_holds_up_a_launch_is_named_until_it_ends() {
    let clean = Clean::new(true, Put::Linked);
    let client = Client::find(&clean.home()).expect("the daemon of the home");
    let asks = |method: &str, path: &str, body: &[u8]| {
        let answered = client.ask(method, path, body, WAIT).expect("an answer");
        let words = String::from_utf8_lossy(&answered.body).into_owned();
        assert_eq!(answered.status, 200, "{method} {path}: {words}");
        answered.body
    };
    let listed =
        || -> Listed { serde_json::from_slice(&asks("GET", OVER, b"")).expect("the list reads") };
    let folder = clean.folder().join("shop");
    std::fs::create_dir_all(&folder).expect("the folder of the session");
    let says = |point: &str, more: (&str, &str)| {
        let mut hook = serde_json::json!({
            "hook_event_name": point,
            "session_id": "a-session-with-no-process",
            "cwd": folder,
        });
        hook[more.0] = more.1.into();
        asks("POST", "/hooks/claude-code", hook.to_string().as_bytes());
    };
    says("SessionStart", ("source", "startup"));
    // The daemon learns which sessions run for a moment after its start, and the check warns of none till then.
    let held = (0..TRIES).find_map(|_| {
        let listed = listed();
        if let ([one], false) = (&listed.silents.sessions[..], listed.silents.learns) {
            return Some(one.clone());
        }
        pause();
        None
    });
    let held = held.expect("the daemon lists the session, and knows which sessions run");
    let named = daemon(&clean);
    assert_eq!(named.state, State::Warn, "{named:?}");
    let shown = held.folder.as_deref().expect("its folder is known");
    let line = format!("{} in {shown}, silent for ", held.session);
    assert!(named.says.contains(&line), "{line}: {named:?}");
    let advice = named.advice.as_deref().unwrap_or_default();
    assert!(advice.contains("hive steer over <session>"), "{named:?}");

    says("SessionEnd", ("reason", "other"));
    let after = daemon(&clean);
    assert_eq!(after.state, State::Pass, "{after:?}");
    assert!(!after.says.contains(&held.session.to_string()), "{after:?}");
}
