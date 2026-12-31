//! The sessions that nothing sees: a session that no hook watches and no record names, and whose
//! transcript the importer does not follow, or follows in a folder that no longer reads, is seen
//! by nothing once its harness is gone, as a harness that crashed under a session whose hooks named
//! no process, or one whose transcript is kept where the importer does not look. Its run would
//! stand, and the memory of the daemon would hold it, for as long as the daemon runs. So on the
//! tick of the ends, after the quiet sessions and within the same budget of time of the writer
//! (`quiet.rs`, The end), the hub ends `lost` each session that came due here and that:
//!
//! - the tree holds, started or only met, with no end, and Hive did not launch, or did and holds no more
//!   (A session that Hive launched, below);
//! - the watch of the harnesses does not hold, and no harness that it knows may still wait in
//!   (`Watched::may_wait`): no hook and no record of this node names a live process of it, by the id
//!   and the time at which the system made the process (`watch.rs`);
//! - no look of the importer read on in its transcripts, or first found them, within the day
//!   (`Quiet::moved_since`, which counts every look that read, the first after a start among them,
//!   since what it reads grew while no daemon ran);
//! - whose last event lies the day ([`UNSEEN_FOR_MS`]) or more before the clock of the daemon.
//!
//! The end is at its last event, as every end `lost` is, so its group folds at the next fold, and a
//! later event of the session takes the end back. The job of the writer ends nothing where its own
//! tree holds a later sign of life of the session than the one that the tick read, as for the quiet
//! ones, so an event that came since keeps the session.
//!
//! # The day on two clocks
//!
//! The day runs from the last event of the session, by the time that the event states, and from
//! the last take of an event of it by the projections of the hub, by the clock of the daemon. A
//! session whose events still come, as a spool sent after a day with no daemon, an old transcript
//! that the importer reads, or the week of the soak, which is stamped a day and more before the
//! present of the daemon, is taken at each of its events, and so never ends while they come.
//!
//! # After a start
//!
//! The projections take the whole log at a start, so for the sessions of the log the day of the takes would run from the
//! start, and where the daemon starts again within each day no such session would ever end: it would hold up each
//! launch for good (`inbox/sender.rs`). The time in which no daemon ran says nothing of a session, but what it did
//! meanwhile waits in the spool. So for a session whose last event the projections held once the daemon had taken
//! the spool first after its start ([`Unseen::spool`]), which the next tick meets, an hour from then ([`UNSEEN_AFTER_START_MS`]) stands in the
//! place of the day of the takes. The day from its last event stands as before. Within that hour a session that runs
//! has the time to say so by a hook. Where the first passes leave a file in the spool, the hour runs
//! from the first pass that leaves none, and until then the day of the takes holds alone.
//!
//! A session that was idle for a day under a harness that runs, and whose process nobody knows, so ends an hour after a
//! start. Its next hook takes the end back, and it holds up a launch again from there.
//!
//! The projection [`Unended`] keeps each session that the tree holds with no end that stands, by
//! the change of the log of its last event, in their order, and no other: the hub asks the tree of
//! each session that an event names, so that an event takes a session back in only where it takes
//! its end back by the rule of the tree ([`Unended::settle`]). The hub keeps the changes that its
//! projections reached, each with the time of the clock at which they had reached it, at most one
//! a minute and for a day and a minute at most, whether or not a tick reads them
//! ([`Unseen::took`]), and so knows the change that they had reached a day ago: the sessions of the
//! index up to that change are due. A tick reads only the sessions that came due since the last
//! tick, and those that it found due before and that something held then ([`Unseen::due`]). A
//! session that an event takes up again leaves them, and comes due again a day after that event.
//!
//! # A session that Hive launched
//!
//! The part that holds the launched sessions lets go of none before an end of it stands in the log
//! (`launched/part.rs`), but in two cases. Of one that somebody took up by hand while the part held it still it writes no
//! end, and the resume stands in the log. Of one that was cut before its keeper started it writes none either: no harness of
//! it ever ran, so it is over whatever the log says. So where the part holds a session no more and the log holds neither an
//! end nor a resume of it, nothing of it ever ran, or the end was written and is
//! lost: the log lost it, or is a copy from before it. Nothing else would end such a session, nobody can say of it that it
//! is over (`hub/over.rs`), and while it counts as one that runs the person can accept no lost event, since the word could
//! come from there (`inbox/sender.rs`). So the tick ends it as any other, after the same waits and one of these at most in a tick, exactly where
//! (`hub/let_go.rs`):
//!
//! - the part says what it holds, and neither holds it in its memory, whatever the files of the home say, nor is launching it. While the part does not run nobody knows it,
//!   and nothing is ended;
//! - its folder is there and keeps nothing of it (`Launches::nothing_kept_of`), and so is the folder of the sessions.
//!   What is away, as with the drive that it lay on, says nothing;
//! - the log does not show that it went on after an end.
//!
//! **The last one** keeps a session that the person took up again by hand, in a terminal of theirs: the part holds nothing
//! of such a one either, and it runs. The log shows it by an end of the session that does not stand any more, whatever it
//! said, one of this tick among them, and by a resume, also where the end before it is lost. So a session that this tick
//! ended and that then goes on is not ended by it again. The events of the session are read for it, once, beside the lock of the hub:
//! what they say holds until its next event, and one that comes during the read makes them void. The tree does not say it, since it gives an end only while that stands.
//!
//! Of a lost end the row mostly still says its kind, its session and its time. An event by which the session went on at a
//! later time takes such an end back as any other, and the session is not ended. One of an earlier time does not, wherever
//! the log holds it: the importer reads the transcripts of launched sessions as well, and its lines come late. Where the
//! time is lost too, the place in the log decides, and any event behind the end that Hive did not write keeps the session.
//!
//! Where a lost row says no kind, the event may have been the end, or what came after it. So it counts as an end that is
//! lost, by its time or by its place as above. A lost row without a time counts behind any lost end that stands before it
//! in the log, also behind one whose time is known, unless its kind says that it was no resume and its source that Hive
//! wrote it. In doubt the session stays, and the person takes it up once more and ends it.
//!
//! Where nothing at all is left of the end, and the person took the session up in a harness that has no hooks of Hive,
//! nothing in the log says so. Then the doubt is that of a session which Hive did not launch: a day without a word, no
//! process that Hive knows, and a transcript that did not move.
//!
//! The end is `lost` and never `stopped`: a later start of the part takes a stop for a word of the person by which it
//! looks for the harness.
//!
//! # The first looks
//!
//! No session ends so before the first whole look of each importer of transcripts that runs since
//! the start (`quiet.rs`, The looks): before it, the records of the live processes have not reached
//! the watch, and the transcripts that move have not been read. An importer tells the hub that it
//! runs before its first look, and that it stopped where it does ([`Unseen::importing`]).
//!
//! # Open
//!
//! - The home keeps the process of each session that the watch holds under one, so that a session
//!   whose harness still runs is held over a restart (`watch/kept.rs`). One that the watch held as
//!   unanswered, or whose file did not read, and that no record names, as on Linux and macOS, where
//!   the reader skips every record for now, is held again only from the next hook that names its
//!   process. Where none comes it ends `lost` once its last event is a day old, and an hour after
//!   the restart at the earliest (After a start); its next event takes the end back.
//! - A hook of a session with no start leaves a run and an agent with no session in the tree, and
//!   nothing ends them; the session of its events is let go here, as the tree holds no session of
//!   it. Ending such a run is a later change.

