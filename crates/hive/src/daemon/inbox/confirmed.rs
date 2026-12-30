//! The standing rules that are in force: what the definition files declare, held against what the
//! person confirmed last (`hive_orch::inbox::confirm`), and the two forms in which both are said, the
//! registry's and the API's.
//!
//! The registry gives what the files declare with each snapshot ([`Declares`]). The log gives the
//! last confirmation with the rules that lapsed since, and names the body that spells the confirmed
//! rules. The hub holds all three in one [`Confirming`] and compares them again whenever one of
//! them changed.
//!
//! - **The comparison runs beside the lock of the hub** ([`Comparisons`]), since project files of a session
//!   can make it long, and every hook waits for that lock. The hub takes what came in one step, and from
//!   then on no rule answers before that is compared and swapped in. So a rule is out of force in the step
//!   in which the hub takes the files that no longer declare it, before anything is written.
//! - **The body of a confirmation is read by the writer** of the store, which alone reads bodies
//!   ([`Asks::Body`]). Until it is read no rule answers. One that the store does not hold any more,
//!   and one that spells something that this build does not know whole, confirms nothing. What the files
//!   say now is known without a read where its reference is the confirmed one.
//! - **A lapse is written once and holds before it is** ([`Asks::Lapse`]). The hub keeps each in
//!   memory until the log holds it, so a store that does not take it keeps the rule out for as long
//!   as the daemon runs, and the next tick writes it.
//! - **A rule answers only where its place is the confirmed one**
//!   (`hive_orch::inbox::confirm::in_force`), and nothing gives a rule without it: the daemon looks at
//!   the folder in which the item was asked, on the disk and at the moment of the take ([`Folders::place`]).
//!   An item whose folder it does not know stays the person's, as each does that waited over a restart.
//! - **All that a comparison holds is of one snapshot** ([`Declares`]): the tree, the folders, the claims
//!   and what does not read.
//! - **A confirmed folder that does not load stops the rules** in its project and in those under it
//!   ([`Confirming::to_load`]). The registry reads a checkout once a session starts in it, so after a
//!   start the daemon has it read the confirmed ones first, and asks again at each scan for one that
//!   is still missing. The person is told which folder it is, and which file claims a project that is
//!   not its, once in the log and in the list of the rules.
//! - **What the next confirmation takes from a project is asked of the disk as the person looks**
//!   ([`Confirming::falling`]): which rules answer in a folder then goes by what stands there now. The hub
//!   gives what the question needs, and the answer is made beside its lock. As the person confirms, it is asked once more, before
//!   the job of the confirmation (`placing/laid.rs`), which takes it where both say the same.
//! - **What happened while the daemon was off** is judged as the hub is made, before it serves
//!   anything: the words of the rules at once, and a confirmed project once its folders are read. A
//!   rule that was taken out and written back in that time, a project that was, and a rule that asks
//!   which nobody confirmed and which was taken out then are not noticed.
//! - **It does all this whatever the setting steer says**, so that a rule that was taken out while
//!   the setting was off waits as well. Without a confirmation it writes nothing.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hive_api::contract::inbox::{
    DeclaredProject, DeclaredRule as Shown, DeclaredRules, FallingFolder, GoneProject,
    PlacedProject, RULES_MOST, RuleConsequence, RuleDoes, RuleFolder, RuleLapse, RuleOther,
    RuleProject, RuleReach, RuleRepository, RulesConfirmation, RulesRefused, SpelledRule,
    SpelledRules,
};
use hive_core::body::BodyRef;
use hive_core::event::needs::RulesLapsed;
use hive_core::event::{Data, Event, EventId};
use hive_core::id::ProjectId;
use hive_core::name::RuleName;
use hive_core::needs::LapseCause;
use hive_orch::inbox::confirm::falls::{Falls, falls};
use hive_orch::inbox::confirm::given::Confirmation;
use hive_orch::inbox::confirm::list::{
    self, Found, List, ListedFolder, Listing, Other, Project, Repository, resolved,
};
use hive_orch::inbox::confirm::place::{Given, Said, Stop, moved, stops};
use hive_orch::inbox::confirm::{Asks as Asking, Comparison, Declared, compare};
use hive_orch::inbox::record::Inbox;
use hive_orch::inbox::rules::{Consequence, Form, Pattern, ProjectAt, Reach, Spelled};
use hive_registry::kinds::inbox::{self, Claim, LiesIn, NotRead};
use hive_registry::kinds::project;
use hive_registry::problem::hidden;
use hive_registry::registry::Snapshot;
use hive_store::contract::{BlobError, Blobs, Sanitizer, StoreError};
use hive_store::ingest::places::Resolve;

use super::place::{self, Folders};
use super::{Around, InForce, Unwritten, Words, event};
use crate::daemon::disk::FilesOnDisk;

/// What the definition files declare of the standing rules and of the projects in which they hold, as
/// one snapshot of the registry gives it, with what stood at the folders that they name. The one of a
/// hub that no registry gave any holds no rule and reads as none.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Declares {
    /// The list that the person would confirm, with the line of each rule.
    listing: Listing,
    /// Every project file that loads, with what it claims.
    claims: Vec<Claim>,
    /// What stood at each folder that a file names, by the path that names it.
    found: BTreeMap<PathBuf, Found>,
    /// Where a folder belongs.
    folders: Arc<Folders>,
    /// The folders that load, each as the system resolves it: it stands, a file that reads names it, and
    /// its own project file, where it has one, is one of these. Also where the tree leaves its project
    /// out, as one whose parent is gone or that names another one: nothing keeps that from being read.
    loaded: BTreeSet<PathBuf>,
    /// Whether the installation's own file reads.
    reads: bool,
    /// The files that may declare a rule or a project and that do not load.
    unread: Vec<NotRead>,
    /// The projects of the tree, each at its place.
    projects: Vec<ProjectAt>,
}

