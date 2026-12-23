//! A start of a daemon keeps the rows of the parts of a durable agent only with those of their
//! rest, for the tree with the activity, the decisions, the times and the costs beside it: these
//! keep nothing of what a folded part leaves, so an agent that stands without its parts would
//! answer short of them, and the next fold would write that.

use hive_testkit::golden::format::GoldenLog;
use serde_json::json;

use super::share::{Shape, answers, daemon};
use super::*;

/// The shape for which the answers of a lead hold its times as well.
const WHOLE: Shape = Shape {
    sessions: 1,
    own: false,
    child: false,
    run_alone: false,
};

/// What is written while the daemon is down, over a lead of four sessions that folded with them:
/// the two between the first and the latest are parts, and those two are of the rest.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Meanwhile {
    Nothing,
    /// The lead goes on in its latest session.
    New,
    /// The lead goes on in its second session, which is a part.
    NewOfPart,
    /// A session by hand goes on from the latest session of the lead, two days after the log went
    /// on elsewhere, so that a start in small pages has kept the lead by then.
    Continued,
    /// Nothing is written, and the rows of one part are gone.
    RowsGone,
}

/// The rows of each folded group, as its fold made them.
type Rows = BTreeMap<RunId, BTreeMap<String, String>>;

/// A daemon that folds as Hive's does: a part folds only in the fold of its rest, whose answers are
/// made before the first part leaves memory, and a rest whose agent holds a session outside the
/// groups of the fold waits. `ended` is what the fold knows of its groups, which a start does not.
struct Hub {
    ended: Vec<Group>,
    made: Rows,
}

impl Hub {
    fn answers(
        &mut self,
        followers: &Followers,
        group: &Group,
        at: Timestamp,
    ) -> Result<BTreeMap<String, String>, StoreError> {
        let tree = of(followers).0;
        let part_of = |group: &Group| {
            (group.sessions.iter())
                .filter_map(|session| tree.run_and_agent(*session))
                .find(|(_, agent)| !group.agents.contains(agent))
        };
        let rest = match part_of(group) {
            Some((_, agent)) => self.ended.iter().find(|rest| rest.agents.contains(&agent)),
            None => Some(group),
        };
        let held = |session: SessionId| {
            (self.ended.iter().chain(rest)).any(|group| group.sessions.contains(&session))
        };
        let whole = rest.is_some_and(|rest| {
            (rest.agents.iter().flat_map(|agent| tree.sessions(*agent)))
                .all(|session| held(session.id))
        });
        let Some(rest) = rest.filter(|_| whole).cloned() else {
            return Err(StoreError::new("a part folds in the fold of its rest"));
        };
        self.made
            .entry(rest.run)
            .or_insert_with(|| answers(followers, Some(&rest), WHOLE, at));
        Ok((self.made.remove(&group.run))
            .unwrap_or_else(|| answers(followers, Some(group), WHOLE, at)))
    }
}

/// A tick of the daemon, which folds what ended a day before.
fn tick(daemon: &mut Daemon, rows: &mut Rows, at: Timestamp) {
    let mut folding = Folding::new(hold(), Duration::from_millis(1).expect("a duration"));
    let mut hub = Hub {
        ended: daemon.followers.ended(folding.before_at(at)),
        made: Rows::new(),
    };
    daemon
        .followers
        .fold(
            &SimulatedClock::new(at),
            &mut folding,
            &mark(),
            &daemon.store.reader(),
            &mut daemon.rows,
            |followers, group| {
                rows.insert(group.run, hub.answers(followers, group, at)?);
                Ok(Vec::new())
            },
        )
        .expect("the rows in memory are written");
}

/// A daemon that starts over the store and the rows of another, in pages of `size` events, with how
/// many groups it kept and wrote.
fn started(
    old: Daemon,
    rows: &mut Rows,
    size: NonZeroUsize,
    at: Timestamp,
) -> (Daemon, [usize; 2]) {
    let mut new = daemon(true);
    (new.store, new.rows) = (old.store, old.rows);
    new.followers = new.followers.in_pages(size);
    let mut hub = Hub {
        ended: Vec::new(),
        made: Rows::new(),
    };
    let done = new
        .followers
        .rebuild_folded(
            &new.store.reader(),
            &SimulatedClock::new(at),
            &mut Folding::new(hold(), Duration::from_millis(1).expect("a duration")),
            &mark(),
            &mut new.rows,
            |followers, group| {
                rows.insert(group.run, hub.answers(followers, group, at)?);
                Ok(Vec::new())
            },
        )
        .expect("the rebuild folds");
    (new, [done.kept, done.written])
}

/// Holds that a daemon answers from its memory and its rows what one that never folds answers, each
/// once.
fn same(folds: &Daemon, rows: &mut Rows, never: &Daemon, note: &str) {
    let at = time(30 * DAY);
    let folded = folds.rows.folded().expect("the rows in memory read");
    rows.retain(|run, _| folded.iter().any(|at| at.group == *run));
    let mut got = answers(&folds.followers, None, WHOLE, at);
    for (key, said) in rows.values().flatten() {
        let twice = got.insert(key.clone(), said.clone());
        assert!(twice.is_none(), "{note}: {key} stands beside its rows");
    }
    let want = answers(&never.followers, None, WHOLE, at);
    for key in got.keys().chain(want.keys()) {
        assert_eq!(got.get(key), want.get(key), "{note}: {key}: {FOLD}");
    }
}