use core::cell::RefCell;
use core::num::NonZeroU64;
use core::ops::Bound;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use hive_core::event::{Kind as _, ReadEvent, agent};
use hive_core::id::{AgentId, SessionId};
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};
use hive_store::log::fold::{Before, Group, Key, Parted};
use uuid::Uuid;

/// How long a session that nothing sees stands before it ends `lost`: a day, in milliseconds, from
/// its last event and from the last take of an event of it, each on its own clock (the module doc,
/// The day on two clocks). It is a day of its own, and no other hold of the daemon.
pub const UNSEEN_FOR_MS: u64 = 24 * 60 * 60 * 1000;

/// How long after the first take of the spool a session of the log that nothing sees stands at the least: an hour, in
/// milliseconds, by the clock of the daemon (the module doc, After a start).
pub const UNSEEN_AFTER_START_MS: u64 = 60 * 60 * 1000;

/// The span within which the hub keeps one time of the changes that its projections reached.
const MINUTE_MS: i64 = 60 * 1000;

/// The sessions that the tree holds with no end that stands, by the change of the log of the last
/// event of each (the module doc, The day on two clocks).
///
/// It takes each event that names a session at its change, an end among them, and the hub settles
/// what it took against the tree after each catch up of its projections ([`Unended::settle`]): a
/// session leaves where the tree holds an end of it that stands, or no start of it or of its
/// agent, as the watch lets a session go (`done` in `hub.rs`). So an event of an ended session
/// takes it back in only where it takes the end back by the rule of the tree, which alone says it,
/// and an end that does not stand, as one that states a time before the session last went on,
/// takes nothing out. An event that does not read is asked about as well: where a disk lost what it said, the
/// tree may take it that the session went on by it. Whether the tree holds an end of a session that stands changes
/// only with an event of that session, and the ingest writes the start of the agent of a session before the
/// start of the session or in the same take, so the answer at the take of the last event of a
/// session holds until its next event.
///
/// Nothing else stays in it. A group of the fold, or a session that folds as a part of one, folds
/// only once each session of it that the tree holds the start of has an end that stands
/// (`Tree::ended_of`), so nothing of a folded group stays in it: it is parted by the sessions of
/// a group, and says that it holds none, so that it never brings a group back.
///
/// An event that comes again takes a new change, which is after every other, so its session goes
/// to that change, whatever change the earlier text had. Where the texts name other sessions, or
/// this build does not read the new one, the earlier session may now stand at an earlier change,
/// which the projection does not keep: it takes the group of the event again from the log
/// ([`Parted::step_back`]). So it does where an event that names no session comes again as another
/// kind, or as the start of an agent that this build reads only now, or no more: the start of an
/// agent is lost or comes back with it, and with that each session of the agent leaves or comes
/// in, of which the event names none to ask the tree of. A start that stays one, as the hook and
/// the transcript both give the start of a worker, changes nothing here.
///
/// No projection reads another, so the hub hands the tree to the settle, which changes what the
/// projection holds behind a cell: the hub reads its projections by reference, under its lock.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Unended {
    /// What it holds, which the settle changes.
    index: RefCell<Index>,
    /// The starts of each agent that this build does not read. Where one comes again and is read,
    /// the sessions of its agent come in (the doc of the type).
    unread: BTreeMap<AgentId, BTreeSet<Uuid>>,
}

