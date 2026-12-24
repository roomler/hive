//! The second part of setup: the folder of the binary on the user's path.
//!
//! - **Windows** ([`list`]): the value `Path` of `HKCU\Environment` is a list split at `;`. The
//!   folder is added at its end where no entry names it, compared without case and without a
//!   closing `\`, and the value keeps its type, `REG_EXPAND_SZ` or `REG_SZ`. The system's notice
//!   `WM_SETTINGCHANGE` with `Environment` then reaches the windows of the user's session, so a
//!   terminal started afterwards has it. Nothing is read or written under `HKLM`.
//! - **macOS and Linux** ([`block`]): one block, marked by its first and last line, at the end of
//!   each start file of [`start_files`]. It puts the folder at the front of `PATH` where `PATH` does
//!   not hold it already, so a shell that reads two of the files adds it once. A start file that is
//!   a link is written where the link leads, and the link stays; a link that leads nowhere is left
//!   as it is; a file keeps its mode.
//!
//! Where the value of Windows names the folder already, nothing is written and the record says so.
//! On macOS and Linux the start files alone are asked, and never the `PATH` that setup runs with:
//! it is that of a terminal that was started before, as from a block that is gone since, and says
//! nothing of the next one. Setup run again finds the block in each start file: it writes nothing
//! then, says so, and the record names the files all the same ([`Added`]).
//!
//! A start file holds one block, for the folder of the last setup: setup with another folder writes
//! the block anew, so the `hive` that a shell finds is the one that setup put in place last. Undo
//! under either prefix takes that block out, and setup again under the other puts one there.
//!
//! Each start file, and the value, is named to the record before it is written ([`Note`]). So a
//! setup that fails at a later file, or that ends between two files, leaves a record of every file
//! that holds the block. Undo passes over one that the record names and that does not hold it.
//! Each is read again after that, since the record takes its time to write, and where it changed
//! meanwhile the step begins again from what is there now.
//!
//! Undo writes the value as it was where it is still as setup left it, and otherwise takes out
//! exactly setup's entry or block and leaves every other change. A start file that setup made is
//! removed where not a byte is left in it, by the undo of either prefix, since its block says that
//! setup made it ([`block::MADE`]). A link that stands in its place now stays, with the file that
//! it leads to. A start file whose block is broken, or that does not read, is left as it is: undo
//! takes the block out of the others, names each that it left, and fails. Undo without a record
//! takes out what it finds: the block of each start file, and the entry of the folder in the value
//! ([`found`]).

pub mod block;
pub mod list;

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::record::{FileDone, PathDone};

/// A shell whose start file can hold the block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shell {
    /// `sh`, `dash` and every login shell that reads `~/.profile`.
    Posix,
    /// `bash`: `~/.bash_profile` and `~/.bashrc` where they exist.
    Bash,
    /// `zsh`: `.zshenv` in `ZDOTDIR` or the user's folder.
    Zsh,
    /// `fish`: a file of Hive's own in `conf.d`.
    Fish,
}

/// A start file that gets the block, and whether setup may make it where it is missing.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct StartFile {
    /// The file.
    pub file: PathBuf,
    /// The shell that reads it.
    pub shell: Shell,
    /// Whether setup makes it where it is missing.
    pub make: bool,
}

/// The name of Hive's own start file of fish, in `conf.d`.
pub const FISH_FILE: &str = "hive.fish";

/// The start files of the user on macOS and Linux:
///
/// - `~/.profile`, made where it is missing;
/// - `~/.bash_profile` and `~/.bashrc`, where they exist;
/// - `.zshenv` in `ZDOTDIR` (where it is a full path) or the user's folder, where it exists, and
///   made where `SHELL` names `zsh`, the default shell of macOS;
/// - `fish/conf.d/hive.fish` under `XDG_CONFIG_HOME` (where it is a full path) or `~/.config`,
///   where the folder `conf.d` of fish exists, which fish makes as it first runs.
pub fn start_files(
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Vec<StartFile> {
    let full = |name: &str| {
        env(name)
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
    };
    let mut files = vec![StartFile {
        file: user.join(".profile"),
        shell: Shell::Posix,
        make: true,
    }];
    for name in [".bash_profile", ".bashrc"] {
        let file = user.join(name);
        if exists(&file) {
            files.push(StartFile {
                file,
                shell: Shell::Bash,
                make: false,
            });
        }
    }
    let zshenv = full("ZDOTDIR")
        .unwrap_or_else(|| user.to_path_buf())
        .join(".zshenv");
    let zsh_user = env("SHELL").is_some_and(|shell| {
        Path::new(&shell)
            .file_name()
            .is_some_and(|name| name == "zsh")
    });
    if zsh_user || exists(&zshenv) {
        files.push(StartFile {
            make: true,
            file: zshenv,
            shell: Shell::Zsh,
        });
    }
    let conf = full("XDG_CONFIG_HOME")
        .unwrap_or_else(|| user.join(".config"))
        .join("fish")
        .join("conf.d");
    if exists(&conf) {
        files.push(StartFile {
            file: conf.join(FISH_FILE),
            shell: Shell::Fish,
            make: true,
        });
    }
    files
}

/// What [`add`] did: what the record says of the path, and whether anything was written.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Added {
    /// What the record says of the path. The start files that held the block already are among it,
    /// so that undo takes the block out of them.
    pub done: PathDone,
    /// Whether a start file or the value was written: not where each held the folder already.
    pub wrote: bool,
}

/// Takes what the record says of the path before a start file or the value is written: the start
/// files up to that one, or the value before and after. Where it fails, nothing more is written.
pub type Note<'a> = dyn FnMut(&PathDone) -> io::Result<()> + 'a;

/// How often a start file, or the value, is begun again where it changes while the record is
/// written, before the step gives up.
const TRIES: usize = 8;

/// Puts `folder` on the user's path, as the module doc says, and says what it did. `env` reads a
/// variable of the environment, `user` is the user's folder, and `note` writes the record.
pub fn add(
    folder: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
    note: &mut Note<'_>,
) -> io::Result<Added> {
    #[cfg(windows)]
    {
        let _ = (env, user);
        let done = add_registry(folder, super::registry::ENVIRONMENT, note)?;
        let wrote = matches!(done, PathDone::Registry { .. });
        Ok(Added { done, wrote })
    }
    #[cfg(not(windows))]
    {
        add_files(folder, env, user, note)
    }
}

/// Takes back what [`add`] did, where `user` is the user's folder. Gives back the start files in
/// which another line stands between the marks of the block, which stays there.
pub fn undo(folder: &Path, done: &PathDone, user: &Path) -> io::Result<Vec<PathBuf>> {
    match done {
        PathDone::NotAsked | PathDone::WasThere => Ok(Vec::new()),
        PathDone::Files { files } => undo_files(folder, files, user),
        #[cfg(windows)]
        PathDone::Registry { before, after } => undo_registry(
            folder,
            super::registry::ENVIRONMENT,
            before.as_deref(),
            after,
        )
        .map(|()| Vec::new()),
        #[cfg(not(windows))]
        PathDone::Registry { .. } => Ok(Vec::new()),
    }
}

/// What undo of a home without a record finds of setup's part on the path: the start files that hold
/// the block, or the entry of the value as [`own_entry`] judges it.
pub fn found(
    folder: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
    ours: bool,
) -> io::Result<PathDone> {
    #[cfg(windows)]
    {
        let _ = (env, user);
        own_entry(folder, ours)
    }
    #[cfg(not(windows))]
    {
        let _ = ours;
        Ok(found_files(folder, env, user))
    }
}

