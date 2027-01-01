//! The proposals of the log: those that wait for the person, by the saving that they expect, and
//! what became of the others.
//!
//! A proposal is decided once. The log can hold two decisions on one, as two surfaces can send them
//! at the same time to two nodes, and the earlier one counts, by its time and then its id, whatever
//! the order in which the two come. A decision on a proposal that is not there yet waits for it.
//!
//! **What is known** is not proposed again ([`Proposals::known`]). It is held for each change by itself: a
//! person who rejects a proposal of five changes has rejected each of the five, whatever stands beside it
//! the next time. A proposal that waits can be accepted only while its file is the one of which it was
//! made, on the same branch. While it is not, its changes are proposed anew, and the list does not show
//! it ([`Proposals::shown`]): nobody could accept it, and who rejected it to be rid of it would have
//! rejected each of its changes. It comes back with its branch.
//!
//! One that waits while its file is already the one that it makes stays in the list, marked as begun:
//! an acceptance that was stopped behind its commit goes on when the person accepts it again. So does
//! one of which nobody can say how its file stands, marked as that.
//!
//! **Which repository it is.** A project can span several, each with an instruction file at its root, so a
//! change is known, and a proposal stands to its file, in the repository that the proposal names. It names
//! none where nobody could say, as in a shallow clone. What was rejected then holds in each repository of
//! the project, and in a checkout that cannot say which repository it is, whatever was rejected in the
//! project holds: nothing comes back since somebody could not tell. How the file of such a proposal stands
//! is told by the one repository that holds it, and where more than one does, nobody can say.
//!
//! The findings are kept beside them, each by its rule and its words, since a proposal names those that
//! it mends by their ids alone. The diagnosis is an agent and no rule, so what it made names none.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::event::{Data, EventId, ReadEvent};
use hive_core::finding::{
    FindingId, ProposalDecision, ProposalId, ProposalVerdict, ProposedChange,
};
use hive_core::id::{ExternalId, ProjectId};
use hive_core::name::RuleName;
use hive_core::time::Timestamp;
use hive_store::contract::{Projection, Reads, Stored};

use super::diff::{Diff, Swap};

/// The kinds that the projection reads.
pub const KINDS: &[&str] = &[
    "analysis.finding_recorded",
    "analysis.proposal_made",
    "analysis.proposal_decided",
];

/// What an event says of its id, with the time and the id of the event: of two on one id, the earlier
/// counts.
type First<K, V> = BTreeMap<K, (Timestamp, EventId, V)>;

/// The proposals of a log.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Proposals {
    made: First<ProposalId, (Option<RuleName>, ProposedChange)>,
    decided: First<ProposalId, ProposalDecision>,
    findings: First<FindingId, Found>,
}

/// A file as it stands now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Now {
    /// The object of git, or the hash of a file that lies in no repository.
    pub version: String,
    /// The branch that is checked out, as `HEAD` names it, and `None` in no repository.
    pub branch: Option<String>,
    /// The mode that git keeps of it, as `100644`, and `None` in no repository.
    pub mode: Option<String>,
}

/// Nobody can say how a file stands, as where git was too slow.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unsaid;

/// A checkout that is at hand, or the folder of the person's own file, and how a file stands there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Checkout {
    /// The repository, by its first commit, and `None` where nobody can say
    /// ([`crate::optimizer::git::Git::first_commit`]).
    pub repository: Option<ExternalId>,
    /// The file, `None` where there is none.
    pub file: Result<Option<Now>, Unsaid>,
}

/// How a file of a project stands at a path, in every checkout of the project that is at hand, whichever
/// repository it is of. It is empty where none is, as where they are on another node.
pub type Stand<'a> = &'a dyn Fn(Option<ProjectId>, &str) -> Vec<Checkout>;

/// How a proposal that a person is shown stands.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum State {
    /// It is decided.
    Decided,
    /// It waits, and its file is the one of which it was made.
    Open,
    /// It waits, and its file is already the one that it makes. An acceptance was stopped behind its
    /// commit, or behind the write of a file in no repository, and goes on when the person accepts it again.
    /// Where somebody made the same change by hand, accepting it says that the file has changed, or, of a file
    /// in no repository, records what stands there.
    Begun,
    /// It waits, and nobody can say whether it can be accepted: its diff or its file does not read, no
    /// checkout of its repository is at hand, or more than one repository may be the one.
    Unknown,
}

