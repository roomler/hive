//! The tests of the rows of the fold: the mark, the keys, and the surface of the rows over the store
//! in memory, which the store on SQLite runs as well.

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::NodeId;
use hive_core::name::HarnessName;

use super::*;
use crate::contract::StoreId;

/// An id of the kind `T` from its number, in a range of its own for each `lane`.
pub(crate) fn id<T: core::str::FromStr>(lane: u8, n: u64) -> T
where
    T::Err: core::fmt::Debug,
{
    format!("019af81b-6c{lane:02x}-7707-8707-{n:012x}")
        .parse()
        .expect("a version 7 id")
}

/// A run of the tests.
pub(crate) fn run(n: u64) -> RunId {
    id(0, n)
}

/// A session of the tests.
pub(crate) fn session(n: u64) -> SessionId {
    id(1, n)
}

/// The time of an hour of a day of the tests, from 2026-12-07.
pub(crate) fn at(day: i64, hour: i64) -> Timestamp {
    let start: Timestamp = "2026-12-07T00:00:00.000Z".parse().expect("a time");
    Timestamp::from_unix_millis(start.unix_millis() + day * 86_400_000 + hour * 3_600_000)
        .expect("a time in range")
}

/// A harness id of the tests, with the name of its harness.
pub(crate) fn harness(harness: &str, id: &str) -> (HarnessName, ExternalId) {
    (
        harness.parse().expect("a name of a harness"),
        ExternalId::try_from(id.to_owned()).expect("an external id"),
    )
}

/// The key of a harness id of the tests.
fn harness_key(harness_name: &str, id: &str) -> Key {
    let (harness, id) = harness(harness_name, id);
    Key::Harness(harness, id)
}

/// A position of the store of the tests.
fn position(change: u64) -> Position {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let store = StoreId::new(draw(&clock, &SeededEntropy::new(7)).expect("a seeded draw"));
    Position::new(store, NonZeroU64::new(change).expect("not zero"), 9)
}

/// A mark of the tests, by the build alone.
pub(crate) fn mark(build: &str) -> Mark {
    Mark::of(build, "prices", "UTC", &[("toy", 1)], &[0; 32])
}

/// A row of the family `runs` for a run, in project `project`, ended or not.
pub(crate) fn run_row(n: u64, hour: i64, project: u64, ended: bool, data: &str) -> Row {
    let place = Place {
        at: Some(at(0, hour)),
        id: Uuid::from_bytes(*run(n).as_bytes()),
    };
    let mut row = Row::new("runs", Key::Run(run(n)).text(), place);
    row.project = Some(id(4, project));
    row.run = Some(run(n));
    row.node = Some(id::<NodeId>(5, 1));
    row.name = Some(format!("run-{n}"));
    row.ended = ended.then(|| at(0, hour + 1));
    row.data = Some(data.to_owned());
    row
}

/// The group of a run with one session and a harness id.
pub(crate) fn group(n: u64) -> Group {
    let mut group = Group::of(run(n));
    group.sessions.insert(session(n));
    group
        .harness
        .insert(harness("toy", &format!("harness-{n}")));
    group
}

/// Every row of a family under a mark, in an order, read in pages of `size`, each after the last
/// row of the page before it.
pub(crate) fn every(
    store: &dyn FoldedRead,
    mark: &Mark,
    family: &str,
    order: Order,
    size: usize,
) -> Vec<Row> {
    let (limit, all) = (
        NonZeroUsize::new(size).expect("not zero"),
        Narrow::default(),
    );
    let mut read = Vec::new();
    loop {
        let after = read.last().map(|row: &Row| row.place);
        let page = store
            .page(mark, family, order, after, &all, limit)
            .expect("the rows read");
        assert!(page.len() <= size, "a page holds at most its limit");
        if page.is_empty() {
            return read;
        }
        read.extend(page);
    }
}

/// Where each group that a key finds is folded: its run, its mark and the change of its fold.
fn found(store: &dyn FoldedRead, key: &Key) -> Vec<(RunId, Mark, u64)> {
    store
        .found(key)
        .expect("the key reads")
        .into_iter()
        .map(|found| (found.group, found.mark, found.change.get()))
        .collect()
}

/// The family `runs` of a mark, in an order, after a place, with a narrowing, as their keys.
fn keys(
    store: &dyn FoldedRead,
    mark: &Mark,
    order: Order,
    after: Option<Place>,
    narrow: &Narrow,
    limit: usize,
) -> Vec<String> {
    let limit = NonZeroUsize::new(limit).expect("not zero");
    store
        .page(mark, "runs", order, after, narrow, limit)
        .expect("the rows read")
        .into_iter()
        .map(|row| row.key)
        .collect()
}

