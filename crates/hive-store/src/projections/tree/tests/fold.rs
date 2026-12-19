//! The fold of the tree, the activity and the decisions (`tree::fold`): a group that ended past
//! the hold leaves memory, one that has not stays, a late event brings its group back, and every
//! answer equals that of projections that never fold.

use std::num::NonZeroUsize;
use std::path::PathBuf;

use hive_core::event::needs;
use hive_testkit::golden::format::GoldenLog;

use super::*;
use crate::log::fold::{
    FoldedRead as _, FoldedWrite as _, Folding, Group, Key, Mark, MemoryFolds, Narrow, Order,
    Parted as _, Place as Spot, Row,
};
use crate::log::follow::Followers;
use crate::projections::tree::decisions::Decisions;

/// Where the fold of the tree is made.
const FOLD: &str = "crates/hive-store/src/projections/tree/fold.rs";

/// One day, in seconds of the tests.
const DAY: u64 = 86_400;

/// The family of the rows of these tests: the answers of one run.
const RUNS: &str = "run";

/// How many events the hub of these tests takes in one batch of a golden log.
const BATCH: usize = 50;

fn mark() -> Mark {
    Mark::of("test", "prices", "UTC", &[("tree", 2)], &[0; 32])
}

fn hold() -> Duration {
    Duration::from_millis(DAY * 1000).expect("a duration")
}

/// The event of a text, where this build reads it.
fn event_of(text: &str) -> Option<Event> {
    let raw = serde_json::value::RawValue::from_string(text.to_owned()).ok()?;
    match ReadEvent::from_text(raw).ok()? {
        ReadEvent::Read(event) => Some(*event),
        _ => None,
    }
}

/// The tree, the activity and the decisions, followed: parted, so that they fold, or not.
fn followers(parted: bool) -> Followers {
    let mut followers = Followers::new();
    let added = if parted {
        followers
            .add_parted(Tree::default())
            .and_then(|()| followers.add_parted(Activity::default()))
            .and_then(|()| followers.add_parted(Decisions::default()))
    } else {
        followers
            .add(Tree::default())
            .and_then(|()| followers.add(Activity::default()))
            .and_then(|()| followers.add(Decisions::default()))
    };
    added.expect("each projection is added once");
    followers
}

fn of(followers: &Followers) -> (&Tree, &Activity, &Decisions) {
    (
        followers.get::<Tree>().expect("the tree"),
        followers.get::<Activity>().expect("the activity"),
        followers.get::<Decisions>().expect("the decisions"),
    )
}

/// How many entries the tree, the activity and the decisions hold.
fn held(followers: &Followers) -> [usize; 3] {
    let (tree, activity, decisions) = of(followers);
    [tree.held(), activity.held(), decisions.held()]
}

/// What the three answer of a run that no other absorbed, as a row of a folded group holds it:
/// the run and the runs absorbed into it, each agent in the order of the tree with its start, its
/// end and the agent it stands as, and each session of each with its record, its states, its
/// placements, what it continues, the session of its id of the harness, and its decisions.
fn answers(followers: &Followers, run: RunId, at: Timestamp) -> String {
    let (tree, activity, decisions) = of(followers);
    let online = Online {
        after_report: Duration::from_millis(3_600_000).expect("an hour"),
        here: None,
    };
    let mut out = format!("{:?} {:?}\n", tree.run(run), tree.runs_absorbed_into(run));
    for node in tree.agents(run) {
        let agent = node.agent.id;
        out.push_str(&format!(
            "{node:?} {:?} {:?} {:?}\n",
            tree.started_at(agent),
            tree.end(agent),
            tree.joined(agent)
        ));
        for session in tree.sessions(agent) {
            let id = session.id;
            let stating = session
                .harness_id
                .as_ref()
                .map(|harness_id| tree.session_of(session.placement.harness(), harness_id));
            let decided: Vec<&decisions::Decision> = decisions
                .newest_first()
                .into_iter()
                .filter(|decision| decision.session == id)
                .collect();
            out.push_str(&format!(
                "  {session:?} {:?} {:?} {:?} {:?} {:?} {:?} {stating:?} {decided:?}\n",
                tree.state(id, activity, at, online),
                tree.states(id, activity),
                tree.placements(id),
                tree.continues(id),
                tree.run_and_agent(id),
                tree.host(agent).map(|host| host.id),
            ));
        }
    }
    out
}

/// The answers of every run that memory holds, by run.
fn standing(followers: &Followers, at: Timestamp) -> BTreeMap<RunId, String> {
    of(followers)
        .0
        .runs()
        .iter()
        .map(|run| (run.id, answers(followers, run.id, at)))
        .collect()
}

/// The rows of a group as it folds: the answers of each of its runs that no other absorbed.
fn rows_of(followers: &Followers, group: &Group, at: Timestamp) -> Vec<Row> {
    let tree = of(followers).0;
    group
        .runs
        .iter()
        .filter(|run| tree.run(**run).is_some_and(|record| record.id == **run))
        .map(|run| {
            let place = Spot {
                at: None,
                id: Uuid::from_bytes(*run.as_bytes()),
            };
            let mut row = Row::new(RUNS, run.to_string(), place);
            row.run = Some(*run);
            row.data = Some(answers(followers, *run, at));
            row
        })
        .collect()
}

/// A daemon of the three, with its store and its rows.
struct Daemon {
    store: MemoryStore,
    followers: Followers,
    rows: MemoryFolds,
    /// How many groups came back.
    back: usize,
    /// How many groups folded.
    folded: usize,
}

impl Daemon {
    fn new(parted: bool) -> Self {
        Self {
            store: store(),
            followers: followers(parted),
            rows: MemoryFolds::default(),
            back: 0,
            folded: 0,
        }
    }

    /// Takes a batch as the hub does: it brings back each group that an event of the batch
    /// names, appends the batch, catches up with the net of the fold, and removes the rows of each
    /// group that came back.
    fn take(&mut self, texts: &[String]) {
        let tree = of(&self.followers).0;
        let keys: BTreeSet<Key> = texts
            .iter()
            .filter_map(|text| event_of(text))
            .flat_map(|event| tree.named(&event))
            .collect();
        let keys: Vec<Key> = keys.into_iter().collect();
        let mut back = self
            .followers
            .back(&self.store.reader(), &self.rows, &keys)
            .expect("the store in memory reads");
        self.store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let caught = self
            .followers
            .catch_up_folded(&self.store.reader(), &self.rows)
            .expect("the store in memory reads");
        back.extend(caught.back);
        self.rows
            .unfold(&back)
            .expect("the rows in memory are removed");
        self.back += back.len();
    }

