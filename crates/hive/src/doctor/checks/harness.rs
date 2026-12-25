//! The checks of the harness: `harness` and `hooks`. They read the settings of a profile, and
//! write nothing.
//!
//! - `harness`: `claude` on the path, or else where its own installer puts it ([`INSTALLED`]), run
//!   with `--version` in a child. Its version, the first word
//!   of its output that starts with a digit, read by `hive_claude::versions::reported`, inside a
//!   range of `hive_claude::versions::tested` is a `pass`; outside them a `warn` that names the
//!   tested versions and what such a version means: Hive observes its sessions as those of every
//!   other, so nothing is to be done for the sessions of the person, and it asks nothing in one that
//!   it launched, so no rule, no router and no budget holds a worker there; a `claude` that is not
//!   on the path is a `warn`, and so is no `claude` at all, since the hooks wait for the day it is
//!   installed; a `claude` that does not answer is a `fail`, and so is one whose answer names no
//!   version. `skip` where this build names no tested version. Whatever its version, a `warn` says how often a hook
//!   said that Claude Code does not name its process, for [`SAID_FOR_MS`] after the last of them: Hive does not know
//!   such a session, and refuses what a terminal sends to it.
//! - `hooks`: what turns Hive's hooks off, then each profile. `disableAllHooks` that is `true` in
//!   the managed settings that the doctor can read, in a profile's `settings.json`, or in the
//!   project's `.claude/settings.json` and `.claude/settings.local.json` of the folder that the
//!   doctor runs in, is a `fail` that names the file, and so is `allowManagedHooksOnly` in the
//!   managed settings. A project's settings whose `statusLine` takes the place of Hive's are a
//!   `warn` that names the file. A profile is no project: in the user's home folder, where a
//!   terminal starts, the `.claude/settings.json` is the profile's own, and is read as that alone.
//!   In each profile, every point of
//!   `hive_claude::hooks::point::HookPoint::READ` (by its name, as `crate::setup::joins::read_points`
//!   gives them) holds a handler that
//!   `hive_claude::setup::is_hives_own_handler` takes as Hive's, naming the installed program and this
//!   home (`fail` where one is missing or names another program or home: `hive setup`); the status
//!   line is Hive's (`hive_claude::setup::is_hives_own_status_line`), or another that the person chose
//!   (`warn`). A managed or project settings file that cannot be opened, read or parsed, or that
//!   holds more than [`SETTINGS_MOST`] bytes, is a `fail` that names the file and the error, as a
//!   profile's own is: what it holds may turn the hooks off. A profile without one entry of Hive's
//!   is a `fail` that says `hive setup claude`, since Hive sees no session there. A profile whose
//!   folder is not there is a `fail` where Claude Code is installed, which makes the folder as it
//!   first runs, and a `warn` where it is not. `skip` where the person passed `--no-harness` to
//!   setup, and where this build names no point.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hive_claude::setup::HOME_WORD;
use hive_claude::versions::{reported, tested};
use hive_core::place::System;
use serde_json::Value;

use super::{Given, is_the, on_path, runnable};
use crate::daemon::watch::{Nameless, nameless};
use crate::doctor::machine::{CHILD_MOST, Machine};
use crate::doctor::report::{Check, Findings, Id, State};
use crate::setup::harness::{
    Again, CONFIG_VAR, Call, Known, first, named as named_words, parsed, profiles, standing,
    typed_names,
};
// The points of the hooks and the tests of a handler and of a status line are read as setup reads
// them.
use crate::setup::joins::read_points;

/// How long after the last hook that said that Claude Code does not name its process the check `harness` says so: a
/// week, so that one such session is not said for ever.
pub const SAID_FOR_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// The program of Claude Code on the path.
pub const CLAUDE: &str = "claude";

/// The folder below the user's into which the installer of Claude Code puts the program, on every
/// system. On Windows that installer leaves the path as it is, and says to add the folder by hand.
pub const INSTALLED: [&str; 2] = [".local", "bin"];

/// The program of Claude Code, and whether the path finds it: the first on the path, or else the
/// one that its installer put below the user's folder.
pub fn claude(machine: &dyn Machine) -> Option<(PathBuf, bool)> {
    if let Some(program) = on_path(machine, CLAUDE) {
        return Some((program, true));
    }
    let name = match machine.system() {
        System::Windows => format!("{CLAUDE}.exe"),
        System::MacOs | System::Linux => CLAUDE.to_owned(),
    };
    let program = INSTALLED
        .iter()
        .fold(machine.user()?, |folder, part| folder.join(part))
        .join(name);
    runnable(&program).then_some((program, false))
}

/// The file of the settings of a profile and of a project.
pub const SETTINGS: &str = "settings.json";

/// The file of a project's own settings that it does not share.
pub const LOCAL_SETTINGS: &str = "settings.local.json";

