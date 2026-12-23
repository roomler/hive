//! The projection framework: every projection of the daemon follows the log in one pass, keeps
//! one cursor with the others, and can be dropped and rebuilt, all of them or one alone.
//!
//! A projection is the contract's `Projection`, unchanged: it names the kinds it reads, and it is
//! a fold that reads no clock and does no I/O. What the framework asks of its type besides is
//! `PartialEq + Debug + Send + 'static`, so that a rebuilt projection is compared with the one
//! that was kept up, whole ([`rebuilt_as_followed`]), and so that the daemon reads it by its type
//! ([`Followers::get`]).
//!
//! One pass reads each page of the log once and gives each event to every projection: one read
//! and one parse of an event for them all, where a pass of `contract::catch_up` for each would
//! read the page once for each. The rules of an event that comes again are those of the contract:
//! an event that comes again goes to `Projection::replace`, and a projection that cannot take it
//! in place is rebuilt alone, up to the cursor of the others, so the cursors stay one. A rebuild
//! through a reader that sees one state of the store (`sqlite::Pinned`) meets no event that comes
//! again, so it keeps no set of the ids it took.
//!
//! A pass that fails in its middle has given some events and not others, so where the store
//! fails, every projection is reset and the position dropped: the next call rebuilds them all,
//! and no event is taken twice.
//!
//! A projection added with [`Followers::add_parted`] parts its state by group as well
//! ([`Parted`]): the framework folds the groups that ended past the hold ([`Followers::fold`]),
//! gives each the end of every fold, whether or not a group folded, so that it forgets what it
//! holds of no group and no longer needs ([`Parted::folded`]), and brings a group back from the
//! log by run and by session ([`Followers::bring_back`], [`Followers::back`], and the net of
//! [`Followers::catch_up_folded`]), as `super::fold` says. A
//! rebuild of them all folds as it goes ([`Followers::rebuild_folded`]), so that it never holds
//! every group of the log in memory, and [`refolded_as_followed`] holds it to the projections and
//! the rows kept up.

use core::any::Any;
use core::fmt::{self, Debug};
use core::num::NonZeroUsize;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::clock::Clock;
use hive_core::id::RunId;
use hive_core::time::Timestamp;

use super::fold::{
    Folded, FoldedAt, FoldedRead, FoldedWrite, Folding, Group, Key, Mark, Parted, RECORDS, Row,
    record_key,
};
use crate::contract::projection::MOST_PASSES;
use crate::contract::{
    Entry, Position, Projection, ReadError, Reader, Scope, Store, StoreError, Stored,
};
use crate::sqlite::Pinned;

mod refold;

pub use refold::{GroupAnswers, Refolded, Refolding, refolded_as_followed};

/// A round of a net for one event: it takes the keys that no earlier round took, and says
/// whether it gave a group's events to the projections.
type Round<'a> = dyn FnMut(&mut Followers, &[Key]) -> Result<bool, StoreError> + 'a;

/// How many events one read of a pass asks for.
const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("512 is not zero");

/// A projection that the framework follows: any `Projection` whose state can be compared and
/// shown.
pub trait Followed: Projection + Send {
    /// The projection, to be read by its type.
    fn as_any(&self) -> &dyn Any;
    /// The projection, to be changed by its type.
    fn as_any_mut(&mut self) -> &mut dyn Any;
    /// Whether another followed projection is this one with the same state.
    fn same_as(&self, other: &dyn Followed) -> bool;
    /// Its state, written out, for the message of a difference.
    fn shown(&self) -> String;
}

impl<P> Followed for P
where
    P: Projection + PartialEq + Debug + Send + 'static,
{
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn same_as(&self, other: &dyn Followed) -> bool {
        other
            .as_any()
            .downcast_ref::<P>()
            .is_some_and(|other| other == self)
    }

    fn shown(&self) -> String {
        format!("{self:#?}")
    }
}

/// How the framework reaches the [`Parted`] of a projection that it keeps as [`Followed`].
#[derive(Clone, Copy)]
struct Reach {
    /// Its place among the projections.
    index: usize,
    /// Its `Parted`, to be read.
    shared: fn(&dyn Followed) -> Option<&dyn Parted>,
    /// Its `Parted`, to be changed.
    mutable: fn(&mut dyn Followed) -> Option<&mut dyn Parted>,
}

/// The [`Parted`] of a projection of the type `P`.
fn parted_of<P: Parted + 'static>(kept: &dyn Followed) -> Option<&dyn Parted> {
    kept.as_any()
        .downcast_ref::<P>()
        .map(|parted| parted as &dyn Parted)
}

/// The [`Parted`] of a projection of the type `P`, to be changed.
fn parted_mut_of<P: Parted + 'static>(kept: &mut dyn Followed) -> Option<&mut dyn Parted> {
    kept.as_any_mut()
        .downcast_mut::<P>()
        .map(|parted| parted as &mut dyn Parted)
}

/// What a fold did ([`Followers::fold`]): the groups that it folded, and those whose answers failed
/// or whose write the store refused, which stand and are tried again at the next fold, each alone.
#[derive(Debug, Default)]
pub struct Folds {
    /// The groups folded, by the run that names each.
    pub folded: Vec<RunId>,
    /// The groups whose answers or write failed, each with its error.
    pub failed: Vec<(RunId, StoreError)>,
}

/// What [`Followers::catch_up_folded`] reached: the position, and the groups that its net brought
/// back or found in memory, whose rows the caller removes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Caught {
    /// The position reached.
    pub at: Option<Position>,
    /// The groups brought back, and those found standing while their rows stayed, by the run that
    /// names each.
    pub back: Vec<RunId>,
}

/// The projections of a daemon, and the position up to which they took the log.
pub struct Followers {
    kept: Vec<Box<dyn Followed>>,
    /// The projections that part their state by group.
    parted: Vec<Reach>,
    at: Option<Position>,
    /// The marks under which they folded since they last took the log from its start
    /// ([`Followers::counts`]).
    marks: BTreeSet<Mark>,
    /// How many events one read of a pass asks for.
    page: NonZeroUsize,
}

/// A projection whose name another holds already.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Twice(pub &'static str);

/// A projection that differs between the one kept up and the one rebuilt.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Differs {
    /// The name of the projection.
    pub name: &'static str,
    /// Its state, kept up, or `missing`.
    pub followed: String,
    /// Its state, rebuilt, or `missing`.
    pub rebuilt: String,
}

/// Why a rebuild is not what was kept up.
#[derive(Debug)]
pub enum Unequal {
    /// The store failed.
    Store(StoreError),
    /// These projections differ.
    Projections(Vec<Differs>),
    /// The folded rows differ, as this says ([`refolded_as_followed`]).
    Rows(String),
}

impl fmt::Display for Unequal {
    /// The error of the store, or the name of each projection that differs with the first line
    /// of its state that differs, since a whole state can run to megabytes.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Store(error) => fmt::Display::fmt(error, f),
            Self::Projections(differs) => {
                f.write_str("a projection rebuilt from the log is not the one kept up")?;
                for differs in differs {
                    let (line, followed, rebuilt) = parted(&differs.followed, &differs.rebuilt);
                    write!(
                        f,
                        "; {}: line {line} of its state is `{followed}` kept up and `{rebuilt}` rebuilt",
                        differs.name
                    )?;
                }
                Ok(())
            }
            Self::Rows(differs) => write!(
                f,
                "the folded rows rebuilt from the log are not those kept up: {differs}"
            ),
        }
    }
}

impl std::error::Error for Unequal {}

/// The first line at which two texts part, counted from 1, with that line of each, or `nothing`
/// where one text ends there.
fn parted<'a>(one: &'a str, other: &'a str) -> (usize, &'a str, &'a str) {
    let (mut ones, mut others) = (one.lines(), other.lines());
    let mut line = 1;
    loop {
        match (ones.next(), others.next()) {
            (Some(one), Some(other)) if one == other => line += 1,
            (one, other) => return (line, one.unwrap_or("nothing"), other.unwrap_or("nothing")),
        }
    }
}

impl Default for Followers {
    fn default() -> Self {
        Self {
            kept: Vec::new(),
            parted: Vec::new(),
            at: None,
            marks: BTreeSet::new(),
            page: PAGE,
        }
    }
}

impl Debug for Followers {
    /// The names of the projections and their position, without their states.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Followers")
            .field("names", &self.names())
            .field("at", &self.at)
            .finish()
    }
}

impl Followers {
    /// No projection, and no position.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a projection, in its state before the first event. Its name is unique among them.
    /// Where the others took part of the log already, every projection is reset, and the next
    /// call rebuilds them all.
    pub fn add<P>(&mut self, projection: P) -> Result<(), Twice>
    where
        P: Projection + PartialEq + Debug + Send + 'static,
    {
        let name = projection.name();
        if self.kept.iter().any(|kept| kept.name() == name) {
            return Err(Twice(name));
        }
        self.kept.push(Box::new(projection));
        if self.at.is_some() {
            self.forget();
        }
        Ok(())
    }

    /// [`Followers::add`] for a projection that parts its state by group: the fold forgets its
    /// groups, and a bring-back gives it their events again. A rebuild from the whole log gives it
    /// every group again, and the next fold folds those that ended past the hold.
    pub fn add_parted<P>(&mut self, projection: P) -> Result<(), Twice>
    where
        P: Projection + Parted + PartialEq + Debug + Send + 'static,
    {
        self.add(projection)?;
        self.parted.push(Reach {
            index: self.kept.len() - 1,
            shared: parted_of::<P>,
            mutable: parted_mut_of::<P>,
        });
        Ok(())
    }