/// The entry that names the folder in the value `Path` of the key `key` of the user's registry, in
/// any form, with the value without it as the value before.
#[cfg(windows)]
fn found_registry(folder: &Path, key: &str) -> io::Result<PathDone> {
    use super::registry;
    let Some(value) = registry::user_path(key)? else {
        return Ok(PathDone::NotAsked);
    };
    let folder = text_of(folder)?;
    if !list::names(&value.text, folder, &registry::expand) {
        return Ok(PathDone::NotAsked);
    }
    let before = list::remove(&value.text, folder, &registry::expand);
    Ok(PathDone::Registry {
        before: (!before.is_empty()).then_some(before),
        after: value.text,
    })
}

/// The entry of the folder on the user's Path of Windows, for a home without a record. It is setup's
/// ([`PathDone::Registry`]) only where `ours` says that Hive's own program stands in the folder
/// already and that the folder is the one of the default layout, and where it has setup's own form,
/// the text of the folder. Any other is [`PathDone::WasThere`]: the person may have put it there, as
/// before a first setup, or in a form of their own with a variable. Elsewhere the block in a start
/// file says whose it is, and [`add`] names it.
pub fn own_entry(folder: &Path, ours: bool) -> io::Result<PathDone> {
    #[cfg(windows)]
    {
        own_entry_of(folder, super::registry::ENVIRONMENT, ours)
    }
    #[cfg(not(windows))]
    {
        let _ = (folder, ours);
        Ok(PathDone::NotAsked)
    }
}

/// [`own_entry`], in the value `Path` of the key `key` of the user's registry.
#[cfg(windows)]
fn own_entry_of(folder: &Path, key: &str, ours: bool) -> io::Result<PathDone> {
    let found = found_registry(folder, key)?;
    let text = text_of(folder)?;
    Ok(match found {
        PathDone::Registry { ref after, .. }
            if !(ours && after.split(';').any(|entry| entry == text)) =>
        {
            PathDone::WasThere
        }
        found => found,
    })
}

/// [`found`] on macOS and Linux: the start files that hold Hive's line, and those whose marks
/// undo cannot read, which it names.
pub fn found_files(folder: &Path, env: &dyn Fn(&str) -> Option<OsString>, user: &Path) -> PathDone {
    let files: Vec<FileDone> = start_files(env, user, &|path| path.exists())
        .into_iter()
        .filter_map(|start| {
            let text = fs::read(&start.file).ok()?;
            without_block(&text, folder, user)
                .map_or_else(|_| true, |removed| removed.text != text)
                .then(|| FileDone {
                    made: block::says_made(&text),
                    file: start.file,
                })
        })
        .collect();
    if files.is_empty() {
        PathDone::NotAsked
    } else {
        PathDone::Files { files }
    }
}

/// The text of a path, which the block and the value need.
fn text_of(path: &Path) -> io::Result<&str> {
    path.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{} is no Unicode text", path.display()),
        )
    })
}

/// [`add`] on macOS and Linux: the block in each start file, whatever `PATH` holds. A start file
/// that holds the block for the folder already counts as done, and is not written.
pub fn add_files(
    folder: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
    note: &mut Note<'_>,
) -> io::Result<Added> {
    let mut done = Vec::new();
    let mut wrote = false;
    for start in start_files(env, user, &|path| path.exists()) {
        wrote |= add_file(folder, &start, user, &mut done, note)?;
    }
    Ok(Added {
        done: PathDone::Files { files: done },
        wrote,
    })
}

/// Puts the block into one start file, names it in `done` before that, and says whether it was
/// written. A file that is missing and that setup does not make is passed over.
fn add_file(
    folder: &Path,
    start: &StartFile,
    user: &Path,
    done: &mut Vec<FileDone>,
    note: &mut Note<'_>,
) -> io::Result<bool> {
    let form = if start.shell == Shell::Fish {
        block::Form::Fish
    } else {
        block::Form::Posix
    };
    let earlier = done.len();
    for _ in 0..TRIES {
        done.truncate(earlier);
        let read = read_start_file(start)?;
        let (before, made) = match &read {
            Read::Text(text) => (text.as_slice(), false),
            Read::Missing => (&[][..], true),
            Read::Passed => return Ok(false),
        };
        let (folder, user) = (text_of(folder)?, text_of(user)?);
        let after = if made {
            block::made(folder, user, form)
        } else {
            block::add(before, folder, user, form)
        };
        let after = after.map_err(|why| said(&start.file, &why, false))?;
        // Setup's to remove also where a setup under another prefix made it.
        done.push(FileDone {
            made: made || block::says_made(before),
            file: start.file.clone(),
        });
        note(&PathDone::Files {
            files: done.clone(),
        })?;
        if after == before {
            return Ok(false);
        }
        if read_start_file(start)? == read {
            write_start_file(&start.file, &after).map_err(|error| of_file(&start.file, &error))?;
            return Ok(true);
        }
    }
    Err(changing(&start.file.display().to_string()))
}

/// What setup finds of a start file.
#[derive(PartialEq, Eq)]
enum Read {
    /// Its bytes.
    Text(Vec<u8>),
    /// It is missing, and setup makes it.
    Missing,
    /// It is missing, and setup does not make it, or it is a link that leads nowhere, which is the
    /// person's and is left as it is.
    Passed,
}

/// Reads a start file for [`add_file`].
fn read_start_file(start: &StartFile) -> io::Result<Read> {
    match fs::read(&start.file) {
        Ok(text) => Ok(Read::Text(text)),
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(of_file(&start.file, &error)),
        Err(_) if start.make && !is_link(&start.file) => Ok(Read::Missing),
        Err(_) => Ok(Read::Passed),
    }
}

/// The error of a start file, or the value, that changed at each of [`TRIES`].
fn changing(what: &str) -> io::Error {
    io::Error::other(format!(
        "{what} changes each time that setup reads it, and is left as it is: end the program that writes it, and run setup again"
    ))
}

/// Takes Hive's part out of each file, and removes a file that setup made and that holds nothing
/// then. A file that is gone, or that holds no mark of the block, is passed over. One that cannot
/// be read or written is left, and the others are done all the same: the error names each file
/// that is left. Gives back the files in which another line stands between the marks.
pub fn undo_files(folder: &Path, files: &[FileDone], user: &Path) -> io::Result<Vec<PathBuf>> {
    let mut kept = Vec::new();
    let mut left = Vec::new();
    for done in files {
        match undo_file(folder, done, user) {
            Ok(true) => kept.push(done.file.clone()),
            Ok(false) => {}
            Err(why) => left.push(why.to_string()),
        }
    }
    if left.is_empty() {
        Ok(kept)
    } else {
        Err(io::Error::other(left.join("; ")))
    }
}

/// [`undo_files`] for one file: whether another line stands between the marks. An error names the
/// file.
fn undo_file(folder: &Path, done: &FileDone, user: &Path) -> io::Result<bool> {
    let named = |error: io::Error| of_file(&done.file, &error);
    let before = match fs::read(&done.file) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(named(error)),
    };
    let after = without_block(&before, folder, user).map_err(|why| said(&done.file, &why, true))?;
    if after.text != before {
        // A link is the person's, also where it stands in the place of a file that setup made.
        if done.made && after.text.is_empty() && !is_link(&done.file) {
            fs::remove_file(&done.file).map_err(named)?;
        } else {
            write_start_file(&done.file, &after.text).map_err(named)?;
        }
    }
    Ok(after.kept)
}