/// The folder of a project's settings.
pub const PROJECT: &str = ".claude";

/// The most bytes of a settings file that the doctor reads.
pub const SETTINGS_MOST: u64 = 4 * 1024 * 1024;

/// The versions of Claude Code that this build was tested against: the first and the last of each
/// range, in the order of the ranges.
pub fn tested_versions() -> Vec<(String, String)> {
    tested()
        .iter()
        .map(|range| (range.first.to_string(), range.last.to_string()))
        .collect()
}

/// The check `harness`.
pub fn harness(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let ranges = tested();
    if ranges.is_empty() {
        return Check::skip(
            Id::Harness,
            "this build names no version of Claude Code that it was tested against",
        );
    }
    let Some((program, found_by_path)) = claude(given.machine) else {
        return Check::warn(
            Id::Harness,
            "Claude Code is not on the path: Hive's hooks wait for the day it is installed",
            format!(
                "{}; where it is installed, put its folder on the path",
                first(&[], None)
            ),
        );
    };
    let ran = match given
        .machine
        .run(&program, &["--version".into()], &[], b"", CHILD_MOST)
    {
        Ok(ran) => ran,
        Err(error) => {
            return Check::fail(
                Id::Harness,
                format!("{} did not run: {error}", program.display()),
                "run claude --version, and install Claude Code again where it does not answer",
            );
        }
    };
    if ran.code != Some(0) {
        let how = ran.code.map_or_else(
            || format!("did not end within {} s", CHILD_MOST.as_secs()),
            |code| format!("ended with {code}"),
        );
        return Check::fail(
            Id::Harness,
            format!("{} --version {how}", program.display()),
            "run claude --version, and install Claude Code again where it does not answer",
        );
    }
    let text = String::from_utf8_lossy(&ran.output);
    let version = text
        .split_whitespace()
        .filter(|word| word.starts_with(|first: char| first.is_ascii_digit()))
        .find_map(|word| reported(Some(word)));
    let names: Vec<String> = tested_versions()
        .into_iter()
        .map(|(first, last)| {
            if first == last {
                first
            } else {
                format!("{first} to {last}")
            }
        })
        .collect();
    let Some(version) = version else {
        return Check::fail(
            Id::Harness,
            format!(
                "the version of claude cannot be read: claude --version said {:?}",
                text.trim().chars().take(120).collect::<String>()
            ),
            "run claude --version, and install Claude Code again where it says no version",
        );
    };
    let mut findings = Findings::of(Id::Harness);
    if ranges.iter().any(|range| range.holds(&version)) {
        findings.pass(format!(
            "Claude Code {version} is a version that Hive was tested against"
        ));
    } else {
        findings.warn(
            format!(
                "Claude Code {version} is not among the versions that Hive was tested against ({}). Hive observes its sessions as those of every other version and steers nothing in them: in one that Hive launched, no rule, no router and no budget holds a worker",
                names.join(", ")
            ),
            "nothing is to be done for the sessions that you start yourself; for those that Hive launches, install a tested version, and stop one by hand that is to spend no more",
        );
    }
    let Nameless { hooks, last } = nameless(&given.home);
    let since = (given.machine.clock().now().unix_millis()).saturating_sub(SAID_FOR_MS);
    if let Some(last) = last.filter(|last| last.unix_millis() > since) {
        findings.warn(
            format!(
                "hooks said {hooks} times that Claude Code does not name its process, the last time at {last}: Hive does not know such a session, and refuses an answer and a prompt that a terminal sends to it"
            ),
            "answer such a session in the web UI, which hive open opens; where each new session does so, install a tested version of Claude Code",
        );
    }
    if !found_by_path {
        let folder = program.parent().unwrap_or(&program).display();
        findings.warn(
            format!("its folder {folder} is not on the path, so a terminal does not find claude"),
            format!("put {folder} on the path, and open a new terminal"),
        );
    }
    findings.check()
}

/// Whether the folder `.claude` in `here` is a profile of the person: one that the checks read, one
/// of the record, or the one of the environment, which is the one of the user's folder where no
/// variable names another. Where one does, the harness reads the one of the user's folder as the
/// settings of a project. Two spellings of a folder, and a folder reached through a link, are one.
fn is_profile(given: &Given<'_>, folder: &Path) -> bool {
    let recorded = given
        .record
        .as_ref()
        .map_or(&[][..], |record| record.profiles());
    given
        .profiles
        .iter()
        .chain(recorded)
        .cloned()
        .chain(usual(given.machine))
        .any(|profile| is_the(&profile, folder))
}

/// The profile that the environment names, or the one of the user's folder: the one that
/// `hive setup claude` sets up without more words. `None` where neither is known.
pub fn usual(machine: &dyn Machine) -> Option<PathBuf> {
    let user = machine.user();
    let named = machine
        .var(CONFIG_VAR)
        .is_some_and(|folder| !folder.is_empty());
    (named || user.is_some())
        .then(|| profiles(&[], &|name| machine.var(name), &user.unwrap_or_default()))
        .and_then(|profiles| profiles.into_iter().next())
}

