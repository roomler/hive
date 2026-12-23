//! `hive statusline --profile <key>`: the status line command that setup writes into a profile of
//! Claude Code.
//!
//! The harness runs it with the JSON of the status line on its standard input and shows each line
//! that it prints as a row (<https://code.claude.com/docs/en/statusline>, read on 2026-12-13). It
//! does two things with the input, side by side:
//!
//! - It runs the person's own status line of that profile, where setup found one, with the same
//!   input and the same environment, `COLUMNS` and `LINES` among it, and [`WITHIN`] beside it,
//!   through the shell that the harness would have used ([`shell`]): `sh -c` on macOS and Linux,
//!   and on Windows Git Bash ([`git_bash`]), else PowerShell with `-NoProfile`. It prints what that
//!   prints on its standard output, byte for byte, and lets its standard error through. The
//!   person's command is in the record of setup in Hive's home (`setup/claude/record.rs`), and not in the settings.
//! - It posts the input to the daemon (`POST /statusline/claude-code`) in an envelope that names
//!   the profile, `{"profile":"<key>","status":<the input, as it came>}`, with the stamp of a hook
//!   and [`POST_MOST`] as the bound, the connect included, and prints nothing of the answer.
//!
//! # A reading posted once
//!
//! The harness runs the command at each refresh, many times a minute, and most refreshes change
//! nothing that Hive reads. So the command posts a reading only where it differs from the last one
//! that the daemon took for its session. It keeps, for each session, a hash of what the reading
//! takes of the input (`StatusInput` of `hive-claude`) in the file
//! `<home>/statusline/claude-code/<the hash of the session's id>` ([`reading_file`]), writes it
//! once the daemon took a reading, and posts where the hash differs or the file is not there. The
//! hook shim removes the file of a session at its end ([`forget`]). No reading is kept in the
//! spool: one that the daemon did not take is gone, and the next stands for it.
//!
//! # It runs the person's command once
//!
//! The person's command may be a script that calls `hive statusline` itself, which setup cannot see
//! in the settings. So the command runs with the variable [`WITHIN`] in its environment, and a
//! status line that finds the variable reads its input, runs nothing, posts nothing and prints
//! nothing: the status line around it does all three. Without that, the two would start each other
//! without end.
//!
//! # It never fails the harness
//!
//! With no home, no daemon or no record, it prints what the person's command prints, or nothing,
//! and ends with the code 0. The harness ends a status line that still runs when a new update
//! comes, and the person's command ends with it (`child.rs`).
//!
//! # In the table of the commands
//!
//! It is a shim of the table (`crate::cli::COMMANDS`), [`COMMAND`]: it runs before any parser,
//! with the raw words, and a line in another form than `--profile <key> [--home <home>]` names no
//! profile, so it writes nothing and ends with the code 0. A home named after `--home` stands
//! before the home of the environment, as for the hook shim: that is the shim's own code
//! ([`hook::named_home`]), and the table shows only the word `--home`, for the help and the
//! completions.

mod child;

#[cfg(test)]
mod tests;

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::Arc;
use std::time::Duration;

use hive_api::contract::proof::hmac_sha256;
use hive_claude::statusline::StatusInput;
use hive_core::id::ProfileKey;
use serde_json::value::RawValue;

use super::hook;
use super::words::{Kind, Run, Streams, Value, Word};
use crate::daemon::home::{make_own_folder, read_own, write_own};
use crate::daemon::hub::HOOK_MOST;
use crate::daemon::stamp::{STAMP, Stamp};
use crate::setup::claude::{OsFiles, chained};

/// The most that the status line waits for the daemon to take its input, the connect included.
pub const POST_MOST: Duration = Duration::from_millis(50);

/// The path under which the daemon takes a status line, before the name of its harness.
pub const STATUSLINE: &str = "/statusline/";

/// The harness whose status line the command is.
pub const HARNESS: &str = "claude-code";

/// The variable that the person's command finds in its environment, and that tells a status line
/// that it runs inside another one (the module doc).
pub const WITHIN: &str = "HIVE_STATUS_LINE";

