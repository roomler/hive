//! The roll-up of old fine-grained steps: the interface. The policy, which steps and when, and
//! the kind of the summary come later (`docs/concepts/storage.md`, Retention). Phase 1 keeps
//! everything, and nothing calls it but its tests.
//!
//! A roll-up is an event: a projection is a fold over the events, so a summary that a projection
//! must count is an event that it reads, and a store made again from the events keeps it. A
//! table beside the events would be a second source that every projection read, and a copy made
//! from the events would lose it.
//!
//! One roll-up, in one transaction: the summary is appended as any text is, at the next change,
//! the span from the least first change of the ids of the events that it stands for to the change
//! of the summary is recorded, and those events are removed, each id recorded with the change of
//! the summary (`removed`). The changes of the removed events keep their checks, their notices
//! (`moved`) and their records of a difference.
//!
//! A later text of a removed id is kept out and counted, as a repeat is, since the summary stands
//! for it: a queue that a node replays, or an import that brings the steps back, makes nothing
//! held twice. The store holds no text of the removed event to compare it with, so it is kept out
//! as one that does not differ, and no difference is recorded. The record of the ids is a table
//! beside the events, which a copy keeps. A store made again from the events alone would lack it,
//! until the kind of the summary, which comes with the policy, states the ids it stands for.
//!
//! The span starts at the first change of each id (`events.first`), and not at the change that
//! the id held: a reader that took an earlier event of an id, which a later change of it
//! replaced in another run or session, learns that the id left its scope from the notice of the
//! later change, and the roll-up removes that change.
//!
//! The rule of a read across a roll-up: a position that a read gives after a roll-up is never
//! refused because of that roll-up, and a position given before it, at a change inside its span,
//! is `Stale::Pruned`, so a reader that may hold an event that is gone starts again. A reader
//! before the span took none of the removed events, and one after it saw the roll-up whole, and
//! both read on. The summary takes the next change, so the span runs to the end of the log, and a
//! read in pages after the roll-up cuts its pages inside it: the position of a change inside a
//! span carries a check derived from the change's own and the check of the summary of the latest
//! roll-up whose span holds the change (`read::spanned`), which a read gives after that roll-up
//! and no position given before it carries. So after any number of roll-ups, a read from the
//! beginning in pages of any size reaches the end, and gives each event that the store holds
//! once, in order. The derived check is computed at the read, from the spans that the roll-ups
//! recorded: a roll-up writes no row of the log again, and its cost does not grow with the
//! length of the log after its span starts.

use core::fmt;
use std::collections::BTreeSet;

use hive_core::event::{KindName, ReadEvent, run};
use hive_core::id::TurnId;
use rusqlite::{Connection, OptionalExtension as _, params};
use serde_json::value::RawValue;
use uuid::Uuid;

use super::read::Of;
use super::{append, damaged, signed};
use crate::contract::{Appended, Position, StoreError};

/// A roll-up of the steps of one turn into one summary.
#[derive(Clone, Debug)]
pub struct RollUp {
    /// The turn.
    pub turn: TurnId,
    /// The text of the summary, an event that this build reads and that states the turn.
    pub summary: String,
    /// The ids of the events that it stands for, each held and of the turn.
    pub steps: Vec<Uuid>,
}

/// What a roll-up did.
#[derive(Clone, Debug)]
pub struct RolledUp {
    /// The position of the summary.
    pub summary: Position,
    /// How many events it removed.
    pub removed: u64,
}

/// Why a roll-up was not made. Nothing of it was written.
#[derive(Debug)]
#[non_exhaustive]
pub enum NotRolled {
    /// The summary is no event that this build reads, it states another turn, its id is one of
    /// the steps, or the store keeps it out, as a text that it holds already or a text of an id
    /// that a roll-up removed.
    Summary,
    /// The store holds no event of this id.
    NotHeld(Uuid),
    /// The event of this id states another turn.
    OtherTurn(Uuid),
    /// The event of this id starts a run, whose name the store keeps: a start is never rolled up.
    Start(Uuid),
    /// The row of this id does not read ([`damaged`]), so no summary stands for what it held: it is
    /// never rolled up.
    Damaged(Uuid),
    /// The store cannot be written.
    Store(StoreError),
}

