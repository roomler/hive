//! The setting steer over a real home and a real socket (`steered.rs`): what a daemon holds from its
//! start to its end, and that nobody but the person turns it.

use hive_api::contract::routes::{Method, ROUTES};

use super::*;
use crate::daemon::paths::{STEER, STEER_OFF, STEER_ON};

/// What `GET /daemon/steer` or a turn answers: what the daemon holds, what its next start holds, and
/// why that is off.
fn says((status, body): (u16, Vec<u8>)) -> (bool, bool, Option<String>) {
    let words = String::from_utf8_lossy(&body).into_owned();
    assert_eq!(status, 200, "{words}");
    let said: serde_json::Value = serde_json::from_str(&words).expect("JSON");
    let flag = |name: &str| {
        said[name]
            .as_bool()
            .unwrap_or_else(|| panic!("{name}: {said}"))
    };
    (
        flag("holds"),
        flag("next"),
        said["why"].as_str().map(str::to_owned),
    )
}

/// Whether the daemon takes the commands of a session, as its door answers the first of them: refused
/// for the setting while steer is off.
fn takes_commands(started: &Started) -> bool {
    let command = ROUTES
        .iter()
        .find(|route| route.id == "sessions.stop" && route.method == Method::Post)
        .expect("the stop of a session");
    let (_, body) = asked(started, "POST", &command.example_path(), b"{}");
    !String::from_utf8_lossy(&body).contains("setting steer")
}

/// A turn gives no right in the daemon that takes it: its next start reads it, and says so in its log. A
/// turn off holds at once.
#[test]
fn a_turn_on_holds_from_the_next_start_and_a_turn_off_at_once() {
    let home = TestHome::new("steered").expect("a home of the test");
    let off = |why: &str| Some(why.to_owned());

    let first = started_by(&home, Diagnostics::new().0, 7);
    assert_eq!(
        says(asked(&first, "GET", STEER, b"")),
        (false, false, off("never"))
    );
    assert!(!takes_commands(&first), "steer is off by default");
    assert_eq!(
        says(asked(&first, "POST", STEER_ON, b"")),
        (false, true, None)
    );
    assert_eq!(says(asked(&first, "GET", STEER, b"")), (false, true, None));
    assert!(
        !takes_commands(&first),
        "a turn gives no right in a daemon that runs"
    );
    stop(first).expect("the daemon stops");

    let (diagnostics, said) = Diagnostics::new();
    let second = started_by(&home, diagnostics, 8);
    let said = said.taken();
    assert!(
        said.contains("hive daemon: steer is on, turned on by the person "),
        "{said}"
    );
    assert_eq!(says(asked(&second, "GET", STEER, b"")), (true, true, None));
    assert!(takes_commands(&second), "the next start holds it");
    assert_eq!(
        says(asked(&second, "POST", STEER_OFF, b"")),
        (false, false, off("off"))
    );
    assert!(!takes_commands(&second), "a right that is taken away ends");
    assert_eq!(
        says(asked(&second, "POST", STEER_ON, b"")),
        (false, true, None),
        "and does not come back in this daemon"
    );
    assert!(!takes_commands(&second));
    assert_eq!(
        says(asked(&second, "POST", STEER_OFF, b"")),
        (false, false, off("off"))
    );
    stop(second).expect("the daemon stops");

    let third = started_by(&home, Diagnostics::new().0, 9);
    assert_eq!(
        says(asked(&third, "GET", STEER, b"")),
        (false, false, off("off"))
    );
    assert!(!takes_commands(&third));
    stop(third).expect("the daemon stops");
}

/// The home with its log and the id of its node lies somewhere else: steer is off there, and no file
/// that a session could write turns it on.
#[test]
fn a_copy_of_a_home_with_steer_on_starts_with_steer_off() {
    let home = TestHome::new("steered-first").expect("a home of the test");
    let first = started_by(&home, Diagnostics::new().0, 7);
    assert_eq!(
        says(asked(&first, "POST", STEER_ON, b"")),
        (false, true, None)
    );
    stop(first).expect("the daemon stops");

    let copy = TestHome::new("steered-copy").expect("a home of the test");
    copied(home.folder(), copy.folder());
    let there = started_by(&copy, Diagnostics::new().0, 8);
    let elsewhere = Some("elsewhere".to_owned());
    assert_eq!(
        says(asked(&there, "GET", STEER, b"")),
        (false, false, elsewhere)
    );
    assert!(!takes_commands(&there));
    stop(there).expect("the daemon stops");

    let again = started_by(&home, Diagnostics::new().0, 9);
    assert_eq!(
        says(asked(&again, "GET", STEER, b"")),
        (true, true, None),
        "the first home"
    );
    stop(again).expect("the daemon stops");
}

/// Copies every file of `from` into `to`.
fn copied(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).expect("the folder lists") {
        let entry = entry.expect("an entry");
        let place = to.join(entry.file_name());
        if entry.file_type().expect("its type").is_dir() {
            std::fs::create_dir_all(&place).expect("a folder");
            copied(&entry.path(), &place);
        } else {
            std::fs::copy(entry.path(), &place).expect("a file is copied");
        }
    }
}

/// Each path takes one method, no query and no body.
#[test]
fn a_path_of_the_setting_takes_its_method_and_nothing_beside_it() {
    let home = TestHome::new("steered-forms").expect("a home of the test");
    let started = started(&home);
    for (method, target, body, status) in [
        ("POST", STEER, &b""[..], 405),
        ("PUT", STEER_ON, b"", 405),
        ("GET", STEER_ON, b"", 200),
        ("GET", "/daemon/steer/on?now=1", b"", 400),
        ("GET", STEER_OFF, b"", 405),
        ("POST", "/daemon/steer/on?now=1", b"", 400),
        ("POST", STEER_ON, b"{\"on\":true}", 400),
        ("POST", "/daemon/steer/up", b"", 404),
    ] {
        let (answered, body) = asked(&started, method, target, body);
        let words = String::from_utf8_lossy(&body).into_owned();
        assert_eq!(answered, status, "{method} {target}: {words}");
    }
    assert_eq!(
        says(asked(&started, "GET", STEER, b"")),
        (false, false, Some("never".to_owned())),
        "none of them turned it"
    );
    stop(started).expect("the daemon stops");
}
