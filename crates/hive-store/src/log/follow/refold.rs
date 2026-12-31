//! The rebuild that folds as it goes ([`Followers::rebuild_folded`]): the start, the refold on a
//! new price table and every other rebuild of the projections read the whole log in one pass, and
//! fold after each page every group whose hold has passed by the latest time that the pass has
//! read, and on the last page by the hub's clock at the call, so that a rebuild of a long log
//! holds what stood at each point of the log and never every group. After a page it looks only at
//! the groups that may have ended before the hold since it looked last (`refold/due.rs`), and at
//! every group on the last page alone: a group whose session never ends stands for good, and a
//! look at every group after every page made the time of a rebuild grow with the square of the
//! log. A pass that folded only by the clock at the call would bring back, at each new session of
//! an agent, every folded group of the agent, since none of its sessions would stand in memory to
//! hold the key of the agent.
//!
//! Rows of the mark that an earlier run of the daemon wrote are kept where they still hold. A group
//! that ended is dropped from memory without writing where the rows of the mark hold it as it
//! stands, written at a change that the pass has reached, and no entry of its runs or of its
//! sessions follows that change. A group whose rows of the mark were written at a change that the
//! pass has not reached waits in memory until the pass reaches it: every event that the rows hold
//! is then given, and a later event that names the group finds it folded at an earlier change. A
//! group waits at most as long as it stood before its fold, so the peak of memory is what stood
//! at each point of the log, the groups of a page, and the groups that ended within about a hold
//! of the pass. Every other group is written again. Rows of another group that its runs, agents
//! and sessions find go where the log no longer knows their position, as after a store whose log
//! went back, and stand otherwise, since two groups may hold one agent. Rows of another mark stand
//! as they are, for answers that may still read them: the caller drops that mark, in bounded
//! units, each a job of its own, once the rows of the new one are whole.
//!
//! A part, such as a session of a durable agent (`Parted::apart`), stays kept only where its rest is
//! kept or written too, and a rest is kept only where no part of it stands. Not every projection
//! holds what a folded part leaves to a rest that stands, so the rest would answer short of it, and
//! the next fold would write that. The parts end before their rest, and the pass keeps each as it
//! ends. Where the rows of the rest turn out not to hold, the parts come back with their events
//! before the rest is asked for its rows, and the caller, who folds the two together, is asked for
//! theirs. The same holds after the last page for the parts of a rest that did not fold.
//!
//! The net of the pass reads the rows of the mark through the store that it writes. Rows written at
//! the change of an event or after it hold the event. Rows written before it do not: they go, and a
//! group that the pass folded comes back with its events before the event. Rows written before the
//! pass, of a group that stands once the pass has passed their change, go as well, but for a group
//! that ended before the hold by the hub's clock at the call: it folds later in the pass, and keeps
//! them where they hold it. Each such group is looked at on the page that passes the change of its
//! rows, and again only where something changed it since (`refold/met.rs`).
//!
//! A group whose answers fail, or whose write the store refuses, stands for the rest of the pass
//! and blocks no other, as in the fold. Where a read fails, or a removal of rows, every projection
//! is reset and the position dropped, as for any rebuild. The groups that a page writes go to the
//! store together, up to a bound, in one unit that keeps them all or none, so a failure leaves no
//! group half folded, and each group that stands in the rows holds every event of the log up to the
//! change of its rows: the next rebuild keeps it or writes it again. No group waits for its write
//! past the page that made it.

use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use hive_core::clock::Clock;
use hive_core::id::{AgentId, RunId};
use hive_core::time::Timestamp;

use super::{Followers, PAGE, Unequal, found_by};
use crate::contract::{Entry, Position, ReadError, Reader, Scope, Store, StoreError, Stored};
use crate::log::fold::{
    Folded, FoldedAt, FoldedRead, FoldedWrite, Folding, Group, Key, Mark, Narrow, Order, Place, Row,
};
use due::Due;
use met::Met;

mod due;
mod met;

/// The most groups that a pass gives the store in one call, which one commit keeps. A page rarely
/// folds more than a few, but the last page folds all that wait for it, and what a call holds stands
/// in memory twice.
const GROUPS_AT_ONCE: usize = 64;

