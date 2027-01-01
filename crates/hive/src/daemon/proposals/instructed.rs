//! What the checkout of a session held of the accepted changes as the session started, written beside its
//! start as `session.instructed`, by which the sessions with the old text are told from those with the new.
//!
//! A thread follows the log, and looks once it holds a new start. It asks about the changes that were
//! accepted within [`LATELY`] and before the session began, of the project and the repository of the
//! session, and of the person's own file. Where there is none it reads no file and writes nothing.
//!
//! It says nothing of a start that is older than [`PROMPT`] once its files are read, as one that came while no
//! daemon ran, or behind a checkout in which git took long: the file may have changed since. Nor does it say
//! anything of a session on another node or on another system of this one, whose files are not those that are read
//! here.
//!
//! Where a look fails, its starts are looked at again each [`AGAIN`], as long as their minute lasts. A change whose
//! diff the store does not read just then is left out of a report that tells of others, and is asked for again.
//!
//! The stop of the daemon ends a look, and the git that it waits for. It waits for the end no longer than its
//! grace, since a disk may take its time. What the look had not recorded is left to a daemon that starts again
//! within the minute. The git of a pass of the optimizer ends the same way, and the stop waits for it here as well.

use std::collections::{BTreeMap, BTreeSet, btree_map};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

use hive_analyse::proposals::diff::Diff;
use hive_analyse::proposals::kept::{Kept, Proposals};
use hive_analyse::proposals::stands::held;
use hive_core::event::session::{Instructed, InstructedChange, InstructedOn};
use hive_core::event::workspace::System;
use hive_core::event::{Data, Event, EventFields, EventId, KindName, ReadEvent, ReportKey, Source};
use hive_core::finding::{ProposalId, ProposalVerdict};
use hive_core::id::{AgentId, ExternalId, ProjectId, RunId, SessionId, WorkspaceId};
use hive_core::time::Timestamp;
use hive_store::contract::{
    Entry, KindOrFamily, Position, Projection as _, ReadError, Reader, StoreError,
};
use tokio::runtime::{self, Runtime};

use super::desk::{Body, Desk, PAGE, TRIES};
use crate::daemon::live::Watch;
use crate::daemon::sources::Deadline;

/// A change is asked about in the sessions that start within these milliseconds after its acceptance.
const LATELY: i64 = 90 * 24 * 60 * 60 * 1_000;

/// Within how many milliseconds of a start its checkout is read.
const PROMPT: i64 = 60 * 1_000;

/// After how long a look that failed is made again.
pub(super) const AGAIN: Duration = Duration::from_secs(5);

const KINDS: &[&str] = &[
    "run.started",
    "session.started",
    "session.instructed",
    "workspace.recorded",
    "analysis.proposal_made",
    "analysis.proposal_decided",
];

/// The start of a session that nobody has looked at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Start {
    event: EventId,
    at: Timestamp,
    run: RunId,
    agent: AgentId,
    session: SessionId,
    workspace: WorkspaceId,
}

/// What the log says that a look needs, up to a position.
#[derive(Default)]
struct Known {
    after: Option<Position>,
    proposals: Proposals,
    runs: BTreeMap<RunId, ProjectId>,
    /// The workspaces on this system of this node, each with the top of its checkout where it lies in one.
    workspaces: BTreeMap<WorkspaceId, Option<PathBuf>>,
    /// The starts that have their report.
    told: BTreeSet<EventId>,
    /// The starts that came since the last look, and those of a look that failed.
    starts: Vec<Start>,
}

/// Follows the starts of the sessions.
#[derive(Default)]
pub(super) struct Follows {
    known: Known,
    /// The diffs that were read, `None` for one that is gone or is no diff.
    diffs: BTreeMap<ProposalId, Option<Diff>>,
}