/// The rules of the surface of the rows, which the store in memory and the store on SQLite both
/// hold: rows are read back as they were written, in the order of their list after a place and
/// through each filter; a key finds its group under each mark that holds it; a group written again
/// under the same mark holds its new rows alone; rows of an old mark stand apart until the mark is
/// dropped; a group that is unfolded leaves no row under any mark, whatever marks hold it; one key
/// finds each group that holds it; and rows of one time are read in pages of any size.
pub(crate) fn surface(store: &mut dyn FoldedWrite) {
    let (old, new) = (mark("build-1"), mark("build-2"));
    let (one, two) = (
        run_row(1, 1, 1, true, "one"),
        run_row(2, 5, 2, false, "two"),
    );
    store
        .fold(&[
            Folded {
                group: group(1),
                mark: old,
                at: position(10),
                rows: vec![one.clone()],
            },
            Folded {
                group: group(2),
                mark: old,
                at: position(11),
                rows: vec![two.clone()],
            },
        ])
        .expect("the groups fold");

    assert_eq!(
        store
            .row(&old, "runs", &one.key)
            .expect("the row reads")
            .as_ref(),
        Some(&one),
        "a row reads back as it was written"
    );
    let all = Narrow::default();
    let one_key = Key::Run(run(1)).text();
    assert!(
        (store.page(
            &old,
            KEYS,
            Order::OldestFirst,
            None,
            &all,
            NonZeroUsize::MIN
        ))
        .is_err()
            && store.row(&old, KEYS, &one_key).is_err(),
        "the keys that find a group are no family of answers"
    );
    let (k1, k2) = (one.key.clone(), two.key.clone());
    assert_eq!(
        keys(store, &old, Order::NewestFirst, None, &all, 9),
        [k2.as_str(), k1.as_str()]
    );
    assert_eq!(
        keys(store, &old, Order::OldestFirst, None, &all, 9),
        [k1.as_str(), k2.as_str()]
    );
    assert_eq!(
        keys(store, &old, Order::NewestFirst, None, &all, 1),
        [k2.as_str()]
    );
    assert_eq!(
        keys(store, &old, Order::NewestFirst, Some(two.place), &all, 9),
        [k1.as_str()],
        "a page starts after its place"
    );
    assert_eq!(
        keys(store, &old, Order::OldestFirst, Some(two.place), &all, 9),
        [] as [&str; 0]
    );
    let narrowed = |narrow: Narrow| keys(store, &old, Order::NewestFirst, None, &narrow, 9);
    let projects = BTreeSet::from([id::<ProjectId>(4, 1)]);
    let filters = [
        (
            Narrow {
                projects: Some(projects),
                ..Narrow::default()
            },
            vec![k1.as_str()],
        ),
        (
            Narrow {
                run: Some(run(2)),
                ..Narrow::default()
            },
            vec![k2.as_str()],
        ),
        (
            Narrow {
                node: Some(id(5, 1)),
                ..Narrow::default()
            },
            vec![k2.as_str(), k1.as_str()],
        ),
        (
            Narrow {
                name: Some("run-1".to_owned()),
                ..Narrow::default()
            },
            vec![k1.as_str()],
        ),
        (
            Narrow {
                ended: Some(false),
                ..Narrow::default()
            },
            vec![k2.as_str()],
        ),
        (
            Narrow {
                ended_since: Some(at(0, 2)),
                ..Narrow::default()
            },
            vec![k1.as_str()],
        ),
        (
            Narrow {
                ended_since: Some(at(0, 3)),
                ..Narrow::default()
            },
            vec![],
        ),
    ];
    for (narrow, expected) in filters {
        assert_eq!(narrowed(narrow.clone()), expected, "{narrow:?}");
    }

    for key in group(1).keys() {
        assert_eq!(found(store, &key), [(run(1), old, 10)], "{key:?}");
    }
    assert_eq!(found(store, &Key::Run(run(3))), []);
    assert_eq!(
        store.group(run(1)).expect("the group reads"),
        Some(group(1)),
        "the keys give the group back whole"
    );
    assert_eq!(store.group(run(3)).expect("the group reads"), None);
    assert_eq!(
        keys(store, &new, Order::NewestFirst, None, &all, 9),
        [] as [&str; 0],
        "a mark reads its own rows alone"
    );

    // The group of run 1 is written again under a new mark, apart from the old one.
    let again = run_row(1, 1, 1, true, "one, priced again");
    store
        .fold(&[Folded {
            group: group(1),
            mark: new,
            at: position(12),
            rows: vec![again.clone()],
        }])
        .expect("the group folds under the new mark");
    assert_eq!(
        found(store, &Key::Session(session(1))),
        [(run(1), old, 10), (run(1), new, 12)]
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>(),
        "a group stands under each mark that holds it"
    );
    assert_eq!(store.row(&old, "runs", &k1).expect("reads"), Some(one));
    assert_eq!(store.row(&new, "runs", &k1).expect("reads"), Some(again));
    assert_eq!(store.folded().expect("reads").len(), 3);
    store.drop_mark(&old).expect("the old mark drops");
    assert_eq!(found(store, &Key::Session(session(1))), [(run(1), new, 12)]);
    assert_eq!(
        found(store, &Key::Run(run(2))),
        [],
        "a dropped mark leaves no key"
    );
    assert_eq!(
        keys(store, &old, Order::NewestFirst, None, &all, 9),
        [] as [&str; 0]
    );

    // A group written again under its mark holds its new rows alone.
    store
        .fold(&[Folded {
            group: Group::of(run(1)),
            mark: new,
            at: position(13),
            rows: Vec::new(),
        }])
        .expect("the group folds again");
    assert_eq!(
        keys(store, &new, Order::NewestFirst, None, &all, 9),
        [] as [&str; 0]
    );
    assert_eq!(
        found(store, &Key::Session(session(1))),
        [],
        "a key the group no longer names is gone"
    );
    assert_eq!(found(store, &Key::Run(run(1))), [(run(1), new, 13)]);

    store.unfold(&[run(1)]).expect("the group unfolds");
    assert_eq!(found(store, &Key::Run(run(1))), []);
    assert_eq!(store.group(run(1)).expect("reads"), None);
    assert_eq!(store.folded().expect("reads"), []);

    an_unfold_leaves_no_row_under_any_mark(store);
    one_key_finds_each_group_that_holds_it(store);
    a_key_that_names_nothing_is_an_error(store);
    rows_of_one_time_read_in_pages_of_any_size(store);
    assert_eq!(
        store.folded().expect("reads"),
        [],
        "each part leaves nothing"
    );
}