    /// The name and the version of each projection, for the mark of the rows.
    pub fn versions(&self) -> Vec<(&'static str, u32)> {
        self.kept
            .iter()
            .map(|kept| (kept.name(), kept.version()))
            .collect()
    }

    /// The groups that ended before `before`, as the parted projections name them, each once, in
    /// the order in which they name them: a part before the group that it is of.
    pub fn ended(&self, before: Timestamp) -> Vec<Group> {
        self.named(|parted| parted.ended(before))
    }

    /// The groups of [`Followers::ended`] of the runs and the sessions of `keys`, and maybe others
    /// ([`Parted::ended_among`]). Nothing is looked at where no key is given.
    fn ended_among(&self, keys: &BTreeSet<Key>, before: Timestamp) -> Vec<Group> {
        if keys.is_empty() {
            return Vec::new();
        }
        self.named(|parted| parted.ended_among(keys, before))
    }

    /// The groups that the parted projections name, each once.
    fn named(&self, names: impl Fn(&dyn Parted) -> Vec<Group>) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        let mut places: BTreeMap<RunId, usize> = BTreeMap::new();
        for parted in self.parted_ones() {
            for group in names(parted) {
                match places.get(&group.run).and_then(|at| groups.get_mut(*at)) {
                    Some(held) => held.join(group),
                    None => {
                        places.insert(group.run, groups.len());
                        groups.push(group);
                    }
                }
            }
        }
        groups
    }

    /// Whether a parted projection holds a run, an agent, a session or a harness id.
    pub fn holds(&self, key: &Key) -> bool {
        self.parted_ones().any(|parted| parted.holds(key))
    }

    /// Makes every parted projection forget a group.
    pub fn forget_group(&mut self, group: &Group) {
        for reach in &self.parted {
            if let Some(kept) = self.kept.get_mut(reach.index)
                && let Some(parted) = (reach.mutable)(kept.as_mut())
            {
                parted.forget(group);
            }
        }
    }

    /// The record that each parted projection keeps of a group, with the name of the projection.
    fn records(&self, group: &Group) -> Vec<(&'static str, String)> {
        self.parted
            .iter()
            .filter_map(|reach| {
                let kept = self.kept.get(reach.index)?;
                let record = (reach.shared)(kept.as_ref())?.record(group)?;
                Some((kept.name(), record))
            })
            .collect()
    }

    /// Whether the rows of a group under `mark` hold the record that each parted projection keeps
    /// of it now, and no other.
    fn records_hold(
        &self,
        folded: &dyn FoldedRead,
        mark: &Mark,
        group: &Group,
    ) -> Result<bool, StoreError> {
        for reach in &self.parted {
            let Some(kept) = self.kept.get(reach.index) else {
                continue;
            };
            let now = (reach.shared)(kept.as_ref()).and_then(|parted| parted.record(group));
            let key = record_key(kept.name(), group.run);
            let held = folded.row(mark, RECORDS, &key)?.and_then(|row| row.data);
            if held != now {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// A group as it folds under `mark` at `at`: its answers and the record that each parted
    /// projection keeps of it. It holds no key of an event: the key of an event finds the group by
    /// the run and the session at which the log held the event ([`found_by`]), which the keys of
    /// the group hold.
    fn folded_of(
        &self,
        group: Group,
        mark: Mark,
        at: Position,
        mut rows: Vec<Row>,
    ) -> Result<Folded, StoreError> {
        let records = self.records(&group);
        rows.extend(
            records
                .into_iter()
                .map(|(name, record)| Row::record(name, group.run, record)),
        );
        Ok(Folded {
            group,
            mark,
            at,
            rows,
        })
    }

    /// Brings back a group that `folded` holds under `mark`, at changes up to `until`: by the
    /// records that the parted projections kept of it and its own events, those of its sessions
    /// and those of its runs that name no session or one of its own, where it has any record, and
    /// by the events of its runs and its sessions otherwise, after the groups with a record that
    /// those events name, which go to `back` (`Followers::records_first`). A record that a
    /// projection cannot take back is an error.
    fn bring_back_from(
        &mut self,
        reader: &dyn Reader,
        folded: &dyn FoldedRead,
        mark: &Mark,
        group: &Group,
        until: u64,
        back: &mut Vec<RunId>,
    ) -> Result<(), StoreError> {
        let records = self.records_in(folded, mark, group)?;
        if records.is_empty() {
            self.records_first(reader, folded, mark, group, until, back)?;
            return self.bring_back_to(reader, group, Through::All, until);
        }
        for (reach, record) in records {
            if let Some(kept) = self.kept.get_mut(reach.index)
                && let Some(parted) = (reach.mutable)(kept.as_mut())
            {
                parted.take_back(group, &record)?;
            }
        }
        self.bring_back_to(reader, group, Through::Own, until)
    }

    /// The record that each parted projection kept of a group under `mark`, where `folded` holds
    /// one.
    fn records_in(
        &self,
        folded: &dyn FoldedRead,
        mark: &Mark,
        group: &Group,
    ) -> Result<Vec<(Reach, String)>, StoreError> {
        let mut records = Vec::new();
        for reach in &self.parted {
            let Some(kept) = self.kept.get(reach.index) else {
                continue;
            };
            let key = record_key(kept.name(), group.run);
            if let Some(data) = folded.row(mark, RECORDS, &key)?.and_then(|row| row.data) {
                records.push((*reach, data));
            }
        }
        Ok(records)
    }

    /// Before a group without a record comes back by its events, such as a part, brings back
    /// each group with a record under `mark` that the envelopes of those events name, such as the
    /// run and the agent that the part is of, and lists it in `back`: the events of a part would
    /// otherwise make what it is of stand in memory without its record, and that group would
    /// never come back. A group without a record is not brought back here, so a group comes back
    /// for no key that its own events alone name, as before.
    fn records_first(
        &mut self,
        reader: &dyn Reader,
        folded: &dyn FoldedRead,
        mark: &Mark,
        group: &Group,
        until: u64,
        back: &mut Vec<RunId>,
    ) -> Result<(), StoreError> {
        let mut named = BTreeSet::new();
        events_of(
            reader,
            group,
            Through::All,
            until,
            self.page,
            &mut |event| {
                named.extend(stated_keys(event));
            },
        )?;
        for key in named {
            if self.holds(&key) {
                continue;
            }
            for found in folded.found(&key)? {
                if found.mark != *mark || found.change.get() > until || back.contains(&found.group)
                {
                    continue;
                }
                let Some(other) = folded.group_under(mark, found.group)? else {
                    continue;
                };
                if self.stands(&other) || self.records_in(folded, mark, &other)?.is_empty() {
                    continue;
                }
                back.push(found.group);
                self.bring_back_from(reader, folded, mark, &other, until, back)?;
            }
        }
        Ok(())
    }

    /// Gives every parted projection the end of a fold (`Parted::folded`).
    fn end_fold(&mut self) {
        for reach in &self.parted {
            if let Some(kept) = self.kept.get_mut(reach.index)
                && let Some(parted) = (reach.mutable)(kept.as_mut())
            {
                parted.folded();
            }
        }
    }

    /// Folds the groups that ended before the hold, by the hub's clock, group by group, and gives
    /// what became of them. For each group, `answers` gives its rows from the projections as they
    /// hold it, the fold adds the record that each parted projection keeps of it, and the store
    /// writes them with the keys of the group under `mark` in a unit of its own, and only then
    /// does every parted projection forget the group. The groups fold in the order in which the
    /// projection that names them gives them, a part before the group that it is of, so that a
    /// record counts the parts that fold beside it. So the answers of one group alone are in
    /// memory at a time. A group whose answers fail, or whose write the store refuses, stands and
    /// blocks no other: the next fold tries it again. At the end, whether or not a group folded,
    /// every parted projection forgets what it holds of no group and no longer needs
    /// ([`Parted::folded`]), so that its memory stays bounded where no group folds. Where a read
    /// fails, the groups written before it stay folded, that group and those after it stand, and
    /// the error is given before that end, which the next fold gives. The caller runs no catch-up
    /// between its read of the projections and this call.
    pub fn fold(
        &mut self,
        clock: &dyn Clock,
        folding: &mut Folding,
        mark: &Mark,
        reader: &dyn Reader,
        store: &mut dyn FoldedWrite,
        answers: impl FnMut(&Self, &Group) -> Result<Vec<Row>, StoreError>,
    ) -> Result<Folds, StoreError> {
        let ended = self.ended(folding.before_at(clock.now()));
        self.fold_given(clock, folding, (mark, reader), store, ended, answers)
    }

    /// [`Followers::fold`] of the groups that the caller gives, in their order, in place of those
    /// that the parted projections name: for a caller that found the groups that ended once and
    /// folds them over several calls, each a bounded hold of the projections, reading again
    /// before each call, with no catch-up in between, whether each of its groups still ended
    /// before the hold as the parted projections name it, and how. The fold refuses a group that
    /// no parted projection holds a run or a session of, one that folded already among them: it
    /// goes to [`Folds::failed`], and nothing of it is written or forgotten, so its rows stay as
    /// they were. Whether a group that stands still ended, and in which shape, is the caller's
    /// duty alone: a group given that no longer ended folds all the same, with no event lost, as
    /// its next event brings it back, and a session that joined it after the caller's read stays
    /// in memory. Where no group is given, the call is the end of a fold, which bounds the memory
    /// of the projections as a fold does where nothing folds. The fold of a group reads nothing of
    /// the log, since its rows hold no key of an event, and the reader stays in the call as its
    /// callers give it.
    pub fn fold_given(
        &mut self,
        clock: &dyn Clock,
        folding: &mut Folding,
        (mark, _reader): (&Mark, &dyn Reader),
        store: &mut dyn FoldedWrite,
        groups: Vec<Group>,
        mut answers: impl FnMut(&Self, &Group) -> Result<Vec<Row>, StoreError>,
    ) -> Result<Folds, StoreError> {
        let now = clock.now();
        let mut folds = Folds::default();
        let Some(at) = self.at else {
            self.end_fold();
            folding.folded(now);
            return Ok(folds);
        };
        self.marks.insert(*mark);
        for group in groups {
            if !self.stands(&group) {
                let error = StoreError::new("the group stands in no projection, and is not folded");
                folds.failed.push((group.run, error));
                continue;
            }
            let rows = match answers(self, &group) {
                Ok(rows) => rows,
                Err(error) => {
                    folds.failed.push((group.run, error));
                    continue;
                }
            };
            let run = group.run;
            let folded = self.folded_of(group, *mark, at, rows)?;
            if let Err(error) = store.fold(core::slice::from_ref(&folded)) {
                folds.failed.push((run, error));
                continue;
            }
            self.forget_group(&folded.group);
            folds.folded.push(run);
        }
        self.end_fold();
        folding.folded(now);
        Ok(folds)
    }

    /// Brings a group back from the log: every parted projection takes the events of each run of
    /// the group by `Scope::Run` and of each session by `Scope::Session`, up to the position of the
    /// projections and each id once. Their order does not matter, since a projection is a fold
    /// over a set. A group of which a parted projection holds a run or a session stands, and is
    /// not brought back again. Where the store fails, every projection is left reset.
    pub fn bring_back(&mut self, reader: &dyn Reader, group: &Group) -> Result<(), StoreError> {
        let Some(at) = self.at else {
            return Ok(());
        };
        if self.stands(group) {
            return Ok(());
        }
        let back = self.bring_back_to(reader, group, Through::All, at.change().get());
        self.or_forget(back)
    }

    /// Whether a parted projection holds a run or a session of a group: the group stands.
    fn stands(&self, group: &Group) -> bool {
        let runs = group.runs.iter().map(|run| Key::Run(*run));
        let sessions = group.sessions.iter().map(|session| Key::Session(*session));
        runs.chain(sessions).any(|key| self.holds(&key))
    }

    /// Brings back each group that a key finds folded, where no parted projection holds the key,
    /// and gives the groups brought back, whose rows the caller removes once they stand in memory.
    /// A group that stands already, whose rows stayed, is given and not brought back again.
    /// The hub calls it with what an input names, before it observes the input again. Where the
    /// store fails, every projection is left reset.
    pub fn back(
        &mut self,
        reader: &dyn Reader,
        folded: &dyn FoldedRead,
        keys: &[Key],
    ) -> Result<Vec<RunId>, StoreError> {
        let Some(at) = self.at else {
            return Ok(Vec::new());
        };
        let mut back = Vec::new();
        let brought = self.back_to(reader, folded, keys, at.change().get(), &mut back);
        self.or_forget(brought).map(|_| back)
    }

    /// [`Followers::catch_up`] with the net of the fold: an event whose run, agent or session, or
    /// a key that a parted projection says that it names ([`Parted::names`]), no parted projection
    /// holds, where the keys find its group folded at an earlier change, brings the group back
    /// before it is applied, whatever wrote it. After a group comes back, the keys of the event
    /// are read again over what memory then holds, until no group comes back. A parted projection
    /// that cannot take an event in place is rebuilt with every other parted one from the whole
    /// log, so that none holds a group that another forgot. A rebuild from the whole log, there,
    /// at a first call or after a position that the store no longer knows, brings every folded
    /// group back into memory, and gives each in `back` for its rows to go. Where the store
    /// fails, every projection is left reset.
    pub fn catch_up_folded(
        &mut self,
        reader: &dyn Reader,
        folded: &dyn FoldedRead,
    ) -> Result<Caught, StoreError> {
        self.catch_up_folded_then(reader, folded, |_, back| Ok(back))
    }

    /// [`Followers::catch_up_folded`] for a caller that brings back more with the groups that the
    /// net brought back, such as the parts of each: `then` takes the groups brought back and gives
    /// every group back, those first, and only then does every parted projection hear the end of
    /// the bring-back (`Parted::back_ended`), once. `catch_up_folded` is this with nothing more
    /// brought back. Where the store fails, every projection is left reset and hears no end.
    pub fn catch_up_folded_then(
        &mut self,
        reader: &dyn Reader,
        folded: &dyn FoldedRead,
        then: impl FnOnce(&mut Self, Vec<RunId>) -> Result<Vec<RunId>, StoreError>,
    ) -> Result<Caught, StoreError> {
        let mut back = Vec::new();
        let caught_up = self.follow_with(reader, Some(folded), &mut back);
        let at = self.or_forget(caught_up)?;
        let all = then(self, back);
        let back = self.or_forget(all)?;
        self.end_back();
        Ok(Caught { at, back })
    }

    /// Gives every parted projection the end of a bring-back (`Parted::back_ended`): for a caller
    /// that brought groups back by their keys (`Followers::back`), once it has brought back what
    /// comes back with them.
    pub fn end_back(&mut self) {
        for reach in &self.parted {
            if let Some(kept) = self.kept.get_mut(reach.index)
                && let Some(parted) = (reach.mutable)(kept.as_mut())
            {
                parted.back_ended();
            }
        }
    }

    /// The projection of a type, where one was added.
    pub fn get<P: Any>(&self) -> Option<&P> {
        self.kept
            .iter()
            .find_map(|kept| kept.as_any().downcast_ref::<P>())
    }

    /// The position up to which every projection took the log: `None` before a first pass, for a
    /// store that holds nothing, and after a call that failed.
    pub fn at(&self) -> Option<&Position> {
        self.at.as_ref()
    }

    /// The names of the projections, in the order they were added.
    pub fn names(&self) -> Vec<&'static str> {
        self.kept.iter().map(|kept| kept.name()).collect()
    }

    /// Drops the state of every projection and takes the whole log in one pass, and gives the
    /// position reached. A store that changes under each of `MOST_PASSES` passes gives an error.
    /// Where the store fails, every projection is left reset.
    pub fn rebuild(&mut self, reader: &dyn Reader) -> Result<Option<Position>, StoreError> {
        let rebuilt = self.pass_every(reader);
        self.or_forget(rebuilt)
    }

    /// [`Followers::rebuild`] through a reader that sees one state of the store. Each id holds one
    /// event in that state, which a pass meets once, so no event comes again within the pass, the
    /// pass keeps no set of the ids it took, and it never starts again: its memory is that of the
    /// projections alone, however long the log.
    pub fn rebuild_pinned(&mut self, pinned: &Pinned) -> Result<Option<Position>, StoreError> {
        let rebuilt = self.pass_once(pinned);
        self.or_forget(rebuilt)
    }

    /// Takes what came after the position of the projections, and gives the position reached. A
    /// position that the store no longer knows rebuilds them all, and a projection that cannot
    /// take an event in place is rebuilt alone, up to the new position. With no position yet, it
    /// is [`Followers::rebuild`]. Where the store fails, every projection is left reset.
    pub fn catch_up(&mut self, reader: &dyn Reader) -> Result<Option<Position>, StoreError> {
        let caught_up = self.follow(reader);
        self.or_forget(caught_up)
    }

    /// Drops the state of one projection and takes the log up to the position of the others. A
    /// parted projection is never rebuilt alone: naming one rebuilds every parted one, so that
    /// none holds a group that another forgot. Where the store fails, every projection is left
    /// reset.
    pub fn rebuild_one(&mut self, name: &str, reader: &dyn Reader) -> Result<(), StoreError> {
        let Some(index) = self.kept.iter().position(|kept| kept.name() == name) else {
            return Err(StoreError::new(format!(
                "no projection is named {name}, so none was rebuilt; the projections are {:?}",
                self.names()
            )));
        };
        let rebuilt = if self.parted.iter().any(|reach| reach.index == index) {
            let parted: Vec<usize> = self.parted.iter().map(|reach| reach.index).collect();
            parted
                .into_iter()
                .try_for_each(|index| self.rebuild_to(index, reader))
        } else {
            self.rebuild_to(index, reader)
        };
        self.or_forget(rebuilt)
    }

    /// The projections that differ between these and `other`, by name: each that the two hold in
    /// two states, and each that only one of them holds.
    pub fn differs(&self, other: &Self) -> Vec<Differs> {
        let mut differs = Vec::new();
        for kept in &self.kept {
            let theirs = other
                .kept
                .iter()
                .find(|theirs| theirs.name() == kept.name());
            if !theirs.is_some_and(|theirs| kept.same_as(theirs.as_ref())) {
                differs.push(Differs {
                    name: kept.name(),
                    followed: kept.shown(),
                    rebuilt: theirs.map_or_else(|| "missing".to_owned(), |theirs| theirs.shown()),
                });
            }
        }
        for theirs in &other.kept {
            if !self.kept.iter().any(|kept| kept.name() == theirs.name()) {
                differs.push(Differs {
                    name: theirs.name(),
                    followed: "missing".to_owned(),
                    rebuilt: theirs.shown(),
                });
            }
        }
        differs
    }

    /// Reads through pages of `page` events, for a test that cuts the log at every event.
    #[cfg(test)]
    fn in_pages(mut self, page: NonZeroUsize) -> Self {
        self.page = page;
        self
    }

    /// Resets every projection and drops the position, so that the next call rebuilds them all.
    fn forget(&mut self) {
        for kept in &mut self.kept {
            kept.reset();
        }
        self.at = None;
        self.marks.clear();
    }

    /// What a call gave. Where it failed, every projection is forgotten: a pass that failed may
    /// have given an event to some projections and not to others, or some of its pages and not
    /// the rest, and a position kept over such a state would give those events again.
    fn or_forget<T>(&mut self, done: Result<T, StoreError>) -> Result<T, StoreError> {
        if done.is_err() {
            self.forget();
        }
        done
    }

    /// The rule of the contract's `rebuild` for every projection at once: a pass from the
    /// beginning, started again where a read says that its position is stale, and an error after
    /// `MOST_PASSES` passes. Where the store changes between two pages, an event of an id that the
    /// pass took comes again, and a projection that cannot take it in place is rebuilt alone after
    /// the pass, up to its position.
    fn pass_every(&mut self, reader: &dyn Reader) -> Result<Option<Position>, StoreError> {
        'pass: for _ in 0..MOST_PASSES {
            self.forget();
            let mut taken = BTreeSet::new();
            let mut alone = BTreeSet::new();
            let mut at: Option<Position> = None;
            loop {
                let page = match reader.read(&Scope::All, at.as_ref(), self.page) {
                    Ok(page) => page,
                    Err(ReadError::Stale(_)) => continue 'pass,
                    Err(ReadError::Store(error)) => return Err(error),
                };
                for event in page.entries.iter().filter_map(Entry::event) {
                    // An event comes again within the pass only where the pass took its id: one
                    // whose earlier position was left before the pass passed it is new to it.
                    let first = taken.insert(event.event.id());
                    self.give(event, event.again && !first, &mut alone);
                }
                at = page.until.or(at);
                if !page.more {
                    break;
                }
            }
            self.at = at;
            for index in alone {
                self.rebuild_to(index, reader)?;
            }
            return Ok(self.at);
        }
        Err(StoreError::new(format!(
            "the store changed under each of {MOST_PASSES} passes of a rebuild of every projection"
        )))
    }

    /// One pass from the beginning through a reader that sees one state of the store, in which
    /// no event comes again: a read after a position gives an id once, at its one change in that
    /// state, which the pass never met before.
    fn pass_once(&mut self, reader: &dyn Reader) -> Result<Option<Position>, StoreError> {
        self.forget();
        let mut alone = BTreeSet::new();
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
                self.give(event, false, &mut alone);
            }
            at = page.until.or(at);
            if !page.more {
                self.at = at;
                return Ok(at);
            }
        }
    }

    /// The rule of the contract's `catch_up` for every projection at once, with one cursor: an
    /// event that comes again goes to `Projection::replace`, and a projection that cannot take it
    /// in place is rebuilt alone after the pass, up to the position of the others.
    fn follow(&mut self, reader: &dyn Reader) -> Result<Option<Position>, StoreError> {
        self.follow_with(reader, None, &mut Vec::new())
    }

    /// [`Followers::follow`], with the net of the fold where `net` gives the folded rows: the
    /// groups that it brings back go to `back`. A pass that rebuilds the parted projections from
    /// the whole log brings every folded group back into memory, so each goes to `back` too, for
    /// its rows to go: no group stands both in memory and in the rows.
    fn follow_with(
        &mut self,
        reader: &dyn Reader,
        net: Option<&dyn FoldedRead>,
        back: &mut Vec<RunId>,
    ) -> Result<Option<Position>, StoreError> {
        let Some(mut at) = self.at else {
            return self.pass_every_back(reader, net, back);
        };
        let mut alone = BTreeSet::new();
        loop {
            let page = match reader.read(&Scope::All, Some(&at), self.page) {
                Ok(page) => page,
                Err(ReadError::Stale(_)) => return self.pass_every_back(reader, net, back),
                Err(ReadError::Store(error)) => return Err(error),
            };
            for event in page.entries.iter().filter_map(Entry::event) {
                if let Some(folded) = net {
                    self.net(reader, folded, event, back)?;
                }
                self.give(event, event.again, &mut alone);
            }
            if let Some(until) = page.until {
                at = until;
            }
            if !page.more {
                break;
            }
        }
        self.at = Some(at);
        let whole = self.parted.iter().any(|reach| alone.contains(&reach.index));
        if whole {
            alone.extend(self.parted.iter().map(|reach| reach.index));
        }
        for index in alone {
            self.rebuild_to(index, reader)?;
        }
        if whole && let Some(folded) = net {
            every_folded(folded, back)?;
        }
        Ok(self.at)
    }

    /// [`Followers::pass_every`], after which every folded group that `net` gives stands in
    /// memory again and goes to `back`.
    fn pass_every_back(
        &mut self,
        reader: &dyn Reader,
        net: Option<&dyn FoldedRead>,
        back: &mut Vec<RunId>,
    ) -> Result<Option<Position>, StoreError> {
        let _r = crate::probe::rebuilding("hub", "all of them");
        let at = self.pass_every(reader)?;
        if let Some(folded) = net
            && !self.parted.is_empty()
        {
            every_folded(folded, back)?;
        }
        Ok(at)
    }

    /// The parted projections.
    fn parted_ones(&self) -> impl Iterator<Item = &dyn Parted> {
        self.parted.iter().filter_map(|reach| {
            self.kept
                .get(reach.index)
                .and_then(|kept| (reach.shared)(kept.as_ref()))
        })
    }

    /// The net of the fold for one event: brings back the group of each run, agent and session
    /// that the event names in its envelope, and of each key that a parted projection says that it
    /// names, where no parted projection holds it and the keys find it folded at an earlier change,
    /// with its events before the event's change. What a projection says that an event names may
    /// lean on what a group brought back holds, such as the lineage that the report of a session
    /// states, so the keys are read again after each round that brought a group back
    /// ([`Followers::rounds`]).
    fn net(
        &mut self,
        reader: &dyn Reader,
        folded: &dyn FoldedRead,
        event: &Stored,
        back: &mut Vec<RunId>,
    ) -> Result<(), StoreError> {
        if self.parted.is_empty() {
            return Ok(());
        }
        let before = event.position.change().get() - 1;
        self.rounds(event, &mut |followers, keys| {
            followers.back_to(reader, folded, keys, before, back)
        })
    }

    /// The keys that an event names over what memory holds now: the run, the agent and the
    /// session of its envelope, each key that a parted projection says that it names, and its own
    /// id where it comes again, whose key finds the groups that held it ([`found_by`]).
    fn keys_of(&self, event: &Stored) -> Vec<Key> {
        let mut named = stated_keys(event);
        for parted in self.parted_ones() {
            named.extend(parted.names(event));
        }
        if event.again {
            named.push(Key::Event(event.event.id()));
        }
        named
    }

    /// The rounds of a net for one event: `round` takes the keys that the event names and that no
    /// earlier round took, and says whether it gave a group's events to the projections. After
    /// such a round the keys are read again over what memory then holds, and the rounds end where
    /// one brings no group back or no key is new. A key that a round took gives nothing again,
    /// since the net forgets nothing: a key held stays held, and a group that a round found stands
    /// in memory or is passed over for its change. Each round but the last brings a group back,
    /// and no group comes back twice, so the rounds are at most one more than the groups, the parts
    /// and the records on disk.
    fn rounds(&mut self, event: &Stored, round: &mut Round<'_>) -> Result<(), StoreError> {
        let mut taken = BTreeSet::new();
        loop {
            let keys: Vec<Key> = self
                .keys_of(event)
                .into_iter()
                .filter(|key| taken.insert(key.clone()))
                .collect();
            if keys.is_empty() || !round(self, &keys)? {
                return Ok(());
            }
        }
    }

    /// Whether the rows of a mark tell what these projections forgot: those of a mark under which
    /// they folded do. The rows that a build before this one wrote stay in the store. They may
    /// part the runs and the sessions into other groups than the projections do now, so that a
    /// group of theirs holds a session that stands beside one that is folded, or a part of a group
    /// that folded whole. Such a group is no group of this build, and a key leads to the one that
    /// is. Where the projections folded nothing since they took the log from its start, everything
    /// stands, and the rows of each mark go as the keys find them.
    fn counts(&self, mark: &Mark) -> bool {
        self.marks.is_empty() || self.marks.contains(mark)
    }

    /// Brings back each group that a key finds folded at a change up to `until`, where no parted
    /// projection holds the key and the group is not in `back` already, with its events up to
    /// `until`, and says whether it brought one back. Rows of a mark that does not count
    /// ([`Followers::counts`]) are passed over, and stay until a group of their run comes back. A
    /// group of which a parted projection holds a run or a session stands: it is listed in `back`,
    /// for its rows to go, and given nothing.
    fn back_to(
        &mut self,
        reader: &dyn Reader,
        folded: &dyn FoldedRead,
        keys: &[Key],
        until: u64,
        back: &mut Vec<RunId>,
    ) -> Result<bool, StoreError> {
        let mut brought = false;
        for key in keys {
            if self.holds(key) {
                continue;
            }
            for found in found_by(reader, folded, key, until + 1)? {
                if found.change.get() > until
                    || back.contains(&found.group)
                    || !self.counts(&found.mark)
                {
                    continue;
                }
                if let Some(group) = folded.group_under(&found.mark, found.group)? {
                    // A group in memory whose rows stayed, as after a start or a rebuild, takes
                    // none of its events again: its rows go.
                    back.push(found.group);
                    if !self.stands(&group) {
                        self.bring_back_from(reader, folded, &found.mark, &group, until, back)?;
                        brought = true;
                    }
                }
            }
        }
        Ok(brought)
    }

    /// Gives every parted projection the events of the runs and sessions of a group, at changes up
    /// to `until`, each id once.
    fn bring_back_to(
        &mut self,
        reader: &dyn Reader,
        group: &Group,
        through: Through,
        until: u64,
    ) -> Result<(), StoreError> {
        let (mut taken, page) = (BTreeSet::new(), self.page);
        events_of(reader, group, through, until, page, &mut |event| {
            if taken.insert(event.event.id()) {
                self.give_parted(event);
            }
        })
    }

    /// Gives an event to every parted projection that reads its kind.
    fn give_parted(&mut self, event: &Stored) {
        for reach in &self.parted {
            if let Some(kept) = self.kept.get_mut(reach.index)
                && kept.reads().takes(event)
            {
                kept.apply(event);
            }
        }
    }

    /// Gives one event to every projection that is not to be rebuilt alone: an event that comes
    /// again to `Projection::replace`, which marks a projection that cannot take it in place, and
    /// any other to `Projection::apply` where the projection reads its kind.
    fn give(&mut self, event: &Stored, again: bool, alone: &mut BTreeSet<usize>) {
        if again {
            crate::probe::again("CAME", event.text.get());
        }
        for (index, kept) in self.kept.iter_mut().enumerate() {
            if alone.contains(&index) {
                continue;
            }
            if again {
                if !kept.replace(event) {
                    crate::probe::again(kept.name(), event.text.get());
                    alone.insert(index);
                }
            } else if kept.reads().takes(event) {
                kept.apply(event);
            }
        }
    }

    /// Rebuilds the projection at `index` alone, up to the position of the others: the rule of
    /// the contract's `rebuild`, with every change after the position left for the next pass of
    /// them all, so that an event that a writer appended since is taken once.
    fn rebuild_to(&mut self, index: usize, reader: &dyn Reader) -> Result<(), StoreError> {
        let (until, size) = (self.at, self.page);
        let Some(kept) = self.kept.get_mut(index) else {
            return Ok(());
        };
        let Some(until) = until else {
            kept.reset();
            return Ok(());
        };
        let _r = crate::probe::rebuilding("hub", kept.name());
        'pass: for _ in 0..MOST_PASSES {
            kept.reset();
            let mut taken = BTreeSet::new();
            let mut at: Option<Position> = None;
            loop {
                let page = match reader.read(&Scope::All, at.as_ref(), size) {
                    Ok(page) => page,
                    Err(ReadError::Stale(_)) => continue 'pass,
                    Err(ReadError::Store(error)) => return Err(error),
                };
                for entry in &page.entries {
                    if entry.position().change() > until.change() {
                        return Ok(());
                    }
                    let Some(event) = entry.event() else {
                        continue;
                    };
                    let first = taken.insert(event.event.id());
                    if event.again && !first {
                        if !kept.replace(event) {
                            continue 'pass;
                        }
                    } else if kept.reads().takes(event) {
                        kept.apply(event);
                    }
                }
                at = page.until.or(at);
                if !page.more || at.is_some_and(|at| at.change() >= until.change()) {
                    return Ok(());
                }
            }
        }
        Err(StoreError::new(format!(
            "the store changed under each of {MOST_PASSES} passes of a rebuild of the projection {}",
            kept.name()
        )))
    }
}

