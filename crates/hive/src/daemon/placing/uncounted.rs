//! Whether Hive counts what is spent on an account that pays by a key ([`Look::on`]).
//!
//! The budget of a day of such an account holds what is counted there, and the requests of a session that Hive
//! launched come from its transcript alone. Where Hive does not read that, the day of the account stays as it was, and
//! each launch would be given the whole budget again. Whether the daemon reads the transcripts of a profile is asked
//! before each launch by the rule of the import (`daemon/launched/conversation.rs`). This look finds what any other
//! cause leaves, as an import that is off, or a harness that writes what Hive does not read.
//!
//! Hive does not count where the log holds a session of which all of this is so:
//!
//! - Hive launched it, and it was placed on the account;
//! - its model answered on the day of the look, [`COUNTED_WITHIN_MS`] before it or earlier: it called a tool, or a turn
//!   ended in order and no request of that turn failed;
//! - no request of it is counted, of any day.
//!
//! So such an account takes a launch again once a request of that session is counted, and else on the next day.
//!
//! A turn alone says nothing. One that the person stopped before the model answered and one whose request the provider
//! refused, as with a wrong key, leave nothing to count, and would close the account until the next day. So what the
//! first request of a stopped turn cost is found by nobody here. Nor does this look see that a conversation is missing
//! where the person has the telemetry of the harness reach Hive: a side request, as the one for a title, is counted from
//! there, and is taken for one of the session.
//!
//! The sessions of a day are all in the tree: what ended leaves it a day later at the earliest (`taken.rs`).

use std::collections::BTreeSet;
use std::num::NonZeroUsize;
use std::ops::ControlFlow;

use hive_claude::transcript::file::{ENDING, is_session_id};
use hive_core::event::{Data, Event, ReadEvent};
use hive_core::id::{AccountId, AgentId, SessionId};
use hive_core::placement::AccountRef;
use hive_core::spine::TurnEndCause;
use hive_core::time::Timestamp;
use hive_router::enforce::account_of;
use hive_store::contract::{Entry, ReadError, Reader, Scope};
use hive_store::projections::cost::day::Zone;
use hive_store::projections::tree::Tree;

/// How long an answer of the model may wait to be counted, in milliseconds. The import looks each five seconds.
pub const COUNTED_WITHIN_MS: u64 = 60_000;

/// How many events of a session are read at once.
const PAGE: NonZeroUsize = NonZeroUsize::new(256).expect("not zero");

/// What the daemon knows as it looks.
pub struct Look<'a> {
    /// The runs, the sessions and the placements.
    pub tree: &'a Tree,
    /// The log.
    pub log: &'a dyn Reader,
    /// The zone of the installation, in which a day is counted.
    pub zone: &'a Zone,
    /// Whether a request of the agent, hosted in the session, is counted.
    pub counted: &'a dyn Fn(SessionId, AgentId) -> bool,
}

/// A session that shows that Hive does not count what is spent on its account.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Shown {
    /// The session, by Hive's id.
    pub session: SessionId,
    /// The name of the file in which the harness keeps its conversation. The harness names it by its own id of the
    /// session. `None` where the log does not say that id.
    pub file: Option<String>,
}

impl Look<'_> {
    /// A session on `account` that shows at `at` that Hive does not count what is spent there, or `None` where none does.
    pub fn on(&self, account: AccountId, at: Timestamp) -> Option<Shown> {
        let on = AccountRef::Listed { account };
        let is_there = |session: SessionId| {
            let placements = self.tree.placements(session);
            let mut placements = placements.iter();
            placements.any(|(_, placement)| account_of(placement) == Some(&on))
        };
        let agents = (self.tree.runs().into_iter()).flat_map(|run| self.tree.agents(run.id));
        let mut sessions = agents.flat_map(|node| {
            let agent = node.agent.id;
            let sessions = self.tree.sessions(agent).into_iter();
            sessions.map(move |session| (session.id, agent))
        });
        let found = sessions.find(|(session, agent)| {
            self.tree.launched(*session)
                && is_there(*session)
                && !(self.counted)(*session, *agent)
                // Nobody knows it of one whose events do not read.
                && self.answered(*session, at).unwrap_or(true)
        });
        found.map(|(session, _)| Shown {
            session,
            file: self.file_of(session),
        })
    }

    /// The name of the file of the conversation of `session`.
    fn file_of(&self, session: SessionId) -> Option<String> {
        let mut found = None;
        let read = self.reads(session, &mut |event| {
            if let Data::SessionStarted(started) = &event.data {
                found.clone_from(&started.harness_id);
                return ControlFlow::Break(());
            }
            ControlFlow::Continue(())
        });
        let found = found.filter(|id| read.is_ok() && is_session_id(id.as_str()))?;
        Some(format!("{}{ENDING}", found.as_str()))
    }

    /// Gives `sees` the events of `session` in the order of the log, until it has what it looks for.
    fn reads(
        &self,
        session: SessionId,
        sees: &mut dyn FnMut(&Event) -> ControlFlow<()>,
    ) -> Result<(), ReadError> {
        let mut after = None;
        loop {
            let page = self
                .log
                .read(&Scope::Session(session), after.as_ref(), PAGE)?;
            for stored in page.entries.iter().filter_map(Entry::event) {
                if let ReadEvent::Read(event) = &stored.event
                    && sees(event).is_break()
                {
                    return Ok(());
                }
            }
            if !page.more {
                return Ok(());
            }
            after = page.until;
        }
    }

    /// Whether the model of `session` answered on the day of `at`, long enough before it.
    fn answered(&self, session: SessionId, at: Timestamp) -> Result<bool, ReadError> {
        let counts = |one: Timestamp| {
            self.zone.day(one) == self.zone.day(at)
                && at.unix_millis().abs_diff(one.unix_millis()) >= COUNTED_WITHIN_MS
        };
        let (mut called, mut ended, mut failed) = (false, Vec::new(), BTreeSet::new());
        self.reads(session, &mut |event| {
            match &event.data {
                Data::ToolCalled(_) if counts(event.at) => {
                    called = true;
                    return ControlFlow::Break(());
                }
                Data::TurnEnded(end) if matches!(end.cause, TurnEndCause::Finished {}) => {
                    ended.extend(counts(event.at).then_some(event.turn));
                }
                Data::ModelRequestFailed(_) => {
                    failed.insert(event.turn);
                }
                _ => {}
            }
            ControlFlow::Continue(())
        })?;
        Ok(called || ended.iter().any(|turn| !failed.contains(turn)))
    }
}
