//! The fold in the hub: a group of runs that ended past the hold leaves the projections, and its
//! answers stand as rows of the store (`hive_store::log::fold`), as the view code of the server
//! makes them (`hive_api::server::rows::of_group`).
//!
//! - **The start** takes the log through `Followers::rebuild_folded` while the hub still writes its
//!   store itself, so that the start holds what stood at each point of the log and never every
//!   group, and keeps the rows of its mark that still hold.
//! - **The fold** runs on the tick of the ends, and where the hub writes its store itself after a
//!   kept job once its clock moved an hour since the last fold ([`Folding::due`]), a step at a
//!   time. A round of steps starts with the search for the groups that ended, once, by a job of the
//!   writer over its own tree and off the lock of the hub ([`Hub::find_ended`]). Each step has the
//!   turn at the projections once (`Followers::fold_given`). It takes whole rests with the parts of
//!   their group from the front of the search, reads again from each group alone whether it still
//!   ended (`Tree::ended_of`), and folds them until [`STEP`] groups or [`STEP_MS`] of work, their
//!   rows made from one reading of memory for the step ([`Making`]), which the uses of each agent
//!   read too. That reading takes the runs and the sessions of the step's groups alone, so that a
//!   step costs what its groups hold and not what memory holds: read over the whole of memory it was
//!   some 95 percent of a step at the soak's scale, and a step past [`STEP_MS`] folded one group.
//! - **What a step holds the hub for** ([`step_apart`]). The budget of a step is asked between two
//!   groups, and the work on one group grows with its longest session: its rows read each of its
//!   events, and the projections free each. So a step holds the hub to take what it reads of it
//!   ([`Stepping`]) and to hand the rows to the writer ([`Hub::end_step`]), neither of which grows
//!   with a session, and makes the rows and lets the group go in between with the hub free and the
//!   turn at the projections in its hand (`turn.rs`). What holds between the parts:
//!   - No call that needs the projections and no job of the writer that brings a group back comes
//!     between: each waits for the turn, and finds the group whole in memory before the step or
//!     whole in the rows that wait after it. So a read never sees half a group, and no rebuild
//!     changes the table or the mark under a step.
//!   - A hook that is handed to the writer meanwhile, of the group itself or of another, is as
//!     though it came before the step: its job stands before that of the rows in the queue. The
//!     projections take what it wrote after the step, whose net then brings the group back, and
//!     the rows of a group brought back are not written ([`Joined::waits`]).
//!     The answer of a hook of the group that was handed while the step worked, or right before it,
//!     reads the events of the whole group for that, for 2.0 to 4.1 s at 40,009 events on Linux under
//!     load, with the turn and the hub free (`follow.rs`). A hook that comes after the step brings
//!     the group back in its own job.
//!   - A stop of the daemon that comes between loses nothing: the rows are a projection of the log.
//!     The writer that ended refuses them, and the next start folds the groups again.
//!
//!   A read of the API and the answer of a hook wait for the turn as long as the step has it, as
//!   they do beside a bring-back.
//! - **The job of a step.** The tick waits for the job of a step outside the lock of the hub before
//!   it takes the next, so that the answers of the hooks go between two steps. A step asks the jobs
//!   of the scheduler what they say of each group before the group leaves the projections
//!   (`Scheduler::folding`), and says each line once, once its group folded. The hub hands the rows
//!   of a step to the writer of the store as one job, so that the rows have one writer. The job
//!   asks only that its rows be written, as the job of a hook does, and no sync of the journal: the
//!   rows are a projection of the log, which a start makes again where a loss of power took them
//!   (`Followers::rebuild_folded`), and a job that asked for a sync made the writer sync the disk
//!   for the whole group of hooks that it committed with. The job keeps to a budget of time on the
//!   clock of the hub ([`WRITE_MS`]): it writes the rows of one rest with the parts of its group
//!   always, and of another while it stays within the budget, so that a hook queued behind it waits
//!   no longer than that and its commit; the rows that it leaves are handed first by the next step,
//!   which takes no group from memory while they wait. No job parts a unit: the rows of a rest
//!   and of its parts are in the store whole or not at all, written in one job, and a job takes
//!   back the rows of a unit that it wrote before rows of it that the store refuses, so that a
//!   start never finds the parts of a group in the store without their rest. Until the
//!   writer keeps them they wait in memory, and every read and the net of the catch up read them
//!   with the rows of the store as one ([`Joined`]), so that no answer misses a group between the
//!   fold and the commit. A write that is not kept, or that the store refuses, waits in its unit
//!   and is handed again at the next fold, before the groups of a new step, and a group that a
//!   job before it brought back is not written.
//! - **The tick** of the ends folds every group that its search found, and comes again a minute
//!   ([`CLOSE_EVERY`]) after it ends where it folded none, and [`AGAIN_MS`] after it ends where it
//!   folded one or more ([`Hub::ticked`]). So what stands unfolded past the hold between two ticks
//!   is what the hooks ended in a tick and that short wait, and not in a minute, however fast they
//!   come: the soak at its scale of the night posted about 100 s of hooks between two ticks that
//!   waited a minute, and memory peaked with the fastest posting of the week. The run of ticks
//!   that come back to back is not bounded by a count, which would bring back the wait of a minute
//!   and its backlog under a steady posting. Each tick holds the hub as a tick of a minute does,
//!   a part or a step at a time, and lets it go between two, so that a hook waits behind one
//!   hold of the hub and one job of the writer at most, however many ticks come back to back. Two
//!   parts of the tick count the ticks themselves: the watch of the harnesses ends a session at
//!   the second tick in a row that finds its harness gone, and the record of the takes lets a
//!   generation go after a hold and a settle of ticks (`taken.rs`), each of them ticks of a
//!   minute at the soonest. A tick runs those two only where it counts ([`Hub::tick`]): the first,
//!   and then the first tick that the waits since the last that counted add to a minute for, so
//!   that a run of ticks back to back counts about once a minute, as the ticks did before. The
//!   waits are those of the timer of the daemon, which no step of the clock of the hub moves, so
//!   two ticks that count are a minute of waits apart whatever the clock does: a step of the clock
//!   forward would otherwise make two looks of the watch a few seconds apart, and a hook of a
//!   harness that resumed would take back the end `lost` that the second wrote. The time of the
//!   ticks themselves is not counted, so a run of long ticks counts later than once a minute, never
//!   sooner.
//! - **Parts** fold only in the fold in which the rest of their group folds ([`Wholes`]), whose
//!   rows are made before its parts leave memory, since cost and time keep nothing of what a folded
//!   part leaves to a run and an agent that stand. The start, which does not know the groups of
//!   the fold, leaves a part and a rest with a part to the first tick. A group that comes back
//!   brings its parts back with it ([`with_parts`]).
//! - **The writer's tree, what stands open, inbox and ledger of shadow mode** forget each group that the job wrote,
//!   where it still ended before the hold as the writer sees it. Every job that writes events goes through one door back
//!   ([`Back::door`]): the job of a hook, of telemetry and of an import alike. Where its events
//!   name a run, an agent, a session or a harness id that the writer's tree does not hold, which
//!   the projections hold or the rows find folded, it reads the events of the group before it takes
//!   the lock of the projections (`fold/before.rs`), brings the group back into the projections
//!   (`Followers::back`), removes its rows in the same job, takes the tree, what stands open, the inbox and the ledger
//!   again from the projections and observes the input again, so that the ingest files it as it
//!   would have before the fold and writes no second start. The job of a hook leaves the writer to others
//!   while those events are read, and the later hooks of its run wait behind it (`fold/line.rs`). The hub keeps a screen of the hashes
//!   of the keys of the folded groups ([`Hashes`]), read at the start in one pass
//!   ([`Joined::know`]), changed by the count of each job of the writer that folds or brings back
//!   once the store keeps it ([`Counted`], [`Counts`]), and read again after each rebuild that
//!   folds while the hub writes its store itself ([`Hub::name_again`]), so the door and the net
//!   of the catch up read the store only for a key whose hash a key of the rows holds, and a hook
//!   of a session that never folded reads none.
//! - **What comes back.** The catch up goes through `Followers::catch_up_folded`: the rows of each
//!   group that its net brings back, or that a rebuild of the parted projections brings back from
//!   the whole log, are removed by jobs of the writer, at most [`UNFOLD`] groups a job, and the
//!   rows that wait for the writer go at once. The job of a step may have written those rows by
//!   then, and had the writer's tree forget the group, while its commit waits for the jobs behind
//!   it. Nobody finds the group in the rows then, so the door of a job behind it takes the writer's
//!   tree again from the projections, which hold the group ([`Held::gone`]). So does the door after
//!   the first of these jobs failed, which was to take that tree.
//! - **The mark** is that of the version of the build, the price table, the zone, the version of
//!   each projection and the kinds of the build. A rebuild apart, by a new price table or where a
//!   fold of the log failed, takes the whole log without folding, and the next fold writes the
//!   groups that ended under the mark of its table. The rows that wait for the writer go as it is
//!   swapped in, since it holds their groups whole, and a job of a step that wrote rows meanwhile
//!   leaves their groups in the writer's tree. The hub marks the rebuild for the writer's view,
//!   which takes the rebuilt projections again before its next job (`Seed`), so that the
//!   search of the next round finds every group that ended; so does the writer's view wherever it
//!   would read the whole log itself, with no position after a read that failed, or as the catch
//!   up rebuilds it after a commit rolled back.

use core::cmp::Ordering;
use core::num::NonZeroUsize;
use core::ops::ControlFlow;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use hive_api::server::read::World;
use hive_api::server::rows::{EMPTY_SESSIONS, FORMAT, Making, Named, SESSIONS, of_group};
use hive_core::clock::Clock;
use hive_core::event::Event;
use hive_core::id::{AgentId, NodeId, RunId, SessionId};
use hive_core::name::HarnessName;
use hive_core::spine::Project;
use hive_core::time::{Duration, Timestamp};
use hive_orch::timers::book::Book;
use hive_store::contract::{Reader, Store, StoreError};
use hive_store::log::fold::{
    EVERY_MS, Folded, FoldedAt, FoldedRead, FoldedWrite, Folding, Group, Key, Mark, MemoryFolds,
    Narrow, Order, Parted as _, Row,
};
use hive_store::log::follow::{Folds, Followers};
use hive_store::projections::cost::Cost;
use hive_store::projections::tree::Tree;
use hive_store::sqlite::SqliteStore;
use sha2::{Digest as _, Sha256};

use self::before::Before;
use self::line::{Asks, Cell, Gives, Line, Look, Reads};
pub(super) use self::ready::{Call, RowsOfCall};
pub use self::ready::{Ready, Wanted, lend};
use super::order::Locked;
use super::turn::{Apart, with_the_turn_kept};
use super::{
    Beside, Given, Hub, Parts, Seed, Took, Viewed, Viewing, Waiting, Writes, lock, projected,
};
use crate::daemon::listen::CLOSE_EVERY;
use crate::daemon::memory::GivesBack;
use crate::daemon::placing::kept::Moved;
use crate::daemon::quiet::Spent;
use crate::daemon::router::Routing;
use crate::daemon::taken::HOLD_MS;
use crate::scheduler::Scheduler;

