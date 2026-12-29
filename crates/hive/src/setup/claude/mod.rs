//! `hive setup claude`: installs the hook and the status line of Hive in profiles of Claude Code,
//! and `--undo` takes them out again.
//!
//! ```text
//! hive setup claude [--config-dir <folder>]... [--dry-run] [--undo] [--http]
//! hive setup claude [--http] --turn-key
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
//! writes the file that the link names, beside that file, and the link stays. It holds a lock while
//! it writes (One at a time), on Windows a file `settings.json.hive-lock` beside the settings,
//! which goes with the lock. It lists no folder and opens no other file of the profile: not
//! `.credentials.json`, not `.claude.json`, and nothing else that lies beside the settings. It
//! resolves the folder of the profile through its links, which opens the folder and lists nothing.
//! Every other file that it writes is in Hive's home, under `setup/claude/<key>/`: the record that
//! undo reads ([`record`]), whose folder it lists in the form `http` alone. All of it goes through
//! [`Files`], which a test replaces with one that writes down each path opened.
//!
//! **One at a time.** Setup, undo and a turn of the key hold a lock over the settings file of a
//! profile from their first look at it to their last write ([`Files::hold`]). Two of them write one
//! record, and the one that failed would else take back the record of the other, with the only copy
//! of the person's status line. The second one waits ten seconds at most, then reads everything
//! anew, and else changes nothing and says so. A turn of the key takes the locks of all its profiles
//! before it asks the daemon for the new key, so that none is left with the old one. `hive setup` holds no such lock while it runs this
//! command. Where the folder takes no lock, as on some networks, the command goes on and says that
//! nothing keeps a second one away. A dry run takes none.
//!
//! **A file that changes meanwhile.** The harness, an editor and the person take no lock. Setup and
//! undo read the settings file again right before they rename their file over it, and leave it where
//! it is no longer what they read. The command says so, and a second run reads the file anew. What
//! is written between that last look and the rename is lost.
//!
//! **The dry run** writes nothing, the record included: it prints, for each profile, the path of
//! the settings file and a unified diff of the file before and after. No diff shows the value of a
//! header `Authorization`, Hive's or the person's, whatever its scheme: after the scheme it reads
//! `<key>` ([`DRY_KEY`]), as `Bearer <key>` or `Basic <key>`, and so does the token after any other
//! `Bearer` in the file, in the dry run of undo as in that of setup.
//!
//! **Undo** reads the record of each profile, writes the file that
//! [`hive_claude::setup::undo`] gives, and removes the record. Where undo finds Hive's entries
//! changed, it changes nothing and says which profile and why, with the code 1. Where the home holds
//! no record of the profile, as after the home was removed or under another home, undo takes out
//! Hive's hooks as [`hive_claude::setup::undo_unrecorded`] finds them, and leaves Hive's status line
//! where it stands: the person's command was in the record alone. It says so, and what the person
//! can do, with the code 1.
//!
//! **An entry that looks like Hive's and is not** ([`hive_claude::setup::whose`]), such as a hook of
//! another program that ends in the words `hook claude-code`, is left as it is by setup and by undo,
//! and each says where it stands.
//!
//! **The form `http`** (`--http`): Hive's hooks but the start of a session and the points that a
//! rule can close are of the type `http`, which the harness posts itself to the daemon with the key
//! of the daemon that admits the path of a hook alone ([`hive_claude::setup::Form::Http`]); the
//! start, the points that a rule can close and the status line stay commands.
//! It is chosen profile by profile. Such a hook that finds no daemon is lost, so setup refuses the
//! form where the daemon of the home does not start at logon (`hive daemon install`), and on Linux
//! where lingering is off, since a user unit ends at logout while a session in a terminal
//! multiplexer goes on. It refuses it where `settings.json` is a link, since the file that the link
//! names may lie in a folder that is shared or published, and the file holds the key. The guards of
//! the profiles, the link and a file that holds Hive's entries already, come before setup asks the
//! daemon for the key, so that a setup that every profile refuses leaves no key drawn. A home that
//! holds a profile in the form holds a key already, and there setup asks for it all the same, so
//! that a profile it refuses as set up is still written again where the port moved (below). Setup
//! asks the daemon for the key (`POST /daemon/hook-key`, with the token of `api.json`), which draws
//! it once and keeps it across starts, and writes the settings file readable by its owner alone
//! ([`Files::create_own`]): `0600` on a system of modes, and on Windows the protected DACL of the
//! owner and SYSTEM that the home of Hive gives its secrets, so that the file takes none of the
//! rights of its folder. The record keeps the folder of the profile and the rights of the file
//! before ([`record::Http`]), and undo puts them back: the mode, or on Windows the owner and the
//! DACL, protected or not as it was found, so that a DACL that was not protected takes what its
//! folder hands down at the undo, and not what it handed down at setup. Undo writes the file
//! readable by its owner alone first, as setup does, and gives it those rights then, so that it is
//! at no moment wider than either. Where the system refuses them, undo writes the file all the
//! same, and says which it did not put back: the file keeps the rights of its owner alone, or on
//! Windows the DACL found where the owner alone is refused. On a system of modes setup and undo
//! keep no owner and no group of the file: the file that setup writes belongs to the account that
//! ran it, as in the command form, and undo leaves it so. Once undo took out the last profile of
//! the home in the form `http`, it asks the daemon to forget the key, or removes its file where no
//! daemon runs. Setup prints what the form trusts. A dry run asks the daemon nothing, and its diff
//! names the key as `<key>`.
//!
//! The file of the key keeps the port of the last answer alone. So where the daemon gives another
//! port or another key than Hive's hooks of a profile of the form set up before name, setup writes
//! that profile's entries again as a turn does, and says so, also where `--http` names that profile
//! itself and is refused for it as set up, with the code 1; where it names both, setup writes
//! nothing, whatever else differs in the file, unless a point that a rule can close holds one of
//! Hive's hooks of the type `http`, as a setup before such points stayed the command wrote it.
//! Setup writes such a profile again as well, and says so, so that a rule added later never meets a
//! hook of that type at a point that it closes. Where the port moved, the hooks went meanwhile to
//! whatever held the port before, which could read them and the key, so setup says, as the start
//! of the daemon does, that a turn of the key is due.
//!
//! **A turn of the key** (`--turn-key`) asks the daemon for a new key, and writes Hive's entries
//! again, with it, in each profile whose record in the home is in the form `http`: undo of the
//! record on the file as it is, and setup on what undo gives, each record written anew. The daemon
//! takes the key before the turn while a session that started before it stands, for seven days at
//! most.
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

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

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
    /// Write the hooks in the form `http`.
    pub http: bool,
    /// Turn the key of the hooks, and write the entries of each profile in the form `http` again.
    pub turn_key: bool,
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
        http: false,
        turn_key: false,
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
            "--http" => options.http = true,
            "--turn-key" => options.turn_key = true,
            other => return Err(format!("unknown word: {other}")),
        }
    }
    if options.undo && (options.http || options.turn_key) {
        return Err("--undo takes neither --http nor --turn-key: it takes out what setup wrote, in either form".into());
    }
    if options.turn_key {
        if !options.profiles.is_empty() {
            return Err("--turn-key names no profile: it writes again each profile that the home holds a record of in the form http".into());
        }
        if options.dry_run {
            return Err("--turn-key takes no --dry-run: a turn asks the daemon for a new key, which a dry run does not".into());
        }
        // The profiles are those of the records of the home in the form `http`.
        return Ok(options);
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
    /// The daemon of the home and what the system says of it, for the form `http`.
    pub daemon: &'a dyn Daemon,
}

