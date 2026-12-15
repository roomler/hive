//! The events of a pass: one `analysis.finding_recorded` for each finding, in the run, with the
//! detector as the actor and no agent, and one `template.ran` of the analyser that says the pass
//! ran, whether it found something or not. The daemon writes them in one job, so a pass is never
//! written twice and never in part, once a change in the name of B14 wires the pass into its tick
//! (`docs/concepts/analyser.md`). Until then nothing but the tests runs a pass.
//!
//! A finding carries its numbers and the ids of its events in its record: the second version of
//! the kind (#298), which holds the numbers, the events, how many events it rests on and its
//! subject, with the two bodies left to the phase that can store them. The first version holds a
//! statement and evidence as bodies alone, which only the store makes once the sanitizer passed
//! them, and phase 1 has none, so this build never writes it and reads it with no number.
//!
//! Every event of a pass is at the time that its facts are taken at, the end of the run, whenever
//! the pass runs: the close of a run is written at the time that its rule names in the same way.
//! Only the ids and the time that the pass took differ between two passes over one log.

use hive_core::actor::Actor;
use hive_core::clock::Draw;
use hive_core::cost::Count;
use hive_core::event::template::{Position, Ran, Rung, UseOutcome};
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source};
use hive_core::finding::{Finding, FindingId};
use hive_core::id::{ExternalId, NodeId, RunId};
use hive_core::name::{RuleName, TemplateName};
use hive_core::plan::DefinitionVersion;
use hive_core::time::{Duration, Timestamp};

use super::{Found, Measure, NotFound, Number};

/// The name of the analyser as a template.
pub const ANALYSER: &str = "analyser";

/// The point at which the analyser acts on a run.
pub const AT_THE_END: &str = "run.ended";

/// The version of the analyser that a marker names: the version of this build's detectors. It is
/// raised when a detector, a threshold or a measure changes, so that a reader can tell which
/// rules found what.
pub const DETECTORS_VERSION: &str = "1";

/// The events of one pass over one run.
#[derive(Clone, Debug)]
pub struct Made {
    /// One event for each finding, in the order of [`Found::key`].
    pub findings: Vec<Event>,
    /// The marker that the pass ran.
    pub marker: Event,
}

impl Made {
    /// The events in the order in which they are written: each finding, then the marker.
    pub fn all(&self) -> impl Iterator<Item = &Event> {
        self.findings.iter().chain([&self.marker])
    }
}

/// The marker of a pass: `template.ran` of the analyser at the end of the run, answered by code,
/// with no outputs, at the time of the facts, on the node of the daemon.
pub fn marker(
    run: RunId,
    at: Timestamp,
    node: NodeId,
    made: Draw,
    took: Duration,
) -> Result<Event, EventError> {
    // The three are constants of this module, which its tests hold to the rules of their types.
    let template: TemplateName = ANALYSER
        .parse()
        .expect("the analyser is a name of a template");
    let version =
        ExternalId::from_reported(DETECTORS_VERSION).expect("a version is an external id");
    let point = String::from(AT_THE_END).try_into()?;
    let fields = EventFields {
        id: made.id(EventId::new),
        at,
        node,
        source: Source::Hive,
        run: Some(run),
        agent: None,
        session: None,
        turn: None,
        actor: None,
        data: Data::TemplateRan(Ran {
            template,
            version: DefinitionVersion::new(version),
            at: Position::Point { point },
            outcome: UseOutcome::Answered,
            rung: Rung::Code,
            agent: None,
            outputs: Vec::new(),
            took,
        }),
    };
    Event::new(fields)
}

