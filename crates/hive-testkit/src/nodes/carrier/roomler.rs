//! Roomler's command line, as a carrier.
//!
//! | The runner asks | The command line | Its answer |
//! |---|---|---|
//! | the nodes | `roomler devices [--org <org>] --page <n> --per-page 100 --json`, page after page until `total_pages` | `{"items":[{"kind","id","name","display_name","os","presence","is_online","overlay_ip","magic_dns_name","magic_dns_fqdn","tags",...}],"total_pages",...}` |
//! | one command | `roomler exec <name> --shell <powershell\|sh> --timeout <seconds> --json -- <command>` | one line `{"node","exit_code","stdout","stderr","truncated","duration_ms","error"}`, and the exit code of the command, or 1 where `error` is set |
//!
//! **One word after `--`.** Roomler joins the words after `--` with spaces and gives the line to
//! the shell of the node, so the runner passes the whole command as one word, which it quoted for
//! that shell itself ([`super::super::shell`]). On this computer the program is started with its
//! words and no shell, by the process layer of the kit. On Windows the program is held to be an
//! `.exe`: the standard library quotes the words of a batch file for `cmd.exe`, which reads them
//! otherwise, so a `.cmd` or `.bat` is refused as [`Failure::NoProgram`]. A program named without a
//! folder is looked for on the path of programs, as `roomler.exe` on Windows.
//!
//! **The time.** `--timeout` is the runner's limit of the step in whole seconds, at least 1 and at
//! most the carrier's own (300 seconds for Roomler). The runner waits for the program the limit and
//! [`MARGIN`], and ends it where it has not answered by then
//! ([`Failure::NoAnswer`]).
//!
//! **Its failures**, read from `error` of the answer, or from the standard error where the program
//! answered with no JSON, by their words. The answers of each failure, in the form and the words
//! of Roomler's command line with invented names, are the fixtures in
//! `crates/hive-testkit/src/nodes/fixtures/carrier/`, which the check of the fixtures holds:
//!
//! | The answer | Is |
//! |---|---|
//! | no JSON, and the program could not reach the service of this computer | [`Failure::NoService`] |
//! | `error` that the node is offline, or not found | [`Failure::Offline`] |
//! | `error` that the node has too many commands | [`Failure::Busy`] |
//! | `error` of a gate: not enabled, no permission, may not originate, a shell or a user that the node does not allow, a display name of two nodes | [`Failure::Refused`] |
//! | `error` that the command timed out on the node, or that the node did not answer within its time, after which the command may have run | [`Failure::TimedOut`] |
//! | anything else that is no answer of this form | [`Failure::Unread`] |
//!
//! The words of each are in one table, [`WORDS`], which a test holds to the fixtures, and from
//! which the fake carrier answers.
//!
//! **What a command that ran gave.** An answer with no `error` and an `exit_code` is the command's
//! answer, [`Ran`], whatever its code. The exit code of the program is the command's then, and the
//! runner reads the JSON and not the code.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use super::bounded;
use super::{Carrier, Device, Failure, MARGIN, Ran, Target};
use crate::nodes::landscape::CarrierSettings;

/// The words of the carrier's errors that say each failure, as Roomler's command line writes them,
/// each a part of its message, compared without case. The first of each failure is the one that
/// the fake carrier answers with, whole: `timed out after` with the limit in milliseconds, as
/// `timed out after 30000ms`.
pub const WORDS: &[(&str, &str)] = &[
    (
        "roomler daemon not running (is the service started?)",
        "no_service",
    ),
    ("talking to the roomler daemon", "no_service"),
    ("timed out after", "timed_out"),
    ("no answer from the device within", "timed_out"),
    ("device is offline", "offline"),
    ("no device named", "offline"),
    ("too many commands for this device", "busy"),
    ("remote execution is not enabled on this device", "refused"),
    (
        "remote execution is disabled for this organization",
        "refused",
    ),
    (
        "remote execution is disabled on the device itself",
        "refused",
    ),
    ("exec_device permission", "refused"),
    ("does not allow remote execution by you", "refused"),
    ("does not allow that shell", "refused"),
    ("not permitted to originate remote execution", "refused"),
    ("did not approve the command", "refused"),
    ("requires windows commands to run as system", "refused"),
    ("runs commands as the signed-in user", "refused"),
    ("runs commands as the person at its screen", "refused"),
    ("predates fleet rpc", "refused"),
    ("is the display name of", "refused"),
];

