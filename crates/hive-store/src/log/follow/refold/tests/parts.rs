//! A start keeps the rows of the parts of a durable agent only with those of their rest: beside
//! the projection that names the groups stands one that keeps nothing of what a folded part
//! leaves, as the times and the costs of the daemon do, so an agent that stands without its parts
//! answers short of them, and the next fold would write that.

use std::collections::btree_map::Entry;

use hive_core::id::SessionId;
use uuid::Uuid;

use super::*;
use crate::contract::{Projection, Reads};
use crate::log::fold::Parted;
use crate::log::fold::durable::{Durable, agent, durable_log, event as said, event_with};

/// How many events each session gave to its agent, and how many each agent has beside them. It
/// keeps no record of a group: what a part gave leaves with the part.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Tolls {
    sessions: BTreeMap<SessionId, BTreeMap<Uuid, AgentId>>,
    beside: BTreeMap<AgentId, BTreeSet<Uuid>>,
}

impl Tolls {
    /// How many events each agent has.
    fn answers(&self) -> BTreeMap<AgentId, usize> {
        let mut tolls: BTreeMap<AgentId, usize> = BTreeMap::new();
        for agent in self.sessions.values().flat_map(BTreeMap::values) {
            *tolls.entry(*agent).or_default() += 1;
        }
        for (agent, events) in &self.beside {
            *tolls.entry(*agent).or_default() += events.len();
        }
        tolls
    }
}

impl Projection for Tolls {
    fn name(&self) -> &'static str {
        "tolls"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let (Some(agent), id) = (event.stated.agent, event.event.id()) else {
            return;
        };
        if let Some(session) = event.stated.session {
            self.sessions.entry(session).or_default().insert(id, agent);
        } else {
            self.beside.entry(agent).or_default().insert(id);
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Tolls {
    fn ended(&self, _: Timestamp) -> Vec<Group> {
        Vec::new()
    }

    fn forget(&mut self, group: &Group) {
        self.sessions
            .retain(|session, _| !group.sessions.contains(session));
        self.beside.retain(|agent, _| !group.agents.contains(agent));
    }

    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Agent(agent) => self.beside.contains_key(agent),
            Key::Session(session) => self.sessions.contains_key(session),
            _ => false,
        }
    }
}

/// The two projections, so that they fold or not.
fn both(parted: bool) -> Followers {
    let mut followers = Followers::new();
    let (durable, tolls) = (Durable::beside_others(), Tolls::default());
    if parted {
        followers.add_parted(durable).expect("one name");
        followers.add_parted(tolls).expect("one name");
    } else {
        followers.add(durable).expect("one name");
        followers.add(tolls).expect("one name");
    }
    followers
}

/// The key of the row of an agent's toll.
fn toll_key(agent: AgentId) -> String {
    format!("toll {}", Key::Agent(agent).text())
}

/// The rows of a group: those of the stand-in, and the toll of each of its agents.
fn rows_of(followers: &Followers, group: &Group) -> Result<Vec<Row>, StoreError> {
    let mut rows = durable::answers(followers, group)?;
    let tolls = followers.get::<Tolls>().expect("the tolls are followed");
    for (agent, toll) in tolls.answers() {
        if group.agents.contains(&agent) {
            let place = Place {
                at: None,
                id: Uuid::from_bytes(*agent.as_bytes()),
            };
            let mut row = Row::new("tolls", toll_key(agent), place);
            row.data = Some(toll.to_string());
            rows.push(row);
        }
    }
    Ok(rows)
}

/// What a daemon answers, from memory and from the rows of the groups that folded.
fn answered(followers: &Followers, rows: &dyn FoldedRead) -> BTreeMap<String, String> {
    let mut answers = BTreeMap::new();
    for ((family, key), data) in durable::answered(followers, rows) {
        answers.insert(format!("{family} {key}"), data);
    }
    let tolls = followers.get::<Tolls>().expect("the tolls are followed");
    for (agent, toll) in tolls.answers() {
        answers.insert(toll_key(agent), toll.to_string());
    }
    let all = NonZeroUsize::new(usize::MAX).expect("not zero");
    let narrow = Narrow::default();
    let page = rows.page(
        &mark("build-1"),
        "tolls",
        Order::OldestFirst,
        None,
        &narrow,
        all,
    );
    for row in page.expect("the rows read") {
        let data = row.data.expect("an answer holds its data");
        let twice = answers.insert(row.key.clone(), data);
        assert_eq!(twice, None, "{} stands in memory and in the rows", row.key);
    }
    answers
}

