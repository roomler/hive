//! Each command of `hive steer` against a daemon that starts as the command looks for it: it waits before it
//! sends anything, sends that once, and says how far the start is where the wait ends first.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use hive_api::contract::MAJOR;
use hive_api::contract::error::{ErrorCode, Problem};
use serde_json::{Value, json};

use super::rules::{DECLARED, declared};
use super::{EVENT, SESSION};
use crate::cli::code::Code;
use crate::cli::look::Fault;
use crate::cli::look::fake::{self, Fake};
use crate::cli::look::starts::{self, Goes, Ran, waits};
use crate::cli::steer::switch;
use crate::daemon::paths::{STEER, STEER_OFF};
use crate::daemon::starting::Step;

/// How a daemon says that it holds steer, with no session that it launched.
fn stands(holds: bool, why: &str) -> Value {
    json!({
        "holds": holds, "next": holds, "why": why, "start_ms": 1, "launched": [], "launched_known": true,
    })
}

/// What went to the daemon that is more than a question.
fn sent(ran: &Ran) -> Vec<&str> {
    let lines = ran.asked.iter().map(String::as_str);
    lines.filter(|line| line.starts_with("POST ")).collect()
}

#[test]
fn a_command_on_a_session_waits_for_a_daemon_that_starts_and_goes_out_once() {
    let accepted = json!({"command": EVENT, "event": EVENT, "cursor": "store.7"});
    for (words, route) in [
        (&["steer", "stop", SESSION, "--yes"][..], "stop"),
        (&["steer", "pause", SESSION], "interrupt"),
        (&["steer", "prompt", SESSION, "Go on."], "prompt"),
    ] {
        let target = format!("/v1/sessions/{SESSION}/{route}");
        let daemon = || Fake::new().answering(&target, 202, accepted.clone());
        let ran = waits(daemon, words, Code::NoDaemon);
        assert_eq!(ran.code, Code::Done.into(), "{ran:?}");
        assert_eq!(sent(&ran), [format!("POST {target}")]);
    }
}

#[test]
fn a_stop_of_all_and_the_rules_wait_for_a_daemon_that_starts() {
    let daemon = || {
        Fake::new()
            .with(STEER, stands(true, "on"))
            .with(DECLARED, fake::one(declared()))
    };
    for (words, asks) in [
        (&["steer", "stop", "--all", "--yes"][..], STEER),
        (&["steer", "rules"], DECLARED),
    ] {
        let ran = waits(daemon, words, Code::NoDaemon);
        assert_eq!(ran.code, Code::Done.into(), "{ran:?}");
        assert!(ran.asked.contains(&format!("GET {asks}")), "{ran:?}");
    }
}

/// A launch looks at the daemon before it reads anything of the folder. The daemon of this test is of another
/// major version, so the command goes no further than its look.
#[test]
fn a_launch_waits_for_a_daemon_that_starts() {
    let daemon = || {
        let mut installation = fake::installation("UTC");
        installation["api"]["major"] = json!(MAJOR + 1);
        Fake::new().with("/v1/installation", installation)
    };
    let ran = waits(daemon, &["steer", "launch", "Go on."], Code::NoDaemon);
    assert_eq!(ran.code, Code::Version.into(), "{ran:?}");
    let only_looked = ran.asked.iter().all(|line| line == "GET /v1/installation");
    assert!(only_looked, "{ran:?}");
}

/// That no daemon took a turn off is said where none runs, and nowhere else: a daemon may hold steer on.
#[test]
fn a_turn_off_that_found_no_daemon_says_that_steer_may_be_on_but_where_none_runs() {
    let home = PathBuf::from("home");
    let none = switch::untaken(&Fault::NoDaemon { home: home.clone() });
    assert!(none.contains("no daemon took it"), "{none}");
    let (port, wait) = (1, Duration::from_secs(10));
    let problem = Problem::new(ErrorCode::Busy, "Hive starts.");
    for fault in [
        Fault::NotTheDaemon { port },
        Fault::NoPort { wait },
        Fault::Starts { step: Step::Opens },
        Fault::NotOwn {
            home,
            why: "another user can write it".to_owned(),
        },
        Fault::Refused {
            status: 503,
            problem,
        },
        Fault::Unread {
            route: "installation.get",
            newer: false,
        },
        Fault::Silent { port, wait },
        Fault::Io(io::Error::other("the network is down")),
    ] {
        let said = switch::untaken(&fault);
        assert!(said.contains("take it as on"), "{fault:?}: {said}");
    }
}

/// A turn of the setting waits, too, and goes out once. Where the daemon starts for longer than that, a turn off
/// says that steer may be on, and not that no daemon took it.
#[test]
fn a_turn_of_the_setting_waits_for_a_daemon_that_starts() {
    let daemon = || {
        Fake::new()
            .with(STEER, stands(false, "unread"))
            .with(STEER_OFF, stands(false, "off"))
    };
    let words = ["steer", "off"];
    let ran = waits(daemon, &words, Code::NoDaemon);
    assert_eq!(ran.code, Code::Done.into(), "{ran:?}");
    assert_eq!(ran.output, "Steer is off.\n");
    assert_eq!(sent(&ran), [format!("POST {STEER_OFF}")]);
    for goes in [Goes::OpensNoPort, Goes::NeverServes] {
        let ran = starts::ran(goes, daemon(), &words);
        assert!(ran.errors.contains("take it as on"), "{goes:?}: {ran:?}");
    }
    let ran = starts::ran(Goes::Dies, daemon(), &words);
    assert!(ran.errors.contains("no daemon took it"), "{ran:?}");

    let on = || Fake::new().with(STEER, stands(true, "on"));
    let ran = waits(on, &["steer", "on"], Code::NoDaemon);
    assert_eq!(ran.output, "Steer is on already.\n", "{ran:?}");
    assert!(sent(&ran).is_empty(), "{ran:?}");
}
