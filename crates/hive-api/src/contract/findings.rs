//! What the route of the findings gives: each finding that a detector of the analyser recorded
//! about a run, with the sentence that its detector makes of it and whether its detector is shown
//! (`docs/concepts/analyser.md`).
//!
//! A detector records a finding as the event `analysis.finding_recorded`, in the run that it is
//! about, with itself as the actor, a rule, and in the data the numbers and the events that the
//! finding rests on ([`hive_core::finding::Finding`]). The sentence of a finding is made from that
//! record by the detector that found it, in the build that answers, and it is never stored. Which
//! detectors are shown depends on the ratings that the person gave in the home. So a client reads
//! both here, and makes neither: a page of the web UI could not, and `hive detect` prints the same
//! rows.
//!
//! What the view holds of the record is the record's own, embedded as the event holds it: what the
//! finding is about ([`Topic`]), the agent that it concerns, the name that a harness gave what it
//! is about, and its numbers ([`Number`]), each a measure by its name with its unit. Every amount
//! is a whole number in its unit, so the answer holds no float: a reader writes a number as it
//! wishes, or takes the sentence.
//!
//! A finding of the diagnosis, which an agent records, is no finding of a detector, and the list
//! does not hold it. Nor does it hold a finding that a detector recorded outside every run, which
//! no detector of this revision records: a finding of the list is about the run that its event
//! sits in.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use hive_core::cost::Count;
use hive_core::event::EventId;
use hive_core::finding::{Number, Topic};
use hive_core::id::{AgentId, ExternalId, ProjectId, RunId, SessionId};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;

use super::views::Page;

/// A finding of a detector about a run, as a reader is shown it. The list holds every such finding
/// that the server knows, one item each, newest first: by `at`, then by the id of the event, both
/// descending, as `placements.list` orders its items.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct FindingView {
    /// The event `analysis.finding_recorded` that records it, which `events.get` gives whole.
    pub event: EventId,
    /// The time of that event. The analyser records the findings of a run at its end.
    pub at: Timestamp,
    /// The run that it is about, which its event sits in.
    pub run: RunId,
    /// The project of that run.
    pub project: ProjectId,
    /// The detector that found it, by the name of its rule: the actor of its event.
    pub detector: RuleName,
    /// What it is about, as the record holds it.
    pub about: Topic,
    /// The agent that it concerns, as the record holds it, or `null` for a finding about the run
    /// as a whole.
    pub agent: Option<AgentId>,
    /// The session that it concerns, or `null`. The record of this revision names no session, so a
    /// server that reads a finding from its record gives `null`.
    pub session: Option<SessionId>,
    /// What it is about by the name that a harness or another outside system gave it, such as a
    /// tool or the spelling of a model, as the record holds it, or `null`.
    pub subject: Option<ExternalId>,
    /// The numbers that it rests on, as the record holds them: each a measure by its name, each
    /// name once and at most 32 of them, the first of them the one that it states. Empty for a
    /// finding that says what it found in a statement of its record alone.
    pub numbers: Vec<Number>,
    /// How many events it rests on in all, as the record counts them. The record names each of
    /// them by id where it rests on 32 or fewer, and 32 of them where it rests on more, and
    /// `events.get` gives the record whole. 0 says that no event was counted: for a finding that
    /// rests on its numbers or its statement alone, and for one of the first version of the
    /// record, which did not count its events.
    pub rests_on: Count,
    /// The sentence that its detector makes of the record, in the build that answers. For a
    /// detector that this build does not know, such as one of a later build, it is the name of the
    /// detector.
    pub statement: String,
    /// Whether its detector is shown: whether a surface shows the finding where it is not asked for
    /// every finding, as `hive detect` without `--all` does. The ratings that the person gave the
    /// findings of the detector in the home decide once there are enough of them, and the build
    /// decides before. A surface that shows every finding shows those that are not shown as well.
    pub shown: bool,
}

/// A page of the findings of the detectors.
pub type FindingPage = Page<FindingView>;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const EVENT: &str = "019af463-8f9b-700e-8203-040506070809";
    const RUN: &str = "019af463-8f9b-7006-8203-040506070809";
    const PROJECT: &str = "019af463-8f9b-7003-8203-040506070809";
    const AGENT: &str = "019af463-8f9b-7007-8203-040506070809";

    /// A view of a finding about an agent, with two numbers of the record.
    fn view() -> Value {
        json!({
            "event": EVENT,
            "at": "2026-12-06T10:00:00.000Z",
            "run": RUN,
            "project": PROJECT,
            "detector": "opening-block",
            "about": "cost",
            "agent": AGENT,
            "session": null,
            "subject": "model-standard-1",
            "numbers": [
                { "name": "opening", "value": { "kind": "tokens", "tokens": 81_303 } },
                { "name": "resent_share", "value": { "kind": "share", "share": 986_000 } }
            ],
            "rests_on": 40,
            "statement": "The opening of 81,303 tokens was sent again in 98.6 % of the requests.",
            "shown": true
        })
    }

    fn read(value: &Value) -> FindingView {
        serde_json::from_value(value.clone()).expect("a view of the test reads as its type")
    }

    #[test]
    fn a_finding_travels_with_the_numbers_of_its_record_and_its_sentence() {
        let value = view();
        let finding = read(&value);
        assert_eq!(
            serde_json::to_value(&finding).expect("a view is written"),
            value,
            "a view is written as it was read, name for name"
        );
        assert_eq!(finding.detector.as_str(), "opening-block");
        assert_eq!(finding.about, Topic::Cost);
        assert_eq!(
            finding
                .numbers
                .first()
                .map(|number| number.name.as_str().to_owned()),
            Some("opening".to_owned()),
            "the first number is the one that the finding states"
        );
        assert_eq!(
            finding.rests_on,
            Count::new(40).expect("a count of the test")
        );
    }

    #[test]
    fn a_name_of_a_later_revision_is_read() {
        let mut value = view();
        value["later"] = json!({ "a": [1, 2] });
        let finding = read(&value);
        assert_eq!(
            serde_json::to_value(&finding).expect("a view is written"),
            view(),
            "a view takes a name that it does not know and drops it"
        );
    }

    #[test]
    fn a_number_is_the_record_s_and_refuses_what_the_record_refuses() {
        let mut value = view();
        value["numbers"][0]["value"] = json!({ "kind": "tokens", "tokens": 1, "later": 1 });
        assert!(
            serde_json::from_value::<FindingView>(value).is_err(),
            "a number of a finding is the record of hive-core, which is closed: a client reads the answers of its own revision (the module doc of contract)"
        );
        let mut value = view();
        value["numbers"] = json!([]);
        value["agent"] = Value::Null;
        value["subject"] = Value::Null;
        let finding = read(&value);
        assert!(
            finding.numbers.is_empty() && finding.agent.is_none() && finding.subject.is_none(),
            "a finding about the run as a whole, which says what it found in a statement of its record alone"
        );
    }
}