/// The answers from which on a pass gives the store what it made, however few the groups are.
const ROWS_AT_ONCE: usize = 8_192;

/// What a rebuild that folds as it goes did ([`Followers::rebuild_folded`]).
#[derive(Debug, Default)]
pub struct Refolded {
    /// The position reached.
    pub at: Option<Position>,
    /// How many groups it wrote under the mark.
    pub written: usize,
    /// How many groups it found written as they stand under the mark, and dropped from memory
    /// without writing them again.
    pub kept: usize,
    /// The groups whose answers failed, or whose write the store refused, each with its error:
    /// they stand, and the next fold tries them again.
    pub failed: Vec<(RunId, StoreError)>,
}

/// The state of a pass beside the projections. It holds the groups that wait, those met with rows
/// that the pass has not passed, and those that failed: each a group that stands, so they grow with
/// what stands and never with the log. Of the groups that it wrote or kept it holds ids alone, in
/// `folded`, `parts` and `whole`, which grow with the groups of the log.
struct Pass<'a> {
    /// The mark of the rows.
    mark: &'a Mark,
    /// The time before which a group may fold.
    before: Timestamp,
    /// The rows: the pass writes them and its net reads them.
    store: &'a mut dyn FoldedWrite,
    /// The groups that ended and wait for the change of rows of the mark written before the
    /// pass, by the run that names each.
    waits: BTreeMap<RunId, u64>,
    /// The runs and the sessions of the groups that wait, by the change that each waits for.
    wakes: BTreeSet<(u64, Key)>,
    /// What may have ended since the pass looked for it.
    due: Due,
    /// The groups of rows of the mark written before the pass at the change of an event that
    /// the pass gave or after it, which the pass has not folded, each with that change.
    met: Met,
    /// The groups whose answers failed, or whose write the store refused, with the error.
    failed: BTreeMap<RunId, StoreError>,
    /// The groups that the pass wrote or kept, by the run that names each: the rows of the mark
    /// that hold another group at its end are of none that the log holds.
    folded: BTreeSet<RunId>,
    /// The parts that the pass kept, by the agent that each is of.
    parts: BTreeMap<AgentId, BTreeSet<RunId>>,
    /// The agents of the groups that the pass wrote or kept and that did not come back since.
    whole: BTreeSet<AgentId>,
    /// The keys that no projection held when the net asked the rows for them, each with the change
    /// up to which the answer asks nothing of an event ([`Pass::quiet`]).
    quiet: BTreeMap<Key, u64>,
    /// The groups made and not written yet, which stand until they are.
    made: Vec<Folded>,
    /// How many answers those groups hold.
    rows_made: usize,
    /// How many groups the pass wrote.
    written: usize,
    /// How many groups the pass kept as their rows hold them.
    kept: usize,
    /// The hold, where the pass folds by the time of the log that it has read.
    hold: Option<Folding>,
    /// The latest time that an event read states.
    latest: Option<Timestamp>,
}

impl<'a> Pass<'a> {
    fn new(mark: &'a Mark, before: Timestamp, store: &'a mut dyn FoldedWrite) -> Self {
        Self {
            mark,
            before,
            store,
            waits: BTreeMap::new(),
            wakes: BTreeSet::new(),
            due: Due::until(before),
            met: Met::default(),
            failed: BTreeMap::new(),
            folded: BTreeSet::new(),
            parts: BTreeMap::new(),
            whole: BTreeSet::new(),
            quiet: BTreeMap::new(),
            made: Vec::new(),
            rows_made: 0,
            written: 0,
            kept: 0,
            hold: None,
            latest: None,
        }
    }

    /// Whether the rows, asked for a key before, ask nothing of an event at `change`: every group of
    /// the mark that they gave was written at that change or after it, and is noted as met. The
    /// answer holds until the pass writes rows of a group with the key ([`Pass::settled`]). Rows that
    /// went meanwhile ask for less, and the pass alone writes any. An agent that only a session or
    /// its own events name is held by no projection, so each of its events would ask again.
    fn quiet(&self, key: &Key, change: u64) -> bool {
        self.quiet.get(key).is_some_and(|until| change <= *until)
    }

