//! The suite of the contract against the real file: each test of `crate::contract::suite` runs on
//! stores in homes of the kit, on the three systems. Beside it, two properties hold the store to
//! the store in memory: the same appends give the same answers and the same pages, and a repeat
//! of a text changes nothing of the log. The stores of the suite open as a test opens them
//! ([`SqliteStore::open_for_a_test`]): they judge no place and sync nothing, since the suite holds
//! the contract and neither the place nor the disk.

use core::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::{Event, KindName, ReadEvent};
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_core::strategy::{
    changed_text, config, data, event_of, generators, timestamp, unread_text,
};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{TestCaseError, TestRunner};
use serde_json::value::RawValue;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{FILE, SqliteReader, SqliteStore, backup};
use crate::contract::{
    Appended, BlobError, Blobs, Claim, Counts, Difference, Earlier, Entry, KindOrFamily,
    MemoryStore, Page, Passed, Position, ReadError, Reader, Scope, Store, StoreError, StoreId,
    Stored, Writer,
};

/// A store on SQLite in a home of the kit. The home is removed once the store and every reader
/// made from it are gone, so that no file is open when it goes.
struct OnDisk {
    store: SqliteStore,
    home: Arc<Home>,
}

/// A reader of an [`OnDisk`].
struct OnDiskReader {
    reader: SqliteReader,
    _home: Arc<Home>,
}

/// A new, empty store with an id of its own.
fn make() -> OnDisk {
    static SEED: AtomicU64 = AtomicU64::new(0);
    let home = Home::new("store-suite").expect("a home of the kit");
    let clock = SimulatedClock::new(Timestamp::MIN);
    let entropy = SeededEntropy::new(SEED.fetch_add(1, Ordering::Relaxed));
    let made = draw(&clock, &entropy).expect("a seeded source never fails");
    let opened = SqliteStore::open_for_a_test(home.folder(), made)
        .unwrap_or_else(|error| panic!("a new store opens: {error}"));
    on_disk(opened.store, home)
}

/// A copy of a store as a restore leaves it: the copy that `hive db backup` makes
/// ([`backup::backup`]), into a new home, opened there.
fn copy(of: &OnDisk) -> OnDisk {
    let home = Home::new("store-suite-copy").expect("a home of the kit");
    backup::backup(of.store.file(), &home.folder().join(FILE))
        .unwrap_or_else(|error| panic!("a store is copied: {error}"));
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(0)).expect("a seeded source never fails");
    let opened = SqliteStore::open_for_a_test(home.folder(), made)
        .unwrap_or_else(|error| panic!("a copy opens: {error}"));
    on_disk(opened.store, home)
}

/// A store of the suite in its home. It syncs nothing, so a commit of its own waits for no disk.
/// The test `a_store_opened_as_the_daemon_opens_it_syncs_each_commit` holds the sync of the
/// daemon's store.
fn on_disk(store: SqliteStore, home: Home) -> OnDisk {
    OnDisk {
        store,
        home: Arc::new(home),
    }
}

impl Writer for OnDisk {
    fn store(&self) -> StoreId {
        Writer::store(&self.store)
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        self.store.append(batch)
    }

    fn claim(
        &mut self,
        project: ProjectId,
        name: &RunName,
        run: RunId,
    ) -> Result<Claim, StoreError> {
        self.store.claim(project, name, run)
    }
}

impl Blobs for OnDisk {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        self.store.put(body)
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        Blobs::get(&self.store, body)
    }
}

impl Store for OnDisk {
    type Reader = OnDiskReader;

    fn reader(&self) -> OnDiskReader {
        OnDiskReader {
            reader: self.store.reader(),
            _home: Arc::clone(&self.home),
        }
    }
}

