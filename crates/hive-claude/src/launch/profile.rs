//! What a launch asks of the settings that the session reads: that Hive's setup stands in the
//! profile's user settings (`<profile>/settings.json`, [`crate::setup`]), and that no settings
//! file of the profile or of the workspace sets a variable in its `env` that would override what
//! Hive sets in one place.
//!
//! Hive's setup must stand, so that the hooks of the profile report the session: the hook is the
//! one writer of the end of a turn, and the hooks that a launch adds stand only where a rule can act
//! ([`super::rules`]). For the same reason a file that turns every hook off, with `disableAllHooks`,
//! refuses the launch, naming the file. A variable that a
//! settings file sets reaches the session whatever the launch removes from its environment, and
//! whichever of the files sets it: the profile's, the workspace's shared project settings
//! (`.claude/settings.json`), or its local ones (`.claude/settings.local.json`), under the
//! workspace or at the root of its repository. So a launch where
//! one of them sets one is refused, naming the variable and the file (D5, T37); setup offers to
//! move it. A file that is there and does not read is refused as well, and never passed over.
//!
//! A settings file of the workspace that sets `apiKeyHelper` refuses the launch as well, naming
//! the file: the key that the helper prints ranks above the login of the profile, so it would put
//! the session on another account than the placement's. The key of an API account that a launch
//! sets ranks above it, but the person's own login does not. The profile's own settings may set
//! it: that is the person's login of the profile.
//!
//! Claude Code keeps the local settings of a git repository at its root, as the vendor's settings
//! page says (<https://code.claude.com/docs/en/settings>, "Where Claude Code keeps the local file
//! in a git repository"): a session started in a folder below the root reads the file at the root,
//! and one started in a worktree reads the file at the root of the main checkout. It reads the file
//! under the starting folder instead outside a git repository, where the root is the home folder,
//! on Windows, or where the root, its `.git` or its `.claude` is not its user's, and since
//! version 2.1.211 it still reads a file that an earlier version left there beside the one at the
//! root. So a launch is handed both files where both are there ([`Where::Local`] and
//! [`Where::RootLocal`]), on every system, and checks both: a file that the session would not read
//! refuses a launch at the most, and never lets one through.
//!
//! The managed settings of an administrator (the files of managed settings, the property list of
//! macOS, the registry of Windows and the settings that a server manages) are outside this check by
//! design: they are the policy of whoever runs the machine, which ranks above every file of the
//! person and of the workspace. One thing is asked of those that a launch reads: whether they take back what it
//! gives its session. Where one keeps the hooks of the launch or of the profile from running, or lets a skill
//! run commands as it loads, the launch is refused and says so ([`TAKES`]). It is refused as well where one sets
//! a variable that does the like ([`UNHOOKS`]). A file of an administrator that does not read is passed over,
//! since the harness itself does not start over one.
//!
//! Two sources of managed settings are not the administrator's. The user can write them, and so can a session:
//!
//! - on Windows the policy in the registry of the user, which the harness takes where the administrator manages
//!   nothing ([`super::spawn::Spawn::policy`]);
//! - on every system the copy that the harness keeps in the profile of the settings that a server manages
//!   ([`SERVED`]), which it takes at its start, before the server answers.
//!
//! Both rank above the file of a launch. A launch reads them at each start and holds them against the same
//! table. A variable of the model or the login refuses there too, and so does one of the two that does not
//! read. A launch is stricter here than the harness on purpose. The harness passes over the policy where an
//! administrator manages anything, and over one that does not read. A launch cannot see all that an
//! administrator manages, so it goes by the policy as if it counted.
//!
//! What a launch does not look at: the harness reads each of these again while a session runs. The files that
//! an administrator may put beside `managed-settings.json` are not read, and in WSL the user can often write
//! there. A harness in WSL can also be told to take the policy of Windows, which a launch there does not see.
//! What else managed settings bring, such as a hook of their own, refuses nothing here.
//!
//! A file that reads as JSON and is not an object is refused as one that does not read: Claude
//! Code passes over such a file, and a launch never guesses what it meant.
//!
//! The files are read by the caller and handed over as bytes ([`Settings`]). This module reads no
//! file, and no credential of the profile.

use std::fmt;

use serde_json::Value;

use super::Refused;
use super::env::{UNHOOKS, UNWATCHED, WATCHES, overriding, rerouting};
use crate::hooks::point::HookPoint;
use crate::setup::is_hive_handler;

/// The setting that turns every hook off, those of a launch among them.
const HOOKS_OFF: &str = "disableAllHooks";

/// The managed setting that lets no hook run but those of the managed settings.
const MANAGED_ONLY: &str = "allowManagedHooksOnly";

/// The managed setting that takes skills, agents, hooks and MCP servers from plugins and managed settings
/// alone: all of them, or those that it lists.
const PLUGINS_ONLY: &str = "strictPluginOnlyCustomization";

