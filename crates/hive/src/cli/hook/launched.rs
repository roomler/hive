//! A session that Hive launched: when the hook that setup wrote stands down.
//!
//! A session that Hive launched gets hooks of Hive's own from its launch, which carry the word
//! `--launched`, at the points at which a rule can answer. The hooks that setup wrote into the
//! settings of the profile run beside them there, and an input must not be taken twice: a request of
//! a permission makes its id, so the person would be asked twice. So the hook of setup stands down
//! ([`Delivered::StoodDown`]): it posts nothing, keeps nothing, counts nothing and writes nothing.
//!
//! An input taken twice does little harm, and one that is lost is lost for good. So the hook stands
//! down only where it knows that the hook of the launch hands this very input over, which is where
//! all of this holds ([`hands_over`]), and hands the input over as ever otherwise:
//!
//! - its own words do not hold `--launched`;
//! - the variable `HIVE_LAUNCHED_SESSION` reads ([`Launched`]). The launch sets it only where it
//!   gave its session hooks;
//! - the variable names the point of the input as one of those at which the launch gave a hook. The
//!   points come from the launch and not from this build, which may be another one;
//! - the home of this hook is the one whose daemon launched the session: the folder that the
//!   variable names lies in the folder of the sessions of that home. A user may have two homes side
//!   by side, each with a hook in the settings of one profile, and the hook of the launch hands its
//!   inputs to the home that launched the session alone;
//! - the harness that runs this hook is the one that the launch started. The keeper of the session
//!   records that harness in the folder that the variable names (`daemon/launched/keeper.rs`,
//!   [`Record`]), and Claude Code names its own process to each of its hooks in `CLAUDE_PID`. The two
//!   are held against each other by the id, the time at which the system made the process, and on
//!   Linux the boot from which that time counts.
//!
//! The last is what tells the harness of the launch from a second one. An agent can start `claude`
//! in a shell of its session, also with `--resume` and the id of that very session. The second
//! harness inherits the variable and has none of the launch's hooks, so the hook of setup is the
//! only one that hands its inputs over. Its process is another, whoever its parent is: on Linux the
//! keeper takes up the orphans below it, so a second harness can become a child of the keeper as the
//! first is, and the parent of a harness is no sign.
//!
//! The harness's id of the session is no condition. After a `/clear` the same process goes on under a
//! new id with the same hooks, and the hook of setup stands down as before.
//!
//! # What it does not know
//!
//! - A launch that starts the harness through another program, as a script, has that program in its
//!   record. The harness names another process, and each input is handed over twice.
//! - Claude Code names its process to its hooks since 2.1.214, and to the commands of its shell tools
//!   as well. A second harness older than that, started within the session, hands on the
//!   `CLAUDE_PID` that it inherited, passes for the harness of the launch, and its inputs at these
//!   points are lost. Every release that the adapter was tested against names itself.
//!
//! # What it costs
//!
//! A hook without the variable looks for it in its environment, and that is all. With it, the hook
//! reads the name of its point out of its input, and at a point that the variable names it holds two
//! paths against each other, reads one small file and asks the system for one time. No question walks
//! the processes of the node.

use std::ffi::OsString;
use std::fmt;
use std::path::Path;

use hive_claude::adapter::HARNESS as CLAUDE_CODE;
use hive_claude::hooks::point::HookPoint;
use hive_claude::setup::launched::Launched;
use hive_claude::setup::{LAUNCHED_SESSION, LAUNCHED_WORD};
use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use uuid::Uuid;

#[cfg(doc)]
use super::Delivered;
use crate::daemon::home::read_own;
use crate::daemon::launched::keeper::{Record, TREE, boot, start_of};
use crate::daemon::launched::part::SESSIONS;
use crate::setup::binary::same_file;

#[cfg(test)]
mod tests;

/// The most bytes of the record of a keeper that the hook reads, far more than one takes.
const RECORD_MOST: usize = 4096;

/// What the launch of the session says to a hook of `harness` that setup wrote, run with the words
/// `words`, from the variable [`LAUNCHED_SESSION`] as `env` reads it. `None` where the words hold
/// [`LAUNCHED_WORD`], as those of the hook of the launch do, for another harness than Claude Code,
/// and where the variable is not there or does not read.
pub fn said(
    harness: &str,
    words: &[&str],
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Option<Launched> {
    if harness != CLAUDE_CODE || words.contains(&LAUNCHED_WORD) {
        return None;
    }
    Launched::read(env(LAUNCHED_SESSION)?.to_str()?)
}

/// Whether the hook of the launch that said `launched` hands over to the home `home` the input `body`
/// of a hook whose harness runs as the process `harness`, so that the hook of setup that writes to
/// that home stands down (the module doc). `cut` says that the input is longer than `body`, which
/// holds its start.
pub fn hands_over(
    launched: &Launched,
    home: &Path,
    harness: Option<u32>,
    body: &[u8],
    cut: bool,
) -> bool {
    point_of(body, cut).is_some_and(|point| launched.gives(point))
        && is_of_home(launched.folder(), home)
        && harness.is_some_and(|id| is_the_harness(launched.folder(), id))
}

/// Whether the daemon of the home `home` launched the session whose folder is `folder`: the folder
/// lies in the folder of the sessions of that home, however the two paths are written. A home that
/// lies inside another is not that other one.
fn is_of_home(folder: &Path, home: &Path) -> bool {
    let ours = home.join(SESSIONS);
    folder
        .parent()
        .is_some_and(|sessions| sessions == ours || same_file(sessions, &ours))
}

/// Whether the process `id` is the harness that the keeper of the session in `folder` started, by the
/// keeper's record. A record that is not there, is not the user's own, or does not read says no, as
/// one does that does not say when its harness started, and on Linux in which boot.
fn is_the_harness(folder: &Path, id: u32) -> bool {
    let Ok(bytes) = read_own(&folder.join(TREE), RECORD_MOST) else {
        return false;
    };
    let Ok(record) = serde_json::from_slice::<Record>(&bytes) else {
        return false;
    };
    names(&record, id, start_of(id), boot())
}

/// Whether `record` names the process `id`, which the system made at `start` in the boot `boot`.
fn names(record: &Record, id: u32, start: Option<u64>, boot: Option<Uuid>) -> bool {
    record.harness == id
        && record.start.is_some()
        && record.start == start
        && record.boot == boot
        && (record.boot.is_some() || !cfg!(target_os = "linux"))
}

/// The point of which `body` is the input. An input that does not read is of no point; one that was
/// `cut` cannot read to its end, and its point is the one that it names before the cut.
fn point_of(body: &[u8], cut: bool) -> Option<HookPoint> {
    let mut named = None;
    let mut read = serde_json::Deserializer::from_slice(body);
    let whole = PointIn(&mut named)
        .deserialize(&mut read)
        .and_then(|()| read.end());
    if whole.is_err() && !cut {
        return None;
    }
    HookPoint::named(&named?)
}

/// Reads an input for the name of its point and passes over everything else, so that the result of a
/// tool of megabytes is not taken into memory a second time. What it found stands also where the
/// input breaks off after it.
struct PointIn<'a>(&'a mut Option<String>);

impl<'de> DeserializeSeed<'de> for PointIn<'_> {
    type Value = ();

    fn deserialize<D: serde::Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        input.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for PointIn<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the input of a hook")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut input: A) -> Result<(), A::Error> {
        while let Some(key) = input.next_key::<String>()? {
            if key == "hook_event_name" {
                *self.0 = Some(input.next_value()?);
            } else {
                input.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }
}
