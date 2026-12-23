//! `hive setup claude` through the binary: in a home of Hive and a folder of a profile that the
//! test makes through the kit, with a space and a letter outside ASCII in their paths, and with the
//! node that the home's file of ids names. The hook that setup writes is run as the harness runs
//! it, without a shell, and the status line in each shell in which the harness may run it on the
//! node, each run with a user's home folder of the test. No test starts the harness: what the
//! harness does with `async` at its points is held by the recording of release 2.1.347, of the
//! hooks as setup writes them. A session of the fake harness of the kit runs between setup and
//! undo on each settings file of the corpus of `hive-claude`, with the folder of the profile as its
//! configuration folder.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use hive_claude::setup::{Shell, status_line_command};
use hive_core::id::ProfileKey;
use hive_core::place::System;
use hive_testkit::fake::claude::case::{Case as KitCase, Run, Start};
use hive_testkit::runner::home::Home;
use serde_json::Value;

/// The node of the tests.
const NODE: &str = "019af463-8f9b-7005-8203-040506070809";

/// A settings file of the person's, with their own hook and their own status line.
const SETTINGS: &str = "{\n  \"model\": \"sonnet\",\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"notify-send done\"\n          }\n        ]\n      }\n    ]\n  },\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"bash ~/.claude/line.sh\"\n  }\n}\n";

/// The input of a hook at the end of a turn, as the harness gives it.
const STOP: &[u8] = br#"{"session_id":"one","transcript_path":"/tmp/one.jsonl","cwd":"/tmp","hook_event_name":"Stop","stop_hook_active":false}"#;

/// A home of Hive with a node, and a folder of a profile, in one folder of the kit, beside a folder
/// that the binary is given as the user's home folder, so that no run reads the home folder of the
/// user of this node. The home is not the default home of that folder.
struct Place {
    _made: Home,
    root: PathBuf,
    home: PathBuf,
    profile: PathBuf,
    user: PathBuf,
}

impl Place {
    fn new(word: &str) -> Self {
        let made = Home::new(word).unwrap_or_else(|error| panic!("{error}"));
        let root = made.folder().join("place \u{e9}t\u{e9}");
        let home = root.join("hive home");
        let profile = root.join("claude profile");
        let user = root.join("user");
        for folder in [&home, &profile, &user] {
            std::fs::create_dir_all(folder).unwrap_or_else(|error| panic!("{error}"));
        }
        std::fs::write(
            home.join("ids.json"),
            format!(
                "{{\"node\":\"{NODE}\",\"person\":\"019af463-8f9b-7005-8203-040506070810\",\"unfiled\":\"019af463-8f9b-7005-8203-040506070811\"}}"
            ),
        )
        .unwrap();
        Self {
            _made: made,
            root,
            home,
            profile,
            user,
        }
    }

    /// A command of this binary run with no `HIVE_HOME`, in the user's home folder of the place.
    fn without_home(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command
            .env_remove("HIVE_HOME")
            .env("HOME", &self.user)
            .env("USERPROFILE", &self.user);
        command
    }

    fn settings(&self) -> PathBuf {
        self.profile.join("settings.json")
    }

