//! The probe of versions: which shapes of line the importer knows for the version that a line
//! names, and what it does with each.
//!
//! Each tested release of the harness has its shapes recorded from its fixture
//! (`crates/hive-claude/fixtures/transcripts/<recording>/`, and `release-<version>/` for each
//! release recorded after the first). A line of a known shape is read or passed over as [`SHAPES`]
//! says. A line of a shape that no tested release wrote is skipped and counted by its shape and
//! its version, under any version, so that a new shape shows in the check of a corpus and in the
//! canary, and is never guessed at. A line that names no version is probed as the last version
//! that the transcript named, and as no version before that.
//!
//! The table holds the shapes of every release in [`RELEASES`] alike: those that the first release,
//! 2.1.332, wrote, and after them those that each later release added. A release that drops a shape
//! keeps it known, since a transcript of an older release may be imported at any time, and a release
//! that adds one adds its row here with its fixture.

use hive_adapter::HarnessVersion;

use super::line::Shape;

/// What the importer does with a line of a shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Known {
    /// It reads the line into events.
    Read,
    /// It knows the shape and takes nothing from it: a title, a snapshot of files, a record of the
    /// harness's own state.
    Passed,
    /// No tested release wrote the shape.
    Unknown,
}

/// The releases whose transcripts the shapes of [`SHAPES`] are recorded from.
pub const RELEASES: &[&str] = &["2.1.332", "2.1.347", "2.1.354"];

/// The shapes that the tested releases wrote, each as its `type`, its `subtype` and what the
/// importer does with it. 2.1.332 wrote every one of them but those under the name of a later
/// release. A shape that a tested release wrote in daily use and that no recording holds stands last,
/// passed over, with what its fields are.
pub const SHAPES: &[(&str, Option<&str>, Known)] = &[
    ("assistant", None, Known::Read),
    ("user", None, Known::Read),
    ("permission-mode", None, Known::Read),
    ("ai-title", None, Known::Passed),
    ("api-request", None, Known::Passed),
    ("api-request-blob", None, Known::Passed),
    ("api-request-shape", None, Known::Passed),
    ("atis-latch", None, Known::Passed),
    ("attachment", None, Known::Passed),
    ("bridge-session", None, Known::Passed),
    ("cost-state", None, Known::Passed),
    ("data-flow-records", None, Known::Passed),
    ("file-history-snapshot", None, Known::Passed),
    ("last-prompt", None, Known::Passed),
    ("mode", None, Known::Passed),
    ("queue-operation", None, Known::Passed),
    ("session-owner", None, Known::Passed),
    ("system", Some("local_command"), Known::Passed),
    ("system", Some("stop_hook_summary"), Known::Passed),
    ("system", Some("turn_duration"), Known::Passed),
    ("tools-used", None, Known::Passed),
    // As of release 2.1.347.
    ("derived-from", None, Known::Read),
    ("agent-name", None, Known::Passed),
    ("api-request-route", None, Known::Passed),
    ("system", Some("compact_boundary"), Known::Passed),
    // As of release 2.1.354. Each stands beside a line that names the same call or file and that the
    // importer reads or passes over: the start of a call beside the line of the call, a call that
    // was declined beside its result, and the file that a call is about to write beside that call.
    // What they alone hold is that a call started, which tells one that ran and has no result from
    // one that waited for a permission, when it started or was declined, and which copy of the file
    // the harness keeps. No event takes any of it from a transcript.
    ("call-started", None, Known::Passed),
    ("declined-call", None, Known::Passed),
    ("file-history-delta", None, Known::Passed),
    // Written by release 2.1.354 in daily use, and by no recording of it: a pull request that the
    // session opened or named, by its number, its address and its repository, and the codes of what
    // the harness's own record of the flow of data left out. Neither names a request, a call, a
    // turn or a worker, and no event takes anything of either.
    ("data-flow-incomplete", None, Known::Passed),
    ("pr-link", None, Known::Passed),
];

/// What the importer does with a line of this shape, written by this version. Every tested
/// release knows the shapes of [`SHAPES`], and a version that no release of [`RELEASES`] is, or
/// no version, is probed as the releases are: a shape that none of them wrote is unknown under
/// every version.
pub fn known(shape: &Shape, version: Option<&HarnessVersion>) -> Known {
    let _ = version;
    SHAPES
        .iter()
        .find(|(kind, subtype, _)| *kind == shape.kind && *subtype == shape.subtype.as_deref())
        .map_or(Known::Unknown, |(_, _, known)| *known)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(kind: &str, subtype: Option<&str>) -> Shape {
        Shape {
            kind: kind.to_owned(),
            subtype: subtype.map(str::to_owned),
        }
    }

    fn version(text: &str) -> HarnessVersion {
        HarnessVersion::from_reported(text).unwrap()
    }

    #[test]
    fn every_shape_of_each_release_is_known_under_it_and_under_any_version() {
        assert_eq!(
            SHAPES.len(),
            30,
            "the 21 shapes of 2.1.332, the 4 that 2.1.347 adds, the 3 that 2.1.354 adds and the 2 that it wrote in no recording"
        );
        for release in RELEASES {
            for (kind, subtype, what) in SHAPES {
                let shape = shape(kind, *subtype);
                for version in [Some(version(release)), Some(version("9.9.9")), None] {
                    assert_eq!(
                        known(&shape, version.as_ref()),
                        *what,
                        "{shape:?} {version:?}"
                    );
                }
            }
        }
        let read: Vec<&str> = SHAPES
            .iter()
            .filter(|(_, _, what)| *what == Known::Read)
            .map(|(kind, _, _)| *kind)
            .collect();
        assert_eq!(
            read,
            ["assistant", "user", "permission-mode", "derived-from"]
        );
    }

    #[test]
    fn a_shape_that_no_release_wrote_is_unknown_under_every_version() {
        for unknown in [
            shape("summary", None),
            shape("system", None),
            shape("system", Some("a_new_boundary")),
            shape("assistant", Some("partial")),
            shape("Assistant", None),
            shape("", None),
        ] {
            for version in [Some(version("2.1.332")), Some(version("3.0.0")), None] {
                assert_eq!(
                    known(&unknown, version.as_ref()),
                    Known::Unknown,
                    "{unknown:?} {version:?}"
                );
            }
        }
    }
}