/// The tick of a daemon: it folds a part only in the fold of its rest, whose rows it makes before
/// the first part leaves memory.
fn tick(followers: &mut Followers, store: &MemoryStore, rows: &mut MemoryFolds, now: Timestamp) {
    let before = folding().before_at(now);
    let ended = followers.ended(before);
    let mut made: BTreeMap<RunId, Vec<Row>> = BTreeMap::new();
    followers
        .fold(
            &SimulatedClock::new(now),
            &mut folding(),
            &mark("build-1"),
            &store.reader(),
            rows,
            |followers, group| {
                let rest = match followers.apart(group) {
                    Some(agent) => (ended.iter())
                        .find(|rest| rest.agents.contains(&agent))
                        .ok_or_else(|| StoreError::new("the part waits for its rest"))?,
                    None => group,
                };
                if let Entry::Vacant(free) = made.entry(rest.run) {
                    free.insert(rows_of(followers, rest)?);
                }
                match made.remove(&group.run) {
                    Some(rows) => Ok(rows),
                    None => rows_of(followers, group),
                }
            },
        )
        .expect("the rows in memory are written");
}

/// What is written while the daemon is down, over an agent of three sessions that folded with
/// them, each a part.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Meanwhile {
    Nothing,
    /// A new event of the run and the agent, of no session.
    New,
    /// The event of the run of no session comes again in another run.
    Left,
    /// A new event of the session of the second day.
    NewOfPart,
    /// An event of the session of the second day comes again in another run.
    LeftPart,
    /// An event of another run names the harness id of the session of the second day.
    Named,
    /// Nothing is written, and the rows of the part of the second day are gone.
    RowsGone,
}

/// When a daemon starts again: what was written while it was down is within the hold of the first
/// time, and before that of the second.
const STARTS: [(i64, i64); 2] = [(6, 1), (9, 0)];

#[test]
fn a_start_keeps_the_parts_of_an_agent_only_with_their_rest() {
    let one = mark("build-1");
    let part = part_of_day(1);
    for meanwhile in [
        Meanwhile::Nothing,
        Meanwhile::New,
        Meanwhile::Left,
        Meanwhile::NewOfPart,
        Meanwhile::LeftPart,
        Meanwhile::Named,
        Meanwhile::RowsGone,
    ] {
        for size in [1, 2, 512] {
            for (day, hour) in STARTS {
                let when = format!("{meanwhile:?}, in pages of {size}, started on day {day}");
                let mut store = store(92);
                let mut rows = MemoryFolds::default();
                let mut daemon = both(true);
                let texts = durable_log(3, 1).concat();
                store.append(texts.clone()).expect("the store appends");
                daemon
                    .catch_up(&store.reader())
                    .expect("the projections catch up");
                tick(&mut daemon, &store, &mut rows, at(5, 0));
                let folded = rows.folded().expect("the rows read").len();
                assert_eq!(folded, 10, "{when}: six parts and the rests of four agents");
                // The daemon is down.
                let (lead, other) = (Some((run(1), agent(1))), Some((run(9), agent(9))));
                let went_on = at(6, 0);
                let again = |n: usize| -> String {
                    let text = texts[n].replace(&run(1).to_string(), &run(9).to_string());
                    let text = text.replace(&agent(1).to_string(), &agent(9).to_string());
                    text.replace(&session(3).to_string(), &session(99).to_string())
                };
                let said = match meanwhile {
                    Meanwhile::Nothing => None,
                    Meanwhile::New => {
                        Some(said(90, went_on, run(1), agent(1), None, "durable.step"))
                    }
                    Meanwhile::Left => Some(again(0)),
                    Meanwhile::NewOfPart => Some(event_with(
                        90,
                        went_on,
                        lead,
                        Some(session(3)),
                        "durable.step",
                        "{}",
                    )),
                    Meanwhile::LeftPart => Some(again(7)),
                    Meanwhile::Named => {
                        let continues = r#"{"continues":"h1"}"#;
                        let own = Some(session(99));
                        Some(event_with(
                            90,
                            went_on,
                            other,
                            own,
                            "durable.step",
                            continues,
                        ))
                    }
                    Meanwhile::RowsGone => {
                        rows.unfold(&[part]).expect("the rows go");
                        None
                    }
                };
                store
                    .append(said.into_iter().collect())
                    .expect("the store appends");
                let mut never = both(false);
                never
                    .catch_up(&store.reader())
                    .expect("the projections catch up");
                let whole = answered(&never, &MemoryFolds::default());
                let page = NonZeroUsize::new(size).expect("a page holds an event");
                let start = |rows: &mut MemoryFolds, now: Timestamp| {
                    let mut daemon = both(true).in_pages(page);
                    let done = daemon
                        .rebuild_folded(
                            &store.reader(),
                            &SimulatedClock::new(now),
                            &mut folding(),
                            &one,
                            rows,
                            |followers, group| match followers.apart(group) {
                                Some(_) => Err(StoreError::new("a start folds no part")),
                                None => rows_of(followers, group),
                            },
                        )
                        .expect("the rebuild folds");
                    (daemon, done)
                };
                let (mut daemon, done) = start(&mut rows, at(day, hour));
                assert_eq!(answered(&daemon, &rows), whole, "{when}: after the start");
                if meanwhile == Meanwhile::Nothing {
                    assert_eq!((done.kept, done.written), (10, 0), "{when}: all is kept");
                }
                tick(&mut daemon, &store, &mut rows, at(day, hour + 1));
                assert_eq!(answered(&daemon, &rows), whole, "{when}: after the tick");
                tick(&mut daemon, &store, &mut rows, at(12, 0));
                assert_eq!(
                    answered(&daemon, &rows),
                    whole,
                    "{when}: after the last tick"
                );
                let (daemon, done) = start(&mut rows, at(12, 1));
                assert_eq!(
                    answered(&daemon, &rows),
                    whole,
                    "{when}: after a further start"
                );
                assert_eq!(done.written, 0, "{when}: what holds is kept");
            }
        }
    }
}