/// The folder of the home that holds the hashes of the readings, a folder for each harness, which
/// the start of the daemon sweeps (`daemon/readings.rs`).
pub use crate::daemon::readings::READINGS;

/// The key of the hash of the id of a session, which names its file.
const SESSION_KEY: &[u8] = b"the file of the reading of a session";

/// The key of the hash of a reading.
const READING_KEY: &[u8] = b"a reading of the status line";

/// The digits of a hash in a file.
const HASH_DIGITS: usize = 64;

/// The shell that the harness runs a status line command in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Shell {
    /// `sh -c`, on macOS and Linux.
    Sh,
    /// Git Bash on Windows, at this path.
    GitBash(PathBuf),
    /// PowerShell on Windows, where there is no Git Bash.
    PowerShell,
}

/// The shell for this system, from where Git Bash lies on Windows ([`git_bash`]).
pub fn shell(git_bash: Option<PathBuf>) -> Shell {
    if cfg!(windows) {
        git_bash.map_or(Shell::PowerShell, Shell::GitBash)
    } else {
        Shell::Sh
    }
}

/// Where Git Bash lies, as the harness finds it on Windows, from the environment as `env` reads it
/// and the files that `is_file` says are there: at `CLAUDE_CODE_GIT_BASH_PATH`; beside the
/// `git.exe` of a folder of the `PATH`, in the `bin` of the installation that holds it; or where
/// Git for Windows installs itself.
pub fn git_bash(
    env: &dyn Fn(&str) -> Option<OsString>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(named) = env("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from)
        && is_file(&named)
    {
        return Some(named);
    }
    let on_path = env("PATH").into_iter().flat_map(|path| {
        std::env::split_paths(&path)
            .filter(|folder| is_file(&folder.join("git.exe")))
            .flat_map(|folder| {
                // `<Git>/cmd`, `<Git>/bin` and `<Git>/mingw64/bin` hold a `git.exe`.
                let up = folder.parent().map(Path::to_path_buf);
                let up_two = up.as_deref().and_then(Path::parent).map(Path::to_path_buf);
                [up, up_two]
            })
            .flatten()
            .map(|root| root.join("bin").join("bash.exe"))
            .collect::<Vec<_>>()
    });
    let installed = ["ProgramFiles", "ProgramW6432", "LOCALAPPDATA"]
        .iter()
        .filter_map(|name| env(name).map(PathBuf::from).map(|root| (*name, root)))
        .map(|(name, root)| {
            let root = if name == "LOCALAPPDATA" {
                root.join("Programs")
            } else {
                root
            };
            root.join("Git").join("bin").join("bash.exe")
        });
    on_path.chain(installed).find(|bash| is_file(bash))
}

/// The command that runs `text` in `shell`, as the harness runs a status line command. PowerShell
/// takes it encoded, so that no quote of it is read by the command line of Windows.
pub fn command(shell: &Shell, text: &str) -> Command {
    match shell {
        Shell::Sh => {
            let mut command = Command::new("sh");
            command.arg("-c").arg(text);
            command
        }
        Shell::GitBash(bash) => {
            let mut command = Command::new(bash);
            command.arg("-c").arg(text);
            command
        }
        Shell::PowerShell => {
            let mut command = Command::new("powershell.exe");
            command
                .args(["-NoProfile", "-NonInteractive", "-EncodedCommand"])
                .arg(encoded(text));
            command
        }
    }
}

/// `text` as PowerShell takes it after `-EncodedCommand`: its UTF-16 in little-endian order, in
/// Base64.
fn encoded(text: &str) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |n: usize| three.get(n).copied().map_or(0, u32::from);
        let word = (at(0) << 16) | (at(1) << 8) | at(2);
        for n in 0..4 {
            if n <= three.len() {
                let digit = (word >> (18 - 6 * n)) & 63;
                out.push(char::from(DIGITS[digit as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// What the status line takes from around it beside its input.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Around {
    /// The shell of the person's command.
    pub shell: Shell,
    /// The stamp of the post, or `None` where the system gave no seed.
    pub stamp: Option<Stamp>,
    /// The most that it waits for the daemon: [`POST_MOST`].
    pub wait: Duration,
    /// How the status line holds the person's command (`child.rs`).
    pub hold: Hold,
    /// Whether it runs inside another status line ([`WITHIN`]).
    pub within: bool,
}

impl Around {
    /// What the status line takes from this process, its environment and the files of the system.
    /// It holds the person's command from its start.
    pub fn here() -> Self {
        Self {
            shell: shell(git_bash(&|name| std::env::var_os(name), &Path::is_file)),
            stamp: hook::stamp(),
            wait: POST_MOST,
            hold: Hold::FromTheStart,
            within: std::env::var_os(WITHIN).is_some(),
        }
    }
}

/// How the status line holds the person's command, so that it ends with the status line
/// (`child.rs`). On macOS and Linux the two are one: the child leads a group of its own from its
/// start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    /// From its start: on Windows the status line puts its own process in the job of the child
    /// before it starts the child. The binary's own command holds its child so.
    FromTheStart,
    /// Once it is made: on Windows the child is put in its job after its start, so that a status
    /// line that a test runs in its own process puts that process in no job.
    OnceMade,
}

/// What became of the reading of one input.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Posted {
    /// The daemon took it.
    Taken,
    /// It is the reading that the daemon took last for its session, and was not posted.
    Same,
    /// The daemon did not take it: none answered, or it refused it.
    NotTaken,
    /// The input is no JSON, or larger than the daemon takes, and was not posted.
    NotRead,
    /// There is no home to post to.
    NoHome,
    /// The status line runs inside another one, which posts the reading.
    Within,
}

/// What one run of the status line did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shown {
    /// What became of the reading.
    pub posted: Posted,
    /// Whether the person's command ran.
    pub ran: bool,
}

/// `hive statusline` in the table of the commands (`crate::cli::COMMANDS`): the shim that setup
/// writes into a profile as `hive statusline --profile <key> [--home <home>]`.
pub const COMMAND: super::words::Command = super::words::Command {
    name: "statusline",
    phase: 1,
    block: "B12",
    kind: Kind::Shim,
    about: "The status line that a harness runs.",
    words: &[
        Word {
            name: "--profile",
            value: Value::Text("key"),
            many: false,
            required: true,
            about: "The key of the profile, as setup wrote it into the status line.",
        },
        Word {
            name: "--home",
            value: Value::Path,
            many: false,
            required: false,
            about: "The home, where setup named one: it stands before HIVE_HOME.",
        },
    ],
    clashes: &[],
    subcommands: &[],
    run: Run::Shim(shim),
};

/// The shim of `hive statusline`: the status line ([`run`]) of the profile that its words name,
/// in the home named after `--home` ([`hook::named_home`]), which stands before the home of the
/// environment, or else in that one. The status line never fails its harness, as the hook does
/// not: words in another form name no profile, and the shim writes nothing and ends with the
/// code 0.
fn shim(words: &[&str], home: Option<&Path>, streams: &mut Streams<'_>) -> ExitCode {
    let (["--profile", profile] | ["--profile", profile, "--home", _]) = words else {
        return ExitCode::SUCCESS;
    };
    let home = hook::named_home(words).or_else(|| home.map(Path::to_owned));
    run(profile, home.as_deref(), streams.input, streams.output)
}

/// Runs the status line of the profile `profile`. It always succeeds.
pub fn run(
    profile: &str,
    home: Option<&Path>,
    input: &mut dyn Read,
    output: &mut dyn Write,
) -> ExitCode {
    child::end_with_this_process();
    let _ = show(profile, home, input, output, &Around::here());
    ExitCode::SUCCESS
}

/// Runs the status line as the module doc says, and says what it did.
pub fn show(
    profile: &str,
    home: Option<&Path>,
    input: &mut dyn Read,
    output: &mut dyn Write,
    around: &Around,
) -> Shown {
    let mut body = Vec::new();
    let read = input
        .take(HOOK_MOST as u64 + 1)
        .read_to_end(&mut body)
        .is_ok();
    if around.within {
        return Shown {
            posted: Posted::Within,
            ran: false,
        };
    }
    let key = ProfileKey::try_from(profile.to_owned()).ok();
    let persons = home
        .zip(key.as_ref())
        .and_then(|(home, key)| chained(&OsFiles, home, key));
    let running = persons
        .and_then(|text| child::Running::start(&around.shell, &text, &body, around.hold).ok());
    let posted = match home {
        None => Posted::NoHome,
        Some(_) if !read || body.len() > HOOK_MOST => Posted::NotRead,
        Some(home) => post(home, profile, &body, around),
    };
    let ran = running.is_some();
    if let Some(running) = running {
        let printed = running.output();
        let _ = output.write_all(&printed);
        let _ = output.flush();
    }
    Shown { posted, ran }
}

/// Posts the reading of `input` to the daemon of `home`, unless the daemon took the same reading
/// of its session last, and keeps its hash once the daemon took it.
fn post(home: &Path, profile: &str, input: &[u8], around: &Around) -> Posted {
    let Ok(status) = serde_json::from_slice::<&RawValue>(input) else {
        return Posted::NotRead;
    };
    let reading = reading(input);
    if let Some((session, hash)) = &reading
        && read_own(&reading_file(home, session), HASH_DIGITS)
            .is_ok_and(|kept| kept == hex(hash).as_bytes())
    {
        return Posted::Same;
    }
    let profile = serde_json::Value::String(profile.to_owned());
    let envelope = format!("{{\"profile\":{profile},\"status\":{}}}", status.get());
    let body: Arc<[u8]> = envelope.into_bytes().into();
    let headers: Vec<(&str, String)> = around
        .stamp
        .iter()
        .map(|stamp| (STAMP, stamp.text()))
        .collect();
    let target = format!("{STATUSLINE}{HARNESS}");
    match hook::post(home, &target, &headers, &body, around.wait) {
        Ok(answered) if answered.status == 200 => {
            if let Some((session, hash)) = reading {
                keep(home, &session, &hash);
            }
            Posted::Taken
        }
        Ok(_) | Err(_) => Posted::NotTaken,
    }
}

/// The harness's id of the session of `input` and the hash of its reading, where the input names
/// its session: the hash of what the reading takes of the input, which is what `StatusInput`
/// reads, in the form that this binary gives it, so that a new binary posts once more.
fn reading(input: &[u8]) -> Option<(String, [u8; 32])> {
    let status: StatusInput = serde_json::from_slice(input).ok()?;
    let session = status.session_id.clone()?;
    let taken = format!("{status:?}");
    Some((session, hmac_sha256(READING_KEY, taken.as_bytes())))
}

/// The name of the file of the reading of the session that the harness names `session`.
fn session_name(session: &str) -> String {
    hex(&hmac_sha256(SESSION_KEY, session.as_bytes())[..16])
}

/// The file of the hash of the last reading that the daemon of `home` took for the session that
/// the harness names `session`.
pub fn reading_file(home: &Path, session: &str) -> PathBuf {
    home.join(READINGS)
        .join(HARNESS)
        .join(session_name(session))
}

/// Keeps `hash` as that of the last reading that the daemon of `home` took for `session`.
fn keep(home: &Path, session: &str, hash: &[u8; 32]) {
    let folder = home.join(READINGS);
    if make_own_folder(home).is_ok()
        && make_own_folder(&folder).is_ok()
        && make_own_folder(&folder.join(HARNESS)).is_ok()
    {
        let _ = write_own(&reading_file(home, session), hex(hash).as_bytes());
    }
}

/// Removes the file of the reading of the session that the harness names `session`: the hook of
/// its end does so.
pub fn forget(home: &Path, session: &str) {
    let _ = std::fs::remove_file(reading_file(home, session));
}

/// `bytes` in hexadecimal digits in lower case.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
