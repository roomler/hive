//! The last look of undo, over drawn layouts: one or two homes, one or two programs, the hooks as
//! commands or over HTTP, settings that read and settings that do not. Whatever stands there, undo
//! leaves no settings that run a program that is gone, changes no byte of what is not its own, and a
//! second undo ends as the first.
//!
//! A layout is made without a daemon: the ids of a home are written by the test, `hive setup claude`
//! of the program of the layout writes each profile, and the test writes the record of setup.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use hive::setup::record::{self, HarnessDone, PathDone, Record};
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{NodeId, PersonId, ProjectId, RANDOM_BYTES};
use hive_core::time::Timestamp;
use hive_store::sqlite::SqliteStore;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_testkit::runner::home::Home;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use serde_json::{Value, json};

use super::{run, said, starts};

/// The settings of a person before Hive.
const BEFORE: &str = "{\n  \"model\": \"a model\"\n}\n";

/// The name of the program.
const HIVE: &str = if cfg!(windows) { "hive.exe" } else { "hive" };

/// Whose the entries of the second profile are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Of {
    /// The home that undo runs for.
    This,
    /// Another home, which stands.
    Other,
    /// Another home, which is not there, and may be away for now.
    Gone,
}

/// How the settings of the second profile are found.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Form {
    Plain,
    /// With a byte order mark, which reads.
    Marked,
    /// With a comment.
    Commented,
    /// In UTF-16.
    Wide,
    /// As a folder, which does not open as a file.
    Closed,
}

impl Form {
    fn reads(self) -> bool {
        matches!(self, Self::Plain | Self::Marked)
    }
}

/// The second profile of a layout. The first is always one of the record that holds this Hive's
/// entries.
#[derive(Clone, Copy, Debug)]
struct Drawn {
    of: Of,
    /// Whether its entries name the program that undo removes, and not another one.
    same_program: bool,
    /// Whether its hooks are of the form over HTTP, but for the one of the start.
    http: bool,
    /// Whether the person put a status line of their own in the place of Hive's.
    own_line: bool,
    form: Form,
    /// Whether the record names the profile, and not the environment.
    recorded: bool,
    /// Whether undo is given `--no-harness`, which leaves a profile that the record does not name.
    leaves: bool,
}

fn drawn() -> impl Strategy<Value = Drawn> {
    (
        prop_oneof![Just(Of::This), Just(Of::Other), Just(Of::Gone)],
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        prop_oneof![
            3 => Just(Form::Plain),
            1 => Just(Form::Marked),
            1 => Just(Form::Commented),
            1 => Just(Form::Wide),
            1 => Just(Form::Closed),
        ],
        any::<bool>(),
        any::<bool>(),
    )
        .prop_map(
            |(of, same_program, http, own_line, form, recorded, leaves)| Drawn {
                of,
                same_program,
                http,
                own_line,
                form,
                recorded,
                leaves,
            },
        )
}

/// Two copies of the program of this build, which are two files, for the layouts to link.
struct Copies {
    test: Home,
}

impl Copies {
    fn new() -> Self {
        let test = Home::new("setup-look-copies").expect("a folder of the test");
        for name in ["one", "two"] {
            let _starts = starts();
            fs::copy(env!("CARGO_BIN_EXE_hive"), test.folder().join(name)).expect("a copy");
        }
        Self { test }
    }

    /// Puts one of them at `program`.
    fn put(&self, name: &str, program: &Path) {
        fs::create_dir_all(program.parent().expect("a folder")).expect("the folder of a program");
        let copy = self.test.folder().join(name);
        if fs::hard_link(&copy, program).is_err() {
            let _starts = starts();
            fs::copy(&copy, program).expect("a program");
        }
    }
}

/// A home with the ids that its daemon makes at its first start.
fn home_with_ids(home: &Path, tag: u8) {
    fs::create_dir_all(home).expect("a home");
    let at = Timestamp::from_unix_millis(1_893_456_000_000).expect("a time");
    let ids = hive_store::ingest::Home {
        node: NodeId::new(at, [tag; RANDOM_BYTES]),
        person: PersonId::new(at, [tag + 1; RANDOM_BYTES]),
        unfiled: ProjectId::new(at, [tag + 2; RANDOM_BYTES]),
    };
    hive::daemon::ids::write_ids(home, &ids).expect("the ids of a home");
}

/// Makes the database of a home, as its daemon does.
fn database(home: &Path) {
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(5))
        .expect("a seeded source never fails");
    SqliteStore::open(home, made, &Roots::default(), Pause::none())
        .expect("the store opens")
        .store
        .close()
        .expect("the store closes");
}

/// Turns the hooks of the settings, but for the one of the start, into the form over HTTP.
fn over_http(file: &Path) {
    let mut settings: Value =
        serde_json::from_slice(&fs::read(file).expect("the settings")).expect("JSON");
    for (point, groups) in settings["hooks"].as_object_mut().expect("hooks") {
        if point != "SessionStart" {
            *groups = json!([{"hooks": [
                {
                    "type": "http",
                    "url": "http://127.0.0.1:1/hooks/claude-code",
                    "headers": {"Authorization": "Bearer an-invented-key-of-forty-three-characters-0"}
                }
            ]}]);
        }
    }
    fs::write(file, settings.to_string()).expect("the settings");
}

/// Whether the text, of any form, names the program, in either spelling of its path.
fn names(bytes: &[u8], program: &Path) -> bool {
    let text: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != 0).collect();
    let plain = |text: &str| text.replace("\\\\", "/").replace('\\', "/");
    plain(&String::from_utf8_lossy(&text)).contains(&plain(&program.display().to_string()))
}

/// One layout on the disk.
struct Layout {
    test: Home,
    program: PathBuf,
    /// The second profile, and the first.
    second: PathBuf,
    first: PathBuf,
}

