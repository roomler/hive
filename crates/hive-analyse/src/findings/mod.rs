//! Findings: what a detector found, how it reads in words, how it is recorded, and how the
//! recorded ones are kept for trends.
//!
//! A [`Found`] is a detector's finding before it is an event: the detector, what it is about, the
//! agent it concerns, the numbers it rests on, the first of them the one it states, and the events
//! it rests on. [`write`](mod@write) makes it the event `analysis.finding_recorded` of the
//! second version of the kind in the run, with the detector as the actor, and [`Found::check`]
//! holds it to the rules that the core holds that event to, so that a finding that breaks one is
//! left out by the pass before it is written.

pub mod analysed;
pub mod kept;
pub mod pass;
pub mod rated;
pub mod view;
pub mod words;
pub mod write;

use std::borrow::Cow;

use hive_core::account::Share;
use hive_core::cost::{Count, Money};
use hive_core::finding::{self as record, FailureClass, Finding, MeasureName, StepRef, Topic};
use hive_core::id::{AgentId, ExternalId, SessionId};
use hive_core::name::RuleName;
use hive_core::spine::AgentRole;
use hive_core::time::Duration;

use crate::detectors::Detector;
use crate::detectors::index::Point;

/// The most events that a finding names, the core's bound ([`Finding::EVENTS_MOST`]). It
/// counts the rest in [`Found::rests_on`].
pub const EVIDENCE_MOST: usize = Finding::EVENTS_MOST;

/// The most numbers that a finding holds, the core's bound ([`Finding::NUMBERS_MOST`]).
pub const NUMBERS_MOST: usize = Finding::NUMBERS_MOST;

/// A measure, with its unit.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Measure {
    /// Money, in micro-dollars.
    Money(Money),
    /// A span of time.
    Duration(Duration),
    /// Tokens.
    Tokens(u64),
    /// A count of things.
    Count(u64),
    /// A share, in parts per million.
    Share(u32),
}

impl Measure {
    /// The measure as the record of a finding holds it (`hive_core::finding::Measure`), or
    /// `None` where the record cannot: a count or tokens past the most that a count holds
    /// exactly, or a share past the whole.
    pub fn recorded(self) -> Option<record::Measure> {
        Some(match self {
            Self::Money(money) => record::Measure::Money { money },
            Self::Duration(duration) => record::Measure::Duration { duration },
            Self::Tokens(tokens) => record::Measure::Tokens {
                tokens: Count::new(tokens).ok()?,
            },
            Self::Count(count) => record::Measure::Count {
                count: Count::new(count).ok()?,
            },
            Self::Share(share) => record::Measure::Share {
                share: Share::per_million(share).ok()?,
            },
        })
    }

    /// The measure of the record of a finding.
    pub fn of(recorded: record::Measure) -> Self {
        match recorded {
            record::Measure::Money { money } => Self::Money(money),
            record::Measure::Duration { duration } => Self::Duration(duration),
            record::Measure::Tokens { tokens } => Self::Tokens(tokens.get()),
            record::Measure::Count { count } => Self::Count(count.get()),
            record::Measure::Share { share } => Self::Share(share.parts()),
        }
    }
}

/// The names of the measures that the detectors of this build give, in order. A finding read back
/// from its record borrows its names from here ([`measure_name`]), so a reader keeps no name for
/// longer than the finding, and a name of this build costs nothing to read.
pub const MEASURES: &[&str] = &[
    "account",
    "blocked",
    "cache",
    "cache_read_share",
    "calls",
    "cold_starts",
    "compaction",
    "compactions",
    "context",
    "cost",
    "cost_per_session",
    "failed",
    "failure_share",
    "failures",
    "given",
    "idle",
    "left_out",
    "longest",
    "longest_pause",
    "loss",
    "lost",
    "measured",
    "median_opening",
    "norm_median",
    "norm_ninth_decile",
    "norm_runs",
    "overlap",
    "pause",
    "peak_context",
    "place",
    "polls",
    "predicted",
    "requests",
    "resent",
    "resent_share",
    "retried",
    "rewritten",
    "rotations",
    "saving",
    "sessions",
    "share",
    "span",
    "stretches",
    "tasks",
    "tier",
    "unknown",
    "unpriced",
    "unused",
];

