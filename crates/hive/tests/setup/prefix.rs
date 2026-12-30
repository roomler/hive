//! Setup and undo of the binary of this build, as a process, under a prefix of the test.
//!
//! Each test lists every file under its folder, which holds the prefix and the profile, before
//! setup and after undo, and the two lists are equal, file by file and byte by byte, the profile's
//! settings among them. Setup starts the daemon of the prefix's home once (`--no-logon`) and runs
//! `hive setup claude` for the profile, so the tests that run it to its end wait for blocks B14
//! and B12, whose commands setup starts as children.

use std::fs;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use hive::daemon::command::START_IN_SESSION;
use hive::daemon::ids;
use hive::daemon::install::{Entry, Installed as Entered, installed};
use hive::import::folders as import;
use hive::setup::alone::{Alone, alone};
use hive::setup::binary::same_file;
use hive::setup::harness;
use hive::setup::layout::Layout;
use hive::setup::record::{self, LogonDone};
use hive::setup::serving::{Serving, serving};
use hive::setup::steps::{Doer as _, Outcome, Real, State, Step};
use hive_claude::adapter::HARNESS;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::place::System;
use hive_core::time::Timestamp;
use hive_store::sqlite::local::Roots;
use hive_store::sqlite::moving::Pause;
use hive_store::sqlite::schema;
use hive_store::sqlite::{FILE, SqliteStore};
use hive_testkit::runner::home::Home;

use crate::{listed, logon_tests, run, said, starts};

/// The settings of the person's profile of Claude Code, invented.
const SETTINGS: &[u8] = b"{\n  \"model\": \"a model\",\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"notify-send done\"\n          }\n        ]\n      }\n    ]\n  }\n}\n";

/// The folders of one test: the prefix, the profile, and a home for the command line that no step
/// uses.
pub(crate) struct Folders {
    pub(crate) test: Home,
    pub(crate) prefix: PathBuf,
    profile: PathBuf,
    pub(crate) home: PathBuf,
}

impl Folders {
    /// The folders of a test, with the person's profile in place.
    pub(crate) fn new(word: &str) -> Self {
        let test = Home::new(word).expect("a folder of the test");
        let prefix = test.folder().join("prefix");
        let profile = test.folder().join("profile");
        fs::create_dir_all(&profile).expect("the profile is made");
        fs::write(profile.join("settings.json"), SETTINGS).expect("the settings are written");
        let home = test.folder().join("command-home");
        Self {
            test,
            prefix,
            profile,
            home,
        }
    }

    /// The installed program.
    pub(crate) fn program(&self) -> PathBuf {
        self.prefix
            .join("bin")
            .join(if cfg!(windows) { "hive.exe" } else { "hive" })
    }

    /// The home under the prefix.
    pub(crate) fn prefix_home(&self) -> PathBuf {
        self.prefix.join("home")
    }

    /// Runs `hive setup` with `words` after the words of the prefix, from `program`.
    pub(crate) fn setup(&self, program: &Path, words: &[&str]) -> Output {
        let mut all = vec![
            "setup",
            "--prefix",
            self.prefix.to_str().expect("a path of the test is text"),
            "--no-path",
            "--json",
        ];
        all.extend_from_slice(words);
        run(program, all, &self.home, &self.profile)
    }

    /// The words that name the profile.
    fn config_dir(&self) -> [&str; 2] {
        [
            "--config-dir",
            self.profile.to_str().expect("a path of the test is text"),
        ]
    }
}

impl Drop for Folders {
    /// A test that fails midway leaves no daemon of its prefix running: undo, through the binary of
    /// this build, stops it and takes back what setup did. Nothing here may panic, as a
    /// second panic would end the run.
    fn drop(&mut self) {
        if !std::thread::panicking() || !self.program().is_file() {
            return;
        }
        let Some(prefix) = self.prefix.to_str() else {
            return;
        };
        let starts = starts();
        let child = Command::new(this_build())
            .args([
                "setup",
                "--prefix",
                prefix,
                "--no-path",
                "--no-logon",
                "--no-harness",
                "--undo",
                "--remove-home",
            ])
            .env("HIVE_HOME", &self.home)
            .env("CLAUDE_CONFIG_DIR", &self.profile)
            .env("HOME", self.test.folder())
            .env("USERPROFILE", self.test.folder())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        drop(starts);
        if let Ok(mut child) = child {
            let _ = child.wait();
        }
    }
}

/// A killed setup leaves its `hive setup claude` running, which may write the profile after the next
/// setup has looked at it. The step of that setup is done where the entries are whole, are its own
/// and have their record. Any others say to run setup again, and nothing of undo. What the step did
/// not find set up fails with the words of its child.
#[test]
fn a_profile_that_was_set_up_while_setup_ran_is_done() {
    let folders = Folders::new("setup-prefix-meanwhile");
    let at = |name: &str| folders.test.folder().join(name);
    let (user, other) = (at("user"), at("other-home"));
    let default = user.join(".hive");
    for (home, seed) in [(&folders.home, 3), (&other, 4), (&default, 5)] {
        fs::create_dir_all(home).expect("a home");
        ids::kept(home, || {
            draw(
                &SimulatedClock::new(Timestamp::MIN),
                &SeededEntropy::new(seed),
            )
            .map_err(std::io::Error::other)
        })
        .expect("its ids");
    }
    let no_node = at("no-node");
    fs::create_dir_all(&no_node).expect("a home without its ids");
    // A profile that an earlier `setup claude` set up for `home`.
    let set_up = |name: &str, home: &Path| {
        let profile = at(name);
        fs::create_dir_all(&profile).expect("a profile");
        fs::write(profile.join("settings.json"), SETTINGS).expect("the settings");
        let words = harness::words(&profile, false);
        let mut child = Command::new(this_build());
        child
            .args(&words)
            .env("HIVE_HOME", home)
            .env("HOME", &user)
            .env("USERPROFILE", &user)
            .stdin(Stdio::null());
        let starts = starts();
        let earlier = child.output().expect("it ends");
        drop(starts);
        assert!(earlier.status.success(), "{}", said(&earlier));
        profile
    };
    // The step of the setup of `home` over the profile, which its child refuses.
    let step = |home: &Path, profile: &Path| {
        let mut real = Real {
            home: home.to_owned(),
            user: Some(user.clone()),
            this: this_build().to_owned(),
        };
        let step = Step::Child {
            program: this_build().to_owned(),
            words: harness::words(profile, false),
        };
        let settings = profile.join("settings.json");
        let before = fs::read(&settings).expect("the settings");
        let _starts = starts();
        let done = real.step(&step, &mut std::io::sink(), &mut |_| Ok(()));
        assert_eq!(
            fs::read(&settings).expect("the settings"),
            before,
            "the profile stays as it was"
        );
        done.map_err(|error| error.to_string())
    };
    let own = set_up("own", &folders.home);
    step(&folders.home, &own).expect("the entries are those that the step makes");
    step(&default, &set_up("of-the-default", &default)).expect("so are those of the default home");

    let half = set_up("half", &folders.home);
    let file = half.join("settings.json");
    let text = fs::read(&file).expect("the settings");
    let mut settings: serde_json::Value = serde_json::from_slice(&text).expect("JSON");
    settings["hooks"]
        .as_object_mut()
        .expect("the hooks")
        .remove("SessionStart")
        .expect("a hook of Hive");
    fs::write(&file, settings.to_string()).expect("the settings");
    for (home, profile, why) in [
        (&other, &own, "the entries are of another home"),
        (&folders.home, &half, "a hook of Hive is missing"),
    ] {
        let says = step(home, profile).expect_err(why);
        assert!(says.contains("setup run again is safe"), "{why}: {says}");
        assert!(!says.contains("--undo"), "{why}: {says}");
    }

    let unread = at("unread");
    fs::create_dir_all(&unread).expect("a profile");
    fs::write(unread.join("settings.json"), "{ \"model\": ").expect("half a file");
    let bare = set_up("bare", &folders.home);
    fs::remove_dir_all(folders.home.join("setup").join("claude")).expect("the records go");
    for (home, profile, why) in [
        (&no_node, &folders.profile, "nothing of Hive is in it"),
        (&folders.home, &unread, "the settings do not read"),
        (&folders.home, &bare, "its record is gone"),
    ] {
        let says = step(home, profile).expect_err(why);
        assert!(!says.contains("setup run again is safe"), "{why}: {says}");
    }
}

/// The binary of this build.
pub(crate) fn this_build() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_hive"))
}

