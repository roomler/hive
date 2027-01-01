//! What the sessions of each role were given and never used, counted beside the answers of the daemon
//! (`GET /v1/proposals/sets`, `hive_analyse::optimizer::sets`).
//!
//! The count reads the log, which takes seconds where a month holds many sessions. So no request waits for it: a
//! request is given the last count with its time, and has a new one begun where the last is older than [`FRESH`]
//! or there is none. One is made at a time, however many ask, and where nobody asks there is none. It reads on a
//! reader of its own and gives way to others between two pages, and it ends with the daemon.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{Builder, JoinHandle, yield_now};

use hive_analyse::detectors::facts::Gift;
use hive_analyse::optimizer::sets::{self, Needless, RoleSet, Sets};
use hive_api::contract::cursor::Cursor;
use hive_api::contract::proposals::{
    DOUBTS_MOST, Doubt, DoubtfulUse, HeldBack, ROLES_MOST, RoleSetView, SetsCount, THINGS_MOST,
    ThingSort, UnusedSets, UnusedThing,
};
use hive_api::server::{Answer, json};
use hive_core::cost::Count;
use hive_core::id::ProjectId;
use hive_core::time::Timestamp;
use hive_store::contract::ReadError;

use super::desk::{Desk, TRIES};

const DAY: i64 = 24 * 60 * 60 * 1_000;

/// The sessions are counted that started within these milliseconds.
const WINDOW: i64 = 30 * DAY;

/// For how many milliseconds a count is given before a request has a new one made.
const FRESH: i64 = 10 * 60 * 1_000;

/// A count, with the time at which it was begun.
struct Counted {
    at: Timestamp,
    since: Timestamp,
    roles: Vec<RoleSet>,
}

#[derive(Default)]
struct Held {
    last: Option<Arc<Counted>>,
    /// The thread of the count that is made now, or of the last one.
    thread: Option<JoinHandle<()>>,
    is_counting: bool,
    /// Whether the daemon ends: nothing is begun any more.
    is_over: bool,
}

/// The counts of a daemon.
#[derive(Default)]
pub(super) struct Counts(Mutex<Held>);

