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
//! - `hooks`: what refuses a launch, then each profile. The doctor goes by the list of the launch itself: it takes
//!   `hive_claude::launch::profile::Settings` apart by the name of each member and judges by
//!   `hive_claude::launch::profile::check`. Each source is read and judged by itself, and again without what it was
//!   refused for, so that each refusal is said and not the first alone, and one that does not read hides no other. The
//!   sources are the managed settings of the machine
//!   and the policy of the user, the profile's `settings.json` and the copy of what a server manages, and the settings
//!   of the project in the folder that the doctor runs in, those at the root of its repository too. What one of them
//!   refuses is said with the words of the refusal and the file, and with nothing of the values there. What keeps Hive's
//!   hooks from running is a `fail`, since then Hive sees no session at all. What refuses a launch alone is a `fail`
//!   where the setting steer of the home is on, and a `warn` where it is off or no daemon says how it stands: who
//!   only observes has nothing broken.
//!   A project's settings whose `statusLine` takes the place of Hive's are a
//!   `warn` that names the file. In the user's home folder, where a terminal starts, the
//!   `.claude/settings.json` is a profile, and the harness reads it as the settings of a project too. Where it is one of
//!   the profiles that the check is asked for, it is read as that alone, and otherwise as the project's, as a launch
//!   there reads it. Where a link leads it to another machine, a launch there is refused in either case, and that is
//!   said beside what the profile says. One refusal is left unsaid on purpose, with steer on too: a launch in the folder
//!   whose `.claude` is a profile of the person is refused over the `apiKeyHelper` of that profile, which is the
//!   key of their own login and refuses nothing in any other folder.
//!   In each profile, every point of
//!   `hive_claude::hooks::point::HookPoint::READ` (by its name, as `crate::setup::joins::read_points`
//!   gives them) holds a handler that
//!   `hive_claude::setup::is_hives_own_handler` takes as Hive's, naming the installed program and this
//!   home (`fail` where one is missing or names another program or home: `hive setup`); the status
//!   line is Hive's (`hive_claude::setup::is_hives_own_status_line`), or another that the person chose
//!   (`warn`). A managed settings file that cannot be opened, read or parsed, or that
//!   holds more than [`SETTINGS_MOST`] bytes, is a `fail` that names the file and the error, as a
//!   profile's own is: a launch passes over it, and what it holds may turn the hooks off. A profile without one entry of Hive's
//!   is a `fail` that says `hive setup claude`, since Hive sees no session there. A profile whose
//!   folder is not there is a `fail` where Claude Code is installed, which makes the folder as it
//!   first runs, and a `warn` where it is not. `skip` where the person passed `--no-harness` to
//!   setup, and where this build names no point.

use std::cell::OnceCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use hive_claude::launch::Refused;
use hive_claude::launch::env::{UNHOOKS, WATCHES, overriding};
use hive_claude::launch::profile::{
    HELPER, LOCAL, PROJECT as OF_PROJECT, SERVED, Settings, Where, check,
};
use hive_claude::launch::root::{NoRoot, repository_root, settings_file};
use hive_claude::setup::{Entries, Form, HOME_WORD, HOOKS, plan};
use hive_claude::versions::{reported, tested};
use hive_core::place::System;
use serde_json::Value;

use super::daemon::steers;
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

/// The setting that turns every hook off.
const HOOKS_OFF: &str = "disableAllHooks";

/// The managed setting of which a launch asks that no skill runs a command as it loads. No hook of Hive's hangs on
/// it, so it breaks nothing in a session that Hive observes alone.
const SKILL_SHELL_OFF: &str = "disableSkillShellExecution";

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

/// Whether `folder` is one of the profiles that the check is asked for, whose settings it judges as those of a profile.
/// Two spellings of a folder, and a folder reached through a link, are one.
fn is_asked_for(given: &Given<'_>, folder: &Path) -> bool {
    given.profiles.iter().any(|profile| is_the(profile, folder))
}

/// Whether `folder` is a profile of the person that the check may not be asked for: one of the record, the one of the
/// environment, or the one of the user's folder.
fn is_the_persons(given: &Given<'_>, folder: &Path) -> bool {
    let recorded = given
        .record
        .as_ref()
        .map_or(&[][..], |record| record.profiles());
    let user = given.machine.user().map(|user| user.join(PROJECT));
    (recorded.iter().cloned())
        .chain(usual(given.machine))
        .chain(user)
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

/// Everything that these settings refuse, each source by itself, as a launch judges it. A launch says the first alone.
///
/// The settings are taken apart by the name of each member: a source that the launch reads and that is not
/// named here does not compile.
fn refusals(all: Settings) -> Vec<Refused> {
    let Settings {
        profile,
        project,
        local,
        root_local,
        managed,
        served,
        policy,
        default,
    } = all;
    let none = Settings {
        profile: Some(as_set_up(b"{}")),
        default,
        ..Settings::default()
    };
    let mut whys = Vec::new();
    let mut judge = |text: Option<Vec<u8>>, set: fn(&mut Settings, Vec<u8>)| {
        let mut left = text;
        while let Some(text) = left.take() {
            let mut one = none.clone();
            set(&mut one, text.clone());
            if let Err(why) = check(&one) {
                left = without(&text, &why);
                whys.push(why);
            }
        }
    };
    judge(profile.as_deref().map(as_set_up), |one, text| {
        one.profile = Some(text);
    });
    judge(project, |one, text| one.project = Some(text));
    judge(local, |one, text| one.local = Some(text));
    judge(root_local, |one, text| one.root_local = Some(text));
    judge(served, |one, text| one.served = Some(text));
    judge(policy.map(String::into_bytes), |one, text| {
        one.policy = String::from_utf8(text).ok();
    });
    for file in managed {
        judge(Some(file), |one, text| one.managed = vec![text]);
    }
    whys
}

/// The settings `text` without what was refused in them, so that what else they hold is judged too: without the key,
/// or without the variable in whatever case it is written. `None` where nothing can be taken out.
fn without(text: &[u8], why: &Refused) -> Option<Vec<u8>> {
    let mut settings = parsed(text).ok()?;
    let all = settings.as_object_mut()?;
    let went = match why {
        Refused::HooksOff(_) => all.remove(HOOKS_OFF).is_some(),
        Refused::Takes(_, key) => all.remove(*key).is_some(),
        Refused::Helper(_) => all.remove(HELPER).is_some(),
        Refused::Overridden(_, name) => {
            let env = all.get_mut("env")?.as_object_mut()?;
            let before = env.len();
            env.retain(|one, _| overriding(one) != Some(*name));
            env.len() < before
        }
        _ => false,
    };
    went.then(|| settings.to_string().into_bytes())
}

/// The bytes of a file of a profile as a launch reads it, or `None` where none is there.
fn of_profile(file: &Path, at: Where) -> Result<Option<Vec<u8>>, Refused> {
    match fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Refused::Unread(at)),
    }
}