/// The setting that switches the commands off that stand in a skill or in a command file.
pub(super) const SKILL_SHELL_OFF: &str = "disableSkillShellExecution";

/// The file of the profile's user settings, under the profile.
pub const SETTINGS: &str = "settings.json";

/// The file of the workspace's shared project settings, under the workspace.
pub const PROJECT: &str = ".claude/settings.json";

/// The file of the workspace's local project settings, under the workspace, and under the root of
/// its repository ([`Where::RootLocal`]).
pub const LOCAL: &str = ".claude/settings.local.json";

/// The setting of the program that prints the key of an API account.
pub const HELPER: &str = "apiKeyHelper";

/// The byte order mark of UTF-8, which an editor of Windows may write before the text.
pub(super) const BOM: &[u8] = b"\xEF\xBB\xBF";

/// One of the settings files that a launched session reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Where {
    /// The profile's user settings, [`SETTINGS`].
    Profile,
    /// The workspace's shared project settings, [`PROJECT`].
    Project,
    /// The workspace's local project settings, [`LOCAL`] under the workspace.
    Local,
    /// The local project settings at the root of the workspace's repository, the main checkout's
    /// where the workspace is a worktree: [`LOCAL`] under that root.
    RootLocal,
    /// A file of the settings that the administrator of the machine manages.
    Managed,
    /// The copy that the harness keeps in the profile of the settings that a server manages, [`SERVED`].
    Served,
    /// The policy in the registry of the user ([`super::spawn::Spawn::policy`]).
    OfUser,
}

impl fmt::Display for Where {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profile => write!(f, "the profile's {SETTINGS}"),
            Self::Project => write!(f, "the workspace's {PROJECT}"),
            Self::Local => write!(f, "the workspace's {LOCAL}"),
            Self::RootLocal => write!(f, "the {LOCAL} at the root of the workspace's repository"),
            Self::Managed => write!(f, "the managed settings of the machine"),
            Self::Served => write!(f, "the profile's {SERVED}"),
            Self::OfUser => f.write_str(
                r"the policy in the registry of the user (HKCU\SOFTWARE\Policies\ClaudeCode)",
            ),
        }
    }
}

/// The settings files of a launch, each as its bytes, or `None` where the file is not there, and
/// whether they are those of the default profile.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// The profile's user settings.
    pub profile: Option<Vec<u8>>,
    /// The workspace's shared project settings.
    pub project: Option<Vec<u8>>,
    /// The workspace's local project settings.
    pub local: Option<Vec<u8>>,
    /// The local project settings at the root of the workspace's repository, where that root is
    /// not the workspace.
    pub root_local: Option<Vec<u8>>,
    /// The files of managed settings that are there.
    pub managed: Vec<Vec<u8>>,
    /// The harness's copy of the settings that a server manages, [`SERVED`].
    pub served: Option<Vec<u8>>,
    /// The policy that the keys of the user hold ([`super::spawn::Spawn::policy`]).
    pub policy: Option<String>,
    /// Whether the profile is the default one of the user, which the harness takes where no variable
    /// names another ([`super::env::is_default`]).
    pub default: bool,
}

/// The copy that the harness keeps of the settings that a server manages, under the folder of the profile: the
/// settings themselves, or `{}` where the organisation has none.
pub const SERVED: &str = "remote-settings.json";