impl Declares {
    /// What `snapshot` declares, with its folders looked at on `places`. `unfiled` is the project of
    /// what belongs to none, which is no project of a file.
    pub fn of(snapshot: &Snapshot, unfiled: ProjectId, places: &dyn Resolve) -> Self {
        let places = &place::Once::new(places);
        let mut projects = inbox::projects(snapshot);
        projects.retain(|at| at.project != unfiled);
        let mut declared = project::declarations(snapshot);
        declared.retain(|one| one.project != unfiled);
        let (rules, claims) = (inbox::spelled(snapshot, &projects), inbox::claims(snapshot));
        let unread = inbox::unread(snapshot);

        let of_a_claim = |claim: &Claim| {
            let named = claim.folders.iter().filter(|(node, _)| node.is_none());
            let named = named.filter_map(|(_, folder)| list::spelled(Path::new(folder.as_str())));
            named.chain(claim.checkout.clone()).collect::<Vec<_>>()
        };
        // Whose a file is that does not read goes by the folder in which it lies. No claim names that one where
        // the daemon started after the file broke.
        let of_an_unread_file = |one: &NotRead| match &one.lies_in {
            LiesIn::Checkout(checkout) => Some(checkout.clone()),
            LiesIn::Home | LiesIn::Kept(_) => None,
        };
        let named: BTreeSet<PathBuf> = (claims.iter().flat_map(of_a_claim))
            .chain(rules.iter().filter_map(|at| at.checkout.clone()))
            .chain(unread.iter().filter_map(of_an_unread_file))
            .collect();
        // A claim holds no folder on another machine, for which the disk is not asked. The path of a checkout is
        // the daemon's, and every other one is asked for as the system spells it.
        let as_asked = |folder: &str| {
            let of = [
                Some(PathBuf::from(folder)),
                list::spelled(Path::new(folder)),
            ];
            of.into_iter().flatten().find(|path| named.contains(path))
        };
        let here = declared.iter().filter(|one| one.node.is_none());
        let here = here.filter_map(|one| Some((as_asked(one.folder.as_str())?, one.project)));
        let here: Vec<(PathBuf, ProjectId)> = here.collect();
        let asked: RefCell<BTreeMap<PathBuf, Option<Found>>> = RefCell::default();
        let once = |path: &Path| {
            if let Some(known) = asked.borrow().get(path) {
                return known.clone();
            }
            let found = place::found((&FilesOnDisk, places), path);
            asked.borrow_mut().insert(path.to_owned(), found.clone());
            found
        };
        for path in &named {
            // Of a folder that does not stand, the nearest one above it that does: a link may lead there.
            // What is asked of this snapshot later finds each step on the way there again.
            if once(path).is_none() {
                resolved(path, &once);
            }
        }
        let stands = |(path, found): (PathBuf, Option<Found>)| Some((path, found?));
        let mut found: BTreeMap<PathBuf, Found> =
            asked.into_inner().into_iter().filter_map(stands).collect();
        // A confirmed folder is asked for by the path to which it resolves.
        let by_what_it_is = |one: &Found| (PathBuf::from(&one.real), one.clone());
        let resolved: Vec<_> = found.values().map(by_what_it_is).collect();
        found.extend(resolved);
        let look = |path: &Path| found.get(path).cloned();
        let real = |path: &Path| found.get(path).map(|found| PathBuf::from(&found.real));

        // A file that does not load any more leaves in the snapshot what it said last.
        let lost_at: BTreeSet<&str> = unread.iter().map(|one| one.file.as_str()).collect();
        let reads_now = |claim: &&Claim| !lies_in_one_of(&claim.file, &lost_at);
        let own: BTreeSet<PathBuf> = (claims.iter().filter(reads_now))
            .filter_map(|claim| real(claim.checkout.as_deref()?))
            .collect();
        let folders_of = |reads: bool| -> BTreeSet<PathBuf> {
            let claims = claims.iter().filter(|claim| reads_now(claim) == reads);
            let named = claims.flat_map(of_a_claim);
            named.filter_map(|path| real(&path)).collect()
        };
        let (read, lost) = (folders_of(true), folders_of(false));
        let mut filed: BTreeMap<PathBuf, ProjectId> = BTreeMap::new();
        for (folder, project) in here {
            if let Some(real) = real(&folder) {
                filed.entry(real).or_insert(project);
            }
        }
        // What a file that does not read said last puts no folder to a project.
        filed.retain(|folder, _| !lost.contains(folder));
        let loads = |folder: &&PathBuf| {
            !lost.contains(*folder)
                && (own.contains(*folder) || !place::declares_itself(places, folder))
        };
        Self {
            listing: Listing::new(&rules, &projects, &claims, &look),
            loaded: read.iter().filter(loads).cloned().collect(),
            folders: Arc::new(Folders {
                filed,
                own,
                named: read.union(&lost).cloned().collect(),
            }),
            claims,
            found,
            reads: inbox::reads(snapshot),
            unread,
            projects,
        }
    }

    /// What stops the rules in the projects of `confirmed`.
    fn stops(&self, confirmed: &List) -> BTreeMap<ProjectId, Stop> {
        let loads = |path: &Path| self.loaded.contains(path);
        let found = |path: &Path| self.found.get(path).cloned();
        let said = Said {
            claims: &self.claims,
            not_read: &self.unread,
        };
        stops(confirmed, said, &loads, &found)
    }

    /// What stood at the folders that the files give, for the questions of the sessions until the next look.
    fn given(&self, confirmed: &List) -> Given {
        Given::new(confirmed, &self.claims, &|path| {
            self.found.get(path).cloned()
        })
    }