/// A group that two marks hold, unfolded under one of them, leaves the other whole; unfolded while
/// both hold it, it leaves no row and no key under either.
fn an_unfold_leaves_no_row_under_any_mark(store: &mut dyn FoldedWrite) {
    let (old, new) = (mark("build-1"), mark("build-2"));
    let eight = run_row(8, 3, 1, true, "eight");
    for (mark, change) in [(old, 30), (new, 31)] {
        store
            .fold(&[Folded {
                group: group(8),
                mark,
                at: position(change),
                rows: vec![eight.clone()],
            }])
            .expect("the group folds");
    }
    assert_eq!(
        found(store, &Key::Run(run(8))).len(),
        2,
        "two marks hold it"
    );
    store
        .unfold_under(&new, &[run(8)])
        .expect("the group unfolds under one mark");
    assert_eq!(
        found(store, &Key::Run(run(8))),
        [(run(8), old, 30)],
        "an unfold under one mark leaves the other whole"
    );
    assert_eq!(every(store, &new, "runs", Order::NewestFirst, 9), []);
    assert_eq!(
        every(store, &old, "runs", Order::NewestFirst, 9),
        core::slice::from_ref(&eight)
    );
    assert_eq!(store.group(run(8)).expect("reads"), Some(group(8)));
    let mut grown = group(8);
    grown.sessions.insert(session(9));
    store
        .fold(&[Folded {
            group: grown.clone(),
            mark: new,
            at: position(31),
            rows: vec![eight.clone()],
        }])
        .expect("the group folds again");
    assert_eq!(
        store.group_under(&old, run(8)).expect("reads"),
        Some(group(8))
    );
    assert_eq!(
        store.group_under(&new, run(8)).expect("reads"),
        Some(grown.clone())
    );
    assert_eq!(
        store.group(run(8)).expect("reads"),
        Some(grown),
        "a group of two marks holds the keys of both"
    );
    assert_eq!(
        store.group_under(&mark("build-3"), run(8)).expect("reads"),
        None
    );
    store.unfold(&[run(8)]).expect("the group unfolds");
    for mark in [old, new] {
        assert_eq!(every(store, &mark, "runs", Order::NewestFirst, 9), []);
        assert_eq!(store.row(&mark, "runs", &eight.key).expect("reads"), None);
    }
    for key in group(8).keys() {
        assert_eq!(found(store, &key), [], "{key:?}");
    }
    assert_eq!(store.group(run(8)).expect("reads"), None);
    assert_eq!(store.folded().expect("reads"), []);
}

