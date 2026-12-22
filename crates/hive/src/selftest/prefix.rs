//! The root of the selftest on a system, the prefix of one run under it, its marker, and the sweep
//! of the prefixes that a killed run left.
//!
//! **The root** lies inside the user's own profile, where a program of the user may run on a
//! machine that forbids programs in the folder of temporary files:
//!
//! | System | Root |
//! |---|---|
//! | Windows | `%LOCALAPPDATA%\hive-selftest` |
//! | macOS | `~/Library/Caches/hive-selftest` |
//! | Linux | `$XDG_CACHE_HOME/hive-selftest`, or `~/.cache/hive-selftest` |
//!
//! `--root` names another, as a test does. The node runner of the test kit unpacks the release into
//! `stage-<run>` under the same root, which the sweep leaves alone. A selftest that makes the root,
//! or a folder above it, removes each again at its end where it is empty.
//!
//! **A prefix** is `run-<id>` under the root, where `<id>` is twelve hexadecimal digits drawn from
//! the source of randomness, so that two selftests of one user never share one. It holds these, of
//! which the selftest makes all but `bin` and `home`: those are made by `hive setup` and removed by its
//! undo, as on a node that has no Hive yet:
//!
//! | Folder | Holds |
//! |---|---|
//! | `bin` | the binary as setup puts it in place |
//! | `home` | the home of the prefix's Hive, which every child gets as `HIVE_HOME` |
//! | `harness` | the configuration folder of the harness, which every child gets as `CLAUDE_CONFIG_DIR` |
//! | `work` | the folder of the played session |
//! | `temp` | the temporary folder of every child (`TMPDIR`, `TEMP`, `TMP`) |
//! | `selftest.json` | the marker: the id of the selftest's process, its start by the clock, the checks asked, and the name of the entry at logon where `logon` made one |
//!
//! **No path outside the prefix is written.** [`Prefix::hold`] refuses a path that is not under
//! the prefix after its parts `.` and `..` are read, and every write of the selftest passes it.
//!
//! **The sweep** runs first, under the root. It looks only at a folder whose name has the form of
//! a prefix, `run-` and twelve hexadecimal digits in lower case ([`is_run`]), so that a folder of
//! the person's own under a root that `--root` names is never taken. Such a `run-*` is a
//! leftover where:
//!
//! - its marker names a process that no longer runs, or this process, which has made no prefix
//!   yet and so is another process of the same id;
//! - its marker started more than [`WITHIN_MOST`] ago, the longest run, whatever process it names,
//!   since the system may have given that id to another process;
//! - its marker does not read and its folder is older than [`WITHIN_MOST`]: a run that has just
//!   made its folder and not yet its marker is young.
//!
//! The daemon of a leftover is stopped, and its entry at logon removed where its marker names one
//! or does not read, each by the leftover's own binary in its `bin`, or by this one where that does
//! not start, as where a policy of the node forbids it (`hive daemon stop` and
//! `hive daemon uninstall` of block B14, with the leftover's home), which finds the daemon of that
//! home through its lock and its `daemon.json`, so that no process is ended by an id that the
//! system may have given again. A marker that does not read may have named an entry, as one cut
//! while it was written does, so the sweep takes it as one that does. Its folder is removed then,
//! but where its marker names an entry at logon, or does not read, and its binary could not remove
//! the entry, or it has no binary to remove it: that leftover stays, and the sweep says why, so
//! that the entry is never forgotten while it may still be registered. A leftover whose
//! `hive daemon stop` did not end with 0 stays too, as its daemon may still run. A `run-*` that is
//! no leftover is another selftest, and is left. A folder that the system says is a link is never
//! followed, and never swept.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use hive_core::clock::{Clock, Entropy};
use hive_core::time::Timestamp;
use serde::{Deserialize, Serialize};

use super::check::Checks;
use super::process::{self, Child, Children};
use super::{Env, WITHIN_MOST, timing};
use hive_core::place::System;

/// The name of the root's folder, under the folder of the system.
pub const ROOT_NAME: &str = "hive-selftest";

/// The start of the name of a prefix under the root.
pub const RUN: &str = "run-";

/// How many hexadecimal digits follow [`RUN`] in the name of a prefix.
pub const RUN_DIGITS: usize = 12;