impl Layout {
    fn new(copies: &Copies, drawn: Drawn) -> Self {
        let test = Home::new("setup-look").expect("a folder of the test");
        let at = |name: &str| test.folder().join(name);
        let program = at("prefix").join("bin").join(HIVE);
        let elsewhere = at("elsewhere").join(HIVE);
        copies.put("one", &program);
        copies.put("two", &elsewhere);
        let (home, other) = (at("prefix").join("home"), at("other"));
        home_with_ids(&home, 1);
        home_with_ids(&other, 4);
        let (first, second) = (at("first"), at("second"));
        for profile in [&first, &second] {
            fs::create_dir_all(profile).expect("a profile");
            fs::write(profile.join("settings.json"), BEFORE).expect("the settings");
        }
        let set_up = |program: &Path, home: &Path, profile: &Path| {
            let words = ["setup", "claude"];
            let ran = run(program, words, home, profile);
            assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
        };
        set_up(&program, &home, &first);
        let runs = if drawn.same_program {
            &program
        } else {
            &elsewhere
        };
        let of = if drawn.of == Of::This { &home } else { &other };
        set_up(runs, of, &second);
        let file = second.join("settings.json");
        if drawn.http {
            let wrote = fs::read(&file).expect("the settings");
            over_http(&file);
            // Block B12's record holds what its setup wrote, which names the key of the profile.
            for entry in fs::read_dir(of.join("setup").join("claude")).expect("the records") {
                let after = entry.expect("a record").path().join("after.json");
                if fs::read(&after).expect("a record") == wrote {
                    over_http(&after);
                }
            }
        }
        if drawn.own_line {
            let mut settings: Value =
                serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
            settings["statusLine"] = json!({"type": "command", "command": "mine"});
            fs::write(&file, settings.to_string()).expect("the settings");
        }
        if drawn.of == Of::Gone {
            fs::remove_dir_all(&other).expect("the other home goes");
        }
        let whole = fs::read(&file).expect("the settings");
        match drawn.form {
            Form::Plain => {}
            Form::Marked => {
                fs::write(&file, [&b"\xEF\xBB\xBF"[..], &whole].concat()).expect("the settings");
            }
            Form::Commented => {
                fs::write(&file, [&b"// mine\n"[..], &whole].concat()).expect("the settings");
            }
            Form::Wide => {
                let text = String::from_utf8(whole).expect("text");
                let wide: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
                fs::write(&file, wide).expect("the settings");
            }
            Form::Closed => {
                fs::rename(&file, second.join("before")).expect("the settings go");
                fs::create_dir(&file).expect("a folder in their place");
            }
        }
        let mut profiles = vec![first.clone()];
        if drawn.recorded {
            profiles.push(second.clone());
        }
        let record = Record {
            setup: record::FORMAT,
            hive: "0.0.0".to_owned(),
            prefix: Some(at("prefix")),
            program: program.clone(),
            made: Vec::new(),
            made_home: false,
            path: PathDone::NotAsked,
            logon: None,
            harness: HarnessDone::Claude { profiles },
            harness_asked: Some(true),
            looked_at: Vec::new(),
            import_asked: None,
            listed: Vec::new(),
        };
        record::write(&home, &record).expect("the record of setup");
        Self {
            test,
            program,
            second,
            first,
        }
    }

    /// Runs undo from the program of this build, with `more` words, where the environment names the
    /// profile `named`.
    fn undo(&self, named: &Path, more: &[&str]) -> Output {
        let prefix = self.test.folder().join("prefix");
        let mut words = vec![
            "setup",
            "--prefix",
            prefix.to_str().expect("a path of the test is text"),
            "--no-path",
            "--no-logon",
            "--undo",
        ];
        words.extend_from_slice(more);
        let home = self.test.folder().join("command-home");
        run(Path::new(env!("CARGO_BIN_EXE_hive")), words, &home, named)
    }

    /// The settings of each profile: `None` where there are none, or a folder stands there.
    fn settings(&self) -> [Option<Vec<u8>>; 2] {
        [&self.first, &self.second].map(|profile| fs::read(profile.join("settings.json")).ok())
    }

    /// No settings run a program that is gone.
    fn nothing_dangles(&self) {
        for profile in [&self.first, &self.second] {
            for name in ["settings.json", "before"] {
                let bytes = fs::read(profile.join(name)).unwrap_or_default();
                assert!(
                    self.program.exists() || !names(&bytes, &self.program),
                    "{} runs a program that is gone",
                    profile.display()
                );
            }
        }
    }
}

impl Drawn {
    /// Whether undo changes nothing in the second profile, as the words ask.
    fn left(self) -> bool {
        self.leaves && !self.recorded
    }

    /// Whether the last look keeps the program and ends undo: settings that do not read, this home's
    /// own entries where the words leave them, and those of a home that is gone, of which nobody can
    /// say whose they are.
    fn held(self) -> bool {
        !self.form.reads()
            || (self.same_program && (self.of == Of::Gone || (self.of == Of::This && self.left())))
    }

    /// Whether undo takes the entries of the second profile: only those that it can show to be its
    /// own.
    fn taken(self) -> bool {
        self.form.reads() && !self.left() && self.of == Of::This
    }

    /// Whether the program stays for the other home.
    fn shared(self) -> bool {
        self.of == Of::Other && self.same_program && self.form.reads()
    }
}

/// One drawn layout: its dry run, its undo and a second undo.
fn undone(copies: &Copies, drawn: Drawn) {
    let layout = Layout::new(copies, drawn);
    let before = layout.settings();
    let fails = drawn.held();
    let words: &[&str] = if drawn.leaves { &["--no-harness"] } else { &[] };
    let kept = fails || drawn.shared();

    let named = if drawn.recorded {
        &layout.first
    } else {
        &layout.second
    };
    let dry = layout.undo(named, &[words, &["--dry-run"]].concat());
    assert_eq!(dry.status.code(), Some(0), "{}", said(&dry));
    assert_eq!(layout.settings(), before, "a dry run changes nothing");
    assert_eq!(
        said(&dry).contains("hive is kept: ") || said(&dry).contains("hive.exe is kept: "),
        kept,
        "a dry run says what the last look will say: {}",
        said(&dry)
    );

    let first = layout.undo(named, words);
    assert_eq!(
        first.status.code(),
        Some(i32::from(fails)),
        "{}",
        said(&first)
    );
    assert_eq!(layout.program.exists(), kept, "{}", said(&first));
    layout.nothing_dangles();
    let after = layout.settings();
    assert_eq!(after[0].as_deref(), Some(BEFORE.as_bytes()));
    if !drawn.taken() {
        assert_eq!(
            after[1],
            before[1],
            "what is not its own stays: {}",
            said(&first)
        );
    } else if drawn.form == Form::Plain && !drawn.own_line {
        assert_eq!(after[1].as_deref(), Some(BEFORE.as_bytes()));
    } else {
        let text = String::from_utf8(after[1].clone().expect("the settings")).expect("text");
        assert!(
            !text.contains("claude-code") && text.contains("a model"),
            "{text}"
        );
        assert_eq!(text.contains("\"mine\""), drawn.own_line, "{text}");
    }
    let records = layout.test.folder().join("prefix/home/setup/claude");
    let left = fs::read_dir(records).map_or(0, Iterator::count);
    assert!(
        fails || drawn.left() || left == 0,
        "the home keeps no record of a profile"
    );
    assert!(
        drawn.form.reads() || drawn.of != Of::This || left == 1,
        "what puts the person's status line back stays while the settings do not read"
    );

    // A profile that undo only looked at is no part of the setup that the record holds.
    let home = layout.test.folder().join("prefix").join("home");
    let noted = record::read(&home).expect("the record reads");
    assert!(
        drawn.recorded || noted.is_none_or(|record| !record.profiles().contains(&layout.second)),
        "{}",
        said(&first)
    );

    // The record names the profile that keeps the program now, whatever the environment names.
    let second = layout.undo(&layout.first, words);
    assert_eq!(
        second.status.code(),
        first.status.code(),
        "{}",
        said(&second)
    );
    assert_eq!(layout.program.exists(), kept, "{}", said(&second));
    assert_eq!(layout.settings(), after, "{}", said(&second));
}

#[test]
fn undo_leaves_no_settings_that_run_a_program_that_is_gone() {
    let copies = Copies::new();
    // Each owner with each program and status line, in settings that read: few draws could miss one.
    for of in [Of::This, Of::Other, Of::Gone] {
        for n in 0..8 {
            let (same_program, own_line, leaves) = (n & 1 == 0, n & 2 == 0, n & 4 == 0);
            let drawn = Drawn {
                of,
                same_program,
                http: same_program == own_line,
                own_line,
                form: Form::Plain,
                recorded: own_line && !leaves,
                leaves,
            };
            println!("{drawn:?}");
            undone(&copies, drawn);
        }
    }
    let config = Config {
        cases: 24,
        ..hive_core::strategy::config()
    };
    let ran = TestRunner::new(config).run(&drawn(), |drawn| {
        undone(&copies, drawn);
        Ok(())
    });
    if let Err(error) = ran {
        panic!("{error}");
    }
}

