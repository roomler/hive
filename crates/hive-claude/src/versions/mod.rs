//! The versions of Claude Code that the adapter was tested against, what it declares the harness
//! can do, and which source writes the kinds that no harness id keys.
//!
//! A version is tested where its recorded fixtures map to their expected events
//! (`crates/hive-claude/tests/fixtures.rs`). A version outside the ranges is observed with
//! `Warning::Untested` and never steered. Only the status line states a version: no hook does.
//!
//! The ranges grow by a recording: a session of the new release is recorded with the person's
//! consent, the scrubber of the test kit makes it a fixture, and the range takes the release in the
//! same change, with the row that says what its short names give a worker ([`worker::GIVEN`]).
//!
//! The tested file, `tested.txt` beside this module, names the same releases, one line each, for the
//! canary of block B24 (`tools/canary/release.mjs`), which plans each night against it. A line that
//! a green night of the canary proposes lands with its range here.

use std::collections::{BTreeMap, BTreeSet};

use hive_adapter::{AdapterLevel, Capability, HarnessVersion, VersionRange, Writers};
use hive_core::account::Limit;
use hive_core::event::{KindName, Source, model_request, permission, session, skill, task, turn};

pub mod definition;
pub mod worker;

/// The ranges of tested versions, each as its first and its last version.
pub const TESTED: &[(&str, &str)] = &[
    ("2.1.332", "2.1.332"),
    ("2.1.346", "2.1.346"),
    ("2.1.347", "2.1.347"),
    ("2.1.354", "2.1.354"),
];

/// The ranges of tested versions.
pub fn tested() -> Vec<VersionRange> {
    TESTED
        .iter()
        .filter_map(|(first, last)| {
            VersionRange::new(
                HarnessVersion::from_reported(first).ok()?,
                HarnessVersion::from_reported(last).ok()?,
            )
        })
        .collect()
}

/// The version that an input reported, where it reads as one.
pub fn reported(text: Option<&str>) -> Option<HarnessVersion> {
    HarnessVersion::from_reported(text?).ok()
}

/// What the adapter declares that Claude Code can do at the level `exec`, from the page of the
/// harness (`docs/concepts/harness.md`). Block B12 declares what the hooks and the status line
/// show. Block B32 adds the levels and capabilities of a launched session.
pub fn capabilities() -> BTreeMap<Capability, BTreeSet<AdapterLevel>> {
    let exec = BTreeSet::from([AdapterLevel::Exec]);
    [
        Capability::BlockingHooks,
        Capability::SubAgentAttribution,
        Capability::ReportsMoney,
        Capability::ReportsLimits,
        Capability::AccountHomePerProcess,
        Capability::Resume,
        Capability::Fork,
    ]
    .into_iter()
    .map(|capability| (capability, exec.clone()))
    .collect()
}

/// Which source writes the kinds that no id of the harness keys, of those that the hooks, the status
/// line and the stream of a launched session report.
///
/// The hook alone writes the kinds with no key that it reads: the end of a turn, a compaction, the
/// resume of a session, and a task of the harness's own list, made and changed. The status line
/// alone writes the readings of a session's status, which hold the limits that it states. The stream
/// of a launch alone writes a limit of the account as an event of its own: a session that Hive
/// launches without a terminal has a stream and runs no status line, and a session with a terminal
/// runs a status line and has no stream, so the limits of each session have one writer (block B32
/// reads the stream). The hook alone writes the keyed kinds whose
/// input names no id of the harness: a request for a permission, whose input names no id of its
/// call, the load of a skill that the person typed, which no call made, the failure of a request
/// of a model, whose input names no id of the request, and the end of a session at no prompt, as
/// of a session that took no input. Block B13 writes none of them under a made id.
pub fn writers() -> Writers {
    let mut writers = Writers::default();
    writers.unkeyed = BTreeMap::from([
        (KindName::of::<turn::Ended>(), Source::Hook),
        (KindName::of::<session::Compacted>(), Source::Hook),
        (KindName::of::<session::Resumed>(), Source::Hook),
        (KindName::of::<task::Created>(), Source::Hook),
        (KindName::of::<task::Updated>(), Source::Hook),
        (KindName::of::<session::StatusRead>(), Source::StatusLine),
        (KindName::of::<Limit>(), Source::LaunchStream),
    ]);
    writers.unidentified = BTreeMap::from([
        (KindName::of::<permission::Requested>(), Source::Hook),
        (KindName::of::<skill::Loaded>(), Source::Hook),
        (KindName::of::<model_request::Failed>(), Source::Hook),
        (KindName::of::<session::Ended>(), Source::Hook),
    ]);
    writers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recorded_releases_are_tested() {
        let ranges = tested();
        assert_eq!(ranges.len(), TESTED.len(), "each range reads");
        for recorded in ["2.1.332", "2.1.346", "2.1.347", "2.1.354"] {
            let recorded = HarnessVersion::from_reported(recorded).unwrap();
            assert!(
                ranges.iter().any(|range| range.holds(&recorded)),
                "{recorded:?}"
            );
        }
    }

    /// A session's limits have one writer each way: the status line in its reading of the status,
    /// where a session has a terminal, and the stream in an event of the limit, where Hive launched
    /// it without one.
    #[test]
    fn the_stream_writes_a_limit_and_the_status_line_a_reading_of_the_status() {
        let writers = writers();
        let writer = |kind: KindName| writers.unkeyed.get(&kind).cloned();
        assert_eq!(writer(KindName::of::<Limit>()), Some(Source::LaunchStream));
        assert_eq!(
            writer(KindName::of::<session::StatusRead>()),
            Some(Source::StatusLine)
        );
    }

    #[test]
    fn the_tested_file_names_the_releases_of_the_ranges() {
        // The canary reads the tested file, and the adapter the ranges: the two name the same
        // releases, in the same order, so that neither is tested against a release that the other
        // does not know.
        let named: Vec<&str> = include_str!("tested.txt")
            .lines()
            .map(|line| line.trim_end_matches('\r'))
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| line.split(' ').next().unwrap_or(line))
            .collect();
        let ranges: Vec<&str> = TESTED
            .iter()
            .map(|(first, last)| {
                assert_eq!(first, last, "each range is one version, as B04 asks");
                *first
            })
            .collect();
        assert_eq!(named, ranges);
    }

    #[test]
    fn a_release_between_the_recorded_ones_is_not_tested() {
        // Each range is one version, as B04 asks: the releases between two recordings were never
        // recorded, so they are observed as untested.
        let ranges = tested();
        for between in [
            "2.1.333", "2.1.345", "2.1.348", "2.1.353", "2.1.355", "2.1.331",
        ] {
            let between = HarnessVersion::from_reported(between).unwrap();
            assert!(
                !ranges.iter().any(|range| range.holds(&between)),
                "{between:?}"
            );
        }
    }
}