/// The event of one finding, at the time of the facts: `analysis.finding_recorded` of the second
/// version, in the run, with `Actor::Rule { rule: <detector>, project: None }` and no agent. The
/// first draw makes the id of the event, and the second the id of the finding.
///
/// The finding is checked first ([`Found::check`]), and a finding that breaks a rule is not
/// written. Its record is `Finding { id, about, class, step, role, agent, runs: [], numbers,
/// events, rests_on, subject, statement: None, evidence: None }`: each [`Number`] as the record
/// holds it, in the order of the finding, and the ids of the events that it names sorted
/// ascending by id, as the record requires, whatever the order of their points. `Event::new`
/// then checks the event against the rules of its kind.
pub fn finding(
    run: RunId,
    found: &Found,
    at: Timestamp,
    node: NodeId,
    made: (Draw, Draw),
) -> Result<Event, NotWritten> {
    found.check().map_err(NotWritten::Broken)?;
    let broken = NotWritten::Broken;
    let rule: RuleName = found
        .detector
        .parse()
        .map_err(|_| broken(NotFound::Detector))?;
    let numbers = found
        .numbers
        .iter()
        .map(Number::recorded)
        .collect::<Option<Vec<_>>>()
        .ok_or(broken(NotFound::Numbers))?;
    let mut events = found
        .events
        .iter()
        .map(|point| point.1.hyphenated().to_string().parse::<EventId>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| broken(NotFound::Events))?;
    events.sort_unstable();
    let rests_on = Count::new(found.rests_on).map_err(|_| broken(NotFound::RestsOn))?;
    let (event, id) = made;
    let fields = EventFields {
        id: event.id(EventId::new),
        at,
        node,
        source: Source::Hive,
        run: Some(run),
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Rule {
            rule,
            project: None,
        }),
        data: Data::AnalysisFindingRecorded(Finding {
            id: id.id(FindingId::new),
            about: found.about,
            class: found.class,
            step: found.step.clone(),
            role: found.role.clone(),
            agent: found.agent,
            runs: Vec::new(),
            numbers,
            events,
            rests_on,
            subject: found.subject.clone(),
            statement: None,
            evidence: None,
        }),
    };
    Event::new(fields).map_err(NotWritten::Event)
}

/// The events of a pass: each finding, in the order given, then the marker, all at `at`. Each
/// finding takes two draws and the marker one, and a draw that gives none stops the pass with
/// [`NotWritten::NoEntropy`]: a pass is written whole or not at all.
pub fn events(
    run: RunId,
    found: &[Found],
    at: Timestamp,
    node: NodeId,
    draws: &mut dyn FnMut() -> Option<Draw>,
    took: Duration,
) -> Result<Made, NotWritten> {
    let mut draw = || draws().ok_or(NotWritten::NoEntropy);
    let mut findings = Vec::with_capacity(found.len());
    for one in found {
        let made = (draw()?, draw()?);
        findings.push(finding(run, one, at, node, made)?);
    }
    let marker = marker(run, at, node, draw()?, took).map_err(NotWritten::Event)?;
    Ok(Made { findings, marker })
}

/// A recorded finding of a detector of this build, as this build reads it for its words: what it
/// is about, the agent it concerns, its numbers in their order, how many events it rests on and its
/// subject. A finding of the first version of the kind is read with no number and a count of 0, as
/// the core brings it up. `None` for an event that is no finding of a detector, as a finding of
/// the diagnosis is not, and for a finding of a detector that this build does not know, whose
/// words are the name of its rule alone ([`super::view::rows`]).
///
/// The detector is named by the name of this build's own, and each measure as [`measure_name`]
/// names it: borrowed where this build gives it, owned where it does not. Nothing is kept for
/// longer than the finding. The session that the finding concerns is not in its record, and nor
/// are the times of the events that it rests on, so the finding read back names neither and no
/// event, and its words do not need them.
///
/// [`measure_name`]: super::measure_name
pub fn recorded(event: &Event) -> Option<Found> {
    let Data::AnalysisFindingRecorded(finding) = &event.data else {
        return None;
    };
    let Some(Actor::Rule { rule, .. }) = &event.actor else {
        return None;
    };
    let detector = crate::detectors::all()
        .into_iter()
        .map(|detector| detector.name())
        .find(|known| *known == rule.as_str())?;
    Some(Found {
        detector,
        about: finding.about,
        class: finding.class,
        step: finding.step.clone(),
        role: finding.role.clone(),
        agent: finding.agent,
        session: None,
        subject: finding.subject.clone(),
        numbers: finding
            .numbers
            .iter()
            .map(|number| Number {
                name: super::measure_name(number.name.as_str()),
                value: Measure::of(number.value),
            })
            .collect(),
        events: Vec::new(),
        rests_on: finding.rests_on.get(),
    })
}

/// Why the events of a pass were not made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum NotWritten {
    /// No random bytes for an id.
    NoEntropy,
    /// A finding broke a rule of a finding, which is a fault of its detector. The pass leaves such
    /// a finding out before it is written ([`super::pass::run`]).
    Broken(NotFound),
    /// An event broke a rule of its kind, which is a fault of this crate.
    Event(EventError),
}

