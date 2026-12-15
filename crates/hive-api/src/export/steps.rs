//! What the export needs of the steps of a session beyond the projections of time and cost:
//! the time to the first token of a request, the requests that failed and the model that each
//! asked for, what a source reported of a tool call, the turn of each call, and the runs that the
//! steps of each session name.
//!
//! A report is joined to its request or its call by the id that it is about, in whatever order
//! the two come, and the fact that stands is chosen by the precedence of the sources of the store
//! (`hive_store::projections::cost::report`), as the projections of B10 choose theirs. An event
//! that comes again takes the place of the earlier event of its id: the projection keeps what each
//! event gave by the id of the event, takes that back, and takes the new one.
//!
//! The runs that the steps of a session name let the trace of a run hold the steps of a session
//! whose start the tree does not hold yet: such a step stands under its agent or its run
//! ([`super::spans`]).

use std::collections::BTreeMap;

use hive_core::event::{Data, ReadEvent, model_request, tool};
use hive_core::id::{AgentId, ExternalId, RunId, SessionId, TurnId};
use hive_core::placement::DialSetting;
use hive_core::time::Duration;
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::projections::cost::Point;
use hive_store::projections::cost::report::{Precedence, precedence};
use uuid::Uuid;

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "model_request.completed",
    "model_request.failed",
    "model_request.reported",
    "tool.called",
    "tool.reported",
];

/// A request that failed, as the export keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Failed {
    /// The harness's id of the request.
    pub harness_id: Option<ExternalId>,
    /// The error, as the harness names it.
    pub error: ExternalId,
    /// The agent of its envelope, which may be an agent hosted in the session of another.
    pub agent: Option<AgentId>,
    /// The turn of its envelope.
    pub turn: Option<TurnId>,
}

/// The facts that reports state of one event, by the id of that event and then by the precedence
/// of each report.
type Facts<T> = BTreeMap<Uuid, BTreeMap<Precedence, T>>;

/// What the export keeps of the steps.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Steps {
    /// The time to the first token of each request, by the id of its event, by precedence.
    first_token: Facts<Duration>,
    /// The model that each failed request asked for, by the id of its event, by precedence.
    asked: Facts<DialSetting>,
    /// The size of the result of each tool call's end, by the id of its event, by precedence.
    result_size: Facts<u64>,
    /// The duration of each tool call's end that a source reported, by the id of its event, by
    /// precedence.
    call_durations: Facts<Duration>,
    /// The turn of each tool call, by the id of its event.
    turns: BTreeMap<Uuid, TurnId>,
    /// The failed requests of each session, by their point.
    failed: BTreeMap<SessionId, BTreeMap<Point, Failed>>,
    /// The runs that the steps of each session name in their envelopes, with the count of the
    /// steps that name each.
    runs: BTreeMap<SessionId, BTreeMap<RunId, u64>>,
    /// What each event that the projection took gave, by the id of the event.
    held: BTreeMap<Uuid, Held>,
}

/// What the projection took of one event, so that it can take it back where the event comes
/// again.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Held {
    /// A step of a session: a request that completed or failed, or a tool call. It counts once
    /// for the run of its envelope; a failed request is kept at its point.
    Step {
        /// Its session.
        session: SessionId,
        /// The run of its envelope.
        run: Option<RunId>,
        /// The point of a failed request.
        failed: Option<Point>,
    },
    /// A report: the event it is about, and where it stands among the reports of that event.
    Report {
        /// The id of the event it is about.
        about: Uuid,
        /// Its precedence.
        precedence: Precedence,
    },
}

/// The fact of the report that stands.
fn standing<T>(facts: &Facts<T>, about: Uuid) -> Option<&T> {
    facts
        .get(&about)
        .and_then(|reports| reports.values().next())
}

/// Takes the fact of one report out of the facts about one event.
fn take_fact<T>(facts: &mut Facts<T>, about: Uuid, precedence: &Precedence) {
    if let Some(of) = facts.get_mut(&about) {
        of.remove(precedence);
        if of.is_empty() {
            facts.remove(&about);
        }
    }
}

impl Steps {
    /// The time to the first token of a request that stands, by the precedence of the reports.
    pub fn first_token(&self, request: Uuid) -> Option<Duration> {
        standing(&self.first_token, request).copied()
    }

    /// The model that a failed request asked for, as the report that stands says it.
    pub fn asked(&self, failed: Uuid) -> Option<&DialSetting> {
        standing(&self.asked, failed)
    }

    /// The size of the result of a tool call's end that stands.
    pub fn result_size(&self, end: Uuid) -> Option<u64> {
        standing(&self.result_size, end).copied()
    }

