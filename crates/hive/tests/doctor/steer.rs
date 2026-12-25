//! The setting steer, as the check of the daemon says it (`hive::daemon::steered`).

use hive::cli::client::{Client, WAIT};
use hive::daemon::paths::STEER_ON;
use hive::doctor::report::{Check, Id, State};

use super::seeded::{Clean, Put};

/// The check of the daemon in the report of the doctor.
fn daemon(clean: &Clean) -> Check {
    let checks = clean.report().checks;
    let daemon = checks.into_iter().find(|check| check.id == Id::Daemon);
    daemon.expect("each check runs")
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