/// A profile of the record whose folder is not there keeps the program, the record and what the home
/// keeps of it, since it may have been moved. Named by hand it is deleted: it is forgotten with what
/// the home kept of it, so that a second undo, and the undo of a later setup, end well.
#[test]
fn undo_forgets_a_profile_whose_folder_is_gone() {
    let copies = Copies::new();
    let drawn = Drawn {
        of: Of::This,
        same_program: true,
        http: false,
        own_line: false,
        form: Form::Plain,
        recorded: true,
        leaves: false,
    };
    let layout = Layout::new(&copies, drawn);
    let home = layout.test.folder().join("prefix").join("home");
    let setup = record::read(&home)
        .expect("the record reads")
        .expect("a record");
    fs::remove_dir_all(&layout.second).expect("the profile goes");
    for again in [false, true] {
        if again {
            copies.put("one", &layout.program);
            record::write(&home, &setup).expect("the record of a later setup");
        }
        let kept = || fs::read_dir(home.join("setup").join("claude")).map_or(0, Iterator::count);
        if !again {
            for (more, code) in [
                (&["--dry-run"][..], 0),
                (&[], 1),
                (&["--no-harness", "--remove-home"], 0),
                (&["--remove-home"], 1),
            ] {
                let undo = layout.undo(&layout.first, more);
                assert_eq!(undo.status.code(), Some(code), "{more:?}: {}", said(&undo));
                assert!(said(&undo).contains("is not there"), "{}", said(&undo));
                assert!(
                    !said(&undo).contains("holds nothing of Hive"),
                    "{}",
                    said(&undo)
                );
                assert!(layout.program.exists(), "{more:?}: {}", said(&undo));
                assert!(kept() > 0, "{more:?}: {}", said(&undo));
                let record = record::read(&home).expect("the record reads");
                assert!(record.is_some(), "{more:?}: {}", said(&undo));
            }
        }
        let gone = layout.second.to_str().expect("a path of the test is text");
        for _ in 0..2 {
            let undo = layout.undo(&layout.first, &["--gone", gone]);
            assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
            assert!(!layout.program.exists(), "{}", said(&undo));
        }
    }
    let records = fs::read_dir(home.join("setup").join("claude"));
    assert_eq!(records.map_or(0, Iterator::count), 0);
}

/// The folder of a profile of the record was renamed, so its hooks still run the program: undo keeps
/// it until the person names the new place, takes them out there, and is told that the old one is gone.
#[test]
fn undo_finds_a_profile_that_was_renamed_at_the_place_that_the_person_names() {
    let copies = Copies::new();
    let layout = Layout::new(
        &copies,
        Drawn {
            recorded: true,
            ..THIS
        },
    );
    let renamed = layout.test.folder().join("renamed");
    fs::rename(&layout.second, &renamed).expect("the profile is renamed");
    let file = renamed.join("settings.json");
    let runs = || names(&fs::read(&file).expect("the settings"), &layout.program);
    let undo = layout.undo(&layout.first, &[]);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    assert!(layout.program.exists() && runs(), "{}", said(&undo));
    let place = renamed.to_str().expect("a path of the test is text");
    let more = ["--config-dir", place];
    // The home keeps the line that stood there under the old folder, so the person takes Hive's out.
    let undo = layout.undo(&layout.first, &more);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    assert!(
        said(&undo).contains("first take statusLine out"),
        "{}",
        said(&undo)
    );
    assert!(layout.program.exists() && runs(), "{}", said(&undo));
    let mut settings: Value =
        serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    settings
        .as_object_mut()
        .expect("an object")
        .remove("statusLine");
    fs::write(&file, settings.to_string()).expect("the settings");
    let undo = layout.undo(&layout.first, &more);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    assert!(layout.program.exists() && !runs(), "{}", said(&undo));
    let undo = followed(&layout, &undo);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
    let records = layout.test.folder().join("prefix/home/setup/claude");
    assert_eq!(fs::read_dir(records).map_or(0, Iterator::count), 0);
}

/// Runs the command that undo printed last for profiles whose folder is not there, as the shell of
/// whoever pastes it reads it.
fn followed(layout: &Layout, undo: &Output) -> Output {
    let text = said(undo);
    let (_, line) = text.split_once("is left, ").expect("the last way out");
    let (command, _) = line.split_once(" ends it").expect("the end of the command");
    pasted(layout, command)
}

/// Runs a command that undo printed, as the shell of the system reads it.
fn pasted(layout: &Layout, command: &str) -> Output {
    // Another home than the one of the command, which the command overrules.
    let user = layout.test.folder().join("command-home");
    if cfg!(windows) {
        let command = command.split(" (in PowerShell").next().expect("a command");
        // The installed program would go only once it ended.
        let command = command.replace(
            &layout.program.display().to_string(),
            env!("CARGO_BIN_EXE_hive"),
        );
        let command = command.trim_start_matches("& ");
        let line = format!("& {command}; exit $LASTEXITCODE");
        let words = ["-NoProfile", "-NonInteractive", "-Command", &line];
        run(Path::new("powershell"), words, &user, &layout.first)
    } else {
        run(Path::new("sh"), ["-c", command], &user, &layout.first)
    }
}

/// Whoever follows the last words of undo comes to its end, also where several profiles were deleted,
/// and the name of a folder runs nothing in their shell.
#[test]
fn following_the_last_words_of_undo_ends_it() {
    let copies = Copies::new();
    let odd = if cfg!(windows) {
        "a$(exit 7)'b"
    } else {
        "a$(cd; touch ran)'b"
    };
    for (deleted, more) in [(&["first", "second"][..], None), (&["second"], Some(odd))] {
        let layout = Layout::new(
            &copies,
            Drawn {
                recorded: true,
                ..THIS
            },
        );
        let at = |name: &str| layout.test.folder().join(name);
        let home = at("prefix").join("home");
        for name in deleted {
            fs::remove_dir_all(at(name)).expect("the profile goes");
        }
        if let Some(name) = more {
            let mut record = record::read(&home).expect("it reads").expect("a record");
            let profiles = vec![layout.first.clone(), layout.second.clone(), at(name)];
            record.harness = HarnessDone::Claude { profiles };
            record::write(&home, &record).expect("the record");
        }
        let undo = layout.undo(&layout.first, &[]);
        assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
        assert!(layout.program.exists(), "{}", said(&undo));
        // The words of this run again would end as it did, so no line after that one names them.
        let ends = String::from_utf8_lossy(&undo.stderr);
        assert!(ends.trim_end().ends_with(" ends it"), "{}", said(&undo));
        let last = followed(&layout, &undo);
        assert_eq!(
            last.status.code(),
            Some(0),
            "{}{}",
            said(&undo),
            said(&last)
        );
        assert!(!layout.program.exists(), "{}", said(&last));
        assert!(!at("ran").exists(), "{}", said(&undo));
        layout.nothing_dangles();
    }
}

