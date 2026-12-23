//! The parts and the records of the fold: a stand-in for a durable agent, whose sessions fold as
//! parts of their own while the agent and its run stand, and whose run folds with a record that a
//! later event takes back as a snapshot, with the run's own events and never those of its parts.

use std::collections::BTreeMap;

use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
use hive_core::id::AgentId;

use super::play::folding;
use super::tests::{at, harness, id, mark, run, session};
use super::*;
use crate::contract::{MemoryStore, Projection, Reads, Store, StoreId, Stored, Writer};
use crate::log::follow::Followers;

/// Where the parts and the records are made.
const FOLLOW: &str = "crates/hive-store/src/log/follow.rs";

/// An agent of the tests.
pub(crate) fn agent(n: u64) -> AgentId {
    id(2, n)
}

/// The text of an event of a kind that this build does not know, so that it is kept unread with
/// the run, the agent and the session of its envelope.
pub(crate) fn event(
    n: u64,
    when: Timestamp,
    run: RunId,
    agent: AgentId,
    session: Option<SessionId>,
    kind: &str,
) -> String {
    event_with(n, when, Some((run, agent)), session, kind, "{}")
}

/// [`event`], with the run and the agent of its envelope where given, and its data.
pub(crate) fn event_with(
    n: u64,
    when: Timestamp,
    of: Option<(RunId, AgentId)>,
    session: Option<SessionId>,
    kind: &str,
    data: &str,
) -> String {
    let id: Uuid = id(3, n);
    let mut text = format!(
        r#"{{"id":"{id}","at":"{when}","node":"019af81b-6c00-7707-8707-070707070700","source":"hive""#
    );
    if let Some((run, agent)) = of {
        text.push_str(&format!(r#","run":"{run}","agent":"{agent}""#));
    }
    if let Some(session) = session {
        text.push_str(&format!(r#","session":"{session}""#));
    }
    text.push_str(&format!(r#","kind":"{kind}","version":1,"data":{data}}}"#));
    text
}

/// The id of the harness of the stand-in that a field of the data of an event gives.
fn harness_of(event: &Stored, field: &str) -> Option<ExternalId> {
    let text: serde_json::Value = serde_json::from_str(event.text.get()).ok()?;
    let id = text.get("data")?.get(field)?.as_str()?;
    Some(harness("durable", id).1)
}

/// The key of an id of the harness of the stand-in.
fn harness_key(id: &ExternalId) -> Key {
    Key::Harness(harness("durable", "any").0, id.clone())
}

/// What the stand-in holds of a session: the events that name it, the time of the last, whether
/// it ended, its run, the id that its harness gave it and the id of the session it continues.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Spell {
    events: BTreeSet<Uuid>,
    last: Option<Timestamp>,
    ended: bool,
    run: Option<RunId>,
    harness: Option<ExternalId>,
    continues: Option<ExternalId>,
}

/// The first and the last time of the events that name a run or an agent.
type Span = (Timestamp, Timestamp);

/// Widens a span by a time.
fn widen(span: Option<Span>, when: Timestamp) -> Span {
    span.map_or((when, when), |(first, last)| {
        (first.min(when), last.max(when))
    })
}

/// The run that names the part of a session.
pub(crate) fn part_of(session: SessionId) -> RunId {
    session
        .to_string()
        .parse()
        .expect("the id of a session reads as the id of a run")
}

/// A parted stand-in for durable agents. It holds each session by the events that name it, and
/// each run and each agent by the first and the last time of the events that name them. A session
/// that ended before the hold is a part of its own, named by the run of its id, given before
/// every run. A run whose sessions stand no more and whose last event came before the hold folds
/// with its agents, and keeps a record of their spans, which a later event takes back.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Durable {
    sessions: BTreeMap<SessionId, Spell>,
    runs: BTreeMap<RunId, Span>,
    agents: BTreeMap<AgentId, (RunId, Span)>,
    /// The events of each run that name no session, which its record does not hold: they come
    /// back with the run.
    notes: BTreeMap<RunId, BTreeSet<Uuid>>,
    /// The latest id of the harness that a session of each agent stated, with its time: a later
    /// session of the agent continues it, as the tree joins a session to the latest of its agent.
    /// The record of a run holds it, so a later event takes it back with the run.
    latest: BTreeMap<AgentId, (Timestamp, ExternalId)>,
    /// Whether it says which group is a part ([`Durable::beside_others`]).
    says_parts: bool,
}

impl Durable {
    /// One that is followed beside a projection that keeps no record of what a folded part leaves,
    /// so it says which group is a part (`Parted::apart`). Alone it keeps the default: its own
    /// record holds what its parts leave.
    pub(crate) fn beside_others() -> Self {
        Self {
            says_parts: true,
            ..Self::default()
        }
    }

    /// The agents of a run.
    fn agents_of(&self, run: RunId) -> impl Iterator<Item = AgentId> + '_ {
        let of_run = self.agents.iter().filter(move |(_, (of, _))| *of == run);
        of_run.map(|(agent, _)| *agent)
    }

    /// How many entries it holds: each session with each of its events, each run and each agent.
    pub(crate) fn held(&self) -> usize {
        let events: usize = self.sessions.values().map(|spell| spell.events.len()).sum();
        let notes: usize = self.notes.values().map(BTreeSet::len).sum();
        self.sessions.len()
            + events
            + self.runs.len()
            + self.agents.len()
            + notes
            + self.latest.len()
    }

    /// What it answers of what it holds, by family and key, as the rows of [`answers`] hold it.
    pub(crate) fn answers(&self) -> BTreeMap<(String, String), String> {
        let sessions = self.sessions.iter().map(|(session, spell)| {
            let key = ("spells".to_owned(), Key::Session(*session).text());
            (key, format!("{spell:?}"))
        });
        let runs = self.runs.iter().map(|(run, span)| {
            let notes = self.notes.get(run);
            (
                ("spans".to_owned(), Key::Run(*run).text()),
                format!("{span:?} {notes:?}"),
            )
        });
        let agents = self.agents.iter().map(|(agent, life)| {
            (
                ("lives".to_owned(), Key::Agent(*agent).text()),
                format!("{life:?}"),
            )
        });
        sessions.chain(runs).chain(agents).collect()
    }
}

impl Projection for Durable {
    fn name(&self) -> &'static str {
        "durable"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, event: &Stored) {
        let stated = &event.stated;
        let Some(when) = stated.at else {
            return;
        };
        if let Some(run) = stated.run {
            let span = self.runs.get(&run).copied();
            self.runs.insert(run, widen(span, when));
            if let Some(agent) = stated.agent {
                let span = self.agents.get(&agent).map(|(_, span)| *span);
                self.agents.insert(agent, (run, widen(span, when)));
            }
            if stated.session.is_none() {
                self.notes.entry(run).or_default().insert(event.event.id());
            }
        }
        if let Some(session) = stated.session {
            let spell = self.sessions.entry(session).or_default();
            spell.events.insert(event.event.id());
            spell.last = spell.last.max(Some(when));
            spell.ended |=
                (stated.kind.as_ref()).is_some_and(|kind| kind.as_str() == "durable.ended");
            spell.run = spell.run.or(stated.run);
            if let Some(id) = harness_of(event, "harness") {
                spell.harness = Some(id.clone());
                if let Some(agent) = stated.agent
                    && self.latest.get(&agent).is_none_or(|(at, _)| *at <= when)
                {
                    self.latest.insert(agent, (when, id));
                }
            }
            if let Some(id) = harness_of(event, "continues") {
                spell.continues = Some(id);
            }
        }
    }

    fn reset(&mut self) {
        *self = Self {
            says_parts: self.says_parts,
            ..Self::default()
        };
    }
}

impl Parted for Durable {
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        let over = |last: Option<Timestamp>| last.is_some_and(|last| last < before);
        let mut parts = Vec::new();
        let mut standing = BTreeSet::new();
        for (session, spell) in &self.sessions {
            if spell.ended && over(spell.last) {
                let mut part = Group::of(part_of(*session));
                part.sessions.insert(*session);
                if let Some(id) = &spell.harness {
                    part.harness
                        .insert((harness("durable", "any").0, id.clone()));
                }
                parts.push(part);
            } else {
                standing.extend(spell.run);
            }
        }
        let whole = self
            .runs
            .iter()
            .filter(|(run, (_, last))| *last < before && !standing.contains(*run))
            .map(|(run, _)| {
                let mut group = Group::of(*run);
                group.agents = (self.agents.iter())
                    .filter(|(_, (of, _))| of == run)
                    .map(|(agent, _)| *agent)
                    .collect();
                group
            });
        parts.into_iter().chain(whole).collect()
    }

    fn forget(&mut self, group: &Group) {
        self.sessions
            .retain(|session, _| !group.sessions.contains(session));
        self.runs.retain(|run, _| !group.runs.contains(run));
        self.notes.retain(|run, _| !group.runs.contains(run));
        self.agents.retain(|agent, _| !group.agents.contains(agent));
        self.latest.retain(|agent, _| !group.agents.contains(agent));
    }

    fn holds(&self, key: &Key) -> bool {
        match key {
            Key::Run(run) => {
                self.runs.contains_key(run)
                    || self
                        .sessions
                        .keys()
                        .any(|session| part_of(*session) == *run)
            }
            Key::Agent(agent) => self.agents.contains_key(agent),
            Key::Session(session) => self.sessions.contains_key(session),
            Key::Harness(_, id) => {
                (self.sessions.values()).any(|spell| spell.harness.as_ref() == Some(id))
            }
            Key::Event(_) => false,
        }
    }

    /// The id that the session of an event continues, and the latest id of the agent of the event
    /// where memory holds one: its own lineage alone, never the lineage of what it continues.
    fn names(&self, event: &Stored) -> Vec<Key> {
        let latest = (event.stated.agent)
            .and_then(|agent| self.latest.get(&agent))
            .map(|(_, id)| harness_key(id));
        let continues = harness_of(event, "continues").map(|id| harness_key(&id));
        continues.into_iter().chain(latest).collect()
    }

    /// The spans of the runs and the agents of a group that holds no session: a run that folds
    /// whole. A part keeps none.
    fn record(&self, group: &Group) -> Option<String> {
        if !group.sessions.is_empty() {
            return None;
        }
        let runs = (group.runs.iter())
            .filter_map(|run| self.runs.get(run).map(|span| (*run, *span)))
            .map(|(run, (first, last))| format!("run {run} {first} {last}"));
        let agents = (group.agents.iter())
            .filter_map(|agent| self.agents.get(agent).map(|life| (*agent, *life)))
            .map(|(agent, (run, (first, last)))| format!("agent {agent} {run} {first} {last}"));
        let latest = (group.agents.iter())
            .filter_map(|agent| self.latest.get(agent).map(|latest| (*agent, latest)))
            .map(|(agent, (when, id))| format!("latest {agent} {when} {}", id.as_str()));
        let lines: Vec<String> = runs.chain(agents).chain(latest).collect();
        Some(lines.join("\n"))
    }

    /// Of the part of a session the agent of its run, where that stands, and of a run an agent of
    /// its own, where a session of the run stands.
    fn apart(&self, group: &Group) -> Option<AgentId> {
        if !self.says_parts {
            return None;
        }
        self.sessions
            .iter()
            .filter(|(session, spell)| {
                group.sessions.contains(session)
                    || (spell.run).is_some_and(|run| group.runs.contains(&run))
            })
            .find_map(|(_, spell)| self.agents_of(spell.run?).next())
    }

    fn take_back(&mut self, _: &Group, record: &str) -> Result<(), StoreError> {
        let unread = || StoreError::new(format!("the record `{record}` does not read"));
        for line in record.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["run", run, first, last] => {
                    let run = run.parse().map_err(|_| unread())?;
                    let span = (
                        first.parse().map_err(|_| unread())?,
                        (last.parse()).map_err(|_| unread())?,
                    );
                    let held = self.runs.get(&run).copied();
                    self.runs.insert(
                        run,
                        (
                            held.map_or(span.0, |h| h.0.min(span.0)),
                            held.map_or(span.1, |h| h.1.max(span.1)),
                        ),
                    );
                }
                ["agent", agent, run, first, last] => {
                    let agent = agent.parse().map_err(|_| unread())?;
                    let run = run.parse().map_err(|_| unread())?;
                    let span = (
                        first.parse().map_err(|_| unread())?,
                        (last.parse()).map_err(|_| unread())?,
                    );
                    self.agents.insert(agent, (run, span));
                }
                ["latest", agent, when, id] => {
                    let agent = agent.parse().map_err(|_| unread())?;
                    let when = when.parse().map_err(|_| unread())?;
                    self.latest.insert(agent, (when, harness("durable", id).1));
                }
                _ => return Err(unread()),
            }
        }
        Ok(())
    }

    /// A group with a record is left to the whole log: what its parts left to it comes with none
    /// of its events.
    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        let gives = self.record(group).is_none();
        if gives {
            self.forget(group);
        }
        gives
    }
}

