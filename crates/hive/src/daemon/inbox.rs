//! The inbox in the daemon: what the jobs of the writer write for the needs-you items of phase 2
//! (`docs/concepts/needs-you.md`). The inbox of `hive-orch` decides (`hive_orch::inbox`) and the
//! daemon acts: after the events of a job, the job asks the writer's own copy of the inbox what to
//! raise and what falls due, and writes it in the same job (`hub.rs`, the function `inboxed`).
//!
//! # The standing rules
//!
//! The registry gives what the files declare with each snapshot ([`confirmed::Declares`]): at the
//! start of the daemon, and again after each scan that changed a definition file. A rule that takes the
//! recommendation of an item after a wait answers it on the first tick after that wait
//! ([`rule_takes`]). The answer is the event
//! `needs_you.answered` by the rule, at the time at which the daemon writes it, and the item stays in
//! the inbox until the person overturns it or closes it.
//!
//! **The wait is the daemon's to measure** ([`Standing`]). A hook states the time at which it was
//! fired, and any process with the token can send one, so that time dates the events of the hook
//! and decides nothing here: whether a deadline passed is asked of the clock of the daemon, on the tick
//! and in the job of a hook alike, and so is whether a wait is over, on the tick. (An item whose cause went away
//! is withdrawn as soon as the log says so, whatever the time of the event.) The raise of an item
//! in the job of a hook is dated by the hook too, so the daemon also keeps when its own clock saw
//! it raised, and the wait passes from the later of the two. A hook that states a time ahead, or
//! one long gone, brings no take forward.
//!
//! **The person sees an item before a rule takes it.** After a start of the daemon, and after a scan
//! gave other rules than those that stood, no rule takes anything before its wait has passed once
//! more, or [`SEEN_FIRST`] where that is less. What gathered while the daemon was off, and what
//! waited when a rule came into force, is then in the inbox for that long first. The same holds for
//! what was asked in a folder that a later confirmation adds to those before it, from that
//! confirmation on, and what was asked in the other folders goes on. What the daemon saw of a raise is
//! kept in memory, so after a start this is all that holds for an item that a hook had dated back.
//!
//! **While what an event of the log said is lost, no rule takes anything** (`placing/lost.rs`), and what was raised by then
//! waits for the person alone after that as well. Their own answer to an item may be the event that is lost: the item is
//! open again by the log, and a rule that takes the recommendation would give the answer that they refused. So once they
//! said that they know of the lost events, a rule answers only what is raised after that word
//! ([`AcceptedLosses::is_the_persons_alone`]), by the order of the log, and so after each start too.
//!
//! **A job answers by the rules that stand as it runs** ([`Standing`]). It may wait behind others for
//! the writer, and a rule that the hub took out meanwhile answers nothing in it.
//!
//! **No job asks the disk where a session asks** ([`Standing::go_by`]). The tick has the folders read before its job, where a
//! rule would take an item by its time and its words ([`Standing::unread`]), with no lock held, and the job goes by what was
//! read for it. **A folder of which nobody knows decides nothing**: the item waits for the person, who may answer it as ever, and
//! the next tick asks again. That is so too of a folder that the person confirmed and that gives no answer. A rule answers in
//! the name of the person, so for it nothing counts that was read before its own tick began ([`Looked`]), nor what was read of a
//! folder that is silent since: a session may have put another folder there in between.
//!
//! An item of a run that the tree of the projections does not hold is left to the person, as its
//! project is not known, and a rule of that project may ask about it. That is an item whose run was
//! folded (`hub/fold.rs`) as well.
//!
//! **No rule of a file answers until the person confirmed it.** A definition file lies where a
//! session can write it, so a session could write the rule that grants what it asks, or that takes
//! the recommendation of its own question. So the rules of the files are held against those that the
//! person confirmed as a whole, and what is in force is what [`confirmed`] gives. Beside that, no
//! rule answers a permission: the inbox gives the rules no call, and a rule answers no permission
//! whose call it is not given (`hive_orch::inbox::due::take_of`).
//!
//! # The switch
//!
//! It is off until the person turns it on: the installation's setting steer, which the door holds
//! ([`Door::steer`]) as the start of the daemon read it (`steered.rs`). While it is off, nothing is raised
//! and nothing falls due. The projection follows the log all the same, as it decides nothing.
//!
//! A budget that is reached raises an item in the job that writes `budget.reached` ([`of_budget`]). One
//! that was reached while the switch was off raises none later.
//!
//! A request for a permission that a rule refused raises nothing: the harness has its answer
//! ([`refused`]). Where a daemon took the hook of the request too late and raised an item, and the
//! shim of the hook had refused it, the job that takes the hook from the spool withdraws the item
//! ([`withdraws`]).
//!
//! # Words
//!
//! The question of an item and its options are words, which a record never carries: each is a
//! body, which only a sanitizer's pass lets into the store ([`Passed`]). The hub holds the
//! sanitizer that it was given ([`Given::sanitizer`]), and the sanitizer of phase 1 where it was
//! given none, which passes nothing. Words go to the store only as [`Words`], which holds them only
//! where the sanitizer passed them. Words that it did not pass stay out of the store, and the item
//! keeps its facts and a reference that names no content: the scheme [`WITHHELD`] and a digest
//! drawn from the entropy of the job, so that no reference can be matched against the words.
//!
//! The doc of [`BodyRef`] says that only the store makes a reference. The store has no way yet to
//! make one that names no content: its one way, [`Blobs::put`], takes words that passed. So the
//! daemon makes the withheld reference here, until the store gives that way in a later change. A
//! reader resolves it to [`BlobError::Unknown`], as any reference that the store does not hold, so
//! no read of an item breaks.
//!
//! # A call that is not shown
//!
//! The question of a permission shows the call and not only its tool: the body that a report of the
//! request gave (`permission.reported`). The adapter hands the words of the call over beside the
//! request ([`Asked`]), and the job that takes the request passes them through the sanitizer,
//! stores them and writes the report ([`reports`]), before the inbox raises the item. Where no
//! report gave the call, where the store does not hold it, where the question with the call is longer
//! than the API gives of one text ([`WHOLE_MOST`]), and where the sanitizer did not pass the
//! question as it is, the item offers no option that lets the call run, only the one that refuses it.
//! So no surface offers a yes to a call that it cannot show to its end, and the daemon takes none;
//! the person allows the call in the session itself. Words that the sanitizer rewrote are not the
//! call: an agent that knows what a mask covers could write a command under it. So no report is
//! written of them. A question is never cut before it is stored with
//! such an option beside it: a surface would show it as whole.
//!
//! # A call that a rule holds
//!
//! Where a rule of the interceptor held the call for the person, the question names the rule and
//! gives its reason, before the words of the call ([`held`]). The reason is a part of the question,
//! so it passes the sanitizer with it, and a question that it makes too long offers no yes.
//!
//! # A question of a session
//!
//! A call of the tool with which an agent asks the person ([`QUESTION_TOOL`]) is raised as the question
//! that it is, with an option that takes the person's words in the place of the yes
//! (`hive_orch::inbox::source`). What stands above of the yes holds for that option: it is offered only
//! where the item shows the whole call. The words go into the session as the send says (`inbox/send.rs`).
//!
//! [`Door::steer`]: hive_api::contract::door::Door::steer
//! [`Given::sanitizer`]: super::hub::Given::sanitizer

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use hive_adapter::Asked;
use hive_api::contract::inbox::WHOLE_MOST;
use hive_claude::steer::QUESTION_TOOL;
use hive_core::actor::Actor;
use hive_core::body::BodyRef;
use hive_core::clock::{Clock, Entropy, NoEntropy, draw};
use hive_core::event::needs::{Answered, Expired, Withdrawn};
use hive_core::event::permission::{ReportOn, Reported};
use hive_core::event::{
    Data, Event, EventError, EventFields, EventId, KindName, ReportKey, Source,
};
use hive_core::handle::SecretRef;
use hive_core::id::{ExternalId, NodeId, ProjectId, RunId};
use hive_core::name::RuleName;
use hive_core::needs::{
    NeedsError, NeedsYouId, NeedsYouKind, NeedsYouOption, RaisedItem, RaisedItemFields,
};
use hive_core::place::Folder;
use hive_core::time::{Duration, Timestamp};
use hive_orch::inbox::confirm::given::Confirmation;
use hive_orch::inbox::confirm::in_force::{InForce as Ruled, Sessions};
use hive_orch::inbox::confirm::list::{Found, Git, List, ListedFolder, Project};
use hive_orch::inbox::confirm::place::Where;
use hive_orch::inbox::due::{Due, Take, cause, due};
use hive_orch::inbox::exposed::{Exposure, Reached};
use hive_orch::inbox::item::{Entry, State};
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::rules::Spelled;
use hive_orch::inbox::source::{
    Id, PERMISSION_OPTIONS, QUESTION_OPTIONS, Question, Raise, SECRET_OPTIONS, permissions, secrets,
};
use hive_store::contract::{BlobError, Blobs, NotPassed, Passed, Sanitizer};
use hive_store::projections::tree::Tree;