    /// The projects of `confirmed` that left the place that was confirmed for them.
    fn moved(&self, confirmed: &List) -> BTreeSet<ProjectId> {
        moved(confirmed, &self.claims, &|path| {
            self.found.get(path).cloned()
        })
    }

    /// Holds these rules against the confirmed list `confirmed`, of which `lapsed` lapsed. `stopped` is what
    /// stops the rules in its projects, and `asked` what the rules that ask did since then.
    fn against(
        &self,
        confirmed: &List,
        lapsed: &BTreeMap<RuleName, LapseCause>,
        stopped: &BTreeMap<ProjectId, Stop>,
        asked: &[Asking],
    ) -> Comparison {
        compare(
            confirmed,
            lapsed,
            Declared {
                list: &self.listing.list,
                projects: &self.projects,
                given: &self.given(confirmed),
                reads: self.reads,
                stopped,
                moved: &self.moved(confirmed),
                asked,
            },
        )
    }

    /// What the inbox file `own` of a home declares beside the kept projects `projects`, each with its
    /// path, its id and its own inbox file, where it has one.
    #[cfg(test)]
    pub(crate) fn of_files(
        own: Option<&str>,
        projects: &[(&str, ProjectId, Option<&str>)],
    ) -> Self {
        use hive_registry::file::{Memory, Root};
        let home = std::path::Path::new("home");
        let memory = Memory::new();
        if let Some(own) = own {
            memory.write(&home.join("inbox.toml"), own.as_bytes());
        }
        for (path, id, file) in projects {
            let folder = home.join("projects").join(path);
            let text = format!("id = \"{id}\"\n");
            memory.write(&folder.join("project.toml"), text.as_bytes());
            if let Some(file) = file {
                memory.write(&folder.join("inbox.toml"), file.as_bytes());
            }
        }
        let snapshot = hive_registry::registry::load(
            &hive_registry::kinds::every(),
            &[Root::Home(home.to_owned())],
            &memory,
        );
        let unfiled = ProjectId::new(
            hive_core::time::Timestamp::MIN,
            [0; hive_core::id::RANDOM_BYTES],
        );
        Self::of(&snapshot, unfiled, &hive_store::ingest::places::Disk)
    }

    /// The list that the person would confirm.
    #[cfg(test)]
    pub(crate) fn list(&self) -> &List {
        &self.listing.list
    }

    /// The projects of the tree, each at its place.
    #[cfg(test)]
    pub(crate) fn projects(&self) -> &[ProjectAt] {
        &self.projects
    }
}

/// Whether the file `file` is one of `those`, or lies in a folder of them, each as the registry shows it.
fn lies_in_one_of(file: &str, those: &BTreeSet<&str>) -> bool {
    let mut above = file.match_indices(['/', '\\']);
    those.contains(file) || above.any(|(end, _)| those.contains(&file[..end]))
}

/// What the hub asks the writer of the store for ([`Confirming::asks`]).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Asks {
    /// The body of the last confirmation.
    Body(BodyRef),
    /// The rules that lapsed and that the log does not name yet, by their causes.
    Lapse {
        /// The confirmation that they lapsed from.
        confirmation: EventId,
        /// The rules.
        rules: BTreeMap<LapseCause, Vec<RuleName>>,
    },
}

/// What came for the standing rules and is not compared yet.
#[derive(Clone, Default)]
struct Came {
    /// What the files declare now. The scans wait for the comparison of what they gave, so no two of
    /// these come before one.
    declares: Option<Arc<Declares>>,
    /// The body of a confirmation with its text, or with nothing where the store holds none.
    body: Option<(BodyRef, Option<Arc<str>>)>,
}

/// The standing rules as the hub holds them: the comparison that was made last, and what came since. The
/// next comparison is made with no lock of the hub held (the module doc):
///
/// 1. [`Comparisons::due`] gives it, where one is due, for the price of a few references.
/// 2. [`Comparing::run`] makes it, which takes as long as the files are long.
/// 3. [`Comparisons::made`] swaps it in, and gives back what it replaced, to be dropped beside the lock too.
pub struct Comparisons {
    now: Arc<Confirming>,
    /// The confirmation as the log has it now.
    given: Option<Confirmation>,
    came: Came,
    turn: Arc<tokio::sync::Mutex<()>>,
}

/// A comparison that is due ([`Comparisons::due`]).
pub struct Comparing {
    of: Arc<Confirming>,
    given: Option<Confirmation>,
    came: Came,
}

/// A comparison that was made ([`Comparing::run`]).
pub struct Compared {
    due: Comparing,
    made: Arc<Confirming>,
}

impl Comparisons {
    /// The rules of `confirming`, for which nothing came yet.
    pub fn new(confirming: Confirming) -> Self {
        Self {
            given: confirming.given.clone(),
            now: Arc::new(confirming),
            came: Came::default(),
            turn: Arc::default(),
        }
    }

    /// The comparison that was made last.
    pub fn now(&self) -> &Confirming {
        &self.now
    }

    /// Takes what the files declare from now on.
    pub fn declare(&mut self, declares: Arc<Declares>) {
        self.came.declares = Some(declares);
    }

    /// Takes what the log holds of the confirmation. It gives whether that is something else than before.
    pub fn take(&mut self, given: Option<Confirmation>) -> bool {
        let is_another = given != self.given;
        self.given = given;
        is_another
    }

    /// Takes the body `body` of a confirmation: its text, or `None` where the store holds none.
    pub fn read(&mut self, body: BodyRef, text: Option<String>) {
        self.came.body = Some((body, text.map(Arc::from)));
    }

    /// Whether something came that is not compared yet.
    pub fn is_due(&self) -> bool {
        self.came.declares.is_some() || self.came.body.is_some() || self.given != self.now.given
    }