/// Renames the folder of a profile, whose status line the person took out: the home keeps the line that
/// stood there under the old folder.
fn renamed(profile: &Path, name: &str) -> PathBuf {
    let place = profile.with_file_name(name);
    fs::rename(profile, &place).expect("the profile is renamed");
    let file = place.join("settings.json");
    let mut settings: Value =
        serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    let settings_of = settings.as_object_mut().expect("an object");
    settings_of.remove("statusLine");
    fs::write(&file, settings.to_string()).expect("the settings");
    place
}

/// The program goes only where each folder of the record was cleaned or is said to be gone, in
/// whatever order the person says it: nothing is weighed by number.
#[test]
fn a_program_goes_once_each_profile_was_cleaned_or_is_said_to_be_gone() {
    let copies = Copies::new();
    let recorded = Drawn {
        recorded: true,
        ..THIS
    };
    for deleted in [false, true] {
        for turned in [false, true] {
            let layout = Layout::new(&copies, recorded);
            let text = |path: &Path| {
                path.to_str()
                    .expect("a path of the test is text")
                    .to_owned()
            };
            let mut both = [
                (text(&layout.first), renamed(&layout.first, "new-first")),
                (text(&layout.second), renamed(&layout.second, "new-second")),
            ];
            if turned {
                both.reverse();
            }
            let [(old, new), (other_old, other_new)] = &both;
            let runs = |place: &Path| {
                let settings = fs::read(place.join("settings.json")).unwrap_or_default();
                names(&settings, &layout.program)
            };
            if deleted {
                fs::remove_dir_all(other_new).expect("the other is deleted");
            }
            let undo = |words: &[&str], left: bool| {
                let undo = layout.undo(&layout.first, words);
                assert_eq!(undo.status.code(), Some(1), "{words:?}: {}", said(&undo));
                assert!(layout.program.exists(), "{words:?}: {}", said(&undo));
                assert_eq!(runs(new), left, "{words:?}: {}", said(&undo));
                undo
            };
            // The one that is gone says nothing of the other, whose hooks still run the program.
            undo(&["--gone", old], true);
            undo(&["--config-dir", &text(new)], false);
            undo(&["--gone", old], false);
            undo(&["--config-dir", &text(new), "--gone", old], false);
            assert_eq!(runs(other_new), !deleted);
            let last = if deleted {
                undo(&["--config-dir", &text(new)], false)
            } else {
                undo(
                    &["--config-dir", &text(other_new), "--gone", other_old],
                    false,
                )
            };
            let last = followed(&layout, &last);
            assert_eq!(last.status.code(), Some(0), "{}", said(&last));
            assert!(!layout.program.exists(), "{}", said(&last));
            assert!(!runs(new) && !runs(other_new), "{}", said(&last));
        }
    }
}

/// The words of setup, while the disk of a profile is away: undo keeps the program, and says the
/// command for the case that it does not come back. Where it does, the same words take all back.
#[test]
fn undo_with_the_words_of_setup_waits_for_a_disk_that_is_away() {
    let copies = Copies::new();
    let recorded = Drawn {
        recorded: true,
        ..THIS
    };
    for comes_back in [false, true] {
        let layout = Layout::new(&copies, recorded);
        let text = |path: &Path| {
            path.to_str()
                .expect("a path of the test is text")
                .to_owned()
        };
        let (first, second) = (text(&layout.first), text(&layout.second));
        let words = ["--config-dir", &first, "--config-dir", &second];
        let away = layout.second.with_file_name("away");
        fs::rename(&layout.second, &away).expect("the disk goes");
        for _ in 0..2 {
            let undo = layout.undo(&layout.first, &words);
            assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
            assert!(layout.program.exists(), "{}", said(&undo));
            // The way out says that the folder is not there, and no line before it.
            assert!(
                !said(&undo).contains("not there any more"),
                "{}",
                said(&undo)
            );
            if !comes_back {
                let last = followed(&layout, &undo);
                assert_eq!(last.status.code(), Some(0), "{}", said(&last));
                assert!(!layout.program.exists(), "{}", said(&last));
                break;
            }
        }
        if comes_back {
            fs::rename(&away, &layout.second).expect("the disk is back");
            let undo = layout.undo(&layout.first, &words);
            assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
            assert!(!layout.program.exists(), "{}", said(&undo));
            layout.nothing_dangles();
        }
    }
}

/// `--gone` is taken for a folder that is not there and that a record knows: the one of setup, what the
/// last undo looked at, or the home's own of a profile that `hive setup claude` set up. For any other
/// undo stops before it changes anything.
#[test]
fn a_profile_that_is_said_to_be_gone_is_one_that_a_record_knows() {
    let copies = Copies::new();
    for recorded in [true, false] {
        let layout = Layout::new(&copies, Drawn { recorded, ..THIS });
        let home = layout.test.folder().join("prefix").join("home");
        let text = |path: &Path| {
            path.to_str()
                .expect("a path of the test is text")
                .to_owned()
        };
        let (second, none) = (text(&layout.second), text(&layout.first.join("none")));
        let before = layout.settings();
        for wrong in [
            ["--gone", &second],
            ["--gone", &none],
            ["--config-dir", &none],
        ] {
            let undo = layout.undo(&layout.first, &wrong);
            assert_eq!(undo.status.code(), Some(1), "{wrong:?}: {}", said(&undo));
            assert!(said(&undo).contains(wrong[1]), "{}", said(&undo));
            assert_eq!(layout.settings(), before, "{wrong:?}: {}", said(&undo));
            assert!(layout.program.exists(), "{wrong:?}: {}", said(&undo));
        }
        fs::remove_dir_all(&layout.second).expect("the profile is deleted");
        let odd = layout.second.with_file_name("looked-at");
        let mut record = record::read(&home).expect("it reads").expect("a record");
        record.looked_at = vec![odd.clone()];
        record::write(&home, &record).expect("the record");
        let undo = layout.undo(&layout.first, &["--gone", &second]);
        assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
        assert!(said(&undo).contains(&text(&odd)), "{}", said(&undo));
        assert!(layout.program.exists(), "{}", said(&undo));
        // A link that leads nowhere is not there either.
        #[cfg(unix)]
        std::os::unix::fs::symlink(layout.second.with_file_name("nowhere"), &layout.second)
            .expect("a link");
        let words = [
            "--gone",
            &second,
            "--gone",
            &text(&odd),
            "--config-dir",
            &second,
        ];
        let undo = layout.undo(&layout.first, &words);
        assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
        assert!(!layout.program.exists(), "{}", said(&undo));
    }
}

/// A profile that `hive setup claude` set up through a link has the key of the folder behind it, which
/// nobody may know once both are deleted: `--gone` takes the folder of the record that undo prints.
#[test]
fn the_folder_of_a_kept_record_stands_for_a_profile_that_is_gone() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    fs::remove_dir_all(&layout.second).expect("the profile is deleted");
    let undo = layout.undo(&layout.first, &[]);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    let text = said(&undo);
    let (_, record) = text.split_once("Code in ").expect("the record is named");
    let (record, _) = record.split_once(", which").expect("its end");
    assert!(Path::new(record).is_dir(), "{record}");
    let undo = layout.undo(&layout.first, &["--gone", record]);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
    assert!(!Path::new(record).exists(), "{}", said(&undo));
}