    /// Takes a batch on a path that passes no keys, as the start pass and `Hub::refold` do: it
    /// appends the batch and catches up with the net of the fold alone.
    fn net(&mut self, texts: &[String]) {
        self.store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let caught = self
            .followers
            .catch_up_folded(&self.store.reader(), &self.rows)
            .expect("the store in memory reads");
        self.rows
            .unfold(&caught.back)
            .expect("the rows in memory are removed");
        self.back += caught.back.len();
    }

    /// Folds every group that ended a hold before `now`, with the answers of its runs as rows.
    fn fold(&mut self, now: Timestamp, hold: Duration) -> Vec<RunId> {
        let clock = SimulatedClock::new(now);
        let mut folding = Folding::new(hold, Duration::from_millis(1).expect("a duration"));
        let folds = self
            .followers
            .fold(
                &clock,
                &mut folding,
                &mark(),
                &self.store.reader(),
                &mut self.rows,
                |followers, group| Ok(rows_of(followers, group, now)),
            )
            .expect("the rows in memory are written");
        assert!(
            folds.failed.is_empty(),
            "no answers fail: {:?}",
            folds.failed
        );
        self.folded += folds.folded.len();
        folds.folded
    }

    /// What the daemon answers of every run: from memory where memory holds the run, and from its
    /// row otherwise. No run is in both.
    fn answers(&self, at: Timestamp) -> BTreeMap<RunId, String> {
        let mut answers = standing(&self.followers, at);
        let all = NonZeroUsize::new(usize::MAX).expect("not zero");
        let rows = self
            .rows
            .page(
                &mark(),
                RUNS,
                Order::OldestFirst,
                None,
                &Narrow::default(),
                all,
            )
            .expect("the rows in memory read");
        for row in rows {
            let run = row.run.expect("a row of a run names it");
            let data = row.data.expect("a row of a run holds its answers");
            assert!(
                answers.insert(run, data).is_none(),
                "the run {run} stands in memory and in the rows: {FOLD}"
            );
        }
        answers
    }

    /// What the three answer of the world: the place of each workspace, the last report of each
    /// node, the sessions whose start is missing but those of a group that `folded` holds, and the
    /// runs to close. A session whose start is missing folds with its group, and is asked for no
    /// more.
    fn world(&self, log: &World, at: Timestamp, folded: &MemoryFolds) -> String {
        let (tree, activity, _) = of(&self.followers);
        let places: Vec<Option<Place>> = log.workspaces.iter().map(|w| tree.place(*w)).collect();
        let reports: Vec<Option<Timestamp>> =
            log.nodes.iter().map(|n| activity.last_report(*n)).collect();
        let unstarted: Vec<SessionId> = activity
            .unstarted()
            .into_iter()
            .filter(|session| {
                (folded.found(&Key::Session(*session))).is_ok_and(|groups| groups.is_empty())
            })
            .collect();
        format!(
            "{places:?}\n{reports:?}\n{unstarted:?}\n{:?}",
            tree.to_close(at)
        )
    }
}

/// The workspaces and the nodes that the events of a log name.
struct World {
    workspaces: BTreeSet<WorkspaceId>,
    nodes: BTreeSet<NodeId>,
}

impl World {
    fn of(texts: &[String]) -> Self {
        let mut world = Self {
            workspaces: BTreeSet::new(),
            nodes: BTreeSet::new(),
        };
        for event in texts.iter().filter_map(|text| event_of(text)) {
            world.nodes.insert(event.node);
            match &event.data {
                Data::SessionStarted(started) => {
                    world.workspaces.insert(started.workspace);
                }
                Data::WorkspaceRecorded(recorded) => {
                    world.workspaces.insert(recorded.workspace);
                }
                _ => {}
            }
        }
        world
    }
}

/// Holds that the daemon that folds answers as the one that never folds, naming the first run
/// whose answers differ.
fn same(folds: &Daemon, never: &Daemon, world: &World, at: Timestamp, when: &str) {
    let (got, want) = (folds.answers(at), never.answers(at));
    let runs: BTreeSet<&RunId> = got.keys().chain(want.keys()).collect();
    for run in runs {
        assert_eq!(
            got.get(run),
            want.get(run),
            "the answers of the run {run} {when} are not those of projections that never fold: {FOLD}"
        );
    }
    assert_eq!(
        folds.world(world, at, &folds.rows),
        never.world(world, at, &folds.rows),
        "the world {when} is not that of projections that never fold: {FOLD}"
    );
}

/// The key of an id that the harness of the tests gave a session.
fn harness_key(id: &str) -> Key {
    let id = ExternalId::from_reported(id).expect("an id");
    Key::Harness(Log::new().harness, id)
}

/// The folders of the golden logs of the kit, the seed log of its mock server among them.
fn golden() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = std::fs::read_dir(hive_testkit::golden::logs())
        .expect("the folder of the golden logs of the kit reads")
        .map(|entry| entry.expect("an entry of the folder of the logs").path())
        .filter(|path| path.is_dir())
        .collect();
    folders.sort();
    folders.push(hive_testkit::mock_api::seed::folder());
    folders
}

/// Every golden log, taken in batches as a hub takes them, with every group that ended before a
/// checkpoint folded at it: at each checkpoint, before and after the fold, the answers of every
/// run and of the world equal those of projections that never fold. The later events of a
/// folded group bring it back, through the net of the catch-up or the keys that an event names.
/// After the last checkpoint, the late events of [`late`] end, fold and bring back every group
/// of the log, and once they have folded again, every run of it has folded: the tree holds the
/// places alone, the activity the last report of each node, and the decisions nothing.
#[test]
fn every_answer_at_each_checkpoint_of_a_golden_log_is_that_of_projections_that_never_fold() {
    let (mut folded, mut back) = (0, 0);
    for folder in golden() {
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let world = World::of(&log.texts);
        let name = folder.display();
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        let mut from = 0;
        for checkpoint in &log.views.checkpoints {
            let until = checkpoint.after as usize;
            for batch in log.texts[from..until].chunks(BATCH) {
                folds.take(batch);
                never.take(batch);
            }
            from = until;
            let at = checkpoint.at;
            same(&folds, &never, &world, at, &format!("of {name} at {until}"));
            folds.fold(at, Duration::ZERO);
            let when = format!("of {name} right after the fold at {until}");
            same(&folds, &never, &world, at, &when);
        }
        let log_of = (&log.texts[..], &*name.to_string());
        late(&log.texts[from..], log_of, (&mut folds, &mut never), &world);
        let (tree, activity, _) = of(&folds.followers);
        assert!(tree.runs().is_empty(), "every run of {name} folded: {FOLD}");
        let mut nodes = world.nodes.clone();
        nodes.insert(Log::new().node);
        let reports = nodes.iter().filter(|n| activity.last_report(**n).is_some());
        assert_eq!(
            held(&folds.followers),
            [tree.world(), reports.count(), 0],
            "once every run of {name} folded, the tree holds the places alone, the activity the \
             last report of each node, and the decisions nothing: {FOLD}"
        );
        folded += folds.folded;
        back += folds.back;
    }
    assert!(
        folded > 0 && back > 0,
        "the golden logs fold groups ({folded}) and bring some back ({back})"
    );
}