    /// Notes that a group folded: nothing of it waits, was met or is looked at, and the rows are
    /// asked again for each key of it.
    fn settled(&mut self, group: &Group) {
        for key in group.keys() {
            self.quiet.remove(&key);
        }
        self.waits.remove(&group.run);
        self.met.forgets(&group.run);
        self.failed.remove(&group.run);
        self.folded.insert(group.run);
        self.whole.extend(group.agents.iter().copied());
        self.due.folded(group);
    }

    /// The parts that the pass kept of agents whose group did not fold.
    fn left(&self) -> Vec<RunId> {
        let of = self.parts.iter();
        of.filter(|(agent, _)| !self.whole.contains(agent))
            .flat_map(|(_, parts)| parts.iter().copied())
            .collect()
    }

    /// Notes that a group came back, whose events the pass gave before: its agents stand, it is no
    /// part that the pass keeps, and it is looked at again once the hold has passed the latest time
    /// read. The groups that share a key with it are looked at again, and those of the agent `apart`,
    /// where the group is a part of it: a rest does not end before its parts.
    fn back(&mut self, group: &Group, apart: Option<AgentId>) {
        for key in group.keys().into_iter().chain(apart.map(Key::Agent)) {
            self.met.touches(&key);
        }
        for agent in &group.agents {
            self.whole.remove(agent);
        }
        for parts in self.parts.values_mut() {
            parts.remove(&group.run);
        }
        if let Some(latest) = self.latest {
            self.due.back(group, latest);
        }
    }

    /// The runs and the sessions whose groups the pass looks at after a page that reached the change
    /// `until`: those that may have ended before `before`, and those whose wait is over.
    fn looks(&mut self, until: u64, before: Timestamp) -> BTreeSet<Key> {
        let mut looks = self.due.before(before);
        while (self.wakes.first()).is_some_and(|(change, _)| *change <= until) {
            looks.extend(self.wakes.pop_first().map(|(_, key)| key));
        }
        looks
    }

    /// The groups of the rows of the mark that the pass neither wrote nor kept, but those of the
    /// runs given.
    fn of_no_group(&self, but: &BTreeSet<RunId>) -> Result<Vec<RunId>, StoreError> {
        let rows = self.store.folded_under(self.mark)?.into_iter();
        Ok(rows
            .filter(|run| !self.folded.contains(run) && !but.contains(run))
            .collect())
    }

    /// Removes the rows of groups under the mark.
    fn unfold(&mut self, groups: &[RunId]) -> Result<(), StoreError> {
        if groups.is_empty() {
            return Ok(());
        }
        self.store.unfold_under(self.mark, groups)?;
        for run in groups {
            self.waits.remove(run);
            self.met.forgets(run);
        }
        Ok(())
    }
}

/// What the rows of a mark hold of a group that ended: its own rows, and the rows of each other
/// group that one of its keys finds. Those go only where the log no longer knows their position,
/// so a key that two groups may hold, as an agent or a harness id, takes nothing that stands.
struct Held {
    own: Option<FoldedAt>,
    others: Vec<FoldedAt>,
}

impl Held {
    fn of(store: &dyn FoldedRead, mark: &Mark, group: &Group) -> Result<Self, StoreError> {
        let (mut own, mut others) = (None, BTreeMap::new());
        for key in group.keys() {
            for found in store.found(&key)? {
                if found.mark != *mark {
                    continue;
                }
                if found.group == group.run {
                    own = Some(found);
                } else {
                    others.insert(found.group, found);
                }
            }
        }
        Ok(Self {
            own,
            others: others.into_values().collect(),
        })
    }
}

/// Whether the log knows the position at which rows were written. Rows at a position that the
/// log no longer knows, as after a store whose log went back, hold nothing of it.
fn known(reader: &dyn Reader, rows: &FoldedAt) -> Result<bool, StoreError> {
    let at = Position::new(reader.store(), rows.change, rows.check);
    match reader.read(&Scope::All, Some(&at), NonZeroUsize::MIN) {
        Ok(_) => Ok(true),
        Err(ReadError::Stale(_)) => Ok(false),
        Err(ReadError::Store(error)) => Err(error),
    }
}