/// The outcome that a run printed, which ended with `code`.
pub(crate) fn outcome(output: &Output, code: i32) -> Outcome {
    assert_eq!(output.status.code(), Some(code), "{}", said(output));
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("the outcome is JSON ({error}): {}", said(output)))
}

/// The state of each step of an outcome, by its name.
fn states(outcome: &Outcome) -> Vec<(String, State)> {
    outcome
        .steps
        .iter()
        .map(|ran| (ran.step.clone(), ran.state))
        .collect()
}

#[test]
fn setup_then_undo_with_remove_home_leaves_the_files_as_they_were() {
    let folders = Folders::new("setup-prefix-undo");
    let before = listed(folders.test.folder());
    let mut words = vec!["--no-logon"];
    words.extend(folders.config_dir());
    let set_up = outcome(&folders.setup(this_build(), &words), 0);
    let record = set_up.record.expect("setup leaves its record");
    assert_eq!(record.logon, Some(LogonDone::Started));
    assert_eq!(record.profiles(), std::slice::from_ref(&folders.profile));
    assert_eq!(
        fs::read(folders.program()).expect("the program is installed"),
        fs::read(this_build()).expect("the binary of this build reads")
    );
    assert_ne!(
        fs::read(folders.profile.join("settings.json")).expect("the settings read"),
        SETTINGS,
        "hive setup claude wrote Hive's entries"
    );
    // Undo runs from the installed program, as a person runs it: on Windows a copy removes the
    // program once undo has ended, and holds the output of undo until then.
    words.push("--undo");
    words.push("--remove-home");
    let undone = outcome(&folders.setup(&folders.program(), &words), 0);
    assert!(undone.undo);
    assert_eq!(undone.record, None);
    assert_eq!(
        listed(folders.test.folder()),
        before,
        "undo with --remove-home leaves every file as it was before setup"
    );
}

