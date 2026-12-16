//! `hive setup claude`: installs the hook and the status line of Hive in profiles of Claude Code,
//! and `--undo` takes them out again.
//!
//! ```text
//! hive setup claude [--config-dir <folder>]... [--dry-run] [--undo] [--http]
//! ```
//!
//! A profile is a folder of Claude Code's own configuration. Each `--config-dir` names one. With
//! none, the profile is the folder that `CLAUDE_CONFIG_DIR` names, or `.claude` in the user's home
//! folder where it is not set. The command never looks for profiles: it works on the folders that
//! it is given, or on that one. A folder that is not there is no profile, and is left.
//!
//! **What it writes** is [`hive_claude::setup`]'s: one group of the hook at each point that the
//! adapter reads, which runs this binary in the form with no shell, and Hive's status line, which
//! names the profile by its key ([`profile_key`]). The binary is the one that runs the command, and
//! the hooks and the status line name it by its absolute path, so a harness started with another
//! `PATH`, from a desktop or an editor, runs the same binary. Where the home that the command runs
//! in is not the default home, the hooks and the status line name it as well ([`named_home`]), so
//! a harness started without the `HIVE_HOME` of setup still reaches the home of the record. Where
//! setup replaces the person's own status line command, it prints that command.
//!
//! **What it opens.** In a profile it opens the one file `settings.json`, to read it and to write
//! it, and a file of its own beside it, `settings.json.hive-new`, which it renames over
//! `settings.json` so that the harness never reads half a file. Where `settings.json` is a link, it
//! writes the file that the link names, beside that file, and the link stays. It lists no folder
//! and opens no other file of the profile: not `.credentials.json`, not `.claude.json`, and nothing
//! else that lies beside the settings. It resolves the folder of the profile through its links,
//! which opens the folder and lists nothing. Every other file that it writes is in Hive's home,
//! under `setup/claude/<key>/`: the record that undo reads ([`record`]). All of it goes through
//! [`Files`], which a test replaces with one that writes down each path opened.
//!
//! **A file that changes meanwhile.** Setup and undo read the settings file again before they
//! rename their file over it, and leave it where it is no longer what they read: the harness or the
//! person wrote it in between. The command says so, and a second run reads the file anew.
//!
//! **The dry run** writes nothing, the record included: it prints, for each profile, the path of
//! the settings file and a unified diff of the file before and after.
//!
//! **Undo** reads the record of each profile, writes the file that
//! [`hive_claude::setup::undo`] gives, and removes the record. Where undo finds Hive's entries
//! changed, it changes nothing and says which profile and why, with the code 1. Where the home holds
//! no record of the profile, as after the home was removed or under another home, undo takes out
//! Hive's hooks as [`hive_claude::setup::undo_unrecorded`] finds them, and leaves Hive's status line
//! where it stands: the person's command was in the record alone. It says so, and what the person
//! can do, with the code 1.
//!
//! **The form `http`** (`--http`) is refused until the daemon gives a key that admits the path of
//! the hooks alone, which the daemon of block B14 does not give yet.
//!
//! **macOS.** A binary that the system holds in quarantine fails each hook that the harness runs.
//! Setup says so where the attribute `com.apple.quarantine` is set on the binary, and still writes.
//!
//! **The table of the commands.** `hive setup` is a group of the table (`crate::cli::COMMANDS`),
//! [`COMMAND`], and `hive setup claude` is its one command, which reads its own words here. The
//! group is this block's constant, as its row in the architecture is: the block that adds the setup
//! of a second harness moves the group to `setup/mod.rs`, in its own change.

pub mod files;
pub mod record;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hive_claude::setup::{self as entries, Entries, Form, SetupError, Shell};
use hive_core::id::{NodeId, ProfileKey};
use hive_core::place::{Folder, Spelling, System};

use crate::cli::words::{Command, Kind, Run, Streams, Value, Word};

pub use self::files::{Files, OsFiles};
pub use self::record::{chained, record_folder};

