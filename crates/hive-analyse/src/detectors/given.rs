//! The seam of what a session was given, filled: the reports `session.given` of the log, each
//! joined to the start that it is about.
//!
//! **A report adds to the start that it names** in `about`, and so to the session of that start,
//! in whatever order the two come. A report whose start never comes is kept and adds nothing, as
//! a source's report does on every projection (`docs/concepts/event.md`, "One occurrence, one
//! event").
//!
//! **The reports of a start add.** Each source reports once on a start, and what one source says
//! takes nothing from what another says: a thing was given where any report about the session's
//! start names it. A list that a report leaves out says nothing, so it takes nothing away either.
//! A session whose reports state no list of tools, of servers or of skills has no report of what
//! it was given, and the seam gives `None` for it, as for a session of which no report speaks. The
//! mode of the permissions is no thing given.
//!
//! What the session used is the detector's to read, from the calls of its tools and the loads of
//! its skills (`detectors::carried`). The daemon keeps the projection beside the others that the
//! pass reads, and gives it to the pass (`findings::pass::Followed::given`) once the change in the
//! name of block B14 wires the pass (D5 of B20).

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::session::{Given as Report, GivenOn};
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::id::{ExternalId, SessionId};
use hive_store::contract::{Projection, Reads, Stored};

use super::facts::{Gift, Given};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &["session.started", "session.given"];

/// What each session was given, from the reports `session.given` of a log.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct GivenReports {
    /// The starts of each session, by their ids.
    starts: BTreeMap<SessionId, BTreeSet<EventId>>,
    /// What the reports about a start state, by the id of the start, for each start about which a
    /// report states a list, if only an empty one.
    stated: BTreeMap<EventId, BTreeSet<Gift>>,
}

impl GivenReports {
    /// A projection before the first event.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes in a report: what its lists name, added to what the start it is about was given.
    fn report(&mut self, report: &Report) {
        let GivenOn::Started {
            tools,
            servers,
            skills,
            ..
        } = &report.on;
        if tools.is_none() && servers.is_none() && skills.is_none() {
            return;
        }
        self.stated.entry(report.about).or_default().extend(
            named(tools, Gift::Tool)
                .chain(named(servers, Gift::Server))
                .chain(named(skills, Gift::Skill)),
        );
    }
}

/// The things of a list of a report, each as a gift of one sort, by the name that the harness
/// reports when it is used.
fn named(
    list: &Option<Vec<ExternalId>>,
    gift: fn(String) -> Gift,
) -> impl Iterator<Item = Gift> + '_ {
    list.iter()
        .flatten()
        .map(move |name| gift(name.as_str().to_owned()))
}

impl Given for GivenReports {
    /// What the reports about the session's starts name, each thing once, `None` where no such
    /// report states a list.
    fn given(&self, session: SessionId) -> Option<Vec<Gift>> {
        let mut stated = self
            .starts
            .get(&session)?
            .iter()
            .filter_map(|start| self.stated.get(start))
            .peekable();
        stated.peek()?;
        let gifts: BTreeSet<&Gift> = stated.flatten().collect();
        Some(gifts.into_iter().cloned().collect())
    }
}