/// Setup lists the past sessions of the profile and says so; undo takes that entry off the list and
/// leaves the one of the person. A setup with `--no-import` lists nothing, and neither does the next.
#[test]
fn setup_lists_the_past_sessions_and_undo_takes_its_own_entry_off() {
    let folders = Folders::new("setup-prefix-past");
    let projects = folders.profile.join("projects");
    let project = projects.join("-work-one");
    fs::create_dir_all(&project).expect("a project");
    let transcript = project.join("10000000-0000-4000-8000-000000000001.jsonl");
    fs::write(&transcript, "{}\n").expect("a transcript");
    let home = folders.prefix_home();
    let on_the_list = || import::listed(&home, HARNESS).expect("the list reads");
    let of_import = |outcome: &Outcome| -> Vec<(State, String)> {
        let steps = outcome.steps.iter().filter(|ran| ran.step == "import");
        steps.map(|ran| (ran.state, ran.says.clone())).collect()
    };
    let mut words = vec!["--no-logon"];
    words.extend(folders.config_dir());
    let with = |more: &[&'static str]| [words.as_slice(), more].concat();

    let set_up = outcome(&folders.setup(this_build(), &words), 0);
    let said = of_import(&set_up);
    assert!(
        matches!(&said[..], [(State::Done, says)] if says.contains("the 1 conversation in it (3 bytes)")),
        "{said:?}"
    );
    assert_eq!(on_the_list(), std::slice::from_ref(&projects));
    let record = set_up.record.expect("a record");
    assert_eq!(record.listed, std::slice::from_ref(&projects));
    let again = outcome(&folders.setup(this_build(), &words), 0);
    assert_eq!(of_import(&again)[0].0, State::Skipped);
    assert_eq!(again.record.expect("a record").listed, record.listed);

    let theirs = folders.test.folder().join("theirs");
    import::add(&home, HARNESS, &theirs).expect("the person lists a folder");
    outcome(&folders.setup(this_build(), &with(&["--undo"])), 0);
    assert_eq!(on_the_list(), std::slice::from_ref(&theirs));

    for more in [&["--no-import"][..], &[]] {
        let left_out = outcome(&folders.setup(this_build(), &with(more)), 0);
        assert_eq!(of_import(&left_out)[0].0, State::Skipped);
        assert_eq!(on_the_list(), std::slice::from_ref(&theirs));
    }
    outcome(
        &folders.setup(this_build(), &with(&["--undo", "--remove-home"])),
        0,
    );
    assert_eq!(fs::read(&transcript).expect("it stays"), b"{}\n");
}

#[test]
fn undo_with_remove_home_keeps_a_folder_that_holds_no_hive() {
    let folders = Folders::new("setup-prefix-no-hive");
    let other = folders.test.folder().join("other");
    let letter = other.join("notes").join("deep").join("letter.txt");
    fs::create_dir_all(letter.parent().expect("a folder")).expect("the folders are made");
    fs::write(&letter, "kept").expect("the letter is written");
    let undone = outcome(
        &folders.setup(
            this_build(),
            &[
                "--home",
                other.to_str().expect("a path of the test is text"),
                "--no-logon",
                "--no-harness",
                "--undo",
                "--remove-home",
            ],
        ),
        0,
    );
    let kept = undone
        .steps
        .iter()
        .find(|ran| ran.step == "remove_home")
        .expect("the step of the home is named");
    assert_eq!(kept.state, State::Skipped, "{kept:?}");
    assert!(kept.says.contains("holds no Hive"), "{kept:?}");
    assert_eq!(
        fs::read_to_string(&letter).expect("the letter stays"),
        "kept"
    );
}

/// What the step of the home says in an outcome, and its state.
fn of_the_home(outcome: &Outcome) -> (State, String) {
    let step = outcome.steps.iter().find(|ran| ran.step == "remove_home");
    let step = step.expect("the step of the home is named");
    (step.state, step.says.clone())
}

/// A home made in a folder that held files of the person, who wrote more into it since: undo takes
/// what Hive made and nothing else, says what stays, before in the dry run and after, and ends
/// with 0. The next undo finds no Hive there.
#[test]
fn undo_with_remove_home_keeps_what_a_person_has_in_the_home() {
    let folders = Folders::new("setup-prefix-theirs");
    let home = folders.prefix_home();
    let write = |path: &str| {
        let file = home.join(path);
        fs::create_dir_all(file.parent().expect("a folder")).expect("its folder is made");
        fs::write(file, "kept").expect("the file is written");
    };
    write("letters/letter.txt");
    write("notes.txt");
    let words = ["--no-logon", "--no-harness"];
    outcome(&folders.setup(this_build(), &words), 0);
    write("rules.toml");
    write("logs/mine.txt");

    let undo = ["--no-logon", "--no-harness", "--undo", "--remove-home"];
    let mut would = undo.to_vec();
    would.push("--dry-run");
    let (state, says) = of_the_home(&outcome(&folders.setup(this_build(), &would), 0));
    let stays = PathBuf::from("logs").join("mine.txt");
    let stays = format!(
        "it holds 4 entries that Hive did not make: letters, {}, notes.txt, rules.toml",
        stays.display()
    );
    assert_eq!(state, State::Planned);
    assert!(says.ends_with(&stays), "{says}");
    for path in [FILE, "setup/install.json", "logs/daemon.log", "notes.txt"] {
        assert!(home.join(path).is_file(), "the dry run removes no {path}");
    }

    let (state, says) = of_the_home(&outcome(&folders.setup(this_build(), &undo), 0));
    assert_eq!(state, State::Done);
    assert!(says.ends_with(&stays), "{says}");
    let left: Vec<PathBuf> = listed(&home).into_keys().collect();
    let expected = [
        "letters",
        "letters/letter.txt",
        "logs",
        "logs/mine.txt",
        "notes.txt",
        "rules.toml",
    ];
    assert_eq!(left, expected.map(PathBuf::from));

    let (state, says) = of_the_home(&outcome(&folders.setup(this_build(), &undo), 0));
    assert_eq!(state, State::Skipped);
    assert!(says.contains("holds no Hive"), "{says}");
    assert_eq!(listed(&home).len(), expected.len());
}

/// A folder in which another program has files under names of Hive's: setup and its dry run refuse it
/// and change nothing, and undo finds no Hive there and takes nothing.
#[test]
fn setup_refuses_a_folder_that_holds_names_of_hives_and_is_no_home() {
    let folders = Folders::new("setup-prefix-strangers");
    let other = folders.test.folder().join("other");
    for (file, text) in [
        ("hive.db", "SQLite format 3\0 of another program"),
        ("ids.json", "{\"customers\":[1,2,3]}"),
        ("open.html", "a page"),
        ("vault/files/team/mail.age", "a letter"),
        ("letter.txt", "a letter"),
    ] {
        let file = other.join(file);
        fs::create_dir_all(file.parent().expect("a folder")).expect("its folder is made");
        fs::write(file, text).expect("the file is written");
    }
    let before = listed(folders.test.folder());
    let named = other.to_str().expect("a path of the test is text");
    let words = ["--home", named, "--no-logon", "--no-harness"];
    for more in [&[][..], &["--dry-run"]] {
        let ran = folders.setup(this_build(), &[&words[..], more].concat());
        assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
        let said = String::from_utf8_lossy(&ran.stderr);
        assert!(
            said.contains("is no home of Hive, and holds 4 entries under names that Hive gives its own files: hive.db, ids.json, open.html, vault"),
            "{said}"
        );
        assert_eq!(listed(folders.test.folder()), before, "nothing changed");
    }
    let undo = [&words[..], &["--undo", "--remove-home"]].concat();
    let (state, says) = of_the_home(&outcome(&folders.setup(this_build(), &undo), 0));
    assert_eq!(state, State::Skipped);
    assert!(says.contains("holds no Hive"), "{says}");
    assert_eq!(listed(folders.test.folder()), before, "nothing changed");
}

/// The input of a hook of a session that is still open.
const HOOK: &[u8] = br#"{"session_id":"10000000-0000-4000-8000-000000000001","transcript_path":"/work/shop/t.jsonl","cwd":"/work/shop","hook_event_name":"UserPromptSubmit","prompt":"Look."}"#;

/// Runs the hook of Claude Code in `home`, as a session with Hive's hooks does.
fn hook(home: &Path) {
    let starts = starts();
    let mut child = Command::new(this_build())
        .args(["hook", "claude-code"])
        .env("HIVE_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the hook starts");
    drop(starts);
    std::io::Write::write_all(&mut child.stdin.take().expect("its input"), HOOK)
        .expect("it takes the input");
    assert!(child.wait().expect("it ends").success());
}

/// A person who deletes the home by hand while a session still has Hive's hooks finds it there again
/// with the next hook: setup goes on in it and says so, and undo takes it away.
#[test]
fn setup_goes_on_in_a_home_that_was_deleted_and_that_a_hook_made_again() {
    let folders = Folders::new("setup-prefix-deleted");
    let home = folders.prefix_home();
    let words = ["--no-logon", "--no-harness"];
    let undo = ["--no-logon", "--no-harness", "--undo", "--remove-home"];
    outcome(&folders.setup(this_build(), &words), 0);
    let stopped = run(this_build(), ["daemon", "stop"], &home, &folders.profile);
    assert!(stopped.status.success(), "{}", said(&stopped));
    // The log of a real start is told by its bytes, as what a first start that was killed leaves.
    let alone = folders.test.folder().join("alone");
    let log = Path::new("logs").join("daemon.log");
    fs::create_dir_all(alone.join("logs")).expect("a folder of a log");
    fs::copy(home.join(&log), alone.join(&log)).expect("the log is copied");
    assert_eq!(hive::setup::made::unproven(&alone).left, [log]);

    // Windows lets go of the files of the process a moment after its end.
    let mut tries = 0;
    while let Err(error) = fs::remove_dir_all(&home) {
        tries += 1;
        assert!(tries < 100, "the person deletes the home: {error}");
        hive::setup::joins::pause(std::time::Duration::from_millis(100));
    }
    hook(&home);
    let spooled = Path::new("spool").join("claude-code").join("open.log");
    assert!(home.join(&spooled).is_file());

    let mut would = words.to_vec();
    would.push("--dry-run");
    for words in [&would[..], &words] {
        let set_up = outcome(&folders.setup(this_build(), words), 0);
        assert_eq!(set_up.steps[0].step, "home");
        let says = &set_up.steps[0].says;
        assert!(
            says.contains("holds what an earlier Hive or its hooks left there")
                && says.ends_with(&spooled.display().to_string()),
            "{says}"
        );
    }
    let again = outcome(&folders.setup(this_build(), &words), 0);
    assert_ne!(again.steps[0].step, "home", "it is a home now");
    let (state, says) = of_the_home(&outcome(&folders.setup(this_build(), &undo), 0));
    assert_eq!(state, State::Done, "{says}");
    assert!(!home.exists());

    // The hook comes once more after undo, and an import beside it: undo takes that as well.
    hook(&home);
    let projects = folders.test.folder().join("projects");
    fs::create_dir_all(&projects).expect("a folder of transcripts");
    let projects = projects.to_str().expect("a path of the test is text");
    run(
        this_build(),
        ["import", "transcripts", projects],
        &home,
        &folders.profile,
    );
    assert!(home.join("import").join("claude-code").is_file());
    let (state, says) = of_the_home(&outcome(&folders.setup(this_build(), &undo), 0));
    assert_eq!(state, State::Done, "{says}");
    assert!(!home.exists());
}

/// An undo that ended after the record went, as one of an earlier build may: the next finds the
/// database and takes the home away.
#[test]
fn undo_with_remove_home_goes_on_where_the_record_went_first() {
    let folders = Folders::new("setup-prefix-no-record");
    let words = ["--no-logon", "--no-harness"];
    outcome(&folders.setup(this_build(), &words), 0);
    let home = folders.prefix_home();
    record::remove(&home).expect("the record goes");
    let undo = ["--no-logon", "--no-harness", "--undo", "--remove-home"];
    let (state, says) = of_the_home(&outcome(&folders.setup(this_build(), &undo), 0));
    assert_eq!(state, State::Done, "{says}");
    assert!(!home.exists());
}

/// Undo in two steps, the home in the second: the record went with the first, and the folder of the
/// prefix goes with the second all the same.
#[test]
fn undo_in_two_steps_leaves_no_folder_of_the_prefix() {
    let folders = Folders::new("setup-prefix-two-steps");
    let before = listed(folders.test.folder());
    let words = ["--no-logon", "--no-harness"];
    outcome(&folders.setup(this_build(), &words), 0);
    let undo = [&words[..], &["--undo"]].concat();
    outcome(&folders.setup(this_build(), &undo), 0);
    assert!(folders.prefix_home().is_dir(), "the home is kept");
    let undo = [&undo[..], &["--remove-home"]].concat();
    outcome(&folders.setup(this_build(), &undo), 0);
    assert_eq!(listed(folders.test.folder()), before);
}

#[test]
fn setup_twice_changes_nothing_the_second_time() {
    let folders = Folders::new("setup-prefix-twice");
    let mut words = vec!["--no-logon"];
    words.extend(folders.config_dir());
    outcome(&folders.setup(this_build(), &words), 0);
    let record = fs::read(record::file(&folders.prefix_home())).expect("the record reads");
    let settings = fs::read(folders.profile.join("settings.json")).expect("the settings read");
    let again = outcome(&folders.setup(&folders.program(), &words), 0);
    let skipped: Vec<String> = again
        .steps
        .iter()
        .filter(|ran| ran.state == State::Skipped)
        .map(|ran| ran.step.clone())
        .collect();
    assert_eq!(
        skipped,
        ["place_binary", "add_path", "harness", "import"],
        "the binary is the installed one, the path is left, the profile is set, and its past sessions are listed: {again:?}"
    );
    assert_eq!(
        fs::read(record::file(&folders.prefix_home())).expect("the record reads"),
        record,
        "the record is as it was"
    );
    assert_eq!(
        fs::read(folders.profile.join("settings.json")).expect("the settings read"),
        settings,
        "the profile is as it was"
    );
    words.extend(["--undo", "--remove-home"]);
    outcome(&folders.setup(&folders.program(), &words), 0);
}

/// Lets every user write into `home`, as a folder that a person made with wide rights before the setup.
fn let_others_write(home: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(home, fs::Permissions::from_mode(0o777)).expect("its mode");
    }
    #[cfg(windows)]
    {
        // Everyone, by its well-known security identifier.
        let given = Command::new("icacls")
            .arg(home)
            .args(["/grant", "*S-1-1-0:(OI)(CI)M"])
            .stdout(Stdio::null())
            .status()
            .expect("icacls runs");
        assert!(given.success(), "icacls gives everyone the right to write");
    }
}