#[test]
fn a_start_keeps_the_sessions_of_an_agent_that_folded_only_with_their_agent() {
    let lead = (run_id(1), agent_id(1));
    for meanwhile in [
        Meanwhile::Nothing,
        Meanwhile::New,
        Meanwhile::NewOfPart,
        Meanwhile::Continued,
        Meanwhile::RowsGone,
    ] {
        for size in [1, 2, 512].map(|size| NonZeroUsize::new(size).expect("not zero")) {
            // What was written while the daemon was down is within the hold of the first start, and
            // before that of the second.
            for start in [11 * DAY, 14 * DAY] {
                let note = format!("{meanwhile:?}, in pages of {size}, a start at {start}");
                let mut log = Log::new();
                log.run(10, lead.0, "lead");
                log.agent(10, lead, None, "lead", Hosting::OwnSession);
                let mut sessions = Vec::new();
                for day in 0..4 {
                    let session = log.named(day * DAY + 100, lead, &format!("lead-{day}"), false);
                    sessions.push(session);
                    let of = (lead.0, lead.1, session);
                    log.turn(day * DAY + 110, of);
                    log.call(day * DAY + 120, of);
                    log.ended(day * DAY + 200, lead, session);
                }
                log.finished(4 * DAY, lead);
                log.run_ended(4 * DAY + 1, lead.0, RunOutcome::Met);
                let (mut folds, mut never) = (daemon(true), daemon(false));
                let mut rows = Rows::new();
                give(&mut folds, &log.texts, false);
                give(&mut never, &log.texts, false);
                tick(&mut folds, &mut rows, time(8 * DAY));
                assert_eq!(rows.len(), 3, "{note}: two parts and their rest");
                same(&folds, &mut rows, &never, &note);

                let from = log.texts.len();
                match meanwhile {
                    Meanwhile::Nothing => {}
                    Meanwhile::New => log.call(10 * DAY, (lead.0, lead.1, sessions[3])),
                    Meanwhile::NewOfPart => log.call(10 * DAY, (lead.0, lead.1, sessions[1])),
                    Meanwhile::Continued => {
                        log.by_hand(8 * DAY, "elsewhere");
                        let later = log.by_hand(10 * DAY, "later");
                        let lineage = on(None, None, Some(&[(DerivedHow::Resumed, "lead-3")]));
                        log.report(10 * DAY + 1, later, Source::Hook, lineage);
                    }
                    Meanwhile::RowsGone => {
                        let part = RunId::derived(sessions[1]);
                        assert!(rows.contains_key(&part), "{note}: a part folded");
                        folds.rows.unfold(&[part]).expect("the rows go");
                    }
                }
                let more = log.texts[from..].to_vec();
                folds.store.append(more.clone()).expect("appends");
                give(&mut never, &more, false);

                let (mut folds, done) = started(folds, &mut rows, size, time(start));
                same(&folds, &mut rows, &never, &format!("{note}, after it"));
                if meanwhile == Meanwhile::Nothing {
                    assert_eq!(done, [3, 0], "{note}: all is kept");
                }
                tick(&mut folds, &mut rows, time(start + 3_600));
                same(&folds, &mut rows, &never, &format!("{note}, after a tick"));
                tick(&mut folds, &mut rows, time(20 * DAY));
                same(
                    &folds,
                    &mut rows,
                    &never,
                    &format!("{note}, after the last tick"),
                );
                let (folds, [_, written]) = started(folds, &mut rows, size, time(21 * DAY));
                same(
                    &folds,
                    &mut rows,
                    &never,
                    &format!("{note}, after a further start"),
                );
                assert_eq!(written, 0, "{note}: what holds is kept");
            }
        }
    }
}