/// Whether the log changed a run or a session of a group after the change of its rows: an event
/// of it that the rows do not hold, or one that left it, which the rows may hold. The net finds the
/// rows that an event left by the place at which the log held it before (`found_by`), but only
/// where the pass had passed that place at its last page: an event whose two places lie in one page
/// is no event that comes again, and the notice that it left is all that says so. A position that
/// the store no longer knows counts as a change.
///
/// Such a notice makes a start write a group again once, and not at each start. A store gives it
/// only for an event that the scope held at or before the position read from, so where a pass wrote
/// the rows before it, the event comes again on a later page, and the net brings the group back to
/// be written after it.
fn follows(reader: &dyn Reader, group: &Group, rows: &FoldedAt) -> Result<bool, StoreError> {
    let from = Position::new(reader.store(), rows.change, rows.check);
    let runs = group.runs.iter().map(|run| Scope::Run(*run));
    let sessions = group
        .sessions
        .iter()
        .map(|session| Scope::Session(*session));
    for scope in runs.chain(sessions) {
        let mut after = from;
        loop {
            let page = match reader.read(&scope, Some(&after), PAGE) {
                Ok(page) => page,
                Err(ReadError::Stale(_)) => return Ok(true),
                Err(ReadError::Store(error)) => return Err(error),
            };
            if !page.entries.is_empty() {
                return Ok(true);
            }
            match page.until {
                Some(until) if page.more => after = until,
                _ => break,
            }
        }
    }
    Ok(false)
}

/// The answers of a group, as the fold asks them.
type Answers<'a> = dyn FnMut(&Followers, &Group) -> Result<Vec<Row>, StoreError> + 'a;

/// What a pass shows after the net of each page and after its fold, for a test that holds it at
/// every step.
type Observe<'a> = dyn FnMut(&Followers, &dyn FoldedRead) + 'a;

impl Followers {
    /// Drops the state of every projection and takes the whole log in one pass through a reader
    /// that sees one state of the store (`sqlite::Pinned`), folding as it goes: after each page,
    /// every group that ended before the hold by the latest time that the pass has read, and on
    /// the last page by the hub's clock at the call, but never past it, folds, as
    /// [`Followers::fold`] folds it, into `store`, which the net of the pass reads as well. The
    /// rows of `mark` that the store holds of a group are kept where they hold it as it stands,
    /// and written again where they do not; the rows of another mark stand as they are. A group
    /// whose answers fail, or whose write the store refuses, stands. Where a read or a removal of
    /// rows fails, every projection is left reset, and the rows hold each group whole or not at
    /// all.
    pub fn rebuild_folded(
        &mut self,
        reader: &dyn Reader,
        clock: &dyn Clock,
        folding: &mut Folding,
        mark: &Mark,
        store: &mut dyn FoldedWrite,
        mut answers: impl FnMut(&Self, &Group) -> Result<Vec<Row>, StoreError>,
    ) -> Result<Refolded, StoreError> {
        let now = clock.now();
        let mut pass = Pass::new(mark, folding.before_at(now), store);
        pass.hold = Some(folding.clone());
        let done = self.refold(reader, &mut pass, &mut answers, &mut |_, _| {});
        let at = self.or_forget(done)?;
        folding.folded(now);
        Ok(Refolded {
            at,
            written: pass.written,
            kept: pass.kept,
            failed: pass.failed.into_iter().collect(),
        })
    }

    /// The pass of [`Followers::rebuild_folded`], which shows the projections and the rows to
    /// `observe` after the net and the events of each page, and again after its fold.
    fn refold(
        &mut self,
        reader: &dyn Reader,
        pass: &mut Pass<'_>,
        answers: &mut Answers<'_>,
        observe: &mut Observe<'_>,
    ) -> Result<Option<Position>, StoreError> {
        self.forget();
        self.marks.insert(*pass.mark);
        let mut at: Option<Position> = None;
        loop {
            let page = match reader.read(&Scope::All, at.as_ref(), self.page) {
                Ok(page) => page,
                Err(ReadError::Stale(stale)) => {
                    return Err(StoreError::new(format!(
                        "a read of one state of the store was stale: {stale}"
                    )));
                }
                Err(ReadError::Store(error)) => return Err(error),
            };
            for event in page.entries.iter().filter_map(Entry::event) {
                pass.latest = pass.latest.max(event.stated.at);
                self.refold_net(reader, pass, event)?;
                self.give(event);
                pass.due.takes(event);
            }
            self.end_back();
            at = page.until.or(at);
            self.at = at;
            observe(self, &*pass.store);
            if let Some(at) = at {
                self.fold_page(reader, pass, at, !page.more, answers)?;
            }
            observe(self, &*pass.store);
            if !page.more {
                return Ok(at);
            }
        }
    }