    /// The comparison with what came, where one is due.
    pub fn due(&self) -> Option<Comparing> {
        self.is_due().then(|| Comparing {
            of: Arc::clone(&self.now),
            given: self.given.clone(),
            came: self.came.clone(),
        })
    }

    /// Swaps `compared` in, unless another one was since: then it says nothing of what stands, and what came
    /// is still due. It gives whether it did, and what is to be dropped.
    pub fn made(&mut self, compared: Compared) -> (bool, impl Send + use<>) {
        let Compared { due, made } = compared;
        let stands = Arc::ptr_eq(&self.now, &due.of);
        let mut replaced = None;
        if stands {
            replaced = Some(std::mem::replace(&mut self.now, made));
            let files = |came: &Came| came.declares.as_ref().map(Arc::as_ptr);
            if files(&self.came) == files(&due.came) {
                self.came.declares = None;
            }
            if self.came.body == due.came.body {
                self.came.body = None;
            }
        }
        (stands, (due, replaced))
    }

    /// The turn of whoever compares: they hold it over all three steps, so that what is due is compared once.
    /// It is waited for before the lock of the hub and never under it, and whoever waits holds no thread.
    pub fn turn(&self) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(&self.turn)
    }

    /// Whether a comparison is due and nobody makes one. Whoever does compares what comes meanwhile as well.
    pub fn is_left(&self) -> bool {
        self.is_due() && self.turn.try_lock().is_ok()
    }
}

impl Comparing {
    /// Makes the comparison. A confirmation is of what was compared before it, so it comes before the files.
    pub fn run(self) -> Compared {
        let mut made = Confirming::clone(&self.of);
        made.take(self.given.clone());
        if let Some(declares) = &self.came.declares {
            made.declare(Arc::clone(declares));
        }
        if let Some((body, text)) = &self.came.body {
            made.read(body.clone(), text.as_deref());
        }
        Compared {
            due: self,
            made: Arc::new(made),
        }
    }
}

/// The declared rules and the confirmed ones, for the question which folders the next confirmation takes from
/// a project ([`Confirming::falling`]).
#[derive(Clone)]
pub struct Falling {
    confirmed: Arc<List>,
    declares: Arc<Declares>,
}

impl Falling {
    /// The folders, as the disk `places` says now where a session asks that works in each, or would in one that
    /// is gone if somebody made it again. It asks the disk for each folder that no file gives its project any
    /// more, and for nothing where there is none.
    pub fn told(&self, places: &dyn Resolve) -> Vec<FallingFolder> {
        let list = &self.declares.listing.list;
        let once = || {
            let stopped = self.declares.stops(list);
            let comparison = self.declares.against(list, &BTreeMap::new(), &stopped, &[]);
            comparison.in_force
        };
        let placed = |at: ProjectAt| PlacedProject {
            project: at.project,
            path: at.path,
        };
        let told = |one: Falls| FallingFolder {
            folder: one.folder,
            from: placed(one.from),
            to: one.to.map(placed),
        };
        let at =
            |folder: &Path| (self.declares.folders).place_once_made((&FilesOnDisk, places), folder);
        let found = |folder: &Path| place::found((&FilesOnDisk, places), folder);
        let falls = falls(&self.confirmed, list, &once, &at, &found);
        falls.into_iter().map(told).collect()
    }
}

/// The standing rules that the files declare, held against the confirmed ones (the module doc).
#[derive(Clone)]
pub struct Confirming {
    declares: Arc<Declares>,
    /// Every rule that asks which the installation's own file declared since the confirmation, or
    /// since the start, with the projects in which it did.
    asked: Vec<Asking>,
    /// The last confirmation, as the log has it.
    given: Option<Confirmation>,
    /// The confirmation that `asked` and `noticed` are of. It outlasts `given`: projections that
    /// start again from the beginning of the log hold no confirmation for a moment.
    since: Option<EventId>,
    /// The body of a confirmation with the list that it spells, or with nothing where it confirms
    /// nothing.
    read: Option<(BodyRef, Option<Arc<List>>)>,
    /// The rules that lapsed from the last confirmation and that the log does not name yet.
    noticed: BTreeMap<RuleName, LapseCause>,
    /// What stops the rules in the confirmed projects.
    stopped: Arc<BTreeMap<ProjectId, Stop>>,
    sanitizer: Arc<dyn Sanitizer>,
    /// The canonical form of the declared list by its reference, with whether the sanitizer passes
    /// it as it is.
    canonical: (BodyRef, String, bool),
    shown: DeclaredRules,
    in_force: Arc<InForce>,
    waits: Option<String>,
    stops: BTreeMap<ProjectId, String>,
}

impl Confirming {
    /// What `declares` declares while no confirmation is known.
    pub fn new(declares: Arc<Declares>, sanitizer: Arc<dyn Sanitizer>) -> Self {
        let none = SpelledRules::new(Vec::new(), Vec::new());
        let mut confirming = Self {
            declares: Arc::default(),
            asked: Vec::new(),
            given: None,
            since: None,
            read: None,
            noticed: BTreeMap::new(),
            stopped: Arc::default(),
            canonical: (none.reference(), none.text(), false),
            sanitizer,
            shown: DeclaredRules {
                declared: None,
                version: SpelledRules::VERSION,
                confirmed: None,
                refused: None,
                projects: Vec::new(),
                rules: Vec::new(),
                gone_projects: Vec::new(),
                gone: Vec::new(),
                falls: Vec::new(),
            },
            in_force: Arc::default(),
            waits: None,
            stops: BTreeMap::new(),
        };
        confirming.canonical.2 = confirming.passes(&confirming.canonical.1);
        confirming.declare(declares);
        confirming
    }

    /// Takes what the files declare from now on.
    pub fn declare(&mut self, declares: Arc<Declares>) {
        self.declares = declares;
        self.keep_asked();
        self.compare();
    }

