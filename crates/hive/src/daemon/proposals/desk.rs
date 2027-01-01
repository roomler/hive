//! What the routes of the proposals ([`super::serve`]) and the pass that makes them share: the log, the bodies,
//! the checkouts of this machine, and the acceptance of one.
//!
//! # Who reads what
//!
//! The events of a proposal are found by their kinds, so each request reads them anew and nothing is held
//! between two. A list and a page read them on a reader of their own. What a decision is judged against is read
//! over the writer's own view, since a decision before it may stand in the open group of the writer.
//!
//! Bodies are read by the writer of the store, a few in each job, as every read of bodies is
//! (`daemon/served.rs`, A read of bodies).
//!
//! # One decision at a time
//!
//! A decision runs git, and that is no work for the thread of the writer. So the work claims its proposal
//! ([`Desk::holds`]), then asks the writer whether it is still open, and then makes the commit, or looks that
//! there is none. The claim goes to the job that records the decision, and a decision on a proposal that is claimed
//! is the conflict. So of an acceptance and a rejection that come at once one alone goes on.
//!
//! Where the daemon is killed between the commit and its event, the proposal still waits. Accepting it again finds
//! the commit by its message and records it (`hive_analyse::proposals::accept`, The steps). A rejection would say
//! no to a change that stands, so it is the conflict there and names the commit ([`Begun`]). Once the person took
//! the commit back it goes through.
//!
//! # The stop of the daemon
//!
//! What only reads hears of the stop, and its git is ended ([`Desk::git`]): that of a look, of a pass and of a list,
//! and that of a decision until the proposal has its place. Nothing is recorded by it then. Of these a rejection alone
//! writes: an index of its own beside the one of the repository, which goes again (`accept::left`). The stop waits
//! until such a git is gone, within its grace ([`Desk::is_quiet`]): once the program is gone nobody ends it.
//!
//! The git that makes the commit hears of no stop, since it may be writing. The daemon waits for a decision as for
//! every answer, within the grace of its serving. What takes longer loses its daemon as where that is killed: a git
//! that is under way then ends by itself, or stays where it hangs, and no step follows it. Nobody takes its result,
//! and the decision has no event. So the proposal waits at the next daemon as well, which finds the commit, or the
//! lock that is left, once the person decides again (One decision at a time).
//!
//! # Where a change is accepted
//!
//! In a checkout of the project that is of the repository which the proposal names, and in which nothing stands in
//! the way ([`Sight::place`]). Of several, a main checkout goes before a worktree. Where neither the proposal nor
//! the checkouts can say which repository they are of, there must be one alone that fits: else nobody could say
//! in which of two repositories the person wants the change, and it is refused. One in which git gave no
//! answer, as it was late, was ended by the stop or did not start, may be such a second one. A folder that is gone,
//! or holds no repository any more, is none.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::sync_channel;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hive_analyse::optimizer::git::Git;
use hive_analyse::optimizer::loads::{self, Requests};
use hive_analyse::optimizer::measure::Load;
use hive_analyse::proposals::accept::{self, Left, Offered, Refusal};
use hive_analyse::proposals::kept::{Checkout, Proposals, State, Unsaid, in_one, may_be};
use hive_analyse::proposals::record::{Made, decision};
use hive_analyse::proposals::{own, words};
use hive_api::contract::error::{ErrorCode, Problem};
use hive_api::contract::proposals::{BlockedBy, Decides};
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, Entropy, draw};
use hive_core::cost::PriceTable;
use hive_core::event::Data;
use hive_core::event::analysis::ProposalDecided;
use hive_core::finding::{ProposalId, ProposalVerdict, ProposedChange};
use hive_core::id::{ExternalId, NodeId, PersonId, ProjectId, WorkspaceId};
use hive_core::time::Timestamp;
use hive_store::contract::{
    Appended, BlobError, KindOrFamily, Projection, ReadError, Reader, Sanitizer, StoreError,
};
use tokio::sync::watch;

use super::after::Afters;
use super::pass::Prepared;
use super::sets::Counts;
use super::{Around, Given, Looked};
use crate::daemon::hub::NotWritten;
use crate::daemon::served::{Decided, STEP_BODIES, STEP_BYTES, Write, Writing};
use crate::daemon::sources::Deadline;

/// What a job that records a decision gives: the decision or its refusal, or the error of the store.
type Recorded = Result<Result<Decided, Problem>, StoreError>;

/// The kinds that say how the proposals stand, without the findings behind them.
pub(super) const STANDING: &[&str] = &["analysis.proposal_made", "analysis.proposal_decided"];

/// The days over which the requests are counted by which a saving is reckoned.
const DAYS: NonZeroU64 = NonZeroU64::new(7).expect("it is not zero");
const WEEK_MILLIS: i64 = 7 * 24 * 60 * 60 * 1_000;

/// How many events one read of the log takes.
pub(super) const PAGE: NonZeroUsize = NonZeroUsize::new(512).expect("it is not zero");

/// How often the log is read anew where it changed under a read of its own reader.
pub(super) const TRIES: usize = 3;