/// What the words of the command ask for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Options {
    /// The profiles, as given, or the one of the environment.
    pub profiles: Vec<PathBuf>,
    /// Print what would change, and write nothing.
    pub dry_run: bool,
    /// Take Hive's entries out.
    pub undo: bool,
    /// How the hook reaches the daemon.
    pub form: Form,
}

/// Reads the words after `setup claude`. `env` reads a variable of the environment, and `user`
/// is the user's home folder.
pub fn options(
    words: &[&str],
    env: &dyn Fn(&str) -> Option<OsString>,
    user: Option<&Path>,
) -> Result<Options, String> {
    let mut options = Options {
        profiles: Vec::new(),
        dry_run: false,
        undo: false,
        form: Form::Command,
    };
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match *word {
            "--config-dir" => match words.next() {
                Some(folder) => options.profiles.push(PathBuf::from(folder)),
                None => return Err("--config-dir names no folder".into()),
            },
            "--dry-run" => options.dry_run = true,
            "--undo" => options.undo = true,
            // The address is the daemon's, from its file of the API, when the entries are written.
            "--http" => options.form = Form::Http { url: String::new() },
            other => return Err(format!("unknown word: {other}")),
        }
    }
    if options.profiles.is_empty() {
        let folder = env("CLAUDE_CONFIG_DIR")
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from)
            .or_else(|| user.map(|user| user.join(".claude")))
            .ok_or("no profile: name one with --config-dir")?;
        options.profiles.push(folder);
    }
    Ok(options)
}

/// The settings file of a profile: the one file of it that setup opens.
pub fn settings(profile: &Path) -> PathBuf {
    profile.join("settings.json")
}

/// The key of a profile on the node `node`: [`entries::profile_key`] of the folder of the profile
/// as the file system resolves it through its links, spelled by the rules of the system of this
/// node ([`Spelling`]), as the ingest of the daemon spells a folder that it resolved. Two spellings
/// of one folder, and a folder reached through a link, give one key. `None` where the folder is no
/// folder.
pub fn profile_key(files: &dyn Files, node: NodeId, profile: &Path) -> Option<ProfileKey> {
    let resolved = files.resolve(profile)?;
    let folder = Folder::new(resolved.to_str()?).ok()?;
    let spelled = Spelling::of(System::here(), &folder).folder().ok()?;
    Some(entries::profile_key(node, &spelled))
}

/// The shell in which the harness will run the status line on this node: a POSIX shell off
/// Windows; on Windows Git Bash where the harness finds it, by `CLAUDE_CODE_GIT_BASH_PATH`, by
/// `git.exe` on the `PATH`, or where Git for Windows installs itself, and PowerShell otherwise. It
/// matters only where the status line names a path that is not plain, the binary's or the home's,
/// which is quoted for that shell ([`entries::status_line_command`]).
pub fn shell(files: &dyn Files, env: &dyn Fn(&str) -> Option<OsString>, system: System) -> Shell {
    if system != System::Windows {
        return Shell::Posix;
    }
    let named =
        env("CLAUDE_CODE_GIT_BASH_PATH").is_some_and(|path| files.is_file(Path::new(&path)));
    let on_path = env("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| files.is_file(&folder.join("git.exe")))
    });
    let installed = ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"]
        .iter()
        .filter_map(|name| env(name))
        .any(|root| {
            let root = PathBuf::from(root);
            files.is_file(&root.join("Git").join("bin").join("bash.exe"))
                || files.is_file(
                    &root
                        .join("Programs")
                        .join("Git")
                        .join("bin")
                        .join("bash.exe"),
                )
        });
    if named || on_path || installed {
        Shell::Posix
    } else {
        Shell::PowerShell
    }
}

/// The home that the hooks and the status line name ([`Entries::home`]): `None` where `home` is
/// the default home of the user's home folder `user` (`crate::daemon::home::home`), which the
/// hook finds by itself, and the home otherwise. Where there is no user's home folder, every home
/// is named.
pub fn named_home<'h>(home: &'h Path, user: Option<&Path>) -> Option<&'h Path> {
    let default = crate::daemon::home::home(None, user.map(Path::to_owned));
    (default.as_deref() != Some(home)).then_some(home)
}

