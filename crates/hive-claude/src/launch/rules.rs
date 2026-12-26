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
//! The harness goes on with a call whose hook gave no answer: one that it cancelled at its `timeout`, one
//! that could not start, and one that ended with another code than 0 or 2. Nobody judged such a call. So at
//! the points where the harness can be told to stop there, at a call and at a prompt, the hook of a
//! launch says `onFailure`: `block` ([`stops`]), which the page "Hooks reference" of Claude Code gives
//! from release [`STOPS_FROM`] on. No launch starts an earlier one, as Hive was tested with none. The
//! program of Hive ends with 0 in each of its own ways, also where it refuses, so the harness stops only
//! what the program could not answer.
//!
//! A session can write the settings files of its folder and of its person, and the harness takes one over that
//! changed while the session runs. `disableAllHooks` in it would take the hooks of the launch away. So this
//! file says `false` there: the file that `--settings` names ranks above all of them but the managed ones,
//! and the harness reads it once, at the start. The managed ones are not the administrator's alone: the user
//! can write some of them. A launch reads these at each start and refuses where managed settings take back a
//! member of this file ([`super::profile::TAKES`]). It does not look again while the session runs, and the
//! harness does.
//!
//! What else such a file adds would reach the session all the same: a hook of its own can change the words of a
//! call after this one judged them, and the variables in it come to this one as well. So the file has one hook
//! more, at the point before the harness takes a change over ([`KEEPS_AT`]). It says no to each, of a settings
//! file as of a skill and an agent file, so it has no matcher. The program answers there by itself, and where it
//! fails the harness leaves the change out as well. A program of Hive from before [`KEEPS_WORD`] passes over the
//! word, says nothing and ends with 0, so there the change comes in: that is met where an older Hive is put back
//! at the same place while a session goes on that a newer one launched.
//!
//! A command that stands in a skill or in a command file runs as the harness loads it, and the harness asks no
//! hook of a call about it. So no rule would judge it, and no rule would search what it prints. The file says
//! `disableSkillShellExecution`, and the harness then puts words in the place of each such command.
//!
//! The file is written whole at each start of a process of the session, a resume and a fork among
//! them, in a folder made for its user alone ([`write`]): it names a program that the session
//! runs, so no one else may write it. It holds no secret.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::env::make_own_folder;
use super::profile::{SETTINGS, SKILL_SHELL_OFF};
use crate::hooks::point::HookPoint;
use crate::render::write_own;
use crate::setup::{HOME_WORD, HOOK_ARGS, KEEPS_AT, KEEPS_WORD, LAUNCHED_WORD, TIMEOUT};

/// What the hooks of a launched session run: the program of Hive, and the home of its daemon.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hook {
    /// The program, by an absolute path.
    pub binary: PathBuf,
    /// The home of the daemon that launches.
    pub home: PathBuf,
}

/// The seconds that the harness gives the hook of a launch at a point where it stops what the hook gave no
/// answer to ([`stops`]). The start of the program counts in it, which took up to 2.5 seconds on a machine with
/// every processor and the disk busy. At every other point the hook has [`TIMEOUT`], as those of setup.
pub const STOPS_AFTER: u32 = 10;

/// The first release of Claude Code that reads `onFailure`. An earlier one goes on with a call whose hook it
/// cancelled, whatever the file says.
pub const STOPS_FROM: &str = "2.1.295";

/// Whether the harness stops what it was about at `point` where the hook of a launch fails (the module doc).
///
/// An end of a turn or of a sub-agent is not stopped so, since the harness does not read the field there. The
/// result of a call has come by then, and the harness gives it on whatever the field says. The rules at the ask
/// for a permission let it go on where they give no answer, so the hook does as well.
pub fn stops(point: HookPoint) -> bool {
    matches!(point, HookPoint::PreToolUse | HookPoint::UserPromptSubmit)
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
/// with one handler, which the harness waits for, and whose failure stops a call and a prompt ([`stops`]). One
/// handler more holds the session to these settings ([`KEEPS_AT`]). It
/// says as well that hooks run and that the commands in a skill do not, which no other settings file of the
/// session can take back (the module doc).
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
    let (command, home) = (text(&hook.binary)?, text(&hook.home)?);
    let group = |own: &[&str], stops: bool| {
        let words = [&HOOK_ARGS[..], own, &[HOME_WORD, &home]].concat();
        let mut handler = json!({
            "type": "command",
            "command": command,
            "args": words,
            "timeout": TIMEOUT,
        });
        if stops {
            handler["timeout"] = STOPS_AFTER.into();
            handler["onFailure"] = "block".into();
        }
        json!([{ "hooks": [handler] }])
    };
    let mut hooks: Map<String, Value> = points()
        .map(|point| {
            (
                point.name().to_owned(),
                group(&[LAUNCHED_WORD], stops(point)),
            )
        })
        .collect();
    let keeps = group(&[LAUNCHED_WORD, KEEPS_WORD], true);
    hooks.insert(KEEPS_AT.to_owned(), keeps);
    let settings = json!({
        "disableAllHooks": false,
        (SKILL_SHELL_OFF): true,
        "hooks": hooks,
    });
    Ok(settings.to_string())
}