mod before;
pub(super) mod line;
mod ready;

/// The most groups whose rows one job of the writer removes, so that a rebuild that brings back
/// many holds the writer for a bounded time at each.
pub(super) const UNFOLD: usize = 256;

/// The most groups that one step of the fold folds, a rest taken whole with the parts of its group:
/// a fold is a step at a time, each one turn at the projections, and the answers of the hooks go
/// between two steps ([`Hub::fold_ended`]).
pub(super) const STEP: usize = 32;

/// The most work of one step of the fold, in milliseconds on the clock of the hub: a step takes no
/// further rest once the rows that it made took this long, the budget of a hook.
pub(super) const STEP_MS: i64 = 50;

/// The budget of time of the writer's job of a step of the fold, in milliseconds on the clock of
/// the hub ([`Spent`]): the job writes the rows of one unit always, a rest with the parts of its
/// group, and of another while the time since the job began, with the longest unit so far, stays
/// within it. The units that it leaves wait in memory, read with the rows of the store
/// ([`Joined`]), and the next step hands them before it takes another group from memory, so that
/// a hook queued behind the job waits for it no longer than the budget and one unit, beside the
/// commit of the job. Measured at scale 81 in a build for release, the rows of a step of 32 groups
/// took 12 ms at the median and 21.5 ms at the 99th percentile on the first day of the week, and
/// more as the folded rows grow.
pub(super) const WRITE_MS: u64 = 20;

/// The wait of the tick of the ends after a tick that folded a group that ended past the hold, in
/// milliseconds: the tick comes again after it, and not after a minute, so that the groups that
/// stand unfolded past the hold between two ticks are those that the hooks ended in a tick and
/// this wait ([`Hub::ticked`]). It is short beside a minute, and long beside a tick that folds a
/// few seconds of hooks, a search of the writer's tree and a few steps, so that the ticks of a
/// steady posting fold what it brings in a few batches a minute and not in one.
pub const AGAIN_MS: u64 = 2_000;

/// Where the tick of the ends stands ([`Hub::tick`], [`Hub::ticked`]).
#[derive(Default)]
pub(super) struct Ticks {
    /// The groups that folded since the tick began.
    pub(super) folded: usize,
    /// The waits that the ticks asked for since the last tick that counted, in milliseconds.
    waited: u64,
    /// Whether a tick counted yet: the first counts.
    counted: bool,
    /// Whether the tick that stands counts, and `None` between two ticks.
    counts: Option<bool>,
    /// Whether memory was let go since the daemon last gave it back ([`Hub::lets_go`]): a group folded
    /// or a rebuild ended. What the start lets go is given back once the daemon serves.
    pub(super) let_go: bool,
}

/// A minute, the wait of the tick of the ends after a tick that folded no group, in milliseconds.
fn minute_ms() -> u64 {
    u64::try_from(CLOSE_EVERY.as_millis()).unwrap_or(u64::MAX)
}

/// The rows of the writer of a store that keeps them.
pub(super) type RowsOf<S> = fn(&mut S) -> &mut dyn FoldedWrite;

/// The writer of a store that keeps the rows, as its rows.
pub(super) fn rows_of<S: FoldedWrite>(store: &mut S) -> &mut dyn FoldedWrite {
    store
}

/// The fold of a hub whose store keeps the answer rows (`Hub::folding`).
pub(super) struct Fold<S> {
    /// The mark of the rows that the hub writes and reads.
    pub(super) mark: Mark,
    /// The hold of a day and the step of a batch, on the clock of the hub.
    pub(super) folding: Folding,
    /// The rows of the writer of the store.
    pub(super) rows_of: RowsOf<S>,
    /// The rows of the store with those that wait for the writer.
    pub(super) joined: Arc<Joined>,
    /// The rows of the store on a connection of their own, from which what an answer reads is read
    /// before its call takes the hub (`fold/ready.rs`). `None` where each call reads the store
    /// itself.
    before: Option<Arc<dyn FoldedRead + Send + Sync>>,
    /// Whether the last step left groups that ended past the hold to the next step.
    pub(super) more: bool,
    /// The groups whose rows failed in a step of this round of steps, which its later steps leave
    /// to the next round.
    failed: BTreeSet<RunId>,
    /// The search for the groups that ended, once a round of steps ([`Hub::find_ended`]).
    search: Arc<Mutex<Search>>,
    /// The projections of the hub, which the writer's view takes again where it would otherwise
    /// be built from the whole log, and once the hub rebuilt them.
    pub(super) seed: Seed,
    /// The log as it was last committed, on a connection of its own, from which the jobs read the
    /// events of the groups that they bring back (`fold/before.rs`).
    pub(super) log: Arc<dyn Reader + Send + Sync>,
    /// The hooks that wait for the events of a session that comes back (`fold/line.rs`).
    line: Arc<Line<S>>,
    /// Where the tick of the ends stands.
    pub(super) ticks: Ticks,
    /// What a test does at each place of a step at which something may come ([`Between`]).
    #[cfg(test)]
    pub(super) between: Option<Between>,
}

/// What a test does at the places of a step of the fold off the lock of the hub ([`Place`]).
#[cfg(test)]
pub(super) type Between = Arc<dyn Fn(Place) + Send + Sync>;

/// A place of a step of the fold between its two holds of the hub ([`Stepping::run`]), or of a catch
/// up between its own.
#[cfg(test)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Place {
    /// The hub is free, and the step has not taken the projections.
    Begun,
    /// The rows of the groups are made, and the projections still hold them.
    Made,
    /// The groups left the projections, and the writer has no job of their rows.
    Gone,
    /// Of no step: a rebuild took the place of the projections, and the writer's view is not told yet
    /// ([`Hub::rebuilt`]).
    Rebuilt,
    /// Of a catch up after a kept job (`follow.rs`): the projections take the log next.
    Follows,
    /// Of such a catch up: the projections took the log.
    Followed,
    /// Of a session that comes back (`fold/line.rs`): its events are read, and its hooks go next.
    Read,
}

/// Where the search of a round of steps of the fold stands: the groups that
/// ended are found once a round, by a job of the writer over its own tree and off the lock of the
/// hub, and each step reads again whether the groups that it takes still ended
/// (`Tree::ended_of`), at the cost of those groups and not of memory.
#[derive(Default)]
enum Search {
    /// No round of steps stands.
    #[default]
    Idle,
    /// The job of the search is handed and has not given its groups yet.
    Asked,
    /// The runs that name the groups found ended, but for their parts, which come with them: those
    /// that the steps of this round have not taken yet, in their order.
    Found(VecDeque<RunId>),
}

impl<S> Fold<S> {
    /// The fold of a hub over `followers`, writing the rows of its store through `rows_of` and
    /// reading them through `store`, with the projections that its writer's view takes again.
    pub(super) fn new(
        followers: &Followers,
        zone: &str,
        (rows_of, store): (RowsOf<S>, Box<dyn FoldedRead + Send + Sync>),
        seed: Seed,
        log: Arc<dyn Reader + Send + Sync>,
    ) -> Self {
        let millis = |ms: i64| {
            Duration::from_millis(u64::try_from(ms).unwrap_or(u64::MAX))
                .unwrap_or_else(|_| unreachable!("an hour and a day are durations"))
        };
        let every = i64::try_from(EVERY_MS).unwrap_or(i64::MAX);
        Self {
            mark: mark_of(followers, zone),
            folding: Folding::new(millis(HOLD_MS), millis(every)),
            rows_of,
            joined: Arc::new(Joined {
                store,
                held: Mutex::default(),
                known: Mutex::default(),
                read: Arc::default(),
            }),
            before: None,
            more: false,
            failed: BTreeSet::new(),
            search: Arc::default(),
            seed,
            log,
            line: Arc::default(),
            ticks: Ticks::default(),
            #[cfg(test)]
            between: None,
        }
    }
}

/// The mark of the rows that projections write: the version of the build and the time that it
/// was built at, where the build states one, with the format of the rows (`rows::FORMAT`), the
/// price table of cost, the zone, the version of each projection, and the SHA-256 of the schema of
/// the events, which names each kind and its version.
pub(super) fn mark_of(followers: &Followers, zone: &str) -> Mark {
    let build = format!(
        "{} {} rows {FORMAT}",
        env!("CARGO_PKG_VERSION"),
        option_env!("HIVE_BUILT_AT").unwrap_or_default()
    );
    mark_built(followers, zone, &build)
}

/// [`mark_of`] for the build that `build` names, as a test names a build of an earlier format of
/// the rows.
pub(super) fn mark_built(followers: &Followers, zone: &str, build: &str) -> Mark {
    static KINDS: OnceLock<[u8; 32]> = OnceLock::new();
    let kinds = KINDS.get_or_init(|| {
        Sha256::digest(hive_core::schema::event().as_value().to_string().as_bytes()).into()
    });
    let prices = followers
        .get::<Cost>()
        .and_then(|cost| serde_json::to_string(cost.prices()).ok())
        .unwrap_or_default();
    Mark::of(build, &prices, zone, &followers.versions(), kinds)
}

/// The rows of the store as its readers see them, with the rows that the hub handed to the writer
/// and that it has not kept yet, read as one: a row that waits stands in place of a row of the
/// store under its key.
pub(super) struct Joined {
    store: Box<dyn FoldedRead + Send + Sync>,
    held: Mutex<Held>,
    /// The screen of the keys that the rows of the store hold, but those of events, under any
    /// mark ([`Hashes`]): read whole at the start ([`Joined::know`]), and from then on changed by
    /// what each job of the writer that writes or removes rows changed of them, once the job is
    /// kept ([`Counted`]). A key that it does not hold finds no row of the store, so the door and
    /// the net of the catch up read no store for an event of a session, an agent or a run that
    /// never folded. The rows that wait for the writer are read whatever it holds. `None` until the
    /// start read the keys, and where it could not, and every key reads the store.
    known: Mutex<Option<Hashes>>,
    /// The bytes of the rows that were read for the requests that no call has answered yet, of all of
    /// them together (`fold/ready.rs`).
    read: Arc<AtomicUsize>,
}

/// The hashes of the keys that the rows of the store hold, 8 bytes each: the first 8 bytes of the
/// SHA-256 of the text of each key, once for each key, in a sorted array, with the keys added and
/// those removed since the array was last made beside it, which join it once they are a sixteenth
/// of it. Two keys of one hash stand twice, so a hash stands while a key of it does: the screen is
/// exact, a key that the store holds always passes it, and a removal never hides another key. A
/// key that it holds and the store does not, as a key of another text with the same hash, one pair
/// in about 10^19, costs a read of the store. What a folded group leaves in memory is 8 bytes for
/// each of its keys.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Hashes {
    /// The hash of each key, sorted, once for each key.
    sorted: Vec<u64>,
    /// The keys added since `sorted` was made, by their hash, with how many.
    added: BTreeMap<u64, u32>,
    /// The keys removed since `sorted` was made, by their hash, with how many: each of them a key
    /// of `sorted`.
    removed: BTreeMap<u64, u32>,
}

