//! Ids derived from what a harness reported.
//!
//! An id that Hive gives to something a harness reported, such as a session, a turn or a tool use,
//! is derived from what was reported, so that every source and every store that reads the report
//! derives the same id without asking anyone. One function derives every such id, with one layout
//! of the bytes. An adapter in another language derives the same id from the same bytes.
//!
//! The bytes, in this order:
//!
//! 1. the 8 bytes of the ASCII text `hive-id/`, which names this family of layouts, and the
//!    layout, the byte 1;
//! 2. the name of the type, such as `session`, in ASCII, and a zero byte;
//! 3. the 16 bytes of the UUID of what the thing belongs to, such as the session of a turn, or 16
//!    zero bytes where it belongs to nothing that has an id;
//! 4. the reported texts that the type names, in ASCII and in their stored form, with a zero byte
//!    between two of them and none after the last. A workspace names one text, the SHA-256 digest
//!    of the bytes of its folder as the harness reported it, in lower-case hexadecimal: a folder
//!    may be of any length and in any script, and its digest is 64 characters of ASCII.
//!
//! The id is a UUID of version 8 (RFC 9562, section 5.8): the first 16 bytes of the SHA-256 digest
//! of those bytes, with the high four bits of byte 6 set to the version, `1000`, and the high two
//! bits of byte 8 set to the variant, `10`.
//!
//! Every UUID here, the one of what the thing belongs to and the id that comes out, is its 16 bytes
//! in the order of its canonical text (RFC 9562, section 4): the first byte is the first two
//! hexadecimal digits of the text, and so on to the last. No field is turned around, as a platform
//! that stores the first three fields of a UUID with their low byte first does, and an adapter on
//! such a platform writes the bytes in the order of the text.
//!
//! The first and the third part have a fixed length. A type's name and a reported text hold no zero
//! byte (an [`ExternalId`] and a name are printable ASCII), and every type names the same number of
//! texts each time, in the same order: none for an agent or a run made up around a session, two for
//! a session, one for every other type of this module. So two different inputs never give the same
//! bytes. A test per type holds a fixed input
//! against a fixed id, so that no derivation can change unseen. A change of the layout is a new
//! layout byte, for the writers of new ids. An id already written stays what its writer gave it,
//! since a reader never derives an id again.

use uuid::{Builder, Uuid};

use super::{AgentId, ExternalId, NodeId, RunId, SessionId, StepId, TurnId, WorkspaceId, sha256};
use crate::name::HarnessName;

/// The text that starts the bytes of every derived id.
const TAG: &[u8; 8] = b"hive-id/";

/// The layout of the bytes that this build derives ids from.
const LAYOUT: u8 = 1;

/// The 16 bytes of what belongs to nothing that has an id.
const NOTHING: [u8; 16] = [0; 16];

/// The bytes that the id of a thing of the type `kind` is derived from, as the module lays them out.
pub(crate) fn derived_bytes(kind: &str, owner: &[u8; 16], reported: &[&str]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(TAG.len() + 1 + kind.len() + 1 + 16 + 64);
    bytes.extend_from_slice(TAG);
    bytes.push(LAYOUT);
    bytes.extend_from_slice(kind.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(owner);
    for (at, text) in reported.iter().enumerate() {
        if at > 0 {
            bytes.push(0);
        }
        bytes.extend_from_slice(text.as_bytes());
    }
    bytes
}

/// Derives the UUID of a thing of the type `kind` from what it belongs to and the reported texts.
pub(crate) fn derive_uuid(kind: &str, owner: &[u8; 16], reported: &[&str]) -> Uuid {
    let digest = sha256(&derived_bytes(kind, owner, reported));
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&digest[..16]);
    Builder::from_custom_bytes(bytes).into_uuid()
}

impl SessionId {
    /// Derives the id of a session that a harness reported, from the harness's name and the
    /// harness's own id of the session. Where the harness's ids are unique only on one machine,
    /// the node is part of it as well, and otherwise `None`; the adapter of a harness says which
    /// holds. Type `session`, belonging to the node or to nothing, the texts the harness's name
    /// and its id.
    pub fn derived(harness: &HarnessName, node: Option<NodeId>, harness_id: &ExternalId) -> Self {
        let owner = node.map_or(NOTHING, |node| *node.as_bytes());
        Self(derive_uuid(
            "session",
            &owner,
            &[harness.as_str(), harness_id.as_str()],
        ))
    }
}

impl TurnId {
    /// Derives the id of a turn from its session and the harness's own id of the turn. Type
    /// `turn`, belonging to the session, the text the harness's id.
    pub fn derived(session: SessionId, harness_id: &ExternalId) -> Self {
        Self(derive_uuid(
            "turn",
            session.as_bytes(),
            &[harness_id.as_str()],
        ))
    }
}

