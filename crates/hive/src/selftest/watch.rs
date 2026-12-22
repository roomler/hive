//! The places that the selftest watches, listed before its run and after it, so that the report
//! says whether it left anything behind.
//!
//! | Place | Listed |
//! |---|---|
//! | `root` | the root of the selftest: every entry under it, by name, kind and size, at any depth, but the prefix of this run, which is made before the first list and removed before the second |
//! | `logon` | the entries at logon of block B14 of this user whose names start with `hive-daemon-`: the files under `$XDG_CONFIG_HOME/systemd/user`, or `~/.config/systemd/user`, on Linux, at any depth, as the links that enabling a unit makes; the files under `~/Library/LaunchAgents` on macOS; and the tasks of the root folder of the Task Scheduler that `schtasks /Query /FO CSV /NH` lists on Windows |
//!
//! The person's own home of Hive, the configuration folder of their harness and the folder of
//! temporary files are not listed: a Hive and a harness in daily use change them while the
//! selftest runs, so a list of them would show the person's work. That the selftest writes nothing
//! there is held otherwise: every path it writes passes [`Prefix::hold`](super::prefix::Prefix::hold),
//! and every child gets the prefix's home and configuration folder. On a clean hosted runner the
//! end-to-end test, which a later part of block B25 builds, will list the whole profile of the user
//! beside these. The entry at logon of the person's default home is not listed on Linux and macOS,
//! where its name is `hive-daemon` alone. On Windows it is named by the path of the home as every
//! other is, so it is listed, and an install or an uninstall of it during the run counts as a change.
//!
//! A link is listed as a link and never followed. A place that does not read is listed as one
//! entry of the kind `unread`, with why where the system said it: `schtasks` is asked once more
//! before its list counts as unread, and its exit code and the first line of its errors are kept.
//! An unread entry, before or after, is a change, so that a run whose places did not read fails;
//! it is said as unread and never as an entry added or removed, and the entries at and below it in
//! the other list are not compared, since the list that holds it does not know them.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use hive_core::place::System;

use super::Env;
use super::identity;
use super::prefix::{MARKER, Prefix};
use super::process::{self, system_program};
use super::report::Watched;

/// The start of the name of an entry at logon of a home of block B14: of any home on Windows, and of
/// one that is not the default one elsewhere.
pub const LOGON_START: &str = "hive-daemon-";

/// The deepest that a list goes below a place, so that a loop of folders ends.
const DEPTH_MOST: usize = 32;

/// One entry of a list: its place, its path below the place, its kind and its size.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Entry {
    /// `root` or `logon`, or `prefix` in a list of [`of_prefix`].
    pub place: &'static str,
    /// The path below the place, with `/` between its names.
    pub path: String,
    /// `file`, `folder`, `link`, `task` or `unread`.
    pub kind: &'static str,
    /// The size of a file, 0 for every other kind.
    pub size: u64,
    /// Why an entry of the kind `unread` did not read, where the system said it; empty otherwise.
    pub said: String,
}

/// The kind of an entry that did not read.
pub const UNREAD: &str = "unread";

/// The path of the one entry of the place `logon` on Windows that stands for the whole list of
/// the Task Scheduler where `schtasks` did not answer.
pub const TASKS: &str = "schtasks";

/// A list of the watched places.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct List(pub Vec<Entry>);

/// Lists the watched places of `env`'s system under `root`, leaving out the prefix `this`.
pub fn list(env: &Env, root: &Path, this: Option<&Path>) -> List {
    let mut entries = Vec::new();
    walk(root, root, this, 0, &mut |path, kind, size| {
        entries.push(Entry {
            place: "root",
            path,
            kind,
            size,
            said: String::new(),
        });
    });
    entries.extend(logon(env));
    entries.sort();
    List(entries)
}

/// The start of the name of the copy of the binary with which undo removes the installed one on
/// Windows, in the folder of temporary files (`crate::setup::remove::COPY`).
pub const UNDO_COPY: &str = "hive-remove-";

/// What setup writes and undo takes back in `prefix`, as entries of the place `prefix`: everything in
/// it but its marker, the folder of the played session and the folder of temporary files, which the
/// selftest itself and its children write. Of the last it lists the copies of [`UNDO_COPY`]: one
/// that is there still works for undo, or waits for the program that removes it, and the folder of
/// the session, in which both run, cannot be removed before they ended.
pub fn of_prefix(prefix: &Prefix) -> List {
    let mut entries = Vec::new();
    let own = [prefix.folder().join(MARKER), prefix.work(), prefix.temp()];
    let own: Vec<String> = own
        .iter()
        .map(|path| below_of(prefix.folder(), path))
        .collect();
    walk(
        prefix.folder(),
        prefix.folder(),
        None,
        0,
        &mut |path, kind, size| {
            let (first, below) = path.split_once('/').unwrap_or((&path, ""));
            if !own.iter().any(|own| own == first) || below.starts_with(UNDO_COPY) {
                entries.push(Entry {
                    place: "prefix",
                    path,
                    kind,
                    size,
                    said: String::new(),
                });
            }
        },
    );
    entries.sort();
    List(entries)
}

