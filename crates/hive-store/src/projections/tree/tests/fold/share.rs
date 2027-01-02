//! A piece of a group that shares an event with the rest of it is no part, for an event of every
//! kind at every place and for every way in which the data of an event points at what another
//! names: after each step of a play, what the tree, the activity, the decisions, the times and the
//! costs answer of each run, agent and session is what projections that never fold answer.

use std::fs;
use std::path::Path;

use hive_core::cost::{PriceTable, PriceTableFields};
use serde_json::{Value, json};

use super::*;
use crate::projections::cost::Cost;
use crate::projections::cost::day::Zone;
use crate::projections::tree::fold::reported_on;

/// The run, the agent and the session of the lead or of its worker, by the side, each on a side of
/// its own.
type Spot = [usize; 3];

/// The sides of an event of the lead and of one of its worker.
const LEAD: usize = 0;
const WORKER: usize = 1;

/// The places at which an event names both sides.
const MIXED: [Spot; 6] = [
    [WORKER, WORKER, LEAD],
    [WORKER, LEAD, LEAD],
    [LEAD, WORKER, LEAD],
    [LEAD, LEAD, WORKER],
    [LEAD, WORKER, WORKER],
    [WORKER, LEAD, WORKER],
];

/// What stands at the start of a play: how many sessions the lead has, of which its second is the
/// one that it shares, or none for a drawn log, in which any agent may have several; whether the
/// worker works in one of its own; whether the lead started it, since a worker that it did not start
/// is of a group of its own; and whether the late events of the worker are of its run alone, so that
/// they do not say that its session went on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape {
    pub(super) sessions: u8,
    pub(super) own: bool,
    pub(super) child: bool,
    pub(super) run_alone: bool,
}

/// The run, the agent and the session of a side: of the lead's sessions the one that it shares.
fn ids(shape: Shape, side: usize) -> Ids {
    if side == WORKER {
        (run_id(2), agent_id(2), session_id(50))
    } else {
        let shared = 100 + u8::from(shape.sessions > 1);
        (run_id(1), agent_id(1), session_id(shared))
    }
}

/// The start of a play: a lead that stands with its sessions, all but the latest ended, and a
/// worker of it in a run of its own.
fn start(log: &mut Log, shape: Shape) {
    let (run, agent, _) = ids(shape, LEAD);
    log.run(10, run, "lead");
    log.agent(10, (run, agent), None, "lead", Hosting::OwnSession);
    for n in 0..shape.sessions {
        let second = 20 + 100 * u64::from(n);
        let of = (run, agent, session_id(100 + n));
        log.session(second, (run, agent), of.2);
        log.turn(second + 1, of);
        log.call(second + 2, of);
        if n + 1 < shape.sessions {
            log.ended(second + 90, (run, agent), of.2);
        }
    }
    let worker = ids(shape, WORKER);
    let of = (worker.0, worker.1);
    let hosting = if shape.own {
        Hosting::OwnSession
    } else {
        Hosting::InSession
    };
    log.run(130, of.0, "worker");
    log.agent(130, of, shape.child.then_some(agent), "worker", hosting);
    if shape.own {
        log.session(131, of, worker.2);
        log.turn(132, worker);
        log.call(133, worker);
    }
}

/// The end of the worker, with its run.
fn worker_ends(log: &mut Log, shape: Shape) {
    let worker = ids(shape, WORKER);
    let of = (worker.0, worker.1);
    if shape.own {
        log.ended(180, of, worker.2);
    }
    log.finished(181, of);
    log.run_ended(182, of.0, RunOutcome::Met);
}

/// Draws numbers from a seed: the same seed draws the same play.
struct Draws(u64);