use self::held::{Hold, Holds};
use self::place::Folders;
use super::picture::{Picture, Search};
use super::placing::accepted::AcceptedLosses;
use super::placing::lost::Lost;

pub mod allowed;
pub mod called;
pub mod confirmed;
pub mod held;
pub mod place;
pub mod refused;

/// The scheme of a reference to words that the sanitizer did not pass, which the store never
/// held: it names no content.
pub const WITHHELD: &str = "withheld";

/// The random bytes of the digest of a withheld reference: 40 hexadecimal digits.
const WITHHELD_BYTES: usize = 20;

/// Why the inbox wrote nothing in a job. The job fails, and what it wrote is dropped.
#[derive(Debug)]
pub enum Unwritten {
    /// The system gave no randomness for a made id or a withheld reference.
    NoEntropy(NoEntropy),
    /// The store did not take a body.
    Body(BlobError),
    /// An item that the inbox composed breaks a rule of an item.
    Item(NeedsError),
    /// An event that the inbox composed breaks a rule of its kind.
    Event(EventError),
    /// The sanitizer could not check words that stand nowhere else ([`Words::checked`]).
    Unchecked,
}

impl std::fmt::Display for Unwritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEntropy(_) => f.write_str("the system gave no randomness for the inbox"),
            Self::Body(error) => write!(f, "the store did not take a body of the inbox: {error}"),
            Self::Item(error) => write!(f, "an item of the inbox breaks its rules: {error:?}"),
            Self::Event(error) => write!(f, "an event of the inbox breaks its kind: {error:?}"),
            Self::Unchecked => {
                f.write_str("nobody can say now what the words hold that no store may")
            }
        }
    }
}

impl std::error::Error for Unwritten {}

/// Words on their way to the store: held only where a sanitizer passed them.
///
/// The one way to make it is [`Words::of`], which asks the sanitizer: words that it did not pass
/// are dropped there, so no value of this type carries words that no sanitizer passed.
pub enum Words {
    /// Words that the sanitizer passed.
    Passed(Passed),
    /// Words that it did not pass, which this value no longer holds.
    Withheld,
}

impl Words {
    /// The words, as the sanitizer judged them: held where it passed them, dropped where not.
    pub fn of(sanitizer: &dyn Sanitizer, words: &str) -> Self {
        Passed::through(sanitizer, words.as_bytes().to_vec()).map_or(Self::Withheld, Self::Passed)
    }

    /// The same, for words that whoever gives them drops once an item has them. Where the sanitizer cannot check them now,
    /// as with a vault that is closed, they are given again later and nothing is written of them.
    pub fn checked(sanitizer: &dyn Sanitizer, words: &str) -> Result<Self, Unwritten> {
        match Passed::through(sanitizer, words.as_bytes().to_vec()) {
            Ok(passed) => Ok(Self::Passed(passed)),
            Err(NotPassed::Held) => Ok(Self::Withheld),
            Err(NotPassed::Unchecked) => Err(Unwritten::Unchecked),
        }
    }

    /// Whether the sanitizer passed `words` as they are, and masked nothing in them.
    pub fn shows(&self, words: &str) -> bool {
        matches!(self, Self::Passed(passed) if passed.body() == words.as_bytes())
    }

    /// The reference of the words: the store's, once it holds the words that passed, or a
    /// withheld reference drawn from `entropy`, with nothing stored.
    pub fn body(self, blobs: &mut dyn Blobs, entropy: &dyn Entropy) -> Result<BodyRef, Unwritten> {
        match self {
            Self::Passed(passed) => blobs.put(passed).map_err(Unwritten::Body),
            Self::Withheld => withheld(entropy),
        }
    }
}

/// A reference that names no content: the scheme [`WITHHELD`] and a digest drawn from `entropy`.
pub fn withheld(entropy: &dyn Entropy) -> Result<BodyRef, Unwritten> {
    let mut bytes = Vec::with_capacity(WITHHELD_BYTES);
    while bytes.len() < WITHHELD_BYTES {
        bytes.extend_from_slice(&entropy.draw().map_err(Unwritten::NoEntropy)?);
    }
    bytes.truncate(WITHHELD_BYTES);
    let mut text = format!("{WITHHELD}:");
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(BodyRef::try_from(text)
        .unwrap_or_else(|_| unreachable!("a withheld reference is a reference")))
}

/// The standing rules in force, with the folders of the projects, as one comparison of the files with
/// the confirmation gives both ([`confirmed`]).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct InForce {
    /// The rules, which answer only where the person confirmed them.
    rules: Ruled,
    /// Those of them that a file declares now, each with the line at which it stands.
    declared: Vec<(Spelled, u32)>,
    /// Where a folder belongs.
    folders: Arc<Folders>,
    /// The confirmation by which the rules answer, with what lapsed from it, as the hub held it. `None`
    /// where the person confirmed none.
    by: Option<Confirmation>,
    /// The list that the person confirmed with it, or an empty one where it is not known.
    confirmed: Arc<List>,
    /// Whether that list is known, or nothing was confirmed, and the installation's own file reads, which alone
    /// declares a rule that answers. Where one is not so, nobody knows what became of a rule.
    is_read: bool,
    /// The projects over which a case put the rules in force itself, which answer in every folder.
    #[cfg(test)]
    given: Option<Vec<ProjectId>>,
}

impl InForce {
    /// The rules that a file declares now, each with the line at which it stands. A confirmed rule that
    /// asks stays in force where its file declares it no more, and stands nowhere.
    pub fn declared(&self) -> &[(Spelled, u32)] {
        &self.declared
    }