/// A profile that nothing names is there still. The first command that undo prints cleans it once its
/// folder stands in the quotes, and as it is printed it changes nothing.
#[test]
fn the_first_command_for_a_profile_that_nothing_names_leaves_none_with_a_program_that_is_gone() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    let before = layout.settings();
    let undo = layout.undo(&layout.first, &[]);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    let text = said(&undo);
    let (line, _) = text.split_once(" takes them out").expect("the first way");
    let (_, line) = line.rsplit_once(": ").expect("its begin");
    assert!(!line.contains("--gone"), "{line}");
    let undo = pasted(&layout, line);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    assert_eq!(layout.settings(), before, "{}", said(&undo));
    assert!(layout.program.exists(), "{}", said(&undo));
    let second = layout.second.to_str().expect("a path of the test is text");
    let undo = pasted(&layout, &line.replace("its folder", second));
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
    layout.nothing_dangles();
}

/// The record of setup names a link, and the home's own record is of the folder behind it: where both
/// are deleted, one line says so of both.
#[cfg(unix)]
#[test]
fn a_link_and_the_folder_behind_it_that_are_gone_are_said_in_one_line() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    let home = layout.test.folder().join("prefix").join("home");
    let mut record = record::read(&home).expect("it reads").expect("a record");
    let link = layout.second.with_file_name("a-link");
    record.harness = HarnessDone::Claude {
        profiles: vec![layout.first.clone(), link],
    };
    record::write(&home, &record).expect("the record");
    fs::remove_dir_all(&layout.second).expect("the folder behind the link is deleted");
    let undo = layout.undo(&layout.first, &[]);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    let text = said(&undo);
    let (_, line) = text
        .split_once("folder was deleted, ")
        .expect("the way out");
    let (line, _) = line.split_once(" takes the rest back").expect("its end");
    let undo = pasted(&layout, line);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
}

/// Only `hive setup claude` set the profile up, the environment names it, and its folder is away: the
/// home's own record of it is all that says so, and undo keeps the program.
#[test]
fn undo_keeps_the_program_for_a_profile_of_the_environment_that_is_away() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    let away = layout.second.with_file_name("away");
    fs::rename(&layout.second, &away).expect("the disk goes");
    for _ in 0..2 {
        let undo = layout.undo(&layout.second, &[]);
        assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
        assert!(layout.program.exists(), "{}", said(&undo));
    }
    fs::rename(&away, &layout.second).expect("the disk is back");
    let undo = layout.undo(&layout.second, &[]);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
    layout.nothing_dangles();
}

/// A home without a record of setup knows the profiles of its own records still, so `--gone` takes no
/// other folder there.
#[test]
fn a_home_that_keeps_a_record_of_a_profile_takes_no_other_folder_for_gone() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    let home = layout.test.folder().join("prefix").join("home");
    fs::remove_file(record::file(&home)).expect("the record of setup goes");
    database(&home);
    let before = layout.settings();
    let other = layout.first.with_file_name("other-profile");
    let other = other.to_str().expect("a path of the test is text");
    let undo = layout.undo(&layout.first, &["--gone", other]);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    let refused = format!("no record knows a profile at {other}");
    assert!(said(&undo).contains(&refused), "{}", said(&undo));
    assert_eq!(layout.settings(), before, "{}", said(&undo));
    assert!(layout.program.exists(), "{}", said(&undo));
}

/// `--gone` finds a folder of the record in another spelling that the system takes for the same: in
/// other letters on Windows, and through `..` elsewhere.
#[test]
fn a_profile_that_is_gone_is_found_in_another_spelling() {
    let copies = Copies::new();
    let recorded = Drawn {
        recorded: true,
        ..THIS
    };
    let layout = Layout::new(&copies, recorded);
    fs::remove_dir_all(&layout.second).expect("the profile is deleted");
    let other = if cfg!(windows) {
        layout.second.to_str().expect("text").to_uppercase()
    } else {
        format!("{}/../second", layout.first.display())
    };
    let undo = layout.undo(&layout.first, &["--gone", &other]);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
}

/// A folder of the record that holds nothing of Hive's may be a new one in the place of one that was
/// renamed: undo says so where the home still keeps a record of its hooks.
#[test]
fn undo_says_that_a_clean_folder_may_be_a_new_one() {
    let copies = Copies::new();
    let recorded = Drawn {
        recorded: true,
        ..THIS
    };
    let layout = Layout::new(&copies, recorded);
    let _place = renamed(&layout.second, "renamed");
    fs::create_dir(&layout.second).expect("Claude Code makes a new one");
    let undo = layout.undo(&layout.first, &["--dry-run"]);
    assert!(
        said(&undo).contains("one that was renamed"),
        "{}",
        said(&undo)
    );
}