/// The answers of a group of the stand-in: a row of `spells` for each of its sessions, of `spans`
/// for each of its runs and of `lives` for each of its agents.
pub(crate) fn answers(followers: &Followers, group: &Group) -> Result<Vec<Row>, StoreError> {
    let durable = followers
        .get::<Durable>()
        .expect("the stand-in is followed");
    let wanted: BTreeSet<String> = group
        .sessions
        .iter()
        .map(|session| Key::Session(*session).text())
        .chain(group.runs.iter().map(|run| Key::Run(*run).text()))
        .chain(group.agents.iter().map(|agent| Key::Agent(*agent).text()))
        .collect();
    Ok(durable
        .answers()
        .into_iter()
        .filter(|((_, key), _)| wanted.contains(key))
        .map(|((family, key), data)| {
            let digest: [u8; 32] = Sha256::digest(key.as_bytes()).into();
            let mut id = [0; 16];
            id.copy_from_slice(&digest[..16]);
            let mut row = Row::new(
                &family,
                key,
                Place {
                    at: None,
                    id: Uuid::from_bytes(id),
                },
            );
            row.data = Some(data);
            row
        })
        .collect())
}

/// The stand-in, followed: parted, so that it folds, or not.
pub(crate) fn followers(parted: bool) -> Followers {
    let mut followers = Followers::new();
    let added = if parted {
        followers.add_parted(Durable::default())
    } else {
        followers.add(Durable::default())
    };
    added.expect("one name");
    followers
}

