//! What the export knows of the log, and when it sends a run.
//!
//! The export keeps projections of its own, made by the rules of the blocks that own them: the
//! tree (B09), time and cost (B10), and what it needs of the steps beyond them ([`steps`]). So the
//! numbers on a span are those that the cockpit shows. They are built from the whole log at the
//! start of the export, as the daemon builds its own, and follow the log from there with the
//! export's own reader, never under the lock of the daemon's hub.
//!
//! The tree takes no event in place of an earlier one of its id, so an event that comes again
//! builds the projections again from the whole log ([`take`]). What such a build touches is what
//! the log holds past the position that the export had read, the event that came again among it,
//! since a replacement takes the next position of the store: the runs that the export sent before
//! are compared again only where an event past that position names them.
//!
//! [`Arrivals`] marks, by the clock of the daemon, when an event of each run last came, which
//! the projections cannot do, since a projection reads no clock.
//!
//! [`Seen`] also keeps the runs that Hive opened around a session that the person started by
//! hand, and the sessions whose lineage a source reported: the first send of such a run waits for
//! that report, since the report may join the session to another and absorb the run
//! ([`Seen::awaits_lineage`]).
//!
//! [`steps`]: super::steps

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroUsize;

use hive_core::cost::PriceTable;
use hive_core::event::session::ReportOn;
use hive_core::event::{Data, ReadEvent};
use hive_core::id::{RunId, SessionId};
use hive_core::time::{Duration, Timestamp};
use hive_store::contract::projection::MOST_PASSES;
use hive_store::contract::{
    Entry, Position, Projection, ReadError, Reader, Reads, Scope, StoreError, Stored,
};
use hive_store::projections::cost::Cost;
use hive_store::projections::cost::day::Zone;
use hive_store::projections::time::Time;
use hive_store::projections::tree::Tree;

use super::spans::SpanId;
use super::steps::Steps;

/// How many entries one read of the export asks for.
pub const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("512 is not zero");

/// The projections of the export, as one projection, with what each event touched.
#[derive(Clone, Debug)]
pub struct Seen {
    /// The tree of runs, agents and sessions.
    pub tree: Tree,
    /// Where the time of each session went.
    pub time: Time,
    /// The requests of each session, with their tokens and their cost.
    pub cost: Cost,
    /// What the export needs of the steps beyond time and cost.
    pub steps: Steps,
    /// The runs and the sessions that the events taken since the last [`Seen::touched`] name.
    touched: Touched,
    /// Each run that Hive opened around a session that the person started by hand, with that
    /// session, by the start of the session: the id of the run is derived from the id of the
    /// session.
    around: BTreeMap<RunId, SessionId>,
    /// The sessions of which a source reported the lineage: a report on the start that states it,
    /// an empty one where the harness started the session afresh among them.
    lineage: BTreeSet<SessionId>,
    /// While the projections are built again because an event came again: the position that the
    /// export had read, at or before which an event touches nothing, since the export took it
    /// before.
    quiet: Option<Position>,
}

/// The runs and the sessions that events named.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Touched {
    /// The runs that an event names in its envelope.
    pub runs: BTreeSet<RunId>,
    /// The sessions that an event names in its envelope, whose run the tree gives once it holds
    /// the session's start.
    pub sessions: BTreeSet<SessionId>,
    /// Whether the projections were built again from the whole log with nothing read before,
    /// which touches every run.
    pub all: bool,
}

impl Touched {
    /// Takes in what another touched.
    pub fn extend(&mut self, other: Touched) {
        self.runs.extend(other.runs);
        self.sessions.extend(other.sessions);
        self.all |= other.all;
    }

    /// Marks what an event states of its envelope.
    fn mark(&mut self, event: &Stored) {
        if let Some(run) = event.stated.run {
            self.runs.insert(run);
        }
        if let Some(session) = event.stated.session {
            self.sessions.insert(session);
        }
    }
}