/// The name of a measure as a finding holds it: borrowed where it is a name of this build
/// ([`MEASURES`]), and owned where it is not, as a name of a later build is. Nothing is leaked.
pub fn measure_name(name: &str) -> Cow<'static, str> {
    match MEASURES.binary_search(&name) {
        Ok(at) => Cow::Borrowed(MEASURES[at]),
        Err(_) => Cow::Owned(name.to_owned()),
    }
}

/// One number a finding rests on: the name of the measure, which a detector gives once in a
/// finding, and its value.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Number {
    /// The name of the measure, a name of `hive-core`'s rules: `share`, `cache_read_share`. A
    /// detector of this build gives a name of its own, borrowed ([`Number::new`]); a finding read
    /// back from its record borrows a name of this build and owns any other ([`measure_name`]).
    pub name: Cow<'static, str>,
    /// Its value.
    pub value: Measure,
}

impl Number {
    /// A number of a detector of this build, by a name of its own.
    pub const fn new(name: &'static str, value: Measure) -> Self {
        Self {
            name: Cow::Borrowed(name),
            value,
        }
    }

    /// The number as the record of a finding holds it (`hive_core::finding::Number`), or `None`
    /// where the record cannot: a name that is no name of a measure, or a value past what its
    /// unit holds ([`Measure::recorded`]).
    pub fn recorded(&self) -> Option<record::Number> {
        Some(record::Number {
            name: self.name.parse::<MeasureName>().ok()?,
            value: self.value.recorded()?,
        })
    }
}

/// What a detector found in one run.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The detector, by its name.
    pub detector: &'static str,
    /// What it is about.
    pub about: Topic,
    /// The class of a failure, for a finding that reads one.
    pub class: Option<FailureClass>,
    /// The step of a workflow it is about.
    pub step: Option<StepRef>,
    /// The role it is about.
    pub role: Option<AgentRole>,
    /// The agent it concerns.
    pub agent: Option<AgentId>,
    /// The session it concerns. Neither the record nor the words name it: it orders the findings
    /// of a pass ([`Found::key`]), and a finding read back from its record has none. The words
    /// name the subject ([`words::plain`]), and `hive detect` the agent beside the id of the event.
    ///
    /// [`words::plain`]: crate::findings::words::plain
    pub session: Option<SessionId>,
    /// What it is about by the name a harness gave it: a tool, the spelling of a model.
    pub subject: Option<ExternalId>,
    /// The numbers it rests on, the first the one it states, each name once.
    pub numbers: Vec<Number>,
    /// The events it rests on, by their points, ascending and each once, at most
    /// [`EVIDENCE_MOST`] of them: the ones it names first.
    pub events: Vec<Point>,
    /// How many events it rests on in all, at least as many as it names.
    pub rests_on: u64,
}

/// Why a finding is not one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotFound {
    /// Its detector's name is no name of a rule, which the actor of its record is.
    Detector,
    /// It rests on no number.
    NoNumber,
    /// It names no event.
    NoEvent,
    /// It names a measure twice.
    NameTwice,
    /// It holds more than [`NUMBERS_MOST`] numbers, or a number that the record of a finding
    /// cannot hold ([`Number::recorded`]).
    Numbers,
    /// Its events are not ascending and each once, by their points and by their ids, or more
    /// than [`EVIDENCE_MOST`].
    Events,
    /// It does not name exactly the lesser of [`Found::rests_on`] and [`EVIDENCE_MOST`] events:
    /// every event it rests on up to that bound, never fewer and never more.
    RestsOn,
}

