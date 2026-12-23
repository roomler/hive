//! An event that comes again, at the cost of the group that it is of.
//!
//! The hooks, the stream, the telemetry and the transcript of one session give the same events, so
//! the store often puts a second text of an id in place of the first, and each catch-up is given
//! such events ([`Stored::again`]). What a projection holds of the first text has to go, and the
//! state after it has to be the one that a rebuild from the start gives. A projection is given
//! the event by the first of these steps that is exact:
//!
//! 1. **Nothing to do.** The projection does not read the kind of the event, and no text of its id
//!    was ever of another kind, as the store knows ([`Before::same_kind`]).
//! 2. **In place**: the projection says that it took the event ([`Parted::takes_again`],
//!    [`Projection::replace`]).
//! 3. **The group again.** Once for all such events of a catch-up, at its end: the projection steps
//!    back from the groups in memory that the earlier texts and the new one are of
//!    ([`Parted::standing`], [`Parted::step_back`]), and takes the events of those groups again
//!    from the log, by their runs and their sessions. No other projection takes them, and no other
//!    group is read. A projection takes part where it says that it stepped back, which it does
//!    not by default.
//! 4. **The whole log**, for every projection that is left, in one pass that they share. An event
//!    of which a text names neither a run nor a session is of no group, so it goes here where it
//!    is not taken in place, and so it does where the store does not give the earlier places of an
//!    id (`Reader::earlier`), where the projection cannot step back, or where an event of the
//!    group shows that the group, as it was given, is not whole. Until the end of the catch-up such
//!    a projection takes every event that comes for the first time, as the others do, since it may
//!    be the one that says which runs and sessions are of one group.
//!
//! So an event that comes again costs a few reads by a key, and at most one read of the events of
//! its own group, however long the log. [`catch_up_mended`] follows the log so with projections
//! that the caller holds.
//!
//! A group is whole where no event of its runs and its sessions names a run or a session outside
//! it. Where a projection keeps a record of the group, parts of it folded apart, whose sessions the
//! events of its runs name still. Those events are left out, and the group is whole where no
//! projection holds a session or a run that its events name outside it.

use core::num::NonZeroUsize;
use core::ops::ControlFlow;
use std::collections::BTreeSet;

use hive_core::id::{RunId, SessionId};
use uuid::Uuid;

use super::{Through, events_of};
use crate::contract::projection::MOST_PASSES;
use crate::contract::{Entry, Position, Projection, ReadError, Reader, Scope, StoreError, Stored};
use crate::log::fold::{Before, Group, Key, Parted};

/// A projection that parts its state by group, as [`catch_up_mended`] follows it: every
/// [`Projection`] that is a [`Parted`].
pub trait Mended: Projection + Parted {}

impl<P: Projection + Parted> Mended for P {}

/// Some projections that take the log together, each by its place among them.
pub(super) trait Together {
    /// How many there are.
    fn count(&self) -> usize;
    /// The projection at a place.
    fn kept(&mut self, index: usize) -> Option<&mut dyn Projection>;
    /// The [`Parted`] of the projection at a place, where it parts its state by group.
    fn parted(&self, index: usize) -> Option<&dyn Parted>;
    /// The same, to be changed.
    fn parted_mut(&mut self, index: usize) -> Option<&mut dyn Parted>;
}

/// What came again in a catch-up and was not taken in place.
#[derive(Default)]
pub(super) struct Again {
    /// The ids of the events for which a group is taken again.
    ids: BTreeSet<Uuid>,
    /// The runs and the sessions that the texts of those events name, the earlier ones and the new.
    places: BTreeSet<Key>,
    /// The places of the projections that take the group again.
    of_group: BTreeSet<usize>,
    /// The places of the projections that take the whole log. Until then they are given every
    /// event but those that come again.
    pub(super) whole: BTreeSet<usize>,
    /// The groups that a projection stepped back from.
    pub(super) groups: Vec<Group>,
}

/// What the store knows of the earlier texts of the id of an event that comes again.
fn before(reader: &dyn Reader, event: &Stored) -> Result<Before, StoreError> {
    let id = event.event.id();
    let parts = (reader.difference(id)?).map_or_else(BTreeSet::new, |differs| differs.parts);
    // A store that does not give the earlier places leaves the event to the whole log. One that
    // failed does so too, and the read of the log then says it.
    let places = (reader.earlier(id, event.position.change().get()))
        .ok()
        .map(|places| places.iter().map(|at| (at.run, at.session)).collect());
    Ok(Before::new(parts, places))
}