/// How a proposal that waits stands to its file, `None` where it is known not to fit. `all` is every
/// checkout of its project that is at hand.
fn state(named: Option<&ExternalId>, diff: &Diff, all: &[Checkout]) -> Option<State> {
    let (its, others): (Vec<_>, Vec<_>) = all
        .iter()
        .partition(|one| named.is_some() && one.repository.as_ref() == named);
    // Of several checkouts of its repository, one in which it can be accepted is enough.
    let in_its = its.iter().filter_map(|one| in_one(diff, one)).min();
    if in_its.is_some() {
        return in_its;
    }
    let maybe = others.into_iter().filter(|one| may_be(named, one));
    let maybe = maybe.filter_map(|one| Some((one.repository.as_ref(), in_one(diff, one)?)));
    let (unsaid, fits): (Vec<_>, Vec<_>) = maybe.partition(|(_, state)| *state == State::Unknown);
    let Some((first, _)) = fits.first() else {
        let nobody = all.is_empty() || named.is_some() && its.is_empty();
        return (nobody || !unsaid.is_empty()).then_some(State::Unknown);
    };
    // Two that cannot say which they are may be two repositories.
    let is_one = fits.len() == 1 || first.is_some() && fits.iter().all(|(of, _)| of == first);
    if is_one {
        fits.iter().map(|(_, state)| *state).min()
    } else {
        Some(State::Unknown)
    }
}

/// Whether a checkout may be of the repository that a proposal names: it is, or one of the two does not
/// say which it is.
pub fn may_be(named: Option<&ExternalId>, one: &Checkout) -> bool {
    match (named, &one.repository) {
        (Some(named), Some(repository)) => named == repository,
        _ => true,
    }
}

/// How a diff that waits stands to its file in one checkout, `None` where it does not fit.
pub fn in_one(diff: &Diff, checkout: &Checkout) -> Option<State> {
    let Ok(now) = &checkout.file else {
        return Some(State::Unknown);
    };
    let now = now.as_ref();
    let now = now.filter(|now| {
        diff.branch() == now.branch.as_deref() && diff.mode() == now.mode.as_deref()
    })?;
    if diff.version() == Some(&*now.version) {
        return Some(State::Open);
    }
    (diff.makes() == Some(&*now.version)).then_some(State::Begun)
}

/// A change of a file: the project of the file, `None` for the person's own, its path, and the lines.
type Change = (Option<ProjectId>, String, Swap);

/// The changes that are not proposed again, since the person rejected them or since they wait for them,
/// each with the repositories in which it is known. `None` among them is one that nobody could name.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Known(BTreeMap<Change, BTreeSet<Option<ExternalId>>>);

impl Known {
    /// Whether every change of a diff for a file of a project is known in a repository. Where that is
    /// `None`, nobody can say which it is, and what is known in any of the project is known.
    pub fn has(
        &self,
        project: Option<ProjectId>,
        repository: Option<&ExternalId>,
        diff: &Diff,
    ) -> bool {
        let is_here = |of: &BTreeSet<Option<ExternalId>>| {
            let mut of = of.iter();
            repository.is_none() || of.any(|of| of.is_none() || of.as_ref() == repository)
        };
        let changes = changes(project, diff);
        let mut known = changes.iter().map(|change| self.0.get(change));
        known.all(|of| of.is_some_and(is_here))
    }
}

/// The changes of a diff for a file of a project.
fn changes(project: Option<ProjectId>, diff: &Diff) -> BTreeSet<Change> {
    let swaps = diff.swaps().into_iter();
    swaps
        .map(|swap| (project, diff.path.clone(), swap))
        .collect()
}

/// A finding as a proposal shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    /// The rule that found it, or `None` where the diagnosis did.
    pub rule: Option<RuleName>,
    /// What it says.
    pub statement: Option<BodyRef>,
}

/// A proposal of the log.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Kept<'a> {
    /// When it was made.
    pub at: Timestamp,
    /// The rule that made it, or `None` where the diagnosis did.
    pub rule: Option<&'a RuleName>,
    /// What it proposes.
    pub proposed: &'a ProposedChange,
    /// What the person decided, or `None` while it waits.
    pub decision: Option<&'a ProposalDecision>,
}

/// A proposal as a person is shown it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shown<'a> {
    /// The proposal.
    pub kept: Kept<'a>,
    /// How it stands.
    pub state: State,
}

