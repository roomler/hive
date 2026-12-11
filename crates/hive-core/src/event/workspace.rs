//! The workspace family: where a workspace is on its node.
//!
//! A workspace has the id that its adapter derives from the node and the folder as the harness
//! reported it, byte for byte (`WorkspaceId::derived`), so two spellings of one folder are two
//! workspaces in the events. The record of a workspace says what the node's file system made of
//! that folder: the folder that it resolved to, on Linux the source of its mount, and the checkout
//! and the repository that hold it. The tree places workspaces from these records alone, on every
//! rebuild and on every node that reads the log, without asking a file system again.
//!
//! A folder is a place of a machine, spelled as the system of its node spells it. It goes into
//! this kind alone, and never into a brief, a body or a resume, as
//! `a_folder_of_a_node_is_carried_by_the_record_of_a_workspace_alone` in `src/seams.rs` holds.

use core::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Depth, EventError, EventFields, Keying, Kind, Source, Version, Who};
use crate::id::{NodeId, WorkspaceId};

/// The system whose rules of paths spell a folder: the system of the node that reported it.
/// Serialised as `"windows"`, `"macos"` or `"linux"`.
#[derive(
    Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum System {
    /// Windows: drives, UNC paths, and paths without case.
    Windows,
    /// macOS: a file system without case by default, and `/private`.
    MacOs,
    /// Linux, WSL among it: paths with case.
    Linux,
}

impl System {
    /// The system that this build runs on, of the three that Hive is built for.
    pub const fn here() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// A folder of a node, as text: the folder that a harness reported, or a folder that the node's
/// file system resolved, spelled as the system of the node spells it.
///
/// It holds any text of 1 to [`Folder::MOST`] characters, as the exported schema counts them,
/// without a zero byte, so the long paths of Windows and folders in any script fit. It is a place
/// of a machine, so it goes into one kind of event alone, the record of a workspace, and never into
/// a brief, a body or a resume. Serialised as the text.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(schema_with = "folder_schema")]
pub struct Folder(String);

/// Why a text is no folder.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FolderError {
    /// The text is empty.
    Empty,
    /// The text holds a zero byte, which no system has in a path.
    Zero,
    /// The text is longer than [`Folder::MOST`] characters.
    Long,
}

impl fmt::Display for FolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "a folder is not empty",
            Self::Zero => "a folder holds no zero byte",
            Self::Long => "a folder is at most 32,768 characters",
        })
    }
}

impl core::error::Error for FolderError {}

impl Folder {
    /// The most characters of a folder. The longest path that Windows reads is 32,767 code units
    /// of UTF-16, which is at most as many characters, so it fits, and a folder of this length is
    /// at most 131,072 bytes, as each character is at most four.
    pub const MOST: usize = 32_768;

    /// The folder of this text, or why it is none.
    pub fn new(text: impl Into<String>) -> Result<Self, FolderError> {
        let text = text.into();
        if text.is_empty() {
            return Err(FolderError::Empty);
        }
        if text.contains('\0') {
            return Err(FolderError::Zero);
        }
        if text.chars().count() > Self::MOST {
            return Err(FolderError::Long);
        }
        Ok(Self(text))
    }

    /// The text.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The workspace that an adapter derives from this folder on this node: the folder byte for
    /// byte, as `WorkspaceId::derived` takes it.
    pub fn workspace(&self, node: NodeId) -> WorkspaceId {
        WorkspaceId::derived(node, &self.0)
    }
}

impl fmt::Debug for Folder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl TryFrom<String> for Folder {
    type Error = FolderError;

    fn try_from(text: String) -> Result<Self, FolderError> {
        Self::new(text)
    }
}

impl From<Folder> for String {
    fn from(folder: Folder) -> Self {
        folder.0
    }
}

/// The schema of a folder: any character but the zero byte, 1 to 32,768 of them. The class names
/// the zero byte by its code point, so it needs no table of Unicode properties.
fn folder_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    crate::schema::text("^[^\\u{0}]+$", 1, Folder::MOST)
}