    /// Whether `standing`, the last confirmation of the log on this node, is the one by which the rules
    /// answer, and no other rule lapsed from it.
    fn answers_by(&self, standing: Option<&Confirmation>) -> bool {
        #[cfg(test)]
        if self.given.is_some() {
            return true;
        }
        self.by.as_ref() == standing
    }

    /// Whether `rule`, one of the declared, holds in `project` as it is in force.
    pub fn holds(&self, rule: &Spelled, project: ProjectId) -> bool {
        self.rules.holds(rule, project)
    }

    /// The folders of this node that the person confirmed, each with its project.
    fn answers_in(&self) -> impl Iterator<Item = (ProjectId, &ListedFolder)> {
        let projects = self.confirmed.projects.iter();
        let folders = projects.flat_map(|one| one.folders.iter().map(|of| (one.at.project, of)));
        folders.filter(|(_, folder)| folder.node.is_none() && folder.stands)
    }

    /// Each folder of this node that the confirmed list puts to a project and that the one of `later` does not:
    /// with that project, with the one beside which it is listed, and its path. No rule of the project around
    /// such a folder answered there, or of the one beside it.
    fn names_no_more(&self, later: &Self) -> Vec<(ProjectId, ProjectId, PathBuf)> {
        let named = |rules: &Self| -> BTreeSet<(ProjectId, ProjectId, PathBuf)> {
            let of = |one: &Project| {
                let beside = one.at.project;
                let own = one.folders.iter().filter(|folder| folder.node.is_none());
                let own = own.map(|folder| (beside, beside, PathBuf::from(&folder.folder)));
                let others = one.others.iter();
                let others = others
                    .map(|other| (other.project, beside, PathBuf::from(&other.folder.folder)));
                own.chain(others).collect::<Vec<_>>()
            };
            rules.confirmed.projects.iter().flat_map(of).collect()
        };
        let later = named(later);
        let gone = named(self).into_iter().filter(|one| !later.contains(one));
        gone.collect()
    }

    /// The names of the rules, in the order in which they are asked.
    #[cfg(test)]
    pub(crate) fn names(&self) -> Vec<&str> {
        let names = self.rules.names().into_iter();
        names.map(RuleName::as_str).collect()
    }
}

/// For how long after a start of the daemon, and after its standing rules changed, no rule takes a
/// recommendation, or for the wait of the rule where that is less: 15 minutes, in milliseconds.
pub const SEEN_FIRST: u64 = 15 * 60_000;

/// The standing rules as the hub holds them: those in force, and what the clock of the daemon says
/// of when they may take a recommendation (the module doc, The standing rules). Every clone is of the
/// same rules, so a job that was handed one answers by those that stand as it runs.
#[derive(Clone, Debug)]
pub struct Standing {
    now: Arc<Mutex<Stands>>,
    /// Each item whose raise the job of a hook wrote, for as long as it is open.
    raised: Arc<Mutex<BTreeMap<NeedsYouId, Raised>>>,
    /// What was read of the disk, where the rules go by that.
    picture: Arc<OnceLock<Picture>>,
    /// How many events of the log are lost, where somebody counts them.
    lost: Arc<OnceLock<Lost>>,
    /// Those that the person accepted, and where in the log.
    accepted: AcceptedLosses,
}

/// Whether a standing rule stands behind what it answered before ([`Standing::behind`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Behind {
    /// It stands as the person had confirmed it before it answered.
    Stands,
    /// It was taken out or changed since, or the person confirmed the rules anew.
    Over,
    /// Nobody knows it now: the rules are not compared with what the person confirmed yet, as for a moment after a
    /// start, or the file that declares them does not read.
    NotCompared,
}

/// The rules in force at one moment, with the times from which they are.
#[derive(Clone, Debug)]
struct Stands {
    rules: Arc<InForce>,
    /// Whether none of them answers for now, as something came that they are not compared with yet
    /// (`inbox/confirmed.rs`).
    held: bool,
    /// When the daemon started, or when these rules came into force, by the clock of the daemon.
    since: Timestamp,
    /// Each folder that a later confirmation added to those in which the same rules answer, and when.
    added: BTreeMap<(ProjectId, ListedFolder), Timestamp>,
}

/// What the daemon saw of an item as it was raised.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Raised {
    /// The item.
    pub item: NeedsYouId,
    /// When, by the clock of the daemon.
    pub at: Timestamp,
    /// The folder of this node in which its session asked, as the harness named it, where it did.
    pub folder: Option<PathBuf>,
}

impl Standing {
    /// The rules `rules` of a daemon that starts at `now`, of whose log the person accepted `accepted`.
    pub fn new(rules: Arc<InForce>, accepted: AcceptedLosses, now: Timestamp) -> Self {
        let stands = Stands {
            rules,
            held: false,
            since: now,
            added: BTreeMap::new(),
        };
        Self {
            now: Arc::new(Mutex::new(stands)),
            raised: Arc::default(),
            picture: Arc::default(),
            lost: Arc::default(),
            accepted,
        }
    }

    /// Has no rule take anything while `lost` says that events of the log are lost, for every clone: one of them
    /// may have been a word of the person that no rule goes past.
    pub fn counts_lost(&self, lost: Lost) {
        let _ = self.lost.set(lost);
    }

    /// What counts the lost events, where somebody does.
    pub fn lost(&self) -> Option<&Lost> {
        self.lost.get()
    }

    /// How many events of the log are lost that something waits for, as the installation says it.
    pub fn unknown_events(&self) -> Option<NonZeroU32> {
        self.lost()?.shown()
    }

    /// Has the rules ask `picture` for every folder, and no disk, for every clone.
    pub fn go_by(&self, picture: &Picture) {
        let _ = self.picture.set(picture.clone());
    }

    /// The rules in force from `now` on, for every clone. Rules that say what those before said, over the
    /// same project tree, came into force when those did, also where they stand at other lines now. A
    /// folder that a confirmation adds to them counts from `now` on, and so does one in which it names a
    /// folder of another project no more.
    pub fn define(&self, rules: Arc<InForce>, now: Timestamp) {
        let mut stands = self.stands();
        if !rules.rules.says_the_same(&stands.rules.rules) {
            stands.since = now;
            stands.added.clear();
        } else if !Arc::ptr_eq(&rules.confirmed, &stands.rules.confirmed) {
            let before: BTreeSet<_> = stands.rules.answers_in().collect();
            let gone = stands.rules.names_no_more(&rules);
            let covers_more = |project: ProjectId, folder: &ListedFolder| {
                gone.iter().any(|(own, beside, at)| {
                    *own != project && (*beside == project || at.starts_with(&folder.folder))
                })
            };
            let added = |(project, folder): &(ProjectId, &ListedFolder)| {
                !before.contains(&(*project, *folder)) || covers_more(*project, folder)
            };
            let new: Vec<_> = (rules.answers_in().filter(added))
                .map(|(project, folder)| (project, folder.clone()))
                .collect();
            let stay: BTreeSet<_> = rules.answers_in().collect();
            (stands.added).retain(|(project, folder), _| stay.contains(&(*project, folder)));
            stands.added.extend(new.into_iter().map(|one| (one, now)));
        }
        stands.rules = rules;
    }

    /// Has none of the rules answer from now on where `held`, for every clone, and lets them answer again
    /// where not.
    pub fn hold(&self, held: bool) {
        self.stands().held = held;
    }

