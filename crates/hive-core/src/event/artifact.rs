//! The artifact family: a run produced something to keep (`docs/concepts/run.md`,
//! `docs/concepts/tool.md`, `artifact_add`).

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Version, Who};
use crate::actor::Actor;
use crate::body::BodyRef;
use crate::id::{ExternalId, WorkspaceId};
use crate::name::define_name;
use crate::task::TaskId;

/// `artifact.produced`: the run produced something to keep, such as a commit, a pull request or a
/// file.
///
/// What it is and where it is are facts: its kind, with where it is kept as the kind names it, such
/// as a commit's hash, the number of a pull request or a file's path inside its workspace, and its
/// content as a body where Hive keeps it. A commit and a pull request always name their id, with
/// the workspace in whose repository they lie where the source knows it, since a project may span
/// several repositories; any other artifact names where it is or holds a body. A file's path names
/// its workspace with it, at every depth, since the event names no session whose workspace it could
/// mean. It links any number of tasks, sorted and each once. The actor is none, a person, a
/// schedule or a rule: the agent that recorded it is the envelope's and never the actor, and a
/// person who added it is. Hive records an artifact and writes the kind, which has no key.
/// Serialised as
/// `{"kind":{"kind":"commit","at":"3f9a0c1","workspace":"<id>"},"body":null,"tasks":[]}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Produced {
    /// What kind of artifact it is, and where it is kept.
    pub kind: ArtifactKind,
    /// Its content, as a body, where Hive keeps it.
    pub body: Option<BodyRef>,
    /// The tasks it belongs to, sorted and each once.
    #[schemars(extend("uniqueItems" = true))]
    pub tasks: Vec<TaskId>,
}

impl Kind for Produced {
    const NAME: &'static str = "artifact.produced";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Run, Depth::Turn);
    const WHO: Who = Who::Either;
    const KEYING: Keying = Keying::Unkeyed;

    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        if matches!(event.actor, Some(Actor::Agent { .. })) {
            return Err(EventError::Actor);
        }
        let named = match &self.kind {
            ArtifactKind::Commit { .. } | ArtifactKind::PullRequest { .. } => true,
            ArtifactKind::File { workspace, path } => {
                workspace.is_some() == path.is_some() && (path.is_some() || self.body.is_some())
            }
            ArtifactKind::Reported { at, .. } => at.is_some() || self.body.is_some(),
        };
        let in_order = self.tasks.windows(2).all(|pair| pair[0] < pair[1]);
        if !named || !in_order {
            return Err(EventError::Artifact);
        }
        Ok(())
    }
}

/// What kind of artifact it is, with where it is kept. Hive knows three by name, and keeps any
/// other by a short checked name that the recorder gave it, such as `video`. Serialised with its
/// kind: `{"kind":"commit","at":"3f9a0c1","workspace":"<id>"}`,
/// `{"kind":"pull_request","at":"412","workspace":null}`,
/// `{"kind":"file","workspace":"<id>","path":"out/report.pdf"}` or
/// `{"kind":"reported","name":"video","at":null}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArtifactKind {
    /// A commit.
    Commit {
        /// Its hash.
        at: ExternalId,
        /// The workspace in whose repository the commit lies, or `None` where the source does
        /// not know it.
        workspace: Option<WorkspaceId>,
    },
    /// A pull request.
    PullRequest {
        /// Its number or id.
        at: ExternalId,
        /// The workspace in whose repository the pull request is opened, or `None` where the
        /// source does not know it.
        workspace: Option<WorkspaceId>,
    },
    /// A file.
    File {
        /// The workspace that its path is in, there exactly when the path is.
        workspace: Option<WorkspaceId>,
        /// Its path inside the workspace, or `None` where only its body is kept.
        path: Option<WorkspacePath>,
    },
    /// A kind Hive has no name for.
    Reported {
        /// The name it was recorded with.
        name: ArtifactKindName,
        /// Where it is, by its id in the system that keeps it, or `None`.
        at: Option<ExternalId>,
    },
}

define_name! {
    /// The name that a recorder gave a kind of artifact that Hive has no name for, such as
    /// `video`.
    ArtifactKindName
}

/// The path of a file inside a workspace, relative to the workspace's root, such as
/// `out/report.pdf`.
///
/// It names a place in the workspace and never a place on a machine: it refuses a drive or any
/// `:`, a leading `/`, a `\`, and the segments `.` and `..`, and every segment is non-empty. The one
/// separator is `/`, so a path has one spelling on every platform. At most 1024 characters, as
/// the exported schema counts them, with no control character. Serialised as the text.
#[derive(
    Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "workspace_path_schema")]
pub struct WorkspacePath(String);

impl WorkspacePath {
    /// The longest path, in characters.
    pub const MAX_LEN: usize = 1024;

    /// The path as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for WorkspacePath {
    type Error = PathError;

    fn try_from(text: String) -> Result<Self, PathError> {
        let fits = !text.is_empty()
            && text.chars().count() <= Self::MAX_LEN
            && !text
                .chars()
                .any(|c| c == ':' || c == '\\' || c.is_control())
            && text
                .split('/')
                .all(|segment| !matches!(segment, "" | "." | ".."));
        if fits { Ok(Self(text)) } else { Err(PathError) }
    }
}

impl From<WorkspacePath> for String {
    fn from(path: WorkspacePath) -> Self {
        path.0
    }
}

/// The schema of a path inside a workspace: segments of any character but a control character,
/// `/`, `:` and `\`, joined by `/`, none of them `.` or `..`, at most 1024 characters. The class
/// names the control characters by their code points, so it needs no table of Unicode properties.
fn workspace_path_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let segment = "[^\\u{0}-\\u{1f}\\u{7f}-\\u{9f}/:\\\\]+";
    crate::schema::text_except(
        &format!("^{segment}(?:/{segment})*$"),
        "(?:^|/)\\.\\.?(?:/|$)",
        1,
        WorkspacePath::MAX_LEN,
    )
}

