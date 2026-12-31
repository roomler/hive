//! The rebuild that folds as it goes, held to one that never folds: over every golden log at every
//! page, over the restart of a daemon whose rows a later event left behind, in memory that stays
//! flat in the days of the log, and through a store that fails in its middle.

mod met;
mod parts;
mod quiet;

use core::cell::{Cell, RefCell};
use core::num::{NonZeroU64, NonZeroUsize};
use std::collections::BTreeMap;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::time::Timestamp;
use hive_testkit::runner::home::Home;

use super::*;
use crate::contract::{MemoryStore, StoreId, Writer};
use crate::log::fold::Key;
use crate::log::fold::play::{
    self, Bench, Ends, LOOKED, Sessions, again, answers, answers_with_sessions, event, fold_at,
    folding, followers, golden_logs, latest, play, session_answers, short_hold,
};
use crate::log::fold::tests::{at, id, mark, run, session};
use crate::log::fold::{Folded, MemoryFolds, RECORDS, durable, record_key};
use crate::log::follow::Unequal;
use crate::sqlite::SqliteStore;
use crate::sqlite::local::Roots;

/// A new store in memory, with an id of its own for each seed.
fn store(seed: u64) -> MemoryStore {
    let clock = SimulatedClock::new(Timestamp::MIN);
    MemoryStore::new(StoreId::new(
        draw(&clock, &SeededEntropy::new(seed)).expect("a seeded draw"),
    ))
}

/// The stand-ins of the golden logs, read through pages of `page` events.
fn sessions_followers(page: usize) -> Followers {
    play::sessions_followers().in_pages(NonZeroUsize::new(page).expect("a page holds an event"))
}

/// The projections that `make` gives, given the events of the log up to the change `until`: a
/// set that never folds, at the position of a step.
fn never_folded(reader: &dyn Reader, make: &dyn Fn() -> Followers, until: u64) -> Followers {
    let mut followers = make();
    let mut after: Option<Position> = None;
    'read: loop {
        let page = reader
            .read(&Scope::All, after.as_ref(), PAGE)
            .expect("the log reads");
        for event in page.entries.iter().filter_map(Entry::event) {
            if event.position.change().get() > until {
                break 'read;
            }
            followers.give(event);
            followers.at = Some(event.position);
        }
        after = page.until.or(after);
        if !page.more {
            break;
        }
    }
    followers
}

/// Holds projections that fold to a set that never folded, at the same position: each group that
/// the rows of the mark hold and the projections do not is the set's group, its rows written at a
/// change that the position reached are the set's answers, and the projections are the set less
/// those groups.
fn same_as_never_folded(
    folded: &Followers,
    rows: &dyn FoldedRead,
    mark: &Mark,
    mut expected: Followers,
    answers: &GroupAnswers,
    note: &str,
) {
    let reached = folded.at().map_or(0, |at| at.change().get());
    for found in rows.folded().expect("the rows read") {
        if found.mark != *mark {
            continue;
        }
        let group = rows
            .group_under(mark, found.group)
            .expect("the rows read")
            .expect("a folded group holds its keys");
        if folded.stands(&group) {
            continue;
        }
        if found.change.get() <= reached {
            for row in answers(&expected, &group).expect("the answers") {
                let held = rows.row(mark, &row.family, &row.key).expect("reads");
                assert_eq!(
                    held.as_ref(),
                    Some(&row),
                    "{note}: the rows of {} are not the answers of projections that never folded",
                    group.run
                );
            }
        }
        expected.forget_group(&group);
    }
    let differs = folded.differs(&expected);
    assert!(
        differs.is_empty(),
        "{note}: {}",
        Unequal::Projections(differs)
    );
}

/// How many events the stand-in holds: what the memory of the projections grows with.
fn held(followers: &Followers) -> usize {
    followers.get::<Sessions>().map_or(0, |sessions| {
        sessions.0.values().map(|track| track.events.len()).sum()
    })
}

/// What a rebuild that was held at every page gave.
struct Checked {
    followers: Followers,
    written: usize,
    kept: usize,
    /// The most events that the stand-in held after the net of a page and after its fold.
    peak: usize,
}

/// Rebuilds the stand-ins of the golden logs, folding as it goes into `rows` by `hold` before the
/// latest time read and before `before`, and holds them after every page to a set that never
/// folded.
fn refold_checked(
    reader: &dyn Reader,
    rows: &mut dyn FoldedWrite,
    page: usize,
    before: Timestamp,
    hold: Folding,
) -> Checked {
    let (mark, make) = (mark("build-1"), move || sessions_followers(page));
    let mut followers = make();
    let mut pass = Pass::new(&mark, before, rows);
    pass.hold = Some(hold);
    let mut peak = 0;
    let observe = &mut |folded: &Followers, rows: &dyn FoldedRead| {
        let at = folded.at().map_or(0, |at| at.change().get());
        let expected = never_folded(reader, &make, at);
        let note = format!("pages of {page}, at the change {at}");
        same_as_never_folded(folded, rows, &mark, expected, &session_answers, &note);
        peak = peak.max(held(folded));
    };
    followers
        .refold(reader, &mut pass, &mut session_answers, observe)
        .expect("the rebuild folds");
    assert_eq!(
        followers.ended(before),
        [],
        "nothing waits past the last page"
    );
    let (written, kept) = (pass.written, pass.kept);
    Checked {
        followers,
        written,
        kept,
        peak,
    }
}

/// The proof of the first part of the ticket's fold: over every golden log, a rebuild that folds
/// gives at every page the answers and the projections of one that does not, for pages of one
/// event on a short log and of more on a long one. A restart over the rows that it wrote, in pages
/// of another size, keeps every group whose rows stand and leaves the rows as they stood; it writes
/// again only a group that a later event took back, as in the seed log of the mock.
#[test]
fn a_rebuild_that_folds_answers_as_one_that_does_not_over_every_golden_log_at_every_page() {
    let (logs, mut folded) = (golden_logs(), 0);
    assert!(logs.len() >= 9, "the kit holds its logs: {}", logs.len());
    for (n, (name, texts)) in logs.into_iter().enumerate() {
        let mut log = store(40 + n as u64);
        log.append(texts.clone())
            .expect("the store in memory appends");
        let reader = log.reader();
        let before = short_hold().before_at(latest(&texts));
        let page = match texts.len() {
            0..=200 => 1,
            201..=3_000 => 16,
            _ => 64,
        };
        let mut rows = MemoryFolds::default();
        let first = refold_checked(&reader, &mut rows, page, before, short_hold());
        assert_eq!(first.kept, 0, "{name}: no rows stood before");
        // A group that ended before the bound by the events read so far folds, and a later event
        // of it brings it back and its rows go: the first pass wrote it and no row of it stands.
        let stood = whole_groups(&rows, &mark("build-1"));
        let restart = refold_checked(&reader, &mut rows, page * 2 + 1, before, short_hold());
        assert_eq!(
            restart.kept,
            stood.len(),
            "{name}: a restart keeps every group whose rows hold it"
        );
        assert_eq!(
            whole_groups(&rows, &mark("build-1")),
            stood,
            "{name}: a restart leaves the rows as they stood"
        );
        if first.written == stood.len() {
            assert_eq!(
                restart.written, 0,
                "{name}: a restart writes no group again"
            );
        }
        let differs = first.followers.differs(&restart.followers);
        assert!(
            differs.is_empty(),
            "{name}: {}",
            Unequal::Projections(differs)
        );
        folded += first.written;
    }
    assert!(
        folded >= 60,
        "the golden logs fold their sessions: {folded}"
    );
}

/// The texts of `days` days of the same shape: four sessions of one run a day, each of three
/// steps and an end, in the hours of its day.
fn days(days: u64) -> Vec<String> {
    let mut texts = Vec::new();
    for day in 0..days {
        let when = |hour: u64| at(day as i64, hour as i64);
        let of_day = Some(run(100 + day));
        for nth in 0..4 {
            let one = day * 4 + nth;
            let of_one = Some(session(100 + one));
            for step in 0..3 {
                let text = event(
                    one * 4 + step,
                    when(1 + nth + step),
                    of_day,
                    of_one,
                    "toy.step",
                );
                texts.push(text);
            }
            texts.push(event(
                one * 4 + 3,
                when(4 + nth),
                None,
                of_one,
                "session.ended",
            ));
        }
    }
    texts
}

