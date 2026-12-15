//! Generators of the import family: resumes, heads and the progress of an import.

use proptest::option::of;
use proptest::prelude::*;

use super::event::{Generator, kind};
use super::{any_count, count, external_id, name};
use crate::cost::{Count, MAX_EXACT};
use crate::event::import::{Head, Progressed, Resume};
use crate::id::ExternalId;

/// Any resume: mostly one in the form of a resume of an adapter, with the lines read and the lines
/// read again, and now and then any text of the grammar of a resume, the longest among them.
pub fn import_resume() -> impl Strategy<Value = Resume> {
    prop_oneof![
        3 => (0..100_000_u64, 0..1_000_u64)
            .prop_map(|(lines, again)| format!("v1:l={lines},q={again}")),
        1 => "[A-Za-z0-9_.:=,-]{1,40}",
        1 => "[A-Za-z0-9_.:=,-]{1000,1024}",
    ]
    .prop_map(|text| Resume::new(text).unwrap())
}

/// Any head: the head of some bytes.
pub fn transcript_head() -> impl Strategy<Value = Head> {
    proptest::collection::vec(any::<u8>(), 0..64).prop_map(|bytes| Head::of(&bytes))
}

/// The transcript of a session, by an id of a harness in the form of a UUID, or of a worker of
/// it, with a dot and the id of the worker, and now and then any id of a harness, which a key of a
/// transcript may be as well.
pub fn transcript_key() -> impl Strategy<Value = ExternalId> {
    let session = "[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}";
    prop_oneof![
        2 => session.prop_map(String::from),
        2 => (session, "[0-9a-f]{12,17}").prop_map(|(session, worker)| format!("{session}.agent-{worker}")),
        1 => external_id().prop_map(String::from),
    ]
    .prop_map(|text| ExternalId::try_from(text).unwrap())
}

/// The bytes read, the head and the whole lines read of a progress, as an importer counts them:
/// now and then nothing read, and otherwise some whole lines, as many bytes as the lines or more,
/// and the head of the file, the largest counts among them.
fn import_counts() -> impl Strategy<Value = (Count, Option<Head>, Count)> {
    let some = (
        prop_oneof![8 => 1..1_000_000_u64, 1 => Just(MAX_EXACT)],
        prop_oneof![8 => 0..1_000_000_u64, 1 => Just(MAX_EXACT)],
        transcript_head(),
    )
        .prop_map(|(lines, more, head)| {
            let read = lines.saturating_add(more).min(MAX_EXACT);
            (count(read), Some(head), count(lines))
        });
    prop_oneof![1 => Just((Count::ZERO, None, Count::ZERO)), 3 => some]
}

/// Any progress of an import of a transcript.
pub fn import_progressed() -> impl Strategy<Value = Progressed> {
    (
        name(),
        transcript_key(),
        of(import_resume()),
        import_counts(),
        any_count(),
    )
        .prop_map(
            |(harness, transcript, resume, (read, head, lines), skipped)| Progressed {
                harness,
                transcript,
                resume,
                read,
                head,
                lines,
                skipped,
            },
        )
}

/// The generator of the data of the import family.
pub(super) fn import_kinds() -> Vec<Generator> {
    vec![kind(import_progressed())]
}