impl fmt::Display for NotRolled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Summary => {
                f.write_str("the summary is no event of this build that states the turn")
            }
            Self::NotHeld(id) => write!(f, "the store holds no event of {id}"),
            Self::OtherTurn(id) => write!(f, "the event of {id} states another turn"),
            Self::Start(id) => write!(f, "the event of {id} starts a run"),
            Self::Damaged(id) => write!(f, "the row of {id} does not read"),
            Self::Store(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for NotRolled {}

impl From<StoreError> for NotRolled {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

/// What a roll-up reads of a step: the first change of its id, what its text states of its kind
/// and its turn, whether this build reads it, and the text, which says whether the row reads.
const STEP: &str = "SELECT e.first, e.kind, e.turn, e.unread, e.text FROM events i LEFT JOIN events e ON e.change = i.change WHERE i.id = ?1";

/// The removal of a step. Its change, its check and what it stated in `moved` stay.
const REMOVE: &str = "DELETE FROM events WHERE id = ?1";

/// The counts after the steps are removed.
const COUNTS: &str = "UPDATE store SET held = held - ?1, unread = unread - ?2 WHERE one = 1";

/// The span of a roll-up.
const SPAN: &str = "INSERT INTO pruned (at, least) VALUES (?1, ?2)";

/// The rows of `latest` that the span of a new roll-up covers from their start on: the new
/// roll-up is the latest over every change from its own start to its summary.
const COVERED: &str = "DELETE FROM latest WHERE least >= ?1";

/// The row of `latest` of a new roll-up.
const LATEST: &str = "INSERT INTO latest (least, at) VALUES (?1, ?2)";

/// The record of a removed id, with the change of the summary that stands for it.
const RECORD: &str = "INSERT INTO removed (id, at) VALUES (?1, ?2)";

/// Makes a roll-up inside the savepoint of its caller, which rolls it back where it is refused,
/// so that a refusal writes nothing. The summary and the steps are judged before anything is
/// written, and the summary must then take a change of its own.
pub(super) fn roll(
    connection: &Connection,
    of: Of<'_>,
    roll: &RollUp,
) -> Result<RolledUp, NotRolled> {
    let summary = summary_of(roll)?;
    let start = KindName::of::<run::Started>();
    let mut step = connection.prepare(STEP).map_err(StoreError::new)?;
    let mut steps = BTreeSet::new();
    let mut least: Option<i64> = None;
    let mut unread = 0_i64;
    for &id in &roll.steps {
        if id == summary {
            return Err(NotRolled::Summary);
        }
        if !steps.insert(id) {
            continue;
        }
        if of.damaged.refused(connection, id)?.is_some() {
            return Err(NotRolled::Damaged(id));
        }
        let held = step
            .query_row([id.as_bytes()], |row| {
                let text = damaged::text_of(row, 4)?;
                let read = damaged::read_before(row, 3)?;
                if damaged::event_of(Some(id), text, read).is_err() {
                    return Ok(None);
                }
                Ok(Some((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<[u8; 16]>>(2)?,
                    row.get::<_, bool>(3)?,
                )))
            })
            .optional()
            .map_err(StoreError::new)?;
        let (first, kind, turn, not_read) = match held {
            Some(Some(held)) => held,
            Some(None) => return Err(NotRolled::Damaged(id)),
            None => return Err(NotRolled::NotHeld(id)),
        };
        if turn.as_ref() != Some(roll.turn.as_bytes()) {
            return Err(NotRolled::OtherTurn(id));
        }
        // By the kind that the text states, so that a start that this build cannot read, which
        // a later build reads and claims the name of, is kept too.
        if kind.as_deref() == Some(start.as_str()) {
            return Err(NotRolled::Start(id));
        }
        least = Some(least.map_or(first, |least| least.min(first)));
        unread += i64::from(not_read);
    }
    drop(step);

    let made = append::batch(connection, of, core::slice::from_ref(&roll.summary))?;
    let position = match made.as_slice() {
        [Appended::New(position) | Appended::Replaced { position, .. }] => *position,
        _ => return Err(NotRolled::Summary),
    };
    point!(SummaryWritten);

    let at = signed(position.change().get())?;
    if let Some(least) = least {
        connection
            .execute(SPAN, params![at, least])
            .map_err(StoreError::new)?;
        // Each row of `latest` is written once and removed at most once, so the roll-ups of a
        // store remove no more rows than they write, one each.
        connection
            .execute(COVERED, [least])
            .map_err(StoreError::new)?;
        connection
            .execute(LATEST, params![least, at])
            .map_err(StoreError::new)?;
    }
    // The record of each id follows the row of the span, which it names.
    let mut remove = connection.prepare(REMOVE).map_err(StoreError::new)?;
    let mut record = connection.prepare(RECORD).map_err(StoreError::new)?;
    for id in &steps {
        remove.execute([id.as_bytes()]).map_err(StoreError::new)?;
        record
            .execute(params![id.as_bytes(), at])
            .map_err(StoreError::new)?;
    }
    let removed = u64::try_from(steps.len()).map_err(StoreError::new)?;
    connection
        .execute(COUNTS, params![signed(removed)?, unread])
        .map_err(StoreError::new)?;
    point!(StepsRemoved);
    Ok(RolledUp {
        summary: position,
        removed,
    })
}

/// The id of the summary, where it is an event that this build reads and that states the turn.
fn summary_of(roll: &RollUp) -> Result<Uuid, NotRolled> {
    let raw =
        serde_json::from_str::<Box<RawValue>>(&roll.summary).map_err(|_| NotRolled::Summary)?;
    match ReadEvent::from_text_stated(raw) {
        Ok((event @ ReadEvent::Read(_), stated)) if stated.turn == Some(roll.turn) => {
            Ok(event.id())
        }
        _ => Err(NotRolled::Summary),
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use std::collections::BTreeMap;

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::id::RunId;
    use hive_core::strategy::config;
    use hive_core::time::Timestamp;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;
    use proptest::collection::vec;
    use proptest::prelude::*;
    use proptest::sample::Index;
    use proptest::test_runner::{TestCaseError, TestRunner};
    use rusqlite::types::Value as Column;
    use serde_json::{Value, json};

    use super::*;
    use crate::contract::{Counts, Entry, ReadError, Reader, Scope, Stale, Store, Writer};
    use crate::log::follow::Followers;
    use crate::projections::tree::Tree;
    use crate::sqlite::{FILE, SqliteStore, backup};

    /// The run that the first text of the moved step states, the ids of two summaries, an id that
    /// no event has, and the id of a start that states the turn: invented ids.
    const OTHER_RUN: &str = "00000000-0000-7000-8000-0000000000a1";
    const SUMMARY: &str = "00000000-0000-7000-8000-0000000000a2";
    const NOT_HELD: &str = "00000000-0000-7000-8000-0000000000a3";
    const START: &str = "00000000-0000-7000-8000-0000000000a4";
    const SECOND_SUMMARY: &str = "00000000-0000-7000-8000-0000000000a5";

    /// An invented id.
    fn invented(id: &str) -> Uuid {
        id.parse().expect("an invented id")
    }

    /// The first texts of the sample `ep-7`.
    fn sample() -> Vec<String> {
        Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(70)
            .collect()
    }

    /// What a text states in one of its fields.
    fn field(text: &str, name: &str) -> Value {
        serde_json::from_str::<Value>(text).expect("a text of the sample is JSON")[name].clone()
    }

    /// The id of a text.
    fn id_of(text: &str) -> Uuid {
        serde_json::from_value(field(text, "id")).expect("a text of the sample has an id")
    }

    /// A text with some of its fields set.
    fn with(text: &str, fields: &[(&str, Value)]) -> String {
        let mut value: Value = serde_json::from_str(text).expect("a text of the sample is JSON");
        for (name, field) in fields {
            value[*name] = field.clone();
        }
        value.to_string()
    }

    /// A store in a home of the kit, opened as a test opens it: these tests hold the roll-ups,
    /// and neither the place nor the disk ([`SqliteStore::open_for_a_test`]).
    fn open(home: &Home) -> SqliteStore {
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
        SqliteStore::open_for_a_test(home.folder(), made)
            .unwrap_or_else(|error| panic!("the store opens: {error}"))
            .store
    }

    /// A copy of a store, as a backup makes it ([`backup::backup`]), opened in a home of its own.
    fn copy(store: &SqliteStore, word: &str) -> (Home, SqliteStore) {
        let home = Home::new(word).expect("a home of the kit");
        backup::backup(store.file(), &home.folder().join(FILE))
            .unwrap_or_else(|error| panic!("the store is copied: {error}"));
        let copy = open(&home);
        (home, copy)
    }

    /// Appends a batch, and keeps each position that it gave.
    fn append(store: &mut SqliteStore, batch: Vec<String>, positions: &mut Vec<Position>) {
        let made = store.append(batch).expect("a batch is appended");
        positions.extend(made.iter().filter_map(|made| match made {
            Appended::New(position) | Appended::Replaced { position, .. } => Some(*position),
            Appended::Kept { .. } | Appended::Refused(_) => None,
        }));
    }

    /// The events of every scope after a cursor, in one read: the change and the id of each.
    fn log(reader: &dyn Reader, after: Option<Position>) -> Vec<(u64, Uuid)> {
        let page = reader
            .read(&Scope::All, after.as_ref(), NonZeroUsize::MAX)
            .unwrap_or_else(|error| panic!("a read after {after:?}: {error:?}"));
        assert!(!page.more, "one page holds the whole log");
        page.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Event(stored) => Some((stored.position.change().get(), stored.event.id())),
                Entry::Left { .. } => None,
            })
            .collect()
    }

    /// The events of a read from the beginning in pages of `size`, each page after the `until` of
    /// the one before, by their changes and their ids. It fails where a read after a position
    /// that the read before gave is refused, and where the read does not end within one page for
    /// each event held and one more.
    fn paged(reader: &dyn Reader, size: NonZeroUsize) -> Result<Vec<(u64, Uuid)>, String> {
        let most = reader.counts().map_err(|error| error.to_string())?.held + 1;
        let mut log = Vec::new();
        let mut after: Option<Position> = None;
        for _ in 0..most {
            let page = reader
                .read(&Scope::All, after.as_ref(), size)
                .map_err(|error| format!("the read after {after:?}, which a read gave: {error}"))?;
            log.extend(
                page.entries
                    .iter()
                    .filter_map(Entry::event)
                    .map(|stored| (stored.position.change().get(), stored.event.id())),
            );
            if !page.more {
                return Ok(log);
            }
            after = page.until;
        }
        Err(format!(
            "a read in pages of {size} did not end within {most} pages"
        ))
    }

    /// Every position that a read from the beginning in pages of one gives: the position of each
    /// entry and the `until` of each page, in order.
    fn given(reader: &dyn Reader) -> Vec<Position> {
        let mut given = Vec::new();
        let mut after: Option<Position> = None;
        loop {
            let page = reader
                .read(&Scope::All, after.as_ref(), NonZeroUsize::MIN)
                .unwrap_or_else(|error| {
                    panic!("the read after {after:?}, which a read gave: {error:?}")
                });
            given.extend(page.entries.iter().map(Entry::position));
            given.extend(page.until);
            if !page.more {
                return given;
            }
            after = page.until;
        }
    }

    /// The turn that a text states, where it states one.
    fn turn_of(text: &str) -> Option<TurnId> {
        match field(text, "turn") {
            Value::String(turn) => turn.parse().ok(),
            _ => None,
        }
    }

    /// Fails a case of a property with an error.
    fn failed(error: impl fmt::Display) -> TestCaseError {
        TestCaseError::fail(error.to_string())
    }

    /// Whether a read after a position is pruned.
    fn pruned(reader: &dyn Reader, scope: &Scope, position: &Position) -> bool {
        matches!(
            reader.read(scope, Some(position), NonZeroUsize::MIN),
            Err(ReadError::Stale(Stale::Pruned))
        )
    }

    /// Every row of every table of a store, so that a test sees whether anything was written.
    fn rows(connection: &Connection) -> Vec<String> {
        let mut rows = Vec::new();
        for table in [
            "store",
            "changes",
            "events",
            "moved",
            "differences",
            "names",
            "bodies",
            "pruned",
            "latest",
            "removed",
        ] {
            let mut statement = connection
                .prepare(&format!("SELECT * FROM {table}"))
                .expect("a table of the store");
            let columns = statement.column_count();
            let mut found = statement.query([]).expect("the table is read");
            while let Some(row) = found.next().expect("a row is read") {
                let values: Vec<Column> = (0..columns)
                    .map(|column| row.get(column).expect("a value"))
                    .collect();
                rows.push(format!("{table} {values:?}"));
            }
        }
        rows
    }

    /// A store of a test of the roll-up, and what it holds.
    struct Fixture {
        store: SqliteStore,
        /// The turn: the one that the most texts of the fixture state.
        turn: TurnId,
        /// The texts of the events of the turn, in order.
        of_turn: Vec<String>,
        /// The ids that the roll-up stands for: every event of the turn but the last two.
        steps: Vec<Uuid>,
        /// The first step. Its first text, from another source and in another run, came before
        /// the text of every other step, and its text from the sample replaced it.
        moved: Uuid,
        /// The position of that first text.
        first: Position,
        /// Every position that the appends gave, in order.
        positions: Vec<Position>,
        /// The texts of the sample after those of the fixture.
        later: Vec<String>,
        /// The home, removed after the store is gone, since the fields drop in their order.
        _home: Home,
    }

    impl Fixture {
        fn new(word: &str) -> Self {
            let home = Home::new(word).expect("a home of the kit");
            let mut store = open(&home);
            let mut texts = sample();
            let later = texts.split_off(60);
            let mut stated = BTreeMap::<String, usize>::new();
            for text in &texts {
                if let Value::String(turn) = field(text, "turn") {
                    *stated.entry(turn).or_default() += 1;
                }
            }
            let (turn, _) = stated
                .into_iter()
                .max_by_key(|(_, count)| *count)
                .expect("the sample states a turn");
            let of_turn: Vec<String> = texts
                .iter()
                .filter(|text| field(text, "turn") == json!(turn))
                .cloned()
                .collect();
            let at = texts
                .iter()
                .position(|text| *text == of_turn[0])
                .expect("the first text of the turn");
            let earlier = with(
                &texts[at],
                &[
                    ("source", json!("transcript_import")),
                    ("run", json!(OTHER_RUN)),
                ],
            );
            let mut positions = Vec::new();
            append(&mut store, texts[..at].to_vec(), &mut positions);
            append(&mut store, vec![earlier], &mut positions);
            let first = *positions
                .last()
                .expect("the first text of the step is held");
            for batch in texts[at..].chunks(3) {
                append(&mut store, batch.to_vec(), &mut positions);
            }
            let mut seen = BTreeSet::new();
            let steps: Vec<Uuid> = of_turn[..of_turn.len() - 2]
                .iter()
                .map(|text| id_of(text))
                .filter(|id| seen.insert(*id))
                .collect();
            Self {
                store,
                turn: turn.parse().expect("a turn of the sample"),
                moved: id_of(&of_turn[0]),
                of_turn,
                steps,
                first,
                positions,
                later,
                _home: home,
            }
        }

        /// The text of the summary: a text of the turn under an id of its own.
        fn summary(&self) -> String {
            with(
                &self.of_turn[self.of_turn.len() - 3],
                &[("id", json!(SUMMARY))],
            )
        }

        /// The roll-up of the steps.
        fn roll(&self) -> RollUp {
            RollUp {
                turn: self.turn,
                summary: self.summary(),
                steps: self.steps.clone(),
            }
        }

        /// The roll-up of the steps with one more id among them.
        fn roll_with(&self, step: Uuid) -> RollUp {
            let mut roll = self.roll();
            roll.steps.insert(1, step);
            roll
        }
    }

    #[test]
    fn a_roll_up_replaces_the_steps_of_a_turn_by_its_summary() {
        let mut fixture = Fixture::new("rollup-replaces");
        let before = fixture.store.counts().expect("the counts read");
        let log_before = log(&fixture.store, None);
        let rolled = fixture
            .store
            .roll_up(fixture.roll())
            .expect("the roll-up is made");
        let last = fixture.positions.last().expect("a change").change().get();
        assert_eq!(rolled.summary.change().get(), last + 1);
        assert_eq!(
            rolled.removed,
            u64::try_from(fixture.steps.len()).expect("a count")
        );

        let reader = fixture.store.reader();
        for step in &fixture.steps {
            assert!(
                reader.get(*step).expect("a get").is_none(),
                "the step {step} is held"
            );
        }
        let summary = reader
            .get(invented(SUMMARY))
            .expect("a get")
            .expect("the summary is held");
        assert_eq!(summary.position, rolled.summary);
        // The log is the one before without the steps, and the summary after it. The two events
        // of the turn that are no steps stay.
        let mut expected: Vec<(u64, Uuid)> = log_before
            .into_iter()
            .filter(|(_, id)| !fixture.steps.contains(id))
            .collect();
        expected.push((rolled.summary.change().get(), invented(SUMMARY)));
        assert_eq!(log(&reader, None), expected);
        let after = reader.counts().expect("the counts read");
        assert_eq!(after.held, before.held + 1 - rolled.removed);
        assert_eq!(
            Counts {
                held: before.held,
                ..after
            },
            before,
            "a roll-up changes no count but the events held"
        );
    }

    #[test]
    fn a_cursor_inside_the_span_of_a_roll_up_is_pruned() {
        let mut fixture = Fixture::new("rollup-pruned");
        // The first text of the moved step came before every step that the roll-up removes.
        for step in &fixture.steps {
            let held = fixture
                .store
                .get(*step)
                .expect("a get")
                .expect("a step is held");
            assert!(held.position.change() > fixture.first.change());
        }
        let rolled = fixture
            .store
            .roll_up(fixture.roll())
            .expect("the roll-up is made");
        let span = fixture.first.change()..rolled.summary.change();
        let inside: Vec<&Position> = fixture
            .positions
            .iter()
            .filter(|position| span.contains(&position.change()))
            .collect();
        assert!(inside.contains(&&fixture.first));
        // A follower of the other run that took the first text of the moved step is pruned
        // too: the notice that the id left that run was read from the step, which is gone.
        let other_run: RunId = OTHER_RUN.parse().expect("an invented id");
        let reader = fixture.store.reader();
        for position in inside {
            for scope in [Scope::All, Scope::Run(other_run)] {
                assert!(
                    pruned(&reader, &scope, position),
                    "a read of {scope:?} after the change {} reads on",
                    position.change()
                );
                assert!(pruned(&fixture.store, &scope, position));
            }
        }
    }

    #[test]
    fn a_cursor_before_or_after_the_span_reads_on() {
        let mut fixture = Fixture::new("rollup-reads-on");
        let rolled = fixture
            .store
            .roll_up(fixture.roll())
            .expect("the roll-up is made");
        let mut after = vec![rolled.summary];
        append(&mut fixture.store, fixture.later.clone(), &mut after);
        let reader = fixture.store.reader();
        let whole = log(&reader, None);
        let before: Vec<&Position> = fixture
            .positions
            .iter()
            .filter(|position| position.change() < fixture.first.change())
            .collect();
        assert!(
            !before.is_empty(),
            "the fixture has changes before the span"
        );
        for position in before.into_iter().chain(&after) {
            let expected: Vec<(u64, Uuid)> = whole
                .iter()
                .filter(|(change, _)| *change > position.change().get())
                .copied()
                .collect();
            assert_eq!(
                log(&reader, Some(*position)),
                expected,
                "a read after the change {}",
                position.change()
            );
        }
    }

    #[test]
    fn a_roll_up_keeps_every_check_and_every_difference() {
        let mut fixture = Fixture::new("rollup-keeps");
        let checks = |store: &SqliteStore| -> Vec<(i64, i64)> {
            let mut statement = store
                .connection
                .prepare(r#"SELECT change, "check" FROM changes ORDER BY change"#)
                .expect("the changes are read");
            statement
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .and_then(|rows| rows.collect())
                .expect("the changes are read")
        };
        let moved = |store: &SqliteStore| -> Vec<String> {
            rows(&store.connection)
                .into_iter()
                .filter(|row| row.starts_with("moved "))
                .collect()
        };
        let difference = fixture
            .store
            .difference(fixture.moved)
            .expect("a read")
            .expect("the two texts of the moved step differ");
        let removed = fixture
            .store
            .get(fixture.steps[1])
            .expect("a get")
            .expect("a step is held")
            .position;
        let (checks_before, moved_before) = (checks(&fixture.store), moved(&fixture.store));
        let rolled = fixture
            .store
            .roll_up(fixture.roll())
            .expect("the roll-up is made");

        let checks_after = checks(&fixture.store);
        assert_eq!(checks_after[..checks_before.len()], checks_before[..]);
        assert_eq!(
            checks_after.len(),
            checks_before.len() + 1,
            "the summary's check is added"
        );
        let kept = fixture
            .store
            .difference(fixture.moved)
            .expect("a read")
            .expect("the record of the difference stays");
        assert_eq!(
            (kept.count, &kept.parts, kept.first.get()),
            (difference.count, &difference.parts, difference.first.get())
        );
        assert_eq!(moved(&fixture.store), moved_before);
        // So a position of a removed change is still judged by its check: with its own check it
        // is inside the span, and with another it is of another log.
        assert!(pruned(&fixture.store, &Scope::All, &removed));
        let wrong = Position::new(removed.store(), removed.change(), !removed.check());
        assert!(matches!(
            fixture
                .store
                .read(&Scope::All, Some(&wrong), NonZeroUsize::MIN),
            Err(ReadError::Stale(Stale::Diverged))
        ));
        assert!(rolled.removed > 0);
    }

    #[test]
    fn a_roll_up_refuses_a_start_another_turn_or_an_id_not_held_and_writes_nothing() {
        let mut fixture = Fixture::new("rollup-refuses");
        let texts = sample();
        // Another start of the run of the sample, which states the turn.
        let start = with(
            &texts[0],
            &[("id", json!(START)), ("turn", json!(fixture.turn))],
        );
        append(&mut fixture.store, vec![start], &mut Vec::new());
        let no_turn = texts
            .iter()
            .find(|text| field(text, "kind") == json!("task.created"))
            .map(|text| id_of(text))
            .expect("an event of no turn");
        let unread = texts
            .iter()
            .find(|text| field(text, "kind") == json!("later.thing"))
            .expect("an event that this build does not read");
        let held = fixture.of_turn.last().expect("a text of the turn").clone();
        let before = rows(&fixture.store.connection);

        let base = fixture.roll();
        let summary = |text: String| RollUp {
            summary: text,
            ..base.clone()
        };
        let refusals = [
            fixture.roll_with(invented(START)),
            fixture.roll_with(no_turn),
            fixture.roll_with(invented(NOT_HELD)),
            summary("no JSON".to_owned()),
            summary(with(&fixture.summary(), &[("turn", Value::Null)])),
            summary(with(
                unread,
                &[("id", json!(SUMMARY)), ("turn", json!(fixture.turn))],
            )),
            summary(with(&fixture.summary(), &[("id", json!(fixture.steps[0]))])),
            summary(held.clone()),
        ];
        let mut refused = Vec::new();
        for roll in refusals {
            let refusal = fixture
                .store
                .roll_up(roll)
                .expect_err("the roll-up is refused");
            refused.push(refusal.to_string());
            assert_eq!(
                rows(&fixture.store.connection),
                before,
                "the refusal {refusal} wrote"
            );
        }
        let reasons = [
            NotRolled::Start(invented(START)),
            NotRolled::OtherTurn(no_turn),
            NotRolled::NotHeld(invented(NOT_HELD)),
        ]
        .iter()
        .map(ToString::to_string)
        .chain(core::iter::repeat_n(NotRolled::Summary.to_string(), 5))
        .collect::<Vec<_>>();
        assert_eq!(refused, reasons);

        // Inside a job of the writer thread, a refusal leaves the job as it was.
        fixture
            .store
            .begin_group(crate::sqlite::Durability::Synced)
            .expect("a group begins");
        fixture.store.mark_job().expect("a job begins");
        append(
            &mut fixture.store,
            fixture.later[..1].to_vec(),
            &mut Vec::new(),
        );
        let job = rows(&fixture.store.connection);
        let not_held = fixture.roll_with(invented(NOT_HELD));
        assert!(matches!(
            fixture.store.roll_up(not_held),
            Err(NotRolled::NotHeld(_))
        ));
        assert!(matches!(
            fixture.store.roll_up(summary(held)),
            Err(NotRolled::Summary)
        ));
        assert_eq!(rows(&fixture.store.connection), job);
        fixture.store.keep_job().expect("the job is kept");
        fixture.store.commit_group().expect("the group commits");
        let reader = fixture.store.reader();
        assert!(
            reader
                .get(id_of(&fixture.later[0]))
                .expect("a get")
                .is_some(),
            "the append of the job is held"
        );
        assert!(reader.get(fixture.steps[0]).expect("a get").is_some());
    }

    #[test]
    fn a_copy_made_after_a_roll_up_refuses_the_cursors_of_the_other_copy() {
        let mut fixture = Fixture::new("rollup-copy");
        let (home_before, mut before) = copy(&fixture.store, "rollup-copy-before");
        let rolled = fixture
            .store
            .roll_up(fixture.roll())
            .expect("the roll-up is made");
        let (home_after, after) = copy(&fixture.store, "rollup-copy-after");
        // The copy made before goes on with another text at the change of the summary.
        let mut gone_on = Vec::new();
        append(&mut before, fixture.later[..1].to_vec(), &mut gone_on);
        let other = gone_on[0];
        assert_eq!(other.change(), rolled.summary.change());

        // The copy made after refuses each cursor of the other from the span on: inside the
        // span as pruned, and at the change of the summary as of another log.
        for position in fixture
            .positions
            .iter()
            .filter(|position| position.change() >= fixture.first.change())
        {
            assert!(pruned(&after, &Scope::All, position));
        }
        assert!(matches!(
            after.read(&Scope::All, Some(&other), NonZeroUsize::MIN),
            Err(ReadError::Stale(Stale::Diverged))
        ));
        assert!(matches!(
            before.read(&Scope::All, Some(&rolled.summary), NonZeroUsize::MIN),
            Err(ReadError::Stale(Stale::Diverged))
        ));
        // Before the span the two hold the same events, and a cursor there reads on in both.
        let least = fixture.first.change().get();
        let prefix = |store: &SqliteStore| -> Vec<(u64, Uuid)> {
            log(store, None)
                .into_iter()
                .filter(|(change, _)| *change < least)
                .collect()
        };
        assert_eq!(prefix(&after), prefix(&before));
        for position in fixture
            .positions
            .iter()
            .filter(|position| position.change().get() < least)
        {
            for copy in [&after, &before] {
                assert!(
                    copy.read(&Scope::All, Some(position), NonZeroUsize::MIN)
                        .is_ok(),
                    "a read after the change {} is refused",
                    position.change()
                );
            }
        }
        drop((before, after));
        drop((home_before, home_after));
    }

    #[test]
    fn a_position_that_a_read_gives_after_a_roll_up_reads_on() {
        let mut fixture = Fixture::new("rollup-given");
        let before = given(&fixture.store);
        let rolled = fixture
            .store
            .roll_up(fixture.roll())
            .expect("the roll-up is made");
        let span = fixture.first.change()..rolled.summary.change();
        let mut later = vec![rolled.summary];
        append(&mut fixture.store, fixture.later.clone(), &mut later);
        let reader = fixture.store.reader();
        let whole = log(&reader, None);
        let reads_on = |position: &Position| {
            let expected: Vec<(u64, Uuid)> = whole
                .iter()
                .filter(|(change, _)| *change > position.change().get())
                .copied()
                .collect();
            assert_eq!(
                log(&reader, Some(*position)),
                expected,
                "a read after the change {}",
                position.change()
            );
        };
        let after = given(&reader);

        // A change inside the span that a read gives before the roll-up and after it: the
        // position given before is pruned, and the one given after reads on.
        let mut inside = 0;
        for old in before
            .iter()
            .filter(|position| span.contains(&position.change()))
        {
            assert!(
                pruned(&reader, &Scope::All, old),
                "a read after the change {}, given before the roll-up, reads on",
                old.change()
            );
            if let Some(new) = after.iter().find(|new| new.change() == old.change()) {
                assert_ne!(new.check(), old.check());
                reads_on(new);
                inside += 1;
            }
        }
        assert!(
            inside > 0,
            "a read gives a change inside the span before the roll-up and after it"
        );
        // Every position that a read gives after the roll-up reads on, and so does every
        // position after the span: the summary's, and those of the appends after it.
        for position in after.iter().chain(&later) {
            reads_on(position);
        }

        // A check that the store never gave, at a change inside the span, is of another log.
        let new = after
            .iter()
            .find(|position| span.contains(&position.change()))
            .expect("a read gives a change inside the span");
        let old = before
            .iter()
            .find(|position| position.change() == new.change())
            .expect("the change was given before the roll-up");
        let never = Position::new(new.store(), new.change(), !new.check());
        assert_ne!(never.check(), old.check());
        assert!(matches!(
            reader.read(&Scope::All, Some(&never), NonZeroUsize::MIN),
            Err(ReadError::Stale(Stale::Diverged))
        ));
    }

    #[test]
    fn a_position_given_between_two_roll_ups_inside_both_spans_is_pruned_after_the_second() {
        two_roll_ups("rollup-two", true);
        two_roll_ups("rollup-two-back", false);
    }

    /// Two roll-ups of the steps of the turn, one half each, whose spans overlap. With the earlier
    /// half first, the second span starts inside the first. With the later half first, it starts
    /// before the first and holds it whole, so the second is the latest roll-up over every change
    /// of the first span.
    fn two_roll_ups(word: &str, early_first: bool) {
        let mut fixture = Fixture::new(word);
        let half = fixture.steps.len() / 2;
        let (early, late) = fixture.steps.split_at(half);
        assert!(early.contains(&fixture.moved) && !late.is_empty());
        let (halves_first, halves_second) = if early_first {
            (early, late)
        } else {
            (late, early)
        };
        // A span starts at the least first change of its steps: the first text of the moved step
        // for the earlier half, and for the later half the least change of its steps, each of
        // which holds the first change of its id.
        let least = |steps: &[Uuid]| {
            if steps.contains(&fixture.moved) {
                return fixture.first.change();
            }
            steps
                .iter()
                .map(|step| {
                    fixture
                        .store
                        .get(*step)
                        .expect("a get")
                        .expect("a step is held")
                        .position
                        .change()
                })
                .min()
                .expect("a step")
        };
        let starts = (least(halves_first), least(halves_second));
        let roll = |summary: &str, steps: &[Uuid]| RollUp {
            turn: fixture.turn,
            summary: with(&fixture.summary(), &[("id", json!(summary))]),
            steps: steps.to_vec(),
        };
        let (first, second) = (
            roll(SUMMARY, halves_first),
            roll(SECOND_SUMMARY, halves_second),
        );
        let first = fixture
            .store
            .roll_up(first)
            .expect("the first roll-up is made");
        let between = given(&fixture.store);
        let second = fixture
            .store
            .roll_up(second)
            .expect("the second roll-up is made");
        let (one, two) = (
            starts.0..first.summary.change(),
            starts.1..second.summary.change(),
        );
        assert!(
            one.contains(&two.start) || two.contains(&one.start),
            "the two spans overlap"
        );
        assert_eq!(two.contains(&one.start), !early_first);

        let reader = fixture.store.reader();
        let mut both = 0;
        for position in &between {
            let change = position.change();
            if one.contains(&change) && two.contains(&change) {
                both += 1;
            }
            // Inside the second span, a position given between the two is pruned, with a check
            // derived from the first roll-up or with the change's own. Before it, it reads on.
            assert_eq!(
                pruned(&reader, &Scope::All, position),
                two.contains(&change),
                "a read after the change {change}, given between the two roll-ups"
            );
            if !two.contains(&change) {
                assert!(
                    reader
                        .read(&Scope::All, Some(position), NonZeroUsize::MIN)
                        .is_ok()
                );
            }
        }
        assert!(
            both > 0,
            "a read between the two gives a change inside both spans"
        );
        // After the second, every position that a read gives reads on.
        for position in given(&reader) {
            assert!(
                reader
                    .read(&Scope::All, Some(&position), NonZeroUsize::MIN)
                    .is_ok(),
                "a read after the change {}, given after the second roll-up",
                position.change()
            );
        }
    }

    /// The reviewer's case: the whole of `ep-7`, held in batches of 512, with the tool and model
    /// steps of its second turn rolled up. The summary at the end of the log makes a span that
    /// runs from the second turn to the end.
    struct Ep7 {
        store: SqliteStore,
        /// The texts of the sample.
        texts: Vec<String>,
        /// The ids of the steps that the roll-up removed, in the order of the log.
        steps: Vec<Uuid>,
        /// The position of the summary.
        summary: Position,
        /// The home, removed after the store is gone, since the fields drop in their order.
        _home: Home,
    }

    impl Ep7 {
        fn new(word: &str) -> Self {
            let home = Home::new(word).expect("a home of the kit");
            let mut store = open(&home);
            let texts = Sample::Ep7.read().expect("the sample reads").texts;
            for batch in texts.chunks(512) {
                store.append(batch.to_vec()).expect("a batch is held");
            }
            let mut turns: Vec<TurnId> = Vec::new();
            for turn in texts.iter().filter_map(|text| turn_of(text)) {
                if !turns.contains(&turn) {
                    turns.push(turn);
                }
            }
            let turn = turns[1];
            let of_turn: Vec<&String> = texts
                .iter()
                .filter(|text| turn_of(text) == Some(turn))
                .collect();
            let steps: Vec<Uuid> = of_turn
                .iter()
                .filter(|text| {
                    ["tool.called", "tool.finished", "model_request.completed"]
                        .contains(&field(text, "kind").as_str().unwrap_or_default())
                })
                .map(|text| id_of(text))
                .collect();
            assert_eq!(
                steps.len(),
                462,
                "the tool and model steps of the second turn"
            );
            let rolled = store
                .roll_up(RollUp {
                    turn,
                    summary: with(of_turn[1], &[("id", json!(SUMMARY))]),
                    steps: steps.clone(),
                })
                .expect("the roll-up is made");
            assert_eq!(
                rolled.summary.change().get(),
                u64::try_from(texts.len()).expect("a count") + 1,
                "the summary takes the next change"
            );
            Self {
                store,
                texts,
                steps,
                summary: rolled.summary,
                _home: home,
            }
        }

        /// The text of the sample that an id has.
        fn text_of(&self, id: Uuid) -> String {
            self.texts
                .iter()
                .find(|text| id_of(text) == id)
                .expect("a text of the sample has the id")
                .clone()
        }
    }

    /// Every projection of these tests: the tree.
    fn every() -> Followers {
        let mut followers = Followers::new();
        followers
            .add(Tree::default())
            .expect("one projection is named once");
        followers
    }

    /// The reviewer's case of the read: a read in pages of 512 ends its first page inside the
    /// span, and reaches the end. Every rebuild passes.
    #[test]
    fn ep_7_with_its_second_turn_rolled_up_reads_in_pages_and_rebuilds() {
        let ep7 = Ep7::new("rollup-ep-7");
        let reader = ep7.store.reader();
        let page = NonZeroUsize::new(512).expect("512 is no 0");
        assert_eq!(
            paged(&reader, page),
            Ok(log(&reader, None)),
            "a read in pages of 512 gives the log"
        );
        let mut tree = Tree::default();
        crate::contract::rebuild(&mut tree, &reader).expect("the contract's rebuild passes");
        let mut rebuilt = every();
        rebuilt.rebuild(&reader).expect("Followers::rebuild passes");
        let pinned = ep7.store.pinned().expect("a pinned reader");
        let mut rebuilt_pinned = every();
        rebuilt_pinned
            .rebuild_pinned(&pinned)
            .expect("Followers::rebuild_pinned passes");
        assert_eq!(rebuilt.get::<Tree>(), Some(&tree));
        assert!(rebuilt.differs(&rebuilt_pinned).is_empty());
        drop((pinned, reader));
    }

    /// The reviewer's case of a removed step: after the roll-up of the second turn of `ep-7`, the
    /// text of its first removed step comes again, as a queue that a node replays brings it. It
    /// is kept out and counted: `held` stays, the step is not held again, and the summary is.
    #[test]
    fn the_first_removed_step_of_ep_7_sent_again_is_kept_out() {
        let mut ep7 = Ep7::new("rollup-ep-7-again");
        let first = ep7.steps[0];
        let text = ep7.text_of(first);
        let before = ep7.store.counts().expect("the counts read");
        assert_eq!(before.held, 10_328, "the events held after the roll-up");
        let made = ep7.store.append(vec![text]).expect("the text is appended");
        assert_eq!(made, [Appended::Kept { differs: false }]);
        assert_eq!(
            ep7.store.counts().expect("the counts read"),
            Counts {
                kept_out: before.kept_out + 1,
                ..before
            }
        );
        assert!(
            ep7.store.get(first).expect("a get").is_none(),
            "the step is held again"
        );
        let summary = ep7
            .store
            .get(invented(SUMMARY))
            .expect("a get")
            .expect("the summary is held");
        assert_eq!(summary.position, ep7.summary);
        assert_eq!(
            log(&ep7.store, Some(summary.position)),
            Vec::<(u64, Uuid)>::new(),
            "the store made no change after the summary"
        );
    }

    /// A text of a removed id is kept out whatever it states: the same text, the text from
    /// another source, and a text with another body under the id, which the store holds no text
    /// to compare with. Nothing is written but the count, and no difference is recorded. A
    /// summary under a removed id is kept out as well, so the roll-up is refused.
    #[test]
    fn a_text_of_a_removed_id_is_kept_out_whatever_it_states() {
        let mut fixture = Fixture::new("rollup-again");
        fixture
            .store
            .roll_up(fixture.roll())
            .expect("the roll-up is made");
        let step = fixture.steps[1];
        let text = fixture
            .of_turn
            .iter()
            .find(|text| id_of(text) == step)
            .expect("the text of the step")
            .clone();
        let other = fixture
            .of_turn
            .iter()
            .find(|other| {
                field(other, "kind") != field(&text, "kind")
                    && field(other, "kind") != json!("run.started")
            })
            .expect("a text of the turn of another kind");
        let texts = [
            text.clone(),
            with(&text, &[("source", json!("transcript_import"))]),
            with(other, &[("id", json!(step))]),
        ];
        let kept = |rows: Vec<String>| -> Vec<String> {
            rows.into_iter()
                .filter(|row| !row.starts_with("store "))
                .collect()
        };
        let rows_before = kept(rows(&fixture.store.connection));
        let before = fixture.store.counts().expect("the counts read");
        for text in texts {
            assert_eq!(
                fixture
                    .store
                    .append(vec![text])
                    .expect("the text is appended"),
                [Appended::Kept { differs: false }]
            );
        }
        assert_eq!(
            fixture.store.counts().expect("the counts read"),
            Counts {
                kept_out: before.kept_out + 3,
                ..before
            }
        );
        assert_eq!(kept(rows(&fixture.store.connection)), rows_before);

        let summary = RollUp {
            turn: fixture.turn,
            summary: with(&fixture.summary(), &[("id", json!(step))]),
            steps: Vec::new(),
        };
        assert!(matches!(
            fixture.store.roll_up(summary),
            Err(NotRolled::Summary)
        ));
        assert_eq!(kept(rows(&fixture.store.connection)), rows_before);
    }

    /// The record of a removed id lasts: in a copy that a backup makes, and in the store closed,
    /// opened again and its projections rebuilt, as the daemon does at its start, a text of the id
    /// is kept out, and every projection rebuilt after it is the one rebuilt before.
    #[test]
    fn the_record_of_a_removed_id_lasts_through_a_copy_a_reopening_and_a_rebuild() {
        let fixture = Fixture::new("rollup-record");
        let roll = fixture.roll();
        let step = fixture.steps[1];
        let text = fixture
            .of_turn
            .iter()
            .find(|text| id_of(text) == step)
            .expect("the text of the step")
            .clone();
        let Fixture {
            mut store,
            _home: home,
            ..
        } = fixture;
        store.roll_up(roll).expect("the roll-up is made");

        let (copied_home, mut copied) = copy(&store, "rollup-record-copy");
        assert_eq!(
            copied
                .append(vec![text.clone()])
                .expect("the text is appended"),
            [Appended::Kept { differs: false }]
        );
        assert!(copied.get(step).expect("a get").is_none());
        drop((copied, copied_home));

        store.close().expect("the store closes");
        let mut store = open(&home);
        let mut before = every();
        before
            .rebuild(&store.reader())
            .expect("every projection is rebuilt");
        assert_eq!(
            store.append(vec![text]).expect("the text is appended"),
            [Appended::Kept { differs: false }]
        );
        let mut after = every();
        after
            .rebuild(&store.reader())
            .expect("every projection is rebuilt");
        assert!(before.differs(&after).is_empty());
        assert!(store.get(step).expect("a get").is_none());
    }

    /// The property of the read after roll-ups: a log of the first texts of `ep-7`, appended in
    /// batches, with roll-ups of drawn turns made between the batches, each of a drawn part of
    /// what its turn holds then, an earlier summary included. A read from the beginning in pages
    /// of a drawn size then gives each event that the store holds once, in the order of its
    /// changes, and no event that a roll-up removed, and it ends.
    #[test]
    fn a_read_in_pages_of_any_size_reaches_the_end_after_any_roll_ups() {
        let sample: Vec<String> = Sample::Ep7
            .read()
            .expect("the sample reads")
            .texts
            .into_iter()
            .take(720)
            .collect();
        // The base of the summaries of each turn: its first text that this build reads under
        // another id.
        let mut bases: BTreeMap<TurnId, String> = BTreeMap::new();
        for text in &sample {
            let Some(turn) = turn_of(text) else {
                continue;
            };
            let base = RollUp {
                turn,
                summary: with(text, &[("id", json!(SUMMARY))]),
                steps: Vec::new(),
            };
            if !bases.contains_key(&turn) && summary_of(&base).is_ok() {
                bases.insert(turn, text.clone());
            }
        }
        let mask = prop_oneof![
            3 => any::<u64>(),
            1 => Just(u64::MAX),
            1 => (0..64_u32).prop_map(|bit| 1_u64 << bit),
        ];
        let cases = (
            60..=720_usize,
            1..=64_usize,
            vec((any::<Index>(), any::<Index>(), mask), 1..=4),
            1..=600_usize,
        );
        let mut runner = TestRunner::new(config());
        let held = runner.run(&cases, |(count, size, rolls, page)| {
            let home = Home::new("rollup-pages").map_err(failed)?;
            let mut store = open(&home);
            let batches: Vec<&[String]> = sample[..count].chunks(size).collect();
            // What the store holds: the id and the turn of the event of each change.
            let mut held: BTreeMap<u64, (Uuid, Option<TurnId>)> = BTreeMap::new();
            let mut summaries = 0_u64;
            for (at, batch) in batches.iter().enumerate() {
                let made = store.append(batch.to_vec()).map_err(failed)?;
                for (made, text) in made.iter().zip(*batch) {
                    let Appended::New(position) = made else {
                        return Err(failed(format!(
                            "{made:?}: every text of ep-7 has an id of its own"
                        )));
                    };
                    held.insert(position.change().get(), (id_of(text), turn_of(text)));
                }
                for (_, turn, mask) in rolls
                    .iter()
                    .filter(|(when, _, _)| when.index(batches.len()) == at)
                {
                    let turns: Vec<TurnId> = held
                        .values()
                        .filter_map(|(_, turn)| *turn)
                        .filter(|turn| bases.contains_key(turn))
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    if turns.is_empty() {
                        continue;
                    }
                    let turn = turns[turn.index(turns.len())];
                    let steps: Vec<Uuid> = held
                        .values()
                        .filter(|(_, of)| *of == Some(turn))
                        .map(|(id, _)| *id)
                        .enumerate()
                        .filter(|(at, _)| mask >> (at % 64) & 1 == 1)
                        .map(|(_, id)| id)
                        .collect();
                    summaries += 1;
                    let id: Uuid = format!("00000000-0000-7000-8000-{:012x}", 0x100 + summaries)
                        .parse()
                        .map_err(failed)?;
                    let summary = with(&bases[&turn], &[("id", json!(id))]);
                    let rolled = store
                        .roll_up(RollUp {
                            turn,
                            summary,
                            steps: steps.clone(),
                        })
                        .map_err(failed)?;
                    held.retain(|_, (id, _)| !steps.contains(id));
                    held.insert(rolled.summary.change().get(), (id, Some(turn)));
                }
            }
            let expected: Vec<(u64, Uuid)> = held
                .iter()
                .map(|(change, (id, _))| (*change, *id))
                .collect();
            let size = NonZeroUsize::new(page).ok_or_else(|| failed("a page of no event"))?;
            let read = paged(&store.reader(), size).map_err(failed)?;
            prop_assert_eq!(
                read,
                expected,
                "a read in pages of {} after {} roll-ups",
                page,
                summaries
            );
            Ok(())
        });
        if let Err(error) = held {
            panic!(
                "a read in pages does not give each event held once, in order, after roll-ups: {error}"
            );
        }
    }
}