impl Proposals {
    /// One proposal with its decision.
    pub fn one(&self, id: ProposalId) -> Option<Kept<'_>> {
        let (at, _, (rule, proposed)) = self.made.get(&id)?;
        Some(Kept {
            at: *at,
            rule: rule.as_ref(),
            proposed,
            decision: self.decided.get(&id).map(|(_, _, decision)| decision),
        })
    }

    /// A finding that the log holds.
    pub fn finding(&self, id: FindingId) -> Option<&Found> {
        self.findings.get(&id).map(|(_, _, found)| found)
    }

    /// Every proposal. Those that wait for the person come first: the greatest saving first, one without
    /// a saving last, and of two alike the older. Behind them stand those that are decided, the latest
    /// decision first.
    pub fn all(&self) -> Vec<Kept<'_>> {
        let kept = self.made.keys().filter_map(|id| self.one(*id));
        let (mut open, mut decided): (Vec<_>, Vec<_>) =
            kept.partition(|one| one.decision.is_none());
        // No saving is less than any, and the greatest comes first.
        let saving = |one: &Kept<'_>| one.proposed.saving_per_day.map(|money| money.micros());
        open.sort_by_key(|one| (Reverse(saving(one)), one.at, one.proposed.id));
        decided.sort_by_key(|one| {
            let at = one.decision.map(|decision| decision.at);
            (Reverse(at), one.proposed.id)
        });
        open.append(&mut decided);
        open
    }

    /// The proposals that wait for the person, in the order of [`Proposals::all`].
    pub fn open(&self) -> Vec<&ProposedChange> {
        let open = self.all().into_iter();
        open.take_while(|one| one.decision.is_none())
            .map(|one| one.proposed)
            .collect()
    }

    /// The changes that a pass does not propose again: each that the person rejected, and each of a
    /// proposal that waits, as long as it can be accepted. A commit that changes the file elsewhere, or
    /// another branch, gives a rejected one no second life. One that was accepted
    /// and taken back may come again.
    ///
    /// `read` gives a body of the store as text, and one that it cannot give is no proposal that could be
    /// compared. `now` says how its file stands in the checkouts of its project.
    pub fn known(&self, read: &dyn Fn(&BodyRef) -> Option<String>, now: Stand<'_>) -> Known {
        let mut known: BTreeMap<Change, BTreeSet<Option<ExternalId>>> = BTreeMap::new();
        for one in self.all() {
            let project = one.proposed.project;
            let verdict = one.decision.map(|decision| decision.verdict);
            if !matches!(verdict, None | Some(ProposalVerdict::Rejected)) {
                continue;
            }
            let Some(diff) = read(&one.proposed.diff).and_then(|text| Diff::parse(&text)) else {
                continue;
            };
            let named = &one.proposed.repository;
            // One that waits is known wherever it may be accepted, also where nobody can say in which
            // of two repositories: it would else come again with each pass.
            let is_open = |checkout: &Checkout| {
                may_be(named.as_ref(), checkout) && in_one(&diff, checkout) == Some(State::Open)
            };
            if verdict.is_some() || now(project, &diff.path).iter().any(is_open) {
                for change in changes(project, &diff) {
                    known.entry(change).or_default().insert(named.clone());
                }
            }
        }
        Known(known)
    }

    /// The proposals that a person is shown, in the order of [`Proposals::all`]: those that are decided,
    /// and of those that wait each that is not known to be past accepting. `read` and `now` are those
    /// of [`Proposals::known`].
    pub fn shown(
        &self,
        read: &dyn Fn(&BodyRef) -> Option<String>,
        now: Stand<'_>,
    ) -> Vec<Shown<'_>> {
        let of = |kept: &Kept<'_>| {
            if kept.decision.is_some() {
                return Some(State::Decided);
            }
            let text = read(&kept.proposed.diff);
            match text.and_then(|text| Diff::parse(&text)) {
                Some(diff) => {
                    let all = now(kept.proposed.project, &diff.path);
                    state(kept.proposed.repository.as_ref(), &diff, &all)
                }
                None => Some(State::Unknown),
            }
        };
        let all = self.all().into_iter();
        all.filter_map(|kept| of(&kept).map(|state| Shown { kept, state }))
            .collect()
    }
}

impl Projection for Proposals {
    fn name(&self) -> &'static str {
        "proposals"
    }

    fn version(&self) -> u32 {
        1
    }

    fn reads(&self) -> Reads {
        Reads::Kinds(KINDS)
    }

    fn apply(&mut self, event: &Stored) {
        let ReadEvent::Read(event) = &event.event else {
            return;
        };
        let (at, id) = (event.at, event.id);
        let rule = || match &event.actor {
            Some(Actor::Rule { rule, .. }) => Some(rule.clone()),
            _ => None,
        };
        match &event.data {
            Data::AnalysisFindingRecorded(finding) => {
                let found = Found {
                    rule: rule(),
                    statement: finding.statement.clone(),
                };
                keep(&mut self.findings, finding.id, (at, id, found));
            }
            Data::AnalysisProposalMade(proposed) => {
                let made = (rule(), proposed.clone());
                keep(&mut self.made, proposed.id, (at, id, made));
            }
            Data::AnalysisProposalDecided(decided) => {
                // The event was checked by making this decision.
                if let Ok(decision) = decided.decision(event) {
                    keep(&mut self.decided, decided.proposal, (at, id, decision));
                }
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Keeps what an event says of an id, unless an earlier one said it.
fn keep<K: Ord, V>(of: &mut First<K, V>, key: K, one: (Timestamp, EventId, V)) {
    let first = of.get(&key);
    if first.is_none_or(|first| (one.0, one.1) < (first.0, first.1)) {
        of.insert(key, one);
    }
}
