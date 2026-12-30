//! The plan of setup and undo for each case, without running a step, and the dry run of the
//! program, which runs none.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use hive::setup::harness::{Again, Look, Profile};
use hive::setup::layout::Layout;
use hive::setup::past::Past;
use hive::setup::record::{FileDone, HarnessDone, LogonDone, PathDone, Record};
use hive::setup::serving::Serving;
use hive::setup::steps::{
    Found, Options, Outcome, Plan, State, Step, last_words, next, next_of_the_harness, plan,
};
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
        recorded: Vec::new(),
        standing: Vec::new(),
        no_limit: Vec::new(),
        unnamed: Vec::new(),
        away: Vec::new(),
        gone: Vec::new(),
        wrong: Vec::new(),
        serving: Serving::Not { before: false },
        in_a_session: None,
        start_refused: false,
        at_the_desktop: true,
        first: None,
        past: Vec::new(),
        entry: None,
        stale: Vec::new(),
        lines_kept: Vec::new(),
        looked: Vec::new(),
        default_home: None,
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
                program: program.clone(),
                other: None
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

/// The daemon that setup finds goes on only where it runs the program at setup's place, in this
/// build: `daemon start` starts none beside it.
#[test]
fn a_daemon_of_another_program_is_stopped_before_anything_is_placed() {
    let stops = |found: &Found| {
        let steps = plan(&Options::default(), found).steps;
        assert_eq!(steps[0], Step::Guard);
        match &steps[1] {
            Step::StopDaemon { program, other } => Some((program.clone(), other.clone())),
            _ => None,
        }
    };
    let other = full(&["work", "elsewhere", "hive"]);
    let mut first = found(false);
    for (serving, stopped) in [
        (Serving::Not { before: true }, None),
        (Serving::Other(other.clone()), Some(Some(other.clone()))),
        (Serving::Unknown, Some(None)),
    ] {
        first.serving = serving;
        let expected = stopped.map(|other| (first.this.clone(), other));
        assert_eq!(stops(&first), expected, "none is installed yet");
    }
    let mut again = found(true);
    again.this = again.layout.program();
    again.this_is_installed = true;
    for (serving, stopped) in [
        (Serving::Ours, None),
        (Serving::Unknown, None),
        (Serving::Other(other.clone()), Some(Some(other.clone()))),
    ] {
        again.serving = serving;
        let expected = stopped.map(|other| (again.layout.program(), other));
        assert_eq!(stops(&again), expected, "setup again from its place");
    }
    let undo = Options {
        undo: true,
        ..Options::default()
    };
    let steps = plan(&undo, &again).steps;
    assert!(
        !steps
            .iter()
            .any(|step| matches!(step, Step::StopDaemon { .. })),
        "undo has a step of its own"
    );
}

/// Setup ends with the commands that come next, by the name of the program alone where a new terminal
/// finds this one and this home by it, and else by the program and the home.
#[test]
fn the_next_commands_name_what_the_terminal_runs() {
    let mut found = found(true);
    let outcome = |path: PathDone| Outcome {
        setup: hive::setup::steps::FORMAT,
        undo: false,
        steps: Vec::new(),
        record: Some(Record {
            path,
            ..record_of(&found, LogonDone::Installed)
        }),
    };
    let (put, none) = (
        outcome(PathDone::WasThere),
        outcome(PathDone::Files { files: Vec::new() }),
    );
    let on = Options::default();
    let off = Options {
        no_path: true,
        ..Options::default()
    };
    let program = found.layout.program().display().to_string();
    let by_name = "in a new terminal: hive doctor says";
    let says = next(&on, &put, &found, true);
    assert!(
        !says.contains(by_name) && says.contains(&program) && says.contains("HIVE_HOME"),
        "a home that a terminal does not take by itself is named: {says}"
    );
    found.layout.default_home = true;
    let says = next(&on, &put, &found, true);
    assert!(
        says.contains(by_name) && says.contains("and hive open shows"),
        "{says}"
    );
    assert!(!says.contains("HIVE_HOME"), "{says}");
    let waits = next(&on, &put, &found, false);
    assert!(
        waits.contains("once the daemon runs hive open"),
        "it waits for a logon at the desktop: {waits}"
    );
    for (options, outcome) in [(&off, &put), (&on, &none)] {
        let says = next(options, outcome, &found, true);
        assert!(
            !says.contains(by_name) && says.contains(&program),
            "no hive is on the path: {says}"
        );
    }
    found.first = Some(full(&["work", "elsewhere", "hive"]));
    let says = next(&on, &put, &found, true);
    assert!(
        !says.contains(by_name) && says.contains(&program),
        "a terminal runs another one: {says}"
    );
}