impl StepId {
    /// Derives the id of a step from its session and the harness's own id of it, such as the id
    /// of a tool use. Type `step`, belonging to the session, the text the harness's id.
    pub fn derived(session: SessionId, harness_id: &ExternalId) -> Self {
        Self(derive_uuid(
            "step",
            session.as_bytes(),
            &[harness_id.as_str()],
        ))
    }
}

impl AgentId {
    /// Derives the id of the agent that Hive makes up around a session that was started by hand,
    /// from that session and nothing else, so that it is the same wherever and whenever it is
    /// derived, and never depends on what a store saw first. Type `agent`, belonging to the
    /// session, with no text.
    ///
    /// Where the harness goes on with a conversation under a new id of its own, that is a new
    /// session with an agent of its own. Joining the agents of two linked sessions into one is the
    /// work of the projection of the tree, from the link that the sources report.
    pub fn derived(session: SessionId) -> Self {
        Self(derive_uuid("agent", session.as_bytes(), &[]))
    }

    /// Derives the id of a worker that the harness started and reported, such as an in-session
    /// worker, from the session that the harness reported it in and the harness's own id of the
    /// worker. Type `worker`, belonging to that session, the text the harness's id.
    pub fn worker(session: SessionId, harness_id: &ExternalId) -> Self {
        Self(derive_uuid(
            "worker",
            session.as_bytes(),
            &[harness_id.as_str()],
        ))
    }
}

impl RunId {
    /// Derives the id of the run that Hive makes up around a session that was started by hand.
    /// Type `run`, belonging to that session, with no text.
    pub fn derived(session: SessionId) -> Self {
        Self(derive_uuid("run", session.as_bytes(), &[]))
    }
}

impl WorkspaceId {
    /// Derives the id of a workspace that Hive learns of from a report, such as the folder of a
    /// session started by hand, from its node and the folder as the harness reported it, byte for
    /// byte. The folder goes into a digest and nowhere else, so a folder of any length and in any
    /// script has an id: the long paths of Windows, and a deep folder whose names an external id
    /// could not hold. Type `workspace`, belonging to the node, the text the SHA-256 digest of the
    /// bytes of the folder in lower-case hexadecimal.
    pub fn derived(node: NodeId, folder: &str) -> Self {
        let digest = sha256(folder.as_bytes())
            .map(|byte| format!("{byte:02x}"))
            .concat();
        Self(derive_uuid("workspace", node.as_bytes(), &[&digest]))
    }

