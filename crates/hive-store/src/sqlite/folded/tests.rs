//! The tests of the folded rows on SQLite: migrations 0002 and 0003 on a new store, on a store that
//! holds the seed log and on a store that holds folded rows, the rules of the surface on the writer
//! and its readers, the framework's play on the store, and the index that each filter of a list
//! reads.

use hive_core::clock::{Draw, SeededEntropy, SimulatedClock, draw};
use hive_testkit::runner::home::Home;

use super::*;
use crate::contract::{Counts, Reader as _, Store as _, Writer as _};
use crate::log::fold::play::{Bench, fold_and_bring_back};
use crate::log::fold::tests::{at, every, group, id, mark, run, run_row, session, surface};
use crate::log::fold::{Folded, MemoryFolds};
use crate::sqlite::damaged::bytes::{root_of, with_a_page_twice};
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
            renews: false,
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

/// The indexes of the folded rows, by name: the groups by run, the order of a list and the rows of
/// a group (migration 0002, keyed by the group in 0004), and the filters of the lists (0003). The
/// index of the answers by key and the index of the keys of 0002 went in migration 5, which keeps
/// the keys in a table of their own and keys the rows by their family and key.
const INDEXES: [&str; 10] = [
    "folded_groups_by_group",
    "folded_rows_by_agent",
    "folded_rows_by_end",
    "folded_rows_by_name",
    "folded_rows_by_node",
    "folded_rows_by_project",
    "folded_rows_by_run",
    "folded_rows_by_session",
    "folded_rows_in_order",
    "folded_rows_of_group",
];

/// The names of the indexes of the folded tables that a store holds, in order.
fn indexes(store: &SqliteStore) -> Vec<String> {
    let mut read = store
        .connection
        .prepare(
            "SELECT name FROM sqlite_schema WHERE type = 'index' \
             AND tbl_name IN ('folded_groups', 'folded_rows') AND name NOT LIKE 'sqlite%' \
             ORDER BY name",
        )
        .expect("the schema reads");
    read.query_map([], |row| row.get(0))
        .expect("the schema reads")
        .collect::<Result<_, _>>()
        .expect("the schema reads")
}

/// The two tables of the folded rows, with no row, every index of them, and the version of the
/// last migration.
fn empty_and_current(store: &SqliteStore) {
    assert_eq!(
        number(store, "PRAGMA user_version"),
        i64::from(schema::known())
    );
    assert_eq!(number(store, "SELECT count(*) FROM folded_marks"), 0);
    assert_eq!(number(store, "SELECT count(*) FROM folded_groups"), 0);
    assert_eq!(number(store, "SELECT count(*) FROM folded_rows"), 0);
    assert_eq!(number(store, "SELECT count(*) FROM folded_keys"), 0);
    assert_eq!(number(store, "SELECT count(*) FROM folded_data"), 0);
    assert_eq!(indexes(store), INDEXES);
}

#[test]
fn migrations_2_and_3_make_the_folded_tables_and_their_indexes_on_a_new_store() {
    let home = Home::new("folded-new").expect("a home of the kit");
    let opened = open_with(&home, schema::MIGRATIONS).expect("the store opens");
    assert!(opened.made);
    empty_and_current(&opened.store);
    opened.store.close().expect("the store closes");
}

/// Writes groups as a build before migration 5 wrote them, on a store of version 2, 3 or 4: each
/// group and each row with its mark of 32 bytes, through the statements of that build, in one
/// transaction.
fn fold_before_marks(store: &SqliteStore, groups: &[Folded]) {
    let connection = &store.connection;
    connection
        .execute_batch("BEGIN")
        .expect("a transaction begins");
    for folded in groups {
        let (mark, run) = (
            folded.mark.as_bytes().as_slice(),
            folded.group.run.as_bytes().as_slice(),
        );
        connection
            .execute(
                "DELETE FROM folded_rows WHERE mark = ?1 AND \"group\" = ?2",
                rusqlite::params![mark, run],
            )
            .expect("the rows of the group go");
        connection
            .execute(
                "INSERT INTO folded_groups (mark, \"group\", change, \"check\") \
                 VALUES (?1, ?2, ?3, ?4) ON CONFLICT (mark, \"group\") \
                 DO UPDATE SET change = excluded.change, \"check\" = excluded.\"check\"",
                rusqlite::params![
                    mark,
                    run,
                    i64::try_from(folded.at.change().get()).expect("small"),
                    i64::from(folded.at.check())
                ],
            )
            .expect("the group is written");
        for held in folded.all_rows() {
            let id = |bytes: Option<&[u8; 16]>| bytes.map(|bytes| bytes.to_vec());
            let (at, place) = held.place.key();
            connection
                .execute(
                    "INSERT INTO folded_rows (mark, family, key, \"group\", at, id, project, \
                     run, agent, session, node, name, ended, data) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                    rusqlite::params![
                        mark,
                        held.family,
                        held.key,
                        run,
                        at,
                        place.as_bytes().as_slice(),
                        id(held.project.as_ref().map(|id| id.as_bytes())),
                        id(held.run.as_ref().map(RunId::as_bytes)),
                        id(held.agent.as_ref().map(|id| id.as_bytes())),
                        id(held.session.as_ref().map(|id| id.as_bytes())),
                        id(held.node.as_ref().map(|id| id.as_bytes())),
                        held.name,
                        held.ended.map(Timestamp::unix_millis),
                        held.data,
                    ],
                )
                .expect("the row is written");
        }
    }
    connection
        .execute_batch("COMMIT")
        .expect("the transaction commits");
}