impl Draws {
    /// A number below `most`.
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut drawn = self.0;
        drawn = (drawn ^ (drawn >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        drawn = (drawn ^ (drawn >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        drawn ^= drawn >> 31;
        usize::try_from(drawn % u64::try_from(most).expect("a number")).expect("a number")
    }

    /// One of some.
    fn of<T: Copy>(&mut self, some: &[T]) -> T {
        some[self.below(some.len())]
    }
}

/// The golden lines of a kind.
fn golden_of(kind: &str) -> Vec<Value> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../hive-core/golden");
    let text = fs::read_to_string(folder.join(kind).join("v1.jsonl"));
    (text.expect("the golden lines of a kind").lines())
        .map(|line| serde_json::from_str(line).expect("a line"))
        .collect()
}

/// A golden line of each kind that this build knows: of those of a kind the first that names the
/// most of a run, an agent and a session.
fn golden_lines() -> Vec<Value> {
    let names = |line: &Value| {
        let named = NAMES.iter().filter(|name| !line[**name].is_null());
        named.count()
    };
    (Data::KINDS.iter())
        .map(|kind| {
            let lines = golden_of(kind).into_iter().rev();
            (lines.max_by_key(names)).unwrap_or_else(|| panic!("a golden line of {kind}"))
        })
        .collect()
}

/// What the envelope of an event names, in the order of a [`Spot`].
const NAMES: [&str; 3] = ["run", "agent", "session"];

/// A version of a kind that this build does not read.
const LATER: u32 = 999;

/// A golden line at a place, at a second: what the line does not name, the event does not name, and
/// one without a session names no turn. An event is read, so that it says what its data names, but
/// for one of a [`LATER`] version.
fn at_place(log: &mut Log, second: u64, line: &Value, shape: Shape, spot: Spot) {
    let mut event = line.clone();
    log.made += 1;
    event["id"] = json!(EventId::new(time(second), wide(7, log.made)));
    event["at"] = json!(time(second));
    let [run, agent, session] = spot.map(|side| ids(shape, side));
    for (name, id) in NAMES
        .into_iter()
        .zip([json!(run.0), json!(agent.1), json!(session.2)])
    {
        if !event[name].is_null() {
            event[name] = id;
        }
    }
    if event["session"].is_null() {
        event["turn"] = Value::Null;
    }
    if event["kind"] == "timer.fired" {
        // The job of a timer begins before its event, and not before the timer was due.
        for name in ["due", "began"] {
            event["data"][name] = event["at"].clone();
        }
        event["data"]["late"] = Value::Null;
    }
    let text = event.to_string();
    let read = event["version"] != json!(LATER);
    assert_eq!(event_of(&text).is_some(), read, "{text}");
    log.texts.push(text);
}

/// The ways in which an event of one side points at the other by what its data names: a question
/// that the other side answers, takes away, puts off or lets expire, a timer that ends on the other
/// side, a question that its own side answers with no session, so that a session asked it and the
/// agent answered it, a message and a task for its agent, and a worker that a harness reported in
/// its session, by an event of the one side in a session of the other, or as the hooks write it,
/// with its start or without; a report of a source about a call of the other side, which comes
/// after the call or before it; and an event of each side in a session whose start never comes.
///
/// Each with whether it links the two sides, so that neither folds while the other stands: no
/// projection that folds joins a message or a task on the agent that it names.
const POINTS: [(&str, bool); 15] = [
    ("question answered", true),
    ("question withdrawn", true),
    ("question deferred", true),
    ("question expired", true),
    ("timer fired", true),
    ("timer cancelled", true),
    ("own question", false),
    ("message", false),
    ("task", false),
    ("reported in", true),
    ("worker ends", false),
    ("worker starts", false),
    ("report", true),
    ("report first", true),
    ("no start", true),
];

/// An event of `side` that points at the other side, alone or with the event that it points at.
fn points(log: &mut Log, what: &str, lines: &[Value], shape: Shape, side: usize) {
    let other = LEAD + WORKER - side;
    let line = |kind: &str| {
        let line = lines.iter().find(|line| line["kind"] == kind);
        line.unwrap_or_else(|| panic!("a golden line of {kind}"))
            .clone()
    };
    let agent = json!(ids(shape, other).1);
    match what {
        "question answered" | "question withdrawn" | "question deferred" | "question expired"
        | "own question" => {
            let mut raised = line("needs_you.raised");
            raised["data"]["kind"] = json!({"kind": "question"});
            let way = what.strip_prefix("question ").unwrap_or("answered");
            let mut closed = line(&format!("needs_you.{way}"));
            closed["data"]["item"] = raised["data"]["id"].clone();
            // The question is of the side that has a session in every shape.
            at_place(log, 140, &raised, shape, [side; 3]);
            closed["session"] = Value::Null;
            let by = if what == "own question" { side } else { other };
            at_place(log, 150, &closed, shape, [by; 3]);
        }
        "timer fired" | "timer cancelled" => {
            let mut set = line("timer.set");
            let mut ends = line(&what.replace("timer ", "timer."));
            ends["data"]["timer"] = set["data"]["timer"].clone();
            // Neither names a session, so that the timer alone joins the two.
            for (second, event, side) in [(140, &mut set, side), (150, &mut ends, other)] {
                event["session"] = Value::Null;
                at_place(log, second, event, shape, [side; 3]);
            }
        }
        "message" => {
            let mut sent = line("agent.message_sent");
            sent["data"]["to"] = agent;
            at_place(log, 140, &sent, shape, [side; 3]);
        }
        "task" => {
            let mut updated = line("task.updated");
            updated["data"]["owner"] = agent;
            at_place(log, 140, &updated, shape, [side; 3]);
        }
        "report" | "report first" => {
            let harness_id = json!("reported");
            for (second, kind) in [(140, "tool.called"), (145, "tool.finished")] {
                let mut call = line(kind);
                call["data"]["harness_id"] = harness_id.clone();
                call["data"]["tool"] = json!("Bash");
                at_place(log, second, &call, shape, [other; 3]);
            }
            let end = log.texts.last().expect("the end of the call");
            let end: Value = serde_json::from_str(end).expect("a line");
            let mut reported = line("tool.reported");
            reported["data"] = json!({"about": end["id"],
                "on": {"kind": "finished", "result_size": 15, "duration": 11000}});
            at_place(log, 150, &reported, shape, [side; 3]);
            if what == "report first" {
                let last = log.texts.len() - 1;
                log.texts.swap(last - 1, last);
            }
        }
        "worker ends" | "worker starts" => {
            let of = ids(shape, side);
            if what == "worker starts" {
                reported(log, 140, of, "worker-11", true);
            }
            reported(log, 150, of, "worker-11", false);
        }
        "no start" => {
            for (second, side) in [(140, side), (150, other)] {
                let (run, agent, _) = ids(shape, side);
                log.call(second, (run, agent, session_id(60)));
            }
        }
        _ => {
            let mut finished = line("agent.finished");
            let harness_id = json!("reported");
            finished["data"]["worker"] =
                json!({"session": ids(shape, other).2, "harness_id": harness_id});
            at_place(log, 140, &finished, shape, [side; 3]);
        }
    }
}

/// The start or the end of a worker that a harness reported in a session, as its hooks write it:
/// the envelope names the run of the session and the agent derived for the worker, and no session,
/// and the data names the session.
fn reported(log: &mut Log, second: u64, (run, parent, session): Ids, id: &str, starts: bool) {
    let harness_id = ExternalId::from_reported(id).expect("an id");
    let agent = AgentId::worker(session, &harness_id);
    let worker = Some(agent::Worker {
        session,
        harness_id,
    });
    let data: Data = if starts {
        agent::Started {
            parent: Some(parent),
            step: None,
            template: None,
            name: "reported".parse().expect("a name"),
            role: None,
            hosting: Hosting::InSession,
            brief: None,
            worker,
        }
        .into()
    } else {
        agent::Finished::of(AgentOutcome::Done, worker).into()
    };
    log.push(second, (run, Some(agent), None), None, data);
    let text = log.texts.last().expect("the event of the worker");
    assert!(event_of(text).is_some(), "{text}");
}

/// The projections of the fold tests, and the times and the costs.
pub(super) fn daemon(parted: bool) -> Daemon {
    let prices = PriceTable::new(PriceTableFields {
        as_of: Timestamp::MIN,
        neutral: Vec::new(),
        tokens: Vec::new(),
        uses: Vec::new(),
    })
    .expect("a table");
    let cost = Cost::new(prices, Zone::utc());
    let mut daemon = Daemon::new(parted);
    let added = if parted {
        (daemon.followers.add_parted(Time::default()))
            .and_then(|()| daemon.followers.add_parted(cost))
    } else {
        (daemon.followers.add(Time::default())).and_then(|()| daemon.followers.add(cost))
    };
    added.expect("each projection is added once");
    daemon
}

/// What they answer of the runs, the agents and the sessions of a group, or of every one that
/// memory holds, each under its id: for an agent whose sessions all stand or fold together its
/// time and what it used as well, and for a session what its events gave to the times and the
/// costs.
pub(super) fn answers(
    followers: &Followers,
    group: Option<&Group>,
    shape: Shape,
    at: Timestamp,
) -> BTreeMap<String, String> {
    let tree = of(followers).0;
    let time = followers.get::<Time>().expect("the times");
    let cost = followers.get::<Cost>().expect("the costs");
    let of_group = |key: &Key| {
        group.is_none_or(|group| match key {
            Key::Run(run) => group.runs.contains(run),
            Key::Agent(agent) => group.agents.contains(agent),
            Key::Session(session) => group.sessions.contains(session),
            _ => false,
        })
    };
    // The rows of a group are made from the spine of its runs, and those of the run under which a
    // session of it stands.
    let spine = group.map_or_else(
        || Spine::of(tree),
        |group| {
            let under = (group.sessions.iter())
                .filter_map(|session| tree.run_and_agent(*session))
                .map(|(run, _)| run);
            let runs = group.runs.iter().copied().chain(under).collect();
            Spine::of_runs(tree, &runs)
        },
    );
    let mut answers = BTreeMap::new();
    for run in tree.runs() {
        if of_group(&Key::Run(run.id)) {
            answers.insert(format!("run {}", run.id), format!("{run:?}"));
        }
        for node in tree.agents(run.id) {
            let agent = node.agent.id;
            if of_group(&Key::Agent(agent)) {
                let mut said = format!(
                    "{node:?} {:?} {:?} {:?}",
                    tree.started_at(agent),
                    tree.end(agent),
                    tree.host(agent).map(|host| host.id),
                );
                let whole = match shape.sessions {
                    0 => false,
                    1 => true,
                    _ => agent != agent_id(1),
                };
                if whole {
                    let split = time.agent(&spine, agent, at);
                    let uses = time.uses(&spine, agent, at);
                    said = format!("{said} {split:?} {uses:?}");
                }
                answers.insert(format!("agent {agent}"), said);
            }
            for session in tree.sessions(agent) {
                let id = session.id;
                if !of_group(&Key::Session(id)) {
                    continue;
                }
                let (key, line) = session_line(followers, agent, session, at);
                let lines = cost.lines_of(&spine, &[], &BTreeSet::from([id]));
                let said = format!(
                    "{key} {line} {:?} {lines:?}",
                    time.track(id).map(|track| format!("{track:?}")),
                );
                answers.insert(format!("session {id}"), said);
            }
        }
    }
    answers
}

/// A daemon that folds, with the answers that it wrote of each folded group, beside one that never
/// folds.
pub(super) struct Both {
    shape: Shape,
    folds: Daemon,
    never: Daemon,
    rows: BTreeMap<RunId, BTreeMap<String, String>>,
    taken: usize,
}

impl Both {
    pub(super) fn new(shape: Shape) -> Self {
        Self {
            shape,
            folds: daemon(true),
            never: daemon(false),
            rows: BTreeMap::new(),
            taken: 0,
        }
    }

    /// Takes what the log holds that it has not taken, through the hub or the net alone.
    pub(super) fn take(&mut self, log: &Log, hub: bool, note: &str) {
        for daemon in [&mut self.folds, &mut self.never] {
            give(daemon, &log.texts[self.taken..], hub);
        }
        self.taken = log.texts.len();
        let folded = self.folds.rows.folded().expect("the rows in memory read");
        self.rows
            .retain(|run, _| folded.iter().any(|at| at.group == *run));
        self.same(note);
    }

    /// Folds what ended a day before `day`, and gives how many groups folded.
    pub(super) fn fold(&mut self, day: u64, note: &str) -> usize {
        let (at, shape) = (time(day * DAY), self.shape);
        let rows = &mut self.rows;
        let folds = (self.folds.followers)
            .fold(
                &SimulatedClock::new(at),
                &mut Folding::new(hold(), Duration::from_millis(1).expect("a duration")),
                &mark(),
                &self.folds.store.reader(),
                &mut self.folds.rows,
                |followers, group| {
                    rows.insert(group.run, answers(followers, Some(group), shape, at));
                    Ok(Vec::new())
                },
            )
            .expect("the rows in memory are written");
        assert!(folds.failed.is_empty(), "{note}: {:?}", folds.failed);
        self.same(note);
        folds.folded.len()
    }

    /// Holds that the one that folds answers as the one that never folds.
    fn same(&self, note: &str) {
        let at = time(30 * DAY);
        let mut got = answers(&self.folds.followers, None, self.shape, at);
        for (group, rows) in &self.rows {
            for (key, said) in rows {
                let stands = got.insert(key.clone(), said.clone());
                assert!(
                    stands.is_none(),
                    "{note}: {key} of the folded group {group} stands: {FOLD}"
                );
            }
        }
        let want = answers(&self.never.followers, None, self.shape, at);
        for key in got.keys().chain(want.keys()) {
            let [got, want] = [&got, &want].map(|of| of.get(key).map_or("nothing", String::as_str));
            if got != want {
                let alike = (got.char_indices().zip(want.chars())).take_while(|((_, a), b)| a == b);
                let from = alike.count().saturating_sub(60);
                let [got, want] =
                    [got, want].map(|text| text.chars().skip(from).take(300).collect::<String>());
                panic!(
                    "{note}: {key}: look at Tree::piece in {FOLD}\n folds: {got}\n never: {want}"
                );
            }
        }
    }
}

/// Plays a log in which `shared` puts what the two sides share, before the worker ends or once it
/// has folded, through its folds and its late events, and holds after every step that nothing of
/// it is lost. Gives how many groups folded while the lead stands.
fn play(shape: Shape, (hub, learnt): Way, name: &str, shared: impl FnOnce(&mut Log)) -> usize {
    let mut log = Log::new();
    let mut both = Both::new(shape);
    let note = |step: &str| format!("{name}, {shape:?}, hub {hub}, {learnt:?}, {step}");
    start(&mut log, shape);
    let mut shared = Some(shared);
    if learnt == Learnt::Before
        && let Some(shared) = shared.take()
    {
        shared(&mut log);
    }
    worker_ends(&mut log, shape);
    both.take(&log, hub, &note("caught up"));
    let parts = both.fold(3, &note("the worker folds"));
    if let Some(shared) = shared {
        shared(&mut log);
        both.take(&log, hub, &note("what they share"));
        both.fold(3, &note("a fold after it"));
    }
    let (lead, worker) = (ids(shape, LEAD), ids(shape, WORKER));
    let of_worker = |log: &mut Log, second: u64| {
        if shape.run_alone {
            log.run_ended(second, worker.0, RunOutcome::Met);
        } else if shape.own {
            log.turn(second, worker);
        } else {
            log.finished(second, (worker.0, worker.1));
        }
    };
    of_worker(&mut log, 3 * DAY + 10);
    both.take(&log, hub, &note("a late event of the worker"));
    both.fold(5, &note("the worker folds again"));
    log.turn(5 * DAY + 10, lead);
    both.take(&log, hub, &note("a late event of the lead"));
    both.fold(7, &note("a fold after it"));
    let latest = session_id(99 + shape.sessions);
    log.ended(7 * DAY + 10, (lead.0, lead.1), latest);
    log.finished(7 * DAY + 10, (lead.0, lead.1));
    log.run_ended(7 * DAY + 11, lead.0, RunOutcome::Met);
    both.take(&log, hub, &note("the lead ends"));
    both.fold(9, &note("the lead folds"));
    of_worker(&mut log, 9 * DAY + 10);
    both.take(&log, hub, &note("an event of the worker after all folded"));
    both.fold(11, &note("a fold after that"));
    log.turn(11 * DAY + 10, lead);
    both.take(&log, hub, &note("an event of the lead after all folded"));
    parts
}

/// Whether a play goes through the hub or through the net alone, and when the log says what the
/// two sides share.
type Way = (bool, Learnt);

/// Whether what two sides share comes before the worker ends or after it folded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Learnt {
    Before,
    After,
}

/// The shapes, each through the hub and through the net alone, and through the hub again where
/// what the sides share comes late.
fn shapes() -> impl Iterator<Item = (Shape, Way)> {
    let of = |sessions| {
        [(true, true), (false, true), (true, false)].map(|(own, child)| Shape {
            sessions,
            own,
            child,
            run_alone: false,
        })
    };
    [of(1), of(3)].into_iter().flatten().flat_map(|shape| {
        let ways = [
            (true, Learnt::Before),
            (false, Learnt::Before),
            (true, Learnt::After),
        ];
        ways.map(|way| (shape, way))
    })
}

/// How many groups fold while the lead stands where the two sides share nothing: the worker in a
/// session of its own, and the lead's second session of three.
fn apart(shape: Shape) -> usize {
    if shape.own {
        usize::from(shape.sessions / 2) + 1
    } else {
        0
    }
}

/// Where nothing is shared, a worker in a session of its own folds while its lead stands, and so
/// does the lead's second session of three. A worker that the lead hosts in that session stands
/// with it, and its end is that of the session at every step.
#[test]
fn a_worker_and_a_session_that_share_nothing_fold_while_the_lead_stands() {
    for (shape, way) in shapes() {
        let parts = play(shape, way, "nothing shared", |_| {});
        assert_eq!(parts, apart(shape), "{shape:?}");
    }
}

/// An event of every kind that this build knows, at every place at which the two sides are named
/// together by what an event of the kind names. One of a kind that names one side alone is played
/// at each of the two.
#[test]
fn an_event_of_every_kind_at_every_place_that_names_both_sides_is_lost_to_neither() {
    let lines = golden_lines();
    for line in &lines {
        let named: Vec<usize> = (0..3).filter(|n| !line[NAMES[*n]].is_null()).collect();
        // What the line does not name takes the side of what it names: no place comes twice.
        let places: BTreeSet<Spot> = (MIXED.into_iter())
            .map(|spot| {
                let side = named.first().map_or(LEAD, |n| spot[*n]);
                [0, 1, 2].map(|n| if named.contains(&n) { spot[n] } else { side })
            })
            .filter(|spot| named.len() < 2 || *spot != [spot[0]; 3])
            .collect();
        for spot in places {
            let hosts = spot[2] == LEAD || line["session"].is_null();
            for (shape, way) in shapes().filter(|(shape, _)| shape.own || hosts) {
                let name = format!("{} at {spot:?}", line["kind"]);
                play(shape, way, &name, |log| {
                    at_place(log, 140, line, shape, spot);
                });
            }
        }
    }
}

/// The same of an event that this build does not read, which the costs count by its envelope.
#[test]
fn an_event_that_is_not_read_and_names_both_sides_is_lost_to_neither() {
    let lines = golden_lines();
    let line = (lines.iter()).find(|line| line["kind"] == "model_request.completed");
    let mut line = line.expect("a golden line of a request").clone();
    line["version"] = json!(LATER);
    for spot in MIXED {
        for (shape, way) in shapes().filter(|(shape, _)| shape.own || spot[2] == LEAD) {
            play(shape, way, &format!("unread at {spot:?}"), |log| {
                at_place(log, 140, &line, shape, spot);
            });
        }
    }
}

/// An end of the worker that names the run of its lead, after the end in its own run. It stands
/// while the session of the worker does not go on, so the late events are of its run alone.
#[test]
fn an_end_of_a_worker_in_the_run_of_its_lead_is_lost_to_neither() {
    for (mut shape, way) in shapes().filter(|(shape, _)| shape.own) {
        shape.run_alone = true;
        play(shape, way, "an end in the run of the lead", |log| {
            let (lead, worker) = (ids(shape, LEAD), ids(shape, WORKER));
            log.finished(190, (lead.0, worker.1));
        });
    }
}

/// A worker that ended while a worker of its own stands, in a run of its own too, which never ends
/// or ends days later.
#[test]
fn a_worker_whose_own_worker_stands_is_lost_to_neither() {
    for (shape, way) in shapes() {
        for ends in [None, Some(4 * DAY)] {
            for hosting in [Hosting::OwnSession, Hosting::InSession] {
                let name = format!("a worker of the worker, {hosting:?}, that ends at {ends:?}");
                play(shape, way, &name, |log| {
                    let (of, session) = ((run_id(3), agent_id(3)), session_id(60));
                    let parent = Some(ids(shape, WORKER).1);
                    log.run(150, of.0, "nested");
                    log.agent(150, of, parent, "nested", hosting);
                    if hosting == Hosting::OwnSession {
                        log.session(151, of, session);
                        log.call(152, (of.0, of.1, session));
                    }
                    if let Some(second) = ends {
                        if hosting == Hosting::OwnSession {
                            log.ended(second, of, session);
                        }
                        log.finished(second, of);
                        log.run_ended(second + 1, of.0, RunOutcome::Met);
                    }
                });
            }
        }
    }
}

#[test]
fn an_event_that_points_at_the_other_side_is_lost_to_neither() {
    let lines = golden_lines();
    for (what, links) in POINTS {
        for side in [LEAD, WORKER] {
            for (shape, way) in shapes().filter(|(shape, _)| shape.own) {
                let name = format!("{what} of side {side}");
                let parts = play(shape, way, &name, |log| {
                    points(log, what, &lines, shape, side);
                });
                // What the second session of the lead shares with the run or the agent alone makes
                // them one: a question that the agent answered, and a worker of the session.
                let within = ["own question", "worker ends", "worker starts"].contains(&what);
                let own = within && side == LEAD && shape.sessions > 1;
                if way.1 == Learnt::Before && (links || own) {
                    assert!(parts < apart(shape), "{name}, {shape:?}: {parts} parts");
                } else {
                    assert_eq!(parts, apart(shape), "{name}, {shape:?}");
                }
            }
        }
    }
}

/// A worker that a harness reported in the second of three sessions, whose start is not in the log.
/// With its end the session does not fold while its lead stands, since the run of the lead names
/// the worker too: the start that comes a week later finds the end, and after the fold of the whole
/// a late event of the session takes back the end of the lead. With no event of the worker the
/// session folds, and the late start brings it back, since the worker was hosted in it. The first
/// session stands with its lead or folds.
#[test]
fn a_worker_of_a_harness_whose_start_does_not_come_in_time_is_lost_to_neither() {
    let shape = Shape {
        sessions: 3,
        own: false,
        child: false,
        run_alone: false,
    };
    let lead = (run_id(1), agent_id(1));
    let sessions = [100, 101, 102].map(session_id);
    let of = (lead.0, lead.1, sessions[1]);
    let harness_id = ExternalId::from_reported("worker-11").expect("an id");
    let worker = (lead.0, AgentId::worker(of.2, &harness_id), of.2);
    let ways = [false, true].map(|to| {
        [
            (to, false, false),
            (to, false, true),
            (to, true, false),
            (to, true, true),
        ]
    });
    for (hub, ends, held) in ways.into_iter().flatten() {
        for stands in [true, false] {
            for late in ["start", "turn of the worker", "call of the lead"] {
                let note =
                    |step: &str| format!("a late {late}, {hub} {ends} {held} {stands}, {step}");
                let (mut log, mut both) = (Log::new(), Both::new(shape));
                log.run(10, lead.0, "lead");
                log.agent(10, lead, None, "lead", Hosting::OwnSession);
                for (day, session) in (0..).zip(sessions) {
                    log.session(day * DAY + 100, lead, session);
                    if day == 1 && ends {
                        reported(&mut log, DAY + 150, of, "worker-11", false);
                    }
                    if day == 0 && held {
                        reported(&mut log, 150, (lead.0, lead.1, session), "worker-10", false);
                    }
                    log.ended(day * DAY + 200, lead, session);
                    both.take(&log, hub, &note("a session"));
                    both.fold(day + 1, &note("its fold"));
                }
                if !stands {
                    log.finished(3 * DAY, lead);
                    log.run_ended(3 * DAY + 1, lead.0, RunOutcome::Met);
                    both.take(&log, hub, &note("the end"));
                }
                both.fold(8, &note("the fold"));
                match late {
                    "start" => reported(&mut log, DAY + 140, of, "worker-11", true),
                    "turn of the worker" => log.turn(9 * DAY, worker),
                    _ => log.call(9 * DAY, of),
                }
                both.take(&log, hub, &note("the late event"));
                both.fold(12, &note("the last fold"));
            }
        }
    }
}

/// How many plays are drawn.
const PLAYS: u64 = 300;

/// Drawn plays of a lead that has a session a day, with a worker in a run of its own and with
/// workers that the hooks of a harness reported in its sessions, whose start or end the log may
/// lack or get days late.
/// Events of one side fall in a session of another, and late events come once all has ended. The
/// fold runs once a day, and after each step nothing is lost.
#[test]
fn drawn_plays_with_the_workers_of_a_harness_lose_nothing() {
    let shape = Shape {
        sessions: 3,
        own: true,
        child: true,
        run_alone: false,
    };
    let mut parts = 0;
    for seed in 0..PLAYS {
        let mut draws = Draws(seed);
        let mut log = Log::new();
        let mut both = Both::new(shape);
        let hub = draws.below(2) == 0;
        let (lead, worker) = ((run_id(1), agent_id(1)), (run_id(2), agent_id(2)));
        log.run(10, lead.0, "lead");
        log.agent(10, lead, None, "lead", Hosting::OwnSession);
        let days = 3 + u64::try_from(draws.below(4)).expect("a day");
        let works = draws.below(2) == 0;
        let mut sessions: Vec<Ids> = Vec::new();
        let mut hosted: Vec<Ids> = Vec::new();
        // The starts and ends of such workers that have yet to come.
        let mut later: Vec<(u64, Ids, String, bool)> = Vec::new();
        for day in 0..days {
            let mut second = day * DAY + 100;
            let session = session_id(100 + u8::try_from(day).expect("a day"));
            log.session(second, lead, session);
            sessions.push((lead.0, lead.1, session));
            if works && day == 1 {
                log.run(second, worker.0, "worker");
                log.agent(second, worker, Some(lead.1), "worker", Hosting::OwnSession);
                log.session(second, worker, session_id(50));
                sessions.push((worker.0, worker.1, session_id(50)));
            }
            for n in 0..draws.below(5) {
                second += 10;
                let of = draws.of(&sessions);
                match draws.below(8) {
                    0 | 1 => log.call(second, of),
                    2 => log.turn(second, of),
                    // A call of one side in a session of another.
                    3 => log.call(second, (of.0, of.1, draws.of(&sessions).2)),
                    4 if !hosted.is_empty() => log.call(second, draws.of(&hosted)),
                    // A harness reports a worker in the session that runs.
                    _ => {
                        let of = if works && day == 1 && draws.below(2) == 0 {
                            (worker.0, worker.1, session_id(50))
                        } else {
                            (lead.0, lead.1, session)
                        };
                        let id = format!("worker-{day}-{n}");
                        for starts in [true, false] {
                            let at = if starts { second } else { second + 5 };
                            match draws.below(4) {
                                0 => {}
                                1 => later.push((at, of, id.clone(), starts)),
                                _ => reported(&mut log, at, of, &id, starts),
                            }
                        }
                        let harness_id = ExternalId::from_reported(&id).expect("an id");
                        hosted.push((of.0, AgentId::worker(of.2, &harness_id), of.2));
                    }
                }
            }
            if works && day == 2 {
                log.ended(second + 20, worker, session_id(50));
                log.finished(second + 21, worker);
                log.run_ended(second + 22, worker.0, RunOutcome::Met);
            }
            log.ended(second + 30, lead, session);
            if !later.is_empty() && draws.below(3) == 0 {
                let (at, of, id, starts) = later.remove(draws.below(later.len()));
                reported(&mut log, at, of, &id, starts);
            }
            both.take(&log, hub, &format!("play {seed}, day {day}"));
            parts += both.fold(day + 1, &format!("play {seed}, the fold of day {day}"));
        }
        log.finished(days * DAY, lead);
        log.run_ended(days * DAY + 1, lead.0, RunOutcome::Met);
        both.take(&log, hub, &format!("play {seed}, the end"));
        both.fold(days + 2, &format!("play {seed}, the fold of the whole"));
        for late in 0..3 {
            let day = days + 2 + 2 * late;
            let from = if draws.below(2) == 0 && !hosted.is_empty() {
                &hosted
            } else {
                &sessions
            };
            let of = draws.of(from);
            match draws.below(3) {
                0 => log.call(day * DAY + 10, of),
                1 if !later.is_empty() => {
                    let (at, of, id, starts) = later.remove(draws.below(later.len()));
                    reported(&mut log, at, of, &id, starts);
                }
                _ => log.turn(day * DAY + 10, of),
            }
            both.take(&log, hub, &format!("play {seed}, the late event {late}"));
            both.fold(
                day + 2,
                &format!("play {seed}, the fold after the late event {late}"),
            );
        }
    }
    assert!(parts > 0, "no part folded while the lead stood");
}

/// The ids that the tree keeps of the events that a report can be about are those of the kinds
/// that the golden reports are on, and of no other.
#[test]
fn a_report_is_about_an_event_of_the_kinds_whose_ids_are_kept() {
    let mut about: BTreeSet<String> = BTreeSet::new();
    let mut kept: BTreeSet<String> = BTreeSet::new();
    for kind in Data::KINDS {
        for line in golden_of(kind) {
            if let (Some(_), Some(on)) = (
                line["data"]["about"].as_str(),
                line["data"]["on"]["kind"].as_str(),
            ) {
                let family = kind.split_once('.').expect("a family").0;
                about.insert(format!("{family}.{on}"));
            }
            let event = event_of(&line.to_string()).expect("an event of a golden line");
            if reported_on(&event.data) {
                kept.insert((*kind).to_owned());
            }
        }
    }
    assert!(!about.is_empty(), "no golden report");
    assert_eq!(kept, about);
}

/// How the workers of one lead share: each calls a tool in the session of the one before it, each
/// answers one question, or each calls a tool in the session of the lead.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sharing {
    Chain,
    Item,
    Lead,
}