/// The runs and the sessions that the texts of the id of an event name, the earlier ones and the
/// event itself, or `None` where one of them names neither, or is not known.
fn places_of(event: &Stored, before: &Before) -> Option<BTreeSet<Key>> {
    let own = (event.stated.run, event.stated.session);
    let mut keys = BTreeSet::new();
    for (run, session) in before.places()?.iter().chain([&own]) {
        if run.is_none() && session.is_none() {
            return None;
        }
        keys.extend(run.map(Key::Run));
        keys.extend(session.map(Key::Session));
    }
    Some(keys)
}

/// Gives an event that comes again to each projection by the first step of the module doc that
/// is exact, and notes in `again` what is left to do at the end of the catch-up. Where all of them
/// take the whole log already, nothing is read for it.
pub(super) fn give_again(
    set: &mut dyn Together,
    reader: &dyn Reader,
    event: &Stored,
    again: &mut Again,
) -> Result<(), StoreError> {
    if again.whole.len() == set.count() {
        return Ok(());
    }
    let before = before(reader, event)?;
    give_told(set, event, &before, again);
    Ok(())
}

/// [`give_again`], told what the store knows of the earlier texts of the id.
fn give_told(set: &mut dyn Together, event: &Stored, before: &Before, again: &mut Again) {
    let places = places_of(event, before);
    let mut of_group = false;
    for index in 0..set.count() {
        if again.whole.contains(&index) {
            continue;
        }
        let Some(kept) = set.kept(index) else {
            continue;
        };
        if before.same_kind() && !kept.reads().takes(event) {
            continue;
        }
        if (set.parted_mut(index)).is_some_and(|parted| parted.takes_again(event, before))
            || (set.kept(index)).is_some_and(|kept| kept.replace(event))
        {
            continue;
        }
        if places.is_some() && set.parted(index).is_some() {
            again.of_group.insert(index);
            of_group = true;
        } else {
            again.of_group.remove(&index);
            again.whole.insert(index);
        }
    }
    if of_group {
        again.places.extend(places.unwrap_or_default());
        again.ids.insert(event.event.id());
    }
}

/// Whether every place at which the log held the id of an event before is one that a projection
/// holds: the session that the text named, or its run where it named no session. One that none
/// holds is of a group that they forgot. `false` where the store does not give those places.
fn held(set: &dyn Together, before: &Before) -> bool {
    let place_held = |(run, session): &(Option<RunId>, Option<SessionId>)| {
        let place = session.map(Key::Session).or(run.map(Key::Run));
        place.is_none_or(|place| holds(set, &place))
    };
    (before.places()).is_some_and(|places| places.iter().all(place_held))
}

/// Takes the groups of the events that came again once more, up to the change `until`: each
/// projection that asked for it steps back from them and takes their events again, each id once.
/// One that cannot step back is left to the whole log, and so is each where the events show that
/// the group is not whole: one of them names a run or a session outside it, whose other events
/// the projections hold still.
pub(super) fn groups_again(
    set: &mut dyn Together,
    reader: &dyn Reader,
    page: NonZeroUsize,
    until: u64,
    again: &mut Again,
) -> Result<(), StoreError> {
    let of_group = core::mem::take(&mut again.of_group);
    if of_group.is_empty() {
        return Ok(());
    }
    // Where a projection keeps a record of a group, parts folded from the group and hold their
    // own events, and the projection keeps what they left: the group's own events come again. A
    // session of its runs that stands beside it is no such part, so the group is not whole.
    let groups: Vec<(Group, Through)> = standing(set, &again.places)
        .into_iter()
        .map(|group| {
            let parted = (0..set.count())
                .filter_map(|index| set.parted(index))
                .any(|parted| parted.record(&group).is_some());
            let through = if parted { Through::Own } else { Through::All };
            (group, through)
        })
        .collect();
    again.groups = groups.iter().map(|(group, _)| group.clone()).collect();
    let within = |key: &Key| {
        (groups.iter()).any(|(group, _)| match key {
            Key::Run(run) => group.runs.contains(run),
            Key::Session(session) => group.sessions.contains(session),
            _ => false,
        })
    };
    for (group, _) in (groups.iter()).filter(|(_, through)| *through == Through::Own) {
        for run in &group.runs {
            let ids = reader.ids_of(&Scope::Run(*run), until, page)?;
            let sessions: BTreeSet<SessionId> = ids.into_iter().filter_map(|(_, of)| of).collect();
            let mut outside = (sessions.into_iter().map(Key::Session)).filter(|key| !within(key));
            if outside.any(|key| holds(set, &key)) {
                again.whole.extend(of_group);
                return Ok(());
            }
        }
    }
    let mut takes = Vec::new();
    for index in of_group {
        let stepped = (set.parted_mut(index)).is_some_and(|parted| {
            (groups.iter()).all(|(group, _)| parted.step_back(group, &again.ids))
        });
        if stepped {
            takes.push(index);
        } else {
            again.whole.insert(index);
        }
    }
    if takes.is_empty() {
        return Ok(());
    }
    let (mut taken, mut open) = (BTreeSet::new(), false);
    for (group, through) in &groups {
        events_of(reader, group, *through, until, page, &mut |event| {
            let named = (event.stated.run.map(Key::Run).into_iter())
                .chain(event.stated.session.map(Key::Session));
            open = (named.filter(|key| !within(key)))
                .any(|key| *through == Through::All || holds(set, &key));
            if open {
                return ControlFlow::Break(());
            }
            if taken.insert(event.event.id()) {
                for index in &takes {
                    apply(set, *index, event);
                }
            }
            ControlFlow::Continue(())
        })?;
        if open {
            again.whole.extend(takes);
            break;
        }
    }
    Ok(())
}

