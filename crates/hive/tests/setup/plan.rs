//! The plan of setup and undo for each case, without running a step, and the dry run of the
//! program, which runs none.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use hive::setup::harness::Profile;
use hive::setup::layout::Layout;
use hive::setup::record::{FileDone, HarnessDone, LogonDone, PathDone, Record};
use hive::setup::steps::{Found, Options, Outcome, Plan, State, Step, next_of_the_harness, plan};
use hive_core::place::System;
use hive_testkit::runner::home::Home;

use crate::{listed, run, said};

/// A full path of this system for an invented folder.
fn full(parts: &[&str]) -> PathBuf {
    let root = if cfg!(windows) { r"C:\" } else { "/" };
    parts
        .iter()
        .fold(PathBuf::from(root), |path, part| path.join(part))
}

/// The profile of the tests.
fn profile() -> PathBuf {
    full(&["work", "profile"])
}

/// What setup finds under a prefix of the test, on Linux, with one profile that is clear.
fn found(installed: bool) -> Found {
    let layout =
        Layout::under(System::Linux, &full(&["work", "prefix"]), None).expect("a full path");
    Found {
        this: full(&["work", "download", "hive"]),
        installed,
        this_is_installed: false,
        logon: true,
        elevated: false,
        home_exists: installed,
        database: installed,
        unproven: hive::setup::made::Unproven::default(),
        missing: Vec::new(),
        record: None,
        profiles: vec![(profile(), Profile::Clear)],
        path: PathDone::NotAsked,
        layout,
    }
}

/// The words of a child.
fn words(words: &[&str]) -> Vec<OsString> {
    words.iter().map(OsString::from).collect()
}

/// The words of `hive setup claude` for a profile.
fn claude(profile: &Path, undo: bool) -> Vec<OsString> {
    let mut said = words(&["setup", "claude"]);
    if undo {
        said.push("--undo".into());
    }
    said.extend([
        OsString::from("--config-dir"),
        profile.as_os_str().to_owned(),
    ]);
    said
}

/// The steps of a plan without the steps that only say something.
fn done(plan: &Plan) -> Vec<Step> {
    plan.steps
        .iter()
        .filter(|step| !matches!(step, Step::Skip { .. }))
        .cloned()
        .collect()
}

/// The record of a setup under the prefix of the tests that did every part.
fn record_of(found: &Found, logon: LogonDone) -> Record {
    let mut record = Record::new(found.layout.prefix.clone(), found.layout.program());
    record.made = vec![found.layout.bin.clone()];
    record.made_home = true;
    record.path = PathDone::Files {
        files: vec![FileDone {
            file: full(&["work", "user", ".profile"]),
            made: false,
        }],
    };
    record.logon = Some(logon);
    record.harness = HarnessDone::Claude {
        profiles: vec![profile()],
    };
    record
}

#[test]
fn a_first_setup_guards_places_adds_starts_and_sets_up_the_harness_in_that_order() {
    let found = found(false);
    let program = found.layout.program();
    let plan = plan(&Options::default(), &found);
    assert_eq!(
        plan.steps,
        [
            Step::Guard,
            Step::PlaceBinary {
                source: found.this.clone(),
                target: program.clone()
            },
            Step::AddPath {
                folder: found.layout.bin.clone()
            },
            Step::Child {
                program: program.clone(),
                words: words(&["daemon", "install"])
            },
            Step::Child {
                program,
                words: claude(&profile(), false)
            },
            Step::Record,
        ]
    );
    let record = plan.record.expect("setup starts from a record");
    assert!(record.made_home, "the home is not there, so setup makes it");
    assert_eq!(
        record.harness,
        HarnessDone::NotAsked,
        "the profile is noted once it is set up"
    );
}

#[test]
fn a_profile_is_set_up_only_where_it_does_not_hold_hive_for_this_program() {
    let mut found = found(false);
    let program = found.layout.program();
    let other = full(&["work", "other-profile"]);
    let missing = full(&["work", "missing-profile"]);
    found.profiles = vec![
        (profile(), Profile::Set),
        (
            other.clone(),
            Profile::Other(vec!["/elsewhere/hive".to_owned()]),
        ),
        (missing.clone(), Profile::NoFolder),
    ];
    let plan = plan(&Options::default(), &found);
    let harness: Vec<Step> = plan
        .steps
        .iter()
        .filter(|step| step.name() == "harness")
        .cloned()
        .collect();
    assert!(matches!(&harness[0], Step::Skip { says, .. } if says.contains("already")));
    assert_eq!(
        harness[1..3],
        [
            Step::Child {
                program: program.clone(),
                words: claude(&other, true)
            },
            Step::Child {
                program,
                words: claude(&other, false)
            },
        ],
        "a profile with Hive's entries of another program is undone first"
    );
    assert!(matches!(&harness[3], Step::Skip { says, .. } if says.contains("no folder")));
    assert_eq!(
        plan.record.expect("a record").harness,
        HarnessDone::Claude {
            profiles: vec![profile()]
        },
        "a profile that is set up already is in the record, for undo"
    );
    let no_harness = Options {
        no_harness: true,
        no_path: true,
        ..Options::default()
    };
    let plan = hive::setup::steps::plan(&no_harness, &found);
    assert!(
        !done(&plan)
            .iter()
            .any(|step| matches!(step, Step::AddPath { .. }) || step.name() == "harness"),
        "--no-path and --no-harness leave the path and the profiles"
    );
}

#[test]
fn an_upgrade_stops_the_daemon_through_the_installed_binary_before_it_replaces_it() {
    let found = found(true);
    let program = found.layout.program();
    let steps = plan(&Options::default(), &found).steps;
    assert_eq!(
        steps[..3],
        [
            Step::Guard,
            Step::StopDaemon {
                program: program.clone()
            },
            Step::PlaceBinary {
                source: found.this.clone(),
                target: program
            },
        ]
    );
    let mut again = found;
    again.this = again.layout.program();
    again.this_is_installed = true;
    let steps = plan(&Options::default(), &again).steps;
    assert!(
        !steps
            .iter()
            .any(|step| matches!(step, Step::StopDaemon { .. })),
        "setup run again from the installed binary does not stop its daemon"
    );
}

#[test]
fn undo_takes_back_each_part_in_the_other_order_and_keeps_the_home() {
    let mut found = found(true);
    let record = record_of(&found, LogonDone::Installed);
    found.record = Some(record.clone());
    let program = found.layout.program();
    let undo = Options {
        undo: true,
        ..Options::default()
    };
    let plan = plan(&undo, &found);
    assert_eq!(
        done(&plan),
        [
            Step::Child {
                program: program.clone(),
                words: claude(&profile(), true)
            },
            Step::Child {
                program: program.clone(),
                words: words(&["daemon", "uninstall"])
            },
            Step::RemovePath {
                folder: found.layout.bin.clone(),
                done: record.path.clone()
            },
            Step::RemoveBinary {
                target: program,
                made: record.made.clone()
            },
            Step::Record,
        ]
    );
    assert!(
        matches!(plan.steps.last(), Some(Step::Skip { step: "remove_home", says }) if says.contains("is kept")),
        "undo keeps the home and says where it is"
    );
    let remove_home = Options {
        undo: true,
        remove_home: true,
        ..Options::default()
    };
    let plan = hive::setup::steps::plan(&remove_home, &found);
    assert!(
        matches!(plan.steps.last(), Some(Step::RemoveHome { .. })),
        "--remove-home removes the home last"
    );
    let differing = Options {
        undo: true,
        no_path: true,
        no_logon: true,
        ..Options::default()
    };
    let plan = hive::setup::steps::plan(&differing, &found);
    let said: Vec<&Step> = plan
        .steps
        .iter()
        .filter(|step| step.name() == "words")
        .collect();
    assert_eq!(
        said.len(),
        2,
        "each word that differs from the record is said"
    );
    assert!(
        plan.steps
            .iter()
            .any(|step| matches!(step, Step::RemovePath { .. })),
        "the record decides"
    );
}

#[test]
fn no_logon_starts_the_daemon_once() {
    let found = found(false);
    let no_logon = Options {
        no_logon: true,
        ..Options::default()
    };
    let daemon: Vec<Step> = plan(&no_logon, &found)
        .steps
        .into_iter()
        .filter(|step| matches!(step, Step::Child { words, .. } if words[0] == "daemon"))
        .collect();
    assert_eq!(
        daemon,
        [Step::Child {
            program: found.layout.program(),
            words: words(&["daemon", "start"])
        }]
    );
    let mut unreached = found.clone();
    unreached.logon = false;
    let steps = plan(&Options::default(), &unreached).steps;
    assert!(
        steps.contains(&Step::Child {
            program: found.layout.program(),
            words: words(&["daemon", "start"])
        }),
        "a session that reaches no start at logon starts the daemon once"
    );
    assert!(
        steps
            .iter()
            .any(|step| matches!(step, Step::Skip { step: "logon", .. })),
        "and says why"
    );
    let mut started = found;
    started.installed = true;
    started.record = Some(record_of(&started, LogonDone::Started));
    let undo = Options {
        undo: true,
        ..Options::default()
    };
    assert!(
        plan(&undo, &started).steps.contains(&Step::Child {
            program: started.layout.program(),
            words: words(&["daemon", "stop"])
        }),
        "undo stops the daemon that setup started"
    );
}

#[test]
fn undo_without_a_record_works_from_the_layout() {
    let mut found = found(false);
    found.profiles = vec![
        (profile(), Profile::Set),
        (full(&["work", "clear"]), Profile::Clear),
    ];
    found.path = PathDone::Files {
        files: vec![FileDone {
            file: full(&["work", "user", ".profile"]),
            made: false,
        }],
    };
    let undo = Options {
        undo: true,
        ..Options::default()
    };
    let plan = plan(&undo, &found);
    assert_eq!(
        done(&plan),
        [
            Step::Child {
                program: found.this.clone(),
                words: claude(&profile(), true)
            },
            Step::Child {
                program: found.this.clone(),
                words: words(&["daemon", "uninstall"])
            },
            Step::RemovePath {
                folder: found.layout.bin.clone(),
                done: found.path.clone()
            },
            Step::Record,
        ],
        "with no installed program, the children run from this one, and no program is removed"
    );
    assert!(
        plan.steps.iter().any(
            |step| matches!(step, Step::Skip { step: "remove_binary", says } if says.contains("no program is installed"))
        ),
        "and says so"
    );
    assert_eq!(plan.record, None, "undo without a record writes none");
    let mut unreached = found;
    unreached.logon = false;
    assert!(
        hive::setup::steps::plan(&undo, &unreached)
            .steps
            .contains(&Step::Child {
                program: unreached.this.clone(),
                words: words(&["daemon", "stop"])
            }),
        "a session that reaches no start at logon stops the daemon and removes no entry"
    );
}

#[test]
fn dry_run_prints_the_steps_and_does_nothing() {
    let test = Home::new("setup-dry-run").expect("a folder of the test");
    let prefix = test.folder().join("prefix");
    let profile = test.folder().join("profile");
    std::fs::create_dir_all(&profile).expect("the profile is made");
    std::fs::write(profile.join("settings.json"), b"{\"model\": \"a model\"}\n")
        .expect("the settings are written");
    let home = test.folder().join("home");
    let before = listed(test.folder());
    let program = Path::new(env!("CARGO_BIN_EXE_hive"));
    let prefix_text = prefix.to_str().expect("text");
    let profile_text = profile.to_str().expect("text");
    let words = [
        "setup",
        "--prefix",
        prefix_text,
        "--no-path",
        "--config-dir",
        profile_text,
        "--dry-run",
    ];
    let text = run(program, words, &home, &profile);
    assert_eq!(text.status.code(), Some(0), "{}", said(&text));
    let lines = String::from_utf8(text.stdout).expect("text");
    assert!(
        lines.starts_with("hive setup would: refuse a database"),
        "{lines}"
    );
    assert!(lines.contains("daemon install"), "{lines}");
    assert!(lines.contains("setup claude --config-dir"), "{lines}");
    let json = run(program, words.iter().chain(&["--json"]), &home, &profile);
    assert_eq!(json.status.code(), Some(0), "{}", said(&json));
    let outcome: Outcome = serde_json::from_slice(&json.stdout).expect("the outcome is JSON");
    assert!(!outcome.undo);
    assert_eq!(outcome.steps[0].step, "guard");
    assert!(
        outcome
            .steps
            .iter()
            .all(|ran| matches!(ran.state, State::Planned | State::Skipped)),
        "{outcome:?}"
    );
    assert_eq!(listed(test.folder()), before, "a dry run writes nothing");
}

#[test]
fn the_next_step_names_the_profile_and_how_claude_code_makes_it() {
    let mut found = found(false);
    let work = full(&["work", "a profile"]);
    found.profiles = vec![(work.clone(), Profile::NoFolder)];
    let options = Options {
        profiles: vec![work.clone()],
        ..Options::default()
    };
    let next = next_of_the_harness(&options, &found).expect("a next step");
    let work = work.display();
    for part in [
        format!("CLAUDE_CONFIG_DIR set to {work}"),
        format!("hive setup claude --config-dir \"{work}\""),
    ] {
        assert!(next.contains(&part), "{part}: {next}");
    }
}