/// `workspace.recorded`: Hive recorded where a workspace is on its node, from the folder that a
/// harness reported for it.
///
/// The workspace is named by the id that its adapter derives from the node and the folder as
/// reported, and the folder is carried as reported, byte for byte. Beside it stands what the
/// node's file system made of the folder: the folder it resolved to, through every link, junction
/// and short name, on Linux the source of the mount that holds it, and where it is in a checkout of
/// a git repository, the top of the checkout and the common folder of the repository. A folder
/// that did not resolve is recorded with nothing resolved. The system says by whose rules every
/// folder of the record is spelled. The envelope's node is the node of the workspace, whose file
/// system resolved the folder.
///
/// The ingest records a workspace once, when it first meets its folder, so that the tree places it
/// from the log alone. Nobody causes a record, and its events name no actor. Only Hive writes the
/// kind, from the source `hive`, which its check holds, and the kind has no key: each record has a
/// made id. Serialised as
/// `{"workspace":"<id>","system":"linux","folder":"/srv/work/shopfront","resolved":"/srv/work/shopfront","source":"259:3 /work/shopfront","checkout":"/srv/work/shopfront","repository":"/srv/work/shopfront/.git"}`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Recorded {
    /// The workspace, by the id that its adapter derives from the node and the folder as reported.
    pub workspace: WorkspaceId,
    /// The system whose rules of paths spell every folder of the record: the system of the node.
    pub system: System,
    /// The folder as the harness reported it, byte for byte.
    pub folder: Folder,
    /// The folder that the node's file system resolved it to, or `None` where it did not resolve,
    /// as a folder that is gone does not.
    pub resolved: Option<Folder>,
    /// On Linux, the source of the mount that holds the resolved folder: its device as
    /// `major:minor`, a space, and the folder on that device, so that one folder reached through
    /// two bind mounts has one source. `None` on Windows and macOS, and where the folder did not
    /// resolve.
    pub source: Option<Folder>,
    /// Where the resolved folder is in a checkout of a git repository, the top of that checkout,
    /// with the repository beside it, or `None`.
    pub checkout: Option<Folder>,
    /// Where the resolved folder is in a checkout of a git repository, the common folder of that
    /// repository, which every checkout of it on the node shares, with the checkout beside it, or
    /// `None`.
    pub repository: Option<Folder>,
}

impl Kind for Recorded {
    const NAME: &'static str = "workspace.recorded";
    const VERSION: Version = Version::FIRST;
    const DEPTH: (Depth, Depth) = (Depth::Installation, Depth::Installation);
    const WHO: Who = Who::Absent;
    const KEYING: Keying = Keying::Unkeyed;