/// The words after `hive setup` and `hive setup claude` that name `profile`: none where the
/// commands take it by themselves.
fn words_of(given: &Given<'_>, profile: &Path) -> String {
    if usual(given.machine).is_some_and(|usual| is_the(&usual, profile)) {
        String::new()
    } else {
        named_words(profile)
    }
}

/// A settings file as JSON: `None` where there is none, and the error where it does not read.
fn settings(file: &Path) -> Option<Result<Value, String>> {
    let bytes = match fs::metadata(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return None,
        Err(error) => return Some(Err(error.to_string())),
        Ok(metadata) if metadata.len() > SETTINGS_MOST => {
            return Some(Err(format!("it holds more than {SETTINGS_MOST} bytes")));
        }
        Ok(_) => fs::read(file),
    };
    Some(
        bytes
            .map_err(|error| error.to_string())
            .and_then(|bytes| parsed(&bytes).map_err(|error| error.to_string())),
    )
}

/// Whether a member of the settings is `true`.
fn is_true(settings: &Value, key: &str) -> bool {
    settings.get(key).and_then(Value::as_bool) == Some(true)
}

/// The check `hooks`.
pub fn hooks(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let machine = given.machine;
    if given.profiles.is_empty() {
        let not_asked = given
            .record
            .as_ref()
            .is_some_and(|record| record.harness_asked == Some(false));
        return if not_asked {
            Check::skip(
                Id::Hooks,
                "setup was run with --no-harness, so Hive sees no session of Claude Code: hive setup claude sets a profile up",
            )
        } else {
            Check::warn(
                Id::Hooks,
                "the user's folder is not known, so neither is the profile of Claude Code",
                "set HOME (USERPROFILE on Windows), or name the profile with --config-dir",
            )
        };
    }
    let mut findings = Findings::of(Id::Hooks);
    for file in machine.managed_settings() {
        match settings(&file) {
            None => {}
            Some(Ok(managed)) => {
                for key in ["disableAllHooks", "allowManagedHooksOnly"] {
                    if is_true(&managed, key) {
                        findings.fail(
                            format!("the managed settings {} set {key}, which keeps Hive's hooks from running", file.display()),
                            "ask the administrator of the machine to allow the hooks of the user",
                        );
                    }
                }
            }
            Some(Err(error)) => findings.fail(
                format!(
                    "the managed settings {} cannot be read: {error}. They may turn Hive's hooks off",
                    file.display()
                ),
                "ask the administrator of the machine to mend the file, or to let the user read it",
            ),
        }
    }
    // The files that are said already to turn every hook off.
    let mut off = Vec::new();
    if let Ok(here) = machine.here() {
        let folder = here.join(PROJECT);
        // The settings of a profile are read below as the profile's. A `settings.local.json` is
        // no file of a profile: the harness reads one for the sessions of its folder alone.
        let names = if is_profile(given, &folder) {
            &[LOCAL_SETTINGS][..]
        } else {
            &[SETTINGS, LOCAL_SETTINGS][..]
        };
        // Where the variable names another profile, the harness reads the one of the user's folder
        // here as the settings of a project. It is the user's own all the same: its status line is
        // no project's, and hooks that it turns off are off.
        let users = machine
            .user()
            .is_some_and(|user| is_the(&user.join(PROJECT), &folder));
        let whose = if users { "the user's" } else { "the project's" };
        for name in names {
            let file = folder.join(name);
            let project = match settings(&file) {
                None => continue,
                Some(Ok(project)) => project,
                Some(Err(error)) => {
                    findings.fail(
                        format!(
                            "{whose} {} cannot be read: {error}. It may turn every hook off",
                            file.display()
                        ),
                        format!("mend the JSON of {}, or take the file out", file.display()),
                    );
                    continue;
                }
            };
            if is_true(&project, "disableAllHooks") {
                off.push(file.clone());
                findings.fail(
                    format!(
                        "{whose} {} turns every hook off (disableAllHooks)",
                        file.display()
                    ),
                    format!("take disableAllHooks out of {}", file.display()),
                );
            }
            let own = project.get("statusLine").is_some_and(|line| {
                !line
                    .get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|line| Known::default().runs_in_line(line))
            });
            if own && !users {
                findings.warn(
                    format!("the project's {} sets a status line of its own, which takes the place of Hive's in that project", file.display()),
                    format!("take statusLine out of {}, where the project does not need its own", file.display()),
                );
            }
        }
    }
    if read_points().next().is_none() {
        if findings.state() == State::Pass {
            return Check::skip(
                Id::Hooks,
                "this build names no point of Claude Code whose hook it checks",
            );
        }
        return findings.check();
    }
    let program = given.program().ok();
    for profile in &given.profiles {
        profile_hooks(given, profile, program.as_deref(), &off, &mut findings);
    }
    for profile in &given.beside {
        let mut beside = Findings::of(Id::Hooks);
        profile_hooks(given, profile, program.as_deref(), &off, &mut beside);
        findings.milder(beside);
    }
    let looked = given.profiles.len() + given.beside.len();
    findings.pass(format!(
        "{looked} {} of Claude Code looked at",
        if looked == 1 { "profile" } else { "profiles" }
    ));
    findings.check()
}

