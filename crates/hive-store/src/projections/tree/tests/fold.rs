//! The fold of the tree, the activity and the decisions (`tree::fold`): a group that ended past
//! the hold leaves memory, one that has not stays, a late event brings its group back, and every
//! answer equals that of projections that never fold.

use std::num::NonZeroUsize;
use std::path::PathBuf;

use hive_core::event::needs;
use hive_testkit::golden::format::GoldenLog;

use super::*;
use crate::log::fold::{
    EVERY_MS, FoldedRead as _, FoldedWrite, Folding, Group, Key, Mark, MemoryFolds, Narrow, Order,
    Parted as _, Place as Spot, Row,
};
use crate::log::follow::{Followers, Refolding, refolded_as_followed};
use crate::projections::cost::spine::Spine;
use crate::projections::time::Time;
use crate::projections::tree::decisions::Decisions;

mod again;
mod cut;
mod given;
mod share;
mod stands;
mod start;

/// The versions of the tree since a daemon folds by it, each with what changed in the rows that a
/// fold of an earlier build wrote. Two changes that each raise the version by one write two reasons
/// here at one place, so that they do not merge into one raise.
const RAISES: [(u32, &str); 6] = [
    (4, "a part shares no event with the rest of its group"),
    (5, "the rows of a part are kept only with those of its rest"),
    (
        6,
        "a start of the time of the one before it makes its session again",
    ),
    (
        7,
        "a run that a launch opened by itself closes an hour after its last session",
    ),
    (
        8,
        "a session went on by an event after its end of which the content is lost",
    ),
    (
        9,
        "an agent whose parent was absorbed into it is in the run that took its own in",
    ),
];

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

/// The lines of an answer, by the key under which the lines of a part join them.
type Lines = BTreeMap<String, String>;

/// What the three answer of a run that no other absorbed, line by line under a key, as a row of
/// a folded group holds it: the run, each run absorbed into it, each agent in the order of the
/// tree with its start, its end and the agent it stands as, and each session of each by its
/// generation ([`session_line`]). The lines of a session that folded as a part, and of the run
/// that it alone absorbed, are in the row of the part, and join the others under their keys as a
/// read of a run joins its parts with what stands.
fn lines(followers: &Followers, run: RunId, at: Timestamp) -> Lines {
    let tree = of(followers).0;
    let mut lines = Lines::new();
    lines.insert("0".to_owned(), format!("{:?}", tree.run(run)));
    for absorbed in tree.runs_absorbed_into(run) {
        lines.insert(format!("1 {absorbed}"), String::new());
    }
    for (index, node) in tree.agents(run).into_iter().enumerate() {
        let agent = node.agent.id;
        lines.insert(
            format!("2 {index:04} {agent}"),
            format!(
                "{node:?} {:?} {:?} {:?}",
                tree.started_at(agent),
                tree.end(agent),
                tree.joined(agent)
            ),
        );
        for session in tree.sessions(agent) {
            let (key, line) = session_line(followers, agent, session, at);
            lines.insert(key, line);
        }
    }
    lines
}

/// The line of a session under an agent, with its key: its record, its states, its placements,
/// what it continues, where it stands, the host of its agent, the session of its id of the
/// harness, and its decisions.
fn session_line(
    followers: &Followers,
    agent: AgentId,
    session: &Session,
    at: Timestamp,
) -> (String, String) {
    let (tree, activity, decisions) = of(followers);
    let online = Online {
        after_report: Duration::from_millis(3_600_000).expect("an hour"),
        here: None,
    };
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
    let line = format!(
        "{session:?} {:?} {:?} {:?} {:?} {:?} {:?} {stating:?} {decided:?}",
        tree.state(id, activity, at, online),
        tree.states(id, activity),
        tree.placements(id),
        tree.continues(id),
        tree.run_and_agent(id),
        tree.host(agent).map(|host| host.id),
    );
    (format!("3 {agent} {:08}", session.generation.get()), line)
}

/// The text of lines, as a row holds them.
fn text(lines: &Lines) -> String {
    let lines: Vec<String> = lines
        .iter()
        .map(|(key, line)| format!("{key}\t{line}"))
        .collect();
    lines.join("\n")
}

/// The lines of the text of a row.
fn read(text: &str) -> Lines {
    text.lines()
        .map(|line| {
            let (key, line) = line.split_once('\t').expect("a line holds its key");
            (key.to_owned(), line.to_owned())
        })
        .collect()
}

/// The answers of every run that memory holds, by run.
fn standing(followers: &Followers, at: Timestamp) -> BTreeMap<RunId, Lines> {
    of(followers)
        .0
        .runs()
        .iter()
        .map(|run| (run.id, lines(followers, run.id, at)))
        .collect()
}

/// The family of the rows of the parts of these tests: the lines of a session that folded as a
/// part of its own.
const PARTS: &str = "part";

/// The rows of a group as it folds: the answers of each of its runs that no other absorbed, and
/// for each of its sessions that stands under an agent of another group, a part, the line of the
/// session and of each run of the group absorbed into that agent's run, under that run, that
/// agent and the session.
fn rows_of(followers: &Followers, group: &Group, at: Timestamp) -> Vec<Row> {
    let tree = of(followers).0;
    let mut rows: Vec<Row> = group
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
            row.data = Some(text(&lines(followers, *run, at)));
            row
        })
        .collect();
    for session in &group.sessions {
        let Some((run, agent)) = tree.run_and_agent(*session) else {
            continue;
        };
        let record = tree.sessions(agent).into_iter().find(|s| s.id == *session);
        let Some(record) = record.filter(|_| !group.agents.contains(&agent)) else {
            continue;
        };
        let mut part = Lines::from([session_line(followers, agent, record, at)]);
        for absorbed in &group.runs {
            if *absorbed != run && tree.run(*absorbed).is_some_and(|shown| shown.id == run) {
                part.insert(format!("1 {absorbed}"), String::new());
            }
        }
        let place = Spot {
            at: None,
            id: Uuid::from_bytes(*session.as_bytes()),
        };
        let mut row = Row::new(PARTS, session.to_string(), place);
        (row.run, row.agent, row.session) = (Some(run), Some(agent), Some(*session));
        row.data = Some(text(&part));
        rows.push(row);
    }
    rows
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
    /// row otherwise, joined with the lines of the parts that folded from it. No run and no line
    /// is in both.
    fn answers(&self, at: Timestamp) -> BTreeMap<RunId, Lines> {
        let mut answers = standing(&self.followers, at);
        for row in self.rows_of(RUNS) {
            let run = row.run.expect("a row of a run names it");
            let data = row.data.expect("a row of a run holds its answers");
            assert!(
                answers.insert(run, read(&data)).is_none(),
                "the run {run} stands in memory and in the rows: {FOLD}"
            );
        }
        for row in self.rows_of(PARTS) {
            let run = row.run.expect("a row of a part names its run");
            let data = row.data.expect("a row of a part holds its lines");
            let lines = answers.entry(run).or_default();
            for (key, line) in read(&data) {
                assert!(
                    lines.insert(key.clone(), line).is_none(),
                    "the line {key} of the run {run} stands in memory and in a part: {FOLD}"
                );
            }
        }
        answers
    }

    /// Every row of a family.
    fn rows_of(&self, family: &str) -> Vec<Row> {
        let all = NonZeroUsize::new(usize::MAX).expect("not zero");
        self.rows
            .page(
                &mark(),
                family,
                Order::OldestFirst,
                None,
                &Narrow::default(),
                all,
            )
            .expect("the rows in memory read")
    }

    /// What the three answer of the world: the place of each workspace, the last report of each
    /// node, the sessions whose start is missing but those of a group that `folded` holds, the
    /// last life of each agent but those of a group that `folded` holds, and the runs to close. A
    /// session whose start is missing folds with its group, and is asked for no more.
    fn world(&self, log: &World, at: Timestamp, folded: &MemoryFolds) -> String {
        let (tree, activity, _) = of(&self.followers);
        let places: Vec<Option<Place>> = log.workspaces.iter().map(|w| tree.place(*w)).collect();
        let reports: Vec<Option<Timestamp>> =
            log.nodes.iter().map(|n| activity.last_report(*n)).collect();
        let lives: Vec<(AgentId, Option<Timestamp>)> = log
            .agents
            .iter()
            .filter(|agent| {
                (folded.found(&Key::Agent(**agent))).is_ok_and(|groups| groups.is_empty())
            })
            .map(|agent| (*agent, tree.live(*agent)))
            .collect();
        let unstarted: Vec<SessionId> = activity
            .unstarted()
            .into_iter()
            .filter(|session| {
                (folded.found(&Key::Session(*session))).is_ok_and(|groups| groups.is_empty())
            })
            .collect();
        format!(
            "{places:?}\n{reports:?}\n{unstarted:?}\n{lives:?}\n{:?}",
            tree.to_close(at)
        )
    }
}