/// The late events of a golden log, after the rest of its texts and after its last event: every
/// session ends and every run closes an hour later, and the groups fold; a reading of the status
/// of each session brings its group back, and the groups fold again; every other session is
/// resumed, which takes its end back, and then ends, and the groups fold once more. After each
/// step and each fold, the answers equal those of projections that never fold.
fn late(
    rest: &[String],
    (texts, name): (&[String], &str),
    (folds, never): (&mut Daemon, &mut Daemon),
    world: &World,
) {
    for batch in rest.chunks(BATCH) {
        folds.take(batch);
        never.take(batch);
    }
    let mut starts: Vec<Ids> = Vec::new();
    let mut runs: Vec<RunId> = Vec::new();
    let mut at = Timestamp::MIN;
    for event in texts.iter().filter_map(|text| event_of(text)) {
        at = at.max(event.at);
        match (&event.data, event.run, event.agent, event.session) {
            (Data::SessionStarted(_), Some(run), Some(agent), Some(session)) => {
                starts.push((run, agent, session));
            }
            (Data::RunStarted(_), Some(run), _, _) => runs.push(run),
            _ => {}
        }
    }
    let base = u64::try_from((at.unix_millis() - time(0).unix_millis()) / 1000).unwrap_or(0) + 1;
    let mut log = Log::new();
    let phases: [(u64, &str); 4] = [
        (0, "the ends"),
        (2, "the readings"),
        (4, "the resumes"),
        (6, "the second ends"),
    ];
    for (hour, what) in phases {
        let second = base + hour * 3600;
        let from = log.texts.len();
        match hour {
            0 | 6 => {
                let ended: Vec<&Ids> = starts
                    .iter()
                    .step_by(if hour == 0 { 1 } else { 2 })
                    .collect();
                for ids in ended {
                    log.end(second, *ids, EndCause::Closed {}, Source::Hook);
                }
                for run in &runs {
                    log.run_ended(second + 3600, *run, RunOutcome::Closed);
                }
            }
            2 => starts.iter().for_each(|ids| log.read(second, *ids)),
            _ => starts
                .iter()
                .step_by(2)
                .for_each(|ids| log.resumed(second, *ids, None)),
        }
        take_both(&log, from, folds, never);
        let now = time(second + 3601);
        same(folds, never, world, now, &format!("of {name} after {what}"));
        folds.fold(time(second + 7000), Duration::ZERO);
        same(
            folds,
            never,
            world,
            time(second + 7000),
            &format!("of {name} after {what} and a fold"),
        );
    }
}

/// Gives both daemons the texts of a log from `from` on.
fn take_both(log: &Log, from: usize, folds: &mut Daemon, never: &mut Daemon) {
    folds.take(&log.texts[from..]);
    never.take(&log.texts[from..]);
}

/// A session by hand that ends, and whose run the ingest closes an hour after the end.
fn done(log: &mut Log, second: u64, name: &str, workspace: WorkspaceId) -> Ids {
    let ids = log.by_hand_in(second, name, workspace);
    log.turn(second + 1, ids);
    log.end(second + 2, ids, EndCause::Closed {}, Source::Hook);
    log.run_ended(second + 2 + 3600, ids.0, RunOutcome::Closed);
    ids
}

/// A group that ended past the hold folds, and leaves memory: the three hold what they hold of
/// the groups that stand alone, but for the start that the places keep of the folded one, and
/// hold no key of it. A group within the hold stays.
#[test]
fn a_group_that_ended_past_the_hold_folds_and_its_state_leaves_memory() {
    let mut log = Log::new();
    let (first, other) = (workspace(1), workspace(2));
    log.record(0, first, ("/home/a/one", "/srv/one"));
    log.record(0, other, ("/home/a/two", "/srv/one"));
    let ended = done(&mut log, 10, "ended", first);
    let start = log.texts.len();
    let stays = log.by_hand_in(100, "stays", other);
    log.turn(110, stays);
    let mut alone = log.texts[..2].to_vec();
    alone.extend_from_slice(&log.texts[start..]);

    let mut folds = Daemon::new(true);
    folds.take(&log.texts);
    let before = held(&folds.followers);
    let within = time(12 + 3600 + DAY - 1);
    assert_eq!(
        folds.fold(within, hold()),
        [],
        "a group within the hold stays: {FOLD}"
    );
    assert_eq!(held(&folds.followers), before, "nothing left memory");
    let past = time(12 + 3600 + DAY + 1);
    assert_eq!(
        folds.fold(past, hold()),
        [ended.0],
        "the group that ended past the hold folds: {FOLD}"
    );

    assert_eq!(
        of(&folds.followers)
            .0
            .place(other)
            .map(|place| place.workspace),
        Some(first),
        "the place shows by the earliest start, of the session that folded: {FOLD}"
    );
    let mut only = Daemon::new(true);
    only.take(&alone);
    let [tree, activity, decisions] = held(&only.followers);
    assert_eq!(
        held(&folds.followers),
        [tree + 1, activity, decisions],
        "the three hold what the group that stands holds, and the start that the places keep: {FOLD}"
    );
    let keys = [
        Key::Run(ended.0),
        Key::Agent(ended.1),
        Key::Session(ended.2),
        harness_key("ended"),
    ];
    for key in keys {
        assert!(!folds.followers.holds(&key), "{key:?} left memory: {FOLD}");
    }
}

/// An item of the tests by its number, raised where `tree` says: a permission or a question in a
/// session, or a plan in a run.
fn raise(
    log: &mut Log,
    second: u64,
    tree: (RunId, Option<AgentId>, Option<SessionId>),
    (number, kind): (u8, NeedsYouKind),
) -> NeedsYouId {
    let id = NeedsYouId::new(time(0), random(13, number));
    let item = RaisedItem::new(RaisedItemFields {
        id,
        kind,
        question: BodyRef::try_from(format!("sha256:{}", "ab".repeat(32))).expect("a body"),
        options: Vec::new(),
        recommended: None,
        deadline: None,
    })
    .expect("an item of the test");
    log.push(second, tree, None, item.into());
    id
}

/// The answer of the person to an item, written by Hive with the envelope that `tree` gives.
fn answer(
    log: &mut Log,
    second: u64,
    tree: (RunId, Option<AgentId>, Option<SessionId>),
    item: NeedsYouId,
) {
    let data = needs::Answered {
        item,
        choice: None,
        text: Some(BodyRef::try_from(format!("sha256:{}", "cd".repeat(32))).expect("a body")),
    };
    let person = Actor::Person { person: log.person };
    log.push(second, tree, Some(person), data.into());
}