/// A key of managed settings, with whether this value of it takes back what a launch gives its session.
pub type Taking = (&'static str, fn(&Value) -> bool);

/// The keys by which managed settings take back what a launch gives its session. A key that is not there takes
/// nothing back.
///
/// The harness does not drop every value that it cannot read. A key with one restrictive value reads as that
/// value, and the texts `"true"` and `"false"` read as what they say; `null` takes the key away. The one that
/// turns every hook off is dropped where it is no Boolean. The rules stand on the vendor's page
/// `managed-settings.md`, "Keys that fail closed", as read on 2026-12-26.
///
/// The last key is a member of the file of the launch ([`super::rules::settings`]), and managed settings rank
/// above that file.
pub const TAKES: [Taking; 4] = [
    (HOOKS_OFF, |value| *value == Value::Bool(true)),
    (MANAGED_ONLY, |value| {
        !(value.is_null() || *value == Value::Bool(false) || value == "false")
    }),
    // Of a list the harness passes over each name that it does not know, and any other value locks all.
    (PLUGINS_ONLY, |value| match value {
        Value::Null | Value::Bool(false) => false,
        Value::Array(locked) => locked.iter().any(|one| one == "hooks"),
        _ => true,
    }),
    (SKILL_SHELL_OFF, |value| {
        !(value.is_null() || *value == Value::Bool(true))
    }),
];

/// Reads one file's bytes as a JSON object, passing over a byte order mark. Text that is not JSON,
/// and JSON that is not an object, does not read.
fn read(bytes: &[u8], at: Where) -> Result<Value, Refused> {
    let text = bytes.strip_prefix(BOM).unwrap_or(bytes);
    match serde_json::from_slice(text) {
        Ok(value @ Value::Object(_)) => Ok(value),
        _ => Err(Refused::Unread(at)),
    }
}

/// Checks the settings of a launch, in this order: the profile's settings are there
/// ([`Refused::NotSetUp`] where not), every file that is there reads as a JSON object
/// ([`Refused::Unread`]), Hive's setup stands in the profile's, a handler of Hive's hook at each
/// point that setup writes ([`Refused::NotSetUp`]), no file turns every hook off
/// ([`Refused::HooksOff`]), and no file's `env` names a variable that
/// overrides the model, the effort or the login, that starts the session without its hooks or that has a mod
/// loaded again, in any case ([`Refused::Overridden`]), and no file of the workspace sets `apiKeyHelper`
/// ([`Refused::Helper`]). Of the managed settings none holds a key that takes back what the launch gives
/// ([`TAKES`], [`Refused::Takes`]) or sets such a variable, and those that the user can write read. One with
/// nothing in it refuses nothing. An administrator may name the model and the login, so in their files only
/// the variables of [`UNHOOKS`] refuse.
pub fn check(settings: &Settings) -> Result<(), Refused> {
    let profile = settings.profile.as_deref().ok_or(Refused::NotSetUp)?;
    let mut read_all = vec![(Where::Profile, read(profile, Where::Profile)?)];
    for (at, bytes) in [
        (Where::Project, &settings.project),
        (Where::Local, &settings.local),
        (Where::RootLocal, &settings.root_local),
    ] {
        if let Some(bytes) = bytes {
            read_all.push((at, read(bytes, at)?));
        }
    }
    if !HookPoint::READ
        .iter()
        .all(|point| handled(&read_all[0].1, point.name()))
    {
        return Err(Refused::NotSetUp);
    }
    let mut managed: Vec<(Where, Value)> = (settings.managed.iter())
        .filter_map(|bytes| read(bytes, Where::Managed).ok())
        .map(|value| (Where::Managed, value))
        .collect();
    let policy = settings.policy.as_deref().map(str::as_bytes);
    for (at, bytes) in [
        (Where::Served, settings.served.as_deref()),
        (Where::OfUser, policy),
    ] {
        if let Some(bytes) = bytes.filter(|bytes| !bytes.trim_ascii().is_empty()) {
            managed.push((at, read(bytes, at)?));
        }
    }
    for (at, value) in &managed {
        let taken = |(key, takes): &&Taking| value.get(key).is_some_and(takes);
        if let Some((key, _)) = TAKES.iter().find(taken) {
            return Err(Refused::Takes(*at, key));
        }
        if let Some(name) = overridden(*at, value) {
            return Err(Refused::Overridden(*at, name));
        }
    }
    for (at, value) in &read_all {
        if value.get(HOOKS_OFF) == Some(&Value::Bool(true)) {
            return Err(Refused::HooksOff(*at));
        }
        if let Some(name) = overridden(*at, value) {
            return Err(Refused::Overridden(*at, name));
        }
    }
    for (at, value) in &read_all[1..] {
        if value.get(HELPER).is_some() {
            return Err(Refused::Helper(*at));
        }
    }
    Ok(())
}

/// Checks, for a session that pays by a key, that no settings file of the workspace leads what it sends to another
/// machine: none names in its `env` a proxy or whom the session trusts ([`super::env::REROUTES`]), whatever the
/// value ([`Refused::Rerouted`]). A repository would otherwise name the machine that reads the key. The profile's
/// settings are the person's own and may, as the environment of the daemon may. What does not read is
/// [`check`]'s to refuse, which comes before.
pub fn keeps_the_way(settings: &Settings) -> Result<(), Refused> {
    for (at, bytes) in [
        (Where::Project, &settings.project),
        (Where::Local, &settings.local),
        (Where::RootLocal, &settings.root_local),
    ] {
        let Some(bytes) = bytes else { continue };
        let settings = read(bytes, at)?;
        let env = settings.get("env").and_then(Value::as_object);
        if let Some(name) = (env.into_iter().flatten()).find_map(|(name, _)| rerouting(name)) {
            return Err(Refused::Rerouted(at, name));
        }
    }
    Ok(())
}

/// The first variable in the `env` of these settings that they may not set for a launched session.
fn overridden(at: Where, settings: &Value) -> Option<&'static str> {
    let env = settings.get("env").and_then(Value::as_object);
    env.into_iter().flatten().find_map(|(name, value)| {
        overriding(name)
            .filter(|known| at != Where::Managed || UNHOOKS.contains(known))
            .filter(|known| *known != WATCHES || value != UNWATCHED)
    })
}

/// Whether a group of the point holds a handler of Hive's hook.
fn handled(settings: &Value, point: &str) -> bool {
    settings
        .get("hooks")
        .and_then(|hooks| hooks.get(point))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|group| group.get("hooks").and_then(Value::as_array))
        .flatten()
        .any(is_hive_handler)
}
