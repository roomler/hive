//! The hooks of the tools that Hive replaces, seeded beside Hive's own in the settings of an
//! install: `hive doctor` names each, with its file and its point, and changes nothing. The tools
//! are invented.

use std::collections::BTreeSet;
use std::fs;

use hive::doctor::leftover::list::FILE;
use hive::doctor::leftover::tools::Tool;
use hive::doctor::report::{Id, State};
use serde_json::{Value, json};

use super::seeded::{Clean, Put};

/// The check, as `--only` names it.
const CHECK: &str = "harness.claude-code.leftover";

/// What `hive doctor --json` says of the check alone.
fn asked(clean: &Clean) -> Value {
    let (_, output, errors) = clean.command(&["--json", "--only", CHECK]);
    let report: Value =
        serde_json::from_str(&output).unwrap_or_else(|error| panic!("{error}: {output}\n{errors}"));
    assert_eq!(report["checks"][0]["id"], CHECK, "{output}");
    report["checks"][0].clone()
}

#[test]
fn each_seeded_leftover_hook_is_reported_beside_hives() {
    let clean = Clean::new(false, Put::Linked);
    let settings = clean.profile.join("settings.json");
    let before = fs::read(&settings).expect("the settings of the install");
    let mut seeded: Value = serde_json::from_slice(&before).expect("JSON");
    let hooks = seeded["hooks"].as_object_mut().expect("Hive's hooks");
    let points: Vec<String> = hooks.keys().cloned().collect();
    let mut list = String::new();
    for (tool, point) in Tool::ALL.into_iter().zip(&points) {
        let script = format!("example-{}.mjs", tool.key());
        list.push_str(&format!("[{}]\nprograms = [\"{script}\"]\n", tool.key()));
        hooks[point].as_array_mut().expect("groups").push(json!({
            "hooks": [{ "type": "command", "command": format!("node \"/invented/{script}\"") }]
        }));
    }
    fs::write(&settings, seeded.to_string()).expect("the seeded settings");

    let untold = asked(&clean);
    assert_eq!(untold["state"], "skip", "without the list nothing is told");

    fs::write(clean.home().join(FILE), list).expect("the list of the test");
    let told = asked(&clean);
    let says = told["says"].as_str().expect("what it says");
    let begins = format!("{} holds ", settings.display());
    let named: BTreeSet<&str> = says
        .split("; ")
        .filter_map(|part| part.strip_prefix(&begins))
        .collect();
    assert_eq!(named.len(), Tool::ALL.len(), "{says}");
    for (tool, point) in Tool::ALL.into_iter().zip(&points) {
        let wanted = format!("{} (example-{}.mjs) at {point}: ", tool.words(), tool.key());
        assert!(
            named.iter().any(|part| part.starts_with(&wanted)),
            "{wanted}: {says}"
        );
    }
    assert_eq!(
        fs::read(&settings).expect("the settings"),
        seeded.to_string().into_bytes(),
        "the doctor changed the settings"
    );

    // The entries are taken out again, and none is named.
    fs::write(&settings, &before).expect("the settings of before");
    let gone = asked(&clean);
    assert_eq!(gone["state"], "pass", "{gone}");
    assert!(
        !gone["says"]
            .as_str()
            .expect("what it says")
            .contains(" holds "),
        "{gone}"
    );
}

#[test]
fn a_clean_install_has_no_list_and_the_check_says_how_to_write_one() {
    let clean = Clean::new(false, Put::Linked);
    let report = clean.report();
    let check = report
        .checks
        .iter()
        .find(|check| check.id == Id::Leftover)
        .expect("the check runs");
    assert_eq!(check.state, State::Skip, "{check:?}");
    assert!(check.says.contains(FILE), "{}", check.says);
}
