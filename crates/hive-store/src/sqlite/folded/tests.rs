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

/// The indexes of the folded rows, by name: the answers by key, the groups by run, the keys, the
/// order of a list and the rows of a group (migration 0002, keyed by the group in 0004), and the
/// filters of the lists (0003).
const INDEXES: [&str; 12] = [
    "folded_answers",
    "folded_groups_by_group",
    "folded_keys",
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
                            && read.contains(&format!("INDEX {index} (mark=? AND family=?"))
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

/// A group of the measure of the work of a write, of 4 rows as a fold writes them: the keys of its
/// run, its session and its harness id, and the answer of its run, at the change of its number.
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
/// through the checks of its foreign key, takes about four steps for each of the 47,976 rows
/// that stand by then. The steps are counted, so the bound holds on any machine and with no clock.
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
        number(&store, "SELECT count(*) FROM folded_rows"),
        1_999 * 4,
        "1,999 groups of 4 rows stand"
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

/// Each removal of the rows of a group reads them through the index of the rows of a group, by
/// the mark and the group, and the write of the row of a group has SQLite look for no row of it.
#[test]
fn each_removal_of_the_rows_of_a_group_reads_the_index_of_a_group() {
    let home = Home::new("folded-plans").expect("a home of the kit");
    let store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    for sql in [ROWS_GONE, ROWS_GONE_UNDER_EVERY_MARK] {
        let plan = plan(&store.connection, sql);
        assert!(
            plan.iter().any(|step| {
                step == "SEARCH folded_rows USING INDEX folded_rows_of_group (group=? AND mark=?)"
            }),
            "{sql}: {plan:?}"
        );
        assert!(
            plan.iter()
                .all(|step| !step.contains("folded_rows USING PRIMARY KEY")),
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

/// The steps of the machine of SQLite that statements take, run in order with the same values in
/// a transaction of their own that keeps what they do: the checks of the foreign key within them
/// included, a measure of the rows that they read, which no clock gives.
fn steps_of(store: &SqliteStore, statements: &[&str], values: &[&[u8]]) -> i64 {
    savepoint(&store.connection, "measured", |connection| {
        let mut steps = 0;
        for sql in statements {
            let mut statement = connection.prepare(sql).map_err(StoreError::new)?;
            statement
                .execute(params_from_iter(values.iter()))
                .map_err(StoreError::new)?;
            steps += i64::from(statement.get_status(rusqlite::StatementStatus::VmStep));
        }
        Ok::<_, StoreError>(steps)
    })
    .expect("the statements run")
}

/// The work of SQLite in the unfold of a group does not grow with the groups folded beside it: the
/// removal of a group under its mark, and under every mark, beside 1,999 groups takes at most a
/// quarter more steps than beside none. A check of the foreign key that walked every row of the
/// mark, as the delete of the row of a group did through the primary key before migration 0004,
/// takes about four steps for each of the 47,976 rows that stand beside it.
#[test]
fn the_unfold_of_a_group_takes_as_many_steps_beside_two_thousand_groups_as_beside_none() {
    let home = Home::new("folded-unfold-level").expect("a home of the kit");
    let mut store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    let mark = mark("build");
    let (marked, held) = (mark.as_bytes().as_slice(), run(1));
    let held = held.as_bytes().as_slice();
    let measure = |store: &mut SqliteStore| -> (i64, i64) {
        let folded = measured(store, mark, 1);
        store.fold(&[folded]).expect("the group folds");
        let under = steps_of(store, &UNFOLD_UNDER, &[marked, held]);
        let folded = measured(store, mark, 1);
        store.fold(&[folded]).expect("the group folds again");
        let every = steps_of(store, &UNFOLD, &[held]);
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
        number(&store, "SELECT count(*) FROM folded_rows"),
        1_999 * 4,
        "1,999 groups of 4 rows stand"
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

/// Each statement of an unfold reads the rows of the group through the index of the rows of a
/// group, by the group and the mark: the delete of its rows, and the check of the foreign key that
/// SQLite adds to the delete of its row. None walks the primary key from the mark.
#[test]
fn each_statement_of_an_unfold_reads_the_index_of_the_rows_of_a_group() {
    let home = Home::new("folded-unfold-plans").expect("a home of the kit");
    let store = open_with(&home, schema::MIGRATIONS)
        .expect("the store opens")
        .store;
    for sql in UNFOLD.into_iter().chain(UNFOLD_UNDER) {
        let plan = plan(&store.connection, sql);
        assert!(
            plan.iter().any(|step| {
                step == "SEARCH folded_rows USING INDEX folded_rows_of_group (group=? AND mark=?)"
            }),
            "{sql}: {plan:?}"
        );
        assert!(
            plan.iter()
                .all(|step| !step.contains("folded_rows USING PRIMARY KEY")),
            "{sql}: {plan:?}"
        );
    }
    store.close().expect("the store closes");
}

/// Migration 4 keys the index of the rows of a group by the group on a store of version 3 that
/// holds folded rows, once: the store migrates to the last version with a copy beside it, the index holds the group
/// alone, every group reads its keys as before, and a second opening runs no migration.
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
    assert!(index.ends_with("ON folded_rows (\"group\")"), "{index}");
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

/// Migration 5 names the mark of each folded group and row by a number, and leaves out the keys of
/// the events, on a store of version 4 that holds rows of the earlier form under two marks, with
/// answers, keys of runs, sessions and harness ids, and keys of events: the store migrates with a
/// copy beside it, holds one number for each mark and no key of an event, and gives every answer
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
                for row in &folded.rows {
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
    assert_eq!((migrated.from, migrated.to), (4, 5));
    assert!(
        migrated.copy.is_file(),
        "the copy before the migration is there"
    );
    let mut store = opened.store;
    assert_eq!(number(&store, "PRAGMA user_version"), 5);
    assert_eq!(indexes(&store), INDEXES);
    assert_eq!(number(&store, "SELECT count(*) FROM folded_marks"), 2);
    assert_eq!(number(&store, event_keys), 0, "no key of an event is left");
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
