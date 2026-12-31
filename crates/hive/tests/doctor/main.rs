//! `hive doctor` on installs of the test: a clean one, which is green, the twenty seeded faults
//! of the ticket ([`faults`]), each with the finding that the doctor must give and with its advice
//! followed, the first day of a person whose Claude Code comes after Hive ([`first_day`]), the
//! hooks of the tools that Hive replaces ([`leftover`]), the setting steer ([`steer`]), an allowed
//! text without a yes of the person ([`allowed`]), and the rules of the doctor, that it changes nothing and that its JSON is format 1.
//!
//! An install is made in folders of the test alone ([`seeded::Clean`]): the person's path,
//! profile, logon entries and configuration of Claude Code are never read for a fact of the test,
//! and never written. On Windows the program itself, which three tests here start, asks the key of the
//! user for a policy of Claude Code: they take whatever the check of the hooks says of it. Where an install needs a running daemon, the daemon of this build serves its
//! home, as the tests of the test kit start it, and stops when the install drops.

mod allowed;
mod faults;
mod first_day;
mod leftover;
mod lost;
mod record;
mod seeded;
mod steer;

use std::collections::BTreeSet;
use std::path::Path;

use hive::doctor::checks::{self, system};
use hive::doctor::report::{Id, State};
use hive_core::place::System;
use serde_json::Value;

use seeded::{Clean, Pretender, Put, listing};

/// The checks that warn on a clean install of a test: no logon entry, since a test installs none,
/// and no web UI, since a build without the web UI serves none.
const WARN_ON_A_CLEAN_INSTALL: [Id; 2] = [Id::Logon, Id::Web];

#[test]
fn a_clean_home_is_green() {
    let clean = Clean::new(true, Put::Linked);
    let report = clean.report();
    assert!(report.green, "{}", report.text());
    for check in &report.checks {
        assert!(
            check.state != State::Warn || WARN_ON_A_CLEAN_INSTALL.contains(&check.id),
            "{} warns on a clean install: {}",
            check.id,
            check.says
        );
    }
    let ids: Vec<Id> = report.checks.iter().map(|check| check.id).collect();
    assert_eq!(ids, Id::ALL, "each check once, in the order of the ids");
    let passed = |id: Id| {
        report
            .checks
            .iter()
            .any(|check| check.id == id && check.state == State::Pass)
    };
    for id in [
        Id::Binary,
        Id::Home,
        Id::Database,
        Id::Bodies,
        Id::Spool,
        Id::Vault,
        Id::Daemon,
        Id::Roundtrip,
        Id::Hooks,
        Id::Import,
        Id::Clock,
        Id::Proxy,
    ] {
        assert!(
            passed(id),
            "{id} passes on a clean install: {}",
            report.text()
        );
    }
}

/// Whether a path is one that the daemon of the install writes in its home `home` while it runs,
/// which the doctor does not: its database; the files of its standard output and error; the file that keeps its
/// port (`daemon.json`), which it writes once it listens, after the test may have listed the home;
/// the file that keeps the checkouts (`checkouts.json`), which a scan writes, the first one also after the test
/// may have listed the home, with the names beside it under which it is written (`.new`) and set aside (`.broken`);
/// its record of the hooks that it took (`taken`), which the probe of the roundtrip adds a line to;
/// and the spool of the hooks, where the shim keeps the probe as it keeps a hook that the daemon
/// did not answer within its wait, which a loaded machine makes, and which the daemon drains.
fn the_daemons_own(home: &Path, path: &Path) -> bool {
    path.parent() == Some(home)
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                name.starts_with(hive_store::sqlite::FILE)
                    || name.starts_with(hive::daemon::kept::KEPT_FILE)
                    || name.starts_with(hive::daemon::defined::CHECKOUTS_FILE)
                    || name == "daemon.out"
                    || name == "daemon.err"
                    || name == hive::daemon::taken::TAKEN
                    || name == hive::daemon::spool::SPOOL
            })
}

#[test]
fn the_doctor_changes_nothing() {
    for serving in [false, true] {
        let clean = Clean::new(serving, Put::Linked);
        let home = clean.home();
        let daemons = |path: &Path| the_daemons_own(&home, path);
        let left_out: &dyn Fn(&Path) -> bool = if serving { &daemons } else { &|_| false };
        let before = listing(&clean.folders(), left_out);
        let report = clean.report();
        let (code, output, errors) = clean.command(&[]);
        assert!(code.is_some(), "hive doctor ends: {errors}");
        let (json_code, json, _) = clean.command(&["--json"]);
        let after = listing(&clean.folders(), left_out);
        let changed: Vec<String> = before
            .keys()
            .chain(after.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|path| before.get(*path) != after.get(*path))
            .map(|path| path.display().to_string())
            .collect();
        assert!(
            changed.is_empty(),
            "with the daemon {}, the doctor changed {changed:?}\n{}\n{output}\n{json}",
            if serving { "serving" } else { "not serving" },
            report.text()
        );
        // Each run is held to its own report: on a machine under load the hook of one may take longer
        // than the harness gives it, and that of the other not.
        let green = output.lines().any(|line| line.starts_with("green: "));
        assert_eq!(code == Some(0), green, "{output}");
        let green = json.contains("\"green\":true");
        assert_eq!(json_code == Some(0), green, "{json}");
    }
}