/// The hold of a day.
fn day_hold() -> Folding {
    folding()
}

/// The proof of the bound: the memory of a rebuild over a log of N days of ended sessions stays
/// flat in N, counted as what the stand-in holds after each page, at a first start and at a
/// restart over the rows that a daemon kept up day by day. Without the fold it grows with N.
#[test]
fn the_memory_of_a_rebuild_stays_flat_in_the_days_of_the_log() {
    let mut peaks = Vec::new();
    for n in [7, 14, 28] {
        let texts = days(n);
        let mut log = store(60 + n);
        let mut kept_rows = MemoryFolds::default();
        let mut kept = sessions_followers(8);
        let mut daily = day_hold();
        for (day, texts) in texts.chunks(16).enumerate() {
            log.append(texts.to_vec())
                .expect("the store in memory appends");
            let caught = kept
                .catch_up_folded(&log.reader(), &kept_rows)
                .expect("the projections catch up");
            kept_rows.unfold(&caught.back).expect("the rows go");
            let clock = SimulatedClock::new(at(i64::try_from(day).expect("a day") + 1, 0));
            kept.fold(
                &clock,
                &mut daily,
                &mark("build-1"),
                &log.reader(),
                &mut kept_rows,
                session_answers,
            )
            .expect("the fold writes");
        }
        let reader = log.reader();
        let end = at(i64::try_from(n).expect("a day"), 0);
        let before = day_hold().before_at(end);
        let first = refold_checked(&reader, &mut MemoryFolds::default(), 8, before, day_hold());
        let restart = refold_checked(&reader, &mut kept_rows, 8, before, day_hold());
        assert_eq!(restart.written + restart.kept, first.written, "{n} days");
        assert!(
            restart.kept > restart.written,
            "{n} days: a restart keeps the rows kept up"
        );
        let mut plain = sessions_followers(8);
        plain.rebuild(&reader).expect("the store in memory reads");
        peaks.push((n, first.peak, restart.peak, held(&plain)));
    }
    let (_, first, restart, plain) = peaks[0];
    for (n, at_first, at_restart, without) in &peaks {
        assert_eq!(
            (*at_first, *at_restart),
            (first, restart),
            "{n} days: the peak of a rebuild that folds is that of seven days: {peaks:?}"
        );
        assert!(
            *n == 7 || *without > plain,
            "{n} days: without the fold it grows: {peaks:?}"
        );
    }
    assert!(
        restart <= 4 * first,
        "a restart waits for about a day of groups: {peaks:?}"
    );
}

/// The rows of a store that fails at its call `fails`, counted from 0 over every read and write
/// of the rows, and serves every other call from the rows in memory.
struct Breaking {
    rows: MemoryFolds,
    calls: Cell<usize>,
    fails: usize,
    /// The group whose rows it always refuses, with every group given beside it.
    refuses: Option<RunId>,
    /// How many groups each write gave.
    gave: Vec<usize>,
    /// The keys that it was asked for, in their order.
    asked: RefCell<Vec<Key>>,
}

impl Breaking {
    /// Counts a call, and fails it where it is the one that fails.
    fn call(&self) -> Result<(), StoreError> {
        let call = self.calls.get();
        self.calls.set(call + 1);
        if call == self.fails {
            Err(StoreError::new("the disk went away"))
        } else {
            Ok(())
        }
    }
}

impl FoldedRead for Breaking {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.call()?;
        self.rows.page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.call()?;
        self.rows.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.asked.borrow_mut().push(key.clone());
        self.call()?;
        self.rows.found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.call()?;
        self.rows.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.call()?;
        self.rows.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.call()?;
        self.rows.folded()
    }
}

impl FoldedWrite for Breaking {
    fn fold(&mut self, folded: &[Folded]) -> Result<(), StoreError> {
        self.gave.push(folded.len());
        self.call()?;
        if (folded.iter()).any(|folded| Some(folded.group.run) == self.refuses) {
            return Err(StoreError::new("the store refuses the rows"));
        }
        self.rows.fold(folded)
    }

    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        self.call()?;
        self.rows.unfold(groups)
    }

    fn unfold_under(&mut self, mark: &Mark, groups: &[RunId]) -> Result<(), StoreError> {
        self.call()?;
        self.rows.unfold_under(mark, groups)
    }

    fn drop_mark(&mut self, mark: &Mark) -> Result<(), StoreError> {
        self.call()?;
        self.rows.drop_mark(mark)
    }
}

/// Each group that rows hold under a mark, with its keys and its answers of the family
/// `sessions`.
fn whole_groups(rows: &MemoryFolds, mark: &Mark) -> BTreeMap<RunId, (Group, Vec<Row>)> {
    let mut groups = BTreeMap::new();
    for found in rows.folded().expect("reads") {
        if found.mark != *mark {
            continue;
        }
        let group = rows
            .group_under(mark, found.group)
            .expect("reads")
            .expect("a folded group holds its keys");
        let answers = group
            .sessions
            .iter()
            .filter_map(|session| {
                rows.row(mark, "sessions", &Key::Session(*session).text())
                    .expect("reads")
            })
            .collect();
        groups.insert(found.group, (group, answers));
    }
    groups
}

/// The proof of a failure: a restart whose store of rows fails at any one of its calls, over rows
/// that a later event left behind, gives an error, leaves every projection reset, and leaves each
/// group of the rows whole, as it stood before or as a rebuild that never failed writes it. A
/// rebuild again over those rows gives what that rebuild gives: nothing is lost.
#[test]
fn a_failure_of_the_store_in_mid_rebuild_loses_nothing_and_leaves_no_group_half_folded() {
    let mut texts = days(3);
    let mut log = store(80);
    log.append(texts.clone())
        .expect("the store in memory appends");
    let mark = mark("build-1");
    let mut kept = sessions_followers(4);
    let mut before_rows = MemoryFolds::default();
    kept.catch_up(&log.reader())
        .expect("the projections catch up");
    kept.fold(
        &SimulatedClock::new(at(3, 0)),
        &mut day_hold(),
        &mark,
        &log.reader(),
        &mut before_rows,
        session_answers,
    )
    .expect("the fold writes");
    // The daemon stopped before it took a later step of a session that it folded.
    let late = event(
        500,
        at(2, 1),
        Some(run(101)),
        Some(session(104)),
        "toy.step",
    );
    log.append(vec![late.clone()])
        .expect("the store in memory appends");
    texts.push(late);
    let reader = log.reader();
    let refold = |rows: &mut dyn FoldedWrite| {
        let mut followers = sessions_followers(4);
        let clock = SimulatedClock::new(at(4, 0));
        let done = followers.rebuild_folded(
            &reader,
            &clock,
            &mut day_hold(),
            &mark,
            rows,
            session_answers,
        );
        (followers, done)
    };
    let mut clean = before_rows.clone();
    let (whole, done) = refold(&mut clean);
    let done = done.expect("the rebuild folds");
    assert!(done.written > 0 && done.kept > 0, "{done:?}");
    let (before, after) = (
        whole_groups(&before_rows, &mark),
        whole_groups(&clean, &mark),
    );
    let refolding = Refolding {
        folding: day_hold(),
        mark,
        families: &["sessions"],
        answers: &session_answers,
    };
    let (mut fails, mut writes) = (0, 0);
    let gave = loop {
        let mut breaking = Breaking {
            rows: before_rows.clone(),
            calls: Cell::new(0),
            fails,
            refuses: None,
            gave: Vec::new(),
            asked: RefCell::default(),
        };
        let (followers, done) = refold(&mut breaking);
        if breaking.calls.get() <= fails {
            done.expect("the rebuild folds");
            assert!(fails > 3, "the rebuild calls the rows");
            break breaking.gave.len();
        }
        match done {
            // A write that the store refuses: that group stands, or each of its groups is written
            // alone, and the pass goes on.
            Ok(done) => {
                assert!(done.failed.len() <= 1, "call {fails}: {done:?}");
                for (run, _) in &done.failed {
                    assert!(
                        followers.holds(&Key::Run(*run)),
                        "call {fails}: {run} stands"
                    );
                }
                writes += 1;
            }
            Err(_) => {
                assert_eq!(
                    followers.at(),
                    None,
                    "call {fails}: a failed rebuild drops its position"
                );
                assert_eq!(
                    followers.get::<Sessions>(),
                    Some(&Sessions::default()),
                    "call {fails}"
                );
            }
        }
        for (run, group) in whole_groups(&breaking.rows, &mark) {
            assert!(
                before.get(&run) == Some(&group) || after.get(&run) == Some(&group),
                "call {fails}: the group {run} is half folded: {group:?}"
            );
        }
        let (again, done) = refold(&mut breaking.rows);
        done.expect("the rebuild folds again");
        let differs = whole.differs(&again);
        assert!(
            differs.is_empty(),
            "call {fails}: {}",
            Unequal::Projections(differs)
        );
        let differs = rows_differ(&clean, &breaking.rows, &refolding).expect("reads");
        assert_eq!(differs, None, "call {fails}: the rows of a rebuild again");
        fails += 1;
    };
    assert_eq!(writes, gave, "each write that fails once ends no rebuild");
}