/// Setup ends with what no step says: a page from before needs a new code where the daemon is
/// another one now, and which other program a terminal finds first.
#[test]
fn the_last_words_name_the_page_and_the_other_program() {
    let options = Options::default();
    let mut found = found(true);
    let code = |found: &Found| {
        let says = last_words(&options, found);
        says.iter().any(|says| {
            says.contains("asks for a new code")
                && says.contains(" open")
                && says.contains("HIVE_HOME")
        })
    };
    for (serving, this_is_installed, anew) in [
        (Serving::Not { before: false }, true, false),
        (Serving::Not { before: true }, true, true),
        (Serving::Ours, true, false),
        (Serving::Ours, false, true),
        (Serving::Other(full(&["work", "elsewhere"])), true, true),
    ] {
        found.this_is_installed = this_is_installed;
        found.serving = serving;
        assert_eq!(code(&found), anew, "{:?}", found.serving);
    }
    found.serving = Serving::Ours;
    found.this_is_installed = true;
    assert!(last_words(&options, &found).is_empty());
    let first = full(&["work", "elsewhere", "hive"]);
    found.first = Some(first.clone());
    let says = last_words(&options, &found);
    assert_eq!(says.len(), 1, "{says:?}");
    for part in [first, found.layout.program(), found.layout.bin.clone()] {
        assert!(says[0].contains(&part.display().to_string()), "{says:?}");
    }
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
            Step::Record,
            Step::RemoveBinary {
                target: program,
                made: record.made.clone(),
                look: Box::new(Look {
                    profiles: vec![profile()],
                    taken: vec![profile()],
                    home: found.layout.home.clone(),
                    default_home: None,
                    unnamed: Vec::new(),
                    away: Vec::new(),
                    leaves: false,
                    again: Again::default(),
                }),
            },
        ]
    );
    let of_the_home = |step: &Step| {
        matches!(
            step,
            Step::Skip {
                step: "remove_home",
                ..
            }
        )
    };
    assert!(
        !plan.steps.iter().any(of_the_home),
        "a home that is not there is not said to be kept"
    );
    let remove_home = Options {
        undo: true,
        remove_home: true,
        ..Options::default()
    };
    let plan = hive::setup::steps::plan(&remove_home, &found);
    assert!(
        matches!(
            &plan.steps[plan.steps.len() - 2..],
            [Step::RemoveHome { .. }, Step::RemoveBinary { .. }]
        ),
        "--remove-home removes the home, and the program goes last of all"
    );
    // An entry of the start at logon that the record does not name goes where it runs this program.
    let mut unnoted = found.clone();
    unnoted.record = Some(Record {
        logon: None,
        ..record.clone()
    });
    for (runs, word) in [
        (None, "stop"),
        (Some(full(&["work", "elsewhere", "hive"])), "stop"),
        (Some(record.program.clone()), "uninstall"),
    ] {
        unnoted.entry = runs;
        let steps = hive::setup::steps::plan(&undo, &unnoted).steps;
        assert!(
            steps
                .iter()
                .any(|step| matches!(step, Step::Child { words: child, .. } if *child == words(&["daemon", word]))),
            "{word}: {steps:?}"
        );
    }
    // The folder that leaves the path is that of the program of the record, whatever the words name.
    let mut moved = found.clone();
    let elsewhere = full(&["work", "elsewhere", "bin"]);
    moved.record = Some(Record {
        program: elsewhere.join("hive"),
        ..record.clone()
    });
    assert!(
        hive::setup::steps::plan(&undo, &moved)
            .steps
            .contains(&Step::RemovePath {
                folder: elsewhere,
                done: record.path.clone()
            })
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
fn undo_takes_each_profile_of_this_program_and_names_what_stands_in_the_way() {
    let part = full(&["work", "part"]);
    let other = full(&["work", "other"]);
    let mut found = found(false);
    found.installed = true;
    found.record = Some(record_of(&found, LogonDone::Started));
    found.recorded = vec![(profile(), Profile::Set)];
    found.profiles = vec![
        (part.clone(), Profile::Part(Vec::new())),
        (
            other.clone(),
            Profile::Other(vec!["/elsewhere/hive".to_owned()]),
        ),
    ];
    let undo = Options {
        undo: true,
        ..Options::default()
    };
    let taken = |found: &Found| -> Vec<Step> {
        plan(&undo, found)
            .steps
            .into_iter()
            .filter(|step| step.name() == "harness")
            .collect()
    };
    let child = |profile: &std::path::Path| Step::Child {
        program: found.layout.program(),
        words: claude(profile, true),
    };
    let steps = taken(&found);
    assert!(
        matches!(&steps[0], Step::Skip { says, .. } if says.contains("another Hive") && says.contains(&other.display().to_string())),
        "{steps:?}"
    );
    assert_eq!(steps[1..], [child(&profile()), child(&part)]);
    let mut empty = found.clone();
    empty.recorded = vec![(profile(), Profile::Clear)];
    let steps = taken(&empty);
    assert!(
        matches!(&steps[0], Step::Skip { says, .. } if says.contains("nothing of Hive's")),
        "{steps:?}"
    );
    assert_eq!(steps[2..], [child(&part)]);
    let mut stands = found.clone();
    stands.standing = vec![(part.clone(), "why".to_owned())];
    assert!(
        matches!(&plan(&undo, &stands).steps[0], Step::Stands { says } if says.starts_with("why, and then run ") && says.contains(" setup --undo")),
        "it is refused before anything is taken back"
    );
    // A record whose profile nothing names stops undo, but where the words leave the profiles, or
    // where the program is gone already.
    let mut nameless = found.clone();
    nameless.unnamed = vec![full(&["home", "setup", "claude", "a-key"])];
    let stops = |options: &Options, found: &Found| {
        let steps = plan(options, found).steps;
        let named = steps.iter().any(|step| match step {
            Step::Stands { says } | Step::Skip { says, .. } => says.contains("a-key"),
            // The last look names it, and keeps the program for it.
            Step::RemoveBinary { look, .. } => look.unnamed == found.unnamed,
            _ => false,
        });
        assert!(named, "the record is named: {steps:?}");
        steps.iter().any(|step| matches!(step, Step::Stands { .. }))
    };
    let leaves = Options {
        no_harness: true,
        ..undo.clone()
    };
    assert!(stops(&undo, &nameless));
    assert!(!stops(&leaves, &nameless));
    nameless.installed = false;
    assert!(!stops(&undo, &nameless));
    // A file that does not read is for the last look, once all else is done.
    let mut unread = found.clone();
    unread.recorded = vec![(profile(), Profile::Unreadable("why".to_owned()))];
    unread.stale = vec![full(&["home", "setup", "claude", "a-key"])];
    let steps = plan(&undo, &unread).steps;
    assert!(!steps.contains(&child(&profile())));
    assert!(steps.contains(&child(&part)), "the others are taken back");
    let look = steps.iter().find_map(|step| match step {
        Step::RemoveBinary { look, .. } => Some(look),
        _ => None,
    });
    let look = look.expect("undo removes the program");
    assert_eq!(look.profiles[..2], [profile(), part.clone()]);
    assert_eq!(
        look.profiles.len(),
        3,
        "another Hive's is looked at as well"
    );
    assert_eq!(look.taken, std::slice::from_ref(&part));
    let at = |name: &str| steps.iter().position(|step| step.name() == name);
    let forgets = steps
        .iter()
        .position(|step| matches!(step, Step::Forget { .. }));
    assert!(forgets < at("record") && at("record") < at("remove_binary"));
    // Without a record and a program no look follows, so the plan says it.
    let mut nothing = unread.clone();
    (nothing.record, nothing.installed) = (None, false);
    nothing.profiles = nothing.recorded.clone();
    assert!(
        plan(&undo, &nothing)
            .steps
            .iter()
            .any(|step| matches!(step, Step::Skip { says, .. } if says.starts_with("why, and")))
    );
    // One of the record that belongs to another Hive now is left, and leaves the record.
    let mut handed = found.clone();
    handed.recorded = vec![(
        profile(),
        Profile::Other(vec!["/elsewhere/hive".to_owned()]),
    )];
    let plan_of = plan(&undo, &handed);
    assert!(!plan_of.steps.contains(&child(&profile())));
    assert_eq!(
        plan_of.record.expect("undo has a record").harness,
        HarnessDone::NotAsked
    );
}

/// Setup lists the past sessions of each profile that it sets up, in a step of its own that says what
/// Hive reads. What the importer refuses is said and no failure, and `--no-import` stands for every
/// later setup.
#[test]
fn setup_lists_the_past_sessions_of_each_profile_and_no_import_stands() {
    let mut found = found(false);
    let (second, third) = (full(&["work", "second"]), full(&["work", "third"]));
    found.profiles.extend([
        (second.clone(), Profile::Clear),
        (third.clone(), Profile::Clear),
    ]);
    let taken = Past::Taken {
        conversations: 12,
        bytes: 34_000_000,
    };
    found.past = vec![
        (profile(), taken),
        (second, Past::Left("why".to_owned())),
        (third, Past::Listed),
    ];
    let of = |options: &Options, found: &Found| {
        let plan = plan(options, found);
        let imports: Vec<Step> = plan
            .steps
            .into_iter()
            .filter(|step| step.name() == "import")
            .collect();
        (imports, plan.record.expect("setup has a record"))
    };
    let (steps, record) = of(&Options::default(), &found);
    let list = &steps[0];
    assert!(
        matches!(list, Step::List { folder, .. } if *folder == profile().join("projects")),
        "{steps:?}"
    );
    let line = list.line(&found.layout, false);
    for part in [
        "12 conversations",
        "34 MB",
        "stay on this machine",
        "--no-import",
    ] {
        assert!(line.contains(part), "{part}: {line}");
    }
    assert!(
        matches!(&steps[1], Step::Skip { says, .. } if says.contains("why") && says.contains(" import transcripts")),
        "{steps:?}"
    );
    assert!(
        matches!(&steps[2], Step::Skip { says, .. } if says.contains("already")),
        "{steps:?}"
    );
    assert_eq!(steps.len(), 3, "{steps:?}");
    assert_eq!(record.import_asked, Some(true));
    assert!(record.listed.is_empty(), "the run names it");

    let left_out = Options {
        no_import: true,
        ..Options::default()
    };
    found.past = Vec::new();
    let (steps, record) = of(&left_out, &found);
    assert!(matches!(&steps[..], [Step::Skip { .. }]), "{steps:?}");
    assert_eq!(record.import_asked, Some(false));
    found.record = Some(record.clone());
    let (steps, again) = of(&Options::default(), &found);
    assert!(matches!(&steps[..], [Step::Skip { .. }]), "{steps:?}");
    assert_eq!(again.import_asked, Some(false), "it stands");

    // What an earlier setup listed goes off with the word, and with undo before the program goes.
    let folders = vec![profile().join("projects")];
    found.record = Some(Record {
        import_asked: Some(true),
        listed: folders.clone(),
        ..record
    });
    let off = Step::Unlist { folders };
    assert!(of(&left_out, &found).0.contains(&off));
    let undo = Options {
        undo: true,
        ..Options::default()
    };
    assert_eq!(of(&undo, &found).0, [off]);
}

/// An entry of the path that is not known for Hive's, as one that stood there before the first setup,
/// is never claimed: the record says so, and undo leaves it and names it last, with a record or none.
#[test]
fn an_entry_of_the_path_that_was_there_before_setup_is_never_claimed() {
    let mut found = found(true);
    found.path = PathDone::WasThere;
    let of_setup = |options: &Options| plan(options, &found).record.expect("a record");
    let left = Options {
        no_path: true,
        ..Options::default()
    };
    assert_eq!(of_setup(&left).path, PathDone::NotAsked);
    let record = of_setup(&Options::default());
    assert_eq!(record.path, PathDone::WasThere);
    let undo = Options {
        undo: true,
        ..Options::default()
    };
    let folder = found.layout.bin.display().to_string();
    for record in [None, Some(record)] {
        let found = Found {
            record,
            path: PathDone::WasThere,
            ..found.clone()
        };
        let steps = plan(&undo, &found).steps;
        assert!(
            !steps
                .iter()
                .any(|step| matches!(step, Step::RemovePath { .. })),
            "{steps:?}"
        );
        assert!(
            matches!(steps.last(), Some(Step::Skip { step: "remove_path", says }) if says.contains(&folder)),
            "{steps:?}"
        );
    }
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
        format!(" setup claude --config-dir \"{work}\""),
    ] {
        assert!(next.contains(&part), "{part}: {next}");
    }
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
    let missing = test.folder().join("no-profile");
    let words = words.map(|word| {
        if word == profile_text {
            missing.to_str().expect("text")
        } else {
            word
        }
    });
    let lines = String::from_utf8(run(program, words, &home, &missing).stdout).expect("text");
    let passed = lines
        .lines()
        .find(|line| line.contains("no folder of a profile"))
        .expect("the profile that is not there is said");
    assert!(passed.starts_with("hive setup: "), "{passed}");
    assert!(lines.contains("hive setup would: "), "{lines}");
}