/// A name that ends a line or moves the text of a terminal makes no line of its own and runs nothing,
/// though no command can hold it.
#[cfg(unix)]
#[test]
fn undo_shows_a_name_that_no_line_can_hold() {
    let copies = Copies::new();
    let recorded = Drawn {
        recorded: true,
        ..THIS
    };
    let layout = Layout::new(&copies, recorded);
    let home = layout.test.folder().join("prefix").join("home");
    let odd = layout.test.folder().join("a\n$(cd; touch ran)\u{1b}[2J");
    let mut record = record::read(&home).expect("it reads").expect("a record");
    record.harness = HarnessDone::Claude {
        profiles: vec![layout.first.clone(), layout.second.clone(), odd],
    };
    record::write(&home, &record).expect("the record");
    for more in [&["--dry-run"][..], &["--no-harness"], &[]] {
        let undo = layout.undo(&layout.first, more);
        let text = said(&undo);
        assert!(text.contains(r"a\u{a}$(cd; touch ran)\u{1b}[2J"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text:?}");
        if more.is_empty() {
            followed(&layout, &undo);
        }
    }
    assert!(!layout.test.folder().join("ran").exists());
    assert!(layout.program.exists());
}

/// A folder that does not read is no folder that is gone, also where the person names it.
#[cfg(unix)]
#[test]
fn undo_takes_no_folder_that_does_not_read_for_one_that_is_gone() {
    let copies = Copies::new();
    let layout = Layout::new(
        &copies,
        Drawn {
            recorded: true,
            ..THIS
        },
    );
    let away = layout.test.folder().join("on-a-disk");
    fs::remove_dir_all(&layout.second).expect("the folder goes");
    std::os::unix::fs::symlink(&away, &layout.second).expect("a link to a disk that is away");
    let named = layout.second.to_str().expect("a path of the test is text");
    for more in [&[][..], &["--config-dir", named]] {
        let undo = layout.undo(&layout.first, more);
        assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
        assert!(layout.program.exists(), "{}", said(&undo));
    }
}

/// What the last look kept the program for is noted, also where setup left no record, and where the
/// home is to go: undo from another terminal keeps the program too, until the other home has taken its
/// hooks back.
#[test]
fn undo_notes_what_it_keeps_the_program_for() {
    let copies = Copies::new();
    let drawn = Drawn {
        of: Of::Other,
        same_program: true,
        http: false,
        own_line: true,
        form: Form::Plain,
        recorded: false,
        leaves: false,
    };
    for removes_home in [false, true] {
        let layout = Layout::new(&copies, drawn);
        let home = layout.test.folder().join("prefix").join("home");
        let first = layout.first.to_str().expect("a path of the test is text");
        let more: &[&str] = if removes_home {
            &["--remove-home"]
        } else {
            // Nothing names the first profile then but the words.
            fs::remove_file(record::file(&home)).expect("the record goes");
            database(&home);
            &["--config-dir", first]
        };
        let theirs = layout.settings()[1].clone();
        for named in [&layout.second, &layout.first] {
            let undo = layout.undo(named, more);
            assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
            assert!(layout.program.exists(), "{}", said(&undo));
            assert_eq!(layout.settings()[1], theirs);
            let record = record::read(&home)
                .expect("the record reads")
                .expect("a record");
            assert!(
                !record.profiles().contains(&layout.second),
                "it is no part of this setup"
            );
            assert_eq!(record.looked_at, std::slice::from_ref(&layout.second));
        }
        let words = ["setup", "claude", "--undo"];
        let other = layout.test.folder().join("other");
        let theirs = run(&layout.program, words, &other, &layout.second);
        assert_eq!(theirs.status.code(), Some(0), "{}", said(&theirs));
        let undo = layout.undo(&layout.first, more);
        assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
        assert!(!layout.program.exists(), "{}", said(&undo));
        layout.nothing_dangles();
        assert_eq!(home.exists(), !removes_home, "{}", said(&undo));
    }
}

/// A folder of the person that is no home of Hive gets no record of what undo kept, which would make
/// it one: `--remove-home` leaves it, with all that it holds, however often undo runs.
#[test]
fn undo_makes_no_home_of_a_folder_of_the_person() {
    let copies = Copies::new();
    let drawn = Drawn {
        of: Of::Other,
        same_program: true,
        http: false,
        own_line: true,
        form: Form::Plain,
        recorded: false,
        leaves: false,
    };
    for commented in [false, true] {
        let layout = Layout::new(&copies, drawn);
        let folder = layout.test.folder().join("documents");
        let letter = folder.join("letter.txt");
        fs::create_dir_all(&folder).expect("a folder of the person");
        fs::write(&letter, "a letter").expect("the letter");
        let settings = layout.second.join("settings.json");
        if commented {
            // The look stops undo for this one, and the other keeps the program.
            fs::write(&settings, "// of hive\n{}").expect("the settings");
        }
        let home = folder.to_str().expect("a path of the test is text");
        for more in [&["--home", home][..], &["--home", home, "--remove-home"]] {
            let undo = layout.undo(&layout.second, more);
            assert_eq!(
                undo.status.code(),
                Some(i32::from(commented)),
                "{}",
                said(&undo)
            );
            assert!(layout.program.exists(), "{}", said(&undo));
            let left: Vec<_> = fs::read_dir(&folder)
                .expect("the folder stands")
                .map(|entry| entry.expect("an entry").path())
                .collect();
            assert_eq!(left, std::slice::from_ref(&letter), "{}", said(&undo));
        }
    }
}

/// Hooks that a person wrote for another home, whose program or home only a shell resolves: undo
/// cannot show whose they are, so it leaves them, keeps the program, and names the line.
#[test]
fn undo_leaves_what_only_a_shell_resolves_and_keeps_the_program() {
    let copies = Copies::new();
    let drawn = Drawn {
        of: Of::Other,
        same_program: true,
        http: false,
        own_line: true,
        form: Form::Plain,
        recorded: false,
        leaves: false,
    };
    let layout = Layout::new(&copies, drawn);
    let file = layout.second.join("settings.json");
    let other = layout.test.folder().join("other");
    let (program, other) = (layout.program.display(), other.display());
    for command in [
        format!("\"{program}\" hook claude-code --home $HOME/other"),
        format!("\"{program}\" hook claude-code --home ~/other"),
        format!("\"{program}\" hook claude-code --home %USERPROFILE%/other"),
        format!("HIVE_HOME=\"{other}\" \"{program}\" hook claude-code"),
        "hive hook claude-code --home $HOME/other".to_owned(),
        "~/prefix/bin/hive hook claude-code --home ~/other".to_owned(),
    ] {
        let hook = json!({"type": "command", "command": command});
        let whole = format!("{:#}\n", json!({"hooks": {"Stop": [{"hooks": [hook]}]}}));
        fs::write(&file, &whole).expect("the settings");
        for more in [&[][..], &["--remove-home"]] {
            let undo = layout.undo(&layout.second, more);
            assert_eq!(undo.status.code(), Some(1), "{command}: {}", said(&undo));
            assert!(said(&undo).contains("Stop (line "), "{}", said(&undo));
            assert!(layout.program.exists(), "{command}: {}", said(&undo));
            let left = fs::read_to_string(&file).expect("the settings");
            assert_eq!(left, whole, "{}", said(&undo));
        }
    }
}

/// The second profile runs the program for this home, and its record does not name it.
const THIS: Drawn = Drawn {
    of: Of::This,
    same_program: true,
    http: false,
    own_line: false,
    form: Form::Plain,
    recorded: false,
    leaves: false,
};

/// `--no-harness` with a profile that nothing names: undo does all else, keeps the program that the
/// hooks of that profile run, and what the home keeps of it, and says how it goes. With the folder of
/// the profile, undo takes all back.
#[test]
fn undo_without_the_harness_keeps_the_program_for_a_profile_that_nothing_names() {
    let copies = Copies::new();
    for removes_home in [false, true] {
        let layout = Layout::new(&copies, THIS);
        let home = layout.test.folder().join("prefix").join("home");
        let theirs = layout.settings()[1].clone();
        let more: &[&str] = if removes_home {
            &["--no-harness", "--remove-home"]
        } else {
            &["--no-harness"]
        };
        for last in [&["--dry-run"][..], &[], &[]] {
            let undo = layout.undo(&layout.first, &[more, last].concat());
            assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
            assert!(said(&undo).contains("--config-dir"), "{}", said(&undo));
            assert!(layout.program.exists(), "{}", said(&undo));
            assert_eq!(layout.settings()[1], theirs, "{}", said(&undo));
            let record = record::read(&home).expect("the record reads");
            // The folder of a record of the home is no profile to look at.
            let looked = record.map(|record| record.looked_at);
            assert_eq!(looked, Some(Vec::new()), "{}", said(&undo));
        }
        let second = layout.second.to_str().expect("a path of the test is text");
        let undo = layout.undo(&layout.first, &["--config-dir", second]);
        assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
        assert!(!layout.program.exists(), "{}", said(&undo));
        assert_eq!(layout.settings()[1].as_deref(), Some(BEFORE.as_bytes()));
        layout.nothing_dangles();
    }
}

/// The person took Hive's entries out of a profile by hand, so their own status line stands in the
/// record of that profile alone: undo says it before the record goes.
#[test]
fn undo_says_the_status_line_of_the_person_and_keeps_its_only_copy() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    let home = layout.test.folder().join("prefix").join("home");
    let file = layout.first.join("settings.json");
    let words = ["setup", "claude"];
    for (undo, settings) in [
        (&["--undo"][..], None),
        (
            &[],
            Some(json!({"statusLine": {"type": "command", "command": "mine --with words"}})),
        ),
    ] {
        if let Some(settings) = settings {
            fs::write(&file, settings.to_string()).expect("the settings");
        }
        let ran = run(
            &layout.program,
            [&words, undo].concat(),
            &home,
            &layout.first,
        );
        assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    }
    fs::write(&file, "{}").expect("the settings");
    let second = layout.second.to_str().expect("a path of the test is text");
    let undo = layout.undo(&layout.first, &["--config-dir", second]);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(said(&undo).contains("mine --with words"), "{}", said(&undo));
    assert_eq!(records(&home), 1, "the home keeps it: {}", said(&undo));
}