    /// The duration of a tool call's end that a source reported, where one did: the time of the
    /// call, as the projection of time takes it before the time from the call to its end.
    pub fn call_duration(&self, end: Uuid) -> Option<Duration> {
        standing(&self.call_durations, end).copied()
    }

    /// The turn of a tool call.
    pub fn turn(&self, call: Uuid) -> Option<TurnId> {
        self.turns.get(&call).copied()
    }

    /// The failed requests of a session.
    pub fn failed(&self, session: SessionId) -> Option<&BTreeMap<Point, Failed>> {
        self.failed.get(&session)
    }

    /// The sessions that a step names, by id.
    pub fn sessions(&self) -> impl Iterator<Item = SessionId> + '_ {
        self.runs.keys().copied()
    }

    /// The runs that the steps of a session name in their envelopes, by id.
    pub fn runs_of(&self, session: SessionId) -> impl Iterator<Item = RunId> + '_ {
        self.runs
            .get(&session)
            .into_iter()
            .flat_map(BTreeMap::keys)
            .copied()
    }

    /// Takes back what the event of an id gave, where the projection holds it.
    fn take_back(&mut self, id: Uuid) {
        match self.held.remove(&id) {
            Some(Held::Step {
                session,
                run,
                failed,
            }) => {
                if let Some(run) = run
                    && let Some(runs) = self.runs.get_mut(&session)
                    && let Some(count) = runs.get_mut(&run)
                {
                    *count = count.saturating_sub(1);
                    if *count == 0 {
                        runs.remove(&run);
                    }
                }
                if self.runs.get(&session).is_some_and(BTreeMap::is_empty) {
                    self.runs.remove(&session);
                }
                if let Some(point) = failed
                    && let Some(of) = self.failed.get_mut(&session)
                {
                    of.remove(&point);
                    if of.is_empty() {
                        self.failed.remove(&session);
                    }
                }
                self.turns.remove(&id);
            }
            Some(Held::Report { about, precedence }) => {
                take_fact(&mut self.first_token, about, &precedence);
                take_fact(&mut self.asked, about, &precedence);
                take_fact(&mut self.result_size, about, &precedence);
                take_fact(&mut self.call_durations, about, &precedence);
            }
            None => {}
        }
    }

    /// Counts a step of a session for the run of its envelope.
    fn step(&mut self, session: SessionId, run: Option<RunId>) {
        let runs = self.runs.entry(session).or_default();
        if let Some(run) = run {
            *runs.entry(run).or_default() += 1;
        }
    }
}