/// The findings of one profile's settings.
fn profile_hooks(
    given: &Given<'_>,
    profile: &Path,
    program: Option<&Path>,
    off: &[PathBuf],
    findings: &mut Findings,
) {
    let file = profile.join(SETTINGS);
    let words = words_of(given, profile);
    if !profile.is_dir() {
        // `hive setup claude` refuses a folder that is not there: Claude Code makes it.
        if claude(given.machine).is_some() {
            let variable = if words.is_empty() {
                String::new()
            } else {
                format!(" with {CONFIG_VAR} set to that folder")
            };
            findings.fail(
                format!(
                    "Claude Code is installed and has not made its folder {} yet, so Hive's hooks are not set and Hive sees no session",
                    profile.display()
                ),
                format!("run claude once{variable}, which makes the folder, and then run hive setup claude{words}"),
            );
        } else {
            findings.warn(
                format!(
                    "no Claude Code is here yet, neither its program nor its folder {}: Hive sees no session until it is installed and Hive's hooks are set",
                    profile.display()
                ),
                if words.is_empty() {
                    first(&[], None)
                } else {
                    first(&[profile.to_path_buf()], None)
                },
            );
        }
        return;
    }
    let profile_settings = match settings(&file) {
        None => Value::Null,
        Some(Err(error)) => {
            findings.fail(
                format!("{} does not read as JSON: {error}", file.display()),
                format!(
                    "mend the JSON of {}, and run hive doctor again",
                    file.display()
                ),
            );
            return;
        }
        Some(Ok(value)) => value,
    };
    // What setup would be refused for comes before each advice to run it.
    let call = Call {
        program: program.unwrap_or(Path::new("hive")).to_path_buf(),
        prefix: None,
        home: None,
        words: Again::default(),
    };
    let standing = standing(profile, &given.home, given.machine.user().as_deref(), &call);
    let advised = |setup: String| match &standing {
        Some(why) => format!("{why}, and then {setup}"),
        None => setup,
    };
    if is_true(&profile_settings, "disableAllHooks") && !off.contains(&file) {
        findings.fail(
            format!("{} turns every hook off (disableAllHooks)", file.display()),
            format!("take disableAllHooks out of {}", file.display()),
        );
    }
    let known = Known::of(&given.home, profile, program.unwrap_or(Path::new("hive")));
    let mut missing = Vec::new();
    let mut programs = Vec::new();
    let mut homes = Vec::new();
    for point in read_points() {
        let handlers: Vec<&Value> = profile_settings
            .get("hooks")
            .and_then(|hooks| hooks.get(point))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|group| group.get("hooks").and_then(Value::as_array))
            .flatten()
            .filter(|handler| known.runs_in_hook(handler))
            .collect();
        if handlers.is_empty() {
            missing.push(point);
        }
        for handler in handlers {
            let (named, home) = named(handler);
            if let (Some(named), Some(program)) = (&named, program)
                && !is_the(named, program)
                && !programs.contains(named)
            {
                programs.push(named.clone());
            }
            if !names_home(given, home.as_deref()) && !homes.contains(&home) {
                homes.push(home);
            }
        }
    }
    let status_line = profile_settings
        .get("statusLine")
        .and_then(|line| line.get("command"))
        .and_then(Value::as_str);
    if missing.len() == read_points().count()
        && !status_line.is_some_and(|line| known.runs_in_line(line))
    {
        findings.fail(
            format!(
                "{} holds none of Hive's hooks: Hive sees no session of Claude Code there",
                file.display()
            ),
            format!("set them with hive setup claude{words}"),
        );
        return;
    }
    if !missing.is_empty() {
        findings.fail(
            format!(
                "{} lacks Hive's hook at {}",
                file.display(),
                missing.join(", ")
            ),
            advised(format!("set it with hive setup{words}")),
        );
    }
    if !programs.is_empty() {
        let names: Vec<String> = programs
            .iter()
            .map(|named| named.display().to_string())
            .collect();
        findings.fail(
            format!(
                "Hive's hooks in {} name another program: {}",
                file.display(),
                names.join(", ")
            ),
            advised(format!(
                "run hive setup{words} again, which names the installed program"
            )),
        );
    }
    if !homes.is_empty() {
        let names: Vec<String> = homes
            .iter()
            .map(|home| {
                home.as_ref().map_or_else(
                    || "the default home".to_owned(),
                    |home| home.display().to_string(),
                )
            })
            .collect();
        findings.fail(
            format!(
                "Hive's hooks in {} name another home than {}: {}",
                file.display(),
                given.home.display(),
                names.join(", ")
            ),
            advised(format!("run hive setup{words} again under this home")),
        );
    }
    match status_line {
        Some(command) if known.runs_in_line(command) => {}
        Some(_) => findings.warn(
            format!("the status line of {} is not Hive's: Hive does not learn the profile of a session there", file.display()),
            format!("run hive setup{words} again, which runs the person's status line inside Hive's"),
        ),
        None => findings.fail(
            format!("{} has no status line: Hive does not learn the profile of a session there", file.display()),
            format!("set it with hive setup{words}"),
        ),
    }
    if !findings.failed() {
        let whole = status_line.is_some_and(|line| known.runs_in_line(line));
        findings.pass(format!(
            "{} holds Hive's hooks{}",
            file.display(),
            if whole { " and status line" } else { "" }
        ));
    }
}

