//! The fold: a group of runs that ended past the hold leaves the memory of the daemon, its answers
//! stand as rows of the store, and a late event that names it brings it back from the log.
//!
//! The daemon's memory grows with what stands and with the world, never with the log
//! (`docs/concepts/storage.md`, under Retention). What stands is a group that has not ended, and
//! a group that ended within the hold. A [`Group`] is a run with the runs absorbed into it, their
//! agents, their sessions with those that a lineage joins to them and those that wait on a harness
//! id of one of them, and the harness ids of those sessions; the run names it.
//!
//! - **A projection that parts its state by group** is a [`Parted`] beside the contract's
//!   `Projection`, which stays as it is: the projection that names the groups gives those that
//!   ended before a time, and every parted projection forgets a group and says whether it holds a
//!   run, an agent or a session. It still reads no clock and does no I/O.
//! - **The hold and the tick** are the hub's: [`Folding`] takes the time from the clock that the
//!   hub gives, and says before which time a group may fold and whether a batch folds.
//! - **The fold** (`Followers::fold`) goes group by group: it asks the caller for the answers of
//!   the group, writes them with the keys of the group under a [`Mark`] in a unit of its own, and only then makes every parted projection forget the group.
//!   A group whose answers fail, or whose write the store refuses, stands and blocks no other.
//!   At its end, whether or not a group folded, every parted projection forgets what it holds of
//!   no group and no longer needs ([`Parted::folded`]), so its memory stays bounded where nothing
//!   runs and no group folds.
//! - **The bring-back** (`Followers::bring_back`, `Followers::back`) gives every parted
//!   projection the events of each run of the group by `Scope::Run` and of each session by
//!   `Scope::Session`, which the indexes `events_of_run` and `events_of_session` of the store
//!   read, up to the position of the projections and each id once. The net of
//!   `Followers::catch_up_folded` brings back the group of an event whose run, agent or session,
//!   or a key that a parted projection says it names ([`Parted::names`]), no parted projection
//!   holds, where the keys find it folded at an earlier position. Once a group is back, the net
//!   reads the keys of the event again over what memory then holds, and brings back what is new,
//!   until no group comes back: so a key that only a folded group knows, such as the lineage that
//!   the report of a session states, brings its group back too. No group comes back twice, so the
//!   rounds are bounded by the groups, the parts and the records on disk. A taken-back record
//!   counts as a group that came back, since it may change the keys that an event names. An
//!   event that comes again names the runs and the sessions at which the log held it before
//!   (`Reader::earlier`), whose keys find the group that held it when it folded, so the rows hold
//!   no key of an event. A key of an event that a parted projection names finds its group through
//!   the event that the log holds of it (`Reader::get`): so a report whose envelope names nothing
//!   of the group comes to the group of the event it is about. The rows of a group brought back
//!   stay until the caller removes them once it stands in memory, and a read takes a group from
//!   memory where memory holds it. A group that stands while its rows
//!   stayed, as after a start, is never brought back again: its events would be given twice. Where a
//!   parted projection is rebuilt and what is folded is not known, or it keeps a record of a folded
//!   group, every parted one is rebuilt with it, and every folded group comes back.
//! - **An event that comes again** in a group that stands costs that group at most
//!   (`super::follow`, `follow/again.rs`): a projection takes it in place where it can prove what
//!   it then holds ([`Parted::takes_again`]), and otherwise steps back from the group and takes
//!   its events again ([`Parted::standing`], [`Parted::step_back`]). Where the whole log is read
//!   for it, each group that was folded before is forgotten again after.
//! - **A part and a record.** A group holds its parts apart from its agent and run record: a
//!   projection may give a session that ended past the hold as a group of its own, a part, while
//!   the agent, the run or the lineage that it is of stands, and keep a small record of what
//!   stands ([`Parted::record`]). A part folds and comes back by its events, as any group, and
//!   folds before the group that it is of. A group of which a parted projection keeps a record
//!   folds with its record as a row of [`RECORDS`], and its own events are those of its sessions
//!   and those of its runs whose envelope names no session or one of its own, and a later event
//!   that names the group takes back the record and gives those events again ([`Parted::take_back`]), never the events of its parts. A part
//!   comes back after the groups with a record that its events name, such as the run that it is
//!   of, so its events never make that run stand without its record. So a durable agent
//!   costs no memory that grows with its parts. A read sees each session in one
//!   place: in memory, or in the rows of the part or the group that folded it.
//!
//! The rows ([`Row`]) and the keys that find a group are written and read through [`FoldedWrite`]
//! and [`FoldedRead`]: the store on SQLite holds them in the tables of migration 0002
//! (`crate::sqlite`), and [`MemoryFolds`] holds them in memory for a test. What a row holds, the
//! answer of the API, is the daemon's to write.

