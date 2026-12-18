//! The rows of the fold: a group of runs that ended past the hold leaves the memory of the daemon,
//! its answers stand as rows of the store, and a late event that names it brings it back from the
//! log.
//!
//! The daemon's memory grows with what stands and with the world, never with the log
//! (`docs/concepts/storage.md`, under Retention). What stands is a group that has not ended, and
//! a group that ended within the hold. A [`Group`] is a run with the runs absorbed into it, their
//! agents, their sessions with those that a lineage joins to them and those that wait on a harness
//! id of one of them, and the harness ids of those sessions; the run names it.
//!
//! The rows ([`Row`]) and the keys that find a group are written and read through [`FoldedWrite`]
//! and [`FoldedRead`]: the store on SQLite holds them in the tables of migration 0002
//! (`crate::sqlite`), and [`MemoryFolds`] holds them in memory for a test. What a row holds, the
//! answer of the API, is the daemon's to write.

use core::num::NonZeroU64;
use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::time::Timestamp;
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use crate::contract::{Position, StoreError};

/// The family of the rows that are keys alone: each finds its group.
pub const KEYS: &str = "key";

/// The mark of the rows: the SHA-256 of the build, the price table, the zone, the version of each
/// projection and the mark of the kinds that wrote them. Rows of another mark are written again.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Mark([u8; 32]);

impl Mark {
    /// The mark of what writes the rows. Each text is taken with its length, so that no two lists
    /// of parts give one mark, and the versions in the order of their names.
    pub fn of(
        build: &str,
        prices: &str,
        zone: &str,
        versions: &[(&str, u32)],
        kinds: &[u8; 32],
    ) -> Self {
        /// A text with its length before it.
        fn text(hash: &mut Sha256, text: &str) {
            hash.update((text.len() as u64).to_be_bytes());
            hash.update(text.as_bytes());
        }
        let mut hash = Sha256::new();
        text(&mut hash, build);
        text(&mut hash, prices);
        text(&mut hash, zone);
        let versions: BTreeMap<&str, u32> = versions.iter().copied().collect();
        for (name, version) in versions {
            text(&mut hash, name);
            hash.update(version.to_be_bytes());
        }
        hash.update(kinds);
        Self(hash.finalize().into())
    }

    /// The mark of its bytes, as a row holds them.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Its bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// What finds a group: one of its runs, agents or sessions, the harness id of one of its
/// sessions, or the id of an event whose answer it holds, such as a decision. A key may find more
/// than one group: two sessions of two groups may state one harness id.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Key {
    /// A run.
    Run(RunId),
    /// An agent.
    Agent(AgentId),
    /// A session.
    Session(SessionId),
    /// The id that a harness gave a session, with the name of that harness: the same id from two
    /// harnesses is two keys.
    Harness(HarnessName, ExternalId),
    /// An event.
    Event(Uuid),
}

impl Key {
    /// Its text, as the column `key` holds it: `run/<id>`, `agent/<id>`, `session/<id>`,
    /// `harness/<harness>/<id>` or `event/<id>`.
    pub fn text(&self) -> String {
        match self {
            Self::Run(id) => format!("run/{id}"),
            Self::Agent(id) => format!("agent/{id}"),
            Self::Session(id) => format!("session/{id}"),
            Self::Harness(harness, id) => format!("harness/{harness}/{}", id.as_str()),
            Self::Event(id) => format!("event/{}", id.hyphenated()),
        }
    }

    /// The key of a text that [`Key::text`] gave, or `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let (family, id) = text.split_once('/')?;
        match family {
            "run" => id.parse().ok().map(Self::Run),
            "agent" => id.parse().ok().map(Self::Agent),
            "session" => id.parse().ok().map(Self::Session),
            "harness" => {
                let (harness, id) = id.split_once('/')?;
                let id = ExternalId::try_from(id.to_owned()).ok()?;
                harness
                    .parse()
                    .ok()
                    .map(|harness| Self::Harness(harness, id))
            }
            "event" => Uuid::try_parse(id).ok().map(Self::Event),
            _ => None,
        }
    }
}