/// The program and the home that a handler of Hive's names: its `command`, and the word after
/// `--home` in its `args`. Without `args` a shell reads the `command`, and both stand in it, in
/// quotes where the person wrote some.
fn named(handler: &Value) -> (Option<PathBuf>, Option<PathBuf>) {
    let command = handler.get("command").and_then(Value::as_str);
    let Some(args) = handler.get("args").and_then(Value::as_array) else {
        return command
            .and_then(typed_names)
            .map_or((command.map(PathBuf::from), None), |(program, home)| {
                (Some(PathBuf::from(program)), home.map(PathBuf::from))
            });
    };
    let words: Vec<&str> = args.iter().filter_map(Value::as_str).collect();
    let home = words
        .windows(2)
        .find(|pair| pair[0] == HOME_WORD)
        .map(|pair| PathBuf::from(pair[1]));
    (command.map(PathBuf::from), home)
}

/// Whether the home that a hook names is the home of the doctor: none for the default home, and
/// this home otherwise.
fn names_home(given: &Given<'_>, named: Option<&Path>) -> bool {
    let default = given
        .machine
        .user()
        .is_some_and(|user| is_the(&user.join(".hive"), &given.home));
    match named {
        None => default,
        Some(named) => is_the(named, &given.home),
    }
}

#[cfg(test)]
mod tests {
    use hive_core::id::{RANDOM_BYTES, SessionId};
    use hive_core::time::Timestamp;
    use serde_json::json;

    use super::*;
    use crate::daemon::diagnostics::Diagnostics;
    use crate::daemon::watch::{Start, Watched};
    use crate::doctor::testing::Fake;

    /// A folder of one test, removed at its end.
    struct Folder(PathBuf);