/// The fewest keys added and removed that join the sorted array, however small it is.
const ADDED_AT_MOST: usize = 4_096;

impl Hashes {
    /// The hash of a key.
    pub(super) fn of(key: &Key) -> u64 {
        let digest = Sha256::digest(key.text().as_bytes());
        let mut first = [0; 8];
        first.copy_from_slice(&digest[..8]);
        u64::from_le_bytes(first)
    }

    /// The hashes of keys, each key once, as the store gives them, each once.
    fn from_hashes(hashes: Vec<u64>) -> Self {
        let mut sorted = hashes;
        sorted.sort_unstable();
        sorted.shrink_to_fit();
        Self {
            sorted,
            added: BTreeMap::new(),
            removed: BTreeMap::new(),
        }
    }

    /// How many keys of a hash the sorted array holds.
    fn in_sorted(&self, hash: u64) -> u32 {
        let from = self.sorted.partition_point(|held| *held < hash);
        let to = self.sorted.partition_point(|held| *held <= hash);
        u32::try_from(to - from).unwrap_or(u32::MAX)
    }

    /// How many keys of a hash are held.
    fn count(&self, hash: u64) -> u32 {
        let removed = self.removed.get(&hash).copied().unwrap_or(0);
        (self.in_sorted(hash) - removed) + self.added.get(&hash).copied().unwrap_or(0)
    }

    /// Adds a key, by its hash, that no key of the store held before.
    fn add(&mut self, hash: u64) {
        match self.removed.get_mut(&hash) {
            Some(removed) if *removed > 1 => *removed -= 1,
            Some(_) => {
                self.removed.remove(&hash);
            }
            None => *self.added.entry(hash).or_insert(0) += 1,
        }
        self.join();
    }

    /// Lets go of a key, by its hash, that the store no longer holds: one key of that hash, and
    /// never another. A hash that no key holds stays as it is.
    fn remove(&mut self, hash: u64) {
        let held = self.count(hash);
        match self.added.get_mut(&hash) {
            Some(added) if *added > 1 => *added -= 1,
            Some(_) => {
                self.added.remove(&hash);
            }
            None if held > 0 => *self.removed.entry(hash).or_insert(0) += 1,
            None => {}
        }
        self.join();
    }

    /// Makes the sorted array again with the keys added and removed, in one pass, once they are a
    /// sixteenth of it, so that a key costs no move of the array.
    fn join(&mut self) {
        if self.added.len() + self.removed.len() <= ADDED_AT_MOST.max(self.sorted.len() / 16) {
            return;
        }
        let (added, mut removed) = (
            core::mem::take(&mut self.added),
            core::mem::take(&mut self.removed),
        );
        let mut sorted = Vec::with_capacity(self.sorted.len() + added.len());
        let mut added = added.into_iter().peekable();
        for hash in self.sorted.drain(..) {
            while let Some((before, n)) = added.next_if(|(added, _)| *added <= hash) {
                sorted.extend(core::iter::repeat_n(before, n as usize));
            }
            match removed.get_mut(&hash) {
                Some(n) if *n > 0 => *n -= 1,
                _ => sorted.push(hash),
            }
        }
        for (hash, n) in added {
            sorted.extend(core::iter::repeat_n(hash, n as usize));
        }
        sorted.shrink_to_fit();
        self.sorted = sorted;
    }

    /// Whether a key of a hash is held.
    fn holds(&self, hash: u64) -> bool {
        self.count(hash) > 0
    }

    /// The keys held.
    #[cfg(test)]
    fn len(&self) -> usize {
        let added: u32 = self.added.values().sum();
        let removed: u32 = self.removed.values().sum();
        self.sorted.len() + added as usize - removed as usize
    }

    /// The bytes that the hashes take: eight a key, and the room that the sorted array keeps.
    #[cfg(test)]
    pub(super) fn bytes(&self) -> usize {
        self.sorted.capacity() * 8 + (self.added.len() + self.removed.len()) * 12
    }
}

/// What the jobs of the writer changed of the keys that the store holds, by their hashes: the keys
/// that no row held before and one holds after, and those that a row held before and none holds
/// after.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(super) struct Keys {
    gained: Vec<u64>,
    lost: Vec<u64>,
}

/// The rows of the writer of the store, as a job writes and removes them, with what each write
/// changed of the keys that the store holds ([`Keys`]), read in the job, which sees its own writes:
/// the screen of the hub takes them once the job is kept, and not before ([`Joined::count`]), so
/// that a key stands in the screen at least as long as in the rows that a reader sees.
pub(super) struct Counted<'w> {
    rows: &'w mut dyn FoldedWrite,
    keys: &'w mut Keys,
}

/// The keys of a group that the screen holds: all but those of events.
fn screened(group: Option<Group>) -> BTreeSet<Key> {
    (group
        .map(|group| group.keys())
        .unwrap_or_default()
        .into_iter())
    .filter(|key| !matches!(key, Key::Event(_)))
    .collect()
}

impl<'w> Counted<'w> {
    /// The rows of the writer, whose changes of the keys go to `keys`.
    pub(super) fn of(rows: &'w mut dyn FoldedWrite, keys: &'w mut Keys) -> Self {
        Self { rows, keys }
    }

    /// Whether no group holds a key in the rows as the job sees them.
    fn none_holds(&self, key: &Key) -> Result<bool, StoreError> {
        Ok(self.rows.found(key)?.is_empty())
    }

    /// The keys of `was` that no group holds now, as lost: a key that a read fails on stays in
    /// the screen, which costs a read of the store and hides nothing.
    fn lose(&mut self, was: impl IntoIterator<Item = Key>) {
        for key in was {
            if self.none_holds(&key).unwrap_or(false) {
                self.keys.lost.push(Hashes::of(&key));
            }
        }
    }

    /// Writes a group under its mark ([`FoldedWrite::fold`]). Where a read before the write fails,
    /// nothing is written.
    pub(super) fn fold(&mut self, folded: &Folded) -> Result<(), StoreError> {
        let was = screened(self.rows.group(folded.group.run)?);
        let will = screened(Some(folded.group.clone()));
        let mut gained = Vec::new();
        for key in will.difference(&was) {
            if self.none_holds(key)? {
                gained.push(Hashes::of(key));
            }
        }
        self.rows.fold(core::slice::from_ref(folded))?;
        self.keys.gained.extend(gained);
        self.lose(was.difference(&will).cloned().collect::<Vec<_>>());
        Ok(())
    }

    /// Removes the rows of groups under every mark ([`FoldedWrite::unfold`]).
    pub(super) fn unfold(&mut self, runs: &[RunId]) -> Result<(), StoreError> {
        self.removing(runs, |rows| rows.unfold(runs))
    }

    /// Removes the rows of groups under `mark` alone ([`FoldedWrite::unfold_under`]).
    fn unfold_under(&mut self, mark: &Mark, runs: &[RunId]) -> Result<(), StoreError> {
        self.removing(runs, |rows| rows.unfold_under(mark, runs))
    }

    /// The keys of `runs` before `remove`, and those of them that no group holds after it.
    fn removing(
        &mut self,
        runs: &[RunId],
        remove: impl FnOnce(&mut dyn FoldedWrite) -> Result<(), StoreError>,
    ) -> Result<(), StoreError> {
        let mut was = BTreeSet::new();
        for run in runs {
            was.extend(screened(self.rows.group(*run)?));
        }
        remove(&mut *self.rows)?;
        self.lose(was);
        Ok(())
    }
}

/// What a job of the writer changed of the keys of the store, for its settle: the screen of the
/// hub takes them where the job is kept ([`Joined::count`]).
#[derive(Clone)]
pub(super) struct Counts {
    joined: Arc<Joined>,
    keys: Arc<Mutex<Keys>>,
}

impl Counts {
    /// The changes of the job, empty, for the screen of `joined`.
    pub(super) fn of(joined: &Arc<Joined>) -> Self {
        Self {
            joined: Arc::clone(joined),
            keys: Arc::default(),
        }
    }

    /// Where the job keeps what it changed.
    pub(super) fn keys(&self) -> Locked<'_, Keys> {
        lock(&self.keys)
    }

    /// The settle of the job: where it is kept, the screen takes what it changed.
    pub(super) fn settle(&self, kept: bool) {
        let keys = core::mem::take(&mut *lock(&self.keys));
        if kept {
            self.joined.count(&keys);
        }
    }
}

/// The rows of the groups that one job of the writer of a step writes as one: a rest with the parts
/// of its group that its step took with it, the parts first, which the budget of the job never
/// parts ([`WRITE_MS`]), so that the writer's view forgets a rest and its parts in one job. It
/// waits whole where its write was not kept or the store refused rows of it.
type Unit = Vec<Folded>;

/// The rows that wait for the writer, those of them to hand again at the next fold, and those that
/// the budget of a job left to the next step.
#[derive(Default)]
struct Held {
    rows: MemoryFolds,
    /// How often a fold added rows here or the writer took some of them to the store: rows read of
    /// the store before a change are not used after it (`fold/ready.rs`).
    changes: u64,
    /// The writes that the store refused or did not keep, in their units: what is left of a unit
    /// waits whole.
    again: Vec<Unit>,
    /// The units that the budget of a job left, in their order ([`WRITE_MS`]).
    left: Vec<Unit>,
    /// Whether a group came back, or a rebuild that holds every group took the place of the
    /// projections, since the writer's tree was last taken from them. Until then they alone may know
    /// the group ([`Back::bring`]): the rows that waited go at once, while the job that wrote them may
    /// not be committed, and those of the store may go by a job behind one that was to take the tree
    /// and failed.
    gone: bool,
}

impl Joined {
    /// The rows that wait, under their lock, under which that of the screen alone is taken
    /// ([`Joined::known`]).
    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How often the rows that wait changed ([`Held`]).
    fn changes(&self) -> u64 {
        self.held().changes
    }

    /// The writes that were not kept, in their units, to hand again.
    fn again(&self) -> Vec<Unit> {
        core::mem::take(&mut self.held().again)
    }

    /// The units that the budget of a job left, to hand first at the next step.
    fn left(&self) -> Vec<Unit> {
        core::mem::take(&mut self.held().left)
    }

    /// Whether the budget of a job left units that wait for the next step.
    fn leaves(&self) -> bool {
        !self.held().left.is_empty()
    }

    /// Takes what the writer did with `handed`: the groups `written` are in the store, those
    /// `left` by the budget of the job wait for the next step in their units, and the others wait
    /// to be handed again at the next fold, the groups of a unit that wait together, but for those
    /// brought back meanwhile.
    fn settled(
        &self,
        mark: &Mark,
        (written, left): (&BTreeSet<RunId>, &BTreeSet<RunId>),
        handed: &[(Unit, bool)],
    ) {
        let mut held = self.held();
        held.changes += 1;
        let written_runs: Vec<RunId> = written.iter().copied().collect();
        let _ = held.rows.unfold_under(mark, &written_runs);
        for (unit, _) in handed {
            let waiting: Unit = (unit.iter())
                .filter(|folded| {
                    let run = folded.group.run;
                    let waits = matches!(held.rows.group_under(mark, run), Ok(Some(_)));
                    !written.contains(&run) && waits
                })
                .cloned()
                .collect();
            if waiting.is_empty() {
                continue;
            }
            if (waiting.iter()).any(|folded| left.contains(&folded.group.run)) {
                held.left.push(waiting);
            } else {
                held.again.push(waiting);
            }
        }
    }