/// Whether an event is the start of an agent, by the kind that its text states.
fn starts_agent(event: &Stored) -> bool {
    (event.stated.kind.as_ref()).is_some_and(|kind| kind.as_str() == agent::Started::NAME)
}

/// What [`Unended`] holds.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
struct Index {
    /// The change of the last event of each session.
    last: BTreeMap<SessionId, NonZeroU64>,
    /// The sessions by the change of their last event.
    order: BTreeMap<NonZeroU64, BTreeSet<SessionId>>,
    /// The sessions taken since the last settle, which the tree has not been asked of yet.
    unsettled: BTreeSet<SessionId>,
}

impl Unended {
    /// Whether an event is a start of an agent of which this build did not read the text before.
    fn unread(&self, event: &Stored) -> bool {
        let starts = event.stated.agent.and_then(|agent| self.unread.get(&agent));
        starts.is_some_and(|starts| starts.contains(&event.event.id()))
    }

    /// The change of the last event of a session that has no end.
    pub fn last(&self, session: SessionId) -> Option<NonZeroU64> {
        self.index.borrow().last.get(&session).copied()
    }

    /// The sessions whose last event lies after the change `after`, or from the first, and at or
    /// before `through`, in the order of their changes.
    pub fn between(&self, after: Option<NonZeroU64>, through: NonZeroU64) -> Vec<SessionId> {
        let from = after.map_or(Bound::Unbounded, Bound::Excluded);
        self.index
            .borrow()
            .order
            .range((from, Bound::Included(through)))
            .flat_map(|(_, sessions)| sessions.iter().copied())
            .collect()
    }