    /// The rules in force.
    pub fn rules(&self) -> Arc<InForce> {
        Arc::clone(&self.stands().rules)
    }

    fn stands(&self) -> MutexGuard<'_, Stands> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the clock of the daemon saw raised.
    fn saw(&self) -> MutexGuard<'_, BTreeMap<NeedsYouId, Raised>> {
        self.raised.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// When the clock of the daemon saw `item` raised, where a job of a hook raised it.
    #[cfg(test)]
    pub(crate) fn saw_raised(&self, item: NeedsYouId) -> Option<Timestamp> {
        self.saw().get(&item).map(|raised| raised.at)
    }

    /// The folder in which `item` was asked, where the daemon knows it.
    #[cfg(test)]
    pub(crate) fn saw_asked_in(&self, item: NeedsYouId) -> Option<PathBuf> {
        self.saw().get(&item)?.folder.clone()
    }

    /// Keeps what the daemon saw of each of `items` as it was raised, and forgets each item that is open
    /// no more in `inbox`, which holds them.
    ///
    /// The folder of each is asked for now, so that a surface can soon say whether a rule will answer there.
    pub fn raised(&self, items: Vec<Raised>, inbox: &Inbox) {
        if let Some(picture) = self.picture.get() {
            let folders = items.iter().filter_map(|one| one.folder.as_deref());
            for of in folders.filter_map(search_of) {
                let _ = picture.remembers(&of);
            }
        }
        let mut raised = self.saw();
        raised.extend(items.into_iter().map(|one| (one.item, one)));
        raised.retain(|item, _| {
            let entry = inbox.entry(*item);
            entry.is_some_and(|entry| entry.state() == State::Open)
        });
    }

    /// The sessions of the items whose runs `tree` files, over the rules as they stand now. Where only what
    /// falls at or before `until` is asked for, no folder is asked for besides, and each by what its tick `looked` at.
    fn known<'a>(&'a self, tree: &'a Tree, until: Option<(Timestamp, Looked)>) -> Known<'a> {
        let (until, looked) = until.unzip();
        Known {
            stands: self.stands().clone(),
            standing: self,
            tree,
            until,
            looked,
            places: RefCell::default(),
            unread: RefCell::default(),
        }
    }

    /// The folders of which nobody knows yet and that say whether a rule may take an item of `inbox` at `now`, as
    /// [`Standing::takes`] asks for them by what its tick `looked` at. They are looked at before that.
    pub fn unread(
        &self,
        inbox: &Inbox,
        tree: &Tree,
        confirmed: Option<&Confirmation>,
        (now, looked): (Timestamp, Looked),
    ) -> Vec<Search> {
        let sessions = self.known(tree, Some((now, looked)));
        let rules = &sessions.stands.rules;
        if !sessions.stands.held && rules.answers_by(confirmed) {
            rules.rules.takes(inbox, &sessions, now);
        }
        let mut unread = sessions.unread.into_inner();
        unread.dedup();
        unread
    }

    /// Whether the time came at `now` for a rule to take an item of `inbox`, whose runs `tree` files, by the
    /// clock of the daemon and the words of the rules. It asks for no folder, so the hub asks it
    /// under its lock, and [`Standing::takes`] in the job says whether the rule may answer there.
    pub fn is_due(&self, inbox: &Inbox, tree: &Tree, now: Timestamp) -> bool {
        let sessions = ByTime {
            known: self.known(tree, Some((now, Looked(None)))),
            is_due: Cell::new(false),
        };
        let stands = &sessions.known.stands;
        if stands.held {
            return false;
        }
        stands.rules.rules.takes(inbox, &sessions, now);
        sessions.is_due.get()
    }

    /// What the rules take at `now` by the clock of the daemon, of the items of `inbox`, whose runs
    /// `tree` files: nothing where `confirmed`, the last confirmation of the log, is not the one by which
    /// they answer. A rule goes by what its tick `looked` at.
    pub fn takes(
        &self,
        inbox: &Inbox,
        tree: &Tree,
        confirmed: Option<&Confirmation>,
        (now, looked): (Timestamp, Looked),
    ) -> Vec<Take> {
        let sessions = self.known(tree, Some((now, looked)));
        let rules = &sessions.stands.rules;
        if sessions.stands.held || !rules.answers_by(confirmed) {
            return Vec::new();
        }
        rules.rules.takes(inbox, &sessions, now)
    }

    /// Whether `rule`, which `project` declares, or the installation where that is `None`, stands behind what
    /// it answered at `at` still: a file declares it as the person had confirmed it before, by `confirmed`, the
    /// last confirmation of the log. A new confirmation of the same rule does not stand behind an answer before
    /// it.
    pub fn behind(
        &self,
        (rule, project): (&RuleName, Option<ProjectId>),
        at: Timestamp,
        confirmed: Option<&Confirmation>,
    ) -> Behind {
        let Some(confirmed) = confirmed.filter(|confirmed| confirmed.at < at) else {
            return Behind::Over;
        };
        if confirmed.lapsed.contains_key(rule) {
            return Behind::Over;
        }
        let stands = self.stands();
        if stands.held || !stands.rules.is_read || !stands.rules.answers_by(Some(confirmed)) {
            return Behind::NotCompared;
        }
        let is_it = |(one, _): &(Spelled, u32)| {
            one.name == *rule && one.project == project && one.form.answers()
        };
        if stands.rules.declared.iter().any(is_it) {
            Behind::Stands
        } else {
            Behind::Over
        }
    }

    /// When a rule takes the recommendation of `entry`, an item of `inbox` whose runs `tree` files,
    /// and what it takes, as [`Standing::takes`] will: for a surface that shows it to the person
    /// before. `None` where no rule will, also where the item expires before that.
    pub fn take_of(
        &self,
        inbox: &Inbox,
        entry: &Entry,
        tree: &Tree,
        now: Timestamp,
    ) -> Option<(Timestamp, Take)> {
        let sessions = self.known(tree, None);
        let rules = &sessions.stands.rules.rules;
        rules.take_of(inbox, entry, &sessions, now)
    }
}

impl Stands {
    /// When the person confirmed the folder by which a rule answers at `at`, where that was later than
    /// these rules came into force.
    ///
    /// That is the nearest folder of the list at or above the one that the session works in. A worktree that
    /// the list does not name stands with a folder of its project in the same repository, so the latest of
    /// these counts for it.
    fn added_at(&self, at: &Where) -> Option<Timestamp> {
        let (declares, project) = at.declares.as_ref()?;
        let is_above = |folder: &ListedFolder| at.folder.starts_with(&folder.folder);
        let listed = self.rules.answers_in().filter(|(_, one)| is_above(one));
        let own = listed.max_by_key(|(_, one)| Path::new(&one.folder).components().count());
        let own = own.filter(|(_, one)| Path::new(&one.folder).starts_with(declares));
        if let Some((project, folder)) = own {
            return self.added.get(&(project, folder.clone())).copied();
        }
        let of = at.gits.iter().find_map(|git| match git {
            Git::Both(of) if declares.starts_with(&of.of().checkout) => Some(of.of()),
            _ => None,
        })?;
        let is_beside = |folder: &ListedFolder| match &folder.repository {
            Some(own) => own.common == of.common,
            None => Path::new(&folder.folder).join(".git") == Path::new(&of.common),
        };
        let added = self.added.iter();
        let beside = added.filter(|((of, one), _)| of == project && is_beside(one));
        beside.map(|(_, at)| *at).max()
    }
}

