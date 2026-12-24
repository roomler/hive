//! What the tick of the daemon writes for the inbox: the expiry of an item whose deadline passed
//! with no answer, the withdrawal of an item whose cause went away, and the take of a standing
//! rule that takes the recommendation of an item after a wait ([`takes`]).
//!
//! The daemon asks [`due`] after each commit that the inbox reads and at [`next`], which its
//! timers hold. The time is the daemon's clock (`hive_core::clock::Clock`), and a test moves a
//! simulated one. Only an item that waits falls due, so what the daemon wrote closes the item and
//! is not due again.
//!
//! The cause of an item goes away with the earliest of these: the end of its session, for a
//! permission, a question or a session that was done, which wait on their session; the harness's
//! decision of the request, or what ends the request undecided ([`Inbox::ended`]), for a permission; a
//! new turn of its session after it was raised, for a session that was done. An end that the session went
//! on after, before the item was raised, takes nothing away. Any other kind outlives its session:
//! a failure of a crashed session sits at the session that its crash ended, and an exposed secret
//! is still live after the session that showed it. Where both the deadline and a cause have
//! passed, the earlier decides, and the cause where they fall at one time.
//!
//! A cause whose event is later than `now` is not due yet. The daemon asks again after the commit
//! of each event that the inbox reads, so the withdrawal falls due with the next commit at or
//! after that time, and [`next`] sets no timer for it.

use hive_core::event::EventId;
use hive_core::id::{ProjectId, RunId};
use hive_core::name::RuleName;
use hive_core::needs::{NeedsYouId, NeedsYouKind};
use hive_core::time::Timestamp;

use super::item::{Entry, State};
use super::record::{Inbox, Key};
use super::rules::{self, Case, Decision, StandingRule};
use super::way::way;

/// One thing due.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Due {
    /// An item's deadline passed with no answer: the event `needs_you.expired`.
    Expire {
        /// The item.
        item: NeedsYouId,
    },
    /// What an item asked about went away: the event `needs_you.withdrawn`.
    Withdraw {
        /// The item.
        item: NeedsYouId,
        /// The event that took its cause away.
        cause: EventId,
    },
}

/// The event that took the cause of an item away, the earliest by time and then by id.
pub fn cause(inbox: &Inbox, entry: &Entry) -> Option<Key> {
    let asked = match &entry.raised.kind {
        NeedsYouKind::Permission { request } => inbox.request(*request),
        _ => None,
    };
    let waits_on_session = matches!(
        entry.raised.kind,
        NeedsYouKind::Permission { .. } | NeedsYouKind::Question {} | NeedsYouKind::Done {}
    );
    // What the inbox holds of a request says when its session ended for it.
    let session = entry
        .session
        .filter(|_| waits_on_session && asked.is_none())
        .and_then(|session| inbox.session_ended(session, entry.raised_at));
    let own = match &entry.raised.kind {
        NeedsYouKind::Permission { request } => {
            let decided = inbox.decided(*request).map(|(key, _)| key);
            let ended = asked.and_then(|asked| inbox.ended(asked));
            decided.into_iter().chain(ended).min()
        }
        NeedsYouKind::Done {} => entry
            .session
            .and_then(|session| inbox.prompted(session, entry.raised_at)),
        _ => None,
    };
    session.into_iter().chain(own).min()
}

/// What is due of an item that waits, at `now`.
pub(super) fn falls(inbox: &Inbox, entry: &Entry, now: Timestamp) -> Option<Due> {
    let item = entry.raised.id;
    let cause = cause(inbox, entry).filter(|(at, _)| *at <= now);
    let deadline = entry
        .raised
        .deadline
        .filter(|deadline| *deadline <= now && entry.state() == State::Open);
    match (cause, deadline) {
        (Some((at, _)), Some(deadline)) if deadline < at => Some(Due::Expire { item }),
        (Some((_, cause)), _) => Some(Due::Withdraw { item, cause }),
        (None, Some(_)) => Some(Due::Expire { item }),
        (None, None) => None,
    }
}

/// What is due at `now`, in the order of the numbers of the items.
pub fn due(inbox: &Inbox, now: Timestamp) -> Vec<Due> {
    inbox
        .waiting()
        .iter()
        .filter_map(|entry| falls(inbox, entry, now))
        .collect()
}

/// The next time an item expires after `now`, for the daemon's timers. A withdrawal falls due
/// with the event of its cause, which the daemon follows, and needs no timer.
pub fn next(inbox: &Inbox, now: Timestamp) -> Option<Timestamp> {
    inbox
        .waiting()
        .iter()
        .filter(|entry| entry.state() == State::Open)
        .filter_map(|entry| entry.raised.deadline)
        .filter(|deadline| *deadline > now)
        .min()
}