impl Known {
    /// Takes what the log holds since the last time. Where the log changed under the position, all is read
    /// anew.
    fn catches_up(&mut self, desk: &Desk, reader: &dyn Reader) -> Result<(), ReadError> {
        let kinds: Vec<KindOrFamily> = KINDS
            .iter()
            .filter_map(|kind| Some(KindOrFamily::Kind((*kind).to_owned().try_into().ok()?)))
            .collect();
        let mut tried = 0;
        loop {
            let page = match reader.of_kinds(&kinds, self.after.as_ref(), PAGE) {
                Err(ReadError::Stale(_)) if tried < TRIES => {
                    tried += 1;
                    *self = Self::default();
                    continue;
                }
                page => page?,
            };
            for stored in page.entries.iter().filter_map(Entry::event) {
                self.proposals.apply(stored);
                if let ReadEvent::Read(event) = &stored.event {
                    self.takes(desk, event);
                }
            }
            self.after = page.until.or(self.after.take());
            if !page.more {
                return Ok(());
            }
        }
    }

    fn takes(&mut self, desk: &Desk, event: &Event) {
        if event.node != desk.tools.node {
            return;
        }
        match &event.data {
            Data::RunStarted(run) => {
                self.runs.extend(event.run.map(|id| (id, run.project)));
            }
            Data::WorkspaceRecorded(one) if one.system == System::here() => {
                let checkout = one.checkout.as_ref();
                let checkout = checkout.map(|folder| PathBuf::from(folder.as_str()));
                self.workspaces.insert(one.workspace, checkout);
            }
            Data::SessionInstructed(report) => {
                self.told.insert(report.about);
            }
            Data::SessionStarted(started) => {
                if let (Some(run), Some(agent), Some(session)) =
                    (event.run, event.agent, event.session)
                {
                    self.starts.push(Start {
                        event: event.id,
                        at: event.at,
                        run,
                        agent,
                        session,
                        workspace: started.workspace,
                    });
                }
            }
            _ => {}
        }
    }
}

/// Whether so many milliseconds at most went by since then.
fn is_within(now: Timestamp, at: Timestamp, most: i64) -> bool {
    now.unix_millis().saturating_sub(at.unix_millis()) <= most
}

impl Follows {
    /// Reports on the sessions that started since the last look, and gives how many reports it wrote.
    ///
    /// # Errors
    ///
    /// Why it could not, in words. The next look takes the starts of this one again.
    pub(super) fn looks(&mut self, desk: &Desk, reader: &dyn Reader) -> Result<usize, String> {
        let read = self.known.catches_up(desk, reader);
        read.map_err(|why| why.to_string())?;
        let now = desk.tools.clock.now();
        let mut starts = std::mem::take(&mut self.known.starts);
        starts
            .retain(|one| is_within(now, one.at, PROMPT) && !self.known.told.contains(&one.event));
        let wrote = self.reports(desk, now, &starts);
        if wrote.is_err() {
            self.known.starts = starts;
        }
        wrote
    }

