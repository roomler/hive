//! What an event that comes again leaves and what it costs, over the stand-ins of the fold: the
//! state is that of a rebuild from the start, for every form of a second text, and the reads are
//! those of its group.

use core::cell::Cell;
use core::fmt::Debug;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{AgentId, ProjectId, SessionId};
use hive_core::name::RunName;
use hive_core::time::Timestamp;
use proptest::prelude::*;

use super::*;
use crate::contract::{
    Counts, Difference, Earlier, MemoryStore, Page, Reads, Store, StoreId, Writer,
};
use crate::log::fold::durable::{self, Durable};
use crate::log::fold::play::{Seen, Steps, Tally, Toy, event, folding};
use crate::log::fold::tests::{at, mark, run, session};
use crate::log::fold::{
    FoldedAt, FoldedRead, FoldedWrite, Mark, MemoryFolds, Narrow, Order, Place, Row,
};
use crate::log::follow::counted::{Counted, Read};
use crate::log::follow::{Caught, Followers, Unequal};

/// Where the steps of an event that comes again are made.
const AGAIN: &str = "crates/hive-store/src/log/follow/again.rs";

/// Where the groups come back.
const FOLLOW: &str = "crates/hive-store/src/log/follow.rs";

/// A new store in memory that holds some texts.
fn store(texts: Vec<String>) -> MemoryStore {
    let clock = SimulatedClock::new(Timestamp::MIN);
    let mut store = MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(11)).expect("a seeded draw"),
    ));
    store.append(texts).expect("the store in memory appends");
    store
}

/// A page of a size.
fn page(size: usize) -> NonZeroUsize {
    NonZeroUsize::new(size).expect("a page holds an event")
}

/// A projection that a test follows.
trait Followed: Projection + Parted + PartialEq + Debug + Default + Send + 'static {}

impl<P: Projection + Parted + PartialEq + Debug + Default + Send + 'static> Followed for P {}

/// A projection that steps back from no group, so that an event that it cannot take in place is
/// left to the whole log.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Whole<P>(P);

impl<P: Projection> Projection for Whole<P> {
    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn version(&self) -> u32 {
        self.0.version()
    }

    fn reads(&self) -> Reads {
        self.0.reads()
    }

    fn apply(&mut self, event: &Stored) {
        self.0.apply(event);
    }

