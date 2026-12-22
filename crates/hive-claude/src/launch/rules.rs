//! The hooks that a launch gives its session, through which a rule of the person acts in it.
//!
//! The entries that setup writes in a profile do not wait, but at the ends of a turn and of a
//! session ([`crate::setup`]), so that Hive's time is never the person's: the harness reads no
//! refusal there. A session that Hive launches has no person who waits, so its launch adds one
//! handler that waits at each point where a rule can act ([`crate::reply::points`]), in a settings
//! file of the session's own folder that `--settings` names. The harness merges it with the
//! profile's, which goes on reporting the session at every other point. The two never take one hook
//! twice: the environment of the session says at which points it was given one, and names its folder
//! ([`crate::setup::LAUNCHED_SESSION`]). There the entry of the profile stands down, at these points
//! alone.
//!
//! The handler is the daemon's own program with the daemon's own home, whatever binary, home or
//! form the profile's entries name, so that the hook of a launched session reaches the daemon that
//! launched it. Its words say that the launch gave it ([`LAUNCHED_WORD`]), which no entry of setup does,
//! so setup never takes it for one of its own.
//!
//! The file is written whole at each start of a process of the session, a resume and a fork among
//! them, in a folder made for its user alone ([`write`]): it names a program that the session
//! runs, so no one else may write it. It holds no secret.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::env::make_own_folder;
use super::profile::SETTINGS;
use crate::hooks::point::HookPoint;
use crate::render::write_own;
use crate::setup::{HOME_WORD, HOOK_ARGS, LAUNCHED_WORD, TIMEOUT};

/// What the hooks of a launched session run: the program of Hive, and the home of its daemon.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hook {
    /// The program, by an absolute path.
    pub binary: PathBuf,
    /// The home of the daemon that launches.
    pub home: PathBuf,
}

/// The folder of the hooks of a launched session, under the session's own.
const FOLDER: &str = "hooks";

/// The settings file of a session, in a folder of its own under the session's.
pub fn file(folder: &Path) -> PathBuf {
    folder.join(FOLDER).join(SETTINGS)
}

/// The points at which a launch gives its session a hook: each at which a rule can act, which are
/// the points of a rule that the adapter declares, where its hook asks the rule list. The hook
/// has no matcher at any, so it takes every input there, and the entry of setup may stand down.
pub fn points() -> impl Iterator<Item = HookPoint> {
    let declared = crate::reply::points();
    HookPoint::READ.iter().copied().filter(move |point| {
        point
            .rule_point()
            .is_some_and(|at| declared.contains_key(&at))
    })
}

/// Writes the settings of a launched session into their file, in a folder made for its user alone.
pub fn write(folder: &Path, hook: &Hook) -> io::Result<()> {
    let settings = settings(hook)?;
    make_own_folder(&folder.join(FOLDER))?;
    write_own(&file(folder), &settings)
}

/// The text of the settings of a launched session: one group at each point where a rule can act,
/// with one handler, which the harness waits for.
///
/// # Errors
///
/// Where the program or the home is a path that is no text, which no settings file can name.
pub fn settings(hook: &Hook) -> io::Result<String> {
    let text = |path: &Path| {
        path.to_str().map(str::to_owned).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the program of Hive or its home is a path that is no text, so no hook can name it",
            )
        })
    };
    let mut args: Vec<String> = HOOK_ARGS.iter().map(|word| (*word).to_owned()).collect();
    args.extend([
        LAUNCHED_WORD.to_owned(),
        HOME_WORD.to_owned(),
        text(&hook.home)?,
    ]);
    let group = json!([{ "hooks": [{
        "type": "command",
        "command": text(&hook.binary)?,
        "args": args,
        "timeout": TIMEOUT,
    }] }]);
    let hooks: Map<String, Value> = points()
        .map(|point| (point.name().to_owned(), group.clone()))
        .collect();
    Ok(json!({ "hooks": hooks }).to_string())
}