/// An event of no run that Hive writes at the level of the installation, as an item of no run and
/// its answer.
fn of_no_run(log: &mut Log, second: u64, actor: Option<Actor>, data: Data) {
    log.made += 1;
    let at = time(second);
    let fields = EventFields {
        id: EventId::new(at, wide(7, log.made)),
        at,
        node: log.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor,
        data,
    };
    let event = Event::new(fields).expect("the event keeps the rules of its kind");
    log.texts
        .push(serde_json::to_string(&event).expect("an event is written as JSON"));
}

/// The answer of the person to an item, written by Hive at the level of the installation: its
/// envelope names neither a session nor a run.
fn answer_of_no_run(log: &mut Log, second: u64, item: NeedsYouId) {
    let data = needs::Answered {
        item,
        choice: None,
        text: Some(BodyRef::try_from(format!("sha256:{}", "cd".repeat(32))).expect("a body")),
    };
    let person = Actor::Person { person: log.person };
    of_no_run(log, second, Some(person), data.into());
}

/// A limit seen while nothing runs, by its number: an item of no run, raised and answered at the
/// level of the installation, as the seed log of the mock server holds one.
fn limit(log: &mut Log, second: u64, number: u8) {
    let id = NeedsYouId::new(time(0), random(15, number));
    let item = RaisedItem::new(RaisedItemFields {
        id,
        kind: NeedsYouKind::Limit {
            used_up: None,
            move_to: None,
            window: None,
        },
        question: BodyRef::try_from(format!("sha256:{}", "ef".repeat(32))).expect("a body"),
        options: Vec::new(),
        recommended: None,
        deadline: None,
    })
    .expect("an item of the test");
    of_no_run(log, second, None, item.into());
    answer_of_no_run(log, second + 1, id);
}

/// A run that Hive made, by its number: its lead and a worker each in a session of their own, a
/// permission item raised in the session of the lead and answered there, as the `permission`
/// golden log does, and a plan of the run answered at the run. Each session ends, each agent
/// finishes and the run ends.
fn made(log: &mut Log, second: u64, number: u8) -> RunId {
    let run = run_id(100 + number);
    let (lead, worker) = (agent_id(100 + number), agent_id(150 + number));
    log.run(second, run, "made");
    log.agent(second, (run, lead), None, "lead", Hosting::OwnSession);
    let session = log.named(second + 1, (run, lead), &format!("made-{number}"), true);
    log.agent(
        second + 2,
        (run, worker),
        Some(lead),
        "developer",
        Hosting::OwnSession,
    );
    let working = session_id(100 + number);
    log.session(second + 2, (run, worker), working);
    let request = EventId::new(time(second), random(14, number));
    let at_lead = (run, Some(lead), Some(session));
    let permission = NeedsYouKind::Permission { request };
    let item = raise(log, second + 3, at_lead, (number, permission));
    answer(log, second + 4, at_lead, item);
    let plan = (100 + number, NeedsYouKind::Plan {});
    let item = raise(log, second + 5, (run, None, None), plan);
    answer(log, second + 6, (run, None, None), item);
    log.ended(second + 7, (run, worker), working);
    log.finished(second + 7, (run, worker));
    log.ended(second + 8, (run, lead), session);
    log.finished(second + 8, (run, lead));
    log.run_ended(second + 9, run, RunOutcome::Met);
    run
}

/// A play of days: each day, a session by hand that takes a turn, ends and whose run closes an
/// hour later, with a decision for it, in one workspace; a run that Hive made with a worker, a
/// permission item and a plan of the run answered ([`made`]); a limit of no run answered at the
/// level of the installation ([`limit`]); and a fold at the end of the day. The three hold no
/// more on the seventh day than on the second.
#[test]
fn the_three_hold_no_more_on_the_seventh_day_than_on_the_second() {
    let mut log = Log::new();
    let mut folds = Daemon::new(true);
    let mut counts = Vec::new();
    for day in 0..7 {
        let from = log.texts.len();
        let second = day * DAY + 100;
        let ids = done(&mut log, second, &format!("day-{day}"), workspace(1));
        let chosen = log.chosen(None, None, "model-one");
        log.decided(second, ids, chosen, Level::Shadow);
        made(&mut log, second, u8::try_from(day).expect("a day"));
        limit(&mut log, second + 20, u8::try_from(day).expect("a day"));
        folds.take(&log.texts[from..]);
        folds.fold(time((day + 1) * DAY - 1), hold());
        counts.push(held(&folds.followers));
    }
    assert_eq!(
        counts[6], counts[1],
        "the three hold as much on the seventh day as on the second: {FOLD}"
    );
    assert_eq!(
        folds.folded, 12,
        "each day but the first folds the two groups of the day before"
    );
}

/// T137: an installation where only limits come, one raised and answered a day at the level of the
/// installation while nothing runs, for sixty days of the hub's clock, with a fold at the end of
/// each day. No group ever folds, and the end of each fold forgets the answers of the limits all
/// the same: the three hold no more on the sixtieth day than on the seventh, and at each day,
/// before and after its fold, they answer as projections that never fold.
#[test]
fn where_only_limits_come_the_three_hold_no_more_on_the_sixtieth_day_than_on_the_seventh() {
    let mut log = Log::new();
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    let mut counts = Vec::new();
    for day in 0..60 {
        let from = log.texts.len();
        limit(&mut log, day * DAY + 100, u8::try_from(day).expect("a day"));
        take_both(&log, from, &mut folds, &mut never);
        let (world, at) = (World::of(&log.texts), time((day + 1) * DAY - 1));
        same(
            &folds,
            &never,
            &world,
            at,
            &format!("before the fold of the day {day}"),
        );
        assert_eq!(
            folds.fold(at, hold()),
            [],
            "nothing runs, so no group folds"
        );
        same(
            &folds,
            &never,
            &world,
            at,
            &format!("after the fold of the day {day}"),
        );
        counts.push(held(&folds.followers));
    }
    assert_eq!(folds.folded, 0, "no group folds in sixty days");
    assert_eq!(
        counts[59], counts[6],
        "the three hold as much on the sixtieth day as on the seventh: {FOLD}"
    );
    assert!(
        counts.iter().all(|count| count[1] == 0),
        "the activity holds nothing of a limit after the fold of its day: {counts:?}: {FOLD}"
    );
}