    /// Asks `ended` of each session taken since the last settle, and takes out each of which it
    /// says that the tree holds an end that stands, or no start of it (the doc of the type).
    pub fn settle(&self, ended: impl Fn(SessionId) -> bool) {
        let mut index = self.index.borrow_mut();
        for session in core::mem::take(&mut index.unsettled) {
            if ended(session) {
                index.end(session);
            }
        }
    }
}

impl Index {
    /// Takes an event of a session at a change. The events of a group come again by their runs and
    /// then by their sessions, so a later one may have come before.
    fn take(&mut self, session: SessionId, change: NonZeroU64) {
        self.unsettled.insert(session);
        let before = self.last.get(&session).copied();
        if before.is_some_and(|before| before >= change) {
            return;
        }
        if let Some(before) = before {
            self.out_of_order(session, before);
        }
        self.last.insert(session, change);
        self.order.entry(change).or_default().insert(session);
    }

    fn end(&mut self, session: SessionId) {
        if let Some(before) = self.last.remove(&session) {
            self.out_of_order(session, before);
        }
    }

    fn out_of_order(&mut self, session: SessionId, change: NonZeroU64) {
        if let Some(sessions) = self.order.get_mut(&change) {
            sessions.remove(&session);
            if sessions.is_empty() {
                self.order.remove(&change);
            }
        }
    }
}

