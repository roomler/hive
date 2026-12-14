//! The one function that derives the key of a profile, beside the account and the profile.

use crate::event::workspace::Folder;
use crate::id::{NodeId, ProfileKey, sha256};
use crate::name::HarnessName;

impl ProfileKey {
    /// The text before the parts of what a key is derived from, so that no other hash of Hive is
    /// ever equal to one.
    const DOMAIN: &'static [u8] = b"hive-profile/";

    /// The layout of what a key is derived from. A new layout is a new byte here.
    const LAYOUT: u8 = 1;

    /// Derives the key of a profile from its node, its harness and its configuration directory,
    /// the one way that every adapter and every reader of the person's accounts file uses
    /// (`docs/concepts/account.md`).
    ///
    /// The folder is the one that the file system of the node resolved the configuration
    /// directory to, through every link, junction and short name, in the one spelling by which two
    /// folders of its system are compared: the work of the resolver that reads the file system and
    /// of the module of places (`crate::place`), which spells what the resolver finds. The caller
    /// gives that text, since nothing in this crate reads a file system. The function hashes the
    /// text as it comes, so two spellings of one folder give two keys, and a key is never derived
    /// from a folder as a person typed it or as a harness reported it.
    ///
    /// The bytes hashed are `hive-profile/`, the byte 1, the 16 bytes of the node's id, the
    /// harness's name in ASCII, the byte 0 and the folder in UTF-8. The key is the first 8 bytes
    /// of their SHA-256, as 16 lowercase hexadecimal digits. The id of a node is always 16 bytes
    /// and a name holds no byte 0, so the parts cannot run into each other, whatever the folder
    /// holds. The node is part of it, so that one folder on two nodes is two profiles. The harness
    /// is part of it, because a profile is of one harness: two harnesses that keep their
    /// configuration in one folder have a profile each. The folder goes into the hash and
    /// nowhere else.
    ///
    /// Eight bytes tell the profiles of an installation apart, which are a handful on each node:
    /// among a thousand profiles, the chance that two share a key is below one in 10^13. The key
    /// is no secret and guards nothing. A reader that holds the id of the node and guesses the
    /// folder derives it too, at any length, so the key keeps a folder out of the events and does
    /// not hide it from such a reader.
    pub fn derive(node: NodeId, harness: &HarnessName, folder: &Folder) -> Self {
        let mut bytes = Vec::with_capacity(64 + folder.as_str().len());
        bytes.extend_from_slice(Self::DOMAIN);
        bytes.push(Self::LAYOUT);
        bytes.extend_from_slice(node.as_bytes());
        bytes.extend_from_slice(harness.as_str().as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(folder.as_str().as_bytes());
        let text: String = sha256(&bytes)[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Self::try_from(text).expect("16 lowercase hexadecimal digits are the key of a profile")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NODE: &str = "019af463-8f9b-7002-8203-040506070809";

    fn key(node: &str, harness: &str, folder: &str) -> ProfileKey {
        let node: NodeId = node.parse().unwrap();
        let harness: HarnessName = harness.parse().unwrap();
        ProfileKey::derive(node, &harness, &Folder::new(folder).unwrap())
    }

    /// The answers were computed apart from this crate, with the SHA-256 of Node, from the bytes
    /// that [`ProfileKey::derive`] documents.
    #[test]
    fn the_key_of_a_profile_is_derived_from_the_node_the_harness_and_the_folder() {
        let home = key(NODE, "claude-code", "/home/dev/.claude");
        assert_eq!(home.as_str(), "44729f2ac1c0c193");
        assert_eq!(home, key(NODE, "claude-code", "/home/dev/.claude"));
        let answers = [
            (
                NODE,
                "claude-code",
                "/home/dev/.claude-work",
                "122563adb02d1745",
            ),
            (NODE, "codex", "/home/dev/.claude", "b41eb471a3d77e1a"),
            (
                "019af463-8f9b-7002-8203-04050607080a",
                "claude-code",
                "/home/dev/.claude",
                "cd6bc5912820c64e",
            ),
            (
                NODE,
                "claude-code",
                "C:\\Users\\dev\\.claude",
                "5e8825edfe773f4b",
            ),
            (
                NODE,
                "claude-code",
                "/home/dev/\u{e9}t\u{e9}",
                "9b873605d7acf1d3",
            ),
        ];
        for (node, harness, folder, answer) in answers {
            let other = key(node, harness, folder);
            assert_eq!(other.as_str(), answer, "{harness} {folder}");
            assert_ne!(other, home, "{harness} {folder}");
        }
    }

    /// The parts cannot run into each other: a name that goes on with the first letters of a
    /// folder is another profile than the shorter name with the longer folder.
    #[test]
    fn a_name_and_a_folder_that_spell_one_text_together_are_two_profiles() {
        assert_ne!(key(NODE, "ab", "c"), key(NODE, "a", "bc"));
        assert_ne!(key(NODE, "a", "bc"), key(NODE, "a", "b"));
        // Two spellings of one folder are two keys, so a caller derives from the resolved folder.
        assert_ne!(
            key(NODE, "claude-code", "/home/dev/.claude/"),
            key(NODE, "claude-code", "/home/dev/.claude")
        );
    }
}