/// The groups that one page folds go to the store in one call, [`GROUPS_AT_ONCE`] at the most. Where
/// it refuses one of them, each is written alone, and only the one refused stands.
#[test]
fn the_groups_of_a_page_are_written_together_and_one_refused_stands_alone() {
    // Four sessions a day, each a group: four more than one call takes.
    const DAYS: usize = GROUPS_AT_ONCE / 4 + 1;
    let mut log = store(83);
    log.append(days(DAYS as u64))
        .expect("the store in memory appends");
    let reader = log.reader();
    let clock = SimulatedClock::new(at(DAYS as i64 + 2, 0));
    let mark = mark("build-1");
    let refold = |page: usize, refuses: Option<RunId>| {
        let mut rows = Breaking {
            rows: MemoryFolds::default(),
            calls: Cell::new(0),
            fails: usize::MAX,
            refuses,
            gave: Vec::new(),
            asked: RefCell::default(),
        };
        let mut followers = sessions_followers(page);
        let done = followers
            .rebuild_folded(
                &reader,
                &clock,
                &mut day_hold(),
                &mark,
                &mut rows,
                session_answers,
            )
            .expect("the rebuild folds");
        (followers, done, rows)
    };
    // The whole log is one page, which folds every group.
    let (_, done, whole) = refold(10_000, None);
    assert_eq!(whole.gave, [GROUPS_AT_ONCE, 4], "one page: {done:?}");
    // A page of a day folds the groups of a day.
    let (_, _, small) = refold(16, None);
    assert_eq!(small.gave.iter().sum::<usize>(), GROUPS_AT_ONCE + 4);
    assert!(
        small.gave.len() >= DAYS - 1,
        "no group waits past its page: {:?}",
        small.gave
    );
    assert_eq!(
        whole_groups(&small.rows, &mark),
        whole_groups(&whole.rows, &mark),
        "the rows are those of a pass of small pages"
    );
    let refused = *whole_groups(&whole.rows, &mark)
        .keys()
        .nth(1)
        .expect("groups");
    let (followers, done, rows) = refold(10_000, Some(refused));
    let mut gave = vec![GROUPS_AT_ONCE];
    gave.extend([1; GROUPS_AT_ONCE]);
    gave.push(4);
    assert_eq!(
        rows.gave, gave,
        "the call that holds the group, then each alone"
    );
    assert_eq!(
        (done.failed.iter().map(|(run, _)| *run)).collect::<Vec<_>>(),
        [refused]
    );
    assert!(followers.holds(&Key::Run(refused)), "it stands");
    let mut want = whole_groups(&whole.rows, &mark);
    want.remove(&refused);
    assert_eq!(
        whole_groups(&rows.rows, &mark),
        want,
        "every other is written"
    );
}

/// Groups with many answers go to the store before they are [`GROUPS_AT_ONCE`]: a call holds no more
/// than [`ROWS_AT_ONCE`] answers and those of one group more.
#[test]
fn groups_of_many_answers_are_written_in_smaller_calls() {
    const EACH: usize = ROWS_AT_ONCE / 3 + 1;
    let mut log = store(85);
    // Four sessions a day, each a group.
    log.append(days(2)).expect("the store in memory appends");
    let mark = mark("build-1");
    let mut rows = Breaking {
        rows: MemoryFolds::default(),
        calls: Cell::new(0),
        fails: usize::MAX,
        refuses: None,
        gave: Vec::new(),
        asked: RefCell::default(),
    };
    let many = |followers: &Followers, group: &Group| {
        let one = session_answers(followers, group)?.remove(0);
        let nth = |n: usize| Row {
            key: format!("{}/{n}", one.key),
            ..one.clone()
        };
        Ok((0..EACH).map(nth).collect())
    };
    let done = sessions_followers(10_000)
        .rebuild_folded(
            &log.reader(),
            &SimulatedClock::new(at(4, 0)),
            &mut day_hold(),
            &mark,
            &mut rows,
            many,
        )
        .expect("the rebuild folds");
    assert_eq!((done.written, rows.gave), (8, vec![3, 3, 2]));
}

/// An agent that no session holds is asked of the rows once and not at each of its events, until the
/// pass folded a group with it: then its next event finds the rows, and the group comes back. So it
/// is in a restart after more events of the agent, where the rows are first ahead of the events that
/// name it and then behind them. After every page the pass is held to projections that never folded.
#[test]
fn a_key_that_nothing_holds_is_asked_once_until_its_group_folds() {
    const TIMES: u64 = 40;
    let agent: AgentId = id(2, 7);
    let step = |n: u64, when, session: Option<SessionId>, kind: &str| {
        let run = session.map(|_| run(501));
        with_agent(&event(n, when, run, session, kind), agent)
    };
    let alone = |day: u64| {
        (0..TIMES).map(move |n| step(100 * day + n, at(day as i64, 1), None, "toy.step"))
    };
    let of_session = |n: u64, kind| step(90 + n, at(0, 2 + n as i64), Some(session(501)), kind);
    for page in [1, 7] {
        let mut log = store(84);
        let mut texts: Vec<String> = alone(0).collect();
        texts.extend((0..3).map(|n| of_session(n, "toy.step")));
        texts.push(of_session(3, "session.ended"));
        // The first page of these lets the session fold, and the next event finds its rows.
        texts.extend(alone(2));
        log.append(texts).expect("the store in memory appends");
        let mut rows = Breaking {
            rows: MemoryFolds::default(),
            calls: Cell::new(0),
            fails: usize::MAX,
            refuses: None,
            gave: Vec::new(),
            asked: RefCell::default(),
        };
        let before = day_hold().before_at(at(6, 0));
        for (start, least) in [("the first start", 2), ("a restart", 1)] {
            rows.asked.borrow_mut().clear();
            let done = refold_checked(&log.reader(), &mut rows, page, before, day_hold());
            let asked = rows.asked.borrow().clone();
            let times = asked.iter().filter(|key| **key == Key::Agent(agent));
            let times = times.count();
            assert!(
                (2..=10).contains(&times),
                "{start} in pages of {page}: the rows were asked {times} times for the agent"
            );
            assert!(
                done.written >= least,
                "{start} in pages of {page}: the group came back and was written {} times",
                done.written
            );
            log.append(alone(4).collect())
                .expect("the store in memory appends");
        }
    }
}