/// One key in two groups under one mark: a harness id that two sessions of two groups state, a
/// run that moved from one group to another, and a key that the caller gives again. A key finds
/// each group that holds it, the same id of another harness is another key, and an answer stands
/// once under its mark: a fold that gives it again is refused whole.
fn one_key_finds_each_group_that_holds_it(store: &mut dyn FoldedWrite) {
    let old = mark("build-1");
    let shared = harness_key("toy", "shared");
    let (mut three, mut four, mut five) = (group(3), group(4), Group::of(run(5)));
    three.harness.insert(harness("toy", "shared"));
    four.harness.insert(harness("toy", "shared"));
    five.harness.insert(harness("other", "shared"));
    three.runs.insert(run(6));
    let (row_three, row_four) = (
        run_row(3, 1, 1, true, "three"),
        run_row(4, 2, 1, true, "four"),
    );
    store
        .fold(&[Folded {
            group: three.clone(),
            mark: old,
            at: position(20),
            rows: vec![row_three.clone(), Row::key(&Key::Session(session(3)))],
        }])
        .expect("a group folds with a key of its own given again");
    store
        .fold(&[
            Folded {
                group: four.clone(),
                mark: old,
                at: position(21),
                rows: vec![row_four.clone()],
            },
            Folded {
                group: five.clone(),
                mark: old,
                at: position(22),
                rows: Vec::new(),
            },
        ])
        .expect("a group folds with a harness id that another group states");
    assert_eq!(
        found(store, &shared),
        [(run(3), old, 20), (run(4), old, 21)],
        "a harness id finds each group that states it"
    );
    assert_eq!(
        found(store, &harness_key("other", "shared")),
        [(run(5), old, 22)],
        "the same id of another harness is another key"
    );
    assert_eq!(
        found(store, &Key::Session(session(3))),
        [(run(3), old, 20)],
        "a key given twice is held once"
    );
    assert_eq!(store.group(run(3)).expect("reads"), Some(three.clone()));
    assert_eq!(store.group(run(4)).expect("reads"), Some(four.clone()));

    // Run 6 moves from the group of run 3 to the group of run 4, which folds again with it.
    four.runs.insert(run(6));
    store
        .fold(&[Folded {
            group: four.clone(),
            mark: old,
            at: position(23),
            rows: vec![row_four.clone()],
        }])
        .expect("the group folds again with the run that moved");
    assert_eq!(
        found(store, &Key::Run(run(6))),
        [(run(3), old, 20), (run(4), old, 23)]
    );

    // An answer that another group holds, or that one group gives twice, is refused, and nothing
    // of the fold is kept.
    let before = (
        store.folded().expect("reads"),
        found(store, &Key::Run(run(6))),
    );
    let refused = [
        vec![row_four.clone(), row_three.clone()],
        vec![row_four.clone(), row_four.clone()],
    ];
    for rows in refused {
        let folds = [
            Folded {
                group: group(7),
                mark: old,
                at: position(24),
                rows: Vec::new(),
            },
            Folded {
                group: four.clone(),
                mark: old,
                at: position(25),
                rows,
            },
        ];
        assert!(store.fold(&folds).is_err(), "an answer stands once");
        assert_eq!(
            (
                store.folded().expect("reads"),
                found(store, &Key::Run(run(6)))
            ),
            before,
            "a refused fold keeps nothing"
        );
        assert_eq!(
            store.row(&old, "runs", &row_four.key).expect("reads"),
            Some(row_four.clone())
        );
    }

    store.unfold(&[run(3)]).expect("the group unfolds");
    assert_eq!(found(store, &Key::Run(run(6))), [(run(4), old, 23)]);
    assert_eq!(found(store, &shared), [(run(4), old, 23)]);
    assert_eq!(store.group(run(4)).expect("reads"), Some(four));
    store.unfold(&[run(4), run(5)]).expect("the groups unfold");
    assert_eq!(found(store, &shared), []);
}

