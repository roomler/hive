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
mod made;
mod plan;
mod prefix;

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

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
/// `profile`, and no input.
pub fn run<I, S>(program: &Path, words: I, home: &Path, profile: &Path) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let starts = starts();
    let child = Command::new(program)
        .args(words)
        .env("HIVE_HOME", home)
        .env("CLAUDE_CONFIG_DIR", profile)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("{} starts: {error}", program.display()));
    drop(starts);
    child
        .wait_with_output()
        .unwrap_or_else(|error| panic!("{} ends: {error}", program.display()))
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