    /// Reads what the checkouts of these starts hold, and writes the reports.
    fn reports(&mut self, desk: &Desk, now: Timestamp, starts: &[Start]) -> Result<usize, String> {
        if starts.is_empty() {
            return Ok(0);
        }
        let all = self.known.proposals.all().into_iter();
        let accepted: Vec<Kept<'_>> = all
            .filter(|one| {
                one.decision.is_some_and(|decision| {
                    decision.verdict == ProposalVerdict::Accepted
                        && is_within(now, decision.at, LATELY)
                })
            })
            .collect();
        let mut first_commits: BTreeMap<PathBuf, Option<ExternalId>> = BTreeMap::new();
        let mut first_commit = |checkout: &Path| {
            let asks = || desk.git(checkout).first_commit().ok().flatten();
            let known = first_commits.entry(checkout.to_owned());
            known.or_insert_with(asks).clone()
        };
        let (mut texts, mut unread) = (Vec::new(), None);
        for start in starts {
            // One that began before an acceptance is not asked of it: its checkout may hold the change by now.
            let is_since = |one: &&Kept<'_>| one.decision.is_some_and(|made| made.at <= start.at);
            let of_it = accepted.iter().filter(is_since).filter_map(|one| {
                let folder = self.known.folder(desk, *start, one, &mut first_commit)?;
                Some((one, folder))
            });
            let mut changes = Vec::new();
            for (one, folder) in of_it {
                let id = one.proposed.id;
                let diff = match self.diffs.entry(id) {
                    btree_map::Entry::Occupied(known) => known.into_mut(),
                    btree_map::Entry::Vacant(free) => {
                        match desk.body(&one.proposed.diff).map_err(|why| why.message)? {
                            Body::Text(text) => free.insert(Diff::parse(&text)),
                            Body::Gone => free.insert(None),
                            Body::Unread(why) => {
                                unread = Some(format!("the text of a change was not read: {why}"));
                                continue;
                            }
                        }
                    }
                };
                if let Some(diff) = diff {
                    changes.push(InstructedChange {
                        proposal: id,
                        held: held(&folder, diff),
                    });
                }
                if changes.len() == Instructed::MOST {
                    break;
                }
            }
            // The stop may have ended git over this one. A start has one report, so none is made of a half.
            if desk.is_over() {
                break;
            }
            // The files are read by now, and git may have taken long over them or over those before.
            let now = desk.tools.clock.now();
            if !changes.is_empty() && is_within(now, start.at, PROMPT) {
                let report = report(desk, now, *start, changes);
                texts.push(report.map_err(|why| why.to_string())?);
            }
        }
        let count = texts.len();
        if count > 0 {
            let written = desk.tools.writer.write(Box::new(move |writing| {
                writing.writer().append(texts)?;
                Ok(())
            }));
            written.map_err(|why| why.to_string())?;
        }
        unread.map_or(Ok(count), Err)
    }
}

impl Follows {
    /// When the first of the changes was accepted, `None` where none was.
    fn first_accepted(&self) -> Option<Timestamp> {
        let all = self.known.proposals.all().into_iter();
        let decisions = all.filter_map(|one| one.decision);
        let accepted = decisions.filter(|one| one.verdict == ProposalVerdict::Accepted);
        accepted.map(|one| one.at).min()
    }

    /// Looks at the starts that came, reads a page of what became of the sessions after an accepted change,
    /// and says whether more of that waits.
    ///
    /// # Errors
    ///
    /// Why it could not, in words.
    pub(super) fn follows(&mut self, desk: &Desk, reader: &dyn Reader) -> Result<bool, String> {
        let looked = self.looks(desk, reader);
        // What became of the others does not wait for the starts of a look that failed.
        let more = match self.first_accepted() {
            Some(first) => desk.afters.reads(reader, first),
            None => Ok(false),
        };
        looked.and(more.map_err(|why| why.to_string()))
    }
}

impl Known {
    /// The folder in which the file of a change is looked at for a session, `None` where the change is none
    /// of its own: it is of another project or repository, or nobody can say of which.
    fn folder(
        &self,
        desk: &Desk,
        start: Start,
        one: &Kept<'_>,
        first_commit: &mut dyn FnMut(&Path) -> Option<ExternalId>,
    ) -> Option<PathBuf> {
        let checkout = self.workspaces.get(&start.workspace)?;
        let Some(project) = one.proposed.project else {
            return desk.machine.harness.clone();
        };
        let checkout = checkout.as_ref()?;
        if self.runs.get(&start.run) != Some(&project) {
            return None;
        }
        if let Some(named) = &one.proposed.repository
            && first_commit(checkout).as_ref() != Some(named)
        {
            return None;
        }
        Some(checkout.clone())
    }
}