/// The sessions of the items of an inbox, as the daemon knows them: the project to which the tree files
/// a run at its start, and the folder that the hook named as its session asked, as it was looked at last, or is on
/// the disk at this moment where nobody looks at it for the rules ([`Standing::go_by`]). A run that the tree does not hold has no project that is known, and an item whose raise
/// this daemon did not see has no folder.
struct Known<'a> {
    stands: Stands,
    standing: &'a Standing,
    tree: &'a Tree,
    /// The time after which nothing is asked for, or `None` where any is.
    until: Option<Timestamp>,
    /// What the tick looked at that asks, or `None` where whoever asks only shows what a rule will do.
    looked: Option<Looked>,
    /// Where the sessions work that asked, each folder looked at once.
    places: RefCell<BTreeMap<PathBuf, Option<Where>>>,
    /// What nobody knows. To the rules such a folder is one that is not there, so none answers by it. None answers by another folder
    /// in its place either: of a repository the list names one alone for a place in its checkouts (`confirm/list.rs`).
    unread: RefCell<Vec<Search>>,
}

/// When a tick began to have the folders looked at by which its rules answer, or `None` where it did not. What was read before
/// that decides nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Looked(pub Option<Timestamp>);

/// The search for what stands at `folder`, where its path is one of a folder.
fn search_of(folder: &Path) -> Option<Search> {
    Some(Search::of_a_place(Folder::new(folder.to_str()?).ok()?))
}

impl Known<'_> {
    /// What `makes` makes of what stands at `folder`. A rule answers by what was read since its tick began, from a folder that
    /// gives answers still. A surface that says beforehand what a rule will do goes by what was read last.
    fn looked_at<T>(&self, folder: &Path, makes: impl Fn(place::By<'_>) -> Option<T>) -> Option<T> {
        let Some(picture) = self.standing.picture.get() else {
            return makes(place::ON_DISK);
        };
        let of = search_of(folder)?;
        let since_then = |began| {
            let known = picture.searched(&of, Some(began)).ok();
            known.filter(|known| !known.is_silent)
        };
        let tape = match self.looked {
            Some(Looked(began)) => began.and_then(since_then),
            None => picture.remembers(&of),
        };
        let made = tape.map(|tape| tape.given.made(|files, places| makes((files, places))));
        match made {
            Some(Ok(made)) => made,
            // The tick has it searched anew. The search asks for all that anything here may ask.
            _ => {
                self.unread.borrow_mut().push(of);
                None
            }
        }
    }

    /// Where the session of `item` works.
    fn place(&self, item: NeedsYouId) -> Option<Where> {
        let folder = self.standing.saw().get(&item)?.folder.clone()?;
        if let Some(known) = self.places.borrow().get(&folder) {
            return known.clone();
        }
        let folders = &self.stands.rules.folders;
        let place = self.looked_at(&folder, |by| folders.place(by, &folder));
        self.places.borrow_mut().insert(folder, place.clone());
        place
    }

    /// The first time at which the clock of the daemon lets a rule take `take`, whatever the time of the
    /// raise says, and for how long the person has it to see: once they had that time, and once the wait of
    /// the rule passed from when that clock saw the item raised, where it did. `None` where no rule with a
    /// wait takes it, and where the person alone answers it, since the log lost events and it was raised before they
    /// accepted that.
    fn by_the_clock(&self, take: &Take) -> Option<(Timestamp, Duration)> {
        if (self.standing.lost()).is_some_and(|lost| lost.events().is_some()) {
            return None;
        }
        if (self.standing.accepted).is_the_persons_alone(take.item) {
            return None;
        }
        let raised = (self.standing.saw().get(&take.item)).map(|raised| raised.at);
        let wait = self.stands.rules.rules.wait(take)?;
        let first = Duration::from_millis(SEEN_FIRST).map_or(wait, |first| wait.min(first));
        let seen = self.stands.since.checked_add(first)?;
        let at = match raised {
            Some(raised) => seen.max(raised.checked_add(wait)?),
            None => seen,
        };
        Some((at, first))
    }
}

impl Sessions for Known<'_> {
    fn project_of(&self, run: RunId) -> Option<ProjectId> {
        #[cfg(test)]
        if let Some(given) = &self.stands.rules.given {
            return given::project_of(given, run, self.tree);
        }
        Some(self.tree.run(run)?.project)
    }

    fn asks_at(&self, entry: &Entry) -> Option<Where> {
        #[cfg(test)]
        if self.stands.rules.given.is_some() {
            return Some(given::place(self.project_of(entry.run?)?));
        }
        self.place(entry.raised.id)
    }

    fn found(&self, folder: &Path) -> Option<Found> {
        self.looked_at(folder, |by| place::found(by, folder))
    }

    fn earliest(&self, take: &Take) -> Option<Timestamp> {
        let (at, first) = self.by_the_clock(take)?;
        // Where the item waits by the clock alone, its folder says nothing more of it.
        if self.stands.added.is_empty() || self.until.is_some_and(|until| at > until) {
            return Some(at);
        }
        let added = (self.place(take.item)).and_then(|at| self.stands.added_at(&at));
        match added {
            Some(added) => Some(at.max(added.checked_add(first)?)),
            None => Some(at),
        }
    }
}

/// The sessions of the items as [`Known`] has them, by time alone: it asks for no folder, lets no rule
/// answer, and keeps whether one would have to be asked for.
struct ByTime<'a> {
    known: Known<'a>,
    is_due: Cell<bool>,
}

impl Sessions for ByTime<'_> {
    fn project_of(&self, run: RunId) -> Option<ProjectId> {
        self.known.project_of(run)
    }

    fn asks_at(&self, entry: &Entry) -> Option<Where> {
        let saw = self.known.standing.saw();
        let has_a_folder =
            (saw.get(&entry.raised.id)).is_some_and(|raised| raised.folder.is_some());
        #[cfg(test)]
        let has_a_folder = has_a_folder || self.known.stands.rules.given.is_some();
        if has_a_folder {
            self.is_due.set(true);
        }
        None
    }

    fn found(&self, _: &Path) -> Option<Found> {
        None
    }

    fn earliest(&self, take: &Take) -> Option<Timestamp> {
        self.known.by_the_clock(take).map(|(at, _)| at)
    }
}

/// The rules that a case puts in force itself, as if the person had confirmed them.
#[cfg(test)]
pub(crate) mod given {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::PathBuf;

    use hive_core::id::{ProjectId, RANDOM_BYTES, RunId};
    use hive_core::spine::Project;
    use hive_core::time::Timestamp;
    use hive_orch::inbox::confirm::list::{List, ListedFolder, Project as Listed};
    use hive_orch::inbox::confirm::place::{Given, Where};
    use hive_orch::inbox::confirm::{Declared, compare};
    use hive_orch::inbox::rules::{ProjectAt, Reach, Scope, Spelled};
    use hive_registry::kinds::inbox::DeclaredRule;

    use super::{InForce, Tree};

    /// A run that no log opens, in which a case asks where the run says nothing of it. It is filed to the
    /// other project.
    pub(crate) fn run() -> RunId {
        RunId::new(Timestamp::MIN, [0x77; RANDOM_BYTES])
    }

    /// The project of each run whose own the case does not give.
    fn other() -> ProjectId {
        ProjectId::new(Timestamp::MIN, [0x77; RANDOM_BYTES])
    }

