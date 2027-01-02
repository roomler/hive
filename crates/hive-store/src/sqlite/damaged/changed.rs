//! A row whose text reads and is not the one that came, or not surely (`super::super::indexes::apart`): it is a
//! damaged row, and never one that a damaged index hides.

use std::collections::BTreeMap;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::event::log::LossMark;
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;

use super::tests::{Harm, Hurt, index_loses, limit, read_on, texts};
use super::*;
use crate::contract::{KindOrFamily, Reader as _, Scope, Store as _, Writer as _};
use crate::sqlite::indexes::Accepted;
use crate::sqlite::local::Roots;
use crate::sqlite::moving::Pause;
use crate::sqlite::schema::{self, Migration};
use crate::sqlite::{Care, SqliteStore, backup};

/// The change of the row that changes: one of a session and of a run.
const AT: u64 = 40;

/// A store of 64 events, to which `sql` was done, opened again.
fn after(name: &str, harms: &[(u64, Harm)], sql: &str) -> Hurt {
    let mut texts = texts();
    texts.truncate(64);
    let mut hurt = Hurt::new(name, harms.iter().copied().collect());
    hurt.append(texts).expect("the texts are taken");
    (hurt.store.connection)
        .execute_batch(&format!(
            "PRAGMA foreign_keys = OFF; PRAGMA ignore_check_constraints = ON; {sql}"
        ))
        .expect("the row changes");
    hurt.again()
}

/// What a read of the whole log gives, with what the store says of its damaged rows after it.
fn whole(store: &SqliteStore) -> (Vec<Stored>, DamagedRows) {
    let ahead = store.log_ahead();
    let events = read_on(|at| ahead.read(&Scope::All, at, limit(10)));
    let events = events.expect("it reads");
    assert_eq!(events.len(), 64);
    (events, store.damaged_rows())
}

/// The lost rows by their changes, each with why and with its mark.
fn lost(rows: &DamagedRows) -> BTreeMap<u64, (NotRead, LossMark)> {
    let lost = rows.lost().into_iter();
    lost.map(|(row, mark)| (row.change.get(), (row.why, mark)))
        .collect()
}

/// How many events the indexes lack whose rows are whole.
fn missed(rows: &DamagedRows) -> u64 {
    let lacks = rows.unknown_apart().lacks.into_values();
    let whole = lacks.filter(|lacks| lacks.are_whole);
    whole.map(|lacks| lacks.events).max().unwrap_or(0)
}

/// What a person who read all that waits lets go.
fn yes(rows: &DamagedRows) -> Accepted {
    Accepted {
        events: rows.lost().into_iter().map(|(row, _)| row.change).collect(),
        indexes: rows.disagree().into_iter().collect(),
    }
}

fn whys(rows: &DamagedRows) -> Vec<(u64, NotRead)> {
    let lost = lost(rows).into_iter();
    lost.map(|(change, (why, _))| (change, why)).collect()
}

/// The statement that puts a blank into the text of the row of a change, which says the same event after it.
fn a_blank(change: u64) -> String {
    format!(
        r#"UPDATE events SET text = replace(text, '"version":', '"version": ') WHERE change = {change};"#
    )
}

