//! The id of an event, made by Hive or derived from what identifies an occurrence.

use super::KindName;
use crate::id::{ExternalId, SessionId, define_id, derive_uuid, derived_bytes};

define_id! {
    /// The id of an event: unique and stable, so that one occurrence seen through two sources is
    /// one event (`docs/concepts/event.md`).
    ///
    /// An event gets its id in one of two ways. An event that Hive makes, or that a source reports
    /// without an id of its own, has a made id, a UUID of version 7 like every made id of the
    /// crate. An event that a harness reported with its own id of the occurrence, such as the id of
    /// a model request, has an id derived from its [`EventKey`], a UUID of version 8. Every node and
    /// every source derives the same id from the same key, so the store keeps the occurrence once,
    /// with nothing to coordinate. The version digit, the thirteenth of the text, tells the two
    /// apart.
    ///
    /// The serialised form is the UUID's text in its one canonical spelling, lowercase with
    /// hyphens.
    EventId
}

impl EventId {
    /// Derives the id of a reported occurrence from its key.
    pub fn derived(key: &EventKey) -> Self {
        Self(derive_uuid("event", key.session.as_bytes(), &key.texts()))
    }
}

/// What identifies an occurrence that a harness reported: the session it happened in, the kind of
/// event, and the harness's own id of it, such as the id of a model request or of a tool use.
///
/// The id is derived as every derived id of the crate is (`crate::id`, module `derive`): of the
/// type `event`, belonging to the session, with two texts, the stored name of the kind and the
/// harness's id in its stored form, the one that `ExternalId::from_reported` makes. A test holds a
/// fixed key against a fixed id.
///
/// The layout is a rule for writers. A node derives the id when it makes the event, and a reader
/// never derives it again: an id is what its writer gave it. So a later version of a kind may take
/// another key, or the layout may change, and every event already stored stays readable.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct EventKey {
    /// Hive's id of the session the occurrence happened in.
    pub session: SessionId,
    /// The kind of event.
    pub kind: KindName,
    /// The harness's own id of the occurrence.
    pub harness_id: ExternalId,
}

impl EventKey {
    /// The texts of the key, in their order.
    fn texts(&self) -> [&str; 2] {
        [self.kind.as_str(), self.harness_id.as_str()]
    }

    /// The key as the bytes that are hashed.
    pub fn bytes(&self) -> Vec<u8> {
        derived_bytes("event", self.session.as_bytes(), &self.texts())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::IdError;
    use crate::strategy::{config, external_id, id, random_bytes, timestamp};
    use proptest::prelude::*;

    const SESSION: &str = "019af463-8f9b-7003-8203-040506070809";

    fn key(kind: &str, harness_id: &str) -> EventKey {
        EventKey {
            session: SESSION.parse().unwrap(),
            kind: KindName::try_from(kind.to_owned()).unwrap(),
            harness_id: ExternalId::try_from(harness_id.to_owned()).unwrap(),
        }
    }

    #[test]
    fn the_id_of_a_reported_occurrence_is_derived_from_its_key() {
        // The answer was computed apart from this crate, with the SHA-256 of Node, from the bytes
        // that the module `derive` of `crate::id` documents.
        let key = key("session.started", "sess-9f86d081");
        let mut bytes = b"hive-id/\x01event\x00".to_vec();
        bytes.extend_from_slice(&[0x01, 0x9a, 0xf4, 0x63, 0x8f, 0x9b, 0x70, 0x03]);
        bytes.extend_from_slice(&[0x82, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09]);
        bytes.extend_from_slice(b"session.started\x00sess-9f86d081");
        assert_eq!(key.bytes(), bytes);
        let id = EventId::derived(&key);
        assert_eq!(id.to_string(), "03fef864-0b70-88db-a27c-a26abdf7faf9");
        assert!(id.is_derived());
        let written = r#""03fef864-0b70-88db-a27c-a26abdf7faf9""#;
        assert_eq!(serde_json::from_str::<EventId>(written).unwrap(), id);
        assert_eq!(serde_json::to_string(&id).unwrap(), written);
        assert_eq!(
            format!("{id:?}"),
            "EventId(03fef864-0b70-88db-a27c-a26abdf7faf9)"
        );
    }

    #[test]
    fn the_parts_of_a_key_cannot_run_into_each_other() {
        let a = key("session.started", "x");
        let b = key("session.startedx", "x");
        let c = key("session.started", "xx");
        let ids = [&a, &b, &c].map(EventId::derived);
        assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
        assert_ne!(
            a.bytes(),
            key("session.starte", "dx").bytes(),
            "the zero byte ends the kind"
        );
    }

    #[test]
    fn an_event_id_is_a_canonical_uuid_of_version_7_or_8() {
        let made: EventId = SESSION.parse().unwrap();
        assert!(!made.is_derived());
        for (text, error) in [
            (
                "03FEF864-0B70-88DB-A27C-A26ABDF7FAF9",
                IdError::NotCanonical,
            ),
            (
                "{03fef864-0b70-88db-a27c-a26abdf7faf9}",
                IdError::NotCanonical,
            ),
            ("6ba7b810-9dad-41d1-80b4-00c04fd430c8", IdError::Version),
            ("03fef864-0b70-88db-c27c-a26abdf7faf9", IdError::Version),
            ("event-1", IdError::NotUuid),
        ] {
            assert_eq!(text.parse::<EventId>(), Err(error), "{text}");
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn an_event_id_survives_its_text(
            at in timestamp(), random in random_bytes(), session in id(SessionId::new),
            harness_id in external_id(),
        ) {
            let kind = KindName::try_from("tool.called".to_owned()).unwrap();
            let key = EventKey { session, kind, harness_id };
            for id in [EventId::new(at, random), EventId::derived(&key)] {
                let text = serde_json::to_string(&id).unwrap();
                prop_assert_eq!(serde_json::from_str::<EventId>(&text).unwrap(), id);
            }
        }
    }
}