    impl Folder {
        fn new(word: &str) -> Self {
            let folder = std::env::temp_dir()
                .join(format!("hive-doctor-harness-{word}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("the folder of the test");
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The settings of a profile as setup writes them: Hive's hook at every point that the
    /// adapter reads, naming `program` and `home`, and Hive's status line.
    fn set_up(program: &Path, home: &Path) -> Value {
        let mut hooks = serde_json::Map::new();
        for point in read_points() {
            hooks.insert(
                point.to_owned(),
                json!([{"hooks": [{
                    "type": "command",
                    "command": program,
                    "args": ["hook", "claude-code", HOME_WORD, home],
                    "timeout": 5,
                }]}]),
            );
        }
        json!({
            "hooks": hooks,
            "statusLine": {
                "type": "command",
                "command": format!("{} statusline --profile 0123456789abcdef --home {}", program.display(), home.display()),
            },
        })
    }

    /// A machine and a profile in the folder of a test, with the settings `settings`.
    fn with_profile(folder: &Path, settings: &Value) -> (Fake, PathBuf) {
        let profile = folder.join("profile");
        fs::create_dir_all(&profile).expect("the profile");
        fs::write(profile.join(SETTINGS), settings.to_string()).expect("the settings");
        let mut machine = Fake::in_folder(folder);
        machine.here = folder.join("project");
        (machine, profile)
    }

    #[test]
    fn only_the_word_of_the_person_skips_the_hooks() {
        let folder = Folder::new("no-profile");
        let machine = Fake::in_folder(&folder.0);
        let mut given = machine.given(&folder.0);
        let mut record = crate::doctor::testing::record(&folder.0.join("hive"));
        given.record = Some(record.clone());
        let asked = hooks(&given, &[]);
        assert_eq!(asked.state, State::Skip, "{asked:?}");
        assert!(asked.says.contains("--no-harness"), "{asked:?}");
        for said in [None, Some(true)] {
            record.harness_asked = said;
            given.record = Some(record.clone());
            let unknown = hooks(&given, &[]);
            assert_eq!(unknown.state, State::Warn, "{said:?}: {unknown:?}");
            assert!(!unknown.says.contains("--no-harness"), "{unknown:?}");
        }
    }

    /// Writes a program that may be run.
    fn program_at(file: &Path) {
        fs::create_dir_all(file.parent().expect("a folder")).expect("its folder");
        fs::write(file, b"a program").expect("the program");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).expect("its mode");
        }
    }

    #[test]
    fn a_claude_that_its_installer_left_off_the_path_is_found_and_said() {
        let folder = Folder::new("off-the-path");
        let mut machine = Fake::in_folder(&folder.0);
        let gone = harness(&machine.given(&folder.0), &[]);
        assert_eq!(gone.state, State::Warn, "{gone:?}");
        assert!(
            gone.advice.as_deref().is_some_and(|advice| advice
                .contains("install Claude Code, run claude once, and then run hive setup claude")),
            "{gone:?}"
        );
        let name = format!("{CLAUDE}{}", std::env::consts::EXE_SUFFIX);
        let bin = folder.0.join(".local").join("bin");
        program_at(&bin.join(&name));
        let version = format!("{} (Claude Code)", tested()[0].first);
        machine.children.insert(name, (Some(0), version));
        let off = harness(&machine.given(&folder.0), &[]);
        assert_eq!(off.state, State::Warn, "{off:?}");
        assert!(
            off.says.contains("is not on the path")
                && off
                    .advice
                    .as_deref()
                    .is_some_and(|advice| advice.contains(&bin.display().to_string())
                        && !advice.contains("install Claude Code")),
            "{off:?}"
        );
        machine.set("PATH", &bin);
        machine.set("PATHEXT", ".exe");
        let on = harness(&machine.given(&folder.0), &[]);
        assert_eq!(on.state, State::Pass, "the advice followed: {on:?}");
    }

    #[test]
    fn a_profile_is_no_project_and_a_project_is_no_profile() {
        let folder = Folder::new("home-folder");
        let program = folder.0.join("hive");
        let home = folder.0.join("home");
        fs::write(&program, b"the program").expect("the program");
        fs::create_dir_all(&home).expect("the home");
        let (mut machine, profile) = with_profile(&folder.0, &set_up(&program, &home));
        machine.this = program.clone();
        // The user's own profile, in the folder where a terminal starts.
        let own = folder.0.join(PROJECT);
        fs::create_dir_all(&own).expect("the user's profile");
        fs::write(own.join(SETTINGS), r#"{"statusLine": {"command": "mine"}}"#).expect("a file");
        machine.here = folder.0.clone();
        for profiles in [vec![profile.clone()], vec![profile.clone(), own.clone()]] {
            let mut given = machine.given(&home);
            given.record = Some(crate::doctor::testing::record(&program));
            given.profiles = profiles;
            let check = hooks(&given, &[]);
            assert!(!check.says.contains("the project's"), "{check:?}");
        }
        // The profile that the environment names, where the terminal stands above it.
        let other = folder.0.join("elsewhere").join(PROJECT);
        fs::create_dir_all(&other).expect("a folder");
        fs::write(
            other.join(SETTINGS),
            r#"{"statusLine": {"command": "mine"}}"#,
        )
        .expect("a file");
        machine.here = folder.0.join("elsewhere");
        let mut given = machine.given(&home);
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![profile.clone()];
        let project = hooks(&given, &[]);
        assert_eq!(
            project.state,
            State::Warn,
            "a project of its own: {project:?}"
        );
        machine.set(CONFIG_VAR, &other);
        // The profile of the user's folder is a project's settings where the variable names another.
        fs::write(own.join(SETTINGS), r#"{"disableAllHooks": true}"#).expect("a file");
        machine.here = folder.0.clone();
        let mut given = machine.given(&home);
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![profile.clone()];
        let off = hooks(&given, &[]);
        assert_eq!(off.state, State::Fail, "{off:?}");
        assert!(off.says.contains("the user's"), "{off:?}");
        fs::write(own.join(SETTINGS), r#"{"statusLine": {"command": "mine"}}"#).expect("a file");
        let line = hooks(&given, &[]);
        assert_eq!(
            line.state,
            State::Pass,
            "the user's status line is no project's: {line:?}"
        );
        machine.here = folder.0.join("elsewhere");
        let mut given = machine.given(&home);
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![profile];
        let named = hooks(&given, &[]);
        assert_eq!(named.state, State::Pass, "{named:?}");
        // The settings.local.json there are of the sessions of that folder alone.
        fs::write(other.join(LOCAL_SETTINGS), r#"{"disableAllHooks": true}"#).expect("a file");
        let local = hooks(&given, &[]);
        assert_eq!(local.state, State::Fail, "{local:?}");
    }

    #[test]
    fn the_advice_on_a_profile_that_is_not_there_names_it() {
        let folder = Folder::new("not-there");
        let program = folder.0.join("hive");
        let machine = Fake::in_folder(&folder.0);
        let work = folder.0.join("a profile");
        let mut given = machine.given(&folder.0.join("home"));
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![work.clone()];
        let advice = hooks(&given, &[]).advice.expect("an advice");
        // The folder of the test may hold a sign that wants single quotes, as in a short name of Windows.
        let quoted = crate::setup::shell::quoted(&work).expect("a form").word;
        let work = work.display();
        for part in [
            format!("{CONFIG_VAR} set to {work}"),
            format!("hive setup claude --config-dir {quoted}"),
        ] {
            assert!(advice.contains(&part), "{part}: {advice}");
        }
    }

    #[test]
    fn a_setting_that_turns_every_hook_off_fails_and_names_its_file() {
        let folder = Folder::new("off");
        let program = folder.0.join("hive");
        let home = folder.0.join("home");
        let (mut machine, profile) = with_profile(&folder.0, &set_up(&program, &home));
        let project = folder.0.join("project").join(PROJECT);
        fs::create_dir_all(&project).expect("the project's folder");
        fs::write(project.join(LOCAL_SETTINGS), r#"{"disableAllHooks": true}"#).expect("a file");
        let mut given = machine.given(&home);
        given.profiles = vec![profile.clone()];
        let off = hooks(&given, &[]);
        assert_eq!(off.state, State::Fail, "{off:?}");
        assert!(off.says.contains(LOCAL_SETTINGS), "{off:?}");
        fs::write(
            project.join(LOCAL_SETTINGS),
            r#"{"statusLine": {"type": "command", "command": "own"}}"#,
        )
        .expect("a file");
        let managed = folder.0.join("managed.json");
        fs::write(&managed, r#"{"allowManagedHooksOnly": true}"#).expect("a file");
        machine.managed = vec![managed, folder.0.join("not-there.json")];
        let mut given = machine.given(&home);
        given.profiles = vec![profile.clone()];
        let managed = hooks(&given, &[]);
        assert_eq!(managed.state, State::Fail, "{managed:?}");
        assert!(
            managed.says.contains("allowManagedHooksOnly"),
            "{managed:?}"
        );
        assert!(
            managed.says.contains("status line of its own"),
            "the project's status line is said beside it: {managed:?}"
        );
        let unread = folder.0.join("managed.json");
        fs::write(&unread, "{").expect("a file");
        machine.managed = vec![unread.clone()];
        fs::remove_file(project.join(LOCAL_SETTINGS)).expect("removed");
        let mut given = machine.given(&home);
        given.profiles = vec![profile.clone()];
        let broken = hooks(&given, &[]);
        assert_eq!(broken.state, State::Fail, "{broken:?}");
        assert!(
            broken.says.contains(&unread.display().to_string())
                && broken.says.contains("cannot be read"),
            "{broken:?}"
        );
        machine.managed = Vec::new();
        fs::write(project.join(SETTINGS), "{").expect("a file");
        let mut given = machine.given(&home);
        given.profiles = vec![profile];
        let project_broken = hooks(&given, &[]);
        assert_eq!(project_broken.state, State::Fail, "{project_broken:?}");
        assert!(
            project_broken.says.contains("the project's")
                && project_broken.says.contains("cannot be read"),
            "{project_broken:?}"
        );
    }

    #[test]
    fn a_profile_that_setup_set_up_passes() {
        let folder = Folder::new("set-up");
        let program = folder.0.join("hive");
        let home = folder.0.join("home");
        fs::write(&program, b"the program").expect("the program");
        fs::create_dir_all(&home).expect("the home");
        let (mut machine, profile) = with_profile(&folder.0, &set_up(&program, &home));
        machine.this = program.clone();
        let mut given = machine.given(&home);
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![profile];
        let set = hooks(&given, &[]);
        assert_eq!(set.state, State::Pass, "{set:?}");
        let mut own = set_up(&program, &home);
        own["statusLine"]["command"] = json!("a status line of the person");
        fs::write(given.profiles[0].join(SETTINGS), own.to_string()).expect("the settings");
        let other = hooks(&given, &[]);
        assert_eq!(other.state, State::Warn, "{other:?}");
        assert!(other.says.contains("is not Hive's"), "{other:?}");
        assert!(!other.says.contains("hooks and status line"), "{other:?}");
    }

    #[test]
    fn a_missing_point_and_another_program_fail() {
        let folder = Folder::new("broken");
        let program = folder.0.join("hive");
        let home = folder.0.join("home");
        fs::write(&program, b"the program").expect("the program");
        fs::create_dir_all(&home).expect("the home");
        let mut settings = set_up(
            &folder.0.join("elsewhere").join("hive"),
            &folder.0.join("another-home"),
        );
        let first = read_points().next().expect("a point");
        settings["hooks"]
            .as_object_mut()
            .expect("hooks")
            .remove(first);
        settings
            .as_object_mut()
            .expect("settings")
            .remove("statusLine");
        let (machine, profile) = with_profile(&folder.0, &settings);
        let mut given = machine.given(&home);
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![profile];
        let broken = hooks(&given, &[]);
        assert_eq!(broken.state, State::Fail, "{broken:?}");
        assert!(broken.says.contains(first), "{broken:?}");
        assert!(broken.says.contains("another program"), "{broken:?}");
        assert!(broken.says.contains("another home"), "{broken:?}");
        assert!(broken.says.contains("no status line"), "{broken:?}");
    }

    #[test]
    fn the_version_skips_where_this_build_names_none_tested() {
        let folder = Folder::new("version");
        let machine = Fake::in_folder(&folder.0);
        let check = harness(&machine.given(&folder.0), &[]);
        if tested().is_empty() {
            assert_eq!(check.state, State::Skip, "{check:?}");
        } else {
            assert_eq!(
                check.state,
                State::Warn,
                "no claude on an empty path: {check:?}"
            );
        }
    }

    /// A machine of `folder` with a `claude` on its path, and the name under which a test says what it answers.
    fn with_claude(folder: &Path) -> (Fake, String) {
        let mut machine = Fake::in_folder(folder);
        let bin = folder.join("bin");
        fs::create_dir_all(&bin).expect("a folder");
        let claude = bin.join(format!("{CLAUDE}{}", std::env::consts::EXE_SUFFIX));
        fs::write(&claude, b"claude").expect("a program");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            fs::set_permissions(&claude, fs::Permissions::from_mode(0o755)).expect("its mode");
        }
        machine.set("PATH", &bin);
        machine.set("PATHEXT", ".EXE");
        // The name as the path finds it: on Windows with the ending of PATHEXT, in its case.
        let name = on_path(&machine, CLAUDE)
            .expect("claude on the path")
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        (machine, name)
    }

    /// Where hooks said that Claude Code does not name its process, the check says how often and when last, for a
    /// week after the last one. A home of which none said so passes.
    #[test]
    fn a_harness_that_does_not_name_its_process_is_said_for_a_week() {
        let folder = Folder::new("nameless");
        let (mut machine, name) = with_claude(&folder.0);
        let said = format!("{} (Claude Code)", tested()[0].first);
        machine.children.insert(name, (Some(0), said));
        let at = |ms: i64| Timestamp::from_unix_millis(1_893_484_800_000 + ms).expect("a time");
        machine.clock.set(at(0));
        let state = |machine: &Fake| harness(&machine.given(&folder.0), &[]);
        assert_eq!(state(&machine).state, State::Pass);
        let home = machine.given(&folder.0).home;
        let session = SessionId::new(at(0), [1; RANDOM_BYTES]);
        let start = Start {
            session,
            resumed: true,
        };
        let (said, _lines) = Diagnostics::new();
        let mut watched = Watched::of_home(&home, &machine.clock, &said);
        for ms in [0, 1_000] {
            watched.none_named(at(ms));
            watched.started(&[start], None, at(ms));
        }
        let week = SAID_FOR_MS;
        for (now, expected) in [
            (1_000, State::Warn),
            (week + 999, State::Warn),
            (week + 1_000, State::Pass),
        ] {
            machine.clock.set(at(now));
            let check = state(&machine);
            assert_eq!(check.state, expected, "{now}: {check:?}");
            let words = format!("{check:?}");
            let says = format!(
                "2 times that Claude Code does not name its process, the last time at {}",
                at(1_000)
            );
            assert_eq!(words.contains(&says), expected == State::Warn, "{words}");
        }
    }

    #[test]
    fn the_version_of_claude_is_held_to_the_tested_ranges() {
        let folder = Folder::new("versions");
        let (mut machine, name) = with_claude(&folder.0);
        let tested_version = tested()[0].first.to_string();
        for (said, state) in [
            (format!("{tested_version} (Claude Code)"), State::Pass),
            ("0.0.1 (Claude Code)".to_owned(), State::Warn),
            ("Claude Code".to_owned(), State::Fail),
        ] {
            machine
                .children
                .insert(name.clone(), (Some(0), said.clone()));
            let check = harness(&machine.given(&folder.0), &[]);
            assert_eq!(check.state, state, "{said}: {check:?}");
            if state == State::Warn {
                let said = format!("{check:?}");
                for part in [
                    tested_version.as_str(),
                    "no rule, no router and no budget holds a worker",
                    "stop one by hand",
                ] {
                    assert!(said.contains(part), "the warning names {part:?}: {said}");
                }
            }
        }
        machine.children.insert(name, (None, String::new()));
        assert_eq!(harness(&machine.given(&folder.0), &[]).state, State::Fail);
    }
}