    /// Takes what the log holds of the confirmation. It gives whether that is something else than
    /// before.
    pub fn take(&mut self, given: Option<Confirmation>) -> bool {
        if given == self.given {
            return false;
        }
        self.given = given;
        let event = self.given.as_ref().map(|given| given.event);
        if event.is_some() && event != self.since {
            self.since = event;
            self.noticed.clear();
            self.asked.clear();
            self.keep_asked();
        }
        // What the person confirmed is as a rule what stands here, so nothing has to be read.
        let (body, text, _) = &self.canonical;
        if (self.given.as_ref()).is_some_and(|given| given.rules == *body) {
            self.read = Some((body.clone(), spelled_in(text)));
        }
        self.compare();
        true
    }

    /// Takes the body `body` of a confirmation: its text, or `None` where the store holds none.
    pub fn read(&mut self, body: BodyRef, text: Option<&str>) {
        self.read = Some((body, text.and_then(spelled_in)));
        self.compare();
    }

    /// What the writer of the store is to do for the rules, or `None` where they are settled.
    pub fn asks(&self) -> Option<Asks> {
        let given = self.given.as_ref()?;
        if self.confirmed().is_none() {
            return Some(Asks::Body(given.rules.clone()));
        }
        let mut rules: BTreeMap<LapseCause, Vec<RuleName>> = BTreeMap::new();
        for (rule, because) in &self.noticed {
            let of = rules.entry(because.clone()).or_default();
            of.push(rule.clone());
        }
        (!rules.is_empty()).then_some(Asks::Lapse {
            confirmation: given.event,
            rules,
        })
    }

    /// The rules in force.
    pub fn in_force(&self) -> &Arc<InForce> {
        &self.in_force
    }

    /// The declared rules against the confirmed ones, as the API gives them.
    pub fn shown(&self) -> &DeclaredRules {
        &self.shown
    }

    /// What tells the folders that the next confirmation takes from a project, for the answer that gives
    /// [`Confirming::shown`]. `None` where that one gives no rules, or where nobody confirmed any.
    pub fn falling(&self) -> Option<Falling> {
        let refused = &self.shown.refused;
        let given = !matches!(
            refused,
            Some(RulesRefused::TooLong { .. } | RulesRefused::NotPassed {})
        );
        Some(Falling {
            confirmed: self.confirmed().filter(|_| given)?,
            declares: Arc::clone(&self.declares),
        })
    }

    /// The canonical form of the declared rules, which the person confirms.
    pub fn canonical(&self) -> &str {
        &self.canonical.1
    }

    /// The confirmed folders of this node that do not load, for the registry to read them.
    pub fn to_load(&self) -> Vec<PathBuf> {
        let confirmed = self.confirmed().unwrap_or_default();
        let folders = confirmed.projects.iter().flat_map(|one| &one.folders);
        let stood = folders.filter(|folder| folder.node.is_none() && folder.stands);
        let paths = stood.map(|folder| PathBuf::from(&folder.folder));
        paths
            .filter(|path| !self.declares.loaded.contains(path))
            .collect()
    }

    /// The event of the last confirmation, as the log has it, whether its body reads or not. Without
    /// one nothing that stands at a folder matters.
    pub fn last(&self) -> Option<EventId> {
        self.given.as_ref().map(|given| given.event)
    }

    /// Keeps each rule that asks and that the installation's own file declares now, with every project
    /// in which it asked since the confirmation, each at its place then: where one of these leaves it,
    /// the rule counts as one that went.
    fn keep_asked(&mut self) {
        let list = &self.declares.listing.list;
        let own = |rule: &&Spelled| rule.project.is_none() && !rule.form.answers();
        // A session may write thousands of rules and of projects, so each is found by its name or its id.
        let projects = list.projects.iter().map(|one| (one.at.project, &one.at));
        let by_id: BTreeMap<ProjectId, &ProjectAt> = projects.collect();
        let mut by_name: BTreeMap<RuleName, Vec<usize>> = BTreeMap::new();
        for (at, one) in self.asked.iter().enumerate() {
            by_name.entry(one.rule.name.clone()).or_default().push(at);
        }
        for rule in list.rules.iter().filter(own) {
            let projects: Vec<ProjectAt> = match &rule.holds_in {
                Reach::Everywhere => Vec::new(),
                Reach::Projects(held) => (held.iter())
                    .filter_map(|id| by_id.get(id))
                    .map(|at| (*at).clone())
                    .collect(),
            };
            let same = |at: &&usize| {
                let kept = &self.asked[**at].rule;
                (&kept.name, &kept.file, &kept.form, &kept.names)
                    == (&rule.name, &rule.file, &rule.form, &rule.names)
            };
            let of_the_name = by_name.entry(rule.name.clone()).or_default();
            match of_the_name.iter().find(same).copied() {
                Some(at) => {
                    let kept = &mut self.asked[at];
                    kept.projects.extend(projects);
                    kept.projects.sort_unstable();
                    kept.projects.dedup();
                }
                None => {
                    of_the_name.push(self.asked.len());
                    self.asked.push(Asking {
                        rule: rule.clone(),
                        projects,
                    });
                }
            }
        }
    }

    /// The list of the last confirmation: an empty one where its body confirms nothing, and `None`
    /// where that is not read yet.
    fn confirmed(&self) -> Option<Arc<List>> {
        let given = self.given.as_ref()?;
        let (_, list) = self
            .read
            .as_ref()
            .filter(|(body, _)| *body == given.rules)?;
        Some(list.clone().unwrap_or_default())
    }