/// T137: a rebuild that folds gives each parted projection the end of a fold once after each page,
/// after the groups that folded on it, whether or not a group folded, as the fold of the daemon
/// does. A second rebuild on the same rows keeps both groups as their rows hold them, and gives the
/// end once after each page as well, after the groups that it kept.
#[test]
fn a_rebuild_that_folds_ends_a_fold_after_each_page() {
    let mut bench = (store(9), MemoryFolds::default());
    bench.push(play());
    let reader = bench.log();
    let (mut pages, mut after) = (0_u64, None::<Position>);
    loop {
        let page = reader
            .read(&Scope::All, after.as_ref(), NonZeroUsize::MIN)
            .expect("the log reads");
        after = page.until.or(after);
        pages += u64::from(after.is_some());
        if !page.more {
            break;
        }
    }
    assert_eq!(pages, 6, "a page for each event of the play");
    let mut followers = followers(true).in_pages(NonZeroUsize::MIN);
    followers.add_parted(Ends::default()).expect("one name");
    let done = followers
        .rebuild_folded(
            reader.as_ref(),
            &SimulatedClock::new(at(3, 0)),
            &mut folding(),
            &mark("build-1"),
            bench.folds(),
            answers,
        )
        .expect("the rebuild folds");
    assert_eq!((done.written, done.kept), (2, 0), "two groups fold");
    assert_eq!(
        followers.get::<Ends>().expect("the stand-in is followed"),
        &Ends {
            forgot: 0,
            ends: vec![0, 0, 0, 0, 0, 2],
        },
        "an end after each page, and both groups fold on the last page, before its end"
    );
    let mut second = play::followers(true).in_pages(NonZeroUsize::MIN);
    second.add_parted(Ends::default()).expect("one name");
    let done = second
        .rebuild_folded(
            reader.as_ref(),
            &SimulatedClock::new(at(3, 0)),
            &mut folding(),
            &mark("build-1"),
            bench.folds(),
            answers,
        )
        .expect("the rebuild folds");
    assert_eq!((done.written, done.kept), (0, 2), "both groups are kept");
    assert_eq!(
        second.get::<Ends>().expect("the stand-in is followed"),
        &Ends {
            forgot: 0,
            ends: vec![0, 0, 0, 0, 0, 2],
        },
        "an end after each page, and both groups are kept on the last page, before its end"
    );
}

/// A restart with the stand-ins of the play, at the third day, into `rows` under `mark`, held to
/// projections that never folded.
fn restart(bench: &mut (MemoryStore, MemoryFolds), mark: &Mark) -> (Followers, Refolded) {
    let reader = bench.log();
    let mut rebuilt = followers(true);
    let done = rebuilt
        .rebuild_folded(
            reader.as_ref(),
            &SimulatedClock::new(at(3, 0)),
            &mut folding(),
            mark,
            bench.folds(),
            answers,
        )
        .expect("the rebuild folds");
    assert_eq!(done.failed.len(), 0);
    let mut plain = followers(true);
    plain
        .rebuild(reader.as_ref())
        .expect("the store in memory reads");
    same_as_never_folded(&rebuilt, bench.folds(), mark, plain, &answers, "a restart");
    (rebuilt, done)
}

/// The change at which the rows of a group under a mark were written, or 0 where it has none.
fn fold_change(rows: &dyn FoldedRead, mark: &Mark, group: RunId) -> u64 {
    rows.folded()
        .expect("reads")
        .into_iter()
        .filter(|at| at.mark == *mark && at.group == group)
        .map(|at| at.change.get())
        .max()
        .unwrap_or(0)
}

/// The change of the event that the log holds of event `n` of the play.
fn change_of(reader: &dyn Reader, n: u64) -> u64 {
    reader
        .get(crate::log::fold::tests::id(3, n))
        .expect("reads")
        .expect("the log holds the event")
        .position
        .change()
        .get()
}

/// A restart keeps the rows of the mark that hold their group and writes again those that do
/// not: rows that a later event of the group left behind, rows that hold an event which came again
/// under another run, rows of another mark, which stand as they were, and rows of another group
/// that hold a run of the group, which go.
#[test]
fn a_restart_keeps_the_rows_that_hold_and_writes_again_those_that_do_not() {
    let (one, two) = (mark("build-1"), mark("build-2"));
    let mut bench = (store(90), MemoryFolds::default());
    bench.push(play());
    let reader = bench.log();
    let mut kept = followers(true);
    kept.catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    let folded = fold_at(&mut kept, &mut bench, &mut folding(), at(1, 12));
    assert_eq!(folded, [run(1)]);

    // The daemon stopped before it took a later step of the folded session.
    bench.push(vec![event(
        7,
        at(1, 13),
        None,
        Some(session(1)),
        "toy.step",
    )]);
    let (_, done) = restart(&mut bench, &one);
    assert_eq!(
        (done.written, done.kept),
        (2, 0),
        "the group that a later step left behind, and the group that had no rows, are written"
    );
    assert!(
        fold_change(&bench.1, &one, run(1)) >= change_of(reader.as_ref(), 7),
        "the group is written again over the later step"
    );
    let (_, done) = restart(&mut bench, &one);
    assert_eq!(
        (done.written, done.kept),
        (0, 2),
        "a restart again keeps both"
    );

    // An event of run 1 comes again under run 9, which never ends.
    bench.push(vec![again(1, at(0, 10), Some(run(9)), Some(session(9)))]);
    let (rebuilt, done) = restart(&mut bench, &one);
    assert_eq!((done.written, done.kept), (1, 1));
    assert!(
        fold_change(&bench.1, &one, run(1)) >= change_of(reader.as_ref(), 1),
        "the group is written again after its event moved, so no row keeps what moved"
    );
    assert!(rebuilt.holds(&Key::Run(run(9))));

    // Under another mark every group is written, and the rows of the old one stand as they were.
    let old = bench.1.clone();
    let (_, done) = restart(&mut bench, &two);
    assert_eq!((done.written, done.kept), (2, 0));
    let mut under_one = bench.1.clone();
    under_one.drop_mark(&two).expect("drops");
    assert_eq!(
        under_one, old,
        "the rows of the old mark stand as they were"
    );

    // Rows of a group of the mark that hold the answers of run 2, at a change past the log,
    // whether a key of run 2 finds them or none: they go, and the group of run 2 is written in
    // their place.
    let far = Position::new(reader.store(), NonZeroU64::new(1_000).expect("not zero"), 0);
    for finds in [true, false] {
        bench
            .folds()
            .unfold_under(&one, &[run(2)])
            .expect("the rows go");
        let mut other = Group::of(run(5));
        if finds {
            other.runs.insert(run(2));
        }
        let mut answer = answers(&rebuilt, &Group::of(run(2))).expect("answers");
        answer.extend(answers(&rebuilt, &Group::of(run(5))).expect("answers"));
        bench
            .folds()
            .fold(&[Folded {
                group: other,
                mark: one,
                at: far,
                rows: answer,
            }])
            .expect("the stale group is written");
        let (_, done) = restart(&mut bench, &one);
        assert_eq!((done.written, done.kept), (1, 1), "a key finds it: {finds}");
        assert_eq!(
            bench.folds().group_under(&one, run(5)).expect("reads"),
            None
        );
    }

    // Rows of another group at a position past the log, under both marks, that a key of run 2 finds
    // and that hold none of its answers: a restart under the new mark removes them under that mark
    // alone, and keeps the rows of run 2.
    let mut other = Group::of(run(5));
    other.runs.insert(run(2));
    for mark in [one, two] {
        let folded = Folded {
            group: other.clone(),
            mark,
            at: far,
            rows: Vec::new(),
        };
        bench
            .folds()
            .fold(&[folded])
            .expect("the stale group is written");
    }
    let mut old = bench.1.clone();
    old.drop_mark(&two).expect("drops");
    let (_, done) = restart(&mut bench, &two);
    assert_eq!((done.written, done.kept), (0, 2));
    assert_eq!(
        bench.folds().group_under(&two, run(5)).expect("reads"),
        None
    );
    let mut under_one = bench.1.clone();
    under_one.drop_mark(&two).expect("drops");
    assert_eq!(
        under_one, old,
        "the rows of the old mark stand as they were"
    );
}

/// The first start of a new build over the rows of the build before it, which stay in the store:
/// where the two part the runs and the sessions into other groups, a late event brings back the
/// group as the new build folded it, whole, and nothing of it is lost. In the one play the old
/// group holds a session that stands for the new build, in the other it is a part of the group that
/// the new build folded. Each play runs with either mark first in the order of the store, since a
/// key finds the groups of both, and over each way to the rows of a new mark ([`Anew`]).
#[test]
fn a_late_event_after_an_update_brings_back_the_group_of_the_new_build() {
    let ways = [Anew::Folds, Anew::Whole, Anew::Same];
    for way in ways {
        late_event_after_an_update(way);
    }
}

/// How projections come to fold under a new mark.
#[derive(Clone, Copy, Debug)]
enum Anew {
    /// New ones take the log and fold as they go.
    Folds,
    /// New ones take the whole log, and fold after it.
    Whole,
    /// Those that folded under the old mark take the log again and fold as they go.
    Same,
}