impl Seen {
    /// The projections before the first event.
    pub fn new(prices: PriceTable, zone: Zone) -> Self {
        Self {
            tree: Tree::default(),
            time: Time::default(),
            cost: Cost::new(prices, zone),
            steps: Steps::default(),
            touched: Touched::default(),
            around: BTreeMap::new(),
            lineage: BTreeSet::new(),
            quiet: None,
        }
    }

    /// Whether a run is one that Hive opened around a session that the person started by hand,
    /// whose lineage no source reported yet.
    pub fn awaits_lineage(&self, run: RunId) -> bool {
        self.around
            .get(&run)
            .is_some_and(|session| !self.lineage.contains(session))
    }

    /// Marks what an event says of the lineage of a session: the start of a session that names
    /// the run that Hive opened around it, and a report on a start that states the lineage.
    fn lineage_of(&mut self, event: &Stored) {
        let ReadEvent::Read(event) = &event.event else {
            return;
        };
        let (Some(run), Some(session)) = (event.run, event.session) else {
            return;
        };
        match &event.data {
            Data::SessionStarted(_) if RunId::derived(session) == run => {
                self.around.insert(run, session);
            }
            Data::SessionReported(report)
                if matches!(
                    report.on,
                    ReportOn::Started {
                        derived_from: Some(_),
                        ..
                    }
                ) =>
            {
                self.lineage.insert(session);
            }
            _ => {}
        }
    }

    /// What the events taken since the last call touched, which it forgets.
    pub fn touched(&mut self) -> Touched {
        core::mem::take(&mut self.touched)
    }

    /// The runs that `touched` reaches, as the tree stands now: a session gives the run that
    /// holds it, and an absorbed run the run that absorbed it. A run that the tree does not hold
    /// yet stands as itself. Where `touched` says that every run was touched, every run of the
    /// tree.
    pub fn runs_of(&self, touched: &Touched) -> BTreeSet<RunId> {
        let mut runs: BTreeSet<RunId> = touched.runs.iter().map(|run| self.shown(*run)).collect();
        runs.extend(
            touched
                .sessions
                .iter()
                .filter_map(|session| self.tree.run_and_agent(*session))
                .map(|(run, _)| self.shown(run)),
        );
        if touched.all {
            runs.extend(self.tree.runs().into_iter().map(|run| run.id));
        }
        runs
    }

    /// The run that the tree shows for a run: the run that absorbed it, or itself.
    fn shown(&self, run: RunId) -> RunId {
        self.tree.run(run).map_or(run, |record| record.id)
    }
}

impl Projection for Seen {
    fn name(&self) -> &'static str {
        "export"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let quiet = self
            .quiet
            .is_some_and(|quiet| event.position.after(&quiet) == Some(false));
        if !quiet {
            self.touched.mark(event);
        }
        self.lineage_of(event);
        if self.tree.reads().takes(event) {
            self.tree.apply(event);
        }
        if self.time.reads().takes(event) {
            self.time.apply(event);
        }
        if self.cost.reads().takes(event) {
            self.cost.apply(event);
        }
        if self.steps.reads().takes(event) {
            self.steps.apply(event);
        }
    }

    // The tree takes no event in place of an earlier one, so `replace` says `false` and the
    // projections are built again.

    fn reset(&mut self) {
        self.tree.reset();
        self.time.reset();
        self.cost.reset();
        self.steps.reset();
        self.around.clear();
        self.lineage.clear();
        self.touched = Touched {
            all: self.quiet.is_none(),
            ..Touched::default()
        };
    }
}

