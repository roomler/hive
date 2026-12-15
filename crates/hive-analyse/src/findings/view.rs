//! The findings of the detectors as a reader is shown them: one [`Row`] for each finding of a
//! detector about a run that the log holds, with the sentence that its detector makes of it and
//! whether its detector is shown. `hive detect` prints these rows, and the view of the API that
//! the web reads, the route of the findings (`GET /v1/findings`, `findings.list`, contract change
//! #305 in the name of B05), gives them, so that the command and the page say the same.
//!
//! A [`Row`] is that view's item, `FindingView`, field for field and type for type: the server
//! makes its item from a row with no reading and no sum of its own. The list of the route is newest
//! first ([`newest_first`]), and `hive detect` lists the findings of one run in the order of the
//! log, which is the order of the pass.
//!
//! [`rows`] is a function of the recorded events, the projects of their runs, the detectors of
//! this build and the ratings of the home alone: it reads no clock, no file and no store, and keeps
//! nothing from one call to the next. A sentence is made from the record by the detector that found
//! it, and never stored ([`super::words`]).

use core::cmp::Reverse;

use hive_core::actor::Actor;
use hive_core::cost::Count;
use hive_core::event::{Data, Event, EventId};
use hive_core::finding::{Number, Topic};
use hive_core::id::{AgentId, ExternalId, ProjectId, RunId, SessionId};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;

use super::rated::{self, Rating};
use super::{words, write};

/// One finding as a reader is shown it: the item of the view of the findings, `FindingView`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// The event `analysis.finding_recorded` that records it.
    pub event: EventId,
    /// The time of that event: the end of the run that it is about.
    pub at: Timestamp,
    /// The run that it is about, which its event sits in.
    pub run: RunId,
    /// The project of that run.
    pub project: ProjectId,
    /// The detector that found it, by the name of its rule: the actor of its event.
    pub detector: RuleName,
    /// What it is about.
    pub about: Topic,
    /// The agent it concerns.
    pub agent: Option<AgentId>,
    /// The session it concerns, which the record does not name: `None` for a finding read from
    /// its record.
    pub session: Option<SessionId>,
    /// What it is about by the name that a harness gave it: a tool, the spelling of a model.
    pub subject: Option<ExternalId>,
    /// The numbers it rests on, as the record holds them, the first the one it states.
    pub numbers: Vec<Number>,
    /// How many events it rests on in all, as the record counts them: 0 for a finding of the
    /// first version of the kind, which counted none.
    pub rests_on: Count,
    /// The sentence that its detector makes of it, or its name alone for a detector that this
    /// build does not know, as `FindingView::statement` says.
    pub statement: String,
    /// Whether it is shown without `--all`: as the ratings of the home and [`rated::ON_BY_DEFAULT`]
    /// put its detector ([`rated::shown`]).
    pub shown: bool,
}

/// The rows of the findings in the events given, in their order, with the project of each run as
/// `project` names it, and the ratings of the home. A finding of a detector that this build does not
/// know reads as the name of its rule alone, as `FindingView::statement` says. An event that is
/// no finding of a detector gives no row: the marker of the analyser, a finding of the diagnosis,
/// an event of another kind. Nor does a finding outside every run, which no detector of this build
/// records, or one of a run whose project `project` does not know.
pub fn rows(
    events: &[Event],
    project: &dyn Fn(RunId) -> Option<ProjectId>,
    ratings: &[Rating],
) -> Vec<Row> {
    let tally = rated::tally(ratings);
    events
        .iter()
        .filter_map(|event| {
            let (Data::AnalysisFindingRecorded(record), Some(Actor::Rule { rule, .. }), Some(run)) =
                (&event.data, &event.actor, event.run)
            else {
                return None;
            };
            let found = write::recorded(event);
            Some(Row {
                event: event.id,
                at: event.at,
                run,
                project: project(run)?,
                detector: rule.clone(),
                about: record.about,
                agent: record.agent,
                session: found.as_ref().and_then(|found| found.session),
                subject: record.subject.clone(),
                numbers: record.numbers.clone(),
                rests_on: record.rests_on,
                statement: found
                    .as_ref()
                    .map_or_else(|| rule.as_str().to_owned(), words::statement),
                shown: rated::shown(rule.as_str(), &tally),
            })
        })
        .collect()
}