/// How many lines of what a pass left out go into what the daemon says. The rest is counted.
const SAID: usize = 10;

/// The most bytes of a diff that a person is shown whole, and so the most that is accepted.
pub(super) const SHOWN_WHOLE: usize = hive_api::contract::inbox::WHOLE_MOST;

/// A checkout of a project on this machine.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Place {
    /// The project whose file stands in it, or that the home lists it for.
    pub project: ProjectId,
    /// Its root.
    pub folder: PathBuf,
    /// The workspace that it is, where that is known.
    pub workspace: Option<WorkspaceId>,
}

/// The machine, as the desk asks it. A test gives one of its own.
pub struct Machine {
    /// The home of Hive.
    pub home: PathBuf,
    /// The folder of the harness, which holds the person's own file.
    pub harness: Option<PathBuf>,
    /// What each text passes.
    pub sanitizer: Arc<dyn Sanitizer>,
    /// Git for a repository.
    pub git: Box<dyn Fn(&Path) -> Git + Send + Sync>,
    /// The checkouts of the projects, as the project files say now.
    pub checkouts: Box<dyn Fn() -> Vec<Place> + Send + Sync>,
    /// The prices of today, by which a saving is reckoned.
    pub prices: Box<dyn Fn() -> Option<PriceTable> + Send + Sync>,
}

impl Machine {
    fn around(&self) -> Around<'_> {
        Around {
            home: &self.home,
            harness: self.harness.as_deref(),
            sanitizer: self.sanitizer.as_ref(),
            git: self.git.as_ref(),
        }
    }

    /// The checkouts, a main checkout before a worktree, whose `.git` is a file.
    fn places(&self) -> Vec<Place> {
        let mut places = (self.checkouts)();
        places.sort_by_cached_key(|one| (!one.folder.join(".git").is_dir(), one.folder.clone()));
        places
    }
}

/// How the files of the proposals stand in the checkouts, each asked of git once.
pub(super) struct Sight<'a> {
    desk: &'a Desk,
    places: Vec<Place>,
    /// The repository of each checkout by its first commit, `None` within where it cannot say, and none at all
    /// where git gave no answer.
    repositories: RefCell<BTreeMap<PathBuf, Option<Option<ExternalId>>>>,
    seen: RefCell<BTreeMap<(ProjectId, String), Vec<Checkout>>>,
    /// The checkouts in which git gave no answer to something.
    silent: RefCell<BTreeSet<PathBuf>>,
}

/// Where a change is accepted.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum At<'a> {
    /// In a checkout, by a commit.
    Checkout(&'a Place),
    /// In the folder of the harness, by writing the file.
    Own(&'a Path),
}

/// What stands in the way of accepting a proposal. Nothing has changed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Stop {
    /// The change itself is refused.
    Refused(Refusal),
    /// No checkout of its repository is known here.
    NoCheckout,
    /// Nothing says in which folder the person's own file lies.
    NoFolder,
    /// More than one repository may be the one that is meant.
    MoreThanOne,
    /// It fits one checkout, and git gave no answer in this other one, which may be the one that is meant.
    Unanswered(PathBuf),
    /// The diff was removed after its time.
    Removed,
    /// The diff is longer than what a person is shown.
    TooLong,
    /// The diff does not read as one that was offered.
    NoDiff,
}

impl From<Refusal> for Stop {
    fn from(why: Refusal) -> Self {
        Self::Refused(why)
    }
}

impl fmt::Display for Stop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(why) => why.fmt(f),
            Self::NoCheckout => {
                f.write_str("no checkout of its repository is known on this node")
            }
            Self::NoFolder => {
                f.write_str("the folder of the person's own file is not known on this node")
            }
            Self::MoreThanOne => f.write_str(
                "it fits the checkouts of more than one repository, and it does not say which one is meant",
            ),
            Self::Unanswered(folder) => write!(
                f,
                "git gave no answer in {}, another checkout of its project, which may be the one that is meant",
                folder.display()
            ),
            Self::Removed => f.write_str("its diff was removed after its time"),
            Self::TooLong => write!(
                f,
                "its diff is longer than {SHOWN_WHOLE} bytes, so nobody was shown the whole of it"
            ),
            Self::NoDiff => f.write_str("its diff does not read"),
        }
    }
}

