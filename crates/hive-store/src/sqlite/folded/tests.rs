//! The tests of the folded rows on SQLite: migration 0002 on a new store and on a store that holds
//! the seed log, the rules of the surface on the writer and its readers, and the framework's play
//! on the store.

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_testkit::runner::home::Home;

use super::*;
use crate::contract::{Counts, Reader as _, Store as _, Writer as _};
use crate::log::fold::play::{Bench, fold_and_bring_back};
use crate::log::fold::tests::{at, every, group, mark, run, run_row, session, surface};
use crate::log::fold::{Folded, MemoryFolds};
use crate::sqlite::local::Roots;
use crate::sqlite::schema::{self, Migration};
use crate::sqlite::{Care, OpenError, Opened, moving};

/// The draw that makes the id of a store of these tests.
fn made() -> Draw {
    let clock = SimulatedClock::new(Timestamp::MIN);
    draw(&clock, &SeededEntropy::new(1)).expect("a seeded source never fails")
}

/// Opens the store of a home with a list of migrations, syncing nothing.
fn open_with(home: &Home, migrations: &'static [Migration]) -> Result<Opened, OpenError> {
    SqliteStore::open_with(
        home.folder(),
        made(),
        &Roots::default(),
        moving::Pause::none(),
        migrations,
        Care {
            judged: false,
            synced: false,
        },
    )
}

/// The number that a query of one row gives on the connection of the writer.
fn number(store: &SqliteStore, sql: &str) -> i64 {
    store
        .connection
        .query_row(sql, [], |row| row.get(0))
        .unwrap_or_else(|error| panic!("{sql}: {error}"))
}

/// The two tables of the folded rows, with no row, and the version of the last migration.
fn empty_and_current(store: &SqliteStore) {
    assert_eq!(number(store, "PRAGMA user_version"), 2);
    assert_eq!(number(store, "SELECT count(*) FROM folded_groups"), 0);
    assert_eq!(number(store, "SELECT count(*) FROM folded_rows"), 0);
    assert_eq!(
        number(
            store,
            "SELECT count(*) FROM sqlite_schema WHERE type = 'index' AND name LIKE 'folded_%'"
        ),
        5,
        "the answers by key, the groups by run, the order of a list, the rows of a group and the keys are indexed"
    );
}

#[test]
fn migration_2_makes_the_folded_tables_on_a_new_store() {
    let home = Home::new("folded-new").expect("a home of the kit");
    let opened = open_with(&home, schema::MIGRATIONS).expect("the store opens");
    assert!(opened.made);
    empty_and_current(&opened.store);
    opened.store.close().expect("the store closes");
}

/// The counts of the store, as its writer reads them.
fn counts(store: &SqliteStore) -> Counts {
    store.reader().counts().expect("the counts read")
}

#[test]
fn migration_2_keeps_every_event_of_a_store_that_holds_the_seed_log() {
    let home = Home::new("folded-seed").expect("a home of the kit");
    let texts = hive_testkit::mock_api::seed::events();
    let mut before = open_with(&home, &schema::MIGRATIONS[..1])
        .expect("the store of version 1 opens")
        .store;
    before.append(texts.clone()).expect("the seed log appends");
    assert_eq!(number(&before, "PRAGMA user_version"), 1);
    let (held, last) = (counts(&before), number(&before, "SELECT last FROM store"));
    let texts_before = number(&before, "SELECT count(*) FROM events");
    assert!(texts_before > 0, "the seed log holds events");
    before.close().expect("the store closes");

    let opened = open_with(&home, schema::MIGRATIONS).expect("the store migrates");
    let migrated = opened.migrated.as_ref().expect("the file is migrated");
    assert_eq!((migrated.from, migrated.to), (1, 2));
    assert!(
        migrated.copy.is_file(),
        "the copy before the migration is there"
    );
    let store = opened.store;
    empty_and_current(&store);
    assert_eq!(counts(&store), held, "the migration keeps every count");
    assert_eq!(number(&store, "SELECT last FROM store"), last);
    assert_eq!(number(&store, "SELECT count(*) FROM events"), texts_before);
    store.close().expect("the store closes");
}

#[test]
fn the_rows_on_sqlite_hold_the_rules_of_the_surface() {
    let home = Home::new("folded-surface").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    surface(&mut store);
    store.close().expect("the store closes");
}