    /// Holds the declared list against the confirmed one.
    fn compare(&mut self) {
        let confirmed = self.confirmed().unwrap_or_default();
        let mut lapsed =
            (self.given.as_ref()).map_or_else(BTreeMap::new, |given| given.lapsed.clone());
        self.noticed.retain(|rule, _| !lapsed.contains_key(rule));
        lapsed.extend(self.noticed.clone());
        self.stopped = Arc::new(self.declares.stops(&confirmed));
        let comparison = (self.declares).against(&confirmed, &lapsed, &self.stopped, &self.asked);
        for (because, rules) in &comparison.lapse {
            for rule in rules {
                self.noticed.insert(rule.clone(), because.clone());
            }
        }
        self.in_force = Arc::new(self.stands(&comparison));
        self.shown = self.show(&comparison, &confirmed);
        self.waits = self.line_of_what_waits();
        self.stops = self.lines_of_what_stops(&confirmed);
    }

    /// The rules in force of a comparison, with where each stands that a file declares.
    fn stands(&self, comparison: &Comparison) -> InForce {
        let Listing { list, lines } = &self.declares.listing;
        let declared = (list.rules.iter().zip(lines).zip(&comparison.listed))
            .filter(|(_, listed)| listed.in_force)
            .map(|((rule, line), _)| (rule.clone(), *line))
            .collect();
        InForce {
            rules: comparison.in_force.clone(),
            declared,
            folders: Arc::clone(&self.declares.folders),
            by: self.given.clone(),
            confirmed: self.confirmed().unwrap_or_default(),
            is_read: self.declares.reads && (self.given.is_none() || self.confirmed().is_some()),
            #[cfg(test)]
            given: None,
        }
    }

    /// Whether the sanitizer passes `text` as it is.
    fn passes(&self, text: &str) -> bool {
        Words::of(self.sanitizer.as_ref(), text).shows(text)
    }

    /// A comparison as the API gives it, and the canonical form beside it.
    fn show(&mut self, comparison: &Comparison, confirmed: &List) -> DeclaredRules {
        let Listing { list, lines } = &self.declares.listing;
        let spelled = spelled(list);
        let (projects, rules) = (&spelled.projects, &spelled.rules);
        let reference = spelled.reference();
        if self.canonical.0 != reference {
            let text = spelled.text();
            let passes = text.len() <= RULES_MOST && self.passes(&text);
            self.canonical = (reference.clone(), text, passes);
        }
        let bytes = self.canonical.1.len();
        // Rules that are not given come first, so that no answer gives them for another reason.
        let refused = if bytes > RULES_MOST {
            Some(RulesRefused::TooLong {
                bytes: u32::try_from(bytes).unwrap_or(u32::MAX),
                file: longest(rules),
            })
        } else if !self.canonical.2 {
            Some(RulesRefused::NotPassed {})
        } else if !self.declares.unread.is_empty() {
            Some(RulesRefused::Unread {
                files: (self.declares.unread.iter())
                    .map(|one| one.file.clone())
                    .collect(),
            })
        } else {
            None
        };
        let given = !matches!(
            refused,
            Some(RulesRefused::TooLong { .. } | RulesRefused::NotPassed {})
        );
        let stop = |id: ProjectId| self.stopped.get(&id).cloned().unwrap_or_default();
        let project = |(at, says): (&Project, &RuleProject)| {
            let was = confirmed.project(at.at.project);
            let Stop {
                claimed_by,
                not_loaded,
            } = stop(at.at.project);
            DeclaredProject {
                says: says.clone(),
                was: was.filter(|was| *was != at).map(said_of),
                new: was.is_none(),
                claimed_by,
                not_loaded,
                hidden_signs: hides(says),
            }
        };
        let rule = |((says, line), listed): ((&SpelledRule, &u32), &_)| {
            let listed: &hive_orch::inbox::confirm::Listed = listed;
            let was = listed.was.map(|at| &confirmed.rules[at]);
            Shown {
                says: says.clone(),
                line: Some(*line),
                in_force: listed.in_force,
                lapsed: (listed.lapsed.as_ref()).map(|because| lapse(because, confirmed)),
                was: was.filter(|_| listed.changed).map(said),
                new: was.is_none(),
                moved: listed.moved,
                hidden_signs: hides(says),
            }
        };
        let gone_projects = (confirmed.projects.iter())
            .filter(|was| list.project(was.at.project).is_none())
            .map(|was| {
                let Stop {
                    claimed_by,
                    not_loaded,
                } = stop(was.at.project);
                GoneProject {
                    was: said_of(was),
                    claimed_by,
                    not_loaded,
                }
            });
        DeclaredRules {
            declared: refused.is_none().then_some(reference),
            version: SpelledRules::VERSION,
            confirmed: (self.given.as_ref())
                .filter(|given| {
                    let read = self.read.as_ref();
                    read.is_some_and(|(body, read)| *body == given.rules && read.is_some())
                })
                .map(|given| RulesConfirmation {
                    event: given.event,
                    at: given.at,
                    rules: given.rules.clone(),
                }),
            projects: (list.projects.iter().zip(projects))
                .filter(|_| given)
                .map(project)
                .collect(),
            rules: (rules.iter().zip(lines).zip(&comparison.listed))
                .filter(|_| given)
                .map(rule)
                .collect(),
            refused,
            gone_projects: gone_projects.collect(),
            gone: (comparison.gone.iter())
                .map(|at| said(&confirmed.rules[*at]))
                .collect(),
            // The disk says it, which nobody asks under the lock of the hub ([`Confirming::falling`]).
            falls: Vec::new(),
        }
    }

    /// What the daemon says of what stops the rules that the person confirmed, a line for each project,
    /// with the folder or the file that does it.
    pub fn stops(&self) -> &BTreeMap<ProjectId, String> {
        &self.stops
    }