/// A group of runs that folds and comes back as one: named by the run that the others are
/// absorbed into, which [`Group::runs`] holds too.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Group {
    /// The run that names it.
    pub run: RunId,
    /// Its runs, the one that names it among them.
    pub runs: BTreeSet<RunId>,
    /// The agents of those runs.
    pub agents: BTreeSet<AgentId>,
    /// The sessions of those agents, those that a lineage joins to them, and those that wait on a
    /// harness id of one of them.
    pub sessions: BTreeSet<SessionId>,
    /// The harness ids of those sessions, each with the name of its harness.
    pub harness: BTreeSet<(HarnessName, ExternalId)>,
}

impl Group {
    /// A group of one run and nothing else yet.
    pub fn of(run: RunId) -> Self {
        Self {
            run,
            runs: BTreeSet::from([run]),
            agents: BTreeSet::new(),
            sessions: BTreeSet::new(),
            harness: BTreeSet::new(),
        }
    }

    /// Every key that finds it.
    pub fn keys(&self) -> Vec<Key> {
        let runs = self.runs.iter().copied().map(Key::Run);
        let agents = self.agents.iter().copied().map(Key::Agent);
        let sessions = self.sessions.iter().copied().map(Key::Session);
        let harness = self
            .harness
            .iter()
            .cloned()
            .map(|(harness, id)| Key::Harness(harness, id));
        runs.chain(agents).chain(sessions).chain(harness).collect()
    }

    /// Takes in what another naming of the same group holds.
    pub fn join(&mut self, other: Self) {
        self.runs.extend(other.runs);
        self.agents.extend(other.agents);
        self.sessions.extend(other.sessions);
        self.harness.extend(other.harness);
    }

    /// Takes in a key: a run, an agent, a session or a harness id. A key of an event names no
    /// part of a group.
    pub(crate) fn add(&mut self, key: Key) {
        match key {
            Key::Run(run) => {
                self.runs.insert(run);
            }
            Key::Agent(agent) => {
                self.agents.insert(agent);
            }
            Key::Session(session) => {
                self.sessions.insert(session);
            }
            Key::Harness(harness, id) => {
                self.harness.insert((harness, id));
            }
            Key::Event(_) => {}
        }
    }
}

/// A place in the order of a list: a time, then an id. An item without a time stands after every
/// time. A page starts after a place, so the place of an answer is unique within its family: two
/// rows at one place would be read together or skipped together. The keys that find a group are
/// looked up by key, never read in pages, and each stands at no time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Place {
    /// The time by which the list is ordered, or `None`.
    pub at: Option<Timestamp>,
    /// The id that orders the items of one time.
    pub id: Uuid,
}

impl Place {
    /// The key of the order: the time in milliseconds, and no time after every time.
    pub fn key(self) -> (i64, Uuid) {
        (self.at.map_or(i64::MAX, Timestamp::unix_millis), self.id)
    }

    /// The place of a key of the order.
    pub fn of_key(at: i64, id: Uuid) -> Self {
        Self {
            at: (at != i64::MAX)
                .then(|| Timestamp::from_unix_millis(at).ok())
                .flatten(),
            id,
        }
    }
}

/// Which way a list runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// The latest place first.
    NewestFirst,
    /// The earliest place first.
    OldestFirst,
}

impl Order {
    /// Whether `place` comes after `named` in this order.
    pub fn after(self, place: Place, named: Place) -> bool {
        match self {
            Self::NewestFirst => place.key() < named.key(),
            Self::OldestFirst => place.key() > named.key(),
        }
    }
}

/// One row of a folded group: an answer, or a key alone.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row {
    /// The family: one kind of answer, or [`KEYS`].
    pub family: String,
    /// Its key: unique within its family and mark for an answer, and once for each group that it
    /// finds for a key that finds a group.
    pub key: String,
    /// Its place in the order of its list.
    pub place: Place,
    /// The project, for the filter of the lists.
    pub project: Option<ProjectId>,
    /// The run, for the filter of the lists.
    pub run: Option<RunId>,
    /// The agent, for the filter of the lists.
    pub agent: Option<AgentId>,
    /// The session, for the filter of the lists.
    pub session: Option<SessionId>,
    /// The node, for the filter of the lists.
    pub node: Option<NodeId>,
    /// The name, for the filter of the lists.
    pub name: Option<String>,
    /// The end, for the filters of the lists.
    pub ended: Option<Timestamp>,
    /// The answer as the API gives it, or `None` for a key alone.
    pub data: Option<String>,
}