use core::num::NonZeroU64;
use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::clock::Clock;
use hive_core::id::{AgentId, ExternalId, NodeId, ProjectId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::time::{Duration, Timestamp};
use sha2::{Digest as _, Sha256};
use uuid::Uuid;

use crate::contract::{Part, Position, StoreError, Stored};

/// How far the hub's clock moves between two folds that a batch runs, one hour, so that a
/// simulated week folds as a real one does.
pub const EVERY_MS: u64 = 3_600_000;

/// The family of the rows that are keys alone: each finds its group.
pub const KEYS: &str = "key";

/// The family of the rows that hold the record of a group that a parted projection keeps
/// ([`Parted::record`]): one row for each projection that keeps one, under the key that
/// [`record_key`] gives.
pub const RECORDS: &str = "record";

/// The key of the row of the record that a projection keeps of a group: `<projection>/<run>`.
pub fn record_key(projection: &str, group: RunId) -> String {
    format!("{projection}/{group}")
}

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

/// What the store knows of the earlier texts of the id of an event that comes again
/// ([`Parted::takes_again`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Before {
    /// The parts in which two texts of the id ever differed (`Reader::difference`).
    parts: BTreeSet<Part>,
    /// The run and the session that each earlier text stated (`Reader::earlier`), where the store
    /// gives them.
    places: Option<Vec<(Option<RunId>, Option<SessionId>)>>,
}

impl Before {
    /// What the record of the differences and the earlier places of an id say.
    pub fn new(
        parts: BTreeSet<Part>,
        places: Option<Vec<(Option<RunId>, Option<SessionId>)>>,
    ) -> Self {
        Self { parts, places }
    }

    /// Whether every text of the id stated one kind.
    pub fn same_kind(&self) -> bool {
        !self.parts.contains(&Part::Kind)
    }

    /// Whether every text of the id stated one run, one agent, one session and one turn, or left
    /// out the same of them.
    pub fn same_tree(&self) -> bool {
        !self.parts.contains(&Part::Tree)
    }

    /// Whether every text of the id stated one node.
    pub fn same_node(&self) -> bool {
        !self.parts.contains(&Part::Node)
    }

    /// The run and the session that each earlier text stated, or `None` where the store does not
    /// give them. The data and the actor of two texts are not told here: two texts of two
    /// versions, one of which this build does not read, are not compared in them.
    pub fn places(&self) -> Option<&[(Option<RunId>, Option<SessionId>)]> {
        self.places.as_deref()
    }
}

/// The part of a projection that parts its state by group, beside its `Projection`. It reads no
/// clock and does no I/O: the time before which a group may fold comes from the hub.
pub trait Parted {
    /// The groups that ended before `before`: every run and session of each holds an end, and the
    /// latest of those ends and of the last event of each session came before it. Only the
    /// projection that names the groups gives any; one that forgets by them gives none. A part, a
    /// session that ended before it while what it is of stands, is a group of its own, given
    /// before the group that it is of, which then holds none of it ([`Parted::record`]).
    fn ended(&self, before: Timestamp) -> Vec<Group> {
        let _ = before;
        Vec::new()
    }