#[test]
fn a_reader_and_a_pinned_reader_read_the_rows_that_the_writer_committed() {
    let home = Home::new("folded-readers").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let pinned_before = store.pinned().expect("a pinned reader");
    let mut memory = MemoryFolds::default();
    let mut group = Group::of(run(1));
    group.sessions.insert(session(1));
    let place = Place {
        at: Some(at(0, 1)),
        id: Uuid::from_bytes(*group.run.as_bytes()),
    };
    let mut row = Row::new("runs", Key::Run(group.run).text(), place);
    row.data = Some(r#"{"name":"a run"}"#.to_owned());
    let position = crate::contract::Position::new(store.reader().store(), NonZeroU64::MIN, 1);
    let folded = [Folded {
        group,
        mark: mark("build-1"),
        at: position,
        rows: vec![row],
    }];
    store.fold(&folded).expect("the group folds");
    memory.fold(&folded).expect("the group folds");
    let reader = store.open_reader().expect("a reader");
    let pinned_after = store.pinned().expect("a pinned reader");
    let all = Narrow::default();
    let limit = NonZeroUsize::new(9).expect("not zero");
    let page_of = |read: &dyn FoldedRead| {
        (
            read.page(
                &mark("build-1"),
                "runs",
                Order::NewestFirst,
                None,
                &all,
                limit,
            )
            .expect("the rows read"),
            read.found(&Key::Session(session(1)))
                .expect("the key reads"),
            read.folded().expect("the groups read"),
        )
    };
    let expected = page_of(&memory);
    assert_eq!(expected.0.len(), 1);
    assert_eq!(page_of(&store), expected, "the writer reads its own rows");
    assert_eq!(
        page_of(&reader),
        expected,
        "a reader reads what was committed"
    );
    assert_eq!(page_of(&pinned_after), expected);
    assert_eq!(
        page_of(&pinned_before),
        (Vec::new(), Vec::new(), Vec::new()),
        "a pinned reader reads the store as it stood at its making"
    );
    drop((reader, pinned_before, pinned_after));
    store.close().expect("the store closes");
}

/// A pinned reader reads the rows as they stood at its making while the writer writes the group
/// again under a new mark and drops the old one: every old row, in pages, and nothing of the new.
#[test]
fn a_pinned_reader_reads_the_old_rows_whole_across_a_rewrite() {
    let home = Home::new("folded-rewrite").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let (old, new) = (mark("build-1"), mark("build-2"));
    let id = store.reader().store();
    let position =
        |change| crate::contract::Position::new(id, NonZeroU64::new(change).expect("not zero"), 1);
    let rows = |data: &str, count: u64| -> Vec<Row> {
        (1..=count)
            .map(|n| run_row(n, i64::try_from(n).expect("small"), 1, true, data))
            .collect()
    };
    let fold = |mark, change, data, count| Folded {
        group: group(1),
        mark,
        at: position(change),
        rows: rows(data, count),
    };
    store
        .fold(&[fold(old, 1, "old", 5)])
        .expect("the group folds");
    let pinned = store.pinned().expect("a pinned reader");
    store
        .fold(&[fold(new, 2, "new", 4)])
        .expect("the group folds under the new mark");
    store.drop_mark(&old).expect("the old mark drops");
    let marks = |read: &dyn FoldedRead| -> Vec<Mark> {
        read.found(&Key::Session(session(1)))
            .expect("the key reads")
            .into_iter()
            .map(|found| found.mark)
            .collect()
    };
    for (order, size) in [(Order::OldestFirst, 2), (Order::NewestFirst, 2)] {
        let mut old_rows = rows("old", 5);
        let mut new_rows = rows("new", 4);
        if order == Order::NewestFirst {
            old_rows.reverse();
            new_rows.reverse();
        }
        assert_eq!(every(&pinned, &old, "runs", order, size), old_rows);
        assert_eq!(every(&pinned, &new, "runs", order, size), []);
        let reader = store.open_reader().expect("a reader");
        assert_eq!(every(&reader, &old, "runs", order, size), []);
        assert_eq!(every(&reader, &new, "runs", order, size), new_rows);
        assert_eq!(marks(&reader), [new]);
    }
    assert_eq!(
        marks(&pinned),
        [old],
        "the pinned reader finds the old mark alone"
    );
    drop(pinned);
    store.close().expect("the store closes");
}

impl Bench for SqliteStore {
    fn push(&mut self, texts: Vec<String>) {
        crate::contract::Writer::append(self, texts).expect("the store appends");
    }

    fn log(&self) -> Box<dyn crate::contract::Reader> {
        Box::new(crate::contract::Store::reader(self))
    }

    fn folds(&mut self) -> &mut dyn FoldedWrite {
        self
    }
}

#[test]
fn the_framework_folds_and_brings_back_over_the_store_on_sqlite() {
    let home = Home::new("folded-play").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    fold_and_bring_back(&mut store);
    assert_eq!(
        number(&store, "SELECT count(*) FROM pragma_foreign_key_check"),
        0,
        "every row names a group of its mark"
    );
    store.close().expect("the store closes");
}