/// The statement that puts another number in the place of the check of a change.
fn another_check(change: u64) -> String {
    format!(r#"UPDATE changes SET "check" = "check" + 1 WHERE change = {change};"#)
}

/// The statement that gives the last digit of an id in the text of the row [`AT`] another value.
fn another_digit(field: &str) -> String {
    format!(
        "UPDATE events SET text = replace(text, json_extract(text, '$.{field}'), \
         substr(json_extract(text, '$.{field}'), 1, 35) || \
         CASE substr(json_extract(text, '$.{field}'), 36) WHEN '1' THEN '2' ELSE '1' END) WHERE change = {AT}"
    )
}

/// One digit of the session or of the run is another one in the text, or in the column. The text is an event all the
/// same, and the index says another thing than the text or than the row. That is the damage of the row, so no index
/// counts as damaged, no start makes one anew in vain, and nothing counts as hidden: the row counts as one whose event
/// is lost, at its change and with a mark, after every opening. Each read gives the event that the text is.
#[test]
fn a_row_with_another_digit_is_a_damaged_row_and_hides_nothing() {
    let column = |field: &str| {
        format!("UPDATE events SET {field} = randomblob(16) WHERE change = {AT}; REINDEX")
    };
    let (came, _) = whole(&after("changed-none", &[], "").store);
    let came = &came[39].stated;
    assert!(came.session.is_some() && came.run.is_some());
    for (case, sql, text_changed) in [
        ("session", another_digit("session"), true),
        ("run", another_digit("run"), true),
        ("session's column", column("session"), false),
        ("run's column", column("run"), false),
    ] {
        let why = match text_changed {
            true => NotRead::OtherColumns,
            false => NotRead::PlaceChanged,
        };
        let mut marks = Vec::new();
        let mut hurt = after("changed-digit", &[], &sql);
        for start in 0..2 {
            let (events, rows) = whole(&hurt.store);
            let what = format!("{case}, start {start}");
            assert_eq!(whys(&rows), [(AT, why)], "{what}");
            assert_eq!((rows.unknown(), missed(&rows)), (1, 0), "{what}");
            assert_eq!(rows.indexes(), [], "{what}");
            (hurt.store.makes_indexes_anew(|| {})).expect("nothing is to make");
            // The one of the two that is as it came says what is known of the event.
            let (row, mark) = rows.lost().remove(0);
            assert_eq!(&row.stated, came, "{what}");
            assert!(!row.to_string().contains("does not read"), "{row}");
            marks.push(mark);
            let given = &events[39];
            assert!(matches!(given.event, ReadEvent::Read(_)), "{what}");
            assert_eq!(&given.stated != came, text_changed, "{what}");
            hurt = hurt.again();
        }
        assert_eq!(marks[0], marks[1], "{case}");
    }
}

/// The kind of a row changed into another one that Hive reads. A read by either of the two gives the row. Its text is the
/// one that came, so its event is known and nobody is asked about it.
#[test]
fn a_row_of_two_kinds_is_given_to_a_read_of_each() {
    let sql = format!(
        "UPDATE events SET kind = 'run.ended' WHERE change = {AT}; REINDEX; \
         UPDATE events SET text = text WHERE change = {AT}"
    );
    let hurt = after("changed-kind", &[], &sql);
    let (events, rows) = whole(&hurt.store);
    assert_eq!(rows.rows()[0].why, NotRead::ColumnChanged);
    assert_eq!((rows.count(), rows.unknown()), (1, 0));
    assert_eq!((rows.lost(), rows.indexes()), (vec![], vec![]));
    let of_the_text = events[39].stated.kind.clone().expect("a kind");
    let of_the_row = hive_core::event::KindName::try_from("run.ended".to_owned()).expect("a kind");
    assert_ne!(of_the_text, of_the_row);
    let reader = hurt.store.reader();
    for kind in [of_the_text, of_the_row] {
        let given = read_on(|at| reader.of_kind(&kind, at, limit(5))).expect("it reads");
        let is_it = |event: &Stored| event.position.change().get() == AT;
        assert!(given.iter().any(is_it), "{kind}");
    }
}

/// An index lost three entries. The row of one of them has another letter in its data as well, which no column says and
/// the check of its change does. That one is lost, and the two others are hidden and whole.
///
/// The start alone holds the texts against their checks, and only where an index differs. So an index that was made anew
/// would leave the next start without a word of the row that is lost. Each start says the same of it, and none makes the
/// index anew before a person knows of that row. After their word it is made, and nothing is found any more that they would
/// be asked about.
#[test]
fn a_changed_text_behind_a_damaged_index_is_not_hidden() {
    let hurt = after("changed-hidden", &[], &a_blank(AT));
    let (_, rows) = whole(&hurt.store);
    assert_eq!(rows.unknown(), 0, "the check of the file alone finds it");
    index_loses(&hurt.store.connection, &[12, 40, 50]);
    let mut hurt = hurt.again();
    let mut first = BTreeMap::new();
    for start in 0..3 {
        let (_, rows) = whole(&hurt.store);
        assert_eq!(whys(&rows), [(AT, NotRead::OtherText)], "{start}");
        assert_eq!((rows.unknown(), missed(&rows)), (3, 2), "{start}");
        assert_eq!(rows.indexes(), [Index::Kinds], "{start}");
        if start == 0 {
            first = lost(&rows);
        }
        assert_eq!(lost(&rows), first, "{start}");
        let why = (hurt.store.makes_indexes_anew(|| {})).expect_err("the row is lost");
        assert!(
            why.to_string().contains("the row of the change 40 "),
            "{why}"
        );
        hurt = hurt.again();
    }
    let (_, rows) = whole(&hurt.store);
    let nobody = Accepted::default();
    (hurt.store.makes_accepted_anew(&nobody, || {})).expect_err("nobody knows of it");
    (hurt.store.makes_accepted_anew(&yes(&rows), || {})).expect("the index is made");
    // The row stays one that is lost, with the mark that it had, and nothing is hidden any more.
    assert_eq!(lost(&rows), first);
    assert_eq!((rows.unknown(), missed(&rows)), (1, 0));
    assert_eq!(rows.indexes(), []);
    let hurt = hurt.again();
    let (_, rows) = whole(&hurt.store);
    assert_eq!((rows.count(), rows.indexes()), (0, vec![]));
}

/// A column by which no read finds a row changed, or that of its kind, and its text is the one that came. Every read gives
/// the event as it came: that of the whole log, those of its kind, of its run and of its session, and that of its id. So
/// whatever Hive reads in the log to decide something has it, the settings of the person, what was spent and the
/// launches among it. The row counts as damaged and as no lost one, so nobody is asked about it, and it keeps no index
/// from being made anew. After that no index differs, so the next start looks at no row, and `hive db check` alone finds it.
#[test]
fn a_changed_column_that_no_read_goes_by_loses_nothing() {
    let (came, _) = whole(&after("changed-none", &[], "").store);
    let came = &came[39];
    let kind = came.stated.kind.clone().expect("a kind");
    let run = Scope::Run(came.stated.run.expect("a run"));
    let session = Scope::Session(came.stated.session.expect("a session"));
    for set in [
        "at = at + 1",
        "kind = 'run.ended'",
        "kind = NULL",
        "version = version + 1",
        "source = 'another'",
        "node = randomblob(16)",
        "agent = randomblob(16)",
        "turn = randomblob(16)",
    ] {
        let sql = format!("UPDATE events SET {set} WHERE change = {AT}");
        let hurt = after("changed-beside", &[], &sql);
        index_loses(&hurt.store.connection, &[12]);
        let mut hurt = hurt.again();
        let (events, rows) = whole(&hurt.store);
        let of_it: Vec<_> = rows
            .rows()
            .iter()
            .map(|row| (row.change.get(), row.why))
            .collect();
        assert_eq!(of_it, [(AT, NotRead::ColumnChanged)], "{set}");
        let said = rows.rows()[0].to_string();
        assert!(said.ends_with("its text is as it came"), "{said}");
        assert!(!said.contains("does not read"), "{said}");
        assert_eq!(
            (rows.unknown(), missed(&rows)),
            (1, 1),
            "{set}: the other row"
        );
        assert_eq!(
            (rows.lost(), rows.indexes()),
            (vec![], vec![Index::Kinds]),
            "{set}"
        );
        let gives = |events: &[Stored], what: &str| {
            let is_it = |event: &&Stored| event.position.change().get() == AT;
            let given = events.iter().find(is_it);
            let given = given.unwrap_or_else(|| panic!("{set}: the read of {what} misses it"));
            assert_eq!(given.text.get(), came.text.get(), "{set}: {what}");
            assert_eq!(given.stated, came.stated, "{set}: {what}");
            assert!(matches!(given.event, ReadEvent::Read(_)), "{set}: {what}");
        };
        let every = |store: &SqliteStore| {
            let reader = store.reader();
            let kinds = [KindOrFamily::Kind(kind.clone())];
            let of_kind = read_on(|at| reader.of_kind(&kind, at, limit(5)));
            gives(&of_kind.expect("it reads"), "its kind");
            let of_kinds = read_on(|at| reader.of_kinds(&kinds, at, limit(5)));
            gives(&of_kinds.expect("it reads"), "some kinds");
            for (scope, what) in [(&run, "its run"), (&session, "its session")] {
                let events = read_on(|at| reader.read(scope, at, limit(5)));
                gives(&events.expect("it reads"), what);
            }
            let by_id = reader.get(came.stated.id).expect("it reads");
            gives(&[by_id.expect("it is held")], "its id");
        };
        gives(&events, "the whole log");
        every(&hurt.store);
        (hurt.store.makes_indexes_anew(|| {})).expect("the index is made");
        assert_eq!((rows.unknown(), rows.indexes()), (0, vec![]), "{set}");
        every(&hurt.store);
        let hurt = hurt.again();
        let (events, rows) = whole(&hurt.store);
        gives(&events, "the whole log after a start");
        every(&hurt.store);
        assert_eq!((rows.unknown(), rows.indexes()), (0, vec![]), "{set}");
        let noted = u64::from(set.starts_with("kind"));
        assert_eq!(rows.count(), noted, "{set}: an index says the kind alone");
        let file = hurt.home.folder().join(crate::sqlite::FILE);
        let check = backup::check(&file, backup::Depth::Full);
        let check = check.expect("the check reads the file");
        let found: Vec<_> = check
            .damaged
            .iter()
            .map(|row| (row.change.get(), row.why))
            .collect();
        assert_eq!(found, [(AT, NotRead::ColumnChanged)], "{set}");
    }
}

/// A column of a row changed, and the log holds no check of its change, or another number there. The next check that fits
/// what the texts make proves the text of the row, so the column is all that changed. Where the text changed as well,
/// nothing says which of the two is as it came.
#[test]
fn a_changed_column_beside_a_damaged_check_is_told_by_the_next_check() {
    let other =
        |column: &str| format!("UPDATE events SET {column} = randomblob(16) WHERE change = {AT};");
    let no_check = [(AT, Harm::NoCheck)];
    for (what, harms, sql, why, unknown) in [
        (
            "the turn and another check",
            &[][..],
            other("turn") + &another_check(AT),
            NotRead::ColumnChanged,
            1,
        ),
        (
            "the turn and no check",
            &no_check,
            other("turn"),
            NotRead::ColumnChanged,
            1,
        ),
        (
            "the session and another check",
            &[],
            other("session") + &another_check(AT),
            NotRead::PlaceChanged,
            2,
        ),
        (
            "the run and no check",
            &no_check,
            other("run"),
            NotRead::PlaceChanged,
            2,
        ),
        (
            "the turn and the text",
            &[],
            other("turn") + &a_blank(AT),
            NotRead::OtherColumns,
            2,
        ),
    ] {
        let hurt = after("changed-both", harms, &sql);
        index_loses(&hurt.store.connection, &[12]);
        let hurt = hurt.again();
        let (_, rows) = whole(&hurt.store);
        let named: Vec<_> = rows
            .rows()
            .iter()
            .map(|row| (row.change.get(), row.why))
            .collect();
        assert_eq!(named, [(AT, why)], "{what}");
        assert_eq!((rows.unknown(), missed(&rows)), (unknown, 1), "{what}");
    }
}

/// The number in the place of a check is another one, or there is none, while the text of the row and those behind it are as
/// they came. The next check that fits what the texts make proves each of them, so nothing is lost: what an index lacks
/// is hidden, also where it is the entry of such a row, and a start makes the index anew. The rows count as ones of which
/// the log holds no check. Where one of the texts changed as well, no check proves any of them, and the index waits for the
/// word of a person.
#[test]
fn a_check_that_is_damaged_alone_loses_no_event() {
    let of_three = another_check(40) + &another_check(41);
    for (what, gone, sql, unchecked, lost) in [
        ("the first", &[][..], another_check(1), &[1][..], &[][..]),
        ("one", &[], another_check(40), &[40], &[]),
        (
            "three",
            &[(42, Harm::NoCheck)],
            of_three.clone(),
            &[40, 41, 42],
            &[],
        ),
        (
            "three and a text",
            &[(42, Harm::NoCheck)],
            of_three + &a_blank(AT),
            &[42],
            &[40, 41],
        ),
    ] {
        let hurt = after("changed-check", gone, &sql);
        let (_, rows) = whole(&hurt.store);
        assert_eq!(rows.unknown(), 0, "{what}: each index is that of the log");
        index_loses(&hurt.store.connection, &[1, 12, 40]);
        let mut hurt = hurt.again();
        let (_, rows) = whole(&hurt.store);
        let is_lost: Vec<_> = lost.iter().map(|at| (*at, NotRead::OtherText)).collect();
        assert_eq!(whys(&rows), is_lost, "{what}");
        let hidden = if lost.is_empty() { 3 } else { 2 };
        let known = (rows.unknown(), missed(&rows));
        assert_eq!(known, (hidden + number(lost.len()), hidden), "{what}");
        let without = |rows: &DamagedRows| -> Vec<u64> {
            let rows = rows.rows().into_iter();
            rows.filter(|row| row.why == NotRead::NoCheck)
                .map(|row| row.change.get())
                .collect()
        };
        assert_eq!(without(&rows), unchecked, "{what}");
        let made = hurt.store.makes_indexes_anew(|| {});
        assert_eq!(made.is_ok(), lost.is_empty(), "{what}: {made:?}");
        (hurt.store.makes_accepted_anew(&yes(&rows), || {})).expect("the index is made");
        assert_eq!(rows.indexes(), [], "{what}");
        assert_eq!(rows.unknown(), number(lost.len()), "{what}");
        assert_eq!(without(&rows), unchecked, "{what}");
    }
}

/// The text of a row does not read, and the log lost the check of its change. So no text and no check says what the check
/// of the next one is made of, and nothing says of the text of that one whether it came so. A later check that proves the
/// texts behind it proves nothing of it.
#[test]
fn no_check_proves_a_row_behind_one_that_does_not_read() {
    let sql = format!(
        "UPDATE events SET text = 'lost' WHERE change = {AT}; {} {}",
        a_blank(41),
        another_check(42)
    );
    let hurt = after("changed-behind", &[(AT, Harm::NoCheck)], &sql);
    index_loses(&hurt.store.connection, &[12, 41]);
    let hurt = hurt.again();
    let (_, rows) = whole(&hurt.store);
    let whys = whys(&rows);
    let changes: Vec<_> = whys.iter().map(|(change, _)| *change).collect();
    assert_eq!(changes, [AT, 41]);
    assert_eq!(whys[1].1, NotRead::Unproven);
    assert_eq!((rows.unknown(), missed(&rows)), (3, 1));
}

/// The log lost the check of a change, and no later one proves the texts: that of the change changed as well, or it is
/// the last. Nothing says of such a text whether it is the one that came. Where an index lacks the entry of the row,
/// nobody can say that nothing is lost: it is a damaged row in the list, and no index is made before a person knows of it.
/// Once one is made that has it, the row counts as it did before, as it does where the index never lacked it.
#[test]
fn a_row_that_no_check_holds_is_not_hidden() {
    let last = 64;
    for (at, sql, lacking, unproven, hidden) in [
        (AT, a_blank(AT), &[12][..], &[][..], 1),
        (AT, a_blank(AT), &[12, 40], &[40][..], 1),
        (AT, a_blank(AT), &[41], &[41][..], 0),
        (AT, a_blank(AT), &[12, 40, 41, 50], &[40, 41][..], 2),
        (last, String::new(), &[12, 64], &[last][..], 1),
    ] {
        let what = format!("{lacking:?}");
        let hurt = after("changed-unproven", &[(at, Harm::NoCheck)], &sql);
        let (_, rows) = whole(&hurt.store);
        assert_eq!((rows.count(), rows.unknown()), (1, 0), "{what}");
        index_loses(&hurt.store.connection, lacking);
        let mut hurt = hurt.again();
        let (_, rows) = whole(&hurt.store);
        let expected: Vec<_> = (unproven.iter())
            .map(|change| (*change, NotRead::Unproven))
            .collect();
        assert_eq!(whys(&rows), expected, "{what}");
        let lacks = number(lacking.len());
        assert_eq!((rows.unknown(), missed(&rows)), (lacks, hidden), "{what}");
        assert_eq!(rows.indexes(), [Index::Kinds], "{what}");
        let made = hurt.store.makes_indexes_anew(|| {});
        assert_eq!(made.is_ok(), unproven.is_empty(), "{what}: {made:?}");
        (hurt.store.makes_accepted_anew(&yes(&rows), || {})).expect("the index is made");
        assert_eq!((rows.count(), rows.unknown()), (1, 0), "{what}: made anew");
        assert_eq!(rows.lost(), [], "{what}: made anew");
        assert_eq!(rows.rows()[0].why, NotRead::NoCheck, "{what}");
        let hurt = hurt.again();
        let (_, rows) = whole(&hurt.store);
        assert_eq!((rows.count(), rows.unknown()), (1, 0), "{what}: a start");
    }
}

/// The index of the runs loses the entry of a change, and SQLite says nothing of it.
fn runs_lose(connection: &Connection, change: u64) {
    let of_runs = "SELECT sql FROM sqlite_schema WHERE name = 'events_of_run'";
    let of_runs: String = (connection.query_row(of_runs, [], |row| row.get(0))).expect("an index");
    let lacks = format!(
        "DROP INDEX events_of_run; {of_runs} AND change <> {change}; PRAGMA writable_schema = ON;
         UPDATE sqlite_schema SET sql = '{of_runs}' WHERE name = 'events_of_run';
         PRAGMA writable_schema = OFF;"
    );
    connection
        .execute_batch(&lacks)
        .expect("it loses the entry");
}

/// A file of an older schema lacks an index that a later migration makes. That is no damage of it: the opening migrates the
/// file before anybody asks which indexes wait for the word of the person, so this one is offered to them at no time and no
/// event counts for it, after a stop of each kind. An index that the file has and that lost an entry counts alone. A start
/// makes it anew after a clean stop, and the word lets it go after another one. A check of the file as it was finds each
/// column by itself, and names the row that has another one.
#[test]
fn a_file_of_an_older_schema_offers_no_index_that_it_never_had() {
    let care = Care {
        judged: false,
        synced: false,
        renews: false,
    };
    let opened = |home: &Home, migrations: &'static [Migration]| {
        let made = draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(7));
        let made = made.expect("a seeded source never fails");
        let (roots, pause) = (Roots::default(), Pause::none());
        let opened = SqliteStore::open_with(home.folder(), made, &roots, pause, migrations, care);
        opened.map(|opened| opened.store)
    };
    let mut texts = texts();
    texts.truncate(64);
    for (at, migration) in schema::MIGRATIONS.iter().enumerate() {
        let (version, of_it) = (migration.version, &schema::MIGRATIONS[..=at]);
        for (is_clean, loses) in [(true, false), (true, true), (false, false), (false, true)] {
            let what = format!("schema {version}, clean: {is_clean}, an entry lost: {loses}");
            let home = Home::new("changed-older").expect("a home of the kit");
            let mut store = opened(&home, of_it).unwrap_or_else(|error| panic!("{what}: {error}"));
            store.append(texts.clone()).expect("the texts are taken");
            (store.checkpoints).settled(core::time::Duration::from_secs(60));
            if loses {
                runs_lose(&store.connection, AT);
            }
            match is_clean {
                true => store.close().expect("the store closes"),
                false => drop(store),
            }
            if is_clean {
                let file = home.folder().join(crate::sqlite::FILE);
                let found = backup::check(&file, backup::Depth::Full).expect("it is checked");
                assert_eq!((found.schema, found.damaged), (version, vec![]), "{what}");
                assert_eq!(found.problems.is_empty(), !loses, "{what}");
            }
            let mut store = opened(&home, schema::MIGRATIONS)
                .unwrap_or_else(|error| panic!("{what}: it opens: {error}"));
            let (_, rows) = whole(&store);
            let lost = if loses { vec![Index::Runs] } else { vec![] };
            assert_eq!(rows.indexes(), lost, "{what}");
            let waits = if is_clean { &[][..] } else { &lost[..] };
            let unlike = rows.unlike().into_iter();
            let unlike: Vec<_> = unlike.map(|(differs, _)| differs.index()).collect();
            assert_eq!(unlike, waits, "{what}");
            assert_eq!(rows.lost(), [], "{what}");
            let made = store.makes_indexes_anew(|| {});
            assert_eq!(made.is_ok(), waits.is_empty(), "{what}: {made:?}");
            let made = store.makes_accepted_anew(&yes(&rows), || {});
            made.unwrap_or_else(|error| panic!("{what}: {error}"));
            assert_eq!((rows.count(), rows.indexes()), (0, vec![]), "{what}");
            store.close().expect("the store closes");
        }
        let home = Home::new("changed-older").expect("a home of the kit");
        let mut store = opened(&home, of_it).expect("it opens");
        store.append(texts.clone()).expect("the texts are taken");
        (store.checkpoints).settled(core::time::Duration::from_secs(60));
        let sql = format!("UPDATE events SET turn = zeroblob(16) WHERE change = {AT}");
        store.connection.execute_batch(&sql).expect("it changes");
        store.close().expect("the store closes");
        let file = home.folder().join(crate::sqlite::FILE);
        let found = backup::check(&file, backup::Depth::Full).expect("it is checked");
        let named: Vec<_> = (found.damaged.iter())
            .map(|row| (row.change.get(), row.why))
            .collect();
        assert_eq!(named, [(AT, NotRead::ColumnChanged)], "schema {version}");
    }
}