/// The run, the agent and the session that the envelope of an event names.
fn stated_keys(event: &Stored) -> Vec<Key> {
    let stated = &event.stated;
    [
        stated.run.map(Key::Run),
        stated.agent.map(Key::Agent),
        stated.session.map(Key::Session),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Which events of a group a read gives ([`events_of`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Through {
    /// Those of its runs and of its sessions: a group of which no projection keeps a record.
    All,
    /// Those of its sessions, and those of its runs whose envelope names no session or one of its
    /// own: the events of a group with a record, as it folds and as it comes back, since its parts
    /// hold their own.
    Own,
}

/// Adds each group that `folded` holds under any mark to `back`, once: a rebuild of the parted
/// projections from the whole log brought it back into memory, so its rows go.
fn every_folded(folded: &dyn FoldedRead, back: &mut Vec<RunId>) -> Result<(), StoreError> {
    for found in folded.folded()? {
        if !back.contains(&found.group) {
            back.push(found.group);
        }
    }
    Ok(())
}

/// Where the groups that a key finds are folded. No row holds the key of an event: the groups that
/// held an event are those of the run, the agent and the session that the log holds of it, and of
/// the run and the session that each change of its id below `before` that is no longer its last
/// stated (`Reader::earlier`), each group under each mark once. A group that held the event when
/// it folded held it by its run or its session, so the keys of the group find it by one of them:
/// an event that comes again elsewhere, and the event that a report is about, find so the group
/// that held it, and the fold keeps no key of an event for that. A group that held one of those
/// runs or sessions and not the event, as the group of a run whose event a part of another group
/// held, is found as well, which costs a fold and changes no answer.
fn found_by<F: FoldedRead + ?Sized>(
    reader: &dyn Reader,
    folded: &F,
    key: &Key,
    before: u64,
) -> Result<Vec<FoldedAt>, StoreError> {
    let Key::Event(id) = key else {
        return folded.found(key);
    };
    let mut keys = BTreeSet::new();
    if let Some(event) = reader.get(*id)? {
        keys.extend(stated_keys(&event));
    }
    for earlier in reader.earlier(*id, before)? {
        keys.extend(earlier.run.map(Key::Run));
        keys.extend(earlier.session.map(Key::Session));
    }
    let mut found: Vec<FoldedAt> = Vec::new();
    for key in keys {
        for at in folded.found(&key)? {
            if !found.contains(&at) {
                found.push(at);
            }
        }
    }
    Ok(found)
}

/// Gives `each` the events of a group that `through` names, of its runs by `Scope::Run` and of
/// its sessions by `Scope::Session`, at changes up to `until`, in pages of `page`: an event of two
/// of them is given once for each.
fn events_of(
    reader: &dyn Reader,
    group: &Group,
    through: Through,
    until: u64,
    page: NonZeroUsize,
    each: &mut dyn FnMut(&Stored),
) -> Result<(), StoreError> {
    let runs = group.runs.iter().map(|run| Scope::Run(*run));
    let sessions = group
        .sessions
        .iter()
        .map(|session| Scope::Session(*session));
    for scope in runs.chain(sessions) {
        // A part holds the events of its own sessions: the events of a run that name another
        // session are of a part.
        let parts_apart = through == Through::Own && matches!(scope, Scope::Run(_));
        let mut at: Option<Position> = None;
        'read: loop {
            let read = match reader.read(&scope, at.as_ref(), page) {
                Ok(read) => read,
                Err(ReadError::Stale(stale)) => {
                    return Err(StoreError::new(format!(
                        "a read of the events of a folded group was stale: {stale}"
                    )));
                }
                Err(ReadError::Store(error)) => return Err(error),
            };
            for event in read.entries.iter().filter_map(Entry::event) {
                if event.position.change().get() > until {
                    break 'read;
                }
                let of_a_part = (event.stated.session)
                    .is_some_and(|session| !group.sessions.contains(&session));
                if !(parts_apart && of_a_part) {
                    each(event);
                }
            }
            at = read.until.or(at);
            if !read.more {
                break;
            }
        }
    }
    Ok(())
}

/// The check that a projection rebuilt from the log is the one kept up: appends the texts to the
/// store in batches of `batch`, catches up the projections that `make` gives after each, then
/// rebuilds a second set from the whole log and compares the two, projection by projection. A
/// block that brings a projection runs it on the twelve hours of `ep-7`.
pub fn rebuilt_as_followed<S: Store>(
    store: &mut S,
    make: impl Fn() -> Followers,
    texts: &[String],
    batch: NonZeroUsize,
) -> Result<(), Unequal> {
    let reader = store.reader();
    let mut followed = make();
    for texts in texts.chunks(batch.get()) {
        store.append(texts.to_vec()).map_err(Unequal::Store)?;
        followed.catch_up(&reader).map_err(Unequal::Store)?;
    }
    let mut rebuilt = make();
    rebuilt.rebuild(&reader).map_err(Unequal::Store)?;
    let differs = followed.differs(&rebuilt);
    if differs.is_empty() {
        Ok(())
    } else {
        Err(Unequal::Projections(differs))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, VecDeque};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use hive_core::clock::{SeededEntropy, SimulatedClock, draw};
    use hive_core::event::Source;
    use hive_core::id::{ProjectId, RunId};
    use hive_core::name::RunName;
    use hive_core::strategy::{self as generate, config};
    use hive_core::time::Timestamp;
    use hive_testkit::golden::samples::Sample;
    use hive_testkit::runner::home::Home;
    use proptest::prelude::*;
    use proptest::test_runner::{TestCaseError, TestRunner};
    use serde_json::Value;
    use uuid::Uuid;

    use super::*;
    use crate::contract::{
        Counts, Difference, MemoryReader, MemoryStore, Page, Reads, StoreId, Writer, rebuild,
    };
    use crate::projections::tree::{KINDS, Tree};
    use crate::sqlite::SqliteStore;
    use crate::sqlite::local::Roots;

    /// A new store in memory, with an id of its own for each seed.
    fn store(seed: u64) -> MemoryStore {
        let clock = SimulatedClock::new(Timestamp::MIN);
        MemoryStore::new(StoreId::new(
            draw(&clock, &SeededEntropy::new(seed)).expect("a seeded source never fails"),
        ))
    }

    /// The projections of the check on `ep-7`: every projection of the crate that exists.
    fn every() -> Followers {
        let mut followers = Followers::new();
        followers
            .add(Tree::default())
            .expect("one projection is named once");
        followers
    }

    /// How often a projection of a test was reset, kept outside its state, so that a projection
    /// rebuilt still equals the one kept up.
    #[derive(Clone, Default)]
    struct Resets(Arc<AtomicUsize>);

    impl Resets {
        fn count(&self) -> usize {
            self.0.load(Ordering::SeqCst)
        }
    }

    /// A plain fold that cannot take an event in place: the texts it took, each with how often,
    /// so that a text taken twice shows.
    #[derive(Default)]
    struct Texts {
        taken: BTreeMap<String, u32>,
        resets: Resets,
    }

    impl PartialEq for Texts {
        fn eq(&self, other: &Self) -> bool {
            self.taken == other.taken
        }
    }

    impl Debug for Texts {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            self.taken.fmt(f)
        }
    }

    impl Projection for Texts {
        fn name(&self) -> &'static str {
            "texts"
        }

        fn version(&self) -> u32 {
            1
        }

        fn reads(&self) -> Reads {
            Reads::All
        }

        fn apply(&mut self, event: &Stored) {
            *self.taken.entry(event.text.get().to_owned()).or_default() += 1;
        }

        fn reset(&mut self) {
            self.taken.clear();
            self.resets.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// A projection that keeps the text of each event by its id, and takes an event that comes
    /// again in place of the earlier one of its id.
    #[derive(Default)]
    struct Keyed {
        held: BTreeMap<Uuid, String>,
        resets: Resets,
    }

    impl PartialEq for Keyed {
        fn eq(&self, other: &Self) -> bool {
            self.held == other.held
        }
    }

    impl Debug for Keyed {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            self.held.fmt(f)
        }
    }

    impl Projection for Keyed {
        fn name(&self) -> &'static str {
            "keyed"
        }

        fn version(&self) -> u32 {
            1
        }

        fn reads(&self) -> Reads {
            Reads::All
        }

        fn apply(&mut self, event: &Stored) {
            self.held
                .insert(event.event.id(), event.text.get().to_owned());
        }

        fn replace(&mut self, event: &Stored) -> bool {
            self.apply(event);
            true
        }

        fn reset(&mut self) {
            self.held.clear();
            self.resets.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// The projections of the tests of the framework, read through pages of `page` events: the
    /// tree and a plain fold, which take no event in place, and one that takes each in place. With
    /// them, how often the fold and the one that takes in place were reset.
    fn three(page: usize) -> (Followers, Resets, Resets) {
        let (texts, keyed) = (Resets::default(), Resets::default());
        let page = NonZeroUsize::new(page).expect("a page holds an event");
        let mut followers = Followers::new().in_pages(page);
        let added = [
            followers.add(Tree::default()),
            followers.add(Texts {
                resets: texts.clone(),
                ..Texts::default()
            }),
            followers.add(Keyed {
                resets: keyed.clone(),
                ..Keyed::default()
            }),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
        (followers, texts, keyed)
    }

    /// The text of the end of the run `n`, from a source. From `hive` it comes before the same end
    /// from `hook`, and takes its place.
    fn end(n: u8, source: &str) -> String {
        format!(
            r#"{{"id":"019af81b-6c00-7707-8707-0707070707{n:02x}","at":"2026-12-07T10:00:00.000Z","node":"019af81b-6c00-7707-8707-070707070700","source":"{source}","run":"019af81b-6c00-7707-8707-0707070707{n:02x}","kind":"run.ended","version":1,"data":{{"outcome":"closed"}}}}"#
        )
    }

    /// A reader of a store in memory, to which a writer appends a batch before some of its reads,
    /// as the writer thread of the daemon appends between two pages of a pass.
    struct Busy {
        reader: MemoryReader,
        store: Mutex<MemoryStore>,
        batches: Mutex<VecDeque<Vec<String>>>,
        /// Before which reads the next batch is appended: the read `n`, counted from 0, where
        /// `feeds[n % feeds.len()]` holds.
        feeds: Vec<bool>,
        reads: AtomicUsize,
    }

    impl Busy {
        fn new(store: MemoryStore, batches: Vec<Vec<String>>, feeds: Vec<bool>) -> Self {
            Self {
                reader: store.reader(),
                store: Mutex::new(store),
                batches: Mutex::new(batches.into()),
                feeds,
                reads: AtomicUsize::new(0),
            }
        }

        /// Appends the next batch, and says whether there was one.
        fn append_next(&self) -> bool {
            let next = self
                .batches
                .lock()
                .expect("no test panics with the lock")
                .pop_front();
            let Some(batch) = next else {
                return false;
            };
            self.store
                .lock()
                .expect("no test panics with the lock")
                .append(batch)
                .expect("the store in memory appends");
            true
        }
    }

    impl Reader for Busy {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            let read = self.reads.fetch_add(1, Ordering::SeqCst);
            if self.feeds.get(read % self.feeds.len().max(1)) == Some(&true) {
                self.append_next();
            }
            self.reader.read(scope, after, limit)
        }

        fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// A reader that reads a store in memory up to its read `from`, counted from 0, and from
    /// there on fails at every read, or says at every read that the position is stale.
    struct Failing {
        reader: MemoryReader,
        from: usize,
        stale: bool,
        reads: AtomicUsize,
    }

    impl Failing {
        fn new(reader: MemoryReader, from: usize, stale: bool) -> Self {
            Self {
                reader,
                from,
                stale,
                reads: AtomicUsize::new(0),
            }
        }
    }

    impl Reader for Failing {
        fn store(&self) -> StoreId {
            self.reader.store()
        }

        fn read(
            &self,
            scope: &Scope,
            after: Option<&Position>,
            limit: NonZeroUsize,
        ) -> Result<Page, ReadError> {
            if self.reads.fetch_add(1, Ordering::SeqCst) < self.from {
                return self.reader.read(scope, after, limit);
            }
            Err(if self.stale {
                ReadError::Stale(crate::contract::Stale::Pruned)
            } else {
                ReadError::Store(StoreError::new("the disk went away"))
            })
        }

        fn get(&self, id: Uuid) -> Result<Option<Stored>, StoreError> {
            self.reader.get(id)
        }

        fn counts(&self) -> Result<Counts, StoreError> {
            self.reader.counts()
        }

        fn difference(&self, id: Uuid) -> Result<Option<Difference>, StoreError> {
            self.reader.difference(id)
        }

        fn run_named(
            &self,
            project: ProjectId,
            name: &RunName,
        ) -> Result<Option<RunId>, StoreError> {
            self.reader.run_named(project, name)
        }
    }

    /// Holds two sets of projections equal, and names each that differs where they are not.
    fn assert_same(kept: &Followers, rebuilt: &Followers, what: &str) {
        let differs = kept.differs(rebuilt);
        assert!(
            differs.is_empty(),
            "{what}: {}",
            Unequal::Projections(differs)
        );
    }

    #[test]
    fn every_projection_rebuilt_on_ep_7_equals_the_one_kept_up() {
        let texts = Sample::Ep7.read().expect("the kit holds ep-7").texts;
        for batch in [1, 3, 64] {
            let mut store = store(7);
            let batch = NonZeroUsize::new(batch).expect("a batch holds a text");
            if let Err(unequal) = rebuilt_as_followed(&mut store, every, &texts, batch) {
                panic!("batches of {batch}: {unequal}");
            }
        }
    }

    /// A store on SQLite in a new home of the kit. The home goes once the store is closed.
    fn on_disk(word: &str) -> (Home, SqliteStore) {
        let home = Home::new(word).expect("a home of the kit");
        let clock = SimulatedClock::new(Timestamp::MIN);
        let made = draw(&clock, &SeededEntropy::new(7)).expect("a seeded source never fails");
        let opened = SqliteStore::open(
            home.folder(),
            made,
            &Roots::default(),
            crate::sqlite::moving::Pause::none(),
        )
        .unwrap_or_else(|error| panic!("a new store opens: {error}"));
        (home, opened.store)
    }

    /// The check of `ep-7` on the file. Each batch is a commit that waits for the disk, so the
    /// batches are of 64 here. A rebuild through one state of the file gives the same projections.
    #[test]
    fn every_projection_rebuilt_on_ep_7_in_a_file_equals_the_one_kept_up() {
        let texts = Sample::Ep7.read().expect("the kit holds ep-7").texts;
        let (_home, mut file) = on_disk("follow-ep-7");
        let batch = NonZeroUsize::new(64).expect("a batch holds a text");
        if let Err(unequal) = rebuilt_as_followed(&mut file, every, &texts, batch) {
            panic!("on the file, batches of {batch}: {unequal}");
        }
        let mut paged = every();
        paged.rebuild(&file.reader()).expect("the store reads");
        let state = file.pinned().expect("the store reads");
        let mut pinned = every();
        pinned
            .rebuild_pinned(&state)
            .expect("one state of the store reads");
        drop(state);
        assert_same(&paged, &pinned, "a rebuild of ep-7 through one state");
        file.close().expect("the store closes");
    }

    /// A rebuild through one state of the store gives what a rebuild through pages gives of that
    /// state, though a writer appended after the state was taken, events that come again among
    /// it. It takes each id once and never restarts, so it resets each projection once, also
    /// over a log whose events came again.
    #[test]
    fn a_pinned_rebuild_equals_a_paged_one() {
        let first = vec![end(1, "hook"), end(2, "hook"), end(3, "hook")];
        let then = vec![end(1, "hive"), end(4, "hook"), end(2, "hive")];
        let (_home, mut file) = on_disk("follow-pinned");
        file.append(first.clone()).expect("the store appends");
        let state = file.pinned().expect("the store reads");
        file.append(then).expect("the store appends");
        let (mut pinned, texts, keyed) = three(2);
        let at = pinned
            .rebuild_pinned(&state)
            .expect("one state of the store reads");
        drop(state);
        let mut memory = store(3);
        memory.append(first).expect("the store in memory appends");
        let (mut paged, ..) = three(2);
        let paged_at = paged
            .rebuild(&memory.reader())
            .expect("the store in memory reads");
        assert_same(
            &paged,
            &pinned,
            "a rebuild through the state taken before the writer appended again",
        );
        assert_eq!(
            at.map(|at| at.change()),
            paged_at.map(|at| at.change()),
            "it reaches the last change of its state"
        );
        assert_eq!(
            (texts.count(), keyed.count()),
            (1, 1),
            "it resets each projection once"
        );
        let state = file.pinned().expect("the store reads");
        let (mut pinned, texts, keyed) = three(2);
        pinned
            .rebuild_pinned(&state)
            .expect("one state of the store reads");
        drop(state);
        let (mut paged, ..) = three(2);
        paged.rebuild(&file.reader()).expect("the store reads");
        assert_same(
            &paged,
            &pinned,
            "a rebuild through one state of a log whose events came again",
        );
        assert_eq!(pinned.at(), paged.at(), "both reach the same position");
        assert_eq!(
            (texts.count(), keyed.count()),
            (1, 1),
            "it never restarts, though events came again"
        );
        file.close().expect("the store closes");
    }

    #[test]
    fn a_projection_is_read_by_its_type_and_named_once() {
        let mut followers = every();
        assert!(followers.get::<Tree>().is_some());
        assert!(followers.get::<Texts>().is_none());
        assert_eq!(followers.add(Tree::default()), Err(Twice("tree")));
        assert_eq!(followers.names(), ["tree"]);
    }

    /// Where an event comes again, the projection that takes it in place goes on, and one that
    /// cannot is rebuilt alone, up to the position of the others and no further, though a writer
    /// appended more before it was rebuilt: what came after is taken by the next pass of them
    /// all, once.
    #[test]
    fn a_projection_that_cannot_take_an_event_in_place_is_rebuilt_alone_to_the_cursor_of_the_others()
     {
        let mut memory = store(1);
        memory
            .append(vec![end(1, "hook"), end(2, "hook")])
            .expect("the store in memory appends");
        let (mut followers, texts, keyed) = three(512);
        followers
            .rebuild(&memory.reader())
            .expect("the store in memory reads");
        memory
            .append(vec![end(1, "hive")])
            .expect("the store in memory appends");
        // The writer appends the end of run 3 after the pass of every projection, and before the
        // first read of a projection rebuilt alone.
        let busy = Busy::new(memory, vec![vec![end(3, "hook")]], vec![false, true]);
        followers
            .catch_up(&busy)
            .expect("the store in memory reads");
        assert_eq!(
            keyed.count(),
            1,
            "a projection that takes the event in place is not rebuilt"
        );
        assert_eq!(
            texts.count(),
            2,
            "a projection that cannot take the event in place is rebuilt once, alone"
        );
        let taken = &followers
            .get::<Texts>()
            .expect("the fold is followed")
            .taken;
        assert_eq!(
            taken,
            &BTreeMap::from([(end(2, "hook"), 1), (end(1, "hive"), 1)]),
            "rebuilt alone, a projection takes the log up to the position of the others, and nothing that a writer appended after it: look at Followers::rebuild_to in crates/hive-store/src/log/follow.rs"
        );
        followers
            .catch_up(&busy.reader)
            .expect("the store in memory reads");
        let (mut rebuilt, ..) = three(512);
        rebuilt
            .rebuild(&busy.reader)
            .expect("the store in memory reads");
        assert_same(&followers, &rebuilt, "caught up after the writer appended");
        followers
            .rebuild_one("keyed", &busy.reader)
            .expect("the store in memory reads");
        assert_eq!(keyed.count(), 2, "rebuild_one rebuilds the one it names");
        assert_eq!(texts.count(), 2, "rebuild_one rebuilds no other");
        assert_same(&followers, &rebuilt, "one projection rebuilt alone");
        let unknown = followers
            .rebuild_one("missing", &busy.reader)
            .expect_err("no projection is named missing");
        assert!(unknown.to_string().contains("missing"), "{unknown}");
        assert_eq!(
            texts.count(),
            2,
            "a name that is not there rebuilds nothing"
        );
    }

    /// A position that the store no longer knows, of a copy that went its own way, of a copy
    /// that is behind it, or of another store, rebuilds every projection, the one that takes
    /// events in place among them.
    #[test]
    fn a_stale_cursor_rebuilds_every_projection() {
        let texts = Sample::Ep7.read().expect("the kit holds ep-7").texts;
        let mut original = store(2);
        original
            .append(texts[..20].to_vec())
            .expect("the store in memory appends");
        let mut diverged = original.copy();
        let behind = original.copy();
        original
            .append(texts[20..30].to_vec())
            .expect("the store in memory appends");
        diverged
            .append(texts[30..45].to_vec())
            .expect("the store in memory appends");
        let mut other = store(3);
        other
            .append(texts[45..50].to_vec())
            .expect("the store in memory appends");
        for (what, reader) in [
            ("a copy that went its own way", diverged.reader()),
            ("a copy that is behind", behind.reader()),
            ("another store", other.reader()),
        ] {
            let (mut followers, texts, keyed) = three(8);
            followers
                .catch_up(&original.reader())
                .expect("the store in memory reads");
            followers
                .catch_up(&reader)
                .expect("the store in memory reads");
            assert_eq!(
                (texts.count(), keyed.count()),
                (2, 2),
                "{what}: a stale position rebuilds every projection"
            );
            let (mut rebuilt, ..) = three(8);
            rebuilt.rebuild(&reader).expect("the store in memory reads");
            assert_same(&followers, &rebuilt, what);
            assert_eq!(followers.at(), rebuilt.at(), "{what}");
        }
    }

    /// A fold reads nothing of the log, since its rows hold no key of an event: with a reader
    /// whose every read fails, it folds both groups of the play and gives the end after them,
    /// once, and a second fold finds nothing more to fold.
    #[test]
    fn a_fold_reads_nothing_of_the_log() {
        use crate::log::fold::MemoryFolds;
        use crate::log::fold::play::{self, Ends};
        use crate::log::fold::tests::{at, mark};

        let mut memory = store(12);
        memory
            .append(play::play())
            .expect("the store in memory appends");
        let mut followers = play::followers(true);
        followers.add_parted(Ends::default()).expect("one name");
        followers
            .catch_up(&memory.reader())
            .expect("the projections catch up");
        let (mut rows, mut folding) = (MemoryFolds::default(), play::folding());
        let (clock, failing) = (
            SimulatedClock::new(at(9, 0)),
            Failing::new(memory.reader(), 0, false),
        );
        let folds = followers
            .fold(
                &clock,
                &mut folding,
                &mark("build-1"),
                &failing,
                &mut rows,
                play::answers,
            )
            .expect("the fold reads nothing of the log");
        assert_eq!(folds.folded.len(), 2, "the fold folds both groups");
        assert_eq!(
            followers.get::<Ends>().expect("the stand-in is followed"),
            &Ends {
                forgot: 0,
                ends: vec![2],
            },
            "and gives the end after them"
        );
        let again = followers
            .fold(
                &clock,
                &mut folding,
                &mark("build-1"),
                &failing,
                &mut rows,
                play::answers,
            )
            .expect("the fold reads nothing of the log");
        assert!(again.folded.is_empty(), "nothing more folds");
    }

    /// The key of an event finds the groups that held it by the run and the session at which the
    /// log holds it, and once it moved, by those of each earlier change of its id below the bound
    /// (`Reader::earlier`), since no row holds the key of an event: an event that names the run
    /// and the session, one that names the session alone and one that names the run alone each
    /// find the group of their run after they came again elsewhere. An id that the log does not
    /// hold finds nothing.
    #[test]
    fn the_key_of_an_event_finds_its_group_through_its_earlier_places() {
        use crate::log::fold::MemoryFolds;
        use crate::log::fold::play;
        use crate::log::fold::tests::{at, id, mark, run, session};

        for n in [1, 2, 3] {
            let mut memory = store(13);
            memory
                .append(play::play())
                .expect("the store in memory appends");
            let mut followers = play::followers(true);
            followers
                .catch_up(&memory.reader())
                .expect("the projections catch up");
            let (mut rows, mut folding) = (MemoryFolds::default(), play::folding());
            let folds = followers
                .fold(
                    &SimulatedClock::new(at(9, 0)),
                    &mut folding,
                    &mark("build-1"),
                    &memory.reader(),
                    &mut rows,
                    play::answers,
                )
                .expect("the fold writes");
            assert!(folds.folded.contains(&run(1)), "the group of run 1 folds");
            let groups = |reader: &MemoryReader, key: &Key, before: u64| {
                found_by(reader, &rows, key, before)
                    .expect("the keys read")
                    .into_iter()
                    .map(|found| found.group)
                    .collect::<Vec<_>>()
            };
            let event = Key::Event(id::<Uuid>(3, n));
            assert_eq!(
                groups(&memory.reader(), &event, u64::MAX),
                [run(1)],
                "event {n}: where the log holds it"
            );
            let made = memory
                .append(vec![play::again(
                    n,
                    at(0, 10),
                    Some(run(9)),
                    Some(session(9)),
                )])
                .expect("the store in memory appends");
            let moved = match made.first() {
                Some(crate::contract::Appended::Replaced { position, .. }) => {
                    position.change().get()
                }
                other => panic!("event {n} comes again in place: {other:?}"),
            };
            assert_eq!(
                groups(&memory.reader(), &event, moved + 1),
                [run(1)],
                "event {n}: by the place at which the log held it before"
            );
            assert_eq!(
                groups(&memory.reader(), &Key::Event(id::<Uuid>(3, 99)), moved + 1),
                [],
                "an id that the log does not hold finds nothing"
            );
        }
    }

    /// A pass that fails in its middle leaves no projection with a part of it: every projection
    /// is reset, and the next call rebuilds them all, so no event is taken twice. A store that
    /// says at every read that the position is stale gives an error after its passes.
    #[test]
    fn a_pass_that_fails_leaves_every_projection_to_be_rebuilt() {
        let texts = Sample::Ep7.read().expect("the kit holds ep-7").texts;
        let mut memory = store(4);
        memory
            .append(texts[..10].to_vec())
            .expect("the store in memory appends");
        let (mut followers, ..) = three(4);
        followers
            .catch_up(&memory.reader())
            .expect("the store in memory reads");
        memory
            .append(texts[10..30].to_vec())
            .expect("the store in memory appends");
        let (mut rebuilt, ..) = three(4);
        rebuilt
            .rebuild(&memory.reader())
            .expect("the store in memory reads");
        for (what, from) in [("a catch-up", 2), ("a rebuild", 3)] {
            let failing = Failing::new(memory.reader(), from, false);
            let failed = if what == "a rebuild" {
                followers.rebuild(&failing)
            } else {
                followers.catch_up(&failing)
            };
            assert!(failed.is_err(), "{what} through a store that fails");
            assert_eq!(
                followers.at(),
                None,
                "{what} that failed after some pages drops the position: look at Followers::or_forget in crates/hive-store/src/log/follow.rs"
            );
            followers
                .catch_up(&memory.reader())
                .expect("the store in memory reads");
            assert_same(&followers, &rebuilt, what);
        }
        let stale = Failing::new(memory.reader(), 0, true);
        let error = followers
            .rebuild(&stale)
            .expect_err("a store that never holds still");
        assert!(
            error.to_string().contains(&format!("{MOST_PASSES} passes")),
            "{error}"
        );
        assert_eq!(stale.reads.load(Ordering::SeqCst), MOST_PASSES);
        assert_eq!(followers.at(), None);
        let taken = &followers
            .get::<Texts>()
            .expect("the fold is followed")
            .taken;
        assert!(taken.is_empty(), "every projection is left reset");
    }

    /// What the followers do between two batches of a case of [`rebuild_equals_increment`].
    #[derive(Clone, Copy, Debug)]
    enum Call {
        CatchUp,
        Rebuild,
        RebuildOne(usize),
    }

    /// One case of [`rebuild_equals_increment`]: the texts in the order they came, the sizes of
    /// their batches, before which reads a writer appends a batch, what the followers do between
    /// batches, and the size of their pages.
    #[derive(Clone, Debug)]
    struct Case {
        arrived: Vec<String>,
        sizes: Vec<usize>,
        feeds: Vec<bool>,
        calls: Vec<Call>,
        page: usize,
    }

    /// A text with another source and another time, of the same id: a twin that the store holds
    /// in place of the text, or keeps out, by the rule of the held event.
    fn twin_of(text: &str, source: &Source, at: Timestamp) -> String {
        let mut value: Value = serde_json::from_str(text).expect("a text of an event is JSON");
        if let Some(fields) = value.as_object_mut() {
            fields.insert(
                "source".to_owned(),
                serde_json::to_value(source).expect("a source is JSON"),
            );
            fields.insert(
                "at".to_owned(),
                serde_json::to_value(at).expect("a time is JSON"),
            );
        }
        value.to_string()
    }

    /// The cases: events that the tree reads, from the log of `ep-7`, and events of every kind
    /// and texts that this build keeps unread, from the generators of `hive-core`; each now and
    /// then with a twin and now and then twice, in any order and in batches of one to four.
    fn cases(tree: Vec<String>) -> impl Strategy<Value = Case> {
        let drawn = prop_oneof![
            4 => generate::event_of(generate::data())
                .prop_map(|event| serde_json::to_string(&event).expect("an event is JSON")),
            1 => generate::unread_text().prop_map(|(text, _)| text),
        ];
        let texts = (
            proptest::sample::subsequence(tree.clone(), 0..=tree.len().min(12)),
            proptest::collection::vec(drawn, 0..6),
        )
            .prop_map(|(mut tree, drawn)| {
                tree.extend(drawn);
                tree
            })
            .prop_flat_map(|texts| {
                let n = texts.len();
                (
                    Just(texts),
                    proptest::collection::vec(
                        proptest::option::weighted(
                            0.4,
                            (generate::source(), generate::timestamp()),
                        ),
                        n,
                    ),
                    proptest::collection::vec(proptest::bool::weighted(0.2), n),
                    proptest::collection::vec(any::<u32>(), 3 * n),
                )
            });
        let call = prop_oneof![
            3 => Just(Call::CatchUp),
            1 => Just(Call::Rebuild),
            1 => (0..3_usize).prop_map(Call::RebuildOne),
        ];
        (
            texts,
            proptest::collection::vec(1..=4_usize, 1..5),
            proptest::collection::vec(proptest::bool::weighted(0.3), 1..6),
            proptest::collection::vec(call, 1..5),
            1..=4_usize,
        )
            .prop_map(|((texts, twins, twice, keys), sizes, feeds, calls, page)| {
                let mut all = texts.clone();
                all.extend(texts.iter().zip(&twins).filter_map(|(text, twin)| {
                    twin.as_ref().map(|(source, at)| twin_of(text, source, *at))
                }));
                all.extend(
                    texts
                        .iter()
                        .zip(&twice)
                        .filter(|(_, twice)| **twice)
                        .map(|(text, _)| text.clone()),
                );
                let mut keyed: Vec<(u32, String)> = keys.into_iter().zip(all).collect();
                keyed.sort_by_key(|(key, _)| *key);
                Case {
                    arrived: keyed.into_iter().map(|(_, text)| text).collect(),
                    sizes,
                    feeds,
                    calls,
                    page,
                }
            })
    }

    /// The texts cut into batches of the sizes, taken in turn.
    fn batches(texts: &[String], sizes: &[usize]) -> Vec<Vec<String>> {
        let mut batches = Vec::new();
        let mut rest = texts;
        for size in sizes.iter().cycle() {
            if rest.is_empty() {
                break;
            }
            let (batch, after) = rest.split_at((*size).min(rest.len()));
            batches.push(batch.to_vec());
            rest = after;
        }
        batches
    }

    /// A property: projections kept up as the texts came, through catch-ups, rebuilds of them all
    /// and rebuilds of one, with a writer that appends between two pages of any of them, end
    /// equal to projections rebuilt from the same store, through pages and through one state;
    /// and each of them is what the contract's `rebuild` gives it alone. The tree and a plain fold
    /// take no event in place, and the third takes each in place.
    #[test]
    fn rebuild_equals_increment() {
        let ep_7 = Sample::Ep7.read().expect("the kit holds ep-7").texts;
        let tree: Vec<String> = ep_7
            .into_iter()
            .filter(|text| {
                serde_json::from_str::<Value>(text)
                    .ok()
                    .and_then(|value| value["kind"].as_str().map(|kind| KINDS.contains(&kind)))
                    .unwrap_or(false)
            })
            .collect();
        assert!(tree.len() > 12, "ep-7 holds runs, agents and sessions");
        let mut runner = TestRunner::new(config());
        let result = runner.run(&cases(tree), |case| {
            let memory = store(5);
            let plain = memory.reader();
            let busy = Busy::new(
                memory,
                batches(&case.arrived, &case.sizes),
                case.feeds.clone(),
            );
            let failed = |error: StoreError| TestCaseError::fail(error.to_string());
            let (mut kept, ..) = three(case.page);
            let names = kept.names();
            for call in case.calls.iter().cycle() {
                if !busy.append_next() {
                    break;
                }
                match call {
                    Call::CatchUp => kept.catch_up(&busy).map(|_| ()),
                    Call::Rebuild => kept.rebuild(&busy).map(|_| ()),
                    Call::RebuildOne(which) => kept.rebuild_one(names[which % names.len()], &busy),
                }
                .map_err(failed)?;
            }
            kept.catch_up(&plain).map_err(failed)?;
            let (mut rebuilt, ..) = three(case.page);
            rebuilt.rebuild(&plain).map_err(failed)?;
            let (mut once, ..) = three(case.page);
            once.pass_once(&plain).map_err(failed)?;
            for (what, followers) in [("kept up", &kept), ("rebuilt in one state", &once)] {
                let differs = followers.differs(&rebuilt);
                prop_assert!(
                    differs.is_empty(),
                    "{what}, the projections are not those rebuilt: {}",
                    Unequal::Projections(differs)
                );
                prop_assert_eq!(followers.at(), rebuilt.at(), "{}", what);
            }
            let mut tree = Tree::default();
            rebuild(&mut tree, &plain).map_err(failed)?;
            prop_assert_eq!(rebuilt.get::<Tree>(), Some(&tree));
            let mut texts = Texts::default();
            rebuild(&mut texts, &plain).map_err(failed)?;
            prop_assert_eq!(rebuilt.get::<Texts>(), Some(&texts));
            let mut keyed = Keyed::default();
            rebuild(&mut keyed, &plain).map_err(failed)?;
            prop_assert_eq!(rebuilt.get::<Keyed>(), Some(&keyed));
            Ok(())
        });
        if let Err(error) = result {
            panic!("rebuild_equals_increment: {error}");
        }
    }
}