/// The text without Hive's part. A text that is not UTF-8 and holds no mark is as it was.
fn without_block(
    text: &[u8],
    folder: &Path,
    user: &Path,
) -> Result<block::Removed, block::BlockError> {
    match block::remove(text, &folder.to_string_lossy(), &user.to_string_lossy()) {
        Err(block::BlockError::NotText) if !block::marked(text) => Ok(block::Removed {
            text: text.to_vec(),
            kept: false,
        }),
        removed => removed,
    }
}

/// An error of the block, with the file and what the person does about it.
fn said(file: &Path, why: &block::BlockError, undo: bool) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {why}. {}", file.display(), why.remedy(undo)),
    )
}

/// An error of the system on a start file, with the name of the file, so that the person knows which
/// one to look at.
fn of_file(file: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", file.display()))
}

/// Whether `file` is a symbolic link, whether or not it leads to a file.
fn is_link(file: &Path) -> bool {
    fs::symlink_metadata(file).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// Writes a start file whole: beside the file that a link leads to, with its mode, and moved onto
/// it, so a shell never reads half of it and the link stays. Where that fails, the file is as it
/// was and nothing is left beside it. A link that leads nowhere is never put aside for a file of
/// setup's.
fn write_start_file(file: &Path, text: &[u8]) -> io::Result<()> {
    let target = match fs::canonicalize(file) {
        Ok(target) => target,
        Err(error) if error.kind() == io::ErrorKind::NotFound && !is_link(file) => {
            file.to_path_buf()
        }
        Err(error) => return Err(error),
    };
    let mut beside = target.clone().into_os_string();
    beside.push(".hive-new");
    let beside = PathBuf::from(beside);
    let written = fs::write(&beside, text)
        .and_then(|()| match fs::metadata(&target) {
            Ok(metadata) => fs::set_permissions(&beside, metadata.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| fs::rename(&beside, &target));
    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }
    written
}

/// [`add`] on Windows: the folder at the end of the value `Path` of the key `key` of the user's
/// registry, which is `HKCU\Environment` but in a test.
#[cfg(windows)]
fn add_registry(folder: &Path, key: &str, note: &mut Note<'_>) -> io::Result<PathDone> {
    use super::registry::{self, Text};
    let folder = text_of(folder)?;
    for _ in 0..TRIES {
        let value = registry::user_path(key)?;
        let before = value.as_ref().map(|value| value.text.clone());
        let Some(after) = list::add(before.as_deref(), folder, &registry::expand) else {
            return Ok(PathDone::WasThere);
        };
        // A value that is missing is made of the type that Windows gives the user's Path.
        let expand = value.as_ref().is_none_or(|value| value.expand);
        let done = PathDone::Registry {
            before,
            after: after.clone(),
        };
        note(&done)?;
        if registry::user_path(key)? == value {
            let text = Text {
                text: after,
                expand,
            };
            registry::set_user_path(key, Some(&text))?;
            return Ok(done);
        }
    }
    Err(changing("the user's Path"))
}

/// [`undo`] on Windows: the value before, where the value is still as setup left it, or else the
/// value without the entry of the folder, each of the type that the value has.
#[cfg(windows)]
fn undo_registry(folder: &Path, key: &str, before: Option<&str>, after: &str) -> io::Result<()> {
    use super::registry::{self, Text};
    let Some(value) = registry::user_path(key)? else {
        return Ok(());
    };
    let folder = text_of(folder)?;
    let text = if value.text == after {
        before.map(str::to_owned)
    } else if list::names(&value.text, folder, &registry::expand) {
        Some(list::remove(&value.text, folder, &registry::expand))
    } else {
        return Ok(());
    };
    registry::set_user_path(
        key,
        text.map(|text| Text {
            text,
            expand: value.expand,
        })
        .as_ref(),
    )
}

#[cfg(test)]
mod tests {
    use hive_testkit::runner::home::Home;

    use super::*;

    /// An environment of the variables given, and of no other.
    fn env_of(pairs: Vec<(&'static str, OsString)>) -> impl Fn(&str) -> Option<OsString> {
        move |name| {
            pairs
                .iter()
                .find(|(named, _)| *named == name)
                .map(|(_, value)| value.clone())
        }
    }

    /// A record that no test looks at.
    fn unnoted(_: &PathDone) -> io::Result<()> {
        Ok(())
    }

    /// A full path of this system for an invented folder.
    fn full(parts: &[&str]) -> PathBuf {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        parts
            .iter()
            .fold(PathBuf::from(root), |path, part| path.join(part))
    }

    /// The files of a list, with the shell of each and whether it is made.
    fn listed(files: &[StartFile]) -> Vec<(PathBuf, Shell, bool)> {
        files
            .iter()
            .map(|start| (start.file.clone(), start.shell, start.make))
            .collect()
    }

    #[test]
    fn start_files_of_a_zsh_user_on_macos() {
        let user = full(&["Users", "someone"]);
        let env = env_of(vec![("SHELL", "/bin/zsh".into())]);
        assert_eq!(
            listed(&start_files(&env, &user, &|_| false)),
            [
                (user.join(".profile"), Shell::Posix, true),
                (user.join(".zshenv"), Shell::Zsh, true),
            ]
        );
        let zdotdir = full(&["Users", "someone", "zsh"]);
        let env = env_of(vec![
            ("SHELL", "/bin/zsh".into()),
            ("ZDOTDIR", zdotdir.clone().into_os_string()),
        ]);
        assert_eq!(
            listed(&start_files(&env, &user, &|_| false))[1],
            (zdotdir.join(".zshenv"), Shell::Zsh, true),
            "ZDOTDIR names the folder of .zshenv"
        );
    }

    #[test]
    fn start_files_of_a_bash_user_on_linux() {
        let user = full(&["home", "someone"]);
        let env = env_of(vec![("SHELL", "/bin/bash".into())]);
        let there = [user.join(".bashrc"), user.join(".bash_profile")];
        assert_eq!(
            listed(&start_files(&env, &user, &|path| there
                .iter()
                .any(|file| file == path))),
            [
                (user.join(".profile"), Shell::Posix, true),
                (user.join(".bash_profile"), Shell::Bash, false),
                (user.join(".bashrc"), Shell::Bash, false),
            ]
        );
        let zshenv = user.join(".zshenv");
        assert_eq!(
            listed(&start_files(&env, &user, &|path| path == zshenv))[1],
            (zshenv.clone(), Shell::Zsh, true),
            "a .zshenv that exists gets the block, whatever SHELL says"
        );
    }

    #[test]
    fn fish_only_where_its_folder_exists() {
        let user = full(&["home", "someone"]);
        let env = env_of(Vec::new());
        assert!(
            start_files(&env, &user, &|_| false)
                .iter()
                .all(|start| start.shell != Shell::Fish)
        );
        let conf = user.join(".config").join("fish").join("conf.d");
        assert_eq!(
            listed(&start_files(&env, &user, &|path| path == conf))[1],
            (conf.join(FISH_FILE), Shell::Fish, true)
        );
        let config = full(&["home", "someone", "settings"]);
        let env = env_of(vec![("XDG_CONFIG_HOME", config.clone().into_os_string())]);
        let conf = config.join("fish").join("conf.d");
        assert_eq!(
            listed(&start_files(&env, &user, &|path| path == conf))[1].0,
            conf.join(FISH_FILE),
            "XDG_CONFIG_HOME names the folder of fish"
        );
    }

    #[test]
    fn what_a_terminal_has_in_path_says_nothing_of_the_next_one() {
        // The terminal was started while the first folder was in the start files.
        let (one, two) = (Path::new("/opt/one/bin"), Path::new("/opt/two/bin"));
        let env = env_of(vec![
            ("SHELL", "/bin/zsh".into()),
            ("PATH", format!("/opt/one/bin{}/usr/bin", LIST).into()),
        ]);
        for undone in [true, false] {
            let home = user_with("setup-path-terminal", Some("one\n"));
            let user = home.folder();
            let add = |folder| {
                add_files(folder, &env, user, &mut unnoted).expect("the blocks are written")
            };
            assert!(
                add(one).wrote,
                "PATH names the folder, and no start file does"
            );
            let second = add(two);
            assert!(second.wrote);
            if undone {
                undo(two, &second.done, user).expect("the blocks are taken out");
                assert_eq!(texts(user), vec![Some("one\n".to_owned()); NAMES.len()]);
            }
            let again = add(one);
            assert!(again.wrote, "undone: {undone}");
            for text in texts(user) {
                let text = text.expect("the start file is there");
                assert!(text.contains("/opt/one/bin"), "{text:?}");
                assert!(!text.contains("/opt/two/bin"), "{text:?}");
            }
            assert!(!add(one).wrote, "and once");
            undo(one, &again.done, user).expect("the blocks are taken out");
            assert_eq!(texts(user), vec![Some("one\n".to_owned()); NAMES.len()]);
        }
    }

    /// What parts the folders of `PATH`.
    const LIST: &str = if cfg!(windows) { ";" } else { ":" };

    #[test]
    fn the_blocks_of_the_start_files_go_with_undo_and_the_files_are_as_they_were() {
        let user = Home::new("setup-path-files").expect("a folder of the test");
        let user = user.folder();
        // A folder of Windows holds `:`, which no PATH can hold: the folder of the test there is
        // an invented one of Unix, which the start files name and nothing makes.
        let folder = if cfg!(windows) {
            PathBuf::from("/opt/hive/bin")
        } else {
            user.join(".local").join("bin")
        };
        fs::write(user.join(".bashrc"), b"alias ll='ls -l'\n").expect("a .bashrc is written");
        fs::write(user.join(".zshenv"), b"export EDITOR=vi").expect("a .zshenv is written");
        fs::create_dir_all(user.join(".config").join("fish").join("conf.d"))
            .expect("the folder of fish is made");
        let env = env_of(vec![("SHELL", "/bin/bash".into()), ("PATH", "".into())]);
        let Added { done, wrote } =
            add_files(&folder, &env, user, &mut unnoted).expect("the blocks are written");
        assert!(wrote, "the first setup writes the blocks");
        let PathDone::Files { files } = &done else {
            panic!("the start files are written: {done:?}");
        };
        let made: Vec<_> = files
            .iter()
            .map(|file| {
                (
                    file.file
                        .strip_prefix(user)
                        .expect("in the user's folder")
                        .to_path_buf(),
                    file.made,
                )
            })
            .collect();
        assert_eq!(
            made,
            [
                (PathBuf::from(".profile"), true),
                (PathBuf::from(".bashrc"), false),
                (PathBuf::from(".zshenv"), false),
                (
                    Path::new(".config")
                        .join("fish")
                        .join("conf.d")
                        .join(FISH_FILE),
                    true
                ),
            ]
        );
        let texts: Vec<Vec<u8>> = files
            .iter()
            .map(|file| fs::read(&file.file).expect("the file reads"))
            .collect();
        for (file, text) in files.iter().zip(&texts) {
            assert!(
                block::holds(text),
                "{} holds the block",
                file.file.display()
            );
        }
        let again = add_files(&folder, &env, user, &mut unnoted).expect("setup again");
        assert!(!again.wrote, "setup again writes no start file");
        let PathDone::Files { files: again } = again.done else {
            panic!("setup again finds the start files: {again:?}");
        };
        assert_eq!(
            again.iter().map(|file| &file.file).collect::<Vec<_>>(),
            files.iter().map(|file| &file.file).collect::<Vec<_>>(),
            "setup again finds the blocks in the same files"
        );
        assert!(
            again
                .iter()
                .any(|file| file.file.ends_with(FISH_FILE) && file.made),
            "Hive's file of fish stays setup's to remove after setup again: {again:?}"
        );
        for (file, text) in files.iter().zip(&texts) {
            assert_eq!(
                &fs::read(&file.file).expect("the file reads"),
                text,
                "setup again writes nothing new into {}",
                file.file.display()
            );
        }
        assert_eq!(
            found_files(&folder, &env, user),
            done,
            "a home without a record finds the blocks"
        );
        undo(&folder, &done, user).expect("the blocks are taken out");
        assert_eq!(
            fs::read(user.join(".bashrc")).expect("it reads"),
            b"alias ll='ls -l'\n"
        );
        assert_eq!(
            fs::read(user.join(".zshenv")).expect("it reads"),
            b"export EDITOR=vi"
        );
        assert!(
            !user.join(".profile").exists(),
            "the file that setup made goes"
        );
        assert!(
            !user
                .join(".config")
                .join("fish")
                .join("conf.d")
                .join(FISH_FILE)
                .exists(),
            "Hive's file of fish goes"
        );
        undo(&folder, &done, user).expect("undo again finds nothing to take out");
    }

    /// The folder of the binary in the tests of a user's folder, which nothing makes. A folder of
    /// Windows holds `:`, which no `PATH` can hold, so it is an invented one of Unix.
    const BIN: &str = "/opt/hive/bin";

    /// The names of the start files under a user's folder, in the order of [`start_files`].
    const NAMES: [&str; 5] = [
        ".profile",
        ".bash_profile",
        ".bashrc",
        ".zshenv",
        ".config/fish/conf.d/hive.fish",
    ];

    /// A user's folder of the test that holds every start file with `text`, or, where that is
    /// `None`, only those that setup does not make, empty, and the folder of fish.
    fn user_with(word: &str, text: Option<&str>) -> Home {
        let home = Home::new(word).expect("a folder of the test");
        let user = home.folder();
        fs::create_dir_all(user.join(".config/fish/conf.d")).expect("the folder of fish is made");
        for name in NAMES {
            let bash = name.starts_with(".bash");
            if let Some(text) = text.or(bash.then_some("")) {
                fs::write(user.join(name), text).expect("a start file is written");
            }
        }
        home
    }

    /// The environment of a user of zsh, whose `PATH` does not hold the folder.
    fn zsh_env() -> impl Fn(&str) -> Option<OsString> {
        env_of(vec![("SHELL", "/bin/zsh".into()), ("PATH", "".into())])
    }

    /// What each start file of [`NAMES`] holds, or `None` where it is not there.
    fn texts(user: &Path) -> Vec<Option<String>> {
        NAMES
            .iter()
            .map(|name| fs::read_to_string(user.join(name)).ok())
            .collect()
    }

    /// The texts that a start file has before setup in the tests, with the line end of each.
    const BEFORE: [(&str, &str); 6] = [
        ("", "\n"),
        ("alias ll='ls -l'\n", "\n"),
        ("alias ll='ls -l'", "\n"),
        ("one\r\ntwo\r\n", "\r\n"),
        ("one\r\ntwo", "\r\n"),
        ("\n", "\n"),
    ];

    #[test]
    fn undo_gives_each_start_file_back_as_it_was_and_joins_no_line_that_the_person_added() {
        for (number, (text, end)) in BEFORE.into_iter().enumerate() {
            let home = user_with(&format!("setup-path-back-{number}"), Some(text));
            let user = home.folder();
            let folder = Path::new(BIN);
            let add = || {
                add_files(folder, &zsh_env(), user, &mut unnoted)
                    .expect("the blocks are written")
                    .done
            };
            let done = add();
            for (name, text) in NAMES.iter().zip(texts(user)) {
                let text = text.expect("the start file is there");
                assert!(block::holds(text.as_bytes()), "{name}: {text:?}");
            }
            undo(folder, &done, user).expect("the blocks are taken out");
            assert_eq!(texts(user), vec![Some(text.to_owned()); NAMES.len()]);

            let done = add();
            for name in NAMES {
                let file = user.join(name);
                let mut changed = fs::read(&file).expect("the start file reads");
                changed.extend_from_slice(format!("later line{end}").as_bytes());
                fs::write(&file, changed).expect("the person adds a line");
            }
            undo(folder, &done, user).expect("the blocks are taken out");
            let parted = if text.is_empty() || text.ends_with('\n') {
                ""
            } else {
                end
            };
            let left = format!("{text}{parted}later line{end}");
            assert_eq!(texts(user), vec![Some(left); NAMES.len()], "after {text:?}");
        }
    }

    #[test]
    fn a_setup_that_ends_at_any_start_file_has_named_what_it_wrote_and_undo_takes_it_back() {
        for text in [None, Some(""), Some("alias ll='ls -l'")] {
            for ends_at in 0..NAMES.len() {
                let home = user_with("setup-path-ends", text);
                let user = home.folder();
                let before = texts(user);
                let mut named = Vec::new();
                let mut note = |done: &PathDone| {
                    let now = texts(user);
                    let at = named.len();
                    assert!(
                        now[..at].iter().all(|text| text
                            .as_ref()
                            .is_some_and(|text| block::holds(text.as_bytes()))),
                        "the files before it are written: {now:?}"
                    );
                    assert_eq!(
                        now[at..],
                        before[at..],
                        "a file is named before it is written"
                    );
                    named.push(done.clone());
                    if at == ends_at {
                        return Err(io::Error::other("the process ends"));
                    }
                    Ok(())
                };
                add_files(Path::new(BIN), &zsh_env(), user, &mut note)
                    .expect_err("the setup ends midway");
                let Some(PathDone::Files { files }) = named.last() else {
                    panic!("the start files are named: {named:?}");
                };
                assert_eq!(
                    files
                        .iter()
                        .map(|file| file.file.clone())
                        .collect::<Vec<_>>(),
                    NAMES[..=ends_at]
                        .iter()
                        .map(|name| user.join(name))
                        .collect::<Vec<_>>()
                );
                undo_files(Path::new(BIN), files, user).expect("undo takes back what was written");
                assert_eq!(texts(user), before, "ended at {ends_at} with {text:?}");
            }
        }
    }

    #[test]
    fn a_start_file_that_fails_leaves_those_before_it_named_and_undo_takes_them_back() {
        // Each start file but the first is one that does not read, and then one that is no text.
        for folder_there in [true, false] {
            for (at, name) in NAMES.iter().enumerate().skip(1) {
                let home = user_with("setup-path-fails", None);
                let user = home.folder();
                let failing = user.join(name);
                if folder_there {
                    let _ = fs::remove_file(&failing);
                    fs::create_dir_all(&failing).expect("a folder of that name");
                } else {
                    fs::write(&failing, [0xff, b'\n']).expect("no text");
                }
                let before = texts(user);
                let mut named = PathDone::NotAsked;
                let mut note = |done: &PathDone| {
                    named = done.clone();
                    Ok(())
                };
                add_files(Path::new(BIN), &zsh_env(), user, &mut note)
                    .expect_err("the start file fails");
                assert_ne!(texts(user), before, "an earlier file is written");
                let PathDone::Files { files } = &named else {
                    panic!("the files written are named: {named:?}");
                };
                assert_eq!(files.len(), at, "those before {name}: {files:?}");
                undo_files(Path::new(BIN), files, user).expect("undo takes back what was written");
                assert_eq!(texts(user), before);
            }
        }
    }

    #[test]
    fn one_start_file_written_among_others_that_hold_the_block_counts_as_written() {
        for name in NAMES {
            let home = user_with("setup-path-mixed", Some("one\n"));
            let user = home.folder();
            let add = || {
                add_files(Path::new(BIN), &zsh_env(), user, &mut unnoted)
                    .expect("the blocks are there")
            };
            assert!(add().wrote);
            assert!(!add().wrote, "each file holds the block");
            fs::write(user.join(name), "one\n").expect("the block of one file is gone");
            let again = add();
            assert!(again.wrote, "{name} is written");
            let PathDone::Files { files } = again.done else {
                panic!("the start files are named: {again:?}");
            };
            assert_eq!(files.len(), NAMES.len(), "and all are named: {files:?}");
            assert!(!add().wrote, "each file holds the block again");
        }
    }

    #[test]
    fn setup_with_another_folder_writes_the_blocks_anew_and_undo_takes_them_out() {
        for (text, end) in BEFORE {
            let home = user_with("setup-path-anew", Some(text));
            let user = home.folder();
            let add = |folder: &str| {
                add_files(Path::new(folder), &zsh_env(), user, &mut unnoted)
                    .expect("the blocks are written")
            };
            let first = add("/opt/one/bin");
            for name in NAMES {
                let file = user.join(name);
                let mut changed = fs::read(&file).expect("the start file reads");
                changed.extend_from_slice(format!("later line{end}").as_bytes());
                fs::write(&file, changed).expect("the person adds a line");
            }
            let second = add("/opt/two/bin");
            assert!(second.wrote, "the blocks are written anew");
            assert_eq!(
                fs::read_to_string(user.join(NAMES[4]))
                    .map(|text| text.matches("/opt/").count())
                    .expect("it reads"),
                1
            );
            for text in texts(user) {
                let text = text.expect("the start file is there");
                assert!(text.contains("/opt/two/bin"), "{text:?}");
                assert!(!text.contains("/opt/one/bin"), "{text:?}");
                assert!(text.ends_with(&format!("later line{end}")), "{text:?}");
            }
            assert!(!add("/opt/two/bin").wrote, "and once");
            let named = |added: &Added| {
                let PathDone::Files { files } = &added.done else {
                    panic!("the start files are named: {added:?}");
                };
                files
                    .iter()
                    .map(|file| file.file.clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(named(&first), named(&second), "the same files are named");
            undo(Path::new("/opt/two/bin"), &second.done, user).expect("the blocks are taken out");
            for left in texts(user) {
                let left = left.expect("the start file is there");
                assert!(!left.contains("hive"), "{left:?}");
                assert!(left.starts_with(text), "{left:?}");
                assert!(left.lines().any(|line| line == "later line"), "{left:?}");
            }
        }
    }

    #[test]
    fn a_file_that_setup_made_goes_with_the_undo_of_either_folder_and_an_empty_one_stays() {
        let (one, two) = (Path::new("/opt/one/bin"), Path::new("/opt/two/bin"));
        for text in [None, Some("")] {
            for one_first in [true, false] {
                let home = user_with("setup-path-made-twice", text);
                let user = home.folder();
                let before = texts(user);
                let add = |folder| {
                    add_files(folder, &zsh_env(), user, &mut unnoted)
                        .expect("the blocks are written")
                        .done
                };
                let mut undos = [(one, add(one)), (two, add(two))];
                if !one_first {
                    undos.reverse();
                }
                for (folder, done) in undos {
                    undo(folder, &done, user).expect("the blocks are taken out");
                    assert_eq!(
                        texts(user),
                        before,
                        "{text:?}, the first first: {one_first}"
                    );
                }
            }
        }
    }

    /// Puts `line` between the marks of each start file, before or after Hive's line.
    fn put_between_the_marks(user: &Path, line: &str, before: bool) {
        for name in NAMES {
            let file = user.join(name);
            let text = fs::read_to_string(&file).expect("the start file reads");
            let changed = if before {
                text.replace(block::OPEN, &format!("{}\n{line}", block::OPEN))
            } else {
                text.replace(block::CLOSE, &format!("{line}\n{}", block::CLOSE))
            };
            assert_ne!(changed, text);
            fs::write(&file, changed).expect("the person adds a line");
        }
    }

    #[test]
    fn a_line_that_the_person_wrote_between_the_marks_stays_at_setup_again_and_at_undo() {
        for (number, before) in [(0, true), (1, false)] {
            for other in [BIN, "/opt/two/bin"] {
                let home = user_with(&format!("setup-path-between-{number}"), Some("one\n"));
                let user = home.folder();
                let add = |folder: &str| {
                    add_files(Path::new(folder), &zsh_env(), user, &mut unnoted)
                        .expect("the blocks are written")
                };
                add(BIN);
                put_between_the_marks(user, "alias gs='git status'", before);
                let changed = texts(user);
                let again = add(other);
                assert_eq!(again.wrote, other != BIN, "setup again with {other}");
                let expected: Vec<_> = changed
                    .iter()
                    .map(|text| text.as_ref().map(|text| text.replace(BIN, other)))
                    .collect();
                assert_eq!(texts(user), expected, "Hive's line alone is written anew");
                let kept = undo(Path::new(other), &again.done, user).expect("Hive's line goes");
                assert_eq!(
                    kept,
                    NAMES.map(|name| user.join(name)),
                    "undo names each file that keeps a line"
                );
                let left = format!(
                    "one\n\n{}\nalias gs='git status'\n{}\n",
                    block::OPEN,
                    block::CLOSE
                );
                assert_eq!(texts(user), vec![Some(left); NAMES.len()]);
                assert_eq!(
                    found_files(Path::new(other), &zsh_env(), user),
                    PathDone::NotAsked,
                    "nothing of Hive's is left"
                );
            }
        }
    }

    #[test]
    fn a_start_file_that_changes_while_the_record_is_written_is_read_again() {
        // Before setup the file is there or not, and meanwhile the person writes it, or removes it.
        for (name, first, meanwhile) in [
            (".bashrc", Some("one\n"), Some("one\ntwo\n")),
            (".bashrc", Some("one\n"), None),
            (".profile", None, Some("two\n")),
            (".profile", Some("one\n"), None),
        ] {
            let home = Home::new("setup-path-meanwhile").expect("a folder of the test");
            let user = home.folder();
            let file = user.join(name);
            if let Some(first) = first {
                fs::write(&file, first).expect("a start file is written");
            }
            let mut changed = false;
            let mut note = |done: &PathDone| {
                let PathDone::Files { files } = done else {
                    panic!("the start files are named: {done:?}");
                };
                if !changed && files.last().is_some_and(|last| last.file == file) {
                    changed = true;
                    match meanwhile {
                        Some(text) => fs::write(&file, text)?,
                        None => fs::remove_file(&file)?,
                    }
                }
                Ok(())
            };
            let env = env_of(Vec::new());
            let added = add_files(Path::new(BIN), &env, user, &mut note).expect("setup goes on");
            assert!(changed);
            let PathDone::Files { files } = &added.done else {
                panic!("the start files are named: {added:?}");
            };
            let done = files.iter().find(|done| done.file == file);
            if meanwhile.is_none() && name == ".bashrc" {
                assert_eq!(done, None, "a file that is gone and not made is not named");
                assert!(!file.exists(), "nor put back");
                continue;
            }
            assert_eq!(done.map(|done| done.made), Some(meanwhile.is_none()));
            assert!(block::holds(
                &fs::read(&file).expect("the start file reads")
            ));
            undo_files(Path::new(BIN), files, user).expect("the blocks are taken out");
            assert_eq!(
                fs::read_to_string(&file).ok().as_deref(),
                meanwhile,
                "what the person wrote meanwhile is there"
            );
        }
    }

    #[test]
    fn a_start_file_that_changes_each_time_is_left_as_it_is() {
        let home = Home::new("setup-path-changing").expect("a folder of the test");
        let user = home.folder();
        let file = user.join(".profile");
        let mut times = 0;
        let mut note = |_: &PathDone| {
            times += 1;
            fs::write(&file, format!("{times}\n"))
        };
        let error = add_files(Path::new(BIN), &env_of(Vec::new()), user, &mut note)
            .expect_err("setup gives up");
        assert!(error.to_string().contains(".profile"), "{error}");
        assert_eq!(times, TRIES);
        assert_eq!(
            fs::read_to_string(&file).expect("it reads"),
            format!("{TRIES}\n")
        );
    }

    #[test]
    fn a_start_file_that_setup_cannot_read_is_named() {
        let home = Home::new("setup-path-unread").expect("a folder of the test");
        let user = home.folder();
        // A folder in the place of the file, which no system reads as one.
        fs::create_dir(user.join(".profile")).expect("the folder is made");
        let error = add_files(
            Path::new(BIN),
            &env_of(Vec::new()),
            user,
            &mut |_: &PathDone| Ok(()),
        )
        .expect_err("setup stops");
        assert!(error.to_string().contains(".profile"), "{error}");
    }

    #[test]
    fn a_start_file_that_setup_cannot_write_is_named() {
        let home = Home::new("setup-path-unwritten").expect("a folder of the test");
        let user = home.folder();
        // A folder in the place of the new file beside it, over which no system writes.
        fs::create_dir(user.join(".profile.hive-new")).expect("the folder is made");
        let error = add_files(
            Path::new(BIN),
            &env_of(Vec::new()),
            user,
            &mut |_: &PathDone| Ok(()),
        )
        .expect_err("setup stops");
        let file = user.join(".profile").display().to_string();
        assert!(error.to_string().contains(&file), "{error}");
        assert!(!user.join(".profile").exists(), "nothing is written");
    }

    #[test]
    fn a_file_that_setup_made_is_removed_only_where_no_byte_of_another_is_in_it() {
        for (above, below) in [("", "\n"), ("\n", ""), ("", " "), ("", "")] {
            let home = Home::new("setup-path-made").expect("a folder of the test");
            let user = home.folder();
            let file = user.join(".profile");
            let done = add_files(Path::new(BIN), &env_of(Vec::new()), user, &mut unnoted)
                .expect("the file is made")
                .done;
            let text = fs::read_to_string(&file).expect("it reads");
            fs::write(&file, format!("{above}{text}{below}")).expect("the person writes");
            undo(Path::new(BIN), &done, user).expect("the block is taken out");
            let left = format!("{above}{below}");
            assert_eq!(
                fs::read_to_string(&file).ok(),
                (!left.is_empty()).then_some(left)
            );
            if above.is_empty() && below.is_empty() {
                fs::write(&file, "").expect("the person makes an empty file");
                undo(Path::new(BIN), &done, user).expect("there is no block");
                assert!(file.exists(), "a file without the block is not setup's");
            }
        }
    }

    #[test]
    fn undo_goes_on_past_a_file_that_it_cannot_read_and_names_it() {
        let spoilt: [fn(&str) -> Vec<u8>; 2] = [
            |text| text.replace(block::CLOSE, "").into_bytes(),
            |text| [text.as_bytes(), b"\xff\n"].concat(),
        ];
        for spoil in spoilt {
            for (at, name) in NAMES.iter().enumerate() {
                let home = user_with("setup-path-goes-on", Some("one\n"));
                let user = home.folder();
                let folder = Path::new(BIN);
                let done = add_files(folder, &zsh_env(), user, &mut unnoted)
                    .expect("the blocks are written")
                    .done;
                let other = NAMES[(at + 1) % NAMES.len()];
                let bytes = [name, &other].map(|name| {
                    let file = user.join(name);
                    let text = fs::read_to_string(&file).expect("the start file reads");
                    let bytes = spoil(&text);
                    fs::write(&file, &bytes).expect("the start file is spoilt");
                    bytes
                });
                let PathDone::Files { files } = found_files(folder, &zsh_env(), user) else {
                    panic!("undo without a record finds the files");
                };
                assert_eq!(files.len(), NAMES.len(), "those that it cannot read too");
                let error = undo(folder, &done, user).expect_err("two files are left");
                let error = error.to_string();
                for named in NAMES {
                    let left = named == *name || named == other;
                    // Each part by itself, so the separators are those of the system.
                    let file = named
                        .split('/')
                        .fold(user.to_path_buf(), |file, part| file.join(part));
                    assert_eq!(
                        error.contains(&format!("{}: ", file.display())),
                        left,
                        "{named}: {error}"
                    );
                    if !left {
                        assert_eq!(fs::read(&file).expect("it reads"), b"one\n", "{named}");
                    }
                }
                assert!(error.contains("run undo again"), "{error}");
                assert!(!error.contains("run setup again"), "{error}");
                for (named, bytes) in [*name, other].iter().zip(bytes) {
                    let file = user.join(named);
                    assert_eq!(fs::read(&file).expect("it reads"), bytes, "{named}");
                    fs::write(&file, b"\xff\n").expect("the person takes the block out");
                }
                undo(folder, &done, user).expect("undo again ends");
            }
        }
    }

    #[test]
    fn a_start_file_that_cannot_be_put_in_place_leaves_nothing_beside_it() {
        let home = Home::new("setup-path-beside").expect("a folder of the test");
        let file = home.folder().join(".bashrc");
        fs::create_dir_all(file.join("kept")).expect("a folder that no file replaces");
        write_start_file(&file, b"text").expect_err("a file replaces no folder");
        assert_eq!(
            fs::read_dir(home.folder()).expect("it lists").count(),
            1,
            "only the folder is there"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_start_file_that_is_a_link_is_written_where_it_leads_and_keeps_its_mode() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let user = Home::new("setup-path-link").expect("a folder of the test");
        let user = user.folder();
        let kept = user.join("dotfiles").join("bashrc");
        fs::create_dir_all(user.join("dotfiles")).expect("the folder of the files is made");
        fs::write(&kept, b"alias ll='ls -l'\n").expect("the file is written");
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o600)).expect("its mode is set");
        symlink(&kept, user.join(".bashrc")).expect("the link is made");
        let folder = user.join(".local").join("bin");
        let env = env_of(vec![("PATH", "".into())]);
        let Added { done, .. } =
            add_files(&folder, &env, user, &mut unnoted).expect("the blocks are written");
        let link = fs::symlink_metadata(user.join(".bashrc")).expect("the link is there");
        assert!(link.file_type().is_symlink(), "the link stays a link");
        assert!(
            block::holds(&fs::read(&kept).expect("the file reads")),
            "the file that the link leads to holds the block"
        );
        let mode = |file: &Path| {
            fs::metadata(file)
                .expect("the file is there")
                .permissions()
                .mode()
                & 0o777
        };
        assert_eq!(mode(&kept), 0o600, "the file keeps its mode");
        undo(&folder, &done, user).expect("the blocks are taken out");
        assert!(
            fs::symlink_metadata(user.join(".bashrc"))
                .expect("the link is there")
                .file_type()
                .is_symlink(),
            "undo leaves the link"
        );
        assert_eq!(fs::read(&kept).expect("it reads"), b"alias ll='ls -l'\n");
        assert_eq!(mode(&kept), 0o600, "and the mode");
    }

    /// A person who keeps the start files in a folder of their own moves the file that setup made
    /// there, and puts a link in its place. Windows lets no user without a right of its own make
    /// a link.
    #[cfg(unix)]
    #[test]
    fn a_file_that_setup_made_and_that_is_a_link_now_is_emptied_where_it_leads() {
        let home = Home::new("setup-path-now-a-link").expect("a folder of the test");
        let user = home.folder();
        let file = user.join(".profile");
        let kept = user.join("dotfiles").join("profile");
        let done = add_files(Path::new(BIN), &env_of(Vec::new()), user, &mut unnoted)
            .expect("the file is made")
            .done;
        fs::create_dir_all(user.join("dotfiles")).expect("the folder of the files is made");
        fs::rename(&file, &kept).expect("the file is moved");
        std::os::unix::fs::symlink(&kept, &file).expect("the link is made");
        undo(Path::new(BIN), &done, user).expect("the block is taken out");
        assert_eq!(fs::read_link(&file).expect("the link stays"), kept);
        assert_eq!(fs::read(&kept).expect("and what it leads to"), b"");
    }

    #[cfg(unix)]
    #[test]
    fn a_start_file_that_is_a_link_leading_nowhere_is_left_as_it_is() {
        use std::os::unix::fs::symlink;
        let user = Home::new("setup-path-nowhere").expect("a folder of the test");
        let user = user.folder();
        let nowhere = user.join("dotfiles").join("profile");
        symlink(&nowhere, user.join(".profile")).expect("the link is made");
        let folder = user.join(".local").join("bin");
        let env = env_of(vec![("PATH", "".into())]);
        assert_eq!(
            add_files(&folder, &env, user, &mut unnoted).expect("setup goes on"),
            Added {
                done: PathDone::Files { files: Vec::new() },
                wrote: false
            },
            "the link is not written, nor recorded"
        );
        assert_eq!(
            fs::read_link(user.join(".profile")).expect("the link is there"),
            nowhere,
            "the link stays as the person made it"
        );
        assert!(!nowhere.exists(), "and nothing is made where it leads");
        assert!(
            write_start_file(&user.join(".profile"), b"text").is_err(),
            "a link that leads nowhere is never put aside for a file"
        );
        assert_eq!(
            fs::read_link(user.join(".profile")).expect("the link is there"),
            nowhere
        );
    }

    /// The folder that the tests of the registry put on the path, which nothing makes.
    #[cfg(windows)]
    const FOLDER: &str = r"C:\Hive-setup-test\bin";

    /// Undoes what the tests of the registry did, in the key of the test.
    #[cfg(windows)]
    fn undo_in(key: &str, done: &PathDone) {
        let PathDone::Registry { before, after } = done else {
            panic!("the folder was added to the value: {done:?}");
        };
        undo_registry(Path::new(FOLDER), key, before.as_deref(), after).expect("undo");
    }

    /// Only Windows keeps the path of the user in a value of the registry.
    #[cfg(windows)]
    #[test]
    fn the_value_is_named_before_it_is_written_and_undo_of_an_unwritten_one_does_nothing() {
        use crate::setup::registry::{Throwaway, user_path};
        let key = Throwaway::new("path-named");
        let mut named = None;
        let mut note = |done: &PathDone| {
            assert_eq!(user_path(key.key()).expect("it reads"), None);
            named = Some(done.clone());
            Err(io::Error::other("the process ends"))
        };
        add_registry(Path::new(FOLDER), key.key(), &mut note).expect_err("the setup ends");
        assert_eq!(user_path(key.key()).expect("it reads"), None);
        let named = named.expect("the value is named");
        undo_in(key.key(), &named);
        assert_eq!(user_path(key.key()).expect("it reads"), None);
        let done = add_registry(Path::new(FOLDER), key.key(), &mut unnoted).expect("it is added");
        assert_eq!(done, named, "what is named is what is written");
        undo_in(key.key(), &named);
        assert_eq!(user_path(key.key()).expect("it reads"), None);
    }

    /// Windows: without a record the entry of setup's own form is setup's where Hive's program stands
    /// in the folder of the default layout, and else it is the person's, as one in another form is.
    #[cfg(windows)]
    #[test]
    fn an_entry_of_setups_own_form_is_setups_without_a_record() {
        use crate::setup::registry::{Text, Throwaway, set_user_path, user_path};
        let key = Throwaway::new("path-own");
        let entry = |ours| own_entry_of(Path::new(FOLDER), key.key(), ours).expect("it reads");
        let own = || entry(true);
        assert_eq!(own(), PathDone::NotAsked);
        let before = Text {
            text: r"C:\one".to_owned(),
            expand: true,
        };
        set_user_path(key.key(), Some(&before)).expect("it is written");
        assert_eq!(own(), PathDone::NotAsked);
        add_registry(Path::new(FOLDER), key.key(), &mut unnoted).expect("it is added");
        let found = own();
        assert!(matches!(found, PathDone::Registry { .. }), "{found:?}");
        assert_eq!(
            entry(false),
            PathDone::WasThere,
            "at a first setup the person put it there"
        );
        undo_in(key.key(), &found);
        assert_eq!(user_path(key.key()).expect("it reads"), Some(before));
        let theirs = Text {
            text: format!(r"C:\one;{FOLDER}\"),
            expand: true,
        };
        set_user_path(key.key(), Some(&theirs)).expect("it is written");
        assert_eq!(own(), PathDone::WasThere, "another form of the entry");
    }

    /// Windows: the value of the registry is read, and never the `Path` of the terminal.
    #[cfg(windows)]
    #[test]
    fn the_value_names_each_folder_that_setup_put_there_last_in_any_order_of_undo() {
        use crate::setup::registry::{Text, Throwaway, set_user_path, user_path};
        let other = Path::new(r"C:\Hive-setup-test-two\bin");
        for undone in [true, false] {
            let key = Throwaway::new("path-order");
            let found = Text {
                text: r"C:\one".to_owned(),
                expand: true,
            };
            set_user_path(key.key(), Some(&found)).expect("a value is written");
            let add = |folder| add_registry(folder, key.key(), &mut unnoted).expect("it is added");
            let undo = |folder, done: &PathDone| {
                if let PathDone::Registry { before, after } = done {
                    undo_registry(folder, key.key(), before.as_deref(), after).expect("undo");
                }
            };
            let first = add(Path::new(FOLDER));
            let second = add(other);
            if undone {
                undo(other, &second);
            }
            assert_eq!(add(Path::new(FOLDER)), PathDone::WasThere);
            let text = user_path(key.key())
                .expect("it reads")
                .expect("a value")
                .text;
            assert!(text.split(';').any(|entry| entry == FOLDER), "{text}");
            undo(Path::new(FOLDER), &first);
            assert!(matches!(add(Path::new(FOLDER)), PathDone::Registry { .. }));
            undo(Path::new(FOLDER), &first);
            undo(other, &second);
            assert_eq!(user_path(key.key()).expect("it reads"), Some(found));
        }
    }

    /// Windows: another program writes the value while setup writes its record.
    #[cfg(windows)]
    #[test]
    fn a_value_that_changes_while_the_record_is_written_is_read_again() {
        use crate::setup::registry::{Text, Throwaway, set_user_path, user_path};
        let key = Throwaway::new("path-meanwhile");
        let value = |text: String| Text { text, expand: true };
        let mut times = 0;
        let mut note = |_: &PathDone| {
            times += 1;
            if times == 1 {
                set_user_path(key.key(), Some(&value(r"C:\other".to_owned())))?;
            }
            Ok(())
        };
        let done = add_registry(Path::new(FOLDER), key.key(), &mut note).expect("it is added");
        assert_eq!(times, 2, "the value is named again");
        assert_eq!(
            user_path(key.key()).expect("it reads"),
            Some(value(format!(r"C:\other;{FOLDER}")))
        );
        undo_in(key.key(), &done);
        let other = Some(value(r"C:\other".to_owned()));
        assert_eq!(user_path(key.key()).expect("it reads"), other);
        let mut times = 0;
        let mut note = |_: &PathDone| {
            times += 1;
            set_user_path(key.key(), Some(&value(format!(r"C:\{times}"))))
        };
        add_registry(Path::new(FOLDER), key.key(), &mut note).expect_err("setup gives up");
        assert_eq!(
            user_path(key.key()).expect("it reads"),
            Some(value(format!(r"C:\{TRIES}")))
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_missing_path_value_is_made_to_expand_and_undo_removes_it() {
        use crate::setup::registry::{Text, Throwaway, user_path};
        let key = Throwaway::new("path-missing");
        let folder = Path::new(FOLDER);
        let done = add_registry(folder, key.key(), &mut unnoted).expect("the folder is added");
        assert_eq!(
            done,
            PathDone::Registry {
                before: None,
                after: FOLDER.to_owned()
            }
        );
        assert_eq!(
            user_path(key.key()).expect("it reads"),
            Some(Text {
                text: FOLDER.to_owned(),
                expand: true
            }),
            "a missing value is made REG_EXPAND_SZ, as Windows makes the user's Path"
        );
        assert_eq!(
            add_registry(folder, key.key(), &mut unnoted).expect("setup again"),
            PathDone::WasThere
        );
        assert_eq!(
            found_registry(folder, key.key()).expect("it reads"),
            done,
            "a home without a record finds the entry"
        );
        undo_in(key.key(), &done);
        assert_eq!(
            user_path(key.key()).expect("it reads"),
            None,
            "the value that setup made goes"
        );
        assert_eq!(
            found_registry(folder, key.key()).expect("it reads"),
            PathDone::NotAsked
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_plain_path_value_keeps_its_type_and_undo_puts_it_back() {
        use crate::setup::registry::{Text, Throwaway, set_user_path, user_path};
        let key = Throwaway::new("path-plain");
        let found = Text {
            text: r"C:\one;C:\two".to_owned(),
            expand: false,
        };
        set_user_path(key.key(), Some(&found)).expect("a value is written");
        let done =
            add_registry(Path::new(FOLDER), key.key(), &mut unnoted).expect("the folder is added");
        assert_eq!(
            user_path(key.key()).expect("it reads"),
            Some(Text {
                text: format!(r"C:\one;C:\two;{FOLDER}"),
                expand: false
            }),
            "the folder goes at the end, and the value stays REG_SZ"
        );
        undo_in(key.key(), &done);
        assert_eq!(user_path(key.key()).expect("it reads"), Some(found));
    }

    #[cfg(windows)]
    #[test]
    fn undo_after_a_change_of_the_value_takes_out_only_setups_entry() {
        use crate::setup::registry::{Text, Throwaway, set_user_path, user_path};
        let key = Throwaway::new("path-changed");
        let found = Text {
            text: r"%SystemRoot%\one".to_owned(),
            expand: true,
        };
        set_user_path(key.key(), Some(&found)).expect("a value is written");
        let done =
            add_registry(Path::new(FOLDER), key.key(), &mut unnoted).expect("the folder is added");
        set_user_path(
            key.key(),
            Some(&Text {
                text: format!(r"%SystemRoot%\one;{FOLDER};C:\other"),
                expand: true,
            }),
        )
        .expect("the person changes the value");
        undo_in(key.key(), &done);
        let left = Text {
            text: r"%SystemRoot%\one;C:\other".to_owned(),
            expand: true,
        };
        assert_eq!(
            user_path(key.key()).expect("it reads"),
            Some(left.clone()),
            "only setup's entry goes, and the person's change and the type stay"
        );
        undo_in(key.key(), &done);
        assert_eq!(
            user_path(key.key()).expect("it reads"),
            Some(left),
            "a value without the entry is left as it is"
        );
    }
}