/// Whether `name` has the form of the name of a prefix: [`RUN`] and [`RUN_DIGITS`] hexadecimal
/// digits in lower case, as [`Prefix::make`] writes it.
pub fn is_run(name: &str) -> bool {
    name.strip_prefix(RUN).is_some_and(|id| {
        id.len() == RUN_DIGITS
            && id
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

/// The start of the name of a folder of the node runner under the root, which the sweep leaves.
pub const STAGE: &str = "stage-";

/// The name of the marker.
pub const MARKER: &str = "selftest.json";

/// How many times a removal of a prefix is tried, and the pause between two tries: Windows
/// refuses a file for a while after the process that held it ended.
pub const REMOVE_TRIES: u32 = 20;
/// See [`REMOVE_TRIES`].
pub const REMOVE_PAUSE: Duration = Duration::from_millis(250);

/// The most that the removal of a prefix takes: its tries and their pauses.
pub const REMOVE_WAIT: Duration = REMOVE_PAUSE.saturating_mul(REMOVE_TRIES);

/// How many times a prefix is drawn before the root is said to hold no new one.
const DRAWS: u32 = 4;

/// The bound of each command that the sweep gives the binary of a leftover, and of each command
/// that takes back an entry at logon, which is never taken from the time left of a check.
pub const SWEEP_BOUND: Duration = Duration::from_secs(30);

/// The root of this system, from the variables of `env`, or `None` where they name no folder that
/// is a full path.
pub fn root_of(env: &Env) -> Option<PathBuf> {
    let full = |name: &str| -> Option<PathBuf> {
        env.var(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let base = match env.system {
        System::Windows => full("LOCALAPPDATA")
            .or_else(|| full("USERPROFILE").map(|profile| profile.join("AppData").join("Local")))?,
        System::MacOs => full("HOME")?.join("Library").join("Caches"),
        System::Linux => {
            full("XDG_CACHE_HOME").or_else(|| full("HOME").map(|home| home.join(".cache")))?
        }
    };
    Some(base.join(ROOT_NAME))
}

/// What the marker of a prefix holds.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Marker {
    /// The process of the selftest that made the prefix.
    pub process: u32,
    /// When it started, by its clock.
    pub started: Timestamp,
    /// The checks asked, by their names.
    pub checks: Vec<String>,
    /// The name of the entry at logon that `logon` registered, until its undo removed it.
    pub logon: Option<String>,
}

/// The prefix of one run.
#[derive(Debug)]
pub struct Prefix {
    folder: PathBuf,
}

impl Prefix {
    /// Makes a new prefix under `root`, which exists, and writes its marker.
    pub fn make(
        root: &Path,
        clock: &dyn Clock,
        entropy: &dyn Entropy,
        checks: Checks,
    ) -> io::Result<Self> {
        let mut tries = 0;
        let folder = loop {
            tries += 1;
            let drawn = entropy
                .draw()
                .map_err(|_| io::Error::other("the system's source of randomness gave nothing"))?;
            let id: String = drawn[..RUN_DIGITS / 2]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            let folder = root.join(format!("{RUN}{id}"));
            match fs::create_dir(&folder) {
                Ok(()) => break folder,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists && tries < DRAWS => {}
                Err(error) => return Err(error),
            }
        };
        let prefix = Self { folder };
        let made = (|| {
            for made in [prefix.harness(), prefix.work(), prefix.temp()] {
                fs::create_dir(prefix.hold(&made)?)?;
            }
            prefix.write_marker(&Marker {
                process: std::process::id(),
                started: clock.now(),
                checks: checks.names(),
                logon: None,
            })
        })();
        match made {
            Ok(()) => Ok(prefix),
            Err(error) => {
                let _ = fs::remove_dir_all(&prefix.folder);
                Err(error)
            }
        }
    }

    /// The prefix at `folder`, as the sweep takes a leftover.
    pub(super) fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// The folder of the prefix.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The folder of the binary.
    pub fn bin(&self) -> PathBuf {
        self.folder.join("bin")
    }

    /// The home.
    pub fn home(&self) -> PathBuf {
        self.folder.join("home")
    }

    /// The configuration folder of the harness.
    pub fn harness(&self) -> PathBuf {
        self.folder.join("harness")
    }

    /// The folder of the played session.
    pub fn work(&self) -> PathBuf {
        self.folder.join("work")
    }

    /// The temporary folder of every child.
    pub fn temp(&self) -> PathBuf {
        self.folder.join("temp")
    }

    /// `path` where it lies under the prefix, and the error `PermissionDenied` naming it otherwise.
    /// A path that is not full is read below the prefix. The parts `.` and `..` are read as the
    /// words of the path say them, without a look at the disk, so a `..` that leaves the prefix
    /// is refused whatever the folders hold.
    pub fn hold(&self, path: &Path) -> io::Result<PathBuf> {
        let refused = || {
            io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "the selftest writes under its prefix alone, and {} is not under it",
                    path.display()
                ),
            )
        };
        let whole = if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.folder.join(path)
        };
        let read = lexical(&whole).ok_or_else(refused)?;
        let prefix = lexical(&self.folder).ok_or_else(refused)?;
        if read.starts_with(&prefix) {
            Ok(read)
        } else {
            Err(refused())
        }
    }

    /// The marker as it reads now.
    pub fn marker(&self) -> io::Result<Marker> {
        read_marker(&self.folder)
    }

    /// Writes the name of the entry at logon into the marker, or takes it out.
    pub fn mark_logon(&self, entry: Option<&str>) -> io::Result<()> {
        let mut marker = self.marker()?;
        marker.logon = entry.map(str::to_owned);
        self.write_marker(&marker)
    }

    /// Writes the marker.
    fn write_marker(&self, marker: &Marker) -> io::Result<()> {
        let text = serde_json::to_vec_pretty(marker).map_err(io::Error::other)?;
        fs::write(self.hold(Path::new(MARKER))?, text)
    }

    /// Removes the prefix with all it holds, trying again [`REMOVE_PAUSE`] apart, up to
    /// [`REMOVE_TRIES`] times, as Windows refuses a file for a while after the process that held it
    /// ended. A prefix that is gone already is removed. The error is the last refusal.
    pub fn remove(self) -> io::Result<()> {
        remove_folder(&self.folder)
    }

    /// Removes the file `file` of the prefix, tried again as [`Prefix::remove`] says.
    pub(super) fn remove_file(&self, file: &Path) -> io::Result<()> {
        let file = self.hold(file)?;
        removed(&|| fs::remove_file(&file))
    }
}

/// Removes `folder` with all it holds, as [`Prefix::remove`] says.
fn remove_folder(folder: &Path) -> io::Result<()> {
    removed(&|| fs::remove_dir_all(folder))
}

/// Asks for a removal until it is done, as [`Prefix::remove`] says.
fn removed(remove: &dyn Fn() -> io::Result<()>) -> io::Result<()> {
    let mut tries = 0;
    loop {
        tries += 1;
        match remove() {
            Ok(()) => return Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) if tries >= REMOVE_TRIES => return Err(error),
            Err(_) => process::pause(REMOVE_PAUSE),
        }
    }
}