impl Row {
    /// A row of a family and a key at a place, with nothing for the filters and no data.
    pub fn new(family: &str, key: String, place: Place) -> Self {
        Self {
            family: family.to_owned(),
            key,
            place,
            project: None,
            run: None,
            agent: None,
            session: None,
            node: None,
            name: None,
            ended: None,
            data: None,
        }
    }

    /// The row of a key that finds its group. It stands at no time, at the id of the run, the
    /// agent, the session or the event, and at the nil id for a harness id.
    pub fn key(key: &Key) -> Self {
        let id = match key {
            Key::Run(id) => uuid_of(id.as_bytes()),
            Key::Agent(id) => uuid_of(id.as_bytes()),
            Key::Session(id) => uuid_of(id.as_bytes()),
            Key::Harness(_, _) => Uuid::nil(),
            Key::Event(id) => *id,
        };
        Self::new(KEYS, key.text(), Place { at: None, id })
    }
}

/// The UUID of the bytes of an id.
fn uuid_of(bytes: &[u8; 16]) -> Uuid {
    Uuid::from_bytes(*bytes)
}

/// A group as it folds: its rows under a mark, at the position of the projections that wrote it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Folded {
    /// The group.
    pub group: Group,
    /// The mark of the rows.
    pub mark: Mark,
    /// The position of the fold.
    pub at: Position,
    /// Its answers, and any key that finds it beyond those of the group, such as the event of a
    /// decision. The store adds the row of each key of the group.
    pub rows: Vec<Row>,
}

impl Folded {
    /// Its rows and the row of each key of its group, as the store holds them: a key that finds
    /// the group is held once, however often it is given.
    pub fn all_rows(&self) -> Vec<Row> {
        let mut keys = BTreeSet::new();
        self.rows
            .iter()
            .cloned()
            .chain(self.group.keys().iter().map(Row::key))
            .filter(|row| row.family != KEYS || keys.insert(row.key.clone()))
            .collect()
    }
}

/// Where a group is folded: under a mark, at the change and check of its fold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FoldedAt {
    /// The run that names the group.
    pub group: RunId,
    /// The mark of its rows.
    pub mark: Mark,
    /// The change of the position of its fold.
    pub change: NonZeroU64,
    /// The check of that change.
    pub check: u32,
}

/// The rows of a family that a read takes: each filter that is set holds.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Narrow {
    /// One of these projects.
    pub projects: Option<BTreeSet<ProjectId>>,
    /// This run.
    pub run: Option<RunId>,
    /// This agent.
    pub agent: Option<AgentId>,
    /// This session.
    pub session: Option<SessionId>,
    /// This node.
    pub node: Option<NodeId>,
    /// This name.
    pub name: Option<String>,
    /// Ended (`true`) or not (`false`).
    pub ended: Option<bool>,
    /// Ended at this time or after it.
    pub ended_since: Option<Timestamp>,
}

impl Narrow {
    /// Whether a row passes every filter that is set.
    pub fn holds(&self, row: &Row) -> bool {
        self.projects
            .as_ref()
            .is_none_or(|projects| row.project.is_some_and(|id| projects.contains(&id)))
            && is(self.run, row.run)
            && is(self.agent, row.agent)
            && is(self.session, row.session)
            && is(self.node, row.node)
            && is(self.name.as_ref(), row.name.as_ref())
            && self.ended.is_none_or(|ended| row.ended.is_some() == ended)
            && self
                .ended_since
                .is_none_or(|since| row.ended.is_some_and(|ended| ended >= since))
    }
}

/// Whether a row holds what a filter wants, where it wants something.
fn is<T: PartialEq>(want: Option<T>, has: Option<T>) -> bool {
    want.is_none_or(|want| has == Some(want))
}

/// The reads of the folded rows.
pub trait FoldedRead {
    /// The rows of a family under a mark that `narrow` holds, in `order`, after the place `after`
    /// where one is given, at most `limit`. The place of each answer is unique within its family
    /// ([`Place`]).
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError>;

    /// The row of a key in a family under a mark. A key that finds a group ([`KEYS`]) may stand
    /// once for each group that it finds, and this gives the one of the last group in the order of
    /// the run: [`FoldedRead::found`] gives each.
    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError>;

    /// Where each group that a key finds is folded, under each mark that holds it, in the order of
    /// the mark and the run.
    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError>;

    /// The group that a run names, as its keys hold it under any mark, where it is folded. A key
    /// whose text names nothing is an error.
    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError>;

    /// Every folded group, under each mark, in the order of the mark and the run.
    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError>;
}

