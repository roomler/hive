//! What became of the sessions after an accepted change: whether failures or escalations rose with the
//! sessions that ran with the new text, against those that ran with the old one.
//!
//! **Which sessions.** Each session after the acceptance says of the change what its checkout held
//! (`session.instructed`), so one in an old checkout counts as one with the old text, however late it
//! ran, where it ran in the same place as one with the new text. One that says neither, or nothing, counts
//! nowhere. Before the acceptance nobody was asked: the sessions of the [`BEFORE`] days before it ran with
//! the old text where they ran in that place.
//!
//! **The same place.** For the file of a repository it is a repository on its node, in the same project, of
//! which a session had the new text: a project can have several repositories, each with a file of that name,
//! and what fails in one says nothing of another. So a session that had another text, or the old one, says
//! nothing of where the change was made. Another clone is another repository here, since the log knows each
//! by its folder. For the person's own file, which lies in none, the place is the project of each session
//! that had the file. Where the log does not say in which repository an older session of the project ran,
//! the session counts on no side, and how many those are is told.
//!
//! **What is compared.** The share of the calls of tools that failed, by session, the share of the runs
//! that ended failed or given up, and the share of the runs in which a rule had to place a retry at a
//! higher tier, of those that the router placed itself. A run counts where every session of it counts on
//! the one side: one that had the other text, or of whose text nobody can say, may be why it failed.
//!
//! **What is a rise.** The numbers are told whatever they are. They are called a rise where there are
//! at least [`LEAST`] sessions or runs on each side, the share is higher by a quarter at least, and the
//! difference is more than twice its standard error, with each session or run as one draw: the calls of
//! one session fail together, so they are no draws of their own. With fewer draws nobody can say. It is a
//! reason to look and no proof: something else may have changed in the same days, and two changes that were
//! accepted in the same days cannot be told apart.

use std::collections::{BTreeMap, BTreeSet};

use hive_core::event::placement::Level;
use hive_core::event::session::{ChangeStands, InstructedOn, InstructionHeld};
use hive_core::event::tool::ToolOutcome;
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::finding::ProposalId;
use hive_core::id::{NodeId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::place::Spelling;
use hive_core::placement::TierSource;
use hive_core::spine::RunOutcome;
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "run.started",
    "run.ended",
    "session.started",
    "session.instructed",
    "placement.decided",
    "tool.finished",
    "workspace.recorded",
];

/// The days before an acceptance whose sessions are compared.
pub const BEFORE: i64 = 30;

/// The sessions or runs on each side at least for a difference to be called a rise.
pub const LEAST: u64 = 20;

const DAY: i64 = 24 * 60 * 60 * 1_000;

/// What is compared.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Measure {
    /// The calls of tools that failed, of those that ran. A session is one draw.
    FailedCalls,
    /// The runs that ended failed or given up, of those that ended so or met their goal.
    FailedRuns,
    /// The runs in which a retry was placed at a higher tier, of those that the router placed itself.
    EscalatedRuns,
}

impl Measure {
    /// Every measure.
    pub const ALL: [Self; 3] = [Self::FailedCalls, Self::FailedRuns, Self::EscalatedRuns];
}

/// A share, over draws that each have a part of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Share {
    /// The sessions or runs that have a part of it.
    pub draws: u64,
    /// The calls or runs that count.
    pub hits: u64,
    /// The calls or runs of which they are.
    pub of: u64,
}

/// One measure on both sides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Compared {
    /// What is compared.
    pub measure: Measure,
    /// With the old text.
    pub before: Share,
    /// With the new text.
    pub after: Share,
    /// Whether it is a rise, `None` where a side has too few draws to say.
    pub is_rise: Option<bool>,
}

/// What became of the sessions after an accepted change.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Aftermath {
    /// The sessions with the old text.
    pub before: u64,
    /// The sessions with the new text.
    pub after: u64,
    /// The sessions of the days before the acceptance that count on no side, since the log does not say in
    /// which repository of the project they ran.
    pub unknown: u64,
    /// The measures of which both sides have a part, in the order of [`Measure`].
    pub compared: Vec<Compared>,
}

/// The text that a session ran with.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Side {
    Before,
    After,
}