/// The rows in memory of groups: what every read of the rows on SQLite gives once they are
/// written there.
fn in_memory(groups: &[Folded]) -> MemoryFolds {
    let mut memory = MemoryFolds::default();
    memory.fold(groups).expect("the groups fold in memory");
    memory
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
    assert_eq!((migrated.from, migrated.to), (1, schema::known()));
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

/// The list of the groups of one mark holds those of no other mark, in the order of the runs, on
/// SQLite as in memory, whose list is the one by default.
#[test]
fn the_groups_of_a_mark_are_those_of_no_other() {
    let home = Home::new("folded-under").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let at = crate::contract::Position::new(store.reader().store(), NonZeroU64::MIN, 1);
    let folded: Vec<Folded> = [
        ("build-1", 3),
        ("build-2", 2),
        ("build-1", 1),
        ("build-2", 3),
    ]
    .into_iter()
    .map(|(build, n)| Folded {
        group: Group::of(run(n)),
        mark: mark(build),
        at,
        rows: Vec::new(),
    })
    .collect();
    let mut memory = MemoryFolds::default();
    let both: [&mut dyn FoldedWrite; 2] = [&mut store, &mut memory];
    for rows in both {
        rows.fold(&folded).expect("the groups fold");
        let under = |build: &str| rows.folded_under(&mark(build)).expect("the groups read");
        assert_eq!(under("build-1"), [run(1), run(3)]);
        assert_eq!(under("build-2"), [run(2), run(3)]);
        assert_eq!(under("build-3"), []);
    }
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

/// The drop of a mark outside a job runs with the temporary storage of SQLite at its default, a
/// file, since its one statement's journal grows with the log, and the writer keeps it in memory
/// again after it. Inside a job, the drop keeps the setting that the group began with. A trigger
/// of the test reads the setting at each group that the drop removes.
#[test]
fn a_drop_of_a_mark_outside_a_job_runs_with_the_default_temporary_storage() {
    let home = Home::new("folded-drop-temporary").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    store
        .connection
        .execute_batch(
            "CREATE TABLE probe (setting INTEGER NOT NULL);
             CREATE TRIGGER probe_drop AFTER DELETE ON folded_groups BEGIN
                 INSERT INTO probe (setting) SELECT temp_store FROM pragma_temp_store;
             END;",
        )
        .expect("the probe of the test is made");
    let id = store.reader().store();
    let fold = |mark, change| Folded {
        group: group(1),
        mark,
        at: crate::contract::Position::new(id, NonZeroU64::new(change).expect("not zero"), 1),
        rows: vec![run_row(1, 1, 1, true, "a row")],
    };
    let (alone, inside) = (mark("build-1"), mark("build-2"));
    store
        .fold(&[fold(alone, 1), fold(inside, 2)])
        .expect("the groups fold");
    /// The number of `temp_store` for the default of SQLite.
    const DEFAULT: i64 = 0;
    /// The number of `temp_store` for MEMORY.
    const MEMORY: i64 = 2;
    let settings = |store: &SqliteStore| -> Vec<i64> {
        let mut read = store
            .connection
            .prepare("SELECT setting FROM probe ORDER BY rowid")
            .expect("the probe reads");
        read.query_map([], |row| row.get(0))
            .expect("the probe reads")
            .collect::<Result<_, _>>()
            .expect("the probe reads")
    };
    assert_eq!(
        number(&store, "PRAGMA temp_store"),
        MEMORY,
        "the opening is done"
    );
    store
        .drop_mark(&alone)
        .expect("the mark drops outside a job");
    assert_eq!(
        (settings(&store), number(&store, "PRAGMA temp_store")),
        (vec![DEFAULT], MEMORY),
        "the drop outside a job runs with the default, and the writer keeps memory again after it"
    );
    store
        .begin_group(crate::sqlite::Durability::Synced)
        .expect("a group begins");
    store
        .drop_mark(&inside)
        .expect("the mark drops inside a job");
    store.commit_group().expect("the group commits");
    store.after_group();
    assert_eq!(
        settings(&store),
        [DEFAULT, MEMORY],
        "the drop inside a job keeps the setting that its group began with"
    );
    assert_eq!(number(&store, "SELECT count(*) FROM folded_groups"), 0);
    store.close().expect("the store closes");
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

/// A row of the family `runs` of the tests of the indexes: run `n` in a project, at an hour, which
/// several rows share and one in seven lacks, on one of two nodes, under one of three names, and
/// ended an hour later where `n` is even.
fn listed(n: u64, project: u64) -> Row {
    let hour = i64::try_from(n % 5).expect("small");
    let place = Place {
        at: (!n.is_multiple_of(7)).then(|| at(0, hour)),
        id: Uuid::from_bytes(*run(n).as_bytes()),
    };
    let mut row = Row::new("runs", Key::Run(run(n)).text(), place);
    row.project = Some(crate::log::fold::tests::id(4, project));
    row.run = Some(run(n));
    row.agent = Some(crate::log::fold::tests::id(2, n));
    row.session = Some(session(n));
    row.node = Some(crate::log::fold::tests::id(5, n % 2));
    row.name = Some(format!("name-{}", n % 3));
    row.ended = n.is_multiple_of(2).then(|| at(0, hour + 1));
    row.data = Some(format!(r#"{{"run":{n}}}"#));
    row
}

/// The groups of runs 1 to `runs`, each with its row in project `n % projects`, under a mark.
fn listed_groups(store: &SqliteStore, mark: Mark, runs: u64, projects: u64) -> Vec<Folded> {
    let id = store.reader().store();
    (1..=runs)
        .map(|n| Folded {
            group: group(n),
            mark,
            at: crate::contract::Position::new(id, NonZeroU64::new(n).expect("not zero"), 1),
            rows: vec![listed(n, n % projects)],
        })
        .collect()
}

/// Every row of `runs` under a mark that `narrow` holds, in an order, read in pages of `size`.
fn narrowed(
    store: &dyn FoldedRead,
    mark: &Mark,
    narrow: &Narrow,
    order: Order,
    size: usize,
) -> Vec<Row> {
    let limit = NonZeroUsize::new(size).expect("not zero");
    let mut read = Vec::new();
    loop {
        let after = read.last().map(|row: &Row| row.place);
        let page = store
            .page(mark, "runs", order, after, narrow, limit)
            .expect("the rows read");
        assert!(page.len() <= size, "a page holds at most its limit");
        if page.is_empty() {
            return read;
        }
        read.extend(page);
    }
}

/// A page of an index of the lists stands in it twice: a list that is followed through it goes on behind what it gave
/// to its end, in both orders, and gives every row where it met the place.
#[test]
fn a_page_that_stands_twice_in_an_index_leads_no_list_back() {
    let home = Home::new("folded-twice").expect("a home of the kit");
    let mark = mark("build-1");
    let mut store = (open_with(&home, schema::MIGRATIONS).expect("the store opens")).store;
    let groups = listed_groups(&store, mark, 500, 2);
    store.fold(&groups).expect("the groups fold");
    let of_a_project = Narrow {
        projects: Some([crate::log::fold::tests::id(4, 1)].into_iter().collect()),
        ..Narrow::default()
    };
    let lists = [
        ("folded_rows_in_order", Narrow::default(), 500),
        ("folded_rows_by_project", of_a_project, 250),
    ]
    .map(|(name, narrow, rows)| (root_of(&store, name), narrow, rows));
    store.close().expect("the store closes");
    let file = home.folder().join(crate::sqlite::FILE);
    let whole = std::fs::read(&file).expect("the file reads");
    let mut by_the_table = 0;
    for (root, narrow, rows) in lists {
        for (what, bytes) in with_a_page_twice(&whole, root) {
            std::fs::write(&file, bytes).expect("the file is written");
            let opened = open_with(&home, schema::MIGRATIONS);
            let store = opened
                .unwrap_or_else(|error| panic!("{what}: {error}"))
                .store;
            for order in [Order::NewestFirst, Order::OldestFirst] {
                for size in [30, 1_000] {
                    let limit = NonZeroUsize::new(size).expect("not zero");
                    let (mut after, mut given) = (None, 0);
                    loop {
                        let page = store.page(&mark, "runs", order, after, &narrow, limit);
                        let page = page.unwrap_or_else(|error| panic!("{what}: {error}"));
                        let Some(last) = page.last() else {
                            break;
                        };
                        for row in &page {
                            let goes_on = after.is_none_or(|after| order.after(row.place, after));
                            assert!(goes_on, "{what}, {order:?}, pages of {size}: {after:?}");
                            after = Some(row.place);
                        }
                        assert_eq!(after, Some(last.place));
                        given += page.len();
                    }
                    assert!(given <= rows, "{what}: {given}");
                    by_the_table += u32::from(size == 1_000 && given == rows);
                }
            }
            store.close().expect("the store closes");
        }
    }
    assert!(by_the_table > 10, "{by_the_table}");
}

/// Each filter of the lists, alone and with a set of projects, as the tests of the indexes read
/// them.
fn filters() -> Vec<Narrow> {
    use crate::log::fold::tests::id;
    let projects = |numbers: &[u64]| Some(numbers.iter().map(|n| id(4, *n)).collect());
    let alone = [
        Narrow::default(),
        Narrow {
            projects: projects(&[1]),
            ..Narrow::default()
        },
        Narrow {
            run: Some(run(6)),
            ..Narrow::default()
        },
        Narrow {
            agent: Some(id(2, 9)),
            ..Narrow::default()
        },
        Narrow {
            session: Some(session(10)),
            ..Narrow::default()
        },
        Narrow {
            node: Some(id(5, 1)),
            ..Narrow::default()
        },
        Narrow {
            name: Some("name-2".to_owned()),
            ..Narrow::default()
        },
        Narrow {
            ended: Some(true),
            ..Narrow::default()
        },
        Narrow {
            ended: Some(false),
            ..Narrow::default()
        },
        Narrow {
            ended_since: Some(at(0, 3)),
            ..Narrow::default()
        },
    ];
    let mut filters = alone.to_vec();
    for set in [&[0, 2][..], &[0, 1, 3], &[1, 2, 3, 9], &[]] {
        filters.extend(alone.iter().map(|narrow| Narrow {
            projects: projects(set),
            ..narrow.clone()
        }));
    }
    filters
}

/// Migration 3 indexes a store of version 2 that holds folded rows, once: the store migrates to
/// the last version with a copy beside it, reads every row through each filter as the rows in
/// memory give it, and a second opening runs no migration.
#[test]
fn migration_3_indexes_the_rows_of_a_store_of_version_2_once() {
    let home = Home::new("folded-indexes").expect("a home of the kit");
    let rows_of = mark("build-1");
    let before = open_with(&home, &schema::MIGRATIONS[..2])
        .expect("the store of version 2 opens")
        .store;
    let groups = listed_groups(&before, rows_of, 30, 4);
    fold_before_marks(&before, &groups);
    assert_eq!(number(&before, "PRAGMA user_version"), 2);
    assert_eq!(indexes(&before).len(), 5, "version 2 has the five indexes");
    let read = |store: &dyn FoldedRead| -> Vec<Vec<Row>> {
        filters()
            .iter()
            .map(|narrow| narrowed(store, &rows_of, narrow, Order::NewestFirst, 4))
            .collect()
    };
    let held = read(&in_memory(&groups));
    assert!(held.iter().filter(|rows| !rows.is_empty()).count() > 30);
    before.close().expect("the store closes");

    let opened = open_with(&home, schema::MIGRATIONS).expect("the store migrates");
    let migrated = opened.migrated.as_ref().expect("the file is migrated");
    assert_eq!((migrated.from, migrated.to), (2, schema::known()));
    assert!(
        migrated.copy.is_file(),
        "the copy before the migration is there"
    );
    let store = opened.store;
    assert_eq!(
        number(&store, "PRAGMA user_version"),
        i64::from(schema::known())
    );
    assert_eq!(indexes(&store), INDEXES);
    assert_eq!(read(&store), held, "the migration keeps every row");
    store.close().expect("the store closes");

    let again = open_with(&home, schema::MIGRATIONS).expect("the store opens again");
    assert!(
        again.migrated.is_none() && !again.made,
        "the migration runs once"
    );
    assert_eq!(indexes(&again.store), INDEXES);
    assert_eq!(read(&again.store), held);
    again.store.close().expect("the store closes");
}

/// A set of several projects is read as the page of each project, merged: every filter, with each
/// set, in each order and in pages of each size, reads on SQLite what the store in memory reads.
#[test]
fn a_page_over_a_set_of_projects_reads_what_the_store_in_memory_reads() {
    let home = Home::new("folded-projects").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let rows_of = mark("build-1");
    let groups = listed_groups(&store, rows_of, 40, 4);
    store.fold(&groups).expect("the groups fold");
    let mut memory = MemoryFolds::default();
    memory.fold(&groups).expect("the groups fold");
    let mut read = 0;
    for narrow in filters() {
        for order in [Order::NewestFirst, Order::OldestFirst] {
            let expected = narrowed(&memory, &rows_of, &narrow, order, 100);
            read += expected.len();
            for size in [1, 2, 3, 7, 100] {
                assert_eq!(
                    narrowed(&store, &rows_of, &narrow, order, size),
                    expected,
                    "{narrow:?} {order:?} in pages of {size}"
                );
            }
        }
    }
    assert!(read > 400, "the filters read rows: {read}");
    store.close().expect("the store closes");
}

/// What `EXPLAIN QUERY PLAN` says of a statement, one line for each step of its plan. The plan does
/// not depend on the values bound, since no `ANALYZE` wrote statistics, so each parameter is bound
/// to NULL.
/// The step of a plan that reads the number of a mark by the mark, through the key of the marks.
const MARK_BY_KEY: &str =
    "SEARCH folded_marks USING COVERING INDEX sqlite_autoindex_folded_marks_1 (mark=?)";

fn plan(connection: &rusqlite::Connection, sql: &str) -> Vec<String> {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
    let nulls = vec![rusqlite::types::Null; statement.parameter_count()];
    statement
        .query_map(rusqlite::params_from_iter(nulls), |row| {
            row.get::<_, String>(3)
        })
        .and_then(|rows| rows.collect())
        .unwrap_or_else(|error| panic!("{sql}: {error}"))
}

/// Each filter of a list over the rows reads the index of its column, from the place of the page
/// in the order of the list and up to its limit, and never scans the table: a run, an agent, a
/// session, a node, a name and one project each read their own index in order, a set of projects
/// reads the index of each project (see the test above), the rows that ended at a time or after it
/// are read as that range of the index of the end and then sorted, and a list with no filter, or
/// with one that the rows of a family meet in turn, reads in the order of its list. The rows that
/// have not ended hold NULL there, which no index of a filter holds, and are found in the order of
/// the list. Two filters or more, as the lists of the API make them, read the index of the most
/// selective of them: a session, an agent or a run reads its own index, whatever the order in which
/// the indexes were made, and never the index of a node, a project or a name, which may hold every
/// row of the family.
#[test]
fn each_filter_of_a_list_reads_the_index_of_its_column() {
    use crate::log::fold::tests::id;
    let home = Home::new("folded-plans").expect("a home of the kit");
    let store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let rows_of = mark("build-1");
    let one = |narrow: Narrow, index: &'static str, column: &'static str| (narrow, index, column);
    let cases = [
        one(Narrow::default(), "folded_rows_in_order", ""),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                ..Narrow::default()
            },
            "folded_rows_by_project",
            "project=?",
        ),
        one(
            Narrow {
                run: Some(run(1)),
                ..Narrow::default()
            },
            "folded_rows_by_run",
            "run=?",
        ),
        one(
            Narrow {
                agent: Some(id(2, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_agent",
            "agent=?",
        ),
        one(
            Narrow {
                session: Some(session(1)),
                ..Narrow::default()
            },
            "folded_rows_by_session",
            "session=?",
        ),
        one(
            Narrow {
                node: Some(id(5, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_node",
            "node=?",
        ),
        one(
            Narrow {
                name: Some("name-1".to_owned()),
                ..Narrow::default()
            },
            "folded_rows_by_name",
            "name=?",
        ),
        one(
            Narrow {
                ended_since: Some(at(0, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_end",
            "ended>?",
        ),
        one(
            Narrow {
                ended: Some(true),
                ..Narrow::default()
            },
            "folded_rows_in_order",
            "",
        ),
        one(
            Narrow {
                ended: Some(false),
                ..Narrow::default()
            },
            "folded_rows_in_order",
            "",
        ),
        // Two filters or more, as the lists of the API make them: the runs by a set of projects, a
        // name, an end and a time of the end; the agents by projects, a run and a name; the
        // sessions by projects, a run, an agent and a node; the placements by projects, a run and
        // a session. A session, an agent or a run reads its own index, and of the rest the index of
        // the most selective column.
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                name: Some("name-1".to_owned()),
                ..Narrow::default()
            },
            "folded_rows_by_name",
            "name=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                ended: Some(true),
                ..Narrow::default()
            },
            "folded_rows_by_project",
            "project=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                ended: Some(false),
                ..Narrow::default()
            },
            "folded_rows_by_project",
            "project=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                ended_since: Some(at(0, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_end",
            "ended>?",
        ),
        one(
            Narrow {
                name: Some("name-1".to_owned()),
                ended: Some(true),
                ..Narrow::default()
            },
            "folded_rows_by_name",
            "name=?",
        ),
        one(
            Narrow {
                name: Some("name-1".to_owned()),
                ended: Some(false),
                ..Narrow::default()
            },
            "folded_rows_by_name",
            "name=?",
        ),
        one(
            Narrow {
                name: Some("name-1".to_owned()),
                ended_since: Some(at(0, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_end",
            "ended>?",
        ),
        one(
            Narrow {
                ended: Some(true),
                ended_since: Some(at(0, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_end",
            "ended>?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                name: Some("name-1".to_owned()),
                ended: Some(true),
                ended_since: Some(at(0, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_end",
            "ended>?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                run: Some(run(1)),
                ..Narrow::default()
            },
            "folded_rows_by_run",
            "run=?",
        ),
        one(
            Narrow {
                run: Some(run(1)),
                name: Some("name-1".to_owned()),
                ..Narrow::default()
            },
            "folded_rows_by_run",
            "run=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                run: Some(run(1)),
                name: Some("name-1".to_owned()),
                ..Narrow::default()
            },
            "folded_rows_by_run",
            "run=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                agent: Some(id(2, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_agent",
            "agent=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                node: Some(id(5, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_project",
            "project=?",
        ),
        one(
            Narrow {
                run: Some(run(1)),
                agent: Some(id(2, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_agent",
            "agent=?",
        ),
        one(
            Narrow {
                run: Some(run(1)),
                node: Some(id(5, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_run",
            "run=?",
        ),
        one(
            Narrow {
                agent: Some(id(2, 1)),
                node: Some(id(5, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_agent",
            "agent=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                run: Some(run(1)),
                agent: Some(id(2, 1)),
                node: Some(id(5, 1)),
                ..Narrow::default()
            },
            "folded_rows_by_agent",
            "agent=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                session: Some(session(1)),
                ..Narrow::default()
            },
            "folded_rows_by_session",
            "session=?",
        ),
        one(
            Narrow {
                run: Some(run(1)),
                session: Some(session(1)),
                ..Narrow::default()
            },
            "folded_rows_by_session",
            "session=?",
        ),
        one(
            Narrow {
                projects: Some(BTreeSet::from([id(4, 1)])),
                run: Some(run(1)),
                session: Some(session(1)),
                ..Narrow::default()
            },
            "folded_rows_by_session",
            "session=?",
        ),
    ];
    let limit = NonZeroUsize::new(100).expect("not zero");
    let place = Place {
        at: Some(at(0, 1)),
        id: Uuid::from_bytes(*run(1).as_bytes()),
    };
    for again in [false, true] {
        if again {
            // The indexes of 0003 made again from the most selective column to the least, so that
            // SQLite, which takes the index made last of two that it holds alike, would take the
            // index of a node, a project, a name or an end: where a session, an agent or a run is
            // given, the statement leaves it the one index that it can take.
            let columns = ["session", "agent", "run", "end", "name", "project", "node"];
            let made: Vec<String> = columns
                .iter()
                .map(|column| {
                    store
                        .connection
                        .query_row(
                            "SELECT sql FROM sqlite_schema WHERE type = 'index' AND name = ?1",
                            [format!("folded_rows_by_{column}")],
                            |row| row.get(0),
                        )
                        .expect("the schema reads")
                })
                .collect();
            for column in columns {
                store
                    .connection
                    .execute_batch(&format!("DROP INDEX folded_rows_by_{column}"))
                    .expect("the index drops");
            }
            for sql in &made {
                store
                    .connection
                    .execute_batch(sql)
                    .expect("the index is made");
            }
        }
        for (narrow, index, column) in cases.iter().cloned() {
            if again && narrow.run.is_none() && narrow.agent.is_none() && narrow.session.is_none() {
                continue;
            }
            for order in [Order::NewestFirst, Order::OldestFirst] {
                for after in [None, Some(place)] {
                    let (sql, _) = statement(&rows_of, "runs", order, after, &narrow, limit);
                    let steps = plan(&store.connection, &sql);
                    let read = &steps[0];
                    assert!(
                        read.starts_with("SEARCH folded_rows USING ")
                            && read.contains(&format!("INDEX {index} ("))
                            && read.contains("mark=? AND family=?")
                            && read.contains(column),
                        "{narrow:?} reads {index} by {column}: {steps:?}"
                    );
                    let sorted = index == "folded_rows_by_end";
                    let then: Vec<String> = if sorted {
                        vec!["USE TEMP B-TREE FOR ORDER BY".to_owned()]
                    } else {
                        Vec::new()
                    };
                    // The number of the mark is read once, by the key of the marks (migration 5).
                    let (number, rest): (Vec<&String>, Vec<&String>) =
                        steps[1..].iter().partition(|step| {
                            step.starts_with("SCALAR SUBQUERY ") || step.as_str() == MARK_BY_KEY
                        });
                    assert_eq!(
                        number.len(),
                        2,
                        "{narrow:?} reads the number of its mark once, by its key: {steps:?}"
                    );
                    assert_eq!(
                        rest,
                        then.iter().collect::<Vec<_>>(),
                        "{narrow:?} {order:?} after {after:?}: {steps:?}"
                    );
                    if after.is_some() && !sorted {
                        assert!(
                            read.contains("(at,id)"),
                            "{narrow:?} starts at the place of its page in the index: {steps:?}"
                        );
                    }
                }
            }
        }
    }
    store.close().expect("the store closes");
}

/// A group of the measure of the work of a write, as a fold writes it: the keys of its run, its
/// session and its harness id, and the answer of its run, at the change of its number.
fn measured(store: &SqliteStore, mark: Mark, n: u64) -> Folded {
    let rows = vec![run_row(n, 1, 1, true, "a row")];
    Folded {
        group: group(n),
        mark,
        at: crate::contract::Position::new(
            store.reader().store(),
            NonZeroU64::new(n).expect("not zero"),
            1,
        ),
        rows,
    }
}

/// The steps of the machine of SQLite that the write of one group takes, the checks of the
/// foreign key within its statements included, in a transaction of its own that keeps it.
fn steps_of_write(store: &SqliteStore, folded: &Folded) -> i64 {
    savepoint(&store.connection, "measured", |connection| {
        let mut writing = Writing::new(connection)?;
        writing.write(folded)?;
        Ok::<_, StoreError>(writing.steps())
    })
    .expect("the group is written")
}

/// The work of SQLite in the write of a group does not grow with the groups folded before it:
/// the write of the 2,000th group, and its write again over its own rows, take at most a quarter
/// more steps than those of the first. A plan that walked every row of the mark, as the removal
/// of the earlier rows did through the primary key, or the replace of the row of the group
/// through the checks of its foreign key, takes about four steps for each of the rows that
/// stand by then. The steps are counted, so the bound holds on any machine and with no clock.
#[test]
fn the_write_of_a_group_takes_as_many_steps_over_two_thousand_groups_as_over_none() {
    let home = Home::new("folded-level").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let first = steps_of_write(&store, &measured(&store, mark, 1));
    let first_again = steps_of_write(&store, &measured(&store, mark, 1));
    for start in (2..2_000).step_by(100) {
        let groups: Vec<Folded> = (start..(start + 100).min(2_000))
            .map(|n| measured(&store, mark, n))
            .collect();
        store.fold(&groups).expect("the groups fold");
    }
    assert_eq!(
        (
            number(&store, "SELECT count(*) FROM folded_rows"),
            number(&store, "SELECT count(*) FROM folded_keys")
        ),
        (1_999, 1_999 * 3),
        "1,999 groups of a row and 3 keys stand"
    );
    let last = steps_of_write(&store, &measured(&store, mark, 2_000));
    let last_again = steps_of_write(&store, &measured(&store, mark, 2_000));
    for (what, first, last) in [
        ("a new group", first, last),
        (
            "a group written again over its rows",
            first_again,
            last_again,
        ),
    ] {
        assert!(
            last * 4 <= first * 5,
            "{what}: {first} steps over no other group, {last} over 1,999"
        );
    }
    store.close().expect("the store closes");
}

/// Each statement of the removal of a group reads an index, and none walks the rows, the keys or
/// the groups of a mark: the delete of its rows through the index of the rows of a group, by the
/// group and the mark, as the check of the foreign key that SQLite adds to the delete of its row;
/// the delete of its stream, the list of its keys, the delete of each key and its marks, each by
/// a key or an index. The write of the row of a group has SQLite look for no row of it.
#[test]
fn each_removal_of_the_rows_of_a_group_reads_the_index_of_a_group() {
    let home = Home::new("folded-plans").expect("a home of the kit");
    let store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let of_group =
        "SEARCH folded_rows USING COVERING INDEX folded_rows_of_group (group=? AND mark=?)";
    let stream =
        "SEARCH folded_data USING INDEX sqlite_autoindex_folded_data_1 (mark=? AND group=?)";
    for (sql, steps) in [
        (ROWS_GONE, vec![of_group]),
        (
            GROUP_GONE,
            vec![
                "SEARCH folded_groups USING PRIMARY KEY (mark=? AND group=?)",
                of_group,
                "SEARCH folded_data USING COVERING INDEX sqlite_autoindex_folded_data_1 \
                 (mark=? AND group=?)",
            ],
        ),
        (DATA_GONE, vec![stream]),
        (
            KEYS_HELD,
            vec!["SEARCH folded_groups USING PRIMARY KEY (mark=? AND group=?)"],
        ),
        (
            KEY_GONE,
            vec!["SEARCH folded_keys USING PRIMARY KEY (key=? AND mark=? AND group=?)"],
        ),
        (
            MARKS_OF_GROUP,
            vec!["SEARCH folded_groups USING COVERING INDEX folded_groups_by_group (group=?)"],
        ),
        (
            GROUPS_OF_MARK,
            vec!["SEARCH folded_groups USING PRIMARY KEY (mark=?)"],
        ),
    ] {
        let plan = plan(&store.connection, sql);
        for step in steps {
            assert!(plan.iter().any(|found| found == step), "{sql}: {plan:?}");
        }
        assert!(
            plan.iter().all(|step| !step.starts_with("SCAN")
                && !step.contains("TEMP B-TREE")
                && !step.contains("folded_rows USING PRIMARY KEY")),
            "{sql}: {plan:?}"
        );
    }
    let plan = plan(&store.connection, GROUP);
    assert!(
        plan.iter().all(|step| !step.contains("folded_rows")),
        "the write of the row of a group reads no folded row: {plan:?}"
    );
    store.close().expect("the store closes");
}

/// The steps of the machine of SQLite that the removal of a group takes, through the statements of
/// a write, in a transaction of its own that keeps it: the checks of the foreign key within them
/// included, a measure of the rows that they read, which no clock gives.
fn steps_of_removal(
    store: &SqliteStore,
    remove: impl FnOnce(&mut Writing<'_>) -> Result<(), StoreError>,
) -> i64 {
    savepoint(&store.connection, "measured", |connection| {
        let mut writing = Writing::new(connection)?;
        remove(&mut writing)?;
        Ok::<_, StoreError>(writing.steps())
    })
    .expect("the group is removed")
}

/// The work of SQLite in the unfold of a group does not grow with the groups folded beside it: the
/// removal of a group under its mark, and under every mark, beside 1,999 groups takes at most a
/// quarter more steps than beside none. A check of the foreign key that walked every row of the
/// mark, as the delete of the row of a group did through the primary key before migration 0004,
/// takes about four steps for each of the rows that stand beside it.
#[test]
fn the_unfold_of_a_group_takes_as_many_steps_beside_two_thousand_groups_as_beside_none() {
    let home = Home::new("folded-unfold-level").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let held = run(1);
    let held = held.as_bytes().as_slice();
    let measure = |store: &mut SqliteStore| -> (i64, i64) {
        let folded = measured(store, mark, 1);
        store.fold(&[folded]).expect("the group folds");
        let number = number_of(&store.connection, &mark)
            .expect("the number reads")
            .expect("the mark has a number");
        let under = steps_of_removal(store, |writing| writing.remove(number, held));
        let folded = measured(store, mark, 1);
        store.fold(&[folded]).expect("the group folds again");
        let every = steps_of_removal(store, |writing| writing.unfold(held));
        assert!(
            store.group(run(1)).expect("the rows read").is_none(),
            "the group is gone"
        );
        (under, every)
    };
    let first = measure(&mut store);
    for start in (2..=2_000).step_by(100) {
        let groups: Vec<Folded> = (start..(start + 100).min(2_001))
            .map(|n| measured(&store, mark, n))
            .collect();
        store.fold(&groups).expect("the groups fold");
    }
    assert_eq!(
        (
            number(&store, "SELECT count(*) FROM folded_rows"),
            number(&store, "SELECT count(*) FROM folded_keys")
        ),
        (1_999, 1_999 * 3),
        "1,999 groups of a row and 3 keys stand"
    );
    let last = measure(&mut store);
    for (what, first, last) in [
        ("under its mark", first.0, last.0),
        ("under every mark", first.1, last.1),
    ] {
        assert!(
            last * 4 <= first * 5,
            "the unfold of a group {what}: {first} steps beside no group, {last} beside 1,999"
        );
    }
    store.close().expect("the store closes");
}

/// Migration 4 keys the index of the rows of a group by the group on a store of version 3 that
/// holds folded rows, once: the store migrates to the last version with a copy beside it, the index
/// leads with the group, every group reads its keys as before, and a second opening runs no
/// migration.
#[test]
fn migration_4_keys_the_index_of_the_rows_of_a_group_by_the_group_once() {
    let home = Home::new("folded-rows-of-group").expect("a home of the kit");
    let mark = mark("build-1");
    let before = open_with(&home, &schema::MIGRATIONS[..3])
        .expect("the store of version 3 opens")
        .store;
    let groups: Vec<Folded> = (1..=40).map(|n| measured(&before, mark, n)).collect();
    fold_before_marks(&before, &groups);
    assert_eq!(number(&before, "PRAGMA user_version"), 3);
    let keys = |store: &dyn FoldedRead| -> Vec<Option<Group>> {
        (1..=40)
            .map(|n| store.group(run(n)).expect("the rows read"))
            .collect()
    };
    let held = keys(&in_memory(&groups));
    assert!(held.iter().all(Option::is_some), "every group is folded");
    before.close().expect("the store closes");

    let opened = open_with(&home, schema::MIGRATIONS).expect("the store migrates");
    let migrated = opened.migrated.as_ref().expect("the file is migrated");
    assert_eq!((migrated.from, migrated.to), (3, schema::known()));
    assert!(
        migrated.copy.is_file(),
        "the copy before the migration is there"
    );
    let store = opened.store;
    let index: String = store
        .connection
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name = 'folded_rows_of_group'",
            [],
            |row| row.get(0),
        )
        .expect("the index is there");
    // Migration 5 names the mark after the group, where the key of the table named it before.
    assert!(
        index.ends_with("ON folded_rows (\"group\", mark)"),
        "{index}"
    );
    assert_eq!(indexes(&store), INDEXES);
    assert_eq!(keys(&store), held, "the migration keeps every row");
    store.close().expect("the store closes");

    let again = open_with(&home, schema::MIGRATIONS).expect("the store opens again");
    assert!(
        again.migrated.is_none() && !again.made,
        "the migration runs once"
    );
    assert_eq!(keys(&again.store), held);
    again.store.close().expect("the store closes");
}

/// Migration 5 names the mark of each folded group and row by a number, keeps the keys apart,
/// writes the data of each group as one stream, deflated, and leaves out the keys of the events,
/// on a store of version 4 that holds rows of the earlier form under two marks, with answers, keys
/// of runs, sessions and harness ids, and keys of events: the store migrates with a copy beside
/// it, holds one number for each mark, every key but those of the events in the table of the
/// keys, a deflated stream for each group that holds data, and gives every answer
/// as the same groups in memory give it without the keys of their events, through each filter of a
/// list, each row by its key, each key, each group under any mark and under each, and the groups
/// folded. The numbers serve the writes after it, a new mark takes one and a dropped mark gives its
/// own up, and a second opening runs no migration.
#[test]
fn migration_5_numbers_the_marks_and_leaves_out_the_keys_of_events() {
    let home = Home::new("folded-marks").expect("a home of the kit");
    let marks = [mark("build-1"), mark("build-2")];
    let before = open_with(&home, &schema::MIGRATIONS[..4])
        .expect("the store of version 4 opens")
        .store;
    let mut groups = listed_groups(&before, marks[0], 30, 4);
    groups.extend(listed_groups(&before, marks[1], 6, 2));
    let events = |n: u64| (0..5).map(move |event| Key::Event(id(6, n * 8 + event)));
    for (at, folded) in groups.iter_mut().enumerate() {
        let n = u64::try_from(at).expect("small");
        folded.rows.extend(events(n).map(|key| Row::key(&key)));
    }
    fold_before_marks(&before, &groups);
    assert_eq!(number(&before, "PRAGMA user_version"), 4);
    let event_keys = "SELECT count(*) FROM folded_rows WHERE family = 'key' AND key LIKE 'event/%'";
    assert_eq!(
        number(&before, event_keys),
        36 * 5,
        "the rows hold keys of events"
    );
    let other_keys = number(
        &before,
        "SELECT count(*) FROM folded_rows WHERE family = 'key' AND key NOT LIKE 'event/%'",
    );
    let streams = number(
        &before,
        "SELECT count(DISTINCT mark || \"group\") FROM folded_rows WHERE data IS NOT NULL",
    );
    before.close().expect("the store closes");
    let without_events: Vec<Folded> = groups
        .iter()
        .map(|folded| Folded {
            rows: (folded.rows.iter())
                .filter(|row| !row.key.starts_with("event/"))
                .cloned()
                .collect(),
            ..folded.clone()
        })
        .collect();
    let memory = in_memory(&without_events);

    let answers = |store: &dyn FoldedRead| {
        let mut read = Vec::new();
        for mark in &marks {
            for narrow in filters() {
                for order in [Order::NewestFirst, Order::OldestFirst] {
                    read.push(format!("{:?}", narrowed(store, mark, &narrow, order, 4)));
                }
            }
            for folded in &groups {
                for row in folded.rows.iter().filter(|row| row.family != KEYS) {
                    let held = store
                        .row(mark, &row.family, &row.key)
                        .expect("the row reads");
                    read.push(format!("{held:?}"));
                }
                let under = store.group_under(mark, folded.group.run).expect("reads");
                read.push(format!("{under:?}"));
            }
        }
        for folded in &groups {
            for key in folded.group.keys().into_iter().chain(events(0)) {
                read.push(format!("{:?}", store.found(&key).expect("the key reads")));
            }
            let any = store.group(folded.group.run).expect("the group reads");
            read.push(format!("{any:?}"));
        }
        read.push(format!("{:?}", store.folded().expect("the groups read")));
        read
    };
    let held = answers(&memory);
    assert!(
        held.iter().any(|answer| answer.contains("runs")),
        "the answers hold rows"
    );

    let opened = open_with(&home, schema::MIGRATIONS).expect("the store migrates");
    let migrated = opened.migrated.as_ref().expect("the file is migrated");
    assert_eq!((migrated.from, migrated.to), (4, schema::known()));
    assert!(
        migrated.copy.is_file(),
        "the copy before the migration is there"
    );
    let mut store = opened.store;
    assert_eq!(
        number(&store, "PRAGMA user_version"),
        i64::from(schema::known())
    );
    assert_eq!(indexes(&store), INDEXES);
    assert_eq!(number(&store, "SELECT count(*) FROM folded_marks"), 2);
    assert_eq!(
        number(
            &store,
            "SELECT count(*) FROM folded_keys WHERE key LIKE 'event/%'"
        ),
        0,
        "no key of an event is left"
    );
    assert_eq!(
        number(&store, "SELECT count(*) FROM folded_keys"),
        other_keys,
        "every other key stands in the table of the keys"
    );
    assert_eq!(
        (
            number(&store, "SELECT count(*) FROM folded_data"),
            number(&store, "SELECT count(*) FROM folded_data WHERE form = 1")
        ),
        (streams, streams),
        "a stream stands for each group that holds data, deflated"
    );
    assert_eq!(
        number(&store, "SELECT count(*) FROM pragma_foreign_key_check"),
        0,
        "every row names a group of its mark"
    );
    assert_eq!(answers(&store), held, "the migration keeps every answer");

    let third = mark("build-3");
    store
        .fold(&listed_groups(&store, third, 2, 1))
        .expect("a group folds under a new mark");
    assert_eq!(number(&store, "SELECT count(*) FROM folded_marks"), 3);
    store.drop_mark(&third).expect("the new mark drops");
    assert_eq!(number(&store, "SELECT count(*) FROM folded_marks"), 2);
    assert_eq!(
        answers(&store),
        held,
        "a mark dropped takes its own rows alone"
    );
    store.close().expect("the store closes");

    let again = open_with(&home, schema::MIGRATIONS).expect("the store opens again");
    assert!(
        again.migrated.is_none() && !again.made,
        "the migration runs once"
    );
    assert_eq!(answers(&again.store), held);
    again.store.close().expect("the store closes");
}

/// The sizes of the data of the answers of a folded group in the soak of the week, in bytes: the
/// mean of the tree of its run, of a placement, of its session, of its run, of its agent and of its
/// uses, as a census of the store measured them.
const ANSWERS: [usize; 6] = [2_170, 840, 825, 675, 590, 90];

/// The data of an answer of a group, of a size: records that name the ids of the group in turn, as
/// the views of a run, its session and its agent name them again and again.
fn view(n: u64, family: usize, size: usize) -> String {
    let ids = [
        run(n).to_string(),
        session(n).to_string(),
        crate::log::fold::tests::id::<Uuid>(2, n).to_string(),
    ];
    let mut data = String::new();
    for at in 0.. {
        if data.len() >= size {
            break;
        }
        data.push_str(&format!(
            r#"{{"family":{family},"at":{},"id":"{}"}}"#,
            n * 1_000 + at,
            ids[usize::try_from(at).expect("small") % ids.len()]
        ));
    }
    data.truncate(size);
    data
}

/// A group of the measure of the bytes of the data: the keys of its run, its session and its
/// harness id, and an answer of each size of [`ANSWERS`], at the change of its number.
fn sized(store: &SqliteStore, mark: Mark, n: u64) -> Folded {
    let rows = (ANSWERS.iter().enumerate())
        .map(|(family, size)| {
            let mut row = listed(n, n % 4);
            row.family = format!("family-{family}");
            row.data = Some(view(n, family, *size));
            row
        })
        .collect();
    Folded {
        group: group(n),
        mark,
        at: crate::contract::Position::new(
            store.reader().store(),
            NonZeroU64::new(n).expect("not zero"),
            1,
        ),
        rows,
    }
}

/// The bytes of the pages of a table or an index of the store, and how many of them are pages of
/// overflow, as the table `dbstat` of SQLite counts them.
fn pages_of(store: &SqliteStore, name: &str) -> (i64, i64) {
    store
        .connection
        .query_row(
            "SELECT coalesce(sum(pgsize), 0), count(*) FILTER (WHERE pagetype = 'overflow') \
             FROM dbstat WHERE name = ?1",
            [name],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("dbstat reads")
}

/// The data of the answers of a folded group stands deflated, as one stream for the group: 500
/// groups, each with answers of the sizes that the soak of the week measured, whose ids come
/// again across the answers of a group, take at most a third of the bytes of their data in the
/// pages of the streams, no stream and no row takes a page of overflow, and each row reads its
/// data back. The data of a group as it stands, in rows of their own, took about the bytes of the
/// data and half as many again.
#[test]
fn the_data_of_a_group_stands_deflated_as_one_stream() {
    let home = Home::new("folded-bytes").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let groups: Vec<Folded> = (1..=500).map(|n| sized(&store, mark, n)).collect();
    store.fold(&groups).expect("the groups fold");
    let data: usize = (groups.iter())
        .flat_map(|folded| &folded.rows)
        .filter_map(|row| row.data.as_ref().map(String::len))
        .sum();
    let data = i64::try_from(data).expect("small");
    let (streams, overflow) = pages_of(&store, "folded_data");
    let (rows, rows_overflow) = pages_of(&store, "folded_rows");
    eprintln!("{data} bytes of data in {streams} bytes of streams, the rows in {rows}");
    assert_eq!(
        (overflow, rows_overflow),
        (0, 0),
        "no stream and no row takes a page of overflow"
    );
    assert!(
        streams * 3 <= data,
        "{data} bytes of data take {streams} bytes of pages of streams"
    );
    for folded in groups.iter().step_by(25) {
        for row in &folded.rows {
            assert_eq!(
                store
                    .row(&mark, &row.family, &row.key)
                    .expect("the row reads"),
                Some(row.clone()),
                "a row reads its data back"
            );
        }
    }
    store.close().expect("the store closes");
}

/// A stream of the plain form reads as its deflated form does, and the migration deflates it: the
/// streams of 40 groups, made plain by hand, give every row and page as before, and
/// [`deflate_plain`] makes each deflated again with the same answers. A stream that does not
/// inflate, or that inflates to another size than its row names, makes the read of its rows an
/// error, and no row is given without its data.
#[test]
fn a_plain_stream_reads_as_a_deflated_one_and_a_broken_one_is_an_error() {
    let home = Home::new("folded-forms").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let groups: Vec<Folded> = (1..=40).map(|n| sized(&store, mark, n)).collect();
    store.fold(&groups).expect("the groups fold");
    let all = NonZeroUsize::new(1_000).expect("not zero");
    let answers = |store: &SqliteStore| {
        let mut read = Vec::new();
        for family in 0..ANSWERS.len() {
            let family = format!("family-{family}");
            let page = store.page(
                &mark,
                &family,
                Order::OldestFirst,
                None,
                &Narrow::default(),
                all,
            );
            read.push(format!("{page:?}"));
        }
        for row in groups.iter().flat_map(|folded| &folded.rows) {
            read.push(format!("{:?}", store.row(&mark, &row.family, &row.key)));
        }
        read
    };
    let held = answers(&store);
    assert!(
        held.iter().all(|answer| answer.starts_with("Ok(")),
        "every answer reads"
    );
    let streams = |store: &SqliteStore| -> Vec<(i64, i64, i64, Vec<u8>)> {
        let mut statement = (store.connection)
            .prepare("SELECT rowid, form, size, data FROM folded_data ORDER BY rowid")
            .expect("the streams read");
        statement
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .and_then(Iterator::collect)
            .expect("the streams read")
    };
    let deflated = streams(&store);
    assert_eq!(deflated.len(), 40, "a stream stands for each group");
    for (rowid, form, size, data) in &deflated {
        assert_eq!(*form, Form::Deflated as i64, "a write deflates its stream");
        let plain = plain(*form, *size, data.clone()).expect("the stream inflates");
        store
            .connection
            .execute(
                "UPDATE folded_data SET form = ?2, data = ?3 WHERE rowid = ?1",
                params![rowid, Form::Plain as i64, plain],
            )
            .expect("the stream is made plain");
    }
    assert_eq!(
        answers(&store),
        held,
        "a plain stream reads as a deflated one"
    );
    deflate_plain(&store.connection).expect("the plain streams deflate");
    assert_eq!(streams(&store), deflated, "each stream is deflated again");
    assert_eq!(answers(&store), held);

    for broken in [
        "UPDATE folded_data SET data = substr(data, 1, length(data) / 2)",
        "UPDATE folded_data SET size = size + 1",
    ] {
        store
            .connection
            .execute(broken, [])
            .expect("the streams are broken");
        assert!(
            answers(&store)
                .iter()
                .all(|answer| answer.starts_with("Err(")
                    && answer.contains("the data of a folded group")),
            "{broken}: every read of a row with data is an error of its stream"
        );
        for (rowid, form, size, data) in &deflated {
            store
                .connection
                .execute(
                    "UPDATE folded_data SET form = ?2, size = ?3, data = ?4 WHERE rowid = ?1",
                    params![rowid, form, size, data],
                )
                .expect("the stream comes back");
        }
    }
    assert_eq!(answers(&store), held);
    store.close().expect("the store closes");
}

/// Each read of the folded rows outside the lists reads an index, and no step scans the rows, the
/// keys or the groups: the number of a mark by the key of the marks, a row by the key of the table,
/// the mark, the family and the key, the groups that a key finds by the key of the keys, the list of
/// the keys of a group under every mark by the index of the groups by the group and under a mark by
/// the key of the groups, the stream of a group by the key of the streams, and every folded group
/// by the key of the groups, mark by mark. Only the groups of one key, a few rows, are sorted. The
/// lists are held above, each filter by its own index.
#[test]
fn every_read_of_the_rows_outside_the_lists_reads_an_index() {
    let home = Home::new("folded-read-plans").expect("a home of the kit");
    let store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    for (sql, step, sorts) in [
        (NUMBER_OF, MARK_BY_KEY, false),
        (
            ONE_ROW,
            "SEARCH folded_rows USING INDEX sqlite_autoindex_folded_rows_1 (mark=? AND family=? AND key=?)",
            false,
        ),
        (FOUND, "SEARCH k USING PRIMARY KEY (key=?)", true),
        (
            KEYS_OF_GROUP,
            "SEARCH folded_groups USING INDEX folded_groups_by_group (group=?)",
            false,
        ),
        (
            KEYS_OF_GROUP_UNDER,
            "SEARCH folded_groups USING PRIMARY KEY (mark=? AND group=?)",
            false,
        ),
        (
            DATA,
            "SEARCH folded_data USING INDEX sqlite_autoindex_folded_data_1 (mark=? AND group=?)",
            false,
        ),
        (FOLDED, "SEARCH g USING PRIMARY KEY (mark=?)", false),
    ] {
        let plan = plan(&store.connection, sql);
        assert!(plan.iter().any(|found| found == step), "{sql}: {plan:?}");
        assert!(
            plan.iter().all(|found| !found.starts_with("SCAN")
                || found == "SCAN m USING COVERING INDEX sqlite_autoindex_folded_marks_1"),
            "{sql} scans no rows and no groups: {plan:?}"
        );
        assert!(
            sorts || plan.iter().all(|found| !found.contains("TEMP B-TREE")),
            "{sql} sorts nothing: {plan:?}"
        );
    }
    store.close().expect("the store closes");
}

/// The steps of the machine of SQLite that a read takes, every row of it read, with the values
/// given.
fn steps_of_read(store: &SqliteStore, sql: &str, values: &[&dyn rusqlite::ToSql]) -> i64 {
    let mut statement = store
        .connection
        .prepare(sql)
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
    let read: usize = statement
        .query_map(values, |_| Ok(()))
        .and_then(|rows| rows.collect::<Result<Vec<()>, _>>())
        .map(|rows| rows.len())
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
    assert!(read > 0, "{sql} reads the list of the keys of the group");
    i64::from(statement.get_status(rusqlite::StatementStatus::VmStep))
}

/// The keys of a group, under its mark and under every mark, take as many steps beside 1,999
/// groups as beside none, at most a quarter more. A restart reads them for each group that it
/// keeps, so a plan that walked the keys of every group of the mark, as the key of the rows from
/// the mark and the family did while the keys stood among the rows, made its work grow with the
/// square of the groups: 24,071 steps beside 2,000 groups, where the index of the rows of a group
/// took 87.
#[test]
fn the_keys_of_a_group_take_as_many_steps_beside_two_thousand_groups_as_beside_none() {
    let home = Home::new("folded-keys-level").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let (marked, held) = (mark.as_bytes().as_slice(), run(1));
    let held = held.as_bytes().as_slice();
    let first = measured(&store, mark, 1);
    store.fold(&[first]).expect("the group folds");
    let measure = |store: &SqliteStore| {
        (
            steps_of_read(store, KEYS_OF_GROUP_UNDER, &[&held, &marked]),
            steps_of_read(store, KEYS_OF_GROUP, &[&held]),
        )
    };
    let first = measure(&store);
    for start in (2..=2_000).step_by(100) {
        let groups: Vec<Folded> = (start..(start + 100).min(2_001))
            .map(|n| measured(&store, mark, n))
            .collect();
        store.fold(&groups).expect("the groups fold");
    }
    assert_eq!(
        number(&store, "SELECT count(*) FROM folded_groups"),
        2_000,
        "2,000 groups stand"
    );
    let last = measure(&store);
    for (what, first, last) in [
        ("under its mark", first.0, last.0),
        ("under every mark", first.1, last.1),
    ] {
        assert!(
            last * 4 <= first * 5,
            "the keys of a group {what}: {first} steps beside no group, {last} beside 1,999"
        );
    }
    store.close().expect("the store closes");
}

/// Migration 6 keys the indexes of the folded rows by a run, an agent and a session by the id
/// first: the rows of every family of a group that name one run stand side by side, so that a fold
/// writes one page of the index for them and not one for each family. Every row and every answer
/// of a store of version 5 stays.
#[test]
fn migration_6_stands_the_rows_of_an_id_side_by_side_in_its_index() {
    let home = Home::new("folded-ids").expect("a home of the kit");
    let mut before = open_with(&home, &schema::MIGRATIONS[..5])
        .expect("a store of version 5")
        .store;
    let the_mark = mark("build-1");
    let store = before.reader().store();
    let groups: Vec<Folded> = (1..=40u64)
        .map(|n| Folded {
            group: group(n),
            mark: the_mark,
            at: crate::contract::Position::new(store, NonZeroU64::new(n).expect("not zero"), 1),
            rows: (0..6u64)
                .map(|family| Row {
                    family: format!("family-{family}"),
                    ..listed(n, n % 4)
                })
                .collect(),
        })
        .collect();
    before.fold(&groups).expect("the groups fold");
    // The ids in the order of their index, each once for each stretch of rows that name it.
    let stretches = |store: &SqliteStore, column: &str| -> usize {
        let mut read = store
            .connection
            .prepare(&format!(
                "SELECT {column} FROM folded_rows INDEXED BY folded_rows_by_{column} \
                 WHERE {column} IS NOT NULL"
            ))
            .expect("the index reads");
        let mut ids: Vec<Vec<u8>> = (read.query_map([], |row| row.get(0)))
            .expect("the index reads")
            .collect::<Result<_, _>>()
            .expect("the index reads");
        ids.dedup();
        ids.len()
    };
    let answers = |store: &SqliteStore| -> Vec<String> {
        (filters().iter())
            .flat_map(|narrow| {
                [Order::NewestFirst, Order::OldestFirst]
                    .map(|order| format!("{:?}", narrowed(store, &the_mark, narrow, order, 4)))
            })
            .collect()
    };
    let held = answers(&before);
    for column in ["run", "agent", "session"] {
        assert_eq!(stretches(&before, column), 40 * 6, "{column} before");
    }
    before.close().expect("the store closes");
    let opened = open_with(&home, schema::MIGRATIONS).expect("the store migrates");
    let migrated = opened.migrated.as_ref().expect("the file is migrated");
    assert_eq!((migrated.from, migrated.to), (5, schema::known()));
    let after = opened.store;
    assert_eq!(indexes(&after), INDEXES);
    for column in ["run", "agent", "session"] {
        assert_eq!(stretches(&after, column), 40, "{column} after");
    }
    assert_eq!(answers(&after), held, "every answer stands");
    after.close().expect("the store closes");
}

/// The opening vacuums the file after migration 5, which writes the folded rows into new tables
/// and drops the old one, whose pages it leaves free: on a store of version 4 whose folded rows
/// fill most of the file, the opening migrates it, says that it vacuumed it, and leaves no free
/// page and fewer pages than the migration made, with every answer read as before.
#[test]
fn the_opening_vacuums_the_pages_that_migration_5_leaves_free() {
    let home = Home::new("folded-vacuum").expect("a home of the kit");
    let before = open_with(&home, &schema::MIGRATIONS[..4])
        .expect("a store of version 4")
        .store;
    let store = before.reader().store();
    let the_mark = mark("build-1");
    let data = "x".repeat(880);
    let groups: Vec<Folded> = (1..=300u64)
        .map(|n| {
            let mut rows = Vec::new();
            for family in 0..6u64 {
                let mut row = listed(n, n % 40);
                row.family = format!("family-{family}");
                row.data = Some(data.clone());
                rows.push(row);
            }
            Folded {
                group: group(n),
                mark: the_mark,
                at: crate::contract::Position::new(store, NonZeroU64::new(n).expect("not zero"), 1),
                rows,
            }
        })
        .collect();
    fold_before_marks(&before, &groups);
    let pages = number(&before, "PRAGMA page_count");
    let rows = number(
        &before,
        "SELECT count(*) FROM folded_rows WHERE family <> 'key'",
    );
    before.close().expect("the store closes");
    let opened = open_with(&home, schema::MIGRATIONS).expect("the store migrates");
    let migrated = opened.migrated.as_ref().expect("the file is migrated");
    assert_eq!((migrated.from, migrated.to), (4, schema::known()));
    assert!(migrated.vacuumed, "the opening vacuumed the file");
    let after = opened.store;
    assert_eq!(
        number(&after, "PRAGMA freelist_count"),
        0,
        "no page stands free"
    );
    assert!(
        number(&after, "PRAGMA page_count") < pages,
        "the file holds fewer pages than before the migration: {} where it held {pages}",
        number(&after, "PRAGMA page_count")
    );
    assert_eq!(
        number(&after, "SELECT count(*) FROM folded_rows"),
        rows,
        "every answer stands"
    );
    let row = after
        .row(&the_mark, "family-3", &listed(7, 7).key)
        .expect("the row reads")
        .expect("the row stands");
    assert_eq!(row.data.as_deref(), Some(data.as_str()));
    after.close().expect("the store closes");
}

/// The data of the answers of a group of [`ANSWERS`] in turn, as a write puts it in the stream of
/// the group.
fn stream_of(n: u64) -> Vec<u8> {
    (ANSWERS.iter().enumerate())
        .flat_map(|(family, size)| view(n, family, *size).into_bytes())
        .collect()
}

/// A stream of the deflated form whose bytes changed is an error of its read, and never other
/// data: each single bit of the streams of three groups, changed in turn, makes the stream fail to
/// inflate or fail the Adler-32 checksum of the wrapper of zlib, or gives the data whole, as a bit
/// of the padding of the last deflated byte does. In raw deflate, which holds no checksum, nearly
/// half of such changes gave other data of the same size. Through the store, a bit changed in each
/// byte of the stream of a group in turn makes the read of each row of the group an error, or gives
/// the row as it was.
#[test]
fn a_changed_bit_of_a_deflated_stream_is_an_error_or_the_same_data() {
    let (mut changed, mut failed) = (0_usize, 0_usize);
    for n in 1..=3 {
        let data = stream_of(n);
        let size = i64::try_from(data.len()).expect("small");
        let stream = deflated(&data).expect("the data of a group under the bound deflates");
        assert_eq!(
            plain(Form::Deflated as i64, size, stream.clone()).expect("the stream inflates"),
            data
        );
        for bit in 0..stream.len() * 8 {
            let mut broken = stream.clone();
            broken[bit / 8] ^= 1 << (bit % 8);
            changed += 1;
            match plain(Form::Deflated as i64, size, broken) {
                Ok(read) => assert!(
                    read == data,
                    "group {n}, bit {bit} of {}: a changed stream gives other data",
                    stream.len() * 8
                ),
                Err(error) => {
                    assert!(
                        error.to_string().contains("the data of a folded group"),
                        "{error}"
                    );
                    failed += 1;
                }
            }
        }
    }
    eprintln!("{failed} of {changed} changed streams are errors, and the rest give the data whole");
    assert!(failed > 0, "a changed stream is read");

    let home = Home::new("folded-changed").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let folded = sized(&store, mark, 1);
    store
        .fold(core::slice::from_ref(&folded))
        .expect("the group folds");
    let stream: Vec<u8> = store
        .connection
        .query_row("SELECT data FROM folded_data", [], |row| row.get(0))
        .expect("the stream reads");
    let mut errors = 0_usize;
    for byte in 0..stream.len() {
        let mut broken = stream.clone();
        broken[byte] ^= 1 << (byte % 8);
        store
            .connection
            .execute("UPDATE folded_data SET data = ?1", [&broken])
            .expect("the stream is changed");
        for row in &folded.rows {
            match store.row(&mark, &row.family, &row.key) {
                Ok(read) => assert_eq!(read.as_ref(), Some(row), "byte {byte}"),
                Err(error) => {
                    assert!(
                        error.to_string().contains("the data of a folded group"),
                        "byte {byte}: {error}"
                    );
                    errors += 1;
                }
            }
        }
    }
    assert!(errors > 0, "a changed stream is read through the store");
    store.close().expect("the store closes");
}

/// A read inflates no more than the size that the row of a stream names, nor more than the bound of
/// a deflated stream ([`BOUND`]), and a write keeps the data of a larger group plain. A stream that
/// truly holds a byte more than the bound, under a row that names that size, is refused before it
/// inflates, so that a size that a bit of the disk changed lets no read inflate more than the
/// bound. The same stream under the size of the group, and the true stream of the group under a
/// size a byte smaller, fail as they reach the size. A group whose data holds a byte more than the
/// bound is written plain, reads back whole, and stays plain through the deflate of the migration.
#[test]
fn a_read_inflates_no_more_than_its_size_and_the_bound_and_a_larger_group_stays_plain() {
    let home = Home::new("folded-bound").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let folded = sized(&store, mark, 1);
    store
        .fold(core::slice::from_ref(&folded))
        .expect("the group folds");
    let (size, stream): (i64, Vec<u8>) = store
        .connection
        .query_row("SELECT size, data FROM folded_data", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .expect("the stream reads");
    let over = vec![b'0'; BOUND + 1];
    let large = miniz_oxide::deflate::compress_to_vec_zlib(&over, 1);
    let bound = i64::try_from(BOUND).expect("small");
    for (what, size, data, error) in [
        (
            "a stream of a byte more than the bound under its own size",
            bound + 1,
            &large,
            "more than a deflated stream holds",
        ),
        (
            "a stream of a byte more than the bound under the size of the group",
            size,
            &large,
            "does not inflate",
        ),
        (
            "the stream of the group under a size a byte smaller",
            size - 1,
            &stream,
            "does not inflate",
        ),
    ] {
        store
            .connection
            .execute(
                "UPDATE folded_data SET size = ?1, data = ?2",
                params![size, data],
            )
            .expect("the stream is changed");
        for row in &folded.rows {
            let read = store.row(&mark, &row.family, &row.key);
            assert!(
                read.as_ref()
                    .is_err_and(|read| read.to_string().contains(error)),
                "{what}: {read:?}"
            );
        }
    }
    store
        .connection
        .execute(
            "UPDATE folded_data SET size = ?1, data = ?2",
            params![size, stream],
        )
        .expect("the stream comes back");
    for row in &folded.rows {
        assert_eq!(
            store
                .row(&mark, &row.family, &row.key)
                .expect("the row reads")
                .as_ref(),
            Some(row)
        );
    }

    let mut larger = sized(&store, mark, 2);
    larger.rows[0].data = Some(String::from_utf8(over).expect("text"));
    store
        .fold(core::slice::from_ref(&larger))
        .expect("the larger group folds");
    let held = |store: &SqliteStore| -> (i64, i64) {
        store
            .connection
            .query_row(
                "SELECT form, size FROM folded_data WHERE \"group\" = ?1",
                [run(2).as_bytes().as_slice()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("the stream reads")
    };
    let data = (larger.rows.iter())
        .filter_map(|row| row.data.as_ref().map(String::len))
        .sum::<usize>();
    let data = i64::try_from(data).expect("small");
    assert_eq!(
        held(&store),
        (Form::Plain as i64, data),
        "the write keeps it plain"
    );
    deflate_plain(&store.connection).expect("the plain streams deflate");
    assert_eq!(
        held(&store),
        (Form::Plain as i64, data),
        "the migration keeps it plain"
    );
    for row in &larger.rows {
        assert_eq!(
            store
                .row(&mark, &row.family, &row.key)
                .expect("the row reads")
                .as_ref(),
            Some(row)
        );
    }
    store.close().expect("the store closes");
}

/// A drop of a mark removes the keys of its groups, and leaves those of every other mark. The mark
/// dropped here holds the greatest number, which SQLite gives again to the next mark, so a key of
/// the dropped mark left behind would make the next fold of its group under the new mark break the
/// key of the table of the keys.
#[test]
fn a_drop_of_a_mark_removes_its_keys_and_its_number_folds_again() {
    let home = Home::new("folded-drop-keys").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let id = store.reader().store();
    let fold = |mark, change| Folded {
        group: group(1),
        mark,
        at: crate::contract::Position::new(id, NonZeroU64::new(change).expect("not zero"), 1),
        rows: vec![run_row(1, 1, 1, true, "a row")],
    };
    let (kept, dropped, next) = (mark("build-1"), mark("build-2"), mark("build-3"));
    store.fold(&[fold(kept, 1)]).expect("the group folds");
    store.fold(&[fold(dropped, 2)]).expect("the group folds");
    let numbered = |store: &SqliteStore, mark: &Mark| {
        number_of(&store.connection, mark)
            .expect("the number reads")
            .expect("the mark has a number")
    };
    let (kept_number, dropped_number) = (numbered(&store, &kept), numbered(&store, &dropped));
    let keys_under = |store: &SqliteStore, mark: i64| {
        number(
            store,
            &format!("SELECT count(*) FROM folded_keys WHERE mark = {mark}"),
        )
    };
    let keys = i64::try_from(group(1).keys().len()).expect("small");
    assert_eq!(keys_under(&store, dropped_number), keys);
    store.drop_mark(&dropped).expect("the mark drops");
    let left = keys_under(&store, dropped_number);
    let again = store
        .fold(&[fold(next, 3)])
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        (left, again),
        (0, None),
        "no key of the dropped mark stays, and the group folds under the next mark"
    );
    assert_eq!(
        numbered(&store, &next),
        dropped_number,
        "the next mark takes the number of the dropped one"
    );
    assert_eq!(keys_under(&store, kept_number), keys);
    let mut marks = [kept, next];
    marks.sort_unstable();
    assert_eq!(
        (store
            .found(&Key::Run(run(1)))
            .expect("the key reads")
            .iter())
        .map(|at| at.mark)
        .collect::<Vec<_>>(),
        marks,
        "the key finds its group under the mark kept and the next"
    );
    store.close().expect("the store closes");
}

/// The keys of every folded group read in one pass: each key once, in the order of its text, as the
/// store in memory gives them by its default, from two marks that hold some groups each and some
/// both, through the writer and a reader alike. A key whose text names nothing is an error. The
/// read is one pass over the key of the table of the keys, which holds them in their order: it
/// reads no other table and sorts nothing.
#[test]
fn the_keys_of_every_folded_group_read_once_each_in_their_order_in_one_pass() {
    let home = Home::new("folded-every-key").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let id = store.reader().store();
    let fold = |mark, n| Folded {
        group: group(n),
        mark,
        at: crate::contract::Position::new(id, NonZeroU64::new(n).expect("not zero"), 1),
        rows: vec![run_row(n, 1, 1, true, "a row")],
    };
    let (first, second) = (mark("build-1"), mark("build-2"));
    let groups: Vec<Folded> = ((1..=20).map(|n| fold(first, n)))
        .chain((11..=30).map(|n| fold(second, n)))
        .collect();
    store.fold(&groups).expect("the groups fold");
    let read = |folds: &dyn FoldedRead| {
        let mut keys = Vec::new();
        folds
            .keys(&mut |key| keys.push(key))
            .expect("the keys read");
        keys
    };
    let every: BTreeMap<String, Key> = ((1..=30).flat_map(|n| group(n).keys()))
        .map(|key| (key.text(), key))
        .collect();
    let every: Vec<Key> = every.into_values().collect();
    assert_eq!(every.len(), 90, "three keys of each of 30 groups");
    assert_eq!(read(&in_memory(&groups)), every, "the default in memory");
    assert_eq!(read(&store), every, "the writer");
    let reader = store.open_reader().expect("a reader");
    assert_eq!(read(&reader), every, "a reader");
    drop(reader);

    let plan = plan(&store.connection, KEYS_IN_ORDER);
    assert_eq!(plan, ["SCAN folded_keys"], "{KEYS_IN_ORDER}");

    store
        .connection
        .execute(
            "INSERT INTO folded_keys (key, mark, \"group\") VALUES ('no key', 1, ?1)",
            [run(1).as_bytes().as_slice()],
        )
        .expect("a key of no form is written");
    let error = store
        .keys(&mut |_| {})
        .expect_err("a key of no form is an error");
    assert!(error.to_string().contains("names nothing"), "{error}");
    store.close().expect("the store closes");
}
