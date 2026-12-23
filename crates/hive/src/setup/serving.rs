//! The daemon of the home as setup finds it: whether one runs, and whether it runs the program that
//! setup puts in place.
//!
//! `hive daemon start` and `hive daemon install` start none where a daemon of the home answers. So a
//! daemon that runs from another file, as from the folder of a download, would go on beside a setup
//! that says that all is done, and so would one of an older version. Setup asks before its first step
//! which program that daemon runs ([`serving`]), and stops one of another program or another version,
//! as an upgrade does.
//!
//! The process is the one that the daemon names in its home, in `starting.json` while it starts and in
//! `daemon.json` once it serves, and the system says its file (`crate::daemon::sources`). A daemon that
//! was killed leaves its number behind, which the system may have given to another program since: a
//! process that was made after the daemon wrote the file is none of the home. Of a daemon that runs the
//! file at setup's place, its version is asked too, since the file may have been replaced under it. A
//! program of the same version that was put there by hand is not told.
//!
//! Beside it stands what a person has to know once setup is done and no step says ([`first_before`]):
//! which other `hive` a terminal finds before the one of setup.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hive_core::place::System;
use serde_json::Value;

use super::binary::same_file;
use super::harness::same_folder;
use super::joins::HomeLock;
use crate::cli::client::Client;
use crate::daemon::kept::{self, Kept};
use crate::daemon::sources::{self, Process};
use crate::daemon::{lock, starting};

/// The bound of the question which build a daemon is of.
const ASK_MOST: Duration = Duration::from_secs(5);

/// The daemon of the home.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Serving {
    /// None runs.
    Not {
        /// Whether one served the home before.
        before: bool,
    },
    /// One runs the program at setup's place, in this version.
    Ours,
    /// One runs another program, or another version: its file.
    Other(PathBuf),
    /// One runs, and the system does not say what.
    Unknown,
}

/// The daemon of `home`, held against `program`, the one at setup's place. It makes no file: a home
/// in which no daemon ever took the lock has none.
pub fn serving(home: &Path, program: &Path) -> Serving {
    let named = kept::read_kept(home).ok().flatten();
    if !home.join(lock::LOCK_FILE).is_file() || !HomeLock::probe(home).unwrap_or(false) {
        return Serving::Not {
            before: named.is_some(),
        };
    }
    let process = starting::word(home)
        .map(|word| word.process)
        .or_else(|| that_wrote(&named?));
    judged(process.and_then(file), program, || build(home))
}

/// The process of the daemon that wrote `kept`, where it runs still.
fn that_wrote(kept: &Kept) -> Option<Process> {
    let made = sources::created(kept.process)?;
    (made <= kept.started_at)
        .then(|| sources::process(kept.process))
        .flatten()
}

/// The file that `process` runs, by a path that opens it.
fn file(process: Process) -> Option<PathBuf> {
    #[cfg(windows)]
    let file = super::remove::file_of(process.id);
    #[cfg(not(windows))]
    let file = sources::program(process).and_then(|runs| runs.file);
    file.filter(|_| sources::process(process.id) == Some(process))
}

/// The daemon that runs `file`, held against `program`. `build` gives the version that it says.
fn judged(
    file: Option<PathBuf>,
    program: &Path,
    build: impl FnOnce() -> Option<String>,
) -> Serving {
    match file {
        None => Serving::Unknown,
        Some(file) if !same_file(&file, program) => Serving::Other(file),
        Some(file) => match build() {
            Some(build) if build != env!("CARGO_PKG_VERSION") => Serving::Other(file),
            _ => Serving::Ours,
        },
    }
}

/// The version that the daemon of `home` says, where it answers with its proof.
fn build(home: &Path) -> Option<String> {
    let answered = Client::find(home)
        .and_then(|client| client.ask("GET", "/v1/installation", b"", ASK_MOST))
        .ok()
        .filter(|answered| answered.status == 200)?;
    let body: Value = serde_json::from_slice(&answered.body).ok()?;
    Some(body.get("build")?.as_str()?.to_owned())
}

