//! What the pass remembers of a key that nothing in memory holds, and where it asks the rows again
//! all the same ([`Pass::quiet`]).

use super::*;
use crate::contract::{Projection, Reads};
use crate::log::fold::Parted;

/// The sessions of the golden logs, which name an agent and do not hold it, as the tree does with an
/// agent that only its sessions and its own events name.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Unheld(Sessions);

impl Projection for Unheld {
    fn name(&self) -> &'static str {
        "unheld"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        self.0.apply(event);
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

impl Parted for Unheld {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.0.ended(before)
    }

    fn ended_among(&self, keys: &BTreeSet<Key>, before: Timestamp) -> Vec<Group> {
        self.0.ended_among(keys, before)
    }

    fn forget(&mut self, group: &Group) {
        self.0.forget(group);
    }

    fn holds(&self, key: &Key) -> bool {
        !matches!(key, Key::Agent(_)) && self.0.holds(key)
    }
}

/// An event of the agent of these tests, in the session of a number or in none.
fn said(n: u64, when: Timestamp, of: Option<u64>, kind: &str) -> String {
    let text = event(n, when, of.map(run), of.map(session), kind);
    with_agent(&text, id(2, 7))
}

/// A start over the whole log on one page: how many groups it wrote and kept.
fn start(log: &MemoryStore, rows: &mut MemoryFolds) -> (usize, usize) {
    let mut followers = Followers::new().in_pages(NonZeroUsize::new(1_000).expect("a page"));
    followers.add_parted(Unheld::default()).expect("one name");
    let done = followers
        .rebuild_folded(
            &log.reader(),
            &SimulatedClock::new(at(6, 0)),
            &mut day_hold(),
            &mark("build-1"),
            rows,
            |_, _| Ok(Vec::new()),
        )
        .expect("the rebuild folds");
    assert!(done.failed.is_empty(), "{done:?}");
    (done.written, done.kept)
}

/// The change of the rows of each group.
fn changes(rows: &MemoryFolds) -> BTreeMap<RunId, u64> {
    let folded = rows.folded().expect("the rows read");
    let changes = folded.iter().map(|found| (found.group, found.change.get()));
    changes.collect()
}

/// Rows that an event of their agent alone follows are written again, where the pass asked for the
/// agent before the change of the rows and reaches the event on the same page. Such an event names
/// no run and no session, so the net alone finds that the rows are behind it.
#[test]
fn rows_that_an_event_of_their_agent_alone_follows_are_written_again() {
    let mut log = store(87);
    let texts = vec![
        said(1, at(0, 1), None, "toy.step"),
        said(2, at(0, 2), Some(501), "toy.step"),
        said(3, at(0, 3), Some(501), "session.ended"),
    ];
    log.append(texts).expect("the store in memory appends");
    let mut rows = MemoryFolds::default();
    assert_eq!(start(&log, &mut rows), (1, 0), "the first start");
    log.append(vec![said(4, at(2, 1), None, "toy.step")])
        .expect("the store in memory appends");
    assert_eq!(start(&log, &mut rows), (1, 0), "a start after the event");
    assert_eq!(changes(&rows).into_values().collect::<Vec<_>>(), [4]);
    assert_eq!(start(&log, &mut rows), (0, 1), "a start with nothing new");
}

/// Where the rows of two groups of one agent are of two changes, the pass asks again past the
/// earlier of them. No pass leaves an event of the agent between two such changes, so the test puts
/// the earlier rows back by hand.
#[test]
fn the_earliest_rows_of_a_key_say_when_it_is_asked_again() {
    let mut log = store(88);
    let texts = vec![
        said(1, at(0, 1), None, "toy.step"),
        said(2, at(0, 2), Some(501), "session.ended"),
        said(3, at(0, 3), Some(502), "session.ended"),
    ];
    log.append(texts).expect("the store in memory appends");
    let mut rows = MemoryFolds::default();
    assert_eq!(start(&log, &mut rows), (2, 0), "the first start");
    let earlier = rows.clone();
    log.append(vec![said(4, at(2, 1), None, "toy.step")])
        .expect("the store in memory appends");
    assert_eq!(start(&log, &mut rows), (2, 0), "a start after the event");
    let mark = mark("build-1");
    for found in earlier.folded().expect("the rows read").iter().take(1) {
        let group = earlier.group_under(&mark, found.group).expect("reads");
        let folded = Folded {
            group: group.expect("a folded group holds its keys"),
            mark,
            at: Position::new(log.reader().store(), found.change, found.check),
            rows: Vec::new(),
        };
        rows.fold(&[folded]).expect("the rows are put back");
    }
    let mut held: Vec<u64> = changes(&rows).into_values().collect();
    held.sort_unstable();
    assert_eq!(held, [3, 4], "the rows of one group are behind the event");
    assert_eq!(start(&log, &mut rows), (1, 1), "the group behind it alone");
    assert_eq!(changes(&rows).into_values().collect::<Vec<_>>(), [4, 4]);
}

/// Two reports about one event, the first before its group folds and the second after it: the second
/// brings the group back. The event that a report is about leads to the group by what the log holds
/// of it, so the fold of the group names no key of it, and the pass never notes such a key.
#[test]
fn a_second_report_about_an_event_brings_its_group_back() {
    let report = |n: u64, when| {
        let about: uuid::Uuid = id(3, 1);
        let data = format!(r#"{{"about":"{about}"}}"#);
        play::event_with(n, when, None, None, "toy.report", &data)
    };
    let mut log = store(89);
    let texts = vec![
        event(1, at(0, 1), Some(run(501)), Some(session(501)), "toy.step"),
        event(
            2,
            at(0, 2),
            Some(run(501)),
            Some(session(501)),
            "session.ended",
        ),
        report(3, at(0, 3)),
        // The group folds on the page of this one.
        event(4, at(2, 1), Some(run(502)), Some(session(502)), "toy.step"),
        report(5, at(2, 2)),
    ];
    log.append(texts).expect("the store in memory appends");
    let (mut rows, before) = (MemoryFolds::default(), day_hold().before_at(at(6, 0)));
    let done = refold_checked(&log.reader(), &mut rows, 1, before, day_hold());
    assert_eq!(done.written, 2, "written, brought back and written again");
}