    /// Whether the rows of the group of `run` still wait for the writer under `mark`: a group that
    /// a bring-back took back waits no more, nor does one that a rebuild holds.
    fn waits(&self, mark: &Mark, run: RunId) -> bool {
        matches!(self.held().rows.group_under(mark, run), Ok(Some(_)))
    }

    /// Lets go of the rows that wait of groups that stand in memory again: the reads and the net
    /// take those groups from memory, and a write of them that a job still holds is not made
    /// ([`Joined::waits`]).
    pub(super) fn let_go(&self, runs: &[RunId]) {
        let mut held = self.held();
        held.gone |= !runs.is_empty();
        let _ = held.rows.unfold(runs);
        held.again.retain_mut(|unit| {
            unit.retain(|folded| !runs.contains(&folded.group.run));
            !unit.is_empty()
        });
        held.left.retain_mut(|unit| {
            unit.retain(|folded| !runs.contains(&folded.group.run));
            !unit.is_empty()
        });
    }

    /// Lets go of every row that waits, where a rebuild whose projections hold their groups whole is
    /// swapped in, under the lock of the projections that go: a write of them that a job still holds
    /// is not made, and a job that made one leaves the group in the writer's tree ([`Joined::waits`]).
    /// The word stands from here on ([`Held::gone`]): a job behind that of the rows may have caught up
    /// before the writer's view is told to take the rebuild ([`Seed::again`]), and finds a group that this
    /// view forgot neither there nor among the rows.
    pub(super) fn let_all_go(&self) {
        let mut held = self.held();
        held.gone = true;
        held.rows = MemoryFolds::default();
        held.again.clear();
        held.left.clear();
    }

    /// Whether a group may stand in the projections alone ([`Held::gone`]). The rows are asked for a
    /// key before this: they go with this word, under one lock.
    fn is_gone(&self) -> bool {
        self.held().gone
    }

    /// The writer's tree is taken from the projections again, under their lock, so it holds every group
    /// that came back, and the word goes.
    fn taken_again(&self) {
        self.held().gone = false;
    }

    /// The hashes of the keys of the rows of the store, under their lock, under which no other lock
    /// is taken.
    fn known(&self) -> MutexGuard<'_, Option<Hashes>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes what a kept job of the writer changed of the keys of the store ([`Counted`]): the keys
    /// that it made stand first, then those that it let go.
    fn count(&self, keys: &Keys) {
        if let Some(known) = self.known().as_mut() {
            for hash in &keys.gained {
                known.add(*hash);
            }
            for hash in &keys.lost {
                known.remove(*hash);
            }
        }
    }

    /// Reads the keys of the rows of the store, but those of events, under every mark, each once,
    /// in one read of the store's table of the keys (`FoldedRead::keys`): at the start, after the
    /// rebuild that folds as it goes wrote its rows, and again after each fold of the log that
    /// writes rows while the hub writes its store itself, before the hub serves. From then on a key
    /// that no folded group holds reads no store.
    ///
    /// # Errors
    ///
    /// Where the store fails, and every key reads the store, as before.
    pub(super) fn know(&self) -> Result<(), StoreError> {
        let mut hashes = Vec::new();
        self.store.keys(&mut |key| {
            if !matches!(key, Key::Event(_)) {
                hashes.push(Hashes::of(&key));
            }
        })?;
        *self.known() = Some(Hashes::from_hashes(hashes));
        Ok(())
    }

    /// Whether a row of the store may hold `key`: a key of an event always may, as may every key
    /// until the start read the keys.
    fn may_hold(&self, key: &Key) -> bool {
        match (key, self.known().as_ref()) {
            (Key::Event(_), _) | (_, None) => true,
            (key, Some(known)) => known.holds(Hashes::of(key)),
        }
    }
}

/// The places of two rows in the order of a list.
fn ordered(order: Order, one: &Row, other: &Row) -> Ordering {
    if order.after(one.place, other.place) {
        Ordering::Greater
    } else if order.after(other.place, one.place) {
        Ordering::Less
    } else {
        Ordering::Equal
    }
}

/// Where groups are folded, each group of a mark once, the first given first, in the order of the
/// mark and the run.
fn each_once(mut found: Vec<FoldedAt>) -> Vec<FoldedAt> {
    let mut seen = BTreeSet::new();
    found.retain(|at| seen.insert((at.mark, at.group)));
    found.sort_by_key(|at| (at.mark, at.group));
    found
}

/// The reads of the rows that wait and of `store` as one, a row that waits in place of a row of the
/// store under its key: of the store of the hub ([`Joined`]), or of what was read of it before a call
/// (`fold/ready.rs`).
impl Held {
    fn page(
        &self,
        store: &dyn FoldedRead,
        (mark, family): (&Mark, &str),
        order: Order,
        after: Option<hive_store::log::fold::Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        let mut rows = self.rows.page(mark, family, order, after, narrow, limit)?;
        let more = limit.saturating_add(rows.len());
        for row in store.page(mark, family, order, after, narrow, more)? {
            if self.rows.row(mark, family, &row.key)?.is_none() {
                rows.push(row);
            }
        }
        rows.sort_by(|one, other| ordered(order, one, other));
        rows.truncate(limit.get());
        Ok(rows)
    }

    fn row(
        &self,
        store: &dyn FoldedRead,
        mark: &Mark,
        family: &str,
        key: &str,
    ) -> Result<Option<Row>, StoreError> {
        match self.rows.row(mark, family, key)? {
            Some(row) => Ok(Some(row)),
            None => store.row(mark, family, key),
        }
    }

    /// Where a key is folded, which the store is asked only where one of its rows `may` hold it. The
    /// screen is asked after the look at the rows that wait: the settle of a write counts the keys
    /// there before those rows go, so a key that neither look finds is folded nowhere.
    fn found(
        &self,
        store: &dyn FoldedRead,
        key: &Key,
        may: impl FnOnce() -> bool,
    ) -> Result<Vec<FoldedAt>, StoreError> {
        let mut found = self.rows.found(key)?;
        if may() {
            found.extend(store.found(key)?);
        }
        Ok(each_once(found))
    }

    fn group(&self, store: &dyn FoldedRead, run: RunId) -> Result<Option<Group>, StoreError> {
        match self.rows.group(run)? {
            Some(group) => Ok(Some(group)),
            None => store.group(run),
        }
    }

    fn group_under(
        &self,
        store: &dyn FoldedRead,
        mark: &Mark,
        run: RunId,
    ) -> Result<Option<Group>, StoreError> {
        match self.rows.group_under(mark, run)? {
            Some(group) => Ok(Some(group)),
            None => store.group_under(mark, run),
        }
    }

    fn folded(&self, store: &dyn FoldedRead) -> Result<Vec<FoldedAt>, StoreError> {
        let mut found = self.rows.folded()?;
        found.extend(store.folded()?);
        Ok(each_once(found))
    }
}

impl FoldedRead for Joined {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<hive_store::log::fold::Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        let store = self.store.as_ref();
        (self.held()).page(store, (mark, family), order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.held().row(self.store.as_ref(), mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        // The order of [`Held::found`], with the rows that wait let go before the store is read, so
        // that nobody who needs them waits for the disk.
        let mut found = self.held().rows.found(key)?;
        if self.may_hold(key) {
            found.extend(self.store.found(key)?);
        }
        Ok(each_once(found))
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.held().group(self.store.as_ref(), run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.held().group_under(self.store.as_ref(), mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.held().folded(self.store.as_ref())
    }

    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        let mut keys = BTreeMap::new();
        self.held().rows.keys(&mut |key| {
            keys.insert(key.text(), key);
        })?;
        self.store.keys(&mut |key| {
            keys.insert(key.text(), key);
        })?;
        keys.into_values().for_each(each);
        Ok(())
    }
}

/// The rows of a fold of the hub, as `Followers::fold` writes them: they wait in the rows that
/// [`Joined`] reads, which refuse what the store refuses of them, and are handed to the writer
/// after the fold.
struct Handed<'a> {
    joined: &'a Joined,
    folded: Vec<Folded>,
}

impl FoldedRead for Handed<'_> {
    fn page(
        &self,
        mark: &Mark,
        family: &str,
        order: Order,
        after: Option<hive_store::log::fold::Place>,
        narrow: &Narrow,
        limit: NonZeroUsize,
    ) -> Result<Vec<Row>, StoreError> {
        self.joined.page(mark, family, order, after, narrow, limit)
    }

    fn row(&self, mark: &Mark, family: &str, key: &str) -> Result<Option<Row>, StoreError> {
        self.joined.row(mark, family, key)
    }

    fn found(&self, key: &Key) -> Result<Vec<FoldedAt>, StoreError> {
        self.joined.found(key)
    }

    fn group(&self, run: RunId) -> Result<Option<Group>, StoreError> {
        self.joined.group(run)
    }

    fn group_under(&self, mark: &Mark, run: RunId) -> Result<Option<Group>, StoreError> {
        self.joined.group_under(mark, run)
    }

    fn folded(&self) -> Result<Vec<FoldedAt>, StoreError> {
        self.joined.folded()
    }

    fn keys(&self, each: &mut dyn FnMut(Key)) -> Result<(), StoreError> {
        self.joined.keys(each)
    }
}

/// What the fold of the hub does not do: it removes no row, as only the writer does.
fn removes_none() -> StoreError {
    StoreError::new("the fold of the hub removes no rows: the writer of the store does")
}

impl FoldedWrite for Handed<'_> {
    fn fold(&mut self, folded: &[Folded]) -> Result<(), StoreError> {
        {
            let mut held = self.joined.held();
            held.changes += 1;
            held.rows.fold(folded)?;
        }
        self.folded.extend_from_slice(folded);
        Ok(())
    }

    fn unfold(&mut self, _: &[RunId]) -> Result<(), StoreError> {
        Err(removes_none())
    }

    fn unfold_under(&mut self, _: &Mark, _: &[RunId]) -> Result<(), StoreError> {
        Err(removes_none())
    }

    fn drop_mark(&mut self, _: &Mark) -> Result<(), StoreError> {
        Err(removes_none())
    }
}

/// The agent that a group is a part of, where it is one: the agent of a session of the group that
/// the group does not hold (`Tree::ended`).
fn part_of(tree: &Tree, group: &Group) -> Option<AgentId> {
    group.sessions.iter().find_map(|session| {
        tree.run_and_agent(*session)
            .map(|(_, agent)| agent)
            .filter(|agent| !group.agents.contains(agent))
    })
}