    /// The project to which `tree` files `run` where it is one of `given`, and the other one where it is
    /// not: `None` for a run that the tree does not hold.
    pub(super) fn project_of(given: &[ProjectId], of: RunId, tree: &Tree) -> Option<ProjectId> {
        if of == run() {
            return Some(other());
        }
        let project = tree.run(of)?.project;
        Some(if given.contains(&project) {
            project
        } else {
            other()
        })
    }

    /// The folder in which the sessions of `project` ask.
    fn folder(project: ProjectId) -> String {
        format!("/given/{project}")
    }

    /// Where a session of `project` asks.
    pub(super) fn place(project: ProjectId) -> Where {
        let folder = PathBuf::from(folder(project));
        Where {
            declares: Some((folder.clone(), project)),
            gits: Vec::new(),
            folder,
        }
    }

    /// The projects of the tree `tree`, those that `rules` name beside it, and the other one.
    fn projects(rules: &[DeclaredRule], tree: &[Project]) -> Vec<ProjectAt> {
        let mut parents: BTreeMap<ProjectId, Option<ProjectId>> = BTreeMap::new();
        parents.insert(other(), None);
        for rule in rules {
            if let Scope::Projects(named) | Scope::Only(named) = &rule.rule.scope {
                parents.extend(named.iter().map(|project| (*project, None)));
            }
        }
        parents.extend(tree.iter().map(|one| (one.id, one.parent)));
        let at = |(project, parent): (ProjectId, Option<ProjectId>)| ProjectAt {
            path: project.to_string(),
            project,
            parent,
        };
        parents.into_iter().map(at).collect()
    }

    /// Whether `project` is one of `named` or stands under one.
    fn is_under(projects: &[ProjectAt], project: ProjectId, named: &[ProjectId]) -> bool {
        let mut next = Some(project);
        while let Some(project) = next {
            if named.contains(&project) {
                return true;
            }
            let at = projects.iter().find(|at| at.project == project);
            next = at.and_then(|at| at.parent);
        }
        false
    }

    impl InForce {
        /// The rules `rules` over the project tree `tree`, whether the person confirmed them or not: a
        /// test puts them in force so. The daemon asks [`super::confirmed::Confirming`].
        pub(crate) fn new(rules: Vec<DeclaredRule>, tree: &[Project]) -> Self {
            let projects = projects(&rules, tree);
            let spelled = |one: DeclaredRule| {
                let holds_in = match one.rule.scope {
                    Scope::Everywhere => Reach::Everywhere,
                    Scope::Projects(named) => {
                        let of = projects.iter().map(|at| at.project);
                        Reach::Projects(of.filter(|of| is_under(&projects, *of, &named)).collect())
                    }
                    Scope::Only(named) => Reach::Projects(named),
                };
                let spelled = Spelled {
                    name: one.rule.name,
                    file: one.file,
                    project: one.rule.project,
                    names: Vec::new(),
                    holds_in,
                    form: one.rule.form,
                };
                (spelled, one.line)
            };
            let declared: Vec<(Spelled, u32)> = rules.into_iter().map(spelled).collect();
            let listed = |at: &ProjectAt| Listed {
                at: at.clone(),
                folders: vec![ListedFolder {
                    node: None,
                    folder: folder(at.project),
                    stands: true,
                    repository: None,
                }],
                others: Vec::new(),
            };
            let list = List {
                projects: projects.iter().map(listed).collect(),
                rules: declared.iter().map(|(rule, _)| rule.clone()).collect(),
            };
            let now = Declared {
                list: &list,
                projects: &projects,
                given: &Given::default(),
                reads: true,
                stopped: &BTreeMap::new(),
                moved: &BTreeSet::new(),
                asked: &[],
            };
            Self {
                rules: compare(&list, &BTreeMap::new(), now).in_force,
                declared,
                is_read: true,
                given: Some(projects.iter().map(|at| at.project).collect()),
                ..Self::default()
            }
        }
    }
}

/// What a job of the writer is given to write for the inbox: the node of the home, the clock and
/// the entropy of the job, and the sanitizer of the hub.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    /// The node of the home.
    pub node: NodeId,
    /// The clock: the time of a raise, and of the made ids.
    pub clock: &'a dyn Clock,
    /// The entropy of the made ids and of the withheld references.
    pub entropy: &'a dyn Entropy,
    /// The sanitizer, which passes the words of an item, or nothing.
    pub sanitizer: &'a dyn Sanitizer,
}

/// The most bytes that the question shows of the start of a call that is too long to be shown whole.
const START_MOST: usize = 16_384;

/// Whether a request for the permission of `tool` is a question of the agent to the person: the tool asks and
/// does nothing else.
fn asks_the_person(tool: &ExternalId) -> bool {
    tool.as_str() == QUESTION_TOOL
}

/// How the question of a permission to use `tool` begins, and that of an agent that asks the person with it.
fn asks_for(tool: &ExternalId) -> String {
    if asks_the_person(tool) {
        format!("A session asks the person a question with the tool {tool}")
    } else {
        format!("A session asks for the permission to use the tool {tool}")
    }
}

/// What follows [`asks_for`] before a call that is shown whole and that no rule holds.
const FOR_THIS_CALL: &str = ", for this call:\n";

/// What stands before a call that is shown whole, after the rule that holds it and its reason.
const THE_CALL: &str = "\nThis is the call:\n";

/// The words of the call that `question`, that of a permission to use `tool` or of an agent that asks with
/// it, shows whole as the person read it, or `None` where it shows none ([`asked`]).
///
/// Of a call that a rule holds they stand after the last line that announces a call, since the reason is
/// the rule's own text and may hold such a line too. The input of a call is JSON, which holds none. Where the
/// words that this gives are not those of the call all the same, they are not the input of the call that waits
/// either, and the yes is given to nobody (`inbox/send.rs`).
pub fn shown<'q>(question: &'q str, tool: &ExternalId) -> Option<&'q str> {
    let rest = question.strip_prefix(&asks_for(tool))?;
    rest.strip_prefix(FOR_THIS_CALL).or_else(|| {
        let held = rest.strip_prefix(".\nThe rule ")?;
        held.rsplit_once(THE_CALL).map(|(_, call)| call)
    })
}

/// What a session asks to do with a tool, or asks the person with it, where a report of the request gave it
/// as a body and `blobs` holds that body.
fn call_of(question: &Question, blobs: &dyn Blobs) -> Option<String> {
    let Question::Permission {
        asked: Some(body), ..
    } = question
    else {
        return None;
    };
    let call = String::from_utf8(blobs.get(body).ok()?).ok()?;
    (!call.trim().is_empty()).then_some(call)
}

/// The words of a question before the sanitizer saw them, so the type has no `Debug`: a line of the
/// daemon's log would hold them as they came.
pub struct Asks {
    /// The words.
    pub text: String,
    /// Whether they show all that a yes would grant.
    pub shown: bool,
}

