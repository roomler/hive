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
//! person and of the workspace. One thing is asked of the files of them: where one turns every hook
//! off, or lets no hook run but its own (`allowManagedHooksOnly`), the launch is refused and says
//! so, since no hook would report the session and no rule would act in it. A file of them that does
//! not read is passed over.
//!
//! A file that reads as JSON and is not an object is refused as one that does not read: Claude
//! Code passes over such a file, and a launch never guesses what it meant.
//!
//! The files are read by the caller and handed over as bytes ([`Settings`]). This module reads no
//! file, and no credential of the profile.

use std::fmt;

use serde_json::Value;

use super::Refused;
use super::env::{UNWATCHED, WATCHES, overriding};
use crate::hooks::point::HookPoint;
use crate::setup::is_hive_handler;

/// The setting that turns every hook off, those of a launch among them.
const HOOKS_OFF: &str = "disableAllHooks";

/// The managed setting that lets no hook run but those of the managed settings.
const MANAGED_ONLY: &str = "allowManagedHooksOnly";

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
const BOM: &[u8] = b"\xEF\xBB\xBF";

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
}

impl fmt::Display for Where {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profile => write!(f, "the profile's {SETTINGS}"),
            Self::Project => write!(f, "the workspace's {PROJECT}"),
            Self::Local => write!(f, "the workspace's {LOCAL}"),
            Self::RootLocal => write!(f, "the {LOCAL} at the root of the workspace's repository"),
            Self::Managed => write!(f, "the managed settings of the machine"),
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
    /// Whether the profile is the default one of the user, which the harness takes where no variable
    /// names another ([`super::env::is_default`]).
    pub default: bool,
}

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
/// ([`Refused::Helper`]).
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
    let on = |value: &Value, key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
    let kept_off = settings
        .managed
        .iter()
        .filter_map(|bytes| read(bytes, Where::Managed).ok())
        .any(|value| on(&value, HOOKS_OFF) || on(&value, MANAGED_ONLY));
    if kept_off {
        return Err(Refused::HooksOff(Where::Managed));
    }
    for (at, value) in &read_all {
        if on(value, HOOKS_OFF) {
            return Err(Refused::HooksOff(*at));
        }
        let named = value
            .get("env")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .find_map(|(name, value)| {
                overriding(name).filter(|known| *known != WATCHES || value != UNWATCHED)
            });
        if let Some(name) = named {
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