/// What a fold folds of a group whose sessions part: a part folds only in the fold in which the
/// rest of its group folds, whose rows are made before its parts leave memory, so that the
/// figures of a run and of an agent never lose a part that folded while they stand (the module
/// doc). Where the fold does not know its groups, as at the start, a part and a rest whose
/// agents hold a session outside it wait for the next fold.
#[derive(Default)]
pub(super) struct Wholes {
    /// The groups of the fold, as the projections give them, where it knows them.
    ended: Vec<Group>,
    /// The rows of each rest made before its parts left memory, by the run that names it.
    made: BTreeMap<RunId, Vec<Row>>,
    /// The groups that wait for the rest of their group, which the fold does not say.
    pub(super) waits: BTreeSet<RunId>,
}

impl Wholes {
    /// The groups of a fold, as `Followers::ended` gives them.
    pub(super) fn of(ended: Vec<Group>) -> Self {
        Self {
            ended,
            ..Self::default()
        }
    }

    /// Whether the agents of a rest hold no session outside it and the groups of the fold.
    fn whole(&self, tree: &Tree, rest: &Group) -> bool {
        rest.agents.iter().all(|agent| {
            tree.sessions(*agent).iter().all(|session| {
                rest.sessions.contains(&session.id)
                    || self
                        .ended
                        .iter()
                        .any(|part| part.sessions.contains(&session.id))
            })
        })
    }

    /// The rest of the group of `group` among the groups of the fold, the group itself where it is
    /// no part, or `None` where the rest is not among them or its agents hold a session outside it
    /// and the groups of the fold: the group then waits.
    fn rest<'g>(&'g self, tree: &Tree, group: &'g Group) -> Option<&'g Group> {
        let rest = match part_of(tree, group) {
            Some(agent) => self
                .ended
                .iter()
                .find(|rest| rest.agents.contains(&agent) && part_of(tree, rest).is_none())?,
            None => group,
        };
        self.whole(tree, rest).then_some(rest)
    }