/// What setup asks of the daemon of the home, and of the system, for the form `http`: behind one
/// trait, so that a test answers it.
pub trait Daemon {
    /// Whether the daemon of the home starts at logon, as `hive daemon install` registers it.
    fn at_logon(&self) -> Result<bool, String>;
    /// Whether lingering is on for the user on Linux, `None` where the system cannot say, and
    /// `Some(true)` on other systems.
    fn lingering(&self) -> Option<bool>;
    /// The port of the daemon that `api.json` names, for a dry run, which asks the daemon nothing.
    fn port(&self) -> Option<u16>;
    /// Asks `POST /daemon/hook-key` with the body `ask`: the key that stands then, or `None`, and
    /// the port of the daemon.
    fn hook_key(&self, ask: &str) -> Result<(Option<String>, u16), String>;
}

/// The daemon of a home on this system.
pub struct OsDaemon<'a> {
    /// The home.
    pub home: &'a Path,
    /// The binary that the entry at logon runs.
    pub binary: &'a Path,
}

impl Daemon for OsDaemon<'_> {
    fn at_logon(&self) -> Result<bool, String> {
        use crate::daemon::install::{self, Entry, Installed};
        let entry = Entry::of(self.binary, self.home).map_err(|error| error.to_string())?;
        install::installed(&entry)
            .map(|installed| matches!(installed, Installed::Yes { .. }))
            .map_err(|error| error.to_string())
    }

    fn lingering(&self) -> Option<bool> {
        #[cfg(target_os = "linux")]
        return crate::daemon::install::linux::lingering();
        #[cfg(not(target_os = "linux"))]
        return Some(true);
    }

    fn port(&self) -> Option<u16> {
        crate::daemon::home::read_api_file(self.home)
            .ok()
            .map(|file| file.port)
    }

    fn hook_key(&self, ask: &str) -> Result<(Option<String>, u16), String> {
        use crate::cli::client::{Client, WAIT};
        let client = match Client::find(self.home) {
            Ok(client) => client,
            // With no daemon, the key is forgotten by removing its file, of which the daemon is
            // the one writer while it runs.
            Err(_) if ask.contains("forget") => {
                return crate::daemon::hook_key::forget(self.home)
                    .map(|()| (None, 0))
                    .map_err(|error| error.to_string());
            }
            Err(error) => {
                return Err(format!(
                    "no daemon of the home {} answers ({error}): start it with hive daemon install",
                    self.home.display()
                ));
            }
        };
        let answered = client
            .ask("POST", "/daemon/hook-key", ask.as_bytes(), WAIT)
            .map_err(|error| format!("the daemon did not give the key of the hooks: {error}"))?;
        let body: serde_json::Value = serde_json::from_slice(&answered.body).unwrap_or_default();
        let port = body["port"]
            .as_u64()
            .and_then(|port| u16::try_from(port).ok());
        match (answered.status, port) {
            (200, Some(port)) => Ok((body["key"].as_str().map(str::to_owned), port)),
            // The body is not said: an answer of 200 holds the key.
            (status, _) => Err(format!(
                "the daemon gave no key of the hooks and its port, with the status {status}"
            )),
        }
    }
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
            about: "Writes the form http at each point but the start, with the key of the daemon.",
        },
        Word {
            name: "--turn-key",
            value: Value::Flag,
            many: false,
            required: false,
            about: "Turns the key of the daemon, and writes each profile in the form http again.",
        },
    ],
    clashes: &[
        ("--undo", "--http"),
        ("--undo", "--turn-key"),
        ("--turn-key", "--config-dir"),
        ("--turn-key", "--dry-run"),
    ],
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
            daemon: &OsDaemon {
                home: &home,
                binary: &binary,
            },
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