    /// Runs a binary of Hive with these words, in this home.
    fn hive(&self, binary: &Path, words: &[&str]) -> Output {
        Command::new(binary)
            .args(words)
            .env("HIVE_HOME", &self.home)
            .env("HOME", &self.user)
            .env("USERPROFILE", &self.user)
            .env_remove("CLAUDE_CONFIG_DIR")
            .stdin(Stdio::null())
            .output()
            .unwrap_or_else(|error| panic!("{}: {error}", binary.display()))
    }
}

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_hive"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn setup_and_undo_through_the_binary_give_the_bytes_before() {
    let place = Place::new("setup-binary");
    std::fs::write(place.settings(), SETTINGS).unwrap();
    let profile = place.profile.to_str().unwrap();
    let dry = place.hive(
        &binary(),
        &["setup", "claude", "--config-dir", profile, "--dry-run"],
    );
    assert!(dry.status.success(), "{}", text(&dry.stderr));
    assert!(text(&dry.stdout).contains("+++ "), "{}", text(&dry.stdout));
    assert_eq!(std::fs::read_to_string(place.settings()).unwrap(), SETTINGS);

    let set = place.hive(&binary(), &["setup", "claude", "--config-dir", profile]);
    assert!(set.status.success(), "{}", text(&set.stderr));
    let after: Value = serde_json::from_slice(&std::fs::read(place.settings()).unwrap()).unwrap();
    let line = after["statusLine"]["command"].as_str().unwrap();
    assert!(line.contains(" statusline --profile "), "{line}");
    let records = place.home.join("setup").join("claude");
    let kept: Vec<_> = std::fs::read_dir(&records).unwrap().collect();
    assert_eq!(kept.len(), 1);

    let undo = place.hive(
        &binary(),
        &["setup", "claude", "--config-dir", profile, "--undo"],
    );
    assert!(undo.status.success(), "{}", text(&undo.stderr));
    assert_eq!(std::fs::read_to_string(place.settings()).unwrap(), SETTINGS);
    assert_eq!(std::fs::read_dir(&records).unwrap().count(), 0);
}