    fn lines_of_what_stops(&self, confirmed: &List) -> BTreeMap<ProjectId, String> {
        let line = |(project, stop): (&ProjectId, &Stop)| {
            let path = &confirmed.project(*project)?.at.path;
            let claimed = stop.claimed_by.as_ref().map(|file| {
                format!("the file {file} claims it from elsewhere, so take that out of this file")
            });
            let not_loaded = stop.not_loaded.as_ref().map(|folder| {
                format!(
                    "{folder} does not load, so mend it where it is a file, and where it is a folder bring it back, or confirm the rules again, which leaves it out"
                )
            });
            let why: Vec<String> = [claimed, not_loaded].into_iter().flatten().collect();
            let line = format!(
                "hive daemon: no standing rule of the inbox answers in the project {path} or under it, and what is asked there waits for the person: {}",
                why.join("; and ")
            );
            Some((*project, line))
        };
        self.stopped.iter().filter_map(line).collect()
    }

    /// The canonical form of the list of the last confirmation, where it is read.
    #[cfg(test)]
    pub(crate) fn confirmed_text(&self) -> Option<String> {
        self.confirmed().map(|list| spelled(&list).text())
    }

    /// How many of the rules that wait for the person's confirmation the daemon names by their places.
    const NAMED: usize = 10;

    /// What the daemon says of the rules that would answer for the person and that wait for a
    /// confirmation, or `None` where none does. It names where the first of them stand, each by its file
    /// and its line, and never what they say.
    pub fn waits(&self) -> Option<&str> {
        self.waits.as_deref()
    }

    fn line_of_what_waits(&self) -> Option<String> {
        let Listing { list, lines } = &self.declares.listing;
        let in_force = self.in_force.declared.iter();
        let in_force: BTreeSet<(&str, u32)> =
            in_force.map(|(one, at)| (one.file.as_str(), *at)).collect();
        let waits = |(rule, line): &(&Spelled, &u32)| {
            rule.form.answers() && !in_force.contains(&(rule.file.as_str(), **line))
        };
        let held: Vec<String> = (list.rules.iter().zip(lines))
            .filter(waits)
            .map(|(rule, line)| format!("{} line {line}", rule.file))
            .collect();
        let named = held.get(..Self::NAMED).unwrap_or(&held).join(", ");
        let more = match held.len().saturating_sub(Self::NAMED) {
            0 => String::new(),
            more => format!(" and {more} more"),
        };
        (!held.is_empty()).then(|| {
            format!(
                "hive daemon: of the standing rules of the inbox, {} would answer for the person and are not in force, as each waits for the person's confirmation: {named}{more}. {COVERS}",
                held.len()
            )
        })
    }
}

/// What a confirmation covers beyond what Hive has read, as every surface says it to the person before
/// they confirm.
pub const COVERS: &str = "A rule answers in everything below a listed folder, also in a project there that Hive has not read yet. Hive reads a project once a session starts in it.";

/// The text of the body `body` of a confirmation, or `None` where the store holds it no more or it is
/// no text. A store that cannot be read says nothing of it, so that the next tick asks again.
pub fn text_of(blobs: &dyn Blobs, body: &BodyRef) -> Result<Option<String>, StoreError> {
    match blobs.get(body) {
        Ok(bytes) => Ok(String::from_utf8(bytes).ok()),
        Err(BlobError::Unknown | BlobError::Removed) => Ok(None),
        Err(BlobError::Store(error)) => Err(error),
        Err(error) => Err(StoreError::new(error)),
    }
}

/// The events that say that `rules` lapsed from `confirmation`, one for each cause, but for those
/// that `inbox`, the writer's own copy, names already. A confirmation that is no longer the last
/// needs none.
pub fn lapses(
    inbox: &Inbox,
    confirmation: EventId,
    rules: BTreeMap<LapseCause, Vec<RuleName>>,
    around: &Around<'_>,
) -> Result<Vec<Event>, Unwritten> {
    let given = inbox.confirmed(around.node);
    let Some(given) = given.filter(|given| given.event == confirmation) else {
        return Ok(Vec::new());
    };
    let mut events = Vec::new();
    for (because, mut rules) in rules {
        rules.retain(|rule| !given.lapsed.contains_key(rule));
        if rules.is_empty() {
            continue;
        }
        let lapsed = RulesLapsed {
            confirmation,
            // A rule that answers stands in the installation's own file alone.
            project: None,
            rules,
            because,
        };
        let place = (None, None, None, None);
        let now = around.clock.now();
        events.push(event(
            around,
            now,
            place,
            None,
            Data::NeedsYouRulesLapsed(lapsed),
        )?);
    }
    Ok(events)
}

/// The list that a canonical form spells, or `None` where this build does not know it whole.
fn spelled_in(text: &str) -> Option<Arc<List>> {
    let SpelledRules {
        projects, rules, ..
    } = SpelledRules::read(text)?;
    let of = |of: Option<RuleRepository>| {
        of.map(|of| Repository {
            common: of.common,
            checkout: of.checkout,
        })
    };
    let folder = |folder: RuleFolder| ListedFolder {
        node: folder.node,
        folder: folder.folder,
        stands: folder.stands,
        repository: of(folder.repository),
    };
    let other = |other: RuleOther| Other {
        folder: ListedFolder {
            node: None,
            folder: other.folder,
            stands: true,
            repository: of(other.repository),
        },
        project: other.project,
        path: other.path,
    };
    let project = |of: RuleProject| Project {
        at: ProjectAt {
            path: of.path,
            project: of.project,
            parent: of.parent,
        },
        folders: of.folders.into_iter().map(folder).collect(),
        others: of.others.into_iter().map(other).collect(),
    };
    let rules: Option<Vec<Spelled>> = rules.into_iter().map(read_of).collect();
    Some(Arc::new(List {
        projects: projects.into_iter().map(project).collect(),
        rules: rules?,
    }))
}

/// A list as the API spells it.
fn spelled(list: &List) -> SpelledRules {
    SpelledRules::new(
        list.projects.iter().map(said_of).collect(),
        list.rules.iter().map(said).collect(),
    )
}