/// Where two indexes lack the entry of a row that no check holds, the row counts until each of them has it again.
#[test]
fn a_row_that_no_check_holds_counts_until_each_index_has_it() {
    let hurt = after("changed-two", &[(AT, Harm::NoCheck)], &a_blank(AT));
    index_loses(&hurt.store.connection, &[40]);
    runs_lose(&hurt.store.connection, AT);
    let hurt = hurt.again();
    let (_, rows) = whole(&hurt.store);
    assert_eq!(rows.indexes(), [Index::Kinds, Index::Runs]);
    let counts = [(AT, NotRead::Unproven)];
    assert_eq!(whys(&rows), counts);
    let log = (rows.may_be_made_anew(&yes(&rows))).expect("all of it is accepted");
    for (index, left) in [(Index::Kinds, &counts[..]), (Index::Runs, &[])] {
        rows.made_anew(&BTreeSet::from([index]), &log);
        assert_eq!(whys(&rows), left, "{index}");
    }
    assert_eq!(rows.unknown(), 0);
}

/// An index of which SQLite refuses a page has the entry of no row that no check holds.
#[test]
fn a_refused_index_proves_no_row() {
    let hurt = after("changed-refused", &[(AT, Harm::NoCheck)], &a_blank(AT));
    let root = "SELECT rootpage, (SELECT * FROM pragma_page_size) FROM sqlite_schema WHERE name = 'events_of_run'";
    let (root, size) = (hurt.store.connection)
        .query_row(root, [], |row| {
            Ok((row.get::<_, u32>(0)?, row.get::<_, u32>(1)?))
        })
        .expect("the index is there");
    let Hurt { store, home, .. } = hurt;
    store.close().expect("the store closes");
    let file = home.folder().join(crate::sqlite::FILE);
    let mut bytes = std::fs::read(&file).expect("the file reads");
    let at = usize::try_from((root - 1) * size).expect("a place");
    bytes[at..at + 512].fill(0);
    std::fs::write(&file, bytes).expect("the sector is lost");
    let store = super::tests::opened(&home).unwrap_or_else(|error| panic!("it opens: {error}"));
    let (_, rows) = whole(&store);
    assert_eq!(rows.indexes(), [Index::Runs]);
    assert_eq!(
        whys(&rows),
        [(AT, NotRead::Unproven), (AT + 1, NotRead::Unproven)]
    );
    // How many of the others it hides nobody counts: it is one at the least.
    assert_eq!((rows.unknown(), missed(&rows)), (3, 1));
    // Where the log holds no check at all, no row is whole for sure: each one of a run counts by itself.
    (store.connection)
        .execute_batch("PRAGMA foreign_keys = OFF; DELETE FROM changes")
        .expect("the checks are gone");
    store.close().expect("the store closes");
    let store = super::tests::opened(&home).unwrap_or_else(|error| panic!("it opens: {error}"));
    let (events, rows) = whole(&store);
    assert_eq!(rows.indexes(), [Index::Runs]);
    let of_a_run = events.iter().filter(|event| event.stated.run.is_some());
    let of_a_run = u64::try_from(of_a_run.count()).expect("a few");
    assert!(of_a_run > 60);
    assert_eq!((rows.unknown(), missed(&rows)), (of_a_run, 0));
}