/// How a session stood to a change.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stood {
    On(Side),
    /// It is of the days before the acceptance, and nobody can say in which repository it ran.
    Unknown,
    /// It says nothing of the change, or that it had neither text.
    Nowhere,
}

impl Stood {
    fn side(self) -> Option<Side> {
        match self {
            Self::On(side) => Some(side),
            Self::Unknown | Self::Nowhere => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Session {
    start: EventId,
    at: Timestamp,
    run: RunId,
    workspace: WorkspaceId,
}

/// Where a workspace lies, as the log says it. What a later record says goes before what an earlier one does,
/// and one that says it before one that does not.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Lies {
    /// The folder did not resolve when it was recorded.
    Unknown,
    /// In a folder that is there: in this repository, by the key of its common folder, or in none.
    In(Timestamp, EventId, Option<Repository>),
}

/// A repository on a node, by the key of its common folder, which every checkout of it there shares.
type Repository = (NodeId, String);

#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Run {
    project: Option<ProjectId>,
    outcome: Option<RunOutcome>,
    is_placed: bool,
    is_escalated: bool,
}

/// How the sessions of a log went, and with which accepted changes they started.
///
/// A reader that follows the log gives it what comes. A call that comes again by another source counts as
/// it came first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Watched {
    /// What was before it is left out, but for the sessions, their runs and where they ran.
    since: Timestamp,
    sessions: BTreeMap<SessionId, Session>,
    workspaces: BTreeMap<WorkspaceId, Lies>,
    runs: BTreeMap<RunId, Run>,
    /// What each start says of the changes.
    held: BTreeMap<EventId, BTreeMap<ProposalId, InstructionHeld>>,
    /// The calls of each session that failed, and those that ran.
    calls: BTreeMap<SessionId, (u64, u64)>,
}

impl Watched {
    /// A fold of what the changes need that were accepted from a time on.
    pub fn of_changes_since(accepted: Timestamp) -> Self {
        let since = accepted.unix_millis().saturating_sub(BEFORE * DAY);
        Self {
            since: Timestamp::from_unix_millis(since).unwrap_or(Timestamp::MIN),
            sessions: BTreeMap::new(),
            workspaces: BTreeMap::new(),
            runs: BTreeMap::new(),
            held: BTreeMap::new(),
            calls: BTreeMap::new(),
        }
    }

    /// What became of the sessions after a proposal was accepted at a time. `project` is the project of its
    /// file, `None` for the person's own. `None` until one ran with the new text.
    pub fn after(
        &self,
        proposal: ProposalId,
        project: Option<ProjectId>,
        accepted: Timestamp,
    ) -> Option<Aftermath> {
        let stood = self.stood(proposal, project.is_none(), accepted);
        let count = |stood_as: Stood| stood.iter().filter(|one| one.1 == stood_as).count() as u64;
        let after = count(Stood::On(Side::After));
        if after == 0 {
            return None;
        }
        // The side of each run, `None` where its sessions do not all count on one.
        let mut runs: BTreeMap<RunId, Option<Side>> = BTreeMap::new();
        for (session, stood) in &stood {
            let side = stood.side();
            let run = runs.entry(self.sessions[session].run).or_insert(side);
            if *run != side {
                *run = None;
            }
        }
        let calls = stood.iter().filter_map(|(session, stood)| {
            let (failed, all) = self.calls.get(session)?;
            Some((stood.side()?, *failed, *all))
        });
        let of_runs = |part: fn(&Run) -> Option<bool>| {
            let runs = runs.iter().filter_map(move |(run, side)| {
                let is_hit = part(self.runs.get(run)?)?;
                Some(((*side)?, u64::from(is_hit), 1))
            });
            runs.collect::<Vec<_>>()
        };
        let all = [
            (Measure::FailedCalls, calls.collect::<Vec<_>>()),
            (Measure::FailedRuns, of_runs(has_failed)),
            (Measure::EscalatedRuns, of_runs(was_escalated)),
        ];
        let compared = all
            .into_iter()
            .filter_map(|(measure, draws)| compared(measure, &draws));
        Some(Aftermath {
            before: count(Stood::On(Side::Before)),
            after,
            unknown: count(Stood::Unknown),
            compared: compared.collect(),
        })
    }