/// A lead of two sessions folded with both, and none of them is a part. While the daemon is down a
/// session by hand that resumed the first of them is written, which was opened and ended between the
/// two. It is now a part of the lead, and its events name its own run alone, so neither the log of
/// the lead nor what the rows recorded of it says that it came: the start writes the lead again
/// since it holds a part of it, and keeps no answer that is short of it.
#[test]
fn a_start_writes_again_an_agent_that_a_session_by_hand_joined_between_its_sessions() {
    let lead = (run_id(1), agent_id(1));
    for size in [1, 7, 512].map(|size| NonZeroUsize::new(size).expect("not zero")) {
        let mut log = Log::new();
        log.run(10, lead.0, "lead");
        log.agent(10, lead, None, "lead", Hosting::OwnSession);
        for (index, day) in [2, 5].into_iter().enumerate() {
            let session = log.named(day * DAY + 100, lead, &format!("lead-{index}"), false);
            let of = (lead.0, lead.1, session);
            log.turn(day * DAY + 110, of);
            log.call(day * DAY + 120, of);
            log.ended(day * DAY + 200, lead, session);
        }
        log.finished(5 * DAY + 300, lead);
        log.run_ended(5 * DAY + 301, lead.0, RunOutcome::Met);
        let (mut folds, mut never) = (daemon(true), daemon(false));
        let mut rows = Rows::new();
        give(&mut folds, &log.texts, false);
        give(&mut never, &log.texts, false);
        tick(&mut folds, &mut rows, time(8 * DAY));
        assert_eq!(rows.len(), 1, "the lead folds whole");

        let from = log.texts.len();
        let joined = log.by_hand(3 * DAY, "by-hand");
        let lineage = on(None, None, Some(&[(DerivedHow::Resumed, "lead-0")]));
        log.report(3 * DAY + 1, joined, Source::Hook, lineage);
        log.turn(3 * DAY + 10, joined);
        log.call(3 * DAY + 20, joined);
        log.end(3 * DAY + 300, joined, EndCause::Closed {}, Source::Hook);
        log.finished(3 * DAY + 301, (joined.0, joined.1));
        log.run_ended(3 * DAY + 302, joined.0, RunOutcome::Met);
        let more = log.texts[from..].to_vec();
        folds.store.append(more.clone()).expect("appends");
        give(&mut never, &more, false);

        let note = |when: &str| format!("in pages of {size}, {when}");
        let (mut folds, _) = started(folds, &mut rows, size, time(12 * DAY));
        same(&folds, &mut rows, &never, &note("after the start"));
        tick(&mut folds, &mut rows, time(12 * DAY + 3_600));
        same(&folds, &mut rows, &never, &note("after a tick"));
        let (folds, [_, written]) = started(folds, &mut rows, size, time(21 * DAY));
        same(&folds, &mut rows, &never, &note("after a further start"));
        assert_eq!(written, 0, "{}", note("what holds is kept"));
    }
}

/// The largest golden log, whose sessions fold as parts of their agents: a new event of the run
/// alone comes while the daemon is down, and the start keeps none of these sessions without its
/// agent. Each answer is that of projections that never fold after the start, after the first tick,
/// after a further start and after a tick past the hold.
#[test]
fn a_start_after_an_event_of_the_run_of_a_golden_log_keeps_none_of_its_sessions_alone() {
    let folder = hive_testkit::golden::logs().join("ep-7");
    let mut texts = GoldenLog::read(&folder)
        .unwrap_or_else(|why| panic!("{why}"))
        .texts;
    let (mut starts, mut runs) = (Vec::<Ids>::new(), Vec::<RunId>::new());
    let mut last = Timestamp::MIN;
    for event in texts.iter().filter_map(|text| event_of(text)) {
        last = last.max(event.at);
        match (&event.data, event.run, event.agent, event.session) {
            (Data::SessionStarted(_), Some(run), Some(agent), Some(session)) => {
                starts.push((run, agent, session));
            }
            (Data::RunStarted(_), Some(run), _, _) => runs.push(run),
            _ => {}
        }
    }
    let last = (last.unix_millis() - time(0).unix_millis()) / 1000;
    let base = u64::try_from(last).expect("a time after the first") + 1;
    let mut log = Log::new();
    for ids in &starts {
        log.end(base, *ids, EndCause::Closed {}, Source::Hook);
    }
    for run in &runs {
        log.run_ended(base + 3_600, *run, RunOutcome::Closed);
    }
    texts.append(&mut log.texts);
    let (mut folds, mut never) = (daemon(true), daemon(false));
    let mut rows = Rows::new();
    give(&mut folds, &texts, false);
    give(&mut never, &texts, false);
    tick(&mut folds, &mut rows, time(base + 2 * DAY));
    let parts = rows.len();
    same(&folds, &mut rows, &never, "after the fold");
    assert!(parts > 10, "the sessions fold as parts: {parts}");

    // An event of the run of the most sessions, of a kind that this build does not read.
    let of = |run: &RunId| starts.iter().filter(|(of, _, _)| of == run).count();
    let run = (runs.iter().copied()).max_by_key(of).expect("a run");
    log.run_ended(base + 2 * DAY, run, RunOutcome::Closed);
    let mut late: serde_json::Value =
        serde_json::from_str(&log.texts.pop().expect("an event")).expect("a line");
    late["kind"] = json!("later.thing");
    late["actor"] = json!(null);
    let late = [late.to_string()];
    assert!(event_of(&late[0]).is_none(), "{late:?}");
    folds.store.append(late.to_vec()).expect("appends");
    give(&mut never, &late, false);

    let size = NonZeroUsize::new(512).expect("not zero");
    let hour = |hours: u64| time(base + 2 * DAY + hours * 3_600);
    let (mut folds, _) = started(folds, &mut rows, size, hour(1));
    same(&folds, &mut rows, &never, "after the start");
    tick(&mut folds, &mut rows, hour(2));
    same(&folds, &mut rows, &never, "after the first tick");
    let (mut folds, _) = started(folds, &mut rows, size, hour(3));
    same(&folds, &mut rows, &never, "after a further start");
    tick(&mut folds, &mut rows, hour(48));
    same(&folds, &mut rows, &never, "after the last tick");
}