impl Stop {
    /// The reason as the API names it.
    pub(super) fn reason(&self) -> BlockedBy {
        let refusal = match self {
            Self::Refused(refusal) => refusal,
            Self::NoCheckout => return BlockedBy::NoCheckout,
            Self::NoFolder => return BlockedBy::NoFile,
            Self::MoreThanOne | Self::Unanswered(_) | Self::NoDiff => return BlockedBy::Unread,
            Self::Removed | Self::TooLong => return BlockedBy::NotShown,
        };
        match refusal {
            Refusal::Rail(_) => BlockedBy::Rail,
            Refusal::NoBranch | Refusal::OtherBranch { .. } => BlockedBy::OtherBranch,
            Refusal::Unfinished(_) => BlockedBy::Unfinished,
            Refusal::NoCommit
            | Refusal::NotTracked
            | Refusal::NoPlainFile
            | Refusal::NoText
            | Refusal::NoRepository => BlockedBy::NoFile,
            // Every checkout that says it is of the repository was looked at before one that does not say it.
            Refusal::OtherRepository => BlockedBy::NoCheckout,
            Refusal::Filtered(_) => BlockedBy::Filtered,
            Refusal::ChangedSince => BlockedBy::ChangedSince,
            Refusal::Staged => BlockedBy::Staged,
            Refusal::Flagged => BlockedBy::Flagged,
            Refusal::Edited => BlockedBy::Edited,
            Refusal::Busy => BlockedBy::Busy,
            Refusal::Hook(_) => BlockedBy::Hook,
            Refusal::Signs => BlockedBy::Signs,
            Refusal::NoAuthor => BlockedBy::NoAuthor,
            Refusal::Git(_)
            | Refusal::NotRead(_)
            | Refusal::NotWritten(_)
            | Refusal::NotTheDiff => BlockedBy::Unread,
        }
    }

    /// The reason as a sentence.
    pub(super) fn sentence(&self) -> String {
        let words = self.to_string();
        let mut signs = words.chars();
        let first = signs.next().map(|sign| sign.to_ascii_uppercase());
        first.into_iter().chain(signs).chain(['.']).collect()
    }
}

impl<'a> Sight<'a> {
    pub(super) fn of(desk: &'a Desk) -> Self {
        Self {
            desk,
            places: desk.machine.places(),
            repositories: RefCell::default(),
            seen: RefCell::default(),
            silent: RefCell::default(),
        }
    }

    /// Notes where git gave no answer.
    fn heard(&self, git: &Git, folder: &Path) {
        if git.was_silent() {
            self.silent.borrow_mut().insert(folder.to_owned());
        }
    }

    /// How a file stands in every checkout of its project, in the order of the checkouts, or the person's own in
    /// its folder.
    pub(super) fn stands(&self, project: Option<ProjectId>, path: &str) -> Vec<Checkout> {
        let Some(project) = project else {
            let own = self.desk.machine.harness.as_deref().map(|folder| Checkout {
                repository: None,
                file: own::now(folder, path),
            });
            return own.into_iter().collect();
        };
        let key = (project, path.to_owned());
        if let Some(seen) = self.seen.borrow().get(&key) {
            return seen.clone();
        }
        let of = self.places.iter().filter(|one| one.project == project);
        let all: Vec<Checkout> = of.map(|one| self.stands_in(&one.folder, path)).collect();
        self.seen.borrow_mut().insert(key, all.clone());
        all
    }

    fn stands_in(&self, folder: &Path, path: &str) -> Checkout {
        let git = self.desk.git(folder);
        let mut known = self.repositories.borrow_mut();
        let repository = known
            .entry(folder.to_owned())
            .or_insert_with(|| git.first_commit().ok());
        let checkout = match repository {
            Some(repository) => Checkout {
                repository: repository.clone(),
                file: accept::now(&git, path),
            },
            // Nothing more is asked of a checkout that gave no answer.
            None => Checkout {
                repository: None,
                file: Err(Unsaid),
            },
        };
        self.heard(&git, folder);
        checkout
    }

    /// Where a change is accepted, with what stands in the way there, if anything. The error is what stands in the
    /// way of it in every place.
    pub(super) fn place(
        &self,
        proposed: &ProposedChange,
        offered: &Offered,
    ) -> Result<(At<'_>, Result<(), Stop>), Stop> {
        let diff = offered.diff();
        let sanitizer = self.desk.machine.sanitizer.as_ref();
        let Some(project) = proposed.project else {
            let harness = self.desk.machine.harness.as_deref();
            let folder = harness.ok_or(Stop::NoFolder)?;
            let looked = own::look(folder, offered, sanitizer);
            return Ok((At::Own(folder), looked.map_err(Stop::from)));
        };
        let named = proposed.repository.as_ref();
        let stands = self.stands(Some(project), &diff.path);
        let of = self.places.iter().filter(|one| one.project == project);
        let mut all: Vec<(&Place, &Checkout)> = of
            .zip(&stands)
            .filter(|(_, checkout)| may_be(named, checkout))
            .collect();
        // One that says that it is the repository goes before one that may be it.
        all.sort_by_key(|(_, checkout)| named.is_none() || checkout.repository.as_ref() != named);
        let message = words::message(diff, proposed.id);
        let look = |place: &Place| {
            let git = self.desk.git(&place.folder);
            let looked = accept::look(&git, offered, named, &message, sanitizer);
            self.heard(&git, &place.folder);
            looked.map_err(Stop::from)
        };
        let alone = |place: &Place| {
            let silent = self.silent.borrow();
            let mut others = all.iter().filter(|(one, _)| one.folder != place.folder);
            if let Some((one, _)) = others.find(|(one, _)| silent.contains(&one.folder)) {
                return Err(Stop::Unanswered(one.folder.clone()));
            }
            Ok(())
        };
        let fits = |checkout: &Checkout| {
            matches!(in_one(diff, checkout), Some(State::Open | State::Begun))
        };
        let (mut free, mut stopped): (Vec<(&Place, &Checkout)>, _) = (Vec::new(), None);
        for (place, checkout) in &all {
            if !fits(checkout) {
                continue;
            }
            match look(place) {
                Ok(()) if named.is_some() && checkout.repository.as_ref() == named => {
                    return Ok((At::Checkout(place), Ok(())));
                }
                Ok(()) => free.push((place, checkout)),
                Err(why) => {
                    stopped.get_or_insert((*place, why));
                }
            }
        }
        if let Some((place, first)) = free.first() {
            let is_one = free.len() == 1
                || first.repository.is_some()
                    && free
                        .iter()
                        .all(|(_, one)| one.repository == first.repository);
            let way = if is_one {
                alone(place)
            } else {
                Err(Stop::MoreThanOne)
            };
            return Ok((At::Checkout(place), way));
        }
        if let Some((place, why)) = stopped {
            return Ok((At::Checkout(place), Err(why)));
        }
        let (place, _) = all.first().ok_or(Stop::NoCheckout)?;
        // It does not fit there, so this says why, unless it became free just now.
        Ok((At::Checkout(place), look(place).and_then(|()| alone(place))))
    }

