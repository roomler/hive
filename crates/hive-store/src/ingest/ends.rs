//! The two ends that no harness reports, which the ingest writes from the source `hive` with a
//! made id and no actor: the close of a run that it opened, and the loss of a session whose
//! process is gone, at the last time that it showed life. The daemon calls both on the tick of its
//! sources.

use hive_core::clock::draw;
use hive_core::event::{Data, Event, EventFields, EventId, Source, run, session};
use hive_core::id::{AgentId, RunId, SessionId};
use hive_core::spine::{EndCause, RunOutcome};
use hive_core::time::Timestamp;

use super::{Around, Ingest, NotTaken, text_of};
use crate::contract::{Appended, Writer};
pub use crate::projections::tree::CLOSE_AFTER_MS;
use crate::projections::tree::Tree;

impl Ingest {
    /// Closes each run that [`Tree::to_close`] gives at the time of the clock: `run.ended` with the
    /// outcome `closed`, at the time that the last session of the run ended and
    /// [`CLOSE_AFTER_MS`] after it, so that the close does not depend on when the tick came. One
    /// batch for all of them, and none where no run closes. The tree holds the close only while the
    /// end that it followed stands, and gives the run again after the next end that stands.
    pub fn close_runs<W: Writer>(
        &self,
        tree: &Tree,
        writer: &mut W,
        around: &Around<'_>,
    ) -> Result<Vec<Appended>, NotTaken> {
        let mut events = Vec::new();
        for (run, at) in tree.to_close(around.clock.now()) {
            let data = run::Ended {
                outcome: RunOutcome::Closed,
            };
            events.push(self.made(at, (run, None, None), data.into(), around)?);
        }
        self.append(events, writer, around)
    }

    /// Ends a session whose process is gone and that never reported its end: `session.ended` with
    /// the cause `lost` and no harness id, in the run and under the agent that the tree holds it
    /// in, at the last time that the session showed life ([`Tree::lost_at`]) and not at the time
    /// of the clock: so the time of the session, and the close of its run [`CLOSE_AFTER_MS`] after
    /// it, do not grow with the time that Hive took to find it gone. Where that time is after the
    /// clock, as where the clock of a harness runs ahead, the end is at the time of the clock: Hive
    /// presumes no end later than its own time, and what waits on an end, as the inbox, waits on
    /// that clock. It writes nothing where the
    /// tree holds no start of the session, no start of the agent it stands under, or an end of it.
    /// An end that a harness reported stands over this one whenever it comes, and an event by which
    /// the session goes on at a later time takes it back, as a line of its transcript that the
    /// import reads late does (the module doc of the tree, What block B09 adds).
    pub fn lost<W: Writer>(
        &self,
        session: SessionId,
        tree: &Tree,
        writer: &mut W,
        around: &Around<'_>,
    ) -> Result<Vec<Appended>, NotTaken> {
        let Some((run, agent)) = tree.run_and_agent(session) else {
            return Ok(Vec::new());
        };
        let ended = tree
            .sessions(agent)
            .iter()
            .any(|record| record.id == session && record.end.is_some());
        if ended {
            return Ok(Vec::new());
        }
        let data = session::Ended {
            cause: EndCause::Lost {},
            harness_id: None,
        };
        let Some(at) = tree.lost_at(session) else {
            return Ok(Vec::new());
        };
        // Never after the clock that presumes the loss, as where the clock of a harness runs ahead.
        let at = at.min(around.clock.now());
        let tree_of = (run, Some(agent), Some(session));
        let event = self.made(at, tree_of, data.into(), around)?;
        self.append(vec![event], writer, around)
    }

    /// An event that Hive writes at a time, on the node of the home, with an id made from the clock
    /// and the entropy, and no actor.
    fn made(
        &self,
        at: Timestamp,
        (run, agent, session): (RunId, Option<AgentId>, Option<SessionId>),
        data: Data,
        around: &Around<'_>,
    ) -> Result<Event, NotTaken> {
        let id = draw(around.clock, around.entropy)
            .map_err(NotTaken::NoEntropy)?
            .id(EventId::new);
        Event::new(EventFields {
            id,
            at,
            node: self.home().node,
            source: Source::Hive,
            run: Some(run),
            agent,
            session,
            turn: None,
            actor: None,
            data,
        })
        .map_err(NotTaken::Event)
    }

    /// Appends the events as one batch, each text as the door gives it with what the door adds
    /// right after it, and nothing where there is no event.
    fn append<W: Writer>(
        &self,
        events: Vec<Event>,
        writer: &mut W,
        around: &Around<'_>,
    ) -> Result<Vec<Appended>, NotTaken> {
        if events.is_empty() {
            return Ok(Vec::new());
        }
        let mut texts = Vec::new();
        for event in &events {
            let passed = around.door.stored(text_of(event));
            texts.push(passed.text);
            texts.extend(passed.also.iter().map(text_of));
        }
        writer.append(texts).map_err(NotTaken::Store)
    }
}
