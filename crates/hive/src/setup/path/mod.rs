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
//! Where the folder is on the path already, nothing is written and the record says so: on Windows
//! where an entry of the registry's value names it, and on macOS and Linux where the `PATH` that
//! setup runs with holds it, as a start file of the system or of the person put it there. Setup run
//! again from the shell that ran it first finds a `PATH` without the folder and the block in each
//! start file: it writes nothing then, says so, and the record names the files all the same
//! ([`Added`]).
//!
//! Undo writes the value as it was where it is still as setup left it, and otherwise takes out
//! exactly setup's entry or block and leaves every other change. A start file that setup made and
//! that holds nothing else is removed. Undo without a record takes out what it finds: the block of
//! each start file, and the entry of the folder in the value ([`found`]).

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

/// Whether `folder` is on the path `path`, as the system compares folders.
pub fn on_path(path: Option<&OsString>, folder: &Path) -> bool {
    path.is_some_and(|path| std::env::split_paths(path).any(|entry| entry == folder))
}

/// Puts `folder` on the user's path, as the module doc says, and says what it did. `env` reads a
/// variable of the environment, and `user` is the user's folder.
pub fn add(
    folder: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
) -> io::Result<Added> {
    #[cfg(windows)]
    {
        let _ = (env, user);
        let done = add_registry(folder, super::registry::ENVIRONMENT)?;
        let wrote = matches!(done, PathDone::Registry { .. });
        Ok(Added { done, wrote })
    }
    #[cfg(not(windows))]
    {
        add_files(folder, env, user)
    }
}

/// Takes back what [`add`] did.
pub fn undo(folder: &Path, done: &PathDone) -> io::Result<()> {
    match done {
        PathDone::NotAsked | PathDone::WasThere => Ok(()),
        PathDone::Files { files } => undo_files(files),
        #[cfg(windows)]
        PathDone::Registry { before, after } => undo_registry(
            folder,
            super::registry::ENVIRONMENT,
            before.as_deref(),
            after,
        ),
        #[cfg(not(windows))]
        PathDone::Registry { .. } => {
            let _ = folder;
            Ok(())
        }
    }
}

/// What a home without a record finds of setup's part on the path: the start files that hold the
/// block, or the value whose entry names the folder, with that value without the entry as the
/// value before.
pub fn found(
    folder: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
) -> io::Result<PathDone> {
    #[cfg(windows)]
    {
        let _ = (env, user);
        found_registry(folder, super::registry::ENVIRONMENT)
    }
    #[cfg(not(windows))]
    {
        let _ = folder;
        Ok(found_files(env, user))
    }
}

/// [`found`] on Windows, in the value `Path` of the key `key` of the user's registry.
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