    /// Of the groups that [`Parted::ended`] gives, those of the runs and the sessions of `keys`, and
    /// maybe others, in the same order. A rebuild asks this after each page of
    /// the log, with the runs and the sessions whose group may have ended since the page before
    /// (`follow/refold/due.rs`), so a projection that names groups finds them from the keys, at the
    /// cost of their groups and not of all that stands. By default it gives every group that ended.
    ///
    /// Only where one projection alone names groups may it give one that is not of `keys`. The groups
    /// that several name are joined by their run, and one that the others were not asked for would
    /// fold without what they hold of it. A part of a group of `keys` is asked for with its group.
    fn ended_among(&self, keys: &BTreeSet<Key>, before: Timestamp) -> Vec<Group> {
        let _ = keys;
        self.ended(before)
    }

    /// Forgets every run, agent and session of a group, and what it holds of them alone.
    fn forget(&mut self, group: &Group);

    /// The end of a fold. Every fold gives it once, after the groups that it forgot, whether or
    /// not a group folded, and so does a rebuild that folds after each page, and a catch-up in which
    /// the projection took the whole log for an event that came again and then forgot what is
    /// folded (`super::follow`): the projection
    /// forgets here what it holds of no group and no longer needs, so that its memory stays
    /// bounded where no group folds, as in a home where nothing runs. A fold whose read fails
    /// gives no end, and the next fold gives it. What it forgets is needed neither at the point of
    /// a fold nor at that of a page: `refolded_as_followed` compares projections kept up, which
    /// had the end after each fold, with projections rebuilt, which had it after each page.
    /// Nothing by default.
    fn folded(&mut self) {}
    /// The end of a bring-back. Every catch up through the net of the fold gives it once, after
    /// every group that the net brought back and after what its caller brings back with them, such
    /// as their parts (`Followers::catch_up_folded_then`), and never between two groups; so does a
    /// caller that brings groups back by their keys (`Followers::end_back`), and a rebuild that
    /// folds as it goes, after the events of each page. A projection applies here what a record
    /// that it took back holds only for as long as what came back with it has not come back yet,
    /// such as a bound that the record of a group keeps for parts that may stay folded. Nothing by
    /// default.
    fn back_ended(&mut self) {}

    /// Whether it holds a run, an agent or a session, or the session of a harness id.
    fn holds(&self, key: &Key) -> bool;

    /// What an event names beyond the run, the agent and the session of its envelope, such as the
    /// harness id of a session that a lineage continues, so that the net of the catch-up brings a
    /// folded group back when a later event names it on every path that folds. It is read over
    /// what memory holds, and read again each time that the net brings a group back, so what it
    /// names may lean on what a folded group holds. None by default.
    fn names(&self, event: &Stored) -> Vec<Key> {
        let _ = event;
        Vec::new()
    }

    /// The record that it keeps of a group as the group folds, or `None` where the group comes
    /// back by its events alone, as by default. A group of which any parted projection keeps a
    /// record is one that its parts fold apart from, such as a durable agent with its run: a later
    /// event brings it back as the record, a snapshot of what it holds (L8 of #8), and its own
    /// events, those of its sessions and those of its runs whose envelope names no session or one
    /// of its own, never the events of a part. The record holds what the projection holds of the
    /// group that those events do not give, such as what its folded parts leave to it, and it
    /// is small: it grows with neither the parts nor the log. The projection names a part before
    /// the group that it is of ([`Parted::ended`]), so a record counts the parts that fold beside
    /// it.
    fn record(&self, group: &Group) -> Option<String> {
        let _ = group;
        None
    }