    /// What an acceptance of a proposal left that was stopped before its event. Each checkout of its project is
    /// asked, whichever repository it says it is of: the commit names the proposal, and the lock holds the diff.
    /// Two of them can be of one repository, and then both have the commit and one alone has the lock.
    ///
    /// What stands in one goes before the trouble of another. One that git does not read is passed over and told
    /// to `says`: an acceptance passes it over as well, and one worktree whose repository is gone would else keep
    /// the person from every rejection in the project.
    ///
    /// # Errors
    ///
    /// Where nothing is found and nobody can say it of one of them now, with its folder.
    fn begun(
        &self,
        proposed: &ProposedChange,
        offered: &Offered,
        says: &dyn Fn(String),
    ) -> Result<Option<Begun>, (PathBuf, Refusal)> {
        let diff = offered.diff();
        let Some(project) = proposed.project else {
            let Some(folder) = self.desk.machine.harness.as_deref() else {
                return Ok(None);
            };
            let is_written = own::is_written(folder, offered);
            let is_written = is_written.map_err(|why| (folder.to_owned(), why))?;
            return Ok(is_written.then_some(Begun::File));
        };
        let message = words::message(diff, proposed.id);
        let (mut found, mut unsaid) = (None, None);
        for place in self.places.iter().filter(|one| one.project == project) {
            let git = self.desk.git(&place.folder);
            match accept::left(&git, offered, &message) {
                Ok(Some(Left::Lock(lock))) => return Ok(Some(Begun::Lock(lock))),
                Ok(Some(Left::Commit { commit, lock })) => {
                    let branch = diff.branch().unwrap_or_default();
                    let branch = branch.strip_prefix("refs/heads/").unwrap_or(branch);
                    let is_locked = lock.is_some();
                    found = Some(Begun::Commit {
                        commit,
                        branch: branch.to_owned(),
                        lock,
                    });
                    if is_locked {
                        break;
                    }
                }
                Ok(Some(Left::Unread(error))) => says(format!(
                    "hive daemon: a rejection did not look into the checkout {}: {error}",
                    place.folder.display()
                )),
                Ok(None) => {}
                Err(why) => {
                    unsaid.get_or_insert_with(|| (place.folder.clone(), why));
                }
            }
        }
        match unsaid {
            Some(unsaid) if found.is_none() => Err(unsaid),
            _ => Ok(found),
        }
    }
}

/// What an acceptance left that was stopped before its event.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Begun {
    /// Its commit, on this branch, and its lock of the index where that is there still.
    Commit {
        commit: String,
        branch: String,
        lock: Option<PathBuf>,
    },
    /// Its lock of the index, before the branch moved.
    Lock(PathBuf),
    /// The person's own file with the change, which somebody else may have made as well.
    File,
}

impl Begun {
    /// Why the proposal is not rejected.
    fn problem(&self) -> Problem {
        // As where a hook came since that refuses the second yes.
        let or_else = |lock: &Path| {
            format!(
                "Where that is refused, take the lock {} away yourself and see what git status shows.",
                lock.display()
            )
        };
        let why = match self {
            Self::Commit {
                commit,
                branch,
                lock,
            } => {
                let short = commit.get(..12).unwrap_or(commit);
                let stands = format!(
                    "The proposal was accepted before, and its commit {short} stands on {branch}."
                );
                match lock {
                    // Git takes nothing back while the index is locked.
                    Some(lock) => format!(
                        "{stands} Accept it again to record it. After that git revert {short} takes it back. {}",
                        or_else(lock)
                    ),
                    None => format!(
                        "{stands} Accept it again to record it, or take it back with git revert {short} and reject the proposal then."
                    ),
                }
            }
            Self::Lock(lock) => format!(
                "The proposal was accepted before and that was stopped halfway, so the index of its repository is locked. Accept it again to finish it. {}",
                or_else(lock)
            ),
            Self::File => "The change of the proposal is written already. Accept it to record it, or take it out of the file and reject the proposal then.".to_owned(),
        };
        Problem::new(ErrorCode::CommandConflict, why)
    }
}