/// The node of a home, from the file of its ids that the daemon keeps
/// ([`crate::daemon::ids`]), or `None` where the daemon has not started in it yet. A file that
/// does not read is the error that the daemon's own reader gives, which names it.
pub fn home_node(home: &Path) -> io::Result<Option<NodeId>> {
    Ok(crate::daemon::ids::read_ids(home)?.map(|ids| ids.node))
}

/// What the command runs with: the home, the files, the environment, and the binary that the
/// hooks are to run.
pub struct Context<'a> {
    /// Hive's home, where the records lie, as an absolute path.
    pub home: &'a Path,
    /// The files.
    pub files: &'a dyn Files,
    /// A variable of the environment.
    pub env: &'a dyn Fn(&str) -> Option<OsString>,
    /// The user's home folder.
    pub user: Option<&'a Path>,
    /// The binary that the hooks and the status line run, as an absolute path.
    pub binary: &'a Path,
    /// The node of the home, where the daemon has started in it.
    pub node: Option<NodeId>,
    /// The system of this node.
    pub system: System,
}

/// `hive setup` in the table of the commands (`crate::cli::COMMANDS`): a group, whose one command
/// is `hive setup claude`, which reads its own words ([`main`]).
pub const COMMAND: Command = Command {
    name: "setup",
    phase: 1,
    block: "B12",
    kind: Kind::Local,
    about: "Sets a harness up to report to Hive.",
    words: &[],
    clashes: &[],
    subcommands: &[CLAUDE],
    run: Run::Group,
};

