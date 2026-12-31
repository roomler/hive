//! A proposal as events: the findings behind it and the change, made by a rule of the
//! installation's own.
//!
//! The words of a finding, the diff and the effect are bodies, so each passes the sanitizer before
//! the store takes it. A diff that the sanitizer changes is no diff any more, and nothing of its
//! proposal is written.
//!
//! The actor of each event is the rule that found the fault, with no project: the detectors of the
//! optimizer ship with Hive. So one for the person's own file is made by a detector of the
//! installation's own, as `hive-core` asks (`ProposedChangeFields::made_by`), and is listed in no
//! project. Nothing here takes another actor.

use std::fmt;

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::Draw;
use hive_core::cost::{Count, Money};
use hive_core::event::analysis::ProposalDecided;
use hive_core::event::{Data, Event, EventError, EventFields, EventId, Source};
use hive_core::finding::{
    Finding, FindingError, FindingId, ProposalId, ProposedChange, ProposedChangeFields, Target,
    Topic,
};
use hive_core::id::{ExternalId, NodeId, PersonId, ProjectId};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;
use hive_store::contract::{BlobError, NotPassed, Passed, Sanitizer};

use super::accept::Offered;
use super::words;
use crate::optimizer::{Fault, Opening, Owner};

/// What a proposal says.
pub struct Proposed<'a> {
    /// What the finders read, for the words of the faults.
    pub opening: &'a Opening<'a>,
    /// The faults that it mends, at least one.
    pub faults: Vec<&'a Fault>,
    /// Whose file it changes.
    pub owner: Owner,
    /// The change as it is shown, which passed the rails when it was offered.
    pub offered: &'a Offered,
    /// The saving that it expects a day.
    pub saving: Option<Money>,
    /// The accepted proposal that it takes back.
    pub reverts: Option<ProposalId>,
    /// The repository in which the file lies, by its first commit, and `None` where nobody can say
    /// ([`crate::optimizer::git::Git::first_commit`]).
    pub repository: Option<ExternalId>,
}

/// Where and when a proposal is made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Made {
    /// When.
    pub at: Timestamp,
    /// On which node: that of the daemon.
    pub node: NodeId,
}

/// Why a proposal was not recorded. Nothing of it was written to the log.
#[derive(Debug)]
pub enum NotRecorded {
    /// The sanitizer did not pass a text of it.
    Sanitizer(NotPassed),
    /// The sanitizer changed the diff, which would not apply any more.
    DiffMasked,
    /// The store did not take a body.
    Store(BlobError),
    /// It changes a file of a node, which no proposal can name yet.
    OfNode,
    /// The system gave no randomness for an id.
    NoEntropy,
    /// It breaks a rule of a proposal.
    Proposal(FindingError),
    /// It breaks a rule of an event.
    Event(EventError),
}

impl fmt::Display for NotRecorded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sanitizer(error) => error.fmt(f),
            Self::DiffMasked => f.write_str("the diff holds what the sanitizer masks"),
            Self::Store(error) => error.fmt(f),
            Self::OfNode => f.write_str("a proposal cannot name a file of a node"),
            Self::NoEntropy => f.write_str("the system gave no randomness for an id"),
            Self::Proposal(error) => error.fmt(f),
            Self::Event(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for NotRecorded {}

/// The events of a proposal in the order in which they are written, each finding and then the
/// change. `put` gives a body to the store, and `draws` a draw for each id.
pub fn events(
    proposed: &Proposed<'_>,
    made: Made,
    sanitizer: &dyn Sanitizer,
    put: &mut dyn FnMut(Passed) -> Result<BodyRef, BlobError>,
    draws: &mut dyn FnMut() -> Option<Draw>,
) -> Result<Vec<Event>, NotRecorded> {
    let project: Option<ProjectId> = match proposed.owner {
        Owner::Person => None,
        Owner::Project(project) => Some(project),
        Owner::Node(_) => return Err(NotRecorded::OfNode),
    };
    let first = proposed.faults.first();
    let first = first.ok_or(NotRecorded::Proposal(FindingError::Findings))?;
    // Every text passes before the first is given to the store.
    let pass = |text: String| Passed::through(sanitizer, text.into_bytes());
    let shown = proposed.offered.to_string();
    let diff = pass(shown.clone()).map_err(NotRecorded::Sanitizer)?;
    if diff.body() != shown.as_bytes() {
        return Err(NotRecorded::DiffMasked);
    }
    let effect = words::effect(proposed.offered.diff(), proposed.saving);
    let effect = pass(effect).map_err(NotRecorded::Sanitizer)?;
    let said: Vec<(&Fault, Passed)> = proposed
        .faults
        .iter()
        .map(|fault| Ok((*fault, pass(words::fault(proposed.opening, fault))?)))
        .collect::<Result<_, _>>()
        .map_err(NotRecorded::Sanitizer)?;

    let mut draw = || draws().ok_or(NotRecorded::NoEntropy);
    let mut events = Vec::with_capacity(said.len() + 1);
    let mut findings = Vec::with_capacity(said.len());
    for (fault, statement) in said {
        let id = draw()?.id(FindingId::new);
        findings.push(id);
        let finding = Finding {
            id,
            about: Topic::Carried,
            class: None,
            step: None,
            role: None,
            agent: None,
            runs: Vec::new(),
            numbers: Vec::new(),
            events: Vec::new(),
            rests_on: Count::ZERO,
            subject: None,
            statement: Some(put(statement).map_err(NotRecorded::Store)?),
            evidence: None,
        };
        events.push(event(
            made,
            fault,
            draw()?,
            Data::AnalysisFindingRecorded(finding),
        )?);
    }
    findings.sort_unstable();
    let change = ProposedChange::new(ProposedChangeFields {
        id: draw()?.id(ProposalId::new),
        project,
        target: Target::Carried {},
        findings,
        diff: put(diff).map_err(NotRecorded::Store)?,
        effect: put(effect).map_err(NotRecorded::Store)?,
        saving_per_day: proposed.saving,
        reverts: proposed.reverts,
        repository: proposed.repository.clone(),
    });
    let change = change.map_err(NotRecorded::Proposal)?;
    events.push(event(
        made,
        first,
        draw()?,
        Data::AnalysisProposalMade(change),
    )?);
    Ok(events)
}

/// An event of the rule that found a fault.
fn event(made: Made, fault: &Fault, draw: Draw, data: Data) -> Result<Event, NotRecorded> {
    let rule: RuleName = fault
        .kind
        .name()
        .parse()
        .expect("a test holds the names of the kinds to those of rules");
    let fields = EventFields {
        id: draw.id(EventId::new),
        at: made.at,
        node: made.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Rule {
            rule,
            project: None,
        }),
        data,
    };
    Event::new(fields).map_err(NotRecorded::Event)
}

/// The event of a person's decision on a proposal, with the commit that it made, where it made one,
/// and the workspace in whose repository that lies. The core refuses a rejection with a commit.
pub fn decision(
    decided: ProposalDecided,
    person: PersonId,
    made: Made,
    draw: Draw,
) -> Result<Event, NotRecorded> {
    let fields = EventFields {
        id: draw.id(EventId::new),
        at: made.at,
        node: made.node,
        source: Source::Hive,
        run: None,
        agent: None,
        session: None,
        turn: None,
        actor: Some(Actor::Person { person }),
        data: Data::AnalysisProposalDecided(decided),
    };
    Event::new(fields).map_err(NotRecorded::Event)
}