impl Reader for OnDiskReader {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.reader.read(scope, after, limit)
    }

    fn of_kind(
        &self,
        kind: &KindName,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.reader.of_kind(kind, after, limit)
    }

    fn of_kinds(
        &self,
        kinds: &[KindOrFamily],
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        self.reader.of_kinds(kinds, after, limit)
    }

    fn ids_of(
        &self,
        scope: &Scope,
        until: u64,
        page: NonZeroUsize,
    ) -> Result<Vec<(Uuid, Option<SessionId>)>, StoreError> {
        self.reader.ids_of(scope, until, page)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        self.reader.earlier(id, before)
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

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

crate::store_suite!(make, copy);

/// The store on SQLite gives the earlier places of an id (`Reader::earlier`), through the wrapper
/// that the suite runs on, so that a wrapper that does not pass the method through fails here: an
/// id that it never held has none. The property of the suite takes a store that refuses at every
/// call, and fails one that gives for some ids, so on SQLite it holds every place.
#[test]
fn the_store_on_sqlite_gives_the_earlier_places_of_an_id() {
    let earlier = make().reader().earlier(Uuid::nil(), u64::MAX);
    assert!(
        matches!(earlier.as_deref(), Ok([])),
        "the store on SQLite gives the earlier places of an id, and none of an id that it never held: {earlier:?}. Look at read::earlier in crates/hive-store/src/sqlite/read.rs"
    );
}

/// A read of a kind finds the rows by their column and judges them by their texts
/// (`Reader::of_kind`), through the wrapper that the suite runs on. A row without a kind is given
/// for the kind that its text states, and one that the column calls another kind is given for
/// neither, since the append writes the column from the text. A row whose text is no event fails a
/// read of every event, and of the reads of a kind that of its own alone.
#[test]
fn the_store_on_sqlite_finds_a_kind_by_its_column_and_judges_it_by_its_text() {
    let mut on_disk = make();
    let event = |n: u8, kind: &str| {
        let id = format!("00000000-0000-7000-8000-0000000000{n:02}");
        json!({ "id": id, "kind": kind }).to_string()
    };
    let (one, other) = ("zz_one.kind", "zz_other.kind");
    let texts = [
        (1, one),
        (2, other),
        (3, one),
        (4, one),
        (5, other),
        (6, one),
    ];
    on_disk
        .append(texts.iter().map(|(n, kind)| event(*n, kind)).collect())
        .expect("the store takes the events");
    let changes = |on_disk: &OnDisk, kind: &str| -> Result<Vec<u64>, ReadError> {
        let kind = KindName::try_from(kind.to_owned()).expect("a name of a kind");
        let read = on_disk
            .reader()
            .of_kind(&kind, None, NonZeroUsize::MIN.saturating_add(9))?;
        assert!(!read.more, "{read:?}");
        assert_eq!(read.until.map(|until| until.change().get()), Some(6));
        let events = read.entries.iter().filter_map(Entry::event);
        Ok(events.map(|event| event.position.change().get()).collect())
    };
    let row = |on_disk: &OnDisk, sql: &str| {
        assert_eq!(on_disk.store.connection.execute(sql, []).expect(sql), 1);
    };
    assert_eq!(changes(&on_disk, one).expect("they read"), [1, 3, 4, 6]);
    assert_eq!(changes(&on_disk, other).expect("they read"), [2, 5]);
    row(&on_disk, "UPDATE events SET kind = NULL WHERE change = 3");
    row(
        &on_disk,
        "UPDATE events SET kind = 'zz_other.kind' WHERE change = 4",
    );
    assert_eq!(changes(&on_disk, one).expect("they read"), [1, 3, 6]);
    assert_eq!(changes(&on_disk, other).expect("they read"), [2, 5]);
    row(&on_disk, "UPDATE events SET text = '[]' WHERE change = 5");
    assert_eq!(changes(&on_disk, one).expect("they read"), [1, 3, 6]);
    let failed = changes(&on_disk, other);
    assert!(matches!(failed, Err(ReadError::Store(_))), "{failed:?}");
    let whole = on_disk.reader().read(&Scope::All, None, NonZeroUsize::MAX);
    assert!(matches!(whole, Err(ReadError::Store(_))), "{whole:?}");
}

// The store against the store in memory, which the suite holds to the contract: the same appends
// give the same answers, positions and pages, and a repeat changes nothing of the log.

/// Ids of runs and of sessions that the texts of a case move their events to, so that an id
/// leaves one scope for another.
const MOVES: [&str; 3] = [
    "00000000-0000-7000-8000-000000000001",
    "00000000-0000-7000-8000-000000000002",
    "00000000-0000-7000-8000-000000000003",
];

/// Another text of the same event: from another source, at another time, in another version, or
/// in another run or session, and read by this build or not.
#[derive(Clone, Debug)]
struct Other {
    source: Option<Value>,
    at: Option<Value>,
    version: Option<Option<Value>>,
    run: Option<Value>,
    session: Option<Value>,
}

impl Other {
    /// The other text of a text, where the text is a JSON object.
    fn of(&self, text: &str) -> Option<String> {
        let mut value: Value = serde_json::from_str(text).ok()?;
        let fields = value.as_object_mut()?;
        set(fields, "source", self.source.clone());
        set(fields, "at", self.at.clone());
        for (name, part) in [
            ("version", &self.version),
            ("run", &self.run.clone().map(Some)),
            ("session", &self.session.clone().map(Some)),
        ] {
            if let Some(part) = part {
                set(fields, name, part.clone());
            }
        }
        Some(value.to_string())
    }
}

/// Sets a field of a text, or leaves it out where the value is `None`.
fn set(fields: &mut Map<String, Value>, name: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            fields.insert(name.to_owned(), value);
        }
        None => {
            fields.remove(name);
        }
    }
}