/// The text of a report.
fn report(
    desk: &Desk,
    now: Timestamp,
    start: Start,
    changes: Vec<InstructedChange>,
) -> Result<String, StoreError> {
    let key = ReportKey {
        about: start.event,
        kind: KindName::of::<Instructed>(),
        source: Source::Hive,
    };
    let event = Event::new(EventFields {
        id: EventId::reported(&key),
        at: now,
        node: desk.tools.node,
        source: Source::Hive,
        run: Some(start.run),
        agent: Some(start.agent),
        session: Some(start.session),
        turn: None,
        actor: None,
        data: Data::SessionInstructed(Instructed {
            about: start.event,
            on: InstructedOn::Started { changes },
        }),
    });
    serde_json::to_string(&event.map_err(StoreError::new)?).map_err(StoreError::new)
}

/// The reader of the log, which is opened where there is none yet.
fn opened<'r>(
    desk: &Desk,
    reader: &'r mut Option<Box<dyn Reader>>,
) -> Result<&'r dyn Reader, String> {
    let open = match reader.take() {
        Some(open) => open,
        None => (desk.tools.writer.reader()).map_err(|why| why.to_string())?,
    };
    Ok(&**reader.insert(open))
}

/// The thread that follows the log, until it is stopped.
pub(super) struct Following {
    desk: Arc<Desk>,
    thread: JoinHandle<()>,
    /// On which the stop waits.
    waits: Runtime,
    grace: Duration,
}

impl Following {
    /// Begins to follow the log. Its reader is opened on the thread, and again where that failed: a store that
    /// gives none is no reason for the daemon not to start. Its stop waits no longer than `grace`.
    ///
    /// What failed is done again once `again` passed, for a minute after the log grew last: then every start that
    /// it may hold is too old. A growth does not hurry it, which may come many times a second.
    pub(super) fn start(
        desk: Arc<Desk>,
        mut grows: Watch,
        grace: Duration,
        again: impl Fn() -> Deadline + Send + 'static,
    ) -> io::Result<Self> {
        let timed = || runtime::Builder::new_current_thread().enable_time().build();
        let (runtime, waits) = (timed()?, timed()?);
        let mut stopped = desk.stopped();
        let of_stop = Arc::clone(&desk);
        let run = move || {
            let mut follows = Follows::default();
            let mut reader = None;
            let mut said = None;
            let mut grew = desk.tools.clock.now();
            while !*stopped.borrow() {
                let followed =
                    opened(&desk, &mut reader).and_then(|reader| follows.follows(&desk, reader));
                if followed == Ok(true) {
                    continue;
                }
                // The same trouble at each look is told once.
                let trouble = followed.err();
                if let Some(why) = trouble.as_ref().filter(|_| trouble != said) {
                    (desk.tools.says)(format!(
                        "hive daemon: the sessions after the accepted changes were not followed: {why}"
                    ));
                }
                let is_again = trouble.is_some() && is_within(desk.tools.clock.now(), grew, PROMPT);
                said = trouble;
                let goes_on = runtime.block_on(async {
                    tokio::select! {
                        biased;
                        _ = stopped.wait_for(|stop| *stop) => false,
                        () = async { again().await }, if is_again => true,
                        grown = grows.grown(), if !is_again => grown,
                    }
                });
                if !goes_on {
                    return;
                }
                if !is_again {
                    grew = desk.tools.clock.now();
                }
            }
        };
        let thread = Builder::new()
            .name("hive-instructed".to_owned())
            .spawn(run)?;
        Ok(Self {
            desk: of_stop,
            thread,
            waits,
            grace,
        })
    }

    /// Tells the desk that the daemon stops, and waits within the grace for the end of a look and of each git that only
    /// reads, as that of a pass. Nobody else waits for them, and the program may end right after this.
    pub(super) fn stop(self) {
        self.desk.stops();
        if self.waits.block_on(self.desk.is_quiet(self.grace)) {
            let _ = self.thread.join();
        } else {
            (self.desk.tools.says)(format!(
                "hive daemon: the look at the checkouts of new sessions, or a git that only reads, did not end within the grace of the stop, {} ms, and the stop goes on without it: a session that was not recorded is recorded only where a daemon starts again within a minute of its start, and the next daemon makes a pass of the optimizer again that was under way",
                self.grace.as_millis()
            ));
        }
    }
}