    /// How each session stood to a change. `is_own` is whether it is one of the person's own file.
    fn stood(
        &self,
        proposal: ProposalId,
        is_own: bool,
        accepted: Timestamp,
    ) -> Vec<(SessionId, Stood)> {
        let held = |session: &Session| self.held.get(&session.start)?.get(&proposal);
        // The places of the change: another text at the same path may be the file of another repository.
        let mut projects = BTreeSet::new();
        let mut repositories = BTreeSet::new();
        for session in self.sessions.values() {
            let has_it = match held(session) {
                Some(InstructionHeld::Text { .. }) if is_own => true,
                Some(InstructionHeld::Text { stands, .. } | InstructionHeld::Absent { stands }) => {
                    !is_own && *stands == ChangeStands::After
                }
                Some(InstructionHeld::Unread {}) | None => false,
            };
            if !has_it {
                continue;
            }
            if let Some(project) = self.project(session) {
                projects.insert(project);
                let of = self.repository(session).flatten();
                repositories.extend(of.map(|of| (project, of)));
            }
        }
        let is_there = |session: &Session| {
            let place = self
                .project(session)
                .zip(self.repository(session).flatten());
            place.is_some_and(|place| repositories.contains(&place))
        };
        let end = accepted.unix_millis();
        let days = end.saturating_sub(BEFORE * DAY)..end;
        // One of the days before the acceptance, when nobody was asked.
        let earlier = |session: &Session| {
            let project = self.project(session)?;
            if !days.contains(&session.at.unix_millis()) || !projects.contains(&project) {
                return None;
            }
            if is_own {
                return Some(Stood::On(Side::Before));
            }
            if self.repository(session).is_none() {
                return Some(Stood::Unknown);
            }
            is_there(session).then_some(Stood::On(Side::Before))
        };
        let stood = |session: &Session| match held(session) {
            Some(InstructionHeld::Text { stands, .. } | InstructionHeld::Absent { stands }) => {
                match stands {
                    ChangeStands::After => Stood::On(Side::After),
                    ChangeStands::Before if is_own || is_there(session) => Stood::On(Side::Before),
                    ChangeStands::Before | ChangeStands::Neither => Stood::Nowhere,
                }
            }
            Some(InstructionHeld::Unread {}) => Stood::Nowhere,
            None => earlier(session).unwrap_or(Stood::Nowhere),
        };
        let all = self.sessions.iter();
        all.map(|(id, session)| (*id, stood(session))).collect()
    }

    fn project(&self, session: &Session) -> Option<ProjectId> {
        self.runs.get(&session.run)?.project
    }

    /// The repository in which a session ran, `Some(None)` where it ran in none, and `None` where the log
    /// does not say it.
    fn repository(&self, session: &Session) -> Option<Option<&Repository>> {
        match self.workspaces.get(&session.workspace)? {
            Lies::Unknown => None,
            Lies::In(_, _, repository) => Some(repository.as_ref()),
        }
    }
}

/// Whether a run failed, `None` where its end does not say it: the person stopped it, or closed it
/// without a word on its goal.
fn has_failed(run: &Run) -> Option<bool> {
    match run.outcome? {
        RunOutcome::Met => Some(false),
        RunOutcome::Failed | RunOutcome::GivenUp => Some(true),
        RunOutcome::Stopped | RunOutcome::Closed | RunOutcome::NotStarted => None,
    }
}

fn was_escalated(run: &Run) -> Option<bool> {
    run.is_placed.then_some(run.is_escalated)
}

/// One measure over the draws of both sides, each with its hits and of how many they are. `None` where a side
/// has none.
fn compared(measure: Measure, draws: &[(Side, u64, u64)]) -> Option<Compared> {
    let of = |side: Side| {
        let draws = draws.iter().filter(move |one| one.0 == side && one.2 > 0);
        draws.map(|(_, hits, of)| (*hits, *of)).collect::<Vec<_>>()
    };
    let (before, after) = (of(Side::Before), of(Side::After));
    let (was, is) = (share(&before), share(&after));
    if was.draws == 0 || is.draws == 0 {
        return None;
    }
    let (from, to) = (rate(was), rate(is));
    let error = variance(&before, was) + variance(&after, is);
    let has_enough = was.draws.min(is.draws) >= LEAST;
    let is_rise = has_enough.then(|| to >= from * 1.25 && to - from > 2.0 * error.sqrt());
    Some(Compared {
        measure,
        before: was,
        after: is,
        is_rise,
    })
}