fn other() -> BoxedStrategy<Other> {
    let sources = vec![
        "hive",
        "launch_stream",
        "hook",
        "telemetry",
        "status_line",
        "transcript_import",
        "zz_later",
    ];
    let source = prop_oneof![
        6 => select(sources).prop_map(|name| Some(json!(name))),
        1 => select(vec![json!("API"), json!(7)]).prop_map(Some),
        1 => Just(None),
    ];
    let at = prop_oneof![
        6 => timestamp().prop_map(|at| Some(json!(at))),
        1 => Just(Some(json!("yesterday"))),
        1 => Just(None),
    ];
    let version = prop_oneof![
        3 => Just(None),
        1 => (1..4_u32).prop_map(|version| Some(Some(json!(version)))),
        1 => Just(Some(None)),
    ];
    let moved = || {
        prop_oneof![
            2 => Just(None),
            1 => select(MOVES.to_vec()).prop_map(|id| Some(json!(id))),
        ]
    };
    (source, at, version, moved(), moved())
        .prop_map(|(source, at, version, run, session)| Other {
            source,
            at,
            version,
            run,
            session,
        })
        .boxed()
}

/// The text of an event as this build writes it.
fn text_of(event: &Event) -> String {
    serde_json::to_string(event).unwrap_or_else(|error| panic!("an event is JSON: {error}"))
}

/// One text as a node sends it, with up to two other texts of the same event: an event of any
/// kind, one that this build keeps unread, one changed in its data, or one that is no event.
fn texts_of_one_event() -> BoxedStrategy<Vec<String>> {
    let text = prop_oneof![
        6 => event_of(data()).prop_map(|event| text_of(&event)),
        2 => unread_text().prop_map(|(text, _)| text),
        1 => changed_text(data()),
        1 => select(vec![
            "no JSON".to_owned(),
            r#"{"kind":"run.started"}"#.to_owned(),
            "[1]".to_owned(),
        ]),
    ];
    (text, vec(other(), 0..3))
        .prop_map(|(text, others)| {
            let others = others.iter().filter_map(|other| other.of(&text));
            core::iter::once(text.clone()).chain(others).collect()
        })
        .boxed()
}

/// The starts of two runs of one project under one name.
fn two_starts() -> BoxedStrategy<Vec<String>> {
    let started = generators()
        .into_iter()
        .find(|generator| generator.name == "run.started")
        .unwrap_or_else(|| panic!("hive-core has no generator of run.started"));
    (event_of(started.data.clone()), event_of(started.data))
        .prop_map(|(one, two)| {
            let one = serde_json::to_value(&one).expect("an event is JSON");
            let mut two = serde_json::to_value(&two).expect("an event is JSON");
            two["data"]["project"] = one["data"]["project"].clone();
            two["data"]["name"] = one["data"]["name"].clone();
            vec![one.to_string(), two.to_string()]
        })
        .boxed()
}

/// Batches of texts as nodes send them, the texts of one event in any order across them.
fn batches() -> BoxedStrategy<Vec<Vec<String>>> {
    let item = prop_oneof![8 => texts_of_one_event(), 1 => two_starts()];
    vec(item, 1..8)
        .prop_map(|items| items.concat())
        .prop_shuffle()
        .prop_flat_map(|texts| {
            let count = texts.len();
            (Just(texts), vec(1..5_usize, count))
        })
        .prop_map(|(texts, sizes)| {
            let mut texts = texts.into_iter().peekable();
            let mut batches = Vec::new();
            for size in sizes {
                if texts.peek().is_none() {
                    break;
                }
                batches.push(texts.by_ref().take(size).collect());
            }
            batches
        })
        .boxed()
}

/// An entry of a page, as two stores that hold the same log give it alike.
#[derive(PartialEq, Debug)]
enum Seen {
    Event {
        position: Position,
        text: String,
        again: bool,
    },
    Left {
        id: Uuid,
        position: Position,
    },
}

impl Seen {
    fn of(entry: &Entry) -> Self {
        match entry {
            Entry::Event(stored) => Self::Event {
                position: stored.position,
                text: stored.text.get().to_owned(),
                again: stored.again,
            },
            Entry::Left { id, position } => Self::Left {
                id: *id,
                position: *position,
            },
        }
    }
}