/// An answer whose envelope names neither a session nor a run is of no group. Where no question
/// in memory asks its item, as for a limit of no run, the next fold that forgets a group forgets
/// it; where a session that stands asked its item as a question, it stays, and moves that session
/// as it moves it in projections that never fold.
#[test]
fn an_answer_of_no_group_leaves_memory_at_a_fold_once_no_question_asks_its_item() {
    let mut log = Log::new();
    let (first, other) = (workspace(1), workspace(2));
    log.record(0, first, ("/home/a/one", "/srv/one"));
    log.record(0, other, ("/home/a/two", "/srv/one"));
    let ended = done(&mut log, 10, "ended", first);
    let start = log.texts.len();
    let stays = log.by_hand_in(100, "stays", other);
    log.turn(110, stays);
    let at_stays = (stays.0, Some(stays.1), Some(stays.2));
    let question = raise(&mut log, 120, at_stays, (1, NeedsYouKind::Question {}));
    answer_of_no_run(&mut log, 130, question);
    let mut alone = log.texts[..2].to_vec();
    alone.extend_from_slice(&log.texts[start..]);
    limit(&mut log, 140, 2);

    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    take_both(&log, 0, &mut folds, &mut never);
    let past = time(12 + 3600 + DAY + 1);
    assert_eq!(
        folds.fold(past, hold()),
        [ended.0],
        "the group that ended past the hold folds: {FOLD}"
    );
    assert_eq!(
        of(&folds.followers).1.moved(stays.2),
        of(&never.followers).1.moved(stays.2),
        "the answer to the question of a session that stands still moves it: {FOLD}"
    );
    let mut only = Daemon::new(true);
    only.take(&alone);
    let [tree, activity, decisions] = held(&only.followers);
    assert_eq!(
        held(&folds.followers),
        [tree + 1, activity, decisions],
        "the activity holds the answer to the question that stands and nothing of the limit: {FOLD}"
    );
}

/// The end of an agent whose start never comes names its run (`ends_in`), and folds with it.
#[test]
fn the_end_of_an_agent_whose_start_never_comes_folds_with_its_run() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    let unseen = agent_id(5);
    log.finished(11, (ended.0, unseen));
    let mut folds = Daemon::new(true);
    folds.take(&log.texts);
    assert!(folds.followers.holds(&Key::Agent(unseen)));
    assert_eq!(folds.fold(time(2 * DAY), hold()), [ended.0]);
    assert!(
        !folds.followers.holds(&Key::Agent(unseen)),
        "the end of the agent folded with its run: {FOLD}"
    );
    let tree = of(&folds.followers).0;
    assert_eq!(tree.held(), tree.world(), "{FOLD}");
}

/// A session whose start never comes, and a session whose agent's start never comes, fold with
/// the run that the envelopes of their events name: nothing of either stays in memory, the
/// answers equal those of projections that never fold, and a later event of the first brings its
/// group back.
#[test]
fn a_session_that_no_start_reaches_folds_with_its_run() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    let missed: Ids = (ended.0, ended.1, session_id(5));
    log.turn(11, missed);
    log.read(12, missed);
    let made: Ids = (run_id(6), agent_id(6), session_id(6));
    log.run(10, made.0, "made");
    log.session(11, (made.0, made.1), made.2);
    log.turn(12, made);
    log.end(13, made, EndCause::Closed {}, Source::Hook);
    log.run_ended(14, made.0, RunOutcome::Met);
    let world = World::of(&log.texts);
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    take_both(&log, 0, &mut folds, &mut never);
    let mut folded = folds.fold(time(2 * DAY), hold());
    folded.sort();
    let mut both = vec![ended.0, made.0];
    both.sort();
    assert_eq!(folded, both, "{FOLD}");
    for key in [
        Key::Session(missed.2),
        Key::Session(made.2),
        Key::Agent(made.1),
    ] {
        assert!(
            !folds.followers.holds(&key),
            "{key:?} folded with its run: {FOLD}"
        );
    }
    let (tree, activity, _) = of(&folds.followers);
    let reports = usize::from(activity.last_report(log.node).is_some());
    assert_eq!(held(&folds.followers), [tree.world(), reports, 0], "{FOLD}");
    same(&folds, &never, &world, time(2 * DAY), "after the fold");

    let from = log.texts.len();
    log.turn(2 * DAY + 10, missed);
    folds.net(&log.texts[from..]);
    never.net(&log.texts[from..]);
    assert_eq!(folds.back, 1, "the turn brought its group back: {FOLD}");
    same(
        &folds,
        &never,
        &world,
        time(2 * DAY + 20),
        "after a later turn",
    );
}

/// A session whose lineage names an id that no session stated yet waits on it (`wants`), and the
/// id, with its harness, is a key of its group, which the same id of another harness is not. A
/// session that states the id, which started before it but arrives after it folded, brings back
/// every group that the key finds, and joins it, as in projections that never fold.
#[test]
fn a_session_that_states_an_id_that_a_folded_lineage_waits_on_brings_its_group_back() {
    for hub in [true, false] {
        let mut log = Log::new();
        let second = log.by_hand(10, "second");
        let resumed = [(DerivedHow::Resumed, "first")];
        log.report(11, second, Source::Hook, on(None, None, Some(&resumed)));
        log.end(12, second, EndCause::Closed {}, Source::Hook);
        log.run_ended(12 + 3600, second.0, RunOutcome::Closed);
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        take_both(&log, 0, &mut folds, &mut never);
        assert!(
            folds.followers.holds(&harness_key("first")),
            "the tree holds the id that a lineage waits on: {FOLD}"
        );
        let other: HarnessName = "other-harness".parse().expect("a name");
        let elsewhere = Key::Harness(other, ExternalId::from_reported("second").expect("an id"));
        assert!(
            !folds.followers.holds(&elsewhere),
            "an id of another harness is another key: {FOLD}"
        );
        assert_eq!(folds.fold(time(2 * DAY), hold()), [second.0]);
        assert!(!folds.followers.holds(&harness_key("first")));

        let from = log.texts.len();
        let first = log.by_hand(0, "first");
        log.end(5, first, EndCause::Closed {}, Source::Hook);
        if hub {
            take_both(&log, from, &mut folds, &mut never);
        } else {
            folds.net(&log.texts[from..]);
            never.net(&log.texts[from..]);
        }
        assert_eq!(folds.back, 1, "the id brought the group back: {FOLD}");
        assert_eq!(
            folds
                .rows
                .found(&harness_key("first"))
                .expect("the rows read"),
            [],
            "every group that the key finds came back: {FOLD}"
        );
        let tree = of(&folds.followers).0;
        assert_eq!(tree.continues(second.2), Some(first.2), "the second joins");
        let world = World::of(&log.texts);
        same(
            &folds,
            &never,
            &world,
            time(2 * DAY + 10),
            "after the first came",
        );
    }
}