/// What accepting a proposal made.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Done {
    commit: Option<ExternalId>,
    workspace: Option<WorkspaceId>,
    /// What the daemon says of it, where the change does not stand everywhere yet.
    says: Option<String>,
}

/// The claim of a proposal, given back at its drop.
pub(super) struct Claim {
    of: Arc<Mutex<BTreeSet<ProposalId>>>,
    proposal: ProposalId,
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut claims = self.of.lock().unwrap_or_else(PoisonError::into_inner);
        claims.remove(&self.proposal);
    }
}

/// The decision that a person sends.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) struct Sent {
    pub(super) proposal: ProposalId,
    /// The reference of the diff that they were shown.
    pub(super) diff: BodyRef,
    pub(super) person: PersonId,
}

/// What the desk writes with.
pub struct Tools {
    /// The writer of the store.
    pub writer: Arc<dyn Write>,
    /// The clock of the daemon.
    pub clock: Arc<dyn Clock>,
    /// What the ids are drawn from.
    pub entropy: Arc<dyn Entropy>,
    /// The node of the daemon.
    pub node: NodeId,
    /// Takes what the daemon says.
    pub says: Box<dyn Fn(String) + Send + Sync>,
}

/// The desk at which proposals are made, shown and decided.
pub struct Desk {
    pub(super) machine: Machine,
    pub(super) tools: Tools,
    /// What each role was given and never used.
    pub(super) counts: Counts,
    /// What became of the sessions after each accepted change.
    pub(super) afters: Afters,
    claims: Arc<Mutex<BTreeSet<ProposalId>>>,
    /// Whether the daemon stops.
    stop: watch::Sender<bool>,
}

/// Why nothing was read or written.
fn not_written(why: &NotWritten) -> Problem {
    match why {
        NotWritten::Busy(_) => Problem::new(
            ErrorCode::Busy,
            "The writer of the store takes no work now. Try it again in a moment.",
        ),
        NotWritten::Store(_) | NotWritten::Lost => Problem::new(
            ErrorCode::Internal,
            "The store of the daemon gave no answer.",
        ),
    }
}

fn internal(error: impl fmt::Display) -> Problem {
    Problem::new(
        ErrorCode::Internal,
        format!("The log was not read: {error}."),
    )
}

/// `fold` with the events of `kinds` that a reader gives.
fn folded_by<P: Projection>(
    reader: &dyn Reader,
    kinds: &[&str],
    mut fold: P,
) -> Result<P, ReadError> {
    let kinds: Vec<KindOrFamily> = kinds
        .iter()
        .filter_map(|kind| Some(KindOrFamily::Kind((*kind).to_owned().try_into().ok()?)))
        .collect();
    let mut after = None;
    loop {
        let page = reader.of_kinds(&kinds, after.as_ref(), PAGE)?;
        for entry in &page.entries {
            if let Some(event) = entry.event() {
                fold.apply(event);
            }
        }
        after = page.until.or(after);
        if !page.more {
            return Ok(fold);
        }
    }
}

/// The proposals as the writer sees them, with what the jobs before this one in its group wrote.
fn kept_in(writing: &dyn Writing) -> Result<Proposals, StoreError> {
    let mut kept = Err(StoreError::new("the writer gave no view of its store"));
    writing.view(&mut |reader| {
        kept = folded_by(reader, STANDING, Proposals::default()).map_err(StoreError::new);
    });
    kept
}

/// The proposal that a person decides on, where it waits still and was shown with this diff.
fn judged(kept: &Proposals, sent: &Sent) -> Result<ProposedChange, Problem> {
    let one = kept.one(sent.proposal).ok_or_else(not_found)?;
    if one.proposed.diff != sent.diff {
        return Err(Problem::new(
            ErrorCode::CommandConflict,
            "The proposal has another diff than the one that was named. Read it again.",
        ));
    }
    if let Some(decided) = one.decision {
        let what = match decided.verdict {
            ProposalVerdict::Rejected => "rejected",
            _ => "accepted",
        };
        return Err(Problem::new(
            ErrorCode::CommandConflict,
            format!("The proposal was {what} already."),
        ));
    }
    Ok(one.proposed.clone())
}

pub(super) fn not_found() -> Problem {
    Problem::new(ErrorCode::NotFound, "No proposal has this id.")
}

fn claimed() -> Problem {
    Problem::new(
        ErrorCode::CommandConflict,
        "Another decision on this proposal is under way. Read the proposal again in a moment.",
    )
}

impl Desk {
    /// The desk over a machine.
    pub fn new(machine: Machine, tools: Tools) -> Self {
        Self {
            machine,
            tools,
            counts: Counts::default(),
            afters: Afters::default(),
            claims: Arc::default(),
            stop: watch::Sender::new(false),
        }
    }