#[test]
fn the_doctor_calls_nothing_beyond_the_loopback() {
    let mut clean = Clean::new(true, Put::Linked);
    // A proxy on the loopback that each variable of a proxy names: a call that went through a
    // proxy, to a place beyond the loopback, would come to it.
    let proxy = Pretender::start().expect("a proxy of the test");
    let address = format!("http://127.0.0.1:{}", proxy.port());
    for name in seeded::NOT_INHERITED
        .iter()
        .filter(|name| name.ends_with("_PROXY") || name.ends_with("_proxy"))
    {
        if !name.eq_ignore_ascii_case("NO_PROXY") {
            clean.machine.set(name, &address);
        }
    }
    let report = clean.report();
    let (code, output, errors) = clean.command(&[]);
    assert!(code.is_some(), "hive doctor ends: {errors}");
    assert_eq!(
        proxy.heard(),
        0,
        "the doctor called through the proxy\n{}\n{output}",
        report.text()
    );
}

#[test]
fn json_is_format_1() {
    let clean = Clean::new(true, Put::Linked);
    let (code, output, errors) = clean.command(&["--json"]);
    assert!(
        output.ends_with('\n') && output.lines().count() == 1,
        "one line: {output}"
    );
    let report: Value = serde_json::from_str(&output).expect("the output reads as JSON");
    let keys: BTreeSet<&str> = report
        .as_object()
        .expect("an object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        BTreeSet::from(["doctor", "hive", "system", "green", "checks"]),
        "{output}"
    );
    assert_eq!(report["doctor"], 1);
    assert_eq!(report["hive"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        report["system"],
        serde_json::to_value(System::here()).expect("a system")
    );
    let green = report["green"].as_bool().expect("green is true or false");
    assert_eq!(code, Some(if green { 0 } else { 1 }), "{output}\n{errors}");
    let mut ids = Vec::new();
    for check in report["checks"].as_array().expect("the checks") {
        let fields: BTreeSet<&str> = check
            .as_object()
            .expect("a check is an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert!(
            fields.is_subset(&BTreeSet::from(["id", "state", "says", "advice"]))
                && fields.is_superset(&BTreeSet::from(["id", "state", "says"])),
            "{check}"
        );
        let state = check["state"].as_str().expect("a state");
        assert!(["pass", "skip", "warn", "fail"].contains(&state), "{check}");
        assert!(
            check.get("advice").is_none() || state != "pass",
            "a pass gives no advice: {check}"
        );
        ids.push(check["id"].as_str().expect("an id").to_owned());
    }
    let all: Vec<String> = Id::ALL.iter().map(ToString::to_string).collect();
    assert_eq!(ids, all, "each check once, in the order of the ids");
    let (_, only, _) = clean.command(&["--json", "--only", "clock", "--only", "binary"]);
    let only: Value = serde_json::from_str(&only).expect("the output reads as JSON");
    let named: Vec<&str> = only["checks"]
        .as_array()
        .expect("the checks")
        .iter()
        .filter_map(|check| check["id"].as_str())
        .collect();
    assert_eq!(
        named,
        ["binary", "clock"],
        "--only runs the checks named, in the order of the ids"
    );
}

#[test]
fn long_paths_off_warns() {
    let mut clean = Clean::new(false, Put::Linked);
    clean.machine.long_paths = Some(0);
    let check = system::long_paths(&clean.given(), &[]);
    let state = if System::here() == System::Windows {
        State::Warn
    } else {
        State::Skip
    };
    assert_eq!(check.state, state, "{check:?}");
}

#[test]
fn logon_naming_another_program_fails() {
    if !seeded::logon_tests() {
        return;
    }
    let clean = Clean::new(false, Put::Linked);
    // The entry of the home names another program: a copy of this build in another folder.
    let other = clean.folder().join("other");
    std::fs::create_dir_all(&other).expect("another folder");
    let program = other.join(clean.program.file_name().expect("a name"));
    std::fs::copy(seeded::hive(), &program).expect("another program");
    let installed = std::process::Command::new(&program)
        .args(["daemon", "install"])
        .env("HIVE_HOME", clean.home())
        .status()
        .expect("hive daemon install runs");
    assert!(installed.success(), "hive daemon install");
    let check = checks::install::logon(&clean.given(), &[]);
    let uninstalled = std::process::Command::new(&program)
        .args(["daemon", "uninstall"])
        .env("HIVE_HOME", clean.home())
        .status()
        .expect("hive daemon uninstall runs");
    assert!(
        uninstalled.success(),
        "hive daemon uninstall restores the entries"
    );
    assert_eq!(check.state, State::Fail, "{check:?}");
    assert!(
        check.says.contains(&program.display().to_string()),
        "{check:?}"
    );
}
