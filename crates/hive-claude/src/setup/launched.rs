//! What a launch of Hive says to the hooks of its session, in the variable [`LAUNCHED_SESSION`].
//!
//! A launch gives its session hooks of its own at some points, each with the word
//! [`LAUNCHED_WORD`], and they run beside the hooks that setup wrote into the settings of the
//! profile. The hook of setup reads this variable to know at which points it has nothing to do
//! (`crates/hive/src/cli/hook/launched.rs`).
//!
//! The variable is one line of JSON, written by [`Launched::text`] and read by [`Launched::read`]
//! alone: `{"session":"<id>","folder":"<path>","points":["PreToolUse"]}`. The launch sets it only
//! where it gave the hooks, and takes an inherited one out of the environment of its session
//! otherwise. It names a point only where its hook there takes every input of the point. A hook of
//! the launch with a matcher takes those of some tools alone, and the hook of setup would leave those
//! of the others to nobody.
//!
//! Every process that the session starts inherits the variable, a second harness among them, which
//! may resume the same session and has none of these hooks. So the variable by itself says nothing
//! of the process that reads it. It names the folder of the launched session, where the keeper
//! records the one harness that it started, and the hook holds its own harness against that record.
//!
//! [`LAUNCHED_SESSION`]: super::LAUNCHED_SESSION
//! [`LAUNCHED_WORD`]: super::LAUNCHED_WORD

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::hooks::point::HookPoint;

/// What a launch says to the hooks of its session (the module doc).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Launched {
    /// The harness's id of the session, as the launch gave it. It is no condition of anything: the
    /// harness goes on under another id after a `/clear`, with the same hooks.
    session: String,
    /// The folder of the session, where its keeper records the harness that it started.
    folder: String,
    /// The names of the points at which the launch gave the session a hook for every input of the
    /// point.
    points: BTreeSet<String>,
}

impl Launched {
    /// What the launch of the session `session` says that gave it a hook for every input of each of
    /// `points`, with no matcher (the module doc), and whose keeper keeps its record in `folder`, an
    /// absolute path: that of the session in the home whose daemon launched it.
    pub fn new(session: &str, folder: &str, points: impl IntoIterator<Item = HookPoint>) -> Self {
        Self {
            session: session.to_owned(),
            folder: folder.to_owned(),
            points: points
                .into_iter()
                .map(|point| point.name().to_owned())
                .collect(),
        }
    }

    /// The value of the variable. JSON takes every text, so the empty value, which would say nothing
    /// to a hook, is never given.
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// What the value `text` of the variable says. `None` where it does not read, as a value of
    /// another build may not, and where its folder is no absolute path, which a hook would look for
    /// in the folder of its session.
    pub fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text)
            .ok()
            .filter(|launched: &Self| launched.folder().is_absolute())
    }

    /// The harness's id of the session, as the launch gave it.
    pub fn session(&self) -> &str {
        &self.session
    }

    /// The folder of the session, where its keeper records the harness that it started.
    pub fn folder(&self) -> &Path {
        Path::new(&self.folder)
    }

    /// Whether the launch gave the session a hook for every input of `point`.
    pub fn gives(&self, point: HookPoint) -> bool {
        self.points.contains(point.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder of a session on the system of the test, with a space and a letter beyond ASCII.
    const FOLDER: &str = if cfg!(windows) {
        "C:\\hive home\\sessions\\\u{e9}t\u{e9}"
    } else {
        "/hive home/sessions/\u{e9}t\u{e9}"
    };

    /// What the launch writes, the hook reads back, and the points are those that the launch gave.
    #[test]
    fn what_a_launch_says_reads_back() {
        let said = Launched::new("one", FOLDER, [HookPoint::Stop, HookPoint::PreToolUse]);
        let read = Launched::read(&said.text()).expect("the value reads");
        assert_eq!(read, said);
        assert_eq!(
            (read.session(), read.folder()),
            ("one", Path::new(FOLDER)),
            "the session and its folder"
        );
        let given: Vec<HookPoint> = HookPoint::READ
            .iter()
            .copied()
            .filter(|point| read.gives(*point))
            .collect();
        assert_eq!(given.len(), 2, "{given:?}");
        assert!(read.gives(HookPoint::Stop) && read.gives(HookPoint::PreToolUse));
    }

    /// The form is a contract between two builds: a launch of one build and a hook of another.
    #[test]
    fn the_form_of_the_variable_stays() {
        let folder = if cfg!(windows) { "C:/s" } else { "/s" };
        assert_eq!(
            Launched::new("one", folder, [HookPoint::Stop, HookPoint::PreToolUse]).text(),
            format!(r#"{{"session":"one","folder":"{folder}","points":["PreToolUse","Stop"]}}"#)
        );
    }

    /// A value that says less, more or something else than this build knows is no value.
    #[test]
    fn a_value_that_does_not_read_says_nothing() {
        let folder = if cfg!(windows) { "C:/s" } else { "/s" };
        for text in [
            String::new(),
            "one".to_owned(),
            r#"{"session":"one","folder":"sessions/one","points":["Stop"]}"#.to_owned(),
            format!(r#"{{"session":"one","folder":"{folder}"}}"#),
            format!(r#"{{"session":"one","points":["Stop"],"folder":"{folder}","only":"x"}}"#),
            format!(r#"{{"session":"one","folder":"{folder}","points":"Stop"}}"#),
        ] {
            assert_eq!(Launched::read(&text), None, "{text}");
        }
    }
}