impl Projection for Unended {
    fn name(&self) -> &'static str {
        "unended"
    }

    fn version(&self) -> u32 {
        2
    }

    fn reads(&self) -> Reads {
        Reads::All
    }

    fn apply(&mut self, stored: &Stored) {
        let session = match &stored.event {
            ReadEvent::Read(event) => event.session,
            ReadEvent::Unread(unread) => {
                if let Some(agent) = stored.stated.agent.filter(|_| starts_agent(stored)) {
                    let starts = self.unread.entry(agent).or_default();
                    starts.insert(stored.event.id());
                }
                unread.session()
            }
        };
        if let Some(session) = session {
            self.index.get_mut().take(session, stored.position.change());
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

impl Parted for Unended {
    fn forget(&mut self, group: &Group) {
        (group.agents.iter()).for_each(|agent| drop(self.unread.remove(agent)));
        let index = self.index.get_mut();
        for session in &group.sessions {
            index.end(*session);
            index.unsettled.remove(session);
        }
    }

    /// It holds no session for a group that folded, and names none (the doc of the type).
    fn holds(&self, _: &Key) -> bool {
        false
    }

    /// In place, where every text of the id names one session and this build reads the new one, and
    /// where none of them names a session and they are of one kind: it keeps nothing of such an
    /// event, and the start of an agent, of which this build read the text before too, neither
    /// comes nor goes.
    fn takes_again(&mut self, event: &Stored, before: &Before) -> bool {
        let read = matches!(event.event, ReadEvent::Read(_));
        let taken = if event.stated.session.is_some() {
            read
        } else {
            before.same_kind() && (!starts_agent(event) || (read && !self.unread(event)))
        };
        let taken = taken && before.same_tree();
        if taken {
            self.apply(event);
        }
        taken
    }

    fn step_back(&mut self, group: &Group, _: &BTreeSet<Uuid>) -> bool {
        self.forget(group);
        true
    }
}

/// What the hub keeps of the sessions that nothing sees (the module doc).
#[derive(Default, Debug)]
pub struct Unseen {
    /// The changes that the projections reached, each with the time of the clock of the daemon at
    /// which they had reached it, oldest first, at most one a minute, for a day and a minute.
    taken: VecDeque<(Timestamp, NonZeroU64)>,
    /// Whether the daemon took all that the spool held since its start.
    spool: Arc<AtomicBool>,
    /// The time of the first tick that met the spool taken, and the change that the projections had reached then.
    start: Option<(Timestamp, NonZeroU64)>,
    /// The change up to which a tick read the sessions due.
    read: Option<NonZeroU64>,
    /// The sessions that a tick found due and that it neither ended nor let go.
    held: BTreeSet<SessionId>,
    /// The harnesses whose importer of transcripts runs.
    importers: BTreeSet<String>,
}

/// What a tick makes of a session that came due (the module doc).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fate {
    /// It ended, the tree holds no session of it, an event took it up again since it came due, or
    /// Hive launched it and it went on after an end: it leaves the sessions due, and comes due again after its next event.
    LetGo,
    /// Something holds it now: the watch, a transcript that moved within the day, or a last event
    /// within the day. A later tick reads it again.
    Held,
    /// It ends `lost`, at its last sign of life as the tree of the projections holds it, which the
    /// job of the end holds the tree of the writer to.
    Ends(Timestamp),
    /// It would end so, and Hive launched it: that is for the launches and the log to say (the module doc, A session that
    /// Hive launched).
    Launched(Timestamp),
}

impl Unseen {
    /// Keeps that the projections reached the change `change` by the time `at` of the clock of the
    /// daemon: a later time of the same minute takes the place of the one before it, so that a
    /// session is counted as taken at the end of its minute at the latest, never before it was. It
    /// forgets the times that no tick at `at` or later needs, whether or not a tick reads them, so
    /// that it keeps a day and a minute of them at most while no tick does, as before the first
    /// whole look of an importer (`Unseen::forget`).
    ///
    /// The first time after the spool was taken is that of the start as well (the module doc, After a start).
    pub fn took(&mut self, at: Timestamp, change: NonZeroU64) {
        if self.spool.load(Ordering::SeqCst) {
            self.start.get_or_insert((at, change));
        }
        if let Some(last) = self.taken.back_mut() {
            if last.1 >= change {
                return;
            }
            if last.0.unix_millis().div_euclid(MINUTE_MS) == at.unix_millis().div_euclid(MINUTE_MS)
            {
                *last = (at, change);
                return;
            }
        }
        self.taken.push_back((at, change));
        self.forget(at);
    }

    /// What the drain sets once it took all that the spool held (the module doc, After a start). It is shared, so that a pass of
    /// the drain with nothing to hand waits for no call on the hub.
    pub fn spool(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.spool)
    }

    /// Forgets each time of the takes that lies a day or more before `now`, but the latest of them:
    /// a tick at `now` reads up to that one, and a tick at a later time up to it or to a later one,
    /// so that no tick needs those before it. Gives the time a day before `now`, in milliseconds.
    fn forget(&mut self, now: Timestamp) -> i64 {
        let day = i64::try_from(UNSEEN_FOR_MS).unwrap_or(i64::MAX);
        let until = now.unix_millis().saturating_sub(day);
        while self
            .taken
            .get(1)
            .is_some_and(|(at, _)| at.unix_millis() <= until)
        {
            self.taken.pop_front();
        }
        until
    }

    /// The sessions due at `now`: those that came due since the last tick, which the last event of
    /// each makes due, taken a day or more before `now`, or of the log as the daemon had taken the spool an hour or more
    /// before `now`, and those found due before and held. It forgets the times that it no longer needs.
    pub fn due(&mut self, unended: &Unended, now: Timestamp) -> Vec<SessionId> {
        let until = self.forget(now);
        let of_the_takes = (self.taken.front())
            .filter(|(at, _)| at.unix_millis() <= until)
            .map(|(_, change)| *change);
        let of_the_start = (self.start)
            .filter(|(at, _)| past(*at, now, UNSEEN_AFTER_START_MS))
            .map(|(_, change)| change);
        let through = of_the_takes.max(of_the_start);
        if let Some(through) =
            through.filter(|through| self.read.is_none_or(|read| read < *through))
        {
            self.held.extend(unended.between(self.read, through));
            self.read = Some(through);
        }
        self.held.iter().copied().collect()
    }

    /// The change up to which a tick read the sessions due.
    pub fn read(&self) -> Option<NonZeroU64> {
        self.read
    }

    /// Lets a session go (`Fate::LetGo`).
    pub fn let_go(&mut self, session: SessionId) {
        self.held.remove(&session);
    }

    /// Keeps whether the importer of transcripts of `harness` runs (the module doc, The first
    /// looks).
    pub fn importing(&mut self, harness: &str, runs: bool) {
        if runs {
            self.importers.insert(harness.to_owned());
        } else {
            self.importers.remove(harness);
        }
    }

    /// The harnesses whose importer of transcripts runs.
    pub fn importers(&self) -> impl Iterator<Item = &str> {
        self.importers.iter().map(String::as_str)
    }
}