    fn replace(&mut self, event: &Stored) -> bool {
        self.0.replace(event)
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

impl<P: Parted> Parted for Whole<P> {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.0.ended(before)
    }

    fn forget(&mut self, group: &Group) {
        self.0.forget(group);
    }

    fn holds(&self, key: &Key) -> bool {
        self.0.holds(key)
    }

    fn standing(&self, key: &Key) -> Option<Group> {
        self.0.standing(key)
    }

    fn names(&self, event: &Stored) -> Vec<Key> {
        self.0.names(event)
    }
}

/// Adds a projection, with whether it may take a group again.
fn add<P: Followed>(followers: &mut Followers, mends: bool) {
    let added = if mends {
        followers.add_parted(P::default())
    } else {
        followers.add_parted(Whole(P::default()))
    };
    added.expect("one name");
}

/// The state of a projection that [`add`] added.
fn state<P: Followed>(followers: &Followers) -> Option<&P> {
    let whole = || followers.get::<Whole<P>>().map(|whole| &whole.0);
    followers.get::<P>().or_else(whole)
}

/// The stand-ins: the one that names the groups, one that takes each event in place, one that
/// counts what it is given, so that an event given twice or left behind shows, and one that counts
/// one kind. `mends` says of the first and of the two that count whether each may take a group
/// again.
fn stand_ins(mends: [bool; 2]) -> Followers {
    let mut followers = Followers::new();
    add::<Toy>(&mut followers, mends[0]);
    add::<Seen>(&mut followers, true);
    add::<Tally>(&mut followers, mends[1]);
    add::<Steps>(&mut followers, mends[1]);
    followers
}

/// The text of an event with the version of its kind raised, so that it takes the place of the
/// earlier text of its id.
fn raised(text: &str, version: u64) -> String {
    text.replace(r#""version":1"#, &format!(r#""version":{version}"#))
}

/// What an event of the log states: its number, its time, its run, its session and its kind.
type Said = (u64, Timestamp, Option<u64>, Option<u64>, &'static str);

/// The log of the tests. Run 1 with its session ended on day 0. Run 2 has two sessions, and the
/// second is that of run 3 as well, so that the two runs are one group. Run 5 stands apart.
fn log() -> Vec<Said> {
    vec![
        (1, at(0, 10), Some(1), Some(1), "toy.step"),
        (2, at(0, 10), None, Some(1), "toy.step"),
        (3, at(0, 11), Some(1), None, "toy.ended"),
        (4, at(1, 9), Some(2), Some(2), "toy.step"),
        (5, at(1, 10), Some(2), Some(3), "toy.step"),
        (6, at(1, 11), Some(3), Some(3), "toy.step"),
        (7, at(1, 12), None, Some(3), "toy.step"),
        (8, at(1, 13), Some(2), None, "toy.ended"),
        (9, at(1, 9), Some(5), Some(5), "toy.step"),
        (10, at(1, 10), Some(5), None, "toy.step"),
    ]
}

/// The text of an event of the log.
fn text((n, when, of, by, kind): Said) -> String {
    event(n, when, of.map(run), by.map(session), kind)
}

/// The texts of the log.
fn texts() -> Vec<String> {
    log().into_iter().map(text).collect()
}

/// The texts of the log, and some more.
fn texts_with(more: Vec<String>) -> Vec<String> {
    [texts(), more].concat()
}

/// Every form that another text of an event of the log can have: the same, with another time, of
/// another kind, of another run, of another session, of both, of a run alone, of a session alone
/// and of neither. None names a run or a session of the group that folds.
fn forms((n, when, of, by, kind): Said) -> Vec<String> {
    let other = if kind == "toy.step" {
        "toy.ended"
    } else {
        "toy.step"
    };
    [
        (n, when, of, by, kind),
        (n, at(0, 1), of, by, kind),
        (n, at(1, 20), of, by, kind),
        (n, when, of, by, other),
        (n, when, Some(5), by, kind),
        (n, when, of, Some(5), kind),
        (n, when, Some(5), Some(6), kind),
        (n, when, Some(3), None, kind),
        (n, when, None, Some(2), kind),
        (n, when, None, None, kind),
    ]
    .into_iter()
    .map(text)
    .collect()
}

/// Holds projections equal to a rebuild from the start of the log.
fn as_rebuilt(kept: &Followers, make: &dyn Fn() -> Followers, reader: &dyn Reader, note: &str) {
    let mut rebuilt = make();
    rebuilt.rebuild(reader).expect("the store in memory reads");
    let differs = kept.differs(&rebuilt);
    assert!(
        differs.is_empty(),
        "{note}: an event that comes again left what a rebuild does not give: look at {AGAIN}: {}",
        Unequal::Projections(differs)
    );
}

/// Every event of the log comes again in every form, as the second text and as the first one, with
/// a new event of its group and one of another after it in the same catch-up, and leaves what a
/// rebuild gives: where each projection may take a group again, where one or both may not, and in
/// pages of one event and of many.
#[test]
fn every_form_of_a_second_text_leaves_what_a_rebuild_gives() {
    let later = |n: u64, of: u64, by: u64| {
        let (of, by) = (Some(run(of)), Some(session(by)));
        event(n, at(1, 15), of, by, "toy.step")
    };
    for mends in [[true, true], [true, false], [false, true], [false, false]] {
        let make = || stand_ins(mends);
        for (index, stated) in log().into_iter().enumerate() {
            for (form, other) in forms(stated).into_iter().enumerate() {
                for (first, second) in
                    [(text(stated), other.clone()), (other.clone(), text(stated))]
                {
                    let mut before = texts();
                    before[index] = first;
                    let mut log = store(before);
                    let reader = log.reader();
                    for (version, size) in [(2, 1), (3, 512)] {
                        let mut kept = make().in_pages(page(size));
                        kept.catch_up(&reader).expect("the store in memory reads");
                        log.append(vec![
                            raised(&second, version),
                            later(20 + version, 2, 2),
                            later(30 + version, 5, 5),
                        ])
                        .expect("the store in memory appends");
                        let again = kept.catch_up(&reader).expect("the store in memory reads");
                        assert_eq!(again.as_ref(), kept.at());
                        let note = format!(
                            "event {}, form {form}, pages of {size}, {mends:?}",
                            stated.0
                        );
                        as_rebuilt(&kept, &make, &reader, &note);
                    }
                }
            }
        }
    }
}

/// The stand-ins caught up with a log of one group folded, and the rows of that group.
fn folded(make: &dyn Fn() -> Followers, reader: &dyn Reader) -> (Followers, MemoryFolds) {
    let (mut kept, mut rows) = (make(), MemoryFolds::default());
    kept.catch_up_folded(reader, &rows)
        .expect("the store in memory reads");
    let clock = SimulatedClock::new(at(1, 12));
    let folds = kept
        .fold(
            &clock,
            &mut folding(),
            &mark("build-1"),
            reader,
            &mut rows,
            |_, _| Ok(Vec::new()),
        )
        .expect("the fold writes");
    assert_eq!(folds.folded, [run(1)], "the group of run 1 folds alone");
    (kept, rows)
}

/// An event that comes again leaves the group folded that it does not name, in every form, also
/// where a projection takes the whole log for it: that projection forgets the folded group again.
/// What stands is what a rebuild gives once the folded group comes back.
#[test]
fn a_folded_group_that_the_event_does_not_name_stays_folded() {
    for mends in [[true, true], [true, false], [false, true], [false, false]] {
        let make = || stand_ins(mends);
        for stated in log().into_iter().skip(3) {
            for (form, other) in forms(stated).into_iter().enumerate() {
                let note = format!("event {}, form {form}, {mends:?}", stated.0);
                let mut log = store(texts());
                let reader = log.reader();
                let (mut kept, rows) = folded(&make, &reader);
                log.append(vec![raised(&other, 2)])
                    .expect("the store in memory appends");
                let Caught { back, .. } =
                    (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
                assert_eq!(back, [], "{note}: no group comes back");
                assert!(
                    !kept.holds(&Key::Run(run(1))) && !kept.holds(&Key::Session(session(1))),
                    "{note}: a projection holds the folded group again: look at Followers::settle in crates/hive-store/src/log/follow.rs"
                );
                let back = kept
                    .back(&reader, &rows, &[Key::Run(run(1))])
                    .expect("the store in memory reads");
                assert_eq!(back, [run(1)], "{note}: the group stands in its rows");
                as_rebuilt(&kept, &make, &reader, &note);
            }
        }
    }
}

/// An event of a folded group that comes again brings that group back, and nothing else is read
/// but the events of the group.
#[test]
fn an_event_of_a_folded_group_brings_back_its_own_group() {
    let make = || stand_ins([true, true]);
    for stated in log().into_iter().take(3) {
        for (form, other) in forms(stated).into_iter().enumerate() {
            let note = format!("event {}, form {form}", stated.0);
            let mut log = store(texts());
            let reader = log.reader();
            let (mut kept, rows) = folded(&make, &reader);
            log.append(vec![raised(&other, 2)])
                .expect("the store in memory appends");
            let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
            assert_eq!(caught.back, [run(1)], "{note}");
            as_rebuilt(&kept, &make, &reader, &note);
        }
    }
}

/// A log of the two groups of the tests and of `more` other events, each group of which is its own.
fn long(more: u64) -> MemoryStore {
    let mut all = texts();
    all.extend((0..more).map(|n| {
        let (of, by) = (Some(run(100 + n / 5)), Some(session(100 + n / 5)));
        event(1_000 + n, at(1, 8), of, by, "toy.step")
    }));
    store(all)
}

/// The reads for an event that comes again are those of its group, to the page and the event: the
/// same over a short log and over one a hundred times as long. The event is one that no
/// projection but one takes in place.
#[test]
fn the_reads_of_an_event_that_comes_again_do_not_grow_with_the_log() {
    let took = |more: u64| {
        let mut log = long(more);
        let reader = log.reader();
        let counted = Counted::new(&reader);
        let make = || stand_ins([true, true]);
        let mut kept = make();
        kept.catch_up(&counted).expect("the store in memory reads");
        counted.took();
        log.append(vec![raised(&texts()[3], 2)])
            .expect("the store in memory appends");
        kept.catch_up(&counted).expect("the store in memory reads");
        let took = counted.took();
        as_rebuilt(&kept, &make, &reader, "a long log");
        took
    };
    let (short, long) = (took(50), took(5_000));
    assert_eq!(
        short, long,
        "the reads grow with the log: look at groups_again in {AGAIN}"
    );
    // One page after the cursor with the event, and then the events of runs 2 and 3 and of
    // sessions 2 and 3, each scope in one page.
    let read = Read {
        passes: 0,
        pages: 5,
        events: 1 + 3 + 1 + 1 + 3,
        again: 1,
        by_id: 2,
    };
    assert_eq!(long, read);
}

/// An event of a kind that a projection does not read, in any text of its id, costs it two reads by
/// the id and nothing else. Where an earlier text was of a kind that it reads, it is given again.
#[test]
fn a_kind_that_no_text_of_the_event_had_costs_no_read_of_the_log() {
    fn make() -> Followers {
        let mut followers = Followers::new();
        add::<Steps>(&mut followers, false);
        followers
    }
    for (stated, passes) in [(texts()[7].clone(), 0), (texts()[3].clone(), 1)] {
        let mut log = store(texts());
        let reader = log.reader();
        let counted = Counted::new(&reader);
        let mut kept = make();
        kept.catch_up(&counted).expect("the store in memory reads");
        counted.took();
        let second = raised(&stated, 2).replace("toy.step", "toy.ended");
        log.append(vec![second])
            .expect("the store in memory appends");
        kept.catch_up(&counted).expect("the store in memory reads");
        let took = counted.took();
        assert_eq!((took.passes, took.by_id), (passes, 2), "{stated}");
        as_rebuilt(&kept, &make, &reader, &stated);
    }
}

/// Projections that take the whole log for an event that comes again share one pass over it, and
/// those that take the event in place or by its group are not reset for it.
#[test]
fn the_projections_that_take_the_whole_log_share_one_pass() {
    for (mends, note) in [
        ([false, false], "neither may take a group again"),
        ([true, true], "the event names no run and no session"),
    ] {
        let mut log = long(2_000);
        let reader = log.reader();
        let counted = Counted::new(&reader);
        let (mut kept, rows) = folded(&|| stand_ins(mends), &counted);
        counted.took();
        let of = if mends[0] { None } else { Some(run(2)) };
        log.append(vec![raised(&event(4, at(1, 9), of, None, "toy.step"), 2)])
            .expect("the store in memory appends");
        kept.catch_up_folded(&counted, &rows)
            .expect("the store in memory reads");
        let took = counted.took();
        assert_eq!(took.passes, 1, "{note}: look at whole_again in {AGAIN}");
        assert_eq!(took.events, 1 + 2_010, "{note}: each event is read once");
    }
}

/// The text of an event of a durable agent: its run and agent 1, or those of a number.
fn durable(n: u64, hour: i64, of: u64, by: Option<u64>, kind: &str) -> String {
    let (of, agent) = (run(of), durable::agent(of));
    durable::event(n, at(0, hour), of, agent, by.map(session), kind)
}

/// The stand-in for durable agents, which keeps a record of each run that folds, with one that
/// counts.
fn durables() -> Followers {
    let mut followers = Followers::new();
    add::<Durable>(&mut followers, true);
    add::<Tally>(&mut followers, true);
    followers
}

/// A projection that keeps a record of a group is not given that group again by its events alone,
/// since a part left the record what they do not give: it takes the whole log. Where a group that is
/// folded has a record too, every parted projection does, and every folded group comes back.
#[test]
fn a_group_with_a_record_is_given_again_by_the_whole_log() {
    let texts = vec![
        durable(1, 1, 1, Some(1), "durable.step"),
        durable(2, 2, 1, Some(1), "durable.ended"),
        durable(3, 3, 1, Some(2), "durable.step"),
        durable(4, 4, 1, None, "durable.step"),
        durable(5, 5, 2, None, "durable.step"),
    ];
    // The hour of the clock one day later, and the groups that have folded by then.
    let part: hive_core::id::RunId = (session(1).to_string())
        .parse()
        .expect("the id of a session reads as the id of a run");
    for (hour, folds, back) in [
        (5, vec![part], vec![]),
        (6, vec![part, run(2)], vec![part, run(2)]),
    ] {
        let mut log = store(texts.clone());
        let reader = log.reader();
        let (mut kept, mut rows) = (durables(), MemoryFolds::default());
        kept.catch_up_folded(&reader, &rows)
            .expect("the store in memory reads");
        let folded = kept
            .fold(
                &SimulatedClock::new(at(1, hour)),
                &mut folding(),
                &mark("build-1"),
                &reader,
                &mut rows,
                |_, _| Ok(Vec::new()),
            )
            .expect("the fold writes");
        assert_eq!(folded.folded, folds, "at hour {hour}");
        log.append(vec![raised(&durable(4, 6, 1, None, "durable.step"), 2)])
            .expect("the store in memory appends");
        let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
        let mut came = caught.back.clone();
        came.sort_unstable();
        let mut expected = back;
        expected.sort_unstable();
        assert_eq!(
            came, expected,
            "at hour {hour}: look at Followers::away in crates/hive-store/src/log/follow.rs"
        );
        rows.unfold(&caught.back).expect("the rows go");
        let left: Vec<Key> = (rows.folded().expect("the rows read").iter())
            .filter_map(|at| rows.group(at.group).expect("the rows read"))
            .flat_map(|group| group.keys())
            .collect();
        kept.back(&reader, &rows, &left)
            .expect("the store in memory reads");
        as_rebuilt(&kept, &durables, &reader, &format!("at hour {hour}"));
    }
}

/// The runs and the sessions that each event of a kind names, by its id: it forgets the events of a
/// group by either, and takes them again.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Envelopes(BTreeMap<Uuid, (Option<RunId>, Option<SessionId>)>);

impl Projection for Envelopes {
    fn name(&self) -> &'static str {
        "envelopes"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["durable.step"])
    }

    fn apply(&mut self, event: &Stored) {
        let of = (event.stated.run, event.stated.session);
        self.0.insert(event.event.id(), of);
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Envelopes {
    fn forget(&mut self, group: &Group) {
        self.0.retain(|_, (run, session)| {
            !(run.is_some_and(|run| group.runs.contains(&run))
                || session.is_some_and(|session| group.sessions.contains(&session)))
        });
    }

    fn holds(&self, key: &Key) -> bool {
        self.0.values().any(|(run, session)| match key {
            Key::Run(of) => *run == Some(*of),
            Key::Session(of) => *session == Some(*of),
            _ => false,
        })
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// Of a group with a record, an event of a run that names a session outside the group is of a part
/// that folded, unless a projection holds that session: then the group as it was given is not
/// whole, and the log is taken from the start. So a session that stands loses no event, whether no
/// projection names groups, or the session came in the same catch-up as an event of no group that
/// sent the projection which names them to the whole log.
#[test]
fn a_session_that_stands_beside_a_group_with_a_record_loses_no_event() {
    fn make() -> Followers {
        let mut followers = durables();
        add::<Envelopes>(&mut followers, true);
        followers
    }
    let first = vec![
        durable(1, 1, 1, Some(1), "durable.step"),
        durable(2, 2, 1, None, "durable.step"),
        event(3, at(0, 3), None, None, "place.known"),
    ];
    let again = raised(&durable(2, 2, 1, None, "durable.step"), 2);
    let late = durable(4, 4, 1, Some(2), "durable.step");
    let nowhere = raised(&event(3, at(0, 3), None, None, "place.known"), 2);
    for texts in [
        vec![again.clone()],
        vec![late.clone(), again.clone()],
        vec![nowhere, late, again],
    ] {
        let mut log = store(first.clone());
        let reader = log.reader();
        // Nothing folded, which the net says: without it each parted projection would be rebuilt.
        let (mut kept, rows) = (make(), MemoryFolds::default());
        kept.catch_up_folded(&reader, &rows)
            .expect("the store in memory reads");
        let note = format!("after {} texts", texts.len());
        log.append(texts).expect("the store in memory appends");
        kept.catch_up_folded(&reader, &rows)
            .expect("the store in memory reads");
        as_rebuilt(&kept, &make, &reader, &note);
    }
}

/// The sessions of which it took an event of a kind: every later event of one names session 1 too,
/// as the later event of a session names what its lineage says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Points(BTreeSet<SessionId>);

impl Projection for Points {
    fn name(&self) -> &'static str {
        "points"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["toy.points"])
    }

    fn apply(&mut self, event: &Stored) {
        self.0.extend(event.stated.session);
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Points {
    fn forget(&mut self, group: &Group) {
        self.0.retain(|session| !group.sessions.contains(session));
    }

    fn holds(&self, _: &Key) -> bool {
        false
    }

    fn names(&self, event: &Stored) -> Vec<Key> {
        let points = |of: &SessionId| self.0.contains(of);
        let named = event.stated.session.filter(points);
        named
            .map(|_| Key::Session(session(1)))
            .into_iter()
            .collect()
    }
}

/// A projection that is due the whole log at the end of a catch-up is still given what comes for the
/// first time in it, since it may be the one that says what an event names. So an event of no group
/// that comes again changes nothing of which groups come back.
#[test]
fn a_projection_that_is_due_the_whole_log_still_says_what_an_event_names() {
    fn make() -> Followers {
        let mut followers = stand_ins([false; 2]);
        add::<Points>(&mut followers, false);
        followers
    }
    let of_no_group = event(20, at(1, 13), None, None, "toy.points");
    let late = |n| event(n, at(1, 15), None, Some(session(3)), "toy.step");
    let first = event(21, at(1, 14), None, Some(session(3)), "toy.points");
    for (before, texts) in [
        (vec![], vec![first.clone(), late(22)]),
        (
            vec![of_no_group.clone()],
            vec![raised(&of_no_group, 2), first, late(22)],
        ),
    ] {
        let mut log = store(texts_with(before));
        let reader = log.reader();
        let (mut kept, rows) = folded(&make, &reader);
        let note = format!("{} new texts", texts.len());
        log.append(texts).expect("the store in memory appends");
        let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
        assert_eq!(
            caught.back,
            [run(1)],
            "{note}: look at Again::whole in {AGAIN}"
        );
        as_rebuilt(&kept, &make, &reader, &note);
    }
}

/// The runs of which it took an event. It keeps a record of each that folds with no session, which
/// it takes back before an event of the run alone.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Keeps(BTreeSet<RunId>);

impl Projection for Keeps {
    fn name(&self) -> &'static str {
        "keeps"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["durable.run"])
    }

    fn apply(&mut self, event: &Stored) {
        self.0.extend(event.stated.run);
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Keeps {
    fn forget(&mut self, group: &Group) {
        self.0.retain(|run| !group.runs.contains(run));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Run(run) if self.0.contains(run))
    }

    fn record(&self, group: &Group) -> Option<String> {
        let kept = group.sessions.is_empty() && !self.0.is_disjoint(&group.runs);
        kept.then(|| "kept".to_owned())
    }

    fn take_back(&mut self, group: &Group, _: &str) -> Result<(), StoreError> {
        if !self.0.is_disjoint(&group.runs) {
            return Err(StoreError::new(
                "an event of the run came before its record",
            ));
        }
        self.0.extend(&group.runs);
        Ok(())
    }
}

/// Folds the groups that the test names, and gives the rows.
fn fold_these(kept: &mut Followers, reader: &dyn Reader, groups: Vec<Group>) -> MemoryFolds {
    let mut rows = MemoryFolds::default();
    fold_under(kept, reader, &mut rows, "build-1", groups);
    rows
}

/// Folds the groups that the test names into rows under the mark of a build.
fn fold_under(
    kept: &mut Followers,
    reader: &dyn Reader,
    rows: &mut MemoryFolds,
    build: &str,
    groups: Vec<Group>,
) {
    let many = groups.len();
    let folds = kept
        .fold_given(
            &SimulatedClock::new(at(2, 0)),
            &mut folding(),
            (&mark(build), reader),
            rows,
            groups,
            |_, _| Ok(Vec::new()),
        )
        .expect("the fold writes");
    assert_eq!(folds.folded.len(), many, "{folds:?}");
}

/// A group of a run and some sessions.
fn group_of(of: RunId, sessions: &[u64]) -> Group {
    let mut group = Group::of(of);
    group.sessions = sessions.iter().map(|by| session(*by)).collect();
    group
}

/// How often it was given each event, with the run and the session of it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Times(BTreeMap<Uuid, (Option<RunId>, Option<SessionId>, usize)>);

impl Projection for Times {
    fn name(&self) -> &'static str {
        "times"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let (run, session) = (event.stated.run, event.stated.session);
        let held = (self.0.entry(event.event.id())).or_insert((run, session, 0));
        held.2 += 1;
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Times {
    fn forget(&mut self, group: &Group) {
        self.0.retain(|_, (run, session, _)| {
            !(run.is_some_and(|run| group.runs.contains(&run))
                || session.is_some_and(|session| group.sessions.contains(&session)))
        });
    }

    fn holds(&self, key: &Key) -> bool {
        self.0.values().any(|(run, session, _)| match key {
            Key::Run(of) => *run == Some(*of),
            Key::Session(of) => *session == Some(*of),
            _ => false,
        })
    }

    fn step_back(&mut self, group: &Group, again: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        self.0.retain(|id, _| !again.contains(id));
        true
    }
}

/// The events of a log, each with the numbers of the run and of the session that it names, of four.
fn placed(reader: &dyn Reader) -> Vec<(Stored, [Option<u64>; 2])> {
    let read = (reader.read(&Scope::All, None, page(512))).expect("the store in memory reads");
    let events = read.entries.iter().filter_map(Entry::event);
    let of = |event: &Stored| {
        let named = (event.stated.run, event.stated.session);
        [
            (1..=4).find(|n| named.0 == Some(run(*n))),
            (1..=4).find(|n| named.1 == Some(session(*n))),
        ]
    };
    events.map(|event| (event.clone(), of(event))).collect()
}

/// The groups that share an event with one, or with one of those, and that one: of the four that
/// hold a run and the session of its number.
fn set_of(first: u64, reader: &dyn Reader) -> BTreeSet<u64> {
    let events = placed(reader);
    let mut set = BTreeSet::from([first]);
    loop {
        let more: BTreeSet<u64> = (events.iter())
            .map(|(_, named)| named.iter().flatten().copied())
            .filter(|named| named.clone().any(|n| set.contains(&n)))
            .flatten()
            .chain(set.iter().copied())
            .collect();
        if more == set {
            return set;
        }
        set = more;
    }
}

/// Whether memory holds each event of the log that names no folded group, once and at its place,
/// and no other, and whether the groups that share an event are folded or stand together.
fn whole_beside(kept: &Followers, rows: &MemoryFolds, reader: &dyn Reader, note: &str) {
    let of_rows = rows.folded().expect("the rows read");
    let away: BTreeSet<RunId> = of_rows.iter().map(|at| at.group).collect();
    let mut held = state::<Times>(kept).expect("it is followed").0.clone();
    for (event, named) in placed(reader) {
        let folded: BTreeSet<bool> = (named.iter().flatten())
            .map(|n| away.contains(&run(*n)))
            .collect();
        assert!(
            folded.len() < 2,
            "{note}: of two groups that share an event one is folded: look at sharing in {FOLLOW}"
        );
        let expected =
            (!folded.contains(&true)).then_some((event.stated.run, event.stated.session, 1));
        assert_eq!(
            held.remove(&event.event.id()),
            expected,
            "{note}: what memory holds of an event of {named:?} with {away:?} folded: look at \
             bring_back_from in {FOLLOW}"
        );
    }
    assert!(held.is_empty(), "{note}: no event of the log: {held:?}");
}

/// Three groups that folded apart though an event of the second names the session of the first, and
/// one of the third the session of the second, come back together, whichever of them a new event
/// names: one of them alone would bring a single event of another, which would then stand by that
/// event and lose the rest. Each event is given once, and a group that shares none stays folded.
#[test]
fn the_groups_that_share_an_event_come_back_together() {
    let step = |n, of, by| event(n, at(0, 1), Some(run(of)), Some(session(by)), "toy.step");
    let texts = vec![
        step(1, 1, 1),
        step(2, 1, 1),
        step(3, 2, 2),
        step(4, 2, 1),
        step(5, 2, 2),
        step(6, 3, 3),
        step(7, 3, 2),
        step(8, 4, 4),
    ];
    fn make() -> Followers {
        let mut followers = Followers::new();
        add::<Times>(&mut followers, true);
        add::<Seen>(&mut followers, true);
        add::<Tally>(&mut followers, true);
        followers
    }
    for (of, by) in [
        (None, Some(1)),
        (None, Some(2)),
        (Some(2), None),
        (None, Some(3)),
        (Some(3), None),
    ] {
        let note = format!("an event of the run {of:?} and the session {by:?}");
        let mut log = store(texts.clone());
        let reader = log.reader();
        let mut kept = make().in_pages(page(2));
        kept.catch_up(&reader).expect("the store in memory reads");
        let groups = (1..=4).map(|n| group_of(run(n), &[n])).collect();
        let mut rows = fold_these(&mut kept, &reader, groups);
        // A second event in the same catch-up names each of the three.
        let more = (1..=3).map(|n| event(20 + n, at(3, 1), None, Some(session(n)), "toy.step"));
        let first = event(9, at(3, 0), of.map(run), by.map(session), "toy.step");
        log.append(core::iter::once(first).chain(more).collect())
            .expect("the store in memory appends");
        let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
        let back: BTreeSet<RunId> = caught.back.iter().copied().collect();
        assert_eq!(
            back,
            (1..=3).map(run).collect(),
            "{note}: look at sharing in {FOLLOW}"
        );
        rows.unfold(&caught.back).expect("the rows go");
        kept.back(&reader, &rows, &[Key::Session(session(4))])
            .expect("the store in memory reads");
        as_rebuilt(&kept, &make, &reader, &note);
    }
}

/// The group of a session whose events name the run of a group with a record comes back with that
/// group, record and all, and a part that folded from it stays folded. Each event of the two is
/// given once.
#[test]
fn a_group_whose_events_name_the_run_of_one_with_a_record_comes_back_with_it() {
    let mut log = store(vec![
        durable(1, 1, 1, None, "durable.run"),
        durable(2, 2, 1, Some(1), "durable.step"),
        durable(3, 3, 1, Some(2), "durable.run"),
        durable(4, 4, 2, Some(2), "durable.step"),
        durable(5, 5, 1, None, "durable.step"),
    ]);
    let reader = log.reader();
    let mut kept = Followers::new();
    add::<Keeps>(&mut kept, true);
    add::<Times>(&mut kept, true);
    kept.catch_up(&reader).expect("the store in memory reads");
    let part = group_of(RunId::derived(session(1)), &[1]);
    let groups = vec![part, group_of(run(2), &[2]), group_of(run(1), &[])];
    let rows = fold_these(&mut kept, &reader, groups);
    log.append(vec![durable(9, 60, 2, Some(2), "durable.step")])
        .expect("the store in memory appends");
    let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
    let back: BTreeSet<RunId> = caught.back.iter().copied().collect();
    assert_eq!(back, [run(1), run(2)].into(), "look at sharing in {FOLLOW}");
    let times = kept.get::<Times>().expect("it is followed");
    let given: Vec<usize> = times.0.values().map(|(.., times)| *times).collect();
    assert_eq!(given, [1; 5], "every event but the one of the part, once");
}

/// Where one projection takes the whole log, a record of a folded group is found under each mark
/// that these projections folded under, and on each page of the records: every folded group then
/// comes back, since what the parts left to the record is in no event of the group.
#[test]
fn a_record_is_found_under_each_mark_and_on_each_page() {
    fn make() -> Followers {
        let mut followers = Followers::new().in_pages(page(1));
        add::<Keeps>(&mut followers, true);
        followers
    }
    let texts = vec![
        durable(1, 1, 1, Some(1), "durable.run"),
        durable(2, 2, 2, None, "durable.run"),
        durable(3, 3, 3, None, "durable.run"),
        event(4, at(0, 4), None, None, "durable.run"),
    ];
    let of_all = raised(&texts[3], 2);
    for (first, second) in [("build-1", "build-2"), ("build-2", "build-1")] {
        let mut log = store(texts.clone());
        let reader = log.reader();
        let (mut kept, mut rows) = (make(), MemoryFolds::default());
        kept.catch_up(&reader).expect("the store in memory reads");
        // The group with a session has no record, and the other has one, under the other mark.
        let groups = [group_of(run(1), &[1]), group_of(run(2), &[])];
        for (build, group) in [first, second].into_iter().zip(groups) {
            fold_under(&mut kept, &reader, &mut rows, build, vec![group]);
        }
        log.append(vec![of_all.clone()])
            .expect("the store in memory appends");
        let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
        let back: BTreeSet<RunId> = caught.back.iter().copied().collect();
        let note = format!("a record under {second}: look at recorded in {FOLLOW}");
        assert_eq!(back, [run(1), run(2)].into(), "{note}");
    }
    // One of two groups with a record comes back for an event of its own, before the whole log is
    // read: the record of the other is on another page.
    for own in [2, 3] {
        let mut log = store(texts.clone());
        let reader = log.reader();
        let mut kept = make();
        kept.catch_up(&reader).expect("the store in memory reads");
        let groups = vec![group_of(run(2), &[]), group_of(run(3), &[])];
        let rows = fold_these(&mut kept, &reader, groups);
        let late = durable(9, 60, own, None, "durable.run");
        log.append(vec![late, of_all.clone()])
            .expect("the store in memory appends");
        let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
        let back: BTreeSet<RunId> = caught.back.iter().copied().collect();
        let note = format!("a late event of the run {own}: look at recorded in {FOLLOW}");
        assert_eq!(back, [run(2), run(3)].into(), "{note}");
    }
}

/// A projection that takes the whole log forgets a folded group again by the rows of the mark
/// under which it folded. The rows that an earlier build wrote of the same run hold a session that
/// stands now, and say nothing of what is forgotten.
#[test]
fn a_folded_group_is_forgotten_again_by_the_rows_of_its_own_mark() {
    let make = || stand_ins([false, false]);
    let step = |n, of| event(n, at(0, 1), Some(run(of)), Some(session(of)), "toy.step");
    let mut log = store(vec![step(1, 1), step(2, 2), step(3, 2)]);
    let reader = log.reader();
    let (mut earlier, mut kept, mut rows) = (make(), make(), MemoryFolds::default());
    for followers in [&mut earlier, &mut kept] {
        followers
            .catch_up(&reader)
            .expect("the store in memory reads");
    }
    let of_before = vec![group_of(run(1), &[1, 2])];
    fold_under(&mut earlier, &reader, &mut rows, "build-0", of_before);
    let of_now = vec![group_of(run(1), &[1])];
    fold_under(&mut kept, &reader, &mut rows, "build-1", of_now);
    log.append(vec![raised(&step(3, 2), 2)])
        .expect("the store in memory appends");
    let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
    assert_eq!(caught.back, [], "no group comes back");
    assert!(
        !kept.holds(&Key::Session(session(1))),
        "a projection holds the folded group again: look at Followers::away in {FOLLOW}"
    );
}

/// What a mutex of a test holds.
fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a test does before a read of a scope.
type Beside<'a> = dyn Fn(&Scope) + Sync + 'a;

/// A reader of a store that a writer changes between two reads, or that fails to give the earlier
/// places of an event.
struct Odd<'a> {
    reader: &'a (dyn Reader + Sync),
    beside: &'a Beside<'a>,
    fails: bool,
}

impl Reader for Odd<'_> {
    fn store(&self) -> StoreId {
        self.reader.store()
    }

    fn read(
        &self,
        scope: &Scope,
        after: Option<&Position>,
        limit: NonZeroUsize,
    ) -> Result<Page, ReadError> {
        (self.beside)(scope);
        self.reader.read(scope, after, limit)
    }

    fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
        self.reader.get(id)
    }

    fn earlier(&self, id: Uuid, before: u64) -> Result<Vec<Earlier>, StoreError> {
        if self.fails {
            return Err(StoreError::new("the earlier places are not read"));
        }
        self.reader.earlier(id, before)
    }

    fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
        self.reader.difference(id)
    }

    fn counts(&self) -> Result<Counts, StoreError> {
        self.reader.counts()
    }

    fn run_named(&self, project: ProjectId, name: &RunName) -> Result<Option<RunId>, StoreError> {
        self.reader.run_named(project, name)
    }
}

/// An event that a writer appends while a group is taken again, after the last page of the
/// catch-up, is left to the next catch-up, which gives it once.
#[test]
fn what_a_writer_appends_beside_a_catch_up_is_left_to_the_next() {
    let make = || stand_ins([true, true]);
    let log = Mutex::new(store(texts()));
    let reader = lock(&log).reader();
    let mut kept = make();
    kept.catch_up(&reader).expect("the store in memory reads");
    (lock(&log).append(vec![raised(&texts()[3], 2)])).expect("the store in memory appends");
    let later = Mutex::new(Some(event(
        50,
        at(1, 15),
        Some(run(2)),
        Some(session(2)),
        "toy.step",
    )));
    let beside = |scope: &Scope| {
        if *scope != Scope::All
            && let Some(text) = lock(&later).take()
        {
            (lock(&log).append(vec![text])).expect("the store in memory appends");
        }
    };
    let odd = Odd {
        reader: &reader,
        beside: &beside,
        fails: false,
    };
    kept.catch_up(&odd).expect("the store in memory reads");
    assert!(lock(&later).is_none(), "the event came beside the catch-up");
    kept.catch_up(&reader).expect("the store in memory reads");
    as_rebuilt(
        &kept,
        &make,
        &reader,
        "an event that a writer appended beside",
    );
}

/// The same of a group with a record, whose sessions are asked by the ids of its events: an event
/// that a writer appends beside it, of a session that stands, does not show the group as one that
/// is not whole.
#[test]
fn the_ids_of_a_group_are_asked_up_to_the_position_of_the_catch_up() {
    fn make() -> Followers {
        let mut followers = Followers::new();
        add::<Runs>(&mut followers, true);
        followers
    }
    let step = |n, of, by| event(n, at(0, 1), Some(run(of)), Some(session(by)), "toy.step");
    let log = Mutex::new(store(vec![step(1, 1, 1), step(2, 1, 1), step(3, 3, 3)]));
    let reader = lock(&log).reader();
    let mut kept = make();
    kept.catch_up(&reader).expect("the store in memory reads");
    (lock(&log).append(vec![raised(&step(2, 1, 1), 2)])).expect("the store appends");
    let later = Mutex::new(Some(step(4, 1, 3)));
    let passes = AtomicUsize::new(0);
    let beside = |scope: &Scope| {
        if *scope == Scope::All {
            passes.fetch_add(1, Ordering::Relaxed);
        } else if let Some(text) = lock(&later).take() {
            (lock(&log).append(vec![text])).expect("the store in memory appends");
        }
    };
    let odd = Odd {
        reader: &reader,
        beside: &beside,
        fails: false,
    };
    kept.catch_up(&odd).expect("the store in memory reads");
    assert_eq!(
        passes.into_inner(),
        1,
        "the page of the event, and no pass over the log: look at groups_again in {AGAIN}"
    );
    kept.catch_up(&reader).expect("the store in memory reads");
    as_rebuilt(
        &kept,
        &make,
        &reader,
        "an event that a writer appended beside",
    );
}

/// An event whose earlier places the store fails to give takes the whole log: which group held it
/// before is not known.
#[test]
fn an_event_whose_earlier_places_the_store_does_not_give_takes_the_whole_log() {
    let make = || stand_ins([true, true]);
    let mut log = store(texts());
    let reader = log.reader();
    let mut kept = make();
    kept.catch_up(&reader).expect("the store in memory reads");
    let moved = event(4, at(0, 1), Some(run(5)), Some(session(5)), "toy.step");
    log.append(vec![raised(&moved, 2)])
        .expect("the store in memory appends");
    let odd = Odd {
        reader: &reader,
        beside: &|_| {},
        fails: true,
    };
    kept.catch_up(&odd).expect("the store in memory reads");
    as_rebuilt(&kept, &make, &reader, "the earlier places are not known");
}

/// How many events it took of each run. It keeps a record of the group of run 1, and steps back
/// from the runs of a group.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Runs(BTreeMap<RunId, (u64, BTreeSet<SessionId>)>);

impl Projection for Runs {
    fn name(&self) -> &'static str {
        "runs"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        if let Some(run) = event.stated.run {
            let held = self.0.entry(run).or_default();
            held.0 += 1;
            held.1.extend(event.stated.session);
        }
    }

    fn reset(&mut self) {
        self.0.clear();
    }
}

impl Parted for Runs {
    fn forget(&mut self, group: &Group) {
        self.0.retain(|run, _| !group.runs.contains(run));
    }

    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Run(run) => self.0.contains_key(run),
            Key::Session(session) => self.0.values().any(|(_, held)| held.contains(session)),
            _ => false,
        }
    }

    fn record(&self, group: &Group) -> Option<String> {
        let first = group.runs.contains(&run(1)) || group.sessions.contains(&session(1));
        first.then(|| "kept".to_owned())
    }

    fn standing(&self, key: &Key) -> Option<Group> {
        let first = matches!(key, Key::Run(of) if *of == run(1))
            || matches!(key, Key::Session(of) if *of == session(1));
        first.then(|| group_of(run(1), &[1]))
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// An event of a session of a group with a record that names a run outside the group, which a
/// projection holds, shows that the group is not whole: that run would be given the event twice.
#[test]
fn a_run_beside_a_group_with_a_record_leaves_it_to_the_whole_log() {
    fn make() -> Followers {
        let mut followers = Followers::new();
        add::<Runs>(&mut followers, true);
        followers
    }
    let step = |n, of, by| event(n, at(0, 1), Some(run(of)), Some(session(by)), "toy.step");
    let mut log = store(vec![step(1, 1, 1), step(2, 3, 1), step(3, 3, 3)]);
    let reader = log.reader();
    let mut kept = make();
    kept.catch_up(&reader).expect("the store in memory reads");
    log.append(vec![raised(&step(1, 1, 1), 2)])
        .expect("the store in memory appends");
    kept.catch_up(&reader).expect("the store in memory reads");
    as_rebuilt(&kept, &make, &reader, "a run beside a group with a record");
}

/// A group with a record is given its own events again, and those of a part that folded from it are
/// left out: the part stays folded, and the log is not read for it.
#[test]
fn the_events_of_a_folded_part_are_no_events_of_its_group() {
    let mut log = store(vec![
        durable(1, 1, 1, None, "durable.run"),
        durable(2, 2, 1, Some(1), "durable.step"),
        durable(3, 3, 1, None, "durable.step"),
    ]);
    let reader = log.reader();
    let counted = Counted::new(&reader);
    let mut kept = Followers::new();
    add::<Keeps>(&mut kept, true);
    add::<Envelopes>(&mut kept, true);
    kept.catch_up(&counted).expect("the store in memory reads");
    let part = group_of(RunId::derived(session(1)), &[1]);
    let rows = fold_these(&mut kept, &reader, vec![part]);
    counted.took();
    log.append(vec![raised(&durable(3, 4, 1, None, "durable.step"), 2)])
        .expect("the store in memory appends");
    let caught = (kept.catch_up_folded(&counted, &rows)).expect("the store in memory reads");
    assert_eq!(caught.back, []);
    let envelopes = kept.get::<Envelopes>().expect("it is followed");
    let held: Vec<_> = envelopes.0.values().copied().collect();
    assert_eq!(held, [(Some(run(1)), None)], "the event of the run alone");
    let took = counted.took();
    assert_eq!(took.passes, 0, "{took:?}: look at groups_again in {AGAIN}");
}

/// The newest event, whatever it names, and not the one before it: it can step back from a group only
/// where that event did not come again.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Newest(Option<(Timestamp, Uuid)>);

impl Projection for Newest {
    fn name(&self) -> &'static str {
        "newest"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["toy.step"])
    }

    fn apply(&mut self, event: &Stored) {
        self.0 = self.0.max(event.stated.at.zip(Some(event.event.id())));
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Newest {
    fn forget(&mut self, _: &Group) {}

    fn holds(&self, _: &Key) -> bool {
        false
    }

    fn step_back(&mut self, _: &Group, again: &BTreeSet<Uuid>) -> bool {
        self.0.is_none_or(|(_, newest)| !again.contains(&newest))
    }
}

/// A projection that steps back is told which events came again, so one that keeps of the world what
/// an event of the group said can take it back, or say that it cannot.
#[test]
fn a_projection_that_steps_back_is_told_which_events_came_again() {
    fn make() -> Followers {
        let mut followers = Followers::new();
        add::<Toy>(&mut followers, true);
        add::<Newest>(&mut followers, true);
        followers
    }
    let earlier = |n, of: Option<u64>| {
        raised(
            &event(n, at(1, 1), of.map(run), Some(session(3)), "toy.step"),
            2,
        )
    };
    // The event 7 is the newest of the kind, and the event 5 is not.
    for (text, passes) in [(earlier(5, Some(2)), 0), (earlier(7, None), 1)] {
        let mut log = store(texts());
        let reader = log.reader();
        let counted = Counted::new(&reader);
        let (mut kept, rows) = (make(), MemoryFolds::default());
        kept.catch_up_folded(&reader, &rows)
            .expect("the store in memory reads");
        log.append(vec![text]).expect("the store in memory appends");
        kept.catch_up_folded(&counted, &rows)
            .expect("the store in memory reads");
        as_rebuilt(&kept, &make, &reader, "what is newest");
        assert_eq!(counted.took().passes, passes);
    }
}

/// The events that name no session, which it forgets at the end of every fold.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Loose(BTreeSet<Uuid>);

impl Projection for Loose {
    fn name(&self) -> &'static str {
        "loose"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        if event.stated.session.is_none() {
            self.0.insert(event.event.id());
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Loose {
    fn forget(&mut self, _: &Group) {}

    fn holds(&self, _: &Key) -> bool {
        false
    }

    fn folded(&mut self) {
        self.0.clear();
    }
}

/// A projection that took the whole log beside folded groups hears the end of a fold, as after every
/// fold and as a rebuild that folds gives it, so that it forgets what it holds of no group.
#[test]
fn a_projection_that_took_the_whole_log_hears_the_end_of_a_fold() {
    fn make() -> Followers {
        let mut followers = stand_ins([true; 2]);
        add::<Loose>(&mut followers, true);
        followers
    }
    let mut log = store(texts());
    let reader = log.reader();
    let (mut kept, rows) = folded(&make, &reader);
    assert_eq!(kept.get::<Loose>(), Some(&Loose::default()));
    log.append(vec![raised(
        &event(8, at(1, 13), None, None, "toy.ended"),
        2,
    )])
    .expect("the store in memory appends");
    kept.catch_up_folded(&reader, &rows)
        .expect("the store in memory reads");
    assert_eq!(
        kept.get::<Loose>(),
        Some(&Loose::default()),
        "look at Followers::settle in crates/hive-store/src/log/follow.rs"
    );
}

/// The run of each event of a step. The runs that it holds are one group.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Linked(BTreeMap<Uuid, RunId>);

impl Projection for Linked {
    fn name(&self) -> &'static str {
        "linked"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["toy.step"])
    }

    fn apply(&mut self, event: &Stored) {
        self.0
            .extend(event.stated.run.map(|run| (event.event.id(), run)));
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Linked {
    fn forget(&mut self, group: &Group) {
        self.0.retain(|_, run| !group.runs.contains(run));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Run(run) if self.0.values().any(|held| held == run))
    }

    fn standing(&self, key: &Key) -> Option<Group> {
        let Key::Run(run) = key else {
            return None;
        };
        self.holds(key).then(|| {
            let mut group = Group::of(*run);
            group.runs.extend(self.0.values());
            group
        })
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// A group that stands in memory while its rows stayed is not forgotten by a projection that took the
/// whole log: where the projection was left alone until then, for an event of no group, and where it
/// stepped back from the group with the one of the event, for an event of a run linked to it.
#[test]
fn a_group_that_stands_over_its_rows_is_not_forgotten_again() {
    fn linked() -> Followers {
        let mut followers = Followers::new();
        add::<Linked>(&mut followers, true);
        followers
    }
    let step = |n, of: Option<u64>, by, kind| event(n, at(0, 1), of.map(run), by, kind);
    let of_run_1 = step(1, Some(1), None, "toy.step");
    let of_no_group = step(4, None, None, "toy.step");
    let texts = vec![
        of_run_1.clone(),
        // The session, which no projection holds, shows that the group of run 2 is not whole.
        step(2, Some(2), Some(session(1)), "toy.note"),
        step(3, Some(2), None, "toy.step"),
        of_no_group.clone(),
    ];
    for again in [of_no_group, of_run_1] {
        let mut log = store(texts.clone());
        let reader = log.reader();
        let mut kept = linked();
        kept.catch_up(&reader).expect("the store in memory reads");
        let rows = fold_these(&mut kept, &reader, vec![group_of(run(2), &[1])]);
        kept.back(&reader, &rows, &[Key::Run(run(2))])
            .expect("the store in memory reads");
        log.append(vec![raised(&again, 2)])
            .expect("the store in memory appends");
        let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
        assert_eq!(caught.back, []);
        as_rebuilt(&kept, &linked, &reader, &again);
    }
}

/// How many events name each agent.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Lives(BTreeMap<AgentId, u64>);

impl Projection for Lives {
    fn name(&self) -> &'static str {
        "lives"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(&["toy.step"])
    }

    fn apply(&mut self, event: &Stored) {
        if let Some(agent) = event.stated.agent {
            *self.0.entry(agent).or_default() += 1;
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Lives {
    fn forget(&mut self, group: &Group) {
        self.0.retain(|agent, _| !group.agents.contains(agent));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Agent(agent) if self.0.contains_key(agent))
    }
}

/// The one event of a folded group comes again and names its agent alone, no run and no session: the
/// group came back for it and is empty now, and what the event says of the agent is not forgotten
/// with the group.
#[test]
fn a_group_that_came_back_is_not_forgotten_again() {
    fn make() -> Followers {
        let mut followers = Followers::new();
        add::<Lives>(&mut followers, true);
        add::<Seen>(&mut followers, true);
        followers
    }
    let by = durable::agent(1);
    let first = durable::event(1, at(0, 1), run(1), by, Some(session(1)), "toy.step");
    let mut log = store(vec![first]);
    let reader = log.reader();
    let mut kept = make();
    kept.catch_up(&reader).expect("the store in memory reads");
    let mut group = group_of(run(1), &[1]);
    group.agents.insert(by);
    let rows = fold_these(&mut kept, &reader, vec![group]);
    let alone = event(1, at(0, 1), None, None, "toy.step");
    let alone = alone.replace(r#","kind""#, &format!(r#","agent":"{by}","kind""#));
    log.append(vec![raised(&alone, 2)])
        .expect("the store in memory appends");
    let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store in memory reads");
    assert_eq!(caught.back, [run(1)]);
    as_rebuilt(&kept, &make, &reader, "an event of an agent alone");
}

/// A projection that names a group for each event: the run and the session of the event.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Gives(Vec<Group>);

impl Projection for Gives {
    fn name(&self) -> &'static str {
        "gives"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let of = event.stated.run.zip(event.stated.session);
        self.0.extend(of.map(|(run, session)| {
            let mut group = Group::of(run);
            group.sessions.insert(session);
            group
        }));
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Gives {
    fn forget(&mut self, _: &Group) {}

    fn holds(&self, _: &Key) -> bool {
        false
    }

    fn standing(&self, key: &Key) -> Option<Group> {
        self.0
            .iter()
            .find(|group| group.keys().contains(key))
            .cloned()
    }
}

/// The groups of the places of what came again are one where they share a run or a session, so that a
/// projection steps back from it once and whole.
#[test]
fn the_groups_that_share_a_session_are_one() {
    let mut gives = Gives(vec![group_of(run(1), &[1]), group_of(run(2), &[1])]);
    let mut lent: [&mut dyn Mended; 1] = [&mut gives];
    let places = [1, 2, 3].map(|of| Key::Run(run(of)));
    let groups = standing(&Lent(&mut lent), &BTreeSet::from(places));
    let of: Vec<_> = (groups.iter())
        .map(|group| (group.runs.clone(), group.sessions.clone()))
        .collect();
    assert_eq!(
        of,
        [
            (
                BTreeSet::from([run(1), run(2)]),
                BTreeSet::from([session(1)])
            ),
            (BTreeSet::from([run(3)]), BTreeSet::new()),
        ],
        "look at standing in {AGAIN}"
    );
}

/// The folded rows of a test, with how often they were asked.
struct Asked<'a> {
    rows: &'a MemoryFolds,
    times: Cell<usize>,
}

impl Asked<'_> {
    fn rows(&self) -> &MemoryFolds {
        self.times.set(self.times.get() + 1);
        self.rows
    }
}

impl FoldedRead for Asked<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        (self.rows()).page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.rows().row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.rows().found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.rows().group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.rows().group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.rows().folded()
    }
}

/// A projection that takes the whole log forgets again what is folded, and asks the rows once for
/// each folded group and not once more for each projection.
#[test]
fn the_rows_are_asked_once_for_each_folded_group() {
    let mut asked = Vec::new();
    for groups in [10, 40] {
        let texts = (1..=groups)
            .flat_map(|n| {
                let step = |k, kind| event(k, at(0, 1), Some(run(n)), Some(session(n)), kind);
                [step(2 * n, "toy.step"), step(2 * n + 1, "toy.ended")]
            })
            .chain([event(1, at(3, 0), None, None, "toy.step")])
            .collect();
        let mut log = store(texts);
        let reader = log.reader();
        let (mut kept, mut rows) = (stand_ins([false; 2]), MemoryFolds::default());
        kept.catch_up_folded(&reader, &rows)
            .expect("the store in memory reads");
        let folds = kept
            .fold(
                &SimulatedClock::new(at(2, 12)),
                &mut folding(),
                &mark("build-1"),
                &reader,
                &mut rows,
                |_, _| Ok(Vec::new()),
            )
            .expect("the fold writes");
        assert_eq!(folds.folded.len(), usize::try_from(groups).expect("few"));
        log.append(vec![raised(&event(1, at(3, 0), None, None, "toy.step"), 2)])
            .expect("the store in memory appends");
        let counting = Asked {
            rows: &rows,
            times: Cell::new(0),
        };
        let caught = (kept.catch_up_folded(&reader, &counting)).expect("the store reads");
        assert_eq!(caught.back, [], "every group stays folded");
        asked.push(counting.times.get());
    }
    assert_eq!(
        asked[1] - asked[0],
        30,
        "{asked:?}: look at Followers::away in crates/hive-store/src/log/follow.rs"
    );
}

/// A caller of [`catch_up_mended`] that made its projections forget a group as it folded, and is
/// given an event of that group again, gets every group of the log back and hears so. An event of a
/// group that stands leaves the other forgotten.
#[test]
fn an_event_of_a_group_that_the_caller_forgot_gives_back_every_group() {
    let mut log = store(texts());
    let reader = log.reader();
    let (mut toy, mut tally) = (Toy::default(), Tally::default());
    let first = {
        let mut set: [&mut dyn Mended; 2] = [&mut toy, &mut tally];
        catch_up_mended(&mut set, &reader, None, page(8)).expect("the store in memory reads")
    };
    let group = (toy.standing(&Key::Run(run(1)))).expect("the group of run 1 stands");
    Parted::forget(&mut toy, &group);
    Parted::forget(&mut tally, &group);
    let forgotten = |toy: &Toy, tally: &Tally| {
        !(toy.holds(&Key::Run(run(1))) || tally.holds(&Key::Run(run(1))))
    };
    assert!(forgotten(&toy, &tally));
    let mut follow = |text: String, after: Option<&Position>| {
        log.append(vec![text]).expect("the store in memory appends");
        let mut set: [&mut dyn Mended; 2] = [&mut toy, &mut tally];
        let reached = catch_up_mended(&mut set, &reader, after, page(8)).expect("the store reads");
        (reached, forgotten(&toy, &tally))
    };
    let of_1 = |text: &&String| text.contains(&run(1).to_string());
    let of_2 = |text: &&String| text.contains(&run(2).to_string());
    let other = (texts().iter())
        .find(of_2)
        .map(|text| raised(text, 2))
        .expect("an event of another group");
    let (second, still) = follow(other, first.at.as_ref());
    assert!(!second.rebuilt && still, "{second:?}");
    let own = (texts().iter())
        .find(of_1)
        .map(|text| raised(text, 2))
        .expect("an event of run 1");
    let (third, still) = follow(own, second.at.as_ref());
    assert!(
        third.rebuilt && !still,
        "{third:?}: look at held in {AGAIN}"
    );
    let mut rebuilt = stand_ins([true; 2]);
    rebuilt.rebuild(&reader).expect("the store in memory reads");
    assert_eq!(Some(&toy), state::<Toy>(&rebuilt));
    assert_eq!(Some(&tally), state::<Tally>(&rebuilt));
}

/// A caller that made its projections forget a session of a run that stands, as a part folds, gets
/// every group back where an event of that session comes again in another: the place of an event is
/// its session, and the run that it names stands without it.
#[test]
fn an_event_of_a_part_that_the_caller_forgot_gives_back_every_group() {
    let mut log = store(vec![
        durable(1, 1, 1, Some(1), "durable.step"),
        durable(2, 2, 1, Some(2), "durable.step"),
        durable(3, 3, 1, Some(1), "durable.step"),
    ]);
    let reader = log.reader();
    let mut times = Times::default();
    let follow = |times: &mut Times, after: Option<&Position>| {
        let mut set: [&mut dyn Mended; 1] = [times];
        catch_up_mended(&mut set, &reader, after, page(8)).expect("the store in memory reads")
    };
    let first = follow(&mut times, None);
    times.forget(&group_of(RunId::derived(session(1)), &[1]));
    assert!(times.holds(&Key::Run(run(1))) && !times.holds(&Key::Session(session(1))));
    log.append(vec![raised(&durable(1, 1, 1, Some(2), "durable.step"), 2)])
        .expect("the store in memory appends");
    let reached = follow(&mut times, first.at.as_ref());
    assert!(reached.rebuilt, "{reached:?}: look at held in {AGAIN}");
    let given: Vec<usize> = times.0.values().map(|(.., times)| *times).collect();
    assert_eq!(given, [1; 3], "every event of the log, once");
}

/// The reads of a group end where an event shows that it is not whole.
#[test]
fn a_group_that_is_not_whole_is_read_no_further() {
    let many = |n| event(n, at(0, 1), Some(run(1)), Some(session(1)), "toy.step");
    let joins = event(2, at(0, 1), Some(run(2)), Some(session(1)), "toy.step");
    let texts = [vec![many(1), joins], (3..200).map(many).collect()].concat();
    let mut log = store(texts);
    let reader = log.reader();
    let counted = Counted::new(&reader);
    let mut kept = Followers::new().in_pages(page(5));
    add::<Tally>(&mut kept, true);
    kept.catch_up(&counted).expect("the store in memory reads");
    counted.took();
    log.append(vec![raised(
        &event(2, at(0, 1), Some(run(2)), None, "toy.step"),
        2,
    )])
    .expect("the store in memory appends");
    kept.catch_up(&counted).expect("the store in memory reads");
    let took = counted.took();
    assert_eq!(took.passes, 1, "{took:?}");
    assert!(
        took.events < 199 + 20,
        "the group is read to its end: {took:?}: look at groups_again in {AGAIN}"
    );
}

/// A projection that names groups and gives one that is not whole is found out by the events: they
/// name a run outside the group, and what follows takes the whole log and is right.
#[test]
fn a_group_that_is_not_whole_is_left_to_the_whole_log() {
    /// The count alone names no group, so the run of the event stands for its group.
    fn make() -> Followers {
        let mut followers = Followers::new();
        add::<Tally>(&mut followers, true);
        followers
    }
    let mut log = store(texts());
    let reader = log.reader();
    let counted = Counted::new(&reader);
    let mut kept = make();
    kept.catch_up(&counted).expect("the store in memory reads");
    counted.took();
    log.append(vec![raised(&texts()[4], 2)])
        .expect("the store in memory appends");
    kept.catch_up(&counted).expect("the store in memory reads");
    assert_eq!(counted.took().passes, 1, "the whole log is read");
    as_rebuilt(&kept, &make, &reader, "session 3 is of run 3 as well");
}

/// The projections that a caller holds follow the log by the same steps: in place, by the group,
/// and from the start where they have no position, the store does not know it, or an event names
/// no run and no session.
#[test]
fn projections_that_a_caller_holds_take_the_same_steps() {
    let mut log = long(500);
    let reader = log.reader();
    let counted = Counted::new(&reader);
    let (mut toy, mut tally) = (Toy::default(), Tally::default());
    let mut follow = |after: Option<&Position>| {
        let mut set: [&mut dyn Mended; 2] = [&mut toy, &mut tally];
        let reached = catch_up_mended(&mut set, &counted, after, page(64))
            .expect("the store in memory reads");
        let (mut other, mut count) = (Toy::default(), Tally::default());
        let mut set: [&mut dyn Mended; 2] = [&mut other, &mut count];
        catch_up_mended(&mut set, &reader, None, page(512)).expect("the store in memory reads");
        assert_eq!((&toy, &tally), (&other, &count), "after {after:?}");
        (reached, counted.took())
    };
    let (first, took) = follow(None);
    assert!(first.rebuilt && took.passes == 1, "{first:?} {took:?}");
    let mut append = |texts: Vec<String>| log.append(texts).expect("the store appends");

    append(vec![raised(&texts()[3], 2), raised(&texts()[8], 2)]);
    let (second, took) = follow(first.at.as_ref());
    assert!(!second.rebuilt && took.passes == 0, "{second:?} {took:?}");
    assert_ne!(second.at, first.at, "{second:?}");

    append(vec![raised(&event(4, at(1, 9), None, None, "toy.step"), 3)]);
    let (third, took) = follow(second.at.as_ref());
    assert!(third.rebuilt && took.passes == 1, "{third:?} {took:?}");
    assert_ne!(third.at, second.at, "{third:?}");

    let stale = (third.at).map(|at| Position::new(at.store(), at.change(), !at.check()));
    let (fourth, took) = follow(stale.as_ref());
    assert!(fourth.rebuilt && took.passes == 1, "{fourth:?} {took:?}");
    assert_eq!(fourth.at, third.at);
}

/// A text of a drawn log: its id, its version, its hour, and the run, the session and the kind that
/// it states.
type Drawn = (u64, u64, i64, Option<u64>, Option<u64>, bool);

/// The texts of a few ids, each of which comes with other versions, times and places, in the order
/// in which they are drawn.
fn drawn() -> impl Strategy<Value = Vec<Drawn>> {
    let text = (
        1..9_u64,
        1..5_u64,
        0..20_i64,
        proptest::option::weighted(0.8, 1..4_u64),
        proptest::option::weighted(0.8, 1..5_u64),
        proptest::bool::weighted(0.2),
    );
    proptest::collection::vec(text, 1..40)
}

/// [`Durable`], which also gives the group in memory of a run, with the sessions that it holds of it,
/// and keeps a record of a run that a part left.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Named {
    inner: Durable,
    of: BTreeMap<RunId, BTreeSet<SessionId>>,
    left: BTreeSet<RunId>,
}

impl Projection for Named {
    fn name(&self) -> &'static str {
        "named"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        if let Some((run, session)) = event.stated.run.zip(event.stated.session) {
            self.of.entry(run).or_default().insert(session);
        }
        self.inner.apply(event);
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Named {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.inner.ended(before)
    }

    fn forget(&mut self, group: &Group) {
        for (run, sessions) in &mut self.of {
            if !sessions.is_disjoint(&group.sessions) {
                self.left.insert(*run);
                sessions.retain(|session| !group.sessions.contains(session));
            }
        }
        self.of.retain(|run, _| !group.runs.contains(run));
        self.inner.forget(group);
    }

    fn holds(&self, key: &Key) -> bool {
        self.inner.holds(key)
    }

    fn record(&self, group: &Group) -> Option<String> {
        (!self.left.is_disjoint(&group.runs)).then(|| "left".to_owned())
    }

    fn standing(&self, key: &Key) -> Option<Group> {
        let Key::Run(run) = key else {
            return None;
        };
        self.inner.holds(key).then(|| {
            let mut group = Group::of(*run);
            group.sessions = self.of.get(run).cloned().unwrap_or_default();
            group
        })
    }
}

/// A text of a drawn log of durable agents: its id, its version, its hour, the run and the session
/// that it states, and its kind.
type DrawnDurable = (u64, u64, i64, u64, Option<u64>, u8);

proptest! {
    /// Over drawn texts of durable agents, in drawn batches with folds between them, a projection
    /// that keeps what the events of one kind name is what a rebuild gives once every folded group
    /// is back, beside one that keeps records of what folded and gives no group, or one that gives
    /// the group in memory of a run as well.
    #[test]
    fn projections_beside_records_are_what_a_rebuild_gives(
        drawn in proptest::collection::vec(
            (1..10_u64, 1..5_u64, 0..60_i64, 1..4_u64, proptest::option::weighted(0.7, 0..2_u64), 0..8_u8),
            1..40,
        ),
        batches in proptest::collection::vec((1..5_usize, proptest::option::weighted(0.4, 30..90_i64)), 1..6),
        size in 1..5_usize,
        gives in any::<bool>(),
    ) {
        let make = || {
            let mut followers = if gives { Followers::new() } else { durables() };
            if gives {
                add::<Named>(&mut followers, true);
            }
            add::<Envelopes>(&mut followers, true);
            followers
        };
        let text = |(n, version, hour, of, by, kind): DrawnDurable| {
            // A session is of one run, and so is an agent.
            let by = by.map(|by| session(3 * by + of));
            let when = at(hour / 24, hour % 24);
            let text = match kind {
                0 => event(n, when, None, None, "place.known"),
                1 | 2 => durable::event(n, when, run(of), durable::agent(of), by, "durable.ended"),
                3 | 4 => durable::event(n, when, run(of), durable::agent(of), by, "durable.run"),
                _ => durable::event(n, when, run(of), durable::agent(of), by, "durable.step"),
            };
            raised(&text, version)
        };
        let mut log = store(Vec::new());
        let reader = log.reader();
        let (mut kept, mut rows) = (make().in_pages(page(size)), MemoryFolds::default());
        let mut texts = drawn.into_iter().map(text);
        for (batch, folds) in batches.into_iter().cycle() {
            let batch: Vec<String> = texts.by_ref().take(batch).collect();
            if batch.is_empty() {
                break;
            }
            log.append(batch).expect("the store in memory appends");
            let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store reads");
            rows.unfold(&caught.back).expect("the rows go");
            if let Some(hour) = folds {
                let clock = SimulatedClock::new(at(1 + hour / 24, hour % 24));
                let mark = mark("build-1");
                kept.fold(&clock, &mut folding(), &mark, &reader, &mut rows, |_, _| Ok(Vec::new()))
                    .expect("the fold writes");
            }
        }
        let left: Vec<Key> = (rows.folded().expect("the rows read").iter())
            .filter_map(|at| rows.group(at.group).expect("the rows read"))
            .flat_map(|group| group.keys())
            .collect();
        kept.back(&reader, &rows, &left).expect("the store in memory reads");
        if gives {
            let mut rebuilt = make();
            rebuilt.rebuild(&reader).expect("the store in memory reads");
            prop_assert_eq!(kept.get::<Envelopes>(), rebuilt.get::<Envelopes>());
        } else {
            as_rebuilt(&kept, &make, &reader, "a drawn log beside records");
        }
    }

    /// Over drawn texts that move events between four groups, with folds between the batches in
    /// which the groups that share an event fold together, each with rows of its own, memory holds
    /// after every step what the rows do not: every event of the groups that stand, once.
    #[test]
    fn the_groups_that_share_events_stand_and_fold_together(
        drawn in drawn(),
        steps in proptest::collection::vec((1..5_usize, proptest::option::weighted(0.7, 1..5_u64)), 1..8),
        size in 1..5_usize,
        mends in any::<bool>(),
    ) {
        let make = || {
            let mut followers = Followers::new();
            add::<Times>(&mut followers, mends);
            followers
        };
        let mut log = store(Vec::new());
        let reader = log.reader();
        let (mut kept, mut rows) = (make().in_pages(page(size)), MemoryFolds::default());
        let mut texts = drawn.into_iter().map(|(n, version, hour, of, by, _)| {
            raised(&event(n, at(0, hour), of.map(run), by.map(session), "toy.step"), version)
        });
        for (batch, folds) in steps.into_iter().cycle() {
            let batch: Vec<String> = texts.by_ref().take(batch).collect();
            if batch.is_empty() {
                break;
            }
            log.append(batch).expect("the store in memory appends");
            let caught = (kept.catch_up_folded(&reader, &rows)).expect("the store reads");
            rows.unfold(&caught.back).expect("the rows go");
            whole_beside(&kept, &rows, &reader, "after a catch-up");
            let Some(first) = folds else {
                continue;
            };
            let set = set_of(first, &reader);
            // A group that holds shared events alone is empty once the others of its set folded.
            let named = placed(&reader);
            let own = |n: &u64| {
                let of = |(_, named): &(Stored, [Option<u64>; 2])| {
                    named.contains(&Some(*n)) && named.iter().flatten().all(|other| other == n)
                };
                named.iter().any(of)
            };
            if !set.iter().all(own) {
                continue;
            }
            let groups: Vec<Group> = (set.into_iter())
                .map(|n| group_of(run(n), &[n]))
                .filter(|group| kept.stands(group))
                .collect();
            fold_under(&mut kept, &reader, &mut rows, "build-1", groups);
            whole_beside(&kept, &rows, &reader, "after a fold");
        }
        let every: Vec<Key> = (1..=4).map(|n| Key::Run(run(n))).collect();
        let back = kept.back(&reader, &rows, &every).expect("the store in memory reads");
        rows.unfold(&back).expect("the rows go");
        as_rebuilt(&kept, &make, &reader, "every group is back");
    }

    /// Over drawn texts, in drawn batches and pages, what is kept up is what a rebuild gives, after
    /// every batch: in the set of a daemon, and for the projections that a caller holds.
    #[test]
    fn what_is_kept_up_is_what_a_rebuild_gives(
        drawn in drawn(),
        batches in proptest::collection::vec(1..5_usize, 1..6),
        size in 1..5_usize,
        mends in any::<[bool; 2]>(),
    ) {
        let make = || stand_ins(mends);
        let mut log = store(Vec::new());
        let reader = log.reader();
        let mut kept = make().in_pages(page(size));
        let (mut toy, mut tally, mut after) = (Toy::default(), Tally::default(), None);
        let mut texts = drawn.into_iter().map(|(n, version, hour, of, by, ended)| {
            let kind = if ended { "toy.ended" } else { "toy.step" };
            raised(&event(n, at(0, hour), of.map(run), by.map(session), kind), version)
        });
        for batch in batches.into_iter().cycle() {
            let batch: Vec<String> = texts.by_ref().take(batch).collect();
            if batch.is_empty() {
                break;
            }
            log.append(batch).expect("the store in memory appends");
            kept.catch_up(&reader).expect("the store in memory reads");
            as_rebuilt(&kept, &make, &reader, "a drawn log");
            let mut set: [&mut dyn Mended; 2] = [&mut toy, &mut tally];
            after = catch_up_mended(&mut set, &reader, after.as_ref(), page(size))
                .expect("the store in memory reads")
                .at;
            prop_assert_eq!(Some(&toy), state::<Toy>(&kept));
            prop_assert_eq!(Some(&tally), state::<Tally>(&kept));
        }
    }
}