/// `path` with its parts `.` and `..` read by its words: `None` where a `..` leaves its root.
pub(super) fn lexical(path: &Path) -> Option<PathBuf> {
    let mut read = PathBuf::new();
    let mut names = 0usize;
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => read.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if names == 0 {
                    return None;
                }
                read.pop();
                names -= 1;
            }
            Component::Normal(name) => {
                read.push(name);
                names += 1;
            }
        }
    }
    Some(read)
}

/// Reads the marker of the prefix `folder`.
fn read_marker(folder: &Path) -> io::Result<Marker> {
    let text = fs::read(folder.join(MARKER))?;
    serde_json::from_slice(&text).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// What the sweep found and did.
#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Swept {
    /// Leftovers removed whole.
    pub removed: u32,
    /// Leftovers that could not be removed, with why, by the name of their folder alone.
    pub left: Vec<String>,
    /// Prefixes of a selftest that still runs, which the sweep left.
    pub running: u32,
}

/// What the sweep makes of one `run-*`.
enum Found {
    /// A selftest that runs, or may: left.
    Running,
    /// A leftover, with its marker where it reads.
    Leftover(Option<Marker>),
}

/// Sweeps the leftovers under `root` (the module doc), starting the binary of a leftover with the
/// system's variables of `env`.
pub fn sweep(root: &Path, env: &Env, clock: &dyn Clock) -> Swept {
    let mut swept = Swept::default();
    let Ok(entries) = fs::read_dir(root) else {
        return swept;
    };
    let mut runs: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            is_run(&name).then(|| (name, entry.path()))
        })
        .collect();
    runs.sort();
    for (name, folder) in runs {
        match found(&folder, clock) {
            Found::Running => swept.running += 1,
            Found::Leftover(marker) => match clear(&folder, marker.as_ref(), env, clock) {
                Ok(()) => swept.removed += 1,
                Err(why) => swept.left.push(format!("{name}: {why}")),
            },
        }
    }
    swept
}

/// Whether the `run-*` at `folder` is a leftover (the module doc).
fn found(folder: &Path, clock: &dyn Clock) -> Found {
    let now = clock.now();
    let old = |since: Timestamp| timing::between(since, now) > WITHIN_MOST;
    match read_marker(folder) {
        Ok(marker) => {
            let ours = marker.process == std::process::id();
            let runs = || process::runs(marker.process).unwrap_or(true);
            if old(marker.started) || ours || !runs() {
                Found::Leftover(Some(marker))
            } else {
                Found::Running
            }
        }
        Err(_) => {
            let made = fs::symlink_metadata(folder)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|since| i64::try_from(since.as_millis()).ok())
                .and_then(|millis| Timestamp::from_unix_millis(millis).ok());
            match made {
                Some(made) if old(made) => Found::Leftover(None),
                _ => Found::Running,
            }
        }
    }
}

/// Stops the daemon of the leftover at `folder` and removes its entry at logon, each through its
/// own binary where it has one, and removes its folder: the sentence of why where it stays. A
/// marker that does not read, `None`, may have named an entry, and is taken as one that does.
fn clear(
    folder: &Path,
    marker: Option<&Marker>,
    env: &Env,
    clock: &dyn Clock,
) -> Result<(), String> {
    let leftover = Prefix::at(folder.to_path_buf());
    let program = process::in_prefix(&leftover, env.system);
    let registered = marker.is_none_or(|marker| marker.logon.is_some());
    let mut kept = None;
    let mut running = Ok(());
    if program.is_file() {
        let children = Children::of(env, &leftover);
        if registered && let Err(why) = take_back_logon(&leftover, env, &children, clock) {
            kept = Some(why);
        }
        running = stop_daemon(&leftover, env, &children, clock);
    } else if registered {
        kept = Some("it has no binary to remove it".to_owned());
    }
    if let Some(why) = kept {
        let named = if marker.is_some() {
            "its marker names an entry at logon"
        } else {
            "its marker does not read and may name an entry at logon"
        };
        return Err(format!("{named}, which is kept with it: {why}"));
    }
    if let Err(why) = running {
        return Err(format!("its daemon may still run, so it is kept: {why}"));
    }
    remove_folder(folder).map_err(|error| error.to_string())
}