/// Whether the last event of a session, `last`, lies [`UNSEEN_FOR_MS`] or more before `now`, the
/// clock of the daemon.
pub fn held_past(last: Option<Timestamp>, now: Timestamp) -> bool {
    last.is_some_and(|last| past(last, now, UNSEEN_FOR_MS))
}

/// Whether `since` lies `span` milliseconds or more before `now`.
fn past(since: Timestamp, now: Timestamp, span: u64) -> bool {
    now.since(since).is_some_and(|gone| u64::from(gone) >= span)
}

#[cfg(test)]
mod tests {
    use hive_core::clock::Draw;
    use hive_core::id::RANDOM_BYTES;

    use super::*;

    fn at(minutes: i64) -> Timestamp {
        Timestamp::from_unix_millis(1_893_456_000_000 + minutes * MINUTE_MS).expect("a time")
    }

    fn change(n: u64) -> NonZeroU64 {
        NonZeroU64::new(n).expect("not zero")
    }

    fn session(n: u8) -> SessionId {
        let mut random = [0; RANDOM_BYTES];
        random[0] = n;
        Draw::given(at(0), random).id(SessionId::new)
    }

    fn unended(sessions: &[(u8, u64)]) -> Unended {
        let mut unended = Unended::default();
        for (n, change) in sessions {
            unended
                .index
                .get_mut()
                .take(session(*n), self::change(*change));
        }
        unended
    }

    /// A session is due a day after the minute at which the projections took its last event, and
    /// not before; a tick reads only what came due since the last, and keeps what it holds.
    #[test]
    fn a_session_is_due_a_day_after_its_last_take_and_read_once() {
        const DAY: i64 = 24 * 60;
        let mut unseen = Unseen::default();
        unseen.took(at(0), change(2));
        unseen.took(at(5), change(4));
        let index = unended(&[(1, 2), (2, 4)]);
        assert_eq!(
            unseen.due(&index, at(DAY - 1)),
            Vec::new(),
            "a minute short"
        );
        assert_eq!(unseen.due(&index, at(DAY)), [session(1)]);
        assert_eq!(
            unseen.due(&index, at(DAY + 4)),
            [session(1)],
            "held, and the session 2 is not due"
        );
        unseen.let_go(session(1));
        let due = unseen.due(&index, at(DAY + 5));
        assert_eq!(due, [session(2)], "read once: the session 1 was let go");
        assert_eq!(unseen.taken.len(), 1, "the times before are forgotten");
    }

    /// A session of the log is due an hour after the first take of the spool, and one whose event came after that take a
    /// day after its own. Only the first take of the spool counts, and before it nothing is due by it.
    #[test]
    fn a_session_of_the_log_is_due_an_hour_after_the_first_take_of_the_spool() {
        const DAY: i64 = 24 * 60;
        let mut unseen = Unseen::default();
        let index = unended(&[(1, 2), (2, 4)]);
        unseen.took(at(0), change(2));
        assert_eq!(unseen.due(&index, at(90)), Vec::new(), "no spool was taken");
        unseen.spool().store(true, Ordering::SeqCst);
        unseen.took(at(100), change(2));
        unseen.took(at(101), change(4));
        assert_eq!(unseen.due(&index, at(159)), Vec::new(), "a minute short");
        assert_eq!(unseen.due(&index, at(160)), [session(1)]);
        unseen.let_go(session(1));
        assert_eq!(unseen.due(&index, at(100 + DAY)), Vec::new());
        assert_eq!(unseen.due(&index, at(101 + DAY)), [session(2)]);
    }