fn late_event_after_an_update(way: Anew) {
    let step =
        |n, hour, of, by| event(n, at(0, hour), Some(run(of)), Some(session(by)), "toy.step");
    let ended = |n, of| event(n, at(0, 12), Some(run(of)), None, "toy.ended");
    let moved = |of| again(2, at(0, 11), Some(run(of)), Some(session(2)));
    // The run of the event 2 for the old build and for the new one, whether the run 2 ends, and
    // the session that the late event names.
    for (was, is, ends, late) in [(1, 2, false, 1), (2, 1, true, 2)] {
        let builds = [mark("build-1"), mark("build-2")];
        for (old, new) in [(builds[0], builds[1]), (builds[1], builds[0])] {
            let note = format!(
                "{way:?}, from run {was} to run {is}, the old mark first: {}",
                old < new
            );
            let mut bench = (store(93), MemoryFolds::default());
            bench.push(vec![step(1, 10, 1, 1), step(2, 10, was, 2), ended(3, 1)]);
            if ends {
                bench.push(vec![ended(4, 2)]);
            } else {
                bench.push(vec![step(4, 10, 2, 3)]);
            }
            let (mut kept, _) = restart(&mut bench, &old);
            // The old build stopped before it took the event 2 again, or does not read what the
            // new one reads there.
            bench.push(vec![moved(is)]);
            let (reader, clock) = (bench.log(), SimulatedClock::new(at(3, 0)));
            let (reader, mut hold) = (reader.as_ref(), folding());
            match way {
                Anew::Folds => kept = restart(&mut bench, &new).0,
                Anew::Whole => {
                    kept = followers(true);
                    kept.rebuild(reader).expect("the store in memory reads");
                    kept.fold(&clock, &mut hold, &new, reader, bench.folds(), answers)
                        .expect("the fold writes");
                }
                Anew::Same => {
                    kept.rebuild_folded(reader, &clock, &mut hold, &new, bench.folds(), answers)
                        .expect("the rebuild folds");
                }
            }
            let of_new = bench.folds().group_under(&new, run(1)).expect("reads");
            let of_old = bench.folds().group_under(&old, run(1)).expect("reads");
            assert!(of_new.is_some() && of_old != of_new, "{note}: {of_old:?}");

            bench.push(vec![event(
                9,
                at(3, 1),
                None,
                Some(session(late)),
                "toy.step",
            )]);
            let caught = kept
                .catch_up_folded(reader, bench.folds())
                .expect("the store in memory reads");
            bench.folds().unfold(&caught.back).expect("the rows go");
            assert!(kept.holds(&Key::Run(run(1))), "{note}: the run 1 is lost");
            let mut plain = followers(true);
            plain.rebuild(reader).expect("the store in memory reads");
            same_as_never_folded(&kept, bench.folds(), &new, plain, &answers, &note);
        }
    }
}

/// A restart before any catch-up, over rows written before an event of their group came again
/// elsewhere: the pass, which reads a page of one event at a time, meets the event as one that came
/// again, and the run or the session at which the log held it before (`Reader::earlier`) finds the
/// rows, which go, so that no row keeps what moved: the group is written again where it still
/// ended, and stands where the event that moved was its end. It holds whether the event named the
/// run and the session, the session alone or the run alone. A pass
/// that reads the whole log in one page meets no event as one that came again
/// ([`a_restart_writes_again_a_group_that_an_event_left_at_every_size_of_a_page`]).
#[test]
fn a_restart_over_rows_that_an_event_left_finds_them_through_its_earlier_place() {
    let one = mark("build-1");
    for n in [1, 2, 3] {
        let mut bench = (store(91), MemoryFolds::default());
        bench.push(play());
        let reader = bench.log();
        let mut kept = followers(true);
        kept.catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        let folded = fold_at(&mut kept, &mut bench, &mut folding(), at(1, 12));
        assert_eq!(folded, [run(1)]);
        // The daemon stopped before it took the event that came again.
        bench.push(vec![again(n, at(0, 10), Some(run(9)), Some(session(9)))]);
        let page = NonZeroUsize::new(1).expect("a page holds an event");
        let mut rebuilt = followers(true).in_pages(page);
        let done = rebuilt
            .rebuild_folded(
                reader.as_ref(),
                &SimulatedClock::new(at(3, 0)),
                &mut folding(),
                &one,
                bench.folds(),
                answers,
            )
            .expect("the rebuild folds");
        assert_eq!(done.failed.len(), 0);
        let written = fold_change(&bench.1, &one, run(1));
        assert!(
            written == 0 || written >= change_of(reader.as_ref(), n),
            "event {n}: no row of the group was written before its event moved: {written}"
        );
        let mut plain = followers(true);
        plain
            .rebuild(reader.as_ref())
            .expect("the store in memory reads");
        same_as_never_folded(
            &rebuilt,
            bench.folds(),
            &one,
            plain,
            &answers,
            &format!("a restart after event {n} moved"),
        );
    }
}

/// An event of the run of [`left`] that came again, with the run and the session that it names then.
type Moved = (u64, Option<u64>, Option<u64>);

/// A run of five events that folded, in a store with its rows: two of the run and its session, two
/// of the run alone and one of the session alone. The log went on elsewhere past the hold, and those
/// of `moved` came again elsewhere after that, so that a start in small pages has the run ended
/// before it reads them.
fn left(moved: &[Moved]) -> (MemoryStore, MemoryFolds) {
    let mut bench = (store(91), MemoryFolds::default());
    bench.push(vec![
        event(1, at(0, 9), Some(run(1)), Some(session(1)), "toy.step"),
        event(2, at(0, 10), Some(run(1)), Some(session(1)), "toy.step"),
        event(3, at(0, 11), Some(run(1)), None, "toy.ended"),
        event(4, at(0, 10), Some(run(1)), None, "toy.step"),
        event(5, at(0, 10), None, Some(session(1)), "toy.step"),
    ]);
    let reader = bench.log();
    let mut kept = followers(true);
    kept.catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    let folded = fold_at(&mut kept, &mut bench, &mut folding(), at(1, 12));
    assert_eq!(folded, [run(1)]);
    let elsewhere = (Some(run(8)), Some(session(8)));
    bench.push(vec![event(
        8,
        at(2, 0),
        elsewhere.0,
        elsewhere.1,
        "toy.step",
    )]);
    for (n, to, of) in moved {
        bench.push(vec![again(*n, at(0, 10), to.map(run), of.map(session))]);
    }
    bench
}

/// A run of five events folded, and one or more of them came again elsewhere before the daemon
/// stopped, which had not taken them: in another run and session, in another session of the run, in
/// another run and the session of before, or at no run and no session. The start writes the group
/// again without what left it, or removes its rows where every event left it, whatever the size of
/// the pages in which it reads the log: in one page no event comes again, and the notices of what
/// left the run and the session say it. Of an event that named the run alone only the run says it,
/// and of one that named the session alone only the session. A further start keeps the rows, also
/// where the run had ended on an earlier page than the one on which the event came again.
#[test]
fn a_restart_writes_again_a_group_that_an_event_left_at_every_size_of_a_page() {
    let one = mark("build-1");
    let mut plays: Vec<Vec<Moved>> = Vec::new();
    for (to, of) in [
        (Some(9), Some(9)),
        (Some(1), Some(9)),
        (Some(9), Some(1)),
        (None, None),
    ] {
        let there = |n| (n, to, of);
        plays.extend((1..=5).map(|n| vec![there(n)]));
        plays.push((1..=5).map(there).collect());
    }
    plays.push(vec![(4, Some(9), None)]);
    plays.push(vec![(5, None, Some(9))]);
    for size in [1, 512] {
        for moved in &plays {
            let mut bench = left(moved);
            let reader = bench.log();
            let page = NonZeroUsize::new(size).expect("a page holds an event");
            for start in ["the first start", "a further start"] {
                let mut rebuilt = followers(true).in_pages(page);
                let done = rebuilt
                    .rebuild_folded(
                        reader.as_ref(),
                        &SimulatedClock::new(at(3, 0)),
                        &mut folding(),
                        &one,
                        bench.folds(),
                        answers_with_sessions,
                    )
                    .expect("the rebuild folds");
                let when = format!("events {moved:?}, in pages of {size}, {start}");
                if start == "a further start" {
                    assert_eq!(done.written, 0, "{when}: what holds is kept");
                }
                let mut plain = followers(true);
                plain
                    .rebuild(reader.as_ref())
                    .expect("the store in memory reads");
                same_as_never_folded(
                    &rebuilt,
                    bench.folds(),
                    &one,
                    plain,
                    &answers_with_sessions,
                    &when,
                );
            }
        }
    }
}