/// The workspaces, the nodes and the agents that the events of a log name.
struct World {
    workspaces: BTreeSet<WorkspaceId>,
    nodes: BTreeSet<NodeId>,
    agents: BTreeSet<AgentId>,
}

impl World {
    fn of(texts: &[String]) -> Self {
        let mut world = Self {
            workspaces: BTreeSet::new(),
            nodes: BTreeSet::new(),
            agents: BTreeSet::new(),
        };
        for event in texts.iter().filter_map(|text| event_of(text)) {
            world.nodes.insert(event.node);
            world.agents.extend(event.agent);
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
        let checkpoints: Vec<(usize, Timestamp)> = (log.views.checkpoints.iter())
            .map(|checkpoint| (checkpoint.after as usize, checkpoint.at))
            .collect();
        let (one, two) = golden_play(&log.texts, &checkpoints, &folder.display().to_string());
        folded += one;
        back += two;
    }
    assert!(
        folded > 0 && back > 0,
        "the golden logs fold groups ({folded}) and bring some back ({back})"
    );
}

#[test]
fn each_raise_of_the_version_of_the_tree_says_why() {
    let raised = RAISES.map(|(version, _)| version);
    assert!(
        raised.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "{raised:?}"
    );
    assert_eq!(raised.last(), Some(&Tree::default().version()));
}

/// Takes a log in the golden form in batches as a hub takes them, with every group that ended
/// before a checkpoint folded at it, holds the answers at each checkpoint before and after the
/// fold, plays the late events ([`late`]), and holds that every run then folded. Gives how many
/// groups folded and how many came back.
fn golden_play(texts: &[String], checkpoints: &[(usize, Timestamp)], name: &str) -> (usize, usize) {
    let world = World::of(texts);
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    let mut from = 0;
    for (until, at) in checkpoints {
        for batch in texts[from..*until].chunks(BATCH) {
            folds.take(batch);
            never.take(batch);
        }
        from = *until;
        same(
            &folds,
            &never,
            &world,
            *at,
            &format!("of {name} at {until}"),
        );
        folds.fold(*at, Duration::ZERO);
        let when = format!("of {name} right after the fold at {until}");
        same(&folds, &never, &world, *at, &when);
    }
    late(
        &texts[from..],
        (texts, name),
        (&mut folds, &mut never),
        &world,
    );
    let (tree, activity, _) = of(&folds.followers);
    assert!(tree.runs().is_empty(), "every run of {name} folded: {FOLD}");
    let mut nodes = world.nodes.clone();
    nodes.insert(Log::new().node);
    let reports = nodes.iter().filter(|n| activity.last_report(**n).is_some());
    assert_eq!(
        held(&folds.followers),
        [tree.world(), reports.count(), 0],
        "once every run of {name} folded, the tree holds the places alone, the activity the last \
         report of each node, and the decisions nothing: {FOLD}"
    );
    (folds.folded, folds.back)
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
    let data = needs::Answered::new(
        item,
        None,
        Some(BodyRef::try_from(format!("sha256:{}", "cd".repeat(32))).expect("a body")),
    );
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
    let data = needs::Answered::new(
        item,
        None,
        Some(BodyRef::try_from(format!("sha256:{}", "cd".repeat(32))).expect("a body")),
    );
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

/// An event of which the content is lost brings the folded group of its session back, as a turn of it would, and takes
/// its end back. Without a time it stands after what the log holds before it, so where an event of the group comes
/// again behind it, the group is read again and stands as one that is built anew.
#[test]
fn a_lost_event_of_a_folded_session_brings_its_group_back_and_stands_at_its_place() {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    log.by_hand_in(100, "stays", workspace(1));
    let end = log
        .texts
        .iter()
        .find(|text| text.contains(session::Ended::NAME))
        .cloned()
        .expect("the end of the session");
    let world = World::of(&log.texts);
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    take_both(&log, 0, &mut folds, &mut never);
    assert_eq!(folds.fold(time(2 * DAY), hold()), [ended.0]);
    let without = held(&folds.followers);

    let from = log.texts.len();
    log.turn(2 * DAY + 10, ended);
    let turn = log.texts.pop().expect("a text");
    log.texts
        .push(super::lost::lost(&turn, &["kind", "session"]));
    folds.net(&log.texts[from..]);
    never.net(&log.texts[from..]);
    assert_eq!(
        folds.back, 1,
        "the lost event brought the group back: {FOLD}"
    );
    let at = time(2 * DAY + 20);
    same(&folds, &never, &world, at, "after a lost event");
    let open = |daemon: &Daemon| {
        of(&daemon.followers)
            .0
            .run(ended.0)
            .is_some_and(|run| run.end.is_none())
    };
    assert!(
        open(&folds) && open(&never),
        "it takes the ends back: {FOLD}"
    );
    assert_eq!(
        folds.fold(time(4 * DAY), hold()),
        [],
        "the session has no end"
    );

    // The end of the session comes again, by another source and at another time. The lost event stands before it.
    let from = log.texts.len();
    let hook = r#""source":"hook""#;
    assert!(end.contains(hook), "{end}");
    let end = end.replacen(hook, r#""source":"launch_stream""#, 1);
    log.texts.push(end);
    folds.net(&log.texts[from..]);
    never.net(&log.texts[from..]);
    let mut anew = Daemon::new(false);
    anew.net(&log.texts);
    same(&folds, &anew, &world, at, "after the end came again");
    same(&never, &anew, &world, at, "after the end came again");
    assert!(!open(&folds), "the end stands behind it: {FOLD}");
    assert_eq!(folds.fold(time(4 * DAY), hold()), [ended.0]);
    let again = held(&folds.followers);
    assert_eq!(again, without, "nothing of it stays: {FOLD}");
}

/// An event of which the content was lost comes again whole, and it is from before the end of its session: the session
/// did not go on by it, and stands as in a projection that is built anew.
#[test]
fn a_lost_event_that_comes_again_whole_is_what_it_says() {
    for known in [
        &["kind", "session"][..],
        &["kind", "run", "agent", "session"],
    ] {
        comes_again_whole(known);
    }
}

/// The same for an event of which these fields were still known.
fn comes_again_whole(known: &[&str]) {
    let mut log = Log::new();
    let ended = done(&mut log, 10, "ended", workspace(1));
    log.turn(DAY, ended);
    let turn = log.texts.pop().expect("a text");
    let field = |text: &str, name: &str| {
        serde_json::from_str::<serde_json::Value>(text).expect("JSON")[name].to_string()
    };
    log.texts.push(super::lost::lost(&turn, known));
    let world = World::of(&log.texts);
    let mut kept = Daemon::new(false);
    kept.net(&log.texts);
    let open = |daemon: &Daemon| {
        let run = of(&daemon.followers).0.run(ended.0);
        run.is_some_and(|run| run.end.is_none())
    };
    assert!(open(&kept), "it may have gone on by it: {FOLD}");
    let begin = field(&log.texts[0], "at");
    let whole = turn.replacen(&field(&turn, "at"), &begin, 1);
    assert_ne!(whole, turn);
    let from = log.texts.len();
    log.texts.push(whole);
    kept.net(&log.texts[from..]);
    assert!(!open(&kept), "it did not go on by it: {FOLD}");
    let mut anew = Daemon::new(false);
    anew.net(&log.texts);
    same(&kept, &anew, &world, time(DAY + 10), "after it came whole");

    // The tree by itself, which no other projection has its group read again for.
    let (mut store, rows) = (store(), MemoryFolds::default());
    let mut alone = Followers::new();
    (alone.add_parted(Tree::default())).expect("one projection is added once");
    for (texts, is_open) in [(&log.texts[..from], true), (&log.texts[from..], false)] {
        (store.append(texts.to_vec())).expect("the store in memory appends");
        (alone.catch_up_folded(&store.reader(), &rows)).expect("the store in memory reads");
        let tree = alone.get::<Tree>().expect("the tree");
        let run = tree.run(ended.0).expect("the run");
        assert_eq!(run.end.is_none(), is_open, "{known:?}: {FOLD}");
    }
}

/// The agent of [`daily`], which finishes with its run on the fourth day. A turn of its session of the second day comes
/// on the seventh day, and of its row nothing but the kind and the session reads.
fn daily_with_a_lost_turn(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    let (run, agent) = (run_id(1), agent_id(1));
    if day < 4 {
        daily(log, day, before, second);
    }
    match day {
        3 => {
            log.finished(second + 4, (run, agent));
            log.run_ended(second + 5, run, RunOutcome::Met);
        }
        6 => {
            log.turn(second, (run, agent, session_id(101)));
            let turn = log.texts.pop().expect("a text");
            log.texts
                .push(super::lost::lost(&turn, &["kind", "session"]));
        }
        _ => {}
    }
}

/// A lost event names its session alone, which folded as a part, and its agent and its run folded after it. All come
/// back, as it takes their ends back too: every answer equals that of projections that never fold.
#[test]
fn a_lost_event_of_a_part_brings_back_the_group_of_its_agent() {
    for hub in [true, false] {
        let what = format!("an agent with a lost turn of a session that folded, hub {hub},");
        let (folded, taken) = days(daily_with_a_lost_turn, 1, hub, &what);
        assert!(folded[5][0] < folded[2][0], "{what} folded: {folded:?}");
        assert!(
            taken[6][0] > folded[5][0] + 3,
            "{what} came back: {taken:?}"
        );
    }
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

/// A worker in a run of its own folds apart from its lead, and is one group with it where an event
/// of the session of the one names the run of the other, as where one source placed a call of the
/// lead in the run of the worker: the two fold together, and a late event of either brings both
/// back, with every answer that projections which never fold give.
#[test]
fn a_worker_that_shares_an_event_with_its_lead_folds_and_comes_back_with_it() {
    for (shared, late) in [
        (None, 0),
        (Some(0), 0),
        (Some(0), 1),
        (Some(1), 0),
        (Some(1), 1),
    ] {
        let mut log = Log::new();
        let lead = log.by_hand_in(10, "lead", workspace(1));
        log.turn(11, lead);
        let worker: Ids = (run_id(7), agent_id(7), session_id(7));
        let of = (worker.0, worker.1);
        log.run(12, worker.0, "made");
        log.agent(12, of, Some(lead.1), "worker", Hosting::OwnSession);
        log.session(13, of, worker.2);
        log.turn(14, worker);
        // The event that the two share is of the session of the one and in the run of the other.
        match shared {
            Some(0) => log.turn(15, (worker.0, worker.1, lead.2)),
            Some(_) => log.turn(15, (lead.0, lead.1, worker.2)),
            None => {}
        }
        log.ended(16, of, worker.2);
        log.finished(16, of);
        log.run_ended(17, worker.0, RunOutcome::Met);
        log.end(18, lead, EndCause::Closed {}, Source::Hook);
        log.run_ended(18 + 3600, lead.0, RunOutcome::Closed);
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        take_both(&log, 0, &mut folds, &mut never);
        let groups = folds.fold(time(2 * DAY), hold());
        let note = format!("the event is of {shared:?}, the late one of {late}");
        assert_eq!(
            groups.len(),
            1 + usize::from(shared.is_none()),
            "{note}: {FOLD}"
        );
        let world = World::of(&log.texts);
        same(
            &folds,
            &never,
            &world,
            time(2 * DAY),
            &format!("{note}, folded"),
        );

        let from = log.texts.len();
        log.turn(2 * DAY + 10, [lead, worker][late]);
        take_both(&log, from, &mut folds, &mut never);
        let world = World::of(&log.texts);
        same(
            &folds,
            &never,
            &world,
            time(2 * DAY + 20),
            &format!("{note}, back"),
        );
    }
}

/// A call of a tool in the session of a lead that a source placed in the run of its worker counts
/// for the worker, also once the worker ended past the hold: while the lead stands, the tree that
/// says whose the call is keeps the worker, and the call is not counted for the lead.
#[test]
fn a_call_that_a_lead_shares_with_its_worker_stays_the_workers_after_a_fold() {
    let mut log = Log::new();
    let lead = log.by_hand_in(10, "lead", workspace(1));
    let worker: Ids = (run_id(7), agent_id(7), session_id(7));
    let of = (worker.0, worker.1);
    log.run(12, worker.0, "made");
    log.agent(12, of, Some(lead.1), "worker", Hosting::OwnSession);
    log.session(13, of, worker.2);
    log.call(15, (worker.0, worker.1, lead.2));
    log.ended(16, of, worker.2);
    log.finished(16, of);
    log.run_ended(17, worker.0, RunOutcome::Met);
    let at = time(2 * DAY);
    let uses = |followers: &Followers| {
        let spine = Spine::of(followers.get::<Tree>().expect("the tree"));
        let time = followers.get::<Time>().expect("the time");
        [lead.1, worker.1].map(|agent| time.uses(&spine, agent, at))
    };
    let mut store = store();
    store
        .append(log.texts)
        .expect("the store in memory appends");
    let mut followers = Followers::new();
    (followers.add_parted(Tree::default()))
        .and_then(|()| followers.add_parted(Time::default()))
        .expect("each projection is added once");
    (followers.catch_up(&store.reader())).expect("the store in memory reads");
    let before = uses(&followers);
    let [of_lead, of_worker] = &before;
    assert!(of_lead.is_empty() && of_worker.len() == 1, "{before:?}");
    followers
        .fold(
            &SimulatedClock::new(at),
            &mut Folding::new(hold(), Duration::from_millis(1).expect("a duration")),
            &mark(),
            &store.reader(),
            &mut MemoryFolds::default(),
            |_, _| Ok(Vec::new()),
        )
        .expect("the rows in memory are written");
    assert_eq!(uses(&followers), before, "look at Tree::piece in {FOLD}");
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

/// How a play of days gives the events of one day that it works: the day, the day it worked
/// before, and the second at which the day's work starts.
type Play = fn(&mut Log, u8, Option<u8>, u64);

/// A run that Hive made with one agent that works each day that it is given, in a session of its
/// own each time, and never ends: the sessions of one agent grow by day.
fn daily(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    let (run, agent) = (run_id(1), agent_id(1));
    if day == 0 {
        log.run(second, run, "daily");
        log.agent(second, (run, agent), None, "daily", Hosting::OwnSession);
    }
    let ids = (run, agent, session_id(100 + day));
    log.session(second + 1, (run, agent), ids.2);
    log.turn(second + 2, ids);
    log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
}

/// [`daily`] in a run that a launch opened by itself, whose agent Hive launches again each day to
/// continue the session of the day before, and which the ingest closes an hour after each of its
/// sessions.
fn daily_of_a_launch(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    let ids: Ids = (run_id(1), agent_id(1), session_id(100 + day));
    let place = (ids.0, ids.1);
    match before {
        None => {
            log.run(second, ids.0, "daily");
            log.agent(second, place, None, "daily", Hosting::OwnSession);
            log.begins(second, ids);
        }
        Some(before) => log.launched(second, ids, session_id(100 + before)),
    }
    log.session(second + 1, place, ids.2);
    log.turn(second + 2, ids);
    log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
    log.run_ended(second + 3 + 3600, ids.0, RunOutcome::Closed);
}

/// The answers of a run that a launch opened by itself and that is resumed each day equal those of
/// projections that never fold, at the end of each day, before and after the fold: its close stands
/// each time an hour after its last session, whichever of its sessions folded.
#[test]
fn a_run_of_a_launch_reads_as_one_that_never_folds() {
    for hub in [true, false] {
        for gap in [1, 3] {
            let what = format!("a launch resumed every {gap} days, hub {hub},");
            days(daily_of_a_launch, gap, hub, &what);
        }
    }
}

/// The agent of [`daily`] as a lead, which starts a worker in a run of its own each day that it
/// works, and the worker finishes with its run that day: the children of one lead grow by day.
fn lead(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    daily(log, day, before, second);
    let (run, worker) = (run_id(100 + day), agent_id(100 + day));
    log.run(second + 2, run, &format!("worker-{day}"));
    let parent = Some(agent_id(1));
    log.agent(
        second + 2,
        (run, worker),
        parent,
        "worker",
        Hosting::OwnSession,
    );
    log.finished(second + 3, (run, worker));
    log.run_ended(second + 4, run, RunOutcome::Met);
}

/// A conversation that a person resumes by hand each day that it is given, under a new id of the
/// harness whose lineage names the id of the day before, and whose run the ingest closes an hour
/// after each end: a lineage grows by day, and so do the closes of its run.
fn chain(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    let ids = log.by_hand_in(second, &format!("chain-{day}"), workspace(1));
    if let Some(before) = before {
        let before = format!("chain-{before}");
        let resumed = [(DerivedHow::Resumed, before.as_str())];
        log.report(
            second + 1,
            ids,
            Source::Hook,
            on(None, None, Some(&resumed)),
        );
    }
    log.turn(second + 2, ids);
    log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
    let first = ExternalId::from_reported("chain-0").expect("an id");
    let root = RunId::derived(SessionId::derived(&log.harness, None, &first));
    log.run_ended(second + 3 + 3600, root, RunOutcome::Closed);
}

/// Plays fifty-six days, worked every `gap` days from the first, through the hub or the net
/// alone, and folds at the end of each day with a hold of one day: at the end of each day, before
/// and after the fold, every answer equals that of projections that never fold. Gives what the
/// three hold at the end of each day right after the fold, and right after the day's events came
/// in, before it.
fn days(play: Play, gap: u8, hub: bool, name: &str) -> (Vec<[usize; 3]>, Vec<[usize; 3]>) {
    let mut log = Log::new();
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    let (mut folded, mut taken) = (Vec::new(), Vec::new());
    let mut before = None;
    for day in 0..56 {
        let from = log.texts.len();
        if day % gap == 0 {
            play(&mut log, day, before, u64::from(day) * DAY + 100);
            before = Some(day);
        }
        if from < log.texts.len() {
            give(&mut folds, &log.texts[from..], hub);
            give(&mut never, &log.texts[from..], hub);
        }
        taken.push(held(&folds.followers));
        let end = time((u64::from(day) + 1) * DAY - 1);
        let world = World::of(&log.texts);
        same(
            &folds,
            &never,
            &world,
            end,
            &format!("of {name} at the end of day {day}"),
        );
        folds.fold(end, hold());
        let when = format!("of {name} after the fold of day {day}");
        same(&folds, &never, &world, end, &when);
        folded.push(held(&folds.followers));
    }
    (folded, taken)
}

/// Holds that what the three hold on the fifty-sixth day is no more than on the same day of the
/// fourth turn of the play, worked every `gap` days: by then a part has folded, so the count that
/// the parts leave to their agent, the session that a later one keeps, the floor of a run and the
/// earliest start that a place keeps stand, which the second day does not hold yet. So does the
/// last day that the play worked against the day that it worked in the fourth turn, since on a
/// day that it does not work no event comes and nothing comes back.
fn flat(counts: &[[usize; 3]], gap: u8, what: &str) {
    let gap = usize::from(gap);
    for day in [55, 55 - 55 % gap] {
        let early = day % gap + 3 * gap;
        let (early, last) = (counts[early], counts[day]);
        assert!(
            (0..3).all(|at| last[at] <= early[at]),
            "{what} holds {last:?} on the day {day}, more than {early:?} on the same day of the \
             fourth turn: {FOLD}"
        );
    }
}

/// The three growing shapes of a durable identity, an agent that works daily, a lead whose
/// workers come over days, and a chain of resumed sessions, worked every day and every third
/// day: each holds no more on the fifty-sixth day than in the fourth turn ([`flat`]), and every
/// answer at each day's end equals that of projections that never fold. A session that ended past
/// the hold folds as a part of its own while its agent stands, and so does a worker in a run of
/// its own while its lead stands.
#[test]
fn the_growing_shapes_hold_no_more_on_the_fifty_sixth_day_than_in_the_fourth_turn() {
    let plays: [(&str, Play); 3] = [
        ("an agent that works daily", daily),
        ("a lead whose workers come over days", lead),
        ("a chain of resumed sessions", chain),
    ];
    for (what, play) in plays {
        for gap in [1, 3] {
            let what = format!("{what}, worked every {gap} days,");
            let (folded, _) = days(play, gap, true, &what);
            flat(&folded, gap, &what);
        }
    }
}

/// #641's measure of memory on the tree, with a chain of resumed sessions taken through the net
/// of the fold alone, as the start pass and a refold take a batch: each day's start names the id
/// of the day before, which the net finds folded with the lineage's group, and memory right after
/// the net, before the day's fold, holds no more on the fifty-sixth day than in the fourth turn. A
/// lineage that the net walked whole would show here.
#[test]
fn a_chain_of_resumed_sessions_through_the_net_holds_no_more_on_the_fifty_sixth_day() {
    for gap in [1, 3] {
        let what =
            format!("a chain of resumed sessions, worked every {gap} days, through the net,");
        let (folded, taken) = days(chain, gap, false, &what);
        flat(&taken, gap, &format!("{what} right after the net"));
        flat(&folded, gap, &what);
    }
}

/// The agent of [`daily`], whose session of the third day has no end until the seventh day: so
/// that session may not fold, and the sessions after it stand with it in memory until it ends.
fn daily_with_a_late_end(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    let (run, agent) = (run_id(1), agent_id(1));
    if day == 2 {
        let ids = (run, agent, session_id(102));
        log.session(second + 1, (run, agent), ids.2);
        log.turn(second + 2, ids);
        return;
    }
    daily(log, day, before, second);
    if day == 6 {
        let open = (run, agent, session_id(102));
        log.end(second + 4, open, EndCause::Closed {}, Source::Hook);
    }
}

/// The sessions of an agent fold in the order of their generations: a session that may not fold,
/// because it has not ended, holds every later one in memory, so the generation of each session
/// that stands is read from the count of those that folded before it. Every answer equals that of
/// projections that never fold at the end of each day, before and after the fold, and memory is
/// flat once the session has ended.
#[test]
fn a_session_that_may_not_fold_holds_the_later_sessions_of_its_agent() {
    for hub in [true, false] {
        let what = format!("an agent whose third session ends on the seventh day, hub {hub},");
        let (folded, _) = days(daily_with_a_late_end, 1, hub, &what);
        let (early, last) = (folded[10], folded[55]);
        assert!(
            (0..3).all(|at| last[at] <= early[at]),
            "{what} holds {last:?} on the fifty-sixth day, more than {early:?} on the eleventh: \
             {FOLD}"
        );
    }
}

/// The ids of the session by hand of an id of the harness of the tests, with the run and the
/// agent that the ingest opened around it.
fn by_hand_of(log: &Log, harness_id: &str) -> Ids {
    let id = ExternalId::from_reported(harness_id).expect("an id");
    let session = SessionId::derived(&log.harness, None, &id);
    (RunId::derived(session), AgentId::derived(session), session)
}

/// The agent of [`daily`] for four days, and on the sixth day a worker in a run of its own that
/// it starts hosted in its session: the start names the lead's agent and nothing of its sessions.
fn a_late_worker(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    if day < 4 {
        daily(log, day, before, second);
    } else if day == 5 {
        let (run, worker) = (run_id(105), agent_id(105));
        log.run(second, run, "worker-late");
        let parent = Some(agent_id(1));
        log.agent(second, (run, worker), parent, "worker", Hosting::InSession);
        log.finished(second + 1, (run, worker));
        log.run_ended(second + 2, run, RunOutcome::Met);
    }
}

/// The latest session of an agent stays in memory while the agent stands, with the first: a
/// worker that the agent starts two days after its latest session ended is hosted in that
/// session, and its start, which names the agent alone, brings back no part. Every answer equals
/// that of projections that never fold at the end of each day, before and after the fold.
#[test]
fn the_latest_session_of_an_agent_stays_for_a_worker_that_it_starts_later() {
    for hub in [true, false] {
        let what = format!("an agent that starts a worker after its last session, hub {hub},");
        days(a_late_worker, 1, hub, &what);
    }
}

/// The agent of [`daily`], whose sessions of the second and the fourth day state one id of the
/// harness, from two nodes: the first of them is the session of that id.
fn daily_stating_one_id(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    let (run, agent) = (run_id(1), agent_id(1));
    if day == 0 {
        log.run(second, run, "daily");
        log.agent(second, (run, agent), None, "daily", Hosting::OwnSession);
    }
    let session = match day {
        1 => log.named(second + 1, (run, agent), "one-id", false),
        3 => log.named(second + 1, (run, agent), "one-id", true),
        _ => {
            let session = session_id(100 + day);
            log.session(second + 1, (run, agent), session);
            session
        }
    };
    let ids = (run, agent, session);
    log.turn(second + 2, ids);
    log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
}

/// A session does not fold as a part while a session outside it states an id of the harness that
/// it states: the first session of an id stays where the session of that id is read. The second
/// day's session folds, comes back when the fourth day's states its id, and stays. Every answer
/// equals that of projections that never fold at the end of each day, before and after the fold.
#[test]
fn a_session_whose_id_a_later_session_states_does_not_fold_as_a_part() {
    for hub in [true, false] {
        let what = format!("an agent whose sessions state one id, hub {hub},");
        days(daily_stating_one_id, 1, hub, &what);
    }
}

/// The chain of [`chain`] for four days, whose session of the third day goes on after the
/// session of the fourth day ended and its run closed, and ends last: the latest life and end of
/// the chain are then those of a session between its first and its latest, which folds as a part
/// after one that folded before it.
fn chain_with_a_late_life(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    if day > 3 {
        return;
    }
    chain(log, day, before, second);
    if day == 3 {
        let open = by_hand_of(log, "chain-2");
        log.turn(second + 3700, open);
        log.end(second + 3800, open, EndCause::Closed {}, Source::Hook);
    }
}

/// What the sessions that folded as parts leave to their agent is the latest life and the latest
/// end among them, whichever folded first: the life of the agent and the close of its run read as
/// in projections that never fold where a session that folded went on and ended after every
/// session that stands. Every answer equals that of projections that never fold at the end of
/// each day, before and after the fold.
#[test]
fn the_latest_life_and_end_of_the_parts_stay_with_their_agent() {
    for hub in [true, false] {
        let what = format!("a chain whose third session ends last, hub {hub},");
        days(chain_with_a_late_life, 1, hub, &what);
    }
}

/// The agent of [`daily`] in sessions that name their ids, which finishes with its run on the
/// fourth day, and on the seventh day a session by hand that resumes the id of its second session.
fn daily_resumed_by_hand(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    let (run, agent) = (run_id(1), agent_id(1));
    if day == 0 {
        log.run(second, run, "daily");
        log.agent(second, (run, agent), None, "daily", Hosting::OwnSession);
    }
    if day < 4 {
        let session = log.named(second + 1, (run, agent), &format!("daily-{day}"), false);
        let ids = (run, agent, session);
        log.turn(second + 2, ids);
        log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
    }
    if day == 3 {
        log.finished(second + 4, (run, agent));
        log.run_ended(second + 5, run, RunOutcome::Met);
    }
    if day == 6 {
        let ids = log.by_hand_in(second, "by-hand", workspace(1));
        let resumed = [(DerivedHow::Resumed, "daily-1")];
        log.report(
            second + 1,
            ids,
            Source::Hook,
            on(None, None, Some(&resumed)),
        );
        log.turn(second + 2, ids);
        log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
    }
}

/// The tree holds an agent by its own facts, not by the start of a session that names it: a part
/// whose session's start names its agent comes back by the id that a later lineage names, and
/// the net then brings back the group of the agent, which folded after the part. Every answer
/// equals that of projections that never fold at the end of each day, before and after the fold.
#[test]
fn a_part_that_comes_back_brings_back_the_group_of_its_agent() {
    for hub in [true, false] {
        let what = format!("an agent whose second session a person resumes, hub {hub},");
        days(daily_resumed_by_hand, 1, hub, &what);
    }
}

/// A log in the golden form in which only the key of an agent joins a group: a session by hand
/// that ends and whose run closes, folded at a checkpoint two days on, and then a worker in a run
/// of its own whose start names that session's agent as its parent and nothing else of it, hosted
/// in its session. No golden log of the kit holds the case. The start brings the lead's group
/// back by the agent's key alone, and every answer at each checkpoint and through the late
/// events equals that of projections that never fold.
#[test]
fn a_log_in_the_golden_form_where_only_the_key_of_an_agent_joins_a_group() {
    let mut log = Log::new();
    let lead = done(&mut log, 10, "lead", workspace(1));
    let mut checkpoints = vec![(log.texts.len(), time(2 * DAY))];
    let worker: Ids = (run_id(7), agent_id(7), session_id(7));
    log.run(2 * DAY + 10, worker.0, "made");
    let parent = Some(lead.1);
    log.agent(
        2 * DAY + 10,
        (worker.0, worker.1),
        parent,
        "worker",
        Hosting::InSession,
    );
    log.session(2 * DAY + 11, (worker.0, worker.1), worker.2);
    log.turn(2 * DAY + 12, worker);
    log.ended(2 * DAY + 13, (worker.0, worker.1), worker.2);
    log.finished(2 * DAY + 13, (worker.0, worker.1));
    log.run_ended(2 * DAY + 14, worker.0, RunOutcome::Met);
    checkpoints.push((log.texts.len(), time(4 * DAY)));
    let (folded, back) = golden_play(&log.texts, &checkpoints, "the log of an agent's key");
    assert!(
        folded >= 2 && back >= 1,
        "the lead's group folded and came back by the key of its agent ({folded}, {back}): {FOLD}"
    );
}

/// The agent of [`daily`] for six days, which starts a worker in a run and a session of its own on
/// each of them. The events `shared` come on the third day, each of a run and a session of two of
/// them, and late events on the ninth and the twelfth day: one of the session of the worker of the
/// third day, and one of the session of the lead on that day.
fn workers_that_share(log: &mut Log, day: u8, second: u64, shared: &[(u8, u8)]) {
    let lead = (run_id(1), agent_id(1), session_id(100 + day));
    let worker = (run_id(100 + day), agent_id(100 + day), session_id(50 + day));
    if day < 6 {
        daily(log, day, None, second);
        let of = (worker.0, worker.1);
        log.run(second + 2, worker.0, &format!("worker-{day}"));
        log.agent(second + 2, of, Some(lead.1), "worker", Hosting::OwnSession);
        log.session(second + 3, of, worker.2);
        log.turn(second + 4, worker);
        log.ended(second + 6, of, worker.2);
        log.finished(second + 6, of);
        log.run_ended(second + 7, worker.0, RunOutcome::Met);
    }
    match day {
        2 => {
            for (run, session) in shared {
                log.turn(
                    second + 5,
                    (run_id(*run), agent_id(*run), session_id(*session)),
                );
            }
        }
        8 => log.turn(second, (run_id(102), agent_id(102), session_id(52))),
        11 => log.turn(second, (run_id(1), agent_id(1), session_id(102))),
        _ => {}
    }
}

/// A worker in a run of its own that the agent of [`daily`] hosts in its session of the third day
/// and that works there: each event of it names its run and the session of its lead.
fn a_worker_at_work(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    if day == 2 {
        let of = (run_id(60), agent_id(60));
        log.run(second + 2, of.0, "worker");
        log.agent(
            second + 2,
            of,
            Some(agent_id(1)),
            "worker",
            Hosting::InSession,
        );
        log.turn(second + 2, (of.0, of.1, session_id(102)));
        log.finished(second + 3, of);
        log.run_ended(second + 3, of.0, RunOutcome::Met);
    }
}

/// The agent of [`daily`] for six days, beside a session by hand of the third day whose run the
/// ingest closes an hour after its end. The agent's session of that day names the run of the
/// session by hand, so that the two are one group. Where `later`, its session of the fourth day
/// names that run as well, and where `home`, the session by hand names the run of the agent. Late
/// events come on the ninth and the twelfth day, of the session by hand and of the agent's session
/// of the third day.
fn by_hand_that_shares(log: &mut Log, day: u8, second: u64, later: bool, home: bool) {
    if day < 6 {
        daily(log, day, None, second + 10);
    }
    let (run, agent) = (run_id(1), agent_id(1));
    let by_hand = by_hand_of(log, "by-hand");
    match day {
        2 => {
            log.by_hand_in(second, "by-hand", workspace(1));
            log.turn(second + 1, by_hand);
            if home {
                log.turn(second + 2, (run, agent, by_hand.2));
            }
            log.turn(second + 12, (by_hand.0, agent, session_id(102)));
            if later {
                log.turn(second + 12, (by_hand.0, agent, session_id(103)));
            }
            log.end(second + 3, by_hand, EndCause::Closed {}, Source::Hook);
            log.run_ended(second + 3 + 3600, by_hand.0, RunOutcome::Closed);
        }
        8 => log.turn(second, by_hand),
        11 => log.turn(second, (run, agent, session_id(102))),
        _ => {}
    }
}

/// The parts that the tree names of six days of a play, on the day after them, each by its
/// sessions: `s2` is the session of the agent of [`daily`] on the third day, `w2` that of the worker
/// of that day, and `h` the session by hand; `a` is a worker with no session of its own.
fn parts_of(play: Play) -> String {
    let mut log = Log::new();
    for day in 0..6 {
        play(&mut log, day, None, u64::from(day) * DAY + 100);
    }
    let mut names = BTreeMap::from([(by_hand_of(&log, "by-hand").2, "h".to_owned())]);
    for day in 0..6 {
        names.insert(session_id(100 + day), format!("s{day}"));
        names.insert(session_id(50 + day), format!("w{day}"));
    }
    let mut never = Daemon::new(false);
    never.take(&log.texts);
    let ended = of(&never.followers).0.ended(time(7 * DAY));
    let mut parts: Vec<String> = (ended.iter())
        .map(|group| {
            let mut sessions: Vec<&str> = (group.sessions.iter())
                .map(|session| names[session].as_str())
                .collect();
            sessions.sort_unstable();
            if sessions.is_empty() {
                "a".to_owned()
            } else {
                sessions.join("+")
            }
        })
        .collect();
    parts.sort_unstable();
    parts.join(" ")
}

/// What shares an event with the rest of its group is no part: a worker whose run an event of its
/// lead's session names, a worker whose session an event places in the run of its lead, a session
/// with a run that a later session of its agent names, and a session with another beside it that
/// names the run of the agent, and a worker that works in the session of its lead, which hosts it.
/// The sessions after such a session stay with it. A session with what it alone shares is a part.
/// Every answer equals that of projections that never fold at the end of each day, before
/// and after the fold, through the hub and through the net, as late events of what shares come.
#[test]
fn what_shares_an_event_with_the_rest_of_its_group_is_no_part() {
    let plays: [(&str, Play, &str); 8] = [
        (
            "nothing is shared",
            |log, day, _, at| workers_that_share(log, day, at, &[]),
            "s1 s2 s3 s4 w0 w1 w2 w3 w4 w5",
        ),
        (
            "the lead's session in the worker's run",
            |log, day, _, at| workers_that_share(log, day, at, &[(102, 102)]),
            "s1 w0 w1 w3 w4 w5",
        ),
        (
            "the worker's session in the lead's run",
            |log, day, _, at| workers_that_share(log, day, at, &[(1, 52)]),
            "s1 s2 s3 s4 w0 w1 w3 w4 w5",
        ),
        (
            "the lead's latest session in the worker's run",
            |log, day, _, at| workers_that_share(log, day, at, &[(102, 105)]),
            "s1 s2 s3 s4 w0 w1 w3 w4 w5",
        ),
        (
            "a worker that its lead hosts works in the lead's session",
            |log, day, before, at| {
                workers_that_share(log, day, at, &[]);
                a_worker_at_work(log, day, before, at);
            },
            "s1 w0 w1 w2 w3 w4 w5",
        ),
        (
            "a session by hand whose run a session of the agent names",
            |log, day, _, at| by_hand_that_shares(log, day, at, false, false),
            "h+s2 s1 s3 s4",
        ),
        (
            "a session by hand whose run two sessions of the agent name",
            |log, day, _, at| by_hand_that_shares(log, day, at, true, false),
            "s1",
        ),
        (
            "a session by hand whose run a session of the agent names, and which names the agent's",
            |log, day, _, at| by_hand_that_shares(log, day, at, false, true),
            "s1",
        ),
    ];
    for (name, play, parts) in plays {
        assert_eq!(
            parts_of(play),
            parts,
            "{name}: look at Tree::piece in {FOLD}"
        );
        for hub in [true, false] {
            days(play, 1, hub, &format!("{name}, hub {hub},"));
        }
    }
}

/// The agent of [`daily`] for the days before `sessions`, which starts a worker in a run of its own
/// on the second day, with no end of its own, and whose run ends that day; where `ends` names a
/// day, the agent finishes with its run on that day after its session.
fn a_worker_of(
    log: &mut Log,
    day: u8,
    second: u64,
    hosting: Hosting,
    sessions: u8,
    ends: Option<u8>,
) {
    if day < sessions {
        daily(log, day, None, second);
    }
    let (run, worker) = (run_id(50), agent_id(50));
    if day == 1 {
        log.run(second + 2, run, "worker");
        let parent = Some(agent_id(1));
        log.agent(second + 2, (run, worker), parent, "worker", hosting);
        log.run_ended(second + 4, run, RunOutcome::Met);
    }
    if ends == Some(day) {
        log.finished(second + 5, (run_id(1), agent_id(1)));
        log.run_ended(second + 6, run_id(1), RunOutcome::Met);
    }
}

/// The worker of [`a_worker_of`], hosted in the second of five sessions of its lead, and on the
/// eighth day a second end of its run, which names the run alone.
fn a_worker_back_by_its_run(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    a_worker_of(log, day, second, Hosting::InSession, 5, None);
    if day == 7 {
        log.run_ended(second, run_id(50), RunOutcome::Met);
    }
}

/// The worker of [`a_worker_of`], hosted in the second of five sessions of its lead, and on the
/// eighth day its own end, which names the worker.
fn a_worker_back_by_its_end(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    a_worker_of(log, day, second, Hosting::InSession, 5, None);
    if day == 7 {
        log.finished(second, (run_id(50), agent_id(50)));
    }
}

/// A worker in a run of its own that its lead hosts in a session of its own stands with that
/// session while the lead stands: the end of the worker reads the end of that session where it has
/// none of its own or that session ended earlier. The run of the worker and its own end come once
/// more on the eighth day, and every answer equals that of projections that never fold at the end
/// of each day, before and after the fold, through the hub and through the net.
#[test]
fn a_worker_that_its_lead_hosts_stands_with_the_session_that_hosts_it() {
    let plays: [(&str, Play); 2] = [
        ("an end of its run", a_worker_back_by_its_run),
        ("its own end", a_worker_back_by_its_end),
    ];
    for (by, play) in plays {
        for hub in [true, false] {
            let what = format!("a worker that its lead hosts, then {by}, hub {hub},");
            days(play, 1, hub, &what);
        }
    }
}

/// The worker of [`a_worker_of`], started in the latest of two sessions of its lead, which finishes
/// with its run on the third day, and on the eighth day a second end of the worker's run.
fn a_worker_of_a_lead_that_ended(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    a_worker_of(log, day, second, Hosting::OwnSession, 2, Some(2));
    if day == 7 {
        log.run_ended(second, run_id(50), RunOutcome::Met);
    }
}

/// The worker of [`a_worker_of`], started in the second of three sessions of its lead, which finishes
/// with its run on the third day, and on the eighth day a second end of the worker's run.
fn a_worker_between_of_a_lead_that_ended(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    a_worker_of(log, day, second, Hosting::OwnSession, 3, Some(2));
    if day == 7 {
        log.run_ended(second, run_id(50), RunOutcome::Met);
    }
}

/// A worker in a run of its own folds as a part, and then the group of its lead, which finished
/// with its run. An event on the eighth day that names the worker's run alone brings the worker
/// back, and in the next round of the net the group of its lead, on which the start of each agent
/// of the run leans by its parent: where the lead started it in its latest session, which folded
/// with the lead's group, or in a session between its first and its latest, which folded as a part
/// of its own. Every answer equals that of projections that never fold at
/// the end of each day, before and after the fold, through the hub and through the net.
#[test]
fn a_worker_that_comes_back_by_its_run_alone_brings_back_its_lead() {
    let plays: [(&str, Play); 2] = [
        ("the lead's latest session", a_worker_of_a_lead_that_ended),
        (
            "a session between the lead's first and latest",
            a_worker_between_of_a_lead_that_ended,
        ),
    ];
    for (host, play) in plays {
        for hub in [true, false] {
            let what = format!("a worker of a lead that ended, started in {host}, hub {hub},");
            days(play, 1, hub, &what);
        }
    }
}

/// The agent of [`daily`], two hours into each day, beside the chain of [`chain`] for five days,
/// which a person resumes again on the eleventh day from its last session; a turn of the agent's
/// session of the second day names the run of the chain. So the agent and the chain are one
/// group, and the piece of that session holds every session of the chain that stands.
fn daily_beside_a_chain(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    match day {
        0..=4 => chain(log, day, before, second),
        10 => chain(log, day, Some(4), second),
        _ => {}
    }
    daily(log, day, before, second + 7200);
    if day == 1 {
        let first = ExternalId::from_reported("chain-0").expect("an id");
        let root = RunId::derived(SessionId::derived(&log.harness, None, &first));
        log.turn(second + 7202, (root, agent_id(1), session_id(101)));
    }
}

/// A session folds as a part only where no other session of its piece keeps what a part that
/// folded left it (`Kept`), which the record of a part does not hold: the piece of the agent's
/// session of the second day holds the latest session of the chain, which keeps the session that
/// it continues and stands under the agent of the chain, to which the parts of the chain left
/// their count, so it stays. The chain resumed on the eleventh day reads its generations and what
/// its sessions continue as in projections that never fold. Every answer equals theirs at the end
/// of each day, before and after the fold, through the hub and through the net.
#[test]
fn a_session_whose_piece_holds_a_session_that_keeps_a_folded_one_does_not_fold() {
    for hub in [true, false] {
        let what = format!("an agent beside a chain that a turn joins, hub {hub},");
        days(daily_beside_a_chain, 1, hub, &what);
    }
}

/// The agent of [`daily`], two hours into each day, beside a session by hand of the first day
/// whose agent starts a session of its own in the run of that session on each of the next four
/// days and on the eleventh day, none continuing another, and whose run the ingest closes an hour
/// after each ends; a turn of the daily agent's session of the second day names that run. So the
/// two agents are one group, and the piece of that session holds the agent by hand.
fn daily_beside_an_agent_by_hand(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    let (run, agent, _) = by_hand_of(log, "by-hand");
    let session = match day {
        0 => Some(log.by_hand_in(second, "by-hand", workspace(1)).2),
        1..=4 | 10 => {
            let session = session_id(200 + day);
            log.session(second + 1, (run, agent), session);
            Some(session)
        }
        _ => None,
    };
    if let Some(session) = session {
        let ids = (run, agent, session);
        log.turn(second + 2, ids);
        log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
        log.run_ended(second + 3 + 3600, run, RunOutcome::Closed);
    }
    daily(log, day, before, second + 7200);
    if day == 1 {
        log.turn(second + 7202, (run, agent_id(1), session_id(101)));
    }
}

/// A session folds as a part only where no other agent of its piece holds what its sessions that
/// folded as parts left it (`Left`), which the record of a part does not hold: the piece of the
/// daily agent's session of the second day holds the agent by hand, whose sessions between its
/// first and its latest folded, so it stays. The session of the eleventh day reads its generation
/// as in projections that never fold. Every answer equals theirs at the end of each day, before
/// and after the fold, through the hub and through the net.
#[test]
fn a_session_whose_piece_holds_an_agent_that_parts_left_to_does_not_fold() {
    for hub in [true, false] {
        let what = format!("an agent beside an agent by hand that a turn joins, hub {hub},");
        days(daily_beside_an_agent_by_hand, 1, hub, &what);
    }
}

/// What differs between the three kept up and the three rebuilt from the whole log, as a hub
/// takes the log in batches of 1, 3 and 64 with a fold after each, beside the rebuild of a start
/// (`refolded_as_followed`): one line for each size of batch at which they differ.
fn restarts(texts: &[String]) -> Vec<String> {
    let answers = |_: &Followers, _: &Group| Ok(Vec::new());
    let refolding = Refolding {
        folding: Folding::new(hold(), Duration::from_millis(EVERY_MS).expect("a duration")),
        mark: mark(),
        families: &[],
        answers: &answers,
    };
    let mut unequal = Vec::new();
    for batch in [1, 3, 64] {
        let mut log = store();
        let rows: [&mut dyn FoldedWrite; 2] =
            [&mut MemoryFolds::default(), &mut MemoryFolds::default()];
        let size = NonZeroUsize::new(batch).expect("not zero");
        if let Err(differs) =
            refolded_as_followed(&mut log, rows, || followers(true), texts, size, &refolding)
        {
            unequal.push(format!("batches of {batch}: {differs}"));
        }
    }
    unequal
}

/// Three sessions start in one second at one workspace and end, beside a session that works each
/// day, and a late turn of one of them brings its group back after the fold, each of the three in
/// turn. The places keep the earliest start that the log names at the workspace, which no fold
/// and no session that comes back moves, so whichever came back, a restart over the log in
/// batches of 1, 3 and 64 gives the projections kept up, and the answers are those of projections
/// that never fold.
#[test]
fn equal_starts_at_one_workspace_keep_one_start_whichever_session_comes_back() {
    for late in 0..3 {
        let mut log = Log::new();
        let (first, other) = (workspace(1), workspace(2));
        log.record(0, first, ("/home/a/one", "/srv/one"));
        log.record(0, other, ("/home/a/two", "/srv/one"));
        let ended: Vec<Ids> = ["one", "two", "three"]
            .into_iter()
            .map(|name| log.by_hand_in(10, name, first))
            .collect();
        for ids in &ended {
            log.turn(11, *ids);
            log.end(12, *ids, EndCause::Closed {}, Source::Hook);
            log.run_ended(12 + 3600, ids.0, RunOutcome::Closed);
        }
        let stays = log.by_hand_in(20, "stays", other);
        let world = World::of(&log.texts);
        let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
        take_both(&log, 0, &mut folds, &mut never);
        for day in 2..=5 {
            let from = log.texts.len();
            log.turn(day * DAY, stays);
            take_both(&log, from, &mut folds, &mut never);
            folds.fold(time(day * DAY), hold());
        }
        assert_eq!(
            folds.folded, 3,
            "the three ended past the hold and folded: {FOLD}"
        );
        let from = log.texts.len();
        log.turn(6 * DAY, ended[late]);
        take_both(&log, from, &mut folds, &mut never);
        assert_eq!(
            folds.back, 1,
            "the late turn brought its group back: {FOLD}"
        );
        same(&folds, &never, &world, time(6 * DAY), "after a late turn");
        assert_eq!(
            of(&folds.followers)
                .0
                .place(other)
                .map(|place| place.workspace),
            Some(first),
            "the place shows by the earliest start: {FOLD}"
        );
        assert_eq!(
            restarts(&log.texts),
            Vec::<String>::new(),
            "a late turn of session {late} of three that started in one second: {FOLD}"
        );
    }
}

/// A session of a run that Hive made starts at one workspace of a place, ends and folds; a start
/// of it that is earlier, at a workspace of another place, comes late and stands in place of the
/// first. Neither states an id of the harness, so each is an event of its own, where a start that
/// states the id of another would be that event again and take its place in the log. Both starts
/// count for their workspaces, whatever folded between them, so the place of the first still shows
/// by it, before a later session of the place, as in projections that never fold and in a restart
/// over the log in batches of 1, 3 and 64.
#[test]
fn a_late_earlier_start_of_a_folded_session_leaves_its_first_start_counted() {
    let mut log = Log::new();
    let (elsewhere, first, other) = (workspace(1), workspace(2), workspace(3));
    log.record(0, elsewhere, ("/home/a/one", "/srv/one"));
    log.record(0, first, ("/home/a/two", "/srv/two"));
    log.record(0, other, ("/home/a/three", "/srv/two"));
    let moved = (run_id(1), agent_id(1), session_id(1));
    log.run(20, moved.0, "moved");
    log.agent(20, (moved.0, moved.1), None, "root", Hosting::OwnSession);
    let started = session::Started {
        harness: log.harness.clone(),
        workspace: first,
        harness_id: None,
    };
    let envelope = (moved.0, Some(moved.1), Some(moved.2));
    log.push(20, envelope, None, started.into());
    log.turn(21, moved);
    log.end(22, moved, EndCause::Closed {}, Source::Hook);
    log.run_ended(22 + 3600, moved.0, RunOutcome::Closed);
    let stays = log.by_hand_in(30, "stays", other);
    let world = World::of(&log.texts);
    let (mut folds, mut never) = (Daemon::new(true), Daemon::new(false));
    take_both(&log, 0, &mut folds, &mut never);
    let from = log.texts.len();
    log.turn(2 * DAY, stays);
    take_both(&log, from, &mut folds, &mut never);
    assert_eq!(folds.fold(time(2 * DAY), hold()), [moved.0]);

    let from = log.texts.len();
    // The session of the tests starts at the workspace `elsewhere`.
    log.session(10, (moved.0, moved.1), moved.2);
    log.turn(2 * DAY + 10, stays);
    take_both(&log, from, &mut folds, &mut never);
    assert!(
        folds.followers.holds(&Key::Session(moved.2)),
        "the late start brought its group back: {FOLD}"
    );
    same(
        &folds,
        &never,
        &world,
        time(2 * DAY + 10),
        "after a late start",
    );
    assert_eq!(
        of(&folds.followers)
            .0
            .place(other)
            .map(|place| place.workspace),
        Some(first),
        "the place shows by the first start of the session, which an earlier one replaced: {FOLD}"
    );
    assert_eq!(
        restarts(&log.texts),
        Vec::<String>::new(),
        "a late earlier start of a folded session: {FOLD}"
    );
}

/// That the groups of `tree` that ended before `before`, read a group at a time (`Tree::ended_of`,
/// from each run that the tree shows), are those that `Parted::ended` reads from the whole tree,
/// and that `Parted::ended_among` gives for some runs the groups of those runs, and that each read
/// gives its groups in the order in which the whole tree gives them: the workers, the sessions, and
/// then the rest. Each group whose run the tree holds (`Tree::group`) is read by that run. A group
/// whose run the tree holds nothing of is a session that folds as a part, named by the run of its
/// id, and that run gives none: the part is read through another run of its group, as above. Gives
/// how many such parts there are.
fn ended_of_reads_as_ended(tree: &Tree, before: Timestamp, when: &str) -> usize {
    let mut ended = tree.ended(before);
    let mut by_another = 0;
    for group in &ended {
        let by_its_run = tree.ended_of(group.run, before);
        if tree.group(group.run).is_some() {
            assert!(
                by_its_run.contains(group),
                "{when}: a group whose run the tree holds is read by that run, {:?}: {FOLD}",
                group.run
            );
            continue;
        }
        assert!(
            (group.sessions.iter()).any(|session| RunId::derived(*session) == group.run),
            "{when}: a group named by a run that the tree holds nothing of is a session that folds \
             as a part, named by the run of its id, {:?}: {FOLD}",
            group.run
        );
        assert!(
            by_its_run.is_empty(),
            "{when}: the run of the id of a session that folds as a part, which the tree holds \
             nothing of, gives no group, {:?}: {FOLD}",
            group.run
        );
        by_another += 1;
    }
    let mut read: Vec<Group> = Vec::new();
    for shown in tree.runs() {
        let groups = tree.ended_of(shown.id, before);
        let in_order: Vec<&Group> = (ended.iter())
            .filter(|group| groups.contains(group))
            .collect();
        assert_eq!(
            in_order,
            groups.iter().collect::<Vec<_>>(),
            "{when}: a read of one group gives its groups in the order of the whole tree: {FOLD}"
        );
        assert_eq!(
            tree.ended_among(&BTreeSet::from([Key::Run(shown.id)]), before),
            groups,
            "{when}: a rebuild that asks for one run reads the group of that run: {FOLD}"
        );
        for session in tree.group(shown.id).into_iter().flat_map(|of| of.sessions) {
            assert_eq!(
                tree.ended_among(&BTreeSet::from([Key::Session(session)]), before),
                groups,
                "{when}: a session leads to the group of its run: {FOLD}"
            );
        }
        for group in groups {
            if !read.contains(&group) {
                read.push(group);
            }
        }
    }
    let shown: BTreeSet<RunId> = tree.runs().iter().map(|run| run.id).collect();
    assert_eq!(
        tree.ended_among(&shown.iter().copied().map(Key::Run).collect(), before),
        ended,
        "{when}: every run that the tree shows, asked for at once, gives each group once and in \
         order: {FOLD}"
    );
    let (one, other): (Vec<RunId>, Vec<RunId>) =
        shown.iter().partition(|run| run.as_bytes()[15] % 2 == 0);
    for some in [one, other] {
        let some: BTreeSet<RunId> = some.into_iter().collect();
        let of_some: Vec<Group> = (some.iter())
            .flat_map(|run| tree.ended_of(*run, before))
            .collect();
        let expected: Vec<&Group> = (ended.iter())
            .filter(|group| of_some.contains(group))
            .collect();
        let given = tree.ended_among(&some.into_iter().map(Key::Run).collect(), before);
        assert_eq!(
            given.iter().collect::<Vec<_>>(),
            expected,
            "{when}: some runs give the groups that they lead to and no other: {FOLD}"
        );
    }
    ended.sort_by_key(|group| group.run);
    read.sort_by_key(|group| group.run);
    assert_eq!(
        read, ended,
        "{when}: the groups read a group at a time are those that the whole tree gives: {FOLD}"
    );
    by_another
}

/// The groups that ended, read a group at a time (`Tree::ended_of`), are those that the whole
/// tree gives (`Parted::ended`), on every golden log at each of its checkpoints and thirty days
/// after the latest start of a run in it, so that a caller that found them once reads again
/// whether each still ended at the cost of that group alone. Each group whose run the tree holds
/// is read by that run, and a session that folds as a part, whose own run the tree holds nothing
/// of, is read through another run of its group: some do so in the golden logs. A run that the
/// tree holds nothing of gives none.
#[test]
fn the_groups_that_ended_read_a_group_at_a_time_are_those_of_the_whole_tree() {
    let mut groups = 0;
    let mut by_another = 0;
    for folder in golden() {
        let log = GoldenLog::read(&folder).unwrap_or_else(|why| panic!("{why}"));
        let name = folder.display().to_string();
        let mut never = Daemon::new(false);
        let mut from = 0;
        for checkpoint in &log.views.checkpoints {
            let until = checkpoint.after as usize;
            for batch in log.texts[from..until].chunks(BATCH) {
                never.take(batch);
            }
            from = until;
            let (tree, _, _) = of(&never.followers);
            let when = format!("{name} at {until}");
            by_another += ended_of_reads_as_ended(tree, checkpoint.at, &when);
        }
        for batch in log.texts[from..].chunks(BATCH) {
            never.take(batch);
        }
        let (tree, _, _) = of(&never.followers);
        let latest = (tree.runs().iter())
            .map(|run| run.started_at)
            .max()
            .unwrap_or(Timestamp::MIN);
        let after =
            Timestamp::from_unix_millis(latest.unix_millis() + 30 * 86_400_000).expect("a time");
        by_another += ended_of_reads_as_ended(tree, after, &format!("{name} at its end"));
        groups += tree.ended(after).len();
        let none = by_hand_of(&Log::new(), "a session that no log of the kit holds").0;
        assert!(
            tree.ended_of(none, after).is_empty(),
            "{name}: a run that the tree holds nothing of gives no group: {FOLD}"
        );
    }
    assert!(groups > 0, "the golden logs end groups");
    assert!(
        by_another > 0,
        "the golden logs end a session as a part whose own run the tree holds nothing of"
    );
}

/// The lead of [`daily`] for three days, which on the second day starts two workers in runs of
/// their own, whose runs stand in the other order from their agents: the
/// worker of the lesser agent has the greater run. Both finish with their runs that day.
fn two_workers_out_of_order(log: &mut Log, day: u8, before: Option<u8>, second: u64) {
    daily(log, day, before, second);
    if day != 1 {
        return;
    }
    for (run, worker) in [(run_id(202), agent_id(101)), (run_id(201), agent_id(102))] {
        log.run(second + 2, run, "worker");
        let parent = Some(agent_id(1));
        log.agent(
            second + 2,
            (run, worker),
            parent,
            "worker",
            Hosting::OwnSession,
        );
        log.finished(second + 3, (run, worker));
        log.run_ended(second + 4, run, RunOutcome::Met);
    }
}

/// The workers of a group that ended, read from the group alone (`Tree::ended_of`), come in the
/// order of their runs, as the whole tree gives them (`Parted::ended`), also where the order of
/// their agents, in which the tree finds them, is the other.
#[test]
fn the_workers_of_one_group_come_in_the_order_of_their_runs() {
    let mut log = Log::new();
    for day in 0..3 {
        two_workers_out_of_order(&mut log, day, None, u64::from(day) * DAY + 100);
    }
    let mut never = Daemon::new(false);
    give(&mut never, &log.texts, true);
    let (tree, _, _) = of(&never.followers);
    let before = time(4 * DAY);
    let workers: Vec<RunId> = (tree.ended(before).iter())
        .map(|group| group.run)
        .filter(|run| [run_id(201), run_id(202)].contains(run))
        .collect();
    assert_eq!(
        workers,
        [run_id(201), run_id(202)],
        "the two workers end as parts, in the order of their runs: {FOLD}"
    );
    let read = tree.ended_of(run_id(1), before);
    let workers: Vec<RunId> = (read.iter())
        .map(|group| group.run)
        .filter(|run| [run_id(201), run_id(202)].contains(run))
        .collect();
    assert_eq!(
        workers,
        [run_id(201), run_id(202)],
        "the workers of one group read from it alone come in the order of their runs: {FOLD}"
    );
    ended_of_reads_as_ended(
        tree,
        before,
        "two workers whose runs stand against their agents",
    );
}

/// An agent of [`daily`] whose run never starts, for four days: the tree holds the run, which
/// the start of the agent names, and shows it not.
fn daily_in_a_run_that_never_starts(log: &mut Log, day: u8, _: Option<u8>, second: u64) {
    let (run, agent) = (run_id(1), agent_id(1));
    if day == 0 {
        log.agent(second, (run, agent), None, "daily", Hosting::OwnSession);
    }
    let ids = (run, agent, session_id(100 + day));
    log.session(second + 1, (run, agent), ids.2);
    log.turn(second + 2, ids);
    log.end(second + 3, ids, EndCause::Closed {}, Source::Hook);
}

/// A group that the tree holds but that shows no run gives none, read from any of its runs, as
/// the whole tree, which reads the runs that it shows, gives none of it: also where sessions of
/// its agent between the first and the latest ended.
#[test]
fn a_group_that_shows_no_run_gives_none() {
    let mut log = Log::new();
    for day in 0..4 {
        daily_in_a_run_that_never_starts(&mut log, day, None, u64::from(day) * DAY + 100);
    }
    let mut never = Daemon::new(false);
    give(&mut never, &log.texts, true);
    let (tree, _, _) = of(&never.followers);
    let before = time(5 * DAY);
    let group = tree
        .group(run_id(1))
        .expect("the tree holds the run that the agent names");
    assert!(
        tree.runs().is_empty(),
        "the tree shows no run of the group: {FOLD}"
    );
    assert!(
        tree.ended(before).is_empty(),
        "the whole tree gives none: {FOLD}"
    );
    for run in &group.runs {
        assert!(
            tree.ended_of(*run, before).is_empty(),
            "a group that shows no run gives none, read from {run:?}: {FOLD}"
        );
    }
}