    /// The net of the pass for one event: each group of the mark that a key which the event
    /// names finds, where no parted projection holds the key and the rows were not asked for it
    /// already ([`Pass::quiet`]). Rows written at the change of the event or after it hold it: the
    /// pass notes the group as met. Rows written before it do not hold the group as it stands: they
    /// go, and a group that the pass folded comes back with its events before the event. The keys are
    /// read again after each round that brought a group back, as in the net of the catch-up
    /// ([`Followers::rounds`]): the rows of a group that came back are gone, so no group comes back
    /// twice.
    fn refold_net(
        &mut self,
        reader: &dyn Reader,
        pass: &mut Pass<'_>,
        event: &Stored,
    ) -> Result<(), StoreError> {
        if self.parted.is_empty() {
            return Ok(());
        }
        let change = event.position.change().get();
        self.rounds(event, &mut |followers, keys| {
            let mut brought = false;
            for key in keys {
                pass.met.touches(key);
                if followers.holds(key) || pass.quiet(key, change) {
                    continue;
                }
                let mut until = u64::MAX;
                for found in found_by(reader, &*pass.store, key, change)? {
                    if found.mark != *pass.mark {
                        continue;
                    }
                    until = until.min(found.change.get());
                    if found.change.get() >= change {
                        pass.met.meets(found.group, found.change.get());
                        continue;
                    }
                    // A group with a record that the events of this one name comes back first,
                    // and its rows go with this one's.
                    let mut back = vec![found.group];
                    if let Some(group) = pass.store.group_under(pass.mark, found.group)?
                        && !followers.stands(&group)
                    {
                        let (store, mark) = (&*pass.store, pass.mark);
                        followers.bring_back_from(
                            reader,
                            store,
                            mark,
                            &group,
                            change - 1,
                            &mut back,
                        )?;
                        brought = true;
                    }
                    for run in &back {
                        if let Some(group) = pass.store.group_under(pass.mark, *run)? {
                            pass.back(&group, followers.apart(&group));
                        }
                    }
                    pass.unfold(&back)?;
                }
                // The key of an event leads on by what the log holds of it before the change.
                if until >= change && !matches!(key, Key::Event(_)) {
                    pass.quiet.insert(key.clone(), until);
                }
            }
            Ok(brought)
        })
    }

    /// Brings back parts that the pass kept, with their events up to the change `until` that it
    /// reached, and gives them, with every group that came back before one of them
    /// (`Followers::records_first`). Their rows are kept no more: they go here or, where nothing
    /// writes them again, with the last page.
    fn parts_back(
        &mut self,
        reader: &dyn Reader,
        pass: &mut Pass<'_>,
        parts: &[RunId],
        until: u64,
    ) -> Result<Vec<Group>, StoreError> {
        let mut all: Vec<RunId> = Vec::new();
        for run in parts {
            if all.contains(run) {
                continue;
            }
            let Some(part) = pass.store.group_under(pass.mark, *run)? else {
                return Err(StoreError::new(format!(
                    "the rows of the part {run} went while the pass kept them"
                )));
            };
            // The part, and what else comes back with it.
            let mut with = vec![*run];
            self.bring_back_from(reader, &*pass.store, pass.mark, &part, until, &mut with)?;
            all.extend(with);
            pass.kept -= 1;
        }
        self.end_back();
        let mut back = Vec::new();
        for run in &all {
            if let Some(group) = pass.store.group_under(pass.mark, *run)? {
                pass.back(&group, self.apart(&group));
                back.push(group);
            }
        }
        pass.unfold(&all)?;
        Ok(back)
    }

