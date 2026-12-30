//! Rows of the log that do not read, one kind of damage after the other on every way to read, and
//! drawn ones in drawn numbers: the log around them is the log without the damage, what follows it is
//! what follows a log with events of a later build in their place, and the rows stay as they are.

use core::num::NonZeroUsize;
use std::collections::BTreeMap;
use std::path::Path;

use hive_core::body::BodyRef;
use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::KindName;
use hive_core::id::{ProjectId, RunId, SessionId};
use hive_core::name::RunName;
use hive_core::strategy::config;
use hive_testkit::golden::samples::Sample;
use hive_testkit::runner::home::Home;
use proptest::prelude::*;
use proptest::sample::select;
use proptest::test_runner::{Config, TestCaseError, TestRunner};
use rusqlite::params;
use serde_json::Value;

use super::*;
use crate::contract::{
    Appended, BlobError, Blobs, Claim, Counts, Entry, KindOrFamily, MemoryStore, Page, Part,
    Passed, ReadError, Reader, Scope, Stale, Store, Writer,
};
use crate::log::fold::MemoryFolds;
use crate::log::fold::play::short_hold;
use crate::log::fold::tests::mark;
use crate::log::follow::{Followers, Refolding, refolded_as_followed};
use crate::projections::cost::amounts::Amounts;
use crate::projections::cost::day::Zone;
use crate::projections::cost::{Cost, sample};
use crate::projections::limits::Limits;
use crate::projections::tasks::Tasks;
use crate::projections::time::Time;
use crate::projections::tree::activity::Activity;
use crate::projections::tree::decisions::Decisions;
use crate::projections::tree::{KINDS, Tree};
use crate::sqlite::append;
use crate::sqlite::backup::{self, Depth};
use crate::sqlite::rollup::{NotRolled, RollUp};
use crate::sqlite::{FILE, OpenError, SqliteReader, SqliteStore};

/// A damage of one row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Harm {
    /// The text ends in its middle.
    Cut,
    /// The text is no JSON.
    NoJson,
    /// The text is empty.
    Empty,
    /// The text is a list.
    List,
    /// The text is an object without an id.
    NoId,
    /// The text is no UTF-8.
    NoUtf8,
    /// The text is zeros.
    Zeros,
    /// The second half of the text is zeros.
    HalfZeros,
    /// The text states another id.
    OtherId,
    /// The text is that of the row beside it.
    OtherRow,
    /// A letter of the kind in the text is another one.
    Letter,
    /// The column holds another id.
    OtherColumn,
    /// The check of the change is gone.
    NoCheck,
    /// The check of the change is no number that a check is.
    NoSuchCheck,
}

const HARMS: [(Harm, NotRead); 14] = [
    (Harm::Cut, NotRead::NoJson),
    (Harm::NoJson, NotRead::NoJson),
    (Harm::Empty, NotRead::NoJson),
    (Harm::List, NotRead::NoEvent),
    (Harm::NoId, NotRead::NoEvent),
    (Harm::NoUtf8, NotRead::NoText),
    (Harm::Zeros, NotRead::NoJson),
    (Harm::HalfZeros, NotRead::NoJson),
    (Harm::OtherId, NotRead::OtherId),
    (Harm::OtherRow, NotRead::OtherId),
    (Harm::Letter, NotRead::ReadBefore),
    (Harm::OtherColumn, NotRead::OtherId),
    (Harm::NoCheck, NotRead::NoCheck),
    (Harm::NoSuchCheck, NotRead::NoCheck),
];

/// Whether this build reads the event of a text.
fn is_read(text: &str) -> bool {
    let event = serde_json::from_str(text).expect("a text is JSON");
    matches!(
        ReadEvent::from_text(event).expect("a text is an event"),
        ReadEvent::Read(_)
    )
}

/// The id that the column of a change holds after [`Harm::OtherColumn`].
fn other_id(change: u64) -> Uuid {
    Uuid::from_u64_pair(0x00EE_00EE_0000_7000, 0x8000_0000_0000_0000 | change)
}

impl Harm {
    /// Whether the row is read as its event all the same.
    fn reads(self) -> bool {
        matches!(self, Self::NoCheck | Self::NoSuchCheck)
    }

    /// The same, or another one where a letter would change nothing of what is known of the row: the event
    /// of `text` is one of a later build already.
    fn over(self, text: &str) -> Self {
        match self {
            Self::Letter if !is_read(text) => Self::Cut,
            harm => harm,
        }
    }

    /// Damages the row of a change.
    fn done(self, connection: &Connection, change: u64) {
        let text = match self {
            Self::Cut => "substr(text, 1, length(text) / 2)",
            Self::NoJson => "'nothing of an event'",
            Self::Empty => "''",
            Self::List => "'[]'",
            Self::NoId => r#"'{"n":5}'"#,
            Self::NoUtf8 => "CAST(x'fffeff' AS TEXT)",
            Self::Zeros => "CAST(zeroblob(300) AS TEXT)",
            Self::HalfZeros => {
                "CAST(substr(text, 1, length(text) / 2) || CAST(zeroblob(length(text) / 2) AS TEXT) AS TEXT)"
            }
            Self::OtherId => "json_set(text, '$.id', '00000000-0000-7000-8000-0000000000a1')",
            Self::OtherRow => {
                "(SELECT o.text FROM events o WHERE o.change <> ?1 ORDER BY abs(o.change - ?1) LIMIT 1)"
            }
            Self::Letter => r#"replace(text, '"kind":"' || kind, '"kind":"x' || substr(kind, 2))"#,
            Self::OtherColumn | Self::NoCheck | Self::NoSuchCheck => "text",
        };
        let at = i64::try_from(change).expect("a small change");
        connection
            .execute_batch("PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON")
            .expect("the rules of the schema are off");
        let changed = match self {
            Self::OtherColumn => connection.execute(
                "UPDATE events SET id = ?2 WHERE change = ?1",
                params![at, other_id(change).as_bytes()],
            ),
            Self::NoCheck => connection.execute("DELETE FROM changes WHERE change = ?1", [at]),
            Self::NoSuchCheck => connection.execute(
                r#"UPDATE changes SET "check" = 99999999999 WHERE change = ?1"#,
                [at],
            ),
            _ => connection.execute(
                &format!("UPDATE events SET text = {text} WHERE change = ?1"),
                [at],
            ),
        };
        assert_eq!(
            changed.expect("the row is damaged"),
            1,
            "{self:?}, {change}"
        );
        connection
            .execute_batch("PRAGMA foreign_keys = ON; PRAGMA ignore_check_constraints = OFF")
            .expect("the rules of the schema are on");
    }

    /// The text of an event of a later build with the envelope that the row still states: the text
    /// that came, without its data. A row that reads all the same is the text that came.
    fn later(self, text: &str, change: u64) -> String {
        if self.reads() {
            return text.to_owned();
        }
        let mut value: Value = serde_json::from_str(text).expect("a text is JSON");
        let fields = value.as_object_mut().expect("an event is an object");
        fields.remove("data");
        if self == Self::OtherColumn {
            fields.insert("id".to_owned(), json!(other_id(change)));
        }
        value.to_string()
    }
}

/// A store in a home of its own whose rows are damaged as they come: each change of `harms` after the
/// batch that made it, and before anything reads it.
pub(super) struct Hurt {
    pub(super) store: SqliteStore,
    harms: BTreeMap<u64, Harm>,
    pub(super) home: Home,
}

impl Hurt {
    pub(super) fn new(word: &str, harms: BTreeMap<u64, Harm>) -> Self {
        let home = Home::new(word).expect("a home of the kit");
        let store = opened(&home).unwrap_or_else(|error| panic!("the store opens: {error}"));
        Self { store, harms, home }
    }

    /// The store closed and opened again.
    fn again(self) -> Self {
        let Self { store, harms, home } = self;
        store.close().expect("the store closes");
        let store = opened(&home).unwrap_or_else(|error| panic!("the store opens: {error}"));
        Self { store, harms, home }
    }
}

pub(super) fn opened(home: &Home) -> Result<SqliteStore, OpenError> {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
    SqliteStore::open_for_a_test(home.folder(), made).map(|opened| opened.store)
}