    /// Only Hive records a workspace, so the source is `hive`. The checkout and the repository come
    /// together or not at all. A source of a mount comes only with the system `linux` and a
    /// resolved folder, which is the folder that the mount holds.
    fn check(&self, event: &EventFields) -> Result<(), EventError> {
        let by_hive = event.source == Source::Hive;
        let together = self.checkout.is_some() == self.repository.is_some();
        let mounted =
            self.source.is_none() || (self.system == System::Linux && self.resolved.is_some());
        if by_hive && together && mounted {
            Ok(())
        } else {
            Err(EventError::Workspace)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::tests::{EVENT, NODE, PERSON, read, round_trip, text};
    use crate::event::{Data, Event};

    const WORKSPACE: &str = "019af463-8f9b-7008-8203-040506070809";
    const RESOLVED: &str = r#""/srv/work/shopfront""#;
    const MOUNT: &str = r#""259:3 /work/shopfront""#;
    const CHECKOUT: &str = r#""/srv/work/shopfront""#;
    const REPOSITORY: &str = r#""/srv/work/shopfront/.git""#;

    /// The data of a record of a workspace on this system, with these texts of JSON for its
    /// optional folders.
    fn data(
        system: &str,
        resolved: &str,
        source: &str,
        checkout: &str,
        repository: &str,
    ) -> String {
        format!(
            r#"{{"workspace":"{WORKSPACE}","system":"{system}","folder":"/srv/work/shopfront/","resolved":{resolved},"source":{source},"checkout":{checkout},"repository":{repository}}}"#
        )
    }

    /// The text of an event of a record with this data, actor and depth, from the source `hive`.
    fn by_hive(data: &str, actor: &str, depth: Depth) -> String {
        text(EVENT, "workspace.recorded", data, actor, depth)
            .replace(r#""source":"hook""#, r#""source":"hive""#)
    }

    /// The text of a record that Hive wrote outside any run, with no actor, as it is written.
    fn recorded(
        system: &str,
        resolved: &str,
        source: &str,
        checkout: &str,
        repository: &str,
    ) -> String {
        by_hive(
            &data(system, resolved, source, checkout, repository),
            "null",
            Depth::Installation,
        )
    }

    #[test]
    fn a_workspace_is_recorded_by_hive_outside_any_run() {
        let full = data("linux", RESOLVED, MOUNT, CHECKOUT, REPOSITORY);
        let event = round_trip(&by_hive(&full, "null", Depth::Installation));
        let Data::WorkspaceRecorded(record) = &event.data else {
            panic!("a record of a workspace: {event:?}");
        };
        assert_eq!(record.system, System::Linux);
        assert_eq!(record.folder.as_str(), "/srv/work/shopfront/");
        assert_eq!(
            record.source.as_ref().map(Folder::as_str),
            Some("259:3 /work/shopfront")
        );
        let gone = recorded("windows", "null", "null", "null", "null");
        round_trip(&gone.replace("/srv/work/shopfront/", "C:\\\\work\\\\shopfront"));
        round_trip(&recorded("macos", RESOLVED, "null", CHECKOUT, REPOSITORY));
        let in_run = by_hive(&full, "null", Depth::Run);
        assert_eq!(read(&in_run).unwrap_err(), EventError::TooDeep);
        let by_person = by_hive(&full, PERSON, Depth::Installation);
        assert_eq!(read(&by_person).unwrap_err(), EventError::Actor);
    }

    /// Refusal: a record that a source other than Hive wrote. Every other source, a named one and
    /// one that a later build may name, is kept unread, and refused when an event is made.
    #[test]
    fn a_record_that_hive_did_not_write_is_refused() {
        let full = recorded("linux", RESOLVED, MOUNT, CHECKOUT, REPOSITORY);
        let mut fields = read(&full).unwrap().into_fields();
        let sources = [
            "launch_stream",
            "hook",
            "telemetry",
            "status_line",
            "transcript_import",
            "api",
        ];
        for source in sources {
            let elsewhere = full.replace(r#""source":"hive""#, &format!(r#""source":"{source}""#));
            assert_eq!(
                read(&elsewhere).unwrap_err(),
                EventError::Workspace,
                "{source}"
            );
        }
        fields.source = Source::Hook;
        assert_eq!(Event::new(fields).unwrap_err(), EventError::Workspace);
    }

    /// Refusal: a checkout without its repository, or a repository without its checkout. Both or
    /// neither is read.
    #[test]
    fn a_checkout_and_a_repository_apart_are_refused() {
        read(&recorded("linux", RESOLVED, "null", CHECKOUT, REPOSITORY)).unwrap();
        read(&recorded("linux", RESOLVED, "null", "null", "null")).unwrap();
        let apart = [
            recorded("linux", RESOLVED, "null", CHECKOUT, "null"),
            recorded("linux", RESOLVED, "null", "null", REPOSITORY),
        ];
        for text in apart {
            assert_eq!(read(&text).unwrap_err(), EventError::Workspace, "{text}");
        }
    }

    /// Refusal: a source of a mount on Windows or macOS, or on Linux without a resolved folder. On
    /// Linux with a resolved folder it is read, and a record on any system may name none.
    #[test]
    fn a_source_of_a_mount_without_linux_and_a_resolved_folder_is_refused() {
        read(&recorded("linux", RESOLVED, MOUNT, "null", "null")).unwrap();
        for system in ["windows", "macos", "linux"] {
            read(&recorded(system, RESOLVED, "null", "null", "null")).unwrap();
        }
        let refused = [
            recorded("windows", RESOLVED, MOUNT, "null", "null"),
            recorded("macos", RESOLVED, MOUNT, "null", "null"),
            recorded("linux", "null", MOUNT, "null", "null"),
        ];
        for text in refused {
            assert_eq!(read(&text).unwrap_err(), EventError::Workspace, "{text}");
        }
    }

    #[test]
    fn a_folder_refuses_empty_text_a_zero_byte_and_more_than_its_most() {
        let longest = "🦀".repeat(Folder::MOST);
        assert_eq!(longest.len(), 131_072);
        let folders = [
            "a",
            "/",
            "C:\\",
            "\\\\?\\C:\\work",
            "/srv/a b\n",
            longest.as_str(),
        ];
        for text in folders {
            let folder = Folder::new(text).unwrap();
            assert_eq!(folder.as_str(), text);
            let written = serde_json::to_string(&folder).unwrap();
            assert_eq!(serde_json::from_str::<Folder>(&written).unwrap(), folder);
        }
        assert_eq!(Folder::new(""), Err(FolderError::Empty));
        assert_eq!(Folder::new("/srv/\0/work"), Err(FolderError::Zero));
        assert_eq!(Folder::new(format!("{longest}a")), Err(FolderError::Long));
        assert_eq!(
            Folder::new("a".repeat(Folder::MOST + 1)),
            Err(FolderError::Long)
        );
        for text in [r#""""#, r#""a\u0000""#, "7", "null"] {
            assert!(serde_json::from_str::<Folder>(text).is_err(), "{text}");
        }
        assert_eq!(
            FolderError::Long.to_string(),
            "a folder is at most 32,768 characters"
        );
    }

    /// A folder gives the workspace that an adapter derives from it on its node, from its bytes as
    /// they are, so two spellings of one folder give two workspaces.
    #[test]
    fn a_folder_gives_the_workspace_that_its_adapter_derives() {
        let node: NodeId = serde_json::from_str(&format!(r#""{NODE}""#)).unwrap();
        let folder = Folder::new("C:\\work\\shopfront").unwrap();
        assert_eq!(
            folder.workspace(node),
            WorkspaceId::derived(node, "C:\\work\\shopfront")
        );
        let other = Folder::new("c:/work/shopfront/").unwrap();
        assert_ne!(other.workspace(node), folder.workspace(node));
    }

    /// A system is written as its name in lower case, and the system of this build is the one
    /// that the standard library names.
    #[test]
    fn a_system_is_written_as_its_name_and_is_the_one_of_this_build() {
        let systems = [System::Windows, System::MacOs, System::Linux];
        assert_eq!(
            serde_json::to_string(&systems).unwrap(),
            r#"["windows","macos","linux"]"#
        );
        for text in [r#""Windows""#, r#""mac_os""#, r#""freebsd""#] {
            assert!(serde_json::from_str::<System>(text).is_err(), "{text}");
        }
        let here = match std::env::consts::OS {
            "windows" => System::Windows,
            "macos" => System::MacOs,
            _ => System::Linux,
        };
        assert_eq!(System::here(), here);
    }
}