/// A profile that holds hooks of two homes: `hive setup claude --undo` would leave the whole of it, so
/// the words do not send the person there.
#[test]
fn undo_advises_nothing_that_would_fail_for_a_profile_with_the_hooks_of_two_homes() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    let file = layout.first.join("settings.json");
    let other = layout.test.folder().join("other");
    let mut settings: Value =
        serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    let hook = json!({
        "type": "command",
        "command": layout.program,
        "args": ["hook", "claude-code", "--home", other],
    });
    settings["hooks"]["Stop"]
        .as_array_mut()
        .expect("the groups of a point")
        .push(json!({"hooks": [hook]}));
    fs::write(&file, settings.to_string()).expect("the settings");
    let undo = layout.undo(&layout.second, &[]);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    assert!(said(&undo).contains("by hand"), "{}", said(&undo));
    assert!(!said(&undo).contains(", or with "), "{}", said(&undo));
    assert!(layout.program.exists(), "{}", said(&undo));
}

/// A home that was deleted by hand names no profile any more: undo says that another one has to be
/// named.
#[test]
fn undo_of_a_home_that_was_deleted_says_that_it_knows_no_other_profile() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    fs::remove_dir_all(layout.test.folder().join("prefix").join("home")).expect("the home goes");
    let undo = layout.undo(&layout.first, &["--dry-run"]);
    assert!(
        said(&undo).contains("name any other with --config-dir"),
        "{}",
        said(&undo)
    );
}

/// A profile that the home keeps something of, and that nothing names, stops undo also where the
/// words name no prefix: the program is the one of the record then.
#[test]
fn undo_without_the_prefix_stops_for_a_profile_that_nothing_names() {
    let copies = Copies::new();
    let drawn = Drawn {
        of: Of::This,
        same_program: true,
        http: false,
        own_line: false,
        form: Form::Plain,
        recorded: false,
        leaves: false,
    };
    let layout = Layout::new(&copies, drawn);
    let home = layout.test.folder().join("prefix").join("home");
    let before = layout.settings();
    let words = ["setup", "--no-path", "--no-logon", "--undo", "--home"];
    let mut words: Vec<&Path> = words.map(Path::new).to_vec();
    words.push(&home);
    let hive = Path::new(env!("CARGO_BIN_EXE_hive"));
    let command_home = layout.test.folder().join("command-home");
    let undo = run(hive, words, &command_home, &layout.first);
    assert_eq!(undo.status.code(), Some(1), "{}", said(&undo));
    assert!(said(&undo).contains("--config-dir"), "{}", said(&undo));
    assert!(layout.program.exists(), "{}", said(&undo));
    assert_eq!(layout.settings(), before, "nothing is taken back");
}

/// A hook of another program that ends in the words of Hive's is none of undo's: undo takes the
/// program away, ends well, and leaves the file as it was.
#[test]
fn undo_ends_well_beside_a_hook_of_another_program_that_ends_in_hives_words() {
    let copies = Copies::new();
    let layout = Layout::new(&copies, THIS);
    let file = layout.second.join("settings.json");
    let whole = format!(
        "{:#}\n",
        json!({"hooks": {"Stop": [
            {"hooks": [{"type": "command", "command": "/opt/other/watcher hook claude-code"}]},
            {"hooks": [{"type": "command", "command": "watcher", "args": ["hook", "claude-code"]}]},
            {"hooks": [{"type": "http", "url": "http://127.0.0.1:1/hooks/claude-code"}]}
        ]}})
    );
    fs::write(&file, &whole).expect("the settings");
    let undo = layout.undo(&layout.second, &[]);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
    let left = fs::read_to_string(&file).expect("the settings");
    assert_eq!(left, whole, "{}", said(&undo));
}

/// How many records of profiles a home keeps.
fn records(home: &Path) -> usize {
    fs::read_dir(home.join("setup").join("claude")).map_or(0, Iterator::count)
}

/// A layout whose first profile was set up over a status line of the person's, `mine --with words`,
/// with its settings as setup wrote them; with `http`, the hooks are of the form over HTTP.
fn over_a_line_of_the_person(copies: &Copies, http: bool) -> (Layout, Value) {
    let drawn = Drawn {
        recorded: true,
        ..THIS
    };
    let layout = Layout::new(copies, drawn);
    let home = layout.test.folder().join("prefix").join("home");
    let file = layout.first.join("settings.json");
    let before = json!({"statusLine": {"type": "command", "command": "mine --with words"}});
    for undo in [&["--undo"][..], &[]] {
        let words = [&["setup", "claude"], undo].concat();
        let ran = run(&layout.program, words, &home, &layout.first);
        assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
        if !undo.is_empty() {
            fs::write(&file, before.to_string()).expect("the settings");
        }
    }
    if http {
        let wrote = fs::read(&file).expect("the settings");
        over_http(&file);
        for entry in fs::read_dir(home.join("setup").join("claude")).expect("the records") {
            let after = entry.expect("a record").path().join("after.json");
            if fs::read(&after).expect("a record") == wrote {
                over_http(&after);
            }
        }
    }
    let set = serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    (layout, set)
}

/// Where the person put a word before Hive's status line, or put it into another command, undo
/// changes nothing, says the line as it is and as it has to be, and takes the profile for no other
/// Hive's. Once the line is back, undo puts the person's own there.
#[test]
fn undo_says_what_a_changed_status_line_has_to_be_and_then_ends() {
    let copies = Copies::new();
    for http in [false, true] {
        let (layout, set) = over_a_line_of_the_person(&copies, http);
        let home = layout.test.folder().join("prefix").join("home");
        let file = layout.first.join("settings.json");
        let line = set["statusLine"]["command"].as_str().expect("a line");
        for changed in [
            format!("nice {line}"),
            format!("HIVE_HOME=/srv/hive {line}"),
            format!("{line} | cut -c1-80"),
            format!("sh -c \"{line}\""),
        ] {
            let mut now = set.clone();
            now["statusLine"]["command"] = json!(changed);
            let whole = now.to_string();
            fs::write(&file, &whole).expect("the settings");
            for more in [&[][..], &["--remove-home"]] {
                let undo = layout.undo(&layout.first, more);
                let says = said(&undo);
                assert_eq!(undo.status.code(), Some(1), "{changed}: {says}");
                assert!(!says.contains("belongs to another Hive"), "{says}");
                for shown in [json!(changed), json!(line)] {
                    assert!(says.contains(&shown.to_string()), "{shown}: {says}");
                }
                let left = fs::read_to_string(&file).expect("the settings");
                assert_eq!(left, whole, "{says}");
                assert!(layout.program.exists(), "{says}");
                assert_eq!(records(&home), 2, "{says}");
            }
        }
        fs::write(&file, set.to_string()).expect("the settings");
        let undo = layout.undo(&layout.first, &[]);
        assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
        let left: Value =
            serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
        assert_eq!(left["statusLine"]["command"], "mine --with words");
        assert!(!layout.program.exists(), "{}", said(&undo));
    }
}