/// The rows in the order of the list of the route: newest first, by their time and then by the id
/// of their event, both descending.
pub fn newest_first(rows: &mut [Row]) {
    rows.sort_by_key(|row| Reverse((row.at, row.event)));
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::id::NodeId;
    use hive_core::time::Duration;

    use super::*;
    use crate::findings::rated::{LEAST_RATED, Verdict};

    fn time() -> Timestamp {
        Timestamp::from_unix_millis(1_900_000_000_000).expect("a time")
    }

    fn id<T>(n: u8, make: fn(Timestamp, [u8; 10]) -> T) -> T {
        Draw::given(time(), [n; 10]).id(make)
    }

    /// An event read from its text, as this build reads every event.
    fn read(text: &str) -> Event {
        match text.parse().expect("the text is an event") {
            hive_core::event::ReadEvent::Read(event) => *event,
            hive_core::event::ReadEvent::Unread(unread) => {
                panic!("the event is unread: {:?}", unread.error())
            }
        }
    }

    /// A finding of the first version of the kind in a run, of a detector by the name of its
    /// rule, or of the diagnosis where there is none, about an agent.
    fn finding(run: RunId, n: u8, rule: Option<&str>) -> Event {
        let (event, finding) = (
            id(n, EventId::new),
            id(n, hive_core::finding::FindingId::new),
        );
        let node = id(1, NodeId::new);
        let concerns = id(n, AgentId::new);
        let (agent, actor) = match rule {
            Some(rule) => (
                "null".to_owned(),
                format!(r#"{{"kind":"rule","rule":"{rule}","project":null}}"#),
            ),
            None => (format!("\"{concerns}\""), "null".to_owned()),
        };
        let body = |digit: char| format!("sha256:{}", digit.to_string().repeat(64));
        read(&format!(
            r#"{{"id":"{event}","at":"{}","node":"{node}","source":"hive","run":"{run}","agent":{agent},"session":null,"turn":null,"actor":{actor},"kind":"analysis.finding_recorded","version":1,"data":{{"id":"{finding}","about":"time","class":null,"step":null,"role":null,"agent":"{concerns}","runs":[],"statement":"{}","evidence":"{}"}}}}"#,
            time(),
            body('a'),
            body('b')
        ))
    }

    /// A rating of the finding of number `finding` of a detector: each number a finding of its own.
    fn rating(finding: u32, detector: &str, verdict: Verdict) -> Rating {
        Rating {
            finding: format!("finding-{finding}"),
            detector: detector.parse().expect("a name of a rule"),
            run: String::new(),
            verdict,
        }
    }

    #[test]
    fn a_row_is_a_finding_of_a_detector_in_the_words_of_its_detector() {
        let run = id(2, RunId::new);
        let marker = write::marker(
            run,
            time(),
            id(1, NodeId::new),
            Draw::given(time(), [3; 10]),
            Duration::ZERO,
        )
        .expect("the marker is an event");
        let events = [
            finding(run, 10, Some("made-up-detector")),
            marker,
            finding(run, 11, None),
            finding(run, 12, Some("another-made-up")),
            finding(run, 13, Some("made-up-detector")),
        ];
        let rows = rows(&events, &project_of(run), &[]);
        let of: Vec<(EventId, &str)> = rows
            .iter()
            .map(|row| (row.event, row.detector.as_str()))
            .collect();
        assert_eq!(
            of,
            [
                (events[0].id, "made-up-detector"),
                (events[3].id, "another-made-up"),
                (events[4].id, "made-up-detector"),
            ],
            "a row for each finding of a detector, in the order of the log"
        );
        let first = &rows[0];
        assert_eq!(first.at, time());
        assert_eq!((first.run, first.project), (run, project()));
        assert_eq!(first.about, Topic::Time);
        assert_eq!(
            (first.numbers.len(), first.rests_on, &first.subject),
            (0, Count::ZERO, &None),
            "the first version of the kind holds no number and counted no event"
        );
        assert_eq!(
            first.agent,
            Some(id(10, AgentId::new)),
            "the agent it concerns"
        );
        assert_eq!(first.session, None, "the record names no session");
        assert_eq!(
            first.statement, "made-up-detector",
            "a detector this build does not know"
        );
        assert!(
            rows.iter()
                .all(|row| !row.shown || rated::on_by_default(row.detector.as_str()))
        );

        // Enough ratings in the home decide, on or off, whatever the build says.
        let mut ratings: Vec<Rating> = (1..LEAST_RATED)
            .map(|n| rating(n, "made-up-detector", Verdict::Right))
            .collect();
        assert!(
            !rows_of(&events, &ratings)[0].shown,
            "too few ratings: as the build says"
        );
        ratings.push(rating(LEAST_RATED, "made-up-detector", Verdict::Right));
        let rated = rows_of(&events, &ratings);
        assert!(
            rated[0].shown && rated[2].shown,
            "rated right enough: shown"
        );
        assert!(!rated[1].shown, "another detector is as the build says");
        ratings.extend(
            (LEAST_RATED + 1..=2 * LEAST_RATED)
                .map(|n| rating(n, "made-up-detector", Verdict::Wrong)),
        );
        assert!(
            !rows_of(&events, &ratings)[0].shown,
            "rated wrong too often: not shown"
        );

        // A run whose project is not known gives no row.
        assert!(super::rows(&events, &|_| None, &[]).is_empty());
    }

    /// The project of the runs of the tests.
    fn project() -> ProjectId {
        id(5, ProjectId::new)
    }

    /// The projects of the runs of a test: the one run given is of [`project`].
    fn project_of(run: RunId) -> impl Fn(RunId) -> Option<ProjectId> {
        move |asked| (asked == run).then(project)
    }

    fn rows_of(events: &[Event], ratings: &[Rating]) -> Vec<Row> {
        let run = events[0].run.expect("the findings of a test sit in a run");
        rows(events, &project_of(run), ratings)
    }

    /// A finding of the second version gives its row the record's numbers, count and subject as
    /// they are, the sentence of its detector, and its detector's name as the name of a rule; the
    /// envelope gives its event, its time and its run, and the caller's lookup the project of that
    /// run, for findings of two runs of two projects; and the list of the route is newest first, by
    /// the time and then by the id of the event.
    #[test]
    fn a_row_of_the_second_version_holds_the_record_as_it_is() {
        use crate::findings::{Found, Measure, Number as Said};
        let run = id(2, RunId::new);
        let other = id(6, RunId::new);
        let elsewhere = id(30, ProjectId::new);
        let node = id(1, NodeId::new);
        let point = |n: u8| (time(), Draw::given(time(), [n; 10]).uuid());
        let found = |agent: u8, events: u8| Found {
            agent: Some(id(agent, AgentId::new)),
            subject: ExternalId::from_reported("model-standard-1").ok(),
            numbers: vec![
                Said::new("retried", Measure::Count(4)),
                Said::new("sessions", Measure::Count(2)),
            ],
            events: (0..events).map(|n| point(40 + n)).collect(),
            rests_on: u64::from(events),
            ..Found::new(&crate::detectors::reliability::Retries, Vec::new(), [])
        };
        let at =
            |millis: i64| Timestamp::from_unix_millis(1_900_000_000_000 + millis).expect("a time");
        let given = |n: u8| Draw::given(time(), [n; 10]);
        let events: Vec<Event> = [
            (run, found(7, 3), 0, 20),
            (other, found(8, 2), 1_000, 22),
            (run, found(9, 1), 1_000, 24),
        ]
        .iter()
        .map(|(run, found, millis, n)| {
            write::finding(*run, found, at(*millis), node, (given(*n), given(n + 1)))
                .expect("a finding is written")
        })
        .collect();
        let projects = |asked: RunId| {
            if asked == run {
                Some(project())
            } else if asked == other {
                Some(elsewhere)
            } else {
                None
            }
        };
        let mut rows = rows(&events, &projects, &[]);
        assert_eq!(rows.len(), 3);
        let envelopes: Vec<(EventId, Timestamp, RunId, ProjectId)> = rows
            .iter()
            .map(|row| (row.event, row.at, row.run, row.project))
            .collect();
        assert_eq!(
            envelopes,
            [
                (events[0].id, at(0), run, project()),
                (events[1].id, at(1_000), other, elsewhere),
                (events[2].id, at(1_000), run, project()),
            ],
            "the envelope of each finding, and the project of its run"
        );
        let first = &rows[0];
        let Data::AnalysisFindingRecorded(record) = &events[0].data else {
            unreachable!("a finding")
        };
        assert_eq!(first.numbers, record.numbers, "the numbers of the record");
        assert_eq!(first.rests_on.get(), 3);
        assert_eq!(first.subject, record.subject);
        assert_eq!(first.agent, Some(id(7, AgentId::new)));
        assert_eq!(first.detector.as_str(), "retries");
        assert_eq!(first.about, Topic::Reliability);
        assert_eq!(
            first.statement,
            words::statement(&found(7, 3)),
            "the words of the record are the words of the finding"
        );
        newest_first(&mut rows);
        let order: Vec<EventId> = rows.iter().map(|row| row.event).collect();
        let mut later = [events[1].id, events[2].id];
        later.sort_unstable_by(|a, b| b.cmp(a));
        assert_eq!(
            order,
            [later[0], later[1], events[0].id],
            "newest first, then by the id of the event, descending"
        );
    }

    /// A finding of the second version of a detector that this build does not know, with numbers,
    /// reads as the name of its detector alone, as the route of the findings says
    /// (`FindingView::statement`) and as its mock answers.
    #[test]
    fn a_detector_this_build_does_not_know_reads_as_its_name_alone() {
        use crate::findings::{Found, Measure, Number as Said};
        let run = id(2, RunId::new);
        let node = id(1, NodeId::new);
        let found = Found {
            detector: "made-up-detector",
            numbers: vec![Said::new("retried", Measure::Count(4))],
            events: vec![(time(), Draw::given(time(), [40; 10]).uuid())],
            rests_on: 1,
            ..Found::new(&crate::detectors::reliability::Retries, Vec::new(), [])
        };
        let event = write::finding(
            run,
            &found,
            time(),
            node,
            (Draw::given(time(), [20; 10]), Draw::given(time(), [21; 10])),
        )
        .expect("a finding is written");
        let rows = rows(&[event], &project_of(run), &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].statement, "made-up-detector");
        assert_eq!(
            rows[0].numbers.len(),
            1,
            "the row holds the numbers of the record"
        );
    }

    /// A finding read back from its record borrows each name of a measure that this build gives,
    /// and owns a name that it does not, as one of a later build: reading keeps nothing, and a call
    /// that reads a finding of this build makes no name. Every name that a detector of this build
    /// gives on every log is borrowed so (`every_finding_on_every_log_is_recorded_and_read_back_as_its_row`).
    #[test]
    fn a_finding_read_back_borrows_the_names_of_this_build_and_owns_another() {
        use std::borrow::Cow;

        use crate::findings::{Found, MEASURES, Measure, Number as Said, measure_name};
        let run = id(2, RunId::new);
        let node = id(1, NodeId::new);
        let found = Found {
            numbers: vec![
                Said::new("retried", Measure::Count(4)),
                Said::new("sessions", Measure::Count(2)),
                Said {
                    name: Cow::Owned("measure_of_a_later_build".to_owned()),
                    value: Measure::Count(1),
                },
            ],
            events: vec![(time(), Draw::given(time(), [40; 10]).uuid())],
            rests_on: 1,
            ..Found::new(&crate::detectors::reliability::Retries, Vec::new(), [])
        };
        let event = write::finding(
            run,
            &found,
            time(),
            node,
            (Draw::given(time(), [20; 10]), Draw::given(time(), [21; 10])),
        )
        .expect("a finding is written");
        let back = write::recorded(&event).expect("a finding of a detector of this build");
        let kept: Vec<(&str, bool)> = back
            .numbers
            .iter()
            .map(|number| {
                (
                    number.name.as_ref(),
                    matches!(number.name, Cow::Borrowed(_)),
                )
            })
            .collect();
        assert_eq!(
            kept,
            [
                ("retried", true),
                ("sessions", true),
                ("measure_of_a_later_build", false)
            ],
            "the names of this build are borrowed, another is owned"
        );
        assert!(
            MEASURES.windows(2).all(|pair| pair[0] < pair[1]),
            "the names of this build are in order, each once"
        );
        assert!(matches!(measure_name("share"), Cow::Borrowed("share")));
        let rows = rows(&[event], &project_of(run), &[]);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].statement,
            "retries: retried 4, sessions 2, measure of a later build 1"
        );
    }
}