/// What a daemon answers: from memory, and from the rows of what folded. No answer is in both.
pub(crate) fn answered(
    followers: &Followers,
    rows: &dyn FoldedRead,
) -> BTreeMap<(String, String), String> {
    let durable = followers
        .get::<Durable>()
        .expect("the stand-in is followed");
    let mut answers = durable.answers();
    for family in ["spells", "spans", "lives"] {
        let all = NonZeroUsize::new(usize::MAX).expect("not zero");
        let page = rows
            .page(
                &mark("build-1"),
                family,
                Order::OldestFirst,
                None,
                &Narrow::default(),
                all,
            )
            .expect("the rows read");
        for row in page {
            let key = (family.to_owned(), row.key.clone());
            let data = row.data.expect("an answer holds its data");
            assert!(
                answers.insert(key.clone(), data).is_none(),
                "{key:?} stands in memory and in the rows: no read sees a session twice: {FOLLOW}"
            );
        }
    }
    answers
}

/// The log of a durable agent over `days`, working every `gap` days: its run starts once, with an
/// event of the run alone; each day that it works it has a session of two steps that ends, and
/// each day an agent of a run of its own has one too.
pub(crate) fn durable_log(days: u64, gap: u64) -> Vec<Vec<String>> {
    let (lead, durable) = (agent(1), run(1));
    let mut n = 0;
    let mut next = || {
        n += 1;
        n
    };
    let mut log = Vec::new();
    for day in 0..days {
        let d = i64::try_from(day).expect("a day");
        let mut texts = Vec::new();
        if day == 0 {
            texts.push(event(
                next(),
                at(0, 10),
                durable,
                lead,
                None,
                "durable.opened",
            ));
        }
        if day % gap == 0 {
            // The first step states the id of the session and the id of the session before it,
            // which it continues: a chain of resumed sessions of one agent.
            let own = session(2 * day + 1);
            let lineage = match day.checked_sub(gap) {
                Some(before) => format!(r#"{{"harness":"h{day}","continues":"h{before}"}}"#),
                None => format!(r#"{{"harness":"h{day}"}}"#),
            };
            let first = Some((durable, lead));
            texts.push(event_with(
                next(),
                at(d, 9),
                first,
                Some(own),
                "durable.step",
                &lineage,
            ));
            for (hour, kind) in [(10, "durable.step"), (11, "durable.ended")] {
                texts.push(event(next(), at(d, hour), durable, lead, Some(own), kind));
            }
        }
        let (other, alone) = (session(2 * day + 2), run(100 + day));
        let worker = agent(100 + day);
        for (hour, kind) in [(12, "durable.step"), (13, "durable.ended")] {
            texts.push(event(next(), at(d, hour), alone, worker, Some(other), kind));
        }
        log.push(texts);
    }
    log
}

/// A daemon of the stand-in with its store and rows, and the twin that never folds.
pub(crate) struct Pair {
    pub(crate) store: MemoryStore,
    pub(crate) folds: Followers,
    pub(crate) rows: MemoryFolds,
    pub(crate) never: Followers,
    /// How many groups came back.
    pub(crate) back: usize,
}

impl Pair {
    pub(crate) fn new() -> Self {
        Self {
            store: MemoryStore::new(StoreId::new(
                draw(&SimulatedClock::new(Timestamp::MIN), &SeededEntropy::new(7))
                    .expect("a seeded draw"),
            )),
            folds: followers(true),
            rows: MemoryFolds::default(),
            never: followers(false),
            back: 0,
        }
    }

    /// Appends a batch, catches both up, the one that folds with the net, and removes the rows of
    /// each group that came back.
    pub(crate) fn take(&mut self, texts: &[String]) {
        self.store
            .append(texts.to_vec())
            .expect("the store in memory appends");
        let caught = self
            .folds
            .catch_up_folded(&self.store.reader(), &self.rows)
            .expect("the store in memory reads");
        self.rows.unfold(&caught.back).expect("the rows go");
        self.back += caught.back.len();
        self.never
            .catch_up(&self.store.reader())
            .expect("the store in memory reads");
    }

    /// Folds what ended a day before `now`, and gives the groups folded.
    pub(crate) fn fold(&mut self, now: Timestamp) -> Vec<RunId> {
        let folds = self
            .folds
            .fold(
                &SimulatedClock::new(now),
                &mut folding(),
                &mark("build-1"),
                &self.store.reader(),
                &mut self.rows,
                answers,
            )
            .expect("the rows in memory are written");
        assert!(
            folds.failed.is_empty(),
            "no answers fail: {:?}",
            folds.failed
        );
        folds.folded
    }

    /// Holds that the daemon answers as its twin.
    pub(crate) fn same(&self, when: &str) {
        let never = self
            .never
            .get::<Durable>()
            .expect("the stand-in is followed");
        assert_eq!(
            answered(&self.folds, &self.rows),
            never.answers(),
            "{when}: the answers are not those of a stand-in that never folds: {FOLLOW}"
        );
    }

    /// How many entries the stand-in that folds holds.
    pub(crate) fn held(&self) -> usize {
        self.folds
            .get::<Durable>()
            .expect("the stand-in is followed")
            .held()
    }
}

/// How many keys of events the rows hold of a group.
fn event_keys(rows: &MemoryFolds, group: RunId) -> usize {
    let keys = (rows.group(group))
        .expect("the rows read")
        .map(|group| group.keys())
        .unwrap_or_default();
    keys.iter()
        .filter(|key| matches!(key, Key::Event(_)))
        .count()
}

#[test]
fn a_durable_agent_holds_no_more_on_the_fifty_sixth_day_than_on_the_second() {
    for gap in [1, 3] {
        let mut pair = Pair::new();
        let mut held = Vec::new();
        let mut peaks = Vec::new();
        for (day, texts) in durable_log(56, gap).iter().enumerate() {
            pair.take(texts);
            peaks.push(pair.held());
            let d = i64::try_from(day).expect("a day");
            pair.fold(at(d + 1, 0));
            pair.same(&format!("at the end of day {day}, every {gap} days"));
            held.push(pair.held());
        }
        assert!(
            peaks[49..].iter().max() <= peaks[..7].iter().max(),
            "every {gap} days: what stands after the net in the last week is no more than in the \
             first: {peaks:?}: {FOLLOW}"
        );
        assert!(
            held[55] <= held[1],
            "every {gap} days: what stands on day 56 ({}) is no more than on day 2 ({}): {held:?}",
            held[55],
            held[1]
        );
        assert!(
            gap == 1 || pair.back > 0,
            "every {gap} days: the run of the agent folds and comes back"
        );
        assert!(
            event_keys(&pair.rows, run(1)) == 0,
            "every {gap} days: the rows of the run hold no key of an event, of its own or of its \
             parts: {FOLLOW}"
        );
    }
}

#[test]
fn a_later_event_takes_back_the_record_of_a_run_and_its_own_events_and_not_its_parts() {
    let mut pair = Pair::new();
    for (day, texts) in durable_log(9, 3).iter().enumerate() {
        pair.take(texts);
        let d = i64::try_from(day).expect("a day");
        pair.fold(at(d + 1, 0));
    }
    let parts = pair.rows.folded().expect("the rows read").len();
    assert!(
        pair.rows.group(run(1)).expect("the rows read").is_some(),
        "the run of the agent folded"
    );
    let late = event(
        500,
        at(9, 9),
        run(1),
        agent(1),
        Some(session(500)),
        "durable.step",
    );
    pair.take(&[late]);
    pair.same("after the run comes back");
    let durable = pair
        .folds
        .get::<Durable>()
        .expect("the stand-in is followed");
    assert!(
        durable.sessions.contains_key(&session(500))
            && durable.sessions.contains_key(&session(13))
            && [1, 7]
                .iter()
                .all(|n| !durable.sessions.contains_key(&session(*n))),
        "the run comes back with the latest part alone, which its record names, and no other \
         session of its parts: {FOLLOW}"
    );
    assert_eq!(
        pair.rows.folded().expect("the rows read").len(),
        parts - 2,
        "the other parts stay folded, and the rows of the run and of its latest part go: {FOLLOW}"
    );
}

#[test]
fn an_event_of_the_run_alone_that_comes_again_finds_the_run_that_folded_with_it() {
    let mut pair = Pair::new();
    let log = durable_log(4, 1);
    for (day, texts) in log.iter().enumerate() {
        pair.take(texts);
        let d = i64::try_from(day).expect("a day");
        pair.fold(at(d + 1, 0));
    }
    pair.fold(at(6, 0));
    assert!(
        !pair.folds.holds(&Key::Run(run(1))),
        "the run of the agent folded"
    );
    // In its new version the event names nothing of the run: the key of its id alone finds it.
    let run_and_agent = format!(r#","run":"{}","agent":"{}""#, run(1), agent(1));
    let opened = log[0][0]
        .replace(&run_and_agent, "")
        .replace(r#""version":1"#, r#""version":2"#);
    pair.store
        .append(vec![opened])
        .expect("the store in memory appends");
    let caught = pair
        .folds
        .catch_up_folded(&pair.store.reader(), &pair.rows)
        .expect("the store in memory reads");
    assert_eq!(
        caught.back.first(),
        Some(&run(1)),
        "the key of the run's own event finds its group: {FOLLOW}"
    );
}

/// T131: an event that comes again with another text, which the stand-in cannot take in place,
/// rebuilds it from the whole log, which brings every folded group back into memory: each is
/// given as brought back, so that its rows go and no group stands both in memory and in the rows.
#[test]
fn a_rebuild_for_an_event_that_comes_again_gives_back_every_folded_group() {
    let mut pair = Pair::new();
    let log = durable_log(6, 1);
    for (day, texts) in log.iter().enumerate() {
        pair.take(texts);
        let d = i64::try_from(day).expect("a day");
        pair.fold(at(d + 1, 0));
    }
    let folded: Vec<RunId> = (pair.rows.folded().expect("the rows read").iter())
        .map(|found| found.group)
        .collect();
    assert!(
        folded.len() > 2 && folded.contains(&run(100)),
        "the parts and the runs of the first days folded early: {folded:?}"
    );
    // The last event of the last day, of a session that stands, comes again with another text:
    // no key of it finds a folded group, and the stand-in cannot take it in place.
    let last = log.last().and_then(|texts| texts.last()).expect("an event");
    let changed = last.replace(r#""version":1"#, r#""version":2"#);
    pair.store
        .append(vec![changed])
        .expect("the store in memory appends");
    let caught = pair
        .folds
        .catch_up_folded(&pair.store.reader(), &pair.rows)
        .expect("the store in memory reads");
    let mut back = caught.back.clone();
    back.sort();
    let mut expected = folded.clone();
    expected.sort();
    assert_eq!(
        back, expected,
        "every folded group came back with the rebuild, and goes: {FOLLOW}"
    );
    pair.rows.unfold(&caught.back).expect("the rows go");
    pair.never
        .catch_up(&pair.store.reader())
        .expect("the store in memory reads");
    for group in &folded {
        assert!(
            pair.rows.group(*group).expect("the rows read").is_none(),
            "no group stands both in memory and in the rows: {group}: {FOLLOW}"
        );
    }
    pair.same("after the rebuild for an event that came again");
}

#[test]
fn a_record_that_does_not_read_resets_every_projection() {
    let mut pair = Pair::new();
    for (day, texts) in durable_log(4, 1).iter().enumerate() {
        pair.take(texts);
        let d = i64::try_from(day).expect("a day");
        pair.fold(at(d + 1, 0));
    }
    pair.fold(at(6, 0));
    let mut group = pair
        .rows
        .group(run(1))
        .expect("the rows read")
        .expect("folded");
    group.runs = BTreeSet::from([run(1)]);
    let broken = Folded {
        group,
        mark: mark("build-1"),
        at: *pair.folds.at().expect("a position"),
        rows: vec![Row::record("durable", run(1), "not a record".to_owned())],
    };
    pair.rows
        .fold(&[broken])
        .expect("the rows in memory are written");
    let late = event(
        600,
        at(7, 9),
        run(1),
        agent(1),
        Some(session(600)),
        "durable.step",
    );
    pair.store
        .append(vec![late])
        .expect("the store in memory appends");
    let caught = pair.folds.catch_up_folded(&pair.store.reader(), &pair.rows);
    assert!(
        caught.is_err(),
        "a record that does not read fails: {FOLLOW}"
    );
    assert!(
        pair.folds.at().is_none(),
        "every projection is reset, to be rebuilt: {FOLLOW}"
    );
}

#[test]
fn the_groups_fold_in_the_order_that_the_projection_names_them() {
    let mut pair = Pair::new();
    for texts in durable_log(1, 1) {
        pair.take(&texts);
    }
    let named: Vec<RunId> = pair
        .folds
        .ended(at(2, 0))
        .iter()
        .map(|group| group.run)
        .collect();
    let given: Vec<RunId> = pair
        .folds
        .get::<Durable>()
        .expect("the stand-in is followed")
        .ended(at(2, 0))
        .iter()
        .map(|group| group.run)
        .collect();
    assert_eq!(
        named, given,
        "the parts fold before the runs that they are of: {FOLLOW}"
    );
    assert!(
        named.windows(2).any(|two| two[0] > two[1]),
        "the order of the projection is not the order of the names"
    );
}

/// The daemon after nine days of the durable agent's log, working every third day, folded at the
/// end of each: its sessions of days 0, 3 and 6 are parts, and its run folded with its record.
fn nine_days() -> Pair {
    let mut pair = Pair::new();
    for (day, texts) in durable_log(9, 3).iter().enumerate() {
        pair.take(texts);
        pair.fold(at(i64::try_from(day).expect("a day") + 1, 0));
    }
    assert!(
        !pair.folds.holds(&Key::Run(run(1))) && !pair.folds.holds(&Key::Session(session(13))),
        "the run and its last part folded"
    );
    pair
}

#[test]
fn a_part_comes_back_after_the_run_with_a_record_that_its_events_name() {
    let mut pair = nine_days();
    // The event names the last part alone: the part's own events name the run.
    let late = event_with(700, at(9, 9), None, Some(session(13)), "durable.step", "{}");
    pair.store
        .append(vec![late])
        .expect("the store in memory appends");
    let caught = pair
        .folds
        .catch_up_folded(&pair.store.reader(), &pair.rows)
        .expect("the store in memory reads");
    let back: BTreeSet<RunId> = caught.back.iter().copied().collect();
    assert_eq!(
        back,
        BTreeSet::from([part_of(session(13)), run(1)]),
        "the run comes back with its record before the part: {FOLLOW}"
    );
    pair.rows.unfold(&caught.back).expect("the rows go");
    pair.never
        .catch_up(&pair.store.reader())
        .expect("the store in memory reads");
    pair.same("after the part and its run come back");
}

#[test]
fn a_record_taken_back_counts_as_a_group_that_came_back_for_the_next_round() {
    let mut pair = nine_days();
    // A new session of the agent states no lineage: the latest id of the agent, which the record
    // holds, names the part that it continues.
    let late = event(
        800,
        at(9, 9),
        run(1),
        agent(1),
        Some(session(800)),
        "durable.step",
    );
    pair.store
        .append(vec![late])
        .expect("the store in memory appends");
    let caught = pair
        .folds
        .catch_up_folded(&pair.store.reader(), &pair.rows)
        .expect("the store in memory reads");
    assert_eq!(
        caught.back,
        [run(1), part_of(session(13))],
        "the record taken back names the latest part in the next round: {FOLLOW}"
    );
}