    /// The agent through which memory holds more than a group that it gives as ended
    /// ([`Parted::ended`]), or `None` where the group is whole, as by default:
    ///
    /// - of a part, the agent that the part is of, which the group does not hold;
    /// - of the group that parts are of, an agent of its own of which a part stands in memory apart
    ///   from it.
    ///
    /// A projection whose [`Parted::ended`] gives parts answers it, unless every projection that it
    /// is ever followed with keeps in its record what a folded part leaves to its rest
    /// ([`Parted::record`]). One that keeps no such record, as the times and the costs of the
    /// daemon, answers for the rest without the part once the part left memory, so a caller folds the
    /// two in one fold and makes the rows of the rest before. The default then hides that from a
    /// start: the pass that folds as it goes would keep the rows of a part and let it go while its
    /// rest stands (`Followers::rebuild_folded`), and the rest would answer, and later be written,
    /// short of it.
    fn apart(&self, group: &Group) -> Option<AgentId> {
        let _ = group;
        None
    }

    /// Takes an event that comes again in place of the earlier event of its id, told what the store
    /// knows of the earlier texts of the id, and says whether it did: it says so only where what it
    /// holds after it is what a rebuild from the start gives, whatever the earlier text said. It
    /// is given every such event of a kind that it reads, and every one whose id was ever of
    /// another kind. It may never have taken the earlier event, as for `Projection::replace`: a
    /// group that came back for the event was read below its new position, where the log holds the
    /// id no more. So it takes back what it holds of the id, if anything, and never what the
    /// earlier text would have given. Where it says `false`, it may have let go of what it held of
    /// the id, and the framework asks `Projection::replace`, and takes the group of the event again
    /// or rebuilds it (`super::follow`, an event that comes again). `false` by default.
    fn takes_again(&mut self, event: &Stored, before: &Before) -> bool {
        let _ = (event, before);
        false
    }

    /// The group in memory that a run or a session is of, whole: every run, agent and session that
    /// what it holds links to it, so that the events of its runs and its sessions give again all
    /// that it holds of any of them. It names no run and no session of a group or a part that
    /// folded, whose events would come back into memory beside its rows. Only the projection that
    /// names groups gives one, and by default none is given.
    fn standing(&self, key: &Key) -> Option<Group> {
        let _ = key;
        None
    }

    /// Steps back from a group that stands, whose events come again next: it forgets what the
    /// events of the runs and the sessions of the group gave, also what it keeps of the world by
    /// an event of `again`, the ids of which another text came, and it keeps what the parts of the
    /// group left to it as they folded. It says whether what it holds once it took those events
    /// again is what a rebuild from the start gives; where it is not, the projection is rebuilt
    /// from the whole log. No end of a bring-back need follow ([`Parted::back_ended`]).
    ///
    /// `false` by default. Where a projection keeps nothing but what the events that name a run or
    /// a session of a group gave of that group, and no record of it ([`Parted::record`]), it
    /// forgets the group as at a fold ([`Parted::forget`]) and says `true`.
    fn step_back(&mut self, group: &Group, again: &BTreeSet<Uuid>) -> bool {
        let _ = (group, again);
        false
    }

    /// Takes back the record that it kept of a group ([`Parted::record`]), before the group's own
    /// events come back. A record that it cannot read is an error, and every
    /// projection is reset.
    fn take_back(&mut self, group: &Group, record: &str) -> Result<(), StoreError> {
        let _ = (group, record);
        Ok(())
    }
}

/// The hold and the tick of the fold, on the hub's clock. The hold is the daemon's one hold of a
/// day, which it gives ([`Folding::new`]), so that the hold of the fold and of the takes are one
/// value. It holds the time of the last fold, so it is never copied: a copy that folded would leave
/// the original due.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Folding {
    /// The hold, in milliseconds.
    hold: u64,
    /// The step of the hub's clock between two folds of a batch, in milliseconds.
    every: u64,
    /// The time of the last fold, by the hub's clock.
    last: Option<Timestamp>,
}

impl Folding {
    /// A hold, and how far the hub's clock moves between two folds that a batch runs, which is
    /// [`EVERY_MS`] for the daemon.
    pub fn new(hold: Duration, every: Duration) -> Self {
        Self {
            hold: hold.as_millis(),
            every: every.as_millis(),
            last: None,
        }
    }