/// Reads the log past `after`, a page of at most `page` entries at a time, until it holds no
/// more, into `seen`. An event that comes again, which the tree takes only by building again, and
/// a position that the store no longer knows build the projections again from the whole log; with
/// no position they are built from the whole log as well. Gives the position after the last entry
/// read and the count of entries.
///
/// What it marks touched is what the log holds past `after`: a build from the whole log because an
/// event came again marks the events past `after` alone, and one with no position, or from a
/// position that the store no longer knows, marks every run ([`Touched::all`]).
pub fn take(
    seen: &mut Seen,
    reader: &dyn Reader,
    after: Option<&Position>,
    page: NonZeroUsize,
) -> Result<(Option<Position>, usize), StoreError> {
    let Some(after) = after else {
        return build(seen, reader, None, page, 0);
    };
    let mut at = *after;
    let mut count = 0;
    loop {
        let read = match reader.read(&Scope::All, Some(&at), page) {
            Ok(read) => read,
            Err(ReadError::Stale(_)) => return build(seen, reader, None, page, count),
            Err(ReadError::Store(error)) => return Err(error),
        };
        count += read.entries.len();
        for event in read.entries.iter().filter_map(Entry::event) {
            if event.again {
                return build(seen, reader, Some(*after), page, count);
            }
            seen.apply(event);
        }
        if let Some(until) = read.until {
            at = until;
        }
        if !read.more {
            return Ok((Some(at), count));
        }
    }
}

/// Builds the projections again from the whole log. Where the store changes between two pages so
/// that an event that the build took comes again, the build starts over, as
/// [`hive_store::contract::rebuild`] does, up to [`MOST_PASSES`] times. `quiet` is the position
/// at or before which an event touches nothing, and `count` the entries read before the build.
fn build(
    seen: &mut Seen,
    reader: &dyn Reader,
    quiet: Option<Position>,
    page: NonZeroUsize,
    mut count: usize,
) -> Result<(Option<Position>, usize), StoreError> {
    seen.quiet = quiet;
    let mut built = Err(StoreError::new(format!(
        "the store changed under each of {MOST_PASSES} passes of a build of the projections of the export"
    )));
    for _ in 0..MOST_PASSES {
        match build_once(seen, reader, page, &mut count) {
            Ok(Some(position)) => {
                built = Ok((position, count));
                break;
            }
            Ok(None) => {}
            Err(error) => {
                built = Err(error);
                break;
            }
        }
    }
    seen.quiet = None;
    if built.is_err() {
        seen.reset();
    }
    built
}

/// One pass of [`build`]: the position reached, or `None` where the store changed under the pass
/// and it starts again.
fn build_once(
    seen: &mut Seen,
    reader: &dyn Reader,
    page: NonZeroUsize,
    count: &mut usize,
) -> Result<Option<Option<Position>>, StoreError> {
    seen.reset();
    let mut taken = BTreeSet::new();
    let mut at: Option<Position> = None;
    loop {
        let read = match reader.read(&Scope::All, at.as_ref(), page) {
            Ok(read) => read,
            // A store that was made again between two pages: start the pass again.
            Err(ReadError::Stale(_)) => return Ok(None),
            Err(ReadError::Store(error)) => return Err(error),
        };
        *count += read.entries.len();
        for event in read.entries.iter().filter_map(Entry::event) {
            let id = event.event.id();
            if event.again && taken.contains(&id) {
                return Ok(None);
            }
            seen.apply(event);
            taken.insert(id);
        }
        at = read.until.or(at);
        if !read.more {
            return Ok(Some(at));
        }
    }
}

/// What the log holds past `after`, read from the store's envelopes alone: the runs and the
/// sessions that its events name. With no position, or a position that the store no longer
/// knows, every run ([`Touched::all`]).
pub fn touched_after(
    reader: &dyn Reader,
    after: Option<&Position>,
    page: NonZeroUsize,
) -> Result<Touched, StoreError> {
    let every = Touched {
        all: true,
        ..Touched::default()
    };
    let Some(after) = after else {
        return Ok(every);
    };
    let mut touched = Touched::default();
    let mut at = *after;
    loop {
        let read = match reader.read(&Scope::All, Some(&at), page) {
            Ok(read) => read,
            Err(ReadError::Stale(_)) => return Ok(every),
            Err(ReadError::Store(error)) => return Err(error),
        };
        for event in read.entries.iter().filter_map(Entry::event) {
            touched.mark(event);
        }
        if let Some(until) = read.until {
            at = until;
        }
        if !read.more {
            return Ok(touched);
        }
    }
}