/// A project as the API spells it.
fn said_of(project: &Project) -> RuleProject {
    let of = |folder: &ListedFolder| {
        folder.repository.as_ref().map(|of| RuleRepository {
            common: of.common.clone(),
            checkout: of.checkout.clone(),
        })
    };
    let folder = |folder: &ListedFolder| RuleFolder {
        node: folder.node.clone(),
        folder: folder.folder.clone(),
        stands: folder.stands,
        repository: of(folder),
    };
    let other = |other: &Other| RuleOther {
        folder: other.folder.folder.clone(),
        repository: of(&other.folder),
        project: other.project,
        path: other.path.clone(),
    };
    RuleProject {
        project: project.at.project,
        path: project.at.path.clone(),
        parent: project.at.parent,
        folders: project.folders.iter().map(folder).collect(),
        others: project.others.iter().map(other).collect(),
    }
}

/// Whether a text of what the API gives holds a sign that a screen does not show.
fn hides<T: serde::Serialize>(says: &T) -> bool {
    fn any(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::String(text) => text.chars().any(hidden),
            serde_json::Value::Array(all) => all.iter().any(any),
            serde_json::Value::Object(all) => all.values().any(any),
            _ => false,
        }
    }
    // What cannot be looked at is told as one that hides something.
    serde_json::to_value(says).map_or(true, |value| any(&value))
}

/// The file whose rules take the most bytes of the canonical form.
fn longest(rules: &[SpelledRule]) -> String {
    let mut bytes: BTreeMap<&str, usize> = BTreeMap::new();
    for rule in rules {
        let of = serde_json::to_string(rule).map_or(0, |text| text.len());
        *bytes.entry(&rule.file).or_default() += of;
    }
    let most = bytes.into_iter().max_by_key(|(_, bytes)| *bytes);
    most.map(|(file, _)| file.to_owned()).unwrap_or_default()
}

/// A rule as the API spells it.
fn said(rule: &Spelled) -> SpelledRule {
    let texts = |patterns: &[Pattern]| {
        let texts = patterns.iter().map(|pattern| pattern.as_str().to_owned());
        texts.collect()
    };
    let named = |consequences: &[Consequence]| {
        let named = consequences.iter().map(|one| match one {
            Consequence::Publishes => RuleConsequence::Publishes,
            Consequence::Merges => RuleConsequence::Merges,
            Consequence::Deletes => RuleConsequence::Deletes,
        });
        named.collect()
    };
    SpelledRule {
        rule: rule.name.clone(),
        file: rule.file.clone(),
        project: rule.project,
        names: rule.names.clone(),
        holds_in: match &rule.holds_in {
            Reach::Everywhere => RuleReach::Everywhere {},
            Reach::Projects(projects) => RuleReach::Projects {
                projects: projects.clone(),
            },
        },
        does: match &rule.form {
            Form::Yes {
                classes,
                patterns,
                also,
            } => RuleDoes::Yes {
                classes: classes.clone(),
                patterns: texts(patterns),
                also: named(also),
            },
            Form::Recommended { kinds, after } => RuleDoes::Recommended {
                kinds: kinds.clone(),
                after: *after,
            },
            Form::Ask {
                classes,
                patterns,
                consequences,
            } => RuleDoes::Ask {
                classes: classes.clone(),
                patterns: texts(patterns),
                consequences: named(consequences),
            },
        },
    }
}

/// The rule that the API spells so, or `None` where this build does not know it whole.
fn read_of(rule: SpelledRule) -> Option<Spelled> {
    let patterns = |texts: Vec<String>| -> Option<Vec<Pattern>> {
        texts.iter().map(|text| Pattern::new(text)).collect()
    };
    let named = |named: Vec<RuleConsequence>| -> Option<Vec<Consequence>> {
        let named = named.into_iter().map(|one| match one {
            RuleConsequence::Publishes => Some(Consequence::Publishes),
            RuleConsequence::Merges => Some(Consequence::Merges),
            RuleConsequence::Deletes => Some(Consequence::Deletes),
            RuleConsequence::Other => None,
        });
        named.collect()
    };
    Some(Spelled {
        name: rule.rule,
        file: rule.file,
        project: rule.project,
        names: rule.names,
        holds_in: match rule.holds_in {
            RuleReach::Everywhere {} => Reach::Everywhere,
            RuleReach::Projects { projects } => Reach::Projects(projects),
            RuleReach::Other => return None,
        },
        form: match rule.does {
            RuleDoes::Yes {
                classes,
                patterns: texts,
                also,
            } => Form::Yes {
                classes,
                patterns: patterns(texts)?,
                also: named(also)?,
            },
            RuleDoes::Recommended { kinds, after } => Form::Recommended { kinds, after },
            RuleDoes::Ask {
                classes,
                patterns: texts,
                consequences,
            } => Form::Ask {
                classes,
                patterns: patterns(texts)?,
                consequences: named(consequences)?,
            },
            RuleDoes::Other => return None,
        },
    })
}

/// Why a rule lapsed, as the API says it, with the path that a project had in the list `confirmed`.
fn lapse(because: &LapseCause, confirmed: &List) -> RuleLapse {
    match because {
        LapseCause::TakenOut {} => RuleLapse::TakenOut,
        LapseCause::Changed {} => RuleLapse::Changed,
        LapseCause::ProjectLeft { project } => RuleLapse::ProjectLeft {
            project: *project,
            path: (confirmed.project(*project))
                .map(|was| was.at.path.clone())
                .unwrap_or_default(),
        },
        LapseCause::AskingRuleWent { rule, .. } => RuleLapse::AskingRuleWent { rule: rule.clone() },
    }
}

#[cfg(test)]
mod tests;