/// Starts a program through `start`: `installed`, and `this` where it is a full path and
/// `installed` does not start. The error is that of `installed` where neither starts.
fn by_either<T>(
    installed: PathBuf,
    this: &Path,
    start: &mut dyn FnMut(PathBuf) -> io::Result<T>,
) -> io::Result<T> {
    start(installed).or_else(|error| {
        if this.is_absolute() {
            start(this.to_path_buf()).map_err(|_| error)
        } else {
            Err(error)
        }
    })
}

/// Asks the binary in `bin` of `prefix` for `words`, or this one where that does not start
/// ([`by_either`]), with the home of `prefix`, bounded by [`SWEEP_BOUND`]. It runs in the folder of the
/// played session, as each child but the doctor: what a child leaves in the prefix itself would stand
/// among the files that undo takes back. A leftover that lost that folder is asked in its own.
fn ask_leftover(
    prefix: &Prefix,
    env: &Env,
    children: &Children,
    clock: &dyn Clock,
    words: &[&str],
) -> io::Result<process::Ran> {
    let work = prefix.work();
    let folder = if work.is_dir() {
        work
    } else {
        prefix.folder().to_path_buf()
    };
    by_either(
        process::in_prefix(prefix, env.system),
        &env.program,
        &mut |program| {
            let child = Child {
                program,
                args: process::words(words),
                folder: folder.clone(),
                input: Vec::new(),
                bound: SWEEP_BOUND,
            };
            process::run(&child, children, clock)
        },
    )
}

/// `hive daemon uninstall` of block B14 by the binary of `prefix`, with its home, bounded by
/// [`SWEEP_BOUND`] and never by the time left of a check: what removes the entry at logon that
/// the marker of `prefix` names. The sentence of why where it did not end with 0 in its bound.
///
/// # Errors
///
/// Why the entry may still be registered.
pub fn take_back_logon(
    prefix: &Prefix,
    env: &Env,
    children: &Children,
    clock: &dyn Clock,
) -> Result<(), String> {
    ended_with_0(prefix, env, children, clock, &["daemon", "uninstall"])
}

/// `hive daemon stop` of block B14 with the home of `prefix`, by its binary or by this one, bounded
/// by [`SWEEP_BOUND`]. It ends with 0 where no daemon runs, too.
///
/// # Errors
///
/// Why the daemon may still run.
pub fn stop_daemon(
    prefix: &Prefix,
    env: &Env,
    children: &Children,
    clock: &dyn Clock,
) -> Result<(), String> {
    ended_with_0(prefix, env, children, clock, &["daemon", "stop"])
}

