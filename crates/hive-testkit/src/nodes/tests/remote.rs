//! The lines of the steps that the runner sends to a node, run on this computer through the fake
//! carrier, in a profile of the test.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use serde_json::json;

use super::{device, shell_here, world};
use crate::nodes::carrier::{Carrier, Target};
use crate::nodes::landscape::NodeSystem;
use crate::nodes::remote::{Reach, SHORT_LIMIT, Step, line, shell_of};
use crate::nodes::shell::Unquotable;
use crate::runner::home::Home;

/// The node of the tests, an invented name.
const NODE: &str = "box-e";

/// The system of this computer, as a node's tag says it.
fn system_here() -> NodeSystem {
    match std::env::consts::OS {
        "windows" => NodeSystem::Windows,
        "macos" => NodeSystem::MacOs,
        _ => NodeSystem::Linux,
    }
}

/// The variables that put the root of the selftest of this computer's system under `profile`,
/// and that root.
fn profile(profile: &std::path::Path) -> (Vec<(OsString, OsString)>, PathBuf) {
    let set =
        |name: &str, value: &std::path::Path| (OsString::from(name), value.as_os_str().to_owned());
    match system_here() {
        NodeSystem::Windows => (
            vec![set("LOCALAPPDATA", profile)],
            profile.join("hive-selftest"),
        ),
        NodeSystem::MacOs => (
            vec![set("HOME", profile)],
            profile.join("Library/Caches/hive-selftest"),
        ),
        NodeSystem::Linux | NodeSystem::Wsl => (
            vec![set("XDG_CACHE_HOME", profile), set("HOME", profile)],
            profile.join("hive-selftest"),
        ),
    }
}

/// The clean before a run removes every stage of an earlier run under the root of the selftest,
/// and the clean after it the stage of this run: each removes nothing else, a run of the selftest
/// and a file beside them among it, and each finds a root that is not there and passes. The clean
/// after a run takes the root away with it once nothing else is in it, and nothing above it.
#[test]
fn the_clean_removes_the_stages_and_nothing_else() {
    let home = Home::new("remote-clean").expect("a home");
    let place = home.folder().join("profile with space");
    let (vars, root) = profile(&place);
    let (_world_home, _world, mut carrier) =
        world("remote-clean-world", &json!([device(NODE, true)]), &[]);
    carrier.vars.extend(vars);
    let system = system_here();
    let reach = Reach::Direct(shell_of(system));
    let target = Target {
        name: NODE,
        shell: shell_here(),
    };
    let run = |step: Step| {
        let made = line(&step, system, &reach, "r7").expect("a line");
        let ran = carrier
            .run(&target, &made, SHORT_LIMIT)
            .unwrap_or_else(|failure| panic!("{}: {failure:?}", step.name()));
        assert_eq!(ran.code, 0, "{}: {ran:?}", step.name());
    };
    run(Step::CleanBefore);
    run(Step::CleanAfter);
    assert!(!root.exists(), "a clean made the root");

    for folder in ["stage-r5", "stage-r6 two", "stage-r7", "run-r1", "other"] {
        fs::create_dir_all(root.join(folder).join("inside")).expect("a folder");
    }
    fs::write(root.join("stage-file"), b"kept").expect("a file");
    fs::write(place.join("beside"), b"kept").expect("a file");
    let names = || -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&root)
            .expect("the root reads")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    };
    run(Step::CleanAfter);
    assert_eq!(
        names(),
        ["other", "run-r1", "stage-file", "stage-r5", "stage-r6 two"]
    );
    run(Step::CleanBefore);
    assert_eq!(names(), ["other", "run-r1", "stage-file"]);
    run(Step::CleanAfter);
    assert_eq!(
        names(),
        ["other", "run-r1", "stage-file"],
        "a root that holds anything stays"
    );

    fs::remove_dir_all(&root).expect("the root goes");
    fs::create_dir_all(root.join("stage-r7").join("inside")).expect("a folder");
    run(Step::CleanAfter);
    assert!(
        !root.exists(),
        "the root that the fetch made goes with its last stage"
    );
    assert!(place.join("beside").is_file());
}

/// The step of the selftest ends with the selftest's own code, and with 127 where the binary of the
/// stage did not start, on Windows as with `sh`, so a selftest that never ran never passes. A list
/// of no checks, or with an empty name, is refused for every system and shell alike.
#[test]
fn a_selftest_that_did_not_start_fails_its_step() {
    let home = Home::new("remote-selftest").expect("a home");
    let (vars, root) = profile(&home.folder().join("profile"));
    let (_world_home, _world, mut carrier) =
        world("remote-selftest-world", &json!([device(NODE, true)]), &[]);
    carrier.vars.extend(vars);
    let system = system_here();
    let step = Step::Selftest {
        checks: vec!["setup".to_owned(), "undo".to_owned()],
        within: Duration::from_secs(40),
    };
    let made = line(&step, system, &Reach::Direct(shell_of(system)), "r8").expect("a line");
    let ran = carrier
        .run(
            &Target {
                name: NODE,
                shell: shell_here(),
            },
            &made,
            SHORT_LIMIT,
        )
        .unwrap_or_else(|failure| panic!("the selftest's step: {failure:?}"));
    assert_eq!(ran.code, 127, "{ran:?}");
    assert!(!root.join("stage-r8").exists(), "the step made no stage");

    for system in [
        NodeSystem::Windows,
        NodeSystem::MacOs,
        NodeSystem::Linux,
        NodeSystem::Wsl,
    ] {
        for checks in [Vec::new(), vec!["setup".to_owned(), String::new()]] {
            let step = Step::Selftest {
                checks,
                within: Duration::from_secs(40),
            };
            assert_eq!(
                line(&step, system, &Reach::Direct(shell_of(system)), "r8"),
                Err(Unquotable::Empty),
                "{system:?}: {step:?}"
            );
        }
    }
}

#[test]
fn a_selftest_that_did_not_start_after_a_program_that_passed_fails_its_step() {
    // A profile of the node's shell that ran a program first leaves its code 0 behind it: the
    // step's code is still 127 where the selftest did not start.
    let home = Home::new("remote-selftest-after").expect("a home");
    let (vars, root) = profile(&home.folder().join("profile"));
    let (_world_home, _world, mut carrier) = world(
        "remote-selftest-after-world",
        &json!([device(NODE, true)]),
        &[],
    );
    carrier.vars.extend(vars);
    let system = system_here();
    let step = Step::Selftest {
        checks: vec!["setup".to_owned()],
        within: Duration::from_secs(40),
    };
    let made = line(&step, system, &Reach::Direct(shell_of(system)), "r9").expect("a line");
    let first = if system == NodeSystem::Windows {
        "cmd /c exit 0; "
    } else {
        "true; "
    };
    let ran = carrier
        .run(
            &Target {
                name: NODE,
                shell: shell_here(),
            },
            &format!("{first}{made}"),
            SHORT_LIMIT,
        )
        .unwrap_or_else(|failure| panic!("the selftest's step: {failure:?}"));
    assert_eq!(ran.code, 127, "{ran:?}");
    assert!(!root.join("stage-r9").exists(), "the step made no stage");
}