    /// The events of a group come again by its runs and then by its sessions, so one that names a
    /// session and no run comes after later ones of that session: the last stays the last.
    #[test]
    fn an_event_that_comes_again_after_a_later_one_of_its_session_moves_it_to_no_earlier_change() {
        let index = unended(&[(1, 4), (2, 9), (1, 7), (2, 3)]);
        assert_eq!(index.last(session(2)), Some(change(9)));
        assert_eq!(index.between(None, change(6)), Vec::new());
        assert_eq!(
            index.between(None, change(9)),
            [session(1), session(2)],
            "each stands once, at its last event"
        );
        assert!(
            index == unended(&[(1, 7), (2, 9)]),
            "in whatever order the events came"
        );
    }

    /// Two takes of one minute keep the later, so that a session is never counted as taken before
    /// it was; a change that does not grow keeps nothing.
    #[test]
    fn a_minute_keeps_its_latest_take() {
        let mut unseen = Unseen::default();
        let second = Timestamp::from_unix_millis(at(0).unix_millis() + 30_000).expect("a time");
        unseen.took(at(0), change(1));
        unseen.took(second, change(3));
        unseen.took(at(1), change(3));
        assert_eq!(unseen.taken, [(second, change(3))]);
    }

    /// A session that the settle finds ended leaves the order, a later event of it puts it back at
    /// its change, and the settle asks only of the sessions taken since the last.
    #[test]
    fn a_settle_takes_an_ended_session_out_and_a_later_event_puts_it_back() {
        let mut unended = unended(&[(1, 2), (2, 3)]);
        let asked = core::cell::RefCell::new(Vec::new());
        unended.settle(|of| {
            asked.borrow_mut().push(of);
            of == session(1)
        });
        assert_eq!(asked.take(), [session(1), session(2)]);
        assert_eq!(unended.between(None, change(9)), [session(2)]);
        unended.index.get_mut().take(session(1), change(7));
        unended.index.get_mut().take(session(2), change(8));
        unended.settle(|of| {
            asked.borrow_mut().push(of);
            false
        });
        assert_eq!(asked.take(), [session(1), session(2)], "each once");
        assert_eq!(
            unended.between(Some(change(3)), change(9)),
            [session(1), session(2)]
        );
        unended.settle(|_| true);
        assert_eq!(
            unended.between(None, change(9)),
            [session(1), session(2)],
            "nothing taken since"
        );
        assert_eq!(
            unended.index.borrow().order.len(),
            2,
            "no change is left empty"
        );
    }

    /// The times of the takes keep to a day and a minute while no tick reads them, as before the
    /// first whole look of an importer that never comes, and a tick that reads them at last finds
    /// what it would have found with every time kept.
    #[test]
    fn the_times_of_the_takes_keep_to_a_day_and_a_minute_while_no_tick_reads_them() {
        const DAY: i64 = 24 * 60;
        let of = |minute: i64| change(u64::try_from(minute + 1).expect("a change"));
        let mut unseen = Unseen::default();
        for minute in 0..3 * DAY {
            unseen.took(at(minute), of(minute));
        }
        assert_eq!(
            unseen.taken.len(),
            usize::try_from(DAY + 1).expect("a length"),
            "a day and a minute: Unseen::took in crates/hive/src/daemon/unseen.rs"
        );
        let index = unended(&[(1, 11), (2, 2 * 60 * 24), (3, 2 * 60 * 24 + 1)]);
        assert_eq!(
            unseen.due(&index, at(3 * DAY - 1)),
            [session(1), session(2)],
            "due up to the change taken a day before"
        );
    }
}