/// Whether one of the projections holds a run or a session.
fn holds(set: &dyn Together, key: &Key) -> bool {
    (0..set.count())
        .filter_map(|index| set.parted(index))
        .any(|parted| parted.holds(key))
}

/// The groups in memory that the runs and the sessions of `places` are of, each once, as the
/// projections that name groups give them. A run or a session that none of them holds is a group
/// of its own.
fn standing(set: &dyn Together, places: &BTreeSet<Key>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for place in places {
        let named = match place {
            Key::Run(run) => *run,
            Key::Session(session) => RunId::derived(*session),
            _ => continue,
        };
        let holds = |group: &Group| match place {
            Key::Run(run) => group.runs.contains(run),
            Key::Session(session) => group.sessions.contains(session),
            _ => false,
        };
        if groups.iter().any(holds) {
            continue;
        }
        let mut found: Option<Group> = None;
        for group in (0..set.count())
            .filter_map(|index| set.parted(index))
            .filter_map(|parted| parted.standing(place))
        {
            match &mut found {
                Some(found) => found.join(group),
                None => found = Some(group),
            }
        }
        let mut group = found.unwrap_or_else(|| {
            let mut alone = Group::of(named);
            alone.runs.clear();
            alone
        });
        group.add(place.clone());
        // Two places that several projections link in part are of one group.
        while let Some(at) = groups.iter().position(|other| {
            !other.runs.is_disjoint(&group.runs) || !other.sessions.is_disjoint(&group.sessions)
        }) {
            let mut other = groups.swap_remove(at);
            other.join(group);
            group = other;
        }
        groups.push(group);
    }
    groups
}

/// Gives an event to the projection at a place, where it reads its kind.
fn apply(set: &mut dyn Together, index: usize, event: &Stored) {
    if let Some(kept) = set.kept(index)
        && kept.reads().takes(event)
    {
        kept.apply(event);
    }
}