/// The names of the failures in [`WORDS`], each with the failure that it is for words `said`.
pub fn failure_named(name: &str, said: &str) -> Option<Failure> {
    let said = said.trim().to_owned();
    match name {
        "no_service" => Some(Failure::NoService(said)),
        "offline" => Some(Failure::Offline),
        "busy" => Some(Failure::Busy),
        "refused" => Some(Failure::Refused(said)),
        "timed_out" => Some(Failure::TimedOut),
        _ => None,
    }
}

/// The failure that the words `said` of the carrier are, by [`WORDS`].
pub fn failure_of(said: &str) -> Option<Failure> {
    let lower = said.to_lowercase();
    WORDS
        .iter()
        .find(|(words, _)| lower.contains(&words.to_lowercase()))
        .and_then(|(_, name)| failure_named(name, said))
}

/// The most of the answer of one command that the runner reads: Roomler's own bound of the output
/// of a command is 1 MiB, which JSON may write at six bytes for one.
pub const ANSWER_MOST: usize = 8 * 1024 * 1024;

/// The most nodes on one page of `roomler devices`, the most that its server gives.
pub const PER_PAGE: u64 = 100;

/// The most pages that the runner reads, far past any organisation of a person.
pub const PAGES_MOST: u64 = 1000;

/// The wait for one page of the nodes.
pub const LIST_WAIT: Duration = Duration::from_secs(60);

/// Roomler's command line.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Roomler {
    /// The program, by its full path.
    pub program: PathBuf,
    /// The organisation, where the landscape names one.
    pub org: Option<String>,
    /// Its longest limit for one command.
    pub limit: Duration,
    /// Variables set for the program beside those of this process: none for Roomler's own, and the
    /// world of the fake carrier in a test ([`super::fake::World::carrier`]).
    pub vars: Vec<(OsString, OsString)>,
}

impl Roomler {
    /// The carrier of a landscape: its program found on the path of programs where it is no full
    /// path, and refused where it is a script.
    pub fn of(settings: &CarrierSettings) -> Result<Self, Failure> {
        Ok(Roomler {
            program: find(&settings.program, std::env::var_os("PATH").as_deref())?,
            org: settings.org.clone(),
            limit: Duration::from_secs(settings.limit_s),
            vars: Vec::new(),
        })
    }

    /// The words of `roomler exec` for one command.
    pub fn exec_words(&self, target: &Target<'_>, command: &str, limit: Duration) -> Vec<String> {
        vec![
            "exec".to_owned(),
            target.name.to_owned(),
            "--shell".to_owned(),
            target.shell.name().to_owned(),
            "--timeout".to_owned(),
            self.seconds(limit).to_string(),
            "--json".to_owned(),
            "--".to_owned(),
            command.to_owned(),
        ]
    }

    /// The words of `roomler devices` for one page.
    pub fn devices_words(&self, page: u64) -> Vec<String> {
        let mut words = vec!["devices".to_owned()];
        if let Some(org) = &self.org {
            words.extend(["--org".to_owned(), org.clone()]);
        }
        words.extend([
            "--page".to_owned(),
            page.to_string(),
            "--per-page".to_owned(),
            PER_PAGE.to_string(),
            "--json".to_owned(),
        ]);
        words
    }

    /// A limit in the whole seconds of `--timeout`: rounded up, at least 1, at most the carrier's.
    fn seconds(&self, limit: Duration) -> u64 {
        let most = self.limit.as_secs().max(1);
        limit
            .as_secs()
            .saturating_add(u64::from(limit.subsec_nanos() > 0))
            .clamp(1, most)
    }

    /// Reads the answer of `roomler exec --json`, with the program's exit code and standard error.
    pub fn read_exec(answer: &str, code: Option<i32>, errors: &str) -> Result<Ran, Failure> {
        let Some(code) = code else {
            return Err(Failure::NoAnswer);
        };
        let trimmed = answer.trim();
        if trimmed.is_empty() {
            return Err(failure_of(errors).unwrap_or_else(|| {
                Failure::Unread(format!(
                    "the program answered nothing, with the code {code}: {}",
                    first_line(errors)
                ))
            }));
        }
        let read: ExecAnswer = serde_json::from_str(trimmed).map_err(|error| {
            Failure::Unread(format!(
                "the answer is no JSON of `roomler exec --json` ({error}), with the code {code}"
            ))
        })?;
        if let Some(error) = read.error {
            return Err(failure_of(&error).unwrap_or(Failure::Unread(error)));
        }
        match read.exit_code {
            Some(code) => Ok(Ran {
                code,
                output: read.stdout,
                errors: read.stderr,
                truncated: read.truncated,
                took_ms: read.duration_ms,
            }),
            None => Err(Failure::Unread(
                "the answer holds neither an exit code nor an error".to_owned(),
            )),
        }
    }