    /// The workspace of no folder on a node: where a session shows until a source says its folder,
    /// as for a session that Hive met first in an event of telemetry (`session.met`), the twin of
    /// the project that the home keeps for a folder that no project declares. Type
    /// `workspace-unplaced`, belonging to the node, with no text, so that no folder derives it.
    pub fn unplaced(node: NodeId) -> Self {
        Self(derive_uuid("workspace-unplaced", node.as_bytes(), &[]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::needs::NeedsYouId;
    use crate::strategy::{config, external_id, id, name};
    use crate::task::{ChecklistItemId, TaskId};
    use proptest::prelude::*;

    const SESSION: &str = "019af463-8f9b-7003-8203-040506070809";
    const NODE: &str = "019af463-8f9b-7005-8203-040506070809";

    fn reported(text: &str) -> ExternalId {
        ExternalId::try_from(text.to_owned()).unwrap()
    }

    #[test]
    fn the_bytes_of_a_derived_id_are_laid_out_as_the_module_says() {
        let session: SessionId = SESSION.parse().unwrap();
        let mut bytes = b"hive-id/\x01turn\x00".to_vec();
        bytes.extend_from_slice(session.as_bytes());
        bytes.extend_from_slice(b"msg_01");
        assert_eq!(
            derived_bytes("turn", session.as_bytes(), &["msg_01"]),
            bytes
        );
        let mut two = b"hive-id/\x01session\x00".to_vec();
        two.extend_from_slice(&[0; 16]);
        two.extend_from_slice(b"claude-code\x00sess-1");
        assert_eq!(
            derived_bytes("session", &NOTHING, &["claude-code", "sess-1"]),
            two
        );
        let none = derived_bytes("run", session.as_bytes(), &[]);
        assert_eq!(none.len(), 8 + 1 + 4 + 16);
    }

    /// Each answer was computed apart from this crate, with the SHA-256 of Node, from the bytes
    /// that the module documents. The workspace is derived from the folder `/srv/shop`, as a
    /// harness reports it.
    #[test]
    fn every_derived_id_is_held_against_a_known_answer() {
        let session: SessionId = SESSION.parse().unwrap();
        let node: NodeId = NODE.parse().unwrap();
        let harness: HarnessName = "claude-code".parse().unwrap();
        let task = TaskId::derived(session, &reported("todo-1"));
        let ids = [
            SessionId::derived(&harness, None, &reported("sess-1")).to_string(),
            SessionId::derived(&harness, Some(node), &reported("sess-1")).to_string(),
            TurnId::derived(session, &reported("msg_01")).to_string(),
            StepId::derived(session, &reported("toolu_01")).to_string(),
            AgentId::derived(session).to_string(),
            AgentId::worker(session, &reported("agent-7")).to_string(),
            RunId::derived(session).to_string(),
            WorkspaceId::derived(node, "/srv/shop").to_string(),
            task.to_string(),
            ChecklistItemId::derived(task, &reported("1")).to_string(),
            NeedsYouId::derived(session, &reported("toolu_01")).to_string(),
        ];
        assert_eq!(ids, KNOWN);
        for id in &ids {
            assert_eq!(&id[14..15], "8", "{id}");
            assert!("89ab".contains(&id[19..20]), "{id}");
        }
    }

    const KNOWN: [&str; 11] = [
        "fe996fe5-ac67-86a3-9da1-c8d155ca54bf",
        "9d84bc87-7e21-82ad-9544-67a625dc1332",
        "53f4c92c-5dd5-8fed-9d5c-fbc605bed0a1",
        "fca90ac3-fa8b-8b0b-ade1-f15b8258c367",
        "71625481-5f9a-8b30-83ef-e2450b21f52b",
        "556f1336-10d8-8eec-a567-199f43ed5066",
        "d8dec244-11e7-878b-8e9a-141f2beb0691",
        "e78f3c1a-e12b-8084-bbd6-d3a0a4ec3955",
        "835fd4b6-a784-86a8-b840-bbacc6ac0ee1",
        "4ddd8101-b0af-86f4-8511-a37eefe97463",
        "e716feb3-fb1a-8999-9722-8f293b57ba57",
    ];

    /// The workspace of no folder is held against an answer computed apart from this crate, as
    /// above, and no folder derives it: not the empty folder, and not a folder that spells its type.
    #[test]
    fn the_workspace_of_no_folder_is_known_and_no_folder_derives_it() {
        let node: NodeId = NODE.parse().unwrap();
        let unplaced = WorkspaceId::unplaced(node);
        assert_eq!(unplaced.to_string(), "249117e1-07a4-8903-95a6-d9cb737ccdda");
        assert!(unplaced.is_derived());
        for folder in ["", "unplaced", "workspace-unplaced", "/"] {
            assert_ne!(unplaced, WorkspaceId::derived(node, folder), "{folder}");
        }
        let other: NodeId = SESSION.parse().unwrap();
        assert_ne!(
            unplaced,
            WorkspaceId::unplaced(other),
            "each node has its own"
        );
    }

    /// A folder that no external id could hold has a workspace all the same: a deep folder of
    /// Cyrillic names, 65 characters and 312 once percent-encoded, and a long path of Windows.
    #[test]
    fn a_folder_of_any_length_and_any_script_has_a_workspace() {
        let node: NodeId = NODE.parse().unwrap();
        let deep = "/home/user/Документи/Проекти/Клиентски портал/фронтенд/компоненти";
        assert!(
            ExternalId::from_reported(deep).is_err(),
            "no external id holds it"
        );
        let long = format!(r"\\?\C:\{}", r"папка\".repeat(4_000));
        for folder in [deep, long.as_str()] {
            let workspace = WorkspaceId::derived(node, folder);
            assert!(workspace.is_derived());
            assert_eq!(workspace, WorkspaceId::derived(node, folder));
            assert_ne!(workspace, WorkspaceId::derived(node, &format!("{folder}x")));
        }
    }

    #[test]
    fn a_derived_id_is_read_and_has_no_time() {
        let session: SessionId = SESSION.parse().unwrap();
        let turn = TurnId::derived(session, &reported("msg_01"));
        assert!(turn.is_derived() && !session.is_derived());
        assert_eq!(turn.made_at(), None);
        assert!(session.made_at().is_some());
        let text = serde_json::to_string(&turn).unwrap();
        assert_eq!(serde_json::from_str::<TurnId>(&text).unwrap(), turn);
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn one_report_derives_one_id_and_two_reports_two(
            harness in name(), a in external_id(), b in external_id(),
            node in id(NodeId::new), session in id(SessionId::new),
            folder in any::<String>(), other in any::<String>(),
        ) {
            let harness: HarnessName = harness;
            let local = SessionId::derived(&harness, Some(node), &a);
            prop_assert_eq!(local, SessionId::derived(&harness, Some(node), &a));
            prop_assert_ne!(local, SessionId::derived(&harness, None, &a));
            prop_assert_ne!(TurnId::derived(session, &a).to_string(), StepId::derived(session, &a).to_string());
            prop_assert_ne!(AgentId::derived(session), AgentId::worker(session, &a));
            if a != b {
                prop_assert_ne!(TurnId::derived(session, &a), TurnId::derived(session, &b));
            }
            prop_assert_eq!(WorkspaceId::derived(node, &folder), WorkspaceId::derived(node, &folder));
            if folder != other {
                prop_assert_ne!(WorkspaceId::derived(node, &folder), WorkspaceId::derived(node, &other));
            }
        }
    }
}