    /// The time before which a group may fold, by the hub's clock: its time less the hold.
    pub fn before(&self, clock: &dyn Clock) -> Timestamp {
        self.before_at(clock.now())
    }

    /// The time before which a group may fold at `now`.
    pub(crate) fn before_at(&self, now: Timestamp) -> Timestamp {
        let millis = now
            .unix_millis()
            .saturating_sub(i64::try_from(self.hold).unwrap_or(i64::MAX));
        Timestamp::from_unix_millis(millis.max(0)).unwrap_or(Timestamp::MIN)
    }

    /// Whether a batch folds: no fold ran yet, or the hub's clock moved by the step since the last.
    /// The tick of the ends folds whatever this says.
    pub fn due(&self, clock: &dyn Clock) -> bool {
        self.last.is_none_or(|last| {
            clock
                .now()
                .since(last)
                .is_some_and(|since| since.as_millis() >= self.every)
        })
    }

    /// The time of the last fold, by the hub's clock.
    pub fn last(&self) -> Option<Timestamp> {
        self.last
    }

    /// Notes a fold at `at`.
    pub(crate) fn folded(&mut self, at: Timestamp) {
        self.last = Some(at);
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

    /// The row of the record that a projection keeps of a group ([`Parted::record`]). It stands
    /// at no time, at an id of its key, so that its place is its own within its family.
    pub fn record(projection: &str, group: RunId, record: String) -> Self {
        let key = record_key(projection, group);
        let digest: [u8; 32] = Sha256::digest(key.as_bytes()).into();
        let mut id = [0; 16];
        id.copy_from_slice(&digest[..16]);
        let mut row = Self::new(
            RECORDS,
            key,
            Place {
                at: None,
                id: Uuid::from_bytes(id),
            },
        );
        row.data = Some(record);
        row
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

/// The error of a page or a row of the family of the keys ([`KEYS`]), which is no family of
/// answers: [`FoldedRead::found`] and [`FoldedRead::group`] read the keys.
pub fn no_family_of_keys(family: &str) -> Result<(), StoreError> {
    if family == KEYS {
        Err(StoreError::new(
            "the keys that find a group are no family of answers: `found` and `group` read them",
        ))
    } else {
        Ok(())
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
    /// ([`Place`]). The family of the keys ([`KEYS`]) is no family of answers, and a page of it is
    /// an error.
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError>;

    /// The row of a key in a family under a mark, which one group holds at most. The family of the
    /// keys ([`KEYS`]), whose key may stand once for each group that it finds, is no family of
    /// answers, and a row of it is an error: [`FoldedRead::found`] gives each group of a key.
    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError>;

    /// Where each group that a key finds is folded, under each mark that holds it, in the order of
    /// the mark and the run.
    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError>;

    /// The group that a run names, as its keys hold it under any mark, where it is folded. A key
    /// whose text names nothing is an error.
    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError>;

    /// The group that a run names, as its keys hold it under one mark, where it is folded under
    /// that mark: a group that two marks hold may hold other keys under each.
    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError>;

    /// Every folded group, under each mark, in the order of the mark and the run.
    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError>;

    /// The run of each group folded under one mark, in the order of the run. The default reads the
    /// groups of every mark ([`FoldedRead::folded`]); the store on SQLite reads those of the mark
    /// alone, so a list does not grow with the marks of earlier builds.
    fn folded_under(&self, mark: &Mark) -> Result<Vec<RunId>, StoreError> {
        let mut groups: Vec<RunId> = (self.folded()?.into_iter())
            .filter(|at| at.mark == *mark)
            .map(|at| at.group)
            .collect();
        groups.sort_unstable();
        Ok(groups)
    }

    /// Each key that finds a folded group under any mark, once, in the order of its text, given to
    /// `each` as it is read: what a screen of the keys in memory is built from, in one read of the
    /// keys rather than one read for each group. A key whose text names nothing is an error. The
    /// default reads every folded group ([`FoldedRead::folded`]) and the keys of each under its
    /// mark ([`FoldedRead::group_under`]), and keeps their texts until it has read them all; the
    /// store on SQLite reads its table of the keys once, in the order of its key, and keeps none.
    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        let mut keys = BTreeMap::new();
        for at in self.folded()? {
            if let Some(group) = self.group_under(&at.mark, at.group)? {
                keys.extend(group.keys().into_iter().map(|key| (key.text(), key)));
            }
        }
        keys.into_values().for_each(each);
        Ok(())
    }
}

/// The writes of the folded rows. Each call is one unit: all of it is kept, or none.
pub trait FoldedWrite: FoldedRead {
    /// Writes each group under its mark with its rows and the row of each of its keys, in place
    /// of what the group held under that mark, in turn. An answer that another group holds under
    /// the mark, or that the group gives twice, is an error, and nothing is written.
    fn fold(&mut self, folded: &[Folded]) -> Result<(), StoreError>;

    /// Removes the rows of groups under every mark: they stand in memory again.
    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError>;

    /// Removes the rows of groups under one mark, and leaves those of every other mark: a rebuild
    /// under a new mark removes the rows that it finds stale under its own mark, while answers may
    /// still read the old one.
    fn unfold_under(&mut self, mark: &Mark, groups: &[RunId]) -> Result<(), StoreError>;

    /// Removes every group and row of a mark, once the rows of the mark that replaces it are
    /// whole. One call removes every row in one statement, whose journal grows with the mark: a
    /// caller on the daemon's writer removes a large mark in bounded units
    /// ([`FoldedWrite::unfold_under`]), each a job of its own.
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
    /// The group that a run names, as its keys hold it under the marks that `under` takes.
    fn keys_of(
        &self,
        run: RunId,
        under: impl Fn(&Mark) -> bool,
    ) -> Result<Option<Group>, StoreError> {
        let mut group: Option<Group> = None;
        for (mark, family, key, held) in self.rows.keys() {
            if family == KEYS
                && *held == run
                && under(mark)
                && self.groups.contains_key(&(*mark, run))
            {
                let key = Key::parse(key).ok_or_else(|| {
                    StoreError::new(format!("a folded key `{key}` names nothing"))
                })?;
                group.get_or_insert_with(|| Group::of(run)).add(key);
            }
        }
        Ok(group)
    }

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
        no_family_of_keys(family)?;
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
        no_family_of_keys(family)?;
        Ok(self
            .rows
            .iter()
            .filter(|((of, held, text, _), _)| of == mark && held == family && text == key)
            .map(|(_, row)| row.clone())
            .next_back())
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        // Every row belongs to a folded group, so no row stands before the least of their runs,
        // and the rows of a key under a mark are read as a range, as an index of SQLite reads them.
        let Some(least) = self.groups.keys().map(|(_, run)| *run).min() else {
            return Ok(Vec::new());
        };
        let marks: BTreeSet<Mark> = self.groups.keys().map(|(mark, _)| *mark).collect();
        let text = key.text();
        let mut found = Vec::new();
        for mark in marks {
            let from = (mark, KEYS.to_owned(), text.clone(), least);
            for (of, family, held, group) in self.rows.range(from..).map(|(held, _)| held) {
                if *of != mark || family != KEYS || *held != text {
                    break;
                }
                found.extend(self.groups.get(&(mark, *group)).copied());
            }
        }
        Ok(found)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.keys_of(run, |_| true)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.keys_of(run, |of| of == mark)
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

    fn unfold_under(&mut self, mark: &Mark, groups: &[RunId]) -> Result<(), StoreError> {
        for group in groups {
            self.clear(*mark, *group);
        }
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

#[cfg(test)]
pub(crate) mod play;

#[cfg(test)]
pub(crate) mod durable;