impl Counts {
    fn held(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ends the count that is made now, and begins none from here on.
    pub(super) fn end(&self) {
        let thread = {
            let mut held = self.held();
            held.is_over = true;
            held.thread.take()
        };
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

/// A count under way, which is none any more once this is dropped, also where its thread panicked.
struct Counting(Arc<Desk>);

impl Drop for Counting {
    fn drop(&mut self) {
        self.0.counts.held().is_counting = false;
    }
}

impl Desk {
    /// The last count, and whether one is made now. It begins one where that is due.
    fn counts(self: &Arc<Self>) -> (Option<Arc<Counted>>, bool) {
        let now = self.tools.clock.now();
        let mut held = self.counts.held();
        let is_fresh = |last: &Arc<Counted>| {
            let age = now.unix_millis().saturating_sub(last.at.unix_millis());
            (0..FRESH).contains(&age)
        };
        let is_due = !held.last.as_ref().is_some_and(is_fresh);
        if is_due && !held.is_counting && !held.is_over {
            held.is_counting = true;
            let desk = Arc::clone(self);
            let begun = Builder::new().name("hive-sets".to_owned()).spawn(move || {
                // Made on the thread, since its end takes the lock that is held here.
                let counting = Counting(desk);
                counting.0.count(now);
            });
            match begun {
                Ok(thread) => held.thread = Some(thread),
                Err(why) => {
                    held.is_counting = false;
                    self.not_counted(&why);
                }
            }
        }
        (held.last.clone(), held.is_counting)
    }

    /// Makes the count of `at`, on the thread that is its own.
    fn count(&self, at: Timestamp) {
        let since = at.unix_millis().saturating_sub(WINDOW);
        let since = Timestamp::from_unix_millis(since).unwrap_or(Timestamp::MIN);
        match self.counted(since) {
            Ok(Some(sets)) => {
                let roles = sets.of_roles();
                self.counts.held().last = Some(Arc::new(Counted { at, since, roles }));
            }
            Ok(None) => {}
            Err(why) => self.not_counted(&why),
        }
    }

    fn counted(&self, since: Timestamp) -> Result<Option<Sets>, String> {
        let reader = self.tools.writer.reader().map_err(|why| why.to_string())?;
        let mut goes_on = || {
            yield_now();
            !self.counts.held().is_over
        };
        let mut tried = 0;
        loop {
            match Sets::counted(reader.as_ref(), since, &mut goes_on) {
                Err(ReadError::Stale(_)) if tried < TRIES => tried += 1,
                counted => return counted.map_err(|why| why.to_string()),
            }
        }
    }

    fn not_counted(&self, why: &dyn fmt::Display) {
        (self.tools.says)(format!(
            "hive daemon: what the roles were given and never used was not counted: {why}"
        ));
    }
}

/// `GET /v1/proposals/sets` for the projects `set`, or for all.
pub(super) fn told(desk: &Arc<Desk>, set: Option<BTreeSet<ProjectId>>, cursor: Cursor) -> Answer {
    let (last, counting) = desk.counts();
    let takes = |one: &&RoleSet| set.as_ref().is_none_or(|set| set.contains(&one.project));
    let roles = last.iter().flat_map(|last| &last.roles).filter(takes);
    let (roles, left_out) = first(roles, ROLES_MOST, role);
    json(
        200,
        &UnusedSets {
            cursor,
            at: desk.tools.clock.now(),
            narrowed: set.map(|set| set.into_iter().collect()),
            count: last.as_ref().map(|last| SetsCount {
                at: last.at,
                since: last.since,
            }),
            counting,
            roles,
            left_out,
        },
    )
}

/// The first `most` of `all`, each as `view` shows it, and how many more there are.
fn first<T, V>(
    all: impl Iterator<Item = T>,
    most: usize,
    view: impl Fn(T) -> V,
) -> (Vec<V>, Count) {
    let mut all = all.map(view);
    let shown = all.by_ref().take(most).collect();
    (shown, count(all.count() as u64))
}

fn count(n: u64) -> Count {
    // No log holds as many events as a count cannot hold.
    Count::new(n).unwrap_or_default()
}

fn role(of: &RoleSet) -> RoleSetView {
    let (unused, left_out) = first(of.unused.iter(), THINGS_MOST, thing);
    let (by, more) = first(of.held.by.iter(), DOUBTS_MOST, doubt);
    RoleSetView {
        project: of.project,
        role: of.role.clone(),
        sessions: count(of.sessions),
        unused,
        left_out,
        held: HeldBack {
            things: count(of.held.things),
            by,
            left_out: more,
        },
    }
}

fn thing(one: &Needless) -> UnusedThing {
    let (sort, name) = match &one.gift {
        Gift::Tool(name) => (ThingSort::Tool, name),
        Gift::Server(name) => (ThingSort::Server, name),
        Gift::Skill(name) => (ThingSort::Skill, name),
    };
    UnusedThing {
        sort,
        name: name.clone(),
        tools: count(one.tools),
        sessions: count(one.sessions),
        requests: count(one.requests),
        elsewhere: one.elsewhere,
    }
}

fn doubt(of: &sets::Doubt) -> Doubt {
    let (use_of, name) = match of {
        sets::Doubt::Unread => (DoubtfulUse::Unread, None),
        sets::Doubt::Wanted => (DoubtfulUse::SkillCall, None),
        sets::Doubt::Resources => (DoubtfulUse::Resources, None),
        sets::Doubt::Skill(name) => (DoubtfulUse::Skill, Some(name)),
        sets::Doubt::Tool(name) => (DoubtfulUse::Tool, Some(name)),
    };
    Doubt {
        use_of,
        name: name.cloned(),
    }
}

#[cfg(test)]
mod tests;