/// When the events of each run came, and what of each was sent.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Arrivals {
    runs: BTreeMap<RunId, Watched>,
}

/// What the export holds of one run that it watches.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Watched {
    /// When the export began to watch the run, by the clock of the daemon.
    pub first: Timestamp,
    /// When an event of the run last came, by the clock of the daemon.
    pub last: Timestamp,
    /// When the first event came that its spans as last built do not hold, by the same clock:
    /// `None` where none did, so nothing of the run waits to be sent.
    pub waiting: Option<Timestamp>,
    /// When its spans were last built, if they were.
    pub built: Option<Timestamp>,
    /// The digest of each span as the collector took it.
    pub sent: BTreeMap<SpanId, u64>,
    /// A time before which the run is not due, where its first send waits for a fact
    /// ([`Arrivals::hold`]).
    pub hold: Option<Timestamp>,
}

/// How long an ended run whose spans were all sent is watched before the export forgets what it
/// sent of it: an hour. An event of it that comes later sends its spans whole again.
pub const FORGET_AFTER_MS: u64 = 60 * 60 * 1000;

/// A time and a wait, where the sum stands on the clock of Hive; the last time of the clock
/// otherwise.
pub fn later(at: Timestamp, wait: Duration) -> Timestamp {
    at.checked_add(wait).unwrap_or(Timestamp::MAX)
}

impl Arrivals {
    /// Marks that an event of each run came at `now`.
    pub fn came(&mut self, runs: &BTreeSet<RunId>, now: Timestamp) {
        for run in runs {
            let watched = self.runs.entry(*run).or_insert(Watched {
                first: now,
                last: now,
                waiting: None,
                built: None,
                sent: BTreeMap::new(),
                hold: None,
            });
            watched.last = watched.last.max(now);
            watched.waiting.get_or_insert(now);
        }
    }

    /// The runs whose spans are due at `now`, in the order of their ids: an event came that their
    /// spans as last built do not hold, and no event came for `settle`, or `interval` passed since
    /// the first such event while events keep coming.
    pub fn due(&self, now: Timestamp, settle: Duration, interval: Duration) -> Vec<RunId> {
        self.runs
            .iter()
            .filter(|(_, watched)| watched.due(settle, interval).is_some_and(|due| due <= now))
            .map(|(run, _)| *run)
            .collect()
    }

    /// The earliest time at which a run comes due, if any will without another event.
    pub fn next(&self, settle: Duration, interval: Duration) -> Option<Timestamp> {
        self.runs
            .values()
            .filter_map(|watched| watched.due(settle, interval))
            .min()
    }

    /// What was sent of a run, to compare the spans built now with.
    pub fn watched(&mut self, run: RunId) -> Option<&mut Watched> {
        self.runs.get_mut(&run)
    }

    /// The runs that an event touched and whose spans were not all sent since.
    pub fn waiting(&self) -> BTreeSet<RunId> {
        self.runs
            .iter()
            .filter(|(_, watched)| watched.waiting.is_some())
            .map(|(run, _)| *run)
            .collect()
    }

    /// Sets the time before which each run is not due, as `hold` gives it for the run: `None` where
    /// nothing holds it.
    pub fn hold(&mut self, hold: impl Fn(RunId, &Watched) -> Option<Timestamp>) {
        for (run, watched) in &mut self.runs {
            watched.hold = hold(*run, watched);
        }
    }

    /// Takes each time at which the export began to watch a run, or at which an event of it came,
    /// as `now` where it stands later, as after a clock that went back: so a run comes due within
    /// its settle or its interval of now at most.
    pub fn rewind(&mut self, now: Timestamp) {
        for watched in self.runs.values_mut() {
            watched.first = watched.first.min(now);
            watched.last = watched.last.min(now);
            if let Some(waiting) = &mut watched.waiting {
                *waiting = (*waiting).min(now);
            }
        }
    }