/// The parts of a lead that stands with `workers` that ended, and the entries that the search of
/// them visits.
fn siblings(workers: u8, sharing: Sharing) -> (Vec<Group>, u64) {
    let mut log = Log::new();
    let lead = (run_id(1), agent_id(1));
    let of = |n: u8| (run_id(2 + n), agent_id(2 + n), session_id(100 + n));
    let lines = golden_lines();
    let line = |kind: &str| {
        let line = lines.iter().find(|line| line["kind"] == kind);
        line.expect("a golden line of the kind").clone()
    };
    let shape = Shape {
        sessions: 1,
        own: true,
        child: true,
        run_alone: false,
    };
    log.run(10, lead.0, "lead");
    log.agent(10, lead, None, "lead", Hosting::OwnSession);
    log.session(11, lead, session_id(1));
    let mut raised = line("needs_you.raised");
    raised["data"]["kind"] = json!({"kind": "question"});
    for n in 0..workers {
        let (run, agent, session) = of(n);
        log.run(20, run, "worker");
        log.agent(
            20,
            (run, agent),
            Some(lead.1),
            "worker",
            Hosting::OwnSession,
        );
        log.session(21, (run, agent), session);
        match sharing {
            Sharing::Chain => log.call(30, (run, agent, of(n.saturating_sub(1)).2)),
            Sharing::Lead => log.call(30, (run, agent, session_id(1))),
            Sharing::Item => {
                let mut event = if n == 0 {
                    raised.clone()
                } else {
                    let mut answered = line("needs_you.answered");
                    answered["data"]["item"] = raised["data"]["id"].clone();
                    answered
                };
                at_place(&mut log, 30, &event, shape, [WORKER; 3]);
                event = serde_json::from_str(&log.texts.pop().expect("a line")).expect("a line");
                for (name, id) in NAMES
                    .into_iter()
                    .zip([json!(run), json!(agent), json!(session)])
                {
                    event[name] = id;
                }
                log.texts.push(event.to_string());
            }
        }
    }
    for n in 0..workers {
        let (run, agent, session) = of(n);
        log.ended(40, (run, agent), session);
        log.finished(41, (run, agent));
        log.run_ended(42, run, RunOutcome::Met);
    }
    let mut daemon = daemon(true);
    daemon.take(&log.texts);
    let tree = super::of(&daemon.followers).0;
    VISITED.with(|visited| visited.set(0));
    let parts = tree.ended_of(lead.0, time(DAY));
    (parts, VISITED.with(core::cell::Cell::get))
}

/// Workers of one lead that share with each other fold as one part while the lead stands, and the
/// search for what ended walks them once, and not once for each of them: twice the workers cost
/// twice the steps, where each shares with the next, where all name one item, and where each
/// shares with the lead and none is a part.
#[test]
fn workers_that_share_with_each_other_are_walked_once() {
    for sharing in [Sharing::Chain, Sharing::Item, Sharing::Lead] {
        let (parts, small) = siblings(40, sharing);
        if sharing == Sharing::Lead {
            assert!(parts.is_empty(), "{sharing:?}: {} parts", parts.len());
        } else {
            let agents: Vec<usize> = parts.iter().map(|part| part.agents.len()).collect();
            assert_eq!(agents, [40], "{sharing:?}");
        }
        let (_, double) = siblings(80, sharing);
        assert!(small > 40, "{sharing:?}: {small} steps");
        assert!(
            in_line(small, double),
            "{sharing:?}: {small} and {double} steps"
        );
    }
}