    /// Writes the groups that the pass made since it wrote last, in one call of the store and so in one
    /// commit, and forgets them then: a group stands until the store has its rows. Where the store
    /// refuses them together, it is asked for each alone, so that a group whose rows it refuses
    /// stands and blocks no other.
    fn write_made(&mut self, pass: &mut Pass<'_>) {
        let made = core::mem::take(&mut pass.made);
        pass.rows_made = 0;
        let together = made.len() > 1 && pass.store.fold(&made).is_ok();
        for folded in &made {
            if !together && let Err(error) = pass.store.fold(core::slice::from_ref(folded)) {
                pass.failed.insert(folded.group.run, error);
                continue;
            }
            self.forget_group(&folded.group);
            pass.written += 1;
            pass.settled(&folded.group);
        }
    }

    /// Folds, at the end of the page that reached `at`, each group that the pass looks at
    /// ([`Pass::looks`]), and on the last page each of all, that ended before the hold by the latest
    /// time that the pass has read, or by the hub's clock at the call where that is earlier or the
    /// page is the last, and that waits for nothing: kept where the rows of the mark
    /// hold it as it stands, written otherwise. The rows of another group that hold a run, an agent
    /// or a session of it go where the log no longer knows their position, as after a store whose
    /// log went back; other rows stand, since two groups may hold one agent, and the fold of their
    /// own group keeps them or writes them again. The groups that the page writes go to the store
    /// together, [`GROUPS_AT_ONCE`] at the most ([`Followers::write_made`]). A group waits only for
    /// its own rows that the log knows. A group whose answers fail, or whose write the store refuses, stands for the rest of
    /// the pass and blocks no other. A part is kept only with its rest, as the module doc says.
    /// Every parted projection is then given the end of the fold, whether or not a group folded
    /// (`Parted::folded`). Then the rows met that the pass has passed go, of groups that did not
    /// fold and had not ended before the hold by the hub's clock at the call: a group that had
    /// folds on a later page, and keeps its rows where they hold it. It is looked at again only
    /// where something changed it ([`Met`]). On the last page nothing waits, and the rows of each
    /// group that the pass neither wrote nor kept go, met or not: no key finds those of a group
    /// whose every event left it.
    fn fold_page(
        &mut self,
        reader: &dyn Reader,
        pass: &mut Pass<'_>,
        at: Position,
        last: bool,
        answers: &mut Answers<'_>,
    ) -> Result<(), StoreError> {
        let until = at.change().get();
        pass.waits.retain(|_, change| *change > until && !last);
        let before = match (&pass.hold, pass.latest) {
            (Some(hold), Some(latest)) if !last => pass.before.min(hold.before_at(latest)),
            _ => pass.before,
        };
        let looks = pass.looks(until, before);
        let ended = if last {
            self.ended(before)
        } else {
            self.ended_among(&looks, before)
        };
        if last {
            // Rows of no group of the log may hold an answer of a group that folds now.
            let ended = ended.iter().map(|group| group.run).collect();
            let gone = pass.of_no_group(&ended)?;
            pass.unfold(&gone)?;
        }
        let mut next = VecDeque::from(ended);
        loop {
            let Some(group) = next.pop_front() else {
                self.write_made(pass);
                // The parts of a rest that did not fold are the last of the pass.
                let left = if last { pass.left() } else { Vec::new() };
                if left.is_empty() {
                    break;
                }
                let back = self.parts_back(reader, pass, &left, until)?;
                next.extend(back);
                continue;
            };
            if pass.waits.contains_key(&group.run) || pass.failed.contains_key(&group.run) {
                continue;
            }
            let held = Held::of(&*pass.store, pass.mark, &group)?;
            if let Some(own) = &held.own
                && own.change.get() > until
                && !last
                && known(reader, own)?
            {
                let change = own.change.get();
                pass.waits.insert(group.run, change);
                (pass.wakes).extend(due::all(&group).map(|key| (change, key)));
                continue;
            }
            let mut stale = Vec::new();
            for other in &held.others {
                if !known(reader, other)? {
                    stale.push(other.group);
                }
            }
            if let Some(own) = held.own
                && own.change.get() <= until
                && stale.is_empty()
                && pass.store.group_under(pass.mark, group.run)?.as_ref() == Some(&group)
                && self.records_hold(&*pass.store, pass.mark, &group)?
                && !follows(reader, &group, &own)?
            {
                let apart = self.apart(&group);
                if apart.is_none_or(|agent| !group.agents.contains(&agent)) {
                    if let Some(agent) = apart {
                        pass.parts.entry(agent).or_default().insert(group.run);
                    }
                    self.forget_group(&group);
                    pass.kept += 1;
                    pass.settled(&group);
                    continue;
                }
                // A part of it stands, whose end leads to both on a later page.
                if !last {
                    continue;
                }
            }
            let kept: Vec<RunId> = (group.agents.iter())
                .filter_map(|agent| pass.parts.get(agent))
                .flatten()
                .copied()
                .collect();
            if !kept.is_empty() {
                // What comes back is read from the rows, which hold every group folded so far.
                self.write_made(pass);
                let back = self.parts_back(reader, pass, &kept, until)?;
                next.push_front(group);
                for part in back.into_iter().rev() {
                    next.push_front(part);
                }
                continue;
            }
            let rows = match answers(self, &group) {
                Ok(rows) => rows,
                Err(error) => {
                    pass.failed.insert(group.run, error);
                    continue;
                }
            };
            pass.unfold(&stale)?;
            // What a part leaves to its rest, it leaves as it is forgotten, so it waits for no other.
            let apart = self.apart(&group).is_some();
            let folded = self.folded_of(group, *pass.mark, at, rows)?;
            pass.rows_made += folded.rows.len();
            pass.made.push(folded);
            if apart || pass.made.len() >= GROUPS_AT_ONCE || pass.rows_made >= ROWS_AT_ONCE {
                self.write_made(pass);
            }
        }
        self.end_fold();
        if last {
            let gone = pass.of_no_group(&BTreeSet::new())?;
            return pass.unfold(&gone);
        }
        let mut passed = pass.met.passed(until);
        debug_assert!(
            passed.iter().all(|run| !pass.waits.contains_key(run)),
            "a group waits for the change of its rows, which is the change it was met with"
        );
        let keys = passed.iter().copied().map(Key::Run).collect();
        for spared in self.ended_among(&keys, pass.before) {
            if passed.remove(&spared.run) {
                pass.met.spares(&spared);
            }
        }
        pass.unfold(&passed.into_iter().collect::<Vec<_>>())
    }
}