/// A run with a session that has no end stands, however long after the end of the run; once the
/// session ends, the group folds a hold after it.
#[test]
fn a_run_with_a_session_that_has_no_end_stands() {
    let mut log = Log::new();
    let ids: Ids = (run_id(1), agent_id(1), session_id(1));
    log.run(0, ids.0, "made");
    log.agent(0, (ids.0, ids.1), None, "lead", Hosting::OwnSession);
    log.session(1, (ids.0, ids.1), ids.2);
    log.run_ended(10, ids.0, RunOutcome::Met);
    let mut folds = Daemon::new(true);
    folds.take(&log.texts);
    assert!(
        of(&folds.followers)
            .0
            .run(ids.0)
            .is_some_and(|run| run.end.is_some()),
        "the run ended"
    );
    assert_eq!(
        folds.fold(time(30 * DAY), hold()),
        [],
        "a run whose session has no end stands: {FOLD}"
    );
    let from = log.texts.len();
    log.end(40 * DAY, ids, EndCause::Closed {}, Source::Hook);
    folds.take(&log.texts[from..]);
    assert_eq!(folds.fold(time(41 * DAY - 1), hold()), []);
    assert_eq!(folds.fold(time(41 * DAY + 1), hold()), [ids.0]);
}

/// A late event of a folded group brings the group back from the log, before it is taken: a
/// reading of the status, which names the session, and then a resume that takes its end back.
/// After each, every answer equals that of projections that never fold, and the group folds
/// again once it ended a hold before.
#[test]
fn a_late_event_brings_its_group_back_and_the_group_folds_again() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    let chosen = log.chosen(None, None, "model-one");
    log.decided(11, ended, chosen, Level::Shadow);
    log.by_hand_in(100, "stays", workspace(1));
    let world = World::of(&log.texts);
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    take_both(&log, 0, &mut folds, &mut never);
    assert_eq!(folds.fold(time(2 * DAY), hold()), [ended.0]);
    same(&folds, &never, &world, time(2 * DAY), "after the fold");

    let from = log.texts.len();
    log.read(2 * DAY + 10, ended);
    take_both(&log, from, &mut folds, &mut never);
    assert_eq!(folds.back, 1, "the reading brought the group back: {FOLD}");
    assert!(folds.followers.holds(&Key::Session(ended.2)));
    same(
        &folds,
        &never,
        &world,
        time(2 * DAY + 20),
        "after a reading",
    );
    assert_eq!(
        folds.fold(time(2 * DAY + 30), hold()),
        [ended.0],
        "the group folds again: its ends and its last event are a hold old: {FOLD}"
    );

    let from = log.texts.len();
    log.resumed(3 * DAY, ended, None);
    log.turn(3 * DAY + 1, ended);
    take_both(&log, from, &mut folds, &mut never);
    assert_eq!(folds.back, 2, "the resume brought the group back: {FOLD}");
    same(&folds, &never, &world, time(3 * DAY + 2), "after a resume");
    assert_eq!(
        folds.fold(time(5 * DAY), hold()),
        [],
        "the resumed session has no end"
    );
    let from = log.texts.len();
    log.end(5 * DAY, ended, EndCause::Closed {}, Source::Hook);
    log.run_ended(5 * DAY + 3600, ended.0, RunOutcome::Closed);
    take_both(&log, from, &mut folds, &mut never);
    same(
        &folds,
        &never,
        &world,
        time(5 * DAY + 3601),
        "after the second end",
    );
    assert_eq!(folds.fold(time(7 * DAY), hold()), [ended.0]);
    same(
        &folds,
        &never,
        &world,
        time(7 * DAY),
        "after the second fold",
    );
}

/// On a path that passes no keys, as the start pass and `Hub::refold` do, the net of the catch-up
/// takes the keys that the tree names (`Parted::names`): a later session that states the id of
/// the harness of a folded session, and one whose lineage names it, each bring the folded group
/// back, and the answers equal those of projections that never fold.
#[test]
fn a_later_session_that_states_or_names_a_folded_id_brings_its_group_back_without_the_hub() {
    for lineage in [false, true] {
        let mut log = Log::new();
        let ended = done(&mut log, 10, "ended", workspace(1));
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        folds.net(&log.texts);
        never.net(&log.texts);
        assert_eq!(folds.fold(time(2 * DAY), hold()), [ended.0]);

        let from = log.texts.len();
        let later = if lineage {
            let later = log.by_hand(2 * DAY + 10, "later");
            let named = [(DerivedHow::Resumed, "ended")];
            log.report(
                2 * DAY + 11,
                later,
                Source::Hook,
                on(None, None, Some(&named)),
            );
            later
        } else {
            let made: Ids = (run_id(9), agent_id(9), session_id(9));
            log.run(2 * DAY + 10, made.0, "made");
            log.agent(
                2 * DAY + 10,
                (made.0, made.1),
                None,
                "lead",
                Hosting::OwnSession,
            );
            let stating = log.named(2 * DAY + 11, (made.0, made.1), "ended", true);
            (made.0, made.1, stating)
        };
        folds.net(&log.texts[from..]);
        never.net(&log.texts[from..]);
        let how = if lineage { "names" } else { "states" };
        assert_eq!(
            folds.back, 1,
            "a later session that {how} the folded id brought its group back: {FOLD}"
        );
        let group = of(&folds.followers)
            .0
            .group(later.0)
            .expect("the run stands");
        assert!(group.sessions.contains(&ended.2), "one group again: {FOLD}");
        let world = World::of(&log.texts);
        same(
            &folds,
            &never,
            &world,
            time(2 * DAY + 12),
            &format!("after a session that {how} it"),
        );
    }
}

/// A session whose lineage names the id of the harness of a folded session joins it: the key of
/// that id brings the folded group back before the report is taken, and the answers equal those
/// of projections that never fold.
#[test]
fn a_lineage_that_names_a_folded_session_brings_its_group_back() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    let world = World::of(&log.texts);
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    folds.take(&log.texts);
    never.take(&log.texts);
    assert_eq!(folds.fold(time(2 * DAY), hold()), [ended.0]);

    let from = log.texts.len();
    let later = log.by_hand(2 * DAY + 10, "later");
    let lineage = [(DerivedHow::Resumed, "ended")];
    log.report(
        2 * DAY + 11,
        later,
        Source::Hook,
        on(None, None, Some(&lineage)),
    );
    folds.take(&log.texts[from..]);
    never.take(&log.texts[from..]);
    assert_eq!(
        folds.back, 1,
        "the key of the lineage brought the group back: {FOLD}"
    );
    let tree = of(&folds.followers).0;
    assert_eq!(
        tree.continues(later.2),
        Some(ended.2),
        "the later session joins"
    );
    same(&folds, &never, &world, time(2 * DAY + 12), "after the join");
}