    /// The daemon stops: what only reads has its git ended ([`Self::git`]), and records nothing of what that was ended
    /// over. The next daemon makes a pass again, whose firing nobody wrote.
    pub(super) fn stops(&self) {
        self.stop.send_replace(true);
    }

    /// Waits until nothing is left that hears of the stop, a look or a git of [`Self::git`], and says whether that is
    /// so within `grace`. A git that is there still hears of the stop within a moment, and only while the daemon runs.
    pub(super) async fn is_quiet(&self, grace: Duration) -> bool {
        tokio::select! {
            biased;
            () = self.stop.closed() => true,
            () = Deadline::after(grace) => false,
        }
    }

    /// Hears of the stop.
    pub(super) fn stopped(&self) -> watch::Receiver<bool> {
        self.stop.subscribe()
    }

    /// Whether the daemon stops.
    pub(super) fn is_over(&self) -> bool {
        *self.stop.borrow()
    }

    /// Git in a folder, for what only reads. It hears of the stop, which waits until none is left
    /// ([`Self::is_quiet`]). What makes a commit asks the git of the machine, which hears of none.
    pub(super) fn git(&self, folder: &Path) -> Git {
        let stopped = self.stopped();
        (self.machine.git)(folder).until(move || *stopped.borrow())
    }

    /// The proposals of the log, by the events of `kinds`.
    pub(super) fn kept(&self, kinds: &[&str]) -> Result<Proposals, Problem> {
        self.folded(kinds, Proposals::default)
    }

    /// The requests that the sessions sent a day over the last week, with their prices. Without prices there are none.
    fn loads(&self) -> Result<Vec<Load>, Problem> {
        let Some(prices) = (self.machine.prices)() else {
            return Ok(Vec::new());
        };
        let now = self.tools.clock.now();
        let since = now.unix_millis().saturating_sub(WEEK_MILLIS);
        let since = Timestamp::from_unix_millis(since).unwrap_or(Timestamp::MIN);
        let requests = self.folded(loads::KINDS, || Requests::since(since))?;
        Ok(requests.loads(DAYS, &prices, now))
    }

    /// A fold of the events of `kinds` in the log, on a reader of its own.
    fn folded<P: Projection>(&self, kinds: &[&str], new: impl Fn() -> P) -> Result<P, Problem> {
        let reader = self.tools.writer.reader().map_err(internal)?;
        let mut tried = 0;
        loop {
            match folded_by(reader.as_ref(), kinds, new()) {
                Err(ReadError::Stale(_)) if tried < TRIES => tried += 1,
                folded => return folded.map_err(internal),
            }
        }
    }

    /// The bodies that the store holds, as text. One that is gone, or is no text, is left out.
    pub(super) fn bodies(
        &self,
        wanted: impl IntoIterator<Item = BodyRef>,
    ) -> Result<BTreeMap<BodyRef, String>, Problem> {
        let mut left: BTreeSet<BodyRef> = wanted.into_iter().collect();
        let mut read = BTreeMap::new();
        while !left.is_empty() {
            let wants = std::mem::take(&mut left);
            let (sends, came) = sync_channel(1);
            let step = move |writing: &mut dyn Writing| {
                let _ = sends.send(step(writing, wants)?);
                Ok(())
            };
            let written = self.tools.writer.write(Box::new(step));
            written.map_err(|why| not_written(&why))?;
            let (some, rest) = came.recv().map_err(internal)?;
            read.extend(some);
            left = rest;
        }
        Ok(read)
    }

    /// One body, and where the store gives none, why.
    pub(super) fn body(&self, wanted: &BodyRef) -> Result<Body, Problem> {
        let wanted = wanted.clone();
        let (sends, came) = sync_channel(1);
        let reads = move |writing: &mut dyn Writing| {
            let bodies = writing.bodies();
            let bodies = bodies.ok_or_else(|| StoreError::new("the job was given no bodies"))?;
            let _ = sends.send(match bodies.get(&wanted) {
                Ok(bytes) => String::from_utf8(bytes).map_or(Body::Gone, Body::Text),
                Err(BlobError::Unknown | BlobError::Removed) => Body::Gone,
                Err(why) => Body::Unread(why.to_string()),
            });
            Ok(())
        };
        let written = self.tools.writer.write(Box::new(reads));
        written.map_err(|why| not_written(&why))?;
        came.recv().map_err(internal)
    }

    /// Claims a proposal for a decision, `None` where another one is under way.
    fn holds(&self, proposal: ProposalId) -> Option<Claim> {
        let mut claims = self.claims.lock().unwrap_or_else(PoisonError::into_inner);
        claims.insert(proposal).then(|| Claim {
            of: Arc::clone(&self.claims),
            proposal,
        })
    }