/// A key of a group whose text names nothing makes the read of the group an error.
fn a_key_that_names_nothing_is_an_error(store: &mut dyn FoldedWrite) {
    let nothing = Row::new(
        KEYS,
        "nothing/9".to_owned(),
        Place {
            at: None,
            id: Uuid::nil(),
        },
    );
    store
        .fold(&[Folded {
            group: Group::of(run(9)),
            mark: mark("build-1"),
            at: position(40),
            rows: vec![nothing],
        }])
        .expect("the group folds");
    assert!(store.group(run(9)).is_err(), "a key names nothing");
    store.unfold(&[run(9)]).expect("the group unfolds");
}

/// Rows that share a time stand in the order of their ids, in either order of the list, and a
/// read in pages of any size gives each row once, in that order.
fn rows_of_one_time_read_in_pages_of_any_size(store: &mut dyn FoldedWrite) {
    let paged = mark("build-3");
    let at_hour = [
        (15, Some(4)),
        (11, Some(4)),
        (13, Some(4)),
        (16, Some(2)),
        (12, Some(4)),
        (18, None),
        (14, Some(4)),
        (17, Some(2)),
        (19, None),
    ];
    let rows: Vec<Row> = at_hour
        .iter()
        .map(|&(n, hour)| {
            let mut row = run_row(n, hour.unwrap_or(0), 1, true, "paged");
            row.place.at = row.place.at.filter(|_| hour.is_some());
            row
        })
        .collect();
    let folds: Vec<Folded> = rows
        .chunks(3)
        .zip(20..)
        .map(|(rows, n)| Folded {
            group: Group::of(run(n)),
            mark: paged,
            at: position(50 + n),
            rows: rows.to_vec(),
        })
        .collect();
    store.fold(&folds).expect("the groups fold");
    let oldest: Vec<String> = [16, 17, 11, 12, 13, 14, 15, 18, 19]
        .into_iter()
        .map(|n| Key::Run(run(n)).text())
        .collect();
    let newest: Vec<String> = oldest.iter().rev().cloned().collect();
    for size in 1..=rows.len() + 1 {
        for (order, expected) in [(Order::OldestFirst, &oldest), (Order::NewestFirst, &newest)] {
            let read: Vec<String> = every(store, &paged, "runs", order, size)
                .into_iter()
                .map(|row| row.key)
                .collect();
            assert_eq!(&read, expected, "{order:?} in pages of {size}");
        }
    }
    store.drop_mark(&paged).expect("the mark drops");
}

#[test]
fn the_rows_in_memory_hold_the_rules_of_the_surface() {
    surface(&mut MemoryFolds::default());
}

#[test]
fn each_part_of_the_mark_makes_another_mark() {
    let base = Mark::of("b", "p", "z", &[("x", 1), ("y", 2)], &[0; 32]);
    assert_eq!(
        base,
        Mark::of("b", "p", "z", &[("y", 2), ("x", 1)], &[0; 32]),
        "the versions count by name, whatever their order"
    );
    let others = [
        Mark::of("c", "p", "z", &[("x", 1), ("y", 2)], &[0; 32]),
        Mark::of("b", "q", "z", &[("x", 1), ("y", 2)], &[0; 32]),
        Mark::of("b", "p", "Europe/Vienna", &[("x", 1), ("y", 2)], &[0; 32]),
        Mark::of("b", "p", "z", &[("x", 2), ("y", 2)], &[0; 32]),
        Mark::of("b", "p", "z", &[("x", 1)], &[0; 32]),
        Mark::of("b", "p", "z", &[("x", 1), ("y", 2)], &[1; 32]),
        Mark::of("bp", "", "z", &[("x", 1), ("y", 2)], &[0; 32]),
    ];
    for other in others {
        assert_ne!(base, other);
    }
}

#[test]
fn a_key_reads_back_from_its_text() {
    let keys = [
        Key::Run(run(1)),
        Key::Agent(id(2, 1)),
        Key::Session(session(1)),
        harness_key("toy", "a/b"),
        Key::Event(id(3, 1)),
    ];
    for key in keys {
        assert_eq!(Key::parse(&key.text()), Some(key.clone()), "{}", key.text());
    }
    assert_eq!(Key::parse("run/not an id"), None);
    assert_eq!(Key::parse("other/x"), None);
    assert_eq!(
        Key::parse("harness/no-id"),
        None,
        "a harness id names its harness"
    );
    assert_eq!(Key::parse("harness/Not-A-Name/x"), None);
    assert_ne!(
        harness_key("toy", "x").text(),
        harness_key("other", "x").text(),
        "the same id of two harnesses is two keys"
    );
}