/// The answers of a group, as [`Refolding`] gives them to both folds.
pub type GroupAnswers = dyn Fn(&Followers, &Group) -> Result<Vec<Row>, StoreError>;

/// How [`refolded_as_followed`] folds.
pub struct Refolding<'a> {
    /// The hold and the step of the fold.
    pub folding: Folding,
    /// The mark of the rows.
    pub mark: Mark,
    /// The families of the answers, whose rows are compared in the order of their lists.
    pub families: &'a [&'a str],
    /// The answers of a group.
    pub answers: &'a GroupAnswers,
}

/// The hub's clock as [`refolded_as_followed`] sets it: a time given, and no reading of the system.
struct At(Timestamp);

impl Clock for At {
    fn now(&self) -> Timestamp {
        self.0
    }
}

/// The time of the text of an event, where it states one.
fn time_of(text: &str) -> Option<Timestamp> {
    let text: serde_json::Value = serde_json::from_str(text).ok()?;
    serde_json::from_value(text.get("at")?.clone()).ok()
}

/// [`super::rebuilt_as_followed`] on the folded state: appends the texts to the store in batches
/// of `batch`, and after each catches up the projections that `make` gives with the net, removes
/// the rows of the groups that the net brought back, and folds into the first store of `rows` at
/// the hub's clock, which is the latest time that a text appended states. Then it rebuilds a
/// second set from the whole log, folding as it goes into the second store of `rows` at the time
/// of the last fold, and compares the two: the projections, the groups folded under the mark with
/// the keys of each, and the rows of each family in the order of its list. The positions of the folds may differ, and are not compared.
pub fn refolded_as_followed<S: Store>(
    store: &mut S,
    rows: [&mut dyn FoldedWrite; 2],
    make: impl Fn() -> Followers,
    texts: &[String],
    batch: NonZeroUsize,
    refolding: &Refolding<'_>,
) -> Result<(), Unequal> {
    let [kept, rebuilt_rows] = rows;
    let reader = store.reader();
    let (mut followed, mut folding) = (make(), refolding.folding.clone());
    let mut now = Timestamp::MIN;
    for texts in texts.chunks(batch.get()) {
        store.append(texts.to_vec()).map_err(Unequal::Store)?;
        now = texts
            .iter()
            .filter_map(|text| time_of(text))
            .fold(now, Timestamp::max);
        let caught = followed
            .catch_up_folded(&reader, &*kept)
            .map_err(Unequal::Store)?;
        kept.unfold(&caught.back).map_err(Unequal::Store)?;
        let folds = followed
            .fold(
                &At(now),
                &mut folding,
                &refolding.mark,
                &reader,
                &mut *kept,
                refolding.answers,
            )
            .map_err(Unequal::Store)?;
        if let Some((_, error)) = folds.failed.into_iter().next() {
            return Err(Unequal::Store(error));
        }
    }
    let mut rebuilt = make();
    let refolded = rebuilt
        .rebuild_folded(
            &reader,
            &At(now),
            &mut refolding.folding.clone(),
            &refolding.mark,
            &mut *rebuilt_rows,
            refolding.answers,
        )
        .map_err(Unequal::Store)?;
    if let Some((_, error)) = refolded.failed.into_iter().next() {
        return Err(Unequal::Store(error));
    }
    let differs = followed.differs(&rebuilt);
    if !differs.is_empty() {
        return Err(Unequal::Projections(differs));
    }
    match rows_differ(&*kept, &*rebuilt_rows, refolding).map_err(Unequal::Store)? {
        Some(differs) => Err(Unequal::Rows(differs)),
        None => Ok(()),
    }
}