/// How often a command looks at a lock that is held, and how long it waits between two looks: ten
/// seconds in all, far past what a run over one profile takes.
const LOOKS: u32 = 101;
const LOOK_PAUSE: Duration = Duration::from_millis(100);

/// The looks after which a command goes on without a lock that the system refuses. A refusal is
/// looked at again, since Windows refuses for an instant a file that is just being removed.
const REFUSALS: u32 = 5;

/// Does `act` under the lock over the settings file (the module doc, One at a time), or without it
/// where `free` says that none is needed: in a dry run, or where the command holds it already.
fn alone<T>(
    files: &dyn Files,
    file: &Path,
    free: bool,
    output: &mut dyn Write,
    act: impl FnOnce(&mut dyn Write) -> Result<T, String>,
) -> Result<T, String> {
    let _held = if free {
        None
    } else {
        hold(files, file, output)?
    };
    act(output)
}

/// Takes the lock over the settings file of a profile, and waits for it where another holds it.
/// Where the system takes none there, it says so and gives `None`.
pub fn hold<'f>(
    files: &'f dyn Files,
    file: &Path,
    output: &mut dyn Write,
) -> Result<Option<Box<dyn files::Held + 'f>>, String> {
    // Two profiles whose settings are links to one file meet at that file.
    let mut target = files::through_links(files, file).map_err(|why| why.to_string())?;
    let mut refused = 0;
    for look in 1..=LOOKS {
        match files.hold(&target) {
            Ok(held) => {
                // Under the lock the link leads where it led, or the lock is of the wrong file.
                let now = files::through_links(files, file).map_err(|why| why.to_string())?;
                if now == target {
                    return Ok(Some(held));
                }
                target = now;
                refused = 0;
                continue;
            }
            Err(files::NotHeld::Refused(why)) => {
                refused += 1;
                if refused == REFUSALS {
                    let _ = writeln!(
                        output,
                        "{}: its folder takes no lock ({why}), so nothing keeps a second setup or undo of this profile away: run one at a time",
                        file.display()
                    );
                    return Ok(None);
                }
            }
            Err(files::NotHeld::Other) => refused = 0,
        }
        if look < LOOKS {
            files.wait(LOOK_PAUSE);
        }
    }
    Err("another setup or undo is at work on this profile, and this one changed nothing: run the command again, which is safe".into())
}