/// The hook that setup writes at the end of a turn runs this binary as the harness runs it: the
/// program and its words, with no shell. With no daemon it ends with the code 0 and says nothing,
/// so the harness goes on.
#[test]
fn the_hook_that_setup_writes_runs_without_a_shell_and_says_nothing() {
    let place = Place::new("setup-hook");
    let profile = place.profile.to_str().unwrap();
    let set = place.hive(&binary(), &["setup", "claude", "--config-dir", profile]);
    assert!(set.status.success(), "{}", text(&set.stderr));
    let after: Value = serde_json::from_slice(&std::fs::read(place.settings()).unwrap()).unwrap();
    for point in ["SessionStart", "Stop"] {
        let handler = &after["hooks"][point][0]["hooks"][0];
        assert_eq!(
            handler["async"].as_bool(),
            (point != "Stop").then_some(true),
            "{point}"
        );
        assert_eq!(handler.get("shell"), None);
        let program = handler["command"].as_str().unwrap();
        let words: Vec<&str> = handler["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|word| word.as_str().unwrap())
            .collect();
        assert_eq!(
            words,
            [
                "hook",
                "claude-code",
                "--home",
                place.home.to_str().unwrap()
            ]
        );
        let mut hook = Command::new(program)
            .args(&words)
            .env("HIVE_HOME", &place.home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap_or_else(|error| panic!("{program}: {error}"));
        hook.stdin.take().unwrap().write_all(STOP).unwrap();
        let ran = hook.wait_with_output().unwrap();
        assert!(ran.status.success(), "{point}: {}", text(&ran.stderr));
        assert_eq!(text(&ran.stdout), "", "{point}");
    }
}

/// A shell in which the harness may run the status line on this node: the words that run a
/// command line in it.
fn shells() -> Vec<(Shell, PathBuf, Vec<&'static str>)> {
    if System::here() != System::Windows {
        return vec![(Shell::Posix, PathBuf::from("sh"), vec!["-c"])];
    }
    let mut found = vec![(
        Shell::PowerShell,
        PathBuf::from("powershell.exe"),
        vec!["-NoProfile", "-NonInteractive", "-Command"],
    )];
    let bash = std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH")
        .map(PathBuf::from)
        .into_iter()
        .chain(["ProgramFiles", "ProgramW6432"].iter().filter_map(|name| {
            std::env::var_os(name)
                .map(|root| PathBuf::from(root).join("Git").join("bin").join("bash.exe"))
        }))
        .find(|path| path.is_file());
    match bash {
        Some(bash) => found.push((Shell::Posix, bash, vec!["-c"])),
        None => eprintln!("no Git Bash on this node: the status line runs in PowerShell alone"),
    }
    found
}

/// The status line that setup writes runs this binary in each shell of the node, from a folder
/// whose name holds a space, a letter outside ASCII and a quote, so that the path is quoted as
/// the shell reads it.
#[test]
fn the_status_line_runs_the_binary_in_each_shell_of_the_node() {
    let place = Place::new("setup-status-line");
    let folder = place.root.join("bin d'\u{e9}t\u{e9}");
    std::fs::create_dir_all(&folder).unwrap();
    let copy = folder.join(binary().file_name().unwrap());
    std::fs::copy(binary(), &copy).unwrap();
    let key = ProfileKey::try_from("0123456789abcdef".to_owned()).unwrap();
    for (path, plain) in [(binary(), true), (copy, false)] {
        let named = path.to_str().unwrap();
        for (shell, program, words) in shells() {
            let line = status_line_command(named, &key, None, System::here(), shell);
            assert_eq!(line.starts_with(&named.replace('\\', "/")), plain, "{line}");
            let ran = Command::new(&program)
                .args(&words)
                .arg(&line)
                .env("HIVE_HOME", &place.home)
                .stdin(Stdio::null())
                .output()
                .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
            assert!(
                ran.status.success(),
                "{shell:?} ran {line}: {} {}",
                text(&ran.stdout),
                text(&ran.stderr)
            );
        }
    }
}

/// Where setup ran under a home other than the default, the hook and the status line that it
/// writes reach that home in a harness started without `HIVE_HOME` and with another user's home
/// folder: the hook keeps its input in the spool of that home, as it does with no daemon, and the
/// status line, in each shell of the node, prints what the person's command that the record of that
/// home holds prints.
#[test]
fn the_hook_and_the_status_line_reach_the_home_of_setup_without_its_variable() {
    let place = Place::new("setup-named-home");
    std::fs::write(
        place.settings(),
        SETTINGS.replace("bash ~/.claude/line.sh", "echo the-persons-line"),
    )
    .unwrap();
    let profile = place.profile.to_str().unwrap();
    let set = place.hive(&binary(), &["setup", "claude", "--config-dir", profile]);
    assert!(set.status.success(), "{}", text(&set.stderr));
    assert!(
        text(&set.stdout).contains("echo the-persons-line"),
        "{}",
        text(&set.stdout)
    );
    let after: Value = serde_json::from_slice(&std::fs::read(place.settings()).unwrap()).unwrap();

    // The person's own group at Stop comes first, and Hive's after it.
    let handler = &after["hooks"]["Stop"][1]["hooks"][0];
    let words: Vec<&str> = handler["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|word| word.as_str().unwrap())
        .collect();
    let mut hook = place
        .without_home(handler["command"].as_str().unwrap())
        .args(&words)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    hook.stdin.take().unwrap().write_all(STOP).unwrap();
    let ran = hook.wait_with_output().unwrap();
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    let spooled = hive::daemon::spool::waiting(&place.home).map_or(0, |hooks| hooks.len());
    assert_eq!(spooled, 1, "the hook keeps its input in the home of setup");

    let line = after["statusLine"]["command"].as_str().unwrap();
    assert!(line.contains(" --home "), "{line}");
    let records: Vec<String> = std::fs::read_dir(place.home.join("setup").join("claude"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let key = ProfileKey::try_from(records[0].clone()).unwrap();
    let named = binary();
    for (shell, program, words) in shells() {
        let line = status_line_command(
            named.to_str().unwrap(),
            &key,
            place.home.to_str(),
            System::here(),
            shell,
        );
        let ran = place
            .without_home(&program)
            .args(&words)
            .arg(&line)
            .stdin(Stdio::null())
            .output()
            .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
        assert!(
            text(&ran.stdout).contains("the-persons-line"),
            "{shell:?} ran {line}: {} {}",
            text(&ran.stdout),
            text(&ran.stderr)
        );
    }
}

/// Where the person's status line is a script that calls Hive's, which setup cannot see in the
/// settings, the script starts once, and its row is printed once. The script ends the chain by
/// itself at five starts, so that a build without the guard fails here and does not run on.
#[test]
fn a_persons_script_that_calls_hives_status_line_starts_once() {
    let Some((shell, program, words)) = shells()
        .into_iter()
        .find(|(shell, _, _)| *shell == Shell::Posix)
    else {
        return;
    };
    let place = Place::new("setup-line-again");
    let spelled = |path: &Path| path.to_str().unwrap().replace('\\', "/");
    let script = place.root.join("line.sh");
    let starts = place.root.join("starts");
    std::fs::write(
        place.settings(),
        serde_json::json!({"statusLine": {"type": "command", "command": format!(". '{}'", spelled(&script))}})
            .to_string(),
    )
    .unwrap();
    let profile = place.profile.to_str().unwrap();
    let set = place.hive(&binary(), &["setup", "claude", "--config-dir", profile]);
    assert!(set.status.success(), "{}", text(&set.stderr));
    let records: Vec<String> = std::fs::read_dir(place.home.join("setup").join("claude"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let line = status_line_command(
        binary().to_str().unwrap(),
        &ProfileKey::try_from(records[0].clone()).unwrap(),
        place.home.to_str(),
        System::here(),
        shell,
    );
    let count = spelled(&starts);
    std::fs::write(
        &script,
        format!(
            "echo start >> '{count}'\nif [ $(wc -l < '{count}') -lt 5 ]; then {line}; fi\necho the-persons-line\n"
        ),
    )
    .unwrap();
    let ran = place
        .without_home(&program)
        .args(&words)
        .arg(&line)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|error| panic!("{}: {error}", program.display()));
    assert!(ran.status.success(), "{}", text(&ran.stderr));
    let started = std::fs::read_to_string(&starts).unwrap_or_default();
    assert_eq!(started.lines().count(), 1, "{}", text(&ran.stderr));
    assert_eq!(text(&ran.stdout), "the-persons-line\n");
}

/// The session of the fake harness that runs between setup and undo: its case, which runs the
/// status line once and calls no tool, so that no hook of a file of the corpus runs a formatter on
/// the folder of the session, and its id.
const CASE: KitCase = KitCase::Compaction;
const SESSION: &str = "019af463-8f9b-7005-8203-0a0b0c0d0e0f";

/// The settings files of the corpus of `hive-claude`, read from its folder, so that a file added
/// there is held here as well.
fn corpus() -> Vec<(String, Vec<u8>)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("hive-claude")
        .join("fixtures")
        .join("setup");
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&folder)
        .unwrap_or_else(|why| panic!("{} reads: {why}", folder.display()))
        .map(|entry| {
            let path = entry.expect("an entry of the corpus").path();
            let bytes = std::fs::read(&path).expect("a file of the corpus reads");
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                bytes,
            )
        })
        .collect();
    files.sort();
    assert!(files.len() >= 10, "the corpus holds its files");
    files
}

/// The hook of this binary that setup wrote in `settings`: the points at which it registered it,
/// and the hook as the debug file of the harness names it, its program and its words.
fn hook_of_hive(settings: &Value) -> (BTreeSet<String>, String) {
    let binary = binary();
    let mut points = BTreeSet::new();
    let mut shown = BTreeSet::new();
    for (point, groups) in settings["hooks"].as_object().into_iter().flatten() {
        for handler in groups
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|group| group["hooks"].as_array().into_iter().flatten())
        {
            let program = handler["command"].as_str().unwrap_or_default();
            let words: Vec<&str> = handler["args"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if Path::new(program) == binary.as_path() && words.first() == Some(&"hook") {
                points.insert(point.clone());
                shown.insert(format!("[{program} {}]", words.join(" ")));
            }
        }
    }
    assert_eq!(shown.len(), 1, "one hook of Hive at every point: {shown:?}");
    (points, shown.pop_first().unwrap_or_default())
}

/// The points that the case fires, in its order, each once for each time that it fires.
fn fired_by_the_case() -> Vec<&'static str> {
    let run = Run::at(SESSION, Start::New, false, "/work", "/config");
    CASE.beats(&run)
        .iter()
        .flat_map(|beat| beat.fired().iter().map(|fired| fired.point))
        .collect()
}

/// Counts each name once for each time that it is given.
fn counted<'a>(names: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for name in names {
        *counts.entry(name.to_owned()).or_default() += 1;
    }
    counts
}