/// Every row of a family under a mark, in the order of its list.
fn every_row(rows: &dyn FoldedRead, mark: &Mark, family: &str) -> Result<Vec<Row>, StoreError> {
    let (mut every, all) = (Vec::new(), Narrow::default());
    loop {
        let after: Option<Place> = every.last().map(|row: &Row| row.place);
        let page = rows.page(mark, family, Order::OldestFirst, after, &all, PAGE)?;
        if page.is_empty() {
            return Ok(every);
        }
        every.extend(page);
    }
}

/// The first difference between the rows kept up and those rebuilt, under the mark, or `None`.
fn rows_differ(
    kept: &dyn FoldedRead,
    rebuilt: &dyn FoldedRead,
    refolding: &Refolding<'_>,
) -> Result<Option<String>, StoreError> {
    let mark = &refolding.mark;
    let groups = |rows: &dyn FoldedRead| -> Result<Vec<RunId>, StoreError> {
        Ok(rows
            .folded()?
            .into_iter()
            .filter(|at| at.mark == *mark)
            .map(|at| at.group)
            .collect())
    };
    let (one, other) = (groups(kept)?, groups(rebuilt)?);
    if one != other {
        return Ok(Some(format!(
            "the groups folded are {one:?} kept up and {other:?} rebuilt"
        )));
    }
    for run in one {
        let (one, other) = (
            kept.group_under(mark, run)?,
            rebuilt.group_under(mark, run)?,
        );
        if one != other {
            return Ok(Some(format!(
                "the group of {run} is {one:?} kept up and {other:?} rebuilt"
            )));
        }
    }
    for family in refolding.families {
        let (one, other) = (
            every_row(kept, mark, family)?,
            every_row(rebuilt, mark, family)?,
        );
        if one != other {
            let first = one.iter().zip(&other).position(|(one, other)| one != other);
            let at = first.unwrap_or(one.len().min(other.len()));
            return Ok(Some(format!(
                "the family {family} holds {} rows kept up and {} rebuilt, and row {at} is {:?} kept up and {:?} rebuilt",
                one.len(),
                other.len(),
                one.get(at),
                other.get(at)
            )));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