    /// The rows of a group as the fold writes them ([`answers`]), or an error where it waits for
    /// the rest of its group.
    pub(super) fn answers(
        &mut self,
        followers: &Followers,
        group: &Group,
        world: (&[Project], &World, NodeId, Timestamp),
        routing: &Routing,
    ) -> Result<Vec<Row>, StoreError> {
        let tree = super::tree_of(followers);
        let Some(rest) = self.rest(tree, group).cloned() else {
            self.waits.insert(group.run);
            return Err(StoreError::new(
                "a part folds in the fold of the rest of its group",
            ));
        };
        if let Entry::Vacant(made) = self.made.entry(rest.run) {
            made.insert(answers(followers, &rest, world, routing)?);
        }
        match self.made.remove(&group.run) {
            Some(rows) => Ok(rows),
            None => answers(followers, group, world, routing),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Whether the answers of every group of a step fail on this thread, as a test asks: such a
    /// group stands, and the step folds none of them.
    pub(super) static ANSWERS_FAIL: core::cell::Cell<bool> = const { core::cell::Cell::new(false) };
}

/// The rows of one step of a fold ([`Hub::fold_ended`]), made from one reading of memory.
#[derive(Default)]
struct Step {
    /// The rows of each group of the step, or why they were not made.
    made: BTreeMap<RunId, Result<Vec<Row>, StoreError>>,
    /// The groups whose rows were made, in their order: a part before the rest that it is of.
    groups: Vec<Group>,
    /// The runs that name the groups taken off the search and left to the next step, as the work
    /// of the step passed its bound, in their order.
    left: Vec<RunId>,
    /// The unit of each group of the step, a rest with the parts of its group, by its place among
    /// them ([`Unit`]).
    unit_of: BTreeMap<RunId, usize>,
}

impl Step {
    /// The step of the groups found ended (`found`, [`Search::Found`]): from its front, the group
    /// that each run names, read again from the tree as it stands (`Tree::ended_of`), each rest
    /// that is whole with its parts ([`Wholes`]), until [`STEP`] groups, a rest and its parts
    /// taken whole and at least one rest a step. A run whose group no longer ended, or that waits
    /// for the rest of its group, or of which a group failed in this round, leaves the search. The
    /// rows are made from one reading of memory for the step ([`Making`]), a rest at a time, and
    /// no further rest is made once [`STEP_MS`] passed on `clock` since `started`: the rests
    /// not made go back to the front of the search.
    fn of(
        followers: &Followers,
        (found, before, failed): (&mut VecDeque<RunId>, Timestamp, &BTreeSet<RunId>),
        (projects, world, here, at): (&[Project], &World, NodeId, Timestamp),
        (clock, started): (&dyn Clock, Timestamp),
        routing: &Routing,
    ) -> Self {
        let tree = super::tree_of(followers);
        let mut units: Vec<(RunId, Vec<Group>)> = Vec::new();
        let mut taken = 0;
        let mut seen: BTreeSet<RunId> = BTreeSet::new();
        while let Some(run) = found.front().copied() {
            let wholes = Wholes::of(tree.ended_of(run, before));
            let unit: Vec<Group> = (wholes.ended.iter())
                .filter(|group| wholes.rest(tree, group).is_some())
                .cloned()
                .collect();
            if taken > 0 && taken + unit.len() > STEP {
                break;
            }
            found.pop_front();
            // Two runs of the search may name one group once events joined their groups.
            let skips = |group: &Group| failed.contains(&group.run) || seen.contains(&group.run);
            if unit.is_empty() || unit.iter().any(skips) {
                continue;
            }
            seen.extend(unit.iter().map(|group| group.run));
            taken += unit.len();
            units.push((run, unit));
        }
        // A step with nothing to fold reads nothing of memory.
        if units.is_empty() {
            return Self::default();
        }
        let all: Vec<Group> = units.iter().flat_map(|(_, unit)| unit.clone()).collect();
        let beside = Beside::of(followers, routing, None, None);
        let state = projected(followers, projects, world, here, at, &beside);
        let making = Making::of(&state, &all);
        let mut step = Self::default();
        for (n, (run, unit)) in units.into_iter().enumerate() {
            if !step.groups.is_empty()
                && clock.now().unix_millis() - started.unix_millis() >= STEP_MS
            {
                step.left.push(run);
                continue;
            }
            for group in unit {
                let rows = making.rows(&group);
                #[cfg(test)]
                let rows = rows.and_then(|rows| {
                    if ANSWERS_FAIL.get() {
                        Err(StoreError::new(
                            "the answers of the group fail, as a test asks",
                        ))
                    } else {
                        Ok(rows)
                    }
                });
                step.made.insert(group.run, rows);
                step.unit_of.insert(group.run, n);
                step.groups.push(group);
            }
        }
        step
    }
}

/// What a step of the fold reads of the hub and of its round, taken under the lock of the hub
/// ([`Hub::begin_step`]), so that the step works with the hub free ([`Stepping::run`]). It holds as
/// long as the step has the turn at the projections, without which nothing of it changes
/// (`turn.rs`).
struct Stepping {
    projections: Arc<Mutex<Followers>>,
    joined: Arc<Joined>,
    mark: Mark,
    /// The hold and the time of the last fold, which the step moves and [`Hub::end_step`] gives back:
    /// a step that panics leaves the fold due.
    folding: Folding,
    /// The groups whose rows failed in a step of the round.
    failed: BTreeSet<RunId>,
    /// The search of the round, whose front the step takes.
    found: VecDeque<RunId>,
    log: Arc<dyn Reader + Send + Sync>,
    clock: Arc<dyn Clock>,
    /// When the step began, on `clock`.
    started: Timestamp,
    projects: Vec<Project>,
    world: Arc<World>,
    here: NodeId,
    routing: Arc<Routing>,
    scheduler: Option<Arc<Mutex<Scheduler>>>,
    /// What a test does at each [`Place`].
    #[cfg(test)]
    between: Option<Between>,
}

/// What a step of the fold did off the lock of the hub ([`Stepping::run`]), for its last part
/// ([`Hub::end_step`]).
struct Stepped {
    folding: Folding,
    /// What the step left of the search.
    found: VecDeque<RunId>,
    /// The groups whose rows the step made, or failed to make.
    tried: BTreeSet<RunId>,
    folds: Result<Folds, StoreError>,
    /// The groups folded, with their rows, in their order.
    folded: Vec<Folded>,
    /// The unit of each group of the step ([`Step::unit_of`]).
    unit_of: BTreeMap<RunId, usize>,
    /// What the jobs of the scheduler say of each group.
    lines: Vec<(RunId, Vec<String>)>,
}

impl Stepping {
    /// The part of a step that grows with its groups ([`Hub::fold_ended`]): makes their rows, keeps
    /// them among the rows that wait for the writer, and has the projections forget the groups,
    /// under the lock of the projections. What it read of memory and what the projections let go
    /// is freed here as well.
    fn run(self) -> Stepped {
        let Self {
            mut folding,
            mut found,
            ..
        } = self;
        let mut handed = Handed {
            joined: &self.joined,
            folded: Vec::new(),
        };
        let clock = self.clock.as_ref();
        let world = (
            self.projects.as_slice(),
            self.world.as_ref(),
            self.here,
            self.started,
        );
        let mut lines: Vec<(RunId, Vec<String>)> = Vec::new();
        #[cfg(test)]
        let comes = |place| {
            if let Some(between) = &self.between {
                between(place);
            }
        };
        #[cfg(test)]
        comes(Place::Begun);
        let mut followers = lock(&self.projections);
        let before = folding.before(clock);
        let mut step = Step::of(
            &followers,
            (&mut found, before, &self.failed),
            world,
            (clock, self.started),
            &self.routing,
        );
        #[cfg(test)]
        comes(Place::Made);
        for run in step.left.iter().rev() {
            found.push_front(*run);
        }
        let tried: BTreeSet<RunId> = step.made.keys().copied().collect();
        let groups = core::mem::take(&mut step.groups);
        let folds = followers.fold_given(
            clock,
            &mut folding,
            (&self.mark, self.log.as_ref()),
            &mut handed,
            groups,
            |followers, group| {
                let rows = step
                    .made
                    .remove(&group.run)
                    .unwrap_or_else(|| Err(StoreError::new("the group folds in a later step")))?;
                if let (Some(scheduler), Some(book)) = (&self.scheduler, followers.get::<Book>()) {
                    lines.push((group.run, lock(scheduler).folding(group, book, followers)));
                }
                Ok(rows)
            },
        );
        drop(followers);
        #[cfg(test)]
        comes(Place::Gone);
        Stepped {
            folding,
            found,
            tried,
            folds,
            folded: handed.folded,
            unit_of: step.unit_of,
            lines,
        }
    }
}

/// Takes a step of the fold of `hub` ([`Hub::fold_ended`]) as the tick of the daemon does, with the
/// lock of the hub held for its first and its last part alone, and the turn at the projections for
/// all of it (the module doc, What a step holds the hub for).
pub fn step_apart<S>(hub: &Mutex<Hub<S>>) -> Option<Waiting>
where
    S: Store + 'static,
    S::Reader: Reader + Send + Sync,
{
    with_the_turn_kept(hub, Hub::begin_step, Stepping::run, Hub::end_step)
}

/// The rows of a group as the fold writes them, from the projections that hold it, in the world
/// of the hub at `at`, with the item of the list of the router of each of its sessions as the
/// daemon makes it beside the projections (`routing`).
pub(super) fn answers(
    followers: &Followers,
    group: &Group,
    (projects, world, here, at): (&[Project], &World, NodeId, Timestamp),
    routing: &Routing,
) -> Result<Vec<Row>, StoreError> {
    let beside = Beside::of(followers, routing, None, None);
    of_group(
        &projected(followers, projects, world, here, at, &beside),
        group,
    )
}

impl Hub<SqliteStore> {
    /// [`Hub::with`], over a store that keeps the answer rows, which the daemon makes: the start
    /// takes the log through the rebuild that folds as it goes, read ahead on a thread of its own
    /// ([`Given::log`]), and the projections fold the groups that ended past the hold (the module doc
    /// of `fold.rs`).
    pub fn folding(parts: Parts<SqliteStore>, mut given: Given) -> Self {
        given.log = (given.log).or_else(|| Some(Arc::new(parts.store.log_ahead())));
        let read = Box::new(parts.store.reader());
        let before = Arc::new(parts.store.reader());
        let mut hub = Self::folding_by(parts, given, rows_of::<SqliteStore>, read);
        hub.read_rows_before_on(before);
        hub
    }
}

impl<S: Store + 'static> Hub<S>
where
    S::Reader: Reader + Send + Sync,
{
    /// Reads the rows that an answer reads on `rows` from now on, before its call takes the hub
    /// ([`Hub::serve_ready`]).
    pub(crate) fn read_rows_before_on(&mut self, rows: Arc<dyn FoldedRead + Send + Sync>) {
        if let Some(fold) = &mut self.fold {
            fold.before = Some(rows);
        }
    }

    /// The rows that an answer reads before its call takes the hub: a test holds or watches the reads
    /// of them so.
    #[cfg(test)]
    pub(crate) fn rows_read_before(&self) -> Option<Arc<dyn FoldedRead + Send + Sync>> {
        self.fold.as_ref()?.before.clone()
    }

    /// Folds a step of the groups that ended past the hold, as the tick of the ends asks, and a kept
    /// job once the clock of the hub moved an hour since the last fold (the module doc of
    /// `fold.rs`): whole rests with the parts of their group, in the order of the search of the
    /// round ([`Hub::find_ended`]), until [`STEP`] groups or [`STEP_MS`] of work, their rows
    /// made from one reading of memory ([`Making`]), in one hold of the hub. It says each line that
    /// the jobs of the scheduler say of a group that folded once, and why a group did not fold,
    /// keeps whether groups are left to the next step ([`Hub::folds_more`]), and gives the wait for
    /// the job of the writer that writes the rows, or `None` where no rows wait or the hub does not
    /// fold. Where no round stands, it starts one with the search, and gives the wait for its job
    /// with more to fold where the writer has not made it yet. Where the budget of the writer's
    /// last job left units of rows ([`WRITE_MS`]), it hands them alone, with the writes to hand
    /// again, and no group leaves memory, so that the rows that wait for the writer stay about
    /// those of a step however slow the writer is.
    ///
    /// This call has all of it under the lock of the hub, as where the hub writes its store itself.
    /// The tick of the daemon takes the step in its parts ([`step_apart`]).
    pub fn fold_ended(&mut self) -> Option<Waiting> {
        match self.begin_step() {
            ControlFlow::Break(waiting) => waiting,
            ControlFlow::Continue(step) => {
                let stepped = step.run();
                self.end_step(stepped)
            }
        }
    }

    /// The first part of a step ([`Hub::fold_ended`]), under the lock of the hub: what the step reads
    /// of the hub, where the search of the round found groups, or what the step gives where it ends
    /// here, as one that hands the rows that wait, starts a round or finds none.
    fn begin_step(&mut self) -> ControlFlow<Option<Waiting>, Stepping> {
        let Some(fold) = &self.fold else {
            return ControlFlow::Break(None);
        };
        let (joined, search) = (Arc::clone(&fold.joined), Arc::clone(&fold.search));
        if joined.leaves() {
            let mut units: Vec<(Unit, bool)> = (joined.left().into_iter())
                .map(|unit| (unit, true))
                .collect();
            units.extend(joined.again().into_iter().map(|unit| (unit, false)));
            return ControlFlow::Break(self.write_rows(units));
        }
        let idle = matches!(*lock(&search), Search::Idle);
        if idle && let Some(waiting) = self.find_ended() {
            // Where the hub writes its store itself, the search is made already.
            let asked = matches!(*lock(&search), Search::Asked);
            if asked {
                return ControlFlow::Break(self.goes_on(Some(waiting)));
            }
        }
        // Read under one hold of the lock, which the job of the search takes to keep what it found.
        let taken = {
            let mut state = lock(&search);
            match core::mem::take(&mut *state) {
                Search::Found(found) => Some(found),
                Search::Asked => {
                    *state = Search::Asked;
                    None
                }
                Search::Idle => {
                    drop(state);
                    return ControlFlow::Break(self.goes_on(None));
                }
            }
        };
        let Some(found) = taken else {
            // The search of the round is with the writer still, handed by a step whose wait was
            // let go, as the catch up lets it go: a job that does nothing, behind the search in
            // the queue of the writer, is the wait for it. A writer that refuses it leaves the
            // round to the next tick.
            let waiting = (self.hand_off_settled(
                |_, _| Ok(Took::Folded),
                |_| {},
                hive_store::sqlite::Durability::Written,
            ))
            .ok();
            return ControlFlow::Break(self.goes_on(waiting));
        };
        let Some(fold) = &self.fold else {
            return ControlFlow::Break(None);
        };
        ControlFlow::Continue(Stepping {
            projections: Arc::clone(&self.followers),
            joined,
            mark: fold.mark,
            folding: fold.folding.clone(),
            failed: fold.failed.clone(),
            found,
            log: Arc::clone(&fold.log),
            started: self.clock.now(),
            clock: Arc::clone(&self.clock),
            projects: self.projects.clone(),
            world: Arc::clone(&self.world),
            here: self.installation.node,
            routing: Arc::clone(&self.routing),
            scheduler: (self.scheduling.as_ref()).map(|on| Arc::clone(&on.scheduler)),
            #[cfg(test)]
            between: fold.between.clone(),
        })
    }

    /// Keeps whether a step that ends as it begins leaves groups to the next one, as it does where
    /// it gives a wait, `waiting`, and gives the wait.
    fn goes_on(&mut self, waiting: Option<Waiting>) -> Option<Waiting> {
        if let Some(fold) = &mut self.fold {
            fold.more = waiting.is_some();
        }
        waiting
    }

    /// The last part of a step ([`Hub::fold_ended`]), under the lock of the hub: keeps what became
    /// of the round, says what is to be said of the groups, adds what they name of the world, and
    /// hands their rows to the writer.
    fn end_step(&mut self, stepped: Stepped) -> Option<Waiting> {
        let Stepped {
            folding,
            found,
            tried,
            folds,
            folded: handed,
            unit_of,
            lines,
        } = stepped;
        let fold = self.fold.as_mut()?;
        let (joined, search) = (Arc::clone(&fold.joined), Arc::clone(&fold.search));
        fold.folding = folding;
        let folds = folds.unwrap_or_else(|error| {
            self.diagnostics.say(format!(
                "hive daemon: a fold of the groups that ended failed, and the next fold tries again: {error}"
            ));
            Folds::default()
        });
        fold.ticks.folded = fold.ticks.folded.saturating_add(folds.folded.len());
        fold.ticks.let_go |= !folds.folded.is_empty();
        for (run, error) in folds.failed.iter().filter(|(run, _)| tried.contains(run)) {
            fold.failed.insert(*run);
            self.diagnostics.say(format!(
                "hive daemon: the group of the run {run} did not fold, and the next fold tries it again: {error}"
            ));
        }
        fold.more = !found.is_empty();
        if fold.more {
            *lock(&search) = Search::Found(found);
        } else {
            fold.failed.clear();
        }
        let mut said = BTreeSet::new();
        for (run, lines) in lines {
            if folds.folded.contains(&run) {
                for line in lines {
                    if said.insert(line.clone()) {
                        self.diagnostics.say(line);
                    }
                }
            }
        }
        if let Some(rows) = &mut self.rows {
            let named = (handed.iter()).try_for_each(|folded| rows.named.add(&folded.rows));
            if let Err(error) = named {
                self.diagnostics.say(format!(
                    "hive daemon: what a folded group names of the world could not be read, and the lists of the accounts and of the nodes may miss it until the next start: {error}"
                ));
            }
        }
        // The writes to hand again first, in their units, so that no step keeps them waiting, and
        // then the groups of the step in their units, in their order.
        let mut units: Vec<(Unit, bool)> = (joined.again().into_iter())
            .map(|unit| (unit, false))
            .collect();
        let mut current = None;
        for folded in handed {
            let unit = unit_of.get(&folded.group.run).copied();
            match units.last_mut() {
                Some((last, _)) if unit.is_some() && unit == current => last.push(folded),
                _ => units.push((vec![folded], true)),
            }
            current = unit;
        }
        self.write_rows(units)
    }

    /// Hands the writer the rows of a step as one job (the module doc of `fold.rs`): `units` in
    /// their order, each with whether it is of the step or left by the budget of a job before, and
    /// not a write to hand again. The job writes one unit always, and another while the time since
    /// it began, with its longest unit so far, stays within [`WRITE_MS`] on the clock of the hub
    /// ([`Spent`]). A unit of the step that it leaves waits for the next step, which hands it
    /// first ([`Hub::folds_more`]), and a write to hand again that it leaves waits for the next
    /// fold, as a write that the store refused does. A unit is in the store whole or not at all:
    /// where the store refuses rows of a group, the job takes back the rows that it wrote of the
    /// unit before them, under the mark alone, says it in the diagnostics once for the unit, and
    /// the unit waits whole; where that take back fails, the job fails, and the writer rolls all of
    /// it back. It writes no group that a job before it brought back. The writer's view reads
    /// whether each group of the units that it took still ended, as the writer sees it, a part
    /// through its rest, and forgets those that it wrote and whose rows still wait: a group that came
    /// back meanwhile, as by a rebuild ([`Hub::rebuilt`]), stays in it, so that a later round finds it.
    /// Gives the wait for the job, or `None`
    /// where no rows wait, the hub does not fold, or the writer refused the job, whose rows then
    /// wait for the next fold.
    fn write_rows(&mut self, units: Vec<(Unit, bool)>) -> Option<Waiting> {
        if units.is_empty() {
            return None;
        }
        let fold = self.fold.as_ref()?;
        let (mark, joined) = (fold.mark, Arc::clone(&fold.joined));
        let before = fold.folding.before(self.clock.as_ref());
        let (rows_of, viewed, clock, said) = (
            fold.rows_of,
            Arc::clone(&self.viewed),
            Arc::clone(&self.clock),
            self.diagnostics.clone(),
        );
        let units = Arc::new(units);
        // The groups that the job wrote, and those of the step that its budget left.
        let done: Arc<Mutex<(BTreeSet<RunId>, BTreeSet<RunId>)>> = Arc::default();
        let counts = Counts::of(&joined);
        let job = {
            let (units, done, joined, counts) = (
                Arc::clone(&units),
                Arc::clone(&done),
                Arc::clone(&joined),
                counts.clone(),
            );
            move |writer: &mut S, view: Viewing<S>| {
                let mut spent = Spent::within(clock.now(), WRITE_MS, usize::MAX);
                let (mut kept, mut tried) = (Vec::new(), Vec::new());
                let mut left = BTreeSet::new();
                {
                    let mut keys = counts.keys();
                    let mut rows = Counted::of(rows_of(writer), &mut keys);
                    for (unit, of_a_step) in units.iter() {
                        let began = clock.now();
                        if !spent.more(began) {
                            // The budget is spent: the next step writes the rest.
                            if *of_a_step {
                                left.extend(unit.iter().map(|folded| folded.group.run));
                            }
                            continue;
                        }
                        tried.extend(unit.iter().map(|folded| folded.group.run));
                        let (mut wrote, mut refused) = (Vec::new(), None);
                        for folded in unit {
                            // A group that a job before this one brought back waits no more, and
                            // its rows are not written.
                            if !joined.waits(&mark, folded.group.run) {
                                continue;
                            }
                            if let Err(error) = rows.fold(folded) {
                                refused = Some((folded.group.run, error));
                                break;
                            }
                            wrote.push(&folded.group);
                        }
                        if let Some((run, error)) = refused {
                            // The unit is in the store whole or not at all: what it wrote goes,
                            // and it waits whole. A take back that fails fails the job, which
                            // the writer rolls back.
                            let runs: Vec<RunId> = wrote.iter().map(|group| group.run).collect();
                            rows.unfold_under(&mark, &runs)?;
                            said.say(format!(
                                "hive daemon: the store refused the rows of the group of the run {run}, and the {} groups of its unit wait whole for the next fold: {error}",
                                unit.len()
                            ));
                        } else {
                            kept.extend(wrote);
                        }
                        spent.ended(began, clock.now());
                    }
                }
                let mut viewed = lock(&viewed);
                viewed.catch_up(writer, view)?;
                // Whether each group of the units taken still ended as the writer sees it, read
                // from its group alone: a part through its rest, written or not.
                let ended: Vec<Group> = (tried.iter())
                    .flat_map(|run| viewed.tree.ended_of(*run, before))
                    .collect();
                for group in &kept {
                    if ended.contains(group) && joined.waits(&mark, group.run) {
                        viewed.tree.forget(group);
                        viewed.open.forget(group);
                        viewed.inbox.forget(group);
                        viewed.ledger.forget(group);
                    }
                }
                // The end of the fold of the writer's view, once, after the groups it forgot.
                viewed.open.folded();
                viewed.inbox.folded();
                viewed.ledger.folded();
                *lock(&done) = (kept.iter().map(|group| group.run).collect(), left);
                Ok(Took::Folded)
            }
        };
        let settle = move |kept: bool| {
            let (written, left) = if kept {
                core::mem::take(&mut *lock(&done))
            } else {
                (BTreeSet::new(), BTreeSet::new())
            };
            // The screen takes the keys of the rows written before the rows that wait for them go,
            // so that a key that the store holds always finds them.
            counts.settle(kept);
            joined.settled(&mark, (&written, &left), &units);
        };
        self.hand_off_settled(job, settle, hive_store::sqlite::Durability::Written)
            .ok()
    }

    /// Starts a round of steps of the fold: hands the writer the search for the groups that ended
    /// past the hold, over the writer's own tree, which it catches up first, and off the lock of
    /// the hub. Its job keeps the runs that name the rests found, each with its
    /// parts, in the order of the tree, for the steps of the round ([`Search::Found`]), which read
    /// again whether each still ended as the projections hold it. Gives the wait for the job, or
    /// `None` where a round stands already, the hub does not fold, or the writer refused the job.
    pub(super) fn find_ended(&mut self) -> Option<Waiting> {
        let fold = self.fold.as_ref()?;
        {
            let mut search = lock(&fold.search);
            if !matches!(*search, Search::Idle) {
                return None;
            }
            *search = Search::Asked;
        }
        let before = fold.folding.before(self.clock.as_ref());
        let (viewed, search) = (Arc::clone(&self.viewed), Arc::clone(&fold.search));
        let found = Arc::clone(&search);
        let job = move |writer: &mut S, view: Viewing<S>| {
            let mut viewed = lock(&viewed);
            viewed.catch_up(writer, view)?;
            let tree = &viewed.tree;
            let rests: VecDeque<RunId> = (tree.ended(before).iter())
                .filter(|group| part_of(tree, group).is_none())
                .map(|group| group.run)
                .collect();
            *lock(&found) = Search::Found(rests);
            Ok(Took::Folded)
        };
        let settle = move |kept: bool| {
            let mut search = lock(&search);
            if !kept && matches!(*search, Search::Asked) {
                *search = Search::Idle;
            }
        };
        let waiting = self.hand_off_settled(job, settle, hive_store::sqlite::Durability::Written);
        if waiting.is_err()
            && let Some(fold) = &self.fold
        {
            let mut search = lock(&fold.search);
            if matches!(*search, Search::Asked) {
                *search = Search::Idle;
            }
        }
        waiting.ok()
    }

    /// What a job that writes events needs to bring a folded group back through the one door
    /// ([`Back::door`]), or `None` where the hub does not fold.
    pub(super) fn back(&self) -> Option<Back<S>> {
        self.fold.as_ref().map(|fold| Back {
            projections: self.projections_apart(),
            log: Arc::clone(&fold.log),
            joined: Arc::clone(&fold.joined),
            rows_of: fold.rows_of,
            mark: fold.mark,
            counts: Counts::of(&fold.joined),
            read: Arc::default(),
        })
    }

    /// The look of the job of a hook of `harness` with the input `body`, which `gives` anything or not, at its
    /// session, with the way back of the job: the job then waits for the events of a session that folded
    /// while the writer goes on (`fold/line.rs`).
    pub(super) fn look_at(
        &self,
        back: &Back<S>,
        harness: &HarnessName,
        body: &Arc<Vec<u8>>,
        gives: Gives,
    ) -> Option<Look<S>> {
        let fold = self.fold.as_ref()?;
        let reads = Reads {
            projections: back.projections.clone(),
            log: Arc::clone(&back.log),
            joined: Arc::clone(&back.joined),
            mark: back.mark,
            #[cfg(test)]
            between: fold.between.clone(),
        };
        Some(Look {
            harness: harness.clone(),
            body: Arc::clone(body),
            line: Arc::clone(&fold.line),
            asks: Asks {
                gives,
                viewed: Arc::clone(&self.viewed),
                reads,
                cell: Arc::clone(&back.read),
            },
        })
    }

    /// What the stop calls before the writer of the store ends, without the lock of the hub: the hooks that
    /// wait for the events of a folded session go to the writer, and it returns once the writer took them
    /// (`fold/line.rs`).
    pub fn lets_its_line_go(&self) -> impl FnOnce() + Send + use<S> {
        let line = self.fold.as_ref().map(|fold| Arc::clone(&fold.line));
        let keeper = match &self.writes {
            Writes::Kept(keeper) => Some(Arc::clone(keeper)),
            Writes::Own(_) | Writes::Gone => None,
        };
        move || {
            if let Some((line, keeper)) = line.zip(keeper) {
                line.let_go(&keeper);
            }
        }
    }

    /// Has a test do `read` each time the events of a folded session are read, before its hooks go on.
    #[cfg(test)]
    pub(crate) fn once_read(&mut self, read: impl Fn() + Send + Sync + 'static) {
        let fold = self.fold.as_mut().expect("the hub folds");
        fold.between = Some(Arc::new(move |place| {
            if place == Place::Read {
                read();
            }
        }));
    }

    /// How many hooks wait in the line of those whose session comes back.
    #[cfg(test)]
    pub(crate) fn its_line(&self) -> usize {
        (self.fold.as_ref()).map_or(0, |fold| fold.line.waiting())
    }

    /// Whether the last step of the fold left groups that ended past the hold to the next step, or
    /// the budget of the writer's job of a step left units of rows to it ([`WRITE_MS`]), which
    /// the tick of the ends takes once the job of this one is kept (`listen.rs`).
    pub fn folds_more(&self) -> bool {
        self.fold
            .as_ref()
            .is_some_and(|fold| fold.more || fold.joined.leaves())
    }

    /// Begins a tick of the ends (`listen.rs`), and gives whether it counts: whether it runs the
    /// two parts whose rules count the ticks, the watch of the harnesses and the forget of the
    /// takes (the module doc of `fold.rs`, The tick). The first tick counts, and then the first
    /// that the waits asked since the last that counted ([`Hub::ticked`]) add to a minute for, by
    /// the waits alone, so that no step of the clock of the hub brings a tick that counts sooner. A
    /// tick that follows a tick that folded no group so counts, as its wait was a minute, and every
    /// tick of a hub that does not fold counts.
    pub fn tick(&mut self) -> bool {
        let Some(fold) = self.fold.as_mut() else {
            return true;
        };
        let ticks = &mut fold.ticks;
        let counts = !ticks.counted || ticks.waited >= minute_ms();
        if counts {
            ticks.counted = true;
            ticks.waited = 0;
        }
        ticks.counts = Some(counts);
        ticks.folded = 0;
        counts
    }

    /// Whether a tick of the ends stands that does not count ([`Hub::tick`]): one that came back to
    /// back after a tick that folded, within a minute of waits of the last that counted. Its close
    /// asks only to be written (`Hub::close_runs`).
    pub(super) fn back_to_back(&self) -> bool {
        self.fold
            .as_ref()
            .is_some_and(|fold| fold.ticks.counts == Some(false))
    }

    /// What gives back to the system the memory that the hub let go (`memory.rs`), on a tick that
    /// counts, where a group folded or a rebuild ended since the last time. So a run of ticks
    /// back to back asks for it about once a minute, and a daemon that rests does not ask.
    pub(in crate::daemon) fn lets_go(&mut self) -> Option<GivesBack> {
        let ticks = &mut self.fold.as_mut()?.ticks;
        if ticks.counts == Some(false) || !core::mem::take(&mut ticks.let_go) {
            return None;
        }
        Some(Arc::clone(&self.gives_back))
    }

    /// Ends a tick of the ends (`listen.rs`), and gives the wait before the next: [`AGAIN_MS`]
    /// where the tick folded a group that ended past the hold, so that the fold runs again while
    /// it finds groups to fold, and a minute ([`CLOSE_EVERY`]) where it folded none, or the hub
    /// does not fold. It keeps the wait for the count of the next tick ([`Hub::tick`]).
    pub fn ticked(&mut self) -> core::time::Duration {
        let Some(fold) = self.fold.as_mut() else {
            return CLOSE_EVERY;
        };
        let ticks = &mut fold.ticks;
        ticks.counts = None;
        let wait = if ticks.folded > 0 {
            core::time::Duration::from_millis(AGAIN_MS)
        } else {
            CLOSE_EVERY
        };
        let millis = u64::try_from(wait.as_millis()).unwrap_or(u64::MAX);
        ticks.waited = ticks.waited.saturating_add(millis);
        wait
    }

    /// Seeds what the folded groups name of the world from the rows of the mark (`Named::seed`),
    /// and the screen of the keys of the store (`Joined::know`): after each rebuild that folds as
    /// it goes while the hub writes its store itself, at the start and at each fold of the log
    /// that the start asks for again, before the hub serves, as it reads every session row of the
    /// mark and every key. A rebuild apart keeps what is named, which only grows, and the screen;
    /// each fold adds what it names, and each job of the writer what it changed of the keys.
    pub(super) fn name_again(&mut self) {
        let Some(fold) = &self.fold else {
            return;
        };
        if let Err(error) = fold.joined.know() {
            self.diagnostics.say(format!(
                "hive daemon: the keys of the folded groups could not be read, and each event that memory does not hold reads the store: {error}"
            ));
        }
        let named = Named::seed(fold.joined.as_ref(), &fold.mark);
        match (named, &mut self.rows) {
            (Ok(named), Some(rows)) => rows.named = named,
            (Ok(_), None) => {}
            (Err(error), _) => self.diagnostics.say(format!(
                "hive daemon: what the folded groups name of the world could not be read, and the lists of the accounts and of the nodes may miss it until the next start: {error}"
            )),
        }
    }

    /// Removes the rows of the groups that the catch up brought back, which stand in memory
    /// again: those that wait for the writer at once, and those of the store by jobs of the writer,
    /// [`UNFOLD`] groups at most a job, the first of which takes the writer's view again from the
    /// projections, so that it holds the groups brought back. The keys that a job's removal lets
    /// go of leave the screen once the job is kept, and not before ([`Counted`]). A job that the
    /// writer refuses or does not keep leaves rows that the reads leave out, as memory holds their
    /// groups, and whose keys still read the store, so that the door of a later event finds them
    /// and brings the group into the writer's tree; the next fold writes them again.
    pub(super) fn unfold_back(&mut self, back: &[RunId]) {
        let Some(fold) = &self.fold else {
            return;
        };
        fold.joined.let_go(back);
        let (rows_of, joined) = (fold.rows_of, Arc::clone(&fold.joined));
        for (unit, runs) in back.chunks(UNFOLD).enumerate() {
            let runs = runs.to_vec();
            let again = (unit == 0).then(|| {
                let viewed = Arc::clone(&self.viewed);
                (viewed, self.projections_apart(), Arc::clone(&joined))
            });
            let counts = Counts::of(&joined);
            let counting = counts.clone();
            let job = move |writer: &mut S, view: Viewing<S>| {
                Counted::of(rows_of(writer), &mut counting.keys()).unfold(&runs)?;
                if let Some((viewed, projections, joined)) = again {
                    let projections = projections.lock();
                    joined.taken_again();
                    let taken = Viewed::taken(&projections);
                    drop(projections);
                    lock(&viewed).again(taken, writer, view)?;
                }
                Ok(Took::Folded)
            };
            let settle = move |kept: bool| counts.settle(kept);
            if (self.hand_off_settled(job, settle, hive_store::sqlite::Durability::Synced)).is_err()
            {
                return;
            }
        }
    }
}

/// What a job of a hook needs to bring a folded group back into the writer's tree.
pub(super) struct Back<S> {
    pub(super) projections: Apart,
    /// The log as it was last committed ([`Fold::log`]).
    log: Arc<dyn Reader + Send + Sync>,
    pub(super) joined: Arc<Joined>,
    pub(super) rows_of: RowsOf<S>,
    pub(super) mark: Mark,
    /// What the job's removals change of the keys of the store, which the settle of the job hands
    /// to the screen ([`Back::settle`]).
    pub(super) counts: Counts,
    /// What was read before the job began, where it waited for it (`fold/line.rs`).
    read: Cell,
}

impl<S> Back<S> {
    /// The one door back of every job that writes events of a group that may have folded: the job
    /// of a hook, of telemetry and of an import of transcripts alike, so that the ingest files a late
    /// event of a folded group as it would have before the fold, and writes no second start of its
    /// run. Where `events` name a run, an agent, a session or a harness id that the writer's tree
    /// does not hold and that the rows find folded, it brings back each group that they name
    /// ([`Back::bring`]), before the job takes them: `true` where it did, and the job observes its
    /// input again where it observes one. Where the rows find no such key, as for a new session, it
    /// reads no more and leaves the projections alone.
    ///
    /// The keys that the writer's tree holds are among those brought back: a step may have folded
    /// their group while this job waited, and the job of its rows stands behind this one. The tree
    /// that this job takes from the projections would then not hold the group.
    ///
    /// A group that the projections brought back themselves is in the writer's tree once the job that
    /// removes its rows took that tree again ([`Hub::unfold_back`]). Until then a job takes the tree
    /// again itself where the word of it stands ([`Held::gone`]). It asks for the word after the rows,
    /// which go under the same lock.
    pub(super) fn door(
        &self,
        viewed: &mut Viewed,
        writer: &mut S,
        view: Viewing<S>,
        events: &[Event],
    ) -> Result<bool, StoreError> {
        let keys = Self::named(&viewed.tree, events);
        self.door_of(viewed, writer, view, &keys)
    }

    /// The door for a job that knows the keys that its events will name, and reads what stands of them first.
    pub(super) fn door_of(
        &self,
        viewed: &mut Viewed,
        writer: &mut S,
        view: Viewing<S>,
        keys: &[Key],
    ) -> Result<bool, StoreError> {
        let (mut missed, mut found) = (false, false);
        for key in keys.iter().filter(|key| !viewed.tree.holds(key)) {
            missed = true;
            found = found || !self.joined.found(key)?.is_empty();
        }
        if !missed || (!found && !self.joined.is_gone()) {
            return Ok(false);
        }
        self.bring(viewed, writer, view, keys)?;
        Ok(true)
    }

    /// The settle of the job that holds this door, beside the job's own (`then`): where the job is
    /// kept, the screen of the keys takes what the removals of the door let go of.
    pub(super) fn settle<F: FnOnce(bool)>(
        back: Option<&Self>,
        then: F,
    ) -> impl FnOnce(bool) + use<S, F> {
        let counts = back.map(|back| back.counts.clone());
        move |kept| {
            if let Some(counts) = counts {
                counts.settle(kept);
            }
            then(kept);
        }
    }

    /// The runs, agents, sessions and harness ids that `events` name, by what `tree` knows of them.
    fn named(tree: &Tree, events: &[Event]) -> Vec<Key> {
        let mut keys: Vec<Key> = events
            .iter()
            .flat_map(|event| tree.named(event))
            .filter(|key| !matches!(key, Key::Event(_)))
            .collect();
        keys.sort();
        keys.dedup();
        keys
    }

    /// Brings back into the projections each group that `keys` find folded and that they do not hold,
    /// removes its rows in this job, and takes the writer's tree again from the projections, so that
    /// the job observes its input again.
    ///
    /// The events of the groups are read before the lock of the projections, and the projections take
    /// them under it (`fold/before.rs`), so that no request waits for a read as long as a session.
    pub(super) fn bring(
        &self,
        viewed: &mut Viewed,
        writer: &mut S,
        view: Viewing<S>,
        keys: &[Key],
    ) -> Result<(), StoreError> {
        let mut found = BTreeSet::new();
        for key in keys {
            found.extend(self.joined.found(key)?.into_iter().map(|at| at.group));
        }
        let rows = self.joined.as_ref();
        let read = lock(&self.read).take();
        let mut before = match read {
            Some(read) => read.still(self.log.as_ref())?,
            None => Before::new(),
        };
        let mut projections = before.read_for(
            &self.projections,
            self.log.as_ref(),
            (rows, &self.mark),
            keys,
        )?;
        let reader = before.over(self.log.as_ref());
        let back = (projections.back(&reader, rows, keys))
            .and_then(|back| with_parts(&mut projections, &reader, rows, &self.mark, back))?;
        // The end of the bring-back, once, after the parts that came back with the groups: a
        // projection that keeps parts applies there what a record that it took back
        // holds only until they come back.
        projections.end_back();
        if !back.is_empty()
            && let Some(moved) = projections.get::<Moved>()
        {
            moved.came_back();
        }
        // A group whose rows a job before did not remove stands in memory already: its rows go now.
        found.extend(back);
        if !found.is_empty() {
            let gone: Vec<RunId> = found.into_iter().collect();
            Counted::of((self.rows_of)(writer), &mut self.counts.keys()).unfold(&gone)?;
            self.joined.let_go(&gone);
        }
        self.joined.taken_again();
        let taken = Viewed::taken(&projections);
        drop(projections);
        // The events that were read go once nothing waits for the projections.
        drop(before);
        viewed.again(taken, writer, view)
    }
}

/// How many rows of sessions a read of the parts of a group takes at a time.
const PARTS: NonZeroUsize = NonZeroUsize::new(1000).expect("1000 is not zero");

/// Gives `each` the sessions that the rows of a run under a mark name, those of its parts among
/// them.
fn sessions_of(
    rows: &dyn FoldedRead,
    mark: &Mark,
    run: RunId,
    each: &mut dyn FnMut(SessionId),
) -> Result<(), StoreError> {
    let narrow = Narrow {
        run: Some(run),
        ..Narrow::default()
    };
    for family in [SESSIONS, EMPTY_SESSIONS] {
        let mut after = None;
        loop {
            let page = rows.page(mark, family, Order::OldestFirst, after, &narrow, PARTS)?;
            page.iter()
                .filter_map(|row| row.session)
                .for_each(&mut *each);
            match page.last() {
                Some(last) if page.len() == PARTS.get() => after = Some(last.place),
                _ => break,
            }
        }
    }
    Ok(())
}

/// Brings back the parts of each group of `back` that the projections took back, so that no
/// group stands again without what its parts hold, as its parts folded with it ([`Wholes`]): the
/// rows of the sessions of its runs name each session of its parts, and the key of each that the
/// projections do not hold brings its part back (`Followers::back`). Gives every group brought
/// back, those of `back` first.
pub(super) fn with_parts(
    followers: &mut Followers,
    reader: &dyn Reader,
    rows: &dyn FoldedRead,
    mark: &Mark,
    back: Vec<RunId>,
) -> Result<Vec<RunId>, StoreError> {
    let (mut all, mut next) = (back.clone(), back);
    while !next.is_empty() {
        let mut keys: BTreeSet<Key> = BTreeSet::new();
        for group in next.iter().filter_map(|run| rows.group(*run).transpose()) {
            for run in group?.runs {
                let tree = super::tree_of(followers);
                sessions_of(rows, mark, run, &mut |session| {
                    let key = Key::Session(session);
                    if !tree.holds(&key) {
                        keys.insert(key);
                    }
                })?;
            }
        }
        if keys.is_empty() {
            break;
        }
        next = followers.back(reader, rows, &keys.into_iter().collect::<Vec<_>>())?;
        next.retain(|run| !all.contains(run));
        all.extend(&next);
    }
    Ok(all)
}

#[cfg(test)]
mod tests;