/// Every page of a scope from a cursor on, as a follower reads them: what each gave, and the
/// `until` of the last.
fn every_page(
    reader: &dyn Reader,
    scope: &Scope,
    mut after: Option<Position>,
    limit: NonZeroUsize,
) -> Result<(Vec<Vec<Seen>>, Option<Position>), String> {
    let mut pages = Vec::new();
    loop {
        let page = reader
            .read(scope, after.as_ref(), limit)
            .map_err(|error| error.to_string())?;
        pages.push(page.entries.iter().map(Seen::of).collect());
        if !page.more {
            return Ok((pages, page.until));
        }
        if page.until == after {
            return Err(format!("a page after {after:?} moved on from nothing"));
        }
        after = page.until;
    }
}

/// The scopes of a case: every scope, the runs and the sessions that texts move events to, and
/// the run and the session of the first events.
fn scopes_of(texts: &[String]) -> Vec<Scope> {
    let mut scopes = vec![Scope::All];
    for id in MOVES {
        scopes.push(Scope::Run(id.parse().expect("an id of a run")));
        scopes.push(Scope::Session(id.parse().expect("an id of a session")));
    }
    let stated = texts.iter().filter_map(|text| {
        let raw = serde_json::from_str::<Box<RawValue>>(text).ok()?;
        ReadEvent::from_text_stated(raw)
            .ok()
            .map(|(_, stated)| stated)
    });
    for stated in stated.take(2) {
        scopes.extend(stated.run.map(Scope::Run));
        scopes.extend(stated.session.map(Scope::Session));
    }
    scopes
}

/// The position that an append gave, where it made a change.
fn made_at(made: &Appended) -> Option<Position> {
    match made {
        Appended::New(position) | Appended::Replaced { position, .. } => Some(*position),
        Appended::Kept { .. } | Appended::Refused(_) => None,
    }
}

/// The record of a difference, as two stores that hold the same log give it alike.
fn difference_of(reader: &dyn Reader, id: Uuid) -> Result<Option<(u64, String, String)>, String> {
    let difference = reader.difference(id).map_err(|error| error.to_string())?;
    Ok(difference.map(|difference| {
        (
            difference.count,
            format!("{:?}", difference.parts),
            difference.first.get().to_owned(),
        )
    }))
}

/// The ids and the starts of the texts of a case.
fn ids_and_starts(texts: &[String]) -> (Vec<Uuid>, Vec<(ProjectId, RunName)>) {
    let mut ids = Vec::new();
    let mut starts = Vec::new();
    for text in texts {
        let Ok(raw) = serde_json::from_str::<Box<RawValue>>(text) else {
            continue;
        };
        let Ok((event, _)) = ReadEvent::from_text_stated(raw) else {
            continue;
        };
        ids.push(event.id());
        if let Some((project, name, _)) = super::append::start_of(&event) {
            starts.push((project, name.clone()));
        }
    }
    (ids, starts)
}

/// Fails a case with a store's error.
fn failed(error: impl core::fmt::Display) -> TestCaseError {
    TestCaseError::fail(error.to_string())
}

#[test]
fn the_store_gives_what_the_store_in_memory_gives() {
    let mut runner = TestRunner::new(config());
    let held = runner.run(&batches(), |batches| {
        let mut disk = make();
        let mut memory = MemoryStore::new(Writer::store(&disk));
        let mut cursors = vec![None];
        for batch in &batches {
            let on_disk = disk.append(batch.clone()).map_err(failed)?;
            let in_memory = memory.append(batch.clone()).map_err(failed)?;
            prop_assert_eq!(&on_disk, &in_memory, "the answers to {:?}", batch);
            cursors.extend(on_disk.iter().filter_map(made_at).map(Some));
        }
        let texts = batches.concat();
        let (on_disk, in_memory) = (disk.reader(), memory.reader());
        for scope in scopes_of(&texts) {
            for cursor in &cursors {
                for limit in [NonZeroUsize::MIN, NonZeroUsize::new(4).expect("4 is no 0")] {
                    prop_assert_eq!(
                        every_page(&on_disk, &scope, *cursor, limit),
                        every_page(&in_memory, &scope, *cursor, limit),
                        "the pages of {:?} after {:?}, {} at a time",
                        scope,
                        cursor,
                        limit
                    );
                }
            }
        }
        prop_assert_eq!(
            on_disk.counts().map_err(failed)?,
            in_memory.counts().map_err(failed)?
        );
        let (ids, starts) = ids_and_starts(&texts);
        for id in ids {
            prop_assert_eq!(difference_of(&on_disk, id), difference_of(&in_memory, id));
            let held = |reader: &dyn Reader| {
                reader
                    .get(id)
                    .map(|held| held.map(|stored| (stored.position, stored.text.get().to_owned())))
                    .map_err(|error| error.to_string())
            };
            prop_assert_eq!(held(&on_disk), held(&in_memory));
        }
        for (project, name) in starts {
            prop_assert_eq!(
                on_disk.run_named(project, &name).map_err(failed)?,
                in_memory.run_named(project, &name).map_err(failed)?
            );
        }
        Ok(())
    });
    if let Err(error) = held {
        panic!("the store on SQLite does not give what the store in memory gives: {error}");
    }
}