/// The run that names the part of the session of a day.
fn part_of_day(day: u64) -> RunId {
    durable::part_of(session(2 * day + 1))
}

/// How many parts left each agent as they folded, which the record of the group of the agent keeps,
/// as that of the tree does.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Leaving {
    sessions: BTreeMap<SessionId, AgentId>,
    left: BTreeMap<AgentId, usize>,
}

impl Projection for Leaving {
    fn name(&self) -> &'static str {
        "leaving"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        if let (Some(session), Some(agent)) = (event.stated.session, event.stated.agent) {
            self.sessions.insert(session, agent);
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Leaving {
    fn forget(&mut self, group: &Group) {
        for session in &group.sessions {
            if let Some(agent) = self.sessions.remove(session)
                && !group.agents.contains(&agent)
            {
                *self.left.entry(agent).or_default() += 1;
            }
        }
        self.left.retain(|agent, _| !group.agents.contains(agent));
    }

    fn holds(&self, key: &Key) -> bool {
        matches!(key, Key::Session(session) if self.sessions.contains_key(session))
    }

    fn record(&self, group: &Group) -> Option<String> {
        let left = group.agents.iter().find_map(|agent| self.left.get(agent));
        left.map(usize::to_string)
    }
}

/// Where the parts of an agent and their rest fold on one page, each part has left memory before the
/// record of the rest is made: it counts them all.
#[test]
fn the_parts_of_a_page_leave_before_the_record_of_their_rest_is_made() {
    let mut log = store(86);
    // The agent of the run 1 has a session a day, and so has a worker of a run of its own.
    for texts in durable_log(3, 1) {
        log.append(texts).expect("the store in memory appends");
    }
    let mut followers = Followers::new().in_pages(NonZeroUsize::new(10_000).expect("a page"));
    followers
        .add_parted(Durable::beside_others())
        .expect("one name");
    followers.add_parted(Leaving::default()).expect("one name");
    let (mark, mut rows) = (mark("build-1"), MemoryFolds::default());
    let done = followers
        .rebuild_folded(
            &log.reader(),
            &SimulatedClock::new(at(60, 0)),
            &mut folding(),
            &mark,
            &mut rows,
            durable::answers,
        )
        .expect("the rebuild folds");
    assert_eq!((done.written, done.failed.len()), (10, 0), "{done:?}");
    let key = record_key("leaving", run(1));
    let record = rows.row(&mark, RECORDS, &key).expect("reads");
    assert_eq!(record.and_then(|row| row.data).as_deref(), Some("3"));
}
