//! What a launch asks of the settings that the session reads: that Hive's setup stands in the
//! profile's user settings (`<profile>/settings.json`, [`crate::setup`]), and that no settings
//! file of the profile or of the workspace sets a variable in its `env` that would override what
//! Hive sets in one place.
//!
//! Hive's setup must stand, so that the hooks of the profile report the session: the hook is the
//! one writer of the end of a turn, and a launch passes no hooks of its own (D9). A variable that a
//! settings file sets reaches the session whatever the launch removes from its environment, and
//! whichever of the files sets it: the profile's, the workspace's shared project settings
//! (`.claude/settings.json`) or its local ones (`.claude/settings.local.json`). So a launch where
//! one of them sets one is refused, naming the variable and the file (D5, T37); setup offers to
//! move it. A file that is there and does not read is refused as well, and never passed over.
//!
//! The files are read by the caller and handed over as bytes ([`Settings`]). This module reads no
//! file, and no credential of the profile.

use std::fmt;

use serde_json::Value;

use super::Refused;
use super::env::overriding;
use crate::hooks::point::HookPoint;
use crate::setup::is_hive_handler;

/// The file of the profile's user settings, under the profile.
pub const SETTINGS: &str = "settings.json";

/// The file of the workspace's shared project settings, under the workspace.
pub const PROJECT: &str = ".claude/settings.json";

/// The file of the workspace's local project settings, under the workspace.
pub const LOCAL: &str = ".claude/settings.local.json";

/// The byte order mark of UTF-8, which an editor of Windows may write before the text.
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// One of the settings files that a launched session reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Where {
    /// The profile's user settings, [`SETTINGS`].
    Profile,
    /// The workspace's shared project settings, [`PROJECT`].
    Project,
    /// The workspace's local project settings, [`LOCAL`].
    Local,
}

impl fmt::Display for Where {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Profile => write!(f, "the profile's {SETTINGS}"),
            Self::Project => write!(f, "the workspace's {PROJECT}"),
            Self::Local => write!(f, "the workspace's {LOCAL}"),
        }
    }
}

/// The settings files of a launch, each as its bytes, or `None` where the file is not there.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    /// The profile's user settings.
    pub profile: Option<Vec<u8>>,
    /// The workspace's shared project settings.
    pub project: Option<Vec<u8>>,
    /// The workspace's local project settings.
    pub local: Option<Vec<u8>>,
}

/// Reads one file's bytes as JSON, passing over a byte order mark.
fn read(bytes: &[u8], at: Where) -> Result<Value, Refused> {
    let text = bytes.strip_prefix(BOM).unwrap_or(bytes);
    serde_json::from_slice(text).map_err(|_| Refused::Unread(at))
}

/// Checks the settings of a launch, in this order: the profile's settings are there
/// ([`Refused::NotSetUp`] where not), every file that is there reads as JSON
/// ([`Refused::Unread`]), Hive's setup stands in the profile's, a handler of Hive's hook at each
/// point that setup writes ([`Refused::NotSetUp`]), and no file's `env` names a variable that
/// overrides the model, the effort or the login, in any case ([`Refused::Overridden`]).
pub fn check(settings: &Settings) -> Result<(), Refused> {
    let profile = settings.profile.as_deref().ok_or(Refused::NotSetUp)?;
    let mut read_all = vec![(Where::Profile, read(profile, Where::Profile)?)];
    for (at, bytes) in [
        (Where::Project, &settings.project),
        (Where::Local, &settings.local),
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
    for (at, value) in &read_all {
        let named = value
            .get("env")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|env| env.keys())
            .find_map(|name| overriding(name));
        if let Some(name) = named {
            return Err(Refused::Overridden(*at, name));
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