/// The words of a question. That of a permission shows `call`, what the session asks to do, on the
/// lines after the first and as it was asked, since the person grants the call and not its tool.
/// Where a rule holds the call, `hold`, the question says which one and why before the call.
/// Where Hive does not hold the call, and where it is too long to be shown to its end, the question
/// says so in full words. That of an agent which asks the person shows its call in the same way: the
/// questions, each with its choices.
pub fn asked(question: &Question, call: Option<&str>, hold: Option<&Hold>) -> Asks {
    let tool = match question {
        Question::Permission { tool, .. } => tool,
        Question::Done => {
            return Asks {
                text: "A session is done and waits for you.".to_owned(),
                shown: true,
            };
        }
    };
    let asks = asks_for(tool);
    let (what, elsewhere) = if asks_the_person(tool) {
        (
            "what it asks",
            "so it takes no answer here: answer it in the terminal of the session, where it has one, or refuse it and write the answer as the next prompt of the session",
        )
    } else {
        (
            "what it would do with the tool",
            "so it can be refused here and not allowed: read it, and allow it, in the session itself",
        )
    };
    let held = hold.map_or_else(String::new, |Hold { rule, reason }| {
        let rule = rule.as_str();
        format!("\nThe rule {rule} leaves the call to you, for this reason: {reason}")
    });
    let Some(call) = call else {
        return Asks {
            text: format!("{asks}. Hive does not hold {what}, {elsewhere}.{held}"),
            shown: false,
        };
    };
    let whole = match hold {
        Some(_) => format!("{asks}.{held}{THE_CALL}{call}"),
        None => format!("{asks}{FOR_THIS_CALL}{call}"),
    };
    if whole.len() <= WHOLE_MOST {
        return Asks {
            text: whole,
            shown: true,
        };
    }
    // The body passed the sanitizer whole before it was stored, so a cut of it splits nothing that
    // the sanitizer would have found.
    let start = &call[..call.floor_char_boundary(START_MOST)];
    let begins = if hold.is_some() {
        "\nThe call begins"
    } else {
        " It begins"
    };
    Asks {
        text: format!(
            "{asks}, for a call of {} bytes. That is more than Hive shows of one text, {elsewhere}.{held}{begins}:\n{start}",
            call.len()
        ),
        shown: false,
    }
}

/// The reports of what the requests for a permission among `events` would do, from the words that the
/// adapter handed over beside them: `permission.reported` on each request, from its source and at
/// its time, with the words as a body in `blobs`. Words that the sanitizer did not pass as they are
/// are dropped, with no body and no report, and so are words of no request of `events`.
pub fn reports(
    events: &[Event],
    asked: Vec<Asked>,
    blobs: &mut dyn Blobs,
    sanitizer: &dyn Sanitizer,
) -> Result<Vec<Event>, Unwritten> {
    let mut reports = Vec::new();
    for Asked { request, words, .. } in asked {
        let Some(of) = events.iter().find(|event| {
            event.id == request && matches!(event.data, Data::PermissionRequested(_))
        }) else {
            continue;
        };
        let asked = Words::of(sanitizer, &words);
        if !asked.shows(&words) {
            continue;
        }
        let Words::Passed(passed) = asked else {
            continue;
        };
        let mut fields = of.clone().into_fields();
        fields.id = EventId::reported(&ReportKey {
            about: request,
            kind: KindName::of::<Reported>(),
            source: of.source.clone(),
        });
        fields.data = Data::PermissionReported(Reported {
            about: request,
            on: ReportOn::Requested {
                asked: Some(blobs.put(passed).map_err(Unwritten::Body)?),
            },
        });
        reports.push(Event::new(fields).map_err(Unwritten::Event)?);
    }
    Ok(reports)
}

/// The events `needs_you.raised` of what the inbox raises now: an item for each request for a
/// permission that waits and has none, in the order of the requests, but for one that a rule
/// refused by `settled`, and one for each secret that reached a model in a session and has none
/// ([`secrets`]). The question of a request that a rule holds says why, as `holds` has it. Each
/// body is put in `blobs` where the sanitizer passed it.
pub fn raises(
    inbox: &Inbox,
    settled: &refused::Settled,
    holds: &Holds,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let mut events: Vec<Event> = permissions(inbox)
        .into_iter()
        .filter(|raise| match raise.kind {
            NeedsYouKind::Permission { request } => !settled.is_refused(request),
            _ => true,
        })
        .map(|raise| {
            let hold = holds.of(&raise);
            let raise = match &raise.question {
                Question::Permission { tool, .. } if asks_the_person(tool) => raise.as_question(),
                _ => raise,
            };
            raised(raise, hold, blobs, around)
        })
        .collect::<Result<_, _>>()?;
    for (id, exposure) in secrets(inbox) {
        events.push(rotates(id, exposure, blobs, around)?);
    }
    Ok(events)
}

/// The words of the item about a secret: which one it is and how it got where it was found, never the
/// value.
fn exposed(
    Exposure {
        secret, reached, ..
    }: &Exposure,
) -> String {
    let what = match secret {
        SecretRef::Handle { handle } => format!("The value of {}", handle.as_str()),
        SecretRef::Pattern { pattern, .. } => format!("What looks like {}", pattern.as_str()),
    };
    let went = match reached {
        Reached::Prompt => "went to the model in a prompt".to_owned(),
        Reached::Result(tool) => format!("was read by the model in a result of the tool {tool}"),
        Reached::Input => "stands in the input of a call, which the model wrote".to_owned(),
        Reached::Stored => "stands in what Hive stored of a session".to_owned(),
    };
    format!("{what} {went}. Rotate it: whoever has read it can use it.")
}