/// Gives a daemon texts through the hub where `hub` says so, and on a path without it otherwise.
fn give(daemon: &mut Daemon, texts: &[String], hub: bool) {
    if hub {
        daemon.take(texts);
    } else {
        daemon.net(texts);
    }
}

/// A session whose report states its lineage before its start comes waits on no id, since the
/// harness of the id is that of its start. Where the session that states the id folds before that
/// start, the start names each id of the lineage under its harness and brings the folded group
/// back, with the hub and on a path without it, and the session joins it as in projections that
/// never fold.
#[test]
fn a_late_start_brings_back_the_folded_group_that_its_lineage_waits_on() {
    for hub in [true, false] {
        let mut log = Log::new();
        let first = done(&mut log, 10, "first", workspace(1));
        let second = log.by_hand(20, "second");
        let resumed = [(DerivedHow::Resumed, "first")];
        log.report(21, second, Source::Hook, on(None, None, Some(&resumed)));
        let start = log.texts.remove(log.texts.len() - 2);
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        give(&mut folds, &log.texts, hub);
        give(&mut never, &log.texts, hub);
        assert_eq!(
            folds.fold(time(2 * DAY), hold()),
            [first.0],
            "the first folds before the start of the second comes"
        );

        let late = [start];
        give(&mut folds, &late, hub);
        give(&mut never, &late, hub);
        assert_eq!(
            folds.back, 1,
            "the late start brought back the group that its lineage waits on: {FOLD}"
        );
        let tree = of(&folds.followers).0;
        assert_eq!(tree.continues(second.2), Some(first.2), "the second joins");
        let mut all = log.texts.clone();
        all.extend(late);
        same(
            &folds,
            &never,
            &World::of(&all),
            time(2 * DAY + 20),
            "after the late start",
        );
    }
}

/// A worker whose parent is an agent of a folded group, in a run of its own, brings the group of
/// its parent back, with the hub and on a path without it: the session that hosts it is a session
/// of its parent, as in projections that never fold.
#[test]
fn a_worker_whose_parent_folded_brings_the_group_of_its_parent_back() {
    for hub in [true, false] {
        let mut log = Log::new();
        let lead = done(&mut log, 10, "lead", workspace(1));
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        give(&mut folds, &log.texts, hub);
        give(&mut never, &log.texts, hub);
        assert_eq!(folds.fold(time(2 * DAY), hold()), [lead.0]);

        let from = log.texts.len();
        let worker: Ids = (run_id(7), agent_id(7), session_id(7));
        log.run(2 * DAY + 10, worker.0, "made");
        log.agent(
            2 * DAY + 10,
            (worker.0, worker.1),
            Some(lead.1),
            "worker",
            Hosting::InSession,
        );
        log.session(2 * DAY + 11, (worker.0, worker.1), worker.2);
        give(&mut folds, &log.texts[from..], hub);
        give(&mut never, &log.texts[from..], hub);
        assert_eq!(
            folds.back, 1,
            "the start of the worker brought back the group of its parent: {FOLD}"
        );
        let tree = of(&folds.followers).0;
        assert_eq!(
            tree.host(worker.1).map(|host| host.id),
            Some(lead.2),
            "the worker is hosted in the session of its parent"
        );
        same(
            &folds,
            &never,
            &World::of(&log.texts),
            time(2 * DAY + 20),
            "after the worker",
        );
    }
}

/// A report on a folded session whose lineage names the id of another folded group brings back
/// both on a path without the hub, where the net takes the keys of the report before the start of
/// its session comes back: the ids of the lineage are named under each harness that a start
/// named, and the session joins as in projections that never fold.
#[test]
fn a_report_on_a_folded_session_brings_back_the_group_that_its_lineage_names_without_the_hub() {
    let mut log = Log::new();
    let first = done(&mut log, 10, "first", workspace(1));
    let later = done(&mut log, 20, "later", workspace(1));
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    folds.net(&log.texts);
    never.net(&log.texts);
    let mut both = folds.fold(time(2 * DAY), hold());
    both.sort();
    let mut runs = vec![first.0, later.0];
    runs.sort();
    assert_eq!(both, runs, "two groups fold");

    let from = log.texts.len();
    let resumed = [(DerivedHow::Resumed, "first")];
    log.report(
        2 * DAY + 10,
        later,
        Source::TranscriptImport,
        on(None, None, Some(&resumed)),
    );
    folds.net(&log.texts[from..]);
    never.net(&log.texts[from..]);
    assert_eq!(
        folds.back, 2,
        "the report brought back its own group and the one its lineage names: {FOLD}"
    );
    let tree = of(&folds.followers).0;
    assert_eq!(tree.continues(later.2), Some(first.2), "the later joins");
    same(
        &folds,
        &never,
        &World::of(&log.texts),
        time(2 * DAY + 20),
        "after the report",
    );
}

/// A session whose events name a second run with it is of the group of that run, from whichever
/// of its runs the group is walked: the two runs fold as one group, and neither stays in memory.
#[test]
fn a_session_is_of_the_group_of_every_run_that_its_events_name() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    let other = run_id(8);
    log.run(11, other, "other");
    log.turn(12, (other, ended.1, ended.2));
    log.run_ended(13, other, RunOutcome::Closed);
    let mut folds = Daemon::new(true);
    folds.take(&log.texts);
    let tree = of(&folds.followers).0;
    for run in [ended.0, other] {
        let group = tree.group(run).expect("the run stands");
        assert!(
            group.runs.contains(&ended.0) && group.runs.contains(&other),
            "the group of {run} holds both runs: {FOLD}"
        );
    }
    assert_eq!(folds.fold(time(2 * DAY), hold()).len(), 1, "one group");
    for run in [ended.0, other] {
        assert!(!folds.followers.holds(&Key::Run(run)), "{FOLD}");
    }
}

/// The end of a session whose start never comes holds its group: the group folds a hold after
/// that end, though its run ended long before.
#[test]
fn the_end_of_a_session_whose_start_never_comes_holds_its_group() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    let missed: Ids = (ended.0, ended.1, session_id(5));
    log.turn(11, missed);
    log.end(DAY, missed, EndCause::Closed {}, Source::Hook);
    let mut folds = Daemon::new(true);
    folds.take(&log.texts);
    assert_eq!(
        folds.fold(time(DAY + 3700), hold()),
        [],
        "the end of the session is within the hold: {FOLD}"
    );
    assert_eq!(folds.fold(time(2 * DAY + 1), hold()), [ended.0]);
}