/// Setup says at its end that other users can write into the home, with the command that mends it, and says nothing of a
/// home that is the user's alone. Undo, which leaves the home, says nothing of its rights.
#[test]
fn setup_says_that_others_can_write_into_the_home() {
    let folders = Folders::new("setup-prefix-open");
    let words = ["--no-logon", "--no-harness"];
    let first = folders.setup(this_build(), &words);
    outcome(&first, 0);
    let of = |output: &Output| String::from_utf8_lossy(&output.stderr).into_owned();
    let mends = if cfg!(windows) {
        "icacls"
    } else {
        "chmod go-w"
    };
    assert!(!of(&first).contains(mends), "{}", of(&first));
    let_others_write(&folders.prefix_home());
    let open = folders.setup(&folders.program(), &words);
    outcome(&open, 0);
    let said = of(&open);
    assert!(said.contains("others may write into the home"), "{said}");
    assert!(said.contains(&format!("To mend it, run {mends}")), "{said}");
    let undone = folders.setup(this_build(), &[&words[..], &["--undo"]].concat());
    outcome(&undone, 0);
    assert!(folders.prefix_home().is_dir(), "undo leaves the home");
    assert!(!of(&undone).contains(mends), "{}", of(&undone));
    outcome(
        &folders.setup(
            this_build(),
            &[&words[..], &["--undo", "--remove-home"]].concat(),
        ),
        0,
    );
}