/// The bytes of the local settings at the root of the repository of `here` as a launch reads them, or `None` where
/// none are there or `here` is that root.
fn of_root(here: &Path) -> Result<Option<Vec<u8>>, Refused> {
    match repository_root(here) {
        Ok(Some(root)) if root != here => settings_file(&root, LOCAL, Where::RootLocal),
        Ok(_) => Ok(None),
        Err(NoRoot::Unread(_)) => Err(Refused::UnreadGit),
        Err(NoRoot::Elsewhere) => Err(Refused::Elsewhere),
        Err(NoRoot::Unsure) => Err(Refused::Unsure),
    }
}

/// The settings of a profile with Hive's hooks as setup writes them in the place of its own: whether its own
/// stand is a finding by itself, and what the launch refuses is said in either case. A text that is no JSON
/// object stays as it is.
fn as_set_up(text: &[u8]) -> Vec<u8> {
    let hive = Entries {
        binary: "hive".to_owned(),
        status_line: "hive".to_owned(),
        home: None,
        form: Form::Command,
    };
    let hooks = plan(None, &hive)
        .ok()
        .and_then(|planned| parsed(&planned.after).ok())
        .and_then(|mut settings| settings.get_mut(HOOKS).map(Value::take));
    match (parsed(text), hooks) {
        (Ok(mut settings @ Value::Object(_)), Some(hooks)) => {
            settings[HOOKS] = hooks;
            settings.to_string().into_bytes()
        }
        _ => text.to_vec(),
    }
}

/// The file `name` of the launch below `folder`, whose parts it writes with `/` on every system, as this one writes it.
fn below(folder: &Path, name: &str) -> PathBuf {
    name.split('/')
        .fold(folder.to_owned(), |path, part| path.join(part))
}

/// Whether what is refused keeps the hooks of every session from running or tells them of another one, or may do
/// so, and not those of a launch alone.
fn unhooks(why: &Refused) -> bool {
    match why {
        Refused::HooksOff(_) => true,
        Refused::Takes(_, key) => *key != SKILL_SHELL_OFF,
        // Whether a mod is loaded again is nothing to a session that Hive observes alone.
        Refused::Overridden(_, name) => UNHOOKS.contains(name) && *name != WATCHES,
        // The harness itself passes over a policy that does not read as JSON, and nothing shows that it takes
        // anything from such a copy of what a server manages, which it fetches anew.
        Refused::Unread(at) => !matches!(at, Where::OfUser | Where::Served),
        // Nobody knows what stands there.
        Refused::PolicyUnread(_) => true,
        _ => false,
    }
}

/// Where a refusal is said, and how the setting steer of the home stands, which is asked where it decides alone.
struct Launches<'a> {
    steers: &'a dyn Fn() -> bool,
}

/// Says what a launch refuses, in its words, with the `file` where it stands in one, and what to do. `on` are the
/// words for where no session starts.
fn refused(
    findings: &mut Findings,
    launches: &Launches<'_>,
    (why, on): (&Refused, &str),
    file: Option<&Path>,
) {
    let named = file.map(|file| file.display().to_string());
    // The place where the text stops to read, which the words of the launch leave out.
    let error = match why {
        Refused::Unread(_) => file
            .and_then(settings)
            .and_then(Result::err)
            .map_or_else(String::new, |error| format!(" ({error})")),
        _ => String::new(),
    };
    let steers = (launches.steers)();
    let starts = if steers { "starts" } else { "would start" };
    let place = named
        .as_ref()
        .map_or_else(String::new, |file| format!("{file}: "));
    let says = format!("{place}Hive {starts} no session {on}: {why}{error}");
    let key = match why {
        Refused::HooksOff(at) => Some((at, HOOKS_OFF)),
        Refused::Helper(at) => Some((at, HELPER)),
        Refused::Takes(at, key) | Refused::Overridden(at, key) => Some((at, *key)),
        _ => None,
    };
    let advice = match (why, key, named) {
        (Refused::PolicyUnread(_) | Refused::Unread(Where::OfUser), ..)
        | (_, Some((Where::OfUser, _)), _) => {
            "look at what wrote the policy in the registry of the user, and put it right".to_owned()
        }
        (_, Some((Where::Managed, key)), Some(file)) => {
            format!("ask the administrator of the machine to take {key} out of {file}")
        }
        (Refused::Unread(Where::Served), _, Some(file))
        | (_, Some((Where::Served, _)), Some(file)) => {
            format!("ask whoever manages Claude Code for this login, and look at what wrote {file}")
        }
        (_, Some((_, key)), Some(file)) => format!("take {key} out of {file}"),
        (Refused::Unread(_), _, Some(file)) => {
            format!("mend the JSON of {file}, or take the file out")
        }
        _ => "launch in a folder whose settings can be read".to_owned(),
    };
    if steers || unhooks(why) {
        findings.fail(says, advice);
    } else {
        findings.warn(says, advice);
    }
}