/// Rebuilds the projections at some places together, in one pass over the log up to `until`, or to
/// its end, and gives the position reached: the rule of the contract's `rebuild`, with every change
/// after `until` left for the next catch-up, so that an event that a writer appended since is
/// taken once.
pub(super) fn whole_again(
    set: &mut dyn Together,
    which: &BTreeSet<usize>,
    reader: &dyn Reader,
    page: NonZeroUsize,
    until: Option<Position>,
) -> Result<Option<Position>, StoreError> {
    if which.is_empty() {
        return Ok(until);
    }
    'pass: for _ in 0..MOST_PASSES {
        for index in which {
            if let Some(kept) = set.kept(*index) {
                kept.reset();
            }
        }
        let mut taken = BTreeSet::new();
        let mut at: Option<Position> = None;
        loop {
            let read = match reader.read(&Scope::All, at.as_ref(), page) {
                Ok(read) => read,
                Err(ReadError::Stale(_)) => continue 'pass,
                Err(ReadError::Store(error)) => return Err(error),
            };
            for entry in &read.entries {
                if until.is_some_and(|until| entry.position().change() > until.change()) {
                    return Ok(until);
                }
                let Some(event) = entry.event() else {
                    continue;
                };
                let first = taken.insert(event.event.id());
                for index in which {
                    if event.again && !first {
                        if !(set.kept(*index)).is_none_or(|kept| kept.replace(event)) {
                            continue 'pass;
                        }
                    } else {
                        apply(set, *index, event);
                    }
                }
            }
            at = read.until.or(at);
            let reached = (at.zip(until)).is_some_and(|(at, until)| at.change() >= until.change());
            if !read.more || reached {
                return Ok(until.or(at));
            }
        }
    }
    let names: Vec<&str> = (which.iter())
        .filter_map(|index| set.kept(*index).map(|kept| kept.name()))
        .collect();
    Err(StoreError::new(format!(
        "the store changed under each of {MOST_PASSES} passes of a rebuild of the projections {names:?}"
    )))
}

/// Projections that the caller of [`catch_up_mended`] holds.
struct Lent<'a, 'p>(&'a mut [&'p mut dyn Mended]);

impl Together for Lent<'_, '_> {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn kept(&mut self, index: usize) -> Option<&mut dyn Projection> {
        let kept = self.0.get_mut(index)?;
        Some(&mut **kept)
    }

    fn parted(&self, index: usize) -> Option<&dyn Parted> {
        let kept = self.0.get(index)?;
        Some(&**kept)
    }

    fn parted_mut(&mut self, index: usize) -> Option<&mut dyn Parted> {
        let kept = self.0.get_mut(index)?;
        Some(&mut **kept)
    }
}

/// What [`catch_up_mended`] did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reached {
    /// The position reached, `None` where the store holds nothing.
    pub at: Option<Position>,
    /// Whether the projections were built from the whole log, so that they hold every group of it,
    /// those that the caller made them forget among them.
    pub rebuilt: bool,
}

/// Follows the log with projections that the caller holds, from the position that they reached, as
/// `contract::catch_up` does with one: each page is read once for them all, and an event that
/// comes again costs what the group that it is of costs (the module doc). Where one of them needs
/// the whole log, with no position yet or after a position that the store no longer knows, all of
/// them are built from it, in one pass. Where the store fails, what they hold is not to be used.
///
/// It knows no folded rows, so its net for a group that the caller made the projections forget is
/// the whole log: where an event comes again in place of one whose session, or whose run where it
/// named none, no projection holds, they are all built from the log, with every group of it, and
/// [`Reached::rebuilt`] says so. A new event of such a group is given as any other, and the caller
/// brings the group back for it, as [`super::Followers::back`] does.
pub fn catch_up_mended(
    projections: &mut [&mut dyn Mended],
    reader: &dyn Reader,
    after: Option<&Position>,
    page: NonZeroUsize,
) -> Result<Reached, StoreError> {
    let mut set = Lent(projections);
    let every: BTreeSet<usize> = (0..set.count()).collect();
    // All of them take the log, so its end is the position of each.
    let whole = |set: &mut Lent<'_, '_>| {
        let at = whole_again(set, &every, reader, page, None)?;
        Ok(Reached { at, rebuilt: true })
    };
    let Some(mut at) = after.copied() else {
        return whole(&mut set);
    };
    let mut again = Again::default();
    loop {
        let read = match reader.read(&Scope::All, Some(&at), page) {
            Ok(read) => read,
            Err(ReadError::Stale(_)) => return whole(&mut set),
            Err(ReadError::Store(error)) => return Err(error),
        };
        for event in read.entries.iter().filter_map(Entry::event) {
            if event.again {
                if again.whole.len() < every.len() {
                    let before = before(reader, event)?;
                    if held(&set, &before) {
                        give_told(&mut set, event, &before, &mut again);
                    } else {
                        again.whole.clone_from(&every);
                    }
                }
                continue;
            }
            for index in &every {
                apply(&mut set, *index, event);
            }
        }
        at = read.until.unwrap_or(at);
        if !read.more {
            break;
        }
    }
    groups_again(&mut set, reader, page, at.change().get(), &mut again)?;
    if !again.whole.is_empty() {
        return whole(&mut set);
    }
    Ok(Reached {
        at: Some(at),
        rebuilt: false,
    })
}

#[cfg(test)]
mod tests;