/// [`found`] on macOS and Linux: the start files that hold the block. Hive's own file of fish
/// counts as one that setup made.
pub fn found_files(env: &dyn Fn(&str) -> Option<OsString>, user: &Path) -> PathDone {
    let files: Vec<FileDone> = start_files(env, user, &|path| path.exists())
        .into_iter()
        .filter(|start| fs::read(&start.file).is_ok_and(|text| block::holds(&text)))
        .map(|start| FileDone {
            made: start.shell == Shell::Fish,
            file: start.file,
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

/// [`add`] on macOS and Linux: the block in each start file, where `PATH` does not hold the folder.
/// A start file that holds the block already counts as done, and is not written.
pub fn add_files(
    folder: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    user: &Path,
) -> io::Result<Added> {
    if on_path(env("PATH").as_ref(), folder) {
        return Ok(Added {
            done: PathDone::WasThere,
            wrote: false,
        });
    }
    let folder_text = text_of(folder)?;
    let user_text = text_of(user)?;
    let mut done = Vec::new();
    let mut wrote = false;
    for start in start_files(env, user, &|path| path.exists()) {
        let (before, made) = match fs::read(&start.file) {
            Ok(text) => (text, false),
            // A link that leads nowhere is the person's, and is left as it is.
            Err(error) if error.kind() == io::ErrorKind::NotFound && is_link(&start.file) => {
                continue;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound && start.make => {
                (Vec::new(), true)
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let form = if start.shell == Shell::Fish {
            block::Form::Fish
        } else {
            block::Form::Posix
        };
        let after = block::add(&before, folder_text, user_text, form)
            .map_err(|why| said(&start.file, &why))?;
        if after != before || made {
            write_start_file(&start.file, &after)?;
            wrote = true;
        }
        // Hive's own file of fish is setup's to remove, as [`found_files`] counts it, also where an
        // earlier setup made it.
        done.push(FileDone {
            made: made || start.shell == Shell::Fish,
            file: start.file,
        });
    }
    Ok(Added {
        done: PathDone::Files { files: done },
        wrote,
    })
}

/// Takes the block out of each file, and removes a file that setup made and that holds nothing
/// else then. A file that is gone is passed over.
pub fn undo_files(files: &[FileDone]) -> io::Result<()> {
    for done in files {
        let before = match fs::read(&done.file) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let after = block::remove(&before).map_err(|why| said(&done.file, &why))?;
        if done.made && after.iter().all(u8::is_ascii_whitespace) {
            fs::remove_file(&done.file)?;
        } else if after != before {
            write_start_file(&done.file, &after)?;
        }
    }
    Ok(())
}

/// An error of the block, with the file.
fn said(file: &Path, why: &block::BlockError) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {why}", file.display()),
    )
}

/// Whether `file` is a symbolic link, whether or not it leads to a file.
fn is_link(file: &Path) -> bool {
    fs::symlink_metadata(file).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// Writes a start file whole: beside the file that a link leads to, with its mode, and moved onto
/// it, so a shell never reads half of it and the link stays. A link that leads nowhere is never
/// put aside for a file of setup's.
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
    fs::write(&beside, text)?;
    if let Ok(metadata) = fs::metadata(&target) {
        fs::set_permissions(&beside, metadata.permissions())?;
    }
    fs::rename(&beside, &target)
}

/// [`add`] on Windows: the folder at the end of the value `Path` of the key `key` of the user's
/// registry, which is `HKCU\Environment` but in a test.
#[cfg(windows)]
fn add_registry(folder: &Path, key: &str) -> io::Result<PathDone> {
    use super::registry::{self, Text};
    let value = registry::user_path(key)?;
    let folder = text_of(folder)?;
    let before = value.as_ref().map(|value| value.text.clone());
    let Some(after) = list::add(before.as_deref(), folder, &registry::expand) else {
        return Ok(PathDone::WasThere);
    };
    // A value that is missing is made of the type that Windows gives the user's Path.
    let expand = value.as_ref().is_none_or(|value| value.expand);
    registry::set_user_path(
        key,
        Some(&Text {
            text: after.clone(),
            expand,
        }),
    )?;
    Ok(PathDone::Registry { before, after })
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
    fn the_folder_on_path_is_left_as_it_is() {
        let folder = full(&["home", "someone", ".local", "bin"]);
        let path =
            std::env::join_paths([full(&["usr", "bin"]), folder.clone()]).expect("a path joins");
        assert!(on_path(Some(&path), &folder));
        assert!(!on_path(None, &folder));
        let user = Home::new("setup-path-there").expect("a folder of the test");
        let env = env_of(vec![("PATH", path)]);
        assert_eq!(
            add_files(&folder, &env, user.folder()).expect("nothing is written"),
            Added {
                done: PathDone::WasThere,
                wrote: false
            }
        );
        assert_eq!(
            fs::read_dir(user.folder()).expect("it lists").count(),
            0,
            "no start file is written"
        );
    }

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
        let Added { done, wrote } = add_files(&folder, &env, user).expect("the blocks are written");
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
        let again = add_files(&folder, &env, user).expect("setup again");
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
            found_files(&env, user),
            PathDone::Files {
                files: files
                    .iter()
                    .map(|file| FileDone {
                        file: file.file.clone(),
                        made: file.file.ends_with(FISH_FILE)
                    })
                    .collect()
            },
            "a home without a record finds the blocks"
        );
        undo(&folder, &done).expect("the blocks are taken out");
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
        undo(&folder, &done).expect("undo again finds nothing to take out");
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
        let Added { done, .. } = add_files(&folder, &env, user).expect("the blocks are written");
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
        undo(&folder, &done).expect("the blocks are taken out");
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
            add_files(&folder, &env, user).expect("setup goes on"),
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

    #[cfg(windows)]
    #[test]
    fn a_missing_path_value_is_made_to_expand_and_undo_removes_it() {
        use crate::setup::registry::{Text, Throwaway, user_path};
        let key = Throwaway::new("path-missing");
        let folder = Path::new(FOLDER);
        let done = add_registry(folder, key.key()).expect("the folder is added");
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
            add_registry(folder, key.key()).expect("setup again"),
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
        let done = add_registry(Path::new(FOLDER), key.key()).expect("the folder is added");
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
        let done = add_registry(Path::new(FOLDER), key.key()).expect("the folder is added");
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