/// The points of the inputs that the spool of `home` holds, each once for each input.
fn spooled_points(home: &Path) -> BTreeMap<String, usize> {
    let bodies: Vec<Value> = hive::daemon::spool::waiting(home)
        .unwrap_or_default()
        .iter()
        .map(|spooled| {
            serde_json::from_slice(&hive::daemon::spool::read(spooled).unwrap())
                .unwrap_or_else(|why| panic!("{} reads: {why}", spooled.file.display()))
        })
        .collect();
    counted(bodies.iter().map(|body| {
        body["hook_event_name"]
            .as_str()
            .unwrap_or_else(|| panic!("a hook of the spool names no point: {body}"))
    }))
}

/// How each run of the hook `shown` ended, by the debug file of the harness: the point, without
/// the value that its matcher was tested against, and the outcome that its last line says. A hook
/// in the background has a line as it starts and one as it ends.
fn runs_of(debug: &str, shown: &str) -> Vec<(String, String)> {
    debug
        .lines()
        .filter_map(|said| said.strip_prefix("Hooks: "))
        .filter_map(|said| {
            let (named, rest) = said.split_once(' ')?;
            let point = named.split_once(':').map_or(named, |(point, _)| point);
            let outcome = rest.strip_prefix(shown)?.trim_start();
            (outcome != "moved to the background").then(|| (point.to_owned(), outcome.to_owned()))
        })
        .collect()
}

