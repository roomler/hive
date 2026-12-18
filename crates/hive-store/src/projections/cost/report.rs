//! Which report of a fact stands, where several sources report it.
//!
//! A source's report on an event of a model request or a tool call names that event by its id
//! (`about`), in whatever order the two come, and a report whose event never comes is kept and
//! adds nothing. Where several reports state one fact, such as the duration of a request or the
//! harness's own figure of its cost, the fact of the report that comes first stands: by its
//! source in the order of sources of the store (`contract::held_first`: `hive`, the launch stream,
//! a hook, the telemetry, the status line, a transcript import, then any other source by its
//! name), then by its time, then by its id. So the fact that stands depends on the set of reports
//! and never on the order in which they came.
//!
//! **A report names the session of its event.** Time and cost keep a report under the session that
//! its envelope names, and forget it with that session when its group of runs folds
//! (`docs/concepts/storage.md`, retention); the log brings it back with the session. So the writer
//! of a report names in its envelope the session of the event that the report is about, for every
//! kind: `session.reported`, `turn.reported`, `tool.reported`, and `model_request.reported` and
//! `permission.reported`, which no adapter writes yet. A report that named another session would be
//! kept with that one, and outlive or precede its event. A writer that cannot name the session of
//! the event, such as an import that finds the report apart from its event, gives the projections
//! the event's key through `Parted::names` instead (`crate::log::fold`), so that the report brings
//! the group of its event back. `numbers::fold::every_kind_of_report_names_the_session_of_its_event`
//! holds the rule against the golden logs.

use hive_core::event::Source;
use hive_core::time::Timestamp;
use uuid::Uuid;

/// Where a report stands among the reports of one fact: its source, its time, its id.
pub type Precedence = (u8, String, Timestamp, Uuid);

/// The place of a source in the order of sources of the store, and the name of a source that
/// this build does not name, by which two such sources are ordered.
pub fn rank(source: &Source) -> (u8, String) {
    match source {
        Source::Hive => (0, String::new()),
        Source::LaunchStream => (1, String::new()),
        Source::Hook => (2, String::new()),
        Source::Telemetry => (3, String::new()),
        Source::StatusLine => (4, String::new()),
        Source::TranscriptImport => (5, String::new()),
        Source::Other(name) => (6, name.as_str().to_owned()),
    }
}

/// Where a report stands, from its source, its time and its id.
pub fn precedence(source: &Source, at: Timestamp, id: Uuid) -> Precedence {
    let (place, name) = rank(source);
    (place, name, at, id)
}

#[cfg(test)]
mod tests {
    use core::cmp::Ordering;

    use hive_core::event::{ReadEvent, Stated};
    use serde_json::value::RawValue;

    use super::*;
    use crate::contract::{Candidate, held_first};

    /// A request of one id from a source, at one time.
    fn text(source: &str) -> String {
        format!(
            r#"{{"id":"019af81b-6c00-7707-8707-070707070701","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"{source}","run":"019af81b-6c00-7707-8707-070707070702","agent":"019af81b-6c00-7707-8707-070707070703","session":"019af81b-6c00-7707-8707-070707070704","turn":null,"kind":"model_request.completed","version":1,"data":{{"harness_id":null,"model":"model-a","tokens":{{"input":1,"output":2,"cache_read":0,"cache_write":[]}},"billing":{{"conditions":[],"uses":[]}}}}}}"#
        )
    }

    #[test]
    fn the_sources_stand_in_the_order_in_which_the_store_holds_an_event() {
        // Every source that this build names, and two that a later build may name, in no order.
        let sources = [
            "zeta_feed",
            "transcript_import",
            "telemetry",
            "hive",
            "alpha_feed",
            "status_line",
            "launch_stream",
            "hook",
        ];
        let read: Vec<(ReadEvent, Stated, Box<RawValue>)> = sources
            .iter()
            .map(|source| {
                let raw = RawValue::from_string(text(source)).expect("JSON");
                let (event, stated) = ReadEvent::from_text_stated(raw.clone()).expect("an event");
                assert!(
                    matches!(event, ReadEvent::Read(_)),
                    "the request from {source} reads"
                );
                (event, stated, raw)
            })
            .collect();
        let rank_of = |stated: &Stated| rank(stated.source.as_ref().expect("a source"));
        for (one, other) in read.iter().flat_map(|a| read.iter().map(move |b| (a, b))) {
            let held = held_first(
                Candidate {
                    event: &one.0,
                    stated: &one.1,
                    text: &one.2,
                },
                Candidate {
                    event: &other.0,
                    stated: &other.1,
                    text: &other.2,
                },
            );
            let ranked = rank_of(&one.1).cmp(&rank_of(&other.1));
            assert_eq!(
                held, ranked,
                "the texts of one id from {:?} and {:?}, which differ by their source alone, stand in the order of the store",
                one.1.source, other.1.source
            );
        }
        let mut ordered: Vec<(u8, String)> =
            read.iter().map(|(_, stated, _)| rank_of(stated)).collect();
        ordered.sort();
        let names: Vec<(u8, &str)> = ordered
            .iter()
            .map(|(place, name)| (*place, name.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                (0, ""),
                (1, ""),
                (2, ""),
                (3, ""),
                (4, ""),
                (5, ""),
                (6, "alpha_feed"),
                (6, "zeta_feed"),
            ]
        );
        // Of two reports from one source, the earlier stands, then the smaller id.
        let id = Uuid::from_u128(1);
        let at = |millis| Timestamp::from_unix_millis(millis).expect("a time");
        assert_eq!(
            precedence(&Source::Hook, at(1), id).cmp(&precedence(
                &Source::Hook,
                at(2),
                Uuid::nil()
            )),
            Ordering::Less
        );
        assert_eq!(
            precedence(&Source::Telemetry, at(1), id).cmp(&precedence(&Source::Hook, at(2), id)),
            Ordering::Greater
        );
    }
}