/// Setup looks for another `hive` before its own on the path of the terminal, and says it at its end.
/// It says too that a page which was open needs a new code.
#[cfg(target_os = "linux")]
#[test]
fn setup_ends_with_the_hive_that_a_terminal_finds_first_and_the_new_code_of_a_page() {
    let folders = Folders::new("setup-prefix-first");
    let older = older_build(&folders);
    let user = user_of(&folders);
    let (old, bin) = (
        older.parent().expect("a folder"),
        folders.prefix.join("bin"),
    );
    let setup = |path: &[&Path]| {
        let starts = starts();
        let child = Command::new(this_build())
            .args(["setup", "--prefix"])
            .arg(&folders.prefix)
            .args(["--no-logon", "--no-harness"])
            .env("HIVE_HOME", &folders.home)
            .env(START_IN_SESSION, "1")
            .env("HOME", &user)
            .env("SHELL", "/bin/bash")
            .env("PATH", std::env::join_paths(path).expect("a path"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("setup starts");
        drop(starts);
        let ran = child.wait_with_output().expect("setup ends");
        assert!(ran.status.success(), "{}", said(&ran));
        String::from_utf8_lossy(&ran.stdout).into_owned()
    };
    // The first setup makes the home, and each one after it puts a new daemon in the place of one.
    for (path, first, page) in [
        ([Path::new("/usr/bin"), old], false, false),
        ([old, &bin], true, true),
        ([&bin, old], false, true),
    ] {
        let says = setup(&path);
        let names = format!("another hive stands first on the path, {}", older.display());
        assert_eq!(says.contains(&names), first, "{path:?}: {says}");
        assert_eq!(
            says.contains("asks for a new code"),
            page,
            "{path:?}: {says}"
        );
    }
    let undo = ["--no-logon", "--no-harness", "--undo", "--remove-home"];
    outcome(&folders.setup(this_build(), &undo), 0);
}

/// The invented user's folder of a test, with a start file of bash whose last line has no end.
#[cfg(unix)]
fn user_of(folders: &Folders) -> PathBuf {
    let user = folders.test.folder().join("user");
    fs::create_dir_all(&user).expect("the user's folder is made");
    fs::write(user.join(".bashrc"), b"alias ll='ls -l'").expect("a start file is written");
    user
}

/// Runs `hive setup` with the path under `prefix`, in the invented user's folder of the test.
#[cfg(unix)]
fn with_path(folders: &Folders, prefix: &Path, program: &Path, words: &[&str]) -> Output {
    let starts = starts();
    let child = Command::new(program)
        .args(["setup", "--prefix"])
        .arg(prefix)
        .args(["--no-logon", "--no-harness", "--json"])
        .args(words)
        .env("HIVE_HOME", &folders.home)
        .env(START_IN_SESSION, "1")
        .env("HOME", folders.test.folder().join("user"))
        .env("SHELL", "/bin/bash")
        .env("PATH", "/usr/bin:/bin")
        .env_remove("ZDOTDIR")
        .env_remove("XDG_CONFIG_HOME")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("setup starts");
    drop(starts);
    child.wait_with_output().expect("setup ends")
}

/// The step of the path in an outcome.
#[cfg(unix)]
fn of_the_path(outcome: &Outcome) -> hive::setup::steps::Ran {
    let step = outcome.steps.iter().find(|ran| ran.step == "add_path");
    step.expect("a step of the path").clone()
}

/// A later start file that does not read stops setup, and undo by the record that it left takes
/// the block out of the files before it.
#[cfg(unix)]
#[test]
fn undo_after_a_start_file_failed_takes_back_those_written_before_it() {
    let folders = Folders::new("setup-prefix-path-fails");
    let user = user_of(&folders);
    fs::create_dir(user.join(".zshenv")).expect("a folder where a start file would be");
    let before = listed(&user);
    let failed = outcome(&with_path(&folders, &folders.prefix, this_build(), &[]), 1);
    assert_eq!(of_the_path(&failed).state, State::Failed, "{failed:?}");
    assert_ne!(listed(&user), before, "the files before it are written");
    let words = ["--undo", "--remove-home"];
    outcome(
        &with_path(&folders, &folders.prefix, this_build(), &words),
        0,
    );
    assert_eq!(listed(&user), before, "undo gives the files back");
}

/// Setup under a second prefix: the start files name the folder of the last setup, as its step
/// says, and undo of both leaves the files as they were.
#[cfg(unix)]
#[test]
fn setup_under_another_prefix_puts_that_one_on_the_path() {
    let folders = Folders::new("setup-prefix-path-two");
    let user = user_of(&folders);
    let before = listed(&user);
    let other = folders.test.folder().join("other");
    outcome(&with_path(&folders, &folders.prefix, this_build(), &[]), 0);
    let second = outcome(&with_path(&folders, &other, this_build(), &[]), 0);
    let step = of_the_path(&second);
    assert_eq!(step.state, State::Done, "{step:?}");
    let bin = |prefix: &Path| prefix.join("bin").display().to_string();
    assert!(step.says.contains(&bin(&other)), "{step:?}");
    for name in [".profile", ".bashrc"] {
        let text = fs::read_to_string(user.join(name)).expect("the start file reads");
        assert!(text.contains(&bin(&other)), "{name}: {text}");
        assert!(!text.contains(&bin(&folders.prefix)), "{name}: {text}");
    }
    let words = ["--undo", "--remove-home"];
    outcome(&with_path(&folders, &other, this_build(), &words), 0);
    outcome(
        &with_path(&folders, &folders.prefix, this_build(), &words),
        0,
    );
    assert_eq!(listed(&user), before, "undo leaves the files as they were");
}

/// An upgrade, and then undo, over a line that the person wrote between the marks of a start file:
/// the line stays through both, and undo names the file.
#[cfg(unix)]
#[test]
fn an_upgrade_and_undo_keep_a_line_that_the_person_wrote_between_the_marks() {
    let folders = Folders::new("setup-prefix-path-line");
    let user = user_of(&folders);
    let older = older_build(&folders);
    outcome(&with_path(&folders, &folders.prefix, &older, &[]), 0);
    let file = user.join(".bashrc");
    let text = fs::read_to_string(&file).expect("the start file reads");
    let mine = "alias gs='git status'\n# <<< hive <<<";
    let changed = text.replace("# <<< hive <<<", mine);
    assert_ne!(changed, text);
    fs::write(&file, &changed).expect("the person adds a line");
    let upgraded = outcome(&with_path(&folders, &folders.prefix, this_build(), &[]), 0);
    assert_eq!(of_the_path(&upgraded).state, State::Skipped, "{upgraded:?}");
    assert_eq!(fs::read_to_string(&file).expect("it reads"), changed);
    let words = ["--undo", "--remove-home"];
    let undone = outcome(
        &with_path(&folders, &folders.prefix, this_build(), &words),
        0,
    );
    let step = undone.steps.iter().find(|ran| ran.step == "remove_path");
    let says = &step.expect("a step of the path").says;
    assert!(says.contains(&file.display().to_string()), "{says}");
    assert!(!says.contains(".profile"), "{says}");
    let left = fs::read_to_string(&file).expect("it reads");
    assert!(left.contains(mine), "{left}");
    assert!(!left.contains("PATH="), "{left}");
    assert!(!user.join(".profile").exists());
}

/// A setup of an older build that failed at a later start file left a record that names none. The
/// first undo goes by that record and removes it, and the second finds the blocks by themselves.
#[cfg(unix)]
#[test]
fn a_second_undo_finds_the_blocks_that_the_record_of_an_older_build_does_not_name() {
    let folders = Folders::new("setup-prefix-path-older");
    let user = user_of(&folders);
    let failing = user.join(".zshenv");
    fs::create_dir(&failing).expect("a folder where a start file would be");
    let before = listed(&user);
    outcome(&with_path(&folders, &folders.prefix, this_build(), &[]), 1);
    let home = folders.prefix_home();
    let mut record = record::read(&home).expect("it reads").expect("a record");
    record.path = record::PathDone::NotAsked;
    record::write(&home, &record).expect("the record of the older build");
    let undo = || {
        outcome(
            &with_path(&folders, &folders.prefix, this_build(), &["--undo"]),
            0,
        )
    };
    undo();
    assert_ne!(listed(&user), before, "the record names no start file");
    undo();
    assert_eq!(
        listed(&user),
        before,
        "the second undo gives the files back"
    );
}

/// Setup with the path, as a person runs it twice in one shell: the `PATH` of the second run lacks
/// the folder still, and the start files hold the block. On Windows the path is a value of the
/// user's registry, which no test of a process changes: `path::tests` holds it in a key of its own.
#[cfg(unix)]
#[test]
fn setup_twice_in_one_shell_writes_the_start_files_once() {
    let folders = Folders::new("setup-prefix-path");
    let user = user_of(&folders);
    let before = listed(&user);
    let setup = |program: &Path, words: &[&str]| {
        outcome(&with_path(&folders, &folders.prefix, program, words), 0)
    };
    let first = setup(this_build(), &[]);
    assert_eq!(of_the_path(&first).state, State::Done, "{first:?}");
    let written = listed(&user);
    assert_ne!(written, before, "setup writes the start files");
    let again = setup(&folders.program(), &[]);
    let step = of_the_path(&again);
    assert_eq!(step.state, State::Skipped, "nothing is written: {step:?}");
    assert!(step.says.contains("nothing is written"), "{step:?}");
    assert_eq!(listed(&user), written, "the start files are as they were");
    assert_eq!(
        again.record.expect("a record").path,
        first.record.expect("a record").path,
        "the record names the start files still"
    );
    setup(&folders.program(), &["--undo", "--remove-home"]);
    assert_eq!(
        listed(&user),
        before,
        "undo leaves the start files as they were"
    );
}

/// An older binary, which runs as this build does and differs from it by a tail of bytes, so a test
/// tells which of the two is in place.
pub(crate) fn older_build(folders: &Folders) -> PathBuf {
    let older = folders.test.folder().join("older");
    fs::create_dir_all(&older).expect("a folder of the older binary is made");
    let older = older.join(if cfg!(windows) { "hive.exe" } else { "hive" });
    let mut bytes = fs::read(this_build()).expect("this build reads");
    bytes.extend_from_slice(b"older");
    let starts = starts();
    fs::write(&older, &bytes).expect("the older binary is written");
    fs::set_permissions(
        &older,
        fs::metadata(this_build())
            .expect("this build is there")
            .permissions(),
    )
    .expect("the older binary runs");
    drop(starts);
    older
}

#[test]
fn an_upgrade_under_a_prefix_replaces_the_binary_and_keeps_the_home() {
    let folders = Folders::new("setup-prefix-upgrade");
    let older = older_build(&folders);
    let bytes = fs::read(&older).expect("the older binary reads");
    let words = ["--no-logon", "--no-harness"];
    outcome(&folders.setup(&older, &words), 0);
    assert!(
        folders.prefix_home().join(FILE).is_file(),
        "the daemon made the database of the home"
    );
    assert_eq!(
        fs::read(folders.program()).expect("the program reads"),
        bytes,
        "the older binary is in place"
    );
    let kept = folders.prefix_home().join("kept.txt");
    fs::write(&kept, "kept").expect("a file of the home is written");
    let upgraded = outcome(&folders.setup(this_build(), &words), 0);
    let states = states(&upgraded);
    let stop = states
        .iter()
        .position(|(step, _)| step == "stop_daemon")
        .expect("the daemon is stopped through the installed binary");
    let place = states
        .iter()
        .position(|(step, _)| step == "place_binary")
        .expect("the binary is placed");
    assert!(
        stop < place,
        "the daemon stops before its binary is replaced"
    );
    assert_eq!(states[place].1, State::Done);
    assert!(
        upgraded.steps[place].says.contains("is replaced"),
        "{:?}",
        upgraded.steps[place]
    );
    assert!(
        folders.prefix_home().join(FILE).is_file(),
        "the database of the home stays"
    );
    assert_eq!(
        fs::read_to_string(&kept).expect("the file of the home stays"),
        "kept"
    );
    assert!(
        fs::read(folders.program()).expect("the program reads")
            == fs::read(this_build()).expect("this build reads"),
        "the binary is this build"
    );
    assert!(
        hive::setup::binary::leftovers(&folders.program()).is_empty(),
        "nothing is left beside the program"
    );
    // A file of the person would stay, and the prefix with it.
    fs::remove_file(&kept).expect("the person takes the file out");
    outcome(
        &folders.setup(
            &folders.program(),
            &["--no-logon", "--no-harness", "--undo", "--remove-home"],
        ),
        0,
    );
    assert!(
        !folders.prefix.exists(),
        "undo leaves no prefix that setup made"
    );
}

/// A daemon that runs from another folder goes on beside no setup: the first one stops it, and so does
/// one that is run again from setup's own place. The daemon of setup serves then, and a setup that
/// finds that one leaves it as it is.
#[test]
fn setup_stops_a_daemon_of_another_program_and_starts_its_own() {
    let folders = Folders::new("setup-prefix-another");
    let (home, program) = (folders.prefix_home(), folders.program());
    let older = older_build(&folders);
    let daemon = |program: &Path, word: &str| {
        let ran = run(program, ["daemon", word], &home, &folders.profile);
        assert!(ran.status.success(), "{}", said(&ran));
    };
    let words = ["--no-logon", "--no-harness"];
    for installed in [false, true] {
        if installed {
            daemon(&program, "stop");
        }
        daemon(&older, "start");
        let found = serving(&home, &program);
        let ran = folders.setup(if installed { &program } else { this_build() }, &words);
        if !program.is_file() {
            // Nothing else would stop it once the test has failed.
            daemon(&older, "stop");
        }
        assert!(
            matches!(&found, Serving::Other(file) if same_file(file, &older)),
            "{found:?}"
        );
        let set_up = outcome(&ran, 0);
        let stopped = set_up.steps.iter().find(|ran| ran.step == "stop_daemon");
        let stopped = stopped.expect("setup stops it");
        assert_eq!(stopped.state, State::Done);
        assert!(stopped.says.contains("older"), "{}", stopped.says);
        assert_eq!(
            serving(&home, &program),
            Serving::Ours,
            "installed: {installed}"
        );
    }
    let before = fs::read(home.join("daemon.json")).expect("the daemon names itself");
    let again = outcome(&folders.setup(&program, &words), 0);
    assert!(again.steps.iter().all(|ran| ran.step != "stop_daemon"));
    let after = fs::read(home.join("daemon.json")).expect("the daemon names itself");
    assert_eq!(after, before, "the same daemon goes on");
    let undo = ["--no-logon", "--no-harness", "--undo", "--remove-home"];
    outcome(&folders.setup(this_build(), &undo), 0);
}

/// Setup and undo keep each other out by one lock over the home. The one that finds it held says so
/// and changes nothing, also from a terminal with other folders of temporary files and of local data.
/// A setup that was killed holds it no more.
#[test]
fn one_setup_or_undo_at_a_time_works_on_a_home() {
    let folders = Folders::new("setup-prefix-alone");
    let home = folders.prefix_home();
    let layout = Layout::under(System::here(), &folders.prefix, None).expect("a full path");
    let words = ["--no-logon", "--no-harness"];
    let undo = ["--no-logon", "--no-harness", "--undo", "--remove-home"];
    // A terminal whose variables name other folders than those of this test.
    let elsewhere = folders.test.folder().join("elsewhere");
    fs::create_dir(&elsewhere).expect("a folder of the other terminal");
    let other_terminal = |words: &[&str]| {
        let mut command = Command::new(this_build());
        command
            .args(["setup", "--prefix"])
            .arg(&folders.prefix)
            .arg("--no-path")
            .args(words)
            .env("HIVE_HOME", &folders.home)
            .env(START_IN_SESSION, "1")
            .env("CLAUDE_CONFIG_DIR", &folders.profile)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for name in ["HOME", "USERPROFILE"] {
            command.env(name, folders.test.folder());
        }
        for name in ["TEMP", "TMP", "TMPDIR", "LOCALAPPDATA"] {
            command.env(name, &elsewhere);
        }
        let starts = starts();
        let child = command.spawn().expect("setup starts");
        drop(starts);
        child
    };
    let refused = |words: &[&str]| {
        let held = alone(&layout, true, &[]).expect("nobody holds it");
        assert!(matches!(held, Alone::Held(_)));
        let before = listed(folders.test.folder());
        let ran = other_terminal(words).wait_with_output().expect("it ends");
        assert_eq!(ran.status.code(), Some(1), "{}", said(&ran));
        assert!(ran.stdout.is_empty(), "{}", said(&ran));
        let errors = String::from_utf8_lossy(&ran.stderr).into_owned();
        assert_eq!(errors.lines().count(), 1, "{errors}");
        assert!(errors.contains("another setup or undo of "), "{errors}");
        assert_eq!(listed(folders.test.folder()), before, "{words:?}");
    };
    refused(&words);
    // One that is killed at its first line, before it places the program.
    let mut child = other_terminal(&words);
    let mut line = String::new();
    let mut output = BufReader::new(child.stdout.take().expect("its output"));
    output.read_line(&mut line).expect("its first line");
    assert!(line.starts_with("hive setup: "), "{line}");
    child.kill().expect("it is killed");
    child.wait().expect("it is gone");
    let next = folders.setup(this_build(), &words);
    outcome(&next, 0);
    let errors = String::from_utf8_lossy(&next.stderr);
    assert!(!errors.contains("no lock is taken"), "{errors}");
    // A daemon that runs writes files of its own, and Windows lets nobody read those that it locks.
    let stopped = run(this_build(), ["daemon", "stop"], &home, &folders.profile);
    assert!(stopped.status.success(), "{}", said(&stopped));
    refused(&undo);
    refused(&words);
    outcome(&folders.setup(this_build(), &undo), 0);
}

/// Where the new daemon does not come up, and neither does the one before, the last line of setup says
/// how to start one, once: that command starts it as soon as what was in the way is gone.
#[test]
fn a_setup_whose_daemon_does_not_come_up_ends_with_how_to_start_one() {
    let folders = Folders::new("setup-prefix-no-daemon");
    let (home, program) = (folders.prefix_home(), folders.program());
    let older = older_build(&folders);
    let daemon = |program: &Path, word: &str| {
        let ran = run(program, ["daemon", word], &home, &folders.profile);
        assert!(ran.status.success(), "{}", said(&ran));
    };
    let words = ["--no-logon", "--no-harness"];
    daemon(&older, "start");
    // The daemon that runs has read its ids, and no other start reads these.
    let ids = home.join("ids.json");
    let kept = fs::read(&ids).expect("the ids read");
    fs::write(&ids, "{}").expect("the ids are damaged");
    for by_hand in [false, true] {
        let ran = folders.setup(this_build(), &words);
        let errors = String::from_utf8_lossy(&ran.stderr).into_owned();
        let failed = outcome(&ran, 1);
        let mut ends = vec![("logon".to_owned(), State::Failed)];
        if !by_hand {
            // The new program, and then the one before.
            ends.extend([(); 2].map(|()| ("start_again".to_owned(), State::Failed)));
        }
        let all = states(&failed);
        assert_eq!(all[all.len() - ends.len()..], ends, "{failed:?}");
        let mut again = failed.steps.iter().filter(|ran| ran.step == "start_again");
        let through = [&program, &older].map(|program| program.display().to_string());
        assert!(
            again.all(|ran| through.iter().any(|program| ran.says.contains(program))),
            "from setup's place, and not from the download: {failed:?}"
        );
        let last = errors.lines().last().expect("setup says how it ended");
        assert!(last.contains(&home.display().to_string()), "{errors}");
        let start = hive::setup::harness::typed(&program, "daemon start");
        let ends = format!("With HIVE_HOME set to it, this starts one: {start}");
        assert!(last.ends_with(&ends), "{errors}");
        assert_eq!(errors.matches("no daemon runs in ").count(), 1, "{errors}");
    }
    fs::write(&ids, &kept).expect("the ids are whole again");
    daemon(&program, "start");
    assert_eq!(serving(&home, &program), Serving::Ours);
    let undo = ["--no-logon", "--no-harness", "--undo", "--remove-home"];
    outcome(&folders.setup(this_build(), &undo), 0);
}

/// An upgrade that fails after it stopped the daemon leaves the home with a daemon, and says the
/// failure once. One that found no daemon starts none.
#[test]
fn a_setup_that_fails_after_it_stopped_the_daemon_starts_it_again() {
    let folders = Folders::new("setup-prefix-fails");
    let words = ["--no-logon", "--no-harness"];
    let daemon = |word: &str| {
        run(
            &folders.program(),
            ["daemon", word],
            &folders.prefix_home(),
            &folders.profile,
        )
    };
    outcome(&folders.setup(this_build(), &words), 0);
    let ran = daemon("status");
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    // A folder in the place of the new file, which setup writes beside the binary: the binary is
    // not replaced.
    let new = hive::setup::binary::beside(&folders.program(), hive::setup::binary::NEW);
    fs::create_dir(&new).expect("a folder where the new file would be");
    let failing = folders.setup(this_build(), &words);
    let failed = outcome(&failing, 1);
    let ends = states(&failed);
    assert_eq!(
        ends[ends.len() - 3..],
        [
            ("stop_daemon".to_owned(), State::Done),
            ("place_binary".to_owned(), State::Failed),
            ("start_again".to_owned(), State::Done),
        ],
        "{failed:?}"
    );
    let errors = String::from_utf8_lossy(&failing.stderr).into_owned();
    assert_eq!(
        errors.matches("write the bytes of").count(),
        1,
        "the failure is said once: {errors}"
    );
    assert!(
        errors.contains("hive setup: stopped: the step place_binary failed: ")
            && errors.contains(" again goes on from there"),
        "the step and what to run next: {errors}"
    );
    let runs = daemon("status");
    assert_eq!(
        runs.status.code(),
        Some(0),
        "the home has its daemon again: {}",
        said(&runs)
    );
    // The person stopped the daemon: setup that fails leaves it stopped.
    let stopped = daemon("stop");
    assert_eq!(stopped.status.code(), Some(0), "{}", said(&stopped));
    let failed = outcome(&folders.setup(this_build(), &words), 1);
    assert_eq!(
        states(&failed).last(),
        Some(&("place_binary".to_owned(), State::Failed)),
        "{failed:?}"
    );
    assert_ne!(
        daemon("status").status.code(),
        Some(0),
        "no daemon is started that did not run"
    );
    // What was in the way is gone, and setup again goes on.
    fs::remove_dir(&new).expect("the folder goes");
    outcome(&folders.setup(this_build(), &words), 0);
    let ran = daemon("status");
    assert_eq!(ran.status.code(), Some(0), "{}", said(&ran));
    outcome(
        &folders.setup(
            &folders.program(),
            &["--no-logon", "--no-harness", "--undo", "--remove-home"],
        ),
        0,
    );
}

#[test]
fn a_newer_database_stops_setup_before_it_changes_anything() {
    let folders = Folders::new("setup-prefix-newer");
    let home = folders.prefix_home();
    fs::create_dir_all(&home).expect("the home is made");
    let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(5))
        .expect("a seeded source never fails");
    SqliteStore::open(&home, made, &Roots::default(), Pause::none())
        .unwrap_or_else(|error| panic!("the store of {} opens: {error}", home.display()))
        .store
        .close()
        .expect("the store closes");
    // A newer Hive wrote it: the version of its schema is one above what this build knows, in the
    // four bytes of the user version at byte 60 of the file, as SQLite keeps them.
    let file = home.join(FILE);
    let mut bytes = fs::read(&file).expect("the database reads");
    let newer = schema::known() + 1;
    bytes[60..64].copy_from_slice(&newer.to_be_bytes());
    fs::write(&file, bytes).expect("the database is written");
    let before = listed(folders.test.folder());
    let mut words = vec!["--no-logon"];
    words.extend(folders.config_dir());
    let refused = folders.setup(this_build(), &words);
    let outcome = outcome(&refused, 1);
    assert_eq!(states(&outcome), [("guard".to_owned(), State::Failed)]);
    assert!(
        outcome.steps[0].says.contains("newer Hive"),
        "the store's own message says why: {}",
        outcome.steps[0].says
    );
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("stopped"),
        "{}",
        said(&refused)
    );
    assert_eq!(
        listed(folders.test.folder()),
        before,
        "setup changes nothing over a database of a newer Hive"
    );
}