/// A standing rule's take of the recommendation of an item: the event `needs_you.answered`, by
/// the rule. The item stays in the inbox with that answer in force until the person overturns it
/// or closes it (`super::item`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Take {
    /// The item.
    pub item: NeedsYouId,
    /// The rule.
    pub rule: RuleName,
    /// The project that declares it, or `None` for a rule of the installation's file.
    pub project: Option<ProjectId>,
    /// The option it takes: the recommended one.
    pub choice: u32,
}

/// The projects in which a standing rule holds for an item, which the daemon gives from the
/// registry: the project of the item's run and the projects above it, nearest first.
pub trait Projects {
    /// The projects of `run`, nearest first, or `None` for a run whose project is not known.
    /// Nothing is taken of an item of such a run: a rule of its project might ask about it.
    fn of(&self, run: RunId) -> Option<Vec<ProjectId>>;
}

/// When a rule in force takes the recommendation of an item that waits open, and what it takes, as
/// [`rules::decide`] says it of the rules in force: after the wait of the rule from the raise, or
/// where the person put the item aside past that time, once it no longer stands aside.
///
/// `None` where no rule takes it, and where nothing may be taken any more:
///
/// - The item falls due at `now` ([`due`]): its deadline passed, or its cause went away, as with
///   the end of the session that asked.
/// - Its deadline is at or before the time of the take: it expires at its deadline.
/// - The project of its run is not known ([`Projects::of`]).
///
/// It is asked of rules that hold wherever their files say. Those that the person confirmed answer in
/// the places that they confirmed alone, which [`super::confirm::in_force::InForce::take_of`] asks.
///
/// A permission is never taken here, as `decide` answers none whose call it is not given: a rule's
/// yes answers it when it is raised, from the words of its call, which the inbox does not hold.
pub fn take_of(
    inbox: &Inbox,
    entry: &Entry,
    rules: &[StandingRule],
    projects: &dyn Projects,
    now: Timestamp,
) -> Option<(Timestamp, Take)> {
    let of = match entry.run {
        Some(run) => projects.of(run)?,
        None => Vec::new(),
    };
    take_by(inbox, entry, &of, rules, now)
}

/// The same in the projects `projects` of the run of the item, nearest first.
pub(super) fn take_by(
    inbox: &Inbox,
    entry: &Entry,
    projects: &[ProjectId],
    rules: &[StandingRule],
    now: Timestamp,
) -> Option<(Timestamp, Take)> {
    if entry.state() != State::Open || falls(inbox, entry, now).is_some() {
        return None;
    }
    let case = Case {
        kind: &entry.raised.kind,
        raised_at: entry.raised_at,
        recommended: entry.raised.recommended,
        call: None,
        projects,
        reached: way(inbox, entry).reaches(),
        // The end of a deferral moves the take below, so the timer is set while it stands aside.
        aside: false,
    };
    // Asked at the raise, the rules say when they take it: at the raise for a wait of nothing.
    let (after_wait, rule, project, choice) = match rules::decide(&case, rules, entry.raised_at) {
        Decision::Now {
            rule,
            project,
            choice,
        } => (entry.raised_at, rule, project, choice),
        Decision::At {
            at,
            rule,
            project,
            choice,
        } => (at, rule, project, choice),
        Decision::Person(_) => return None,
    };
    let at = entry
        .deferred
        .map_or(after_wait, |deferral| after_wait.max(deferral.until));
    if entry.raised.deadline.is_some_and(|deadline| deadline <= at) {
        return None;
    }
    let item = entry.raised.id;
    Some((
        at,
        Take {
            item,
            rule,
            project,
            choice,
        },
    ))
}

/// What the standing rules in force take at `now`: the recommendation of each item that waits
/// open and whose wait has passed, in the order of the numbers of the items. The daemon writes
/// each as an answer by the rule, so the item is taken and is not taken again.
///
/// The daemon asks it of the writer's own copy of the inbox, in the job that writes the takes and
/// after what [`due`] gives is written, so that an answer of the person that came first is seen
/// and its item is not taken. Where a rule's answer comes after the person's all the same, the
/// person's stays in force (`super::item::Entry::answer`).
pub fn takes(
    inbox: &Inbox,
    rules: &[StandingRule],
    projects: &dyn Projects,
    now: Timestamp,
) -> Vec<Take> {
    inbox
        .waiting()
        .iter()
        .filter_map(|entry| take_of(inbox, entry, rules, projects, now))
        .filter(|(at, _)| *at <= now)
        .map(|(_, take)| take)
        .collect()
}

/// The next time after `now` at which a rule in force takes a recommendation, for the daemon's
/// timers.
pub fn next_take(
    inbox: &Inbox,
    rules: &[StandingRule],
    projects: &dyn Projects,
    now: Timestamp,
) -> Option<Timestamp> {
    inbox
        .waiting()
        .iter()
        .filter_map(|entry| take_of(inbox, entry, rules, projects, now))
        .map(|(at, _)| at)
        .filter(|at| *at > now)
        .min()
}
