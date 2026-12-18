//! The events of one run that the detectors cite, or read beyond what the projections keep.
//!
//! The projections keep the ids of the requests, the calls and their ends, by their points. The
//! index keeps the rest that a detector names as its evidence: the ends of turns, the needs-you
//! items, the starts and ends of sessions, the reports of what a session was given, the retries
//! and failures of requests, the updates of tasks and the skills loaded. It keeps each event that
//! this build reads, of the kinds of [`KINDS`], once, under the text that the store holds for its
//! id. An event that this build does not read is counted and kept out.
//!
//! The events of a run are those that name it and those that name a run the tree absorbed into
//! it ([`runs_of`]): a session that the person resumed by hand names the run that Hive opened
//! around it, and the tree counts it in the run that it continues, so the index does too.
//!
//! The index is a function of the set of texts it is given, never of their order: where two texts
//! of one id come, the one that a store holds stands ([`held_first`]), and where that text states
//! a run that is not of the run, the id is not of the run. So two reads of one store, and two
//! stores given the same events in any order, give the same index.

use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::{Event, ReadEvent};
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::projection::MOST_PASSES;
use hive_store::contract::{
    Candidate, Entry, Position, ReadError, Reader, Scope, StoreError, Stored, held_first,
};
use hive_store::projections::tree::Tree;
use uuid::Uuid;

/// Where an event stands: its time, and then its id, as the projections order it.
pub type Point = (Timestamp, Uuid);

/// The kinds that the index keeps.
pub const KINDS: &[&str] = &[
    "agent.started",
    "agent.finished",
    "session.started",
    "session.given",
    "session.ended",
    "session.resumed",
    "turn.started",
    "turn.ended",
    "needs_you.raised",
    "needs_you.answered",
    "needs_you.expired",
    "model_request.failed",
    "model_request.retried",
    "task.updated",
    "skill.loaded",
    "run.ended",
];

/// How many events one read of [`Index::read`] asks for.
const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("512 is not zero");

/// One event of the run, as the index keeps it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Seen {
    /// Where it stands.
    pub point: Point,
    /// The session of its envelope.
    pub session: Option<SessionId>,
    /// The agent of its envelope.
    pub agent: Option<AgentId>,
    /// The event, as this build reads it.
    pub event: Event,
}

/// The events of one run that the detectors cite.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Index {
    /// The run.
    run: Option<RunId>,
    /// Each event, by its kind, then by its point.
    by_kind: BTreeMap<&'static str, BTreeMap<Point, Seen>>,
    /// The events of the run that this build does not read.
    unread: u64,
    /// The latest time that an event of the run states, read or not, of any kind.
    last: Option<Timestamp>,
}

/// The runs whose events are of a run: the run, and every run that the tree absorbed into it
/// (`Tree::runs_absorbed_into`), whose events still name the run that they were absorbed from.
pub fn runs_of(tree: &Tree, run: RunId) -> BTreeSet<RunId> {
    let mut runs = tree.runs_absorbed_into(run);
    runs.insert(run);
    runs
}