/// An event left a folded group, and the answers of the group fail in the start that would write it
/// again: the group stands, and the rows of before go, so that no answer reads them.
#[test]
fn the_old_rows_of_a_group_go_where_the_start_cannot_write_it_again() {
    let one = mark("build-1");
    for size in [1, 512] {
        let mut bench = left(&[(2, Some(9), Some(9))]);
        let reader = bench.log();
        let page = NonZeroUsize::new(size).expect("a page holds an event");
        let mut rebuilt = followers(true).in_pages(page);
        let done = rebuilt
            .rebuild_folded(
                reader.as_ref(),
                &SimulatedClock::new(at(3, 0)),
                &mut folding(),
                &one,
                bench.folds(),
                |followers, group| {
                    if group.runs.contains(&run(1)) {
                        return Err(StoreError::new("the answers fail"));
                    }
                    answers(followers, group)
                },
            )
            .expect("the rebuild goes on");
        assert_eq!(done.failed.len(), 1, "in pages of {size}: {done:?}");
        let rows = bench.folds().folded().expect("the rows read");
        assert!(
            rows.iter().all(|rows| rows.group != run(1)),
            "in pages of {size}: the rows of before the event left stay"
        );
        let mut plain = followers(true);
        plain
            .rebuild(reader.as_ref())
            .expect("the store in memory reads");
        let when = format!("a group that fails, in pages of {size}");
        same_as_never_folded(&rebuilt, bench.folds(), &one, plain, &answers, &when);
    }
}

/// A store on SQLite in a new home of the kit. The home goes once the store is closed.
fn on_disk(word: &str) -> (Home, SqliteStore) {
    let home = Home::new(word).expect("a home of the kit");
    let clock = SimulatedClock::new(Timestamp::MIN);
    let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded draw");
    let opened = SqliteStore::open(
        home.folder(),
        made,
        &Roots::default(),
        crate::sqlite::moving::Pause::none(),
    )
    .unwrap_or_else(|error| panic!("a new store opens: {error}"));
    (home, opened.store)
}

/// `rebuilt_as_followed` on the folded state, over every golden log in memory, in batches of one
/// and of more, and over the twelve hours of `ep-7` on SQLite, with the rows of each side in a file
/// of its own: the projections and the rows rebuilt are those kept up.
#[test]
fn a_rebuild_that_folds_gives_the_rows_and_projections_kept_up() {
    let refolding = Refolding {
        folding: short_hold(),
        mark: mark("build-1"),
        families: &["sessions"],
        answers: &session_answers,
    };
    let make = || sessions_followers(64);
    for (n, (name, texts)) in golden_logs().into_iter().enumerate() {
        let batches: &[usize] = if texts.len() > 3_000 { &[64] } else { &[1, 7] };
        for batch in batches {
            let mut log = store(100 + n as u64);
            let batch = NonZeroUsize::new(*batch).expect("a batch holds a text");
            let rows: [&mut dyn FoldedWrite; 2] =
                [&mut MemoryFolds::default(), &mut MemoryFolds::default()];
            if let Err(unequal) =
                refolded_as_followed(&mut log, rows, make, &texts, batch, &refolding)
            {
                panic!("{name}, batches of {batch}: {unequal}");
            }
        }
    }
    let texts = hive_testkit::golden::samples::Sample::Ep7
        .read()
        .expect("the kit holds ep-7")
        .texts;
    let (_log_home, mut file) = on_disk("refold-log");
    let (_kept_home, mut kept) = on_disk("refold-kept");
    let (_rebuilt_home, mut rebuilt) = on_disk("refold-rebuilt");
    let batch = NonZeroUsize::new(256).expect("a batch holds a text");
    let rows: [&mut dyn FoldedWrite; 2] = [&mut kept, &mut rebuilt];
    if let Err(unequal) = refolded_as_followed(&mut file, rows, make, &texts, batch, &refolding) {
        panic!("ep-7 on SQLite: {unequal}");
    }
    assert!(
        !kept.folded().expect("reads").is_empty(),
        "ep-7 folds its sessions on SQLite"
    );
    for store in [file, kept, rebuilt] {
        store.close().expect("the store closes");
    }
}