/// Asks the binary of `prefix` for `words`, as [`ask_leftover`] does: the sentence of why where
/// it did not end with 0 in its bound.
fn ended_with_0(
    prefix: &Prefix,
    env: &Env,
    children: &Children,
    clock: &dyn Clock,
    words: &[&str],
) -> Result<(), String> {
    let asked = words.join(" ");
    match ask_leftover(prefix, env, children, clock, words) {
        Ok(ran) if ran.code == Some(0) && !ran.timed_out => Ok(()),
        Ok(ran) if ran.timed_out => Err(format!(
            "hive {asked} did not end within {} s",
            SWEEP_BOUND.as_secs()
        )),
        Ok(ran) => Err(format!(
            "hive {asked} ended with {}",
            ran.code
                .map_or_else(|| "a signal".to_owned(), |code| code.to_string())
        )),
        Err(error) => Err(format!("hive {asked} did not start: {error}")),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::process::{Command, Stdio};

    use hive_core::clock::{SeededEntropy, SimulatedClock};
    use hive_testkit::runner::home::Home;

    use super::super::check::Check;
    use super::super::identity::Identity;
    use super::super::process::tests::{LEAVES, env_with, leaves_a_file, prefix};
    use super::*;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).expect("a time")
    }

    fn env_of(vars: &[(&str, &Path)]) -> Env {
        Env {
            program: PathBuf::from("hive"),
            system: System::here(),
            vars: vars
                .iter()
                .map(|(name, value)| ((*name).to_owned(), OsString::from(value)))
                .collect::<BTreeMap<_, _>>(),
            identity: Some(Identity::User),
            elevated: false,
            nodes: Vec::new(),
            short_homes: Vec::new(),
        }
    }

    #[test]
    fn the_root_of_each_system_is_in_the_profile_of_the_user() {
        let home = Home::new("selftest-root").expect("a folder of the test");
        let profile = home.folder();
        let mut env = env_of(&[
            ("HOME", profile),
            ("USERPROFILE", profile),
            ("LOCALAPPDATA", &profile.join("local")),
            ("XDG_CACHE_HOME", &profile.join("cache")),
        ]);
        env.system = System::Windows;
        assert_eq!(root_of(&env), Some(profile.join("local").join(ROOT_NAME)));
        env.vars.remove("LOCALAPPDATA");
        assert_eq!(
            root_of(&env),
            Some(profile.join("AppData").join("Local").join(ROOT_NAME))
        );
        env.system = System::MacOs;
        assert_eq!(
            root_of(&env),
            Some(profile.join("Library").join("Caches").join(ROOT_NAME))
        );
        env.system = System::Linux;
        assert_eq!(root_of(&env), Some(profile.join("cache").join(ROOT_NAME)));
        env.vars
            .insert("XDG_CACHE_HOME".to_owned(), OsString::from("relative"));
        assert_eq!(
            root_of(&env),
            Some(profile.join(".cache").join(ROOT_NAME)),
            "a variable that is no full path names no folder"
        );
        env.vars.clear();
        assert_eq!(root_of(&env), None, "no variable names no root");
    }

    #[test]
    fn hold_refuses_a_path_outside_the_prefix() {
        let home = Home::new("selftest-hold").expect("a folder of the test");
        let clock = SimulatedClock::new(at(1_700_000_000_000));
        let prefix = Prefix::make(
            home.folder(),
            &clock,
            &SeededEntropy::new(7),
            Checks::DEFAULT,
        )
        .expect("a prefix is made");
        let folder = prefix.folder().to_path_buf();
        assert!(
            folder
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.len() == RUN.len() + 12 && name.starts_with(RUN)),
            "a prefix is run- and twelve digits"
        );
        for held in [
            PathBuf::from("home/hive.db"),
            folder.join("harness").join("settings.json"),
            folder.join("./home/./a/../b"),
            folder.clone(),
            PathBuf::from("."),
        ] {
            let read = prefix
                .hold(&held)
                .unwrap_or_else(|error| panic!("{} is under the prefix: {error}", held.display()));
            assert!(
                read.starts_with(&folder),
                "{} reads under it",
                read.display()
            );
            assert!(
                !read
                    .components()
                    .any(|part| matches!(part, Component::CurDir | Component::ParentDir)),
                "{} is read without . and ..",
                read.display()
            );
        }
        let sibling = format!(
            "{}-other",
            folder
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("run-")
        );
        for refused in [
            folder.join("..").join("run-000000000000"),
            folder.join("home").join("..").join("..").join("x"),
            PathBuf::from(".."),
            PathBuf::from("../../escape"),
            PathBuf::from("home/../../escape"),
            home.folder().join(sibling),
            home.folder().to_path_buf(),
            std::env::temp_dir(),
        ] {
            let error = prefix
                .hold(&refused)
                .expect_err("a path outside the prefix is refused");
            assert_eq!(
                error.kind(),
                io::ErrorKind::PermissionDenied,
                "{} is refused",
                refused.display()
            );
        }
        let marker = prefix.marker().expect("the marker reads");
        assert_eq!(
            marker,
            Marker {
                process: std::process::id(),
                started: at(1_700_000_000_000),
                checks: Checks::DEFAULT.names(),
                logon: None,
            }
        );
        prefix
            .mark_logon(Some("hive-daemon-0a1b2c3d"))
            .expect("the entry is marked");
        assert_eq!(
            prefix.marker().expect("the marker reads").logon.as_deref(),
            Some("hive-daemon-0a1b2c3d")
        );
        prefix.mark_logon(None).expect("the entry is taken out");
        assert_eq!(prefix.marker().expect("the marker reads").logon, None);
        for made in ["harness", "work", "temp"] {
            assert!(folder.join(made).is_dir(), "the prefix holds {made}");
        }
        for setups in [prefix.bin(), prefix.home()] {
            assert!(!setups.exists(), "{} is setup's to make", setups.display());
        }
        prefix.remove().expect("the prefix is removed");
        assert!(!folder.exists(), "the prefix is gone");
    }

    /// A process that runs until its input ends, and its id.
    fn running() -> (std::process::Child, u32) {
        let program = if cfg!(windows) { "sort" } else { "cat" };
        let child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("a process of the test starts");
        let id = child.id();
        (child, id)
    }

    /// The id of a process that ran and ended.
    fn ended() -> u32 {
        let (mut child, id) = running();
        drop(child.stdin.take());
        child.wait().expect("the process of the test ends");
        id
    }

    /// Makes a `run-*` under `root` with the marker `marker`, or a marker that does not read.
    fn leftover(root: &Path, name: &str, marker: Option<&Marker>) -> PathBuf {
        let folder = root.join(name);
        fs::create_dir_all(folder.join("home").join("deep")).expect("a run is made");
        fs::write(folder.join("home").join("deep").join("hive.db"), b"x").expect("a file");
        let text = marker.map_or_else(
            || b"{ not a marker".to_vec(),
            |marker| serde_json::to_vec(marker).expect("a marker writes"),
        );
        fs::write(folder.join(MARKER), text).expect("the marker is written");
        folder
    }

    #[test]
    fn the_sweep_removes_a_run_whose_process_ended_and_leaves_a_running_one_and_the_stages() {
        let home = Home::new("selftest-sweep").expect("a folder of the test");
        let root = home.folder().join(ROOT_NAME);
        fs::create_dir_all(&root).expect("the root is made");
        // The time of the disk, which dates the folder of a run without a marker: the simulated
        // clock stands a minute after it.
        let now = modified(&root);
        let clock = SimulatedClock::new(at(now.unix_millis() + 60_000));
        let (mut other, other_id) = running();
        let marker = |process: u32, started: Timestamp| Marker {
            process,
            started,
            checks: vec![Check::Setup.name().to_owned()],
            logon: None,
        };
        let long_ago = at(now.unix_millis() - 2 * 3_600_000);
        let ended_run = leftover(&root, "run-00000000000a", Some(&marker(ended(), now)));
        let running_run = leftover(&root, "run-00000000000b", Some(&marker(other_id, now)));
        let ours = leftover(
            &root,
            "run-00000000000c",
            Some(&marker(std::process::id(), now)),
        );
        let reused = leftover(&root, "run-00000000000d", Some(&marker(other_id, long_ago)));
        let unread = leftover(&root, "run-00000000000e", None);
        let stage = root.join("stage-00000000000f");
        fs::create_dir_all(stage.join("bin")).expect("a stage is made");
        let not_a_folder = root.join("run-not-a-folder");
        fs::write(&not_a_folder, b"x").expect("a file is made");
        // Folders that a person may keep under a root that `--root` names, each with the marker
        // of a process that ended: no name of a prefix, so never a leftover.
        let foreign: Vec<PathBuf> = [
            "run-0000000000AB",
            "run-0000000000ab0",
            "run-my-own",
            "run-",
        ]
        .into_iter()
        .map(|name| leftover(&root, name, Some(&marker(ended(), long_ago))))
        .collect();

        let env = env_of(&[]);
        assert_eq!(
            sweep(&root, &env, &clock),
            Swept {
                removed: 3,
                left: Vec::new(),
                running: 2,
            },
            "a run whose process ended, a run of this process's id and a run older than the longest run are leftovers"
        );
        assert!(!ended_run.exists(), "the run whose process ended is gone");
        assert!(
            !ours.exists(),
            "a run of this process's id was made by another process"
        );
        assert!(
            !reused.exists(),
            "a run older than the longest is gone, whatever its process"
        );
        assert!(
            running_run
                .join("home")
                .join("deep")
                .join("hive.db")
                .is_file()
        );
        assert!(
            unread.is_dir(),
            "a young run without a marker may be starting"
        );
        assert!(
            stage.join("bin").is_dir(),
            "the stage of the runner is left"
        );
        assert!(not_a_folder.is_file(), "a file is no run");

        let later = at(modified(&unread).unix_millis() + 3_660_000);
        fs::write(
            running_run.join(MARKER),
            serde_json::to_vec(&marker(other_id, later)).expect("a marker writes"),
        )
        .expect("the running run started later");
        clock.set(later);
        let kept = vec![
            "run-00000000000e: its marker does not read and may name an entry at logon, which is \
             kept with it: it has no binary to remove it"
                .to_owned(),
        ];
        assert_eq!(
            sweep(&root, &env, &clock),
            Swept {
                removed: 0,
                left: kept.clone(),
                running: 1,
            },
            "a run without a marker older than the longest run is a leftover, which may name an \
             entry at logon and has no binary to remove it, so it stays; the running one stays"
        );
        assert!(
            unread.join("home").join("deep").join("hive.db").is_file(),
            "a leftover whose marker does not read is never cleared blindly"
        );
        assert!(running_run.is_dir());

        drop(other.stdin.take());
        other.wait().expect("the process of the test ends");
        assert_eq!(
            sweep(&root, &env, &clock),
            Swept {
                removed: 1,
                left: kept,
                running: 0,
            },
            "the run whose process has ended since is swept, and the unread one still stays"
        );
        assert!(!running_run.exists() && unread.is_dir());
        assert!(stage.join("bin").is_dir() && not_a_folder.is_file());
        for folder in &foreign {
            assert!(
                folder.join(MARKER).is_file(),
                "a folder whose name is not that of a prefix is never swept: {}",
                folder.display()
            );
        }
        assert_eq!(
            sweep(&home.folder().join("no-root"), &env, &clock),
            Swept::default(),
            "a root that is not there has nothing to sweep"
        );
    }

    /// A link named as a prefix, to a folder outside the root that looks like a leftover, is never
    /// followed and never swept: the folder and the link stay. On Windows the link is a junction,
    /// which a user may make without the right to make a symbolic link.
    #[test]
    fn this_binary_is_started_only_where_the_installed_one_does_not_start() {
        let installed = PathBuf::from("installed");
        let this = std::env::temp_dir().join("this");
        let refuse = |name: &str| io::Error::new(io::ErrorKind::PermissionDenied, name.to_owned());
        let asked = |this: &Path, starts: &[&Path]| {
            let mut asked = Vec::new();
            let ran = by_either(installed.clone(), this, &mut |program| {
                asked.push(program.clone());
                if starts.contains(&program.as_path()) {
                    Ok(program)
                } else {
                    Err(refuse(&program.display().to_string()))
                }
            });
            (ran.map_err(|error| error.to_string()), asked)
        };
        assert_eq!(
            asked(&this, &[&installed, &this]),
            (Ok(installed.clone()), vec![installed.clone()])
        );
        assert_eq!(
            asked(&this, &[&this]),
            (Ok(this.clone()), vec![installed.clone(), this.clone()])
        );
        assert_eq!(
            asked(&this, &[]),
            (
                Err("installed".to_owned()),
                vec![installed.clone(), this.clone()]
            ),
            "what is said is why the installed one did not start"
        );
        assert_eq!(
            asked(Path::new("hive"), &[Path::new("hive")]),
            (Err("installed".to_owned()), vec![installed.clone()]),
            "a name alone is never looked for on the path"
        );
    }

    #[test]
    fn a_link_is_never_swept() {
        let home = Home::new("selftest-link").expect("a folder of the test");
        let root = home.folder().join(ROOT_NAME);
        fs::create_dir_all(&root).expect("the root is made");
        let clock = SimulatedClock::new(at(modified(&root).unix_millis() + 60_000));
        let elsewhere = leftover(
            home.folder(),
            "elsewhere",
            Some(&Marker {
                process: ended(),
                started: at(0),
                checks: Vec::new(),
                logon: None,
            }),
        );
        let link = root.join("run-00000000001a");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&elsewhere, &link).expect("a link is made");
        #[cfg(windows)]
        {
            let made = Command::new(super::process::system_program("cmd.exe"))
                .arg("/c")
                .arg("mklink")
                .arg("/J")
                .arg(&link)
                .arg(&elsewhere)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("cmd starts");
            assert!(made.success(), "a junction is made");
        }
        assert_eq!(
            sweep(&root, &env_of(&[]), &clock),
            Swept::default(),
            "a link is no prefix"
        );
        assert!(
            elsewhere
                .join("home")
                .join("deep")
                .join("hive.db")
                .is_file(),
            "the folder that the link names is whole"
        );
        assert!(fs::symlink_metadata(&link).is_ok(), "the link itself stays");
    }

    /// What a child leaves in its folder at the stop lies in the folder of the played session, and in
    /// the prefix itself only where a leftover lost that folder: it is still asked there, since a child
    /// does not start in a folder that is not there.
    #[test]
    fn a_leftover_is_asked_in_the_folder_of_the_session_and_without_it_in_its_own() {
        let (home, prefix) = prefix("selftest-asked-in");
        let mut env = env_with(&[]);
        env.program = leaves_a_file(home.folder());
        let children = Children::of(&env, &prefix);
        let clock = SimulatedClock::new(at(0));
        let left = format!("{LEAVES}daemon-stop");
        let there = || {
            [prefix.work(), prefix.folder().to_path_buf()]
                .map(|folder| folder.join(&left).is_file())
        };
        assert_eq!(stop_daemon(&prefix, &env, &children, &clock), Ok(()));
        assert_eq!(there(), [true, false]);
        fs::remove_dir_all(prefix.work()).expect("the folder of the session is removed");
        assert_eq!(stop_daemon(&prefix, &env, &children, &clock), Ok(()));
        assert_eq!(there(), [false, true]);
        prefix.remove().expect("the prefix is removed");
    }

    /// A leftover with its own binary: the sweep asks that binary to remove the entry at logon
    /// that its marker names, then to stop its daemon, each with the leftover's home, and removes
    /// the leftover. The binary is a script of `sh` that notes its words, so the test runs where
    /// `sh` runs a script by its first line, on macOS and Linux; the sweep starts it through
    /// `process::run`, as every child, whose tests run on every system.
    #[cfg(unix)]
    #[test]
    fn the_sweep_asks_the_binary_of_a_leftover_to_uninstall_and_stop_its_daemon() {
        use std::os::unix::fs::PermissionsExt;

        let home = Home::new("selftest-clear").expect("a folder of the test");
        let root = home.folder().join(ROOT_NAME);
        fs::create_dir_all(&root).expect("the root is made");
        let clock = SimulatedClock::new(at(modified(&root).unix_millis() + 60_000));
        let noted = home.folder().join("noted.txt");
        let folder = leftover(
            &root,
            "run-00000000002a",
            Some(&Marker {
                process: ended(),
                started: at(modified(&root).unix_millis()),
                checks: vec![Check::Logon.name().to_owned()],
                logon: Some("an entry".to_owned()),
            }),
        );
        let bin = Prefix::at(folder.clone()).bin();
        fs::create_dir_all(&bin).expect("the bin of the leftover is made");
        let stand_in = bin.join("hive");
        fs::write(
            &stand_in,
            format!(
                "#!/bin/sh\nprintf '%s %s\\n' \"$*\" \"$HIVE_HOME\" >> '{}'\n",
                noted.display()
            ),
        )
        .expect("the stand-in is written");
        fs::set_permissions(&stand_in, fs::Permissions::from_mode(0o755))
            .expect("the stand-in runs");
        assert_eq!(
            sweep(&root, &env_of(&[]), &clock),
            Swept {
                removed: 1,
                left: Vec::new(),
                running: 0,
            }
        );
        assert!(!folder.exists(), "the leftover is removed");
        let leftover_home = folder.join("home");
        assert_eq!(
            fs::read_to_string(&noted).expect("the stand-in ran"),
            format!(
                "daemon uninstall {home}\ndaemon stop {home}\n",
                home = leftover_home.display()
            ),
            "the entry at logon is removed, then the daemon stopped, each with the leftover's home"
        );
    }

    /// A leftover whose binary cannot remove the entry at logon that its marker names is kept,
    /// with why, and its daemon is still asked to stop; one with no binary is kept too, and so is
    /// one whose daemon did not stop.
    #[cfg(unix)]
    #[test]
    fn the_sweep_keeps_a_leftover_whose_entry_at_logon_was_not_removed() {
        use std::os::unix::fs::PermissionsExt;

        let home = Home::new("selftest-keep").expect("a folder of the test");
        let root = home.folder().join(ROOT_NAME);
        fs::create_dir_all(&root).expect("the root is made");
        let clock = SimulatedClock::new(at(modified(&root).unix_millis() + 60_000));
        let noted = home.folder().join("noted.txt");
        let marker = Marker {
            process: ended(),
            started: at(modified(&root).unix_millis()),
            checks: vec![Check::Logon.name().to_owned()],
            logon: Some("an entry".to_owned()),
        };
        let failing = leftover(&root, "run-00000000002b", Some(&marker));
        let bin = Prefix::at(failing.clone()).bin();
        fs::create_dir_all(&bin).expect("the bin of the leftover is made");
        let stand_in = bin.join("hive");
        fs::write(
            &stand_in,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n[ \"$2\" = uninstall ] && exit 1\nexit 0\n",
                noted.display()
            ),
        )
        .expect("the stand-in is written");
        fs::set_permissions(&stand_in, fs::Permissions::from_mode(0o755))
            .expect("the stand-in runs");
        let bare = leftover(&root, "run-00000000002c", Some(&marker));
        let unstopped = leftover(
            &root,
            "run-00000000002d",
            Some(&Marker {
                logon: None,
                ..marker.clone()
            }),
        );
        let bin = Prefix::at(unstopped.clone()).bin();
        fs::create_dir_all(&bin).expect("the bin of the leftover is made");
        fs::write(
            bin.join("hive"),
            "#!/bin/sh\n[ \"$2\" = stop ] && exit 1\nexit 0\n",
        )
        .expect("the stand-in is written");
        fs::set_permissions(bin.join("hive"), fs::Permissions::from_mode(0o755))
            .expect("the stand-in runs");
        let swept = sweep(&root, &env_of(&[]), &clock);
        assert_eq!((swept.removed, swept.running), (0, 0), "{swept:?}");
        assert_eq!(swept.left.len(), 3, "{swept:?}");
        assert!(
            swept.left.iter().any(|left| left.contains("ended with 1")),
            "{swept:?}"
        );
        assert!(
            swept.left.iter().any(|left| left.contains("no binary")),
            "{swept:?}"
        );
        assert!(
            swept.left.contains(
                &"run-00000000002d: its daemon may still run, so it is kept: hive daemon stop \
                  ended with 1"
                    .to_owned()
            ),
            "{swept:?}"
        );
        assert!(
            failing.is_dir() && bare.is_dir() && unstopped.is_dir(),
            "the three leftovers are kept"
        );
        assert_eq!(
            fs::read_to_string(&noted).expect("the stand-in ran"),
            "daemon uninstall\ndaemon stop\n",
            "the daemon is stopped also where the entry stays"
        );
    }

    /// A leftover whose marker does not read may have named an entry at logon: the sweep asks its
    /// binary to remove one, removes the leftover only where that ended with 0, and keeps it with
    /// why otherwise, its daemon stopped either way.
    #[cfg(unix)]
    #[test]
    fn the_sweep_asks_the_binary_of_a_leftover_whose_marker_does_not_read_to_uninstall() {
        use std::os::unix::fs::PermissionsExt;

        let home = Home::new("selftest-unread").expect("a folder of the test");
        let root = home.folder().join(ROOT_NAME);
        fs::create_dir_all(&root).expect("the root is made");
        let noted = home.folder().join("noted.txt");
        let unread = |name: &str, uninstall: u8| {
            let folder = leftover(&root, name, None);
            let bin = Prefix::at(folder.clone()).bin();
            fs::create_dir_all(&bin).expect("the bin of the leftover is made");
            let stand_in = bin.join("hive");
            fs::write(
                &stand_in,
                format!(
                    "#!/bin/sh\nprintf '%s %s\\n' \"$*\" \"$HIVE_HOME\" >> '{}'\n\
                     [ \"$2\" = uninstall ] && exit {uninstall}\nexit 0\n",
                    noted.display()
                ),
            )
            .expect("the stand-in is written");
            fs::set_permissions(&stand_in, fs::Permissions::from_mode(0o755))
                .expect("the stand-in runs");
            folder
        };
        let removing = unread("run-00000000003a", 0);
        let failing = unread("run-00000000003b", 1);
        let clock = SimulatedClock::new(at(modified(&failing).unix_millis() + 2 * 3_600_000));
        let swept = sweep(&root, &env_of(&[]), &clock);
        assert_eq!((swept.removed, swept.running), (1, 0), "{swept:?}");
        assert_eq!(
            swept.left,
            [
                "run-00000000003b: its marker does not read and may name an entry at logon, \
                 which is kept with it: hive daemon uninstall ended with 1"
            ],
        );
        assert!(
            !removing.exists(),
            "the entry is gone, and so is the leftover"
        );
        assert!(
            failing.is_dir(),
            "the entry may stay, and so does the leftover"
        );
        let home_of = |folder: &Path| folder.join("home").display().to_string();
        assert_eq!(
            fs::read_to_string(&noted).expect("the stand-ins ran"),
            format!(
                "daemon uninstall {a}\ndaemon stop {a}\ndaemon uninstall {b}\ndaemon stop {b}\n",
                a = home_of(&removing),
                b = home_of(&failing),
            ),
            "each binary is asked to remove the entry, then to stop the daemon"
        );
    }

    /// The time at which the disk says `path` changed last.
    fn modified(path: &Path) -> Timestamp {
        let since = fs::symlink_metadata(path)
            .and_then(|meta| meta.modified())
            .expect("the disk dates the folder")
            .duration_since(std::time::UNIX_EPOCH)
            .expect("after 1970");
        at(i64::try_from(since.as_millis()).expect("a time"))
    }
}