/// Calls `found` for each entry below `folder` of the tree at `base`, leaving out `skip` and all
/// below it, and following no link. A folder that is there and does not read, the root too, is an
/// entry of the kind `unread`, the root by the name `.`; a root that is not there has no entry.
fn walk(
    base: &Path,
    folder: &Path,
    skip: Option<&Path>,
    depth: usize,
    found: &mut dyn FnMut(String, &'static str, u64),
) {
    if depth > DEPTH_MOST {
        return;
    }
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(_) => {
            found(below_of(base, folder), "unread", 0);
            return;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if skip.is_some_and(|skip| path == skip) {
            continue;
        }
        let below = below_of(base, &path);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => found(below, "link", 0),
            Ok(meta) if meta.is_dir() => {
                found(below, "folder", 0);
                walk(base, &path, skip, depth + 1, found);
            }
            Ok(meta) => found(below, "file", meta.len()),
            Err(_) => found(below, "unread", 0),
        }
    }
}

/// `path` below `base`, its parts joined by `/`, and `.` for `base` itself.
fn below_of(base: &Path, path: &Path) -> String {
    let below = path
        .strip_prefix(base)
        .map(|below| {
            below
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_default();
    if below.is_empty() {
        ".".to_owned()
    } else {
        below
    }
}

/// The entries at logon of the user whose names start with [`LOGON_START`].
fn logon(env: &Env) -> Vec<Entry> {
    let entry = |path: String, kind: &'static str, size: u64| Entry {
        place: "logon",
        path,
        kind,
        size,
        said: String::new(),
    };
    let full = |name: &str| {
        env.var(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    match env.system {
        System::Windows => listed_tasks(tasks_by(&mut tasks)),
        System::MacOs | System::Linux => {
            let folder = if env.system == System::MacOs {
                full("HOME").map(|home| home.join("Library").join("LaunchAgents"))
            } else {
                full("XDG_CONFIG_HOME")
                    .or_else(|| full("HOME").map(|home| home.join(".config")))
                    .map(|config| config.join("systemd").join("user"))
            };
            let mut entries = Vec::new();
            if let Some(folder) = folder {
                walk(&folder, &folder, None, 0, &mut |path, kind, size| {
                    let named = path
                        .rsplit('/')
                        .next()
                        .is_some_and(|name| name.starts_with(LOGON_START));
                    if named && kind != "folder" {
                        entries.push(entry(path, kind, size));
                    }
                });
            }
            entries
        }
    }
}

/// The entries of the place `logon` on Windows: each task read, or one entry [`UNREAD`] at
/// [`TASKS`] that says why they did not read.
fn listed_tasks(read: Result<Vec<String>, String>) -> Vec<Entry> {
    let entry = |path: String, kind: &'static str, said: String| Entry {
        place: "logon",
        path,
        kind,
        size: 0,
        said,
    };
    match read {
        Ok(tasks) => tasks
            .into_iter()
            .map(|task| entry(task, "task", String::new()))
            .collect(),
        Err(said) => vec![entry(TASKS.to_owned(), UNREAD, said)],
    }
}

/// What `tasks` reads, asked once more where it did not read the first time, since a machine
/// under load lets `schtasks` fail or pass its bound now and then: the tasks, or why the second
/// ask did not read them.
fn tasks_by(tasks: &mut dyn FnMut() -> Result<Vec<String>, String>) -> Result<Vec<String>, String> {
    tasks().or_else(|_| tasks())
}

/// The tasks of the root folder of the Task Scheduler whose names start with [`LOGON_START`], or
/// why `schtasks` did not give them: it did not start or answer within its bound, or it ended
/// with another code than 0, which is said with the first line of its errors.
fn tasks() -> Result<Vec<String>, String> {
    let mut command = Command::new(system_program("schtasks.exe"));
    command.args(["/Query", "/FO", "CSV", "/NH"]);
    let answer = process::ask(command, true).map_err(|error| format!("{TASKS}: {error}"))?;
    if !answer.status.success() {
        return Err(ended(answer.status.code(), &answer.stderr));
    }
    Ok(read_tasks(&String::from_utf8_lossy(&answer.stdout)))
}

/// How `schtasks` ended where it did not end with 0: its code and the first line of its errors.
fn ended(code: Option<i32>, errors: &[u8]) -> String {
    let code = code.map_or_else(|| "no code".to_owned(), |code| code.to_string());
    let first = String::from_utf8_lossy(errors)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(200).collect::<String>())
        .unwrap_or_else(|| "nothing".to_owned());
    format!("{TASKS} ended with {code}: {first}")
}

/// The names of the tasks of the root folder that start with [`LOGON_START`], in an answer of
/// `schtasks /Query /FO CSV /NH`, each once.
fn read_tasks(answer: &str) -> Vec<String> {
    let mut tasks: Vec<String> = answer
        .lines()
        .filter_map(|line| identity::fields(line.trim()).into_iter().next())
        .filter_map(|name| {
            let name = name.strip_prefix('\\')?;
            (!name.contains('\\') && name.starts_with(LOGON_START)).then(|| name.to_owned())
        })
        .collect();
    tasks.sort();
    tasks.dedup();
    tasks
}

/// What differs between two lists, as the report says it: each entry that is in one and not the
/// other, or of another kind or size, as `<place>:<path>` and how it changed, in order.
pub fn compare(before: &List, after: &List) -> Watched {
    let unread: Vec<&Entry> = before
        .0
        .iter()
        .chain(&after.0)
        .filter(|entry| entry.kind == UNREAD)
        .collect();
    let keyed = |list: &List| -> BTreeMap<(&'static str, String), (&'static str, u64)> {
        list.0
            .iter()
            .filter(|entry| !unread.iter().any(|place| covers(place, entry)))
            .map(|entry| ((entry.place, entry.path.clone()), (entry.kind, entry.size)))
            .collect()
    };
    let (was, is) = (keyed(before), keyed(after));
    let mut changed = Vec::new();
    for (when, list) in [("before", before), ("after", after)] {
        for entry in list.0.iter().filter(|entry| entry.kind == UNREAD) {
            changed.push(if entry.said.is_empty() {
                format!("{}:{} (unread {when})", entry.place, entry.path)
            } else {
                format!(
                    "{}:{} (unread {when}: {})",
                    entry.place, entry.path, entry.said
                )
            });
        }
    }
    for ((place, path), then) in &was {
        match is.get(&(place, path.clone())) {
            None => changed.push(format!("{place}:{path} (removed)")),
            Some(now) if now != then => changed.push(format!(
                "{place}:{path} (a {} of {} bytes, then a {} of {} bytes)",
                then.0, then.1, now.0, now.1
            )),
            Some(_) => {}
        }
    }
    for (place, path) in is.keys() {
        if !was.contains_key(&(place, path.clone())) {
            changed.push(format!("{place}:{path} (added)"));
        }
    }
    changed.sort();
    let count = |list: &List| u32::try_from(list.0.len()).unwrap_or(u32::MAX);
    Watched {
        before: count(before),
        after: count(after),
        changed,
    }
}

/// Whether the entry `unread`, which did not read, stands for `entry`: the same place, and the
/// same path or one below it; the whole place where it is its root, `.`, or the list of the Task
/// Scheduler ([`TASKS`]).
fn covers(unread: &Entry, entry: &Entry) -> bool {
    unread.place == entry.place
        && (unread.path == "."
            || (unread.place == "logon" && unread.path == TASKS)
            || entry.path == unread.path
            || entry
                .path
                .strip_prefix(unread.path.as_str())
                .is_some_and(|below| below.starts_with('/')))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsString;

    use hive_testkit::runner::home::Home;

    use super::super::identity::Identity;
    use super::*;

    fn env_of(system: System, profile: &Path) -> Env {
        let vars: BTreeMap<String, OsString> = [("HOME", profile), ("USERPROFILE", profile)]
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.as_os_str().to_owned()))
            .collect();
        Env {
            program: PathBuf::from("hive"),
            system,
            vars,
            identity: Some(Identity::User),
            elevated: false,
            nodes: Vec::new(),
            short_homes: Vec::new(),
        }
    }

    #[test]
    fn the_watched_places_say_what_was_added_removed_and_changed() {
        let home = Home::new("selftest-watch").expect("a folder of the test");
        let root = home.folder().join("root");
        let this = root.join("run-00000000000a");
        fs::create_dir_all(this.join("home")).expect("the prefix is made");
        fs::create_dir_all(root.join("stage-1")).expect("a stage is made");
        fs::write(root.join("stage-1").join("hive"), b"12345").expect("a file");
        let system = if cfg!(windows) {
            // The tasks of Windows are those of the real user: the places of Linux are read in
            // the profile of the test instead.
            System::Linux
        } else {
            System::here()
        };
        let env = env_of(system, home.folder());
        let units = if system == System::MacOs {
            home.folder().join("Library").join("LaunchAgents")
        } else {
            home.folder().join(".config").join("systemd").join("user")
        };
        fs::create_dir_all(units.join("default.target.wants")).expect("the units are made");
        fs::write(units.join("other.service"), b"x").expect("a unit of another program");
        fs::write(units.join("hive-daemon"), b"x").expect("the entry of the default home");

        let before = list(&env, &root, Some(&this));
        assert_eq!(
            before.0,
            vec![
                Entry {
                    place: "root",
                    path: "stage-1".to_owned(),
                    kind: "folder",
                    size: 0,
                    said: String::new(),
                },
                Entry {
                    place: "root",
                    path: "stage-1/hive".to_owned(),
                    kind: "file",
                    size: 5,
                    said: String::new(),
                },
            ],
            "the prefix of this run, other programs and the default home are not listed"
        );
        fs::write(this.join("home").join("hive.db"), b"x").expect("the run writes its prefix");
        fs::write(root.join("stage-1").join("hive"), b"1234567").expect("a file changes");
        fs::create_dir_all(root.join("run-00000000000b").join("bin")).expect("a run is left");
        fs::write(units.join("hive-daemon-0a1b2c3d.service"), b"x").expect("an entry is left");
        fs::write(
            units
                .join("default.target.wants")
                .join("hive-daemon-0a1b2c3d.service"),
            b"x",
        )
        .expect("its link is left");
        let after = list(&env, &root, Some(&this));
        let watched = compare(&before, &after);
        assert_eq!(watched.before, 2);
        assert_eq!(watched.after, 6);
        assert_eq!(
            watched.changed,
            vec![
                "logon:default.target.wants/hive-daemon-0a1b2c3d.service (added)".to_owned(),
                "logon:hive-daemon-0a1b2c3d.service (added)".to_owned(),
                "root:run-00000000000b (added)".to_owned(),
                "root:run-00000000000b/bin (added)".to_owned(),
                "root:stage-1/hive (a file of 5 bytes, then a file of 7 bytes)".to_owned(),
            ]
        );
        let gone = compare(&after, &before);
        assert!(
            gone.changed
                .iter()
                .any(|line| line == "root:run-00000000000b (removed)"),
            "{:?}",
            gone.changed
        );
        assert_eq!(
            compare(&before, &before).changed,
            Vec::<String>::new(),
            "a list is its own"
        );
        assert_eq!(
            list(&env, &home.folder().join("no-root"), None).0.len(),
            2,
            "a root that is not there lists nothing; the entries at logon stay"
        );
    }

    /// A root that is there and does not read is one entry `unread`, and a root that is not there
    /// is none.
    #[test]
    fn the_files_of_setup_are_listed_without_what_the_selftest_writes() {
        let home = Home::new("selftest-of-prefix").expect("a folder of the test");
        let prefix = Prefix::at(home.folder().to_path_buf());
        let write = |path: PathBuf| {
            fs::create_dir_all(path.parent().expect("a folder")).expect("the folder is made");
            fs::write(path, b"four").expect("the file is written");
        };
        for own in [prefix.work(), prefix.temp()] {
            write(own.join("deep").join("a-file"));
        }
        write(prefix.folder().join(MARKER));
        let before = of_prefix(&prefix);
        assert_eq!(before, List::default(), "the selftest's own are left out");
        #[cfg(windows)]
        assert_eq!(UNDO_COPY, crate::setup::remove::COPY);
        write(prefix.temp().join(format!("{UNDO_COPY}7.exe")));
        write(prefix.bin().join("hive"));
        write(prefix.home().join("work").join("a-file"));
        write(prefix.harness().join("settings.json"));
        assert_eq!(
            compare(&before, &of_prefix(&prefix)).changed,
            [
                "prefix:bin (added)",
                "prefix:bin/hive (added)",
                "prefix:harness (added)",
                "prefix:harness/settings.json (added)",
                "prefix:home (added)",
                "prefix:home/work (added)",
                "prefix:home/work/a-file (added)",
                "prefix:temp/hive-remove-7.exe (added)",
            ]
        );
    }

    #[test]
    fn a_root_that_does_not_read_is_listed_as_unread() {
        let home = Home::new("selftest-unread").expect("a folder of the test");
        let file = home.folder().join("a-file");
        fs::write(&file, b"no folder").expect("the file");
        let mut found = Vec::new();
        walk(&file, &file, None, 0, &mut |path, kind, size| {
            found.push((path, kind, size));
        });
        assert_eq!(found, [(".".to_owned(), "unread", 0)]);
        let missing = home.folder().join("missing");
        let mut found = Vec::new();
        walk(&missing, &missing, None, 0, &mut |path, kind, size| {
            found.push((path, kind, size));
        });
        assert!(found.is_empty(), "{found:?}");
    }

    /// The answer has the form that `schtasks /Query /FO CSV /NH` gives on Windows, as block B14
    /// reads it too: the real program is not asked, since on a loaded machine it takes longer than
    /// a test may wait.
    #[test]
    fn the_tasks_of_windows_are_read_by_their_names() {
        let answer = "\"\\hive-daemon-0a1b2c3d\",\"N/A\",\"Ready\"\r\n\
             \"\\hive-daemon\",\"N/A\",\"Ready\"\r\n\
             \"\\Folder\\hive-daemon-11111111\",\"N/A\",\"Ready\"\r\n\
             \"\\other\",\"N/A\",\"Disabled\"\r\n\
             \r\n\
             \"\\hive-daemon-0a1b2c3d\",\"N/A\",\"Ready\"\r\n";
        assert_eq!(
            read_tasks(answer),
            vec!["hive-daemon-0a1b2c3d".to_owned()],
            "only the root folder, only the homes that are not the default one, each once"
        );
    }

    #[test]
    fn schtasks_is_asked_once_more_and_says_how_it_ended() {
        let mut asked = 0;
        let mut once = || {
            asked += 1;
            if asked == 1 {
                Err("schtasks: it did not answer".to_owned())
            } else {
                Ok(vec!["hive-daemon-0a1b2c3d".to_owned()])
            }
        };
        assert_eq!(
            tasks_by(&mut once),
            Ok(vec!["hive-daemon-0a1b2c3d".to_owned()]),
            "a list that did not read is asked once more"
        );
        assert_eq!(asked, 2);
        let mut asked = 0;
        let mut never = || {
            asked += 1;
            Err(format!("schtasks ended with {asked}: no"))
        };
        assert_eq!(
            tasks_by(&mut never),
            Err("schtasks ended with 2: no".to_owned()),
            "twice unread is unread, as the second ask said it"
        );
        assert_eq!(
            ended(Some(1), b"\r\nERROR: Access is denied.\r\nmore\r\n"),
            "schtasks ended with 1: ERROR: Access is denied."
        );
        assert_eq!(ended(None, b""), "schtasks ended with no code: nothing");
        assert_eq!(
            listed_tasks(Err("schtasks ended with 1: ERROR: x".to_owned())),
            vec![Entry {
                place: "logon",
                path: TASKS.to_owned(),
                kind: UNREAD,
                size: 0,
                said: "schtasks ended with 1: ERROR: x".to_owned(),
            }],
            "the entry keeps how schtasks ended"
        );
    }

    fn one(place: &'static str, path: &str, kind: &'static str, said: &str) -> Entry {
        Entry {
            place,
            path: path.to_owned(),
            kind,
            size: 0,
            said: said.to_owned(),
        }
    }

    #[test]
    fn an_unread_place_is_said_as_unread_and_never_as_an_entry_added_or_removed() {
        let read = List(vec![
            one("logon", "hive-daemon-0a1b2c3d", "task", ""),
            one("root", "stage-1", "folder", ""),
            one("root", "stage-1/hive", "file", ""),
            one("root", "stage-10", "folder", ""),
        ]);
        let mut unread = listed_tasks(Err("schtasks ended with 1: ERROR: x".to_owned()));
        unread.push(one("root", "stage-1", UNREAD, ""));
        let unread = List(unread);
        assert_eq!(
            compare(&read, &unread).changed,
            vec![
                "logon:schtasks (unread after: schtasks ended with 1: ERROR: x)".to_owned(),
                "root:stage-1 (unread after)".to_owned(),
                "root:stage-10 (removed)".to_owned(),
            ],
            "what an unread place holds is not known, and a place beside it is compared"
        );
        assert_eq!(
            compare(&unread, &read).changed,
            vec![
                "logon:schtasks (unread before: schtasks ended with 1: ERROR: x)".to_owned(),
                "root:stage-1 (unread before)".to_owned(),
                "root:stage-10 (added)".to_owned(),
            ]
        );
        assert_eq!(
            compare(&unread, &unread).changed.len(),
            4,
            "a place unread before and after fails the run too, and says so"
        );
    }
}
