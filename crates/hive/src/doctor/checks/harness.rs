//! The checks of the harness: `harness` and `hooks`. They read the settings of a profile, and
//! write nothing.
//!
//! - `harness`: `claude` on the path, run with `--version` in a child. Its version, the first word
//!   of its output that starts with a digit, read by `hive_claude::versions::reported`, inside a
//!   range of `hive_claude::versions::tested` is a `pass`; outside them a `warn` that names the
//!   tested versions; no `claude` on the path is a `warn`, since the hooks wait for the day it is
//!   installed; a `claude` that does not answer is a `fail`, and so is one whose answer names no
//!   version. `skip` where this build names no tested version.
//! - `hooks`: what turns Hive's hooks off, then each profile. `disableAllHooks` that is `true` in
//!   the managed settings that the doctor can read, in a profile's `settings.json`, or in the
//!   project's `.claude/settings.json` and `.claude/settings.local.json` of the folder that the
//!   doctor runs in, is a `fail` that names the file, and so is `allowManagedHooksOnly` in the
//!   managed settings. A project's settings whose `statusLine` takes the place of Hive's are a
//!   `warn` that names the file. In each profile, every point of
//!   `hive_claude::hooks::point::HookPoint::READ` (by its name, as `crate::setup::joins::read_points`
//!   gives them) holds a handler that
//!   `hive_claude::setup::is_hive_handler` takes as Hive's, naming the installed program and this
//!   home (`fail` where one is missing or names another program or home: `hive setup`); the status
//!   line is Hive's (`hive_claude::setup::is_hive_status_line`), or another that the person chose
//!   (`warn`). A managed or project settings file that cannot be opened, read or parsed, or that
//!   holds more than [`SETTINGS_MOST`] bytes, is a `fail` that names the file and the error, as a
//!   profile's own is: what it holds may turn the hooks off. `skip` where no profile is to be
//!   read, and where this build names no point.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hive_claude::setup::HOME_WORD;
use hive_claude::versions::{reported, tested};
use serde_json::Value;

use super::{Given, is_the, on_path};
use crate::doctor::machine::CHILD_MOST;
use crate::doctor::report::{Check, Findings, Id, State};
// The points of the hooks and the tests of a handler and of a status line are read as setup reads
// them.
use crate::setup::joins::{is_hive_handler, is_hive_status_line, read_points};

/// The program of Claude Code on the path.
pub const CLAUDE: &str = "claude";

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
    let Some(program) = on_path(given.machine, CLAUDE) else {
        return Check::warn(
            Id::Harness,
            "Claude Code is not on the path: Hive's hooks wait for the day it is installed",
            "install Claude Code, and run hive doctor again",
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
    match version {
        Some(version) if ranges.iter().any(|range| range.holds(&version)) => Check::pass(
            Id::Harness,
            format!("Claude Code {version} is a version that Hive was tested against"),
        ),
        Some(version) => Check::warn(
            Id::Harness,
            format!(
                "Claude Code {version} is not a version that Hive was tested against ({}): Hive observes its sessions and steers none",
                names.join(", ")
            ),
            "use a tested version of Claude Code, or a release of Hive that was tested against this one",
        ),
        None => Check::fail(
            Id::Harness,
            format!(
                "the version of claude cannot be read: claude --version said {:?}",
                text.trim().chars().take(120).collect::<String>()
            ),
            "run claude --version, and install Claude Code again where it says no version",
        ),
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
            .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string())),
    )
}

/// Whether a member of the settings is `true`.
fn is_true(settings: &Value, key: &str) -> bool {
    settings.get(key).and_then(Value::as_bool) == Some(true)
}