/// Takes the lock over each of these profiles whose folder is there, all of them or none, and gives
/// the settings file of the one that it did not get. Whoever takes several takes them here, in one
/// order, so that no two of them wait for each other.
pub fn hold_all<'f>(
    files: &'f dyn Files,
    profiles: &[PathBuf],
    output: &mut dyn Write,
) -> Result<Vec<Box<dyn files::Held + 'f>>, (PathBuf, String)> {
    let locks: BTreeMap<PathBuf, PathBuf> = profiles
        .iter()
        .filter_map(|profile| {
            let file = settings(profile);
            let target = files::through_links(files, &file).ok()?;
            Some((files::lock_of(files, &target)?, file))
        })
        .collect();
    let mut held = Vec::new();
    for file in locks.into_values() {
        held.extend(hold(files, &file, output).map_err(|why| (file, why))?);
    }
    Ok(held)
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
                "hive setup claude: {why}\nusage: hive setup claude [--config-dir <folder>]... [--dry-run] [--undo] [--http]\n       hive setup claude [--http] --turn-key"
            );
            return ExitCode::from(2);
        }
    };
    let Some(node) = cx.node else {
        if options.undo {
            return undo_without_a_node(&options, cx, output, errors);
        }
        let _ = writeln!(
            errors,
            "hive setup claude: the home {} has no node yet: start the daemon once with hive daemon start",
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
    let entries_with = |key: &ProfileKey, form: &Form| Entries {
        binary: binary.to_owned(),
        status_line: entries::status_line_command(binary, key, home, cx.system, shell),
        home: home.map(str::to_owned),
        form: form.clone(),
    };
    // Whether a profile is left that the guards of the profiles do not refuse, before the key is
    // drawn (the module doc, The form `http`): what each refuses where every one does. A home that
    // holds a profile in the form holds a key already, so the ask draws none, and the pass that
    // writes again a profile whose port or key moved needs its answer.
    let open = || -> Result<(), String> {
        if record::in_http(cx.files, cx.home).is_ok_and(|found| !found.is_empty()) {
            return Ok(());
        }
        let before_the_key = Form::Http {
            url: entries::hook_url(0),
            key: DRY_KEY.to_owned(),
        };
        let mut refused = Vec::new();
        for profile in &options.profiles {
            let file = settings(profile);
            let open = match profile_key(cx.files, node, profile) {
                None => Err(format!("{} is no folder of a profile", profile.display())),
                Some(key) => {
                    refused_before_the_key(cx.files, &file, &entries_with(&key, &before_the_key))
                }
            };
            match open {
                Ok(()) => return Ok(()),
                Err(why) => refused.push(format!("{}: {why}", file.display())),
            }
        }
        Err(refused.join("\nhive setup claude: "))
    };
    let in_http = || {
        record::in_http(cx.files, cx.home)
            .map(|found| -> Vec<PathBuf> {
                found.into_iter().map(|(_, http)| http.profile).collect()
            })
            .map_err(|error| format!("the records of the home do not read: {error}"))
    };
    // A turn takes the lock of every profile first: once the daemon turned the key, each of them has
    // to be written.
    let locked = if options.turn_key {
        in_http().and_then(|profiles| {
            let held = hold_all(cx.files, &profiles, output)
                .map_err(|(file, why)| format!("{}: {why}", file.display()))?;
            Ok((profiles, held))
        })
    } else {
        Ok((Vec::new(), Vec::new()))
    };
    let (turning, _held) = match locked {
        Ok(locked) => locked,
        Err(why) => {
            let _ = writeln!(errors, "hive setup claude: {why}");
            return ExitCode::FAILURE;
        }
    };
    let form = if options.turn_key {
        match turned_key(cx.daemon) {
            Ok(form) => form,
            Err(why) => {
                let _ = writeln!(errors, "hive setup claude: {why}");
                return ExitCode::FAILURE;
            }
        }
    } else if options.http && !options.undo {
        match http_form(cx, options.dry_run, &open) {
            Ok(form) => form,
            Err(why) => {
                let _ = writeln!(errors, "hive setup claude: {why}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        Form::Command
    };
    let profiles = if options.turn_key {
        // Again, since a profile may have been set up in the form while the turn waited.
        match in_http() {
            Ok(profiles) => profiles,
            Err(why) => {
                let _ = writeln!(errors, "hive setup claude: {why}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        options.profiles.clone()
    };
    let entries_of = |key: &ProfileKey| entries_with(key, &form);
    let mut left = false;
    let mut undid_http = false;
    for profile in &profiles {
        let file = settings(profile);
        let done = match profile_key(cx.files, node, profile) {
            None => Err(format!("{} is no folder of a profile", profile.display())),
            Some(key) => {
                let entries = entries_of(&key);
                let at = Profile {
                    folder: profile,
                    file: &file,
                    record: record_folder(cx.home, &key),
                    key: &key,
                };
                let free = options.dry_run || turning.contains(profile);
                alone(cx.files, &file, free, output, |output| {
                    if options.undo {
                        undo(cx.files, &at, cx.home, binary, options.dry_run, output).map(|http| {
                            undid_http |= http;
                        })
                    } else if options.turn_key {
                        rewrite(cx.files, &at, &entries, output).map(|_| {
                            let _ = writeln!(
                                output,
                                "{}: Hive's hooks of the form http name the turned key",
                                file.display()
                            );
                        })
                    } else {
                        set_up(cx.files, &at, &entries, options.dry_run, output)
                    }
                })
            }
        };
        if let Err(why) = done {
            let _ = writeln!(errors, "hive setup claude: {}: {why}", file.display());
            left = true;
        }
    }
    // A profile of the form set up before that names another port or key than the daemon gives
    // now is written again (the module doc, The form `http`).
    if !options.turn_key && !options.dry_run && matches!(form, Form::Http { .. }) {
        match record::in_http(cx.files, cx.home) {
            Ok(found) => {
                for (_, http) in found {
                    let file = settings(&http.profile);
                    let done = match profile_key(cx.files, node, &http.profile) {
                        None => Err(format!(
                            "{} is no folder of a profile",
                            http.profile.display()
                        )),
                        Some(key) => {
                            let at = Profile {
                                folder: &http.profile,
                                file: &file,
                                record: record_folder(cx.home, &key),
                                key: &key,
                            };
                            alone(cx.files, &file, false, output, |output| {
                                rewrite(cx.files, &at, &entries_of(&key), output)
                            })
                        }
                    };
                    match done {
                        Ok(Rewritten::Not) => {}
                        Ok(Rewritten::Key) => {
                            let _ = writeln!(
                                output,
                                "{}: Hive's hooks of the form http are written again with the key that the daemon gives now",
                                file.display()
                            );
                        }
                        Ok(Rewritten::Closable) => {
                            let _ = writeln!(
                                output,
                                "{}: Hive's hooks of the form http stood at points that a rule can close, where such a hook lets the call go on while the daemon is down, and are written again as commands there",
                                file.display()
                            );
                        }
                        Ok(Rewritten::Port { from, to }) => {
                            let _ = writeln!(
                                output,
                                "{}: Hive's hooks of the form http went to the port {from}, where the daemon no longer listens, and are written again with the port {to}. Another program may have held that port meanwhile, and then it read the input of every such hook and the key: turn the key, `hive setup claude --http --turn-key`",
                                file.display()
                            );
                        }
                        Err(why) => {
                            let _ =
                                writeln!(errors, "hive setup claude: {}: {why}", file.display());
                            left = true;
                        }
                    }
                }
            }
            Err(error) => {
                let _ = writeln!(
                    errors,
                    "hive setup claude: the records of the home do not read: {error}"
                );
                left = true;
            }
        }
    }
    if undid_http && let Err(why) = forget_where_none_is_left(cx) {
        let _ = writeln!(errors, "hive setup claude: {why}");
        left = true;
    }
    if options.turn_key && profiles.is_empty() {
        let _ = writeln!(
            output,
            "hive setup claude: the key of the hooks is turned; the home holds no record of a profile in the form http"
        );
    }
    if left {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The key that a dry run names in the form `http`, which asks the daemon nothing.
pub const DRY_KEY: &str = "<key>";

/// The form `http` for setup, after its guards (the module doc, The form `http`): the key and
/// the port of the daemon, or for a dry run the port of `api.json` and [`DRY_KEY`]. The key is
/// asked for once `open` finds a profile that the guards of the profiles do not refuse.
fn http_form(
    cx: &Context<'_>,
    dry_run: bool,
    open: &dyn Fn() -> Result<(), String>,
) -> Result<Form, String> {
    match cx.daemon.at_logon() {
        Ok(true) => {}
        Ok(false) => {
            return Err(format!(
                "the form http needs the daemon of the home {} to start at logon, since each hook of that form is lost while it is down: run hive daemon install first",
                cx.home.display()
            ));
        }
        Err(why) => {
            return Err(format!(
                "whether the daemon starts at logon is not known ({why}), and the form http needs it"
            ));
        }
    }
    match cx.daemon.lingering() {
        Some(true) => {}
        Some(false) => {
            return Err("lingering is off, so the daemon ends at logout while a session in a terminal multiplexer goes on, and loses each hook of the form http: turn it on with loginctl enable-linger, or leave out --http".into());
        }
        None => {
            return Err("the system cannot say whether lingering is on, and the form http needs the daemon to outlive a logout: leave out --http".into());
        }
    }
    if dry_run {
        let port = cx.daemon.port().ok_or_else(|| {
            format!(
                "no daemon of the home {} names its port: start it with hive daemon install",
                cx.home.display()
            )
        })?;
        return Ok(Form::Http {
            url: entries::hook_url(port),
            key: DRY_KEY.to_owned(),
        });
    }
    open()?;
    match cx.daemon.hook_key("{}")? {
        (Some(key), port) => Ok(Form::Http {
            url: entries::hook_url(port),
            key,
        }),
        (None, _) => Err("the daemon gave no key of the hooks".into()),
    }
}

/// The form `http` with a key that the daemon turned (the module doc, A turn of the key).
fn turned_key(daemon: &dyn Daemon) -> Result<Form, String> {
    match daemon.hook_key(r#"{"turn":true}"#)? {
        (Some(key), port) => Ok(Form::Http {
            url: entries::hook_url(port),
            key,
        }),
        (None, _) => Err("the daemon turned no key of the hooks".into()),
    }
}

/// Asks the daemon to forget the key of the hooks where the home holds no record of a profile in
/// the form `http` any more, after an undo that took one out.
fn forget_where_none_is_left(cx: &Context<'_>) -> Result<(), String> {
    let left = record::in_http(cx.files, cx.home)
        .map_err(|error| format!("the records of the home do not read: {error}"))?;
    if left.is_empty() {
        cx.daemon.hook_key(r#"{"forget":true}"#).map(|_| ())?;
    }
    Ok(())
}

/// One profile that the command works on.
struct Profile<'a> {
    /// Its folder, as given.
    folder: &'a Path,
    /// Its settings file.
    file: &'a Path,
    /// The folder of its record in the home.
    record: PathBuf,
    /// Its key.
    key: &'a ProfileKey,
}

/// What a profile in the form `http` says to the person once it is set up: what the form trusts.
fn trusted(port: &str) -> String {
    format!(
        "a hook of the form http goes to whatever listens on 127.0.0.1:{port}. While the daemon's listener is closed, at a stop, a restart or a crash, a program of this node can listen there, read the input of every hook and the key, and answer it; with none there, each hook is lost"
    )
}

/// Refuses the form `http` where the settings file is a link (the module doc, The form `http`).
fn not_a_link(files: &dyn Files, file: &Path) -> Result<(), String> {
    if files
        .link(file)
        .map_err(|error| error.to_string())?
        .is_some()
    {
        return Err("settings.json is a link, and the form http writes the key of the daemon into it: the file that the link names may lie in a folder that is shared or published. Leave out --http, or put the file in place of the link".into());
    }
    Ok(())
}

/// What setup of a profile in the form `http` refuses whatever the key: a link, and a file that
/// does not take the entries, such as one that holds Hive's entries already. It writes nothing.
fn refused_before_the_key(files: &dyn Files, file: &Path, entries: &Entries) -> Result<(), String> {
    not_a_link(files, file)?;
    let before = files.read(file).map_err(|error| error.to_string())?;
    entries::plan(before.as_deref(), entries)
        .map(|_| ())
        .map_err(|why| why.to_string())
}

/// A unified diff of a settings file for a dry run, with the value of each header `Authorization`
/// and the token of each `Bearer` named [`DRY_KEY`] on both sides (the module doc, The dry run).
fn shown_diff(file: &Path, before: &[u8], after: &[u8]) -> String {
    entries::diff(&file.display().to_string(), &masked(before), &masked(after))
}

/// The text with the value of each header `Authorization` named [`DRY_KEY`] after its scheme, as
/// `Bearer <key>` or `Basic <key>`, or whole where it names no scheme, and the token after each
/// other `Bearer` named so: a token is the run of the characters that a bearer token takes after
/// the word. A header is a name `"Authorization"` in any case, then a colon and a string of JSON.
fn masked(text: &[u8]) -> Vec<u8> {
    const HEADER: &[u8] = b"\"authorization\"";
    const WORD: &[u8] = b"Bearer ";
    let token = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~+/=".contains(&byte);
    let space = |at: &mut usize| {
        while *at < text.len() && text[*at].is_ascii_whitespace() {
            *at += 1;
        }
    };
    // Where a header starts at `at`: where its value starts, and where its closing quote is.
    let header = |at: usize| -> Option<(usize, usize)> {
        let name = text.get(at..at + HEADER.len())?;
        if !name.eq_ignore_ascii_case(HEADER) {
            return None;
        }
        let mut after = at + HEADER.len();
        space(&mut after);
        if text.get(after) != Some(&b':') {
            return None;
        }
        after += 1;
        space(&mut after);
        if text.get(after) != Some(&b'"') {
            return None;
        }
        let start = after + 1;
        let mut end = start;
        while end < text.len() && text[end] != b'"' {
            end += if text[end] == b'\\' { 2 } else { 1 };
        }
        Some((start, end.min(text.len())))
    };
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        if let Some((start, end)) = header(at) {
            let value = &text[start..end];
            let scheme = value
                .iter()
                .position(|byte| *byte == b' ')
                .map_or(0, |space| space + 1);
            out.extend_from_slice(&text[at..start + scheme]);
            if end > start + scheme {
                out.extend_from_slice(DRY_KEY.as_bytes());
            }
            at = end;
        } else if text[at..].starts_with(WORD) {
            out.extend_from_slice(WORD);
            at += WORD.len();
            let start = at;
            while at < text.len() && token(text[at]) {
                at += 1;
            }
            if at > start {
                out.extend_from_slice(DRY_KEY.as_bytes());
            }
        } else {
            out.push(text[at]);
            at += 1;
        }
    }
    out
}

/// Says where the settings file holds an entry that looks like Hive's and is not, which setup and
/// undo leave as it is (the module doc). It names the place and not the command, which may hold a
/// key of the person's.
fn say_what_looks_alike(
    file: &Path,
    text: &[u8],
    programs: &[&str],
    setup: bool,
    output: &mut dyn Write,
) {
    let found = entries::like_hives(text, programs);
    // Setup puts Hive's status line in the place of the person's, and says that itself.
    for entry in found
        .into_iter()
        .filter(|entry| !setup || entry.place != entries::STATUS_LINE)
    {
        let what = if entry.wraps {
            "runs Hive in a form that setup does not write. It stays as it is: take it out by hand where it is not to run"
        } else {
            "is of another program. It stays as it is"
        };
        let _ = writeln!(
            output,
            "{}: {} holds an entry that looks like Hive's and {what}",
            file.display(),
            entry.place
        );
    }
}

/// The programs of a record, and the binary that runs, as the readers of the entries take them.
fn known<'a>(programs: &'a [String], binary: &'a str) -> Vec<&'a str> {
    programs
        .iter()
        .map(String::as_str)
        .chain([binary])
        .collect()
}

/// Sets up one profile: the record first, then the settings file.
fn set_up(
    files: &dyn Files,
    at: &Profile<'_>,
    entries: &Entries,
    dry_run: bool,
    output: &mut dyn Write,
) -> Result<(), String> {
    let (file, folder, key) = (at.file, at.record.as_path(), at.key);
    let http = match &entries.form {
        Form::Http { .. } => {
            not_a_link(files, file)?;
            Some(record::Http {
                // A later run, from another folder, finds the profile by it.
                profile: std::path::absolute(at.folder).map_err(|error| error.to_string())?,
                rights: files.rights(file).map_err(|error| error.to_string())?,
            })
        }
        Form::Command => None,
    };
    let before = files.read(file).map_err(|error| error.to_string())?;
    // A setup before by a binary with another name is known by its record alone.
    let recorded = record::read(files, folder).ok().flatten();
    let programs = recorded
        .as_ref()
        .map_or_else(Vec::new, entries::Record::programs);
    let programs = known(&programs, &entries.binary);
    let text = before.as_deref().unwrap_or_default();
    if entries::holds_entries(text, &programs) {
        return Err(SetupError::AlreadySet.to_string());
    }
    let planned =
        entries::plan(before.as_deref(), entries).map_err(|why: SetupError| why.to_string())?;
    if let Some(recorded) = &recorded {
        say_line_of_before(file, recorded, &planned.record, output);
    }
    if dry_run {
        let _ = write!(output, "{}", shown_diff(file, text, &planned.after));
        say_what_looks_alike(file, text, &programs, true, output);
        return Ok(());
    }
    record::write_with(files, folder, &planned.record, http.as_ref()).map_err(|why| {
        format!(
            "the record of setup in {} is not written: {why}",
            folder.display()
        )
    })?;
    let rights = match http {
        Some(_) => files::As::Own,
        None => files::As::Like,
    };
    if let Err(why) =
        files::write_whole_as(files, file, &planned.after, Some(before.as_deref()), rights)
    {
        let _ = record::remove(files, folder);
        return Err(why.to_string());
    }
    let _ = writeln!(
        output,
        "{}: Hive's hook and status line are set up, for the profile {}",
        file.display(),
        key.as_str()
    );
    say_what_looks_alike(file, text, &programs, true, output);
    if let Form::Http { url, .. } = &entries.form {
        let _ = writeln!(output, "{}: {}", file.display(), trusted(port_of(url)));
    }
    if let Some(command) = entries::chained_command(&planned.record) {
        let _ = writeln!(
            output,
            "{}: your own status line command was {command}\nHive's status line runs it and prints what it prints, and undo puts it back; keep it, should the home of Hive go",
            file.display()
        );
    }
    Ok(())
}

/// Says the person's own status line where the record of an earlier setup holds it and the one that
/// takes its place does not: that record is all that holds it, where the person took Hive's status line
/// out by hand or wrote another command there.
fn say_line_of_before(
    file: &Path,
    earlier: &entries::Record,
    next: &entries::Record,
    output: &mut dyn Write,
) {
    let now = entries::chained_command(next);
    let Some(kept) = entries::chained_command(earlier).filter(|kept| now.as_ref() != Some(kept))
    else {
        return;
    };
    let instead = if now.is_some() {
        "the file holds another now, which this setup keeps in its place"
    } else {
        "the file holds none now, so this setup keeps none"
    };
    let _ = writeln!(
        output,
        "{}: your own status line command before an earlier setup was {kept}\n{instead}; to have it back, run hive setup claude --undo for this profile, write it there, and run setup again",
        file.display()
    );
}

/// The command of the status line in the text of a settings file.
fn line_of(text: &[u8]) -> Option<String> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let root: serde_json::Value = serde_json::from_slice(text).ok()?;
    let command = root.get(entries::STATUS_LINE)?.get("command")?;
    command.as_str().map(str::to_owned)
}

/// What [`rewrite`] did.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Rewritten {
    /// Hive's hooks named the address and the key of `entries` already: nothing is written.
    Not,
    /// Hive's hooks named another key on the same port, and are written again.
    Key,
    /// Hive's hooks named the address and the key already, and stood of the type `http` at a point
    /// that a rule can close: they are written again, as commands there.
    Closable,
    /// Hive's hooks named another port, and are written again with the port `to`.
    Port {
        /// The port that they named.
        from: String,
        /// The port that they name now.
        to: String,
    },
}

/// The port of the address of a hook of the form `http`.
fn port_of(url: &str) -> &str {
    url.trim_start_matches("http://127.0.0.1:")
        .split('/')
        .next()
        .unwrap_or_default()
}

/// Writes Hive's entries of one profile in the form `http` again with `entries`, as a turn of the
/// key does (the module doc, A turn of the key): undo of its record on the file as it is, setup on
/// what undo gives, the record written anew, then the file. It writes nothing where Hive's hooks
/// name the address and the key of `entries` already and none of them is of the type `http` at a
/// point that a rule can close, whatever else differs in the file, and says what it wrote.
fn rewrite(
    files: &dyn Files,
    at: &Profile<'_>,
    entries: &Entries,
    output: &mut dyn Write,
) -> Result<Rewritten, String> {
    let folder = at.record.as_path();
    let record = record::read(files, folder)
        .map_err(|error| error.to_string())?
        .ok_or("the record of setup is gone")?;
    let http = record::read_http(files, folder)
        .map_err(|error| error.to_string())?
        .ok_or("the record of setup is not in the form http")?;
    let now = files
        .read(at.file)
        .map_err(|error| error.to_string())?
        .ok_or("the settings file is gone")?;
    let undone = entries::undo(&now, &record).map_err(|why| why.to_string())?;
    let planned = entries::plan(undone.as_deref(), entries).map_err(|why| why.to_string())?;
    let (named, wanted) = (
        entries::http_named(&now).unwrap_or_default(),
        entries::http_named(&planned.after).unwrap_or_default(),
    );
    let closable = entries::own_http_closable(&now).unwrap_or_default();
    if named == wanted && closable.is_empty() {
        return Ok(Rewritten::Not);
    }
    let ports = |named: &BTreeSet<(String, String)>| {
        named
            .iter()
            .map(|(url, _)| port_of(url).to_owned())
            .collect::<BTreeSet<_>>()
    };
    let (from, to) = (ports(&named), ports(&wanted));
    let done = if named == wanted {
        Rewritten::Closable
    } else if from == to {
        Rewritten::Key
    } else {
        let join = |ports: BTreeSet<String>| ports.into_iter().collect::<Vec<_>>().join(", ");
        Rewritten::Port {
            from: join(from),
            to: join(to),
        }
    };
    say_line_of_before(at.file, &record, &planned.record, output);
    record::write_with(files, folder, &planned.record, Some(&http))
        .map_err(|why| format!("the record of setup is not written: {why}"))?;
    files::write_whole_as(
        files,
        at.file,
        &planned.after,
        Some(Some(&now)),
        files::As::Own,
    )
    .map_err(|why| why.to_string())?;
    Ok(done)
}

/// Undoes setup of one profile: the settings file first, then the record. Without a record, as
/// [`unrecorded`] does. It gives whether the record was in the form `http`.
fn undo(
    files: &dyn Files,
    at: &Profile<'_>,
    home: &Path,
    binary: &str,
    dry_run: bool,
    output: &mut dyn Write,
) -> Result<bool, String> {
    let (file, folder) = (at.file, at.record.as_path());
    let Some(record) = record::read(files, folder).map_err(|error| error.to_string())? else {
        return unrecorded(files, file, home, binary, dry_run, output).map(|()| false);
    };
    let http = record::read_http(files, folder).map_err(|error| error.to_string())?;
    let now = files.read(file).map_err(|error| error.to_string())?;
    let Some(now) = now else {
        if record.before.is_some() {
            return Err("the settings file is gone, and undo writes no file in its place".into());
        }
        if dry_run {
            return Ok(false);
        }
        record::remove(files, folder).map_err(|error| error.to_string())?;
        return Ok(http.is_some());
    };
    say_what_looks_alike(
        file,
        &now,
        &known(&record.programs(), binary),
        false,
        output,
    );
    let undone = entries::undo(&now, &record).map_err(|why| why.to_string())?;
    if let Some(own) = entries::chained_command(&record) {
        let left = undone.as_deref().and_then(line_of);
        let why = match &left {
            Some(left) if *left == own => None,
            Some(_) => Some("another command stands there now, and undo leaves it"),
            None => {
                Some("Hive's status line is not there any more, so undo puts none in its place")
            }
        };
        if let Some(why) = why {
            let _ = writeln!(
                output,
                "{}: your own status line command before setup was {own}\nit is not put back: {why}",
                file.display()
            );
        }
    }
    if dry_run {
        let _ = write!(
            output,
            "{}",
            shown_diff(file, &now, undone.as_deref().unwrap_or_default())
        );
        return Ok(false);
    }
    // The rights of the file before setup come back, where the form `http` changed them.
    let rights = match http.as_ref().and_then(|http| http.rights.as_ref()) {
        Some(rights) => files::As::Back(rights),
        None => files::As::Like,
    };
    match &undone {
        Some(bytes) => {
            let refused = files::write_whole_as(files, file, bytes, Some(Some(&now)), rights)
                .map_err(|why| why.to_string())?;
            if let Some(why) = refused {
                let _ = writeln!(
                    output,
                    "{}: the rights that the file had before setup are not put back ({why})",
                    file.display()
                );
            }
        }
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
    Ok(http.is_some())
}

/// Undo under a home without a node, as after the home was removed. The key of a record names the
/// node, so such a home holds the record of no profile, and there is nothing for which a daemon
/// would have to start: undo takes out of each profile what it can without one.
fn undo_without_a_node(
    options: &Options,
    cx: &Context<'_>,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> ExitCode {
    let mut code = ExitCode::SUCCESS;
    let binary = cx.binary.to_str().unwrap_or_default();
    for profile in &options.profiles {
        let file = settings(profile);
        let done = alone(cx.files, &file, options.dry_run, output, |output| {
            unrecorded(cx.files, &file, cx.home, binary, options.dry_run, output)
        });
        if let Err(why) = done {
            let _ = writeln!(errors, "hive setup claude: {}: {why}", file.display());
            code = ExitCode::FAILURE;
        }
    }
    code
}

/// Undoes setup of one profile of which the home holds no record (the module doc, Undo): Hive's
/// hooks go, and Hive's status line stays, which the command says with what the person can do.
fn unrecorded(
    files: &dyn Files,
    file: &Path,
    home: &Path,
    binary: &str,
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
    say_what_looks_alike(file, &now, &[binary], false, output);
    let undone = entries::undo_unrecorded(&now, &[binary]).map_err(|why| match why {
        SetupError::NotFound => none(),
        why => why.to_string(),
    })?;
    if let Some(after) = &undone.after {
        if dry_run {
            let _ = write!(output, "{}", shown_diff(file, &now, after));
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