impl Writer for Hurt {
    fn store(&self) -> StoreId {
        Writer::store(&self.store)
    }

    fn append(&mut self, batch: Vec<String>) -> Result<Vec<Appended>, StoreError> {
        let made = self.store.append(batch)?;
        // The test writes on the same connection next, and a pass of the checkpointer holds the lock of the writer for
        // a moment.
        (self.store.checkpoints).settled(core::time::Duration::from_secs(60));
        for made in &made {
            if let Appended::New(position) = made
                && let Some(harm) = self.harms.remove(&position.change().get())
            {
                harm.done(&self.store.connection, position.change().get());
            }
        }
        Ok(made)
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

impl Blobs for Hurt {
    fn put(&mut self, body: Passed) -> Result<BodyRef, BlobError> {
        self.store.put(body)
    }

    fn get(&self, body: &BodyRef) -> Result<Vec<u8>, BlobError> {
        Blobs::get(&self.store, body)
    }
}

impl Store for Hurt {
    type Reader = SqliteReader;

    fn reader(&self) -> SqliteReader {
        self.store.reader()
    }
}

pub(super) fn texts() -> Vec<String> {
    Sample::Ep7.read().expect("the sample reads").texts
}

pub(super) fn limit(of: usize) -> NonZeroUsize {
    NonZeroUsize::new(of).expect("a page holds an event")
}

/// The events of a read, page after page to its end.
fn read(mut page: impl FnMut(Option<&Position>) -> Page) -> Vec<Stored> {
    read_on(|at| Ok(page(at))).expect("each page reads")
}

/// The events of a read, page after page to its end, or what the page said that did not read.
pub(super) fn read_on(
    mut page: impl FnMut(Option<&Position>) -> Result<Page, ReadError>,
) -> Result<Vec<Stored>, String> {
    let (mut events, mut at) = (Vec::new(), None);
    loop {
        let read = page(at.as_ref()).map_err(|error| error.to_string())?;
        events.extend(read.entries.iter().filter_map(Entry::event).cloned());
        let change = |at: Option<Position>| at.map(|at| at.change());
        assert!(
            !read.more || change(read.until) > change(at),
            "a page goes on"
        );
        at = read.until;
        if !read.more {
            return Ok(events);
        }
    }
}

/// The events that each way to read gives that meets the row of `of`, beside the name of the way.
fn ways(store: &SqliteStore, of: &Stated) -> Vec<(&'static str, Vec<Stored>)> {
    let reader = store.reader();
    let pinned = store.pinned().expect("the store is pinned");
    let ahead = store.log_ahead();
    let kind: KindName = of.kind.clone().expect("the event states its kind");
    let kinds = [KindOrFamily::Kind(kind.clone())];
    let run = Scope::Run(of.run.expect("the event states its run"));
    let session = Scope::Session(of.session.expect("the event states its session"));
    let pages = |reader: &dyn Reader, scope: &Scope, size: usize| {
        read(|at| reader.read(scope, at, limit(size)).expect("a page reads"))
    };
    vec![
        ("in pages of 7", pages(&reader, &Scope::All, 7)),
        ("in one page", pages(&reader, &Scope::All, usize::MAX)),
        ("ahead", pages(&ahead, &Scope::All, 7)),
        ("pinned", pages(&pinned, &Scope::All, 100)),
        ("a run", pages(&reader, &run, 7)),
        ("a session", pages(&reader, &session, 7)),
        (
            "a kind",
            read(|at| reader.of_kind(&kind, at, limit(7)).expect("a page reads")),
        ),
        (
            "some kinds",
            read(|at| reader.of_kinds(&kinds, at, limit(7)).expect("a page reads")),
        ),
        (
            "an id",
            Vec::from_iter(reader.get(of.id).expect("the id reads")),
        ),
    ]
}

/// What the file holds of the row of a change, byte for byte.
fn row_of(store: &SqliteStore, change: u64) -> Vec<Option<String>> {
    (store.connection)
        .query_row(
            r#"SELECT hex(id), first, at, kind, version, source, hex(run), hex(session), unread, hex(CAST(text AS BLOB)), (SELECT c."check" FROM changes c WHERE c.change = e.change) FROM events e WHERE change = ?1"#,
            [i64::try_from(change).expect("a small change")],
            |row| {
                (0..11)
                    .map(|at| {
                        Ok(match row.get_ref(at)? {
                            ValueRef::Null => None,
                            ValueRef::Integer(number) => Some(number.to_string()),
                            other => Some(other.as_str()?.to_owned()),
                        })
                    })
                    .collect()
            },
        )
        .expect("the row is there")
}

/// The change that [`each_damage_gives_an_unread_event_at_its_place_on_every_way_to_read`] damages.
const AT: u64 = 40;

#[test]
fn each_damage_gives_an_unread_event_at_its_place_on_every_way_to_read() {
    let mut texts = texts();
    texts.truncate(64);
    for (harm, why) in HARMS {
        let mut hurt = Hurt::new("damaged-each", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        let before = hurt.store.counts().expect("they read");
        let of = (hurt.store.reader().get(id_at(&texts, AT)))
            .expect("it reads")
            .expect("the id is held")
            .stated;
        let whole = ways(&hurt.store, &of);
        harm.done(&hurt.store.connection, AT);
        let mut hurt = hurt.again();
        let row = row_of(&hurt.store, AT);
        let count = hurt.store.damaged_rows();
        assert_eq!(count.count(), 0, "no read met it yet");
        let id = match harm {
            Harm::OtherColumn => other_id(AT),
            _ => of.id,
        };
        let mut states = of.clone();
        states.id = id;
        for ((way, whole), (_, now)) in whole.into_iter().zip(ways(&hurt.store, &states)) {
            let what = format!("{harm:?}, {way}");
            assert_eq!(now.len(), whole.len(), "{what}: no event more or less");
            let mut met = 0;
            for (now, whole) in now.iter().zip(&whole) {
                assert_eq!(now.position.change(), whole.position.change(), "{what}");
                assert_eq!(now.again, whole.again, "{what}");
                if now.position.change().get() != AT {
                    assert_eq!(now.position, whole.position, "{what}");
                    assert_eq!(now.text.get(), whole.text.get(), "{what}");
                    continue;
                }
                met += 1;
                if harm.reads() {
                    assert_eq!(now.position.check(), 0, "{what}");
                    assert_eq!(now.text.get(), whole.text.get(), "{what}");
                    assert_eq!(now.event, whole.event, "{what}");
                    continue;
                }
                assert_eq!(now.position, whole.position, "{what}");
                assert!(matches!(now.event, ReadEvent::Unread(_)), "{what}");
                assert_eq!(now.event.id(), id, "{what}");
                assert_eq!(now.stated, states, "{what}: its envelope is known");
                let said: Value = serde_json::from_str(now.text.get()).expect("it is JSON");
                let says = json!({ "change": AT, "why": why.to_string() });
                assert_eq!(said[FIELD], says, "{what}");
                assert!(said.get("data").is_none(), "{what}");
            }
            assert_eq!(met, 1, "{what}");
        }
        // It is counted once, however often it was met, and it is an event that this build does not
        // read, unless its check alone is lost.
        assert_eq!(count.count(), 1, "{harm:?}");
        let rows = count.rows();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].change.get(), rows[0].why), (AT, why));
        assert_eq!(rows[0].stated, states);
        let not_read = u64::from(!harm.reads());
        assert_eq!(count.unknown(), not_read, "{harm:?}");
        let unread = Counts {
            unread: before.unread + not_read,
            ..before
        };
        assert_eq!(hurt.store.counts().expect("they read"), unread, "{harm:?}");
        // The other text of the log is taken after it, and the row is as the damage left it.
        let made = hurt.append(vec![texts[0].replacen(
            &id_at(&texts, 1).to_string(),
            "00000000-0000-7000-8000-0000000000b1",
            1,
        )]);
        let made = made.expect("the text is taken");
        assert!(
            matches!(&made[..], [Appended::New(position)] if position.change().get() == 65),
            "{harm:?}: {made:?}"
        );
        assert_eq!(row_of(&hurt.store, AT), row, "{harm:?}");
        // The check of the file names it by the same words, and counts it.
        hurt.store.close().expect("the store closes");
        let file = hurt.home.folder().join(FILE);
        let found = backup::check(&file, Depth::Full).expect("the file is checked");
        assert_eq!(found.damaged, rows, "{harm:?}");
        assert!(found.problems.contains(&rows[0].to_string()), "{harm:?}");
        // The copy says how many of its rows do not read, and one that lost its check alone does. It lacks nothing that
        // the store gives.
        let copy = backup::backup(&file, &hurt.home.folder().join("copy.db"));
        let copy = copy.expect("the file is copied");
        let unread = usize::from(!harm.reads());
        assert_eq!((copy.unread, copy.lacks), (unread, 0), "{harm:?}");
        let quick = backup::check(&file, Depth::Quick).expect("the file is checked");
        assert_eq!(
            quick.damaged,
            [],
            "{harm:?}: SQLite holds the row for whole"
        );
    }
}