/// The writes of the folded rows. Each call is one unit: all of it is kept, or none.
pub trait FoldedWrite: FoldedRead {
    /// Writes each group under its mark with its rows and the row of each of its keys, in place
    /// of what the group held under that mark, in turn. An answer that another group holds under
    /// the mark, or that the group gives twice, is an error, and nothing is written.
    fn fold(&mut self, folded: &[Folded]) -> Result<(), StoreError>;

    /// Removes the rows of groups under every mark: they stand in memory again.
    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError>;

    /// Removes every group and row of a mark, once the rows of the mark that replaces it are
    /// whole.
    fn drop_mark(&mut self, mark: &Mark) -> Result<(), StoreError>;
}

/// The folded rows in memory, for a test: what the store on SQLite holds, in maps, with the same
/// answers and the same refusals.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MemoryFolds {
    groups: BTreeMap<(Mark, RunId), FoldedAt>,
    rows: BTreeMap<(Mark, String, String, RunId), Row>,
}

impl MemoryFolds {
    /// Removes the rows of a group under a mark.
    fn clear(&mut self, mark: Mark, group: RunId) {
        self.groups.remove(&(mark, group));
        self.rows
            .retain(|(of, _, _, held), _| *of != mark || *held != group);
    }

    /// Writes one group under its mark, in place of what it held under that mark.
    fn write(&mut self, folded: &Folded) -> Result<(), StoreError> {
        let (mark, run) = (folded.mark, folded.group.run);
        self.clear(mark, run);
        self.groups.insert(
            (mark, run),
            FoldedAt {
                group: run,
                mark,
                change: folded.at.change(),
                check: folded.at.check(),
            },
        );
        for row in folded.all_rows() {
            let held = (mark, row.family.clone(), row.key.clone(), run);
            let answer_held = row.family != KEYS
                && self.rows.keys().any(|(of, family, key, _)| {
                    *of == mark && *family == row.family && *key == row.key
                });
            if answer_held || self.rows.contains_key(&held) {
                return Err(StoreError::new(format!(
                    "the folded row {} of the family {} was not written: it is held already",
                    row.key, row.family
                )));
            }
            self.rows.insert(held, row);
        }
        Ok(())
    }
}

impl FoldedRead for MemoryFolds {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        let mut rows: Vec<Row> = self
            .rows
            .iter()
            .filter(|((of, held, _, _), row)| {
                of == mark
                    && held == family
                    && narrow.holds(row)
                    && after.is_none_or(|after| order.after(row.place, after))
            })
            .map(|(_, row)| row.clone())
            .collect();
        rows.sort_by_key(|row| row.place.key());
        if order == Order::NewestFirst {
            rows.reverse();
        }
        rows.truncate(limit.get());
        Ok(rows)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        Ok(self
            .rows
            .iter()
            .filter(|((of, held, text, _), _)| of == mark && held == family && text == key)
            .map(|(_, row)| row.clone())
            .next_back())
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        let text = key.text();
        Ok(self
            .rows
            .keys()
            .filter(|(_, family, held, _)| family == KEYS && *held == text)
            .filter_map(|(mark, _, _, group)| self.groups.get(&(*mark, *group)).copied())
            .collect())
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        let mut group: Option<Group> = None;
        for (mark, family, key, held) in self.rows.keys() {
            if family == KEYS && *held == run && self.groups.contains_key(&(*mark, run)) {
                let key = Key::parse(key).ok_or_else(|| {
                    StoreError::new(format!("a folded key `{key}` names nothing"))
                })?;
                group.get_or_insert_with(|| Group::of(run)).add(key);
            }
        }
        Ok(group)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        Ok(self.groups.values().copied().collect())
    }
}

impl FoldedWrite for MemoryFolds {
    fn fold(&mut self, folded: &[Folded]) -> Result<(), StoreError> {
        let mut next = self.clone();
        for group in folded {
            next.write(group)?;
        }
        *self = next;
        Ok(())
    }

    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        self.groups.retain(|(_, group), _| !groups.contains(group));
        self.rows
            .retain(|(_, _, _, group), _| !groups.contains(group));
        Ok(())
    }

    fn drop_mark(&mut self, mark: &Mark) -> Result<(), StoreError> {
        self.groups.retain(|(of, _), _| of != mark);
        self.rows.retain(|(of, _, _, _), _| of != mark);
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests;