/// The text of an event, with an agent in its envelope.
fn with_agent(text: &str, agent: AgentId) -> String {
    text.replace(r#","kind":"#, &format!(r#","agent":"{agent}","kind":"#))
}

/// The texts of `days` days: each day one session of an agent that works every day, and one
/// session of an agent of its own, each of three steps and an end, in the hours of its day.
fn agent_days(days: u64) -> Vec<String> {
    let every_day: AgentId = id(2, 1);
    let mut texts = Vec::new();
    for day in 0..days {
        for (nth, agent) in [(0, every_day), (1, id(2, 100 + day))] {
            let one = day * 2 + nth;
            let (of_one, session_of_one) = (Some(run(300 + one)), Some(session(300 + one)));
            for step in 0..3 {
                let when = at(day as i64, (1 + nth * 6 + step) as i64);
                let text = event(one * 4 + step, when, of_one, session_of_one, "toy.step");
                texts.push(with_agent(&text, agent));
            }
            let when = at(day as i64, (5 + nth * 6) as i64);
            let text = event(one * 4 + 3, when, None, session_of_one, "session.ended");
            texts.push(with_agent(&text, agent));
        }
    }
    texts
}

/// The bound where groups share an agent: one agent works every day, so the key of the agent
/// finds every folded group of it. The rebuild folds each page by the hold before the latest time
/// read, so the sessions of the agent of the day before still stand when its next session comes,
/// the key is held, and the net brings back no folded group: the peak after each page, the peak at
/// each fold, counted as the events that the stand-in holds when the fold asks for the answers of
/// a group, and the writes for each day stay flat in the days of the log. Each group that ended
/// is written once: all but the two of the last day, which are within the hold.
#[test]
fn the_memory_of_a_rebuild_stays_flat_where_an_agent_works_every_day() {
    let mut measured = Vec::new();
    for n in [7_u64, 14, 28, 56] {
        let texts = agent_days(n);
        let mut log = store(300 + n);
        log.append(texts).expect("the store in memory appends");
        let reader = log.reader();
        let end = at(i64::try_from(n).expect("a day"), 0);
        let before = day_hold().before_at(end);
        let first = refold_checked(&reader, &mut MemoryFolds::default(), 8, before, day_hold());
        let at_fold = Cell::new(0);
        let mut counting = |followers: &Followers, group: &Group| {
            at_fold.set(at_fold.get().max(held(followers)));
            session_answers(followers, group)
        };
        let (mark, mut rows) = (mark("build-1"), MemoryFolds::default());
        let mut pass = Pass::new(&mark, before, &mut rows);
        pass.hold = Some(day_hold());
        sessions_followers(8)
            .refold(&reader, &mut pass, &mut counting, &mut |_, _| {})
            .expect("the rebuild folds");
        measured.push((n, (first.peak, at_fold.get()), first.written));
    }
    let (_, peak, _) = measured[0];
    for (n, at_n, written) in &measured {
        assert_eq!(
            *at_n, peak,
            "{n} days: the peaks are those of seven days: {measured:?}"
        );
        assert!(
            u64::try_from(*written).expect("a count") == 2 * n - 2,
            "{n} days: each group that ended is written once: {measured:?}"
        );
    }
}

/// The cap of the pass: where the log states times past the hub's clock at the call, the pass
/// folds no group that ended within the hold by that clock, whatever the latest time read.
#[test]
fn the_pass_never_folds_past_the_hold_by_the_clock_at_the_call() {
    let texts = agent_days(7);
    let mut log = store(500);
    log.append(texts).expect("the store in memory appends");
    let reader = log.reader();
    let before = day_hold().before_at(at(3, 0));
    let first = refold_checked(&reader, &mut MemoryFolds::default(), 8, before, day_hold());
    assert_eq!(first.written, 4, "only the groups of days 0 and 1 fold");
}

/// A restart over the rows that a daemon kept up day by day, where one agent works every day,
/// keeps every row that holds and writes none again: a group that ended before the hold by the
/// hub's clock at the call keeps its rows until it folds, even once the pass has passed their
/// change. Its peak after each page stays flat in the days of the log, as the daemon's does.
#[test]
fn a_restart_where_an_agent_works_every_day_writes_no_row_again() {
    let mut measured = Vec::new();
    for n in [7_u64, 14, 28, 56] {
        let texts = agent_days(n);
        let mut log = store(400 + n);
        let mut kept_rows = MemoryFolds::default();
        let mut kept = sessions_followers(8);
        let mut daily = day_hold();
        let mut live = 0;
        for (day, texts) in texts.chunks(8).enumerate() {
            log.append(texts.to_vec())
                .expect("the store in memory appends");
            let caught = kept
                .catch_up_folded(&log.reader(), &kept_rows)
                .expect("the projections catch up");
            kept_rows.unfold(&caught.back).expect("the rows go");
            live = live.max(held(&kept));
            let clock = SimulatedClock::new(at(i64::try_from(day).expect("a day") + 1, 0));
            kept.fold(
                &clock,
                &mut daily,
                &mark("build-1"),
                &log.reader(),
                &mut kept_rows,
                session_answers,
            )
            .expect("the fold writes");
        }
        let reader = log.reader();
        let end = at(i64::try_from(n).expect("a day"), 0);
        let before = day_hold().before_at(end);
        let restart = refold_checked(&reader, &mut kept_rows, 8, before, day_hold());
        measured.push((n, live, restart.peak, restart.written, restart.kept));
    }
    let (_, live, peak, _, _) = measured[0];
    for (n, at_live, at_peak, written, kept) in &measured {
        assert_eq!(
            (*at_live, *at_peak),
            (live, peak),
            "{n} days: the peaks are those of seven days: {measured:?}"
        );
        assert_eq!(
            *written, 0,
            "{n} days: no row is written again: {measured:?}"
        );
        assert!(
            u64::try_from(*kept).expect("a count") == 2 * n - 2,
            "{n} days: every group that ended is kept: {measured:?}"
        );
    }
}

/// The guard of the net of the pass: a report about an event of a group that stands in memory,
/// over rows of it that an earlier run of the daemon wrote, takes the rows away and gives the
/// group none of its events again.
#[test]
fn a_report_about_a_group_that_stands_over_its_old_rows_takes_them_and_gives_nothing_again() {
    let one = mark("build-1");
    let mut bench = (store(95), MemoryFolds::default());
    bench.push(play());
    let reader = bench.log();
    let mut kept = followers(true);
    kept.catch_up_folded(reader.as_ref(), bench.folds())
        .expect("the projections catch up");
    let folded = fold_at(&mut kept, &mut bench, &mut folding(), at(1, 12));
    assert_eq!(folded, [run(1)]);
    let about: uuid::Uuid = id(3, 1);
    bench.push(vec![
        event(7, at(2, 13), None, Some(session(1)), "toy.step"),
        play::event_with(
            8,
            at(2, 14),
            None,
            None,
            "toy.report",
            &format!(r#"{{"about":"{about}"}}"#),
        ),
    ]);
    let (rebuilt, _) = restart(&mut bench, &one);
    assert!(rebuilt.holds(&Key::Run(run(1))), "run 1 stands");
    assert_eq!(
        bench.1.group_under(&one, run(1)).expect("reads"),
        None,
        "its old rows went"
    );
}

/// The rows that an earlier run of the daemon wrote of a group that a later event left standing
/// go once the pass passes them, on the last page and before it.
#[test]
fn the_rows_of_a_group_that_stands_go_once_the_pass_passes_them() {
    for page in [1_usize, 512] {
        let one = mark("build-1");
        let mut bench = (store(96), MemoryFolds::default());
        bench.push(play());
        let reader = bench.log();
        let mut kept = followers(true);
        kept.catch_up_folded(reader.as_ref(), bench.folds())
            .expect("the projections catch up");
        assert_eq!(
            fold_at(&mut kept, &mut bench, &mut folding(), at(1, 12)),
            [run(1)]
        );
        bench.push(vec![event(
            7,
            at(2, 13),
            None,
            Some(session(1)),
            "toy.step",
        )]);
        let reader = bench.log();
        let mut rebuilt = followers(true).in_pages(NonZeroUsize::new(page).expect("a page"));
        rebuilt
            .rebuild_folded(
                reader.as_ref(),
                &SimulatedClock::new(at(3, 0)),
                &mut folding(),
                &one,
                bench.folds(),
                answers,
            )
            .expect("the rebuild folds");
        assert!(
            rebuilt.holds(&Key::Run(run(1))),
            "pages of {page}: run 1 stands"
        );
        assert_eq!(
            bench.1.group_under(&one, run(1)).expect("the rows read"),
            None,
            "pages of {page}: its old rows went"
        );
    }
}

/// The open case of #602 in a rebuild that folds as it goes: the report of a session folds with
/// its run, and the start of the session comes later in the log. The net of the pass reads the
/// keys of the start again once the start's own group is back, brings back the group that the
/// lineage waits on, and writes it again with the start joined to it: the rows and the
/// projections equal those of a set that never folded.
#[test]
fn a_rebuild_brings_back_the_group_that_a_late_start_names_once_its_own_group_is_back() {
    let mut store = store(41);
    let mut texts = play::lineage_log(false);
    texts.push(event(7, at(1, 15), None, Some(session(2)), "toy.started"));
    store.append(texts).expect("the store in memory appends");
    let reader = store.reader();
    let (mark, mut rows) = (mark("build-1"), MemoryFolds::default());
    let make = || play::lineage_followers().in_pages(NonZeroUsize::MIN);
    let mut followers = make();
    let mut pass = Pass::new(&mark, at(1, 0), &mut rows);
    followers
        .refold(
            &reader,
            &mut pass,
            &mut play::lineage_answers,
            &mut |_, _| {},
        )
        .expect("the rebuild folds");
    assert_eq!(
        pass.written, 3,
        "both groups are written, and the group of the lineage again"
    );
    let expected = never_folded(&reader, &make, u64::MAX);
    same_as_never_folded(
        &followers,
        &rows,
        &mark,
        expected,
        &play::lineage_answers,
        "after the rebuild",
    );
}

/// The memory of a rebuild stays flat in the days of the log of a durable agent, a chain of
/// sessions of one agent in one run that never ends: its sessions fold as parts of their own while
/// the run stands, counted as what the stand-in holds after the net of each page and after its
/// fold, so that a net that walks the lineage of the chain shows. A page of eight events meets each
/// of its places in a day of five events within eight days, so the peak of seven days may be lower
/// than that of fourteen, which every longer log keeps. Without the parts its run would hold every
/// session of the chain.
#[test]
fn the_memory_of_a_rebuild_stays_flat_in_the_days_of_a_durable_agent() {
    let mut peaks = Vec::new();
    for n in [7, 14, 28, 56] {
        let mut log = store(80 + n);
        log.append(durable::durable_log(n, 1).concat())
            .expect("the store in memory appends");
        let reader = log.reader();
        let (mark, mut rows) = (mark("build-1"), MemoryFolds::default());
        let end = at(i64::try_from(n).expect("a day"), 0);
        let mut pass = Pass::new(&mark, day_hold().before_at(end), &mut rows);
        let mut followers =
            durable::followers(true).in_pages(NonZeroUsize::new(8).expect("a page"));
        let mut peak = 0;
        let observe = &mut |folded: &Followers, _: &dyn FoldedRead| {
            let durable = folded.get::<durable::Durable>().expect("the stand-in");
            peak = peak.max(durable.held());
        };
        followers
            .refold(&reader, &mut pass, &mut durable::answers, observe)
            .expect("the rebuild folds");
        let mut never = durable::followers(false);
        never.rebuild(&reader).expect("the store in memory reads");
        let durable = never.get::<durable::Durable>().expect("the stand-in");
        assert_eq!(
            durable::answered(&followers, &rows),
            durable.answers(),
            "{n} days: the rebuild that folds answers as one that does not"
        );
        peaks.push((n, peak, durable.held()));
    }
    let ((_, _, plain), (_, second, _)) = (peaks[0], peaks[1]);
    for (n, peak, without) in &peaks {
        assert!(
            *peak == second || (*n == 7 && *peak <= second),
            "{n} days: the peak is that of fourteen days: {peaks:?}"
        );
        assert!(
            *n == 7 || *without > plain,
            "{n} days: without the fold it grows: {peaks:?}"
        );
    }
}

/// A restart keeps the rows of a group with a record only where the record that they hold is the
/// one that the projection keeps now: a record that differs is written again.
#[test]
fn a_restart_writes_again_a_group_whose_record_differs() {
    let mut pair = durable::Pair::new();
    for (day, texts) in durable::durable_log(4, 1).iter().enumerate() {
        pair.take(texts);
        pair.fold(at(i64::try_from(day).expect("a day") + 1, 0));
    }
    pair.fold(at(6, 0));
    let mark = mark("build-1");
    let reader = pair.store.reader();
    let group = (pair.rows.group_under(&mark, run(1)))
        .expect("the rows read")
        .expect("the run folded");
    let found = (pair.rows.found(&Key::Run(run(1))))
        .expect("the rows read")
        .into_iter()
        .find(|found| found.group == run(1))
        .expect("the run is found");
    let key = record_key("durable", run(1));
    let held = (pair.rows.row(&mark, RECORDS, &key))
        .expect("the rows read")
        .and_then(|row| row.data)
        .expect("the run keeps a record");
    let all = NonZeroUsize::new(usize::MAX).expect("not zero");
    let mut kept: Vec<Row> = Vec::new();
    for family in ["spans", "lives"] {
        kept.extend(
            (pair.rows.page(
                &mark,
                family,
                Order::OldestFirst,
                None,
                &Narrow::default(),
                all,
            ))
            .expect("the rows read")
            .into_iter()
            .filter(|row| {
                [
                    Key::Run(run(1)).text(),
                    Key::Agent(durable::agent(1)).text(),
                ]
                .contains(&row.key)
            }),
        );
    }
    let first_line = held.lines().next().expect("a line").to_owned();
    let wrong = held.replacen(&first_line, &format!("{first_line}0"), 1);
    kept.push(Row::record("durable", run(1), wrong.clone()));
    let at_fold = Position::new(reader.store(), found.change, found.check);
    pair.rows
        .fold(&[Folded {
            group,
            mark,
            at: at_fold,
            rows: kept,
        }])
        .expect("the rows in memory are written");
    let mut followers = durable::followers(true);
    let mut pass = Pass::new(&mark, day_hold().before_at(at(6, 0)), &mut pair.rows);
    followers
        .refold(&reader, &mut pass, &mut durable::answers, &mut |_, _| {})
        .expect("the rebuild folds");
    let now = (pair.rows.row(&mark, RECORDS, &key))
        .expect("the rows read")
        .and_then(|row| row.data);
    assert_eq!(
        now,
        Some(held),
        "a record that differs from the projection's is written again"
    );
}

/// How many runs a rebuild looks at over a log of `runs` runs, one an hour, of which every second
/// one ends and the others stand for good, read in pages of ten events. It holds the rebuild to
/// one that never folds and to a peak of memory that is what stands, as before.
fn looked_over(runs: u64) -> usize {
    let mut log = store(600);
    let hour = |n: u64, minute: i64| {
        let start = at(0, 0).unix_millis();
        let n = i64::try_from(n).expect("a small number");
        Timestamp::from_unix_millis(start + n * 3_600_000 + minute * 60_000).expect("a time")
    };
    let mut texts = Vec::new();
    for n in 1..=runs {
        let (of, its) = (Some(run(n)), Some(session(n)));
        texts.push(event(4 * n, hour(n, 0), of, its, "toy.step"));
        texts.push(event(4 * n + 1, hour(n, 1), of, its, "toy.step"));
        if n % 2 == 0 {
            texts.push(event(4 * n + 2, hour(n, 2), of, its, "toy.ended"));
        }
    }
    log.append(texts).expect("the store in memory appends");
    let reader = log.reader();
    let mut rows = MemoryFolds::default();
    let mut rebuilt = followers(true).in_pages(NonZeroUsize::new(10).expect("ten"));
    LOOKED.set(0);
    let done = rebuilt
        .rebuild_folded(
            &reader,
            &SimulatedClock::new(hour(runs + 48, 0)),
            &mut folding(),
            &mark("build-1"),
            &mut rows,
            answers,
        )
        .expect("the rebuild reads");
    let looked = LOOKED.get();
    let ended = usize::try_from(runs / 2).expect("a small number");
    assert_eq!((done.written, done.kept), (ended, 0));
    let again = {
        let mut again = followers(true).in_pages(NonZeroUsize::new(10).expect("ten"));
        again
            .rebuild_folded(
                &reader,
                &SimulatedClock::new(hour(runs + 48, 0)),
                &mut folding(),
                &mark("build-1"),
                &mut rows,
                answers,
            )
            .expect("the rebuild reads")
    };
    assert_eq!((again.written, again.kept), (0, ended), "the rows are kept");
    looked
}

/// A rebuild looks at each group that ended about once, and at every group that stands once, on
/// the last page: the runs that it looks at grow with the log and not with its square. A look at
/// every group after every page made the start of a daemon take minutes on a long log in which
/// many sessions never ended.
#[test]
fn a_rebuild_looks_at_what_may_have_ended_and_not_at_every_group_after_every_page() {
    let (short, long) = (looked_over(200), looked_over(800));
    // Half of the runs ended and are looked at once, and what stands is looked at at the end.
    assert!(short <= 2 * 200, "{short} looks over 200 runs");
    assert!(long <= 2 * 800, "{long} looks over 800 runs");
}

/// What a log of [`late_days`] holds beside its days, each a way in which a group folds later than
/// its end alone says.
#[derive(Clone, Copy, Debug)]
enum Late {
    /// A session goes on after its end: once late in its day, and then with an earlier time.
    GoesOn,
    /// A session of three days ago, whose group folded, is named again.
    ComesBack,
    /// [`Late::ComesBack`], and the first event of the log is dated 400 days ahead of the last day.
    ComesBackAfterOneAhead,
}

/// The texts of [`days`], and the events of `late` in each day.
fn late_days(count: u64, late: Late) -> Vec<String> {
    let mut texts = Vec::new();
    let mut n = 1_000_000;
    let mut more = |texts: &mut Vec<String>, day: u64, hour: i64, of: u64| {
        n += 1;
        let day = i64::try_from(day).expect("a small number");
        let of = Some(session(of));
        texts.push(event(n, at(day, hour), None, of, "toy.step"));
    };
    if matches!(late, Late::ComesBackAfterOneAhead) {
        more(&mut texts, count + 400, 0, 1);
    }
    for (day, of_day) in (0..count).zip(days(count).chunks(16)) {
        texts.extend_from_slice(of_day);
        let first = 100 + day * 4;
        match late {
            Late::GoesOn => {
                more(&mut texts, day, 22, first);
                more(&mut texts, day, 10, first);
            }
            Late::ComesBack | Late::ComesBackAfterOneAhead => {
                if day >= 3 {
                    more(&mut texts, day, 12, first - 12);
                }
            }
        }
    }
    texts
}

/// A group that goes on after its end, or that a later event brings back, folds once the hold has
/// passed its last event, and not on the last page alone, also after an event dated ahead of the
/// clock. So the peak of a rebuild is the same for a log of eight times the days, and the pass
/// forgets what it kept of a group once the group folds.
#[test]
fn the_memory_of_a_rebuild_stays_flat_where_groups_fold_later_than_they_ended() {
    let mark = mark("build-1");
    for late in [Late::GoesOn, Late::ComesBack, Late::ComesBackAfterOneAhead] {
        let mut seen = Vec::new();
        for count in [20, 160] {
            let mut log = store(700 + count);
            log.append(late_days(count, late))
                .expect("the store in memory appends");
            let end = at(i64::try_from(count).expect("a small number"), 0);
            let mut rows = MemoryFolds::default();
            let mut pass = Pass::new(&mark, day_hold().before_at(end), &mut rows);
            pass.hold = Some(day_hold());
            let mut peak = 0;
            sessions_followers(8)
                .refold(
                    &log.reader(),
                    &mut pass,
                    &mut session_answers,
                    &mut |followers, _| peak = peak.max(held(followers)),
                )
                .expect("the rebuild folds");
            seen.push((peak, pass.due.len()));
        }
        assert_eq!(
            seen[0], seen[1],
            "{late:?}: the peak and the keys kept, over 20 and over 160 days"
        );
    }
}