    /// Decides a proposal: makes the change of one that is accepted, or looks that none stands of one that is
    /// rejected, on a thread that may block, and gives the job that records the decision.
    pub(super) fn decides(
        self: &Arc<Self>,
        verdict: Decides,
        sent: Sent,
    ) -> Result<impl FnOnce(&mut dyn Writing) -> Recorded + Send + use<>, Problem> {
        let claim = self.holds(sent.proposal).ok_or_else(claimed)?;
        let proposed = self.still_open(&sent)?;
        let mut read = self.bodies([proposed.diff.clone()])?;
        let read = readable(read.remove(&proposed.diff));
        let (verdict, done) = match verdict {
            Decides::Accepted => (ProposalVerdict::Accepted, self.accepts(&proposed, read)?),
            Decides::Rejected => {
                self.rejects(&proposed, read)?;
                (ProposalVerdict::Rejected, Done::default())
            }
        };
        let desk = Arc::clone(self);
        Ok(move |writing: &mut dyn Writing| {
            let _claim = claim;
            desk.records(writing, &sent, verdict, done)
        })
    }

    /// Makes the change of a proposal that is accepted.
    fn accepts(&self, proposed: &ProposedChange, read: Readable) -> Result<Done, Problem> {
        let made = read.and_then(|(_, offered)| self.makes(proposed, &offered?));
        let done = made.map_err(|why| {
            Problem::new(
                ErrorCode::CommandRefused,
                format!("Nothing has changed. {}", why.sentence()),
            )
        })?;
        if let Some(says) = &done.says {
            (self.tools.says)(says.clone());
        }
        Ok(done)
    }

    /// Looks that no change stands of a proposal that is rejected. Of one whose diff nobody could accept, or whose
    /// diff was removed after its time, there is nothing to look for.
    fn rejects(&self, proposed: &ProposedChange, read: Readable) -> Result<(), Problem> {
        let Ok((_, Ok(offered))) = read else {
            return Ok(());
        };
        let begun = Sight::of(self).begun(proposed, &offered, &self.tools.says);
        match begun {
            Ok(None) => Ok(()),
            Ok(Some(begun)) => Err(begun.problem()),
            Err((folder, why)) => Err(Problem::new(
                ErrorCode::CommandRefused,
                format!(
                    "Nothing is recorded, since nobody can say now whether the proposal was accepted before. In {}: {why}.",
                    folder.display()
                ),
            )),
        }
    }

    /// The proposal that a claim is held for, as the writer sees it.
    fn still_open(&self, sent: &Sent) -> Result<ProposedChange, Problem> {
        let (sends, came) = sync_channel(1);
        let asked = sent.clone();
        let written = self.tools.writer.write(Box::new(move |writing| {
            let _ = sends.send(judged(&kept_in(writing)?, &asked));
            Ok(())
        }));
        written.map_err(|why| not_written(&why))?;
        came.recv().map_err(internal)?
    }

    /// Makes the change of a proposal.
    fn makes(&self, proposed: &ProposedChange, offered: &Offered) -> Result<Done, Stop> {
        let sight = Sight::of(self);
        let (at, way) = sight.place(proposed, offered)?;
        way?;
        let sanitizer = self.machine.sanitizer.as_ref();
        let place = match at {
            At::Own(folder) => {
                own::accept(folder, offered, sanitizer)?;
                return Ok(Done::default());
            }
            At::Checkout(place) => place,
        };
        let git = (self.machine.git)(&place.folder);
        let message = words::message(offered.diff(), proposed.id);
        let repository = proposed.repository.as_ref();
        let made = accept::accept(&git, offered, repository, &message, sanitizer)?;
        let short = made.commit.get(..12).unwrap_or(&made.commit);
        let says = (!made.whole).then(|| {
            format!(
                "hive daemon: the commit {short} of an accepted proposal stands on its branch, but its file or the index could not be written, so git shows the change as taken back there"
            )
        });
        Ok(Done {
            commit: ExternalId::try_from(made.commit).ok(),
            workspace: place.workspace,
            says,
        })
    }

    /// Records a decision, where the proposal waits still.
    fn records(
        &self,
        writing: &mut dyn Writing,
        sent: &Sent,
        verdict: ProposalVerdict,
        done: Done,
    ) -> Recorded {
        if let Err(refused) = judged(&kept_in(writing)?, sent) {
            return Ok(Err(refused));
        }
        let Tools {
            clock,
            entropy,
            node,
            ..
        } = &self.tools;
        let decided = ProposalDecided {
            proposal: sent.proposal,
            verdict,
            workspace: done.commit.as_ref().and(done.workspace),
            commit: done.commit,
        };
        let made = Made {
            at: clock.now(),
            node: *node,
        };
        let id = draw(clock.as_ref(), entropy.as_ref()).map_err(StoreError::new)?;
        let event = decision(decided, sent.person, made, id).map_err(StoreError::new)?;
        let text = serde_json::to_string(&event).map_err(StoreError::new)?;
        match writing.writer().append(vec![text])?.first() {
            Some(Appended::New(at)) => Ok(Ok(Decided::Recorded {
                event: event.id,
                at: *at,
            })),
            other => Err(StoreError::new(format!(
                "the event of a decision on a proposal was not new: {other:?}"
            ))),
        }
    }

