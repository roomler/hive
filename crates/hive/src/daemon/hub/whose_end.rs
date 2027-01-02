//! Where the end of a session stands that the hook of a terminal told, while somebody else is in the session still.
//!
//! The harness tells the end of its process as the end of the session, and says no process in it. The person may have a
//! session of Hive open in two terminals beside the process of Hive, and close one of them. An end that stood where it was
//! told would say that nobody is in the session but the process of Hive (`tree/last.rs` of the store), and no later turn of
//! the terminal that stays says otherwise.
//!
//! So such an end stands a millisecond before the **last start** of another process. The log says from then on that one
//! process less is in the session, and that somebody is. Which of them it was the log never said of any. It counts as many
//! starts as processes that came, and as many ends as went, which the rule of Hive's own end goes by
//! (`launched/ending.rs`).
//!
//! **The process of Hive is not the one that ended.** An end says that of the last process of before it, though. So where
//! that process runs, the word that it runs on stands right behind, as where it is the only one that is left
//! (`runs_on.rs`). Both go to the log in one batch, so no reader finds one without the other. They stand before that start
//! and not at its time, since the end of Hive's process may have to stand there later, behind the word that it runs on.
//!
//! **Who is in the session** is what the watch says: a process that a hook of the session named and that the system says to
//! run, where the last hook of it in the session was no end ([`Watched::are_in`]). So one that went on in another session
//! in the same terminal counts no more.
//!
//! An end stands at the time at which it was told where its hook names no process, where it is that of Hive's own process,
//! and where nobody else is known to be in the session.

use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::sync::Mutex;

use hive_core::clock::{Clock, Entropy, draw};
use hive_core::event::session::Resumed;
use hive_core::event::{Data, Event, EventFields, EventId, ReadEvent, Source};
use hive_core::id::SessionId;
use hive_core::time::Timestamp;
use hive_store::contract::{Entry, ReadError, Reader, Scope, StoreError};
use hive_store::projections::tree::Tree;
use hive_store::projections::tree::last::{Last, Mark};

use super::{Viewing, lock};
use crate::daemon::launched::keeper::Record;
use crate::daemon::ruled::Launches;
use crate::daemon::watch::{Called, Watched};

/// How many events one read of the log gives.
const PAGE: NonZeroUsize = NonZeroUsize::new(1000).expect("1000 is not zero");

/// Who knows which processes run, and what an event of Hive is made from.
pub(super) struct Who<'a> {
    pub(super) launches: Option<&'a dyn Launches>,
    pub(super) watch: &'a Mutex<Watched>,
    pub(super) tree: &'a Tree,
    pub(super) sources: (&'a dyn Clock, &'a dyn Entropy),
}

impl Who<'_> {
    /// The process of Hive that runs `session`.
    fn of_hive(&self, session: SessionId) -> Option<Record> {
        let runs = self.launches?.runs(&BTreeSet::from([session]));
        runs.get(&session).copied()
    }

    /// Whether another process than `process` and that of Hive is in `session`.
    fn is_another_in(&self, session: SessionId, process: Called, of_hive: Option<Record>) -> bool {
        let others = lock(self.watch).are_in(session);
        let is_known =
            |id: u32| id == process.id() || of_hive.is_some_and(|record| record.harness == id);
        others.iter().any(|other| !is_known(other.id))
    }

    /// The word of Hive that its own process runs on, behind `end`, which stands at its time.
    fn runs_on(&self, end: &Event) -> Result<Event, StoreError> {
        let id = draw(self.sources.0, self.sources.1).map_err(StoreError::new)?;
        let fields = EventFields {
            id: id.id(EventId::new),
            source: Source::Hive,
            turn: None,
            actor: None,
            data: Data::SessionResumed(Resumed {
                rotation: None,
                placement: None,
            }),
            ..end.clone().into_fields()
        };
        Event::new(fields).map_err(|error| StoreError::new(format!("no event: {error}")))
    }
}

/// Puts each end among `events`, which a hook of `process` told, to the time at which it stands, by the log that `view`
/// gives, and gives the events of Hive that belong behind them.
///
/// # Errors
///
/// Where the log does not read, or no event can be made.
pub(super) fn placed<S>(
    events: &mut [Event],
    process: Option<Called>,
    who: &Who<'_>,
    (writer, view): (&S, Viewing<S>),
) -> Result<Vec<Event>, StoreError> {
    let mut behind = Vec::new();
    let Some(process) = process else {
        return Ok(behind);
    };
    for event in events {
        let Some(session) = ended_by(event) else {
            continue;
        };
        let last = who.tree.processes(session);
        if last.and_then(Last::in_it_since).is_none() {
            continue;
        }
        let of_hive = who.of_hive(session);
        if of_hive.is_some_and(|record| record.harness == process.id())
            || !who.is_another_in(session, process, of_hive)
        {
            continue;
        }
        let mut stands = Ok(None);
        view(writer, &mut |log| stands = stands_at(log, session, event));
        let stands =
            stands.map_err(|error| StoreError::new(format!("the log does not read: {error}")))?;
        let Some((at, takes_hives_away)) = stands else {
            continue;
        };
        let fields = event.clone().into_fields();
        *event = Event::new(EventFields { at, ..fields })
            .map_err(|error| StoreError::new(format!("an end is no event: {error}")))?;
        if takes_hives_away && of_hive.is_some() {
            behind.push(who.runs_on(event)?);
        }
    }
    Ok(behind)
}

/// The session that `event` ends.
fn ended_by(event: &Event) -> Option<SessionId> {
    matches!(event.data, Data::SessionEnded(_)).then_some(event.session?)
}

/// When `end` stands, where another process is in `session` still: right before the last start of one. And whether that end
/// says of the process of Hive that it is gone, which the log held for the last one until then.
fn stands_at(
    log: &dyn Reader,
    session: SessionId,
    end: &Event,
) -> Result<Option<(Timestamp, bool)>, ReadError> {
    let (mut last, mut came) = (Last::default(), None);
    let (scope, mut after) = (Scope::Session(session), None);
    loop {
        let page = log.read(&scope, after.as_ref(), PAGE)?;
        for stored in page.entries.iter().filter_map(Entry::event) {
            let ReadEvent::Read(event) = &stored.event else {
                continue;
            };
            if let Some(mark) = Mark::of(event) {
                last.take(mark, event.at, event.id);
                if mark == Mark::Taken {
                    came = came.max(Some(event.at));
                }
            }
        }
        if !page.more || page.until.is_none() || page.until == after {
            break;
        }
        after = page.until;
    }
    let came = came.filter(|at| *at <= end.at && last.in_it_since().is_some());
    let before = |at: Timestamp| Timestamp::from_unix_millis(at.unix_millis() - 1).ok();
    let Some(at) = came.and_then(before) else {
        return Ok(None);
    };
    let was_hives = last.is_hives();
    last.take(Mark::End, at, end.id);
    Ok(Some((at, was_hives && !last.is_hives())))
}