/// A path that is not a path inside a workspace.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PathError;

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a path inside a workspace is relative, separated by /, with no drive, no . or .. and no empty segment",
        )
    }
}

impl core::error::Error for PathError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Event;
    use crate::event::tests::{AGENT, EVENT, PERSON, read, round_trip, text};

    const BODY: &str = "sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";
    const TASK_A: &str = "019af463-8f9b-7001-8203-040506070809";
    const TASK_B: &str = "019af463-8f9b-7002-8203-040506070809";

    fn produced(kind: &str, body: &str, tasks: &str, actor: &str) -> Result<Event, EventError> {
        let data = format!(r#"{{"kind":{kind},"body":{body},"tasks":{tasks}}}"#);
        read(&text(
            EVENT,
            "artifact.produced",
            &data,
            actor,
            Depth::Agent,
        ))
    }

    #[test]
    fn an_artifact_says_what_it_is_and_where() {
        let commit = r#"{"kind":"commit","at":"3f9a0c1","workspace":null}"#;
        let pull = format!(r#"{{"kind":"pull_request","at":"412","workspace":"{TASK_B}"}}"#);
        round_trip(
            &serde_json::to_string(&produced(&pull, "null", "[]", PERSON).unwrap()).unwrap(),
        );
        let file = format!(r#"{{"kind":"file","workspace":"{TASK_A}","path":"out/report.pdf"}}"#);
        let file = file.as_str();
        let bare_file = r#"{"kind":"file","workspace":null,"path":null}"#;
        let video = r#"{"kind":"reported","name":"video","at":"clip-7"}"#;
        let bare_video = r#"{"kind":"reported","name":"video","at":null}"#;
        let body = format!(r#""{BODY}""#);
        let both = format!(r#"["{TASK_A}","{TASK_B}"]"#);
        round_trip(
            &serde_json::to_string(&produced(commit, "null", &both, "null").unwrap()).unwrap(),
        );
        assert!(produced(file, "null", "[]", PERSON).is_ok());
        assert!(produced(bare_file, &body, "[]", "null").is_ok());
        assert!(produced(video, "null", "[]", "null").is_ok());
        let artifact = EventError::Artifact;
        assert_eq!(
            produced(bare_file, "null", "[]", "null").unwrap_err(),
            artifact
        );
        assert_eq!(
            produced(bare_video, "null", "[]", "null").unwrap_err(),
            artifact
        );
        let no_workspace = r#"{"kind":"file","workspace":null,"path":"out/report.pdf"}"#;
        let only_workspace = format!(r#"{{"kind":"file","workspace":"{TASK_A}","path":null}}"#);
        for kind in [no_workspace, only_workspace.as_str()] {
            assert_eq!(produced(kind, &body, "[]", "null").unwrap_err(), artifact);
        }
        let without = r#"{"kind":"file","path":"out/report.pdf"}"#;
        assert_eq!(
            produced(without, "null", "[]", "null").unwrap_err(),
            artifact
        );
        let swapped = format!(r#"["{TASK_B}","{TASK_A}"]"#);
        let twice = format!(r#"["{TASK_A}","{TASK_A}"]"#);
        assert_eq!(
            produced(commit, "null", &swapped, "null").unwrap_err(),
            artifact
        );
        assert_eq!(
            produced(commit, "null", &twice, "null").unwrap_err(),
            artifact
        );
        let no_hash = r#"{"kind":"commit","at":null}"#;
        assert!(matches!(
            produced(no_hash, &body, "[]", "null"),
            Err(EventError::Data { .. })
        ));
        let agent = format!(r#"{{"kind":"agent","agent":"{AGENT}"}}"#);
        assert_eq!(
            produced(commit, "null", "[]", &agent).unwrap_err(),
            EventError::Actor
        );
    }

    #[test]
    fn a_reported_kind_is_a_checked_name() {
        for name in ["Video", "a video", ""] {
            let kind = format!(r#"{{"kind":"reported","name":"{name}","at":"clip-7"}}"#);
            assert!(matches!(
                produced(&kind, "null", "[]", "null"),
                Err(EventError::Data { .. })
            ));
        }
    }

    #[test]
    fn a_file_is_named_inside_its_workspace_and_never_on_a_machine() {
        for path in [
            "report.pdf",
            "out/report.pdf",
            "a/b.c/d",
            ".github/ci.yml",
            "x..y",
        ] {
            assert_eq!(
                WorkspacePath::try_from(path.to_owned()).map(String::from),
                Ok(path.to_owned())
            );
        }
        let accented = "é".repeat(WorkspacePath::MAX_LEN);
        assert!(
            WorkspacePath::try_from(accented).is_ok(),
            "characters, not bytes"
        );
        let long = "a".repeat(WorkspacePath::MAX_LEN + 1);
        for path in [
            "",
            "/etc/passwd",
            "C:/work/report.pdf",
            "C:report.pdf",
            "out\\report.pdf",
            "\\\\server\\share",
            "../secret",
            "out/../../secret",
            "out/./report.pdf",
            "out//report.pdf",
            "out/",
            "a\nb",
            "report.pdf:stream",
            &long,
        ] {
            assert_eq!(
                WorkspacePath::try_from(path.to_owned()),
                Err(PathError),
                "{path:?}"
            );
        }
        let file = format!(r#"{{"kind":"file","workspace":"{TASK_A}","path":"/etc/passwd"}}"#);
        assert!(matches!(
            produced(&file, "null", "[]", "null"),
            Err(EventError::Data { .. })
        ));
    }
}