impl Index {
    /// The index of a run from the events that a store holds of it, in any order: each id once,
    /// the stored text of an id standing.
    ///
    /// Of two texts of one id, the one that comes first by the rule of the store ([`held_first`])
    /// stands, as a store holds it. An id whose standing text states a run that is not of the run
    /// ([`runs_of`]) is left out, so events of other runs may be given.
    pub fn of<'s>(tree: &Tree, run: RunId, events: impl IntoIterator<Item = &'s Stored>) -> Self {
        let mut held: BTreeMap<Uuid, &Stored> = BTreeMap::new();
        for stored in events {
            held.entry(stored.event.id())
                .and_modify(|standing| {
                    if held_first(Candidate::of(stored), Candidate::of(standing)).is_lt() {
                        *standing = stored;
                    }
                })
                .or_insert(stored);
        }
        let runs = runs_of(tree, run);
        let mut index = Self {
            run: Some(run),
            ..Self::default()
        };
        for stored in held.into_values() {
            index.take(&runs, stored);
        }
        index
    }

    /// The index of a run, read from a store through `Scope::Run` of each run of it
    /// ([`runs_of`]).
    ///
    /// It reads each scope page by page, as a follower of the scope does: an event takes the place
    /// of what it holds of its id, and the notice that an id left the scope drops it. It holds the
    /// stored event of an id only where the index keeps it, and of every other id only what the
    /// index counts of it (`Reading`), so what it holds while it reads is the events that it keeps
    /// and one small entry for each other event of the run. A read whose position the store no
    /// longer knows starts again from the beginning, and a store that changes under each of
    /// `MOST_PASSES` reads gives an error.
    pub fn read(tree: &Tree, run: RunId, reader: &dyn Reader) -> Result<Self, StoreError> {
        let runs = runs_of(tree, run);
        let reading = Reading::read(&runs, reader)?;
        let mut index = Self {
            run: Some(run),
            ..Self::default()
        };
        for stored in reading.kept.values() {
            index.take(&runs, stored);
        }
        for rest in reading.rest.values() {
            if rest.run.is_some_and(|of| runs.contains(&of)) {
                index.counts(rest.at, rest.unread);
            }
        }
        Ok(index)
    }

    /// Takes the text of an id that stands: kept where it is of the run, this build reads it and
    /// its kind is one of [`KINDS`], and counted where it is of the run.
    fn take(&mut self, runs: &BTreeSet<RunId>, stored: &Stored) {
        if !stored.stated.run.is_some_and(|of| runs.contains(&of)) {
            return;
        }
        let unread = matches!(stored.event, ReadEvent::Unread(_));
        self.counts(stored.stated.at, unread);
        if let (ReadEvent::Read(event), Some(kind)) = (&stored.event, kind_of(stored)) {
            let point = (event.at, stored.event.id());
            let seen = Seen {
                point,
                session: event.session,
                agent: event.agent,
                event: event.as_ref().clone(),
            };
            self.by_kind.entry(kind).or_default().insert(point, seen);
        }
    }

    /// Counts an event of the run: its time toward the last, and whether this build reads it.
    fn counts(&mut self, at: Option<Timestamp>, unread: bool) {
        if let Some(at) = at {
            self.last = Some(self.last.map_or(at, |last| last.max(at)));
        }
        if unread {
            self.unread += 1;
        }
    }

    /// The run.
    pub fn run(&self) -> Option<RunId> {
        self.run
    }

    /// The events of one kind, in the order of their points.
    pub fn of_kind(&self, kind: &str) -> impl Iterator<Item = &Seen> {
        self.by_kind
            .get(kind)
            .into_iter()
            .flat_map(|events| events.values())
    }

    /// The events of one kind in one session, in the order of their points.
    pub fn in_session(&self, kind: &str, session: SessionId) -> impl Iterator<Item = &Seen> {
        self.of_kind(kind)
            .filter(move |seen| seen.session == Some(session))
    }

    /// The event of a kind in a session at a time, the first of them by its id.
    pub fn at(&self, kind: &str, session: SessionId, at: Timestamp) -> Option<&Seen> {
        self.in_session(kind, session)
            .find(|seen| seen.point.0 == at)
    }

    /// The events of the run that this build does not read.
    pub fn unread(&self) -> u64 {
        self.unread
    }

    /// The latest time that an event of the run states, of any kind, read or not: the time of its
    /// last event. `None` for an index of no event.
    pub fn last(&self) -> Option<Timestamp> {
        self.last
    }
}

/// Whether a stored event is one that the index keeps: one that this build reads, of a kind of
/// [`KINDS`].
pub fn kept(stored: &Stored) -> Option<&Event> {
    match &stored.event {
        ReadEvent::Read(event) if kind_of(stored).is_some() => Some(event),
        _ => None,
    }
}

/// The kind of [`KINDS`] that a stored event states, where it states one.
fn kind_of(stored: &Stored) -> Option<&'static str> {
    let kind = stored.stated.kind.as_ref()?;
    KINDS.iter().copied().find(|named| *named == kind.as_str())
}