#[test]
fn a_database_whose_version_cannot_be_read_stops_setup_before_it_changes_anything() {
    let folders = Folders::new("setup-prefix-unread");
    let home = folders.prefix_home();
    fs::create_dir_all(&home).expect("the home is made");
    // A home of Hive by its ids, whose database is damaged. Without them, the folder is no home, and
    // setup refuses it before the guard.
    ids::kept(&home, || {
        draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(8))
            .map_err(std::io::Error::other)
    })
    .expect("the ids are written");
    let file = home.join(FILE);
    fs::write(&file, b"no database").expect("the file is written");
    let before = listed(folders.test.folder());
    let mut words = vec!["--no-logon"];
    words.extend(folders.config_dir());
    let refused = folders.setup(this_build(), &words);
    let outcome = outcome(&refused, 1);
    assert_eq!(states(&outcome), [("guard".to_owned(), State::Failed)]);
    let says = &outcome.steps[0].says;
    assert!(
        says.contains(&file.display().to_string()) && says.contains("cannot be read"),
        "the guard names the file and says why: {says}"
    );
    assert_eq!(
        listed(folders.test.folder()),
        before,
        "setup changes nothing over a database that it cannot read"
    );
}

/// The last words of setup and of undo name what a person can do at that moment: setup its next
/// commands, by the program itself where no `hive` is on the path, and undo a way to the home that
/// does not need the program which has just gone. A second undo says of nothing that it took it out.
#[test]
fn the_last_words_of_setup_and_undo_can_be_followed() {
    let folders = Folders::new("setup-prefix-words");
    let prefix = folders.prefix.to_str().expect("a path of the test is text");
    let said_by = |program: &Path, words: &[&str]| {
        let mut all = vec!["setup", "--prefix", prefix, "--no-path", "--no-logon"];
        all.extend(words);
        let output = run(program, all, &folders.home, &folders.profile);
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let line = |says: &str, holds: &str| {
        let line = says.lines().find(|line| line.contains(holds));
        line.unwrap_or_else(|| panic!("{holds}: {says}")).to_owned()
    };
    let program = folders.program();
    let home = folders.prefix_home();
    let own = home.join("notes of mine.txt");
    for holds_more in [true, false] {
        let first = said_by(this_build(), &[]);
        let next = line(&first, "Hive is set up. Next");
        for command in ["doctor", "open"] {
            let named = format!("{} {command}", program.display());
            let plain = next.replace(['"', '\''], "");
            assert!(plain.contains(&named), "{named}: {next}");
        }
        assert!(next.contains("HIVE_HOME"), "it is another home: {next}");
        if holds_more {
            fs::write(&own, "mine").expect("a file of the person");
        }
        let dry = said_by(&program, &["--undo", "--dry-run"]);
        let kept = line(&dry, "is kept, with its database");
        assert!(
            kept.starts_with("hive setup: ") && kept.contains(" setup --undo --remove-home"),
            "the program is still there: {kept}"
        );
        assert!(kept.contains("--no-path"), "the words of the run: {kept}");
        let undone = said_by(&program, &["--undo"]);
        assert!(claims(&undone), "{undone}");
        assert!(!undone.contains("Hive is set up"), "{undone}");
        assert!(!program.exists(), "{undone}");
        let kept = line(&undone, "is kept, with its database");
        assert!(kept.contains(&home.display().to_string()), "{kept}");
        assert!(
            !kept.contains(&program.display().to_string()),
            "the program is gone: {kept}"
        );
        assert_eq!(kept.contains("remove that folder"), !holds_more, "{kept}");
        // What undo names, followed.
        if holds_more {
            let (_, command) = kept
                .split_once("an unpacked archive of Hive, ")
                .expect("the way");
            let (command, _) = command.split_once(" removes ").expect("the way ends");
            assert!(
                command.contains("--no-path"),
                "the words of the run: {kept}"
            );
            let gone = in_an_archive(&folders, command);
            assert_eq!(gone.status.code(), Some(0), "{}", said(&gone));
            assert!(own.is_file(), "the person's file stays: {}", said(&gone));
            assert!(!home.join(FILE).exists(), "{}", said(&gone));
            fs::remove_file(&own).expect("the person's file goes");
            continue;
        }
        let dry = said_by(this_build(), &["--undo", "--dry-run"]);
        assert!(!dry.contains("remove the record"), "there is none: {dry}");
        let again = said_by(this_build(), &["--undo"]);
        assert!(!claims(&again), "{again}");
        assert!(again.contains("holds no record of setup"), "{again}");
        let kept = line(&again, "is kept, with its database");
        assert!(
            kept.contains(&this_build().display().to_string()),
            "this program stays, and takes the home: {kept}"
        );
        fs::remove_dir_all(&home).expect("the folder of the home is removed");
        let gone = said_by(this_build(), &["--undo"]);
        assert!(!claims(&gone), "{gone}");
        assert!(!gone.contains("is kept, with its database"), "{gone}");
    }
}

/// Where the home alone keeps the status line that the person had before setup, undo names no folder to
/// remove: it names the program of an archive, and that one says the line before it goes.
#[test]
fn undo_sends_nobody_to_remove_the_only_copy_of_their_status_line() {
    let mine = "mine --with words";
    // The person took all of Hive's out by hand, or spoilt the file, which holds nothing of Hive then.
    for (word, now) in [
        ("setup-prefix-line", "{}"),
        ("setup-prefix-spoilt", "{ \"hooks\": "),
    ] {
        let folders = Folders::new(word);
        let settings = folders.profile.join("settings.json");
        let before = format!(r#"{{"statusLine": {{"type": "command", "command": "{mine}"}}}}"#);
        fs::write(&settings, before).expect("the settings are written");
        let words = ["--no-logon"];
        outcome(&folders.setup(this_build(), &words), 0);
        fs::write(&settings, now).expect("the person writes");
        let undone = outcome(
            &folders.setup(&folders.program(), &["--no-logon", "--undo"]),
            0,
        );
        let kept = undone.steps.iter().find(|ran| ran.step == "remove_home");
        let kept = &kept.expect("undo says what becomes of the home").says;
        assert!(!kept.contains("remove that folder"), "{word}: {kept}");
        assert!(kept.contains("names each status line"), "{word}: {kept}");
        let (_, command) = kept
            .split_once("an unpacked archive of Hive, ")
            .expect("the way");
        let (command, _) = command.split_once(" removes ").expect("the way ends");
        let gone = in_an_archive(&folders, command);
        assert_eq!(gone.status.code(), Some(0), "{word}: {}", said(&gone));
        assert!(said(&gone).contains(mine), "{word}: {}", said(&gone));
        assert!(!folders.prefix_home().exists(), "{word}: {}", said(&gone));
    }
}

/// Undo of a profile that the person deleted and named with `--gone`, where the home keeps the status
/// line of another one: the command that undo names is not refused, and ends it.
#[test]
fn the_way_to_the_home_is_followed_after_an_undo_with_a_profile_that_is_gone() {
    let mine = "mine --with words";
    let folders = Folders::new("setup-prefix-gone");
    let second = folders.test.folder().join("second");
    fs::create_dir_all(&second).expect("a second profile");
    let second_word = second.to_str().expect("a path of the test is text");
    let settings = folders.profile.join("settings.json");
    let before = format!(r#"{{"statusLine": {{"type": "command", "command": "{mine}"}}}}"#);
    fs::write(&settings, before).expect("the settings are written");
    let program = folders.program();
    let [name, first] = folders.config_dir();
    outcome(
        &folders.setup(
            this_build(),
            &["--no-logon", name, first, name, second_word],
        ),
        0,
    );
    fs::remove_dir_all(&second).expect("the person deletes a profile");
    fs::write(&settings, "{}").expect("the person takes all of Hive's out");
    let words = ["--no-logon", "--undo", "--gone", second_word];
    let undone = outcome(&folders.setup(&program, &words), 0);
    let kept = undone.steps.iter().find(|ran| ran.step == "remove_home");
    let kept = &kept.expect("undo says what becomes of the home").says;
    let (_, command) = kept
        .split_once("an unpacked archive of Hive, ")
        .unwrap_or_else(|| panic!("the way: {kept}"));
    let (command, _) = command.split_once(" removes ").expect("the way ends");
    let gone = in_an_archive(&folders, command);
    assert_eq!(gone.status.code(), Some(0), "{command}: {}", said(&gone));
    assert!(said(&gone).contains(mine), "{}", said(&gone));
    assert!(!folders.prefix_home().exists(), "{}", said(&gone));
}

/// Undo after a first setup that failed as it placed the program takes the home with its record, so it
/// says of no home that it is kept.
#[test]
fn undo_of_a_setup_that_placed_no_program_says_of_no_home_that_it_is_kept() {
    let folders = Folders::new("setup-prefix-failed");
    let bin = folders.prefix.join("bin");
    fs::create_dir_all(&folders.prefix).expect("a folder");
    fs::write(&bin, "in the way").expect("a file where the folder of the program goes");
    let words = ["--no-logon", "--no-harness"];
    let failed = folders.setup(this_build(), &words);
    assert_eq!(failed.status.code(), Some(1), "{}", said(&failed));
    assert!(folders.prefix_home().is_dir(), "{}", said(&failed));
    assert!(said(&failed).contains("place_binary"), "{}", said(&failed));
    fs::remove_file(&bin).expect("the file goes");
    let undone = folders.setup(this_build(), &["--no-logon", "--no-harness", "--undo"]);
    assert_eq!(undone.status.code(), Some(0), "{}", said(&undone));
    assert!(!folders.prefix_home().exists(), "{}", said(&undone));
    assert!(!said(&undone).contains("is kept"), "{}", said(&undone));
}

/// Whether undo says that it took something out. A step that found nothing says "nothing is
/// removed", and no more.
fn claims(said: &str) -> bool {
    ["is removed", "is stopped", "daemon stopped"]
        .iter()
        .any(|claimed| said.replace("nothing is removed", "").contains(claimed))
}

/// Runs a command that undo printed in a folder that holds the program, as the one of an unpacked
/// archive does, as the shell of the system reads it.
fn in_an_archive(folders: &Folders, command: &str) -> Output {
    let archive = folders.test.folder().join("unpacked");
    fs::create_dir_all(&archive).expect("the folder of the archive");
    let name = this_build().file_name().expect("a name");
    fs::copy(this_build(), archive.join(name)).expect("the program of the archive");
    let (shell, words) = if cfg!(windows) {
        let command = command.split(" (in PowerShell").next().expect("a command");
        let line = format!("{command}; exit $LASTEXITCODE");
        let words = ["-NoProfile", "-NonInteractive", "-Command"].map(str::to_owned);
        ("powershell", [&words[..], &[line]].concat())
    } else {
        ("sh", vec!["-c".to_owned(), command.to_owned()])
    };
    let starts = starts();
    let child = Command::new(shell)
        .args(words)
        .current_dir(&archive)
        .env("HIVE_HOME", &folders.home)
        .env("CLAUDE_CONFIG_DIR", &folders.profile)
        .env("HOME", folders.test.folder())
        .env("USERPROFILE", folders.test.folder())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the shell starts");
    drop(starts);
    child.wait_with_output().expect("the command ends")
}

#[test]
#[cfg(windows)]
fn undo_from_the_installed_binary_removes_it_after_it_ends() {
    let folders = Folders::new("setup-prefix-self");
    let words = ["--no-logon", "--no-harness"];
    outcome(&folders.setup(this_build(), &words), 0);
    let program = folders.program();
    let undone = outcome(
        &folders.setup(&program, &["--no-logon", "--no-harness", "--undo"]),
        0,
    );
    let removal = undone
        .steps
        .iter()
        .find(|ran| ran.step == "remove_binary")
        .expect("undo removes the binary");
    let copy = removal
        .says
        .split_once("by its copy ")
        .map(|(_, copy)| PathBuf::from(copy))
        .unwrap_or_else(|| panic!("the program that runs undo is removed by a copy: {removal:?}"));
    // The copy holds the output of undo, which it inherited, until it ends: the run above returns
    // once the copy has removed the program.
    assert!(
        !program.exists(),
        "the program is removed once undo has ended"
    );
    assert!(
        hive::setup::binary::leftovers(&program).is_empty(),
        "and what was beside it"
    );
    assert!(
        !program.parent().expect("a folder").exists(),
        "and the folder that setup made"
    );
    assert!(folders.prefix_home().is_dir(), "undo keeps the home");
    // The system removes the copy as the last handle of its file closes, which nothing signals:
    // the test looks a tenth of a second apart, with block B14's pause, at most a minute.
    let gone = (0..600).any(|_| {
        let gone = !copy.exists();
        if !gone {
            hive::setup::joins::pause(std::time::Duration::from_millis(100));
        }
        gone
    });
    assert!(
        gone,
        "the system removes the copy {} once it has ended",
        copy.display()
    );
}

#[test]
fn setup_with_logon_starts_the_daemon_and_undo_removes_the_entry() {
    if !logon_tests() {
        return;
    }
    let folders = Folders::new("setup-prefix-logon");
    let set_up = outcome(&folders.setup(this_build(), &["--no-harness"]), 0);
    assert_eq!(
        set_up.record.as_ref().expect("a record").logon,
        Some(LogonDone::Installed),
        "{set_up:?}"
    );
    let status = run(
        &folders.program(),
        ["daemon", "status"],
        &folders.prefix_home(),
        &folders.profile,
    );
    assert_eq!(
        status.status.code(),
        Some(0),
        "the daemon runs: {}",
        said(&status)
    );
    let entry =
        Entry::of(&folders.program(), &folders.prefix_home()).expect("the entry of the home");
    assert!(
        !matches!(installed(&entry), Ok(Entered::No)),
        "setup made the entry"
    );
    outcome(
        &folders.setup(
            &folders.program(),
            &["--no-harness", "--undo", "--remove-home"],
        ),
        0,
    );
    let status = run(
        this_build(),
        ["daemon", "status"],
        &folders.prefix_home(),
        &folders.profile,
    );
    assert_ne!(
        status.status.code(),
        Some(0),
        "no daemon runs: {}",
        said(&status)
    );
    assert_eq!(
        installed(&entry).expect("the system reads"),
        Entered::No,
        "undo removed the entry"
    );
}

/// Puts a file that the system does not start in the place of the installed program, whose own file
/// goes to `aside` while its daemon runs from it: one without the right to run, as on a disk that
/// starts no program, one that the system kills as it starts, as macOS does with a program that its
/// policy forbids, or on Windows a file that is no program.
fn unstartable(program: &Path, aside: &Path, killed: bool) {
    fs::create_dir_all(aside.parent().expect("a folder")).expect("the folder is made");
    fs::rename(program, aside).expect("the installed program is moved aside");
    fs::write(program, b"#!/bin/sh\nkill -9 $$\n").expect("the file is written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = if killed { 0o755 } else { 0o644 };
        fs::set_permissions(program, fs::Permissions::from_mode(mode)).expect("its mode");
    }
    #[cfg(not(unix))]
    let _ = killed;
}

/// Where the system does not start the installed program, setup from a download still replaces it,
/// and undo from a download still takes everything out: the program that runs stops the daemon and
/// undoes the profile in its place.
#[test]
fn an_installed_program_that_does_not_start_stops_neither_setup_nor_undo() {
    let folders = Folders::new("setup-prefix-unstartable");
    let before = listed(folders.test.folder());
    let aside = folders.test.folder().join("aside");
    let mut words = vec!["--no-logon"];
    words.extend(folders.config_dir());
    outcome(&folders.setup(this_build(), &words), 0);
    unstartable(&folders.program(), &aside.join("first"), false);
    outcome(&folders.setup(this_build(), &words), 0);
    assert_eq!(
        fs::read(folders.program()).expect("the program is installed"),
        fs::read(this_build()).expect("the binary of this build reads"),
        "setup from the download puts a program that starts in its place"
    );
    assert!(
        folders.prefix_home().join("api.json").is_file(),
        "the daemon of the home runs"
    );
    unstartable(&folders.program(), &aside.join("second"), true);
    // Undo waits for the process of the daemon by the program that it runs, which the test moved.
    #[cfg(windows)]
    let daemon = hive::setup::remove::daemon_of(&folders.prefix_home(), &aside.join("second"))
        .expect("the daemon runs from the file that was moved aside");
    words.push("--undo");
    let undone = outcome(&folders.setup(this_build(), &words), 0);
    assert_eq!(undone.record, None);
    #[cfg(windows)]
    assert!(
        daemon.ended(std::time::Duration::from_secs(60)),
        "undo stopped the daemon"
    );
    words.push("--remove-home");
    outcome(&folders.setup(this_build(), &words), 0);
    // The home, which the first undo kept, kept the prefix around it, and the second takes both.
    assert!(!folders.prefix.exists(), "nothing is left of the prefix");
    fs::remove_dir_all(&aside).expect("no daemon runs from the files that were moved aside");
    assert_eq!(
        listed(folders.test.folder()),
        before,
        "undo leaves every file as it was before setup"
    );
}