#[cfg(test)]
mod tests {
    use hive_core::event::ReadEvent;
    use hive_core::id::RunId;
    use hive_store::contract::{
        MemoryStore, Projection, Store as _, StoreId, Writer as _, rebuild,
    };
    use serde_json::value::RawValue;

    use super::*;
    use crate::findings::analysed::{self, Analysed};

    fn time(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_900_000_000_000 + millis).expect("a time")
    }

    fn draw(n: u8) -> Draw {
        Draw::given(time(i64::from(n)), [n; 10])
    }

    /// An event as the text that a store keeps.
    fn text(event: &Event) -> String {
        serde_json::to_string(event).expect("an event is written as JSON")
    }

    /// The text read back as this build reads every event.
    fn read_back(text: &str) -> Event {
        let raw = RawValue::from_string(text.to_owned()).expect("the text is JSON");
        match ReadEvent::from_text(raw).expect("the text is an event") {
            ReadEvent::Read(event) => *event,
            ReadEvent::Unread(unread) => panic!("the event is unread: {:?}", unread.error()),
        }
    }

    #[test]
    fn the_marker_is_an_event_of_its_kind() {
        let run = draw(1).id(RunId::new);
        let node = draw(2).id(NodeId::new);
        let took = Duration::from_millis(250).expect("a span of time");
        let marker = marker(run, time(9_000), node, draw(3), took).expect("the marker is an event");
        let text = text(&marker);
        let read = read_back(&text);
        assert_eq!(read, marker, "the marker reads back as it was written");
        assert_eq!(read.data.name(), "template.ran");
        assert!(
            analysed::marks(&read.data),
            "it is the marker of the analyser"
        );
        assert_eq!(read.run, Some(run), "it sits in the run it is of");
        assert_eq!((read.agent, read.session, read.turn), (None, None, None));
        assert_eq!(read.actor, None, "code answered, and no one acted");
        assert_eq!(read.source, Source::Hive);
        assert_eq!(read.at, time(9_000), "it is at the time of the facts");
        let Data::TemplateRan(ran) = &read.data else {
            unreachable!("the kind is template.ran")
        };
        assert_eq!(ran.version.as_str(), DETECTORS_VERSION);
        assert_eq!((ran.outcome, ran.rung), (UseOutcome::Answered, Rung::Code));
        assert!(ran.outputs.is_empty());
        assert_eq!(ran.took, took);

        // A store that holds the marker holds a run that the analyser ran on, whatever reads it.
        let mut store = MemoryStore::new(StoreId::new(draw(4)));
        store
            .append(vec![text.clone(), text])
            .expect("the store in memory appends");
        let mut once = Analysed::default();
        rebuild(&mut once, &store.reader()).expect("the store in memory reads");
        assert!(once.has(run));
        assert!(!once.has(draw(5).id(RunId::new)));
        assert_eq!(once.name(), "analysed");
    }

    #[test]
    fn a_pass_with_nothing_found_is_its_marker_and_takes_one_draw() {
        let run = draw(1).id(RunId::new);
        let node = draw(2).id(NodeId::new);
        let mut given = vec![draw(7)];
        let made = events(run, &[], time(0), node, &mut || given.pop(), Duration::ZERO)
            .expect("a pass that found nothing is written");
        assert!(made.findings.is_empty());
        assert!(analysed::marks(&made.marker.data));
        assert_eq!(made.all().count(), 1);
        assert!(given.is_empty(), "the marker took the one draw");

        let none = events(run, &[], time(0), node, &mut || None, Duration::ZERO);
        assert_eq!(none.err(), Some(NotWritten::NoEntropy), "no draw, no pass");
    }

    /// The finding of a double at two points, with two numbers and a subject. The later id stands
    /// at the earlier time, so the order of the points is not the order of the ids.
    fn found() -> Found {
        let point = |n: u8| (time(100 - i64::from(n)), draw(n).uuid());
        Found {
            detector: "retries",
            about: hive_core::finding::Topic::Reliability,
            class: None,
            step: None,
            role: None,
            agent: None,
            session: None,
            subject: Some(ExternalId::from_reported("model-standard-1").expect("an outside name")),
            numbers: vec![
                Number::new("retried", Measure::Count(4)),
                Number::new("failure_share", Measure::Share(250_000)),
            ],
            events: vec![point(11), point(10)],
            rests_on: 2,
        }
    }

    #[test]
    fn a_finding_that_breaks_a_rule_is_not_written() {
        let run = draw(1).id(RunId::new);
        let node = draw(2).id(NodeId::new);
        let broken = Found {
            numbers: Vec::new(),
            ..found()
        };
        assert_eq!(
            finding(run, &broken, time(0), node, (draw(3), draw(4))).err(),
            Some(NotWritten::Broken(NotFound::NoNumber))
        );
    }

    /// A finding is written as the second version of its kind, with its numbers as the core holds
    /// them, the ids of its events ascending by id whatever the order of their points, its count
    /// and its subject, and no body; and it is read back as it was found, but for its events.
    #[test]
    fn a_finding_is_an_event_of_its_kind() {
        let run = draw(1).id(RunId::new);
        let node = draw(2).id(NodeId::new);
        let found = found();
        let event = finding(run, &found, time(9_000), node, (draw(3), draw(4)))
            .expect("a finding is an event");
        let read = read_back(&text(&event));
        assert_eq!(read, event, "the finding reads back as it was written");
        assert_eq!(read.data.name(), "analysis.finding_recorded");
        assert_eq!(read.run, Some(run), "it sits in the run it is about");
        assert_eq!(read.agent, None, "a detector's envelope names no agent");
        assert_eq!(read.at, time(9_000), "it is at the time of the facts");
        let rule = match &read.actor {
            Some(hive_core::actor::Actor::Rule { rule, project }) => {
                assert_eq!(*project, None, "a detector of the installation's own");
                rule.as_str().to_owned()
            }
            other => panic!("the actor is the rule of the detector, not {other:?}"),
        };
        assert_eq!(rule, found.detector);
        assert!(
            text(&event).contains(r#""version":2,"#),
            "the second version"
        );
        let Data::AnalysisFindingRecorded(record) = &read.data else {
            unreachable!("the kind is analysis.finding_recorded")
        };
        let ids: Vec<EventId> = [draw(10), draw(11)]
            .into_iter()
            .map(|made| made.id(EventId::new))
            .collect();
        assert_eq!(record.events, ids, "the ids ascending, not the points");
        assert!(found.events[0] < found.events[1] && ids[0] < ids[1]);
        assert_eq!(
            found.events[0].1,
            ids[1].to_string().parse::<uuid::Uuid>().expect("a uuid")
        );
        assert_eq!(record.rests_on.get(), 2);
        assert_eq!(record.subject, found.subject);
        assert_eq!((&record.statement, &record.evidence), (&None, &None));
        assert!(record.runs.is_empty(), "the envelope names the run");
        assert_eq!(record.id, draw(4).id(FindingId::new), "the second draw");
        assert_eq!(read.id, draw(3).id(EventId::new), "the first draw");
        let names: Vec<&str> = record.numbers.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["retried", "failure_share"], "in the order found");

        let back = recorded(&read).expect("a finding of a detector");
        assert_eq!(
            Found {
                events: found.events.clone(),
                ..back
            },
            Found {
                detector: "retries",
                ..found
            },
            "read back as found, but for its events"
        );
    }

    /// A finding that the record cannot hold is not written: a name of a measure that is no name,
    /// a share past the whole, fewer events named than it rests on, and a detector by no name of
    /// a rule. Each is a rule of [`Found::check`].
    #[test]
    fn a_finding_the_record_cannot_hold_is_not_written() {
        let run = draw(1).id(RunId::new);
        let node = draw(2).id(NodeId::new);
        // The check refuses each, and so the pass leaves it out before the write; the write checks
        // it again.
        let write = |found: Found| {
            let checked = found.check().err().map(NotWritten::Broken);
            let written = finding(run, &found, time(0), node, (draw(3), draw(4))).err();
            assert_eq!(checked, written, "the check and the write refuse alike");
            written
        };
        let mut numbers = found().numbers;
        numbers[0].name = "Retried".into();
        assert_eq!(
            write(Found { numbers, ..found() }),
            Some(NotWritten::Broken(NotFound::Numbers))
        );
        let mut numbers = found().numbers;
        numbers[1].value = Measure::Share(1_000_001);
        assert_eq!(
            write(Found { numbers, ..found() }),
            Some(NotWritten::Broken(NotFound::Numbers))
        );
        assert_eq!(
            write(Found {
                rests_on: 3,
                ..found()
            }),
            Some(NotWritten::Broken(NotFound::RestsOn))
        );
        assert_eq!(
            write(Found {
                detector: "Retries",
                ..found()
            }),
            Some(NotWritten::Broken(NotFound::Detector))
        );
        assert_eq!(write(found()), None);
    }
}