/// The check of a change is made of that of the change before. Where the row of one is lost, its own row says so, and
/// nothing is said of the event behind it.
#[test]
fn a_lost_check_says_nothing_of_the_event_behind_it() {
    let mut texts = texts();
    texts.truncate(20);
    let mut hurt = Hurt::new("damaged-check", BTreeMap::from([(9, Harm::NoCheck)]));
    hurt.append(texts).expect("the texts are taken");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    let found = backup::check(&home.folder().join(FILE), Depth::Full).expect("it is checked");
    let named: Vec<u64> = found.damaged.iter().map(|row| row.change.get()).collect();
    assert_eq!(named, [9]);
    let of_events = |said: &&String| said.contains("is not the check of its event");
    assert_eq!(found.problems.iter().find(of_events), None);
}

/// A later build read an event of its own, and this build opens the store after it. Where the check of the change is
/// lost as well, nothing says that the text came so, and the row is damaged for the store, for the check of its file and
/// for a copy alike.
#[test]
fn an_event_of_a_later_build_without_its_check_is_damaged_everywhere() {
    let mut texts = texts();
    texts.truncate(64);
    let at = usize::try_from(AT - 1).expect("a small change");
    let kind =
        serde_json::from_str::<Value>(&texts[at]).expect("a text is JSON")["kind"].to_string();
    texts[at] = texts[at].replacen(&kind, r#""later.mark""#, 1);
    for (harm, damaged) in [(None, false), (Some(Harm::NoCheck), true)] {
        let mut hurt = Hurt::new("damaged-later", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        if let Some(harm) = harm {
            harm.done(&hurt.store.connection, AT);
        }
        let later = "UPDATE store SET kinds = NULL; UPDATE events SET unread = 0";
        (hurt.store.connection.execute_batch(later)).expect("a later build read each");
        let hurt = hurt.again();
        let reader = hurt.store.log_ahead();
        let events = read(|at| reader.read(&Scope::All, at, limit(10)).expect("it reads"));
        assert_eq!(events.len(), 64);
        assert_eq!(hurt.store.damaged_rows().unknown(), u64::from(damaged));
        drop(reader);
        let Hurt { store, home, .. } = hurt;
        store.close().expect("the store closes");
        let file = home.folder().join(FILE);
        let found = backup::check(&file, Depth::Full).expect("it is checked");
        let named: Vec<(u64, NotRead)> = (found.damaged.iter())
            .map(|row| (row.change.get(), row.why))
            .collect();
        let names = damaged.then_some((AT, NotRead::ReadBefore));
        assert_eq!(named, Vec::from_iter(names));
        let copy = backup::backup(&file, &home.folder().join("copy.db"));
        assert_eq!(copy.expect("it is copied").unread, usize::from(damaged));
    }
}

/// The column of the session of a row is gone, and its text still states the session: the list of the ids gives it.
#[test]
fn a_session_that_the_text_alone_states_is_in_the_list_of_the_ids() {
    let mut texts = texts();
    texts.truncate(64);
    let mut hurt = Hurt::new("damaged-session", BTreeMap::new());
    hurt.append(texts).expect("the texts are taken");
    let ids = |hurt: &Hurt| {
        hurt.reader()
            .ids_of(&Scope::All, u64::MAX, limit(300))
            .expect("they read")
    };
    let whole = ids(&hurt);
    assert!(whole.iter().any(|(_, session)| session.is_some()));
    (hurt.store.connection)
        .execute("UPDATE events SET session = NULL", [])
        .expect("the sessions are gone");
    assert_eq!(ids(&hurt), whole);
}

/// A copy is held against the database that it was made of: what the one gives and the other does not is what it lacks.
#[test]
fn a_row_says_whether_it_stands_at_its_own_change() {
    let mut texts = texts();
    texts.truncate(2);
    let mut hurt = Hurt::new("damaged-placed", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    // The second event comes again, and one of the two texts is held at a later change.
    for with in ["", "zz"] {
        let text = texts[1].replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1);
        hurt.append(vec![text]).expect("the text is taken");
    }
    let sql = "SELECT id, change, text FROM events ORDER BY change";
    let mut rows = hurt.store.connection.prepare(sql).expect("it stands");
    let rows = rows.query_map([], |row| Ok((id_of(row, 0)?, row.get(1)?, row.get(2)?)));
    let rows: Result<Vec<(Option<Uuid>, i64, String)>, _> = rows.expect("they read").collect();
    let [(one, 1, of_one), (two, last, of_two)] = &rows.expect("they read")[..] else {
        panic!("the store holds two events");
    };
    let (one, two, last) = (*one, *two, *last);
    assert!(last > 2, "{last}");
    let mut came = append::Came::new(&hurt.store.connection, hurt.store.id);
    let mut stands = |change, id, first, text: Option<&String>| {
        (came.is_placed(change, id, first, text.map(String::as_str))).expect("they read")
    };
    // The row says it twice, whatever else is damaged.
    assert!(stands(1, None, Some(1), Some(of_two)));
    assert!(stands(1, None, Some(1), None));
    // Another event of the id came first: the check says it, or the index of the ids.
    assert!(stands(last, None, Some(2), Some(of_two)));
    assert!(stands(last, two, Some(2), Some(of_one)));
    assert!(stands(last, two, Some(2), None));
    assert!(!stands(last, None, Some(2), Some(of_one)));
    assert!(!stands(last, None, Some(2), None));
    // The row of the first event states the change of another one, or one at which none stands.
    for change in [2, last] {
        assert!(!stands(change, one, Some(1), Some(of_one)), "{change}");
        assert!(!stands(change, one, Some(1), None), "{change}");
        assert!(!stands(change, one, None, Some(of_one)), "{change}");
    }
    // Nothing of the row says where it stood.
    assert!(stands(last, None, None, None));
}

#[test]
fn a_copy_that_lacks_what_the_store_gives_says_how_many() {
    let mut texts = texts();
    texts.truncate(64);
    let hurt = |word: &str, more: usize| {
        let mut hurt = Hurt::new(word, BTreeMap::new());
        hurt.append(texts[..texts.len() - more].to_vec())
            .expect("the texts are taken");
        hurt
    };
    let (store, copy) = (hurt("damaged-of-it", 0), hurt("damaged-copy", 8));
    let lost =
        || backup::lost_in(&store.store.connection, &copy.store.connection).expect("they read");
    // The eight events that the store took since are none that the copy lacks.
    assert_eq!(lost(), (0, 0));
    Harm::Cut.done(&copy.store.connection, 7);
    assert_eq!(lost(), (1, 1));
    Harm::Cut.done(&store.store.connection, 7);
    assert_eq!(lost(), (1, 0));
    // The row holds another text of its event, or the table holds no row.
    let other = "UPDATE events SET text = json_insert(text, '$.zz_word', 1) WHERE change = 9";
    (copy.store.connection.execute_batch(other)).expect("the row is another one");
    assert_eq!(lost(), (1, 1));
    let gone = "PRAGMA foreign_keys = OFF; DELETE FROM events WHERE change = 11";
    (copy.store.connection.execute_batch(gone)).expect("the row is gone");
    assert_eq!(lost(), (1, 2));
    // Each of the two is found in a copy in which nothing else is wrong.
    for (word, alone) in [("damaged-other", other), ("damaged-gone", gone)] {
        let copy = hurt(word, 8);
        (copy.store.connection.execute_batch(alone)).expect("the copy is another one");
        let lost = backup::lost_in(&store.store.connection, &copy.store.connection);
        assert_eq!(lost.expect("they read"), (0, 1), "{word}");
    }
}

/// The id of the text of a change, where each text made one.
pub(super) fn id_at(texts: &[String], change: u64) -> Uuid {
    let at = usize::try_from(change - 1).expect("a small change");
    let text: Value = serde_json::from_str(&texts[at]).expect("a text is JSON");
    serde_json::from_value(text["id"].clone()).expect("an id")
}

/// Nothing takes the place of a row that does not read. The record of the difference keeps the text that
/// the row lost once it comes, whatever stood there, as the check of the change says which one it is.
#[test]
fn a_text_for_the_id_of_a_damaged_row_is_kept_out_and_recorded() {
    let mut texts = texts();
    texts.truncate(64);
    let at = usize::try_from(AT - 1).expect("a small change");
    for (harm, _) in HARMS {
        if harm == Harm::OtherColumn || harm.reads() {
            // No row states the id of the text, so the text is a new event of its id. And a row that
            // reads is held against the text as any other.
            continue;
        }
        let mut hurt = Hurt::new("damaged-kept", BTreeMap::from([(AT, harm)]));
        hurt.append(texts.clone()).expect("the texts are taken");
        let row = row_of(&hurt.store, AT);
        let before = hurt.store.counts().expect("they read");
        let (own, other) = (
            texts[at].clone(),
            texts[at].replacen(r#""kind":""#, r#""kind":"zz_"#, 1),
        );
        let first = |hurt: &Hurt| {
            let record = hurt.store.reader().difference(id_at(&texts, AT));
            record.expect("the record reads").expect("the id has one")
        };
        for (text, kept) in [(&other, &other), (&own, &own), (&other, &own)] {
            let made = hurt.append(vec![text.clone()]);
            let made = made.unwrap_or_else(|error| panic!("{harm:?}: {error}"));
            assert!(
                matches!(&made[..], [Appended::Kept { differs: true }]),
                "{harm:?}: {made:?}"
            );
            assert_eq!(first(&hurt).first.get(), kept, "{harm:?}");
        }
        assert_eq!(row_of(&hurt.store, AT), row, "{harm:?}: the row stays");
        let after = hurt.store.counts().expect("they read");
        assert_eq!(
            (after.held, after.kept_out, after.replaced, after.differing),
            (before.held, before.kept_out + 3, 0, before.differing + 1),
            "{harm:?}"
        );
        assert_eq!(first(&hurt).count, 3, "{harm:?}");
        assert!(first(&hurt).parts.contains(&Part::Text), "{harm:?}");
    }
}

/// An event that came again is one that a reader was given before, also where its row is damaged, on every
/// way to read: a projection counts it once.
#[test]
fn a_damaged_row_of_an_event_that_came_again_came_again() {
    let mut texts = texts();
    texts.truncate(64);
    let at = usize::try_from(AT - 1).expect("a small change");
    for (harm, _) in HARMS {
        if harm == Harm::OtherColumn {
            continue;
        }
        let mut hurt = Hurt::new("damaged-again", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        let reader = hurt.reader();
        let before = |size| {
            reader
                .read(&Scope::All, None, limit(size))
                .expect("it reads")
        };
        let (seen, not_seen) = (before(AT_AS_SIZE).until, before(AT_AS_SIZE - 1).until);
        // The same event with a data of a greater text takes the place of the one before.
        let mut again = None;
        for with in ["", "zz"] {
            let text = texts[at].replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1);
            let made = hurt.append(vec![text.clone()]);
            let made = made.expect("the text is taken");
            if let [Appended::Replaced { position, .. }] = &made[..] {
                again = Some((position.change().get(), harm.over(&text)));
            }
        }
        let (again, harm) = again.expect("one of two texts comes before the held one");
        harm.done(&hurt.store.connection, again);
        for (after, came) in [(seen, true), (not_seen, false), (None, false)] {
            let page = reader.read(&Scope::All, after.as_ref(), limit(100));
            let page = page.expect("it reads");
            let event = page.entries.last().and_then(Entry::event);
            let event = event.expect("the page ends with the event");
            assert_eq!(event.position.change().get(), again, "{harm:?}");
            assert_eq!(event.again, came, "{harm:?}");
        }
        // Whoever reads the log ahead in small pages was given it before, and it is not missing.
        let ahead = hurt.store.log_ahead();
        read(|at| ahead.read(&Scope::All, at, limit(5)).expect("it reads"));
        assert_eq!(hurt.store.damaged_rows().count(), 1, "{harm:?}");
    }
}

/// [`AT`] as the number of events of a page.
const AT_AS_SIZE: usize = 40;

/// How a test gets a reader of a store.
type Reads = fn(&SqliteStore) -> Box<dyn Reader>;

/// Each reader of a store notes what it met in the one count of the store, alone.
#[test]
fn each_reader_alone_notes_the_row_in_the_count_of_the_store() {
    let mut texts = texts();
    texts.truncate(64);
    let readers: [(&str, Reads); 5] = [
        ("a reader", |store| Box::new(store.reader())),
        ("one that is open", |store| {
            Box::new(store.open_reader().expect("a reader opens"))
        }),
        ("a pinned one", |store| {
            Box::new(store.pinned().expect("the store is pinned"))
        }),
        ("one that reads ahead", |store| Box::new(store.log_ahead())),
        ("another of one that reads ahead", |store| {
            Box::new(store.reader().another())
        }),
    ];
    for (name, reader) in readers {
        let mut hurt = Hurt::new("damaged-count", BTreeMap::from([(AT, Harm::Cut)]));
        hurt.append(texts.clone()).expect("the texts are taken");
        let count = hurt.store.damaged_rows();
        let reader = reader(&hurt.store);
        assert_eq!(count.count(), 0, "{name}");
        read(|at| reader.read(&Scope::All, at, limit(100)).expect("it reads"));
        assert_eq!(count.count(), 1, "{name}");
        assert_eq!(count.rows()[0].change.get(), AT, "{name}");
    }
}

/// The same event with a data of a greater text and with one of a lesser text, of which one takes its place.
pub(super) fn again(text: &str) -> [String; 2] {
    ["", "zz"].map(|with| text.replacen(r#""data":{"#, &format!(r#""data":{{"{with}a":1,"#), 1))
}

/// Four events came again, and the rows of three of them say another first change. Reads look at the rows of the part of the log
/// that they pass, in whatever order, and whoever asks for a part finds each of the three in it, as after one look at the
/// whole log.
#[test]
fn rows_of_events_that_came_again_are_known_whatever_part_was_looked_at_first() {
    let mut texts = texts();
    texts.truncate(64);
    let mut hurt = Hurt::new("damaged-looks", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let mut came = Vec::new();
    for at in [9, 19, 29, 39] {
        let mut last = None;
        for text in again(&texts[at]) {
            let made = hurt.append(vec![text]).expect("the text is taken");
            if let [Appended::Replaced { position, .. }] = &made[..] {
                last = Some(i64::try_from(position.change().get()).expect("a small change"));
            }
        }
        came.push(last.expect("one of two texts comes before the held one"));
    }
    let [a, b, c, d] = came[..] else {
        panic!("{came:?}");
    };
    let connection = &hurt.store.connection;
    let changed = connection.execute(
        "UPDATE events SET first = first + 1 WHERE change IN (?1, ?2, ?3)",
        [a, c, d],
    );
    assert_eq!(changed.expect("the rows change"), 3);
    let known = |looks: &[(i64, i64)]| {
        let rows = DamagedRows::default();
        for look in looks {
            looks_at_what_came_again(connection, &rows, *look).expect("it looks");
        }
        let changes = |part: (i64, i64)| -> Vec<i64> {
            let others = rows.others(part.0, part.1).into_iter();
            others.map(|(change, _)| change).collect()
        };
        [(0, d), (0, b), (b, d), (a, c)].map(changes)
    };
    let whole = known(&[(0, d)]);
    assert_eq!(whole, [vec![a, c, d], vec![a], vec![c, d], vec![c]]);
    for looks in [
        &[(0, b), (b, d)][..],
        &[(b, d), (0, b)],
        &[(a, c), (0, d)],
        &[(0, 10), (0, d)],
        &[(c, d), (0, a), (0, d)],
    ] {
        assert_eq!(known(looks), whole, "{looks:?}");
    }
}

/// Events that no read finds are counted, once a reader that reads ahead took the log to its end.
#[test]
fn an_event_that_no_row_holds_is_missing_from_the_log() {
    let mut texts = texts();
    texts.truncate(64);
    let mut hurt = Hurt::new("damaged-missing", BTreeMap::new());
    hurt.append(texts).expect("the texts are taken");
    let count = hurt.store.damaged_rows();
    let whole = |hurt: &Hurt| {
        let ahead = hurt.store.log_ahead();
        read(|at| ahead.read(&Scope::All, at, limit(7)).expect("it reads")).len()
    };
    assert_eq!((whole(&hurt), count.count()), (64, 0));
    (hurt.store.connection)
        .execute("DELETE FROM events WHERE change IN (3, 40)", [])
        .expect("two rows are gone");
    let reader = hurt.reader();
    read(|at| reader.read(&Scope::All, at, limit(7)).expect("it reads"));
    assert_eq!(count.count(), 0, "a page alone does not say it");
    assert_eq!((whole(&hurt), count.count(), count.unknown()), (62, 2, 2));
    assert_eq!(count.rows(), [], "nothing says which they are");
}

/// Another store that took the text that stands for a damaged row, as from an export, takes the event
/// over it, and does not take it over the event.
#[test]
fn an_event_comes_before_the_text_that_stands_for_its_damaged_row() {
    let mut texts = texts();
    texts.truncate(64);
    let all: BTreeMap<u64, Harm> = (1..=64).map(|change| (change, Harm::Cut)).collect();
    let mut hurt = Hurt::new("damaged-exported", all);
    hurt.append(texts.clone()).expect("the texts are taken");
    let reader = hurt.reader();
    let stand_ins = read(|at| reader.read(&Scope::All, at, limit(10)).expect("it reads"));
    assert_eq!(hurt.store.damaged_rows().count(), 64);
    for (text, stands) in texts.iter().zip(stand_ins) {
        let stands = stands.text.get().to_owned();
        for of in [[text.clone(), stands.clone()], [stands, text.clone()]] {
            let mut memory = MemoryStore::new(Writer::store(&hurt));
            memory.append(of.to_vec()).expect("the texts are taken");
            let held =
                read(|at| (memory.reader().read(&Scope::All, at, limit(10))).expect("it reads"));
            assert_eq!(held.len(), 1);
            assert_eq!(held[0].text.get(), text);
        }
    }
}

/// A log, the roll-up of its longest turn, whose last event is the summary, and the change of the
/// second step of it.
fn rolled() -> (Vec<String>, impl Fn() -> RollUp, u64) {
    let mut texts = texts();
    texts.truncate(2_000);
    let mut turns = BTreeMap::<String, Vec<u64>>::new();
    for (change, text) in (1..).zip(&texts) {
        let text: Value = serde_json::from_str(text).expect("a text is JSON");
        if let Some(turn) = text["turn"].as_str() {
            turns.entry(turn.to_owned()).or_default().push(change);
        }
    }
    let (turn, steps) = (turns.into_iter())
        .max_by_key(|(_, steps)| steps.len())
        .expect("the sample states a turn");
    let (last, steps) = steps.split_last().expect("a turn has steps");
    let at = usize::try_from(last - 1).expect("a small change");
    let summary = texts[at].replacen(
        &id_at(&texts, *last).to_string(),
        "00000000-0000-7000-8000-0000000000a2",
        1,
    );
    let ids: Vec<Uuid> = steps.iter().map(|change| id_at(&texts, *change)).collect();
    let roll = move || RollUp {
        turn: serde_json::from_value(json!(turn)).expect("the id of a turn"),
        summary: summary.clone(),
        steps: ids.clone(),
    };
    (texts, roll, steps[1])
}

/// The positions inside the span of a roll-up are made of the check of its summary. Where that check
/// is lost, they are made of the one that stands for it, and a reader follows the log from each.
#[test]
fn a_log_whose_summary_lost_its_check_is_followed_from_every_place() {
    let (texts, roll, step) = rolled();
    for harm in [Harm::NoCheck, Harm::NoSuchCheck] {
        let mut hurt = Hurt::new("damaged-summary", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        let rolled = (hurt.store.roll_up(roll())).expect("the turn is rolled up");
        let given = hurt.reader().read(&Scope::All, None, limit(1));
        assert!(given.expect("it reads").more);
        harm.done(&hurt.store.connection, rolled.summary.change().get());
        let hurt = hurt.again();
        let reader = hurt.reader();
        let events = read(|at| reader.read(&Scope::All, at, limit(1)).expect("it reads"));
        assert!(
            events
                .iter()
                .any(|event| event.position.change().get() > step)
        );
        let ahead = hurt.store.log_ahead();
        let again = read(|at| ahead.read(&Scope::All, at, limit(9)).expect("it reads"));
        let places = |events: &[Stored]| -> Vec<Position> {
            events.iter().map(|event| event.position).collect()
        };
        assert_eq!(places(&events), places(&again));
        assert_eq!(hurt.store.damaged_rows().count(), 1, "the summary");
    }
}

/// A position that was given inside a roll-up whose summary lost its check is known as one of that
/// roll-up, once a later one spans it too.
#[test]
fn a_position_under_a_summary_without_its_check_is_known_after_the_next_roll_up() {
    let (texts, roll, _) = rolled();
    for harm in [Harm::NoCheck, Harm::NoSuchCheck] {
        let mut hurt = Hurt::new("damaged-summaries", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        // The later steps go first, and the earlier ones under a summary of their own.
        let (mut first, mut second) = (roll(), roll());
        first.steps = roll().steps.split_off(2);
        second.steps.truncate(2);
        second.summary = first.summary.replacen("0000000000a2", "0000000000a3", 1);
        assert_ne!(first.summary, second.summary);
        let rolled = (hurt.store.roll_up(first)).expect("the later steps are rolled up");
        harm.done(&hurt.store.connection, rolled.summary.change().get());
        let mut hurt = hurt.again();
        let reader = hurt.reader();
        let events = read(|at| reader.read(&Scope::All, at, limit(1)).expect("it reads"));
        let summary = rolled.summary.change().get();
        let inside: Vec<Position> = (events.iter().map(|event| event.position))
            .filter(|at| at.change().get() < summary)
            .collect();
        let judged =
            |hurt: &Hurt, at: &Position| hurt.reader().read(&Scope::All, Some(at), limit(1));
        let last = inside.last().expect("an event stands inside the span");
        assert!(
            judged(&hurt, last).is_ok(),
            "it holds under its own roll-up"
        );
        (hurt.store.roll_up(second)).expect("the earlier steps are rolled up");
        assert!(
            matches!(judged(&hurt, last), Err(ReadError::Stale(Stale::Pruned))),
            "{harm:?}: {:?}",
            judged(&hurt, last)
        );
    }
}

/// The notice that an id left a run stands at a position that a reader goes on from, also where the
/// log lost the check of its change.
#[test]
fn a_notice_at_a_change_without_its_check_is_a_place_to_go_on_from() {
    let mut texts = texts();
    texts.truncate(64);
    let of_run = |text: &String| serde_json::from_str::<Value>(text).expect("JSON")["run"].clone();
    let at = (texts.iter().skip(8)).position(|text| of_run(text).is_string());
    let at = at.expect("an event of a run") + 8;
    let run: RunId = serde_json::from_value(of_run(&texts[at])).expect("a run");
    for harm in [Harm::NoCheck, Harm::NoSuchCheck] {
        let mut hurt = Hurt::new("damaged-notice", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        let reader = hurt.reader();
        let scope = Scope::Run(run);
        let seen = reader
            .read(&scope, None, limit(100))
            .expect("it reads")
            .until;
        let moved = [
            "01b8fbd1-2d00-7000-8000-000000000001",
            "00000000-0000-7000-8000-000000000001",
        ];
        let moved = moved.into_iter().find_map(|other| {
            let text = texts[at].replace(&run.to_string(), other);
            match &hurt.append(vec![text]).expect("the text is taken")[..] {
                [Appended::Replaced { position, .. }] => Some(position.change().get()),
                _ => None,
            }
        });
        let moved = moved.expect("one of two texts comes before the held one");
        harm.done(&hurt.store.connection, moved);
        let page = reader
            .read(&scope, seen.as_ref(), limit(100))
            .expect("it reads");
        let [Entry::Left { id, position }] = &page.entries[..] else {
            panic!("{harm:?}: {:?}", page.entries);
        };
        assert_eq!(
            *id,
            id_at(&texts, u64::try_from(at + 1).expect("a small change"))
        );
        assert_eq!(
            (position.change().get(), position.check()),
            (moved, 0),
            "{harm:?}"
        );
        let page = reader
            .read(&scope, Some(position), limit(100))
            .expect("it goes on");
        assert!(page.entries.is_empty(), "{harm:?}: {:?}", page.entries);
    }
}

#[test]
fn a_turn_with_a_damaged_step_is_not_rolled_up() {
    let (texts, roll, damaged) = rolled();
    for (harm, _) in HARMS {
        if harm == Harm::OtherColumn || harm.reads() {
            continue;
        }
        let mut hurt = Hurt::new("damaged-roll-up", BTreeMap::from([(damaged, harm)]));
        hurt.append(texts.clone()).expect("the texts are taken");
        let held = hurt.store.counts().expect("they read").held;
        let refused = hurt.store.roll_up(roll());
        assert!(
            matches!(&refused, Err(NotRolled::Damaged(id)) if *id == id_at(&texts, damaged)),
            "{harm:?}: {refused:?}"
        );
        assert_eq!(hurt.store.counts().expect("they read").held, held);
    }
    let mut whole = Hurt::new("damaged-roll-up", BTreeMap::new());
    whole.append(texts.clone()).expect("the texts are taken");
    (whole.store.roll_up(roll())).expect("the turn without a damaged step is rolled up");
}

#[test]
fn an_opening_of_another_build_leaves_a_damaged_row_and_it_counts_once() {
    let mut texts = texts();
    texts.truncate(64);
    // The event of the damaged row is one that this build reads, or one of a later build, which the store
    // counts as unread already.
    let at = usize::try_from(AT - 1).expect("a small change");
    let kind =
        serde_json::from_str::<Value>(&texts[at]).expect("a text is JSON")["kind"].to_string();
    let later = texts[at].replacen(&kind, r#""later.mark""#, 1);
    let whole = |texts: &[String]| {
        let mut store = Hurt::new("damaged-reread-whole", BTreeMap::new());
        store.append(texts.to_vec()).expect("the texts are taken");
        store.store.counts().expect("they read").unread
    };
    let known = whole(&texts);
    let cases = [false, true]
        .into_iter()
        .flat_map(|is_later| HARMS.map(|(harm, _)| (harm, is_later)));
    for (harm, is_later) in cases {
        if is_later {
            texts[at].clone_from(&later);
        }
        let harm = harm.over(&texts[at]);
        let mut hurt = Hurt::new("damaged-reread", BTreeMap::from([(AT, harm)]));
        hurt.append(texts.clone()).expect("the texts are taken");
        let row = row_of(&hurt.store, AT);
        let before = hurt.store.counts().expect("they read").unread;
        assert_eq!(before, known + u64::from(is_later), "{harm:?}");
        (hurt.store.connection)
            .execute("UPDATE store SET kinds = NULL", [])
            .expect("the mark of the build is gone");
        let hurt = hurt.again();
        assert_eq!(row_of(&hurt.store, AT), row, "{harm:?}");
        let unread = |hurt: &Hurt| hurt.store.counts().expect("they read").unread;
        assert_eq!(unread(&hurt), before, "{harm:?}: no read met it yet");
        let reader = hurt.store.log_ahead();
        let events = read(|at| reader.read(&Scope::All, at, limit(10)).expect("it reads"));
        assert_eq!(events.len(), 64, "{harm:?}");
        let counts = known + u64::from(is_later || !harm.reads());
        assert_eq!(unread(&hurt), counts, "{harm:?}, {is_later}");
        assert_eq!(hurt.store.damaged_rows().count(), 1, "{harm:?}");
    }
}

/// One letter of each row of a log is another one, in a build that took the rows and in another one, which
/// reads every row again at its opening: each row gives an event that is read, or it counts as one of which
/// only a part is known. None is taken for an event of a later build.
#[test]
fn a_row_of_which_one_letter_changed_is_read_or_counts() {
    let texts = Vec::from_iter(texts().into_iter().filter(|text| is_read(text)));
    let mut hurt = Hurt::new("damaged-letters", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let connection = &hurt.store.connection;
    connection.execute_batch("BEGIN").expect("it begins");
    for (change, text) in (1_i64..).zip(&texts) {
        let mut bytes = text.clone().into_bytes();
        let at = usize::try_from(change * 7_919).expect("a small change") % bytes.len();
        bytes[at] = match (change % 2, bytes[at]) {
            (0, b'x') => b'y',
            (0, _) => b'x',
            (_, byte) => byte ^ 1,
        };
        let row = params![change, bytes];
        connection
            .execute(
                "UPDATE events SET text = CAST(?2 AS TEXT) WHERE change = ?1",
                row,
            )
            .expect("the letter is changed");
    }
    connection.execute_batch("COMMIT").expect("it ends");
    for other_build in [false, true] {
        if other_build {
            (hurt.store.connection)
                .execute("UPDATE store SET kinds = NULL", [])
                .expect("the mark of the build is gone");
        }
        hurt = hurt.again();
        let ahead = hurt.store.log_ahead();
        let events = read(|at| ahead.read(&Scope::All, at, limit(500)).expect("it reads"));
        assert_eq!(events.len(), texts.len());
        let lost = (events.iter()).filter(|event| matches!(event.event, ReadEvent::Unread(_)));
        let (lost, count) = (lost.count(), hurt.store.damaged_rows());
        assert!(lost > 4_000 && events.len() - lost > 1_000, "{lost}");
        let lost = u64::try_from(lost).expect("a small count");
        assert_eq!(count.unknown(), lost, "another build {other_build}");
        let counts = hurt.store.counts().expect("they read");
        assert_eq!(counts.unread, lost, "another build {other_build}");
        // The copy says the same of each, and the check names it.
        let into = hurt.home.folder().join(format!("copy-{other_build}.db"));
        let copied = backup::backup(&hurt.home.folder().join(FILE), &into);
        let copied = copied.expect("the log is copied").unread;
        assert_eq!(u64::try_from(copied).expect("a small count"), lost);
    }
}

/// Bytes that a disk lost inside the text of a row, where it lies on pages of its own: the check of
/// SQLite finds nothing, and the row alone is damaged. A page that is lost whole is damage that
/// SQLite finds, and the check of the file says so. The text goes on no further there, and the row says
/// all that stands beside it.
#[test]
fn a_page_of_a_long_text_that_is_lost_damages_its_row_alone() {
    let mut texts = texts();
    texts.truncate(64);
    let at = usize::try_from(AT - 1).expect("a small change");
    texts[at] = long(&texts[at]);
    let stated =
        ReadEvent::from_text_stated(RawValue::from_string(texts[at].clone()).expect("JSON"))
            .expect("it reads")
            .1;
    for whole in [false, true] {
        let mut hurt = Hurt::new("damaged-page", BTreeMap::new());
        hurt.append(texts.clone()).expect("the texts are taken");
        let Hurt { store, home, .. } = hurt;
        store.close().expect("the store closes");
        let file = home.folder().join(FILE);
        loses_a_page_of_it(&file, if whole { 0 } else { 512 });
        let quick = backup::check(&file, Depth::Quick).expect("the file is checked");
        assert_eq!(quick.problems.is_empty(), !whole, "{:?}", quick.problems);
        let store = opened(&home).expect("the store opens");
        let page = store.reader().read(&Scope::All, None, limit(100));
        match (whole, page) {
            (false, Ok(page)) => {
                assert_eq!(page.entries.len(), 64);
                let rows = store.damaged_rows().rows();
                assert_eq!(rows.len(), 1);
                assert_eq!((rows[0].change.get(), rows[0].why), (AT, NotRead::NoJson));
            }
            (true, Ok(page)) => {
                assert_eq!(page.entries.len(), 64);
                let rows = store.damaged_rows().rows();
                assert_eq!(rows.len(), 1);
                assert_eq!((rows[0].change.get(), rows[0].why), (AT, NotRead::Torn));
                assert_eq!(rows[0].stated.at, stated.at);
                assert_eq!(rows[0].stated.node, stated.node);
            }
            (_, Err(error)) => panic!("whole {whole}: {error}"),
        }
        drop(store);
    }
}

/// The text of an event with a field that goes on over pages of its own.
fn long(text: &str) -> String {
    let mut long: Value = serde_json::from_str(text).expect("a text is JSON");
    long["zz_more"] = json!("m".repeat(20_000));
    long.to_string()
}

/// The first page of the file that the field of a [`long`] text fills is lost, from its byte `from` on.
fn loses_a_page_of_it(file: &Path, from: usize) {
    let mut bytes = std::fs::read(file).expect("the file reads");
    let size = usize::from(u16::from_be_bytes([bytes[16], bytes[17]]));
    let page = (bytes.chunks_mut(size))
        .find(|page| page[4..].iter().all(|byte| *byte == b'm'))
        .expect("the text fills a page");
    page[from..].fill(0);
    std::fs::write(file, &bytes).expect("the file is written");
}

/// SQLite commits no transaction in which it refused a row. So a roll-up over such a step is refused before
/// it reads the row, and the store writes on.
#[test]
fn a_turn_with_a_step_that_sqlite_refuses_is_not_rolled_up_and_the_store_writes_on() {
    let (mut texts, roll, damaged) = rolled();
    let at = usize::try_from(damaged - 1).expect("a small change");
    texts[at] = long(&texts[at]);
    let last = texts.pop().expect("a text");
    let mut hurt = Hurt::new("damaged-roll-up", BTreeMap::new());
    hurt.append(texts.clone()).expect("the texts are taken");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    loses_a_page_of_it(&home.folder().join(FILE), 0);
    let mut store = opened(&home).expect("the store opens");
    let events = read(|after| {
        let page = store.reader().read(&Scope::All, after, limit(100));
        page.expect("a page reads")
    });
    assert_eq!(events.len(), texts.len());
    let rows = store.damaged_rows().rows();
    assert_eq!(
        rows.iter()
            .map(|row| (row.change.get(), row.why))
            .collect::<Vec<_>>(),
        [(damaged, NotRead::Torn)]
    );
    let refused = store.roll_up(roll());
    assert!(
        matches!(&refused, Err(NotRolled::Damaged(id)) if *id == id_at(&texts, damaged)),
        "{refused:?}"
    );
    let made = store.append(vec![last]).expect("the store writes on");
    assert!(matches!(made[..], [Appended::New(_)]), "{made:?}");
}

/// A row may be of any kind where neither it nor the index of the kinds says one, so every read of some kinds
/// gives it. Where the index still holds the row as one without a kind, the read finds it there, and no index
/// holds the one here.
#[test]
fn a_row_of_which_nothing_says_the_kind_is_given_to_every_read_of_some_kinds() {
    let mut texts = texts();
    texts.truncate(64);
    let mut hurt = Hurt::new("damaged-kind", BTreeMap::from([(AT, Harm::NoJson)]));
    hurt.append(texts).expect("the texts are taken");
    hurt.store
        .connection
        .execute_batch(&format!(
            "PRAGMA ignore_check_constraints = ON;
             UPDATE events SET kind = NULL WHERE change = {AT};
             DROP INDEX events_of_kind;
             CREATE INDEX events_of_kind ON events (kind) WHERE change <> {AT};
             PRAGMA writable_schema = ON;
             UPDATE sqlite_schema SET sql = 'CREATE INDEX events_of_kind ON events (kind)' WHERE name = 'events_of_kind';
             PRAGMA writable_schema = OFF;"
        ))
        .expect("the index loses the row");
    let Hurt {
        store, home: _home, ..
    } = hurt.again();
    let kinds = [KindOrFamily::Family("zz_none".to_owned())];
    let given = |store: &SqliteStore| {
        let events = read(|after| {
            let page = store.reader().of_kinds(&kinds, after, limit(3));
            page.expect("a page reads")
        });
        events
            .iter()
            .map(|event| event.position.change().get())
            .collect::<Vec<_>>()
    };
    // Whoever reads by a kind alone meets no such row before a read of the log did.
    assert_eq!(given(&store), Vec::<u64>::new());
    let events = read(|after| {
        let page = store.reader().read(&Scope::All, after, limit(100));
        page.expect("a page reads")
    });
    assert_eq!(events.len(), 64);
    assert_eq!(store.damaged_rows().unknown(), 1);
    assert_eq!(given(&store), [AT]);
}

/// Every projection of the crate that follows the log.
fn followers(page: usize) -> Followers {
    let mut followers = Followers::new().in_pages(limit(page));
    let added = [
        followers.add_parted(Tree::default()),
        followers.add_parted(Activity::default()),
        followers.add_parted(Decisions::default()),
        followers.add_parted(Cost::new(sample::prices(), Zone::utc())),
        followers.add_parted(Time::default()),
        followers.add_parted(Limits::default()),
        followers.add(Tasks::default()),
    ];
    assert!(added.iter().all(Result::is_ok), "{added:?}");
    followers
}

/// The requests that a projection of the costs counts, and those of them whose cost is not known.
fn requests(followers: &Followers) -> (u64, u64) {
    let mut total = Amounts::default();
    let cost = followers.get::<Cost>().expect("it is followed");
    for (_, chain) in cost.chains() {
        for sums in chain.parts.values() {
            total.add(&sums.amounts);
        }
    }
    (total.requests, total.unpriced)
}

/// A log of which rows are damaged, and how it is read.
#[derive(Clone, Debug)]
struct Case {
    /// The first text of the sample, and how many follow it.
    from: usize,
    events: usize,
    /// The rows that are damaged, by their change.
    harms: BTreeMap<u64, Harm>,
    /// How many texts come at once, and how many events a page holds.
    batch: usize,
    page: usize,
}

fn cases(texts: usize) -> impl Strategy<Value = Case> {
    let harm = select(HARMS.map(|(harm, _)| harm).to_vec());
    (
        0..texts - 200,
        2..200_usize,
        proptest::collection::vec((any::<u64>(), harm), 0..12),
        1..60_usize,
        1..60_usize,
    )
        .prop_map(|(from, events, harms, batch, page)| Case {
            from,
            events,
            harms: (harms.into_iter())
                .map(|(at, harm)| (1 + at % u64::try_from(events).unwrap_or(1), harm))
                .collect(),
            batch,
            page,
        })
}

/// Whether the last id of the tree that a text states ends in a zero byte.
fn ends_in_zeros(text: &str) -> bool {
    let text: Value = serde_json::from_str(text).expect("a text is JSON");
    let ids = ["turn", "session", "agent", "run", "node"];
    let last = ids.iter().find_map(|name| text[*name].as_str());
    last.is_some_and(|id| id.ends_with("00"))
}

/// A property: a log whose rows are damaged at drawn places as they come
///
/// - gives each other event at the position, with the text and in the order in which the log without
///   the damage gives it, and as many events as it,
/// - counts each damaged row, and those that do not read as events that this build does not read,
/// - gives every projection what the log gives it that holds events of a later build at those places,
/// - and leaves each projection that was kept up as one that is built anew.
#[test]
fn a_log_with_damaged_rows_is_the_log_with_events_of_a_later_build_in_their_places() {
    let every = texts();
    // Each case writes a store of its own on the disk.
    let mut runner = TestRunner::new(Config {
        cases: 64,
        ..config()
    });
    let result = runner.run(&cases(every.len()), |mut case| {
        let failed = |error: StoreError| TestCaseError::fail(error.to_string());
        let texts = &every[case.from..case.from + case.events];
        for (change, harm) in &mut case.harms {
            *harm = harm.over(&texts[usize::try_from(change - 1).unwrap_or(0)]);
            // Zeros in the place of a text are taken to begin in the column before it where that one
            // ends in a zero too, and nothing says that it was one before.
            if *harm == Harm::Zeros
                && ends_in_zeros(&texts[usize::try_from(change - 1).unwrap_or(0)])
            {
                *harm = Harm::Cut;
            }
        }
        let mut hurt = Hurt::new("damaged-drawn", case.harms.clone());
        let store = Writer::store(&hurt);
        let (mut whole, mut later) = (MemoryStore::new(store), MemoryStore::new(store));
        whole.append(texts.to_vec()).map_err(failed)?;
        let of_later = (1..).zip(texts).map(|(change, text)| {
            (case.harms.get(&change)).map_or_else(|| text.clone(), |harm| harm.later(text, change))
        });
        later.append(of_later.collect()).map_err(failed)?;
        let reader = hurt.reader();
        let mut kept = followers(case.page);
        for texts in texts.chunks(case.batch) {
            hurt.append(texts.to_vec()).map_err(failed)?;
            kept.catch_up(&reader).map_err(failed)?;
        }
        let mut rebuilt = followers(case.page);
        (rebuilt.rebuild(&hurt.store.log_ahead())).map_err(failed)?;
        let differs = kept.differs(&rebuilt);
        prop_assert!(differs.is_empty(), "kept up and rebuilt: {differs:?}");
        let mut as_later = followers(case.page);
        as_later.rebuild(&later.reader()).map_err(failed)?;
        let differs = rebuilt.differs(&as_later);
        prop_assert!(differs.is_empty(), "as of a later build: {differs:?}");
        let pages = |reader: &dyn Reader| {
            read(|at| (reader.read(&Scope::All, at, limit(case.page))).expect("a page reads"))
        };
        let (now, was) = (pages(&reader), pages(&whole.reader()));
        prop_assert_eq!(now.len(), was.len());
        // The change after one whose check was lost before it came has a check of its own chain.
        let no_check = [Harm::NoCheck, Harm::NoSuchCheck];
        let one_chain = !case.harms.values().any(|harm| no_check.contains(harm));
        for (now, was) in now.iter().zip(&was) {
            prop_assert_eq!(now.position.change(), was.position.change());
            let harm = case.harms.get(&now.position.change().get());
            if harm.is_some_and(|harm| !harm.reads()) {
                prop_assert!(matches!(now.event, ReadEvent::Unread(_)));
            } else {
                prop_assert!(!one_chain || now.position == was.position);
                prop_assert_eq!(now.text.get(), was.text.get());
            }
        }
        let count = u64::try_from(case.harms.len()).unwrap_or(u64::MAX);
        prop_assert_eq!(hurt.store.damaged_rows().count(), count);
        let damaged = (case.harms.iter()).filter(|(change, harm)| {
            !harm.reads() && is_read(&texts[usize::try_from(**change - 1).unwrap_or(0)])
        });
        let unread = whole.reader().counts().map_err(failed)?.unread
            + u64::try_from(damaged.count()).unwrap_or(u64::MAX);
        prop_assert_eq!(hurt.store.counts().map_err(failed)?.unread, unread);
        // No request goes from the count for the damage, and each that is damaged has no cost.
        let mut undamaged = followers(case.page);
        undamaged.rebuild(&whole.reader()).map_err(failed)?;
        let (requests_now, unpriced_now) = requests(&rebuilt);
        let (requests_whole, unpriced_whole) = requests(&undamaged);
        prop_assert_eq!(requests_now, requests_whole);
        prop_assert!(unpriced_now >= unpriced_whole);
        Ok(())
    });
    if let Err(error) = result {
        panic!("{error}");
    }
}

/// The groups of a log with damaged rows fold and come back as those of any other, over the twelve
/// hours of `ep-7`: the projections and the folded groups are those of a rebuild that folds as it
/// goes, and none fails.
#[test]
fn the_fold_over_damaged_rows_is_that_of_a_rebuild() {
    let texts = texts();
    let harms = (1..)
        .step_by(97)
        .zip(HARMS.iter().cycle())
        .take_while(|(change, _)| *change <= texts.len())
        .map(|(change, (harm, _))| {
            let harm = harm.over(&texts[change - 1]);
            (u64::try_from(change).expect("a small change"), harm)
        });
    let harms: BTreeMap<u64, Harm> = harms.collect();
    let count = u64::try_from(harms.len()).expect("a small count");
    let mut hurt = Hurt::new("damaged-fold", harms);
    let refolding = Refolding {
        folding: short_hold(),
        mark: mark("build-1"),
        families: &[],
        answers: &|_, _| Ok(Vec::new()),
    };
    let (mut kept, mut rebuilt) = (MemoryFolds::default(), MemoryFolds::default());
    let batch = limit(256);
    if let Err(unequal) = refolded_as_followed(
        &mut hurt,
        [&mut kept, &mut rebuilt],
        || followers(512),
        &texts,
        batch,
        &refolding,
    ) {
        panic!("{unequal}");
    }
    assert_eq!(hurt.store.damaged_rows().count(), count);
    assert!(count > 100, "{count}");
}

/// The kinds that the drawn logs hold: each that the tree reads is in the sample, or the property says
/// nothing of the tree.
#[test]
fn the_sample_of_the_drawn_logs_holds_the_kinds_of_the_tree() {
    let texts = texts();
    let held = KINDS.iter().filter(|kind| {
        let kind = format!(r#""kind":"{kind}""#);
        texts.iter().any(|text| text.contains(&kind))
    });
    assert!(held.count() > 5);
}

/// The first [`MOST`] rows are kept and every one is counted.
#[test]
fn every_row_is_counted_and_the_first_of_them_are_kept() {
    let rows = DamagedRows::default();
    let id = Uuid::nil();
    let (_, stated, _) =
        event_of(Some(id), Ok(json!({ "id": id }).to_string()), false).expect("an event");
    let many = u64::try_from(MOST).expect("a small count") + 10;
    for _ in 0..2 {
        for change in (1..=many).rev() {
            let row = DamagedRow {
                change: NonZeroU64::new(change).expect("it is not 0"),
                why: NotRead::NoJson,
                stated: stated.clone(),
            };
            rows.met().note(row);
        }
    }
    assert_eq!(rows.count(), many);
    let kept: Vec<u64> = rows.rows().iter().map(|row| row.change.get()).collect();
    assert_eq!(kept, (11..=many).collect::<Vec<_>>());
    rows.ended(many, many + 3);
    assert_eq!((rows.count(), rows.unknown()), (many + 3, many + 3));
    rows.ended(many + 3, many + 3);
    assert_eq!(
        rows.count(),
        many,
        "a later read of the whole log found them"
    );
    assert_eq!(
        rows.clone().count(),
        many,
        "a clone is a handle of the same count"
    );
}

/// What a row holds that no append writes is left out of what stands for it, and a row without an id
/// has one of its place.
#[test]
fn a_row_of_which_nothing_reads_is_an_event_of_its_place() {
    let connection = Connection::open_in_memory().expect("a database in memory");
    // The names of the indexes are those of the store, and they say as little as the row.
    connection
        .execute_batch(
            "CREATE TABLE events (change INTEGER PRIMARY KEY, id UNIQUE, at, node, source, run, agent, session, turn, kind, version, unread, text);
             CREATE TABLE moved (id, change);
             INSERT INTO events VALUES (5, x'0102', 'noon', x'01', x'ff', 7, 'none', x'', NULL, CAST(x'ff' AS TEXT), 'two', NULL, NULL);",
        )
        .expect("a row of nothing");
    let (rows, change) = (
        DamagedRows::default(),
        NonZeroU64::new(5).expect("it is not 0"),
    );
    let stands = made(&connection, &rows, change, NotRead::NoText);
    let (event, stated, text) = stands.expect("something stands for it").text;
    assert!(matches!(event, ReadEvent::Unread(_)));
    let id = Uuid::from_u64_pair(0, 5);
    assert_eq!(
        text.get(),
        format!(r#"{{"{FIELD}":{{"change":5,"why":"its text is no UTF-8"}},"id":"{id}"}}"#)
    );
    assert_eq!(stated.id, id);
    let none: (Option<RunId>, Option<SessionId>, Option<KindName>) = (None, None, None);
    assert_eq!((stated.run, stated.session, stated.kind), none);
    assert_eq!((rows.count(), rows.unmarked()), (1, 1));
}