    /// Forgets the ended runs that were sent whole and had no event for [`FORGET_AFTER_MS`]:
    /// `ended` says which runs ended.
    pub fn forget(&mut self, now: Timestamp, ended: impl Fn(RunId) -> bool) {
        let hour = Duration::from_millis(FORGET_AFTER_MS).unwrap_or(Duration::ZERO);
        self.runs.retain(|run, watched| {
            watched.waiting.is_some() || later(watched.last, hour) > now || !ended(*run)
        });
    }
}

impl Watched {
    /// When the run comes due without another event, where something of it waits, and not
    /// before what holds it.
    fn due(&self, settle: Duration, interval: Duration) -> Option<Timestamp> {
        let first = self.waiting?;
        let due = later(self.last, settle).min(later(first, interval));
        Some(self.hold.map_or(due, |hold| due.max(hold)))
    }

    /// Marks that the spans of the run were built at `now`, and that the collector took, dropped
    /// or never needed those of `sent`, by their digests.
    pub fn built(&mut self, now: Timestamp, sent: impl IntoIterator<Item = (SpanId, u64)>) {
        self.built = Some(now);
        self.waiting = None;
        self.sent.extend(sent);
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_store::contract::{MemoryStore, Store, StoreId, Writer};

    use super::*;

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_unix_millis(millis).expect("a time of the clock")
    }

    fn seconds(n: u64) -> Duration {
        Duration::from_millis(n * 1000).expect("a duration")
    }

    fn run(n: u8) -> RunId {
        RunId::new(at(i64::from(n)), [n; 10])
    }

    fn runs(ns: &[u8]) -> BTreeSet<RunId> {
        ns.iter().map(|n| run(*n)).collect()
    }

    /// A run is due once it was quiet for the settle, or at the interval after its first event
    /// while it stays busy, and not before.
    #[test]
    fn a_run_comes_due_after_the_settle_or_at_the_interval() {
        let (settle, interval) = (seconds(30), seconds(60));
        let mut arrivals = Arrivals::default();
        arrivals.came(&runs(&[1]), at(0));
        assert!(arrivals.due(at(29_999), settle, interval).is_empty());
        assert_eq!(arrivals.due(at(30_000), settle, interval), vec![run(1)]);
        assert_eq!(arrivals.next(settle, interval), Some(at(30_000)));
        // Busy: an event every twenty seconds keeps the settle away, and the interval comes.
        for t in [20_000, 40_000] {
            arrivals.came(&runs(&[1]), at(t));
        }
        assert!(arrivals.due(at(59_999), settle, interval).is_empty());
        assert_eq!(arrivals.next(settle, interval), Some(at(60_000)));
        assert_eq!(arrivals.due(at(60_000), settle, interval), vec![run(1)]);
        arrivals
            .watched(run(1))
            .expect("a watched run")
            .built(at(60_000), []);
        assert_eq!(arrivals.next(settle, interval), None);
        assert!(arrivals.due(at(1_000_000), settle, interval).is_empty());
        assert!(arrivals.waiting().is_empty());
    }

    /// An ended run whose spans were all sent is forgotten an hour after its last event, and a
    /// run that waits, or that has not ended, is not.
    #[test]
    fn an_ended_quiet_run_is_forgotten_after_an_hour() {
        let mut arrivals = Arrivals::default();
        arrivals.came(&runs(&[1, 2, 3]), at(0));
        for n in [1, 2] {
            arrivals
                .watched(run(n))
                .expect("a watched run")
                .built(at(30_000), [(SpanId([n; 8]), 7)]);
        }
        let hour = i64::try_from(FORGET_AFTER_MS).expect("an hour");
        let ended = |r: RunId| r != run(2);
        arrivals.forget(at(hour - 1), ended);
        assert!(arrivals.watched(run(1)).is_some(), "not an hour yet");
        arrivals.forget(at(hour), ended);
        assert!(arrivals.watched(run(1)).is_none(), "ended, sent and quiet");
        assert!(arrivals.watched(run(2)).is_some(), "not ended");
        assert!(arrivals.watched(run(3)).is_some(), "it waits");
    }