/// The only copy of the person's own status line stays while the settings do not hold it, on every way
/// on which the person takes Hive's entries out by hand: undo says it each time, and also before it
/// goes with the home. Once the settings hold it again, undo keeps no record.
#[test]
fn undo_keeps_the_only_copy_of_the_persons_status_line_until_the_settings_hold_it() {
    let copies = Copies::new();
    let mine = "mine --with words";
    for http in [false, true] {
        for steps in [&["hooks", "statusLine"][..], &["both"]] {
            let (layout, set) = over_a_line_of_the_person(&copies, http);
            let home = layout.test.folder().join("prefix").join("home");
            let file = layout.first.join("settings.json");
            let second = layout.second.to_str().expect("a path of the test is text");
            let undo = |more: &[&str]| {
                let undo = layout.undo(
                    &layout.first,
                    &[&["--config-dir", second][..], more].concat(),
                );
                (undo.status.code(), said(&undo))
            };
            let mut now = set.clone();
            let line = set["statusLine"]["command"].as_str().expect("a line");
            now["statusLine"]["command"] = json!(format!("nice {line}"));
            fs::write(&file, now.to_string()).expect("the settings");
            assert_eq!(undo(&[]).0, Some(1));
            for step in steps {
                let root = now.as_object_mut().expect("an object");
                root.retain(|key, _| *step != "both" && key != step);
                fs::write(&file, now.to_string()).expect("the settings");
                let (code, says) = undo(&[]);
                let ended = *step != "hooks";
                assert_eq!(code, Some(i32::from(!ended)), "{step}: {says}");
                assert_eq!(layout.program.exists(), !ended, "{step}: {says}");
                assert!(says.contains(mine) || !ended, "{step}: {says}");
                assert!(records(&home) >= 1, "{step}: {says}");
            }
            // Another undo takes the only copy no more than the first.
            let (_, says) = undo(&[]);
            assert!(says.contains(mine), "{says}");
            assert_eq!(records(&home), 1, "{says}");
            if http {
                let (_, says) = undo(&["--remove-home"]);
                assert!(says.contains(mine), "it is said before it goes: {says}");
            } else {
                now["statusLine"] = json!({"type": "command", "command": mine});
                fs::write(&file, now.to_string()).expect("the settings");
                let (code, says) = undo(&[]);
                assert_eq!(code, Some(0), "{says}");
                assert_eq!(records(&home), 0, "{says}");
            }
        }
    }
}

/// Where another command of the person's stands in the place of Hive's status line, or none, undo leaves
/// that as it is, and says the line that stood there before setup and why it is not put back.
#[test]
fn undo_says_the_line_before_setup_where_it_does_not_put_it_back() {
    let copies = Copies::new();
    for http in [false, true] {
        for another in [Some("another of mine"), None] {
            for more in [&[][..], &["--remove-home"]] {
                let (layout, mut now) = over_a_line_of_the_person(&copies, http);
                let file = layout.first.join("settings.json");
                match another {
                    Some(another) => now["statusLine"]["command"] = json!(another),
                    None => {
                        now.as_object_mut().expect("an object").remove("statusLine");
                    }
                }
                fs::write(&file, now.to_string()).expect("the settings");
                let undo = layout.undo(&layout.first, more);
                let says = said(&undo);
                assert_eq!(undo.status.code(), Some(0), "{says}");
                assert!(says.contains("mine --with words"), "{says}");
                let left: Value =
                    serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
                assert_eq!(left["statusLine"]["command"].as_str(), another, "{says}");
                assert!(!left.to_string().contains("claude-code"), "{left}");
            }
        }
    }
}

/// A hook of the person's that wraps Hive's program beside Hive's own makes the profile no other
/// Hive's: undo takes Hive's own out, puts the person's status line back, leaves the wrapper and keeps
/// the program for it, and ends once the wrapper is gone.
#[test]
fn undo_takes_hives_own_beside_a_hook_that_wraps_the_program() {
    let copies = Copies::new();
    for http in [false, true] {
        let (layout, mut now) = over_a_line_of_the_person(&copies, http);
        let file = layout.first.join("settings.json");
        let program = layout.program.to_str().expect("a path of the test is text");
        let wrapper = format!("nice \"{}\" hook claude-code", program.replace('\\', "/"));
        now["hooks"]["Stop"]
            .as_array_mut()
            .expect("a list")
            .push(json!({"hooks": [{"type": "command", "command": wrapper}]}));
        fs::write(&file, now.to_string()).expect("the settings");
        let undo = layout.undo(&layout.first, &[]);
        let says = said(&undo);
        assert_eq!(undo.status.code(), Some(1), "{says}");
        assert!(!says.contains("belongs to another Hive"), "{says}");
        assert!(says.contains("Stop (line "), "{says}");
        assert!(layout.program.exists(), "{says}");
        let left: Value =
            serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
        let hook =
            json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": wrapper}]}]}});
        assert_eq!(left["hooks"], hook["hooks"], "{says}");
        assert_eq!(left["statusLine"]["command"], "mine --with words");
        fs::write(&file, json!({"statusLine": left["statusLine"]}).to_string())
            .expect("the settings");
        let undo = layout.undo(&layout.first, &[]);
        assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
        assert!(!layout.program.exists(), "{}", said(&undo));
    }
}

/// A hook that calls the program with a word of the person's among Hive's own: undo names the file and
/// the line and keeps the program, which such a hook would miss, and ends once the hook is gone.
#[test]
fn undo_keeps_the_program_for_a_hook_with_other_words() {
    let copies = Copies::new();
    let (layout, mut now) = over_a_line_of_the_person(&copies, false);
    let file = layout.first.join("settings.json");
    let handler = now["hooks"]["Stop"][0]["hooks"][0].clone();
    let command = handler["command"].as_str().expect("a command");
    let changed = match handler.get("args") {
        Some(args) => {
            let mut args = args.as_array().expect("the words").clone();
            args.insert(1, json!("--mine"));
            json!({"type": "command", "command": command, "args": args})
        }
        None => {
            let command = command.replace(" hook claude-code", " hook --mine claude-code");
            json!({"type": "command", "command": command})
        }
    };
    assert_ne!(changed, handler);
    now["hooks"]["Stop"][0]["hooks"][0] = changed.clone();
    fs::write(&file, now.to_string()).expect("the settings");
    let undo = layout.undo(&layout.first, &[]);
    let says = said(&undo);
    assert_eq!(undo.status.code(), Some(1), "{says}");
    assert!(says.contains(&file.display().to_string()), "{says}");
    assert!(says.contains("Stop (line "), "{says}");
    assert!(layout.program.exists(), "{says}");
    let left: Value =
        serde_json::from_slice(&fs::read(&file).expect("the settings")).expect("JSON");
    let hook = json!({"Stop": [{"hooks": [changed]}]});
    assert_eq!(left["hooks"], hook, "it stays as it is: {says}");
    fs::write(&file, json!({"statusLine": left["statusLine"]}).to_string()).expect("the settings");
    let undo = layout.undo(&layout.first, &[]);
    assert_eq!(undo.status.code(), Some(0), "{}", said(&undo));
    assert!(!layout.program.exists(), "{}", said(&undo));
}