/// Says what the machine refuses to every launch: the settings that its administrator manages, and the policy
/// of the user.
fn of_the_machine(machine: &dyn Machine, launches: &Launches<'_>, findings: &mut Findings) {
    let on = "on this machine";
    for file in machine.managed_settings() {
        match settings(&file) {
            None => {}
            Some(Ok(managed)) => {
                let managed = vec![managed.to_string().into_bytes()];
                let all = Settings {
                    managed,
                    ..Settings::default()
                };
                for why in refusals(all) {
                    refused(findings, launches, (&why, on), Some(&file));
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
    let refuses = match machine.policy() {
        Ok(policy) => refusals(Settings {
            policy,
            ..Settings::default()
        }),
        Err(error) => vec![Refused::PolicyUnread(error.to_string())],
    };
    for why in refuses {
        refused(findings, launches, (&why, on), None);
    }
}

/// Says what the settings in the folder `here` refuse to a launch there, and which status line takes the place
/// of Hive's. It gives the files that it said something of.
fn of_the_project(
    given: &Given<'_>,
    here: &Path,
    launches: &Launches<'_>,
    findings: &mut Findings,
) -> Vec<PathBuf> {
    let folder = here.join(PROJECT);
    // The settings of a profile that the check is asked for are read as the profile's. A `settings.local.json` is no
    // file of a profile: the harness reads one for the sessions of its folder alone.
    let is_asked_for = is_asked_for(given, &folder);
    // Every other profile here, as the one of the user's folder where the person named another, is read as the
    // settings of a project, as a session of the profile asked for reads it. It is the person's own all the same: its
    // status line and the key of its login are no project's, and hooks that it turns off are off.
    let is_persons = is_the_persons(given, &folder);
    let file = |at: Where| match at {
        Where::Project => Some(below(here, OF_PROJECT)),
        Where::Local => Some(below(here, LOCAL)),
        Where::RootLocal => repository_root(here)
            .ok()
            .flatten()
            .map(|root| below(&root, LOCAL)),
        _ => None,
    };
    // Each file by itself: one that does not read hides nothing of the others.
    let mut whys = Vec::new();
    let mut read = |read: Result<Option<Vec<u8>>, Refused>| {
        read.unwrap_or_else(|why| {
            // A folder whose path does not say one place is refused for each of its files in the same words.
            if !whys.contains(&why) {
                whys.push(why);
            }
            None
        })
    };
    let project = match settings_file(here, OF_PROJECT, Where::Project) {
        // What it holds, and that it does not read, is said of the profile.
        Ok(_) | Err(Refused::Unread(_)) if is_asked_for => None,
        other => read(other),
    };
    let local = read(settings_file(here, LOCAL, Where::Local));
    let root_local = read(of_root(here));
    let lines = [
        (Where::Project, project.clone()),
        (Where::Local, local.clone()),
    ];
    whys.extend(refusals(Settings {
        project,
        local,
        root_local,
        ..Settings::default()
    }));
    let mut said = Vec::new();
    for why in whys {
        let at = match &why {
            Refused::Unread(at)
            | Refused::Away(at)
            | Refused::HooksOff(at)
            | Refused::Helper(at)
            | Refused::Overridden(at, _) => Some(*at),
            _ => None,
        };
        // The key of the person's own login.
        let is_own = is_persons && why == Refused::Helper(Where::Project);
        if !is_own {
            let file = at.and_then(file);
            let on = "in this folder";
            let named = file.as_deref().or(Some(here));
            refused(findings, launches, (&why, on), named);
            // Nothing was said yet of what stands where a link leads, which a profile reads all the same.
            said.extend(file.filter(|_| !matches!(why, Refused::Away(_))));
        }
    }
    for (at, text) in lines {
        let project = text.and_then(|text| parsed(&text).ok());
        let own = project
            .as_ref()
            .and_then(|project| project.get("statusLine"))
            .is_some_and(|line| {
                !line
                    .get("command")
                    .and_then(Value::as_str)
                    .is_some_and(|line| Known::default().runs_in_line(line))
            });
        let is_own = is_persons && at == Where::Project;
        if let Some(file) = file(at).filter(|_| own && !is_own) {
            findings.warn(
                format!("the project's {} sets a status line of its own, which takes the place of Hive's in that project", file.display()),
                format!("take statusLine out of {}, where the project does not need its own", file.display()),
            );
        }
    }
    said
}

/// The check `hooks`.
pub fn hooks(given: &Given<'_>, done: &[Check]) -> Check {
    let _ = done;
    let asked = OnceCell::new();
    hooks_where(given, &|| *asked.get_or_init(|| steers(given)))
}

/// The check `hooks` of a home in which the setting steer stands as `steers` says.
fn hooks_where(given: &Given<'_>, steers: &dyn Fn() -> bool) -> Check {
    let launches = &Launches { steers };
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
    of_the_machine(machine, launches, &mut findings);
    let said = match machine.here() {
        Ok(here) => of_the_project(given, &here, launches, &mut findings),
        Err(_) => Vec::new(),
    };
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
        profile_hooks(
            given,
            profile,
            program.as_deref(),
            (&said, launches),
            &mut findings,
        );
    }
    for profile in &given.beside {
        let mut beside = Findings::of(Id::Hooks);
        profile_hooks(
            given,
            profile,
            program.as_deref(),
            (&said, launches),
            &mut beside,
        );
        findings.milder(beside);
    }
    let looked = given.profiles.len() + given.beside.len();
    findings.pass(format!(
        "{looked} {} of Claude Code looked at",
        if looked == 1 { "profile" } else { "profiles" }
    ));
    findings.check()
}

/// The findings of one profile's settings, but for what was `said` of a file already.
fn profile_hooks(
    given: &Given<'_>,
    profile: &Path,
    program: Option<&Path>,
    (said, launches): (&[PathBuf], &Launches<'_>),
    findings: &mut Findings,
) {
    let file = profile.join(SETTINGS);
    let words = words_of(given, profile);
    // Whether something was said of this file of the profile as one of the project, in whatever way the folder is spelled.
    let is_said = |name: &str| {
        said.iter().any(|one| {
            one.file_name().is_some_and(|file| file == name)
                && one.parent().is_some_and(|folder| is_the(folder, profile))
        })
    };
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
    // The two files of the profile are read by themselves and never as those of a session somewhere: a repository in
    // which the home of Hive or the profile lies has settings of its own, which are none of the profile.
    let say = |findings: &mut Findings, name: &str, at: Where| {
        let file = profile.join(name);
        if is_said(name) {
            return;
        }
        let whys = match of_profile(&file, at) {
            Ok(text) if at == Where::Served => refusals(Settings {
                served: text,
                ..Settings::default()
            }),
            Ok(text) => refusals(Settings {
                profile: text,
                ..Settings::default()
            }),
            Err(why) => vec![why],
        };
        for why in whys {
            refused(findings, launches, (&why, "on this profile"), Some(&file));
        }
    };
    say(findings, SERVED, Where::Served);
    let profile_settings = match settings(&file) {
        None => Value::Null,
        // That it does not read was said already.
        Some(Err(_)) if is_said(SETTINGS) => return,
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
    say(findings, SETTINGS, Where::Profile);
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
    use crate::setup::record::HarnessDone;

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
        let file = own.join(SETTINGS).display().to_string();
        assert_eq!(off.says.matches(&file).count(), 1, "said once: {off:?}");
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
            project_broken.says.contains("the workspace's")
                && project_broken.says.contains("line 1 column 1"),
            "{project_broken:?}"
        );
    }

    /// A home that is set up, with one profile and a checkout below whose root the doctor runs, and the places of the
    /// settings that a launch reads.
    struct Bench {
        folder: Folder,
        program: PathBuf,
        home: PathBuf,
        machine: Fake,
        profile: PathBuf,
        /// The folder that the doctor runs in, below the root of its checkout.
        project: PathBuf,
        of_policy: PathBuf,
        /// The profiles that Hive was not asked for.
        beside: Vec<PathBuf>,
        /// The profiles of the record of setup.
        recorded: Vec<PathBuf>,
    }

    /// Settings of one source, and what they do.
    type Row = (PathBuf, &'static str, Option<State>);

    /// What a session that Hive observes alone loses: its hooks, nothing though a launch is refused, or nothing at all.
    const HOOKS_AWAY: Option<State> = Some(State::Fail);
    const LAUNCH_ALONE: Option<State> = Some(State::Warn);
    const NOTHING: Option<State> = None;

    const OFF: &str = r#"{"disableAllHooks": true}"#;
    const MODEL: &str = r#"{"env": {"ANTHROPIC_MODEL": "plum-jam"}}"#;
    const UNHOOKED: &str = r#"{"env": {"CLAUDE_CODE_SAFE_MODE": "plum-jam"}}"#;
    const HELPED: &str = r#"{"apiKeyHelper": "plum-jam"}"#;
    const SHELL: &str = r#"{"disableSkillShellExecution": "plum-jam"}"#;
    const WATCHED: &str = r#"{"env": {"CLAUDE_CODE_PLUGIN_DIR_WATCH": "plum-jam"}}"#;
    /// Text that is no JSON.
    const BROKEN: &str = "plum-jam";

    impl Bench {
        fn new(word: &str) -> Self {
            let folder = Folder::new(word);
            let program = folder.0.join("hive");
            let home = folder.0.join("home");
            fs::create_dir_all(&home).expect("the home");
            fs::write(&program, b"the program").expect("the program");
            let (mut machine, profile) = with_profile(&folder.0, &set_up(&program, &home));
            machine.this = program.clone();
            let root = folder.0.join("checkout");
            let project = root.join("below");
            for folder in [&root, &project] {
                fs::create_dir_all(folder.join(PROJECT)).expect("a folder of settings");
            }
            fs::create_dir_all(root.join(".git")).expect("a checkout");
            machine.here = project.clone();
            machine.managed = ["managed.json", "not-there.json"]
                .map(|name| folder.0.join(name))
                .to_vec();
            let of_policy = folder.0.join("policy.json");
            Self {
                folder,
                program,
                home,
                machine,
                profile,
                project,
                of_policy,
                beside: Vec::new(),
                recorded: Vec::new(),
            }
        }

        fn own(&self) -> PathBuf {
            self.profile.join(SETTINGS)
        }

        /// Settings of every source.
        fn rows(&self) -> Vec<Row> {
            let managed = &self.machine.managed[0];
            let policy = &self.of_policy;
            let served = &self.profile.join(SERVED);
            let own = &self.own();
            let shared = &below(&self.project, OF_PROJECT);
            let local = &below(&self.project, LOCAL);
            let of_root = &below(&self.folder.0.join("checkout"), LOCAL);
            [
                (
                    managed,
                    r#"{"allowManagedHooksOnly": "plum-jam"}"#,
                    HOOKS_AWAY,
                ),
                (managed, OFF, HOOKS_AWAY),
                (
                    managed,
                    r#"{"strictPluginOnlyCustomization": ["hooks", "plum-jam"]}"#,
                    HOOKS_AWAY,
                ),
                (managed, UNHOOKED, HOOKS_AWAY),
                (managed, SHELL, LAUNCH_ALONE),
                (managed, WATCHED, LAUNCH_ALONE),
                (managed, MODEL, NOTHING),
                (managed, r#"{"allowManagedHooksOnly": false}"#, NOTHING),
                (policy, OFF, HOOKS_AWAY),
                (policy, UNHOOKED, HOOKS_AWAY),
                (policy, SHELL, LAUNCH_ALONE),
                (policy, MODEL, LAUNCH_ALONE),
                (policy, BROKEN, LAUNCH_ALONE),
                (policy, "{}", NOTHING),
                (served, OFF, HOOKS_AWAY),
                (served, UNHOOKED, HOOKS_AWAY),
                (served, SHELL, LAUNCH_ALONE),
                (served, MODEL, LAUNCH_ALONE),
                (served, BROKEN, LAUNCH_ALONE),
                (served, "{}", NOTHING),
                (own, OFF, HOOKS_AWAY),
                (own, UNHOOKED, HOOKS_AWAY),
                (own, MODEL, LAUNCH_ALONE),
                (own, WATCHED, LAUNCH_ALONE),
                (own, HELPED, NOTHING),
                (shared, OFF, HOOKS_AWAY),
                (shared, "[]", HOOKS_AWAY),
                (shared, MODEL, LAUNCH_ALONE),
                (shared, HELPED, LAUNCH_ALONE),
                (local, OFF, HOOKS_AWAY),
                (local, BROKEN, HOOKS_AWAY),
                (local, MODEL, LAUNCH_ALONE),
                (local, r#"{"env": {"PLUM": "plum-jam"}}"#, NOTHING),
                (of_root, OFF, HOOKS_AWAY),
                (of_root, BROKEN, HOOKS_AWAY),
                (of_root, UNHOOKED, HOOKS_AWAY),
                (of_root, MODEL, LAUNCH_ALONE),
                (of_root, HELPED, LAUNCH_ALONE),
            ]
            .map(|(file, text, does)| (file.clone(), text, does))
            .to_vec()
        }

        /// Goes to the user's folder, where a terminal starts, and gives the settings of the profile there.
        fn go_to_the_user(&mut self) -> PathBuf {
            let user = self.folder.0.clone();
            fs::create_dir_all(user.join(PROJECT)).expect("the user's profile");
            self.machine.here = user;
            below(&self.machine.here, OF_PROJECT)
        }

        /// Puts these settings in their files, over those that setup wrote in the profile's. `false` where two of them
        /// cannot stand in one file.
        fn put(&self, all: &[(&Path, &str)]) -> bool {
            for (file, text) in all {
                let mut texts = all.iter().filter(|(one, _)| one == file);
                let whole = if *file == self.own() || texts.clone().count() > 1 {
                    let mut whole = if *file == self.own() {
                        set_up(&self.program, &self.home)
                    } else {
                        json!({})
                    };
                    if !texts.all(|(_, text)| laid_over(&mut whole, text)) {
                        return false;
                    }
                    whole.to_string()
                } else {
                    (*text).to_owned()
                };
                fs::write(file, whole).expect("a file");
            }
            true
        }

        /// Takes these files away again, and puts the profile's back as setup wrote it.
        fn take_back(&self, all: &[(&Path, &str)]) {
            for (file, _) in all {
                if *file == self.own() {
                    fs::write(file, set_up(&self.program, &self.home).to_string())
                        .expect("the file as it was");
                } else {
                    let _ = fs::remove_file(file);
                }
            }
        }

        /// The check of the hooks, with steer as it is said.
        fn check(&mut self, steers: bool) -> Check {
            if self.machine.policy.is_ok() {
                self.machine.policy = Ok(fs::read_to_string(&self.of_policy).ok());
            }
            let mut given = self.machine.given(&self.home);
            let mut record = crate::doctor::testing::record(&self.program);
            record.harness = HarnessDone::Claude {
                profiles: self.recorded.clone(),
            };
            given.record = Some(record);
            given.profiles = vec![self.profile.clone()];
            given.beside = self.beside.clone();
            hooks_where(&given, &|| steers)
        }

        /// What a launch in the folder of the doctor on the profile is refused for.
        fn launch(&self) -> Option<Refused> {
            let machine = &self.machine;
            crate::daemon::launched::said::look(
                &self.home,
                &self.profile,
                &machine.here,
                &machine.managed,
                machine.policy(),
            )
            .err()
        }
    }

    /// Puts the members of `text` into `whole`, those of `env` one by one. `false` where one stands there already, or
    /// the text is no object.
    fn laid_over(whole: &mut Value, text: &str) -> bool {
        let Ok(Value::Object(more)) = serde_json::from_str(text) else {
            return false;
        };
        for (name, value) in more {
            match (whole.get_mut(&name), value) {
                (Some(Value::Object(env)), Value::Object(more)) => env.extend(more),
                (Some(_), _) => return false,
                (None, value) => whole[name] = value,
            }
        }
        true
    }

    /// The doctor has no list of its own: for each source, what a launch refuses is said in the words of the launch
    /// with the file, and what it lets through is not said. What keeps Hive's hooks from running fails in every
    /// home, and what refuses a launch alone fails where steer is on and warns where it is off. No value is said.
    ///
    /// So it is in the user's folder, whose profile is another one than the check is asked for, as with `--config-dir`:
    /// a launch there reads it as the settings of a project.
    #[test]
    fn the_doctor_says_what_a_launch_refuses_and_nothing_else() {
        let mut bench = Bench::new("as-a-launch");
        let project = bench.project.clone();
        let mut rows: Vec<(PathBuf, Row)> = (bench.rows().into_iter())
            .map(|row| (project.clone(), row))
            .collect();
        let of_user = bench.go_to_the_user();
        let user = bench.machine.here.clone();
        for (text, does) in [
            (OFF, HOOKS_AWAY),
            (UNHOOKED, HOOKS_AWAY),
            (BROKEN, HOOKS_AWAY),
            ("[]", HOOKS_AWAY),
            (MODEL, LAUNCH_ALONE),
            (WATCHED, LAUNCH_ALONE),
            ("{}", NOTHING),
        ] {
            rows.push((user.clone(), (of_user.clone(), text, does)));
        }
        for (here, (file, text, expected)) in rows {
            bench.machine.here = here;
            let put = [(file.as_path(), text)];
            assert!(bench.put(&put), "{text}");
            let at = format!("{}: {text}", file.display());
            for steers in [false, true] {
                let check = bench.check(steers);
                let launch = bench.launch();
                assert_eq!(launch.is_some(), expected.is_some(), "a launch by {at}");
                let state = match expected {
                    None => State::Pass,
                    Some(_) if steers => State::Fail,
                    Some(state) => state,
                };
                assert_eq!(check.state, state, "{at}, steer {steers}: {check:?}");
                let said = format!("{} {:?}", check.says, check.advice);
                assert!(!said.contains("plum-jam"), "a value is said: {said}");
                if let Some(why) = &launch {
                    let starts = if steers {
                        "Hive starts"
                    } else {
                        "Hive would start"
                    };
                    assert!(said.contains(starts), "{at}: {said}");
                    assert_eq!(said.matches(&why.to_string()).count(), 1, "{at}: {said}");
                    let names =
                        file == bench.of_policy || said.contains(&file.display().to_string());
                    assert!(names, "{at}: {said}");
                    assert!(check.advice.is_some(), "{at}: {said}");
                }
            }
            bench.take_back(&put);
        }
    }

    /// No refusal hides another: any two of the settings together say what each says alone, in one file and in two,
    /// and are as bad as the worse of them.
    #[test]
    fn two_settings_together_say_what_each_says_alone() {
        let mut bench = Bench::new("pairs");
        let rows = bench.rows();
        // The findings, without those of what is as it should be.
        let found = |check: &Check| {
            let says = check.says.split("; ").map(str::to_owned);
            says.filter(|one| !one.contains("looked at") && !one.contains("holds Hive's hooks"))
                .collect::<Vec<_>>()
        };
        let mut alone = Vec::new();
        for (file, text, _) in &rows {
            let put = [(file.as_path(), *text)];
            assert!(bench.put(&put), "{text}");
            let check = bench.check(false);
            alone.push((check.state, found(&check)));
            bench.take_back(&put);
        }
        let mut in_one_file = 0;
        for (first, one) in rows.iter().enumerate() {
            for (second, two) in rows.iter().enumerate().skip(first + 1) {
                let put = [(one.0.as_path(), one.1), (two.0.as_path(), two.1)];
                if !bench.put(&put) {
                    bench.take_back(&put);
                    continue;
                }
                in_one_file += usize::from(one.0 == two.0);
                let at = format!("{put:?}");
                let check = bench.check(false);
                assert_eq!(
                    check.state,
                    alone[first].0.max(alone[second].0),
                    "{at}: {check:?}"
                );
                let mut each = [&alone[first].1[..], &alone[second].1[..]].concat();
                let mut both = found(&check);
                each.sort();
                both.sort();
                assert_eq!(both, each, "{at}");
                if let Some(why) = bench.launch() {
                    assert!(check.says.contains(&why.to_string()), "{at}: {check:?}");
                }
                bench.take_back(&put);
            }
        }
        assert!(in_one_file > 20, "only {in_one_file} pairs in one file");
    }

    /// What refuses a launch alone does not hide what takes the hooks away, in whatever case a variable is written.
    #[test]
    fn a_model_hides_no_hooks_that_are_away() {
        let mut bench = Bench::new("behind-a-model");
        let own = bench.own();
        let managed = bench.machine.managed[0].clone();
        for (file, text, both) in [
            (
                &own,
                r#"{"env": {"ANTHROPIC_MODEL": "m", "CLAUDE_CODE_SAFE_MODE": "1"}}"#,
                ["ANTHROPIC_MODEL", "CLAUDE_CODE_SAFE_MODE"],
            ),
            (
                &own,
                r#"{"env": {"ANTHROPIC_MODEL": "m", "anthropic_model": "m", "claude_code_simple": "1"}}"#,
                ["ANTHROPIC_MODEL", "CLAUDE_CODE_SIMPLE"],
            ),
            (
                &managed,
                r#"{"disableSkillShellExecution": false, "env": {"CLAUDE_CODE_SAFE_MODE": "1"}}"#,
                ["disableSkillShellExecution", "CLAUDE_CODE_SAFE_MODE"],
            ),
        ] {
            let put = [(file.as_path(), text)];
            assert!(bench.put(&put), "{text}");
            let check = bench.check(false);
            assert_eq!(check.state, State::Fail, "{text}: {check:?}");
            for name in both {
                let times = check.advice.as_deref().unwrap_or_default();
                assert_eq!(times.matches(name).count(), 1, "{name}: {check:?}");
            }
            bench.take_back(&put);
        }
    }

    /// The home of Hive can lie in a repository, as in a user's folder that is kept in git. Its settings are none of a
    /// profile, and one whose `.git` does not read takes nothing from what the profile's own files say.
    #[test]
    fn a_repository_above_the_home_says_nothing_of_a_profile() {
        let mut bench = Bench::new("home-in-git");
        let git = bench.folder.0.join(".git");
        let left = bench.folder.0.join(PROJECT).join(LOCAL_SETTINGS);
        fs::create_dir_all(&git).expect("a checkout");
        fs::create_dir_all(left.parent().expect("a folder")).expect("its settings");
        for text in [MODEL, OFF, BROKEN] {
            fs::write(&left, text).expect("a file");
            assert_eq!(bench.launch(), None, "{text}");
            for steers in [false, true] {
                let check = bench.check(steers);
                assert_eq!(check.state, State::Pass, "{text}: {check:?}");
            }
        }
        fs::remove_dir(&git).expect("removed");
        fs::write(&git, vec![b'x'; 2_000_000]).expect("a file that is no file of git");
        let own = bench.own();
        for (text, state) in [("{}", State::Pass), (OFF, State::Fail)] {
            assert!(bench.put(&[(&own, text)]), "{text}");
            let check = bench.check(false);
            assert_eq!(check.state, state, "{text}: {check:?}");
            assert!(!check.says.contains(".git"), "{check:?}");
        }
    }

    /// What does not read is said, and hides nothing of the files beside it.
    #[test]
    fn what_does_not_read_hides_nothing_beside_it() {
        let mut bench = Bench::new("beside-unread");
        let shared = below(&bench.project, OF_PROJECT);
        let local = below(&bench.project, LOCAL);
        let served = bench.profile.join(SERVED);
        let own = bench.own();
        // A folder stands in the place of the project's file.
        fs::create_dir_all(&shared).expect("a folder");
        let alone = bench.check(false);
        assert_eq!(alone.state, State::Fail, "{alone:?}");
        assert!(alone.says.contains(&shared.display().to_string()));
        assert!(bench.put(&[(&local, OFF)]));
        let both = bench.check(false);
        for file in [&shared, &local] {
            assert!(both.says.contains(&file.display().to_string()), "{both:?}");
        }
        fs::remove_dir(&shared).expect("removed");
        fs::remove_file(&local).expect("removed");
        // The `.git` of the project does not read, or it leads to where nobody can tell, as one that names no path does:
        // a warning by itself, and what turns the hooks off beside it fails.
        let git = bench.project.join(".git");
        for (text, expected) in [
            (vec![b'x'; 2_000_000], Refused::UnreadGit),
            (b"gitdir:".to_vec(), Refused::Elsewhere),
        ] {
            fs::write(&git, text).expect("a file that is no file of git");
            assert_eq!(bench.launch(), Some(expected.clone()));
            let why = expected.to_string();
            let alone = bench.check(false);
            assert_eq!(alone.state, State::Warn, "{alone:?}");
            assert!(alone.says.contains(&why), "{alone:?}");
            assert!(bench.put(&[(&shared, OFF)]));
            let both = bench.check(false);
            assert_eq!(both.state, State::Fail, "{both:?}");
            assert!(both.says.contains(&why), "{both:?}");
            fs::remove_file(&git).expect("removed");
            fs::remove_file(&shared).expect("removed");
        }
        // A folder stands in the place of the copy of what a server manages.
        fs::create_dir_all(&served).expect("a folder");
        let alone = bench.check(false);
        assert_eq!(alone.state, State::Warn, "{alone:?}");
        assert!(alone.says.contains(SERVED), "{alone:?}");
        assert_eq!(bench.check(true).state, State::Fail);
        assert!(bench.put(&[(&own, OFF)]));
        let both = bench.check(false);
        assert_eq!(both.state, State::Fail, "{both:?}");
        assert!(both.says.contains(SERVED), "{both:?}");
        fs::remove_dir(&served).expect("removed");
        // The settings of the profile are no JSON.
        fs::write(&own, BROKEN).expect("a file");
        assert!(bench.put(&[(&served, OFF)]));
        let both = bench.check(false);
        for file in [&served, &own] {
            assert!(both.says.contains(&file.display().to_string()), "{both:?}");
        }
    }

    /// Nobody knows what stands in a policy whose key does not read, so it fails with steer off too.
    #[test]
    fn a_policy_whose_key_does_not_read_fails() {
        let mut bench = Bench::new("policy-key");
        bench.machine.policy = Err(io::ErrorKind::PermissionDenied);
        let why = bench.launch().expect("a launch is refused").to_string();
        for steers in [false, true] {
            let check = bench.check(steers);
            assert_eq!(check.state, State::Fail, "{check:?}");
            assert!(check.says.contains(&why), "{check:?}");
        }
    }

    /// A profile without Hive's hooks is judged all the same: what would keep them from running is said beside it.
    #[test]
    fn a_profile_without_hives_hooks_says_what_else_is_refused() {
        let mut bench = Bench::new("no-hooks");
        fs::write(bench.own(), OFF).expect("a file");
        let check = bench.check(false);
        assert_eq!(check.state, State::Fail, "{check:?}");
        for part in ["holds none of Hive's hooks", "turns every hook off"] {
            assert!(check.says.contains(part), "{part}: {check:?}");
        }
    }

    /// The one refusal of a launch that the doctor leaves unsaid on purpose: the key of the login in the user's own
    /// folder is no project's, whether the check is asked for that profile or for another.
    #[test]
    fn the_key_of_the_login_in_the_users_own_folder_is_not_said() {
        let mut bench = Bench::new("own-helper");
        let of_user = bench.go_to_the_user();
        let mut settings = set_up(&bench.program, &bench.home);
        assert!(laid_over(&mut settings, HELPED));
        fs::write(&of_user, settings.to_string()).expect("a file");
        let users = bench.machine.here.join(PROJECT);
        let named = bench.profile.clone();
        for (profile, variable) in [(&users, None), (&named, None), (&named, Some(&named))] {
            bench.profile = profile.clone();
            if let Some(variable) = variable {
                bench.machine.set(CONFIG_VAR, variable);
            }
            assert_eq!(bench.launch(), Some(Refused::Helper(Where::Project)));
            for steers in [false, true] {
                let check = bench.check(steers);
                assert_eq!(check.state, State::Pass, "{check:?}");
            }
        }
    }

    /// At the root of a checkout the local settings of the folder are those of the root, and are said as one file.
    #[test]
    fn at_the_root_of_a_checkout_each_refusal_is_said_once() {
        let mut bench = Bench::new("at-the-root");
        bench.machine.here = bench.folder.0.join("checkout");
        let local = below(&bench.machine.here, LOCAL);
        for text in [OFF, MODEL, BROKEN] {
            assert!(bench.put(&[(&local, text)]), "{text}");
            let why = bench.launch().expect("a launch is refused").to_string();
            let check = bench.check(false);
            assert!(check.says.contains(&why), "{text}: {check:?}");
            let times = check.says.matches(&local.display().to_string()).count();
            assert_eq!(times, 1, "{text}: {check:?}");
        }
    }

    /// The profile of the user's folder is read as a project's there and as a profile beside, and what it refuses is
    /// said once, and as bad as it is for the profile that the check is asked for, however its folder is spelled.
    #[test]
    fn a_file_that_was_said_as_the_projects_is_not_said_again_as_a_profiles() {
        let mut bench = Bench::new("said-already");
        let of_user = bench.go_to_the_user();
        let user = bench.machine.here.clone();
        let mut off = set_up(&bench.program, &bench.home);
        assert!(laid_over(&mut off, OFF));
        for beside in [user.join(PROJECT), bench.home.join("..").join(PROJECT)] {
            bench.beside = vec![beside];
            for (text, words) in [
                (off.to_string(), "turns every hook off"),
                (BROKEN.to_owned(), "does not read as JSON"),
            ] {
                fs::write(&of_user, &text).expect("a file");
                let check = bench.check(false);
                assert_eq!(check.state, State::Fail, "{check:?}");
                assert_eq!(check.says.matches(words).count(), 1, "{words}: {check:?}");
            }
        }
    }

    /// In the user's folder the profile there is judged as a profile where the check is asked for it, and not as the
    /// settings of a project. One file of a profile beside that was said hides nothing of the other.
    #[test]
    fn a_profile_asked_for_is_said_as_one_and_each_file_by_itself() {
        let mut bench = Bench::new("as-a-profile");
        let of_user = bench.go_to_the_user();
        let users = bench.machine.here.join(PROJECT);
        let mut off = set_up(&bench.program, &bench.home);
        assert!(laid_over(&mut off, OFF));
        fs::write(&of_user, off.to_string()).expect("a file");
        let other = std::mem::replace(&mut bench.profile, users.clone());
        let asked = bench.check(false);
        assert!(asked.says.contains("on this profile"), "{asked:?}");
        assert!(!asked.says.contains("in this folder"), "{asked:?}");
        bench.profile = other;
        bench.beside = vec![users.clone()];
        fs::write(users.join(SERVED), MODEL).expect("a file");
        let both = bench.check(false);
        for file in [of_user, users.join(SERVED)] {
            let named = format!("{}: Hive would start", file.display());
            assert_eq!(both.says.matches(&named).count(), 1, "{both:?}");
        }
    }

    /// In a checkout whose `.claude` is a profile of the person, the status line and the key of the login there are the
    /// person's own. Its settings.local.json is no file of a profile, and a status line there is said.
    #[test]
    fn a_checkout_that_holds_a_profile_says_the_status_line_of_its_local_settings() {
        let mut bench = Bench::new("profile-in-a-checkout");
        let held = bench.project.join(PROJECT);
        let mut own = set_up(&bench.program, &bench.home);
        own["statusLine"]["command"] = json!("own");
        assert!(laid_over(&mut own, HELPED));
        fs::write(held.join(SETTINGS), own.to_string()).expect("a file");
        let words = "sets a status line of its own";
        // The profile is one of the record, and the check is asked for another.
        bench.recorded = vec![held.clone()];
        let recorded = bench.check(true);
        assert_eq!(recorded.state, State::Pass, "{recorded:?}");
        let local = below(&bench.project, LOCAL);
        fs::write(&local, r#"{"statusLine": {"command": "own"}}"#).expect("a file");
        let other = std::mem::replace(&mut bench.profile, held);
        for profile in [bench.profile.clone(), other] {
            bench.profile = profile;
            let check = bench.check(false);
            assert_eq!(check.state, State::Warn, "{check:?}");
            let named = format!("{} {words}", local.display());
            assert_eq!(check.says.matches(&named).count(), 1, "{check:?}");
        }
    }

    /// Puts a link at `link` to the folder `to` of this machine, whose text says no place that Hive asks for, as one
    /// to a share says none, and which reads all the same. `false` on macOS, where no such text is known.
    fn led_elsewhere(link: &Path, to: &Path) -> bool {
        #[cfg(target_os = "linux")]
        std::os::unix::fs::symlink(format!("/proc/self/root{}", to.display()), link)
            .expect("a link is made");
        #[cfg(windows)]
        {
            let to = format!(r"\\?\GLOBALROOT\DosDevices\{}", to.display());
            let made = std::process::Command::new("cmd")
                .args(["/D", "/C", "mklink", "/J"])
                .arg(link)
                .arg(to)
                .output()
                .expect("mklink runs");
            assert!(made.status.success(), "a junction is made: {made:?}");
        }
        #[cfg(target_os = "macos")]
        let _ = (link, to);
        !cfg!(target_os = "macos")
    }

    /// Settings of a profile that a link leads to another machine refuse a launch in the folder that holds it, whether
    /// the check is asked for that profile or for another, and what stands there is said of the profile as well.
    #[test]
    fn a_profile_that_a_link_leads_elsewhere_is_said_in_its_folder() {
        let mut bench = Bench::new("led-elsewhere");
        let kept = bench.folder.0.join("kept");
        let users = bench.folder.0.join(PROJECT);
        fs::create_dir_all(&kept).expect("a folder");
        let set = set_up(&bench.program, &bench.home);
        fs::write(kept.join(SETTINGS), set.to_string()).expect("a file");
        if !led_elsewhere(&users, &kept) {
            return;
        }
        bench.machine.here = bench.folder.0.clone();
        let why = Refused::Away(Where::Project);
        let other = std::mem::replace(&mut bench.profile, users.clone());
        assert_eq!(bench.launch(), Some(why.clone()));
        for (steers, state) in [(false, State::Warn), (true, State::Fail)] {
            let check = bench.check(steers);
            assert_eq!(check.state, state, "{check:?}");
            assert_eq!(check.says.matches(&why.to_string()).count(), 1, "{check:?}");
        }
        bench.profile = other;
        bench.beside = vec![users];
        let mut off = set;
        assert!(laid_over(&mut off, OFF));
        fs::write(kept.join(SETTINGS), off.to_string()).expect("a file");
        assert_eq!(bench.launch(), Some(why.clone()));
        let both = bench.check(false);
        for words in [why.to_string().as_str(), "turns every hook off"] {
            assert_eq!(both.says.matches(words).count(), 1, "{words}: {both:?}");
        }
    }

    /// A folder whose path can be read in more than one way is refused for each of its files in the same words, which
    /// are said once. One whose name ends in a blank is such a folder on Windows, and a plain one elsewhere.
    #[test]
    fn a_folder_of_two_ways_is_said_once() {
        let mut bench = Bench::new("two-ways");
        // Windows keeps the blank in this form of a path alone.
        let start = if cfg!(windows) { r"\\?\" } else { "" };
        let mut here = std::ffi::OsString::from(start);
        here.push(bench.folder.0.join("blank "));
        bench.machine.here = PathBuf::from(here);
        fs::create_dir(&bench.machine.here).expect("a folder whose name ends in a blank");
        let expected = cfg!(windows).then_some(Refused::Unsure);
        assert_eq!(bench.launch(), expected);
        let check = bench.check(false);
        let times = check.says.matches(&Refused::Unsure.to_string()).count();
        let found = (check.state, times);
        let said = expected.map_or((State::Pass, 0), |_| (State::Warn, 1));
        assert_eq!(found, said, "{check:?}");
    }

    /// Every source is said, where a launch says the first alone, and a profile that Hive was not asked for warns
    /// at most, with steer on too.
    #[test]
    fn each_source_is_said_and_a_profile_beside_warns() {
        let folder = Folder::new("each-source");
        let program = folder.0.join("hive");
        let home = folder.0.join("home");
        fs::create_dir_all(&home).expect("the home");
        fs::write(&program, b"the program").expect("the program");
        let (mut machine, profile) = with_profile(&folder.0, &set_up(&program, &home));
        machine.this = program.clone();
        let off = r#"{"disableAllHooks": true}"#;
        machine.managed = ["one.json", "two.json"]
            .map(|name| folder.0.join(name))
            .to_vec();
        for file in &machine.managed {
            fs::write(file, off).expect("a file");
        }
        fs::write(profile.join(SERVED), off).expect("a file");
        machine.policy = Err(io::ErrorKind::PermissionDenied);
        let mut given = machine.given(&home);
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![profile.clone()];
        let check = hooks_where(&given, &|| false);
        assert_eq!(check.state, State::Fail, "{check:?}");
        for part in ["one.json", "two.json", SERVED, "the registry of the user"] {
            assert!(check.says.contains(part), "{part}: {check:?}");
        }
        fs::remove_file(profile.join(SERVED)).expect("removed");
        machine.managed = Vec::new();
        machine.policy = Ok(None);
        let beside = folder.0.join("beside");
        fs::create_dir_all(&beside).expect("a profile");
        fs::write(beside.join(SETTINGS), set_up(&program, &home).to_string()).expect("a file");
        fs::write(beside.join(SERVED), off).expect("a file");
        let mut given = machine.given(&home);
        given.record = Some(crate::doctor::testing::record(&program));
        given.profiles = vec![profile];
        given.beside = vec![beside];
        let check = hooks_where(&given, &|| true);
        assert_eq!(check.state, State::Warn, "{check:?}");
        assert!(check.says.contains(SERVED), "{check:?}");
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