/// The check `hooks`.
pub fn hooks(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    if given.profiles.is_empty() {
        return Check::skip(
            Id::Hooks,
            "setup was asked to set up no harness, and no --config-dir names a profile",
        );
    }
    let machine = given.machine;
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
    if let Ok(here) = machine.here() {
        for name in [SETTINGS, LOCAL_SETTINGS] {
            let file = here.join(PROJECT).join(name);
            let project = match settings(&file) {
                None => continue,
                Some(Ok(project)) => project,
                Some(Err(error)) => {
                    findings.fail(
                        format!(
                            "the project's {} cannot be read: {error}. It may turn every hook off",
                            file.display()
                        ),
                        format!("mend the JSON of {}, or take the file out", file.display()),
                    );
                    continue;
                }
            };
            if is_true(&project, "disableAllHooks") {
                findings.fail(
                    format!(
                        "the project's {} turns every hook off (disableAllHooks)",
                        file.display()
                    ),
                    format!("take disableAllHooks out of {}", file.display()),
                );
            }
            if project.get("statusLine").is_some() {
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
        profile_hooks(given, profile, program.as_deref(), &mut findings);
    }
    findings.check()
}

/// The findings of one profile's settings.
fn profile_hooks(
    given: &Given<'_>,
    profile: &Path,
    program: Option<&Path>,
    findings: &mut Findings,
) {
    let file = profile.join(SETTINGS);
    let profile_settings = match settings(&file) {
        None => {
            findings.fail(
                format!(
                    "{} is not there: Hive's hooks are not set in the profile",
                    file.display()
                ),
                "set them with hive setup",
            );
            return;
        }
        Some(Err(error)) => {
            findings.fail(
                format!("{} does not read as JSON: {error}", file.display()),
                format!("mend {}, and run hive setup", file.display()),
            );
            return;
        }
        Some(Ok(value)) => value,
    };
    if is_true(&profile_settings, "disableAllHooks") {
        findings.fail(
            format!("{} turns every hook off (disableAllHooks)", file.display()),
            format!("take disableAllHooks out of {}", file.display()),
        );
    }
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
            .filter(|handler| is_hive_handler(handler))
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
    if !missing.is_empty() {
        findings.fail(
            format!(
                "{} lacks Hive's hook at {}",
                file.display(),
                missing.join(", ")
            ),
            "set it with hive setup",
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
            "run hive setup again, which names the installed program",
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
            "run hive setup again under this home",
        );
    }
    match profile_settings
        .get("statusLine")
        .and_then(|line| line.get("command"))
        .and_then(Value::as_str)
    {
        Some(command) if is_hive_status_line(command) => {}
        Some(_) => findings.warn(
            format!("the status line of {} is not Hive's: Hive does not learn the profile of a session there", file.display()),
            "run hive setup again, which runs the person's status line inside Hive's",
        ),
        None => findings.fail(
            format!("{} has no status line: Hive does not learn the profile of a session there", file.display()),
            "set it with hive setup",
        ),
    }
    if !findings.failed() {
        findings.pass(format!(
            "{} holds Hive's hooks and status line",
            file.display()
        ));
    }
}

/// The program and the home that a handler of Hive's names: its `command`, and the word after
/// `--home` in its `args`, or in its `command` where it has no `args`.
fn named(handler: &Value) -> (Option<PathBuf>, Option<PathBuf>) {
    let command = handler.get("command").and_then(Value::as_str);
    let words: Vec<&str> = match handler.get("args").and_then(Value::as_array) {
        Some(args) => args.iter().filter_map(Value::as_str).collect(),
        None => command
            .map(|command| command.split_whitespace().collect())
            .unwrap_or_default(),
    };
    let home = words
        .windows(2)
        .find(|pair| pair[0] == HOME_WORD)
        .map(|pair| PathBuf::from(pair[1]));
    let program = match handler.get("args") {
        Some(_) => command.map(PathBuf::from),
        None => command
            .and_then(|command| command.split_whitespace().next())
            .map(PathBuf::from),
    };
    (program, home)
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
    use serde_json::json;

    use super::*;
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
    fn no_profile_skips() {
        let folder = Folder::new("no-profile");
        let machine = Fake::in_folder(&folder.0);
        assert_eq!(hooks(&machine.given(&folder.0), &[]).state, State::Skip);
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

    #[test]
    fn the_version_of_claude_is_held_to_the_tested_ranges() {
        let folder = Folder::new("versions");
        let mut machine = Fake::in_folder(&folder.0);
        let bin = folder.0.join("bin");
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
        }
        machine.children.insert(name, (None, String::new()));
        assert_eq!(harness(&machine.given(&folder.0), &[]).state, State::Fail);
    }
}