    /// The pass that records what the optimizer proposes, and how many proposals it made
    /// ([`super::pass`]). It reads files and asks git, on a thread that may block.
    ///
    /// # Errors
    ///
    /// Why nothing was recorded, in words.
    pub fn proposes(&self) -> Result<u64, String> {
        let said = |why: Problem| why.message;
        let kept = self.kept(STANDING).map_err(said)?;
        let is_known = |verdict: Option<ProposalVerdict>| {
            matches!(verdict, None | Some(ProposalVerdict::Rejected))
        };
        let all = kept.all().into_iter();
        let known = all.filter(|one| is_known(one.decision.map(|decision| decision.verdict)));
        let bodies = self.bodies(known.map(|one| one.proposed.diff.clone()));
        let bodies = bodies.map_err(said)?;
        let git = |folder: &Path| self.git(folder);
        let around = Around {
            git: &git,
            ..self.machine.around()
        };
        let places = self.machine.places().into_iter();
        let folders: Vec<Given> = places.map(|one| (one.folder, Some(one.project))).collect();
        let looked = Looked::of(&around, &folders);
        let read = |body: &BodyRef| bodies.get(body).cloned();
        let loads = self.loads().map_err(said)?;
        let prepared = Prepared::of(looked, &around, &kept, &read, &loads);
        if self.is_over() {
            return Err("the daemon stops, and what git had not said yet is not known".to_owned());
        }
        self.tells(&prepared.not);
        if prepared.is_empty() {
            return Ok(0);
        }
        let made = Made {
            at: self.tools.clock.now(),
            node: self.tools.node,
        };
        let sanitizer = Arc::clone(&self.machine.sanitizer);
        let (clock, entropy) = (
            Arc::clone(&self.tools.clock),
            Arc::clone(&self.tools.entropy),
        );
        let (sends, came) = sync_channel(1);
        let written = self.tools.writer.write(Box::new(move |writing| {
            let bodies = writing.bodies();
            let bodies = bodies.ok_or_else(|| StoreError::new("the job was given no bodies"))?;
            let mut draws = || draw(clock.as_ref(), entropy.as_ref()).ok();
            let (events, not) = prepared.events(
                made,
                sanitizer.as_ref(),
                &mut |passed| bodies.put(passed),
                &mut draws,
            )?;
            let is_made = |data: &Data| matches!(data, Data::AnalysisProposalMade(_));
            let count = events.iter().filter(|event| is_made(&event.data)).count();
            let texts: Result<Vec<String>, _> = events.iter().map(serde_json::to_string).collect();
            if count > 0 {
                writing.writer().append(texts.map_err(StoreError::new)?)?;
            }
            let _ = sends.send((count, not));
            Ok(())
        }));
        written.map_err(|why| not_written(&why).message)?;
        let (count, not) = came.recv().map_err(|error| error.to_string())?;
        self.tells(&not);
        Ok(u64::try_from(count).unwrap_or(u64::MAX))
    }

    /// Says what a pass left out, the first few lines whole.
    fn tells(&self, not: &[String]) {
        for line in not.iter().take(SAID) {
            (self.tools.says)(format!("hive daemon: the pass for proposals: {line}"));
        }
        if not.len() > SAID {
            let more = not.len() - SAID;
            (self.tools.says)(format!(
                "hive daemon: the pass for proposals: {more} more were left out. hive proposals look tells each."
            ));
        }
    }
}

/// The diff of a proposal as text with the change that it is, or why nobody can accept it as it was shown.
type Readable = Result<(String, Result<Offered, Stop>), Stop>;

/// Reads the text of a diff.
pub(super) fn readable(text: Option<String>) -> Readable {
    let text = text.ok_or(Stop::Removed)?;
    let offered = if text.len() > SHOWN_WHOLE {
        Err(Stop::TooLong)
    } else {
        Offered::read(&text).ok_or(Stop::NoDiff)
    };
    Ok((text, offered))
}

/// What the store says of one body.
#[derive(PartialEq, Eq, Debug)]
pub(super) enum Body {
    /// Its text.
    Text(String),
    /// It holds none, or one that is no text.
    Gone,
    /// It does not read it, for these words. It may do so another time.
    Unread(String),
}

/// What one step of a read of bodies gave, and what is left.
type Step = (Vec<(BodyRef, String)>, BTreeSet<BodyRef>);

/// Reads a few bodies in a job of the writer.
fn step(writing: &mut dyn Writing, mut wants: BTreeSet<BodyRef>) -> Result<Step, StoreError> {
    let bodies = writing.bodies();
    let bodies = bodies.ok_or_else(|| StoreError::new("the job was given no bodies"))?;
    let (mut read, mut asked, mut bytes) = (Vec::new(), 0, 0);
    while asked < STEP_BODIES && bytes < STEP_BYTES {
        let Some(body) = wants.pop_first() else {
            break;
        };
        asked += 1;
        let text = bodies.get(&body).ok();
        if let Some(text) = text.and_then(|bytes| String::from_utf8(bytes).ok()) {
            bytes += text.len();
            read.push((body, text));
        }
    }
    Ok((read, wants))
}
