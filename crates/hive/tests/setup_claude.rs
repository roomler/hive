//! `hive setup claude` through the binary: in a home of Hive and a folder of a profile that the
//! test makes through the kit, with a space and a letter outside ASCII in their paths, and with the
//! node that the home's file of ids names. The hook that setup writes is run as the harness runs
//! it, without a shell, and the status line in each shell in which the harness may run it on the
//! node, each run with a user's home folder of the test. No test starts the harness: what the
//! harness does with `async` at its points is held by the recording of release 2.1.347, of the
//! hooks as setup writes them.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use hive_claude::setup::{Shell, status_line_command};
use hive_core::id::ProfileKey;
use hive_core::place::System;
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
    let spooled = std::fs::read_dir(place.home.join("spool").join("claude-code"))
        .map(|files| files.count())
        .unwrap_or_default();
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