impl Found {
    /// A finding of a detector about its run as a whole: its name and its topic, the numbers, and
    /// the events of the points given, as [`evidence`] makes them. A detector names the rest
    /// with the syntax of a struct update: `Found { agent: Some(agent), ..Found::new(..) }`.
    pub fn new(
        detector: &dyn Detector,
        numbers: Vec<Number>,
        points: impl IntoIterator<Item = Point>,
    ) -> Self {
        let (events, rests_on) = evidence(points);
        Self {
            detector: detector.name(),
            about: detector.about(),
            class: None,
            step: None,
            role: None,
            agent: None,
            session: None,
            subject: None,
            numbers,
            events,
            rests_on,
        }
    }

    /// Checks the rules of a finding of a detector, which are those of the record of a finding
    /// of the second version (`hive_core::finding::Finding::evidence`) and more: the name of its
    /// detector a name of a rule; a number and an event at least; each measure once; no more than [`NUMBERS_MOST`] numbers, each one that
    /// the record holds; the events ascending and each once, by their points and by their ids, no
    /// more than [`EVIDENCE_MOST`]; and exactly the lesser of [`Found::rests_on`] and
    /// [`EVIDENCE_MOST`] of them. A finding that keeps them is written as its record, its ids
    /// sorted ascending ([`write::finding`]), and the core takes that record.
    pub fn check(&self) -> Result<(), NotFound> {
        if self.detector.parse::<RuleName>().is_err() {
            return Err(NotFound::Detector);
        }
        if self.numbers.is_empty() {
            return Err(NotFound::NoNumber);
        }
        if self.events.is_empty() {
            return Err(NotFound::NoEvent);
        }
        let mut names: Vec<&str> = self
            .numbers
            .iter()
            .map(|number| number.name.as_ref())
            .collect();
        names.sort_unstable();
        if names.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(NotFound::NameTwice);
        }
        if self.numbers.len() > NUMBERS_MOST
            || self
                .numbers
                .iter()
                .any(|number| number.recorded().is_none())
        {
            return Err(NotFound::Numbers);
        }
        let ascending = self.events.windows(2).all(|pair| pair[0] < pair[1]);
        let mut ids: Vec<_> = self.events.iter().map(|point| point.1).collect();
        ids.sort_unstable();
        let ids_once = ids.windows(2).all(|pair| pair[0] < pair[1]);
        if !ascending || !ids_once || self.events.len() > EVIDENCE_MOST {
            return Err(NotFound::Events);
        }
        let counted = usize::try_from(self.rests_on).unwrap_or(usize::MAX);
        if self.events.len() != counted.min(EVIDENCE_MOST) {
            return Err(NotFound::RestsOn);
        }
        Ok(())
    }

    /// The number of a measure, by its name.
    pub fn number(&self, name: &str) -> Option<Measure> {
        self.numbers
            .iter()
            .find(|number| number.name == name)
            .map(|number| number.value)
    }

    /// The order in which findings are listed and recorded: by detector, then agent, then
    /// session, then the first event. Two passes over one log list the same findings in the same
    /// order.
    pub fn key(
        &self,
    ) -> (
        &'static str,
        Option<AgentId>,
        Option<SessionId>,
        Option<Point>,
    ) {
        (
            self.detector,
            self.agent,
            self.session,
            self.events.first().copied(),
        )
    }
}

/// The evidence of a finding from the points of its events: ascending, each event once by its id
/// at the first point given for it, the first [`EVIDENCE_MOST`] named and every one counted.
pub fn evidence(points: impl IntoIterator<Item = Point>) -> (Vec<Point>, u64) {
    let mut points: Vec<Point> = points.into_iter().collect();
    points.sort_unstable();
    let mut ids = std::collections::BTreeSet::new();
    points.retain(|point| ids.insert(point.1));
    let all = points.len() as u64;
    points.truncate(EVIDENCE_MOST);
    (points, all)
}