fn share(draws: &[(u64, u64)]) -> Share {
    Share {
        draws: draws.len() as u64,
        hits: draws.iter().map(|one| one.0).sum(),
        of: draws.iter().map(|one| one.1).sum(),
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "no log holds as many calls as a float cannot count"
)]
fn float(n: u64) -> f64 {
    n as f64
}

fn rate(share: Share) -> f64 {
    float(share.hits) / float(share.of)
}

/// The variance of a rate over draws of different sizes, each of which is one draw with all that it holds.
fn variance(draws: &[(u64, u64)], share: Share) -> f64 {
    if share.draws < 2 {
        return f64::INFINITY;
    }
    let rate = rate(share);
    let squares = draws.iter().map(|(hits, of)| {
        let off = rate.mul_add(-float(*of), float(*hits));
        off * off
    });
    let draws = float(share.draws);
    let all = float(share.of);
    draws / (draws - 1.0) * squares.sum::<f64>() / (all * all)
}

impl Projection for Watched {
    fn name(&self) -> &'static str {
        "watched"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    /// An event that this build cannot read says nothing: a session whose report does not read counts
    /// nowhere, and a call of which nobody knows how it ended is none.
    fn apply(&mut self, stored: &Stored) {
        let ReadEvent::Read(event) = &stored.event else {
            return;
        };
        match (&event.data, event.run, event.session) {
            (Data::RunStarted(run), Some(id), _) => {
                self.runs.entry(id).or_default().project = Some(run.project);
            }
            (Data::SessionStarted(started), Some(run), Some(session)) => {
                let one = Session {
                    start: event.id,
                    at: event.at,
                    run,
                    workspace: started.workspace,
                };
                self.sessions.insert(session, one);
            }
            (Data::WorkspaceRecorded(one), ..) => {
                let lies = match &one.resolved {
                    None => Lies::Unknown,
                    Some(_) => {
                        let folder = one.repository.as_ref();
                        let key = folder.map(|folder| {
                            let key = Spelling::of(one.system, folder).key().to_owned();
                            (event.node, key)
                        });
                        Lies::In(event.at, event.id, key)
                    }
                };
                let known = self.workspaces.entry(one.workspace);
                let known = known.or_insert(Lies::Unknown);
                if lies > *known {
                    *known = lies;
                }
            }
            _ => {}
        }
        if event.at < self.since {
            return;
        }
        match (&event.data, event.run, event.session) {
            (Data::RunEnded(end), Some(id), _) => {
                self.runs.entry(id).or_default().outcome = Some(end.outcome);
            }
            (Data::SessionInstructed(report), ..) => {
                let InstructedOn::Started { changes } = &report.on;
                let changes = changes.iter();
                let changes = changes.map(|one| (one.proposal, one.held.clone()));
                self.held.entry(report.about).or_default().extend(changes);
            }
            (Data::PlacementDecided(decided), Some(run), _) if decided.level == Level::Enforce => {
                let run = self.runs.entry(run).or_default();
                run.is_placed = true;
                let tier = &decided.placement.reason.tier;
                run.is_escalated |= matches!(tier, TierSource::Escalation { .. });
            }
            (Data::ToolFinished(call), _, Some(session)) if !stored.again => {
                let failed = match call.outcome {
                    ToolOutcome::Ok => 0,
                    ToolOutcome::Failed => 1,
                    // The call never ran, or was cut off: that says nothing of it.
                    ToolOutcome::Refused | ToolOutcome::Interrupted => return,
                };
                let calls = self.calls.entry(session).or_default();
                calls.0 += failed;
                calls.1 += 1;
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self {
            since: self.since,
            ..Self::of_changes_since(Timestamp::MIN)
        };
    }
}

#[cfg(test)]
mod tests;