/// Where a repeat of a text is sent again: at the end of the batch that sent it first, or in a
/// batch of its own after that batch or a later one.
#[derive(Clone, Copy, Debug)]
struct Repeat {
    text: usize,
    later: usize,
    inside: bool,
}

/// A batch as a case sends it: each text with whether it repeats one sent before.
type Sent = Vec<(String, bool)>;

/// The batches of a case with its repeats sent among them, each after the text that it repeats.
fn with_repeats(batches: &[Vec<String>], repeats: &[Repeat]) -> Vec<Sent> {
    let mut places = Vec::new();
    for (at, batch) in batches.iter().enumerate() {
        places.extend((0..batch.len()).map(|offset| (at, offset)));
    }
    let mut sent: Vec<Sent> = batches
        .iter()
        .map(|batch| batch.iter().map(|text| (text.clone(), false)).collect())
        .collect();
    let mut after: Vec<Vec<Sent>> = vec![Vec::new(); batches.len()];
    for repeat in repeats {
        let (first, offset) = places[repeat.text % places.len()];
        let again = (batches[first][offset].clone(), true);
        if repeat.inside {
            sent[first].push(again);
        } else {
            let later = first + repeat.later % (batches.len() - first);
            after[later].push(vec![again]);
        }
    }
    sent.into_iter()
        .zip(after)
        .flat_map(|(batch, repeats)| core::iter::once(batch).chain(repeats))
        .collect()
}

#[test]
fn any_interleaving_of_appends_and_repeats_gives_the_same_log() {
    let repeat =
        (any::<usize>(), any::<usize>(), any::<bool>()).prop_map(|(text, later, inside)| Repeat {
            text,
            later,
            inside,
        });
    let cases = (batches(), vec(repeat, 1..8));
    let mut runner = TestRunner::new(config());
    let held = runner.run(&cases, |(batches, repeats)| {
        let mut disk = make();
        let mut once = MemoryStore::new(Writer::store(&disk));
        let mut alone = Vec::new();
        for batch in &batches {
            alone.extend(once.append(batch.clone()).map_err(failed)?);
        }
        let mut answers = Vec::new();
        for batch in with_repeats(&batches, &repeats) {
            let texts = batch.iter().map(|(text, _)| text.clone()).collect();
            let made = disk.append(texts).map_err(failed)?;
            answers.extend(batch.into_iter().map(|(_, repeat)| repeat).zip(made));
        }
        // Each text that is no repeat gets the answer it gets where no repeat is sent, and a
        // repeat changes nothing: it is kept out, or refused as its first text was.
        let (again, first): (Vec<_>, Vec<_>) = answers.into_iter().partition(|(repeat, _)| *repeat);
        let first: Vec<Appended> = first.into_iter().map(|(_, made)| made).collect();
        prop_assert_eq!(&first, &alone, "the answers to the texts sent once");
        for (_, made) in again {
            prop_assert!(
                made_at(&made).is_none(),
                "a repeat made a change: {:?}",
                made
            );
        }
        let (on_disk, in_memory) = (disk.reader(), once.reader());
        let all = |reader: &dyn Reader| every_page(reader, &Scope::All, None, NonZeroUsize::MAX);
        prop_assert_eq!(
            all(&on_disk),
            all(&in_memory),
            "the log, with {} repeats",
            repeats.len()
        );
        // The counts of the texts kept out, refused and contested count the repeats too; those
        // of the log do not.
        let (with, without) = (
            on_disk.counts().map_err(failed)?,
            in_memory.counts().map_err(failed)?,
        );
        prop_assert_eq!(
            (with.held, with.unread, with.replaced, with.differing),
            (
                without.held,
                without.unread,
                without.replaced,
                without.differing
            )
        );
        let (_, starts) = ids_and_starts(&batches.concat());
        for (project, name) in starts {
            prop_assert_eq!(
                on_disk.run_named(project, &name).map_err(failed)?,
                in_memory.run_named(project, &name).map_err(failed)?
            );
        }
        Ok(())
    });
    if let Err(error) = held {
        panic!("a repeat changed the log of the store on SQLite: {error}");
    }
}