/// Whether a terminal that starts after setup finds the program in the folder `other` before the one
/// in `bin`, by the path of this terminal: `bin` stands behind `other` there, or is not on it yet on
/// Windows, where setup adds it at the end. Elsewhere setup puts it at the front.
pub fn first_before(system: System, path: &OsStr, bin: &Path, other: &Path) -> bool {
    let at = |folder: &Path| {
        std::env::split_paths(path)
            .position(|entry| !entry.as_os_str().is_empty() && same_folder(&entry, folder))
    };
    match (at(other), at(bin)) {
        (Some(other), Some(bin)) => other < bin,
        (Some(_), None) => system == System::Windows,
        (None, _) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use hive_testkit::runner::home::Home;

    use super::*;
    use crate::daemon::home::write_own_file;

    #[test]
    fn a_daemon_of_another_file_or_another_build_is_another() {
        let home = Home::new("setup-serving").expect("a folder of the test");
        let [ours, other] = ["ours", "other"].map(|name| home.folder().join(name));
        for file in [&ours, &other] {
            fs::write(file, "a program").expect("a file");
        }
        let this = || Some(env!("CARGO_PKG_VERSION").to_owned());
        let older = || Some("0.0.0-older".to_owned());
        let of = |file: &Path, build: &dyn Fn() -> Option<String>| {
            judged(Some(file.to_owned()), &ours, build)
        };
        assert_eq!(of(&ours, &this), Serving::Ours);
        assert_eq!(of(&ours, &|| None), Serving::Ours, "it says no build");
        assert_eq!(of(&ours, &older), Serving::Other(ours.clone()));
        assert_eq!(of(&other, &this), Serving::Other(other.clone()));
        assert_eq!(judged(None, &ours, this), Serving::Unknown);
        fs::remove_file(&ours).expect("nothing is installed yet");
        assert_eq!(of(&other, &this), Serving::Other(other.clone()));
    }

    /// The file of the daemon that serves the home may be one of before that was killed, whose number
    /// another program has now, as the daemon of now is still in its start.
    #[test]
    fn a_process_that_took_the_number_of_a_daemon_is_none() {
        let home = Home::new("setup-serving-number").expect("a folder of the test");
        let this = sources::process(std::process::id()).expect("this process runs");
        let exe = std::env::current_exe().expect("the test names its program");
        let kept = |started_at: &str| {
            let text = serde_json::json!({
                "port": 7,
                "process": this.id,
                "started_at": started_at,
            });
            write_own_file(home.folder(), kept::KEPT_FILE, text.to_string().as_bytes())
                .expect("the daemon names itself");
        };
        let _held = HomeLock::take(home.folder()).expect("the lock of the home");
        let now = || serving(home.folder(), &home.folder().join("hive"));
        kept("2001-01-01T00:00:00.000Z");
        assert_eq!(now(), Serving::Unknown, "made after the file");
        let is_this = |serving: Serving| match serving {
            Serving::Other(file) => {
                assert!(file.is_file(), "{file:?} opens");
                same_file(&file, &exe)
            }
            _ => false,
        };
        let word = starting::Word {
            process: this,
            step: starting::Step::Opens,
        };
        starting::write_word(home.folder(), &word).expect("the daemon says that it starts");
        assert!(is_this(now()), "the one that starts");
        fs::remove_file(home.folder().join(starting::STARTING_FILE)).expect("it serves");
        kept("2999-01-01T00:00:00.000Z");
        assert!(is_this(now()), "the one that wrote the file");
        assert_eq!(serving(home.folder(), &exe), Serving::Ours);
    }

    #[test]
    fn a_home_that_no_daemon_serves_gets_no_file_by_the_look() {
        let home = Home::new("setup-serving-none").expect("a folder of the test");
        let not = serving(home.folder(), &home.folder().join("hive"));
        assert_eq!(not, Serving::Not { before: false });
        let left = fs::read_dir(home.folder()).expect("the folder reads");
        assert_eq!(left.count(), 0);
    }

    #[test]
    fn a_program_before_the_one_of_setup_on_the_path_is_told() {
        let home = Home::new("setup-first").expect("a folder of the test");
        let [bin, other] = ["bin", "other"].map(|name| home.folder().join(name));
        let path = |folders: &[&Path]| std::env::join_paths(folders).expect("a path");
        let (windows, linux) = (System::Windows, System::Linux);
        let behind = path(&[&other, &bin]);
        let before = path(&[&bin, &other]);
        let alone = path(&[&other]);
        for system in [windows, linux] {
            assert!(first_before(system, &behind, &bin, &other));
            assert!(!first_before(system, &before, &bin, &other));
        }
        assert!(first_before(windows, &alone, &bin, &other), "added behind");
        assert!(!first_before(linux, &alone, &bin, &other), "put in front");
    }
}