    /// Reads one page of `roomler devices --json`: its devices and the number of pages.
    pub fn read_devices(answer: &str) -> Result<(Vec<Device>, u64), Failure> {
        let page: DevicesAnswer = serde_json::from_str(answer.trim()).map_err(|error| {
            Failure::Unread(format!(
                "the answer is no JSON of `roomler devices --json`: {error}"
            ))
        })?;
        let devices = page
            .items
            .into_iter()
            .map(|item| {
                let aliases = [
                    item.display_name,
                    item.overlay_ip,
                    item.overlay_node_id,
                    item.magic_dns_name,
                    item.magic_dns_fqdn,
                ]
                .into_iter()
                .flatten()
                .filter(|alias| !alias.trim().is_empty())
                .collect();
                Device {
                    id: item.id.unwrap_or_default(),
                    name: item.name.unwrap_or_default(),
                    aliases,
                    os: item.os.unwrap_or_default(),
                    online: item.is_online.unwrap_or(false),
                    tags: item.tags.unwrap_or_default(),
                    this: item.is_self.unwrap_or(false),
                }
            })
            .collect();
        Ok((devices, page.total_pages.unwrap_or(1)))
    }

    /// The limit that [`Carrier::run`] gives the carrier for a command with `limit`, never above
    /// the carrier's own, and its wait for the answer: [`answer_wait`] of that limit.
    pub fn bounds(&self, limit: Duration) -> (Duration, Duration) {
        let limit = limit.min(self.limit);
        (limit, answer_wait(limit))
    }

    /// Runs `command` as [`Carrier::run`] does, with `limit` as its limit on the node, and waits
    /// `wait` for the program to answer before it ends it as [`Failure::NoAnswer`]:
    /// [`answer_wait`] of the limit, which a test of the end of a stalled carrier makes short.
    pub fn run_waiting(
        &self,
        target: &Target<'_>,
        command: &str,
        limit: Duration,
        wait: Duration,
    ) -> Result<Ran, Failure> {
        let words = self.exec_words(target, command, limit);
        let (code, answer, errors) = self.call(&words, wait)?;
        Self::read_exec(&answer, code, &errors)
    }

    /// Runs the program with `words` within `wait`, and gives its exit code, its output and its
    /// errors as text.
    fn call(
        &self,
        words: &[String],
        wait: Duration,
    ) -> Result<(Option<i32>, String, String), Failure> {
        let mut command = Command::new(&self.program);
        command.args(words);
        command.envs(self.vars.iter().map(|(name, value)| (name, value)));
        let ran = bounded::run("roomler", command, None, wait, ANSWER_MOST).map_err(|error| {
            Failure::NoProgram(format!(
                "the program {} did not run: {error}",
                self.program.display()
            ))
        })?;
        Ok((
            ran.code,
            String::from_utf8_lossy(&ran.output).into_owned(),
            String::from_utf8_lossy(&ran.errors).into_owned(),
        ))
    }
}

impl Carrier for Roomler {
    fn devices(&self) -> Result<Vec<Device>, Failure> {
        let mut devices = Vec::new();
        let mut page = 1;
        loop {
            let (code, answer, errors) = self.call(&self.devices_words(page), LIST_WAIT)?;
            let Some(code) = code else {
                return Err(Failure::NoAnswer);
            };
            if answer.trim().is_empty() || code != 0 {
                return Err(failure_of(&errors).unwrap_or_else(|| {
                    Failure::Unread(format!(
                        "the list of the nodes failed with the code {code}: {}",
                        said(&errors, &answer)
                    ))
                }));
            }
            let (items, pages) = Self::read_devices(&answer).map_err(|failure| match failure {
                Failure::Unread(why) => {
                    Failure::Unread(format!("{why}. It said: {}", said(&errors, &answer)))
                }
                other => other,
            })?;
            devices.extend(items);
            if page >= pages.min(PAGES_MOST) {
                return Ok(devices);
            }
            page += 1;
        }
    }