/// Plays the case of the fake harness with the profile of `place` as its configuration folder,
/// in a folder of the session beside it and with the user's home folder of the place, and gives
/// its output and the debug file that it wrote.
fn session(place: &Place) -> (Output, String) {
    let program = hive_testkit::fake::args::program().unwrap_or_else(|why| panic!("{why:?}"));
    let folder = place.root.join("work");
    std::fs::create_dir_all(&folder).unwrap();
    let mut command = Command::new(&program);
    for name in hive_testkit::fake::args::VARIABLES {
        command.env_remove(name);
    }
    let played = command
        .args(["--session-id", SESSION])
        .current_dir(&folder)
        .env_remove("HIVE_HOME")
        .env(hive_testkit::fake::args::CASE, CASE.name())
        .env(hive_testkit::fake::args::DIALECT, "claude-code")
        .env("CLAUDE_CONFIG_DIR", &place.profile)
        .env("HOME", &place.user)
        .env("USERPROFILE", &place.user)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|why| panic!("{}: {why}", program.display()));
    let debug = place.profile.join("debug").join(format!("{SESSION}.txt"));
    let written = std::fs::read_to_string(&debug).unwrap_or_default();
    (played, written)
}

/// Setup, a session, and undo on one file of the corpus, as the test below says.
fn round_trip(name: &str, before: &[u8], fired: &[&str]) {
    let place = Place::new("setup-session");
    std::fs::write(place.settings(), before).unwrap();
    let profile = place.profile.to_str().unwrap();

    let set = place.hive(&binary(), &["setup", "claude", "--config-dir", profile]);
    assert!(set.status.success(), "{name}: {}", text(&set.stderr));
    let after: Value = serde_json::from_slice(&std::fs::read(place.settings()).unwrap())
        .unwrap_or_else(|why| panic!("{name}: the file that setup wrote reads: {why}"));
    let (registered, shown) = hook_of_hive(&after);
    let expected = counted(
        fired
            .iter()
            .copied()
            .filter(|point| registered.contains(*point)),
    );
    assert!(
        expected.len() >= 4 && expected.contains_key("SessionEnd"),
        "{name}: the case fires the points {fired:?}, and setup registered {registered:?}"
    );

    let (played, debug) = session(&place);
    assert_eq!(
        played.status.code(),
        Some(0),
        "{name}: the session ended otherwise: {} {debug}",
        text(&played.stderr)
    );

    // Each point that fired ran the hook of setup, which said nothing and kept its input in the
    // spool. The harness ends a hook that outruns its wait, as one of the end of a session past its
    // budget of 1.5 seconds, which a loaded node reaches, after the hook kept its input or before:
    // such a run is the harness's, and the spool holds the input of each run that finished, of no
    // run more, and of one run at least.
    let silent = "finished with status 0; stdout: \"\";";
    let runs = runs_of(&debug, &shown);
    assert_eq!(
        counted(runs.iter().map(|(point, _)| point.as_str())),
        expected,
        "{name}: the hook of setup did not run once at each point that fired: {debug}"
    );
    assert!(
        runs.iter()
            .all(|(_, outcome)| outcome.starts_with(silent) || outcome.starts_with("timed out")),
        "{name}: a hook of setup ended otherwise: {debug}"
    );
    let finished = counted(
        runs.iter()
            .filter(|(_, outcome)| outcome.starts_with(silent))
            .map(|(point, _)| point.as_str()),
    );
    let spooled = spooled_points(&place.home);
    assert!(
        !finished.is_empty()
            && expected.iter().all(|(point, fired)| {
                let kept = spooled.get(point).copied().unwrap_or_default();
                (finished.get(point).copied().unwrap_or_default()..=*fired).contains(&kept)
            })
            && spooled.keys().all(|point| expected.contains_key(point)),
        "{name}: the spool holds {spooled:?}, for the runs {finished:?} that finished of {expected:?}: {debug}"
    );

    // Each update ran the status line that setup wrote, which ran the binary to its end.
    let line = after["statusLine"]["command"].as_str().unwrap();
    let ran = format!("[{line}] finished with status 0");
    let updates: Vec<&str> = debug
        .lines()
        .filter_map(|said| said.strip_prefix("Status line: "))
        .collect();
    assert!(
        !updates.is_empty() && updates.iter().all(|said| *said == ran),
        "{name}: the status line of setup did not run to its end at each update: {debug}"
    );

    let undo = place.hive(
        &binary(),
        &["setup", "claude", "--config-dir", profile, "--undo"],
    );
    assert!(undo.status.success(), "{name}: {}", text(&undo.stderr));
    let undone = std::fs::read(place.settings()).unwrap();
    assert!(
        undone == before,
        "{name}: undo after the session gave\n{}\nin the place of\n{}",
        text(&undone),
        text(before)
    );
}

/// Setup, a session of the fake harness whose points run the hooks that setup wrote and whose
/// updates run the status line that it wrote, and undo leave each settings file of the corpus
/// byte for byte as it was. The hooks run with no daemon of the home, so each keeps its input in
/// the spool of the home: the spool holds each input that the binary got, with no port and no
/// wait of a daemon, and the daemon's intake of a spool is held by the tests of the daemon. The
/// files are played side by side, each in a place of its own.
#[test]
fn setup_a_session_and_undo_leave_each_file_of_the_corpus_as_it_was() {
    let fired = fired_by_the_case();
    let corpus = corpus();
    std::thread::scope(|scope| {
        for (name, before) in &corpus {
            let fired = &fired;
            scope.spawn(move || round_trip(name, before, fired));
        }
    });
}