/// What a read finds of a damaged index while the store is open was held against no row, so nothing says of it that it is
/// only hidden.
#[test]
fn what_is_refused_while_the_store_is_open_is_not_called_hidden() {
    let hurt = after("changed-live", &[], "");
    let (_, rows) = whole(&hurt.store);
    rows.refuses(Index::Kinds);
    assert_eq!((rows.unknown(), missed(&rows)), (1, 0));
    let (_, rows) = whole(&hurt.store);
    assert_eq!((rows.unknown(), missed(&rows)), (0, 0), "the log says so");
    index_loses(&hurt.store.connection, &[12, 50]);
    let hurt = hurt.again();
    let (_, rows) = whole(&hurt.store);
    rows.refuses(Index::Kinds);
    rows.refuses(Index::Runs);
    assert_eq!((rows.unknown(), missed(&rows)), (2, 2));
}

/// The table lost the change of a row, so it stands in no order, and the rows are looked at by the changes that the index
/// of the ids names. The row with another digit is found all the same, and one that is whole is none, also where its check
/// is another number.
#[test]
fn a_changed_row_is_found_in_a_table_out_of_order() {
    let sql = format!(
        "{}; UPDATE events SET change = 0 WHERE change = 20; {}",
        another_digit("session"),
        another_check(50)
    );
    let hurt = after("changed-astray", &[], &sql);
    let ahead = hurt.store.log_ahead();
    let events = read_on(|at| ahead.read(&Scope::All, at, limit(10)));
    assert_eq!(events.expect("it reads").len(), 63);
    let rows = hurt.store.damaged_rows();
    // No read gives the event of the row that lost its change, and the list of the checks names that change.
    assert_eq!(
        whys(&rows),
        [(20, NotRead::Lost), (AT, NotRead::OtherColumns)]
    );
    assert_eq!((rows.unknown(), missed(&rows)), (2, 0));
}