    fn run(&self, target: &Target<'_>, command: &str, limit: Duration) -> Result<Ran, Failure> {
        let (limit, wait) = self.bounds(limit);
        self.run_waiting(target, command, limit, wait)
    }

    fn limit(&self) -> Duration {
        self.limit
    }
}

/// The runner's wait for the answer of a command with `limit` on the node: the limit and
/// [`MARGIN`], for the carrier's transport both ways.
pub fn answer_wait(limit: Duration) -> Duration {
    limit.saturating_add(MARGIN)
}

/// The first line of a text, for a failure.
fn first_line(text: &str) -> &str {
    text.trim().lines().next().unwrap_or("")
}

/// What a program that did not answer as asked said: the first line of its errors, or of its output
/// where it wrote no errors.
fn said<'a>(errors: &'a str, answer: &'a str) -> &'a str {
    match first_line(errors) {
        "" => first_line(answer),
        line => line,
    }
}

/// One answer of `roomler exec --json`.
#[derive(Deserialize)]
struct ExecAnswer {
    #[serde(default)]
    exit_code: Option<i32>,
    #[serde(default)]
    stdout: String,
    #[serde(default)]
    stderr: String,
    #[serde(default)]
    truncated: bool,
    #[serde(default)]
    duration_ms: u64,
    #[serde(default)]
    error: Option<String>,
}

/// One page of `roomler devices --json`. A key that a newer carrier adds is read past, and a value
/// that it sends as `null` is none.
#[derive(Deserialize)]
struct DevicesAnswer {
    #[serde(default)]
    items: Vec<DeviceAnswer>,
    #[serde(default)]
    total_pages: Option<u64>,
}

/// One device of a page.
#[derive(Deserialize)]
struct DeviceAnswer {
    id: Option<String>,
    name: Option<String>,
    display_name: Option<String>,
    os: Option<String>,
    is_online: Option<bool>,
    overlay_ip: Option<String>,
    overlay_node_id: Option<String>,
    magic_dns_name: Option<String>,
    magic_dns_fqdn: Option<String>,
    tags: Option<Vec<String>>,
    is_self: Option<bool>,
}

/// The program of a carrier: `program` itself where it names a folder, and otherwise the first of
/// its name on the path of programs `path`, as `<name>.exe` on Windows. A program of Windows that is
/// no `.exe` is refused, a script by name.
pub fn find(program: &Path, path: Option<&OsStr>) -> Result<PathBuf, Failure> {
    let windows = cfg!(windows);
    let ending = program
        .extension()
        .map(|ending| ending.to_string_lossy().to_lowercase());
    if windows && matches!(ending.as_deref(), Some("cmd" | "bat")) {
        return Err(Failure::NoProgram(format!(
            "the carrier's program {} is a script, which the runner does not start: name its .exe",
            program.display()
        )));
    }
    let bare = program.components().count() == 1 && !program.is_absolute();
    let found = if bare {
        let file: OsString = if windows && ending.as_deref() != Some("exe") {
            let mut file = program.as_os_str().to_owned();
            file.push(".exe");
            file
        } else {
            program.as_os_str().to_owned()
        };
        let folders: Vec<PathBuf> = path
            .map(|path| std::env::split_paths(path).collect())
            .unwrap_or_default();
        if let Some(found) = folders
            .iter()
            .map(|folder| folder.join(&file))
            .find(|candidate| candidate.is_file())
        {
            found
        } else {
            let script = windows
                && folders.iter().any(|folder| {
                    ["cmd", "bat"]
                        .iter()
                        .any(|ending| folder.join(program).with_extension(ending).is_file())
                });
            return Err(Failure::NoProgram(if script {
                format!(
                    "the carrier's program {} is only a script on the path of programs, which the runner does not start: name its .exe",
                    program.display()
                )
            } else {
                format!(
                    "the carrier's program {} is not on the path of programs",
                    program.display()
                )
            }));
        }
    } else {
        program.to_path_buf()
    };
    if !found.is_file() {
        return Err(Failure::NoProgram(format!(
            "the carrier's program {} is no file",
            found.display()
        )));
    }
    if windows
        && found
            .extension()
            .is_none_or(|ending| !ending.eq_ignore_ascii_case("exe"))
    {
        return Err(Failure::NoProgram(format!(
            "the carrier's program {} is no .exe, which the runner starts alone on Windows",
            found.display()
        )));
    }
    Ok(found)
}