impl Projection for Steps {
    fn name(&self) -> &'static str {
        "export_steps"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, stored: &Stored) {
        let id = stored.event.id();
        // An id is given once; one that came before is taken in place of the earlier event.
        self.take_back(id);
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        let held = match &event.data {
            Data::ModelRequestCompleted(_) | Data::ToolCalled(_) => {
                let Some(session) = event.session else {
                    return;
                };
                self.step(session, event.run);
                if let (Data::ToolCalled(_), Some(turn)) = (&event.data, event.turn) {
                    self.turns.insert(id, turn);
                }
                Held::Step {
                    session,
                    run: event.run,
                    failed: None,
                }
            }
            Data::ModelRequestFailed(data) => {
                let Some(session) = event.session else {
                    return;
                };
                self.step(session, event.run);
                let point = (event.at, id);
                self.failed.entry(session).or_default().insert(
                    point,
                    Failed {
                        harness_id: data.harness_id.clone(),
                        error: data.error.clone(),
                        agent: event.agent,
                        turn: event.turn,
                    },
                );
                Held::Step {
                    session,
                    run: event.run,
                    failed: Some(point),
                }
            }
            Data::ModelRequestReported(data) => {
                let about = Uuid::from_bytes(*data.about.as_bytes());
                let key = precedence(&event.source, event.at, id);
                match &data.on {
                    model_request::ReportOn::Completed {
                        first_token: Some(first_token),
                        ..
                    } => {
                        self.first_token
                            .entry(about)
                            .or_default()
                            .insert(key.clone(), *first_token);
                    }
                    model_request::ReportOn::Failed {
                        asked: Some(asked), ..
                    } => {
                        self.asked
                            .entry(about)
                            .or_default()
                            .insert(key.clone(), asked.clone());
                    }
                    _ => {}
                }
                Held::Report {
                    about,
                    precedence: key,
                }
            }
            Data::ToolReported(data) => {
                let about = Uuid::from_bytes(*data.about.as_bytes());
                let key = precedence(&event.source, event.at, id);
                let tool::ReportOn::Finished {
                    result_size,
                    duration,
                } = &data.on;
                if let Some(size) = result_size {
                    self.result_size
                        .entry(about)
                        .or_default()
                        .insert(key.clone(), size.get());
                }
                if let Some(duration) = duration {
                    self.call_durations
                        .entry(about)
                        .or_default()
                        .insert(key.clone(), *duration);
                }
                Held::Report {
                    about,
                    precedence: key,
                }
            }
            _ => return,
        };
        self.held.insert(id, held);
    }

    fn replace(&mut self, stored: &Stored) -> bool {
        self.take_back(stored.event.id());
        if self.reads().takes(stored) {
            self.apply(stored);
        }
        true
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use hive_core::event::Source;
    use hive_core::event::tool::ToolOutcome;
    use hive_store::contract::{Store, Writer, catch_up, rebuild};

    use super::super::spans::sample::{Log, seconds, store};
    use super::*;

    /// The projection, rebuilt from the texts of a log in their order.
    fn rebuilt(texts: &[String]) -> Steps {
        let mut store = store();
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let mut steps = Steps::default();
        rebuild(&mut steps, &store.reader()).expect("the store in memory reads");
        steps
    }

    #[test]
    fn a_report_stands_by_the_precedence_of_its_source_whatever_the_order_of_arrival() {
        let mut log = Log::new();
        let place = log.place(1);
        log.opened(0, place);
        let request = log.request(10, place, "opus-5.5");
        let call = log.called(11, place, Some("toolu_1"), "Read");
        let end = log.finished(12, place, Some("toolu_1"), "Read", ToolOutcome::Ok);
        let failed = log.failed(13, place, "overloaded_error");
        // The transcript import reports first in the log, and the telemetry outranks it.
        log.request_reported(20, Source::TranscriptImport, place, request, Some(9));
        log.request_reported(21, Source::Telemetry, place, request, Some(2));
        log.call_reported(
            22,
            Source::TranscriptImport,
            place,
            end,
            (Some(900), Some(8)),
        );
        log.call_reported(23, Source::Telemetry, place, end, (Some(300), None));
        log.failed_reported(24, Source::Telemetry, place, failed, "opus-5.5");
        let forward = rebuilt(&log.texts);
        let mut backward = log.texts.clone();
        backward.reverse();
        assert_eq!(
            rebuilt(&backward),
            forward,
            "the projection of the steps is the same in any order of arrival"
        );
        assert_eq!(forward.first_token(request.1), Some(seconds(2)));
        assert_eq!(forward.result_size(end.1), Some(300));
        assert_eq!(
            forward.call_duration(end.1),
            Some(seconds(8)),
            "a fact that the report which stands does not state comes from the next report that states it"
        );
        assert_eq!(forward.turn(call.1), Some(log.turn_id()));
        assert_eq!(
            forward.asked(failed.1).map(DialSetting::as_str),
            Some("opus-5.5")
        );
        let failures = forward
            .failed(place.session)
            .expect("the session failed once");
        assert_eq!(
            failures.get(&failed).map(|failed| failed.error.as_str()),
            Some("overloaded_error")
        );
        assert_eq!(
            forward.runs_of(place.session).collect::<Vec<_>>(),
            [place.run],
            "the steps of a session name its run"
        );
    }

    #[test]
    fn an_event_that_comes_again_takes_the_place_of_the_earlier_one_of_its_id() {
        let mut log = Log::new();
        let place = log.place(1);
        log.opened(0, place);
        let request = log.request(10, place, "opus-5.5");
        let report = log.texts.len();
        log.request_reported(20, Source::Telemetry, place, request, Some(2));
        let failed = log.failed(13, place, "overloaded_error");
        let mut store = store();
        store
            .append(log.texts.clone())
            .expect("the store in memory appends");
        let mut steps = Steps::default();
        let at = catch_up(&mut steps, &store.reader(), None).expect("the store reads");
        // The report comes again with another time to the first token, and the failed request
        // comes again in another session: texts that the store holds in place of the earlier
        // ones, by its rule.
        let again = log.texts[report].replace("\"first_token\":2000", "\"first_token\":1000");
        assert_ne!(again, log.texts[report], "the report changed");
        let other = log.place(0);
        let moved = log.texts[log.texts.len() - 1]
            .replace(&place.session.to_string(), &other.session.to_string());
        store
            .append(vec![again, moved])
            .expect("the store in memory appends");
        catch_up(&mut steps, &store.reader(), at.as_ref()).expect("the store reads");
        let fresh = {
            let mut fresh = Steps::default();
            rebuild(&mut fresh, &store.reader()).expect("the store reads");
            fresh
        };
        assert_eq!(steps, fresh, "a replacement gives what a rebuild gives");
        assert_eq!(steps.first_token(request.1), Some(seconds(1)));
        assert!(
            steps.failed(place.session).is_none(),
            "the failed request left its first session"
        );
        assert!(
            steps
                .failed(other.session)
                .is_some_and(|of| of.contains_key(&failed)),
            "the failed request stands in its new session"
        );
    }
}