/// The end of an agent whose start never comes, in another run than its sessions, joins the run
/// that it names to the group from whichever run the group is walked.
#[test]
fn the_end_of_an_agent_joins_its_run_from_either_side() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    let (other, unseen) = (run_id(8), agent_id(8));
    let session = log.named(11, (ended.0, unseen), "unseen", false);
    log.run(11, other, "other");
    log.finished(12, (other, unseen));
    let mut folds = Daemon::new(true);
    folds.take(&log.texts);
    let tree = of(&folds.followers).0;
    for run in [ended.0, other] {
        let group = tree.group(run).expect("the run stands");
        assert!(
            group.runs.contains(&ended.0)
                && group.runs.contains(&other)
                && group.agents.contains(&unseen)
                && group.sessions.contains(&session),
            "the group of {run} holds both runs, the agent and its session: {FOLD}"
        );
    }
}

/// Absorption and lineage join groups: a session that continues another under a new id of the
/// harness, with the run that Hive opened around it and its worker, is of the group of the session
/// it continues; two sessions that state one id of the harness are of one group; and a fork is
/// not. A group folds whole, once every session of it has ended.
#[test]
fn absorption_and_lineage_join_groups() {
    let mut log = Log::new();
    let first = log.by_hand(0, "first");
    let second = log.by_hand(10, "second");
    let forked = log.by_hand(20, "forked");
    let resumed = DerivedHow::Resumed;
    log.report(
        11,
        second,
        Source::Hook,
        on(None, None, Some(&[(resumed, "first")])),
    );
    let fork = [(DerivedHow::Forked, "second")];
    log.report(21, forked, Source::Hook, on(None, None, Some(&fork)));
    let worker = AgentId::worker(
        second.2,
        &ExternalId::from_reported("worker").expect("an id"),
    );
    log.agent(
        13,
        (second.0, worker),
        Some(second.1),
        "explore",
        Hosting::InSession,
    );
    // Two sessions that state one id, of two nodes: the one on no node is a run of its own.
    let made: Ids = (run_id(7), agent_id(7), session_id(7));
    log.run(30, made.0, "made");
    log.agent(30, (made.0, made.1), None, "lead", Hosting::OwnSession);
    let shared = log.named(31, (made.0, made.1), "shared", true);
    let alike = log.by_hand(32, "shared");
    let mut folds = Daemon::new(true);
    folds.take(&log.texts);

    let tree = of(&folds.followers).0;
    let group = tree.group(second.0).expect("the tree holds the run");
    assert_eq!(
        group.run, first.0,
        "the group is named by the run that absorbed: {FOLD}"
    );
    assert_eq!(group.runs, BTreeSet::from([first.0, second.0]), "{FOLD}");
    assert_eq!(
        group.agents,
        BTreeSet::from([first.1, second.1, worker]),
        "the agents of both runs, the worker among them: {FOLD}"
    );
    assert_eq!(
        group.sessions,
        BTreeSet::from([first.2, second.2]),
        "{FOLD}"
    );
    assert_eq!(
        group.harness,
        BTreeSet::from(["first", "second"].map(|id| {
            let id = ExternalId::from_reported(id).expect("an id");
            (Log::new().harness, id)
        }))
    );
    let fork = tree.group(forked.0).expect("the tree holds the fork");
    assert_eq!(
        fork.runs,
        BTreeSet::from([forked.0]),
        "a fork joins nothing: {FOLD}"
    );
    let stating = tree.group(made.0).expect("the tree holds the run");
    assert_eq!(
        stating.runs,
        BTreeSet::from([made.0, alike.0]),
        "two sessions that state one id are of one group: {FOLD}"
    );
    assert_eq!(stating.sessions, BTreeSet::from([shared, alike.2]));

    // The first ends and its run closes, while the second stands: nothing of the group folds.
    let from = log.texts.len();
    log.end(40, first, EndCause::Closed {}, Source::Hook);
    folds.take(&log.texts[from..]);
    assert_eq!(
        folds.fold(time(9 * DAY), hold()),
        [],
        "the second stands: {FOLD}"
    );
    let from = log.texts.len();
    log.end(50, second, EndCause::Closed {}, Source::Hook);
    log.finished(51, (second.0, worker));
    log.run_ended(50 + 3600, first.0, RunOutcome::Closed);
    folds.take(&log.texts[from..]);
    assert_eq!(folds.fold(time(10 * DAY), hold()), [first.0], "{FOLD}");
    for key in [
        Key::Session(first.2),
        Key::Session(second.2),
        Key::Agent(worker),
        Key::Run(second.0),
    ] {
        assert!(
            !folds.followers.holds(&key),
            "{key:?} folded with its group: {FOLD}"
        );
    }
    assert!(folds.followers.holds(&Key::Session(forked.2)));
}

/// The keys of an event: its envelope, the id that a start states with its harness, the session
/// that a launch continues, and each id that a lineage names, under the harness of its session
/// where the tree holds its start and under each harness that a start named otherwise.
#[test]
fn an_event_names_its_envelope_and_the_ids_of_the_harness_it_states() {
    let mut log = Log::new();
    let first = log.by_hand(0, "first");
    let lineage = [(DerivedHow::Resumed, "zero"), (DerivedHow::Forked, "minus")];
    log.report(1, first, Source::Hook, on(None, None, Some(&lineage)));
    let events: Vec<Event> = log
        .texts
        .iter()
        .map(|text| event_of(text).expect("an event"))
        .collect();
    let envelope = [
        Key::Run(first.0),
        Key::Agent(first.1),
        Key::Session(first.2),
    ];
    let mut start = envelope.to_vec();
    start.push(harness_key("first"));
    start.sort();
    let mut folds = Daemon::new(true);
    assert_eq!(
        of(&folds.followers).0.named(&events[3]),
        envelope,
        "a tree that saw no start names no harness for a lineage: {FOLD}"
    );
    folds.take(&log.texts[..3]);
    let tree = of(&folds.followers).0;
    assert_eq!(tree.named(&events[2]), start, "{FOLD}");
    let mut report = envelope.to_vec();
    report.extend(["zero", "minus"].map(harness_key));
    report.sort();
    assert_eq!(tree.named(&events[3]), report, "{FOLD}");
    assert_eq!(tree.named(&events[0]), [Key::Run(first.0)]);
}

/// The tree names no group that has not ended, and a projection beside it names none.
#[test]
fn only_the_tree_names_groups() {
    let mut log = Log::new();
    let ended = done(&mut log, 0, "ended", workspace(1));
    let mut folds = Daemon::new(true);
    folds.take(&log.texts);
    let (tree, activity, decisions) = of(&folds.followers);
    let far = time(30 * DAY);
    let named: Vec<RunId> = tree.ended(far).iter().map(|group| group.run).collect();
    assert_eq!(named, [ended.0]);
    assert!(activity.ended(far).is_empty() && decisions.ended(far).is_empty());
    assert!(
        tree.ended(time(2 + 3600)).is_empty(),
        "the end is not before it"
    );
}