/// `hive setup claude`, which reads its own words ([`main`]): its line passes them on.
const CLAUDE: Command = Command {
    name: "claude",
    phase: 1,
    block: "B12",
    kind: Kind::Local,
    about: "Sets profiles of Claude Code up to report to Hive.",
    words: &[
        Word {
            name: "--config-dir",
            value: Value::Path,
            many: true,
            required: false,
            about: "A profile; else CLAUDE_CONFIG_DIR, or .claude in the user's home folder.",
        },
        Word {
            name: "--dry-run",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Prints the diff of each settings file, and writes nothing.",
        },
        Word {
            name: "--undo",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Takes out again what setup wrote into each profile.",
        },
        Word {
            name: "--http",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Writes entries of the form http, which setup refuses for now.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Passed(passed),
};

/// `hive setup claude` with the words after `claude`.
fn passed(home: &Path, words: &[&str], streams: &mut Streams<'_>) -> ExitCode {
    main(words, home, streams.output, streams.errors)
}

/// Runs the command of the binary: the files of the system, its environment, and this binary.
pub fn main(
    words: &[&str],
    home: &Path,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let binary = match std::env::current_exe() {
        Ok(binary) => plain_path(binary),
        Err(error) => {
            let _ = writeln!(
                errors,
                "hive setup claude: the binary does not say where it lies: {error}"
            );
            return ExitCode::FAILURE;
        }
    };
    let node = match home_node(home) {
        Ok(node) => node,
        Err(error) => {
            let _ = writeln!(errors, "hive setup claude: {error}");
            return ExitCode::FAILURE;
        }
    };
    if cfg!(target_os = "macos") && quarantined(&binary) {
        let _ = writeln!(
            errors,
            "hive setup claude: {} is in quarantine, and macOS refuses to start it for each hook: take it out of quarantine, or install a signed release",
            binary.display()
        );
    }
    let user = std::env::home_dir();
    // The hooks run in the folder of each session, so a home that the environment names relative
    // to this folder is named by its absolute path.
    let home = std::path::absolute(home).unwrap_or_else(|_| home.to_owned());
    run(
        words,
        &Context {
            home: &home,
            files: &OsFiles,
            env: &|name| std::env::var_os(name),
            user: user.as_deref(),
            binary: &binary,
            node,
            system: System::here(),
        },
        output,
        errors,
    )
}

/// A path that the system gave, without the prefix `\\?\` that Windows may give it.
fn plain_path(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

/// Whether macOS holds a file in quarantine, by its attribute `com.apple.quarantine`.
fn quarantined(binary: &Path) -> bool {
    std::process::Command::new("xattr")
        .arg("-p")
        .arg("com.apple.quarantine")
        .arg(binary)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Runs the command on the profiles that the words name. It ends with the code 2 where the words
/// do not read, 1 where a profile was left, and 0 where every profile was done.
pub fn run(
    words: &[&str],
    cx: &Context<'_>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let options = match options(words, cx.env, cx.user) {
        Ok(options) => options,
        Err(why) => {
            let _ = writeln!(
                errors,
                "hive setup claude: {why}\nusage: hive setup claude [--config-dir <folder>]... [--dry-run] [--undo]"
            );
            return ExitCode::from(2);
        }
    };
    if matches!(options.form, Form::Http { .. }) {
        let _ = writeln!(
            errors,
            "hive setup claude: the form http needs a key of the daemon that admits the hooks alone, which the daemon does not give yet: leave out --http"
        );
        return ExitCode::from(2);
    }
    let Some(node) = cx.node else {
        let _ = writeln!(
            errors,
            "hive setup claude: the home {} has no node yet: start the daemon once (hive daemon)",
            cx.home.display()
        );
        return ExitCode::FAILURE;
    };
    let Some(binary) = cx.binary.to_str() else {
        let _ = writeln!(
            errors,
            "hive setup claude: the path of the binary is not Unicode text: {}",
            cx.binary.display()
        );
        return ExitCode::FAILURE;
    };
    let home = match named_home(cx.home, cx.user).map(Path::to_str) {
        None => None,
        Some(Some(home)) => Some(home),
        Some(None) => {
            let _ = writeln!(
                errors,
                "hive setup claude: the path of the home is not Unicode text: {}",
                cx.home.display()
            );
            return ExitCode::FAILURE;
        }
    };
    let shell = shell(cx.files, cx.env, cx.system);
    let mut left = false;
    for profile in &options.profiles {
        let file = settings(profile);
        let done = match profile_key(cx.files, node, profile) {
            None => Err(format!("{} is no folder of a profile", profile.display())),
            Some(key) => {
                let entries = Entries {
                    binary: binary.to_owned(),
                    status_line: entries::status_line_command(binary, &key, home, cx.system, shell),
                    home: home.map(str::to_owned),
                    form: options.form.clone(),
                };
                let folder = record_folder(cx.home, &key);
                if options.undo {
                    undo(cx.files, &file, &folder, cx.home, options.dry_run, output)
                } else {
                    set_up(
                        cx.files,
                        &file,
                        &folder,
                        &entries,
                        &key,
                        options.dry_run,
                        output,
                    )
                }
            }
        };
        if let Err(why) = done {
            let _ = writeln!(errors, "hive setup claude: {}: {why}", file.display());
            left = true;
        }
    }
    if left {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Sets up one profile: the record first, then the settings file.
fn set_up(
    files: &dyn Files,
    file: &Path,
    folder: &Path,
    entries: &Entries,
    key: &ProfileKey,
    dry_run: bool,
    output: &mut dyn Write,
) -> Result<(), String> {
    let before = files.read(file).map_err(|error| error.to_string())?;
    let planned =
        entries::plan(before.as_deref(), entries).map_err(|why: SetupError| why.to_string())?;
    if dry_run {
        let _ = write!(
            output,
            "{}",
            entries::diff(
                &file.display().to_string(),
                before.as_deref().unwrap_or_default(),
                &planned.after
            )
        );
        return Ok(());
    }
    record::write(files, folder, &planned.record).map_err(|why| {
        format!(
            "the record of setup in {} is not written: {why}",
            folder.display()
        )
    })?;
    if let Err(why) = files::write_whole(files, file, &planned.after, Some(before.as_deref())) {
        let _ = record::remove(files, folder);
        return Err(why.to_string());
    }
    let _ = writeln!(
        output,
        "{}: Hive's hook and status line are set up, for the profile {}",
        file.display(),
        key.as_str()
    );
    if let Some(command) = entries::chained_command(&planned.record) {
        let _ = writeln!(
            output,
            "{}: your own status line command was {command}\nHive's status line runs it and prints what it prints, and undo puts it back; keep it, should the home of Hive go",
            file.display()
        );
    }
    Ok(())
}

/// Undoes setup of one profile: the settings file first, then the record. Without a record, as
/// [`unrecorded`] does.
fn undo(
    files: &dyn Files,
    file: &Path,
    folder: &Path,
    home: &Path,
    dry_run: bool,
    output: &mut dyn Write,
) -> Result<(), String> {
    let Some(record) = record::read(files, folder).map_err(|error| error.to_string())? else {
        return unrecorded(files, file, home, dry_run, output);
    };
    let now = files.read(file).map_err(|error| error.to_string())?;
    let Some(now) = now else {
        if record.before.is_some() {
            return Err("the settings file is gone, and undo writes no file in its place".into());
        }
        if !dry_run {
            record::remove(files, folder).map_err(|error| error.to_string())?;
        }
        return Ok(());
    };
    let undone = entries::undo(&now, &record).map_err(|why| why.to_string())?;
    if dry_run {
        let _ = write!(
            output,
            "{}",
            entries::diff(
                &file.display().to_string(),
                &now,
                undone.as_deref().unwrap_or_default()
            )
        );
        return Ok(());
    }
    match &undone {
        Some(bytes) => files::write_whole(files, file, bytes, Some(Some(&now)))
            .map_err(|why| why.to_string())?,
        None => {
            // There was no file before setup, and the file is as setup left it.
            if files
                .read(file)
                .map_err(|error| error.to_string())?
                .as_deref()
                != Some(&now[..])
            {
                return Err(files::NotWritten::Changed.to_string());
            }
            files.remove(file).map_err(|error| error.to_string())?;
        }
    }
    record::remove(files, folder).map_err(|error| error.to_string())?;
    let _ = writeln!(
        output,
        "{}: Hive's hook and status line are taken out",
        file.display()
    );
    Ok(())
}

/// Undoes setup of one profile of which the home holds no record (the module doc, Undo): Hive's
/// hooks go, and Hive's status line stays, which the command says with what the person can do.
fn unrecorded(
    files: &dyn Files,
    file: &Path,
    home: &Path,
    dry_run: bool,
    output: &mut dyn Write,
) -> Result<(), String> {
    let none = || {
        format!(
            "setup kept no record of this profile in the home {}, and the file holds none of Hive's entries, so there is nothing to undo",
            home.display()
        )
    };
    let now = files
        .read(file)
        .map_err(|error| error.to_string())?
        .ok_or_else(none)?;
    let undone = entries::undo_unrecorded(&now).map_err(|why| match why {
        SetupError::NotFound => none(),
        why => why.to_string(),
    })?;
    if let Some(after) = &undone.after {
        if dry_run {
            let _ = write!(
                output,
                "{}",
                entries::diff(&file.display().to_string(), &now, after)
            );
        } else {
            files::write_whole(files, file, after, Some(Some(&now)))
                .map_err(|why| why.to_string())?;
            let _ = writeln!(
                output,
                "{}: Hive's hooks are taken out; setup kept no record of this profile in the home {}",
                file.display(),
                home.display()
            );
        }
    }
    match undone.status_line {
        Some(command) => Err(format!(
            "the status line is still Hive's, {command}, and undo cannot put yours back: your own command was in the record of setup, which the home {} does not hold. Write your own command into statusLine, or take statusLine out; or undo under the home that setup ran under, which the status line names after --home where it was not the default, and which then puts yours back",
            home.display()
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
