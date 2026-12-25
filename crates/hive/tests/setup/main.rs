//! `hive setup` and its undo, in folders of the test: the plan of the steps for each case, and
//! setup and undo of the binary of this build end to end under a prefix.
//!
//! The tests that run the program start the binary `hive` of this build under a prefix of their
//! own with `--no-path`, so they write nothing outside their folder, with `HIVE_HOME` and
//! `CLAUDE_CONFIG_DIR` set to folders of the test, so that no default of the person's is reached.
//! The steps of the start at logon register an entry with the system, so they run only where
//! `HIVE_LOGON_TESTS` is `1`, as block B14's tests do; the others pass `--no-logon`. A profile of
//! Claude Code is a folder of the test, which `hive setup claude` (block B12) writes.

mod binary;
mod look;
mod made;
mod plan;
mod prefix;
mod session;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive::daemon::command::START_IN_SESSION;

/// Held while a test of this process writes a program or starts one. On Linux a child that
/// another thread starts in the instant that a program is open for writing keeps that file open
/// until it runs its own program, and a start of the written program then fails with "Text file
/// busy" (`ExecutableFileBusy`). So no program is written while another starts, and the other way
/// round.
static STARTS: Mutex<()> = Mutex::new(());

/// The hold of [`STARTS`], for one write or one start.
pub fn starts() -> MutexGuard<'static, ()> {
    STARTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Every file and folder under `folder`, by its path below it, with the bytes of each file and
/// `None` for a folder.
pub fn listed(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(next) = open.pop() {
        let Ok(entries) = fs::read_dir(&next) else {
            continue;
        };
        for entry in entries {
            let path = entry.expect("an entry lists").path();
            let below = path
                .strip_prefix(folder)
                .expect("an entry lies below its folder")
                .to_path_buf();
            if path.is_dir() {
                found.insert(below, None);
                open.push(path);
            } else {
                found.insert(below, Some(fs::read(&path).expect("a file reads")));
            }
        }
    }
    found
}

/// Runs `program` with `words`, with `HIVE_HOME` set to `home` and `CLAUDE_CONFIG_DIR` to
/// `profile`, and no input. The user's folder is the one that holds the home, so that undo, which
/// looks at the profile of the user too, reads none of the person's: only the tests of the start at
/// logon need the real one.
pub fn run<I, S>(program: &Path, words: I, home: &Path, profile: &Path) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let words: Vec<OsString> = words
        .into_iter()
        .map(|word| word.as_ref().to_owned())
        .collect();
    let starts = starts();
    let mut command = Command::new(program);
    command
        .args(&words)
        .env("HIVE_HOME", home)
        // An agent may run the tests, and setup starts a daemon in its shell.
        .env(START_IN_SESSION, "1")
        .env("CLAUDE_CONFIG_DIR", profile);
    if let Some(user) = home.parent().filter(|_| !logon_tests()) {
        command.env("HOME", user).env("USERPROFILE", user);
    }
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{} starts: {error}", program.display()));
    drop(starts);
    let output = child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{} ends: {error}", program.display()));
    if words.first().is_some_and(|word| word == "setup")
        && words.get(1).is_none_or(|word| word != "claude")
    {
        every_command_is_whole(&output);
        if !words.iter().any(|word| word == "--gone") {
            no_command_gives_a_profile_up_first(&output);
        }
    }
    output
}

/// Every command that setup and undo print names the program and the home that it is for: a person
/// may have a daily Hive beside the one of the test, and a bare `hive setup --undo` would undo that
/// one. No home of a test is the default one. What a step ran stands in brackets, and is none to type,
/// and neither is the name with a colon at which `hive daemon start` begins what it says. What that
/// command says on Windows of a daemon that nothing starts again names `hive` alone, and is block B14's.
fn every_command_is_whole(output: &Output) {
    const COMMANDS: [&str; 5] = [" setup", " daemon ", " doctor", " import", " selftest"];
    let text = [&output.stdout[..], b"\n", &output.stderr].concat();
    let text = String::from_utf8_lossy(&text);
    // The outcome is JSON, which doubles the one and escapes the other.
    let text = text.replace("\\\\", "\\").replace("\\\"", "\"");
    for line in text.lines() {
        if line.starts_with("hive daemon: where this daemon fails, nothing starts it again") {
            continue;
        }
        let said_by_setup = ["hive setup: ", "hive setup would: "]
            .iter()
            .find_map(|begins| line.strip_prefix(begins))
            .unwrap_or(line);
        for (at, name) in said_by_setup.match_indices("hive") {
            let (before, after) = (&said_by_setup[..at], &said_by_setup[at + name.len()..]);
            let after = after.strip_prefix(".exe").unwrap_or(after);
            let after = after.trim_start_matches(['"', '\'']);
            let says = after.starts_with(" daemon start: ");
            if before.ends_with('(')
                || says
                || !COMMANDS.iter().any(|command| after.starts_with(command))
            {
                continue;
            }
            assert!(
                before.ends_with(['/', '\\']),
                "a command without its program: {line}\n{}",
                said(output)
            );
            assert!(
                after.contains(" --home ")
                    || after.contains(" with HIVE_HOME")
                    || before.contains("ith HIVE_HOME set to "),
                "a command without its home: {line}\n{}",
                said(output)
            );
            // Outside the quotes of a path, the line holds nothing that a shell acts on.
            let bare: String = after.split(['"', '\'']).step_by(2).collect();
            assert!(
                !bare.contains(['<', '>']),
                "a command that writes a file: {line}\n{}",
                said(output)
            );
        }
    }
}

/// `--gone` lets the program go, whose hooks a profile that is there still would run. Undo cannot see
/// whether it is, so it names that word only behind the command that finds and cleans the profile, and
/// with what follows where it was not deleted.
fn no_command_gives_a_profile_up_first(output: &Output) {
    for text in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(text).replace("\\\"", "\"");
        for line in text.lines().filter(|line| !line.contains("usage: ")) {
            let Some((before, _)) = line.split_once("--gone") else {
                continue;
            };
            assert!(
                before.contains(" --config-dir \"its folder\"")
                    && before.contains("calling a program that is gone"),
                "--gone comes first: {line}\n{}",
                said(output)
            );
        }
    }
}

/// What a program said, for a failure.
pub fn said(output: &Output) -> String {
    format!(
        "{}\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Whether the tests that register an entry with the system's start at logon run: where
/// `HIVE_LOGON_TESTS` is `1`, as for block B14's tests of the start at logon, and never on a
/// person's machine. No job sets it for these tests yet.
pub fn logon_tests() -> bool {
    std::env::var_os("HIVE_LOGON_TESTS").is_some_and(|value| value == "1")
}