/// The event that raises the item `id` about a secret, at the time of the clock.
fn rotates(
    id: NeedsYouId,
    exposure: Exposure,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Event, Unwritten> {
    let mut body = |text: &str| Words::of(around.sanitizer, text).body(blobs, around.entropy);
    let question = body(&exposed(&exposure))?;
    let mut options = Vec::with_capacity(SECRET_OPTIONS.len());
    for (text, then) in SECRET_OPTIONS {
        options.push(NeedsYouOption {
            text: body(text)?,
            then: body(then)?,
        });
    }
    let Exposure {
        secret,
        run,
        agent,
        session,
        turn,
        ..
    } = exposure;
    let item = RaisedItem::new(RaisedItemFields {
        id,
        kind: NeedsYouKind::Secret { secret },
        question,
        options,
        recommended: None,
        deadline: None,
    })
    .map_err(Unwritten::Item)?;
    event(
        around,
        around.clock.now(),
        (run, agent, Some(session), turn),
        None,
        Data::NeedsYouRaised(item),
    )
}

/// The event that raises one item, at the time of the clock.
fn raised(
    raise: Raise,
    hold: Option<&Hold>,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Event, Unwritten> {
    let entropy = around.entropy;
    let id = match raise.id {
        Id::Derived(id) => id,
        Id::Made => made(around)?.id(NeedsYouId::new),
    };
    let call = call_of(&raise.question, blobs);
    let asks = asked(&raise.question, call.as_deref(), hold);
    let question = Words::of(around.sanitizer, &asks.text);
    // Nobody grants a call that the item does not show (the module doc, A call that is not shown), and
    // nobody answers a question that they could not read.
    let grants =
        matches!(raise.question, Question::Done) || (asks.shown && question.shows(&asks.text));
    let question = question.body(blobs, entropy)?;
    let mut options = Vec::with_capacity(raise.options.len());
    let ([(allow, _), _], [(answer, _), _]) = (PERMISSION_OPTIONS, QUESTION_OPTIONS);
    let lets_run = |text: &str| [allow, answer].contains(&text);
    for (text, then) in (raise.options.iter()).filter(|(text, _)| grants || !lets_run(text)) {
        options.push(NeedsYouOption {
            text: Words::of(around.sanitizer, text).body(blobs, entropy)?,
            then: Words::of(around.sanitizer, then).body(blobs, entropy)?,
        });
    }
    let item = RaisedItem::new(RaisedItemFields {
        id,
        kind: raise.kind,
        question,
        options,
        recommended: raise.recommended,
        deadline: raise.deadline,
    })
    .map_err(Unwritten::Item)?;
    event(
        around,
        around.clock.now(),
        (raise.run, raise.agent, raise.session, raise.turn),
        None,
        Data::NeedsYouRaised(item),
    )
}

/// The event that raises the item of a budget that `reached`, an event `budget.reached`, says was
/// reached, with `words` as its question. It has no options, since the person changes the cap by a
/// command or in a file, and that of a day goes with its day.
pub fn of_budget(
    reached: &Event,
    words: &str,
    blobs: &mut dyn Blobs,
    around: &Around<'_>,
) -> Result<Option<Event>, Unwritten> {
    let Data::BudgetReached(budget) = &reached.data else {
        return Ok(None);
    };
    let item = RaisedItem::new(RaisedItemFields {
        id: made(around)?.id(NeedsYouId::new),
        kind: NeedsYouKind::Budget {
            reached: reached.id,
        },
        question: Words::of(around.sanitizer, words).body(blobs, around.entropy)?,
        options: Vec::new(),
        recommended: None,
        deadline: budget.day.as_ref().map(|day| day.until),
    })
    .map_err(Unwritten::Item)?;
    let raised = Data::NeedsYouRaised(item);
    let place = (reached.run, None, None, None);
    event(around, around.clock.now(), place, None, raised).map(Some)
}

/// The refusal of requests for a permission by the shim of their hook, which no daemon answered in
/// time.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Refusal {
    /// The requests.
    requests: Vec<EventId>,
    /// When the shim refused them, and its decision in the log.
    decision: (Timestamp, EventId),
}

impl Refusal {
    /// The refusal by `decision` of the requests that `events`, those of one hook, hold.
    pub fn of(events: &[Event], decision: (Timestamp, EventId)) -> Self {
        let requests = events
            .iter()
            .filter(|event| matches!(event.data, Data::PermissionRequested(_)))
            .map(|event| event.id)
            .collect();
        Self { requests, decision }
    }
}

/// The events that withdraw each item that waits about a request of `refusal`: a daemon that took
/// the hook too late raised it, and the harness has the refusal of the shim and asks nobody.
pub fn withdraws(
    inbox: &Inbox,
    refusal: &Refusal,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let (at, cause) = refusal.decision;
    let items = (refusal.requests.iter()).flat_map(|request| inbox.items_about(*request));
    items
        .filter_map(|item| inbox.entry(item))
        .filter(|entry| entry.state().waits())
        .map(|entry| {
            let item = entry.raised.id;
            let place = (entry.run, entry.agent, entry.session, entry.turn);
            let withdrawn = Data::NeedsYouWithdrawn(Withdrawn { item, cause });
            event(around, at, place, None, withdrawn)
        })
        .collect()
}

/// The events of what falls due at `now` by the clock of the daemon: the expiry of an item at its
/// deadline, and the withdrawal of an item at the time of the event that took its cause away, in
/// the order of the numbers of the items. A withdrawal is no wait: the event is in the log, so it
/// counts at once, also where the hook of the job of `around` states a time ahead of the clock of
/// the daemon, and also where that time is past a deadline that has not passed.
pub fn falls_due(
    inbox: &Inbox,
    now: Timestamp,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let mut events = Vec::new();
    for thing in due(inbox, now.max(around.clock.now())) {
        let item = match thing {
            Due::Expire { item } | Due::Withdraw { item, .. } => item,
        };
        let Some(entry) = inbox.entry(item) else {
            continue;
        };
        let ahead = entry.raised.deadline.is_some_and(|deadline| deadline > now);
        let thing = match (thing, cause(inbox, &entry)) {
            (Due::Expire { item }, Some((_, cause))) if ahead => Due::Withdraw { item, cause },
            (Due::Expire { .. }, None) if ahead => continue,
            (thing, _) => thing,
        };
        let place = (entry.run, entry.agent, entry.session, entry.turn);
        let (at, data) = match thing {
            Due::Expire { item } => (
                entry.raised.deadline.unwrap_or(now),
                Data::NeedsYouExpired(Expired { item }),
            ),
            Due::Withdraw { item, cause: by } => (
                cause(inbox, &entry).map_or(now, |(at, _)| at),
                Data::NeedsYouWithdrawn(Withdrawn { item, cause: by }),
            ),
        };
        events.push(event(around, at, place, None, data)?);
    }
    Ok(events)
}

/// The events of what the standing rules take at `now` by the clock of the daemon: each the answer
/// of its rule to the item, at `now`, in the run, the agent, the session and the turn of its raise, with
/// the recommended option and no words, in the order of the numbers of the items. What falls due at `now`
/// ([`falls_due`]) is written before, as an item whose deadline passed expires and is not taken.
///
/// The rules are those that stand as the job runs. None takes anything where `inbox`, the writer's own copy,
/// holds another confirmation than the one by which they answer, or a further lapse of it: the projections of
/// the hub may be behind the log for a moment, and it holds the files against a new confirmation beside its
/// lock, so the person may have confirmed other rules since. The next tick asks again.
///
/// They go by what the tick `looked` at.
pub fn rule_takes(
    inbox: &Inbox,
    (standing, tree): (&Standing, &Tree),
    (now, looked): (Timestamp, Looked),
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let mut events = Vec::new();
    let confirmed = inbox.confirmed(around.node);
    for take in standing.takes(inbox, tree, confirmed.as_ref(), (now, looked)) {
        let Some(entry) = inbox.entry(take.item) else {
            continue;
        };
        events.push(event(
            around,
            now,
            (entry.run, entry.agent, entry.session, entry.turn),
            Some(Actor::Rule {
                rule: take.rule,
                project: take.project,
            }),
            Data::NeedsYouAnswered(Answered::new(take.item, Some(take.choice), None)),
        )?);
    }
    Ok(events)
}

/// One draw of the clock and the entropy of the job.
fn made(around: &Around<'_>) -> Result<hive_core::clock::Draw, Unwritten> {
    draw(around.clock, around.entropy).map_err(Unwritten::NoEntropy)
}

/// An event of Hive at a time and a place of the tree, with a made id, by `actor` where one acts.
pub(super) fn event(
    around: &Around<'_>,
    at: Timestamp,
    (run, agent, session, turn): (
        Option<hive_core::id::RunId>,
        Option<hive_core::id::AgentId>,
        Option<hive_core::id::SessionId>,
        Option<hive_core::id::TurnId>,
    ),
    actor: Option<Actor>,
    data: Data,
) -> Result<Event, Unwritten> {
    Event::new(EventFields {
        id: made(around)?.id(EventId::new),
        at,
        node: around.node,
        source: Source::Hive,
        run,
        agent,
        session,
        turn,
        actor,
        data,
    })
    .map_err(Unwritten::Event)
}

pub mod send;
pub mod sender;
pub mod serve;
pub mod unbriefed;
pub mod uninterrupted;
pub mod unresumed;
pub mod unrotated;
pub mod unstopped;

#[cfg(test)]
pub(crate) mod tests;