/// What a read of the scopes of a run holds of each id while it reads: the stored event of an id
/// that the index keeps ([`kept`]), and of every other id only what the index counts of it, so
/// that a later text of the id, or the notice that it left the scope, takes its place.
#[derive(Default)]
struct Reading {
    /// The events that the index keeps, by id.
    kept: BTreeMap<Uuid, Stored>,
    /// Every other id, with what the index counts of it.
    rest: BTreeMap<Uuid, Rest>,
}

/// What the index counts of an event that it does not keep.
struct Rest {
    /// The run that its text states.
    run: Option<RunId>,
    /// The time that its text states.
    at: Option<Timestamp>,
    /// Whether this build does not read it.
    unread: bool,
}

impl Reading {
    /// Reads the scope of each run, page by page, from the beginning; again from the beginning
    /// where the store no longer knows a position, `MOST_PASSES` times at most.
    fn read(runs: &BTreeSet<RunId>, reader: &dyn Reader) -> Result<Self, StoreError> {
        'pass: for _ in 0..MOST_PASSES {
            let mut reading = Self::default();
            for run in runs {
                let mut after: Option<Position> = None;
                loop {
                    let page = match reader.read(&Scope::Run(*run), after.as_ref(), PAGE) {
                        Ok(page) => page,
                        Err(ReadError::Stale(_)) => continue 'pass,
                        Err(ReadError::Store(error)) => return Err(error),
                    };
                    for entry in page.entries {
                        reading.take(entry);
                    }
                    after = page.until.or(after);
                    if !page.more {
                        break;
                    }
                }
            }
            return Ok(reading);
        }
        let runs: Vec<String> = runs.iter().map(ToString::to_string).collect();
        Err(StoreError::new(format!(
            "the store changed under each of {MOST_PASSES} reads of the runs {}",
            runs.join(", ")
        )))
    }

    /// Takes one entry of a scope in place of what it holds of its id.
    fn take(&mut self, entry: Entry) {
        match entry {
            Entry::Event(stored) => {
                let id = stored.event.id();
                if kept(&stored).is_some() {
                    self.rest.remove(&id);
                    self.kept.insert(id, *stored);
                } else {
                    self.kept.remove(&id);
                    let rest = Rest {
                        run: stored.stated.run,
                        at: stored.stated.at,
                        unread: matches!(stored.event, ReadEvent::Unread(_)),
                    };
                    self.rest.insert(id, rest);
                }
            }
            Entry::Left { id, .. } => {
                self.kept.remove(&id);
                self.rest.remove(&id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::id::ProjectId;
    use hive_core::name::RunName;
    use hive_store::contract::{
        Counts, Difference, MemoryReader, MemoryStore, Page, Store as _, StoreId, Writer as _,
    };
    use hive_testkit::golden::samples::Sample;

    use super::*;

    /// A store in memory that holds the texts, appended in their order.
    fn store_of(texts: &[String]) -> MemoryStore {
        let at = Timestamp::from_unix_millis(0).expect("a time");
        let mut store = MemoryStore::new(StoreId::new(Draw::given(at, [3; 10])));
        store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        store
    }

    /// Every event that a store holds, in the order of its positions.
    fn every(store: &MemoryStore) -> Vec<Stored> {
        let page = store
            .reader()
            .read(&Scope::All, None, NonZeroUsize::MAX)
            .expect("the store in memory reads");
        page.entries
            .into_iter()
            .filter_map(|entry| entry.event().cloned())
            .collect()
    }

    /// The one event that a text is, as a store holds it.
    fn one(text: &str) -> Stored {
        let mut stored = every(&store_of(&[text.to_owned()]));
        assert_eq!(stored.len(), 1, "the text is one event: {text}");
        stored.remove(0)
    }

    /// The texts of the sample `cache`, and its run.
    fn cache() -> (Vec<String>, RunId) {
        let texts = Sample::Cache.read().expect("the sample cache reads").texts;
        let run = every(&store_of(&texts))
            .iter()
            .find_map(|stored| match &stored.event {
                ReadEvent::Read(event) if event.data.name() == "run.started" => event.run,
                _ => None,
            })
            .expect("the sample starts its run");
        (texts, run)
    }

    /// The text of a log that holds a kind, the first of them.
    fn first_of(texts: &[String], kind: &str) -> String {
        let named = format!("\"kind\":\"{kind}\"");
        texts
            .iter()
            .find(|text| text.contains(&named))
            .unwrap_or_else(|| panic!("the log holds {kind}"))
            .clone()
    }

    /// A text with one part of it in place of another, which it holds once.
    fn with(text: &str, from: &str, to: &str) -> String {
        assert_eq!(
            text.matches(from).count(),
            1,
            "{from} stands once in {text}"
        );
        text.replacen(from, to, 1)
    }

    /// A text that states another time.
    fn moved(text: &str, by: i64) -> String {
        let at = one(text).stated.at.expect("the text states its time");
        let later = Timestamp::from_unix_millis(at.unix_millis() + by).expect("a time");
        with(
            text,
            &format!("\"at\":\"{at}\""),
            &format!("\"at\":\"{later}\""),
        )
    }

    /// The count of the events that an index keeps, of every kind.
    fn count(index: &Index) -> usize {
        KINDS.iter().map(|kind| index.of_kind(kind).count()).sum()
    }

    #[test]
    fn keeps_each_id_once_under_its_stored_text() {
        let (texts, run) = cache();
        let ended = first_of(&texts, "turn.ended");
        let id = one(&ended).event.id();
        let at = one(&ended)
            .stated
            .at
            .expect("the end of a turn states its time");
        // A text of the same id a second earlier, which comes first by its time, and one from
        // the importer a second later, which comes after by its source.
        let earlier = moved(&ended, -1_000);
        let imported = moved(
            &with(
                &ended,
                "\"source\":\"hook\"",
                "\"source\":\"transcript_import\"",
            ),
            1_000,
        );
        let mut all = every(&store_of(&texts));
        all.push(one(&earlier));
        all.push(one(&imported));

        let forward = Index::of(&Tree::default(), run, &all);
        let mut backward = all.clone();
        backward.reverse();
        let mut turned = all.clone();
        turned.rotate_left(all.len() / 2);
        assert_eq!(
            forward,
            Index::of(&Tree::default(), run, &backward),
            "the order of the texts"
        );
        assert_eq!(
            forward,
            Index::of(&Tree::default(), run, &turned),
            "the order of the texts"
        );

        let of_id: Vec<&Seen> = forward
            .of_kind("turn.ended")
            .filter(|seen| seen.point.1 == id)
            .collect();
        assert_eq!(of_id.len(), 1, "the id is kept once");
        let a_second_earlier =
            Timestamp::from_unix_millis(at.unix_millis() - 1_000).expect("a time");
        assert_eq!(
            of_id[0].point,
            (a_second_earlier, id),
            "the text that comes first stands"
        );

        let mut one_store = texts.clone();
        one_store.extend([imported, earlier]);
        let read = Index::read(&Tree::default(), run, &store_of(&one_store).reader())
            .expect("the store reads");
        assert_eq!(
            read, forward,
            "the index of a store is the index of what it holds"
        );
    }

    #[test]
    fn a_read_holds_the_events_it_keeps_and_counts_the_rest() {
        // The run of cache holds requests, their reports, a launch and a compaction, which the
        // index does not keep: a read holds of each only what it counts.
        let (texts, run) = cache();
        let store = store_of(&texts);
        let reading =
            Reading::read(&BTreeSet::from([run]), &store.reader()).expect("the store reads");
        let index = Index::read(&Tree::default(), run, &store.reader()).expect("the store reads");
        assert!(reading.kept.values().all(|stored| kept(stored).is_some()));
        assert_eq!(
            reading.kept.len(),
            count(&index),
            "it holds the events that the index keeps, and no other"
        );
        let rest = every(&store)
            .iter()
            .filter(|stored| stored.stated.run == Some(run) && kept(stored).is_none())
            .count();
        assert!(
            rest > count(&index),
            "the run holds more events that the index does not keep than it keeps: {rest}"
        );
        assert_eq!(reading.rest.len(), rest, "it counts each of them once");
    }

    /// A reader of a store that gives, after the events of a scope, the notice that one id left
    /// it, as a store gives where an event of the id is replaced between two pages of a read by
    /// one that states another run.
    struct Leaving {
        reader: MemoryReader,
        left: Uuid,
    }

    impl Reader for Leaving {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            let mut page = self.reader.read(scope, after, NonZeroUsize::MAX)?;
            let position = page.until.expect("the store holds the scope");
            page.entries.push(Entry::Left {
                id: self.left,
                position,
            });
            assert!(!page.more, "one page holds the scope: {limit}");
            Ok(page)
        }

        fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    #[test]
    fn the_notice_that_a_kept_event_left_the_scope_drops_it() {
        let (texts, run) = cache();
        let store = store_of(&texts);
        let base = Index::read(&Tree::default(), run, &store.reader()).expect("the store reads");
        let ended = one(&first_of(&texts, "turn.ended")).event.id();
        assert!(
            base.of_kind("turn.ended").any(|seen| seen.point.1 == ended),
            "the index keeps the end of the turn"
        );
        let leaving = Leaving {
            reader: store.reader(),
            left: ended,
        };
        let index = Index::read(&Tree::default(), run, &leaving).expect("the store reads");
        assert!(
            index
                .of_kind("turn.ended")
                .all(|seen| seen.point.1 != ended),
            "the end that left the scope is dropped"
        );
        assert_eq!(count(&index), count(&base) - 1);
    }

    #[test]
    fn counts_what_it_does_not_read() {
        let (texts, run) = cache();
        let base = Index::read(&Tree::default(), run, &store_of(&texts).reader())
            .expect("the store reads");
        // The sample's `later.thing` states no run, and every event of its run reads.
        assert_eq!(base.unread(), 0);
        // Its run starts an agent and a session, and holds two turns: the requests, their
        // reports, the launch and the compaction are the projections' to keep.
        assert_eq!(base.of_kind("agent.started").count(), 1);
        assert_eq!(base.of_kind("session.started").count(), 1);
        assert_eq!(base.of_kind("turn.started").count(), 2);
        assert_eq!(base.of_kind("turn.ended").count(), 2);
        assert_eq!(count(&base), 6);

        // A kind that no build knows, in the run, and a later version of the end of a turn,
        // which stands in place of the end that this build reads.
        let later = first_of(&texts, "later.thing");
        let unknown = with(&later, "\"run\":null", &format!("\"run\":\"{run}\""));
        let ended = first_of(&texts, "turn.ended");
        let version_9 = with(&ended, "\"version\":1", "\"version\":9");
        let mut more = texts.clone();
        more.extend([unknown, version_9]);
        let index =
            Index::read(&Tree::default(), run, &store_of(&more).reader()).expect("the store reads");
        assert_eq!(
            index.unread(),
            2,
            "the two texts that this build does not read"
        );
        assert_eq!(
            index.of_kind("turn.ended").count(),
            1,
            "the end it reads gave way"
        );
        assert_eq!(count(&index), 5);
        assert_eq!(index.last(), base.last(), "the last time is of every kind");
    }

    #[test]
    fn leaves_out_the_events_of_another_run() {
        let (texts, run) = cache();
        let all = every(&store_of(&texts));
        let other =
            Draw::given(Timestamp::from_unix_millis(0).expect("a time"), [9; 10]).id(RunId::new);
        let index = Index::of(&Tree::default(), other, &all);
        assert_eq!(count(&index), 0);
        assert_eq!(index.unread(), 0);
        assert_eq!(index.last(), None);
        assert_eq!(index.run(), Some(other));
        let last = all
            .iter()
            .filter(|stored| stored.stated.run == Some(run))
            .filter_map(|stored| stored.stated.at)
            .max();
        assert_eq!(Index::of(&Tree::default(), run, &all).last(), last);
    }
}