impl Projection for GivenReports {
    fn name(&self) -> &'static str {
        "given"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, event: &Stored) {
        let ReadEvent::Read(event) = &event.event else {
            return;
        };
        match (&event.data, event.session) {
            (Data::SessionStarted(_), Some(session)) => {
                self.starts.entry(session).or_default().insert(event.id);
            }
            (Data::SessionGiven(report), _) => self.report(report),
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::event::{KindName, ReportKey, Source};
    use hive_core::time::Timestamp;
    use hive_store::contract::{MemoryStore, Store as _, StoreId, Writer as _, rebuild};
    use serde_json::{Value, json};

    use super::*;
    use crate::detectors::time::played::{HEAD, texts};

    /// A run of two sessions, `lead` and `worker`, each with one request and one call of Bash.
    fn two_sessions() -> Vec<Value> {
        let (texts, _) = texts(&format!(
            "{HEAD}sessions:
  - id: lead
    run: one
    surfaces: [hook_http]
    plays:
      - prompt: \"Change the cart.\"
      - usage: {{ input: 3000, output: 400, takes: 10s }}
      - tool: {{ name: Bash, input: \"cargo test\", takes: 10s }}
      - stop
      - end
  - id: worker
    parent: lead
    surfaces: [hook_http]
    starts: 1m
    plays:
      - prompt: \"Change the basket.\"
      - usage: {{ input: 3000, output: 400, takes: 10s }}
      - tool: {{ name: Bash, input: \"cargo test\", takes: 10s }}
      - stop
      - end
hive:
  - {{ when: \"+0s\", kind: run.started, run: one }}
  - {{ when: lead.end, kind: run.ended, run: one, data: {{ outcome: met }} }}
"
        ));
        texts
            .iter()
            .map(|text| serde_json::from_str(text).expect("a text of the log is JSON"))
            .collect()
    }

    /// The starts of the log, the earlier first.
    fn starts(log: &[Value]) -> Vec<&Value> {
        let starts: Vec<&Value> = log
            .iter()
            .filter(|event| event["kind"] == "session.started")
            .collect();
        assert_eq!(starts.len(), 2, "the two sessions start");
        starts
    }

    /// The session of a start.
    fn session_of(start: &Value) -> SessionId {
        serde_json::from_value(start["session"].clone()).expect("the id of a session")
    }

    /// A report `session.given` of a source about a start, in the envelope of that start, under the
    /// id that its key gives, with its lists as JSON.
    fn report(start: &Value, source: &str, tools: Value, servers: Value, skills: Value) -> String {
        let about: EventId = serde_json::from_value(start["id"].clone()).expect("an id");
        report_in(start, about, source, [tools, servers, skills])
    }

    /// A report `session.given` of a source about an event, in the envelope of a start, under the
    /// id that its key gives, with its lists of tools, servers and skills as JSON.
    fn report_in(start: &Value, about: EventId, source: &str, lists: [Value; 3]) -> String {
        let [tools, servers, skills] = lists;
        let key = ReportKey {
            about,
            kind: KindName::try_from("session.given".to_owned()).expect("a name of a kind"),
            source: serde_json::from_value::<Source>(json!(source)).expect("a source"),
        };
        json!({
            "id": EventId::reported(&key),
            "at": start["at"],
            "node": start["node"],
            "source": source,
            "run": start["run"],
            "agent": start["agent"],
            "session": start["session"],
            "turn": null,
            "actor": null,
            "kind": "session.given",
            "version": 1,
            "data": {
                "about": about,
                "on": {
                    "kind": "started",
                    "tools": tools,
                    "servers": servers,
                    "skills": skills,
                    "permission_mode": "default"
                }
            }
        })
        .to_string()
    }

    /// The projection over the texts of a log with more texts after them, folded in that order.
    fn folded(log: &[Value], more: &[String]) -> GivenReports {
        let texts: Vec<String> = log
            .iter()
            .map(Value::to_string)
            .chain(more.iter().cloned())
            .collect();
        fold(texts)
    }

    /// The projection over texts, folded in their order.
    fn fold(texts: Vec<String>) -> GivenReports {
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [12; 10])));
        store.append(texts).expect("the store in memory appends");
        let mut given = GivenReports::new();
        rebuild(&mut given, &store.reader()).expect("the store in memory reads");
        given
    }

    fn tool(name: &str) -> Gift {
        Gift::Tool(name.into())
    }

    #[test]
    fn a_report_adds_to_the_session_of_its_start_and_to_no_other() {
        let log = two_sessions();
        let starts = starts(&log);
        let (lead, worker) = (session_of(starts[0]), session_of(starts[1]));
        let given = folded(&log, &[]);
        assert_eq!(given.given(lead), None, "no report");

        let about_worker = report(
            starts[1],
            "hook",
            json!(["Bash", "Edit"]),
            json!(["tracker"]),
            json!(["review"]),
        );
        let given = folded(&log, std::slice::from_ref(&about_worker));
        assert_eq!(
            given.given(worker),
            Some(vec![
                tool("Bash"),
                tool("Edit"),
                Gift::Server("tracker".into()),
                Gift::Skill("review".into()),
            ])
        );
        assert_eq!(
            given.given(lead),
            None,
            "the worker's report is not the lead's"
        );

        // The report before its start: the same.
        let mut texts = vec![about_worker];
        texts.extend(log.iter().map(Value::to_string));
        assert_eq!(fold(texts), given, "the order of arrival");
    }

    #[test]
    fn the_reports_of_several_sources_about_a_start_add() {
        let log = two_sessions();
        let starts = starts(&log);
        let lead = session_of(starts[0]);
        let hook = report(starts[0], "hook", json!(["Bash"]), json!(null), json!(null));
        let imported = report(
            starts[0],
            "transcript_import",
            json!(["Edit"]),
            json!(["notes"]),
            json!(null),
        );
        let telemetry = report(
            starts[0],
            "telemetry",
            json!(null),
            json!(null),
            json!(null),
        );
        let expected = Some(vec![
            tool("Bash"),
            tool("Edit"),
            Gift::Server("notes".into()),
        ]);
        for order in [
            [hook.clone(), imported.clone(), telemetry.clone()],
            [telemetry.clone(), imported.clone(), hook.clone()],
        ] {
            assert_eq!(
                folded(&log, &order).given(lead),
                expected,
                "one source's list takes nothing from another's, and an absent list says nothing"
            );
        }
    }

    #[test]
    fn a_report_that_states_no_list_says_nothing_and_an_empty_list_says_none_was_given() {
        let log = two_sessions();
        let starts = starts(&log);
        let lead = session_of(starts[0]);
        let silent = report(starts[0], "hook", json!(null), json!(null), json!(null));
        assert_eq!(folded(&log, &[silent]).given(lead), None);
        let empty = report(starts[0], "hook", json!([]), json!(null), json!(null));
        assert_eq!(folded(&log, &[empty]).given(lead), Some(vec![]));
    }

    #[test]
    fn a_report_joins_the_start_that_it_is_about_and_never_its_envelope() {
        let log = two_sessions();
        let starts = starts(&log);
        let (lead, worker) = (session_of(starts[0]), session_of(starts[1]));
        let lists = || [json!(["Bash"]), json!(null), json!(null)];
        // About the lead's start, in the worker's envelope: the lead's.
        let about_lead: EventId = serde_json::from_value(starts[0]["id"].clone()).expect("an id");
        let crossed = report_in(starts[1], about_lead, "hook", lists());
        let given = folded(&log, &[crossed]);
        assert_eq!(given.given(lead), Some(vec![tool("Bash")]));
        assert_eq!(given.given(worker), None, "the envelope names the worker");

        // About an event that no start of the log holds, in the lead's envelope: nobody's.
        let elsewhere = EventId::reported(&ReportKey {
            about: about_lead,
            kind: KindName::try_from("session.reported".to_owned()).expect("a name of a kind"),
            source: Source::Hook,
        });
        let stray = report_in(starts[0], elsewhere, "hook", lists());
        assert_eq!(
            folded(&log, &[stray]).given(lead),
            None,
            "its start never comes"
        );
    }
}