    fn store() -> MemoryStore {
        let clock = SimulatedClock::new(Timestamp::MIN);
        MemoryStore::new(StoreId::new(
            draw(&clock, &SeededEntropy::new(21)).expect("a seeded source never fails"),
        ))
    }

    /// The text of the start of a run `n` at a time, from a source.
    fn started(n: u8, millis: u32, source: &str) -> String {
        format!(
            r#"{{"id":"019af81b-6c00-7707-8707-0707070707{n:02x}","at":"2026-12-07T10:00:{s:02}.{ms:03}Z","node":"019af81b-6c00-7707-8707-070707070700","source":"{source}","run":"019af81b-6c00-7707-8707-0707070707{n:02x}","agent":null,"session":null,"turn":null,"actor":{{"kind":"person","person":"019af81b-6c00-7707-8707-0707070707ff"}},"kind":"run.started","version":1,"data":{{"project":"019af81b-6c00-7707-8707-0707070707fe","name":"run-{n}","trigger":"person","parent":null,"step":null,"loop":null,"shape":null,"ticket":null,"owner":"019af81b-6c00-7707-8707-0707070707ff"}}}}"#,
            s = millis / 1000,
            ms = millis % 1000,
        )
    }

    fn run_of(n: u8) -> RunId {
        format!("019af81b-6c00-7707-8707-0707070707{n:02x}")
            .parse()
            .expect("a run id")
    }

    /// A take reads past the position that it is given and touches the runs that what it read
    /// names; a take from no position touches every run; and an event that comes again builds
    /// the projections again and touches what the log holds past the position alone.
    #[test]
    fn a_take_touches_what_the_log_holds_past_its_position() {
        let mut store = store();
        let reader = store.reader();
        store
            .append(vec![started(1, 0, "hook"), started(2, 0, "hook")])
            .expect("the store in memory appends");
        let mut seen = Seen::new(
            hive_testkit::runner::bench::prices(Timestamp::MIN),
            Zone::utc(),
        );
        let (first, count) =
            take(&mut seen, &reader, None, NonZeroUsize::MIN).expect("the store reads");
        assert_eq!(count, 2);
        let touched = seen.touched();
        assert!(touched.all, "a take from no position touches every run");
        assert_eq!(seen.runs_of(&touched), [run_of(1), run_of(2)].into());
        assert_eq!(seen.tree.runs().len(), 2);

        store
            .append(vec![started(3, 0, "hook")])
            .expect("the store in memory appends");
        let (second, count) =
            take(&mut seen, &reader, first.as_ref(), NonZeroUsize::MIN).expect("the store reads");
        assert_eq!(count, 1);
        let touched = seen.touched();
        assert!(!touched.all);
        assert_eq!(seen.runs_of(&touched), [run_of(3)].into());

        // The start of run 1 comes again from a source that comes first: it replaces the one held,
        // the tree is built again, and run 1 alone is touched.
        store
            .append(vec![started(1, 0, "hive")])
            .expect("the store in memory appends");
        let (third, _) =
            take(&mut seen, &reader, second.as_ref(), NonZeroUsize::MIN).expect("the store reads");
        let touched = seen.touched();
        assert!(!touched.all, "a build for an event that came again");
        assert_eq!(seen.runs_of(&touched), [run_of(1)].into());
        assert_eq!(seen.tree.runs().len(), 3, "the whole log is built again");
        assert_ne!(third, second);

        let after = touched_after(&reader, first.as_ref(), PAGE).expect("the store reads");
        assert_eq!(seen.runs_of(&after), [run_of(1), run_of(3)].into());
        assert!(
            touched_after(&reader, None, PAGE)
                .expect("the store reads")
                .all
        );
    }
}
